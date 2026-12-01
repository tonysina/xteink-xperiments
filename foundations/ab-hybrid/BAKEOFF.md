# Bake-off build 1: ESP-IDF hybrid (A + vendored freeink X3 drivers)

## 1. Verdict
All 7 app features are in the build. The firmware builds in 30 s with 0 warnings and is 1.09 MB. The freeink `Uc8253X3Driver` and `Uc8279Driver` run unchanged on a 167-line native `EpdBus`, with no Arduino shim.
The whole app layer runs on macOS: a real localhost HTTP server, stdin buttons and BLE text, and a curl e2e test that passes. QEMU boots the device app through splash, text and invert, then waits for `bench` commands; it sleeps only after the idle timeout (15 s in QEMU, e.g. after `bench idle`). See `BENCH-READY.md`.
Nothing has run on an X3. Panel waveforms, radios, RAM with radios on, and sleep current are all unverified.

## 2. What changed
Starting point: a copy of `../a-espidf-native` without `build/`, `build-qemu/`, `.toolchain/`, logs or `sdkconfig`. Against A, excluding host/ and vendor/: **28 files changed, +1106 / −915 lines** (`diff -ruN | diffstat`).
- **Removed** (A's hand port): `main/epd.c` (406), `main/epd.h`, `main/Uc8253X3Luts.h` / `Uc8279X3Luts.h` (310, copied LUTs), `main/radio.c` (scan-only radios).
- **Kept from A:** `sdkconfig.defaults` (identical, RAM settings unchanged), `sdkconfig.qemu`, I2C drivers in `periph.c`, ADC buttons, the power-button deep-sleep wake, and the VER-probe detection (moved to `native/x3_detect.c`). `board.h` moved to `components/freeink-x3/include/`.
- **Vendored, unchanged** (`components/freeink-x3/vendor/`, 2,000 lines): `PanelDriver.h`, `Uc8253X3Driver.{h,cpp}`, `Uc8279Driver.{h,cpp}`, `lut/Uc8253X3Luts.h`, `lut/Uc8279X3Luts.h`, `lut/UltraChipDirectGrayLuts.h`, `include/GrayscaleCapabilities.h`, plus `LICENSE` and `NOTICE`. They are pinned at freeink-sdk `57cd928` and taken with `git show`. `VENDORED.md` lists each file's source path, commit and SHA-256. `check-vendored.sh` re-hashes them (`FREEINK_SDK=… ./check-vendored.sh` also diffs against upstream) and passes.
- **Native display code** (`components/freeink-x3/native/`, 399 lines): `bus/EpdBus.h` + `EpdBus.cpp` (spi_master + gpio + esp_timer, same class API as freeink), `compat/Arduino.h` (19), `compat/BoardConfig.h` (13), `x3_display.cpp` (C API: begin/show/sleep), `x3_detect.c`.
- **App** (`main/`): `app.{c,h}` (pure C: the logic shared with the simulator), `font5x7.h` (an ASCII font drawn for this project), `main.c` (boot, buttons, idle sleep, metrics), `net.c` (WiFi STA + HTTP), `ble.c` (NimBLE GATT), `glue.h`, `wifi_config.h.in`.
- **Host** (`host/`, 372 lines): `Makefile`, `sim_main.c`, `fake_platform.c`, `test_app.c`, `e2e.sh`.

**Arduino surface of the vendored files.** Four files include `<Arduino.h>`: `PanelDriver.h`, `Uc8279Driver.cpp`, `Uc8253X3Luts.h` and `UltraChipDirectGrayLuts.h`. They make **5 Arduino calls**: `delay(200)` in Uc8253X3Driver.cpp:240, and `millis()` ×2, `digitalRead()` ×1 and `delay(1)` ×1 in Uc8279Driver.cpp:195-196. They also use `HIGH` ×1 and `PROGMEM` ×32 (30 in Uc8253X3Luts.h, 2 in UltraChipDirectGrayLuts.h).
`native/compat/Arduino.h` covers exactly these names: `delay` is `vTaskDelay` (at 1 kHz ticks), `millis` is `esp_timer`, `digitalRead` is `gpio_get_level`, and `PROGMEM` is empty. It defines nothing else. Both drivers also read `BoardConfig::ACTIVE.displayWidth/displayHeight/displaySpiHz`; `compat/BoardConfig.h` supplies X3 values 792×528 at 10 MHz.
The vendored `#include "../bus/EpdBus.h"` resolves to the native bus because the component adds the include path `native/compat`.

**Language: C for the app, C++ only in the display component.** The vendored drivers are C++, so `EpdBus` must be a C++ class with the same name. Everything else (A's drivers, NimBLE, esp_http_server, WiFi) is a C API, and plain C lets the same `app.c` compile on the host with `cc`, without C++ or IDF stubs.

## 3. Feature status
| # | Feature | Status | Note |
|---|---|---|---|
| 1 | Boot: detect, full refresh, splash | done-in-build | VER probe picks `uc8253X3Driver()` or `uc8279Driver()`. Full refresh of the build name, panel and free heap. Not run on a panel. |
| 2 | WiFi STA | done-in-build | SSID and password come from env `X3_WIFI_SSID`/`X3_WIFI_PASS` at configure time, through a header generated in `build/`. The default SSID is `X3-Lab`. Reconnects after a disconnect. Never connected (no radio in sim or QEMU). |
| 3 | HTTP `POST /image`, `GET /status` | done-in-build | Rejects with 400 unless Content-Length is 52,272 (chunked uploads too). The body goes straight into the back buffer, then a FAST refresh. `/status` returns every field the spec asks for, plus the boot and heap marks. Tested with curl against the host simulator. On the device it is compile-verified only. |
| 4 | Buttons | done-in-build | confirm = FULL refresh; back = invert + FAST; left/right = swap framebuffers + FAST; power = sleep now. Uses A's ADC ladder thresholds (from freeink), now unit-tested on the host. |
| 5 | BLE `X3-AB` | done-in-build | Battery Service 0x180F/0x2A19 (read, SoC from BQ27220). Custom service `5a3e0001-…` with a writable characteristic `5a3e0002-…` (write / write-no-rsp, ≤200 B; longer writes get INVALID_ATTR_VALUE_LEN). The main task draws the text, so a refresh never blocks the NimBLE host task. Non-ASCII UTF-8 shows as `?`. |
| 6 | Idle deep sleep | done-in-build | Sleeps after 5 min with no button, HTTP or BLE activity. Panel `deepSleep`, then GPIO3 LOW wake. QEMU reaches `esp_deep_sleep_start` after its 15 s idle timeout (`bench idle`). The simulator tests the timer with `SIM_IDLE_MS`. |
| 7 | Instrumentation | done-in-build | Serial `[boot] first frame at N ms`, `[refresh] kind=… ms=…` per refresh, and `[heap] wifi up / ble up / first http` (free, min, largest). The same values are in `/status`. |

Not done (not asked): grayscale, SD, BLE HID, OTA, TLS.

## 4. Build evidence
Toolchain: A's ESP-IDF v5.5.6, used read-only (`IDF_TOOLS_PATH=../a-espidf-native/.toolchain/tools`, `. ../a-espidf-native/.toolchain/esp-idf/export.sh`).
```
$ rm -rf build sdkconfig && time idf.py set-target esp32c3 build > build.log
x3_bakeoff_ab.bin binary size 0x109260 bytes. Smallest app partition is 0x177000 bytes. 0x6dda0 bytes (29%) free.
idf.py set-target esp32c3 build  153.55s user 116.45s system 891% cpu 30.275 total
$ grep -c 'warning:' build.log      -> 0
$ idf.py -B build-qemu -D SDKCONFIG=build-qemu/sdkconfig -D SDKCONFIG_DEFAULTS="sdkconfig.defaults;sdkconfig.qemu" -D X3_QEMU=1 build
x3_bakeoff_ab.bin binary size 0x38eb0 bytes ...      (0 warnings)
$ make -C host                       -> sim + test_app, 0 warnings (-Wall -Wextra)
```
**Clean build: 30.3 s wall, 0 warnings**, including the vendored C++. The first build had 6 warnings, all `-Wmissing-field-initializers` in my `EpdBus.cpp`, now fixed.

## 5. Measurements
| Metric | Value | Source |
|---|---|---|
| App image | **1,086,048 B** (0x109260), 71 % of the 1.5 MB partition. A: 1,026,112 B | build output |
| Flash code / rodata | 820,608 / 158,516 B | `idf.py size` |
| Static DRAM | **125,548 of 321,296 B** (IRAM .text 91,768 + .data 14,492 + .bss 19,288). A: 124,118 | `idf.py size` |
| Display component | `libfreeink-x3.a` 13,088 B, of which 100 B DRAM | `idf.py size-components` |
| HTTP server | `libesp_http_server.a` 10,507 B flash | same |
| Heap regions at boot (no-radio build) | 330,788 B (191 + 113 + 10 + 7.8 KiB) | QEMU-measured, `heap_init` |
| Free heap after splash (2 framebuffers; the SPI bus and its 4 KB bounce buffer are skipped in QEMU) | **206,532 B, largest block 114,688** | QEMU-measured, `[heap] splash` |
| Free heap after the QEMU script (text + invert) | 206,532 B, min 206,532 | QEMU-measured |
| Boot to first frame | 673 ms. It includes the 300 ms BUSY timeout in the VER probe and the I2C probe timeouts, and no SPI refresh | QEMU-measured |
| Boot to first frame, refresh ms | 1 ms / 0-2 ms (fake PBM display) | host-measured; says nothing about the device |
| Heap after WiFi up, after BLE up, after first HTTP request | **unmeasured** | Needs the radio build, which QEMU cannot run (ADC2 calibration hang, see A). Estimate: about 60 KB free with WiFi+BLE+httpd+2 frames (A's ~70 KB estimate minus the httpd task and sockets). Unverified. |
| Refresh durations on the panel | **unmeasured** | Needs a panel |

## 6. Simulator and tests
Run all of these from `ab-hybrid/`. `sim-out/` is gitignored.
```
$ make -C host test        -> all host unit tests passed      (ASan + UBSan)
$ host/e2e.sh              -> e2e OK: 7 frames: 01-splash-full.pbm, 02-http-image-fast.pbm, 03-btn-back-fast.pbm,
                              04-btn-left-fast.pbm, 05-btn-right-fast.pbm, 06-ble-text-fast.pbm, 07-btn-confirm-full.pbm
$ host/build/sim 8080      # interactive: curl --data-binary @img.bin localhost:8080/image ; curl localhost:8080/status
                           # stdin: btn confirm|back|left|right|power, ble <text> ("\n" = newline), quit
```
- **Unit tests** (`host/test_app.c`): upload size validation (exact, ±1, 0, missing), invert, double invert, left/right swap after an upload, the confirm refresh kind, text layout (word wrap, hard break, `\n`, UTF-8 to `?`, 200-byte cap, row limit, empty), the ADC ladder for all 6 buttons, power and one boundary value, `/status` JSON (null temperature), and glyph pixels and edge clipping.
- **e2e** (`host/e2e.sh`): starts the sim on port 18080 with a FIFO on stdin. It POSTs a 52,272-byte pattern with curl (200), a 100-byte body (400), and GETs `/status`. It presses back, left, right and confirm, then writes BLE text with UTF-8, and a 201-byte text (rejected). It closes stdin and waits for the idle sleep (`SIM_IDLE_MS=3000`). It then checks byte for byte: the uploaded frame equals the POSTed bytes; back equals the bitwise inverse; left equals the splash; right equals the inverse again; the BLE and confirm frames are the same non-blank text; the JSON fields are right; and the log shows the rejection and the sleep.
- **Frames** (PBM P4, 792×528): `sim-out/01-splash-full.pbm` … `sim-out/07-btn-confirm-full.pbm`, plus `sim-out/unit/*.pbm` from the unit tests. I converted the splash and BLE-text frames to PNG and checked them by eye.
- **QEMU** (`./qemu-bench.sh <port>`, log `qemu-bench.log`; the older `qemu-serial.log` is from the pre-bench build): runs the same `app.c` on the real IDF/FreeRTOS. Boot, the I2C probes (no devices, handled), the VER probe (`00 00 00`, so the UC8253 default), splash, the BLE-text path, the back/invert path and the heap log. It then stays up for `bench` commands and HTTP over open_eth; it enters `esp_deep_sleep_start` only after the 15 s QEMU idle timeout (for example after `bench idle`), not by itself at the end of the script. Panel SPI, ADC and radios are skipped (`X3_QEMU`).

## 7. Simulation fidelity
**The host simulator covers:** all app logic as compiled C (`app.c` is the same file the firmware builds); HTTP semantics (size check, partial body, JSON); button actions; BLE text rules (200-byte cap, UTF-8); the double-buffer swap; idle-sleep timing; and the exact frame bytes sent to the display API.
**The host simulator replaces with fakes:** the HTTP server (a small POSIX socket loop instead of esp_http_server); BLE (stdin instead of NimBLE GATT); sensors (fixed: 87 %, −120 mA, 23.25 °C); heap (reported as 0); and the display (a PBM writer).
**QEMU covers:** boot on ESP-IDF 5.5.6 and FreeRTOS, `app_main`, I2C driver error paths, the bit-banged VER probe code path, heap with two framebuffers, the mutex and task structure of the main loop, and the deep-sleep entry.
**Neither covers:**
- The panel. `EpdBus` timing and CS framing, the X3TwoPhase BUSY behavior, waveforms, ghosting, the actual FULL/FAST durations, the UC8279 path and the VER result on real silicon. The vendored drivers were never executed, not even against a recording fake bus.
- Radios. WiFi association and retry, NimBLE GATT (long writes over a small MTU, the Battery read), coexistence, and every heap number with radios on.
- ADC ladder voltages on this unit, the power-button pull-up in deep sleep, sleep current, and wake.
- esp_http_server specifics: draining a rejected body, recv timeouts, and the 6 KB handler stack during a refresh.

**What must be true before a first flash:**
1. A byte-stream test passes. It builds `native/EpdBus.cpp` and both vendored drivers on the host against a recording GPIO/SPI fake, records (DC, CS, byte) for begin + FULL + FAST + deepSleep, and compares with freeink's own `EpdBus.cpp` running under its host stubs. This is the cheapest check that the native bus framing matches.
2. A radio build runs somewhere: QEMU with the ADC2 calibration patched out, or a spare ESP32-C3 devkit (not the X3). It reports `[heap] wifi up / ble up / first http`, and free heap stays at or above about 40 KB.
3. HTTP is tested on the real esp_http_server, on a devkit or QEMU with open_eth: a wrong-size upload, a slow upload, and 20 uploads in a row with no heap loss.
4. BLE writes of 20, 180 and 200 bytes from a phone reach `app_text` on a devkit.
5. The user agrees on the recovery plan (a full flash backup) as part of the hardware decision. It is not written here, by request.

## 8. Risks and open questions
- **The native `EpdBus` is the new single point of failure.** Its framing (DC before CS, its own CS pulse for `cmd`, one CS-low burst per plane, 1 s / 30 s BUSY limits) is copied from freeink, but it is unverified. The same risk sank the from-scratch driver in bring-up doc 2.4. The mitigation is check 1 in section 7.
- **The BUSY wait polls every 1 ms.** freeink uses a BUSY-edge ISR in `waitRefreshComplete`. It works the same but uses more CPU and power during a refresh (`shortcut:` comment in `bus/EpdBus.h`).
- **`turnOff=true` on every refresh.** The rails drop after each frame (better idle power), and each refresh pays the PON time. CrossPoint may keep the rails up for page turns. Measure both.
- **A failed upload overwrites the previous image.** The body goes straight into the back buffer to save 52 KB of RAM (`shortcut:` comment in `net.c`).
- **RAM with radios is unknown.** httpd adds a 6 KB task plus socket buffers to A's estimate. If it is tight: turn off the NimBLE central and observer roles (kept on as A had them), or shrink LWIP buffers.
- **Credentials.** Changing the env vars needs `idf.py reconfigure`. Quotes or backslashes in a password break the generated header. The password ends up in `build/` (gitignored) and in the firmware image.
- **Detection is still A's port** of `XteinkDetect` (not vendored, because that file uses Arduino throughout). Inconclusive probes default to UC8253.
- **Upstream updates** now mean a file copy plus re-running `check-vendored.sh`. If freeink changes the `EpdBus` API or `BoardConfig` fields the drivers use, the native bus and compat headers must follow. The build fails loudly in that case.
- **Open question:** should the e2e test become the shared bake-off harness, so the Rust build's simulator runs the same curl script against the same port and frame names?
