#pragma once
// Xteink X3 pins (freeink-sdk BoardConfig XTEINK_X3, InputManager).
#define PIN_EPD_SCLK 8
#define PIN_EPD_MOSI 10
#define PIN_EPD_CS   21
#define PIN_EPD_DC   4
#define PIN_EPD_RST  5
#define PIN_EPD_BUSY 6
#define PIN_SD_MISO  7   // SD shares the EPD SPI bus; CS 12, power enable 13 (not used yet)

#define PIN_I2C_SDA 20
#define PIN_I2C_SCL 0
#define I2C_HZ      400000
#define ADDR_BQ27220 0x55
#define ADDR_DS3231  0x68
#define ADDR_QMI8658 0x6B

#define PIN_BTN_ADC1 1   // ADC1_CH1: Back / Confirm / Left / Right
#define PIN_BTN_ADC2 2   // ADC1_CH2: Up / Down
#define PIN_BTN_POWER 3  // active LOW
