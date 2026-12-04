# Source this: project-local Rust toolchain (nightly + rust-src; riscv32imc-esp-espidf is tier 3, needs build-std).
D="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" && pwd)"
export RUSTUP_HOME="$D/.toolchain/rustup" CARGO_HOME="$D/.toolchain/cargo"
export PATH="$CARGO_HOME/bin:$D/.toolchain/bin:$PATH"
# ESP-IDF, its gcc/cmake/ninja and python env stay inside this project.
export ESP_IDF_TOOLS_INSTALL_DIR="custom:$D/.toolchain/idf"
# Offline rebuilds: `X3_OFFLINE=1 . ./env.sh` uses the IDF and tools already in .toolchain/idf (no pip, no git fetch).
# shortcut: tool versions are pinned by hand below; update them if ESP_IDF_VERSION changes.
if [ -n "$X3_OFFLINE" ]; then
  T="$D/.toolchain/idf/tools"
  export IDF_TOOLS_PATH="$D/.toolchain/idf" IDF_PATH="$D/.toolchain/idf/esp-idf/v5.5.6" ESP_IDF_TOOLS_INSTALL_DIR=fromenv
  export IDF_PYTHON_ENV_PATH="$D/.toolchain/idf/python_env/idf5.5_py3.15_env" ESP_ROM_ELF_DIR="$T/esp-rom-elfs/20260528/"
  export PATH="$T/esp-clang/esp-19.1.2_20250312/esp-clang/bin:$T/riscv32-esp-elf/esp-14.2.0_20260121/riscv32-esp-elf/bin:$T/cmake/3.30.2/CMake.app/Contents/bin:$T/ninja/1.12.1:$IDF_PYTHON_ENV_PATH/bin:$IDF_PATH/tools:$PATH"
  export CARGO_NET_OFFLINE=true
fi
