// App layer shared by firmware and host simulator: two framebuffers, button actions,
// upload validation, text drawing and the /status JSON. 1 bit = white.
use crate::board::{BYTES, STRIDE};
use crate::epd::Mode;
use core::fmt::{self, Write};
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_10X20},
    pixelcolor::BinaryColor,
    prelude::*,
    text::{Baseline, Text},
};

pub const WIDTH: usize = STRIDE * 8;
pub const IDLE_SLEEP_MS: u64 = 5 * 60 * 1000;
const SCALE: i32 = 2;
const MARGIN: i32 = 16;
pub const TEXT_COLS: usize = (WIDTH - 2 * MARGIN as usize) / (10 * SCALE as usize);
pub const MAX_TEXT: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Button {
    Back,
    Confirm,
    Left,
    Right,
}

/// Lowest newly pressed bit of the board mask (back, confirm, left, right, up, down, power).
pub fn pressed(prev: u8, now: u8) -> Option<Button> {
    let new = now & !prev;
    [Button::Back, Button::Confirm, Button::Left, Button::Right]
        .into_iter()
        .enumerate()
        .find(|(i, _)| new & (1 << i) != 0)
        .map(|(_, b)| b)
}

pub fn check_upload(len: usize) -> Result<(), ()> {
    if len == BYTES { Ok(()) } else { Err(()) }
}

pub struct App<'a> {
    frames: [&'a mut [u8; BYTES]; 2],
    cur: usize,
    back_bad: bool, // back buffer holds a broken-off upload: never shown or swapped in
}

impl<'a> App<'a> {
    pub fn new(a: &'a mut [u8; BYTES], b: &'a mut [u8; BYTES]) -> Self {
        Self {
            frames: [a, b],
            cur: 0,
            back_bad: false,
        }
    }
    pub fn current(&self) -> &[u8; BYTES] {
        self.frames[self.cur]
    }
    /// Buffer for the next image; `show_back` makes it current and keeps the old one as previous.
    pub fn back(&mut self) -> &mut [u8; BYTES] {
        self.frames[self.cur ^ 1]
    }
    pub fn show_back(&mut self) {
        self.cur ^= 1;
        self.back_bad = false; // the back buffer is now the previous, complete image
    }
    /// An upload broke off mid-body: the back buffer is partial, so Left/Right keep the current image.
    pub fn back_failed(&mut self) {
        self.back_bad = true;
    }
    pub fn invert(&mut self) {
        self.frames[self.cur].iter_mut().for_each(|b| *b = !*b);
    }
    pub fn on_button(&mut self, b: Button) -> Mode {
        match b {
            Button::Confirm => Mode::Full,
            Button::Back => {
                self.invert();
                Mode::Fast
            }
            Button::Left | Button::Right => {
                if !self.back_bad {
                    self.show_back();
                }
                Mode::Fast
            }
        }
    }
    /// Boot splash: build name, panel type, free heap.
    pub fn show_splash(&mut self, build: &str, panel: &str, free_heap: usize) -> Mode {
        let mut b = Buf::<160>::new();
        let _ = write!(b, "{build}\npanel: {panel}\nfree heap: {free_heap} B");
        self.show_text(b.as_str());
        Mode::Full
    }
    /// Draw wrapped text on a white page into the back buffer and show it.
    pub fn show_text(&mut self, text: &str) -> Mode {
        self.text_at(text, MARGIN / SCALE)
    }
    /// `show_text` with the first glyph at (o, o) in unscaled font pixels; the bench contract uses 0.
    pub fn text_at(&mut self, text: &str, o: i32) -> Mode {
        let fb = &mut *self.frames[self.cur ^ 1];
        fb.fill(0xff);
        let style = MonoTextStyle::new(&FONT_10X20, BinaryColor::On);
        for (i, line) in wrap(text, TEXT_COLS).enumerate() {
            let y = o + i as i32 * GH as i32;
            if (y + GH as i32) * SCALE > (BYTES / STRIDE) as i32 {
                break;
            }
            if o < 0 || o as usize + line.chars().count() * GW > WIDTH / SCALE as usize {
                // Clipped line: embedded-graphics draws it pixel by pixel.
                let _ = Text::with_baseline(line, Point::new(o, y), style, Baseline::Top)
                    .draw(&mut Canvas(fb));
                continue;
            }
            for (k, c) in line.chars().enumerate() {
                let g = FONT_10X20.glyph_mapping.index(c);
                let x = (o as usize + k * GW) * SCALE as usize;
                for r in 0..GH {
                    let bits = glyph_row(g, r);
                    // 10 glyph bits -> 20 framebuffer bits (2x wide), leftmost pixel at bit 31 - x % 8.
                    let v = spread(bits) << (12 - x % 8);
                    let row = (y as usize + r) * SCALE as usize * STRIDE + x / 8;
                    for (j, m) in v.to_be_bytes().into_iter().enumerate() {
                        if m != 0 {
                            fb[row + j] &= !m; // 0 = black
                            fb[row + STRIDE + j] &= !m;
                        }
                    }
                }
            }
        }
        self.show_back();
        Mode::Fast
    }
}

