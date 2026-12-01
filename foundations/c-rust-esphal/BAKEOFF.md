# Bake-off build 2: Rust esp-hal + Embassy (option C)

Baseline: `REPORT.md` (unchanged). Evidence log: `checkpoints/c-rust-bakeoff.md`. Nothing ran on hardware
(scope: simulation only). Date 2026-12-01, Claude Opus 5.5 worker.

## 1. Verdict

All seven app items are in the firmware build (0 warnings, 797,056 B image), and both X3 panel drivers produce the same SPI byte stream as the **unmodified FreeInk C++ drivers compiled on the host**.
The host simulator passes its own e2e (14/14) and the hybrid's `e2e.sh` unchanged in logic (7/7 frames).
Weak spots: QEMU stops inside `esp_rtos::start` (esp-hal/QEMU interrupt gap), so every on-target number is unmeasured; radios run against beta crates.

## 2. What changed

Layout: one Cargo workspace. `core/` (new, `no_std`, no ESP deps) holds the drivers and app layer, the root package is the
firmware, `sim/` is the host simulator. Before = baseline line counts from REPORT.md §3 (no git history exists).

| File | Before | After | Change |
|---|---:|---:|---|
| `src/main.rs` | 132 | 254 | rewritten: `Ui` state, splash, button loop, idle sleep, instrumentation |
| `src/display.rs` | 220 | 133 | protocol moved to `core`; keeps VER probe + `EspBus` (esp-hal impl of `core::epd::Bus`) |
| `src/radios.rs` | 74 | 171 | embassy-net DHCP STA, GATT server (BAS + text) |
| `src/http.rs` | – | 77 | new: picoserve routes |
| `src/sensors.rs` | 42 | 20 | raw I²C reads; dropped QMI8658 (not in bake-off spec) and 3 driver crates |
| `src/board.rs`, `src/luts.rs` | 77, 52 | moved | to `core/src/` (luts trimmed to the 4 banks used: 33) |
| `core/src/{lib,epd,uc8253,uc8279,luts8279,app}.rs` | – | 11+78+134+97+24+335 | new |
| `core/tests/fidelity.rs` | – | 129 | new: driver byte-stream test |
| `sim/src/main.rs`, `sim/e2e.py`, `sim/e2e-hybrid.sh` | – | 219+80+59 | new |
| `fidelity/{main.cpp,run.sh,shim/*}`, `fidelity/expected/*.txt` | – | 111 + 264 transcript lines | new: C++ reference harness |
| `tools/verify_luts.py`, `tools/qemu.sh` | – | 44+15 | new |
| `Cargo.toml` | | | workspace; added embassy-net, picoserve, embassy-sync, heapless, x3-core; removed ds323x, bq27220-async, qmi8658; `log-usb`/`qemu` features |

Total Rust: 597 → 1,793 lines (`wc -l src/*.rs core/src/*.rs core/tests/*.rs sim/src/*.rs`).

**UC8279d port.** `core/src/uc8279.rs` ports `Uc8279Driver::begin`, `displayStart`+`displayFinish` and `deepSleep`
(B/W only; grayscale omitted) from FreeInk `57cd928e`. `core/src/luts8279.rs` holds `BW_GC`, `BW_DU` (5×43, command-prefixed),
the `INIT` register script and CDI 0x97/0xD7. `python3 tools/verify_luts.py` compares every ported byte (UC8253 and UC8279d) with
the C headers: **1,313 bytes, 0 mismatches**. A mutated byte is detected. The UC8253 driver was also re-ported as a state machine
(`core/src/uc8253.rs`: boot full-sync budget, conditioning pass, post-full fast settle, Half on wake), matching `display()`.
License: FreeInk MIT plus Open X4 MIT. The existing `LICENSE`/`NOTICE` cover both.

