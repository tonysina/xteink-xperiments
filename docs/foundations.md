# Foundations: current comparison

Measured in patched QEMU with `-icount shift=3,sleep=off` (instruction-count time, repeatable run to run).
Sources: `foundations/bench/results/REPORT-1.md`, `foundations/bench/results/run-2/NOTES.md`.

| Measure (QEMU) | ESP-IDF hybrid | Rust |
|---|---|---|
| Boot to first frame | 662 ms | 534 ms |
| Free heap at scenario end | 154 KB | 151 KB |
| Largest free block | 115 KB | 86 KB |
| Render test text (identical frame) | 1320 us | 1025 us |
| Render invert | 2100 us | 2091 us |
| Firmware image (device build) | ~1.11 MB | ~0.81 MB |

Not comparable yet: anything with radios (memory with WiFi + BLE + HTTP, connect times, BLE writes), power and panel
timing. These need the test X3 (milestone M3). Known accepted deviations are in the bench contract, section 5.

History of how the two foundations were chosen: `foundations/COMPARISON.md`, each build's `REPORT.md` and `BAKEOFF.md`.
