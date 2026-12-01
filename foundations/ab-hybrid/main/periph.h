#pragma once
#include <stdint.h>
#include <time.h>

#include "app.h"
#include "esp_check.h"


esp_err_t periph_i2c_init(void);  // probes all three; absent devices just log
esp_err_t bq27220_read(int *soc_pct, int *current_ma, int *mv);
esp_err_t ds3231_read(struct tm *t, float *temp_c);
esp_err_t qmi8658_read_accel(float g[3]);

esp_err_t buttons_init(void);
uint8_t buttons_read(int raw_out[2]);  // bit mask of BTN_*; raw ADC values optional
