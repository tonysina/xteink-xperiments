## 1. Verdict

**Viable for a UC8253 X3 prototype.** A clean standard-Rust build linked both radios, the display port and two full framebuffers into a 707,888-byte app.  
Choose it if the team can own panel validation and radio upgrades. Newer UC8279d units are detected but have no rendering path. Hardware operation and live heap are unverified.

## 2. Stack

ESP32-C3, single-core RV32IMC at 160 MHz. Rust 2024, `#![no_std]`, rustc 1.100.1 (20ddd0171), target `riscv32imc-unknown-none-elf`. Release uses size optimization, fat LTO and one codegen unit. The app uses Espressif's bootloader **image format**. It builds with Cargo and Rust's linker without an ESP-IDF or Xtensa SDK installation.

| Component | Locked version |
|---|---|
| HAL / Embassy runtime / allocator | esp-hal 1.2.3 / esp-rtos 0.4.0 / esp-alloc 0.11.0 |
| Executor / time / futures | embassy-executor 0.10.0 / embassy-time 0.5.1 / embassy-futures 0.1.2 |
| Radio / C3 binary bindings / RTOS driver | esp-radio 1.0.0-beta.1 / esp-wifi-sys-esp32c3 0.3.0 / esp-radio-rtos-driver 0.4.2 |
| BLE host / HCI | trouble-host 0.8.0, bt-hci 0.10.1 on the host side, 0.9.0 also in the radio dependency tree |
| Image descriptor / USB Serial-JTAG prints / image generator | esp-bootloader-esp-idf 0.6.0 / esp-println 0.18.0 / espflash 4.7.0 |
| Device drivers | embedded-hal 1.0.0, bq27220-async 0.1.0, ds323x 0.7.0, qmi8658 0.2.0 |
| Remaining direct helpers | static_cell 2.1.1, nb 1.1.0 |

