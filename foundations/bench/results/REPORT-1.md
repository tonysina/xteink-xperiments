# Bench run 1: idf (ab-hybrid) vs rust (c-rust-esphal), sim and QEMU

Date 2026-12-01. Nothing was flashed; no serial device was opened. Raw data: `results/*.jsonl` (18 files, 90 scenario runs,
all `ok`), runner log `results/run-1.log`. Tables: `python3 report.py results/*.jsonl`.

## Setup
- Scenarios, `--repeat 5` each, a fresh process per repeat: `boot`, `render 20`, `uploads 20`, `status 20`, `snapshot`.
  sim: both builds, all five. qemu: idf all five; rust `boot`, `render 20`, `snapshot` (the rust qemu build has no HTTP).
- The runner sends `bench snapshot` after every runner-driven scenario (`boot`, `uploads`, `status`); every one returned `@B end snapshot ok`.
- QEMU, both builds: the same patched binary `../qemu-rust/target/qemu-obj/qemu-system-riscv32` with `-icount shift=3,sleep=off`.
  The live command lines (taken with `ps` during the runs) are in `results/qemu-cmdline-{idf,rust}.txt` and in each jsonl meta line.
  Other arguments follow each build's own launcher: idf = `idf.py qemu` (efuse drive, `wdt_disable`, open_eth with hostfwd);
  rust = `tools/qemu.sh` (flash only). Drives use `snapshot=on`, so QEMU does not write into the build directories.
  Images: `ab-hybrid/build-qemu/qemu_flash.bin`, `c-rust-esphal/target/qemu/flash.bin` (no source is newer than either image).
- Sim: `ab-hybrid/host/build/sim`, `c-rust-esphal/.../release/x3-sim` (rebuilt for this run: its sources were newer than the
  binary). cwd = `results/simcwd-*`, so sim output frames stay out of the build directories.

## Results
### boot_first_frame (ms)

| stage | env | idf n | idf median | idf p95 | idf min | idf max | rust n | rust median | rust p95 | rust min | rust max | ratio rust/idf |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| - | qemu | 25 | 662 | 662 | 662 | 662 | 15 | 534 | 534 | 534 | 534 | 0.81 |
| - | sim | 25 | 0 | 1 | 0 | 1 | 25 | 0 | 0 | 0 | 0 | - |

### heap_free (B)

| stage | env | idf n | idf median | idf p95 | idf min | idf max | rust n | rust median | rust p95 | rust min | rust max | ratio rust/idf |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| after_display | qemu | 25 | 1.934e+05 | 1.934e+05 | 1.934e+05 | 1.934e+05 | 15 | 1.515e+05 | 1.515e+05 | 1.515e+05 | 1.515e+05 | 0.78 |
| after_http | qemu | 25 | 1.506e+05 | 1.506e+05 | 1.506e+05 | 1.506e+05 | 0 | - | - | - | - | - |
| boot | qemu | 25 | 3.017e+05 | 3.017e+05 | 3.017e+05 | 3.017e+05 | 15 | 1.515e+05 | 1.515e+05 | 1.515e+05 | 1.515e+05 | 0.50 |
| scenario_end | qemu | 25 | 1.541e+05 | 1.541e+05 | 1.541e+05 | 1.541e+05 | 15 | 1.515e+05 | 1.515e+05 | 1.515e+05 | 1.515e+05 | 0.98 |

### heap_largest (B)

| stage | env | idf n | idf median | idf p95 | idf min | idf max | rust n | rust median | rust p95 | rust min | rust max | ratio rust/idf |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| after_display | qemu | 25 | 1.147e+05 | 1.147e+05 | 1.147e+05 | 1.147e+05 | 15 | 8.601e+04 | 8.601e+04 | 8.601e+04 | 8.601e+04 | 0.75 |
| after_http | qemu | 25 | 1.147e+05 | 1.147e+05 | 1.147e+05 | 1.147e+05 | 0 | - | - | - | - | - |
| boot | qemu | 25 | 1.638e+05 | 1.638e+05 | 1.638e+05 | 1.638e+05 | 15 | 8.601e+04 | 8.601e+04 | 8.601e+04 | 8.601e+04 | 0.52 |
| scenario_end | qemu | 25 | 1.147e+05 | 1.147e+05 | 1.147e+05 | 1.147e+05 | 15 | 8.601e+04 | 8.601e+04 | 8.601e+04 | 8.601e+04 | 0.75 |

