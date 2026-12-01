#pragma once
// Smallest native stand-in for <Arduino.h>, covering exactly what the vendored freeink X3 drivers use:
// delay(), millis(), digitalRead(), HIGH/LOW and PROGMEM. Not an Arduino shim: nothing else is provided.
#include <stddef.h>
#include <stdint.h>
#include <string.h>

#include "driver/gpio.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"

#define HIGH 1
#define LOW 0
#define PROGMEM  // flash vs RAM is handled by the linker on ESP32-C3

static inline void delay(uint32_t ms) { vTaskDelay(pdMS_TO_TICKS(ms)); }  // FREERTOS_HZ=1000: 1 tick = 1 ms
static inline unsigned long millis(void) { return (unsigned long)(esp_timer_get_time() / 1000); }
static inline int digitalRead(int pin) { return gpio_get_level((gpio_num_t)pin); }
