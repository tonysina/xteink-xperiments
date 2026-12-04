#![no_std]
#![no_main]
#![cfg_attr(not(feature = "radio"), allow(dead_code))] // status/HTTP helpers are radio-only
mod bench;
mod display;
#[cfg(feature = "radio")]
mod http;
#[cfg(any(feature = "phy-hooks", feature = "phy-track", feature = "rtc-dbias"))]
mod radio_fix;
#[cfg(feature = "radio")]
mod radios;
mod sensors;

use embassy_futures::select::select;
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex};
use embassy_time::{Duration, Instant, Timer};
#[cfg(not(feature = "qemu"))] // QEMU has no SAR ADC model
use esp_hal::analog::adc::{Adc, AdcConfig, Attenuation};
use esp_hal::{
    Async,
    clock::CpuClock,
    gpio::{
        Flex, Input, InputConfig, Level, Output, OutputConfig, Pull, RtcPin, RtcPinWithResistors,
    },
    i2c::master::{Config as I2cConfig, I2c},
    interrupt::software::SoftwareInterruptControl,
    rtc_cntl::{
        Rtc,
        sleep::{RtcioWakeupSource, WakeupLevel},
        wakeup_cause,
    },
    spi::master::{Config as SpiConfig, Spi},
    time::Rate,
    timer::timg::TimerGroup,
};
use esp_println::println;
use static_cell::ConstStaticCell;
use x3_core::app::{self, App, Status};
use x3_core::board::{self, BYTES, Panel};
use x3_core::epd::{Epd, Mode};

esp_bootloader_esp_idf::esp_app_desc!();
static FRAMES: ConstStaticCell<[[u8; BYTES]; 2]> = ConstStaticCell::new([[0; BYTES]; 2]); // zero-init keeps it in .bss, not flash
#[cfg(feature = "radio")]
static NET: static_cell::StaticCell<embassy_net::StackResources<4>> =
    static_cell::StaticCell::new();

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("panic {}", info);
    loop {
        core::hint::spin_loop()
    }
}

pub struct Ui<'a> {
    pub app: App<'a>,
    epd: Option<Epd>,
    bus: display::EspBus<'a>,
    i2c: I2c<'a, Async>,
    pub status: Status,
    last_input: Instant,
    http_seen: bool,
}
pub type Shared<'a> = Mutex<NoopRawMutex, Ui<'a>>;

impl Ui<'_> {
    pub fn touch(&mut self) {
        self.last_input = Instant::now();
    }
    pub async fn refresh(&mut self, mode: Mode, what: &str) {
        let t = Instant::now();
        let result = match &mut self.epd {
            Some(e) => e.display(&mut self.bus, self.app.current(), mode).await,
            None => Ok(()), // unknown controller: keep running headless
        };
        let us = t.elapsed().as_micros() as u32;
        let ms = us / 1000;
        if self.epd.is_some() {
            bench::metric("refresh", app::mode_name(mode), us);
        }
        self.status.last_refresh = app::mode_name(mode);
        self.status.last_refresh_ms = ms;
        println!(
            "[refresh] {} {} {} ms {:?}",
            what,
            app::mode_name(mode),
            ms,
            result
        );
    }
    pub fn note_http(&mut self) {
        if !self.http_seen {
            self.http_seen = true;
            bench::sample("after_http");
        }
    }
    pub async fn status_json(&mut self, out: &mut impl core::fmt::Write) {
        let (soc, ma, temp) = sensors::sample(&mut self.i2c).await;
        self.status.battery_soc = soc;
        self.status.battery_ma = ma;
        self.status.temp_c = temp;
        self.status.free_heap = esp_alloc::HEAP.free();
        self.status.min_free_heap = bench::heap_min();
        self.status.uptime_ms = Instant::now().as_millis();
        let _ = self.status.write_json(out);
    }
}

