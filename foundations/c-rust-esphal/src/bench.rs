// Bench instrumentation on target: `@M` metric lines, heap and stack sampling, and the
// serial `bench <scenario>` reader. Line format and names: x3_core::metrics.
use crate::Shared;
use core::alloc::Layout;
use core::cell::{Cell, RefCell};
use core::sync::atomic::{AtomicBool, Ordering};
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex};
use embassy_sync::signal::Signal;
use embassy_time::Timer;
use esp_alloc::{EspHeap, HEAP, MemoryCapability, export::enumset::EnumSet};
use esp_hal::time::Instant;
use esp_println::println;
use x3_core::app::Buf;
use x3_core::metrics::{self, Bench, Metrics};

pub const ENV: &str = if cfg!(feature = "qemu") {
    "qemu"
} else {
    "device"
};
static METRICS: Mutex<CriticalSectionRawMutex, RefCell<Metrics>> =
    Mutex::new(RefCell::new(Metrics::new("rust", ENV)));

/// Time since reset from SYSTIMER; valid before esp_rtos::start.
pub fn us() -> u64 {
    Instant::now().duration_since_epoch().as_micros()
}
pub fn ms() -> u32 {
    (us() / 1000) as u32
}

/// Print one `@M` line and keep it as the latest value for GET /metrics.
pub fn metric(name: &'static str, stage: &'static str, v: u32) {
    let mut line = Buf::<192>::new();
    METRICS.lock(|m| m.borrow_mut().emit(&mut line, name, stage, v, ms()).ok());
    println!("{}", line.as_str());
}

pub fn snapshot() -> Metrics {
    METRICS.lock(|m| *m.borrow())
}

// ---- heap: low-water mark from esp-alloc's alloc hook (covers WiFi/BLE allocations too) ----
static MIN_FREE: Mutex<CriticalSectionRawMutex, Cell<usize>> = Mutex::new(Cell::new(usize::MAX));
static PROBING: AtomicBool = AtomicBool::new(false);

#[unsafe(no_mangle)]
fn _esp_alloc_alloc(heap: &EspHeap, _: EnumSet<MemoryCapability>, _: usize, _: usize) {
    // shortcut: an interrupt-context allocation during a largest-block probe is not counted; the next one is.
    if !PROBING.load(Ordering::Relaxed) {
        let free = heap.free();
        MIN_FREE.lock(|m| m.set(m.get().min(free)));
    }
}

#[unsafe(no_mangle)]
fn _esp_alloc_dealloc(_: &EspHeap, _: usize, _: usize) {}

pub fn heap_min() -> usize {
    let free = HEAP.free();
    MIN_FREE.lock(|m| m.get().min(free))
}

/// Largest single allocatable block: binary search with real allocations (excluded from heap_min).
fn heap_largest() -> usize {
    PROBING.store(true, Ordering::Relaxed);
    let (mut lo, mut hi) = (0, HEAP.free() + 1);
    while hi - lo > 4 {
        let mid = (lo + hi) / 2; // > 2, so the layout is never zero-sized
        let layout = Layout::from_size_align(mid, 4).unwrap();
        // Direct EspHeap calls: LLVM may elide an unused __rust_alloc/dealloc pair and assume success.
        let p = unsafe { HEAP.alloc_caps(EnumSet::empty(), layout) };
        if p.is_null() {
            hi = mid;
        } else {
            unsafe { core::alloc::GlobalAlloc::dealloc(&HEAP, p, layout) };
            lo = mid;
        }
    }
    PROBING.store(false, Ordering::Relaxed);
    lo
}

// ---- main stack: painted at boot, high-water mark = untouched bytes above the guard ----
unsafe extern "C" {
    static _stack_end: u8; // lowest address of the main stack
}
const PAINT: u32 = 0xA5A5_A5A5;
const GUARD: usize = 256; // skip esp-hal's stack-guard word near the bottom

fn stack_bottom() -> *mut u32 {
    (core::ptr::addr_of!(_stack_end) as usize + GUARD) as *mut u32
}

/// Fill the unused main stack with a pattern. Call first thing in main.
pub fn paint_stack() {
    let sp: usize;
    unsafe { core::arch::asm!("mv {}, sp", out(reg) sp) };
    let mut p = stack_bottom();
    while (p as usize) < sp - 512 {
        unsafe {
            p.write_volatile(PAINT);
            p = p.add(1);
        }
    }
}

/// Smallest remaining main-task stack since boot (interrupts run on this stack too).
fn stack_hwm() -> usize {
    let mut p = stack_bottom();
    while unsafe { p.read_volatile() } == PAINT {
        p = unsafe { p.add(1) };
    }
    p as usize - core::ptr::addr_of!(_stack_end) as usize
}

/// Heap and stack metrics for one stage (boot, after_display, ..., scenario_end).
pub fn sample(stage: &'static str) {
    let free = HEAP.free();
    let min = heap_min();
    metric("heap_free", stage, free as u32);
    metric("heap_min", stage, min as u32);
    metric("heap_largest", stage, heap_largest() as u32);
    metric("stack_hwm", "main", stack_hwm() as u32);
}

// ---- bench commands ----
pub static WIFI_DROP: Signal<CriticalSectionRawMutex, ()> = Signal::new();
pub static BENCH_IDLE: AtomicBool = AtomicBool::new(false);

pub fn end(scenario: &str, result: &str) {
    sample("scenario_end");
    println!("@B end {} {}", scenario, result);
}

/// Read `bench ...` lines from the console (USB-Serial-JTAG on the X3, UART0 in QEMU) and run them.
pub async fn commands(mut read: impl FnMut(&mut [u8]) -> usize, ui: &Shared<'_>) {
    let mut line = [0u8; 64];
    let mut n = 0;
    loop {
        let mut b = [0u8; 1];
        if read(&mut b) == 0 {
            Timer::after_millis(20).await;
            continue;
        }
        if b[0] != b'\n' && b[0] != b'\r' {
            if n < line.len() {
                line[n] = b[0];
                n += 1;
            }
            continue;
        }
        let text = core::str::from_utf8(&line[..n]).unwrap_or("");
        n = 0;
        let Some(cmd) = metrics::parse_bench(text) else {
            continue;
        };
        let Ok(cmd) = cmd else {
            println!(
                "@B end {} fail unsupported",
                text.split_whitespace().nth(1).unwrap_or("")
            );
            continue;
        };
        println!("@B start {}", cmd.name());
        match cmd {
            Bench::Render(count) => {
                let mut u = ui.lock().await;
                metrics::bench_render(&mut u.app, count, us, |stage, us| {
                    metric("render", stage, us)
                });
                drop(u);
                end("render", "ok");
            }
            #[cfg(not(feature = "radio"))]
            Bench::WifiDrop => end("wifi-drop", "fail no-wifi-in-qemu"),
            #[cfg(feature = "radio")]
            Bench::WifiDrop if !crate::radios::WIFI_UP.load(Ordering::Relaxed) => {
                end("wifi-drop", "fail not-connected")
            }
            #[cfg(feature = "radio")]
            Bench::WifiDrop => WIFI_DROP.signal(()), // radios::wifi_run ends it
            Bench::Snapshot => end("snapshot", "ok"), // end() emits the scenario_end sample
            Bench::Idle => {
                ui.lock().await.touch();
                BENCH_IDLE.store(true, Ordering::Relaxed); // main ends it before deep sleep
            }
        }
    }
}
