# Bench readiness: Rust build (c-rust-esphal)

Date 2026-12-01. Scope: bench contract sections 1–4. Nothing was flashed or connected. Settings: `PARITY.md`. Evidence log: `checkpoints/bench-rust.md`.

## What is implemented per environment

The shared code is `core/src/metrics.rs`. It holds the `@M` line format, the latest value per name + stage for `GET /metrics`, the `bench` parser and the render scenario, and it has unit tests. The firmware glue is `src/bench.rs`. The sim glue is `sim/src/main.rs`.

| Metric | sim | qemu | device (build only) |
|---|---|---|---|
| `heap_free` / `heap_min` / `heap_largest` | not emitted (host has no esp-alloc heap; fake constant removed) | **observed** (patched QEMU), stages `boot`, `after_display`, `scenario_end` | yes, at all 6 stages |
| `stack_hwm` (stage `main`) | not emitted | **observed** with every heap sample | yes, with every heap sample |
| `boot_first_frame` | yes (host, ms) | **observed** (patched QEMU, ~640 ms) | yes, when the splash is handed to the driver |
| `refresh` `full`/`fast` | yes (PBM write, not a panel) | not emitted (no panel ID in QEMU; `[refresh] splash full 0 ms` logs only) | yes, only when a panel ID is known |
| `render` `text`/`invert`/`splash` | yes (host CPU) | **observed** (QEMU TCG time, not CPU time) | yes |
| `upload`, `http_latency` | yes (std TCP) | not emitted (no HTTP in the qemu build; contract section 5: IDF only) | yes (picoserve) |
| `ble_write` | yes (stdin `ble <text>` stands in for the GATT write) | not emitted (no BLE in the qemu build) | yes |
| `wifi_connect`, `wifi_reconnect` | not emitted (no radio) | not emitted (no WiFi in the qemu build) | yes |
| `idle_to_sleep` | yes (`SIM_IDLE_MS`) | not run (5 min idle; GPIO3 reads low in QEMU, so the release wait before sleep would not end) | yes |
| `GET /metrics` | yes | not available (no HTTP) | yes |
| `bench render N` / `idle` / `snapshot` | yes / yes / yes (`@B end snapshot ok`, no heap in sim) | **observed**: `render 20` and `snapshot` / `idle` not run | yes / yes |
| `bench wifi-drop` | `@B end wifi-drop fail no-wifi-in-sim` | `@B end wifi-drop fail no-wifi-in-qemu` | yes (`fail not-connected` when WiFi is down) |

