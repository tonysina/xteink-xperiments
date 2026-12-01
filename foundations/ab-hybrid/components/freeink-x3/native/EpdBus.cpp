// Native EpdBus on ESP-IDF spi_master + gpio + esp_timer (no Arduino). Behavior follows
// freeink-sdk bus/EpdBus.cpp @57cd928 (MIT, Copyright (c) 2026 FreeInk) for the X3 paths.
#include "bus/EpdBus.h"

#include <string.h>

#include "driver/gpio.h"
#include "esp_check.h"
#include "esp_heap_caps.h"
#include "esp_log.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"

namespace freeink {
namespace {
const char* TAG = "EpdBus";
constexpr size_t kBounce = 4096;  // >= 41 rows of 99 bytes
int64_t nowMs() { return esp_timer_get_time() / 1000; }
void delayMs(uint32_t ms) { vTaskDelay(pdMS_TO_TICKS(ms)); }
void level(int8_t pin, int v) { gpio_set_level(static_cast<gpio_num_t>(pin), v); }
}  // namespace

EpdBus::Transaction::Transaction(EpdBus& bus) : _bus(&bus) {
  spi_device_acquire_bus(bus._dev, portMAX_DELAY);  // the SD card shares SPI2: hold the bus for the whole frame
  level(bus._pins.cs, 0);
}

void EpdBus::Transaction::end() {
  if (!_bus) return;
  level(_bus->_pins.cs, 1);
  spi_device_release_bus(_bus->_dev);
  _bus = nullptr;
}

void EpdBus::Transaction::writeBytes(const uint8_t* d, uint16_t len) {
  level(_bus->_pins.dc, 1);
  _bus->tx(d, len);
}

void EpdBus::tx(const uint8_t* d, size_t n) {
  if (!n) return;
  spi_transaction_t t = {};
  t.length = n * 8;
  t.tx_buffer = d;  // non-DMA-capable sources (LUTs in flash) are copied by the driver
  ESP_ERROR_CHECK(spi_device_polling_transmit(_dev, &t));
}

void EpdBus::begin(const EpdPins& pins, uint32_t spiHz, BusyPolarity busy, int8_t spiMiso, int8_t coCs) {
  // shortcut: only X3TwoPhase BUSY and no co-resident CS / power-enable pin, which is all the X3 drivers use.
  assert(busy == BusyPolarity::X3TwoPhase && coCs < 0 && pins.powerEnable < 0);
  _pins = pins;
  _spiHz = spiHz;
  _busy = busy;
  const uint64_t outs = BIT64(pins.cs) | BIT64(pins.dc) | BIT64(pins.rst);
  gpio_hold_dis(static_cast<gpio_num_t>(pins.rst));
  gpio_config_t g = {};
  g.pin_bit_mask = outs;
  g.mode = GPIO_MODE_OUTPUT;
  ESP_ERROR_CHECK(gpio_config(&g));
  g.pin_bit_mask = BIT64(pins.busy);
  g.mode = GPIO_MODE_INPUT;
  ESP_ERROR_CHECK(gpio_config(&g));
  level(pins.cs, 1);
  level(pins.dc, 1);

  spi_bus_config_t b = {};
  b.mosi_io_num = pins.mosi;
  b.miso_io_num = spiMiso;
  b.sclk_io_num = pins.sclk;
  b.quadwp_io_num = -1;
  b.quadhd_io_num = -1;
  b.max_transfer_sz = kBounce;
  ESP_ERROR_CHECK(spi_bus_initialize(SPI2_HOST, &b, SPI_DMA_CH_AUTO));
  spi_device_interface_config_t dev = {};
  dev.clock_speed_hz = static_cast<int>(spiHz);
  dev.mode = 0;
  dev.spics_io_num = -1;  // CS is driven by hand: plane bursts span many SPI transactions
  dev.queue_size = 1;
  ESP_ERROR_CHECK(spi_bus_add_device(SPI2_HOST, &dev, &_dev));
  _bounce = static_cast<uint8_t*>(heap_caps_malloc(kBounce, MALLOC_CAP_DMA));
  assert(_bounce);
}

void EpdBus::reset(uint16_t extraSettleMs) {
  level(_pins.rst, 1);
  delayMs(10);
  level(_pins.rst, 0);
  delayMs(10);
  level(_pins.rst, 1);
  delayMs(10 + extraSettleMs);
}

void EpdBus::cmd(uint8_t c) {
  level(_pins.dc, 0);
  Transaction t(*this);
  tx(&c, 1);
}

void EpdBus::data(const uint8_t* d, uint16_t len) {
  level(_pins.dc, 1);
  Transaction t(*this);
  tx(d, len);
}

void EpdBus::cmdData(uint8_t c, const uint8_t* d, uint16_t len) {
  Transaction t(*this);
  level(_pins.dc, 0);
  tx(&c, 1);
  if (len && d) {
    level(_pins.dc, 1);
    tx(d, len);
  }
}

bool EpdBus::isBusy() const { return gpio_get_level(static_cast<gpio_num_t>(_pins.busy)) == 0; }

void EpdBus::waitBusy(BusyPolarity p, const char* tag) {
  (void)p;  // X3TwoPhase only (asserted in begin)
  const int64_t start = nowMs();
  // Wait (<=1 s) for the LOW edge; no edge means the command never asserted BUSY.
  while (gpio_get_level(static_cast<gpio_num_t>(_pins.busy)) == 1) {
    delayMs(1);
    if (nowMs() - start > 1000) return;
  }
  while (gpio_get_level(static_cast<gpio_num_t>(_pins.busy)) == 0) {
    delayMs(1);
    if (nowMs() - start > 30000) break;
  }
  if (tag) ESP_LOGI(TAG, "Wait complete:%s (%lld ms)", tag, nowMs() - start);
}

// mode: 0 = plane rows bottom-first, 1 = same but complemented, 2 = fill with fillByte (plane = &fillByte)
void EpdBus::sendPlane(uint8_t ramCmd, const uint8_t* plane, uint16_t height, uint16_t widthBytes, int mode) {
  cmd(ramCmd);  // own CS pulse, then the whole plane as ONE CS-low burst (UC8253 DTM rule)
  const size_t rowsPerChunk = kBounce / widthBytes;
  Transaction t(*this);
  level(_pins.dc, 1);
  size_t used = 0;
  for (int y = static_cast<int>(height) - 1; y >= 0; y--) {
    uint8_t* dst = _bounce + used;
    if (mode == 2) {
      memset(dst, *plane, widthBytes);
    } else {
      const uint8_t* row = plane + static_cast<uint32_t>(y) * widthBytes;
      if (mode == 0) memcpy(dst, row, widthBytes);
      else for (uint16_t i = 0; i < widthBytes; i++) dst[i] = static_cast<uint8_t>(~row[i]);
    }
    used += widthBytes;
    if (used / widthBytes == rowsPerChunk || y == 0) {
      tx(_bounce, used);
      used = 0;
    }
  }
}

void EpdBus::sendPlaneFlipped(uint8_t ramCmd, const uint8_t* plane, uint16_t height, uint16_t widthBytes) {
  sendPlane(ramCmd, plane, height, widthBytes, 0);
}
void EpdBus::sendPlaneFlippedInverted(uint8_t ramCmd, const uint8_t* plane, uint16_t height, uint16_t widthBytes) {
  sendPlane(ramCmd, plane, height, widthBytes, 1);
}
void EpdBus::fillPlane(uint8_t ramCmd, uint8_t fillByte, uint16_t height, uint16_t widthBytes) {
  sendPlane(ramCmd, &fillByte, height, widthBytes, 2);
}

}  // namespace freeink
