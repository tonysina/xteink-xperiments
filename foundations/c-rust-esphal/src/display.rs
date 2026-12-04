// X3 panel bus on esp-hal: VER probe (bit-banged) and the core::epd::Bus implementation.
use embassy_time::{Duration, Instant, Timer};
use embedded_hal::spi::SpiBus;
use esp_hal::{
    Blocking,
    delay::Delay,
    gpio::{Flex, Input, Level, Output, RtcPin},
    spi::master::Spi,
};
use x3_core::board::{STRIDE, wire_rows};
use x3_core::epd::{Bus, Error, Plane};

pub fn probe(
    clk: &mut Output,
    sda: &mut Flex,
    cs: &mut Output,
    dc: &mut Output,
    rst: &mut Output,
    busy: &Input,
) -> [u8; 3] {
    let delay = Delay::new();
    // esp-hal 1.1 Output has no set_pad_hold; rst is GPIO5 (main.rs), released after its Output config as before.
    unsafe { esp_hal::peripherals::GPIO5::steal() }.rtcio_pad_hold(false);
    rst.set_high();
    delay.delay_millis(10);
    rst.set_low();
    delay.delay_millis(50);
    rst.set_high();
    delay.delay_millis(50);
    for _ in 0..300 {
        delay.delay_millis(1);
        if busy.is_high() {
            break;
        }
    }
    cs.set_low();
    dc.set_low();
    sda.set_output_enable(true);
    for bit in (0..8).rev() {
        sda.set_level(Level::from((0x70 >> bit) & 1 != 0));
        delay.delay_micros(1);
        clk.set_high();
        delay.delay_micros(1);
        clk.set_low();
    }
    dc.set_high();
    delay.delay_micros(1);
    sda.set_output_enable(false);
    sda.apply_input_config(&Default::default());
    sda.set_input_enable(true);
    delay.delay_micros(2);
    let mut ver = [0; 3];
    for byte in &mut ver {
        for _ in 0..8 {
            delay.delay_micros(1);
            clk.set_high();
            delay.delay_micros(1);
            *byte = (*byte << 1) | u8::from(sda.is_high());
            clk.set_low();
        }
        delay.delay_micros(1);
    }
    cs.set_high();
    ver
}

pub struct EspBus<'a> {
    pub spi: Spi<'a, Blocking>,
    pub cs: Output<'a>,
    pub dc: Output<'a>,
    pub rst: Output<'a>,
    pub busy: Input<'a>,
}

impl EspBus<'_> {
    fn send(&mut self, data: &[u8]) -> Result<(), Error> {
        self.spi.write(data).map_err(|_| Error::Spi)?;
        self.spi.flush().map_err(|_| Error::Spi)
    }
    fn framed(
        &mut self,
        dc: bool,
        f: impl FnOnce(&mut Self) -> Result<(), Error>,
    ) -> Result<(), Error> {
        self.dc.set_level(Level::from(dc));
        self.cs.set_low();
        let r = f(self);
        self.cs.set_high();
        self.dc.set_high();
        r
    }
}

impl Bus for EspBus<'_> {
    fn cmd(&mut self, c: u8) -> Result<(), Error> {
        self.framed(false, |s| s.send(&[c]))
    }
    fn data(&mut self, d: &[u8]) -> Result<(), Error> {
        if d.is_empty() {
            return Ok(());
        }
        self.framed(true, |s| s.send(d))
    }
    fn plane(&mut self, c: u8, p: Plane) -> Result<(), Error> {
        self.cmd(c)?;
        self.framed(true, |s| match p {
            Plane::Fill(v) => (0..x3_core::board::HEIGHT).try_for_each(|_| s.send(&[v; STRIDE])),
            Plane::Frame(f) => wire_rows(f).try_for_each(|row| s.send(row)),
        })
    }
    async fn wait_busy(&mut self) -> Result<(), Error> {
        let start = Instant::now();
        // A missing LOW edge is tolerated (FreeInk X3TwoPhase); a stuck LOW is an error.
        while self.busy.is_high() && start.elapsed() < Duration::from_secs(1) {
            Timer::after_millis(1).await;
        }
        while self.busy.is_low() {
            if start.elapsed() >= Duration::from_secs(30) {
                return Err(Error::BusyStuck);
            }
            Timer::after_millis(1).await;
        }
        Ok(())
    }
    async fn delay_ms(&mut self, ms: u32) {
        Timer::after_millis(ms as u64).await;
    }
    async fn reset(&mut self) {
        for (level, ms) in [(Level::High, 10), (Level::Low, 10), (Level::High, 60)] {
            self.rst.set_level(level);
            Timer::after_millis(ms).await;
        }
    }
}