**HTTP crate: picoserve 0.21.0** (`embassy` feature). It is maintained (0.21.0 is current on crates.io and depends on embassy-net
0.9.1, the same version esp-radio's driver uses), `no_std`, heap-free, and handlers can stream the 52,272-byte body
straight into the back framebuffer (`RequestHandlerService` + `body().reader().read_exact`). No 52 KB copy buffer is needed.

**Pinning.** Every direct dependency uses `=x.y.z` and `Cargo.lock` (2,398 lines) pins the rest. All builds use `--locked`.
**Unstable features relied on:** `esp-hal/unstable` (deep sleep + GPIO wake, `Flex` pin for the VER probe, RTC) and
`esp-radio/unstable` (required by `coex`, WiFi+BLE together). esp-radio itself is `1.0.0-beta.1`.

## 3. Feature status

| # | Item | Status | Note |
|---|---|---|---|
| 1 | Boot: detect panel, full refresh splash | done-in-build | VER probe → `Epd::Uc8253`/`Uc8279`; splash shows build name, panel, free heap. Unknown ID runs headless. |
| 2 | WiFi STA | done-in-build | embassy-net DHCPv4. SSID/pass from build env `X3_WIFI_SSID` / `X3_WIFI_PASS` (`option_env!`), default SSID `X3-Lab`, open auth when no pass. Reconnect loop 5 s. |
| 3 | HTTP :80 | done-in-build | `POST /image` (≠52,272 B → 400, short body → 400, ok → fast refresh), `GET /status` JSON: free heap, min free, uptime, SOC, mA, DS3231 °C, panel, last refresh {kind, ms}, boot-to-first-frame. |
| 4 | Buttons | done-in-build | confirm = Full of current; back = invert + Fast; left/right = swap framebuffers + Fast. ADC ladder thresholds from FreeInk. |
| 5 | BLE `X3-C` | done-in-build | trouble-host GATT: Battery Service 0x180F (level set from BQ27220 on connect) + writable char `6e400002-…` (`heapless::Vec<u8,200>`); UTF-8 (invalid tail dropped), non-ASCII drawn as `?` by the font, FONT_10X20 at 2×, word-wrapped. |
| 6 | Idle sleep 5 min | done-in-build | any button, HTTP request or BLE connect/write resets the timer; then panel `sleep()` (POF + DSLP A5), radios dropped, GPIO3 low-level deep-sleep wake. |
| 7 | Instrumentation | done-in-build | serial `[instr] boot-to-first-frame`, `[refresh] <what> <kind> <ms>`, `[heap] after WiFi up / after BLE up / after first HTTP request: free N min M`; same numbers in `/status`. |

## 4. Build evidence

Environment as REPORT.md §2 (`CARGO_HOME`/`RUSTUP_HOME`=`.toolchain`, rustc 1.100.1). Mac arm64.

```text
$ rm -rf target/riscv32imc-unknown-none-elf && /usr/bin/time -p cargo build --release --locked --offline
   Compiling x3-rust v0.1.0 (.../c-rust-esphal)          # 121 crates compiled
    Finished `release` profile [optimized + debuginfo] target(s) in 11.12s
real 11.14   user 44.48   sys 4.78
$ grep -c ^warning .toolchain/bakeoff-clean-build.log
0
$ .toolchain/espflash/espflash save-image --chip esp32c3 --flash-size 16mb target/riscv32imc-unknown-none-elf/release/x3-rust target/x3-rust.bin
App/part. size:    797,056/16,384,000 bytes, 4.86%
$ shasum -a 256 target/x3-rust.bin   → 24bb4f8856ab52d2…  (after cargo fmt)
$ cargo fmt --all --check            → clean
```

## 5. Measurements

| Metric | Value | How |
|---|---:|---|
| App image | **797,056 B** (baseline 707,888) | espflash `save-image`. +89 KB = embassy-net/smoltcp, picoserve, GATT server, embedded-graphics. |
| Static DRAM `.data`+`.data.wifi`+`.bss` | **240,360 B** | `llvm-size -A`: 11,800 + 1,016 + 227,544. `.bss` includes both frames (104,545 `FRAMES`), the 88 KB heap arena, main task future 15,400 (`POOL`), net resources 1,864. |
| IRAM (`.trap`+`.rwtext`+`.rwtext.wifi`) | 65,928 B | llvm-size |
| Heap arenas | 64 KB reclaimed + **88 KB** main = 152 KB | baseline had 96 KB main. Lowered so the linker keeps ≥8 KB stack (96 KB fails: "Main stack is smaller than 8192 bytes"). |
| CPU stack | 14,224 B | `.stack` section |
| Free heap WiFi+BLE+HTTP up | **unmeasured** (projection ~40–50 KB) | 152 KB minus REPORT.md's STA (~47–57 KB) and BLE (~52 KB) proxies; not verified. |
| Boot-to-first-frame, refresh ms, heap after WiFi/BLE/HTTP | **unmeasured** on target | QEMU stops before `main` continues (§6). Host values below measure the sim, not the device. |
| Sim boot-to-first-frame / refresh | 1 ms / 0 ms (**host-measured**, PBM write) | `[instr]`/`[refresh]` lines in sim output; not meaningful for panel timing. |
| Sim free heap | 61,000 (**fake constant**) | `FAKE_HEAP` in `sim/src/main.rs`, labelled as not a measurement. |

Bug fixed on the way: the baseline initialised `FRAMES` to 0xFF, which put 104 KB into `.data` (flash + RAM copy).
It is now zero-init (`.bss`) and filled at runtime.

## 6. Simulator and tests

```sh
export CARGO_HOME=$PWD/.toolchain RUSTUP_HOME=$PWD/.toolchain PATH=$PWD/.toolchain/bin:$PATH
cargo test --locked -p x3-core --target aarch64-apple-darwin   # 7 unit + 2 fidelity: all pass
cargo build --locked -p x3-sim --target aarch64-apple-darwin
python3 sim/e2e.py        # 14/14 passed
sh sim/e2e-hybrid.sh      # e2e OK: 7 frames
./fidelity/run.sh         # regenerate C++ reference transcripts (needs the read-only freeink checkout)
python3 tools/verify_luts.py   # 1313 bytes compared, 0 mismatching tables
```

- **Unit tests** (`core/src/app.rs`, `board.rs`): upload size validation (52,272 only), invert + swap of the two framebuffers,
  text layout (wrap, long words, `\n`, 38 cols, non-ASCII no panic), button decoding (raw ADC → mask → action, held ≠ new press),
  `/status` JSON shape, ladder boundaries, panel ID + 99-byte reversed rows.
- **Driver fidelity** (`core/tests/fidelity.rs`): **compiled the C++ driver on the host**. `fidelity/run.sh` copies FreeInk
  `57cd928e` `Uc8253X3Driver.cpp`, `Uc8279Driver.cpp` and LUT headers unmodified into `target/fidelity/`. It builds them with clang++
  against `fidelity/shim/` (a recording `EpdBus`, stub `Arduino.h`/`BoardConfig.h`) and records begin → Full → Full → Fast →
  deepSleep. Rust replays the same sequence through a recording `Bus`. The format is commands, merged data runs (≤64 B as hex, planes as length +
  FNV-1a), busy waits, delays and reset. Both panels are **identical line for line** (UC8253 159 lines, UC8279d 104). Two injected
  mutations (delay condition, extra PTOUT) fail the test. Limits: CS framing and timing are not compared. The C++ busy-poll loop
  in `displayStart` and Rust's two-phase wait are both recorded as one `W`.
- **Sim** (`sim/src/main.rs`): the x3-core app layer, real HTTP on `127.0.0.1:<argv1>` (std `TcpListener`), stdin
  `btn back|confirm|left|right`, `ble <text>` (`\n` escape, >200 B rejected), fixed fake sensors, `SIM_IDLE_MS` idle sleep.
  Each refresh writes a PBM to `sim-out/` (gitignored). It follows the hybrid's conventions so both sims share one harness.
- **Hybrid harness**: `sim/e2e-hybrid.sh` is a copy of `ab-hybrid/host/e2e.sh` with only the build line and binary path changed
  (diff in checkpoint). Result `e2e OK: 7 frames`. Frames: `sim-out/01-splash-full.pbm`, `02-http-image-fast.pbm`,
  `03-btn-back-fast.pbm`, `04-btn-left-fast.pbm`, `05-btn-right-fast.pbm`, `06-ble-text-fast.pbm`, `07-btn-confirm-full.pbm`.
- **Own e2e** (`sim/e2e.py`, curl): 400 on 52,271 B, 200 on 52,272 B, `/status` fields, 404, invert = byte-exact ~upload, left = splash,
  BLE text drawn with white bottom, 201-B write rejected, confirm = full of same frame, idle sleep exit. Frames in `sim-out/e2e/01…06`.
- **QEMU** (`tools/qemu.sh`, Espressif QEMU 9.2.2 `esp_develop_9.2.2_20260417` installed into `.toolchain/qemu`, sha256 verified;
  `--features qemu` switches logging to UART0): ESP-IDF 2nd-stage bootloader loads all 5 segments, app prints `[qemu] entered main`,
  `[qemu] heaps registered`, then spins. The PC (`info registers`, 0x40381ede) is in `esp_hal::SoftwareInterrupt<0>::raise`, which polls
  interrupt status register 0x600C20FC bit 18 that this QEMU never sets. Same with a SYSTIMER scheduler timer and with or without `-icount`.
  So no on-target metric could be QEMU-measured.

## 7. Simulation fidelity

**Covered by the host sim:** all app logic above the drivers (framebuffer ownership, invert/swap, text rendering, upload
validation, status JSON, idle timer, button→action mapping), HTTP semantics over a real socket, and BLE text limits.
**Covered by the fidelity test:** the exact command/data byte stream both Rust drivers send, against the device-verified C++.
**Covered by build only:** esp-hal bus timing (CS/DC framing, 10 MHz SPI), picoserve on embassy-net, trouble-host GATT, ADC reads.

**Not covered:**
- Panel physics: waveforms, ghosting, BUSY timing (the sim's refresh is a file write; real refreshes are ~0.5–3 s, unmeasured).
- HTTP transport: the sim uses std TCP, the firmware picoserve. Handlers share `check_upload`/`App`/`Status`, but socket buffers,
  picoserve's 3 s read timeout and TCP window behaviour on a 52 KB upload are untested. Upgrade path: picoserve's `tokio` mode on host.
- Radios: association, DHCP, coexistence, BLE MTU negotiation and ATT long writes, and the trouble-host GATT event loop are not exercised.
- ADC ladder values, I²C sensors (sim uses fixed 87 %, −42 mA, 23.25 °C), deep-sleep current and GPIO3 wake.
- Heap: no real numbers anywhere (QEMU blocked, sim fake).

**Must be true before a first flash:** QEMU (or a patched esp-hal `raise`) reaches the splash and logs `[heap]` lines with radios
stubbed; a fresh, verified full-flash backup and a proven restore path exist; a logic-analyzer capture of the first `begin()` matches
`fidelity/expected/*.txt`; the heap after WiFi+BLE+HTTP is projected ≥ 20 KB with margin; credentials are set via build env only.

## 8. Risks and open questions

- **QEMU gap:** esp-hal's software-interrupt raise busy-waits on a register Espressif QEMU 9.2.2 does not model. Is a QEMU or
  esp-hal patch worth it? It is the only way to get pre-hardware heap numbers for this option.
- **RAM:** the main heap had to drop to 88 KB to fit. The headroom with WiFi+BLE+embassy-net+picoserve is the largest unknown. If it is too tight:
  shrink TCP buffers (1.5 KB each), the BLE packet pool (4 KB `DEFAULT_POOL`) or the main task future (15 KB).
- **BLE text >20 bytes** needs the central to negotiate MTU. ATT long writes (`att-queued-writes`) are not enabled. Behaviour of a
  write longer than 200 bytes on the target (expected ATT error) is unverified.
- **Wait semantics:** Rust waits up to 1 s for BUSY LOW, then up to 30 s for HIGH and returns `BusyStuck`. C++ silently continues
  after 30 s. UC8279d's C++ asserts within 50 ms; Rust allows 1 s. The byte stream is identical; the timing is not tested.
- **Panel stays powered between refreshes** (turnOff = false, as FreeInk's default path). Idle-current impact before the 5 min sleep is unverified.
- **Mutex held across refresh:** HTTP/BLE handlers lock the UI while the panel refreshes, and the 25 ms button poll waits behind it.
  This is acceptable for one user but unmeasured against picoserve's 1 s write timeout.
- **Beta crates:** esp-radio 1.0.0-beta.1, trouble-host 0.8.0 (0.8.1 fixes pending, see REPORT.md), picoserve 0.x. All are pinned.
- **Removed:** QMI8658 IMU read (not in the bake-off spec) and the ds323x/bq27220 crates (raw register reads instead).
- **Unknown panel ID** runs headless (no refresh). A floating SDA reads 0xFF and selects UC8253 (REPORT.md risk, still open).
