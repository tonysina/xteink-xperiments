# Why Wi-Fi failed without ESP-IDF

The first Rust build used `esp-hal` and `esp-radio` instead of Espressif's ESP-IDF. On the X3 it joined the network and got an IP address, but no web page ever loaded.

## What the network showed

- Web requests from the Mac reached the X3, and the X3 generated correct replies. A packet capture on the Mac never showed one arrive.
- Broadcast packets from the X3 did arrive, and so did a direct ARP reply.
- An ESP-IDF build on the same X3, network and access points worked.

So the fault was in sending, below the web server and the network stack.

## Counting transmissions

I added counters to a copy of `esp-radio` and the same count to the ESP-IDF build. Each one records whether the access point acknowledged a transmission.

| Build | Transmissions with no acknowledgment |
|---|---|
| `esp-radio` 1.0.0-beta.1 and 0.18.0 | 50–70% |
| ESP-IDF 5.5.6 | 0 of 1,005 |

The radio driver accepted every packet without an error. They were lost over the air.

## What it wasn't

| Suspect | Test |
|---|---|
| Bluetooth sharing the radio | Failed with Bluetooth coexistence compiled out |
| Wi-Fi power saving | Failed with it off and at minimum |
| Transmit power | Failed at 5 dBm and 15 dBm |
| Access point choice | Failed after scanning every channel |
| Newer Wi-Fi modes | Failed when limited to 802.11b/g |
| `esp-radio` version | Failed on both versions |

## Comparing how each one starts the radio

The Wi-Fi clock settings, main PLL settings and radio setup data were the same in both. Three steps were different:

| Step | ESP-IDF | Rust without ESP-IDF |
|---|---|---|
| Power detector, temperature sensor and analog bus locking | Set up for the radio | Left as empty or partial defaults |
| Radio tracking for temperature drift | At startup, then every second | Never runs |
| Chip supply voltages | Set from factory calibration | Left unset |

I wrote a fix for each in [`radio_fix.rs`](../foundations/c-rust-esphal/src/radio_fix.rs). With all three on, 10 of 19 transmissions still had no acknowledgment. The app also read its buttons through the same analog hardware, so I tried a build that never did: 17 of 24.

The cause is still unknown.

## The way around it

[`foundations/d-rust-idf/`](../foundations/d-rust-idf/) keeps the app in Rust and uses ESP-IDF for the radio. On the same X3 it passed all 22 web server checks, with Wi-Fi and Bluetooth running and 53.5–54 KB of memory free.

## Other bugs fixed

- **Crash on the first web request.** The stack overflowed. Cutting the main heap from 84 KB to 72 KB left enough room for it.
- **Slow reconnects.** `esp-idf-svc` scans every channel by default. Switching to a fast scan cut reconnecting from 6.9 to 2.76 seconds.
- **Undersized packets.** The `esp-radio` packet size setting includes the 14-byte Ethernet header, which the app hadn't allowed for.
