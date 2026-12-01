idf_component_register(SRCS "main.c" "app.c" "metrics.c" "periph.c" "net.c" "ble.c"
                       INCLUDE_DIRS "." "${CMAKE_CURRENT_BINARY_DIR}"
                       REQUIRES freeink-x3 esp_driver_gpio esp_driver_i2c esp_adc esp_wifi esp_event
                                esp_http_server nvs_flash bt esp_timer esp_eth
                                esp_driver_uart esp_driver_usb_serial_jtag)
# WiFi credentials: from the environment at configure time, never from source. Default fixture SSID X3-Lab.
# shortcut: quotes or backslashes in the values break the generated C string; change the env and run `idf.py reconfigure`.
set(X3_WIFI_SSID "$ENV{X3_WIFI_SSID}")
if(NOT X3_WIFI_SSID)
    set(X3_WIFI_SSID "X3-Lab")
endif()
set(X3_WIFI_PASS "$ENV{X3_WIFI_PASS}")
configure_file(wifi_config.h.in "${CMAKE_CURRENT_BINARY_DIR}/wifi_config.h" @ONLY)
