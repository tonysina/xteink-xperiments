// Radio bring-up steps ESP-IDF 5.5.6 does and esp-hal/esp-phy skip (checkpoints/rust-radio-init-diff.md).
// Each is a device-test candidate behind its own feature; the default build has none of them.

/// `phy-hooks`: the PHY blob's weak hooks, as ESP-IDF overrides them in components/esp_phy/src/phy_override.c.
/// Without this the blob's defaults link: phy_set_pwdet_power and phy_i2c_enter/exit_critical are a bare `ret`.
#[cfg(feature = "phy-hooks")]
mod hooks {
    use core::ptr::{read_volatile, write_volatile};
    use core::sync::atomic::{AtomicU32, Ordering};

    unsafe fn set_bits(addr: u32, mask: u32, on: bool) {
        let r = addr as *mut u32;
        unsafe {
            let v = read_volatile(r);
            write_volatile(r, if on { v | mask } else { v & !mask });
        }
    }

    // hal/esp32c3/include/hal/sar_ctrl_ll.h: PWDET_CONF_REG, SAR_POWER_FORCE bit 7, SAR_POWER_CNTL bit 6.
    const PWDET_CONF: u32 = 0x6000_E060;

    /// sar_periph_ctrl_pwdet_power_acquire/release: SAR forced on while the PHY measures TX power, FSM otherwise.
    #[unsafe(no_mangle)]
    #[esp_hal::ram]
    extern "C" fn phy_set_pwdet_power(en: bool) {
        unsafe {
            if en {
                set_bits(PWDET_CONF, (1 << 7) | (1 << 6), true);
            } else {
                set_bits(PWDET_CONF, 1 << 7, false);
            }
        }
    }

    /// temperature_sensor_power_acquire/release without the module resets (the app's ADC1 shares APB_SARADC).
    #[unsafe(no_mangle)]
    #[esp_hal::ram]
    extern "C" fn phy_set_tsens_power(en: bool) {
        unsafe {
            if en {
                set_bits(0x6000_E044, 1 << 18, false); // ANA_CONFIG_REG: I2C_SAR_FORCE_PD off
                set_bits(0x6000_E048, 1 << 16, true); // ANA_CONFIG2_REG: I2C_SAR_FORCE_PU on
                set_bits(0x600C_0010, 1 << 28, true); // SYSTEM_PERIP_CLK_EN0: APB_SARADC_CLK_EN
                set_bits(0x600C_0014, 1 << 10, true); // SYSTEM_PERIP_CLK_EN1: TSENS_CLK_EN
            }
            set_bits(0x6004_0058, 1 << 22, en); // APB_SARADC_APB_TSENS_CTRL: TSENS_PU
        }
    }

    // regi2c_enter/exit_critical: ESP-IDF holds a spinlock (interrupts off) around every analog I2C sequence.
    // Single core: mask MIE, and restore it only when the outermost section ends.
    static DEPTH: AtomicU32 = AtomicU32::new(0);
    static MIE_WAS_ON: AtomicU32 = AtomicU32::new(0);

    #[unsafe(no_mangle)]
    #[esp_hal::ram]
    extern "C" fn phy_i2c_enter_critical() {
        let old: u32;
        unsafe { core::arch::asm!("csrrci {0}, mstatus, 8", out(reg) old) };
        // riscv32imc has no atomic RMW; interrupts are already masked here.
        let depth = DEPTH.load(Ordering::Relaxed);
        DEPTH.store(depth + 1, Ordering::Relaxed);
        if depth == 0 {
            MIE_WAS_ON.store(old & 8, Ordering::Relaxed);
        }
    }

    #[unsafe(no_mangle)]
    #[esp_hal::ram]
    extern "C" fn phy_i2c_exit_critical() {
        let depth = DEPTH.load(Ordering::Relaxed).saturating_sub(1);
        DEPTH.store(depth, Ordering::Relaxed);
        if depth == 0 && MIE_WAS_ON.load(Ordering::Relaxed) != 0 {
            unsafe { core::arch::asm!("csrsi mstatus, 8") };
        }
    }
}

