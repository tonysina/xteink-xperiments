#!/bin/sh
# Boots the firmware in Espressif QEMU (esp32c3 machine) for N seconds; serial log in target/qemu/serial.log.
set -eu
cd "$(dirname "$0")/.."
secs=${1:-60}
cargo build --release --locked --no-default-features --features qemu --target-dir target/qemu-build
mkdir -p target/qemu
.toolchain/espflash/espflash save-image --chip esp32c3 --merge --flash-size 4mb \
  target/qemu-build/riscv32imc-unknown-none-elf/release/x3-rust target/qemu/flash.bin
"${QEMU:-.toolchain/qemu/qemu/bin/qemu-system-riscv32}" -nographic -machine esp32c3 \
  -drive file=target/qemu/flash.bin,if=mtd,format=raw -serial mon:stdio < "${QEMU_STDIN:-/dev/null}" > target/qemu/serial.log 2>&1 &
pid=$!
sleep "$secs"
kill $pid 2>/dev/null || true
sed -n '/Loaded app/,$p' target/qemu/serial.log
