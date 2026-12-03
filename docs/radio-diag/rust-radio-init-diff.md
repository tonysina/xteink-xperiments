# Checkpoint: Rust vs ESP-IDF ESP32-C3 radio bring-up diff

Started 2026-12-02. No earlier checkpoint. Paths: R=foundations/c-rust-esphal/.toolchain/registry/src/index.crates.io-1949cf8c6b5b557f, IDF=foundations/a-espidf-native/.toolchain/esp-idf.

## PHY enable path (done)
- IDF esp_phy_enable (IDF components/esp_phy/src/phy_init.c:331-421): common clock on, load_cal_and_init once, then `phy_track_pll_init()` (:403) and `phy_track_pll()` (:415) on every enable (C3: !ESP32, CONFIG_ESP_PHY_DISABLE_PLL_TRACK not set; sdkconfig CONFIG_ESP_PHY_PLL_TRACK_PERIOD_MS=1000), phy_ant_update (:406).
- esp-phy 0.2.0 (R/esp-phy-0.2.0/src/lib.rs:198-332): calibrate = phy_bbpll_en_usb(true) + register_chipv7_phy(PHY_INIT_DATA_DEFAULT, zeroed cal, FULL). No phy_track_pll / phy_track_pll_init anywhere (rg in src). No phy_ant_update.
- Same in both: phy_bbpll_en_usb(true) (IDF sdkconfig CONFIG_ESP_PHY_ENABLE_USB=y, phy_init.c:974; esp-phy lib.rs:211-223, phy_enable_usb default true). phy_eco_version_sel only on S2 in both. phy_init_param_set(1) only for SOC_PHY_COMBO_MODULE (C3? check) and commented out in esp-phy (issue 4015).
- Cal mode: IDF PARTIAL with NVS (CONFIG_ESP_PHY_CALIBRATION_MODE=0 -> first boot FULL when NVS empty); Rust FULL every boot with zero data. Not a TX-ACK suspect.
- Common clock: esp-phy phy_clocks_ll_esp32c3.rs sets APB_CTRL wifi_clk_en |= 0x78078F (same mask as IDF SYSTEM_WIFI_CLK_WIFI_BT_COMMON_M).
## Blobs and init data (done)
- libphy.a: esp-wifi-sys-esp32c3 0.3.0 is byte-identical to IDF 5.5.6 components/esp_phy/lib/esp32c3/libphy.a (sha256 65d3591af8d9…); 0.2.0 differs (94c0e05bb4d5…). Failure appears on both Rust versions, so the PHY blob itself is excluded. libpp/libnet80211/libcore/libcoexist differ in all three.
- Nothing in any blob calls phy_param_track_tot (riscv32-esp-elf-nm: only defined T in libphy.a phy_track.o). phy_track_pll / phy_track_pll_init are IDF C (esp_phy/src/phy_common.c:53-120); esp-wifi-sys bindings declare them (include.rs:9337/10435) but esp-phy and esp-radio never call them. => Rust never runs phy_param_track_tot(wifi=true). IDF runs it right at enable (phy_init.c:415, prev timestamp 0) and every 1000 ms by esp_timer.
- PHY init data: IDF build ELF symbol phy_init_data @0x3c0fecfc size 0x80 (objdump -s) == evaluated esp-phy 0.2.0 and 0.3.0 phy_init_data_esp32c3.rs, all 128 bytes. Excluded.
## Analog init: esp-hal rtc::init vs IDF rtc_init (done)
- IDF app runs esp_rtc_init -> rtc_init(RTC_CONFIG_DEFAULT) (IDF esp_system/port/cpu_start.c:569, esp_system/port/soc/esp32c3/clk.c:59-73). Bootloader does not run rtc_init (only bootloader_clock_configure/rtc_clk_init and, below rev 3, DREG_1P1_PVT; bootloader_esp32c3.c:86-93).
- esp-hal 1.1.2 = 1.2.3 (R/esp-hal-1.1.2/src/rtc_cntl/rtc/esp32c3.rs:8-58): `calibrate_ocode() {}` and `set_rtc_dig_dbias() {}` are empty stubs (:56,:58). IDF rtc_init.c:94-103 sets ocode from efuse (blk v1) or calibrates (only on power-on reset, cali_ocode=1), and rtc_init.c:262-296 always writes I2C_DIG_REG EXT_RTC_DREG/EXT_DIG_DREG from efuse (chip rev >= 3; X3 is v0.4) with dig_dbias = efuse+4.
- I2C_ULP_IR_FORCE_XPD_CK: IDF writes 1 (rtc_init.c:165; 0 only in rtc_sleep.c:212 for sleep), esp-hal writes 0 (esp32c3.rs:52).
- IDF rtc_init ends with sar_periph_ctrl_init() (RTC_CNTL sensor_ctrl.force_xpd_sar = 0 FSM; sar_periph_ctrl.c:35-40). esp-hal never writes force_xpd_sar on C3.
- Same: BBPLL 480 MHz config for 40 MHz XTAL (esp-hal soc/esp32c3/clocks.rs:126-222 vs IDF rtc_clk.c:170-178 + clk_ll), timer/wait fields, power-control force bits, dboost_force_pd=1, CPU 160/APB 80, ets_update_cpu_frequency called (clocks.rs:394-424).
## PHY weak hooks (done)
- libphy.a references weak hooks phy_set_pwdet_power, phy_set_tsens_power, phy_get_tsens_value, phy_i2c_enter/exit_critical (nm: 'w' in phy_init.o etc.). bb_init calls phy_set_pwdet_power(1) first (objdump of IDF libphy.a, .text.bb_init+0xe).
- IDF overrides them in esp_phy/src/phy_override.c:62-100: pwdet -> sar_periph_ctrl_pwdet_power_acquire (PWDET_CONF SAR_POWER_FORCE|CNTL = SAR forced on, sar_ctrl_ll.h:64-75); tsens -> temperature_sensor_power_acquire; i2c critical -> regi2c spinlock. Present in IDF map (rg -c = 7 hits in ab-hybrid/build/x3_bakeoff_ab.map).
- Rust links the blob's weak defaults (riscv32-esp-elf-nm/objdump of target/riscv32imc-unknown-none-elf/release/x3-rust): phy_set_pwdet_power @42093e52 = `ret` (no-op); phy_set_tsens_power @4209390e only toggles 0x60040058 bit22; phy_get_tsens_value -> tsens_temp_read1; phy_i2c_enter/exit_critical = `ret`. No Rust crate defines any of them (rg over esp-phy, esp-radio, esp-hal, esp-rom-sys).
## Clocks + OS adapter (done)
- WiFi clock gate: esp-radio radio_clocks/clocks_ll/esp32c3.rs init_clocks sets APB_CTRL wifi_clk_en |= 0x00FB9FCF (= IDF SYSTEM_WIFI_CLK_EN, esp_system/port/soc/esp32c3/clk.c:318); enable_wifi() is a no-op but bits already set; reset_wifi_mac toggles mac_rst like IDF periph_module_reset(PERIPH_WIFI_MODULE). Equivalent.
- slowclk_cal_get hardcoded 28639 (vendor/esp-radio/src/wifi/os_adapter/mod.rs:1483-1495) vs IDF measured RTC cal (esp_adapter.c:664). Only used for sleep timing; PS None tested on device -> low rank.
- phy_update_country_info returns -1 (os_adapter/mod.rs:824) vs IDF esp_phy_update_country_info (phy_init.c:1249; no multi-bin -> returns OK). Low rank.
- App polls ADC1 oneshot every 25 ms during WiFi (src/main.rs:227-259); esp-hal read_oneshot does regi2c writes (ADC_SAR1 DREF/INITIAL_CODE, analog/adc/riscv.rs:183-214, 372-373) and Adc::new forces APB_SARADC xpd_sar_force=0b11 (:307-312). With phy_i2c_enter/exit_critical = `ret` in Rust, PHY regi2c sequences are not serialized against these writes (IDF: regi2c spinlock). IDF ab-hybrid also polls ADC1 (main/periph.c:96-103) but under the regi2c lock.
## Patch candidates (done; builds 0 warnings)
All in foundations/c-rust-esphal/src/radio_fix.rs, features in Cargo.toml (default build unchanged; radios.rs joins phy_track/tx_diag in one `side` future; main.rs calls rtc_dbias after esp_hal::init).
Build from foundations/c-rust-esphal with CARGO_HOME/RUSTUP_HOME=.toolchain: `env -u X3_WIFI_SSID -u X3_WIFI_PASS cargo build --release --locked --offline --features wifi-diag,<feature>`.
Checked: wifi-diag,{phy-hooks|phy-track|rtc-dbias}, all three together, wifi-diag, default, --no-default-features --features qemu: all Finished, no warnings; cargo fmt --all clean.
ELF check (all three): phy_set_pwdet_power/phy_set_tsens_power/phy_i2c_enter/exit_critical are strong T in IRAM (0x403806xx), replacing the blob's weak `ret`s; phy_param_track_tot linked; rom_i2c_writeReg_Mask = 0x40001960 (ROM).
- phy-hooks: pwdet -> PWDET_CONF 0x6000E060 bits 7|6 (on) / clear bit 7 (FSM); tsens -> ANA_CONFIG/2 SAR I2C on, APB_SARADC + TSENS bus clocks, TSENS_PU (no module resets, app ADC1 shares APB_SARADC); i2c critical -> mask mstatus.MIE with depth count (riscv32imc: no atomic RMW, so load/store under masked IRQs).
- phy-track: phy_param_track_tot(true,false) at wifi_run start and every 1000 ms.
- rtc-dbias: IDF set_rtc_dig_dbias formula from efuse (DIG_DBIAS_HVT+4, rtc from K/V fields), I2C_ULP_IR_FORCE_XPD_CK=1, RTC_CNTL_SENSOR_CTRL (0x6000811C) FORCE_XPD_SAR=0; prints "[radio-fix] rtc_dbias rev .. rtc .. dig ..". Not done: ocode (IDF only on power-on reset; needs blk-version-1 OCODE efuse or the calibrate loop).

