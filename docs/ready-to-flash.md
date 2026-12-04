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
| 2 | HTTP on the real server: wrong size, slow upload, 20 uploads, no heap loss | The sim uses host sockets, not the device server. | Upload on a devkit or QEMU open_eth. Read heap after each run. | ESP-IDF done 2026-12-02 (see Device results); Rust open |
| 3 | QEMU reaches the splash and logs heap | Proves the boot path with radios stubbed. | Run the QEMU script. Read `@M heap_free` lines. | done: `foundations/ab-hybrid/qemu-bench.log`; `foundations/c-rust-esphal/BENCH-READY.md` §1 |
| 4 | Heap after WiFi, BLE and HTTP: at least 40 KB (ESP-IDF), 20 KB (Rust) | Radios use RAM that QEMU does not model. | Read `heap_*` at `after_wifi`, `after_ble`, `after_http`. | ESP-IDF done 2026-12-02 (see Device results); Rust open |
| 5 | BLE writes of 20, 180 and 200 bytes reach app text | MTU negotiation and ATT long writes are unverified. | Write from a phone. Check `ble_write`. | ESP-IDF done 2026-12-02 (see Device results); Rust open |
| 6 | WiFi drop and reconnect | Radio recovery is unmeasured. | Run `bench wifi-drop` on the device. | ESP-IDF done 2026-12-02 (see Device results); Rust open |
| 7 | Full 16 MB flash backup is taken | It is the only way back after a bad flash. | Read the full flash to a file. | done 2026-12-02: `backups/x3_interleaf_20261202-1202_b.bin` (Interleaf, gitignored; not committed) |
| 8 | Backup SHA-256 is verified | A corrupt backup is not a backup. | Hash the file. Read flash again and compare hashes. | done 2026-12-02: reads A and B differ only in sector 0x00b000 (`nvs`, written by Interleaf at boot between reads); all other sectors match. Hashes in `backups/x3_interleaf_20261202-1202.sha256` |
| 9 | Restore is proven on this unit | An untested restore may fail when needed. | Write the backup back. Boot. Check the splash. | done 2026-12-02: `esptool write-flash 0x0` of read B, hash verified; serial shows app loaded from 0x10000 and panel refreshes |
| 10 | Recovery plan is agreed by the user | BAKEOFF §7 item 5. | The user confirms `docs/recovery.md` in writing. | done 2026-12-02: user approved `docs/recovery.md` |
| 11 | Credentials come from build env only | No secret may sit in source. | Search source for literal passwords. Set `X3_WIFI_PASS` at build. | done: `foundations/ab-hybrid/main/CMakeLists.txt:12`; `foundations/ab-hybrid/main/net.c:2`; `foundations/c-rust-esphal/src/radios.rs:27` |

Count: done 7, open 3, on device 1 (11 items).

## ESP-IDF hybrid (`foundations/ab-hybrid`)

| # | Item | Why | How to check | Status |
|---|---|---|---|---|
| 1 | Byte-stream test of native `EpdBus` against the freeink bus | The new bus framing has never run. | Host test with a recording GPIO/SPI fake. Compare (DC, CS, byte) for begin, FULL, FAST and deepSleep. | done: PR #52, `foundations/ab-hybrid/host/test_epdbus.cpp` matches `c-rust-esphal/fidelity/expected/*.txt` byte for byte (159 + 104 lines) and checks freeink's CS/DC/reset/BUSY rules |
| 2 | BUSY-wait gap | Native bus polls BUSY with a 1 s window. Freeink's own `EpdBus.cpp` (not vendored) waits on a BUSY interrupt with a 20 ms window. | Compare refresh wait timing on device. Add the ISR if CPU or power matters. | done 2026-12-02: all waits complete (PON 127 ms, DRF 423 ms avg / 934 ms max, POF 52 ms); the 1 s limit is only for the BUSY edge, completion has 30 s; polling yields with `delayMs(1)`. ISR not needed for function; power effect unmeasured |
| 3 | I2C timeouts | A stuck sensor must not block the main loop. | Hold the bus. Check the read returns an error in 50 ms. | open (`main/periph.c:17` sets 50 ms; no test run) |
| 4 | Failed upload keeps the previous image | A rejected body must not show a partial frame. | Send a broken upload. Check the old image stays. | done: PR #53, `back_bad` flag in `main/app.c`; `host/test_app.c` test_failed_upload, `host/e2e.sh` broken-upload step |
| 5 | Panel detect: inconclusive probe defaults to UC8253 | A wrong driver draws a wrong image. | Read the VER result on the device. | done 2026-12-02: VER reads `FF FF FF` (probe inconclusive) and the default UC8253 is correct for this unit (Interleaf also caches UC8253). Detection itself does not work on this unit |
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

