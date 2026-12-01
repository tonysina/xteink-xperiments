# Foundation options A, B, C: comparison (2026-12-01)

Sources: `a-espidf-native/REPORT.md`, `b-espidf-freeink/REPORT.md`, `c-rust-esphal/REPORT.md`.
Workers: A and B on Claude Opus 5.5, C on GPT-6.2 (so model differences may affect C's report).
Nothing has run on hardware. All free-heap numbers with radios on are estimates.

| | A: ESP-IDF native (C) | B: ESP-IDF + freeink shim (C++) | C: Rust esp-hal + Embassy |
|---|---|---|---|
| Builds, warnings | Yes, 0 warnings | Yes | Yes |
| Clean build | 34 s | 31 s | 15 s |
| App image | 1.03 MB | 1.17 MB | 0.71 MB |
| Toolchain on disk | 3.6 GB | 3.6 GB | ~1 GB |
| Display driver | Hand port to C (UC8253 + UC8279d, B/W) | freeink drivers unchanged (both panels) | Hand port to Rust (UC8253 only, UC8279d detected but no drawing) |
| Free heap, WiFi+BLE+2 frames (est.) | ~70 KB (sdkconfig tuned) | ~15-45 KB (defaults, not tuned) | ~51-61 KB |
| Ran in QEMU | Yes (no SPI/ADC/radio) | Yes (no SPI/radio) | No |
| BLE HID | Missing (~300 lines NimBLE) | Missing (~1 day) | Missing (immature stack, most work) |
| Main debt | Driver fork drifts from freeink | Arduino shim imitation, unpinned SDK, upstream breakage | Unstable APIs, crate churn, driver fork |
| Effort to hardware-working | 3-5 days | 2-4 days | 3-6 days |

## Findings that change the picture

1. **The RAM gap between A and B is configuration, not foundation.** Both use ESP-IDF 5.5.6. A trimmed WiFi
   buffers and IRAM options in `sdkconfig.defaults`; B used defaults. B can apply A's settings.
2. **The X3 drivers barely touch Arduino.** Verified by grep: `Uc8253X3Driver.cpp` has 1 Arduino call and
   `Uc8279Driver.cpp` 2. Almost all (~90) are in `bus/EpdBus.cpp` (764 lines). So the device-verified
   drivers and LUTs can be kept verbatim, with only `EpdBus` rewritten on `spi_master`/`gpio`.
3. **A and C both hand-ported the driver protocol**, so neither reuses the tested driver code as is.

## Recommendation: A-prime (hybrid of A and B)

Native ESP-IDF like A (A's sdkconfig, native I2C sensor drivers, no Arduino shim), but vendor
freeink-sdk's `Uc8253X3Driver`, `Uc8279Driver` and LUT files **unchanged** at a pinned commit, and write
only a native `EpdBus` (about 2-3 days per B's report). This keeps the proven protocol code, drops the shim
debt, and makes upstream fixes a file copy, not a re-port.

C stays the fallback if we later want Rust: the smallest image and fastest build, but the least mature BLE,
unstable APIs and no UC8279d drawing. Revisit only if A-prime's RAM proves too tight.

## Next steps (decided 2026-12-01)

Both the ESP-IDF hybrid (`ab-hybrid/`) and the Rust build (`c-rust-esphal/`) are being built to the same
bake-off app and host simulator. They are the foundations for all planned work. Everything stays in
simulation (host simulator, QEMU): test as much as possible there first; flash the X3 only once a build reaches an agreed readiness point.

## Bake-off result (2026-12-01)

Both builds implement the same bake-off app (see `ab-hybrid/BAKEOFF.md`, `c-rust-esphal/BAKEOFF.md`) and both pass the
same host end-to-end harness (curl upload, wrong-size 400, `/status`, buttons, BLE text, 7 frames). Both are kept as
foundations. Which ideas suit which build is recorded per idea in `IDEAS.md` and `ideas.html` (field "Build").

| | ESP-IDF hybrid | Rust |
|---|---|---|
| Image / clean build | 1.09 MB / 30 s, 0 warnings | 0.80 MB / 11 s, 0 warnings |
| Display drivers | reference C++ drivers vendored unchanged on a 167-line native bus | Rust port; host test proves an identical byte stream to the reference drivers |
| QEMU | boots splash, text, invert, sleep (206 KB free after splash, radios off) | hangs in `esp_rtos::start` (QEMU lacks a software-interrupt register) |
| RAM with radios | unmeasured (A's estimate ~70 KB free) | unmeasured (projection 40-50 KB; main heap cut to 88 KB) |
| Open pre-flash check | byte-stream test of the native bus | QEMU gap; esp-hal bus timing |
