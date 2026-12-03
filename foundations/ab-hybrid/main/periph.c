// I2C peripherals (BQ27220, DS3231, QMI8658) on driver/i2c_master, and buttons.
// Register maps follow freeink-sdk BatteryMonitor/Rtc/Imu/InputManager and the datasheets.
#include "periph.h"

#include <math.h>

#include "board.h"
#include "driver/gpio.h"
#include "driver/i2c_master.h"
#include "esp_adc/adc_oneshot.h"
#include "esp_log.h"
#include "esp_rom_sys.h"

static const char *TAG = "periph";
static i2c_master_bus_handle_t s_bus;
static i2c_master_dev_handle_t s_bq, s_rtc, s_imu;

static esp_err_t rd(i2c_master_dev_handle_t d, uint8_t reg, uint8_t *buf, size_t n) {
  return d ? i2c_master_transmit_receive(d, &reg, 1, buf, n, 50) : ESP_ERR_INVALID_STATE;
}
static esp_err_t wr(i2c_master_dev_handle_t d, uint8_t reg, uint8_t v) {
  return i2c_master_transmit(d, (const uint8_t[]){reg, v}, 2, 50);
}
static i2c_master_dev_handle_t add(uint16_t addr) {
  if (i2c_master_probe(s_bus, addr, 50) != ESP_OK) {
    ESP_LOGW(TAG, "no device at 0x%02X", addr);
    return NULL;
  }
  const i2c_device_config_t cfg = {.dev_addr_length = I2C_ADDR_BIT_LEN_7, .device_address = addr, .scl_speed_hz = I2C_HZ};
  i2c_master_dev_handle_t h;
  return i2c_master_bus_add_device(s_bus, &cfg, &h) == ESP_OK ? h : NULL;
}

esp_err_t periph_i2c_init(void) {
  const i2c_master_bus_config_t cfg = {
      .i2c_port = I2C_NUM_0, .sda_io_num = PIN_I2C_SDA, .scl_io_num = PIN_I2C_SCL,
      .clk_source = I2C_CLK_SRC_DEFAULT, .glitch_ignore_cnt = 7, .flags.enable_internal_pullup = true,
  };
  ESP_RETURN_ON_ERROR(i2c_new_master_bus(&cfg, &s_bus), TAG, "bus");
  s_bq = add(ADDR_BQ27220);
  s_rtc = add(ADDR_DS3231);
  s_imu = add(ADDR_QMI8658);
  if (!s_imu) s_imu = add(0x6A);  // QMI8658 SA0 strap alternative
  if (s_imu) {
    uint8_t who = 0;
    rd(s_imu, 0x00, &who, 1);
    if (who != 0x05) ESP_LOGW(TAG, "QMI8658 WHO_AM_I=0x%02X (expected 0x05)", who);
    wr(s_imu, 0x02, 0x40);  // CTRL1: register auto-increment, little endian
    wr(s_imu, 0x03, 0x06);  // CTRL2: accel +-2 g, ODR ~117 Hz
    wr(s_imu, 0x08, 0x01);  // CTRL7: accel only
  }
  return ESP_OK;
}

esp_err_t bq27220_read(int *soc_pct, int *current_ma, int *mv) {
  uint8_t b[2];
  // shortcut: one transaction per register; add the 66 us bus-free gap if back-to-back reads NACK on hardware
  ESP_RETURN_ON_ERROR(rd(s_bq, 0x2C, b, 2), TAG, "soc");
  *soc_pct = b[0] | b[1] << 8;
  esp_rom_delay_us(66);
  ESP_RETURN_ON_ERROR(rd(s_bq, 0x0C, b, 2), TAG, "current");  // AverageCurrent, signed mA
  *current_ma = (int16_t)(b[0] | b[1] << 8);
  esp_rom_delay_us(66);
  ESP_RETURN_ON_ERROR(rd(s_bq, 0x08, b, 2), TAG, "voltage");
  *mv = b[0] | b[1] << 8;
  return ESP_OK;
}

static int bcd(uint8_t v) { return (v >> 4) * 10 + (v & 0x0F); }

esp_err_t ds3231_read(struct tm *t, float *temp_c) {
  uint8_t r[7], tr[2];
  ESP_RETURN_ON_ERROR(rd(s_rtc, 0x00, r, 7), TAG, "time");
  *t = (struct tm){
      .tm_sec = bcd(r[0] & 0x7F), .tm_min = bcd(r[1] & 0x7F),
      .tm_hour = (r[2] & 0x40) ? bcd(r[2] & 0x1F) % 12 + ((r[2] & 0x20) ? 12 : 0) : bcd(r[2] & 0x3F),
      .tm_wday = (r[3] & 7) - 1, .tm_mday = bcd(r[4] & 0x3F), .tm_mon = bcd(r[5] & 0x1F) - 1,
      .tm_year = bcd(r[6]) + 100 + ((r[5] & 0x80) ? 100 : 0),
  };
  ESP_RETURN_ON_ERROR(rd(s_rtc, 0x11, tr, 2), TAG, "temp");
  *temp_c = (int8_t)tr[0] + (tr[1] >> 6) * 0.25f;
  // The X3 unit (2026-12-02) reads 0x80 = -128 C here; DS3231 spec is -40..85, so outside that is "no reading".
  if (*temp_c < -40.0f || *temp_c > 85.0f) *temp_c = NAN;
  return ESP_OK;
}

esp_err_t qmi8658_read_accel(float g[3]) {
  uint8_t r[6];
  ESP_RETURN_ON_ERROR(rd(s_imu, 0x35, r, 6), TAG, "accel");
  for (int i = 0; i < 3; i++) g[i] = (int16_t)(r[2 * i] | r[2 * i + 1] << 8) / 16384.0f;
  return ESP_OK;
}

// ---------------------------------------------------------------- buttons
#ifndef X3_QEMU
static adc_oneshot_unit_handle_t s_adc;
#endif

esp_err_t buttons_init(void) {
#ifndef X3_QEMU
  const adc_oneshot_unit_init_cfg_t u = {.unit_id = ADC_UNIT_1};
  ESP_RETURN_ON_ERROR(adc_oneshot_new_unit(&u, &s_adc), TAG, "adc");
  const adc_oneshot_chan_cfg_t c = {.atten = ADC_ATTEN_DB_12, .bitwidth = ADC_BITWIDTH_12};
  ESP_RETURN_ON_ERROR(adc_oneshot_config_channel(s_adc, ADC_CHANNEL_1, &c), TAG, "ch1");  // GPIO1
  ESP_RETURN_ON_ERROR(adc_oneshot_config_channel(s_adc, ADC_CHANNEL_2, &c), TAG, "ch2");  // GPIO2
#endif
  const gpio_config_t p = {.pin_bit_mask = BIT64(PIN_BTN_POWER), .mode = GPIO_MODE_INPUT, .pull_up_en = 1};
  return gpio_config(&p);
}

uint8_t buttons_read(int raw_out[2]) {
  int a = 4095, b = 4095;  // idle level
#ifndef X3_QEMU
  adc_oneshot_read(s_adc, ADC_CHANNEL_1, &a);
  adc_oneshot_read(s_adc, ADC_CHANNEL_2, &b);
#endif
  if (raw_out) raw_out[0] = a, raw_out[1] = b;
#ifdef X3_QEMU
  return 0;  // QEMU reads GPIO3 as LOW (= pressed)
#else
  return app_buttons_decode(a, b, gpio_get_level(PIN_BTN_POWER) == 0);
#endif
}
