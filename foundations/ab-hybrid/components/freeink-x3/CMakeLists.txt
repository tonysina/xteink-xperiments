# Vendored freeink X3 drivers (unchanged, see vendor/VENDORED.md) on a native ESP-IDF EpdBus.
idf_component_register(
    SRCS "native/EpdBus.cpp" "native/x3_display.cpp" "native/x3_detect.c"
         "vendor/FreeInkDisplay/src/driver/Uc8253X3Driver.cpp"
         "vendor/FreeInkDisplay/src/driver/Uc8279Driver.cpp"
    INCLUDE_DIRS "include"
    # native/compat holds Arduino.h and BoardConfig.h, and makes the vendored "../bus/EpdBus.h" resolve to native/bus.
    PRIV_INCLUDE_DIRS "native" "native/compat"
    PRIV_REQUIRES esp_driver_spi esp_driver_gpio esp_timer)