/// Greedy word wrap at `cols` characters; words longer than a line are split; '\n' breaks.
pub fn wrap(text: &str, cols: usize) -> impl Iterator<Item = &str> {
    let mut rest = text;
    core::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let limit = rest.char_indices().nth(cols).map_or(rest.len(), |(i, _)| i);
        let (line, next) = if let Some(nl) = rest[..limit].find('\n') {
            (&rest[..nl], &rest[nl + 1..])
        } else if limit == rest.len() {
            (rest, "")
        } else if let Some(sp) = rest[..=limit].rfind(' ') {
            (&rest[..sp], &rest[sp + 1..])
        } else {
            (&rest[..limit], &rest[limit..])
        };
        rest = next;
        Some(line)
    })
}

const GW: usize = 10; // FONT_10X20 cell
const GH: usize = 20;
/// embedded-graphics 0.8.2 `fonts/raw/ascii/font_10x20.raw` (the FONT_10X20 atlas, 160 x 120 px,
/// 1 bpp, MSB first), read in place from flash; fast_text_matches_embedded_graphics checks it.
static FONT_RAW: &[u8; 2400] = include_bytes!("font_10x20.raw");

/// Row `r` of glyph `g` (bit 9 = leftmost pixel). A 10-px cell starts at bit 0, 2, 4 or 6 of a
/// byte, so it always sits inside two bytes of the 20-byte atlas row.
fn glyph_row(g: usize, r: usize) -> u16 {
    let x = g % 16 * GW;
    let i = (g / 16 * GH + r) * 20 + x / 8;
    u16::from_be_bytes([FONT_RAW[i], FONT_RAW[i + 1]]) >> (6 - x % 8) & 0x3ff
}

/// Duplicate each of the low 16 bits (bit n -> bits 2n and 2n+1).
fn spread(b: u16) -> u32 {
    let mut x = b as u32;
    x = (x | x << 8) & 0x00ff_00ff;
    x = (x | x << 4) & 0x0f0f_0f0f;
    x = (x | x << 2) & 0x3333_3333;
    x = (x | x << 1) & 0x5555_5555;
    x | x << 1
}

/// 2x-scaled 1-bit canvas over a framebuffer; BinaryColor::On = black.
struct Canvas<'a>(&'a mut [u8; BYTES]);

impl OriginDimensions for Canvas<'_> {
    fn size(&self) -> Size {
        Size::new(
            (WIDTH as i32 / SCALE) as u32,
            ((BYTES / STRIDE) as i32 / SCALE) as u32,
        )
    }
}

impl DrawTarget for Canvas<'_> {
    type Color = BinaryColor;
    type Error = core::convert::Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<BinaryColor>>>(
        &mut self,
        pixels: I,
    ) -> Result<(), Self::Error> {
        let size = self.size();
        for Pixel(p, c) in pixels {
            if p.x < 0 || p.y < 0 || p.x >= size.width as i32 || p.y >= size.height as i32 {
                continue;
            }
            for dy in 0..SCALE {
                for dx in 0..SCALE {
                    let (x, y) = ((p.x * SCALE + dx) as usize, (p.y * SCALE + dy) as usize);
                    let (i, bit) = (y * STRIDE + x / 8, 0x80 >> (x % 8));
                    if c.is_on() {
                        self.0[i] &= !bit
                    } else {
                        self.0[i] |= bit
                    }
                }
            }
        }
        Ok(())
    }
}

