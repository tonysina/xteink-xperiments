use esp_idf_svc::hal::{
    delay::{Ets, FreeRtos, TickType},
    i2c::I2cDriver,
};

use x3_core::app::Status;

const BQ: u8 = 0x55;
const RTC: u8 = 0x68;

fn read<const N: usize>(bus: &mut I2cDriver<'_>, addr: u8, reg: u8) -> Option<[u8; N]> {
    let mut data = [0; N];
    match bus.write_read(addr, &[reg], &mut data, TickType::new_millis(50).ticks()) {
        Ok(()) => Some(data),
        Err(error) => {
            log::warn!("[i2c] 0x{addr:02x} reg 0x{reg:02x}: {error}");
            None
        }
    }
}

pub fn sample(bus: &mut I2cDriver<'_>, status: &mut Status) {
    status.battery_soc = read(bus, BQ, 0x2c).map(u16::from_le_bytes);
    Ets::delay_us(66);
    status.battery_ma = read(bus, BQ, 0x0c).map(i16::from_le_bytes);
    status.temp_c = read(bus, RTC, 0x11)
        .map(|[hi, lo]| hi as i8 as f32 + (lo >> 6) as f32 * 0.25)
        .filter(|t| (-40.0..=85.0).contains(t));
}

pub fn log_boot(bus: &mut I2cDriver<'_>, status: &mut Status) {
    // The gauge's first transaction after power-up times out (device 2026-12-03); later ones work.
    // Wait for it with short probes, at most ~100 ms, before the logged read.
    for _ in 0..5 {
        let mut soc = [0; 2];
        if bus.write_read(BQ, &[0x2c], &mut soc, TickType::new_millis(10).ticks()).is_ok() {
            break;
        }
        FreeRtos::delay_ms(10);
    }
    sample(bus, status);
    println!(
        "[sensors] BQ27220 soc={:?}% current={:?} mA",
        status.battery_soc, status.battery_ma
    );
    println!(
        "[sensors] DS3231 time={:?} temp={:?} C",
        time(bus),
        status.temp_c
    );
    println!("[sensors] QMI8658 raw XYZ={:?}", accel(bus));
}

fn time(bus: &mut I2cDriver<'_>) -> Option<String> {
    let [s, m, h, _, day, month, year] = read(bus, RTC, 0)?;
    let bcd = |n: u8| (n >> 4) * 10 + (n & 15);
    let hour = if h & 0x40 != 0 {
        bcd(h & 0x1f) % 12 + if h & 0x20 != 0 { 12 } else { 0 }
    } else {
        bcd(h & 0x3f)
    };
    let year = 2000 + u16::from(bcd(year)) + if month & 0x80 != 0 { 100 } else { 0 };
    Some(format!(
        "{year:04}-{:02}-{:02}T{hour:02}:{:02}:{:02}",
        bcd(month & 0x1f),
        bcd(day & 0x3f),
        bcd(m & 0x7f),
        bcd(s & 0x7f)
    ))
}

fn accel(bus: &mut I2cDriver<'_>) -> Option<[i16; 3]> {
    let addr = [0x6b, 0x6a]
        .into_iter()
        .find(|&addr| read(bus, addr, 0) == Some([0x05]))?;
    let timeout = TickType::new_millis(50).ticks();
    // Soft reset first (RESET 0x60 <- 0xB0, done when 0x4D reads 0x80): the chip is battery-powered and keeps a
    // stuck state across our reboots; on the X3 it accepted the config below but never sampled (2026-12-04).
    bus.write(addr, &[0x60, 0xb0], timeout).ok()?;
    let mut reset_ms = None;
    for i in 1..=10 {
        FreeRtos::delay_ms(5);
        if read::<1>(bus, addr, 0x4d) == Some([0x80]) {
            reset_ms = Some(i * 5);
            break;
        }
    }
    println!("[sensors] QMI8658 reset done after {reset_ms:?} ms");
    // Same order as freeink-sdk's Imu: engines off, then configure, then enable.
    for (reg, value) in [
        (0x08, 0x00), // CTRL7: all off while configuring
        (0x02, 0x40), // CTRL1: oscillator on, auto-increment, little endian
        (0x03, 0x06), // CTRL2: ±2 g, ODR ~117 Hz, self-test off
        (0x04, 0x56), // CTRL3: gyro ±512 dps, ODR ~117 Hz (as freeink-sdk)
        (0x08, 0x03), // CTRL7: accel + gyro (freeink-sdk; accel-only read full scale on the X3)
    ] {
        bus.write(addr, &[reg, value], timeout).ok()?;
    }
    // Wait for a fresh sample (STATUS0 aDA) instead of reading the reset value of the data registers.
    let mut ready_ms = None;
    for i in 1..=30 {
        FreeRtos::delay_ms(10);
        if read::<1>(bus, addr, 0x2e).is_some_and(|[status]| status & 1 != 0) {
            ready_ms = Some(i * 10);
            break;
        }
    }
    let ctrl: Option<[u8; 7]> = read(bus, addr, 0x02);
    // freeink-sdk reads gyro (0x3b) before accel (0x35).
    let gyro: Option<[u8; 6]> = read(bus, addr, 0x3b);
    let data = read(bus, addr, 0x35);
    println!("[sensors] QMI8658 at 0x{addr:02x} CTRL1..7={ctrl:02x?} aDA after {ready_ms:?} ms accel raw {data:02x?} gyro raw {gyro:02x?}");
    if let Err(error) = bus.write(addr, &[0x08, 0x00], timeout) {
        log::warn!("[i2c] QMI8658 standby: {error}");
    }
    let [xl, xh, yl, yh, zl, zh] = data?;
    Some([
        i16::from_le_bytes([xl, xh]),
        i16::from_le_bytes([yl, yh]),
        i16::from_le_bytes([zl, zh]),
    ])
}