/// `phy-track`: ESP-IDF runs phy_param_track_tot(wifi, ble) at PHY enable and every 1000 ms
/// (components/esp_phy/src/phy_common.c:53-120, CONFIG_ESP_PHY_PLL_TRACK_PERIOD_MS). esp-phy never calls it.
#[cfg(feature = "phy-track")]
pub async fn phy_track() {
    unsafe extern "C" {
        fn phy_param_track_tot(en_wifi: bool, en_ble_154: bool);
    }
    loop {
        unsafe { phy_param_track_tot(true, false) };
        embassy_time::Timer::after_millis(1000).await;
    }
}

/// `rtc-dbias`: the parts of ESP-IDF rtc_init (components/esp_hw_support/port/esp32c3/rtc_init.c) that
/// esp-hal's rtc_cntl/rtc/esp32c3.rs leaves out: set_rtc_dig_dbias (an empty stub there), the SAR power FSM
/// (sar_periph_ctrl_init) and I2C_ULP_IR_FORCE_XPD_CK = 1 (esp-hal writes 0). Call right after esp_hal::init.
#[cfg(feature = "rtc-dbias")]
pub fn rtc_dbias() {
    use esp_hal::efuse::{self, DIG_DBIAS_HVT, K_DIG_LDO, K_RTC_LDO, V_DIG_DBIAS20, V_RTC_DBIAS20};
    unsafe extern "C" {
        fn rom_i2c_writeReg_Mask(block: u8, host: u8, reg: u8, msb: u8, lsb: u8, data: u8);
    }
    let rev = efuse::chip_revision();
    let (mut rtc, mut dig) = (28i32, 28i32);
    if rev.major as u32 * 100 + rev.minor as u32 >= 3 {
        let hvt = efuse::read_field_le::<u8>(DIG_DBIAS_HVT) as i32;
        if hvt != 0 {
            dig = (hvt + 4).min(31);
            // get_rtc_dbias_by_efuse, with its sign decoding.
            let k_rtc = efuse::read_field_le::<u8>(K_RTC_LDO) as i32;
            let k_dig = efuse::read_field_le::<u8>(K_DIG_LDO) as i32;
            let v_rtc = efuse::read_field_le::<u8>(V_RTC_DBIAS20) as i32;
            let v_dig = efuse::read_field_le::<u8>(V_DIG_DBIAS20) as i32;
            let k_rtc = if k_rtc & 0x40 != 0 {
                -(k_rtc & 0x3f)
            } else {
                k_rtc
            };
            let k_dig = if k_dig & 0x40 != 0 {
                -(k_dig & 0x3f)
            } else {
                k_dig
            };
            let v_rtc = if v_rtc & 0x80 != 0 {
                -(v_rtc & 0x7f)
            } else {
                v_rtc
            };
            let v_dig = if v_dig & 0x80 != 0 {
                -(v_dig & 0x7f)
            } else {
                v_dig
            };
            let v_rtc20 = 10800 + v_rtc * 10000 / 500;
            let v_dig20 = 10860 + v_dig * 10000 / 500;
            let (k_rtc, k_dig) = (215 + k_rtc, 213 + k_dig);
            let v_dig_target = v_dig20 + k_dig * (dig - 20);
            rtc = 15;
            while rtc < 31 && v_rtc20 + k_rtc * (rtc - 20) < v_dig_target - 250 {
                rtc += 1;
            }
        }
    }
    unsafe {
        // I2C_DIG_REG 0x6D: EXT_RTC_DREG reg 4 [4:0], EXT_DIG_DREG reg 6 [4:0] (soc/regi2c_dig_reg.h).
        rom_i2c_writeReg_Mask(0x6d, 0, 4, 4, 0, rtc as u8);
        rom_i2c_writeReg_Mask(0x6d, 0, 6, 4, 0, dig as u8);
        // I2C_ULP 0x61: IR_FORCE_XPD_CK reg 0 [2] (soc/regi2c_lp_bias.h).
        rom_i2c_writeReg_Mask(0x61, 0, 0, 2, 2, 1);
        // RTC_CNTL_SENSOR_CTRL_REG (0x6000_8000 + 0x11C): FORCE_XPD_SAR [31:30] = 0, SAR power under FSM.
        let r = 0x6000_811C as *mut u32;
        r.write_volatile(r.read_volatile() & !(0b11 << 30));
    }
    esp_println::println!(
        "[radio-fix] rtc_dbias rev {}.{} rtc {} dig {}",
        rev.major,
        rev.minor,
        rtc,
        dig
    );
}
