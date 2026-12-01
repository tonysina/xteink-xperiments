// Raw register reads: BQ27220 (0x55) SOC 0x2C / current 0x0C, DS3231 (0x68) temperature 0x11.
use embassy_time::{Duration, with_timeout};
use esp_hal::{Async, i2c::master::I2c};

/// Every I2C transaction goes through here: a missing or stuck device (or QEMU, which has no I2C0 model)
/// otherwise never completes the await. A timeout logs one line and reads as absent.
async fn io<T, E>(addr: u8, f: impl Future<Output = Result<T, E>>) -> Option<T> {
    match with_timeout(Duration::from_millis(50), f).await {
        Ok(r) => r.ok(),
        Err(_) => {
            esp_println::println!("[i2c] 0x{:02x} timeout", addr);
            None
        }
    }
}

async fn word(bus: &mut I2c<'_, Async>, reg: u8) -> Option<u16> {
    let mut b = [0; 2];
    io(0x55, bus.write_read_async(0x55, &[reg], &mut b)).await?;
    Some(u16::from_le_bytes(b))
}

pub async fn sample(bus: &mut I2c<'_, Async>) -> (Option<u16>, Option<i16>, Option<f32>) {
    let soc = word(bus, 0x2c).await;
    let ma = word(bus, 0x0c).await.map(|w| w as i16);
    let mut t = [0; 2];
    let temp = io(0x68, bus.write_read_async(0x68, &[0x11], &mut t))
        .await
        .map(|_| t[0] as i8 as f32 + (t[1] >> 6) as f32 * 0.25);
    (soc, ma, temp)
}

/// QMI8658 IMU (0x6B, else 0x6A): WHO_AM_I 0x05, accel only at ±4 g, one raw XYZ sample, then standby.
pub async fn imu(bus: &mut I2c<'_, Async>) -> Option<[i16; 3]> {
    for addr in [0x6b, 0x6a] {
        let mut id = [0];
        if io(addr, bus.write_read_async(addr, &[0x00], &mut id))
            .await
            .is_none()
            || id[0] != 0x05
        {
            continue;
        }
        io(addr, bus.write_async(addr, &[0x02, 0x40])).await?; // CTRL1: register auto-increment
        io(addr, bus.write_async(addr, &[0x03, 0x16])).await?; // CTRL2: ±4 g, ODR code 6
        io(addr, bus.write_async(addr, &[0x08, 0x01])).await?; // CTRL7: accelerometer on
        embassy_time::Timer::after_millis(20).await; // start-up plus one sample
        let mut d = [0; 6];
        let read = io(addr, bus.write_read_async(addr, &[0x35], &mut d)).await; // AX_L..AZ_H
        let _ = io(addr, bus.write_async(addr, &[0x08, 0x00])).await; // CTRL7: standby
        read?;
        let w = |i: usize| i16::from_le_bytes([d[i], d[i + 1]]);
        return Some([w(0), w(2), w(4)]);
    }
    None
}
