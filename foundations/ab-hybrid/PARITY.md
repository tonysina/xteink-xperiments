# Bench parity: ESP-IDF hybrid (`build":"idf"`)

Source of truth: `sdkconfig.defaults` (+ `sdkconfig.qemu` for the QEMU build). Values below are read back from the
generated `sdkconfig` after a clean `idf.py build` (IDF v5.5.6).

| Setting | Contract | Exact config used | Deviation |
|---|---|---|---|
| CPU clock | 160 MHz | `CONFIG_ESP_DEFAULT_CPU_FREQ_MHZ_160=y` (`CONFIG_ESP_DEFAULT_CPU_FREQ_MHZ=160`); QEMU log: `cpu freq: 160000000 Hz` | None. QEMU timing is not real-silicon timing. |
| Optimization | size | `CONFIG_COMPILER_OPTIMIZATION_SIZE=y` (-Os), `CONFIG_BOOTLOADER_COMPILER_OPTIMIZATION_SIZE=y` | No LTO: ESP-IDF has no supported LTO option, so the Rust `lto = "fat"`, `codegen-units = 1` has no IDF equivalent. Assertions stay on (`CONFIG_COMPILER_OPTIMIZATION_ASSERTIONS_ENABLE=y`, IDF default). |
| WiFi static RX | 4 | `CONFIG_ESP_WIFI_STATIC_RX_BUFFER_NUM=4` | None |
| WiFi dynamic RX | 16 | `CONFIG_ESP_WIFI_DYNAMIC_RX_BUFFER_NUM=16` | None |
| WiFi dynamic TX | 16 | `CONFIG_ESP_WIFI_DYNAMIC_TX_BUFFER_NUM=16` | None |
| AMPDU TX | off | `# CONFIG_ESP_WIFI_AMPDU_TX_ENABLED is not set` | None |
| RX block-ack window | 4 | `CONFIG_ESP_WIFI_RX_BA_WIN=4` | None |
| TCP MSS | 1436 | `CONFIG_LWIP_TCP_MSS=1436` | None |
| TCP receive window | 5744 | `CONFIG_LWIP_TCP_WND_DEFAULT=5744` | None (send buffer left at IDF default `CONFIG_LWIP_TCP_SND_BUF_DEFAULT=5760`; not in the contract) |
| HTTP server sockets | max 4 | `httpd_config_t.max_open_sockets = 4` in `main/net.c` `http_start()` | None. `CONFIG_LWIP_MAX_SOCKETS=10` (IDF default) is the lwIP-wide limit; httpd also holds its listen and control sockets. |
| BLE roles | peripheral + broadcaster | `CONFIG_BT_NIMBLE_ROLE_PERIPHERAL=y`, `CONFIG_BT_NIMBLE_ROLE_BROADCASTER=y`, central and observer `is not set` | None (changed from the bake-off build, which had all four roles) |
| BLE connections | 1 | `CONFIG_BT_NIMBLE_MAX_CONNECTIONS=1` | None |
| ATT MTU | preferred 247 | `CONFIG_BT_NIMBLE_ATT_PREFERRED_MTU=247` | None (the peer decides the final MTU) |
| Framebuffers | exactly 2 × 52,272 B | two `malloc(X3_FB_BYTES)` in `app_init()` (`main/app.c`); no third buffer anywhere | `bench render` draws into the back buffer (the previous image), so that image is lost after a bench run. |
| Logging level | info | `CONFIG_LOG_DEFAULT_LEVEL_INFO=y` (`=3`) | NimBLE has its own level: `CONFIG_BT_NIMBLE_LOG_LEVEL_WARNING=y`, kept from the bake-off build to keep the console readable. |
| Log transport | USB-Serial-JTAG | `CONFIG_ESP_CONSOLE_USB_SERIAL_JTAG=y`; console input via `usb_serial_jtag_driver_install` + `usb_serial_jtag_vfs_use_driver` | QEMU build only: `CONFIG_ESP_CONSOLE_UART_DEFAULT=y` (QEMU emulates UART0, not USB-Serial-JTAG). |
| Library versions | pinned | ESP-IDF **v5.5.6** (read-only toolchain in `../a-espidf-native/.toolchain`), riscv32-esp-elf GCC 14.2.0_20260121, QEMU esp_develop_9.2.2_20260417. No managed components (no `idf_component.yml`, so no `dependencies.lock`). Vendored freeink drivers pinned at `57cd928`, SHA-256 per file in `components/freeink-x3/VENDORED.md`. | None |

Other settings added for the bench (not in the contract):
- `CONFIG_FREERTOS_USE_TRACE_FACILITY=y`: needed for `uxTaskGetSystemState()` (per-task `stack_hwm`). Costs a few bytes per task.
- QEMU only: `CONFIG_ETH_USE_OPENETH=y`, so the HTTP server runs in QEMU over open_eth. The open_eth MAC, PHY and the `emac_rx` task exist only in the QEMU image, so QEMU heap numbers after `after_display` are not device numbers: free heap drops 39,612 B from `after_display` to `after_http` (open_eth, lwIP, httpd and the console task together; measured, not split up).
- QEMU only: idle timeout 15 s instead of 5 min (`IDLE_MS` in `main/main.c`), so `bench idle` ends in seconds.
