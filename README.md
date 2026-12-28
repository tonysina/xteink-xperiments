# Xteink Experiments

Firmware for using the Xteink X3 as something other than an e-reader. The X3 is pocket-sized, with an e-ink screen, buttons, Wi-Fi, Bluetooth and a motion sensor, and the screen keeps its picture with the power off. For reading on it, there's [InterLeaf](https://github.com/tonysina/interleaf).

## Working now

- Shows images sent over Wi-Fi. If an upload breaks off, the old image stays.
- Shows text sent over Bluetooth.
- Pairs with a Mac as a Bluetooth keyboard and sends arrow keys.
- Makes HTTPS requests with verified certificates, and reads the SD card.
- Reads the battery gauge, clock and motion sensor.
- Sleeps when idle or when you press Power, and wakes with Power.

It's written in Rust on Espressif's ESP-IDF, in [`foundations/d-rust-idf/`](foundations/d-rust-idf/). The keyboard, HTTPS and SD card parts are optional build features.

## Planned

**At a desk**

- Approve or deny a coding agent's request with a real button
- Change slides, with speaker notes and a timer on the screen
- Shortcuts for whichever Mac app is in front

**In a pocket**

- Tickets, recipes and maps that stay on the screen without power
- Two-factor codes with no phone or network
- Wikipedia, offline

**Between people**

- Two X3s that hold one message each. Send yours, and it locks until the other person replies
- A private email address whose messages arrive looking like old faxes
- Chess or battleships over a direct radio link

**For the fun of it**

- A desk seismograph
- A nightly poem made from the Wi-Fi names you passed that day
- *Moby-Dick*, copied out one character a minute for about two years

[Full list](docs/ideas.md)

## Why Rust on ESP-IDF

The same test app, built three ways and run on the X3:

| Build | Result |
|---|---|
| [C on ESP-IDF](foundations/ab-hybrid/) | Screen, Wi-Fi, Bluetooth and web server worked, with 47–50 KB of memory free |
| [Rust without ESP-IDF](foundations/c-rust-esphal/) | Screen and Bluetooth worked, but it couldn't serve a web page |
| [**Rust on ESP-IDF**](foundations/d-rust-idf/) | Screen, Wi-Fi, Bluetooth and web server worked, with 53.5–54 KB free |

The second build received web requests and generated replies that never reached the Mac. With esp-radio, its Wi-Fi library, 50–70% of transmit callbacks reported no acknowledgment. With ESP-IDF on the same device, all 1,005 transmissions were acknowledged. The exact cause is unknown.

[Device results](docs/device-results.md) · [Foundation comparison](docs/foundations.md) · [Radio investigation](docs/radio-investigation.md) · [Benchmarks](foundations/bench/results/REPORT-1.md) · [Patched QEMU](foundations/qemu/)

## Build

Set `X3_WIFI_SSID` and `X3_WIFI_PASS` as environment variables before building.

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

Run QEMU with `-icount shift=3,sleep=off`. Without it, timings measure the host, not the chip.

## License

My original work is available under the [MIT License](LICENSE). Third-party code retains its own notices.

- FreeInk display drivers and ports · [C notice](foundations/ab-hybrid/components/freeink-x3/vendor/NOTICE) and [Rust notice](foundations/c-rust-esphal/NOTICE)
- [esp-radio 0.18.0](https://github.com/esp-rs/esp-hal/tree/347003de8a48320bb7724f53045be3afa9204411/esp-radio) with local Wi-Fi diagnostics · [MIT](foundations/c-rust-esphal/vendor/LICENSE-MIT) or [Apache 2.0](foundations/c-rust-esphal/vendor/LICENSE-APACHE)
