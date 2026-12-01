# Bench parity: Rust build (c-rust-esphal)

These are the parity settings from the bench contract (section 4), as this build uses them. Nothing was flashed. "Verified" means the build reads the value. It does not mean someone measured it on an X3.

| Setting | Contract | Exact key / value used | Deviation |
|---|---|---|---|
| CPU clock | 160 MHz | `src/main.rs`: `esp_hal::Config::default().with_cpu_clock(CpuClock::_160MHz)` (was `CpuClock::max()`, also 160 on the C3) | none |
| Optimization | size, fat LTO, 1 CGU | `Cargo.toml` `[profile.release]`: `opt-level = "s"`, `lto = "fat"`, `codegen-units = 1` (`debug = 1` only adds ELF debug info, not image bytes) | none |
| WiFi static RX | 4 | `src/radios.rs` `ControllerConfig::with_static_rx_buf_num(4)` | none |
| WiFi dynamic RX | 16 | `.with_dynamic_rx_buf_num(16)` | none |
| WiFi dynamic TX | 16 | `.with_dynamic_tx_buf_num(16)` (static TX stays 0, the esp-radio default) | none |
| AMPDU TX | off | `.with_ampdu_tx_enable(false)` (AMPDU RX stays on, the esp-radio and IDF default) | none |
| RX block-ack window | 4 | `.with_rx_ba_win(4)` | none |
| TCP MSS | 1436 | `.cargo/config.toml` `[env] ESP_RADIO_CONFIG_WIFI_MTU = "1476"`. smoltcp sets MSS = MTU − 40 = 1436. | Indirect: the MTU is set and the MSS follows from it. The MSS on the wire is not checked yet. |
| TCP receive window | 5744 | `src/http.rs` picoserve socket buffers: rx `[0; 5744]`, tx 1536, request buffer 2048 | none for RX. The contract does not set a TX size. |
| HTTP sockets | max 4 | `listen_and_serve` serves **1** connection at a time. `embassy_net::StackResources<4>` (DHCP uses one). | **Deviation.** Each concurrent picoserve connection needs its own 9.3 KB of buffers inside the main task future, and RAM is the tightest constraint here (see below). Sequential runner requests are not affected. Parallel clients are queued by the TCP backlog, not served. |
| BLE roles | peripheral + broadcaster only | `Cargo.toml` trouble-host features `["peripheral", "gatt", "derive", "default-packet-pool"]`, with no `central` or `scan` | none |
| BLE connections | 1 | `ExternalController::<_, 1>`, `HostResources::<DefaultPacketPool, 1, 2>` (1 connection, 2 L2CAP channels) | none |
| Preferred ATT MTU | 247 | trouble-host `DEFAULT_PACKET_POOL_MTU = 251` (default, `build.rs:13`), which is 247 + the 4-byte L2CAP header | Default, not set explicitly. Negotiation is not tested until a device exists. |
| Framebuffers | 2 × 52,272 B | `static FRAMES: ConstStaticCell<[[u8; BYTES]; 2]>`, `BYTES = 52_272`, in `.bss` | none |
| Logging | info, USB-Serial-JTAG | `esp-println` `jtag-serial` (default feature `log-usb`). Under `--features qemu`, UART0 is used because QEMU has no USB-JTAG console. | The build has no `log` crate and no levels. Every line is an unconditional `println!` at info level. No debug output exists. |
| Library versions | all pinned | Every direct dependency is pinned with `=x.y.z`. `Cargo.lock` pins the rest, and all builds use `--locked --offline`. rustc 1.100.1 (`20ddd0171 2026-11-25`) is in `.toolchain/`. | The toolchain is pinned by the vendored `.toolchain/` directory, not by a `rust-toolchain.toml`. |

## Heap and stack split (re-checked)

| Region | Bake-off | Final | Why |
|---|---:|---:|---|
| Reclaimed heap (`.dram2_uninit`) | 64 KB | **64 KB** | This is the second-stage bootloader RAM, freed after boot. It is the whole region. |
| Main heap arena (`.bss`) | 88 KB | **84 KB** | The contract's TCP RX window (5744 B, was 1536) grew the main future by 4.2 KB. At 88 KB the link fails with `Main stack is smaller than 8192 bytes`. |
| Main stack (`.stack`) | 14,224 B | **11,256 B** | This is the space left over. It is 3 KB above esp-hal's 8 KB minimum. |
| Total heap | 152 KB | **148 KB** | QEMU `@M heap_free` at `boot` = 151,548 B before any allocation. `heap_largest` = 86,012 B, which is the 84 KB arena. |

Why 84 KB instead of the maximum that fits (87 KB leaves 48 B over the minimum): 84 KB keeps about 3 KB of stack margin until `stack_hwm` is measured with WiFi, BLE and HTTP running. In QEMU, 2.1 KB of the stack was already used before the scheduler started (`stack_hwm` 9,128 B left at boot). Interrupts run on this stack too. When device numbers exist, move the margin to whichever metric is closer to its limit. The other RAM changes from this work are the 32-entry metric table (about 0.8 KB `.bss`), the console line buffer (64 B) and the `/status` service future.

Static DRAM now (`llvm-size -A`): `.data` 12,656 + `.data.wifi` 1,016 + `.bss` 229,656 + `.stack` 11,256. The app image is 808,960 B (was 797,056 B).