/// Fixed-size text buffer for formatting without an allocator; truncates when full.
pub struct Buf<const N: usize> {
    b: [u8; N],
    n: usize,
}
impl<const N: usize> Buf<N> {
    pub const fn new() -> Self {
        Self { b: [0; N], n: 0 }
    }
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}
impl<const N: usize> Write for Buf<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        // shortcut: truncation may split a UTF-8 char and as_str() then returns ""; inputs here are ASCII.
        let take = s.len().min(N - self.n);
        self.b[self.n..self.n + take].copy_from_slice(&s.as_bytes()[..take]);
        self.n += take;
        if take < s.len() {
            Err(fmt::Error)
        } else {
            Ok(())
        }
    }
}

#[derive(Default, Clone)]
pub struct Status {
    pub free_heap: usize,
    pub min_free_heap: usize,
    pub uptime_ms: u64,
    pub battery_soc: Option<u16>,
    pub battery_ma: Option<i16>,
    pub temp_c: Option<f32>,
    pub panel: &'static str,
    pub last_refresh: &'static str,
    pub last_refresh_ms: u32,
    pub boot_to_first_frame_ms: u32,
}

struct Opt<T>(Option<T>);
impl<T: fmt::Display> fmt::Display for Opt<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.0 {
            Some(v) => write!(f, "{v}"),
            None => f.write_str("null"),
        }
    }
}

impl Status {
    pub fn write_json(&self, w: &mut impl Write) -> fmt::Result {
        write!(
            w,
            "{{\"free_heap\":{},\"min_free_heap\":{},\"uptime_ms\":{},\"battery_soc\":{},\"battery_ma\":{},\
             \"temp_c\":{},\"panel\":\"{}\",\"last_refresh\":{{\"kind\":\"{}\",\"ms\":{}}},\"boot_to_first_frame_ms\":{}}}",
            self.free_heap,
            self.min_free_heap,
            self.uptime_ms,
            Opt(self.battery_soc),
            Opt(self.battery_ma),
            Opt(self.temp_c),
            self.panel,
            self.last_refresh,
            self.last_refresh_ms,
            self.boot_to_first_frame_ms
        )
    }
}

