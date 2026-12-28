# Device results

Measured on one Xteink X3.

## The device

- ESP32-C3 (QFN32) rev v0.4, 16 MB flash (manufacturer 0x85, device 0x2018).
- eFuses: secure boot off, flash encryption off, download mode and USB-Serial-JTAG enabled.
- Partitions under InterLeaf: nvs 0x9000, otadata 0xe000, app0 0x10000 (8 MB), fonts 0x810000, spiffs 0xfb0000, coredump 0xff0000.
- Panel: `UC8253`.

## ESP-IDF hybrid (2026-12-02)

Fixes made on the device:
1. RAM: 6.9 KB free after BLE init, and WiFi auth failed for lack of memory (`m f auth`). `sdkconfig.defaults` now trims the BLE controller and NimBLE (no BLE 5 extended advertising, no scanning, 2 controller roles, smaller buffers), turns off SoftAP, runs the BT controller and PHY from flash, and caps WiFi dynamic RX buffers at 8.
2. HTTP: a stalled upload held the app lock forever (`HTTPD_SOCK_ERR_TIMEOUT` then `continue`). It now drops after 3 s with no data (`recv_wait_timeout = 3`).
3. Temperature: the RTC reads `0x80` (-128 C). Readings outside -40..85 C now report `null`.
4. Buttons: the main loop polled buttons between refreshes, so a press during a 0.65–2.4 s refresh was lost. A 20 ms button task now collects presses (`main/main.c`). Each press logs `[btn] down=… adc1=… adc2=…`.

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

## Rust esp-hal (2026-12-02)

| Check | Result |
|---|---|
| Heap (target 20 KB) | after BLE 78.7 KB, after WiFi 77.8 KB, lowest 73.6 KB |
| Main stack | 4.2 KB unused after WiFi (`stack_hwm`) |
| BLE | `X3-C`: MTU 247; 20, 180 and 200 B accepted; 201 B rejected; write to frame 2–4 ms |
| Display | full refresh 1.87 s, fast 0.48 s; the first fast refresh after boot takes 2.08 s; render 0.9–4.7 ms |
| Boot | first frame 312 ms after `esp_hal::init` (fixed: it read the timer before init and logged 4291230 ms) |
| WiFi | Joins the network, but its replies never arrive: see the [radio investigation](radio-investigation.md) |
| IMU | QMI8658 raw accel `[32767, 32767, 17659]`: X and Y saturated |

## Rust std on ESP-IDF RAM test (`foundations/d-rust-idf`, 2026-12-03)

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

Capability check (build `--features cap-https,cap-sd,cap-hid` with `sdkconfig.caps`; 2026-12-04). WiFi + BLE + HTTP + both framebuffers up throughout. Static RAM +2,220 B over the default build.

| Check | Result |
|---|---|
| HTTPS | `GET https://www.howsmyssl.com/a/check` 200, certificate verified by the bundle, connect+TLS 1.3 s. Heap low during the handshake 8,436 B with BLE advertising, **5,520 B with the Mac connected as a keyboard**. After: 51 KB free, largest block 13–14 KB until the next allocations settle (back to 41 KB). No new mbedTLS options (dynamic buffers were already on) |
| SD | Shared SPI2 with the panel (MISO 7, CS 12, power 13), DMA on. Mount with no format and no writes, 29,820 MB card, root listed. Heap low 42.4 KB. Panel refreshes afterwards at normal speed (fast 0.50 s, full 1.82–1.93 s, as the default build). Read speed not measured: the largest root file is 4.6 KB |
| HID | Mac pairs (Just Works, bonded), lists X3-R as a Keyboard and subscribes to key reports. Bond survives a restart: the Mac reconnects encrypted without a prompt. Arrow keys reach the Mac: `bench hid-key` (Right then Left, the front-button path) reset the Mac's `HIDIdleTime` to ≈0.6 s three times out of three. The `X3-R` text service still works over the same link (13 B write → panel refresh). HID costs no measurable heap |
| Combined | hid, https, sd, hid-key, hid, snapshot in one boot: all ok. **Minimum heap 5,520 B** (the TLS handshake); steady 51.6 KB |

Fixes found on the device: advertising must carry the HID UUID 0x1812 or macOS does not list X3-R (raw advertising payload under `cap-hid`). A stale NimBLE bond entry from older firmware (80 B where 88 B is expected) blocks loading any bond; `bench hid-clear` erases the `nimble_bond` NVS namespace.