### heap_min (B)

| stage | env | idf n | idf median | idf p95 | idf min | idf max | rust n | rust median | rust p95 | rust min | rust max | ratio rust/idf |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| after_display | qemu | 25 | 1.934e+05 | 1.934e+05 | 1.934e+05 | 1.934e+05 | 15 | 1.515e+05 | 1.515e+05 | 1.515e+05 | 1.515e+05 | 0.78 |
| after_http | qemu | 25 | 1.506e+05 | 1.506e+05 | 1.506e+05 | 1.506e+05 | 0 | - | - | - | - | - |
| boot | qemu | 25 | 3.017e+05 | 3.017e+05 | 3.017e+05 | 3.017e+05 | 15 | 1.515e+05 | 1.515e+05 | 1.515e+05 | 1.515e+05 | 0.50 |
| scenario_end | qemu | 25 | 1.49e+05 | 1.49e+05 | 1.458e+05 | 1.49e+05 | 15 | 1.515e+05 | 1.515e+05 | 1.515e+05 | 1.515e+05 | 1.02 |

### http_latency (ms)

| stage | env | idf n | idf median | idf p95 | idf min | idf max | rust n | rust median | rust p95 | rust min | rust max | ratio rust/idf |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| - | qemu | 125 | 0.836 | 0.838 | 0.823 | 0.841 | 0 | - | - | - | - | - |
| - | sim | 125 | 0.018 | 0.056 | 0.005 | 0.215 | 125 | 0 | 0 | 0 | 0 | 0.00 |

### refresh (ms)

| stage | env | idf n | idf median | idf p95 | idf min | idf max | rust n | rust median | rust p95 | rust min | rust max | ratio rust/idf |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| fast | sim | 0 | - | - | - | - | 100 | 0 | 0 | 0 | 4 | - |
| full | sim | 0 | - | - | - | - | 25 | 0 | 0 | 0 | 3 | - |

### render (us)

| stage | env | idf n | idf median | idf p95 | idf min | idf max | rust n | rust median | rust p95 | rust min | rust max | ratio rust/idf |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| invert | qemu | 100 | 2100 | 2105 | 2099 | 2105 | 100 | 2091 | 2092 | 2091 | 2097 | 1.00 |
| invert | sim | 100 | 40 | 108 | 14 | 287 | 100 | 66 | 80 | 13 | 228 | 1.65 |
| splash | qemu | 100 | 1222 | 1226 | 1222 | 1227 | 100 | 3290 | 3290 | 3289 | 3337 | 2.69 |
| splash | sim | 100 | 31 | 67 | 7 | 146 | 100 | 85 | 89 | 19 | 139 | 2.74 |
| text | qemu | 100 | 1320 | 1324 | 1319 | 1324 | 100 | 5383 | 5388 | 5382 | 5435 | 4.08 |
| text | sim | 100 | 28 | 71 | 12 | 1293 | 100 | 143 | 153 | 32 | 1993 | 5.11 |

### stack_hwm (B)

| stage | env | idf n | idf median | idf p95 | idf min | idf max | rust n | rust median | rust p95 | rust min | rust max | ratio rust/idf |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| IDLE | qemu | 25 | 1324 | 1324 | 1260 | 1324 | 0 | - | - | - | - | - |
| console | qemu | 25 | 2484 | 2484 | 2468 | 2484 | 0 | - | - | - | - | - |
| emac_rx | qemu | 25 | 3648 | 3648 | 3600 | 3648 | 0 | - | - | - | - | - |
| esp_timer | qemu | 25 | 3884 | 3884 | 3884 | 3884 | 0 | - | - | - | - | - |
| httpd | qemu | 25 | 2632 | 2632 | 2632 | 2632 | 0 | - | - | - | - | - |
| main | qemu | 25 | 1612 | 1612 | 1612 | 1612 | 45 | 1.153e+05 | 1.154e+05 | 1.153e+05 | 1.154e+05 | 71.51 |
| sys_evt | qemu | 25 | 980 | 980 | 980 | 980 | 0 | - | - | - | - | - |
| tiT | qemu | 25 | 1640 | 1640 | 1640 | 1640 | 0 | - | - | - | - | - |

