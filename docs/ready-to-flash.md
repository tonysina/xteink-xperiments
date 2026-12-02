# Ready-to-flash checklist (X3, M2 / issue #6)

Status key: `done` (evidence cited), `open` (not done), `on device` (only the X3 can check it).

## Rule

Do not flash anything without the user's explicit go-ahead.
This checklist is necessary, not sufficient.
Passing every item does not mean the unit is safe to flash.

## Both builds

| # | Item | Why | How to check | Status |
|---|---|---|---|---|
| 1 | HTTP wrong-size upload is rejected (sim) | A bad image must not reach the panel. | Run the sim e2e script. | done: `foundations/ab-hybrid/host/e2e.sh:27`; `foundations/c-rust-esphal/sim/e2e.py:49` (POST /image 200 case; wrong-size case not re-run) |
| 2 | HTTP on the real server: wrong size, slow upload, 20 uploads, no heap loss | The sim uses host sockets, not the device server. | Upload on a devkit or QEMU open_eth. Read heap after each run. | open (BAKEOFF §7 item 3) |
| 3 | QEMU reaches the splash and logs heap | Proves the boot path with radios stubbed. | Run the QEMU script. Read `@M heap_free` lines. | done: `foundations/ab-hybrid/qemu-bench.log`; `foundations/c-rust-esphal/BENCH-READY.md` §1 |
| 4 | Heap after WiFi, BLE and HTTP: at least 40 KB (ESP-IDF), 20 KB (Rust) | Radios use RAM that QEMU does not model. | Read `heap_*` at `after_wifi`, `after_ble`, `after_http`. | open (#4) |
| 5 | BLE writes of 20, 180 and 200 bytes reach app text | MTU negotiation and ATT long writes are unverified. | Write from a phone. Check `ble_write`. | open (#5) |
| 6 | WiFi drop and reconnect | Radio recovery is unmeasured. | Run `bench wifi-drop` on the device. | on device (#5) |
| 7 | Full 16 MB flash backup is taken | It is the only way back after a bad flash. | Read the full flash to a file. | on device |
| 8 | Backup SHA-256 is verified | A corrupt backup is not a backup. | Hash the file. Read flash again and compare hashes. | on device |
| 9 | Restore is proven on this unit | An untested restore may fail when needed. | Write the backup back. Boot. Check the splash. | on device |
| 10 | Recovery plan is agreed by the user | BAKEOFF §7 item 5: the plan is not written here. | The user confirms the plan in writing. | open |
| 11 | Credentials come from build env only | No secret may sit in source. | Search source for literal passwords. Set `X3_WIFI_PASS` at build. | done: `foundations/ab-hybrid/main/CMakeLists.txt:12`; `foundations/ab-hybrid/main/net.c:2`; `foundations/c-rust-esphal/src/radios.rs:27` |

Count: done 3, open 4, on device 4 (11 items).

## ESP-IDF hybrid (`foundations/ab-hybrid`)

| # | Item | Why | How to check | Status |
|---|---|---|---|---|
| 1 | Byte-stream test of native `EpdBus` against the freeink bus | The new bus framing has never run. | Host test with a recording GPIO/SPI fake. Compare (DC, CS, byte) for begin, FULL, FAST and deepSleep. | done: PR #52, `foundations/ab-hybrid/host/test_epdbus.cpp` matches `c-rust-esphal/fidelity/expected/*.txt` byte for byte (159 + 104 lines) and checks freeink's CS/DC/reset/BUSY rules |
| 2 | BUSY-wait gap | Native bus polls BUSY with a 1 s window. Freeink's own `EpdBus.cpp` (not vendored) waits on a BUSY interrupt with a 20 ms window. | Compare refresh wait timing on device. Add the ISR if CPU or power matters. | open (`native/bus/EpdBus.h:54`; `native/EpdBus.cpp:121-126`; freeink 20 ms not found in vendored source) |
| 3 | I2C timeouts | A stuck sensor must not block the main loop. | Hold the bus. Check the read returns an error in 50 ms. | open (`main/periph.c:17` sets 50 ms; no test run) |
| 4 | Failed upload keeps the previous image | A rejected body must not show a partial frame. | Send a broken upload. Check the old image stays. | done: PR #53, `back_bad` flag in `main/app.c`; `host/test_app.c` test_failed_upload, `host/e2e.sh` broken-upload step |
| 5 | Panel detect: inconclusive probe defaults to UC8253 | A wrong driver draws a wrong image. | Read the VER result on the device. | on device |
| 6 | Clean build, 0 warnings | Baseline for the image. | `idf.py build`. | done: `foundations/ab-hybrid/BENCH-READY.md` §3 |

Count: done 3, open 2, on device 1 (6 items).

## Rust esp-hal (`foundations/c-rust-esphal`)

| # | Item | Why | How to check | Status |
|---|---|---|---|---|
| 1 | Byte-stream of both Rust drivers matches the C++ bytes | Proves the command and data framing. | `cargo test` fidelity test. | done: `core/tests/fidelity.rs`; `fidelity/expected/uc8253.txt`, `uc8279.txt`; `BENCH-READY.md` §3 |
| 2 | Logic-analyser capture of first `begin()` matches `fidelity/expected` | The sim does not check the wire. | Capture CS, DC and SPI. Compare. | on device |
| 3 | I2C timeouts of 50 ms | A stuck sensor must not block. | Hold the bus. Check `[i2c] 0xNN timeout` and reading `None`. | done: `src/sensors.rs:8`; QEMU log shows `[i2c] 0x6b timeout` (`BENCH-READY.md`, qemu section) |
| 4 | BUSY wait: 1 s LOW, 30 s HIGH, then `BusyStuck` | Timing is untested. C++ asserts at 50 ms. | Measure BUSY on the device. | open (`BAKEOFF.md` §8) |
| 5 | Heap and stack margin with radios | Main heap is 84 KB. Radio RAM is unknown. | Read `heap_min` and `stack_hwm` after HTTP. | open (`PARITY.md`) |
| 6 | picoserve 52 KB upload, socket and 3 s read timeout | The sim uses std TCP. | Slow upload from a client on the device. | open (`BAKEOFF.md` §7) |
| 7 | UI mutex held during refresh | A button poll waits behind a refresh. | HTTP write during a refresh. | open (`BAKEOFF.md` §8) |
| 8 | BLE 20, 180 and 200 bytes; a longer write is rejected | ATT long writes are not enabled. | Phone write on the device. | open (#5) |
| 9 | Unknown panel ID runs headless; floating SDA selects UC8253 | A wrong panel path. | Read the panel ID on the device. | on device |

Count: done 2, open 5, on device 2 (9 items).

## First session order

1. Get the user's explicit go-ahead. Do not start before it.
2. Connect the X3 by USB. Open the serial port without touching DTR or RTS.
3. Record the chip ID and the eFuse state (#12).
4. Read the full 16 MB flash to a backup file.
5. Compute the SHA-256 of the backup. Read the flash again and compare the hashes.
6. Restore the backup. Boot. Confirm the splash appears. This proves the restore.
7. The user chooses one build: ESP-IDF hybrid or Rust.
8. Build the chosen build with `X3_WIFI_SSID` and `X3_WIFI_PASS` set.
9. Flash only the chosen build.
10. Watch serial for `[heap]` lines after boot.
11. Watch serial for `[i2c] timeout` lines and sensor values.
12. Watch the splash refresh. Note its duration.
13. Send one wrong-size upload. Expect HTTP 400 and the old image.
14. Stop at the first error. Restore the backup if the unit does not boot.