Checked crates.io on 2026-12-01. Espressif renamed `esp-wifi` to `esp-radio` in 0.16.0 in October 2025. Beta.1 is the newest non-yanked release. Beta.2 is yanked. [Registry release history](https://crates.io/crates/esp-radio/versions) · [Upstream rename](https://github.com/esp-rs/esp-hal/pull/3858)

Installed Rust using rustup minimal with `--no-modify-path --target riscv32imc-unknown-none-elf`, plus rustfmt and llvm-tools. Both Rust homes are `$PWD/.toolchain`. The upstream macOS arm64 espflash binary is at `.toolchain/espflash/espflash`. Post-build `du -sk` reported 1,043,584 KiB for the local tools/cache/evidence and 736,404 KiB for `target/`, including the optional-feature check. Both directories are ignored. [espflash release](https://github.com/esp-rs/espflash/releases/tag/v4.7.0)

From this directory, use the following environment and build command.

```sh
export CARGO_HOME="$PWD/.toolchain" RUSTUP_HOME="$PWD/.toolchain"
export PATH="$PWD/.toolchain/bin:$PATH" TMPDIR="$PWD/.toolchain/tmp"
cargo build --release --locked --offline
```

## 3. What was built

```text
.
├── .cargo/config.toml
├── .gitignore
├── Cargo.toml
├── Cargo.lock
├── LICENSE
├── NOTICE
├── REPORT.md
├── checkpoints/c-rust-esphal.md
├── src/
│   ├── board.rs
│   ├── display.rs
│   ├── luts.rs
│   ├── main.rs
│   ├── radios.rs
│   └── sensors.rs
├── .toolchain/          (local tools, caches, diagnostic logs)
└── target/              (release ELF, x3-rust.bin, build caches)
```

597 physical Rust lines including tests, blank lines and imports (`wc -l src/*.rs`). The counts below describe implementation locations. Shared initialization and wiring overlap several items.

| Item | Implemented scope and line counts |
|---|---|
| Display | `display.rs` 220 lines including the VER probe and B/W port, `luts.rs` 52, `board.rs:1–22` geometry and ID selection, `main.rs:43–66,77–96` frame patterns, pins and dispatch. Full, two boot syncs, conditioning, fast differential refresh and panel sleep all execute on the UC8253 branch. Partial changes a stripe with the whole-frame differential waveform. Arbitrary B/W dirty rectangles and grayscale rendering are absent. |
| I²C | `sensors.rs` 42 lines, including 6 for BQ27220 word reads, 7 for DS3231 time/temp and 19 for QMI8658 identity/config/sample/standby, plus `main.rs:68–76` bus wiring. All three call real open-source drivers. The QMI driver probes 0x6B then 0x6A, reads signed raw XYZ at ±4 g. |
| Buttons | `board.rs:24–39` (16 lines) decodes both 12-bit ladders. `main.rs:98–118` (21 lines) samples both, logs transitions and tracks the power-button hold. |
| Radios | `radios.rs` 74 lines. WiFi STA scans and attempts WPA2 association to a dedicated fixture. TrouBLE runs a peripheral, advertises “X3 Rust” and accepts a two-second connection. Both operate concurrently with board I/O. Logging includes current and estimated minimum heap. No IP, GATT service, HID or central application. |
| Sleep | `main.rs:119–131` (13 lines) waits for release, drops the radio future/controllers, arms GPIO3 low-level LP wake and enters deep sleep. Panel powers off after the demo and SD power stays low. |
| Common / tests | `main.rs` totals 132 lines. `board.rs` totals 77 lines, including 37 lines of native tests. No dummy peripheral or radio implementation is called by the firmware. |

**Port provenance.** FreeInk SDK checkout `57cd928e7e2e59c109b4389d708e24633be8c7e5`. The display protocol, probe, BUSY waits, row order and ladder thresholds are translated from its C++ sources. Copied all six waveform banks, 30 × **42** actual bytes, verified unchanged. The upstream header comment says 43. Only FULL, NORMAL and FAST are referenced by this image. The skeleton omits other SDK display modes. FreeInk's MIT license and upstream Open X4 MIT attribution to the contributors and CidVonHighwind are included in `LICENSE` and `NOTICE`. The app contains zero TernOS code.

## 4. Build evidence

Commands below ran from this folder with section 2's environment. Clean timing used an empty target directory with already downloaded crates on an Apple arm64 host.

```text
$ cargo clean
     Removed 2397 files, 670.4MiB total
$ /usr/bin/time -p cargo build --release --locked --offline
   Compiling x3-rust v0.1.0 (foundations/c-rust-esphal)
    Finished `release` profile [optimized + debuginfo] target(s) in 14.76s
real 14.78
user 76.66
sys 10.72
$ elf=target/riscv32imc-unknown-none-elf/release/x3-rust
$ .toolchain/espflash/espflash save-image --chip esp32c3 --flash-size 16mb "$elf" target/x3-rust.bin
App/part. size:    707,888/16,384,000 bytes, 4.32%
[2026-12-01T20:14:13Z INFO ] Image successfully saved!
$ shasum -a 256 target/x3-rust.bin
b5f43725d7ba09df9e7797ea5ba9f9cf53cab54aa1aba96625cad648fab8593e  target/x3-rust.bin
```

`llvm-nm -S -C` on the release ELF shows `esp_wifi_start`, `esp_wifi_connect_internal`, `btdm_controller_init`, the TrouBLE control runner, `Display::plane` and the frame storage. Full command output is under `.toolchain/{clean-build.log,image.log,sections.txt,symbols.txt}`. No hardware access occurred.

## 5. Measurements

| Metric | Result | How obtained |
|---|---:|---|
| Flash application image | **707,888 B** (691.3 KiB) | `wc -c target/x3-rust.bin` and espflash agree. Includes image header, alignment, checksum and hash. App only. The espflash percentage uses its default partition layout, independent of the existing X3 slot. |
| Static DRAM, ordinary data and BSS | **234,580 B** | LLVM section sizes `.data` 11,860 + `.data.wifi` 1,016 + `.bss` 221,704. Includes both 52,272 B framebuffer payloads and 98,304 B of allocator storage. |
| IRAM and reclaimed DRAM | **65,976 B** and **65,536 B** | IRAM = `.trap` 1,936 + `.rwtext` 7,436 + `.rwtext.wifi` 56,604. Reclaimed DRAM = `.dram2_uninit`, the second allocator region. `.rwdata_dummy` aliases the IRAM allocation and is excluded. |
| Static physical RAM subtotal | **366,092 B** | Sum of the preceding RAM rows. Excluding the two heap arenas gives **202,252 B** including both framebuffers. Linker also leaves a 19,952 B CPU stack span, separate from heap. `FRAMES` symbol is 104,545 B including the static cell's taken flag. |
| Free heap with WiFi STA + BLE and both frames | **~51–61 KiB projected, unverified** | Two actual arenas provide 160 KiB. Subtract upstream's ~47–57k STA measurement (treated as KiB) and a **52 KiB proxy** for incremental BLE/coexistence cost. The proxy is the difference between Espressif's C3 station and BLE-peripheral/WiFi examples, 230 K vs 178 K, under IDF v5.2.2. Frames already live in BSS. |

The heap projection is for planning. The IDF comparison includes a different host, static footprint and network stack. Runtime buffer demand, chip revision and fragmentation can change the result substantially. Read the USB heap logs during simultaneous association and BLE connection to replace the proxy. [Rust STA heap measurements](https://docs.espressif.com/projects/rust/esp-radio/1.0.0-beta.1/esp32c3/esp_radio/wifi/index.html#expected-heap-memory-usage) · [Espressif C3 comparison](https://docs.espressif.com/projects/esp-techpedia/en/latest/esp-friends/advanced-development/system/ram-usage.html)

## 6. Hardware coverage

“working-in-build” means linked and reachable in this release. All physical behavior is unverified.

| Hardware / feature | Status | Scope in this image |
|---|---|---|
| UC8253 display | working-in-build | VER fallback 0xFF, real two-phase waits, 10 MHz SPI, 99 B rows, full and fast differential. |
| UC8279d display | stub | VER third byte 0x66 selects this variant and suppresses painting. Unknown IDs also skip painting. No UC8279d write path. |
| BQ27220 | working-in-build | 0x55, SOC 0x2C as unsigned percent, 0x0C as signed mA. |
| DS3231 | working-in-build | 0x68, hours/minutes/seconds and signed temperature. |
| QMI8658 | working-in-build | WHO_AM_I 0x05, accel-only, raw XYZ then standby. |
| ADC buttons | working-in-build | GPIO1 and GPIO2, raw ADC1 at 11 dB, six buttons. |
| Power button | working-in-build | GPIO3 active low, sampled with pull-up. |
| microSD | missing | Shared bus isolated by CS high, rail off. No card or filesystem driver. |
| WiFi STA | working-in-build | Scan and WPA2 association. No DHCP, TCP or TLS. |
| WiFi soft AP | missing | Available from esp-radio, application does not select it. |
| BLE central | missing | TrouBLE supports scanning/initiating. Host central role disabled here. |
| BLE peripheral/HID | working-in-build | Peripheral GAP advertisement and acceptance only. HID, GATT profile and pairing are missing. |
| ESP-NOW | missing | C3 feature separately type-checked. No send/receive code in measured binary. |
| WiFi CSI | missing | C3 feature separately type-checked. No sample collection in measured binary. |
| Deep sleep + wake | working-in-build | Long press then release, GPIO3 low wake, wake-pad flag logged on next boot. |

## 7. Tested before hardware

- `cargo fmt --check` and clean locked release build passed. Standard RISC-V target linked vendor radio libraries and application.
- `rustc --edition 2024 --test src/board.rs -o .toolchain/checks/board-tests && .toolchain/checks/board-tests` gave **2 passed, 0 failed**. Checks ADC band boundaries, combined button mask, all three ID outcomes, 528 reversed rows and 99-byte stride.
- Compared every Rust LUT byte against each array initializer in `Uc8253X3Luts.h` with Python. All 30 rows / 1,260 bytes matched. Independently parsed the espflash file, checked chip ID 5, all five segment lengths, segment XOR and appended SHA-256.
- `cargo check --offline --locked --release --features esp-radio/csi,esp-radio/esp-now` passed in 13.61 s. The measurements in section 5 use the ordinary default build.
- No QEMU or board execution. Additional off-device tests could compare a mocked SPI command transcript with the C++ implementation, inject missing/late BUSY edges, and use fake I²C transactions for negative current, subzero temperature and a missing IMU.

## 8. Hardware smoke-test plan

1. **Verify recovery first.** The supplied full backup path `~/projects/xteink-x3-dualboot/build/backup_x3_20260715_154954.bin` was absent on this host. Locate the archived original, confirm 16,777,216 bytes, verify its known-good SHA-256 and confirm the operator can enter ROM download mode before changing flash. Record the present partition table and boot slot.
2. With that prerequisite met, use a known spare application slot and the board's established test-boot path. Confirm the slot fits 707,888 bytes. Retain the original bootloader/partition table. Capture log output through USB Serial-JTAG. Verify the printed three-byte VER on cold and warm starts. A 0x66 or unknown final byte should leave the current image untouched.
3. On a known UC8253, observe the diagonal test pattern, the two boot syncs and the horizontal stripe update. Check row alignment and orientation, and confirm stable areas persist across the differential update. Scope CS/DC and BUSY at PON, DRF and POF. Expect LOW assertion then HIGH release. Firmware reports a missing edge or stuck BUSY.
4. Verify gauge percent and current direction against charger state. Check RTC time and temperature against an independent reference. Rotate the unit and reboot to obtain another one-shot XYZ sample. Verify gravity changes axis.
5. Press all six ladder keys and the power key briefly. Expect successive individual bits 0–6 for back, confirm, left, right, up, down, power and zero at rest. Record raw ADC ranges on the actual unit.
6. Provide an isolated 2.4 GHz WPA2 AP named `X3-Rust-Lab`, fixture passphrase `fixture-only`. Verify STA association on both ends. Connect with a BLE scanner to “X3 Rust” while WiFi is associated. The firmware intentionally releases the link after two seconds. Check heap snapshots and minimum through repeated scan/connect cycles.
7. Hold power for about one second and release. Confirm USB logs stop, measure sleep current, and press power to reboot. Check the GPIO3 wake log, panel probe and repeatability. Exercise the new-panel skip path on a UC8279d unit if available.
8. If a boot or panel check fails, return to the original slot using the board's existing recovery method. If slot recovery fails, enter ROM download mode and restore the verified full 16 MiB image at offset zero using that board's proven restore procedure. Verify readback against the backup, then boot its known-good firmware.

## 9. Tech debt and risks

- **Display fidelity.** The July bring-up report §§2.4–2.5 documents a previous driver that logged plausible timings but never painted, then sheared images with a 100-byte stride. This port uses the active 10 MHz profile, the original 792×600 controller RAM setting, 792×528 visible window, reversed 99-byte rows, and 1 s / 30 s BUSY limits. Missing edges abort painting. A floating SDA also reads 0xFF, so that ID is only an assumption. UC8279d has different waveforms and needs a separate implementation and test unit.
- **BLE maturity.** TrouBLE implements central/peripheral GAP, GATT client/server and L2CAP. Upstream has bonding examples and describes qualification as a future goal. A HID peripheral still needs a Report Map, report characteristics, subscriptions, security/bond persistence and host pairing tests. A central HID client needs discovery and report subscription. This build establishes GAP only. Upstream tracks ATT fixes and a security dependency upgrade for a prospective 0.8.1. Reassess before shipping GATT/security. [TrouBLE](https://github.com/embassy-rs/trouble) · [ESP bonding example](https://github.com/embassy-rs/trouble/tree/main/examples/esp32) · [0.8.1 tracking issue](https://github.com/embassy-rs/trouble/issues/724)
- **WiFi CSI / ESP-NOW.** Espressif exposes C3 CSI configuration and a receive callback behind `csi` + `unstable`. ESP-NOW has peers, a channel and sync/async send/receive behind `esp-now` + `unstable`. They both passed the separate compile check. Data rates, callback buffering and coexistence with STA/BLE remain unverified. [C3 CSI](https://docs.espressif.com/projects/rust/esp-radio/1.0.0-beta.1/esp32c3/esp_radio/wifi/csi/index.html) · [C3 ESP-NOW](https://docs.espressif.com/projects/rust/esp-radio/1.0.0-beta.1/esp32c3/esp_radio/esp_now/index.html)
- **Async and RAM.** Embassy stores suspended operations in task state. It avoids a per-future thread stack, while esp-rtos still schedules vendor radio threads with separate stacks/queues. Trouble packet storage and two framebuffers are real reservations. Display BUSY polling yields every millisecond. SPI plane transfers and the RTC/IMU transactions are synchronous, so they delay polling other futures on the executor. Measure missed BLE intervals and allocator low water before adding IP, TLS, HID or grayscale.
- **API churn and maintenance.** Radio/coexistence, deep-sleep GPIO and several HAL interfaces use unstable APIs. An esp-radio rename, yanked beta, overlapping HCI versions and scheduler changes are already visible in this build. Cargo.lock and section 2's toolchain establish a reproducible baseline. QMI8658 0.2.0 and BQ27220-async 0.1.0 were both published in November 2026. DS323x has releases dating to 2018. All three repositories were unarchived when checked. X3 electrical behavior is unverified. [BQ27220](https://crates.io/crates/bq27220-async) · [DS323x](https://crates.io/crates/ds323x) · [QMI8658](https://crates.io/crates/qmi8658)
- **TernOS comparison.** Inspected X4 source at `6f68433d9bf916a958f764379b970e00ae28e1b6`. Its SSD1677 driver uses 800×480, active-high BUSY, full/half/fast updates and custom gray LUTs. Its input driver polls GPIO1/2 ADC ladders with calibrated thresholds and GPIO3 active low. Its X4 boot wires SPI on GPIO8/10 with CS21, and shares the bus with microSD. Scheduling and bus ownership patterns transfer. The SSD1677 protocol, geometry, ladder calibration and GPIO0 battery sampling do not fit the X3. GPIO0 is the X3 I²C clock. The X4 manifest enables esp-rtos radio scheduler support, but its boot/app has no WiFi/BLE initialization or usable radio example. Its repository includes the GPL version 2 license. Inspected for comparison only. [X4 sources at inspected commit](https://github.com/azw413/TernOS/tree/6f68433d9bf916a958f764379b970e00ae28e1b6/x4) · [License](https://github.com/azw413/TernOS/blob/6f68433d9bf916a958f764379b970e00ae28e1b6/LICENSE.txt)

## 10. Effort estimate

**3–6 engineer-days, unverified estimate**, from this build to hardware-verified UC8253 display, buttons, associated STA and a BLE peripheral connection. Allow 0.5–1 day for safe slot boot and input calibration, 1–2 for waveform/stride/BUSY verification against FreeInk, 1–2 for radio, coexistence and heap testing, and 0.5–1 for sleep/wake regression. Assumes one embedded Rust engineer, a verified backup, a known UC8253 unit, logic analyzer, test AP and BLE peer. A second panel port, production HID, IP/TLS and extensive power optimization are separate deliverables.
