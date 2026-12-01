// Panel bus abstraction, shaped like FreeInk's EpdBus so the drivers port line by line.
use crate::board::{BYTES, Panel};
use crate::{uc8253::Uc8253, uc8279::Uc8279};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    Full,
    Half,
    Fast,
}

#[derive(Debug)]
pub enum Error {
    Spi,
    BusyStuck,
}

pub enum Plane<'a> {
    Fill(u8),
    Frame(&'a [u8; BYTES]),
}

#[allow(async_fn_in_trait)]
pub trait Bus {
    fn cmd(&mut self, c: u8) -> Result<(), Error>;
    fn data(&mut self, d: &[u8]) -> Result<(), Error>;
    /// RAM write command, then the plane in one CS burst. Frames go bottom row first
    /// (FreeInk sendPlaneFlipped), fills row by row (fillPlane).
    fn plane(&mut self, c: u8, p: Plane) -> Result<(), Error>;
    /// X3 two-phase BUSY: wait up to 1 s for LOW, then up to 30 s for HIGH.
    async fn wait_busy(&mut self) -> Result<(), Error>;
    async fn delay_ms(&mut self, ms: u32);
    /// RST high 10 ms, low 10 ms, high 10 ms, then 50 ms settle (FreeInk reset(50)).
    async fn reset(&mut self);

    fn cmd_data(&mut self, c: u8, d: &[u8]) -> Result<(), Error> {
        self.cmd(c)?;
        self.data(d)
    }
}

pub enum Epd {
    Uc8253(Uc8253),
    Uc8279(Uc8279),
}

impl Epd {
    pub fn for_panel(p: &Panel) -> Option<Self> {
        match p {
            Panel::Uc8253Assumed => Some(Epd::Uc8253(Uc8253::new())),
            Panel::Uc8279d => Some(Epd::Uc8279(Uc8279::new())),
            Panel::Unknown => None,
        }
    }
    pub async fn begin<B: Bus>(&mut self, bus: &mut B) -> Result<(), Error> {
        match self {
            Epd::Uc8253(d) => d.begin(bus).await,
            Epd::Uc8279(d) => d.begin(bus).await,
        }
    }
    pub async fn display<B: Bus>(
        &mut self,
        bus: &mut B,
        fb: &[u8; BYTES],
        mode: Mode,
    ) -> Result<(), Error> {
        match self {
            Epd::Uc8253(d) => d.display(bus, fb, mode, false).await,
            Epd::Uc8279(d) => d.display(bus, fb, mode, false).await,
        }
    }
    pub async fn sleep<B: Bus>(&mut self, bus: &mut B) -> Result<(), Error> {
        match self {
            Epd::Uc8253(d) => d.sleep(bus).await,
            Epd::Uc8279(d) => d.sleep(bus).await,
        }
    }
}
