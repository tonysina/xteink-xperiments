# Bench readiness: ESP-IDF hybrid (`"build":"idf"`)

Shared metric code: `main/metrics.{c,h}` (pure C, compiled into firmware, QEMU image and host sim). Platform hooks:
`main/main.c` + `main/net.c` (device/QEMU), `host/fake_platform.c` + `host/sim_main.c` (sim). Parity: `PARITY.md`.
Nothing was flashed or connected. The device column is compile-verified only.

## 1. What each environment emits
| Metric | sim | qemu | device (built, never run) |
|---|---|---|---|
| `heap_free` / `heap_min` / `heap_largest` | no (no ESP heap) | yes: `boot`, `after_display`, `after_http`, `scenario_end` | yes: all six stages |
| `stack_hwm` (stage = task) | no | yes, at every `scenario_end` | yes, at every `scenario_end` |
| `boot_first_frame` | yes (process start) | yes | yes |
| `refresh` (`full`/`fast`) | no (no panel) | no (panel SPI skipped) | yes |
| `render` (`text`/`invert`/`splash`) | yes | yes | yes |
| `upload` | yes | yes (open_eth) | yes |
| `http_latency` | yes | yes (open_eth) | yes |
| `ble_write` | yes (stdin `ble <text>`) | no | yes |
| `wifi_connect` / `wifi_reconnect` | no | no | yes |
| `idle_to_sleep` | yes | yes | yes |
| `GET /metrics` | yes | yes | yes |
| `bench render N` | yes | yes | yes |
| `bench wifi-drop` | `@B end wifi-drop fail no-wifi-in-sim` | `... fail no-wifi-in-qemu` | yes (`esp_wifi_disconnect`, ends at IP re-acquired) |
| `bench idle` | yes (`SIM_IDLE_MS`) | yes (15 s timeout) | yes (5 min timeout) |

Stage is `""` for `boot_first_frame`, `upload`, `http_latency`, `ble_write`, `wifi_connect`, `wifi_reconnect`,
`idle_to_sleep` (contract section 5). All values are numbers; ms metrics from the us clock keep 3 decimals.
`render text` = contract string `The quick brown fox jumps over the lazy dog 0123456789`, X11 misc-fixed 10x20 at 2x,
38-column wrap (2 lines), from (0,0) on a white frame (`bench_render_text` in `main/metrics.c`; glyphs in
`main/font10x20.h`, public domain, generated from embedded-graphics 0.8.2's `10x20.bdf` and checked pixel for pixel
against its `FONT_10X20` image). `render splash` is the IDF splash and is not compared across builds.

## 2. Starting each environment (run from `foundations/ab-hybrid/`)
**Sim** (stdin = console, stdout = log + `@M`/`@B`, writes `sim-out/`):
```
make -C host build/sim
SIM_IDLE_MS=3000 host/build/sim 18080      # port arg; SIM_IDLE_MS optional (default 300000)
```
Ready when `[sim] http://127.0.0.1:18080` is printed. Stdin also takes `btn …`, `ble <text>`, `quit`.

**QEMU** (build once, then start; stdin = UART0 console, HTTP forwarded to 127.0.0.1:PORT):
```
export IDF_TOOLS_PATH=$PWD/../a-espidf-native/.toolchain/tools; . ../a-espidf-native/.toolchain/esp-idf/export.sh
idf.py -B build-qemu -D SDKCONFIG=build-qemu/sdkconfig -D "SDKCONFIG_DEFAULTS=sdkconfig.defaults;sdkconfig.qemu" -D X3_QEMU=1 build
./qemu-bench.sh 18090                       # wraps `idf.py qemu --qemu-extra-args "-nic user,model=open_eth,hostfwd=…"`
```
Ready (console driver and HTTP both up) at `net: open_eth got IP 10.0.2.15`, about 2 s after boot. Bytes sent
before the console task installs the UART driver are lost.
Stop: kill the `qemu-system-riscv32 -M esp32c3 -drive file=$PWD/build-qemu/…` process (killing the wrapper alone
leaves QEMU running). The serial is `mon:stdio`: never send byte 0x01 (Ctrl-A, the QEMU monitor escape).
After `bench idle`, stop QEMU once `@B end idle ok` is printed (what QEMU does in deep sleep was not checked).

