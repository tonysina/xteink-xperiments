# Xteink Experiments

New firmware for the Xteink X3, a pocket e-ink device, for uses other than reading books. It's separate from [InterLeaf](https://github.com/tonysina/interleaf), my reading firmware for the same device.

So far this repository holds the groundwork. I tried three foundations: ESP-IDF in C, Rust without an operating system, and Rust on ESP-IDF. I chose Rust on ESP-IDF. On the X3 it ran Wi-Fi, Bluetooth, a web server and two screen buffers with 53.5–54 KB of heap free, and it also supports HTTPS, the SD card and a Bluetooth keyboard.

## The Wi-Fi fault

With the first Rust build, the X3 could get an IP address but couldn't serve a page. A trace showed the TCP request reaching the device and the stack generating a reply. The Mac never received the reply.

I instrumented the radio on the same X3 with two builds. With esp-radio, **50–70% of transmit callbacks reported no acknowledgment**. With ESP-IDF, **all 1,005 transmissions were acknowledged** and the HTTP checks passed. The exact cause remained open. The comparison gave me enough evidence to keep Rust and switch to ESP-IDF for the radio.

[Device results](docs/ready-to-flash.md) · [Foundation comparison](docs/foundations.md) · [Benchmarks](foundations/bench/results/REPORT-1.md)

## The three foundations

- **Foundation**: [`foundations/d-rust-idf/`](foundations/d-rust-idf/), Rust std on ESP-IDF 5.5.6 (esp-idf-svc, NimBLE),
  chosen 2026-12-04 after it passed the device checklist and the capability check (HTTPS, SD, BLE HID); results in
  [docs/ready-to-flash.md](docs/ready-to-flash.md).
- **Bake-off builds**, kept as reference:
  - [`foundations/ab-hybrid/`](foundations/ab-hybrid/): ESP-IDF 5.5.6 in C, with the reference X3 display drivers vendored unchanged.
  - [`foundations/c-rust-esphal/`](foundations/c-rust-esphal/): no_std Rust (esp-hal, Embassy, esp-radio, TrouBLE). Its WiFi
    fails at the radio on the X3 (see docs/ready-to-flash.md).
- **Benchmark**: [`foundations/bench/`](foundations/bench/) (runner and reports), contract in
  [`foundations/specs/bench/_contract.md`](foundations/specs/bench/_contract.md), patched QEMU in [`foundations/qemu/`](foundations/qemu/).

## Rules
- **Simulation first.** Test in the host simulator and QEMU. A build is flashed to a test X3 only after it passes
  the ready-to-flash checklist and the owner approves. See [docs/decisions/0001-simulation-first.md](docs/decisions/0001-simulation-first.md).
- **QEMU timings only with `-icount shift=3,sleep=off`**, otherwise they measure the host, not the chip.
- WiFi credentials come from build-time env vars (`X3_WIFI_SSID`, `X3_WIFI_PASS`); never commit them.

## Quick start
Each build's README (`BAKEOFF.md` and `BENCH-READY.md` for the bake-off builds) gives exact commands. In short:
```sh
# Rust std on ESP-IDF (first run installs IDF into .toolchain; later runs: X3_OFFLINE=1)
cd foundations/d-rust-idf && . ./env.sh && cargo build --release
# ESP-IDF hybrid (needs ESP-IDF 5.5.6 on IDF_PATH)
cd foundations/ab-hybrid && idf.py build && make -C host test && bash host/e2e.sh
# Rust (toolchain 1.100.1 + riscv32imc-unknown-none-elf)
cd foundations/c-rust-esphal && cargo build --release && cargo test -p x3-core --target "$(rustc -vV | sed -n 's/host: //p')" && python3 sim/e2e.py
# Benchmark both in sim and QEMU
cd foundations/bench && python3 run.py --help
```

## Status
Milestones: **M1** bench parity in sim + QEMU, **M2** ready to flash, **M3** first X3 session.
Current comparison: [docs/foundations.md](docs/foundations.md).

## License

My original work is available under the [MIT License](LICENSE). Third-party code retains its own notices.

- FreeInk display drivers and ports · [C notice](foundations/ab-hybrid/components/freeink-x3/vendor/NOTICE) and [Rust notice](foundations/c-rust-esphal/NOTICE)
- [esp-radio 0.18.0](https://github.com/esp-rs/esp-hal/tree/347003de8a48320bb7724f53045be3afa9204411/esp-radio) with local Wi-Fi diagnostics · [MIT](foundations/c-rust-esphal/vendor/LICENSE-MIT) or [Apache 2.0](foundations/c-rust-esphal/vendor/LICENSE-APACHE)