pub fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Full => "full",
        Mode::Half => "half",
        Mode::Fast => "fast",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{boxed::Box, string::String, vec::Vec};

    fn app() -> App<'static> {
        App::new(
            Box::leak(Box::new([0xff; BYTES])),
            Box::leak(Box::new([0; BYTES])),
        )
    }

    #[test]
    fn upload_validation() {
        assert!(check_upload(52_272).is_ok());
        for bad in [0, 1, 52_271, 52_273, 100_000] {
            assert!(check_upload(bad).is_err());
        }
    }

    #[test]
    fn invert_and_swap() {
        let mut a = app();
        assert_eq!(a.on_button(Button::Back), Mode::Fast);
        assert!(a.current().iter().all(|&b| b == 0));
        assert_eq!(a.on_button(Button::Left), Mode::Fast); // previous buffer (all 0 too)
        a.back()[0] = 0x55;
        a.show_back();
        assert_eq!(a.current()[0], 0x55);
        a.on_button(Button::Right);
        assert_eq!(a.current()[0], 0x00);
        a.on_button(Button::Right);
        assert_eq!(a.current()[0], 0x55);
        assert_eq!(a.on_button(Button::Confirm), Mode::Full);
        assert_eq!(a.current()[0], 0x55);
    }

    /// Issue #10: a broken-off upload is never shown; the next good upload clears the mark.
    #[test]
    fn failed_upload() {
        let mut a = app();
        a.back().fill(0xaa);
        a.show_back();
        a.back()[..BYTES / 2].fill(0x00); // half a body, then the client went away
        a.back_failed();
        assert_eq!(a.on_button(Button::Left), Mode::Fast);
        assert!(a.current().iter().all(|&b| b == 0xaa));
        a.on_button(Button::Right);
        assert!(a.current().iter().all(|&b| b == 0xaa));
        a.back().fill(0x55); // next good upload
        a.show_back();
        a.on_button(Button::Left); // swaps again: previous is the complete 0xaa image
        assert!(a.current().iter().all(|&b| b == 0xaa));
    }

    /// Writes the contract render-text frame as PBM P4 (1 = black), the ESP-IDF host sim format,
    /// for a byte compare with ab-hybrid/sim-out/unit/render-text.pbm.
    #[test]
    fn render_text_pbm() {
        let mut a = app();
        a.text_at(crate::metrics::RENDER_TEXT, 0);
        let fb = a.current();
        assert_eq!(fb[0] & 0xc0, 0xc0); // x 0-1 white (glyph column 0 is blank)
        assert!(fb[6 * STRIDE] & 0x20 == 0); // 'T' bar at y 6, x 2
        assert!(fb[100 * STRIDE..].iter().all(|&b| b == 0xff)); // two text lines end at y 80
        let mut pbm = std::format!("P4\n{} {}\n", WIDTH, BYTES / STRIDE).into_bytes();
        pbm.extend(fb.iter().map(|b| !b));
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../sim-out/unit");
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(std::format!("{dir}/render-text.pbm"), pbm).unwrap();
    }

    /// The glyph-row fast path draws exactly what embedded-graphics draws, for every glyph.
    #[test]
    fn fast_text_matches_embedded_graphics() {
        let all: String = (' '..='~').chain(['é', '→']).collect();
        for o in [0, 8, 3, 20] {
            // 20: lines past the right edge take the e-g path
            let mut a = app();
            a.text_at(&all, o);
            let mut want = Box::new([0xff; BYTES]);
            let style = MonoTextStyle::new(&FONT_10X20, BinaryColor::On);
            for (i, line) in wrap(&all, TEXT_COLS).enumerate() {
                let p = Point::new(o, o + i as i32 * 20);
                Text::with_baseline(line, p, style, Baseline::Top)
                    .draw(&mut Canvas(&mut want))
                    .unwrap();
            }
            assert!(a.current() == &*want, "offset {o}");
        }
    }

    #[test]
    fn text_layout() {
        assert_eq!(TEXT_COLS, 38);
        let v: Vec<&str> = wrap("hello world", 5).collect();
        assert_eq!(v, ["hello", "world"]);
        let v: Vec<&str> = wrap("abcdefghij", 4).collect();
        assert_eq!(v, ["abcd", "efgh", "ij"]);
        let v: Vec<&str> = wrap("a\nb c", 10).collect();
        assert_eq!(v, ["a", "b c"]);
        let long = "word ".repeat(40);
        assert_eq!(TEXT_COLS, 38); // bench contract section 5
        assert!(wrap(&long, TEXT_COLS).all(|l| l.chars().count() <= TEXT_COLS));
        let mut a = app();
        a.show_text("Hi");
        assert!(a.current().iter().any(|&b| b != 0xff), "glyphs drawn");
        assert!(a.current()[BYTES - 1] == 0xff, "bottom stays white");
        a.show_text("é→?"); // non-ASCII must not panic
    }

    #[test]
    fn button_decoding() {
        use crate::board::buttons;
        // ladder raw values -> mask -> action
        assert_eq!(pressed(0, buttons(3500, 4095, false)), Some(Button::Back));
        assert_eq!(
            pressed(0, buttons(2500, 4095, false)),
            Some(Button::Confirm)
        );
        assert_eq!(pressed(0, buttons(1500, 4095, false)), Some(Button::Left));
        assert_eq!(pressed(0, buttons(100, 4095, false)), Some(Button::Right));
        assert_eq!(pressed(0, buttons(4095, 500, false)), None); // down: no action
        assert_eq!(pressed(2, 2), None); // held, not a new press
    }

    #[test]
    fn status_json() {
        let mut s = String::new();
        Status {
            panel: "UC8253",
            last_refresh: "fast",
            temp_c: Some(21.5),
            ..Default::default()
        }
        .write_json(&mut s)
        .unwrap();
        assert!(
            s.contains("\"battery_soc\":null")
                && s.contains("\"temp_c\":21.5")
                && s.contains("\"last_refresh\":{\"kind\":\"fast\",\"ms\":0}")
                && s.starts_with('{')
        );
    }
}
