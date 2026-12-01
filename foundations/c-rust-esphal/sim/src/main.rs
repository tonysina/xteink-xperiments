// Host simulator: the x3-core app layer with a fake display (PBM files), fake sensors,
// a real HTTP server on localhost, and stdin for BLE text and buttons.
//   usage: x3-sim [port]   (default 8080)
//   stdin lines: "ble <utf8, \\n = newline>", "btn back|confirm|left|right", "bench <scenario> [n]", "quit"
//   metrics: "@M {...}" lines on stdout and GET /metrics (env "sim"; no heap/stack/radio metrics on host)
//   env: X3_OUT (default sim-out), SIM_IDLE_MS (default 300000)
//   Conventions match ab-hybrid/host/e2e.sh so both sims run the same harness.
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use x3_core::app::{self, App, Button, Status};
use x3_core::board::BYTES;
use x3_core::epd::Mode;
use x3_core::metrics::{self, Bench, Metrics};

struct Sim {
    app: App<'static>,
    status: Status,
    frames: u32,
    out: String,
    boot: Instant,
    last_input: Instant,
    metrics: Metrics,
    bench_idle: bool,
}

impl Sim {
    fn metric(&mut self, name: &'static str, stage: &'static str, v: u32) {
        let t = self.boot.elapsed().as_millis() as u32;
        let mut line = String::new();
        let _ = self.metrics.emit(&mut line, name, stage, v, t);
        println!("{line}");
    }
    fn show(&mut self, mode: Mode, label: &str) {
        if self.frames == 0 {
            // reset -> first framebuffer handed to the (PBM) display driver
            let us = self.boot.elapsed().as_micros() as u32;
            self.metric("boot_first_frame", "", us);
        }
        let t = Instant::now();
        self.frames += 1;
        let path = format!(
            "{}/{:02}-{}-{}.pbm",
            self.out,
            self.frames,
            label,
            app::mode_name(mode)
        );
        // PBM P4: 1 = black, the inverse of our framebuffer.
        let mut pbm = format!("P4\n{} {}\n", app::WIDTH, BYTES * 8 / app::WIDTH).into_bytes();
        pbm.extend(self.app.current().iter().map(|b| !b));
        std::fs::write(&path, pbm).expect("write frame");
        let us = t.elapsed().as_micros() as u32;
        let ms = us / 1000;
        if self.frames == 1 {
            self.status.boot_to_first_frame_ms = self.boot.elapsed().as_millis() as u32;
            println!(
                "[instr] boot-to-first-frame {} ms (host-measured)",
                self.status.boot_to_first_frame_ms
            );
        }
        self.status.last_refresh = app::mode_name(mode);
        self.status.last_refresh_ms = ms;
        println!("[refresh] {} {} ms -> {path}", app::mode_name(mode), ms);
        self.metric("refresh", app::mode_name(mode), us);
    }
    fn touch(&mut self) {
        self.last_input = Instant::now();
    }
}

fn respond(s: &mut TcpStream, code: &str, body: &str) {
    let _ = write!(
        s,
        "HTTP/1.1 {code}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

fn handle(stream: TcpStream, sim: &Mutex<Sim>) -> std::io::Result<()> {
    let mut r = BufReader::new(stream.try_clone()?);
    let mut w = stream;
    let mut line = String::new();
    r.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let mut len = None;
    loop {
        let mut h = String::new();
        if r.read_line(&mut h)? == 0 || h.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                len = v.trim().parse::<usize>().ok();
            }
        }
    }
    let t = Instant::now(); // request headers received
    match (method, path) {
        ("POST", "/image") => {
            let Some(n) = len.filter(|&n| app::check_upload(n).is_ok()) else {
                // Drain a bounded body so the client sees the 400 instead of a reset.
                let _ = std::io::copy(
                    &mut r.by_ref().take(len.unwrap_or(0).min(256 * 1024) as u64),
                    &mut std::io::sink(),
                );
                respond(
                    &mut w,
                    "400 Bad Request",
                    "{\"error\":\"body must be 52272 bytes\"}",
                );
                return Ok(());
            };
            let mut s = sim.lock().unwrap();
            if r.read_exact(&mut s.app.back()[..n]).is_err() {
                s.app.back_failed();
                drop(s);
                respond(&mut w, "400 Bad Request", "{\"error\":\"short body\"}");
                return Ok(());
            }
            s.app.show_back();
            s.touch();
            respond(&mut w, "200 OK", "{\"ok\":true}");
            s.metric("upload", "", t.elapsed().as_micros() as u32); // response sent; the refresh is not part of upload
            s.show(Mode::Fast, "http-image");
        }
        ("GET", "/status") => {
            let mut s = sim.lock().unwrap();
            s.touch();
            s.status.uptime_ms = s.boot.elapsed().as_millis() as u64;
            let mut json = String::new();
            s.status.write_json(&mut json).unwrap();
            respond(&mut w, "200 OK", &json);
            s.metric("http_latency", "", t.elapsed().as_micros() as u32);
        }
        ("GET", "/metrics") => {
            let mut json = String::new();
            sim.lock().unwrap().metrics.write_json(&mut json).unwrap();
            respond(&mut w, "200 OK", &json);
        }
        _ => respond(&mut w, "404 Not Found", "{\"error\":\"not found\"}"),
    }
    Ok(())
}

