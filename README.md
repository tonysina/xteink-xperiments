# Xteink Experiments

The Xteink X3 is a pocket e-reader with an e-ink screen, buttons, Wi-Fi, Bluetooth and a motion sensor. This project is new firmware for using it as something other than a reader. My reading firmware for the same device is [InterLeaf](https://github.com/tonysina/interleaf).

The first idea I plan to build is a small console for coding agents: the X3 shows what an agent wants to do, and I approve or deny it with a button. Next on the list are a pin board for things like tickets and recipes, and a presenter remote with speaker notes. None of these is built yet. This repository holds the base they'll run on.

## What the base does on the X3

It's written in Rust on Espressif's ESP-IDF, in [`foundations/d-rust-idf/`](foundations/d-rust-idf/).

- Shows an image sent over Wi-Fi. If the upload breaks off, the old image stays.
- Shows text sent over Bluetooth.
- Pairs with a Mac as a Bluetooth keyboard and sends arrow keys.
- Makes HTTPS requests with verified certificates, and reads the SD card.
- Reads the battery gauge, clock and motion sensor.
- Sleeps when idle or when you press Power, and wakes with Power.

The keyboard, HTTPS and SD card parts are optional build features. With Wi-Fi, Bluetooth, the web server and two screen buffers all running, the default build leaves 53.5–54 KB of memory free. Opening an HTTPS connection is the tightest moment, when free memory drops to about 5.5 KB.

## Choosing the base

I built the same test app three ways and ran each one on the X3.

| Build | Result on the X3 |
|---|---|
| [C on ESP-IDF](foundations/ab-hybrid/) | Screen, Wi-Fi, Bluetooth and web server worked, with 47–50 KB of memory free |
| [Rust without ESP-IDF](foundations/c-rust-esphal/) | Screen and Bluetooth worked, but it couldn't serve a web page |
| [Rust on ESP-IDF](foundations/d-rust-idf/) | Screen, Wi-Fi, Bluetooth and web server worked, with 53.5–54 KB free. Chosen on December 4, 2026 |

The second build could get an IP address, and a trace showed it receiving requests and generating replies that never reached the Mac. I counted radio transmissions on the same device with two builds. With esp-radio, the Wi-Fi library in the second build, **50–70% of transmit callbacks reported no acknowledgment**. With ESP-IDF, **all 1,005 transmissions were acknowledged**. I didn't find the exact cause. The comparison was enough to keep Rust and use ESP-IDF for the radio.

[Device results](docs/ready-to-flash.md) · [Foundation comparison](docs/foundations.md) · [Radio investigation](docs/radio-diag/) · [Benchmarks](foundations/bench/results/REPORT-1.md) · [Patched QEMU](foundations/qemu/)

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

## License

My original work is available under the [MIT License](LICENSE). Third-party code retains its own notices.

- FreeInk display drivers and ports · [C notice](foundations/ab-hybrid/components/freeink-x3/vendor/NOTICE) and [Rust notice](foundations/c-rust-esphal/NOTICE)
- [esp-radio 0.18.0](https://github.com/esp-rs/esp-hal/tree/347003de8a48320bb7724f53045be3afa9204411/esp-radio) with local Wi-Fi diagnostics · [MIT](foundations/c-rust-esphal/vendor/LICENSE-MIT) or [Apache 2.0](foundations/c-rust-esphal/vendor/LICENSE-APACHE)
