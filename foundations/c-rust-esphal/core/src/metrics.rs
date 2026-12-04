// Bench metrics shared by firmware and sim: the `@M` line format, the latest value per
// name+stage for GET /metrics, the `bench` command parser and the render scenario.
// Contract: foundations/specs/bench (metric line format, names, units).
use crate::app::App;
use core::fmt::{self, Write};

/// Unit of each contract metric name; None = not a contract metric.
pub fn unit(name: &str) -> Option<&'static str> {
    Some(match name {
        "heap_free" | "heap_min" | "heap_largest" | "stack_hwm" => "B",
        "render" => "us",
        "boot_first_frame" | "refresh" | "upload" | "http_latency" | "ble_write"
        | "wifi_connect" | "wifi_reconnect" | "idle_to_sleep" => "ms",
        _ => return None,
    })
}

#[derive(Clone, Copy)]
struct Entry {
    name: &'static str,
    stage: &'static str,
    v: u32,
    t_ms: u32,
}

/// Latest value of each name+stage.
#[derive(Clone, Copy)]
pub struct Metrics<const N: usize = 32> {
    build: &'static str,
    env: &'static str,
    items: [Option<Entry>; N],
}

impl Metrics {
    pub const fn new(build: &'static str, env: &'static str) -> Self {
        Self::with_capacity(build, env)
    }
}

impl<const N: usize> Metrics<N> {
    pub const fn with_capacity(build: &'static str, env: &'static str) -> Self {
        Self {
            build,
            env,
            items: [None; N],
        }
    }

    /// Store `v` as the latest name+stage and write one `@M` line (no newline) to `out`.
    /// `v` is in the metric's unit, except "ms" metrics: they take microseconds and print as
    /// fractional ms (`836` -> `0.836`). shortcut: u32 us caps at 71 min; widen if a metric can be longer.
    pub fn emit(
        &mut self,
        out: &mut impl Write,
        name: &'static str,
        stage: &'static str,
        v: u32,
        t_ms: u32,
    ) -> fmt::Result {
        let e = Entry {
            name,
            stage,
            v,
            t_ms,
        };
        let same = |s: &Option<Entry>| matches!(s, Some(x) if x.name == name && x.stage == stage);
        // A full table drops the new key from /metrics; the line is still printed.
        if let Some(slot) = match self.items.iter().position(same) {
            Some(i) => Some(i),
            None => self.items.iter().position(Option::is_none),
        } {
            self.items[slot] = Some(e);
        }
        out.write_str("@M ")?;
        self.entry(out, &e)
    }

    fn entry(&self, out: &mut impl Write, e: &Entry) -> fmt::Result {
        write!(out, "{{\"m\":\"{}\",\"v\":", e.name)?;
        let u = unit(e.name).unwrap_or("?");
        if u == "ms" {
            write!(out, "{}.{:03}", e.v / 1000, e.v % 1000)?;
        } else {
            write!(out, "{}", e.v)?;
        }
        write!(
            out,
            ",\"u\":\"{}\",\"stage\":\"{}\",\"t_ms\":{},\"env\":\"{}\",\"build\":\"{}\"}}",
            u, e.stage, e.t_ms, self.env, self.build
        )
    }

    /// GET /metrics body.
    pub fn write_json(&self, out: &mut impl Write) -> fmt::Result {
        write!(
            out,
            "{{\"build\":\"{}\",\"env\":\"{}\",\"metrics\":[",
            self.build, self.env
        )?;
        for (i, e) in self.items.iter().flatten().enumerate() {
            if i > 0 {
                out.write_char(',')?;
            }
            self.entry(out, e)?;
        }
        out.write_str("]}")
    }
}

#[derive(Debug, PartialEq)]
pub enum Bench {
    Render(u32),
    WifiDrop,
    Idle,
    Snapshot,
}

impl Bench {
    pub fn name(&self) -> &'static str {
        match self {
            Bench::Render(_) => "render",
            Bench::WifiDrop => "wifi-drop",
            Bench::Idle => "idle",
            Bench::Snapshot => "snapshot",
        }
    }
}