## Unit record (2026-12-02)

- ESP32-C3 (QFN32) rev v0.4, 16 MB flash (manufacturer 0x85, device 0x2018).
- eFuses: secure boot off, flash encryption off, download mode and USB-Serial-JTAG enabled. Full dump: `backups/x3_efuse_20261202.txt`.
- Running firmware at backup: Interleaf. Partitions: nvs 0x9000, otadata 0xe000, app0 0x10000 (8 MB), fonts 0x810000, spiffs 0xfb0000, coredump 0xff0000.
- Interleaf reports panel `UC8253` (cached detect).
- Before any esptool command, check that no other process holds the port: `lsof /dev/cu.usbmodem*`. A running serial capture makes esptool fail just after "Connected".

## Device results: ESP-IDF hybrid (2026-12-02)

Unit as in the Unit record. Final build: `e7606ca` plus the fixes below. Logs: `backups/ab-hybrid_device_*_20261202.log` (gitignored).

Fixes made on the device:
1. RAM: 6.9 KB free after BLE init, and WiFi auth failed for lack of memory (`m f auth`). `sdkconfig.defaults` now trims the BLE controller and NimBLE (no BLE 5 extended advertising, no scanning, 2 controller roles, smaller buffers), turns off SoftAP, runs the BT controller and PHY from flash, and caps WiFi dynamic RX buffers at 8.
2. HTTP: a stalled upload held the app lock forever (`HTTPD_SOCK_ERR_TIMEOUT` then `continue`). It now drops after 3 s with no data (`recv_wait_timeout = 3`).
3. Temperature: the RTC reads `0x80` (-128 C). Readings outside -40..85 C now report `null`.
4. Buttons: the main loop polled buttons between refreshes, so a press during a 0.65–2.4 s refresh was lost. A 20 ms button task now collects presses (`main/main.c`, with a `shortcut:` note on repeated presses). Each press logs `[btn] down=… adc1=… adc2=…`.

| Check | Result |
|---|---|
| Heap (target 40 KB) | after BLE 52.9 KB, after WiFi 51.1 KB (47.6 KB with the button task), steady under HTTP 49.2 KB; lowest seen 38.2 KB during uploads |
| HTTP | good 200 (0.39 s); wrong size 400; slow 26 s upload 200; stall dropped after 3.2 s; 20 uploads 200, no heap loss |
| Failed upload | no refresh after the two aborted bodies: the old image stays |
| BLE | MTU 247; 20, 180 and 200 B accepted; 201 B rejected (Invalid Attribute Value Length); write to frame 7–19 ms |
| WiFi | connects in 2.7 s; `bench wifi-drop` reconnect 2.1 s |
| Display | full refresh 2.09 s, fast 0.65 s; the first fast refresh after boot takes 2.43 s; render 1.2–3.0 ms |
| Boot | first frame 2.37 s after `app_main` |
| Buttons (7) | front 1–4 = Back/Confirm/Left/Right, adc1 ≈ 3672 / 2809 / 1555 / 4; rockers = Up/Down, adc2 ≈ 2319 / 5 (decoded, not used by the app); Power on GPIO3. 12 quick presses (220–580 ms apart, during refreshes) gave 12 refreshes |
| Sleep / wake | idle sleep after 5 min and Power-button sleep both work; Power wakes and the app boots to the splash. Wake cause not captured (USB returns after the early boot lines) |
| Not tested | I2C hold-the-bus (needs a wire on SDA); sleep current (needs a meter) |

## Device results: Rust esp-hal (2026-12-02, in progress)

Flashed with `espflash flash` (bootloader, partition table, app). Logs: `backups/rust_device_*_20261202.log` (gitignored).

