# Alternatives to the esp-hal/esp-radio foundation for the X3 (2026-12-03)

Why this exists: on the X3, esp-radio (1.0.0-beta.1 and 0.18.0) gets no ACK for 50–70 % of WiFi TX frames. ESP-IDF 5.5.6 on the same unit lost 0 of 1005
(`COMPARISON.md`, `checkpoints/rust-wifi-tx-diag.md`). A separate job is looking for the root cause. This page is the fallback if that job fails.
Evidence log: `checkpoints/alt-foundations-research.md`. "Unverified" means no source was found.

## Ranked table

| # | Alternative | WiFi STA + BLE peripheral on C3 | RAM fit (2 × 52 KB frames) | Maturity | Migration effort | Risk |
|---|---|---|---|---|---|---|
| 1 | Rust `no_std` core as a static library in the ESP-IDF hybrid | Same as the hybrid: proven on our unit (0/1005 lost) | Same as the hybrid: ~47–50 KB free, measured | IDF 5.5.6 (Espressif, LTS); Rust only in the platform-free core | Low: C ABI shim + CMake component, 1–2 days | Low: build plumbing only |
| 2 | Rust `std` on ESP-IDF (`esp-idf-svc` 0.54 + NimBLE wrapper) | Same IDF blobs and coex scheduler; no C3 coex report found | Likely fits, but std/pthread overhead not measured (unverified) | Community crates, active (releases 2026-11), no HIL tests | Medium: rewrite radio, HTTP, sensor and sleep glue (~1 week) | Medium: community maintenance, lags IDF |
| 3 | esp-hal/esp-radio at git main or another release | Our open bug; no release is known good on C3, and there is no C3 radio HIL | ~51–61 KB est.; BLE+STA needs a large heap (see #6397, #6895) | Espressif-paid, fast churn, radio still beta | None (current code) | High: the defect is unexplained |
| 4 | Zephyr (C, Rust only for logic) | Coex enabled by default in main; no C3 example or report found | Unverified; BT driver reserves 25.6 KB of extra heap on C3 | Release every ~3 months (v4.5.0 2026-10-28); Espressif contributes | High: new driver model, devicetree, new HTTP/BLE APIs (2–3 weeks) | Medium-high |
| 5 | NuttX | WiFi Yes, BT Yes, coex adapter present; no combined config | Unverified | Apache; 13.1.1 tagged 2026-12-02 | High: POSIX app, new drivers (2–3 weeks) | High: small C3 user base |
| 6 | Arduino-ESP32 / PlatformIO | Works (Interleaf on this unit); 3.3.13 is IDF 5.5.6 | Tighter than raw IDF (Arduino core on top), unverified | Espressif, monthly releases | Low-medium, but no gain over the hybrid | Low, but no reason to switch |
| — | TinyGo `espradio`, MicroPython, Toit | See below | Not shown to fit | Young or interpreter-based | Full rewrite | Excluded |

## Per alternative

**1. Rust core as a static library in the ESP-IDF hybrid.** The radio, coex, NimBLE, HTTP server and sleep stay in the hybrid, which already passes every device check. The Rust core crate is
`#![no_std]` with no `alloc`, and its only dependency is `embedded-graphics` 0.8.2 (`c-rust-esphal/core/Cargo.toml`). So it builds as a `staticlib` for
`riscv32imc-unknown-none-elf` with no allocator or runtime. The work is: `extern "C"` wrappers for `App` and the drivers, a blocking `epd::Bus` impl over the hybrid's SPI
bus with a small `block_on` (the trait is `async`, `core/src/epd.rs:24-34`; `embassy-futures` is already a dev-dependency), a panic handler, and an IDF component that links the `.a`. Known patterns:
a `no_std` Rust crate in an IDF component behind a C adapter ([georgik/esp32-idf-nmea-example](https://github.com/georgik/esp32-idf-nmea-example)), and per-`IDF_TARGET` prebuilt archives
([cmp_rs](https://components.espressif.com/components/jays0223/cmp_rs)). Host simulation is unchanged on both sides (the core's host tests, and the hybrid's harness and QEMU).
Debug and flash use `idf.py` as today. The cost: two languages in one image, and the hybrid's `app.c` (179 lines) and the Rust `App` duplicate each other, so one must go.

**2. Rust std on ESP-IDF (`esp-idf-svc`).** The crates moved into the [esp-rs/esp-idf](https://github.com/esp-rs/esp-idf) monorepo, and the old repos are archived
([esp-idf-svc README](https://github.com/esp-rs/esp-idf-svc)). Releases: [esp-idf-svc 0.54.0–0.54.2](https://crates.io/crates/esp-idf-svc) (2026-11-23 to 11-26), esp-idf-sys 0.39.0 with ESP-IDF v6.x
support ([CHANGELOG](https://github.com/esp-rs/esp-idf/blob/master/esp-idf-sys/CHANGELOG.md)). esp-idf-svc has a NimBLE host wrapper (`esp-idf-svc/src/ble.rs`, with gap, gatt and l2cap) and Bluedroid (`src/bt`).
Examples include `ble_gatt_server`, `http_server` and `wifi_async` ([examples](https://github.com/esp-rs/esp-idf/tree/master/examples/src/bin)). Because the radio is IDF's own blob and coex,
our TX defect should not apply. The repo's README says the crates are "a community effort" with "little to no paid developer time" from Espressif, have no HIL tests, and may lag the
latest IDF ([README](https://github.com/esp-rs/esp-idf)). [esp32-nimble](https://crates.io/crates/esp32-nimble) 0.13.0 (2026-09-18) is an alternative BLE wrapper. No esp32c3 WiFi+BLE
issue was found in either tracker. Espressif publishes C3 coex RAM figures: the `bleprph_wifi_coex` example leaves ~178 KB free on defaults and ~248 KB optimized (IDF 5.2.2), and the
release/v5.5 BLE+WiFi provisioning example leaves ~126 KB ([ESP-Techpedia RAM usage](https://docs.espressif.com/projects/esp-techpedia/en/latest/esp-friends/advanced-development/system/ram-usage.html)).
These numbers have room for the 104 KB of frames only after trimming, as the hybrid did. Rust std costs more on top (pthread stacks, std buffers); that cost is unverified.
Async works through `esp-idf-svc`'s async wrappers, and an Embassy executor can run on it. The core crate is reused as is. The radio, HTTP, ADC and sleep glue in `c-rust-esphal/src` must be rewritten.
Debug and flash: `cargo espflash` and IDF's tools. No QEMU story beyond IDF's.

**3. esp-hal/esp-radio at main or an older release.** There is no evidence that any version works on the C3. The radio HIL suite runs on ESP32-C6 and ESP32-S3 only. C3 has a HIL runner,
but not for radio tests ([hil-test-radio README](https://github.com/esp-rs/esp-hal/blob/main/hil-test-radio/README.md),
[chips.json](https://github.com/esp-rs/esp-hal/blob/main/.github/chips.json)). The tracker has no C3 TX, no-ACK or unicast report (gh search). Related open or recent issues:
[#6698](https://github.com/esp-rs/esp-hal/issues/6698) (open) reports TCP throughput 5–8× below IDF. It lists TX queue 3, burst 3, and dynamic TX buffers allocated from the esp-alloc heap that fail
with `ESP_ERR_NO_MEM` and drop frames. [#6397](https://github.com/esp-rs/esp-hal/issues/6397) (C6): BLE connects beside a joined STA only with a 128 KiB heap, not 72 KiB, and stopping the STA kills BLE.
[#6895](https://github.com/esp-rs/esp-hal/issues/6895) (C5): BLE+STA panics when the shared heap runs out. Releases: esp-hal 1.1.0 (2026-04-24), 1.2.0 (2026-09-03), esp-radio
1.0.0-beta.0 (2026-06-03) and beta.1 (2026-09-22) ([releases](https://github.com/esp-rs/esp-hal/releases)). The esp-radio docs say the blobs need opt-level 2 or 3
([docs](https://docs.espressif.com/projects/rust/esp-radio/1.0.0-beta.1/esp32s3/esp_radio/index.html)), and there is a packet dump option (`ESP_RADIO_CONFIG_DUMP_PACKETS` with
`extras/esp-wifishark`). Those are inputs for the root-cause job, not an alternative.

**4. Zephyr.** On main, `ESP32_SW_COEXIST_ENABLE` is on by default when both `BT_ESP32` and `WIFI_ESP32` are enabled
([modules/Kconfig.esp32](https://github.com/zephyrproject-rtos/zephyr/blob/main/modules/Kconfig.esp32)). An older Nordic copy of the docs said "not supported"; that is out of date. The BT
driver adds 25,600 bytes of heap on C3 ([Kconfig.esp32](https://github.com/zephyrproject-rtos/zephyr/blob/main/drivers/bluetooth/hci/Kconfig.esp32)). The C3 board YAML lists
`netif:wifi` but no BT tag ([esp32c3_devkitm.yaml](https://github.com/zephyrproject-rtos/zephyr/blob/main/boards/espressif/esp32c3_devkitm/esp32c3_devkitm.yaml)). Recent Espressif BT fixes
are for other chips ([#124105](https://github.com/zephyrproject-rtos/zephyr/issues/124105), [#122741](https://github.com/zephyrproject-rtos/zephyr/issues/122741)). Releases: v4.5.0 2026-10-28,
v4.3.2 2026-10-30 ([releases](https://github.com/zephyrproject-rtos/zephyr/releases)). Total RAM with WiFi + BLE + HTTP on C3: unverified. Rust on Zephyr builds for `riscv32i-unknown-none-elf` on
RV32 ([CMakeLists.txt](https://github.com/zephyrproject-rtos/zephyr-lang-rust/blob/main/CMakeLists.txt)). Its samples have no networking or BT bindings
([samples](https://github.com/zephyrproject-rtos/zephyr-lang-rust/tree/main/samples)), so radio code stays in C. Zephyr has a strong host story (`native_sim`, Twister) and `west flash`/`west debug`.
The cost: new SPI/I2C/ADC drivers in devicetree form, the Zephyr HTTP server and BT GATT APIs, and new deep-sleep and GPIO-wake handling.

**5. NuttX.** The C3 page lists Bluetooth "Yes" and Wi-Fi "Yes (WPA3-SAE)"
([docs](https://github.com/apache/nuttx/blob/master/Documentation/platforms/risc-v/esp32c3/index.rst)), and has a coex adapter
([esp_coex_adapter.c](https://github.com/apache/nuttx/blob/master/arch/risc-v/src/esp32c3/esp_coex_adapter.c)). The devkit configs are `ble`, `nimble`, `wifi` and `sta_softap`;
none combines WiFi and BLE, so coex on C3 is unverified. Rust: `riscv32imc-unknown-nuttx-elf` is Tier 3 with std
([rustc docs](https://doc.rust-lang.org/rustc/platform-support/nuttx.html)). RAM: unverified. The cost is the same order as Zephyr, with a smaller C3 community.

**6. Arduino-ESP32.** 3.3.13 (2026-11-17) is built on IDF v5.5.6, the same IDF as the hybrid. 4.0.0 shipped 2026-11-19 ([releases](https://github.com/espressif/arduino-esp32/releases));
its IDF base is unverified. The radio stack is the same one the hybrid already uses, so switching gains nothing and adds the Arduino layer. Keep it as reference only (Interleaf).

**Excluded.** [TinyGo espradio](https://github.com/tinygo-org/espradio) lists C3 WiFi, an HTTP server example on XIAO-ESP32C3, and BLE through `tinygo-org/bluetooth`. It says nothing
about WiFi+BLE coex and is young, so the C3 radio risk would be no better known than with esp-radio. MicroPython and Toit: an interpreter heap next to 104 KB of frames and both radios on
~320 KB is not credible without measurements, and none were found (unverified).

## Recommendation

If the esp-radio root-cause job fails, prototype **(1) the Rust core as a static library in the ESP-IDF hybrid** first. It keeps the radio path that already passes on this unit, keeps
the measured RAM budget, and keeps Rust where it pays (drivers and app logic with host tests). Prototype **(2) Rust std on `esp-idf-svc`** only if the team wants Rust end to end.
Zephyr and NuttX cost weeks and give no radio evidence on the C3 that the IDF options do not already give.

Cheapest experiment for each:

1. **Static library:** build `x3-core` as a `staticlib` for `riscv32imc-unknown-none-elf`. Export one function (for example `x3_check_upload(len)`, or `show_splash` into a C-owned buffer). Link it
   into `ab-hybrid` through an IDF component, call it from `app.c`, and run the existing host harness and the QEMU boot. Pass: the build links (no duplicate `compiler_builtins` or panic
   symbols), QEMU shows the same splash, and the app image grows only a few KB. No device needed.
2. **esp-idf-svc:** build the monorepo's `wifi` and `ble_gatt_server` examples merged into one binary with `MCU=esp32c3`, and add `http_server`. Flash it to the X3 and run the same
   TX/ACK test that gave 0/1005 on IDF. Also read `esp_get_free_heap_size()` after got-IP with BLE advertising. Pass: ≤ 1 % no-ACK, and free heap ≥ 104 KB + 50 KB.
   This needs the device, so it comes after the static-library experiment.
