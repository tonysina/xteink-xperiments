//! Xteink X3 display, buttons, WiFi and BLE on ESP-IDF.
mod display;

use std::ffi::CStr;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::anyhow;

use embedded_svc::http::{Headers, Method};
use embedded_svc::io::{Read, Write};

use esp_idf_svc::ble::gap::{BleAdvFields, BleAdvParams, GapEvent};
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
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::http::server::EspHttpServer;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sys;
use esp_idf_svc::wifi::{BlockingWifi, EspWifi};

use embedded_svc::wifi::{AuthMethod, ClientConfiguration, Configuration as WifiConfiguration};
use log::{info, warn};

use x3_core::app::{self, App};
use x3_core::board::{self, BYTES};
use x3_core::epd::Mode;

enum Event {
    Press(u8),
    Image(mpsc::SyncSender<bool>),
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

static FIRST_REQUEST: AtomicBool = AtomicBool::new(false);
static WRITE_HANDLE: AtomicU16 = AtomicU16::new(0);
static NEEDS_ADV: AtomicBool = AtomicBool::new(false);

fn main() -> anyhow::Result<()> {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let boot = uptime_us();
    let peripherals = Peripherals::take()?;
    heap("boot");

    let app = Arc::new(Mutex::new(App::new(
        Box::leak(framebuffer()),
        Box::leak(framebuffer()),
    )));
    heap("after_fb");

    let (events, incoming) = mpsc::channel();
    let buttons = events.clone();
    let pins = peripherals.pins;
    sys::esp!(unsafe { sys::gpio_hold_dis(3) })?;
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
            let mut last = 0;
            loop {
                let adc1 = front.read_raw().unwrap_or(4095);
                let adc2 = rocker.read_raw().unwrap_or(4095);
                let mask = board::buttons(adc1, adc2, power.is_low());
                let down = mask & !last;
                last = mask;
                if down != 0 {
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
    let mut display = display::Display::new(
        peripherals.spi2,
        pins.gpio8,
        pins.gpio10,
        PinDriver::output(pins.gpio21)?,
        PinDriver::output(pins.gpio4)?,
        PinDriver::output(pins.gpio5)?,
        PinDriver::input(pins.gpio6, Pull::Floating)?,
    )?;
    {
        let mut app = app.lock().unwrap();
        let mode = app.show_splash(
            "X3 bake-off: rust-idf",
            display.panel_name,
            free_heap() as usize,
        );
        display.metric("boot_first_frame", "", uptime_us() - boot);
        let _ = display.refresh(&app, mode, "splash");
    }
    heap("after_display");

    let (wifi_modem, bt_modem) = peripherals.modem.split();
    let sys_loop = EspSystemEventLoop::take()?;
    let nvs = EspDefaultNvsPartition::take()?;

    let mut wifi = BlockingWifi::wrap(
        EspWifi::new(wifi_modem, sys_loop.clone(), Some(nvs))?,
        sys_loop,
    )?;
    connect_wifi(&mut wifi)?;
    let ip = wifi.wifi().sta_netif().get_ip_info()?.ip;
    println!("[wifi] up, address {ip}");
    heap("after_wifi");

    // --- BLE peripheral (NimBLE, esp-idf-svc's own wrapper)
    let ble = BleDriver::new_with_services(bt_modem, &SERVICES)?;

    ble.gatts_subscribe(|event| {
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
                // Mbuf exposes copying only. Accept the complete ATT value into scratch
                // space so oversize application writes return our ATT status.
                let mut buf = [0u8; sys::BLE_ATT_ATTR_MAX_LEN as usize];
                match data.read(&mut buf) {
                    Ok(n) if n > 200 => {
                        println!("[ble] rejected write {n} bytes (ATT 0x0d)");
                        return sys::BLE_ATT_ERR_INVALID_ATTR_VALUE_LEN as u8;
                    }
                    Ok(n) => println!(
                        "[ble] write {n} bytes: {:?} \"{}\"",
                        &buf[..n],
                        String::from_utf8_lossy(&buf[..n])
                    ),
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
        match event {
            GapEvent::Connect { conn_handle, .. } => println!("[ble] connected {conn_handle}"),
            GapEvent::Disconnect { .. } => {
                println!("[ble] disconnected; re-advertising");
                NEEDS_ADV.store(true, Ordering::Relaxed);
            }
            _ => {}
        }
        0
    });
    ble.start()?;
    heap("after_ble");

    // --- HTTP server on port 80
    let mut server = EspHttpServer::new(&esp_idf_svc::http::server::Configuration::default())?;

    server.fn_handler::<anyhow::Error, _>("/status", Method::Get, |req| {
        FIRST_REQUEST.store(true, Ordering::Relaxed);
        let body = format!(
            "{{\"free_heap\":{},\"min_free_heap\":{},\"largest_block\":{},\"uptime_ms\":{}}}",
            free_heap(),
            min_free_heap(),
            largest_block(),
            uptime_ms()
        );
        req.into_ok_response()?.write_all(body.as_bytes())?;
        Ok(())
    })?;

    let upload_app = app.clone();
    server.fn_handler::<anyhow::Error, _>("/image", Method::Post, move |mut req| {
        FIRST_REQUEST.store(true, Ordering::Relaxed);
        let len = req.content_len().unwrap_or(0) as usize;
        if app::check_upload(len).is_err() {
            req.into_status_response(400)?.write_all(b"bad length")?;
            return Ok(());
        }

        {
            let mut app = upload_app.lock().unwrap();
            // Until the main task processes Event::Image, button presses must not swap it in.
            app.back_failed();
            if let Err(e) = req.read_exact(app.back()) {
                warn!("[http] image body failed: {e:?}");
                req.into_status_response(400)?
                    .write_all(b"incomplete image")?;
                return Ok(());
            }
        }

        let (done, refreshed) = mpsc::sync_channel(1);
        events.send(Event::Image(done))?;
        if refreshed.recv()? {
            req.into_ok_response()?.write_all(b"ok")?;
        } else {
            req.into_status_response(500)?
                .write_all(b"refresh failed")?;
        }
        Ok(())
    })?;

    info!("http on port 80");

    // --- Run: advertise when NimBLE is in sync, reconnect WiFi if it drops, log heap every 5 s.
    let mut after_http_logged = false;
    let mut next_tick = Instant::now() + Duration::from_secs(5);

    loop {
        if !after_http_logged && FIRST_REQUEST.load(Ordering::Relaxed) {
            heap("after_http");
            stack_hwm();
            after_http_logged = true;
        }

        if NEEDS_ADV.swap(false, Ordering::Relaxed) {
            match start_advertising(&ble) {
                Ok(()) => println!("[ble] advertising as {DEVICE_NAME}"),
                Err(e) => warn!("[ble] advertising failed: {e}"),
            }
        }

        match incoming.recv_timeout(Duration::from_millis(250)) {
            Ok(Event::Press(mut down)) => {
                let mut app = app.lock().unwrap();
                while let Some(button) = app::pressed(0, down) {
                    let mode = app.on_button(button);
                    let _ = display.refresh(&app, mode, "button");
                    down &= down - 1;
                }
            }
            Ok(Event::Image(done)) => {
                let mut app = app.lock().unwrap();
                app.show_back();
                let _ = done.send(display.refresh(&app, Mode::Fast, "upload").is_ok());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        if Instant::now() < next_tick {
            continue;
        }
        next_tick = Instant::now() + Duration::from_secs(5);

        heap("tick");

        if !wifi.is_connected().unwrap_or(false) {
            println!("[wifi] down, reconnecting");
            match connect_wifi(&mut wifi) {
                Ok(()) => match wifi.wifi().sta_netif().get_ip_info() {
                    Ok(info) => println!("[wifi] up, address {}", info.ip),
                    Err(e) => warn!("[wifi] up but no ip: {e}"),
                },
                Err(e) => warn!("[wifi] reconnect failed: {e}"),
            }
        }
    }
    Ok(())
}

fn connect_wifi(wifi: &mut BlockingWifi<EspWifi<'static>>) -> anyhow::Result<()> {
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
        ..Default::default()
    }))?;

    wifi.start()?;
    info!("wifi started");
    wifi.connect()?;
    info!("wifi connected");
    wifi.wait_netif_up()?;
    info!("wifi netif up");
    Ok(())
}

fn start_advertising<S>(driver: &BleDriver<'_, S>) -> Result<(), esp_idf_svc::ble::BleError> {
    ensure_addr(false)?;
    driver.set_device_name(DEVICE_NAME)?;

    let fields = BleAdvFields {
        flags: 0x06, // LE General Discoverable, BR/EDR unsupported
        name: Some(DEVICE_NAME),
        ..Default::default()
    };
    driver.adv_set_fields(&fields)?;

    let params = BleAdvParams {
        conn_mode: 2,   // BLE_GAP_CONN_MODE_UND
        disc_mode: 2,   // BLE_GAP_DISC_MODE_GEN
        itvl_min: 0x30, // 30 ms, in 0.625 ms units
        itvl_max: 0x60, // 60 ms
        ..Default::default()
    };
    driver.adv_start(0 /* BLE_OWN_ADDR_PUBLIC */, &params)
}

// --- metrics, same `@M` format as the other builds (`build` differs)

fn metric(name: &str, v: u64, stage: &str) {
    println!(
        "@M {{\"m\":\"{name}\",\"v\":{v},\"u\":\"B\",\"stage\":\"{stage}\",\"t_ms\":{},\"env\":\"device\",\"build\":\"rust-idf\"}}",
        uptime_ms()
    );
}

fn heap(stage: &str) {
    metric("heap_free", free_heap(), stage);
    metric("heap_min", min_free_heap(), stage);
    metric("heap_largest", largest_block(), stage);
}

fn free_heap() -> u64 {
    unsafe { sys::heap_caps_get_free_size(sys::MALLOC_CAP_8BIT) as u64 }
}

fn min_free_heap() -> u64 {
    unsafe { sys::heap_caps_get_minimum_free_size(sys::MALLOC_CAP_8BIT) as u64 }
}

fn largest_block() -> u64 {
    unsafe { sys::heap_caps_get_largest_free_block(sys::MALLOC_CAP_8BIT) as u64 }
}

fn uptime_us() -> u64 {
    unsafe { sys::esp_timer_get_time() as u64 }
}

fn uptime_ms() -> u64 {
    uptime_us() / 1000
}

/// Stack high-water marks for every task, once. `stage` is the task name, as in ab-hybrid.
fn stack_hwm() {
    unsafe {
        let n = sys::uxTaskGetNumberOfTasks() as usize;
        let mut tasks: Vec<sys::TaskStatus_t> = (0..n + 4).map(|_| std::mem::zeroed()).collect();
        let mut total = 0u32;
        let got = sys::uxTaskGetSystemState(tasks.as_mut_ptr(), tasks.len() as u32, &mut total);
        for t in tasks.iter().take(got as usize) {
            let name = CStr::from_ptr(t.pcTaskName).to_string_lossy();
            metric("stack_hwm", t.usStackHighWaterMark as u64, &name);
        }
    }
}