/// Parse a serial/stdin line `bench <scenario> [arg]`. Err = a bench line we cannot run.
pub fn parse_bench(line: &str) -> Option<Result<Bench, ()>> {
    let mut w = line.split_whitespace();
    if w.next() != Some("bench") {
        return None;
    }
    Some(match (w.next(), w.next()) {
        (Some("render"), Some(n)) => n.parse().map(Bench::Render).map_err(|_| ()),
        (Some("wifi-drop"), None) => Ok(Bench::WifiDrop),
        (Some("idle"), None) => Ok(Bench::Idle),
        (Some("snapshot"), None) => Ok(Bench::Snapshot),
        _ => Err(()),
    })
}

/// Contract section 5 render-text workload (same string in the ESP-IDF build).
pub const RENDER_TEXT: &str = "The quick brown fox jumps over the lazy dog 0123456789";

/// `bench render N`: text, invert, splash N times each; `emit(stage, us)` per call. No panel I/O.
/// Leaves the drawn splash as the current framebuffer (the panel is not refreshed).
pub fn bench_render(
    app: &mut App,
    n: u32,
    now_us: impl Fn() -> u64,
    mut emit: impl FnMut(&'static str, u32),
) {
    for _ in 0..n {
        let t = now_us();
        app.text_at(RENDER_TEXT, 0); // contract section 5: (0,0), 38 columns
        emit("text", (now_us() - t) as u32);
        let t = now_us();
        app.invert();
        emit("invert", (now_us() - t) as u32);
        let t = now_us();
        app.show_splash("bench", "render", 0);
        emit("splash", (now_us() - t) as u32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::string::String;

    #[test]
    fn line_format_and_latest() {
        let mut m = Metrics::new("rust", "sim");
        let mut s = String::new();
        m.emit(&mut s, "refresh", "fast", 12_045, 3400).unwrap();
        assert_eq!(
            s,
            r#"@M {"m":"refresh","v":12.045,"u":"ms","stage":"fast","t_ms":3400,"env":"sim","build":"rust"}"#
        );
        m.emit(&mut String::new(), "refresh", "fast", 7, 3500)
            .unwrap();
        m.emit(&mut String::new(), "render", "text", 900, 3600)
            .unwrap();
        let mut j = String::new();
        m.write_json(&mut j).unwrap();
        assert_eq!(
            j,
            r#"{"build":"rust","env":"sim","metrics":[{"m":"refresh","v":0.007,"u":"ms","stage":"fast","t_ms":3500,"env":"sim","build":"rust"},{"m":"render","v":900,"u":"us","stage":"text","t_ms":3600,"env":"sim","build":"rust"}]}"#
        );
        for i in 0..40 {
            // table full: no panic, line still written
            m.emit(
                &mut String::new(),
                "heap_free",
                ["a", "b", "c", "d", "e"][i % 5],
                i as u32,
                0,
            )
            .unwrap();
        }
    }

    #[test]
    fn extended_capacity_keeps_extra_task_stages() {
        let mut metrics = Metrics::<33>::with_capacity("rust", "device");
        for task in 0..33 {
            let name = std::boxed::Box::leak(std::format!("task-{task}").into_boxed_str());
            metrics
                .emit(&mut String::new(), "stack_hwm", name, 128, 0)
                .unwrap();
        }
        let mut json = String::new();
        metrics.write_json(&mut json).unwrap();
        assert!(json.contains(r#""stage":"task-32""#));
    }

    #[test]
    fn bench_parse() {
        assert_eq!(parse_bench("btn back"), None);
        assert_eq!(parse_bench("bench render 5"), Some(Ok(Bench::Render(5))));
        assert_eq!(parse_bench(" bench wifi-drop\r"), Some(Ok(Bench::WifiDrop)));
        assert_eq!(parse_bench("bench idle"), Some(Ok(Bench::Idle)));
        assert_eq!(parse_bench("bench render x"), Some(Err(())));
        assert_eq!(parse_bench("bench snapshot"), Some(Ok(Bench::Snapshot)));
        assert_eq!(parse_bench("bench uploads 3"), Some(Err(())));
    }
}
