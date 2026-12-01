// UC8279d X3 B/W path, ported from FreeInk SDK 57cd928 Uc8279Driver.cpp (begin,
// displayStart+displayFinish, deepSleep; grayscale omitted). MIT, see LICENSE and NOTICE.
use crate::board::BYTES;
use crate::epd::{Bus, Error, Mode, Plane};
use crate::luts8279::{BW_DU, BW_GC, CDI_FIRST, CDI_LATER, INIT};

pub struct Uc8279 {
    screen_on: bool,
    first_refresh: bool,
    old_valid: bool,
    initial_fulls: u8,
}

impl Uc8279 {
    pub const fn new() -> Self {
        Self {
            screen_on: false,
            first_refresh: true,
            old_valid: false,
            initial_fulls: 2,
        }
    }

    pub async fn begin<B: Bus>(&mut self, bus: &mut B) -> Result<(), Error> {
        bus.reset().await;
        // Blank-MTP module: replay the whole register script (PSR, PTL window, rails, ...).
        let mut rest = &INIT[..];
        while let [c, n, tail @ ..] = rest {
            let (d, next) = tail.split_at(*n as usize);
            bus.cmd_data(*c, d)?;
            rest = next;
        }
        *self = Self::new();
        Ok(())
    }

    pub async fn display<B: Bus>(
        &mut self,
        bus: &mut B,
        fb: &[u8; BYTES],
        mode: Mode,
        turn_off: bool,
    ) -> Result<(), Error> {
        // GC and DU both diff against the real previous frame in DTM1; only the bank differs.
        let gc = mode != Mode::Fast || !self.old_valid || self.initial_fulls > 0;
        bus.cmd(0x91)?; // PTIN: the 792x528 window set by INIT
        if !self.old_valid {
            bus.plane(0x10, Plane::Fill(0xff))?;
            bus.cmd(0x11)?;
        }
        bus.plane(0x13, Plane::Frame(fb))?;
        bus.cmd(0x11)?;
        bus.cmd_data(
            0x50,
            &[if self.first_refresh {
                CDI_FIRST
            } else {
                CDI_LATER
            }],
        )?;
        for row in if gc { &BW_GC } else { &BW_DU } {
            bus.cmd_data(row[0], &row[1..])?;
        }
        if !self.screen_on {
            bus.cmd(0x04)?;
            bus.wait_busy().await?;
            self.screen_on = true;
        }
        bus.cmd(0x12)?;
        bus.wait_busy().await?;
        bus.cmd_data(0x50, &[CDI_LATER])?;
        // Sync DTM1 inside the window (before PTOUT) or the next DU diff misaligns.
        bus.plane(0x10, Plane::Frame(fb))?;
        bus.cmd(0x11)?;
        bus.cmd(0x92)?;
        self.old_valid = true;
        self.first_refresh = false;
        if gc {
            self.initial_fulls = self.initial_fulls.saturating_sub(1);
        }
        if turn_off {
            bus.cmd(0x02)?;
            bus.wait_busy().await?;
            self.screen_on = false;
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
