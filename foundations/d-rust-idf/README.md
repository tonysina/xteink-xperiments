# d-rust-idf: Rust std on ESP-IDF, RAM fit test (X3 / ESP32-C3)

Spec: `../specs/rust-idf-ram-test.md`. Versions: esp-idf-svc 0.54.2, esp-idf-hal 0.48.0, esp-idf-sys 0.39.0,
ESP-IDF v5.5.6, Rust nightly-2026-10-19 (build-std), BLE through esp-idf-svc's own NimBLE wrapper (`esp_idf_svc::ble`).

## Build

```sh
cd foundations/d-rust-idf
. ./env.sh                       # first build: network on; installs IDF + tools in .toolchain/idf
X3_OFFLINE=1 . ./env.sh          # later builds: no network (uses the installed IDF, cargo --offline)
X3_WIFI_SSID='...' X3_WIFI_PASS='...' cargo build --release   # without them: SSID "X3-Lab", open network
```

`ldproxy` is built from crate source with `libc` pinned to 0.2.190: with libc 0.2.186/0.2.189 its `filetime`
dependency fails to compile on this macOS (no `lutimes`/`UTIME_OMIT`). This is a host tool only.

## Flash (not run by the build)

```sh
espflash flash --chip esp32c3 --port /dev/cu.usbmodem* --flash-size 16mb \
  --bootloader target/riscv32imc-esp-espidf/release/bootloader.bin \
  --partition-table partitions.csv \
  --monitor target/riscv32imc-esp-espidf/release/x3-rust-idf
```