#[esp_rtos::main]
async fn main(_spawner: embassy_executor::Spawner) {
    bench::paint_stack();
    #[cfg(feature = "qemu")]
    println!("[qemu] entered main");
    let mut p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::_160MHz));
    #[cfg(feature = "rtc-dbias")]
    radio_fix::rtc_dbias();
    // boot_first_frame start (app_main entry on the ESP-IDF build). Read after esp_hal::init: before it, SYSTIMER
    // returned a value above the later reading and the device logged 4291230 ms (2026-12-02).
    let boot_us = bench::us();
    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 64 * 1024);
    // 72 KB: the first device HTTP request (2026-12-02) crashed with request bytes in the trap registers at 84 KB
    // (stack ~11 KB); 78 KB of 148 KB heap was still free with WiFi and BLE up, so the stack gets 12 KB more.
    esp_alloc::heap_allocator!(size: 72 * 1024);
    #[cfg(feature = "qemu")]
    println!("[qemu] heaps registered");
    bench::sample("boot"); // before the scheduler, so QEMU reaches it too
    esp_rtos::start(
        TimerGroup::new(p.TIMG0).timer0,
        SoftwareInterruptControl::new(p.SW_INTERRUPT).software_interrupt0,
    );
    #[cfg(feature = "qemu")]
    println!("[qemu] rtos started");
    p.GPIO3.rtcio_pad_hold(false); // esp-hal 1.1 keeps the deep-sleep wake pad's hold through the wake
    let power = Input::new(
        p.GPIO3.reborrow(),
        InputConfig::default().with_pull(Pull::Up),
    );
    println!(
        "X3 bake-off c-rust-esphal; GPIO3 wake {}",
        matches!(wakeup_cause(), esp_hal::system::SleepSource::Gpio) // GPIO3 is the only GPIO wake source armed
    );
    let _sd_power = Output::new(p.GPIO13, Level::Low, OutputConfig::default());
    let _sd_cs = Output::new(p.GPIO12, Level::High, OutputConfig::default());
    let mut cs = Output::new(p.GPIO21, Level::High, OutputConfig::default());
    let mut dc = Output::new(p.GPIO4, Level::High, OutputConfig::default());
    let mut rst = Output::new(p.GPIO5, Level::High, OutputConfig::default());
    let busy = Input::new(p.GPIO6, InputConfig::default());
    let id = display::probe(
        &mut Output::new(p.GPIO8.reborrow(), Level::Low, OutputConfig::default()),
        &mut Flex::new(p.GPIO10.reborrow()),
        &mut cs,
        &mut dc,
        &mut rst,
        &busy,
    );
    let panel = board::panel(id[2]);
    let panel_name = match panel {
        Panel::Uc8253Assumed => "UC8253",
        Panel::Uc8279d => "UC8279d",
        Panel::Unknown => "unknown",
    };
    println!("VER {:02x?} -> {}", id, panel_name);
    let spi = Spi::new(
        p.SPI2,
        SpiConfig::default().with_frequency(Rate::from_mhz(10)),
    )
    .unwrap()
    .with_sck(p.GPIO8)
    .with_mosi(p.GPIO10);
    let mut i2c = I2c::new(
        p.I2C0,
        I2cConfig::default().with_frequency(Rate::from_khz(400)),
    )
    .unwrap()
    .with_sda(p.GPIO20)
    .with_scl(p.GPIO0)
    .into_async();
    println!("[imu] QMI8658 accel raw {:?}", sensors::imu(&mut i2c).await);
    let [a, b] = FRAMES.take();
    a.fill(0xff);
    b.fill(0xff);
    let mut ui = Ui {
        app: App::new(a, b),
        epd: Epd::for_panel(&panel),
        bus: display::EspBus {
            spi,
            cs,
            dc,
            rst,
            busy,
        },
        i2c,
        status: Status {
            panel: panel_name,
            ..Default::default()
        },
        last_input: Instant::now(),
        http_seen: false,
    };
    if let Some(e) = &mut ui.epd {
        println!("[epd] begin {:?}", e.begin(&mut ui.bus).await);
    }
    let mode = ui.app.show_splash(
        "X3 bake-off: c-rust-esphal",
        panel_name,
        esp_alloc::HEAP.free(),
    );
    // application entry -> first framebuffer handed to the display driver
    ui.status.boot_to_first_frame_ms = ((bench::us() - boot_us) / 1000) as u32;
    bench::metric("boot_first_frame", "", (bench::us() - boot_us) as u32);
    ui.refresh(mode, "splash").await;
    bench::sample("after_display");
    let ui: Shared = Mutex::new(ui);

    #[cfg(feature = "radio")]
    let (controller, stack, runner) = {
        let (controller, iface) = radios::wifi(p.WIFI);
        let rng = esp_hal::rng::Rng::new();
        let seed = (rng.random() as u64) << 32 | rng.random() as u64;
        let (stack, runner) = embassy_net::new(
            iface,
            embassy_net::Config::dhcpv4(Default::default()),
            NET.init(embassy_net::StackResources::new()),
            seed,
        );
        (controller, stack, runner)
    };

    #[cfg(not(feature = "qemu"))]
    let (mut adc, mut front, mut side) = {
        let mut config = AdcConfig::new();
        let front = config.enable_pin(p.GPIO1, Attenuation::_11dB);
        let side = config.enable_pin(p.GPIO2, Attenuation::_11dB);
        (Adc::new(p.ADC1, config), front, side)
    };
    let input = async {
        let mut last = 0;
        loop {
            #[cfg(not(feature = "qemu"))]
            let mask = board::buttons(
                nb::block!(adc.read_oneshot(&mut front)).unwrap_or(4095),
                nb::block!(adc.read_oneshot(&mut side)).unwrap_or(4095),
                power.is_low(),
            );
            // QEMU: no SAR ADC model (the oneshot poll never ends) and GPIO3 reads low; as the ESP-IDF QEMU build.
            #[cfg(feature = "qemu")]
            let mask = 0;
            let mut u = ui.lock().await;
            if mask != last {
                u.touch();
                if let Some(button) = app::pressed(last, mask) {
                    let mode = u.app.on_button(button);
                    u.refresh(mode, "button").await;
                }
                last = mask;
            }
            if u.last_input.elapsed() >= Duration::from_millis(app::IDLE_SLEEP_MS) {
                break;
            }
            drop(u);
            Timer::after_millis(25).await;
        }
    };
    // Console input for `bench` lines: USB-Serial-JTAG on the X3, UART0 in Espressif QEMU.
    #[cfg(not(feature = "qemu"))]
    let (mut rx, _tx) = esp_hal::usb_serial_jtag::UsbSerialJtag::new(p.USB_DEVICE).split();
    #[cfg(not(feature = "qemu"))]
    let read = move |b: &mut [u8]| rx.read_byte().map(|c| b[0] = c).is_ok() as usize;
    #[cfg(feature = "qemu")]
    let mut rx = esp_hal::uart::UartRx::new(p.UART0, Default::default()).unwrap();
    #[cfg(feature = "qemu")]
    let read = move |b: &mut [u8]| rx.read_buffered(&mut b[..1]).unwrap_or(0);
    #[cfg(feature = "radio")]
    let radios = embassy_futures::join::join4(
        radios::wifi_run(controller, runner, stack),
        http::serve(stack, &ui),
        radios::ble(p.BT, &ui),
        bench::commands(read, &ui),
    );
    #[cfg(not(feature = "radio"))]
    let radios = bench::commands(read, &ui);
    // Dropping the radio futures releases both controllers before sleep.
    select(input, radios).await;
    let mut u = ui.lock().await;
    let u = &mut *u;
    if let Some(e) = &mut u.epd {
        println!("[epd] sleep {:?}", e.sleep(&mut u.bus).await);
    }
    while power.is_low() {
        Timer::after_millis(25).await;
    }
    drop(power);
    let wake_pins: &mut [(&mut dyn RtcPinWithResistors, WakeupLevel)] =
        &mut [(&mut p.GPIO3, WakeupLevel::Low)];
    let wake = RtcioWakeupSource::new(wake_pins);
    println!(
        "[sleep] idle {} ms, deep sleep, wake on GPIO3 low",
        app::IDLE_SLEEP_MS
    );
    bench::metric(
        "idle_to_sleep",
        "",
        u.last_input.elapsed().as_micros() as u32,
    );
    if bench::BENCH_IDLE.load(core::sync::atomic::Ordering::Relaxed) {
        bench::end("idle", "ok");
    }
    Rtc::new(p.LPWR).sleep_deep(&[&wake]);
}
