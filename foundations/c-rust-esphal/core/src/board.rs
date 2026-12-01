pub const STRIDE: usize = 792 / 8;
pub const HEIGHT: usize = 528;
pub const BYTES: usize = STRIDE * HEIGHT;

#[derive(Debug, PartialEq)]
pub enum Panel {
    Uc8253Assumed,
    Uc8279d,
    Unknown,
}

pub fn panel(id: u8) -> Panel {
    match id {
        0xff => Panel::Uc8253Assumed,
        0x66 => Panel::Uc8279d,
        _ => Panel::Unknown,
    }
}

pub fn wire_rows(frame: &[u8; BYTES]) -> impl Iterator<Item = &[u8]> {
    frame.rchunks_exact(STRIDE)
}

// Bit order matches FreeInk InputManager: back, confirm, left, right, up, down, power.
pub fn buttons(first: u16, second: u16, power: bool) -> u8 {
    let a = match first {
        0..=750 => 8,
        751..=2090 => 4,
        2091..=3100 => 2,
        3101..=3900 => 1,
        _ => 0,
    };
    let b = match second {
        0..=1120 => 32,
        1121..=3900 => 16,
        _ => 0,
    };
    a | b | ((power as u8) << 6)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;
    #[test]
    fn ladder_boundaries() {
        for (raw, mask) in [
            (0, 8),
            (750, 8),
            (751, 4),
            (2090, 4),
            (2091, 2),
            (3100, 2),
            (3101, 1),
            (3900, 1),
            (3901, 0),
            (4095, 0),
        ] {
            assert_eq!(buttons(raw, 4095, false), mask);
        }
        assert_eq!(buttons(4095, 1120, true), 96);
        assert_eq!(buttons(4095, 1121, false), 16);
        assert_eq!(buttons(3100, 3900, true), 82);
    }
    #[test]
    fn panel_selection_and_wire_geometry() {
        assert_eq!(panel(0x66), Panel::Uc8279d);
        assert_eq!(panel(0xff), Panel::Uc8253Assumed);
        assert_eq!(panel(0), Panel::Unknown);
        let mut frame = [0; BYTES];
        frame[BYTES - 99] = 3;
        let rows: Vec<_> = wire_rows(&frame).collect();
        assert_eq!(
            (rows.len(), rows[0].len(), rows[0][0], rows[527][0]),
            (528, 99, 3, 0)
        );
    }
}