| Check | Result |
|---|---|
| Heap (target 20 KB) | after BLE 78.7 KB, after WiFi 77.8 KB, lowest 73.6 KB |
| Main stack | 4.2 KB unused after WiFi (`stack_hwm`) |
| BLE | `X3-C`: MTU 247; 20, 180 and 200 B accepted; 201 B rejected; write to frame 2–4 ms |
| Display | full refresh 1.87 s, fast 0.48 s; the first fast refresh after boot takes 2.08 s; render 0.9–4.7 ms |
| Boot | first frame 312 ms after `esp_hal::init` (fixed: it read the timer before init and logged 4291230 ms) |
| WiFi | **open, blocking**: see below |
| IMU | QMI8658 raw accel `[32767, 32767, 17659]`: X and Y saturated; not investigated |

WiFi (blocking all HTTP checks): the Rust build associates (often after several `AuthenticationExpired` failures, up to ~40 s) and gets a DHCP address, but no unicast frame it sends reaches the Mac. A driver wrapper (kept outside the repo) showed: received frames reach the stack, including TCP SYNs addressed to the X3; the stack sends correct SYN-ACKs (MACs, IP and TCP checksums verified on the Mac); the Mac never receives them. Broadcast frames (DHCP, ARP requests) do arrive. ESP-IDF on the same unit, network and access points works. Ruled out: BLE coexistence (also with `coex` compiled out), WiFi power save (`None` and `Minimum`), TX power (esp-radio default 5 dBm and 15 dBm), access point choice (all-channel scan), the stack not being polled. Not answering ping is expected: embassy-net builds smoltcp without `auto-icmp-echo-reply`. Later the same day:
- Mac packet capture: a unicast ARP reply from the X3 arrives; no SYN-ACK ever arrives.
- TX counters in a vendored esp-radio (`wifi-diag` feature, `checkpoints/rust-wifi-tx-diag.md`): the blob accepts every frame (0 errors), but 50–70 % of TX-done callbacks report no ACK, on esp-radio 1.0.0-beta.1 and on 0.18.0 (esp-phy 0.3/0.2, esp-wifi-sys 0.3/0.2). 802.11b/g only: same.
- Same counter on the ESP-IDF build (temporary `esp_wifi_set_tx_done_cb`): **1005 TX done, 0 no-ACK**, all HTTP passes.
- So the Rust stack's radio fails at the physical layer on this unit; the cause is in something both esp-radio versions share and ESP-IDF does not (PHY/RF init, clock setup). Not yet isolated.
- The port to esp-radio 0.18 (esp-hal 1.1.2, esp-rtos 0.3.0, `checkpoints/rust-esp-radio-018.md`) is kept. It exposed a stack overflow on the first device HTTP request (request bytes in the trap registers); the main heap arena went from 84 KB to 72 KB, giving the stack 31.5 KB, and the crash is gone.
- 2026-12-03: radio bring-up comparison with ESP-IDF (`docs/radio-diag/rust-radio-init-diff.md`) found the PHY blob, init data, BBPLL and clock gates identical, and three differences. Fix candidates for all three were linked and active (`phy-hooks`, `phy-track`, `rtc-dbias`; rtc 26 / dig 27 from eFuse): **10 of 19 no-ACK, HTTP fails**. A build that never reads the button ADC: **17 of 24 no-ACK**. None of these is the cause. Fallbacks: `foundations/ALTERNATIVES.md`.

## Device results: Rust std on ESP-IDF RAM test (`foundations/d-rust-idf`, 2026-12-03)

esp-idf-svc 0.54.2, ESP-IDF 5.5.6, NimBLE through esp-idf-svc, same RAM trims as `ab-hybrid`. WiFi STA, BLE `X3-R`, HTTP `/status` and `/image`, two 52,272-byte framebuffers; no display, buttons, sensors or sleep.

| Check | Result |
|---|---|
| Heap free by stage | boot 278,784; after framebuffers 170,944; after WiFi 124,720; after BLE 82,344; after HTTP 68,240 B |
| Heap under load | steady 68–72 KB free, minimum 56,320 B, largest block 55–61 KB (C build: 47–50 KB, minimum 38 KB) |
| HTTP | 3/3, full suite 22 × 200 (wrong size 400, slow upload, stall dropped, 20 uploads) |
| BLE | MTU 247; 20, 180 and 200 B arrive; 201 B fails on the device (NimBLE error 4, then disconnect) instead of returning Invalid Attribute Value Length |
| Stacks unused | main 6,028 of 8,192; nimble_host 3,032; btController 2,340; tiT 2,732; IDLE 1,256 B |

Not yet comparable on equal terms: display driver, buttons and sensors are missing (estimated 10–15 KB).

Stage 1 (display + buttons, `x3-core` reused by path; 2026-12-03):

