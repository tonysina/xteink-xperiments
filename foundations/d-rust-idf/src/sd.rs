//! `bench sd`: mount the SD card, list the root, time a read, unmount. Read-only in effect: nothing here
//! formats, writes, renames or deletes (the card holds the user's Interleaf books and settings).
//! Wiring (Interleaf BoardConfig.h, XTEINK_X3): display SPI2 bus (SCLK 8, MOSI 10), MISO 7, CS 12,
//! card power GPIO13 active-high.
use std::fs;
use std::io::Read;

use esp_idf_svc::fs::fatfs::Fatfs;
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::gpio::{AnyIOPin, Gpio12, Output, PinDriver};
use esp_idf_svc::hal::sd::{config::Configuration, spi::SdSpiHostDriver, SdCardDriver};
use esp_idf_svc::hal::spi::SpiDriver;
use esp_idf_svc::io::vfs::MountedFatfs;
use esp_idf_svc::sys;

use crate::bench::uptime_us;

const CS: i32 = 12;
const ROOT: &str = "/sd";
const READ_MAX: u64 = 1024 * 1024;

pub fn bench(bus: &'static SpiDriver<'static>, power: &mut PinDriver<'static, Output>) -> String {
    let result = power.set_high().map_err(|e| e.to_string()).and_then(|()| {
        FreeRtos::delay_ms(120); // card power-up, as Interleaf's mount does
        run(bus)
    });
    // sdspi leaves CS as a floating input: drive it high again (deselected), then cut the card's power.
    unsafe {
        sys::gpio_set_level(CS, 1);
        sys::gpio_set_direction(CS, sys::gpio_mode_t_GPIO_MODE_OUTPUT);
    }
    let _ = power.set_low();
    match result {
        Ok(()) => "ok".into(),
        Err(error) => format!("fail {error}"),
    }
}

fn run(bus: &'static SpiDriver<'static>) -> Result<(), String> {
    // main keeps a PinDriver on GPIO12 (CS high); sdspi takes the pin over for the bench only.
    let cs = unsafe { Gpio12::steal() };
    let host = SdSpiHostDriver::new(
        bus,
        Some(cs),
        None::<AnyIOPin>,
        None::<AnyIOPin>,
        None::<AnyIOPin>,
        None,
    )
    .map_err(|e| format!("host {e}"))?;
    let card = SdCardDriver::new_spi(host, &Configuration::new()).map_err(|e| format!("card {e}"))?;
    let csd = card.card().csd;
    println!(
        "[sd] card {} MB",
        csd.capacity as u64 * csd.sector_size as u64 / (1024 * 1024)
    );
    let fatfs = Fatfs::new_sdcard(0, card).map_err(|e| format!("fatfs {e}"))?;
    // No format: a card that does not mount fails the bench. One open file at a time.
    let _mounted = MountedFatfs::mount(fatfs, ROOT, 1).map_err(|e| format!("mount {e}"))?;

    let mut largest: Option<(u64, std::path::PathBuf)> = None;
    let entries = fs::read_dir(ROOT).map_err(|e| format!("readdir {e}"))?;
    for (i, entry) in entries.enumerate() {
        let entry = entry.map_err(|e| format!("readdir {e}"))?;
        if i < 20 {
            println!("[sd] {}", entry.file_name().to_string_lossy());
        }
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() && largest.as_ref().is_none_or(|(len, _)| meta.len() > *len) {
                largest = Some((meta.len(), entry.path()));
            }
        }
    }

    let Some((len, path)) = largest else {
        return Err("no-file".into());
    };
    let mut file = fs::File::open(&path).map_err(|e| format!("open {e}"))?; // read-only
    let mut buf = vec![0u8; 4096];
    let mut read = 0u64;
    let start = uptime_us();
    while read < READ_MAX.min(len) {
        match file.read(&mut buf).map_err(|e| format!("read {e}"))? {
            0 => break,
            n => read += n as u64,
        }
    }
    let us = (uptime_us() - start).max(1);
    println!(
        "[sd] read {read} B of {} in {} ms = {} KB/s",
        path.display(),
        us / 1000,
        read * 1_000_000 / 1024 / us
    );
    Ok(())
}
