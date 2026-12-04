# xteink-xperiments

New, non-reader firmware for the **Xteink X3** e-ink device (ESP32-C3, 792×528 e-ink, IMU, RTC, fuel gauge, WiFi, BLE).

- **Ideas** live on the GitHub Project [*X3 ideas*](#) (one issue per idea, labelled `idea`). Rejected ideas and existing
  community projects are in [docs/ideas.md](docs/ideas.md).
- **Foundation**: [`foundations/d-rust-idf/`](foundations/d-rust-idf/), Rust std on ESP-IDF 5.5.6 (esp-idf-svc, NimBLE),
  chosen 2026-12-04 after it passed the device checklist and the capability check (HTTPS, SD, BLE HID); results in
  [docs/ready-to-flash.md](docs/ready-to-flash.md). All ideas use it.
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
Milestones: **M1** bench parity in sim + QEMU, **M2** ready to flash, **M3** first X3 session. See the issues.
Current comparison: [docs/foundations.md](docs/foundations.md).
