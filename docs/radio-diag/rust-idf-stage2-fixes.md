# rust-idf stage 2 fixes — checkpoints

- Static RAM diff (stage 1 = HEAD 47b8ec3 built in a scratch worktree; stage 2 = working tree before fixes), `riscv32-esp-elf-size -A` and an nm symbol diff by address range:
  stage 1 IRAM 71,168, DRAM data 16,653, bss 19,312; stage 2 IRAM 78,336, data 18,349, bss 19,384.
  IRAM +7,052 B: ringbuffer functions (~3.9 KB, pulled in by `usb_serial_jtag_driver_install` in bench.rs Console), legacy I2C driver ISR/cmd (~1.4 KB), deep-sleep start path (~1.5 KB).
  DRAM +1,745 B: `bench::METRICS` (Metrics<64>, 1,556 B), the rest small driver statics.
- WiFi reconnect cause: esp-idf-svc 0.54.2 / embedded-svc 0.29 `ScanMethod::default()` is `CompleteScan` → `WIFI_ALL_CHANNEL_SCAN` (esp-idf-svc src/wifi.rs:176). The C build leaves `wifi_config_t` zeroed → `WIFI_FAST_SCAN`. Main loop already reconnects at once (reconnect_at = now) on a bench drop; no fixed delay.
- QMI8658: C build (ab-hybrid periph.c:48-50) writes the same CTRL1/2/7 as the Rust builds; no evidence the C build read a plausible value either. freeink-sdk Imu.cpp:323-327 writes CTRL7=0 first, then CTRL1/2/3, then CTRL7.
- Applied (src/bench.rs): Console reads the USB-Serial-JTAG RX FIFO registers directly (EP1 = DR_REG_USB_SERIAL_JTAG_BASE, EP1_CONF +4 bit 2, as IDF hal/esp32c3 usb_serial_jtag_ll.h:115), no driver install/fcntl. IDF VFS read without the driver reports 0 bytes (usb_serial_jtag.c:369), so the registers are the only driverless path. METRICS 64→48 slots (~42 keys used), label "rust-idf". Build: IRAM text 77,814→76,940, data 18,349→17,965. Ring buffer still linked: legacy i2c.c references it for slave mode.
- Applied (src/main.rs): WiFi `scan_method: ScanMethod::FastScan`. (src/sensors.rs): BQ27220 boot wait = up to 5 probes of 10 ms timeout + 10 ms gap (≤100 ms); QMI8658 init in freeink order (CTRL7=0, CTRL1=0x40, CTRL2=0x06, CTRL7=0x01), waits for STATUS0 (0x2e) bit0 aDA up to 100 ms, logs CTRL1..7 readback.
- sdkconfig.defaults: CONFIG_RINGBUF_PLACE_FUNCTIONS_INTO_FLASH / _ISR_FUNCTIONS_INTO_FLASH (master-mode I2C never calls ringbuf from ISR; i2c.c:339 guards slave+IRAM).
- Ringbuf-in-flash build: IRAM 73,728 (−4,608). Then CONFIG_SPI_MASTER_ISR_IN_IRAM=n + CONFIG_ESP_EVENT_POST_FROM_IRAM_ISR=n (display SpiDriver DriverConfig::new() has empty intr_flags; IDF spi_common.c:835 rejects IRAM flag otherwise): IRAM 66,560 (−7,168), data 17,881, bss 19,384. Static total 103,828 B (stage 2 116,072; stage 1 107,136). Build warnings: 0.
- Verification: `env -u X3_WIFI_SSID -u X3_WIFI_PASS bash -c 'X3_OFFLINE=1 . ./env.sh && cargo build --release --locked --offline'` → 0 warnings. x3-core host tests (c-rust-esphal, `cargo test --locked --offline -p x3-core --target aarch64-apple-darwin`): 13 unit + 2 fidelity pass. x3-core not touched, so the esp-hal build was not rebuilt.

## RAM table (riscv32-esp-elf-size -A; bytes)

| | stage 1 | stage 2 | fixed | Δ vs stage 2 |
|---|---|---|---|---|
| IRAM reservation | 71,168 | 78,336 | 66,560 | −11,776 |
| DRAM .data | 16,653 | 18,349 | 17,881 | −468 |
| DRAM .bss (+noinit) | 19,312 | 19,387 | 19,387 | 0 |
| Total static SRAM | 107,136 | 116,072 | 103,828 | −12,244 |

Per change (static, measured from successive builds; heap estimated):
| Change | Static | Heap (est.) |
|---|---|---|
| Console reads the USJ FIFO directly, no driver | −874 IRAM | ~+0.7 KB (rx 128 + tx 256 ring buffers, ring/obj structs, intr) |
| METRICS 64→48 slots | −384 data | 0 (also −384 B httpd stack per /metrics snapshot copy) |
| Ring buffer functions → flash | −4,608 IRAM | 0 |
| SPI master ISR → flash, no event post from IRAM ISR | −7,168 IRAM, −84 data | 0 |
| Expected free heap gain | | ~12.9 KB → steady ≈ 53 KB, upload minimum ≈ 41 KB |

Not changed: HTTP server is still esp-idf-svc default stack 6144 and max_open_sockets 4 (max_sessions is not passed to httpd by esp-idf-svc 0.54.2); thread/task stacks unchanged (no stage-2 stack_hwm data available here; no new threads exist in stage 2: bench reader and sensors run on main / httpd). Remaining stage-1→2 IRAM growth: legacy I2C ISR/cmd (~1.4 KB, esp-idf-hal has only the legacy driver) and the deep-sleep path (~1.5 KB, required).

## Device checklist
- Boot: `[sensors] BQ27220 soc=Some(..)% current=Some(..) mA` with no `[i2c] 0x55 reg 0x2c` warning before it (at most one is fine; the probe loop is quiet).
- `[sensors] QMI8658 at 0x6b CTRL1..7=Some([40, 06, .., .., .., .., 01])`, then `raw XYZ=Some([x, y, z])` with flat device ≈ |x|,|y| < 2000 and z ≈ ±16384 (±1 g at ±2 g scale). If still saturated with that CTRL dump, the config is right and the cause is elsewhere (e.g. self-test/strap); report the CTRL line.
- Every `@M` line shows `"build":"rust-idf"`.
- `bench wifi-drop` → `wifi_reconnect` ≈ 2 s (C: 2.1 s), then `@B end wifi-drop ok`.
- Heap: `/status` free_heap ≥ 50 KB steady with WiFi+BLE+HTTP; `heap_min` after the 20-upload burst ≥ 38 KB.
- Console: `bench snapshot` typed on the USB serial still gives `@B start snapshot` / `@B end snapshot ok` (now read from the FIFO registers).
- Display refresh times unchanged (SPI ISR now in flash): splash full ~2.0 s, fast ~0.5 s.
