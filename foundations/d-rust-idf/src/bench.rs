use std::ffi::CStr;
use std::sync::Mutex;

use esp_idf_svc::sys;
use x3_core::app::Buf;
use x3_core::metrics::{self, Bench, Metrics};

static METRICS: Mutex<Metrics<48>> = Mutex::new(Metrics::with_capacity("rust-idf", "device"));
static TASK_NAMES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

pub fn metric(name: &'static str, stage: &'static str, value: u64) {
    let mut line = Buf::<192>::new();
    METRICS
        .lock()
        .unwrap()
        .emit(&mut line, name, stage, value as u32, uptime_ms() as u32)
        .unwrap();
    println!("{}", line.as_str());
}

pub fn snapshot() -> Metrics<48> {
    *METRICS.lock().unwrap()
}

pub fn free_heap() -> usize {
    unsafe { sys::heap_caps_get_free_size(sys::MALLOC_CAP_8BIT) }
}

pub fn min_free_heap() -> usize {
    unsafe { sys::heap_caps_get_minimum_free_size(sys::MALLOC_CAP_8BIT) }
}

pub fn uptime_us() -> u64 {
    unsafe { sys::esp_timer_get_time() as u64 }
}

pub fn uptime_ms() -> u64 {
    uptime_us() / 1000
}

pub fn sample(stage: &'static str) -> [usize; 2] {
    let free = free_heap();
    let min = min_free_heap();
    let largest = unsafe { sys::heap_caps_get_largest_free_block(sys::MALLOC_CAP_8BIT) };
    metric("heap_free", stage, free as u64);
    metric("heap_min", stage, min as u64);
    metric("heap_largest", stage, largest as u64);

    unsafe {
        let n = sys::uxTaskGetNumberOfTasks() as usize;
        let mut tasks = vec![sys::TaskStatus_t::default(); n + 4];
        let mut captured = vec![[0u8; sys::configMAX_TASK_NAME_LEN as usize]; tasks.len()];
        // FreeRTOS returns pointers into TCBs. On the single-core C3, copy before tasks can run again.
        sys::vTaskSuspendAll();
        let got =
            sys::uxTaskGetSystemState(tasks.as_mut_ptr(), tasks.len() as u32, std::ptr::null_mut());
        for (task, name) in tasks.iter().zip(&mut captured).take(got as usize) {
            let bytes = CStr::from_ptr(task.pcTaskName).to_bytes();
            name[..bytes.len()].copy_from_slice(bytes);
        }
        sys::xTaskResumeAll();
        for (task, name) in tasks.iter().zip(&captured).take(got as usize) {
            let name = CStr::from_bytes_until_nul(name).unwrap().to_string_lossy();
            let mut names = TASK_NAMES.lock().unwrap();
            let stage = names
                .iter()
                .copied()
                .find(|&s| s == name)
                .unwrap_or_else(|| {
                    // Keep a copy because FreeRTOS owns the original name only until task deletion.
                    let stage = Box::leak(name.into_owned().into_boxed_str());
                    names.push(stage);
                    stage
                });
            metric("stack_hwm", stage, task.usStackHighWaterMark as u64);
        }
    }
    [free, min]
}

pub fn end(bench: Bench, result: &str) {
    end_named(bench.name(), result);
}

pub fn end_named(name: &str, result: &str) {
    sample("scenario_end");
    println!("@B end {name} {result}");
}

/// A contract scenario, or a capability check (`bench https|sd|hid`) built in by a cargo feature.
pub enum Command {
    Bench(Bench),
    #[cfg(feature = "caps")]
    Cap(&'static str),
}

#[cfg(feature = "caps")]
const CAPS: &[&str] = &[
    #[cfg(feature = "cap-https")]
    "https",
    #[cfg(feature = "cap-sd")]
    "sd",
    #[cfg(feature = "cap-hid")]
    "hid",
    #[cfg(feature = "cap-hid")]
    "hid-clear",
    #[cfg(feature = "cap-hid")]
    "hid-key",
];

/// Run a capability check between heap samples: free/min/largest before, the lowest free heap
/// during the check (stage `<name>_run`, stage names are static), then `scenario_end` after.
#[cfg(feature = "caps")]
pub fn cap(name: &'static str, check: impl FnOnce() -> String) {
    println!("@B start {name}");
    sample("cap_start");
    unsafe { sys::heap_caps_monitor_local_minimum_free_size_start() };
    let result = check();
    // While monitoring, heap_caps_get_minimum_free_size returns the low since the start call.
    let stage = match name {
        "https" => "https_run",
        "sd" => "sd_run",
        _ => "hid_run",
    };
    metric("heap_min", stage, min_free_heap() as u64);
    unsafe { sys::heap_caps_monitor_local_minimum_free_size_stop() };
    end_named(name, &result);
}

pub struct Console {
    line: Buf<64>,
    overflow: bool,
}

impl Console {
    pub fn new() -> Self {
        Self {
            line: Buf::new(),
            overflow: false,
        }
    }

    pub fn poll(&mut self) -> Option<Command> {
        use std::fmt::Write;
        // Limit work per pass so input cannot starve buttons or sleep.
        for _ in 0..64 {
            // Read the USB-Serial-JTAG RX FIFO directly, as IDF's usb_serial_jtag_ll_read_rxfifo does.
            // IDF's VFS sees RX only through the driver, whose ring buffers cost ~4 KB IRAM plus heap.
            const EP1: *const u32 = sys::DR_REG_USB_SERIAL_JTAG_BASE as _;
            const EP1_CONF: *const u32 = (sys::DR_REG_USB_SERIAL_JTAG_BASE + 4) as _;
            const OUT_EP_DATA_AVAIL: u32 = 1 << 2;
            if unsafe { EP1_CONF.read_volatile() } & OUT_EP_DATA_AVAIL == 0 {
                break;
            }
            let byte = unsafe { EP1.read_volatile() } as u8;
            if matches!(byte, b'\r' | b'\n') {
                let line = std::mem::replace(&mut self.line, Buf::new());
                if std::mem::take(&mut self.overflow) {
                    continue;
                }
                #[cfg(feature = "caps")]
                {
                    let mut words = line.as_str().split_whitespace();
                    if let (Some("bench"), Some(name), None) = (words.next(), words.next(), words.next()) {
                        if let Some(&cap) = CAPS.iter().find(|&&cap| cap == name) {
                            return Some(Command::Cap(cap));
                        }
                    }
                }
                match metrics::parse_bench(line.as_str()) {
                    Some(Ok(command)) => return Some(Command::Bench(command)),
                    Some(Err(())) => println!(
                        "@B end {} fail unsupported",
                        line.as_str().split_whitespace().nth(1).unwrap_or("")
                    ),
                    None => {}
                }
            } else if !byte.is_ascii() || self.line.write_char(char::from(byte)).is_err() {
                self.overflow = true;
            }
        }
        None
    }
}
