# QEMU fix: Rust firmware hangs in `esp_rtos::start`

## Root cause
- esp-rtos 0.4.0 (`task/riscv.rs:393`) yields by raising software interrupt source 50 (FROM_CPU_INTR0).
  esp-hal 1.2.3 `software.rs:91-107` then polls the interrupt-matrix status word 1 (0x600C20FC) bit 18 until it is set.
- Espressif QEMU at `40edccac415693c5130f91c01d84176ae6008566` (`hw/riscv/esp32c3_intmatrix.c`) keeps every source level
  in `irq_levels`, but `esp32c3_intmatrix_read` has no case for INTR_STATUS_REG_0/1 (offsets 0xf8/0xfc = word index
  62/63). Those reads return 0, so the poll never ends. The esp-hal vectored dispatcher reads the same two words.

## Fix: `qemu-fix.patch` (QEMU only; no firmware or esp-hal change)
The patch adds read cases for 0xf8 (`irq_levels` bits 0-31) and 0xfc (bits 32-61), plus two defines in
`include/hw/riscv/esp32c3_intmatrix.h`. It is 8 added lines, and `git apply --cached --check` passes on `40edccac`.

## Build (macOS arm64, Homebrew glib/pixman/libgcrypt; everything stays inside `target/`)
```sh
cd target
git init qemu-src && git -C qemu-src fetch --depth 1 https://github.com/espressif/qemu.git \
  40edccac415693c5130f91c01d84176ae6008566 && git -C qemu-src checkout FETCH_HEAD
git -C qemu-src apply ../../qemu-fix.patch
python3 -m venv qemu-venv && qemu-venv/bin/pip install ninja
# The fork always links slirp (meson wraps a missing dependency as found), so --disable-slirp fails. Build it locally:
git clone --depth 1 --branch v4.9.1 https://gitlab.freedesktop.org/slirp/libslirp.git libslirp-src
(cd libslirp-src && PATH=../qemu-venv/bin:$PATH meson setup build --prefix=$PWD/../slirp-prefix \
  --default-library=static && ninja -C build install)        # meson from qemu-obj/pyvenv, or pip install meson
mkdir qemu-obj && cd qemu-obj
PATH=../qemu-venv/bin:$PATH PKG_CONFIG_PATH=$PWD/../slirp-prefix/lib/pkgconfig ../qemu-src/configure \
  --prefix=$PWD/../qemu-patched --target-list=riscv32-softmmu --without-default-features \
  --enable-gcrypt --enable-tcg --enable-slirp --disable-werror
PATH=../qemu-venv/bin:$PATH ninja qemu-system-riscv32      # -> target/qemu-obj/qemu-system-riscv32
```
CI builds this in the `qemu-bench` job of `.github/workflows/ci.yml` (cached by QEMU commit + patch hash + runner OS) and
runs `ninja install` to `target/qemu-patched`; `qemu-obj/qemu-system-riscv32` is a symlink to the installed binary.
Linux deps (Ubuntu): `libglib2.0-dev libpixman-1-dev libgcrypt20-dev libslirp-dev ninja-build meson`; no local libslirp build.

`--without-default-features` is required on this Mac. Otherwise configure finds stray gnutls and fuse `.pc` files whose
headers are missing.

## Apply to the original projects
- Rust: in `tools/qemu.sh`, replace `.toolchain/qemu/qemu/bin/qemu-system-riscv32` with the patched binary.
  Nothing else changes, and the device build is untouched (no source, feature or lock change).
- ESP-IDF hybrid: put the patched binary first on PATH for `idf.py qemu`, or run it with the same arguments (below).

## Proof
Run, per image: `(sleep 30; echo quit) | target/qemu-obj/qemu-system-riscv32 -nographic -machine esp32c3
-drive file=<flash.bin>,if=mtd,format=raw -monitor stdio -serial file:<log>`

1. **This copy, unchanged.** The firmware is built with the `cargo build` line from `tools/qemu.sh`. Unchanged is
   checked by `cmp` of `src/main.rs`, `Cargo.toml`, `Cargo.lock` and `tools/qemu.sh` against `target/evidence/*.before`.
   Log `target/evidence/patched-serial.log`. Stock QEMU stopped after `[qemu] heaps registered`.
   ```
   [qemu] rtos started
   VER [00, 00, 00] -> unknown
   [refresh] splash full 0 ms Ok(())
   [instr] boot-to-first-frame 489 ms
   ```
2. **Current `../c-rust-esphal`, with bench metrics.** The snapshot was taken at 16:49 into `target/fw-upstream`
   (hashes in `target/evidence/fw-upstream-snapshot.sha256`). Log `target/evidence/upstream-serial.log`:
   ```
   @M {"m":"heap_free","v":151548,"u":"B","stage":"boot","t_ms":75,"env":"qemu","build":"rust"}
   @M {"m":"heap_min","v":151548,"u":"B","stage":"boot","t_ms":75,"env":"qemu","build":"rust"}
   [qemu] rtos started
   VER [00, 00, 00] -> unknown
   ```
   It then stops: the PC is in `esp_rtos::task::idle_hook`. The new `sensors::imu(&mut i2c).await` (main.rs:151)
   waits forever, because the esp32c3 machine has no I2C0 model, so an async transfer never completes. This is a
   separate gap, not the interrupt matrix.
3. **Experiment: the same snapshot with only main.rs:151 replaced** by a print. This was a staged copy in
   `target/fw-noimu` and is not a proposed change. Log `target/evidence/noimu-serial.log`:
   ```
   @M {"m":"boot_first_frame","v":492,"u":"ms","stage":"","t_ms":492,"env":"qemu","build":"rust"}
   [refresh] splash full 0 ms Ok(())
   @M {"m":"heap_free","v":151548,"u":"B","stage":"after_display","t_ms":493,"env":"qemu","build":"rust"}
   @M {"m":"heap_min","v":151548,"u":"B","stage":"after_display","t_ms":493,"env":"qemu","build":"rust"}
   ```
4. **ESP-IDF hybrid, the same image on stock and on patched QEMU.** The image is a snapshot of
   `ab-hybrid/build-qemu/qemu_flash.bin` and `qemu_efuse.bin` (`target/evidence/hybrid-images.sha256`). The run uses
   the `idf.py qemu` arguments (efuse drive, `wdt_disable`, `-nic user,model=open_eth`) for 40 s. The logs
   `target/evidence/hybrid-{stock,patched}.log` have 88 lines each. After timestamps are normalised, they differ
   only in timing jitter (t_ms ±3, refresh 0-2 ms). Both reach the splash, `heap_free` 193368 at after_display, the
   open_eth IP, and idle deep sleep. **Both builds can share the patched QEMU.**

## Limits (still not runnable in QEMU)
- **Rust async I2C (blocking).** Any `.await` on I2C0 hangs. The IDF hybrid survives because its probes have a 50 ms
  timeout. Fix options: (a) give the Rust I2C an esp-hal timeout, or skip the IMU under `qemu`, which is a firmware
  change for the c-rust-esphal owner; (b) add an I2C0 model to QEMU, which is larger. A timeout also protects a real
  X3 from a stuck bus.
- Not checked: Wi-Fi and BLE (no radio model), panel SPI and BUSY, ADC buttons, and timer-driven work after
  `after_display` in the Rust build. Only the boot and splash path is proven.
- `tools/qemu-hal.patch` and `tools/qemu-heap.patch` (the previous worker's esp-hal drafts) are superseded and unused.
