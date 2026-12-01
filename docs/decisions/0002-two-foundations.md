# 0002: Two foundations, ESP-IDF hybrid and Rust

Date: 2026-12-01. Status: accepted.

**Context.** Three options were explored (plain ESP-IDF with hand-ported drivers, ESP-IDF with an Arduino shim, Rust).
The display drivers were the main risk; the reference C++ drivers use only five Arduino calls.

**Decision.** Keep two foundations and measure them on equal terms:
- ESP-IDF hybrid: native ESP-IDF, the reference display drivers vendored byte-for-byte with a native SPI bus.
- Rust: no_std esp-hal + Embassy, with a driver port proven byte-identical to the reference drivers by a host test.

**How ideas pick a build.** On what each foundation can do, not on what its skeleton contains today.
The only evidence-backed difference so far is BLE keyboard (HID): ready in ESP-IDF's NimBLE, from scratch in Rust.
