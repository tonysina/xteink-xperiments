# Checkpoint: port Rust build to esp-radio 0.18

Started 2026-12-02. No earlier checkpoint.

## Step 1: version set (done)
Picked from index.crates.io deps: esp-radio 0.18.0 needs esp-hal ~1.1, esp-alloc ^0.10, esp-phy ^0.2, esp-radio-rtos-driver ^0.3, bt-hci ^0.8, embassy-sync ^0.8.
esp-rtos 0.3.0 (esp-hal ~1.1, esp-alloc ^0.10, rtos-driver ^0.3); esp-println 0.17.0 (metadata 0.4); esp-bootloader-esp-idf 0.5.0 (config 0.7);
trouble-host 0.6.0 is the only one on bt-hci ^0.8 (it uses embassy-sync ^0.7). esp-hal 1.1.2 is newest 1.1.x.
Cargo.toml pinned; [patch] and vendor/esp-radio (beta.1) removed; `cargo update` + `cargo fetch` done into .toolchain.
## Step 3: app port (done; default build passes, 0 warnings)
- radios.rs: AuthenticationMethodConfig -> StationConfig.with_auth_method/with_password (String); WifiController::new -> esp_radio::wifi::new (returns Interfaces, use .station); Interface<'static>.
  trouble-host 0.6: `use embassy_sync_07 as embassy_sync` (GATT macros name embassy_sync; 0.6 uses 0.7.2, added as optional dep embassy-sync-07 in radio feature); Host{runner,peripheral} fields; adv UUID list as AdStructure::Unknown{ty:0x03} (0.6 only has 0x02 incomplete).
- main.rs: esp_rtos::start(timer, SoftwareInterruptControl::new(SW_INTERRUPT).software_interrupt0); usb_serial_jtag path; caused_wakeup -> matches!(wakeup_cause(), SleepSource::Gpio);
  deep sleep -> Rtc::new(LPWR).sleep_deep(&[&RtcioWakeupSource(GPIO3 Low)]); release GPIO3 pad hold at boot (1.1 does not). ADC import cfg(not qemu) (qemu build warning).
- display.rs: rst.set_pad_hold(false) -> GPIO5::steal().rtcio_pad_hold(false) (same place in probe).
- http.rs, bench.rs, sensors.rs, core/: no change needed.
## Step 2: wifi-diag on 0.18 (done)
vendor/esp-radio = esp-radio-0.18.0 from .toolchain registry + same tx_diag module (src/wifi/mod.rs after MTU const; hooks in esp_wifi_tx_done_cb,
WifiTxToken::consume_token, esp_wifi_send_data skip/call/error). Cargo.toml: feature wifi-diag + optional esp-println =0.17.0. App: [patch.crates-io] back, wifi-diag forwards esp-radio/wifi-diag.
Check: `strings x3-rust | grep -c txdiag` = 2 with --features wifi-diag, 0 default.
## Step 4: MTU (done)
0.18 esp_config.yml: wifi_mtu = embassy-net-driver Capabilities.max_transmission_unit = Ethernet frame incl. 14-byte header (embassy-net-driver-0.2.0 lib.rs:147).
smoltcp 0.13.1 phy/mod.rs:286 ip_mtu = MTU - 14; socket/tcp.rs:2236 MSS = ip_mtu - 20 - 20. Old 1476 gave MSS 1422; set 1490 -> MSS 1436 (.cargo/config.toml). Verified WIFI_MTU=1490 in build/esp-radio/*/run/stdout.
## Done checks (all pass)
cargo build --release --locked --offline [ |--features wifi-diag|--no-default-features --features qemu]: 0 warnings; cargo test -p x3-core --target aarch64-apple-darwin: 14 pass; cargo fmt --all --check clean.