## Final report

### 1. Differences, ranked for "AP does not ACK our TX, RX fine"
| # | Step | ESP-IDF 5.5.6 | Rust (esp-hal 1.1.2/1.2.3, esp-phy 0.2/0.3, esp-radio 0.18/1.0b1) |
|---|---|---|---|
| 1 | PHY TX power detector hook | phy_set_pwdet_power -> SAR forced on (esp_phy/src/phy_override.c:62-76, hal/esp32c3/.../sar_ctrl_ll.h:64-75); bb_init calls it first | blob weak default `ret` (x3-rust ELF 0x42093e52); SAR never forced on for pwdet |
| 2 | Analog I2C lock for PHY | phy_i2c_enter/exit_critical -> regi2c spinlock (phy_override.c:50-58) | `ret` (ELF 0x4038cd1a/1c) while the app does ADC1 regi2c writes every 25 ms (src/main.rs:227-259, esp-hal analog/adc/riscv.rs:183-214,372-373) |
| 3 | Temperature sensor for PHY | phy_set_tsens_power -> SAR I2C, APB_SARADC + TSENS clocks, PU (phy_override.c:78-92, sar_periph_ctrl_common.c:53-73) | blob default only sets TSENS_PU (ELF 0x4209390e); TSENS bus clock never enabled |
| 4 | PLL/temperature tracking | phy_param_track_tot at PHY enable + every 1000 ms (phy_init.c:403,415; phy_common.c:53-120) | never called (no caller in esp-phy/esp-radio/blobs) |
| 5 | LDO voltages | rtc_init set_rtc_dig_dbias from efuse, chip rev >= 3 (rtc_init.c:262-296) | empty stub (esp-hal rtc_cntl/rtc/esp32c3.rs:58) |
| 6 | ULP bias clock | I2C_ULP_IR_FORCE_XPD_CK = 1 (rtc_init.c:165) | 0 (esp32c3.rs:52) |
| 7 | SAR power FSM | RTC_CNTL force_xpd_sar = 0 (sar_periph_ctrl.c:35-40) | never written |
| 8 | Bandgap ocode | set/calibrate on power-on reset (rtc_init.c:94-103) | empty stub (esp32c3.rs:56) |
| 9 | slowclk_cal_get | measured RTC cal (esp_adapter.c:664) | hardcoded 28639 (os_adapter/mod.rs:1483) |
| 10 | phy_update_country_info | OK (phy_init.c:1249) | returns -1 (os_adapter/mod.rs:824) |
Same in both (excluded): libphy.a (0.3.0 byte-identical to IDF), PHY init data (128 bytes equal), phy_bbpll_en_usb(true), BBPLL 480 MHz/40 MHz settings, CPU 160/APB 80, WiFi clock-enable bits 0x00FB9FCF, MAC reset. Cal mode differs (Rust FULL every boot, IDF PARTIAL+NVS) but is not a TX-only suspect.

