use esp_idf_svc::hal::{
    delay::{Ets, FreeRtos},
    gpio::{AnyIOPin, Gpio10, Gpio8, Input, Level, Output, PinDriver, Pull},
    spi::{config, SpiDeviceDriver, SpiDriver, SPI2},
    task::block_on,
    units::Hertz,
};
use esp_idf_svc::sys::{self, EspError};
use x3_core::{
    app::{self, App},
    board::{self, Panel, HEIGHT, STRIDE},
    epd::{Bus, Epd, Error, Mode, Plane},
};

use crate::bench::{metric, uptime_ms, uptime_us};

pub struct Display {
    bus: EspBus,
    /// The SPI2 bus, shared with the SD card (CS 12, MISO 7).
    #[cfg(feature = "cap-sd")]
    pub spi_bus: &'static SpiDriver<'static>,
    epd: Option<Epd>,
    pub panel_name: &'static str,
}

impl Display {
    pub fn new(
        spi: SPI2<'static>,
        mut clk: Gpio8<'static>,
        mut sda: Gpio10<'static>,
        mut cs: PinDriver<'static, Output>,
        mut dc: PinDriver<'static, Output>,
        mut rst: PinDriver<'static, Output>,
        busy: PinDriver<'static, Input>,
        miso: Option<AnyIOPin<'static>>,
    ) -> Result<Self, EspError> {
        cs.set_high()?;
        dc.set_high()?;
        sys::esp!(unsafe { sys::gpio_hold_dis(rst.pin().into()) })?;

        let id = {
            // SPI takes the original pins after the temporary GPIO probe drivers drop.
            let clk = PinDriver::output(unsafe { clk.reborrow() })?;
            let sda = PinDriver::output(unsafe { sda.reborrow() })?;
            probe(clk, sda, &mut cs, &mut dc, &mut rst, &busy)?
        };
        let panel = board::panel(id[2]);
        let panel_name = match panel {
            Panel::Uc8253Assumed => "UC8253",
            Panel::Uc8279d => "UC8279d",
            Panel::Unknown => "unknown",
        };
        println!("VER {:02x?} -> {}", id, panel_name);

        let driver = config::DriverConfig::new();
        // SD sectors are 512 bytes; without DMA a transfer is at most 64 bytes.
        #[cfg(feature = "cap-sd")]
        let driver = driver.dma(esp_idf_svc::hal::spi::Dma::Auto(4096));
        // Leaked so the SD card can add its own device to the bus (cap-sd); it lives as long as the app.
        let spi_bus: &'static SpiDriver<'static> =
            Box::leak(Box::new(SpiDriver::new(spi, clk, sda, miso, &driver)?));
        let spi = SpiDeviceDriver::new(
            spi_bus,
            None::<AnyIOPin<'static>>,
            &config::Config::new()
                .baudrate(Hertz(10_000_000))
                .write_only(true),
        )?;
        let mut bus = EspBus {
            spi,
            cs,
            dc,
            rst,
            busy,
        };
        let mut epd = Epd::for_panel(&panel);
        if let Some(epd) = &mut epd {
            println!("[epd] begin {:?}", block_on(epd.begin(&mut bus)));
        }

        Ok(Self {
            bus,
            #[cfg(feature = "cap-sd")]
            spi_bus,
            epd,
            panel_name,
        })
    }

    pub fn sleep(&mut self) -> Result<(), Error> {
        match &mut self.epd {
            Some(epd) => block_on(epd.sleep(&mut self.bus)),
            None => Ok(()),
        }
    }

    pub fn refresh(&mut self, app: &App<'_>, mode: Mode, what: &str) -> (&'static str, u32) {
        let start = uptime_us();
        let result = match &mut self.epd {
            Some(epd) => block_on(epd.display(&mut self.bus, app.current(), mode)),
            None => Ok(()),
        };
        let elapsed = uptime_us() - start;
        let mode = app::mode_name(mode);
        if self.epd.is_some() {
            metric("refresh", mode, elapsed);
        }
        println!("[refresh] {what} {mode} {} ms {result:?}", elapsed / 1000);
        (mode, (elapsed / 1000) as u32)
    }
}

