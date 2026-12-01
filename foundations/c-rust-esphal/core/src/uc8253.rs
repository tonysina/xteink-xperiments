// UC8253 X3 B/W path, ported from FreeInk SDK 57cd928 Uc8253X3Driver.cpp (begin, display,
// deepSleep; grayscale and resync omitted). MIT, see LICENSE and NOTICE.
use crate::board::BYTES;
use crate::epd::{Bus, Error, Mode, Plane};
use crate::luts;

const WINDOW: [u8; 9] = [0, 0, 0x03, 0x17, 0, 0, 0x02, 0x0f, 1]; // 792x528

pub struct Uc8253 {
    screen_on: bool,
    red_synced: bool,
    initial_fulls: u8,
}

impl Uc8253 {
    pub const fn new() -> Self {
        Self {
            screen_on: false,
            red_synced: false,
            initial_fulls: 2,
        }
    }

    pub async fn begin<B: Bus>(&mut self, bus: &mut B) -> Result<(), Error> {
        bus.reset().await;
        self.red_synced = false;
        self.initial_fulls = 2;
        let init: &[(u8, &[u8])] = &[
            (0x00, &[0x3f, 0x0a]),
            (0x61, &[0x03, 0x18, 0x02, 0x58]),
            (0x65, &[0; 4]),
            (0x03, &[0x20]),
            (0x01, &[0x07, 0x17, 0x3f, 0x3f, 0x17]),
            (0x82, &[0x24]),
            (0x06, &[0x25, 0x25, 0x3c, 0x37]),
            (0x30, &[0x09]),
            (0xe1, &[0x02]),
        ];
        for &(c, d) in init {
            bus.cmd_data(c, d)?;
        }
        // No auto RAM clear: both planes white so the first diff is against white.
        for c in [0x10, 0x13] {
            bus.plane(c, Plane::Fill(0xff))?;
            bus.cmd(0x11)?;
        }
        self.screen_on = false;
        Ok(())
    }

    fn bank<B: Bus>(bus: &mut B, cdi: u8, rows: &[[u8; 42]; 5]) -> Result<(), Error> {
        bus.cmd_data(0x50, &[cdi, 0x07])?;
        for (i, row) in rows.iter().enumerate() {
            bus.cmd_data(0x20 + i as u8, row)?;
        }
        Ok(())
    }

    async fn trigger<B: Bus>(&mut self, bus: &mut B, turn_off: bool) -> Result<(), Error> {
        // PON only when rails are down: a redundant PON gives no BUSY edge.
        if !self.screen_on {
            bus.cmd(0x04)?;
            bus.wait_busy().await?;
            self.screen_on = true;
        }
        bus.cmd(0x12)?;
        bus.wait_busy().await?;
        if turn_off {
            bus.cmd(0x02)?;
            bus.wait_busy().await?;
            self.screen_on = false;
        }
        Ok(())
    }

    pub async fn display<B: Bus>(
        &mut self,
        bus: &mut B,
        fb: &[u8; BYTES],
        mut mode: Mode,
        turn_off: bool,
    ) -> Result<(), Error> {
        if !self.screen_on && !turn_off {
            mode = Mode::Half; // wake transition gets a stronger waveform
        }
        let fast = mode == Mode::Fast;
        let full = mode == Mode::Full || !self.red_synced || self.initial_fulls > 0;
        if full {
            Self::bank(bus, 0x29, &luts::FULL)?;
            bus.plane(0x10, Plane::Fill(0xff))?;
            bus.cmd(0x11)?;
        } else if mode == Mode::Half {
            Self::bank(bus, 0xa9, &luts::HALF)?;
        } else {
            Self::bank(bus, 0x29, &luts::FAST)?;
        }
        bus.plane(0x13, Plane::Frame(fb))?;
        self.trigger(bus, turn_off).await?;
        if !fast {
            bus.delay_ms(200).await;
        }
        if full && self.initial_fulls == 1 {
            // One conditioning pass with the normal bank on the second boot full.
            Self::bank(bus, 0xa9, &luts::NORMAL)?;
            bus.cmd(0x91)?;
            bus.cmd_data(0x90, &WINDOW)?;
            bus.plane(0x13, Plane::Frame(fb))?;
            bus.cmd(0x92)?;
            self.trigger(bus, false).await?;
        }
        bus.plane(0x10, Plane::Frame(fb))?;
        bus.cmd(0x11)?;
        self.red_synced = true;
        if full {
            // First diff after a full garbles on X3: spend a no-op fast settle.
            Self::bank(bus, 0x29, &luts::FAST)?;
            bus.plane(0x13, Plane::Frame(fb))?;
            self.trigger(bus, turn_off).await?;
            bus.plane(0x10, Plane::Frame(fb))?;
            bus.cmd(0x11)?;
            self.initial_fulls = self.initial_fulls.saturating_sub(1);
        }
        Ok(())
    }

    pub async fn sleep<B: Bus>(&mut self, bus: &mut B) -> Result<(), Error> {
        if self.screen_on {
            bus.cmd(0x02)?;
            bus.wait_busy().await?;
            self.screen_on = false;
        }
        bus.cmd_data(0x07, &[0xa5])
    }
}
