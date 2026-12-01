## Benchmark contract (shared by all bench workers; do not change it, report problems instead)

Goal: measure the ESP-IDF hybrid (`foundations/ab-hybrid/`) and the Rust build (`foundations/c-rust-esphal/`)
objectively, with the same workload, the same metrics and comparable settings. Environments: host simulator,
QEMU, and later a real X3 the user will provide. **Nothing is flashed to any device in this work.**

### Rules for every bench worker
- No flashing, erasing or connecting to any device. No commits. Stay in the directories your spec names.
- Do not touch `~/.platformio`. Use the toolchains already inside each build directory.
- Keep both builds' existing tests passing: ab-hybrid `make -C host test` and `bash host/e2e.sh`;
  Rust `cargo test -p x3-core`, `python3 sim/e2e.py`, `sh sim/e2e-hybrid.sh` (see each BAKEOFF.md for env setup).

### 1. Metric line format (serial/stdout, both builds, all environments)
One line per measurement, exactly:
`@M {"m":"<name>","v":<number>,"u":"<unit>","stage":"<stage>","t_ms":<ms since boot>,"env":"<sim|qemu|device>","build":"<idf|rust>"}`
JSON on one line, no spaces required, keys in this order. Anything else on the serial line is ignored by the runner.
`GET /metrics` returns `{"build":..,"env":..,"metrics":[<the latest value of each name+stage>]}`.

### 2. Metric names (units fixed)
| name | unit | meaning |
|---|---|---|
| `heap_free` | B | free bytes allocatable from the heap(s); Rust: sum over all esp-alloc regions |
| `heap_min` | B | lowest `heap_free` since boot |
| `heap_largest` | B | largest single allocatable block |
| `stack_hwm` | B | per task, smallest remaining stack ever; stage = task name |
| `boot_first_frame` | ms | from the application entry point (first statement of `app_main` on ESP-IDF, of `main` on Rust; the host sim's `main`) to the first framebuffer handed to the display driver, i.e. immediately before the first panel-refresh call. Excludes ROM and bootloader, no panel I/O. |
| `refresh` | ms | one panel refresh; stage = `full` or `fast` |
| `render` | us | time to draw a frame into the framebuffer (no panel I/O); stage = `text` / `invert` / `splash` |
| `upload` | ms | `POST /image` handler entry (request headers parsed; the ESP-IDF httpd cannot see the first byte) to the response sent. Excludes the panel refresh, which runs after the response in every environment. |
| `http_latency` | ms | `GET /status` request received to response sent |
| `ble_write` | ms | characteristic write received to text drawn into the framebuffer |
| `wifi_connect` | ms | STA start to IP acquired |
| `wifi_reconnect` | ms | disconnect to IP re-acquired |
| `idle_to_sleep` | ms | last activity to deep-sleep entry |
Stages for heap metrics: `boot`, `after_display`, `after_wifi`, `after_ble`, `after_http`, `scenario_end`.
If an environment cannot produce a metric (e.g. radios in QEMU), emit nothing for it. Never emit fake values
as metrics (the existing fake heap constant in the Rust sim must not appear as `heap_free`).

### 3. Bench command (both builds)
A serial / stdin line `bench <scenario> [arg]` starts a scenario inside the firmware or sim; the device prints
`@B start <scenario>` and `@B end <scenario> ok|fail <reason>`. Scenarios the firmware drives itself:
- `bench render N` : render text, invert, splash N times each, emit `render` per call (no panel I/O).
- `bench wifi-drop` : force a WiFi disconnect, then emit `wifi_reconnect`.
- `bench idle` : start the idle timer now with the configured timeout (sim may use `SIM_IDLE_MS`).
Scenarios the runner drives from outside (no bench command needed): `boot`, `uploads N` (N × POST /image,
emit `upload` each), `status N`, `ble <len> N` (device only).

### 4. Parity settings (both builds must match these, or document why they cannot)
| setting | value |
|---|---|
| CPU clock | 160 MHz |
| Optimization | size: ESP-IDF `CONFIG_COMPILER_OPTIMIZATION_SIZE`; Rust `opt-level = "s"`, `lto = "fat"`, `codegen-units = 1` |
| WiFi buffers | static RX 4, dynamic RX 16, dynamic TX 16, AMPDU TX off, RX block-ack window 4 (map to the closest esp-radio settings) |
| TCP | MSS 1436, receive window 5744, max 4 sockets for the HTTP server |
| BLE | roles: peripheral + broadcaster only (disable central/observer), 1 connection, preferred ATT MTU 247 |
| Framebuffers | exactly two × 52,272 B |
| Logging | info level, USB-Serial-JTAG |
| Library versions | all pinned (sdkconfig/IDF version; Cargo.lock) |
Each build writes `PARITY.md`: one row per setting with the exact config key/value used and any deviation.

### 5. Amendments (2026-12-01, coordinator decisions; both builds must follow)
- **Stage for metrics without defined stages** (`boot_first_frame`, `upload`, `http_latency`, `ble_write`, `wifi_connect`,
  `wifi_reconnect`, `idle_to_sleep`): `""` (empty string). The scenario name lives in the runner's run metadata, not the stage.
- **`bench snapshot`**: both builds implement it. It emits `heap_free`, `heap_min`, `heap_largest` with stage `scenario_end`
  and `stack_hwm` for every task, then `@B end snapshot ok`. The runner sends it at the end of every runner-driven scenario.
  (Replaces the Rust `bench render 0` workaround.)
- **Render workload must be identical**: `render text` draws the fixed string
  `The quick brown fox jumps over the lazy dog 0123456789` with the X11 misc-fixed 10x20 font (public domain; the same glyphs
  as embedded-graphics `FONT_10X20`) at 2x scale, word-wrapped at 38 columns, starting at (0,0) on a white frame.
  `render invert` inverts the whole 52,272-byte frame. `render splash` is excluded from cross-build comparison (different content).
- **Known, accepted deviations**: ESP-IDF has no LTO; the Rust HTTP server serves 1 connection at a time (RAM).
  HTTP metrics in QEMU exist only for ESP-IDF (open_eth); they are not compared across builds.
- **2026-12-01, issue #11: `boot_first_frame` and `upload` now start and end at the same points in both builds** (section 2
  meanings updated). `boot_first_frame`: application entry, not chip reset, because the ESP-IDF build has no reset-based clock
  (`esp_timer` starts during app startup) that is known to behave the same in QEMU as the Rust SYSTIMER, and no IDF QEMU run was
  possible here; the Rust firmware now subtracts its `main` entry reading. `upload`: start moves from the first byte (`sim`) to
  handler entry after headers parsed in both sims to match the devices, and the panel refresh moves after the response in all four
  places so it is no longer inside `upload` (it stays in `refresh`).