**Device (later, after the user's flash decision)**: build with `idf.py build` (same env). The console is
USB-Serial-JTAG: `/dev/cu.usbmodem*`, baud irrelevant. A runner reads lines and writes `bench …\n`. Keep DTR/RTS
untouched when opening the port, or the chip may reset. HTTP on port 80 at the DHCP address printed as `net: got IP`.
WiFi credentials: `X3_WIFI_SSID`/`X3_WIFI_PASS` at configure time.

## 3. Test results (this session)
```
make -C host test   -> all host unit tests passed   (test_metrics: format, latest-per-name+stage, truncation, bench render,
                                                    contract wrap = 2 rows, 'T' pixels at 2x; sim-out/unit/render-text.pbm)
bash host/e2e.sh    -> e2e OK: 7 frames …          (also checks @M key order, GET /metrics, bench render 2, stage "")
idf.py build        -> 0 warnings, x3_bakeoff_ab.bin 0x10f0e0 (1,110,240 B; was 1,086,048 before the bench work)
idf.py -B build-qemu … build -> 0 warnings, 0x72290
QEMU run (qemu-bench.log, qemu-metrics.json): boot, render, HTTP, snapshot, wifi-drop fail, idle -> deep sleep
```

## 4. Observed metric lines
QEMU (`qemu-bench.log`, round 2 run, abridged; `"env":"qemu","build":"idf"` dropped from each line):
```
@M {"m":"heap_free","v":301704,"u":"B","stage":"boot","t_ms":73}
@M {"m":"heap_largest","v":163840,"u":"B","stage":"boot","t_ms":75}
@M {"m":"boot_first_frame","v":692,"u":"ms","stage":"","t_ms":692}
@M {"m":"heap_free","v":193368,"u":"B","stage":"after_display","t_ms":693}
@M {"m":"heap_largest","v":114688,"u":"B","stage":"after_display","t_ms":694}
@B start render
@M {"m":"render","v":46,"u":"us","stage":"text","t_ms":3146}       (3 runs: text 134/46/45, invert 76/66/63, splash 58/42/43 us)
@M {"m":"stack_hwm","v":5472,"u":"B","stage":"httpd","t_ms":3163}  (8 tasks: main, IDLE, tiT, httpd, sys_evt, esp_timer,
                                                                    console, emac_rx)
@B end render ok
@M {"m":"http_latency","v":2.744,"u":"ms","stage":"","t_ms":6152}
@M {"m":"heap_free","v":153744,"u":"B","stage":"after_http","t_ms":6156}
@M {"m":"upload","v":8.432,"u":"ms","stage":"","t_ms":6184}
@B end wifi-drop fail no-wifi-in-qemu
@B start snapshot                                                   (heap_* scenario_end + 8 stack_hwm)
@B end snapshot ok
@M {"m":"idle_to_sleep","v":15018,"u":"ms","stage":"","t_ms":23225}
@B end idle ok
```
Sim (`sim-out/sim.log` from e2e): `boot_first_frame` 0 ms, `render` text 12-18 / invert 14-15 / splash 9-11 us,
`upload` 1.181 ms, `http_latency` 0.012 ms, `ble_write` 0.017 ms, `idle_to_sleep` 3025 ms (`SIM_IDLE_MS=3000`).
QEMU and sim timings are emulator/host timings, not device predictions.

## 5. Contract points
Settled by contract section 5 and applied: stage `""` for undefined stages; `bench snapshot` (heap_* at
`scenario_end` + `stack_hwm` per task, then `@B end snapshot ok`; the sim has neither, so it prints only the `@B`
lines); the common render text workload. Every other bench scenario also emits the snapshot before its `@B end`.
Still open:
1. **`boot_first_frame` "from reset"**: measured on `esp_timer`, taken just before the first `x3_display_show`.
   Whether esp_timer includes ROM and 2nd-stage bootloader time on real silicon is unverified. Sim: from process start.
2. **`upload` "first byte received"**: esp_http_server calls the handler after the headers are parsed, so header
   receive time is excluded on device and QEMU. The sim measures from the first byte read.
3. **`stack_hwm`** has no time stage; I emit it at every `scenario_end`. It is the lifetime minimum, so later values
   supersede earlier ones.
4. **QEMU heap is not device heap**: QEMU runs open_eth + lwIP instead of WiFi and has no BLE (see PARITY.md).
   `after_wifi` and `after_ble` exist only on the device.
5. **QEMU build excludes all WiFi code** (`#ifndef X3_QEMU` in `net.c`): just linking esp_wifi pulls in an ADC2
   calibration constructor that hangs QEMU at boot.
6. **`ble_write` in the sim** measures stdin text → framebuffer drawn (no radio). It is real time on the host path,
   but a runner may want to drop it as not comparable. The QEMU boot script text is not emitted as `ble_write`.
7. **No LTO in ESP-IDF** (PARITY.md): the Rust build will have LTO, the IDF build cannot (accepted in section 5).
8. **`bench render` overwrites the back buffer** (no third buffer under the parity rule), so `btn left` after a
    bench run shows the last rendered splash, not the previous image.