### 2. Candidates (top 3)
- `phy-hooks` (rows 1-3): `cargo build --release --locked --offline --features wifi-diag,phy-hooks`
- `phy-track` (row 4): `cargo build --release --locked --offline --features wifi-diag,phy-track`
- `rtc-dbias` (rows 5-7): `cargo build --release --locked --offline --features wifi-diag,rtc-dbias`
(from foundations/c-rust-esphal, CARGO_HOME/RUSTUP_HOME=.toolchain, `env -u X3_WIFI_SSID -u X3_WIFI_PASS` for a no-credential build.)

### 3. Device tests
Per build: power-cycle the X3 (rows 5-8 survive core resets), connect, read txdiag every 5 s for 60 s, then HTTP GET.
- phy-hooks fixed: noack/done drops from 50-70 % to near 0 and HTTP works. If it helps partly, the pwdet part is the likely one (RX-unaffected TX power loop).
- phy-track fixed: noack is high in the first seconds, then falls after the 1 s tracking starts.
- rtc-dbias: log line shows rtc/dig values (expect dig 28-31); compare noack.
- Quick screen: one build with all three (`--features wifi-diag,phy-hooks,phy-track,rtc-dbias`); if it fixes TX, bisect with the single builds.
- Optional, no code: stop the ADC1 button poll (row 2) by build change only if phy-hooks helps partly.
