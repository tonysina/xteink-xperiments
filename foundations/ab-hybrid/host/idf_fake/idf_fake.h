#pragma once
// Recording fake of the ESP-IDF GPIO/SPI/timer/FreeRTOS calls native/EpdBus.cpp and native/compat use
// (host test only, see test_epdbus.cpp). Every header EpdBus includes is a one-line forward to this file.
#include <assert.h>  // IDF headers pull it in too; native EpdBus.cpp relies on that
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>

typedef int esp_err_t;
#define ESP_OK 0
#define ESP_ERROR_CHECK(x) \
  do {                     \
    if ((x) != ESP_OK) abort(); \
  } while (0)
#define ESP_LOGI(tag, ...) ((void)(tag))
#define BIT64(n) (1ULL << (n))

typedef int gpio_num_t;
typedef enum { GPIO_MODE_INPUT = 1, GPIO_MODE_OUTPUT = 2 } gpio_mode_t;
typedef struct {
  uint64_t pin_bit_mask;
  gpio_mode_t mode;
} gpio_config_t;
esp_err_t gpio_config(const gpio_config_t* c);
esp_err_t gpio_set_level(gpio_num_t pin, uint32_t level);
int gpio_get_level(gpio_num_t pin);
esp_err_t gpio_hold_dis(gpio_num_t pin);

typedef uint32_t TickType_t;
#define portMAX_DELAY 0xffffffffu
#define pdMS_TO_TICKS(ms) ((TickType_t)(ms))  // FREERTOS_HZ=1000 as on the device
void vTaskDelay(TickType_t ticks);
int64_t esp_timer_get_time(void);

typedef enum { SPI2_HOST = 1 } spi_host_device_t;
#define SPI_DMA_CH_AUTO 3
typedef struct {
  int mosi_io_num, miso_io_num, sclk_io_num, quadwp_io_num, quadhd_io_num, max_transfer_sz;
} spi_bus_config_t;
typedef struct {
  int clock_speed_hz;
  uint8_t mode;
  int spics_io_num, queue_size;
} spi_device_interface_config_t;
typedef struct fake_spi_dev* spi_device_handle_t;
typedef struct {
  size_t length;  // bits
  const void* tx_buffer;
} spi_transaction_t;
esp_err_t spi_bus_initialize(spi_host_device_t host, const spi_bus_config_t* c, int dma);
esp_err_t spi_bus_add_device(spi_host_device_t host, const spi_device_interface_config_t* c, spi_device_handle_t* h);
esp_err_t spi_device_acquire_bus(spi_device_handle_t h, TickType_t wait);
void spi_device_release_bus(spi_device_handle_t h);
esp_err_t spi_device_polling_transmit(spi_device_handle_t h, spi_transaction_t* t);

#define MALLOC_CAP_DMA 8
// Device: EpdBus::begin runs once per boot and never frees its bounce buffer. The test makes several buses,
// so the fake hands out one static buffer instead of leaking a malloc per bus (LeakSanitizer on Linux).
static inline void* heap_caps_malloc(size_t n, uint32_t caps) {
  static unsigned char buf[8192];
  return (void)caps, n <= sizeof buf ? buf : nullptr;
}
