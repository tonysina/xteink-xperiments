#!/bin/sh
# tools/qemu.sh on the patched QEMU from ../qemu-rust (QEMU-FIX.md). Its stdin goes to UART0, e.g.:
#   (sleep 5; echo 'bench render 20') | sh tools/qemu-patched.sh 30
d=$(cd "$(dirname "$0")/.." && pwd)
QEMU=$d/../qemu-rust/target/qemu-obj/qemu-system-riscv32 QEMU_STDIN=/dev/stdin exec sh "$d/tools/qemu.sh" "$@"
