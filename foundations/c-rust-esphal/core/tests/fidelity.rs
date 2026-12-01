// Records the Rust drivers' SPI command/data stream and compares it with the stream the
// unmodified FreeInk C++ drivers produced on the host (fidelity/run.sh -> fidelity/expected).
use embassy_futures::block_on;
use x3_core::board::Panel;
use x3_core::board::{BYTES, HEIGHT, STRIDE, wire_rows};
use x3_core::epd::{Bus, Epd, Error, Mode, Plane};

#[derive(Default)]
struct Recorder {
    log: Vec<String>,
    pending: Vec<u8>,
}

impl Recorder {
    fn flush(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let line = if self.pending.len() <= 64 {
            let hex: Vec<String> = self.pending.iter().map(|b| format!("{b:02x}")).collect();
            format!("D {}", hex.join(" "))
        } else {
            let h = self
                .pending
                .iter()
                .fold(2166136261u32, |h, &b| (h ^ b as u32).wrapping_mul(16777619));
            format!("D n={} fnv={h:08x}", self.pending.len())
        };
        self.pending.clear();
        self.log.push(line);
    }
    fn event(&mut self, e: String) {
        self.flush();
        self.log.push(e);
    }
}

impl Bus for Recorder {
    fn cmd(&mut self, c: u8) -> Result<(), Error> {
        self.event(format!("C {c:02x}"));
        Ok(())
    }
    fn data(&mut self, d: &[u8]) -> Result<(), Error> {
        self.pending.extend_from_slice(d);
        Ok(())
    }
    fn plane(&mut self, c: u8, p: Plane) -> Result<(), Error> {
        self.cmd(c)?;
        match p {
            Plane::Fill(v) => self.pending.resize(self.pending.len() + HEIGHT * STRIDE, v),
            Plane::Frame(f) => wire_rows(f).for_each(|r| self.pending.extend_from_slice(r)),
        }
        Ok(())
    }
    async fn wait_busy(&mut self) -> Result<(), Error> {
        self.event("W".into());
        Ok(())
    }
    async fn delay_ms(&mut self, ms: u32) {
        self.event(format!("DELAY {ms}"));
    }
    async fn reset(&mut self) {
        self.event("RESET".into());
    }
}

fn transcript(panel: Panel) -> String {
    let mut a = Box::new([0u8; BYTES]);
    let mut b = Box::new([0u8; BYTES]);
    for i in 0..BYTES {
        a[i] = (i as u32 * 7) as u8;
        b[i] = !a[i] ^ (i >> 8) as u8;
    }
    let mut bus = Recorder::default();
    let mut epd = Epd::for_panel(&panel).unwrap();
    block_on(async {
        bus.event("# init".into());
        epd.begin(&mut bus).await.unwrap();
        for (frame, mode, tag) in [
            (&a, Mode::Full, "full"),
            (&a, Mode::Full, "full"),
            (&b, Mode::Fast, "fast"),
        ] {
            bus.event(format!("# {tag}"));
            epd.display(&mut bus, frame, mode).await.unwrap();
        }
        bus.event("# sleep".into());
        epd.sleep(&mut bus).await.unwrap();
    });
    bus.flush();
    bus.log.join("\n") + "\n"
}

fn compare(panel: Panel, expected: &str, name: &str) {
    let got = transcript(panel);
    std::fs::create_dir_all("../sim-out").unwrap();
    std::fs::write(format!("../sim-out/rust-{name}.txt"), &got).unwrap();
    for (i, (g, e)) in got.lines().zip(expected.lines()).enumerate() {
        assert_eq!(
            g,
            e,
            "{name}: first difference at transcript line {}",
            i + 1
        );
    }
    assert_eq!(
        got.lines().count(),
        expected.lines().count(),
        "{name}: length differs"
    );
}

#[test]
fn uc8253_matches_freeink() {
    compare(
        Panel::Uc8253Assumed,
        include_str!("../../fidelity/expected/uc8253.txt"),
        "uc8253",
    );
}

#[test]
fn uc8279_matches_freeink() {
    compare(
        Panel::Uc8279d,
        include_str!("../../fidelity/expected/uc8279.txt"),
        "uc8279",
    );
}
