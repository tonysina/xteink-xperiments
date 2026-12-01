# Bench run 2: rust (c-rust-esphal) after the text-render fix and µs sim timing

Date 2026-12-01. Rust only; nothing flashed, no serial device. Raw data: `rust-*.jsonl` here, log `run-2.log`.
Commands (from `bench/`): `python3 run.py --build rust --env <qemu|sim> --scenario render 20 --repeat 5 --out results/run-2/`,
and `--env sim --scenario uploads 20` / `status 20`. QEMU: same patched binary and `-icount shift=3,sleep=off` as run 1,
image `c-rust-esphal/target/qemu/flash.bin` rebuilt after the change.

## Cause
`App::text_at` drew through embedded-graphics `MonoTextStyle`: every glyph pixel (53 glyphs x 200 = 10,600 for the
contract string) went through the e-g atlas iterator, `into_pixels`, a filter and our `draw_iter`, which did 4 single-bit
writes with a bounds check per on-pixel (1,691 on-pixels). The page fill was ~5% of the time (host).

## Fix
`core/src/app.rs`: text_at reads each 10-bit glyph row from the FONT_10X20 atlas bytes (`core/src/font_10x20.raw`, a copy of
e-g's file, in flash), doubles it to 20 bits and clears them in two framebuffer rows with byte masks. Lines that would clip
still go through e-g. A first try with a 3.8 KB RAM glyph table broke the device link (main stack < 8 KB), so it reads flash.
Output: `render-text.pbm` byte-identical to ab-hybrid's; new test compares all ASCII glyphs at 4 offsets with e-g output.

## render (us), QEMU, median of n=100 (min-max)
| stage | rust run 1 | rust run 2 | idf run 1 | rust/idf now |
|---|---|---|---|---|
| text | 5383 | 1025 (1025-1067) | 1320 | 0.78 |
| splash | 3290 | 696 (696-702) | 1222 | 0.57 (different content, not compared) |
| invert | 2091 | 2091 (2091-2133) | 2100 | 1.00 |

Sim (host, Mac): text 143 -> 21.5 us, splash 85 -> 14 us, invert 66 -> 40.5 us (noise; code unchanged).

## Sim upload / http_latency (ms), now µs resolution
| metric | n | rust median | p95 | min-max | idf run 1 median |
|---|---|---|---|---|---|
| upload | 100 | 0.52 | 0.931 | 0.113-1.378 | 1.392 |
| http_latency | 115 | 0.023 | 0.105 | 0.006-0.248 | 0.018 |

Run 1 rust values were whole ms (all 0). Start points still differ: rust sim starts after header parse, idf sim at the first byte.
`http_latency` n includes the runner's readiness polls. Sim times measure the Mac, not the ESP32-C3.
