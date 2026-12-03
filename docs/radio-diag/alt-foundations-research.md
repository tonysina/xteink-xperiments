# Checkpoint: alternatives to the esp-hal/esp-radio foundation (task_f315ebbacc63)

Started 2026-12-02. No earlier checkpoint.

## Step 0: context read (done)
Read foundations/COMPARISON.md, checkpoints/rust-wifi-tx-diag.md, checkpoints/rust-esp-radio-018.md.
Key facts: Rust stack = esp-hal 1.1.2 + esp-rtos 0.3 + esp-radio 0.18 + trouble-host 0.6; IDF hybrid 5.5.6 ~47-50 KB free with WiFi+BLE+HTTP.

## Step 1: esp-hal/esp-radio tracker + HIL (done)
- Radio HIL (hil-test-radio) runs on C6 and S3 only; C3 has a non-radio HIL runner (esp32c3-usb) only.
  Evidence: `gh api repos/esp-rs/esp-hal/contents/hil-test-radio/README.md` ("Wi-Fi and BLE run on ESP32-C6 and ESP32-S3"); wifi.rs CHIP_FILTER esp32c6||esp32s3; .github/chips.json esp32c3 hil-runner esp32c3-usb, no hil-radio-runner.
- No open/closed issue matching C3 TX/no-ACK/unicast (gh search issues esp-rs/esp-hal, queries "no ack","unicast","tx_status","wifi tx","esp32c3 wifi"). Nearest: #6698 (open, 2026-11-05) throughput 5-8x below IDF on S2/S31: TX queue 3, burst 3, dynamic TX buffers from esp-alloc heap -> ESP_ERR_NO_MEM drops.
- #6397 (closed 2026-09-28) C6 BLE+STA coex: BLE connect fails at 72 KiB heap, works at 128 KiB; stopping STA kills BLE (clock sharing, fix in #6378).
- #6895 (closed 2026-11-27) C5 BLE+STA: send_packet panics when shared heap exhausted (76 KiB heap, 15 KiB free).
- Releases: esp-hal 1.0.0 2025-10-30, 1.1.0 2026-04-24, 1.2.0 2026-09-03; esp-radio 1.0.0-beta.0 2026-06-03, beta.1 2026-09-22. Repo pushed 2026-12-02, 273 open issues.

## Step 2: Rust std on ESP-IDF (done)
- esp-idf-svc/-sys/-hal moved into monorepo https://github.com/esp-rs/esp-idf (old repos archived; esp-idf-svc README). Pushed 2026-12-02, 42 open issues.
- crates.io: esp-idf-svc 0.54.2 (2026-11-26), 0.54.0 (11-23), 0.53.0 (09-15); esp-idf-sys 0.39.0 (11-23); esp-idf-hal 0.48.0 (11-23). esp32-nimble 0.13.0 (2026-09-18).
- Monorepo README: "community effort ... Espressif puts little to no paid developer time"; "missing HIL tests"; lags latest IDF.
- esp-idf-svc has a NimBLE wrapper (src/ble.rs "Safe wrapper for the ESP-IDF NimBLE BLE host": gap, gatt, l2cap) plus Bluedroid (src/bt); examples ble_gatt_server.rs, http_server.rs, wifi_async.rs; MCU=esp32c3 used in README example.
- esp-idf-sys 0.39 changelog: ESP-IDF v6.0/6.1 support (picolibc); cargo_driver warns for < v5.3.
- No esp32c3 coex/BLE+WiFi issue found in esp-rs/esp-idf or esp-rs/esp-idf-svc trackers (gh search: "coex", "esp32c3 ble wifi"). svc#556 (2025-01) bt_gatt_server failed on C6 with IDF 5.2.3/5.3.2, closed.

## Step 3: Zephyr (done)
- modules/Kconfig.esp32 (main): ESP32_SW_COEXIST_ENABLE default y if BT_ESP32 && WIFI_ESP32 (https://github.com/zephyrproject-rtos/zephyr/blob/main/modules/Kconfig.esp32). Old NCS v1.7 doc said "not supported" (outdated).
- drivers/bluetooth/hci/Kconfig.esp32: HEAP_MEM_POOL_ADD_SIZE_ESP_BT default 25600 for C3 (50000 for C2/C5/C6/H2). drivers/wifi/esp32 driver present.
- esp32c3_devkitm.yaml "supported" lists netif:wifi (no bluetooth tag); board doc says Wi-Fi + BLE.
- Releases: v4.5.0 2026-10-28, v4.3.2 2026-10-30, v4.4.2 2026-08-07.
- Zephyr #124105 (closed 2026-10-30) esp32 BLE ACL dropped when host stalls; #122741 esp32s3 BLE irq level crash; #122417 S3 light sleep + BLE adv. No C3 WiFi+BLE coex issue found (gh search).
- zephyr-lang-rust: RV32 -> target riscv32i-unknown-none-elf (CMakeLists.txt:46-48); samples only blinky/button/embassy/philosophers etc., no net/BT Rust bindings. Pushed 2026-10-30.
- web: esp-radio docs say blobs need opt-level 2/3 (S3 page, docs.espressif.com/projects/rust/esp-radio/1.0.0-beta.1/esp32s3/esp_radio/index.html); ESP_RADIO_CONFIG_DUMP_PACKETS + extras/esp-wifishark for frame capture.

## Step 4: NuttX + RAM references (done)
- NuttX Documentation/platforms/risc-v/esp32c3/index.rst: feature table Bluetooth Yes (l.429), Wi-Fi Yes WPA3-SAE (l.451). arch/risc-v/src/esp32c3/esp_coex_adapter.c exists (last touched 2026-09-24). esp32c3-devkit configs: ble, nimble, wifi, sta_softap; no wifi+ble combined defconfig. Latest tag nuttx-13.1.1 (tagged 2026-12-02).
- Rust on NuttX: riscv32imc-unknown-nuttx-elf, Tier 3, std (https://doc.rust-lang.org/rustc/platform-support/nuttx.html).
- Espressif RAM table (https://docs.espressif.com/projects/esp-techpedia/en/latest/esp-friends/advanced-development/system/ram-usage.html): C3 bleprph_wifi_coex ~178 K free default / ~248 K optimized (IDF 5.2.2); release/v5.5 default: empty ~332 K, STA ~219 K, bleprph ~205 K, provisioning coex ~126 K. ECO7 gives +20 KB in coex.

## Step 5: Arduino, TinyGo, staticlib, our code shape (done)
- arduino-esp32 releases: 4.0.0 2026-11-19, 3.3.13 2026-11-17 ("IDF v5.5.6" PR #13000 in notes), 4.0.0 notes include idf6+ fixes (base IDF of 4.0.0 unverified).
- tinygo-org/espradio README: esp32c3 listed; BLE supported on esp32/c3/s3/c6 via tinygo bluetooth; HTTP example on XIAO-ESP32C3; no coex statement. Pushed 2026-12-01.
- Staticlib pattern refs: github.com/georgik/esp32-idf-nmea-example (no_std Rust in IDF component + C adapter), components.espressif.com cmp_rs (per-IDF_TARGET prebuilt .a).
- Our core crate: #![no_std], no alloc, only dep embedded-graphics 0.8.2; epd::Bus trait is async (wait_busy/delay_ms/reset), so a C shell needs a blocking Bus impl + block_on (embassy-futures already a dev-dep). ab-hybrid main/*.c = 943 lines (app.c 179, net.c 177, ble.c 98).
## Step 6: wrote foundations/ALTERNATIVES.md (done)