| Check | Result |
|---|---|
| Display | VER `ff ff ff` → UC8253; splash full 1.99 s; fast 0.53 s; first frame 342 ms |
| Heap | after display 154 KB; steady 53 KB with WiFi + BLE + HTTP; minimum 38.3 KB during uploads (C build: 49 KB / 38 KB) |
| HTTP | 3/3, suite 22 × 200; upload shows the image; broken body keeps it |
| BLE | 20/180/200 B arrive; 201 B rejected with Invalid Attribute Value Length |
| Buttons | 18 front presses → 18 refreshes, including quick pairs and triples during refreshes (FIFO queue); readings as the C build; rockers and Power detected |

Final stage (sleep, sensors, `/status` and `/metrics`, bench commands, metrics; then RAM and sensor fixes; 2026-12-03):

| Check | Result |
|---|---|
| Heap | steady 53.5–54 KB with WiFi + BLE + HTTP; minimum 43.2 KB during the upload suite (C build: 49 KB / 38 KB). Static SRAM 103,828 B |
| HTTP | 3/3, suite 22 × 200, stalled upload dropped |
| BLE | 20/180/200 B arrive; 201 B rejected with Invalid Attribute Value Length |
| `bench` | `wifi-drop` reconnect 2.76 s (was 6.9 s with all-channel scan); `render 2` and `snapshot` ok |
| Sensors | BQ27220 99 %, -47 mA at boot; DS3231 time ok, temperature null (as the C build); QMI8658 fixed 2026-12-04: it accepted the config but never sampled (aDA never set, data registers at reset values). A soft reset (0x60 ← 0xB0, done in 5 ms) and a longer first-sample wait (aDA after 140 ms) fix it; flat on a desk it reads X 881, Y 647, Z −16,240 (≈ 0.05, 0.04, −0.99 g). The esp-hal and ESP-IDF C builds still lack the reset |
| Sleep / wake | Power → deep sleep, Power → boot to splash, twice. Idle (2026-12-04): `bench idle` → `idle_to_sleep` 300,016 ms → `@B end idle ok` → deep sleep; Power wakes it from idle sleep. The two end lines were lost when printed after the panel sleep; they now print before it. Wake-cause line not captured (logged before USB reconnects) |
| Stacks unused | main 5.7 KB of 8 KB; esp_timer 3.9 KB; Tmr Svc 1.8 KB; IDLE 1.4 KB |

Capability check (`foundations/specs/rust-idf-capability-check.md`; build `--features cap-https,cap-sd,cap-hid` with `sdkconfig.caps`; 2026-12-04). WiFi + BLE + HTTP + both framebuffers up throughout. Static RAM +2,220 B over the default build.

| Check | Result |
|---|---|
| HTTPS | `GET https://www.howsmyssl.com/a/check` 200, certificate verified by the bundle, connect+TLS 1.3 s. Heap low during the handshake 8,436 B with BLE advertising, **5,520 B with the Mac connected as a keyboard**. After: 51 KB free, largest block 13–14 KB until the next allocations settle (back to 41 KB). No new mbedTLS options (dynamic buffers were already on) |
| SD | Shared SPI2 with the panel (MISO 7, CS 12, power 13), DMA on. Mount with no format and no writes, 29,820 MB card, root listed. Heap low 42.4 KB. Panel refreshes afterwards at normal speed (fast 0.50 s, full 1.82–1.93 s, as the default build). Read speed not measured: the largest root file is 4.6 KB |
| HID | Mac pairs (Just Works, bonded), lists X3-R as a Keyboard and subscribes to key reports. Bond survives a restart: the Mac reconnects encrypted without a prompt. Arrow keys reach the Mac: `bench hid-key` (Right then Left, the front-button path) reset the Mac's `HIDIdleTime` to ≈0.6 s three times out of three. The `X3-R` text service still works over the same link (13 B write → panel refresh). HID costs no measurable heap |
| Combined | hid, https, sd, hid-key, hid, snapshot in one boot: all ok. **Minimum heap 5,520 B** (the TLS handshake); steady 51.6 KB |

Fixes found on the device: advertising must carry the HID UUID 0x1812 or macOS does not list X3-R (raw advertising payload under `cap-hid`). A stale NimBLE bond entry from older firmware (80 B where 88 B is expected) blocks loading any bond; `bench hid-clear` erases the `nimble_bond` NVS namespace.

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
