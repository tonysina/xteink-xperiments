#!/bin/sh
# Run the QEMU build for a bench runner: console (UART0) on this script's stdin/stdout, HTTP server on
# 127.0.0.1:$1 (default 18090) through QEMU user networking + open_eth. Builds build-qemu/ first if needed.
#   ./qemu-bench.sh [port]        stdin: "bench render N|wifi-drop|idle|snapshot"; stdout: log + @M/@B lines
set -eu
cd "$(dirname "$0")"
PORT=${1:-18090}
export IDF_TOOLS_PATH="$PWD/../a-espidf-native/.toolchain/tools"
. ../a-espidf-native/.toolchain/esp-idf/export.sh > /dev/null 2>&1 < /dev/null
exec idf.py -B build-qemu -D SDKCONFIG=build-qemu/sdkconfig -D "SDKCONFIG_DEFAULTS=sdkconfig.defaults;sdkconfig.qemu" \
  -D X3_QEMU=1 qemu --qemu-extra-args "-nic user,model=open_eth,hostfwd=tcp:127.0.0.1:$PORT-:80"
