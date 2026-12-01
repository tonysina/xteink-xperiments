#!/bin/sh
# Builds the unmodified FreeInk X3 drivers (read-only checkout) on the host against a recording
# EpdBus shim and writes the expected byte streams to fidelity/expected/*.txt.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
src=${FREEINK:-$HOME/projects/interleaf/freeink-sdk}/libs/display/FreeInkDisplay
out=$here/../target/fidelity
rm -rf "$out" && mkdir -p "$out/src/bus" "$out/include" "$here/expected"
git -C "$src" rev-parse HEAD > "$here/expected/freeink-commit.txt"
cp -R "$src/src/driver" "$src/src/lut" "$out/src/"
cp "$src/include/GrayscaleCapabilities.h" "$out/include/"
cp "$here/shim/EpdBus.h" "$out/src/bus/EpdBus.h"
c++ -std=c++17 -w -I"$here/shim" -I"$out/src" -o "$out/fidelity" "$here/main.cpp" \
  "$out/src/driver/Uc8253X3Driver.cpp" "$out/src/driver/Uc8279Driver.cpp"
for p in uc8253 uc8279; do "$out/fidelity" $p > "$here/expected/$p.txt"; wc -l "$here/expected/$p.txt"; done