### upload (ms)

| stage | env | idf n | idf median | idf p95 | idf min | idf max | rust n | rust median | rust p95 | rust min | rust max | ratio rust/idf |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| - | qemu | 100 | 7.055 | 7.274 | 6.949 | 7.288 | 0 | - | - | - | - | - |
| - | sim | 100 | 1.392 | 4.39 | 0.869 | 5.988 | 100 | 0 | 1 | 0 | 4 | 0.00 |


## Notes

### Ratios above 10x (flagged, not explained away)
| metric | stage | env | idf median | rust median | ratio rust/idf |
|---|---|---|---|---|---|
| `stack_hwm` | main | qemu | 1612 B | 115,280 B (n=45, min 115,280, max 115,424) | 71.51 |
| `http_latency` | - | sim | 0.018 ms (min 0.005, max 0.215) | 0 ms (all 125 values 0) | 0.00 (idf/rust unbounded) |
| `upload` | - | sim | 1.392 ms (min 0.869, max 5.988) | 0 ms (min 0, max 4) | 0.00 (idf/rust unbounded) |

The last two are below 1/10 (idf over 10x rust). The rust sim reports whole milliseconds (its BENCH-READY note 7), so most
values are 0. The ratio says nothing about the builds.

Below 10x but large: `render text` rust/idf is 4.08 in QEMU (1320 vs 5383 us) and 5.11 in the sim (28 vs 143 us). With icount,
QEMU time counts guest instructions (shift=3: 8 ns each), so the rust text render runs about 4x more instructions for the same
contract workload. `render invert` is equal (2100 vs 2091 us).

### Not comparable, and why
- **`render splash`**: excluded by contract section 5 (different content). It is in the tables only for completeness.
- **HTTP in QEMU** (`upload`, `http_latency`, `heap_* after_http`): idf only (open_eth). Contract section 5: not compared.
- **`stack_hwm`**: idf reports 8 FreeRTOS tasks with their own fixed stacks. Rust reports only `main` (embassy executor and interrupts).
  The rust qemu build has no radio statics, so the linker gives the main stack about 115 KB. On the device it is about 9 KB
  (rust BENCH-READY). The qemu value is not a device prediction and not comparable to the idf `main` task.
- **Heap in QEMU**: neither QEMU build has WiFi or BLE (idf runs open_eth + lwIP instead). The rust qemu heap does not change
  from `boot` to `scenario_end` (151,548 B), because nothing allocates without radios and HTTP. `boot` is also taken at different
  points: idf before the display allocations, rust after the allocators are set up. The device run is the real heap comparison.
- **Sim timings** measure the Mac, not the ESP32-C3. The sims have no heap and no stack metrics (`snapshot` prints only `@B`).
  `boot_first_frame` is from process start (0-1 ms). Rust sim `refresh` is a PBM file write, and idf sim has none.
- **QEMU timings** are instruction counts × 8 ns (icount), not chip time. They do not include cache, flash wait states or the
  160 MHz clock, and slirp network time is not real WiFi. Use them for relative instruction cost, not as absolute numbers.
  They are deterministic: `boot_first_frame` was 662 ms (idf) and 534 ms (rust) in all runs.
- **`http_latency` counts include runner polls**: the runner's readiness `GET /status` is measured as well (125 = 100 + 25).
- **`upload` / `http_latency` start points differ by environment**: device/QEMU start after header parse; the idf sim starts at the first byte.
- Still not run: `wifi-drop`, `idle`, `ble` (no radios before device), and rust `uploads`/`status` in QEMU.
