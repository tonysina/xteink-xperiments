//! Xteink X3 display, buttons, WiFi and BLE on ESP-IDF.
mod bench;
mod display;
#[cfg(feature = "cap-hid")]
mod hid;
mod http;
#[cfg(feature = "cap-https")]
mod https;
#[cfg(feature = "cap-sd")]
mod sd;
mod sensors;

use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

use anyhow::anyhow;

use esp_idf_svc::ble::gap::{BleAdvParams, GapEvent};
use esp_idf_svc::ble::gatt::server::{BleGattRegister, GattsEvent};
use esp_idf_svc::ble::{ensure_addr, BleDriver, BleUuid, HostEvent};
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::gatt_services;
use esp_idf_svc::hal::adc::{
    attenuation::DB_12,
    oneshot::{config::AdcChannelConfig, AdcChannelDriver, AdcDriver},
};
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::gpio::{PinDriver, Pull};
use esp_idf_svc::hal::i2c::{config::Config as I2cConfig, I2cDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::units::Hertz;
use esp_idf_svc::netif::IpEvent;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sys;
use esp_idf_svc::wifi::{EspWifi, WifiEvent};

use embedded_svc::wifi::{
    AuthMethod, ClientConfiguration, Configuration as WifiConfiguration, ScanMethod,
};
use log::{info, warn};

use x3_core::app::{self, App, Status};
use x3_core::board::{self, BYTES};
use x3_core::epd::Mode;
use x3_core::metrics::{self, Bench};

use bench::{free_heap, metric, uptime_us, Command};

enum Event {
    Press(u8),
    WifiDown(u64),
    WifiUp(u64, std::net::Ipv4Addr),
}

struct Ui {
    display: display::Display,
    app: App<'static>,
    i2c: Option<I2cDriver<'static>>,
    status: Status,
    heap_wifi: [usize; 2],
    heap_ble: [usize; 2],
    heap_http: Option<[usize; 2]>,
}

impl Ui {
    fn refresh(&mut self, mode: Mode, source: &str) {
        (self.status.last_refresh, self.status.last_refresh_ms) =
            self.display.refresh(&self.app, mode, source);
    }
}

const POWER_GPIO: u32 = 3;
const POWER_MASK: u8 = 1 << 6;
static LAST_ACTIVITY: Mutex<u64> = Mutex::new(0);

fn touch() {
    *LAST_ACTIVITY.lock().unwrap() = uptime_us();
}

fn idle_us() -> u64 {
    uptime_us().saturating_sub(*LAST_ACTIVITY.lock().unwrap())
}

fn framebuffer() -> Box<[u8; BYTES]> {
    vec![0xff; BYTES].into_boxed_slice().try_into().unwrap()
}

const DEVICE_NAME: &str = "X3-R";
const SERVICE_UUID: BleUuid = BleUuid::uuid128(0x6e400001_b5a3_f393_e0a9_e50e24dc0c3e);
const WRITE_CHAR_UUID: BleUuid = BleUuid::uuid128(0x6e400002_b5a3_f393_e0a9_e50e24dc0c3e);

// The GATT table lives in flash; no heap for it.
gatt_services!(SERVICES {
    primary(SERVICE_UUID) {
        chr(WRITE_CHAR_UUID, Write);
    }
});

static WRITE_HANDLE: AtomicU16 = AtomicU16::new(0);
static NEEDS_ADV: AtomicBool = AtomicBool::new(false);

fn main() -> anyhow::Result<()> {
    let boot = uptime_us();
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let cause = unsafe { sys::esp_sleep_get_wakeup_cause() };
    println!(
        "[sleep] wake cause={cause} gpio3={}",
        cause == sys::esp_sleep_source_t_ESP_SLEEP_WAKEUP_GPIO
    );
    let peripherals = Peripherals::take()?;
    bench::sample("boot");
    let app = App::new(Box::leak(framebuffer()), Box::leak(framebuffer()));

    let (events, incoming) = mpsc::channel();
    let buttons = events.clone();
    let pins = peripherals.pins;
    sys::esp!(unsafe { sys::gpio_hold_dis(POWER_GPIO as _) })?;
    let power = PinDriver::input(pins.gpio3, Pull::Up)?;
    let adc = Arc::new(AdcDriver::new(peripherals.adc1)?);
    let config = AdcChannelConfig {
        attenuation: DB_12,
        ..Default::default()
    };
    let mut front = AdcChannelDriver::new(adc.clone(), pins.gpio1, &config)?;
    let mut rocker = AdcChannelDriver::new(adc, pins.gpio2, &config)?;
    thread::Builder::new()
        .name("buttons".into())
        .stack_size(2048)
        .spawn(move || {
            // A held wake button must be released before it can request sleep again.
            let mut last = if cause == sys::esp_sleep_source_t_ESP_SLEEP_WAKEUP_GPIO {
                POWER_MASK
            } else {
                0
            };
            loop {
                let adc1 = front.read_raw().unwrap_or(4095);
                let adc2 = rocker.read_raw().unwrap_or(4095);
                let mask = board::buttons(adc1, adc2, power.is_low());
                let down = mask & !last;
                last = mask;
                if down != 0 {
                    touch();
                    println!("[btn] down=0x{down:02x} adc1={adc1} adc2={adc2}");
                    if buttons.send(Event::Press(down)).is_err() {
                        break;
                    }
                }
                FreeRtos::delay_ms(20);
            }
        })?;

    // Keep the SD socket off and deselected while its shared SPI bus is in use.
    let mut sd_power = PinDriver::output(pins.gpio13)?;
    sd_power.set_low()?;
    let mut sd_cs = PinDriver::output(pins.gpio12)?;
    sd_cs.set_high()?;
    let display = display::Display::new(
        peripherals.spi2,
        pins.gpio8,
        pins.gpio10,
        PinDriver::output(pins.gpio21)?,
        PinDriver::output(pins.gpio4)?,
        PinDriver::output(pins.gpio5)?,
        PinDriver::input(pins.gpio6, Pull::Floating)?,
        // MISO only when the SD card shares the bus.
        #[cfg(feature = "cap-sd")]
        Some(pins.gpio7.into()),
        #[cfg(not(feature = "cap-sd"))]
        None,
    )?;
    let i2c = I2cDriver::new(
        peripherals.i2c0,
        pins.gpio20,
        pins.gpio0,
        &I2cConfig::new().baudrate(Hertz(400_000)),
    )
    .map_err(|error| warn!("[i2c] init: {error}"))
    .ok();
    let mut ui = Ui {
        status: Status {
            panel: display.panel_name,
            ..Default::default()
        },
        display,
        app,
        i2c,
        heap_wifi: [0; 2],
        heap_ble: [0; 2],
        heap_http: None,
    };
    let mode = ui
        .app
        .show_splash("X3 bake-off: rust-idf", ui.display.panel_name, free_heap());
    let first_frame = uptime_us() - boot;
    ui.status.boot_to_first_frame_ms = (first_frame / 1000) as u32;
    metric("boot_first_frame", "", first_frame);
    ui.refresh(mode, "splash");
    bench::sample("after_display");
    if let Some(bus) = &mut ui.i2c {
        sensors::log_boot(bus, &mut ui.status);
    }
    let mut console = bench::Console::new();

    let (wifi_modem, bt_modem) = peripherals.modem.split();
    let sys_loop = EspSystemEventLoop::take()?;
    let nvs = EspDefaultNvsPartition::take()?;
    let mut wifi = EspWifi::new(wifi_modem, sys_loop.clone(), Some(nvs))?;
    configure_wifi(&mut wifi)?;

    let down_events = events.clone();
    let _wifi_events = sys_loop.subscribe::<WifiEvent, _>(move |event| {
        if matches!(event, WifiEvent::StaDisconnected(_)) {
            let _ = down_events.send(Event::WifiDown(uptime_us()));
        }
    })?;
    let sta_handle = esp_idf_svc::handle::RawHandle::handle(wifi.sta_netif()) as usize;
    let ip_events = events.clone();
    let _ip_events = sys_loop.subscribe::<IpEvent, _>(move |event| {
        if let IpEvent::DhcpIpAssigned(ip) = event {
            if ip.netif_handle() as usize == sta_handle {
                let _ = ip_events.send(Event::WifiUp(uptime_us(), ip.ip()));
            }
        }
    })?;
    let wifi_start = uptime_us();
    wifi.start()?;
    wifi.connect()?;

    // --- BLE peripheral (NimBLE, esp-idf-svc's own wrapper)
    #[cfg(not(feature = "cap-hid"))]
    let ble = BleDriver::new_with_services(bt_modem, &SERVICES)?;
    #[cfg(feature = "cap-hid")]
    let ble = BleDriver::new_with_services(bt_modem, hid::services(SERVICES.as_ref()))?;
    #[cfg(feature = "cap-hid")]
    hid::init();

    let (ble_events, ble_text) = mpsc::sync_channel(4);
    ble.gatts_subscribe(move |event| {
        #[cfg(feature = "cap-hid")]
        hid::on_gatts(&event);
        match event {
            GattsEvent::Register(BleGattRegister::Characteristic {
                uuid, val_handle, ..
            }) => {
                if uuid == WRITE_CHAR_UUID {
                    WRITE_HANDLE.store(val_handle, Ordering::Relaxed);
                }
            }
            GattsEvent::Write {
                attr_handle, data, ..
            } if attr_handle == WRITE_HANDLE.load(Ordering::Relaxed) => {
                let started = uptime_us();
                touch();
                // Mbuf exposes copying only. Accept the complete ATT value into scratch
                // space so oversize application writes return our ATT status.
                let mut buf = [0u8; sys::BLE_ATT_ATTR_MAX_LEN as usize];
                match data.read(&mut buf) {
                    Ok(n) if n > 200 => {
                        println!("[ble] rejected write {n} bytes (ATT 0x0d)");
                        return sys::BLE_ATT_ERR_INVALID_ATTR_VALUE_LEN as u8;
                    }
                    Ok(n) => {
                        if ble_events
                            .try_send((started, Box::<[u8]>::from(&buf[..n])))
                            .is_err()
                        {
                            return sys::BLE_ATT_ERR_INSUFFICIENT_RES as u8;
                        }
                        println!("[ble] write {n} bytes");
                    }
                    Err(e) => {
                        println!("[ble] write read failed: {e}");
                        return sys::BLE_ATT_ERR_UNLIKELY as u8;
                    }
                }
            }
            _ => {}
        }
        0 // ATT status
    });
    ble.host_subscribe(|event| {
        if let HostEvent::Sync = event {
            NEEDS_ADV.store(true, Ordering::Relaxed);
        }
    });
    ble.gap_subscribe(|event| {
        #[cfg(feature = "cap-hid")]
        hid::on_gap(&event);
        match event {
            #[cfg(feature = "cap-hid")]
            GapEvent::RepeatPairing { conn_handle } => return hid::repeat_pairing(conn_handle),
            GapEvent::Connect { conn_handle, ref status } => {
                touch();
                println!("[ble] connected {conn_handle} {status:?}");
            }
            GapEvent::Mtu { value, .. } => println!("[ble] mtu {value}"),
            GapEvent::EncChange { status: Err(e), .. } => println!("[ble] encryption failed ({e})"),
            GapEvent::Disconnect { reason, .. } => {
                touch();
                println!("[ble] disconnected ({reason}); re-advertising");
                NEEDS_ADV.store(true, Ordering::Relaxed);
            }
            _ => {}
        }
        0
    });
    ble.start()?;
    ui.heap_ble = bench::sample("after_ble");
    let ui = Arc::new(Mutex::new(ui));
    let _server = http::Server::start(ui.clone())?;
    info!("http on port 80");
    touch();

    let mut wifi_ready = false;
    let mut wifi_ever_up = false;
    let mut reconnect_since = None;
    let mut reconnect_at = None;
    let mut wifi_bench_deadline = None;
    let mut idle_bench = false;
    loop {
        if NEEDS_ADV.swap(false, Ordering::Relaxed) {
            match start_advertising(&ble) {
                Ok(()) => println!("[ble] advertising as {DEVICE_NAME}"),
                Err(e) => warn!("[ble] advertising failed: {e}"),
            }
        }

        if let Some(command) = console.poll() {
            touch();
            let command = match command {
                Command::Bench(command) => command,
                #[cfg(feature = "caps")]
                Command::Cap(name) => {
                    bench::cap(name, || match name {
                        #[cfg(feature = "cap-https")]
                        "https" => https::bench(wifi_ready),
                        #[cfg(feature = "cap-sd")]
                        "sd" => {
                            let mut ui = ui.lock().unwrap();
                            let result = sd::bench(ui.display.spi_bus, &mut sd_power);
                            // The SD card shares the panel's SPI bus: show the result to prove the panel still works.
                            let mode = ui.app.show_text(&format!("SD bench: {result}"));
                            ui.refresh(mode, "sd");
                            result
                        }
                        #[cfg(feature = "cap-hid")]
                        "hid" => hid::bench(),
                        #[cfg(feature = "cap-hid")]
                        "hid-clear" => hid::clear_bonds(),
                        // The front-button path without a finger: Right then Left, so the net cursor move is zero.
                        #[cfg(feature = "cap-hid")]
                        "hid-key" => match hid::send(x3_core::app::Button::Right) && hid::send(x3_core::app::Button::Left) {
                            true => "ok".into(),
                            false => "fail not-subscribed".into(),
                        },
                        _ => unreachable!(),
                    });
                    continue;
                }
            };
            println!("@B start {}", command.name());
            match command {
                Bench::Snapshot => bench::end(command, "ok"),
                Bench::Render(count) => {
                    metrics::bench_render(
                        &mut ui.lock().unwrap().app,
                        count,
                        uptime_us,
                        |stage, us| metric("render", stage, u64::from(us)),
                    );
                    bench::end(command, "ok");
                }
                Bench::Idle => idle_bench = true,
                Bench::WifiDrop => {
                    if !wifi_ready || wifi_bench_deadline.is_some() {
                        bench::end(command, "fail not-connected");
                    } else if let Err(error) = wifi.disconnect() {
                        warn!("[wifi] disconnect: {error}");
                        bench::end(command, "fail disconnect");
                    } else {
                        wifi_bench_deadline = Some(uptime_us() + 30_000_000);
                    }
                }
            }
        }

        match incoming.recv_timeout(Duration::from_millis(20)) {
            Ok(Event::Press(down)) if down & POWER_MASK != 0 => {
                if idle_bench {
                    bench::end(Bench::Idle, "fail power");
                }
                sleep(&mut ui.lock().unwrap(), "power", false, false)?;
            }
            Ok(Event::Press(mut down)) => {
                let mut ui = ui.lock().unwrap();
                while let Some(button) = app::pressed(0, down) {
                    #[cfg(feature = "cap-hid")]
                    let sent = hid::send(button);
                    #[cfg(not(feature = "cap-hid"))]
                    let sent = false;
                    if !sent {
                        let mode = ui.app.on_button(button);
                        ui.refresh(mode, "button");
                    }
                    down &= down - 1;
                }
            }
            Ok(Event::WifiDown(at)) => {
                wifi_ready = false;
                if wifi_ever_up {
                    reconnect_since.get_or_insert(at);
                }
                reconnect_at = Some(
                    uptime_us()
                        + if wifi_bench_deadline.is_some() {
                            0
                        } else {
                            500_000
                        },
                );
            }
            Ok(Event::WifiUp(at, ip)) => {
                wifi_ready = true;
                reconnect_at = None;
                println!("[wifi] up, address {ip}");
                if !wifi_ever_up {
                    wifi_ever_up = true;
                    metric("wifi_connect", "", at - wifi_start);
                    let heap = bench::sample("after_wifi");
                    ui.lock().unwrap().heap_wifi = heap;
                } else if let Some(started) = reconnect_since.take() {
                    metric("wifi_reconnect", "", at - started);
                    if wifi_bench_deadline.take().is_some() {
                        bench::end(Bench::WifiDrop, "ok");
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        if let Ok((started, text)) = ble_text.try_recv() {
            let mut ui = ui.lock().unwrap();
            let valid = std::str::from_utf8(&text)
                .unwrap_or_else(|error| std::str::from_utf8(&text[..error.valid_up_to()]).unwrap());
            let mode = ui.app.show_text(valid);
            metric("ble_write", "", uptime_us() - started);
            ui.refresh(mode, "ble-text");
            touch();
        }

        let now = uptime_us();
        if reconnect_at.is_some_and(|at| now >= at) {
            reconnect_at = None;
            if let Err(error) = wifi.connect() {
                warn!("[wifi] reconnect: {error}");
                reconnect_at = Some(now + 1_000_000);
            }
        }
        if wifi_bench_deadline.is_some_and(|at| now >= at) {
            wifi_bench_deadline = None;
            bench::end(Bench::WifiDrop, "fail timeout");
        }

        if idle_us() >= app::IDLE_SLEEP_MS * 1000 {
            if let Ok(mut ui) = ui.try_lock() {
                if !http::ACTIVE.load(Ordering::Acquire) && idle_us() >= app::IDLE_SLEEP_MS * 1000 {
                    sleep(&mut ui, "idle", true, idle_bench)?;
                }
            }
        }
    }
    Ok(())
}

fn sleep(ui: &mut Ui, reason: &str, idle: bool, idle_bench: bool) -> anyhow::Result<()> {
    println!("[sleep] {reason}, deep sleep, wake on GPIO3 low");
    // Print before the panel sleep: lines written just before esp_deep_sleep_start never left the USB FIFO (device, 2026-12-04).
    if idle {
        metric("idle_to_sleep", "", idle_us());
    }
    if idle_bench {
        bench::end(Bench::Idle, "ok");
    }
    if let Err(error) = ui.display.sleep() {
        warn!("[sleep] panel: {error:?}");
    }
    while unsafe { sys::gpio_get_level(POWER_GPIO as _) } == 0 {
        FreeRtos::delay_ms(20);
    }
    sys::esp!(unsafe {
        sys::esp_deep_sleep_enable_gpio_wakeup(
            1 << POWER_GPIO,
            sys::esp_deepsleep_gpio_wake_up_mode_t_ESP_GPIO_WAKEUP_GPIO_LOW,
        )
    })?;
    let _ = std::io::Write::flush(&mut std::io::stdout());
    FreeRtos::delay_ms(100);
    unsafe { sys::esp_deep_sleep_start() };
}

fn configure_wifi(wifi: &mut EspWifi<'static>) -> anyhow::Result<()> {
    let ssid = option_env!("X3_WIFI_SSID").unwrap_or("X3-Lab");
    let pass = option_env!("X3_WIFI_PASS").unwrap_or("");
    let auth_method = if pass.is_empty() {
        AuthMethod::None
    } else {
        AuthMethod::WPA2Personal
    };

    wifi.set_configuration(&WifiConfiguration::Client(ClientConfiguration {
        ssid: ssid.try_into().map_err(|_| anyhow!("bad ssid"))?,
        password: pass.try_into().map_err(|_| anyhow!("bad password"))?,
        auth_method,
        // embedded-svc defaults to an all-channel scan; the C build uses IDF's default fast scan
        // (first matching AP), which reconnects in ~2 s instead of ~7 s.
        scan_method: ScanMethod::FastScan,
        ..Default::default()
    }))?;

    Ok(())
}

fn start_advertising<S>(driver: &BleDriver<'_, S>) -> Result<(), esp_idf_svc::ble::BleError> {
    ensure_addr(false)?;
    driver.set_device_name(DEVICE_NAME)?;

    #[cfg(not(feature = "cap-hid"))]
    driver.adv_set_fields(&esp_idf_svc::ble::gap::BleAdvFields {
        flags: 0x06, // LE General Discoverable, BR/EDR unsupported
        name: Some(DEVICE_NAME),
        ..Default::default()
    })?;
    // BleAdvFields has no service UUID list, and macOS lists an LE keyboard only if it advertises 0x1812.
    #[cfg(feature = "cap-hid")]
    {
        let [a0, a1] = hid::APPEARANCE_KEYBOARD.to_le_bytes();
        let mut data = vec![2, 0x01, 0x06, 3, 0x03, 0x12, 0x18, 3, 0x19, a0, a1];
        data.extend([DEVICE_NAME.len() as u8 + 1, 0x09]);
        data.extend(DEVICE_NAME.as_bytes());
        driver.adv_set_data(&data)?;
    }

    let params = BleAdvParams {
        conn_mode: 2,   // BLE_GAP_CONN_MODE_UND
        disc_mode: 2,   // BLE_GAP_DISC_MODE_GEN
        itvl_min: 0x30, // 30 ms, in 0.625 ms units
        itvl_max: 0x60, // 60 ms
        ..Default::default()
    };
    driver.adv_start(0 /* BLE_OWN_ADDR_PUBLIC */, &params)
}