fn probe(
    mut clk: PinDriver<'_, Output>,
    mut sda: PinDriver<'_, Output>,
    cs: &mut PinDriver<'_, Output>,
    dc: &mut PinDriver<'_, Output>,
    rst: &mut PinDriver<'_, Output>,
    busy: &PinDriver<'_, Input>,
) -> Result<[u8; 3], EspError> {
    clk.set_low()?;
    for (level, ms) in [(Level::High, 10), (Level::Low, 50), (Level::High, 50)] {
        rst.set_level(level)?;
        FreeRtos::delay_ms(ms);
    }
    for _ in 0..300 {
        FreeRtos::delay_ms(1);
        if busy.is_high() {
            break;
        }
    }

    cs.set_low()?;
    dc.set_low()?;
    for bit in (0..8).rev() {
        sda.set_level(Level::from(0x70 & (1 << bit) != 0))?;
        Ets::delay_us(1);
        clk.set_high()?;
        Ets::delay_us(1);
        clk.set_low()?;
    }
    dc.set_high()?;
    Ets::delay_us(1);
    let sda = sda.try_into_input(Pull::Floating)?;
    Ets::delay_us(2);
    let mut ver = [0; 3];
    for byte in &mut ver {
        for _ in 0..8 {
            Ets::delay_us(1);
            clk.set_high()?;
            Ets::delay_us(1);
            *byte = (*byte << 1) | u8::from(sda.is_high());
            clk.set_low()?;
        }
        Ets::delay_us(1);
    }
    cs.set_high()?;
    Ok(ver)
}

struct EspBus {
    spi: SpiDeviceDriver<'static, &'static SpiDriver<'static>>,
    cs: PinDriver<'static, Output>,
    dc: PinDriver<'static, Output>,
    rst: PinDriver<'static, Output>,
    busy: PinDriver<'static, Input>,
}

impl EspBus {
    fn send(&mut self, data: &[u8]) -> Result<(), Error> {
        self.spi.write(data).map_err(|_| Error::Spi)
    }

    fn framed(
        &mut self,
        dc: Level,
        f: impl FnOnce(&mut Self) -> Result<(), Error>,
    ) -> Result<(), Error> {
        self.dc.set_level(dc).map_err(|_| Error::Spi)?;
        self.cs.set_low().map_err(|_| Error::Spi)?;
        let result = f(self);
        let cs = self.cs.set_high().map_err(|_| Error::Spi);
        let dc = self.dc.set_high().map_err(|_| Error::Spi);
        result.and(cs).and(dc)
    }
}

impl Bus for EspBus {
    fn cmd(&mut self, cmd: u8) -> Result<(), Error> {
        self.framed(Level::Low, |bus| bus.send(&[cmd]))
    }

    fn data(&mut self, data: &[u8]) -> Result<(), Error> {
        if data.is_empty() {
            return Ok(());
        }
        self.framed(Level::High, |bus| bus.send(data))
    }

    fn plane(&mut self, cmd: u8, plane: Plane<'_>) -> Result<(), Error> {
        self.cmd(cmd)?;
        self.framed(Level::High, |bus| match plane {
            Plane::Fill(value) => (0..HEIGHT).try_for_each(|_| bus.send(&[value; STRIDE])),
            Plane::Frame(frame) => board::wire_rows(frame).try_for_each(|row| bus.send(row)),
        })
    }

    async fn wait_busy(&mut self) -> Result<(), Error> {
        let start = uptime_ms();
        while self.busy.is_high() && uptime_ms() - start < 1_000 {
            FreeRtos::delay_ms(1);
        }
        while self.busy.is_low() {
            if uptime_ms() - start >= 30_000 {
                return Err(Error::BusyStuck);
            }
            FreeRtos::delay_ms(1);
        }
        Ok(())
    }

    async fn delay_ms(&mut self, ms: u32) {
        FreeRtos::delay_ms(ms);
    }

    async fn reset(&mut self) {
        for (level, ms) in [(Level::High, 10), (Level::Low, 10), (Level::High, 60)] {
            self.rst.set_level(level).expect("EPD reset GPIO");
            FreeRtos::delay_ms(ms);
        }
    }
}
