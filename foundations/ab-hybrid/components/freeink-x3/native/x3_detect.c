// X3 panel controller detection: bit-banged stock V6.3.15 VER (0x70) probe, kept from option A
// (a port of freeink-sdk XteinkDetect.cpp probeX3DisplayController, MIT, Copyright (c) 2026 FreeInk).
#include <stdbool.h>
#include <stdint.h>

#include "board.h"
#include "driver/gpio.h"
#include "esp_log.h"
#include "esp_rom_sys.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"

static int64_t now_ms(void) { return esp_timer_get_time() / 1000; }
static void delay_ms(uint32_t ms) { vTaskDelay(pdMS_TO_TICKS(ms) ? pdMS_TO_TICKS(ms) : 1); }

static void bb_write(uint8_t b) {
  for (int i = 0; i < 8; i++, b <<= 1) {
    gpio_set_level(PIN_EPD_MOSI, b & 0x80);
    esp_rom_delay_us(1);
    gpio_set_level(PIN_EPD_SCLK, 1);
    esp_rom_delay_us(1);
    gpio_set_level(PIN_EPD_SCLK, 0);
  }
}

int x3_detect_is_uc8279(void) {
  const int outs[] = {PIN_EPD_CS, PIN_EPD_SCLK, PIN_EPD_DC, PIN_EPD_MOSI, PIN_EPD_RST};
  for (int i = 0; i < 5; i++) {
    gpio_hold_dis(outs[i]);  // RST may be latched by a deep-sleep hold
    gpio_reset_pin(outs[i]);
    gpio_set_direction(outs[i], GPIO_MODE_INPUT_OUTPUT);
  }
  gpio_reset_pin(PIN_EPD_BUSY);
  gpio_set_direction(PIN_EPD_BUSY, GPIO_MODE_INPUT);
  gpio_set_level(PIN_EPD_CS, 1);
  gpio_set_level(PIN_EPD_SCLK, 0);
  gpio_set_level(PIN_EPD_DC, 1);

  gpio_set_level(PIN_EPD_RST, 1);
  delay_ms(10);
  gpio_set_level(PIN_EPD_RST, 0);
  delay_ms(50);
  gpio_set_level(PIN_EPD_RST, 1);
  delay_ms(50);
  bool busy_timeout = true;
  for (int64_t t0 = now_ms(); now_ms() - t0 < 300; delay_ms(1))
    if (gpio_get_level(PIN_EPD_BUSY)) { busy_timeout = false; break; }

  // Stock still reads VER after a BUSY timeout.
  uint8_t ver[3];
  gpio_set_level(PIN_EPD_CS, 0);
  gpio_set_level(PIN_EPD_DC, 0);
  bb_write(0x70);
  gpio_set_level(PIN_EPD_DC, 1);
  esp_rom_delay_us(1);
  gpio_set_direction(PIN_EPD_MOSI, GPIO_MODE_INPUT);  // stock: no pull-up
  esp_rom_delay_us(2);
  for (int i = 0; i < 3; i++) {
    uint8_t b = 0;
    for (int bit = 0; bit < 8; bit++) {
      gpio_set_level(PIN_EPD_SCLK, 0);
      esp_rom_delay_us(1);
      gpio_set_level(PIN_EPD_SCLK, 1);
      esp_rom_delay_us(1);
      b = (uint8_t)((b << 1) | gpio_get_level(PIN_EPD_MOSI));  // sample after SCLK rises
    }
    gpio_set_level(PIN_EPD_SCLK, 0);
    esp_rom_delay_us(1);
    ver[i] = b;
  }
  gpio_set_level(PIN_EPD_CS, 1);
  for (int i = 0; i < 5; i++) gpio_set_direction(outs[i], GPIO_MODE_INPUT);  // release
  gpio_pullup_en(PIN_EPD_CS);

  // 0x66 = UC8279d; 0xFF = UC8253; anything else is inconclusive and defaults to UC8253.
  const bool is79 = ver[2] == 0x66;
  ESP_LOGI("x3_detect", "VER=%02X %02X %02X busy_timeout=%d -> %s%s", ver[0], ver[1], ver[2], busy_timeout,
           is79 ? "UC8279" : "UC8253", (ver[2] != 0x66 && ver[2] != 0xFF) ? " (inconclusive)" : "");
  return is79;
}
