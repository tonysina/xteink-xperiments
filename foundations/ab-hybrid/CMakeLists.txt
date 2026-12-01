cmake_minimum_required(VERSION 3.16)
include($ENV{IDF_PATH}/tools/cmake/project.cmake)
# QEMU has no SAR ADC, GPSPI2 or radio: -DX3_QEMU=1 skips ADC reads, panel SPI and WiFi/BLE.
if(X3_QEMU)
    idf_build_set_property(COMPILE_DEFINITIONS "X3_QEMU=1" APPEND)
endif()
project(x3_bakeoff_ab)