fn main() {
    let boot = Instant::now(); // boot_first_frame start: application entry (app_main entry on both firmwares)
    let port = std::env::args().nth(1).unwrap_or("8080".into());
    let out = std::env::var("X3_OUT").unwrap_or("sim-out".into());
    let idle = Duration::from_millis(
        std::env::var("SIM_IDLE_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(app::IDLE_SLEEP_MS),
    );
    std::fs::create_dir_all(&out).expect("create output dir");
    let a = Box::leak(Box::new([0xff; BYTES]));
    let b = Box::leak(Box::new([0xff; BYTES]));
    // free_heap stays 0: the host has no esp-alloc heap to measure.
    let status = Status {
        battery_soc: Some(87),
        battery_ma: Some(-42),
        temp_c: Some(23.25),
        panel: "SIM-UC8253",
        ..Default::default()
    };
    let sim = Arc::new(Mutex::new(Sim {
        app: App::new(a, b),
        status,
        frames: 0,
        out,
        boot,
        last_input: boot,
        metrics: Metrics::new("rust", "sim"),
        bench_idle: false,
    }));
    {
        let mut s = sim.lock().unwrap();
        let mode = s
            .app
            .show_splash("X3 bake-off: c-rust-esphal (host sim)", "SIM-UC8253", 0);
        s.show(mode, "splash");
    }
    let listener = TcpListener::bind(format!("127.0.0.1:{port}")).expect("bind");
    println!("[wifi] sim: HTTP on http://127.0.0.1:{port}");
    let http = sim.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            if let Err(e) = handle(stream, &http) {
                println!("[http] {e}");
            }
        }
    });
    let input = sim.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let mut s = input.lock().unwrap();
            s.touch();
            let (cmd, arg) = line.split_once(' ').unwrap_or((line.as_str(), ""));
            match cmd {
                "ble" | "text" => {
                    let text = arg.replace("\\n", "\n");
                    // Same limit as the GATT characteristic (heapless::Vec<u8, 200>).
                    if text.len() > app::MAX_TEXT {
                        println!("[ble] write rejected: {} > {}", text.len(), app::MAX_TEXT);
                        continue;
                    }
                    let t = Instant::now(); // write received
                    let mode = s.app.show_text(&text);
                    s.metric("ble_write", "", t.elapsed().as_micros() as u32);
                    s.show(mode, "ble-text");
                }
                "btn" | "button" => {
                    let b = match arg {
                        "back" => Button::Back,
                        "confirm" => Button::Confirm,
                        "left" => Button::Left,
                        "right" => Button::Right,
                        _ => {
                            println!("[input] unknown button {arg}");
                            continue;
                        }
                    };
                    let mode = s.app.on_button(b);
                    s.show(mode, &format!("btn-{arg}"));
                }
                "bench" => match metrics::parse_bench(&line) {
                    Some(Ok(b)) => {
                        println!("@B start {}", b.name());
                        match b {
                            Bench::Render(n) => {
                                let start = Instant::now();
                                let mut us = Vec::new();
                                metrics::bench_render(
                                    &mut s.app,
                                    n,
                                    || start.elapsed().as_micros() as u64,
                                    |stage, v| us.push((stage, v)),
                                );
                                for (stage, v) in us {
                                    s.metric("render", stage, v);
                                }
                                println!("@B end render ok");
                            }
                            Bench::WifiDrop => println!("@B end wifi-drop fail no-wifi-in-sim"),
                            // No heap/stack in the sim (contract section 2: emit nothing).
                            Bench::Snapshot => println!("@B end snapshot ok"),
                            Bench::Idle => s.bench_idle = true, // timer restarted by touch() above
                        }
                    }
                    _ => println!(
                        "@B end {} fail unsupported",
                        arg.split(' ').next().unwrap_or("")
                    ),
                },
                "quit" => std::process::exit(0),
                _ => println!("[input] unknown command {line}"),
            }
        }
    });
    loop {
        std::thread::sleep(Duration::from_millis(50));
        let mut s = sim.lock().unwrap();
        if s.last_input.elapsed() >= idle {
            let us = s.last_input.elapsed().as_micros() as u32;
            s.metric("idle_to_sleep", "", us);
            if s.bench_idle {
                println!("@B end idle ok");
            }
            println!(
                "[sleep] idle {} ms: panel sleep, deep sleep (wake: power button)",
                idle.as_millis()
            );
            std::process::exit(0);
        }
    }
}