QEMU rows are for the **patched** QEMU (`../qemu-rust/QEMU-FIX.md`); stock QEMU still stops inside `esp_rtos::start`. The qemu build has **no WiFi, BLE or HTTP code** (coordinator decision, as the ESP-IDF hybrid's QEMU build): they sit behind the default Cargo feature `radio` (optional `esp-radio`, `trouble-host`, `embassy-net`, `picoserve`, and `esp-rtos/esp-radio`), and `tools/qemu.sh` builds with `--no-default-features --features qemu`. The qemu build also skips the ADC buttons (button mask 0), as the ESP-IDF QEMU build does: QEMU has no SAR ADC model, so the oneshot poll never ends (PC 0x42015804 polls `APB_SARADC`), and GPIO3 reads low. The ESP-IDF QEMU build keeps HTTP through `open_eth`; the Rust build has no `open_eth` driver, so its HTTP metrics are not in QEMU (contract section 5 already excludes them from comparison).

The main-task `stack_hwm` is about 115 KB in the qemu build and about 9 KB in the device build: with no radio statics, the linker gives the stack the freed RAM. Do not compare it across environments.

I2C: every transaction in `src/sensors.rs` (QMI8658 IMU, BQ27220 fuel gauge, DS3231 RTC) has a 50 ms `embassy_time::with_timeout`. A timeout prints `[i2c] 0xNN timeout` and the reading is absent (`None`). This applies to every build, not only QEMU.

Heap stages on the device: `boot` (after the allocators are set up, before the scheduler), `after_display` (after the splash refresh), `after_wifi` (first IP), `after_ble` (advertising started), `after_http` (first `/image` or `/status` request), `scenario_end` (every `@B end`).

## Starting each environment

Common setup, from `foundations/c-rust-esphal/`:
```sh
export CARGO_HOME=$PWD/.toolchain RUSTUP_HOME=$PWD/.toolchain PATH=$PWD/.toolchain/bin:$PATH
```
**sim.** Commands go to stdin, `@M`/`@B` lines come out on stdout, and HTTP is on `127.0.0.1:<port>`:
```sh
cargo build --release --locked --offline -p x3-sim --target aarch64-apple-darwin
X3_OUT=sim-out/bench SIM_IDLE_MS=5000 target/aarch64-apple-darwin/release/x3-sim 18080
#   stdin: bench render N | bench snapshot | bench wifi-drop | bench idle | ble <text> | btn back|confirm|left|right | quit
#   curl --data-binary @img.bin http://127.0.0.1:18080/image ; curl .../status ; curl .../metrics
```
The sim exits after `SIM_IDLE_MS` with no stdin line or HTTP request. Keep it above the runner's gap between requests.

**qemu.** Use the patched QEMU (build it first, see `../qemu-rust/QEMU-FIX.md`):
```sh
(sleep 8; echo 'bench render 20'; sleep 4; echo 'bench snapshot'; sleep 30) | sh tools/qemu-patched.sh <secs>
```
It builds with `--no-default-features --features qemu` (no radios, console on UART0, `env:"qemu"`), writes `target/qemu/flash.bin`, runs for `<secs>` on `../qemu-rust/target/qemu-obj/qemu-system-riscv32` and logs to `target/qemu/serial.log`. Its stdin goes to UART0. `sh tools/qemu.sh <secs>` does the same on the stock QEMU (hangs in `esp_rtos::start`); both accept `QEMU=<binary>`.
**device** (later, the user's X3; flashing is out of scope here):
```sh
X3_WIFI_SSID=<ssid> X3_WIFI_PASS=<pass> cargo build --release --locked --offline
.toolchain/espflash/espflash save-image --chip esp32c3 --flash-size 16mb \
  target/riscv32imc-unknown-none-elf/release/x3-rust target/x3-rust.bin
```
The console is USB-Serial-JTAG (`/dev/cu.usbmodem*`; baud is ignored). `bench` lines go to the same port. The HTTP address is in the `[wifi] up, address <ip>` line.

## Observed metric lines

Patched QEMU, full `@M`/`@B` output of `(sleep 8; echo 'bench render 20'; sleep 4; echo 'bench snapshot'; sleep 2; echo 'bench wifi-drop'; sleep 30) | sh tools/qemu-patched.sh 25` (log `target/qemu/bench-serial.log`; render times are QEMU TCG time, not real CPU time):
```text
@M {"m":"heap_free","v":151548,"u":"B","stage":"boot","t_ms":36,"env":"qemu","build":"rust"}
@M {"m":"heap_min","v":151548,"u":"B","stage":"boot","t_ms":37,"env":"qemu","build":"rust"}
@M {"m":"heap_largest","v":86012,"u":"B","stage":"boot","t_ms":38,"env":"qemu","build":"rust"}
@M {"m":"stack_hwm","v":115424,"u":"B","stage":"main","t_ms":39,"env":"qemu","build":"rust"}
[qemu] rtos started
[i2c] 0x6b timeout
[i2c] 0x6a timeout
[imu] QMI8658 accel raw None
@M {"m":"boot_first_frame","v":637,"u":"ms","stage":"","t_ms":637,"env":"qemu","build":"rust"}
[refresh] splash full 0 ms Ok(())
@M {"m":"heap_free","v":151548,"u":"B","stage":"after_display","t_ms":639,"env":"qemu","build":"rust"}
@M {"m":"heap_min","v":151548,"u":"B","stage":"after_display","t_ms":640,"env":"qemu","build":"rust"}
@M {"m":"heap_largest","v":86012,"u":"B","stage":"after_display","t_ms":641,"env":"qemu","build":"rust"}
@M {"m":"stack_hwm","v":115280,"u":"B","stage":"main","t_ms":642,"env":"qemu","build":"rust"}
@B start render
@M {"m":"render","v":117709,"u":"us","stage":"text","t_ms":6787,"env":"qemu","build":"rust"}
@M {"m":"render","v":122,"u":"us","stage":"invert","t_ms":6788,"env":"qemu","build":"rust"}
@M {"m":"render","v":36617,"u":"us","stage":"splash","t_ms":6826,"env":"qemu","build":"rust"}
@M {"m":"render","v":87988,"u":"us","stage":"text","t_ms":6915,"env":"qemu","build":"rust"}
@M {"m":"render","v":70,"u":"us","stage":"invert","t_ms":6915,"env":"qemu","build":"rust"}
@M {"m":"render","v":36764,"u":"us","stage":"splash","t_ms":6953,"env":"qemu","build":"rust"}
@M {"m":"render","v":88457,"u":"us","stage":"text","t_ms":7042,"env":"qemu","build":"rust"}
@M {"m":"render","v":77,"u":"us","stage":"invert","t_ms":7043,"env":"qemu","build":"rust"}
@M {"m":"render","v":36653,"u":"us","stage":"splash","t_ms":7081,"env":"qemu","build":"rust"}
@M {"m":"render","v":88646,"u":"us","stage":"text","t_ms":7170,"env":"qemu","build":"rust"}
@M {"m":"render","v":70,"u":"us","stage":"invert","t_ms":7171,"env":"qemu","build":"rust"}
@M {"m":"render","v":36430,"u":"us","stage":"splash","t_ms":7208,"env":"qemu","build":"rust"}
@M {"m":"render","v":87816,"u":"us","stage":"text","t_ms":7296,"env":"qemu","build":"rust"}
@M {"m":"render","v":68,"u":"us","stage":"invert","t_ms":7297,"env":"qemu","build":"rust"}
@M {"m":"render","v":36535,"u":"us","stage":"splash","t_ms":7335,"env":"qemu","build":"rust"}
@M {"m":"render","v":88227,"u":"us","stage":"text","t_ms":7424,"env":"qemu","build":"rust"}
@M {"m":"render","v":68,"u":"us","stage":"invert","t_ms":7424,"env":"qemu","build":"rust"}
@M {"m":"render","v":37119,"u":"us","stage":"splash","t_ms":7462,"env":"qemu","build":"rust"}
@M {"m":"render","v":88320,"u":"us","stage":"text","t_ms":7552,"env":"qemu","build":"rust"}
@M {"m":"render","v":91,"u":"us","stage":"invert","t_ms":7553,"env":"qemu","build":"rust"}
@M {"m":"render","v":36511,"u":"us","stage":"splash","t_ms":7590,"env":"qemu","build":"rust"}
@M {"m":"render","v":89445,"u":"us","stage":"text","t_ms":7680,"env":"qemu","build":"rust"}
@M {"m":"render","v":68,"u":"us","stage":"invert","t_ms":7681,"env":"qemu","build":"rust"}
@M {"m":"render","v":36375,"u":"us","stage":"splash","t_ms":7718,"env":"qemu","build":"rust"}
@M {"m":"render","v":88057,"u":"us","stage":"text","t_ms":7807,"env":"qemu","build":"rust"}
@M {"m":"render","v":76,"u":"us","stage":"invert","t_ms":7808,"env":"qemu","build":"rust"}
@M {"m":"render","v":36647,"u":"us","stage":"splash","t_ms":7845,"env":"qemu","build":"rust"}
@M {"m":"render","v":88727,"u":"us","stage":"text","t_ms":7935,"env":"qemu","build":"rust"}
@M {"m":"render","v":97,"u":"us","stage":"invert","t_ms":7936,"env":"qemu","build":"rust"}
@M {"m":"render","v":36811,"u":"us","stage":"splash","t_ms":7973,"env":"qemu","build":"rust"}
@M {"m":"render","v":88514,"u":"us","stage":"text","t_ms":8063,"env":"qemu","build":"rust"}
@M {"m":"render","v":72,"u":"us","stage":"invert","t_ms":8064,"env":"qemu","build":"rust"}
@M {"m":"render","v":36748,"u":"us","stage":"splash","t_ms":8101,"env":"qemu","build":"rust"}
@M {"m":"render","v":88865,"u":"us","stage":"text","t_ms":8191,"env":"qemu","build":"rust"}
@M {"m":"render","v":69,"u":"us","stage":"invert","t_ms":8191,"env":"qemu","build":"rust"}
@M {"m":"render","v":36458,"u":"us","stage":"splash","t_ms":8229,"env":"qemu","build":"rust"}
@M {"m":"render","v":87902,"u":"us","stage":"text","t_ms":8317,"env":"qemu","build":"rust"}
@M {"m":"render","v":68,"u":"us","stage":"invert","t_ms":8318,"env":"qemu","build":"rust"}
@M {"m":"render","v":36394,"u":"us","stage":"splash","t_ms":8355,"env":"qemu","build":"rust"}
@M {"m":"render","v":87899,"u":"us","stage":"text","t_ms":8444,"env":"qemu","build":"rust"}
@M {"m":"render","v":68,"u":"us","stage":"invert","t_ms":8445,"env":"qemu","build":"rust"}
@M {"m":"render","v":36303,"u":"us","stage":"splash","t_ms":8482,"env":"qemu","build":"rust"}
@M {"m":"render","v":90458,"u":"us","stage":"text","t_ms":8573,"env":"qemu","build":"rust"}
@M {"m":"render","v":95,"u":"us","stage":"invert","t_ms":8574,"env":"qemu","build":"rust"}
@M {"m":"render","v":37426,"u":"us","stage":"splash","t_ms":8612,"env":"qemu","build":"rust"}
@M {"m":"render","v":90078,"u":"us","stage":"text","t_ms":8703,"env":"qemu","build":"rust"}
@M {"m":"render","v":70,"u":"us","stage":"invert","t_ms":8704,"env":"qemu","build":"rust"}
@M {"m":"render","v":36831,"u":"us","stage":"splash","t_ms":8742,"env":"qemu","build":"rust"}
@M {"m":"render","v":88455,"u":"us","stage":"text","t_ms":8831,"env":"qemu","build":"rust"}
@M {"m":"render","v":70,"u":"us","stage":"invert","t_ms":8832,"env":"qemu","build":"rust"}
@M {"m":"render","v":36784,"u":"us","stage":"splash","t_ms":8869,"env":"qemu","build":"rust"}
@M {"m":"render","v":90028,"u":"us","stage":"text","t_ms":8960,"env":"qemu","build":"rust"}
@M {"m":"render","v":93,"u":"us","stage":"invert","t_ms":8961,"env":"qemu","build":"rust"}
@M {"m":"render","v":37290,"u":"us","stage":"splash","t_ms":8999,"env":"qemu","build":"rust"}
@M {"m":"render","v":90242,"u":"us","stage":"text","t_ms":9090,"env":"qemu","build":"rust"}
@M {"m":"render","v":70,"u":"us","stage":"invert","t_ms":9091,"env":"qemu","build":"rust"}
@M {"m":"render","v":36724,"u":"us","stage":"splash","t_ms":9128,"env":"qemu","build":"rust"}
@M {"m":"render","v":88876,"u":"us","stage":"text","t_ms":9218,"env":"qemu","build":"rust"}
@M {"m":"render","v":70,"u":"us","stage":"invert","t_ms":9219,"env":"qemu","build":"rust"}
@M {"m":"render","v":37074,"u":"us","stage":"splash","t_ms":9257,"env":"qemu","build":"rust"}
@M {"m":"heap_free","v":151548,"u":"B","stage":"scenario_end","t_ms":9258,"env":"qemu","build":"rust"}
@M {"m":"heap_min","v":151548,"u":"B","stage":"scenario_end","t_ms":9258,"env":"qemu","build":"rust"}
@M {"m":"heap_largest","v":86012,"u":"B","stage":"scenario_end","t_ms":9259,"env":"qemu","build":"rust"}
@M {"m":"stack_hwm","v":115280,"u":"B","stage":"main","t_ms":9260,"env":"qemu","build":"rust"}
@B end render ok
@B start snapshot
@M {"m":"heap_free","v":151548,"u":"B","stage":"scenario_end","t_ms":10677,"env":"qemu","build":"rust"}
@M {"m":"heap_min","v":151548,"u":"B","stage":"scenario_end","t_ms":10679,"env":"qemu","build":"rust"}
@M {"m":"heap_largest","v":86012,"u":"B","stage":"scenario_end","t_ms":10684,"env":"qemu","build":"rust"}
@M {"m":"stack_hwm","v":115280,"u":"B","stage":"main","t_ms":10686,"env":"qemu","build":"rust"}
@B end snapshot ok
@B start wifi-drop
@M {"m":"heap_free","v":151548,"u":"B","stage":"scenario_end","t_ms":12682,"env":"qemu","build":"rust"}
@M {"m":"heap_min","v":151548,"u":"B","stage":"scenario_end","t_ms":12685,"env":"qemu","build":"rust"}
@M {"m":"heap_largest","v":86012,"u":"B","stage":"scenario_end","t_ms":12688,"env":"qemu","build":"rust"}
@M {"m":"stack_hwm","v":115280,"u":"B","stage":"main","t_ms":12691,"env":"qemu","build":"rust"}
@B end wifi-drop fail no-wifi-in-qemu
```
Sim, release build. Sequence: upload, status, `bench render 1`, `ble hi`, `bench wifi-drop`, `bench idle` (`SIM_IDLE_MS=1000`):
```text
@M {"m":"boot_first_frame","v":0,"u":"ms","stage":"","t_ms":0,"env":"sim","build":"rust"}
@M {"m":"refresh","v":0,"u":"ms","stage":"full","t_ms":0,"env":"sim","build":"rust"}
@M {"m":"refresh","v":1,"u":"ms","stage":"fast","t_ms":541,"env":"sim","build":"rust"}
@M {"m":"upload","v":1,"u":"ms","stage":"","t_ms":541,"env":"sim","build":"rust"}
@M {"m":"http_latency","v":0,"u":"ms","stage":"","t_ms":575,"env":"sim","build":"rust"}
@B start render
@M {"m":"render","v":71,"u":"us","stage":"text","t_ms":580,"env":"sim","build":"rust"}
@M {"m":"render","v":21,"u":"us","stage":"invert","t_ms":580,"env":"sim","build":"rust"}
@M {"m":"render","v":30,"u":"us","stage":"splash","t_ms":580,"env":"sim","build":"rust"}
@B end render ok
@M {"m":"ble_write","v":0,"u":"ms","stage":"","t_ms":580,"env":"sim","build":"rust"}
@B start wifi-drop
@B end wifi-drop fail no-wifi-in-sim
@B start idle
@M {"m":"idle_to_sleep","v":1051,"u":"ms","stage":"","t_ms":1632,"env":"sim","build":"rust"}
@B end idle ok
```
`GET /metrics` returned `{"build":"rust","env":"sim","metrics":[...]}` with the same objects, latest per name + stage.

## Tests (all re-run 2026-12-01 after the QEMU radio skip and the render-text PBM test)

| Command | Result |
|---|---|
| `cargo test --locked --offline -p x3-core --target aarch64-apple-darwin` | 10 unit + 2 fidelity pass. New `render_text_pbm` writes `sim-out/unit/render-text.pbm`; `cmp` with `../ab-hybrid/sim-out/unit/render-text.pbm`: **byte-identical** (52,283 B). |
| `python3 sim/e2e.py` | 18/18 (three runs). The bench check now also sends `bench snapshot` and expects `@B end snapshot ok`. |
| `sh sim/e2e-hybrid.sh` | `e2e OK: 7 frames` |
| `cargo build --release --locked --offline` | 0 warnings. Image 809,728 B. qemu build: 0 warnings, image 137,312 B (no radios). |
| `python3 tools/verify_luts.py`, `cargo fmt --all --check` | 1313 bytes, 0 mismatches; clean |
| `sh tools/qemu-patched.sh 25` (with `bench` lines on stdin) | Boot, splash, `bench render 20` (60 `render` lines), `bench snapshot`, `bench wifi-drop` all reply (above). |

## Contract points not met or not defined

1. **Stage of metrics without a stage** (`boot_first_frame`, `upload`, `http_latency`, `ble_write`, `wifi_*`, `idle_to_sleep`): `"stage":""`, as contract section 5 now defines.
2. **`scenario_end`**: `bench snapshot` (contract section 5) emits `heap_free`/`heap_min`/`heap_largest` at stage `scenario_end` plus `stack_hwm` (`main`, the only task with a known stack), then `@B end snapshot ok`. The firmware also samples at every other `@B end`.
3. **`stack_hwm`** covers the main task only (the embassy executor plus interrupts, which share the main stack; the stack is painted at boot). esp-rtos radio threads have heap-allocated stacks that esp-rtos does not expose.
4. **`heap_largest`** comes from a binary search with real allocations (about 17 alloc/free pairs, excluded from `heap_min`). esp-alloc 0.11 has no largest-block API. **`heap_min`** comes from esp-alloc's `alloc-hooks`, which read `free()` after every allocation, including radio ones. `internal-heap-stats` was dropped because the probe would raise its high-water mark. Shortcut: an allocation inside an interrupt during a probe is not counted.
5. **`upload` / `http_latency` start when the headers are parsed**, not at the first byte. picoserve calls the handler only after the headers arrive. The sim does the same. Only `200` uploads emit `upload`.
6. **HTTP serves 1 connection at a time, not 4.** This is a RAM deviation; see `PARITY.md`.
7. **Sim values** are host measurements with microsecond resolution (ms metrics print as fractional ms, e.g. `0.836`, in sim and firmware) (`refresh` = PBM file write). Use them to check the harness, not to compare with the IDF build.
8. **`bench render`** draws the contract text (`The quick brown fox jumps over the lazy dog 0123456789`, `FONT_10X20` at 2x, 38-column wrap, from (0,0) on a white frame; `App::text_at`), inverts the whole frame, then the splash. It leaves the last drawn splash as the current framebuffer without a panel refresh. A later button press acts on it.
9. **`wifi_connect`** starts at `wifi_run` entry, right after `WifiController::new` starts the STA. **`wifi_reconnect`** counts from the disconnect to the next IP. The firmware now reconnects at once after a disconnect, where before it waited 5 s. It still waits 5 s after a failed connect.
10. **`idle_to_sleep`** includes the panel sleep command and the wait for the power button to be released, right up to `sleep_deep`.
11. The QMI8658 accelerometer read is restored as raw I²C in `src/sensors.rs` (`imu()`, logged once at boot as `[imu] ...`). It emits no metric and is untested without hardware.
12. Nothing radio-related, and no real panel timing, has run anywhere. Every device column above is build-verified only.
