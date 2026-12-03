// Bake-off app, device side: boot splash, buttons, idle deep sleep, instrumentation.
// WiFi/HTTP in net.c, BLE in ble.c, app logic in app.c (shared with the host simulator).
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "board.h"
#include "driver/gpio.h"
#include "esp_heap_caps.h"
#include "esp_log.h"
#include "esp_sleep.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/semphr.h"
#include "freertos/task.h"
#include "glue.h"
#include "metrics.h"
#include "periph.h"
#ifdef X3_QEMU  // QEMU emulates UART0; the device console is USB-Serial-JTAG
#include "driver/uart.h"
#include "driver/uart_vfs.h"
#define IDLE_MS 15000u  // shortcut: short so a QEMU `bench idle` finishes in seconds; device uses the app's 5 min
#else
#include "driver/usb_serial_jtag.h"
#include "driver/usb_serial_jtag_vfs.h"
#define IDLE_MS APP_IDLE_SLEEP_MS
#endif

static const char *TAG = "main";
static app_t s_app;
static SemaphoreHandle_t s_lock;
static volatile uint32_t s_last_activity_ms;
static app_metrics_t s_marks;  // boot_to_first_frame_ms and heap_* fields
static char s_text[APP_TEXT_MAX];
static size_t s_text_len;
static volatile bool s_text_pending;
static uint64_t s_text_t0;  // BLE write received (us), for ble_write
static char s_cmd[96];      // console line waiting for the main task
static volatile bool s_cmd_pending, s_idle_bench;
static SemaphoreHandle_t s_mlock;  // metrics table + @M lines

uint32_t plat_ms(void) { return (uint32_t)(esp_timer_get_time() / 1000); }
uint64_t plat_us(void) { return (uint64_t)esp_timer_get_time(); }
void plat_metrics_lock(void) { xSemaphoreTake(s_mlock, portMAX_DELAY); }
void plat_metrics_unlock(void) { xSemaphoreGive(s_mlock); }
void plat_idle_now(void) { s_idle_bench = true, app_touch(); }

void plat_snapshot(const char *stage) {
  const uint32_t free_b = heap_caps_get_free_size(MALLOC_CAP_8BIT), min_b = heap_caps_get_minimum_free_size(MALLOC_CAP_8BIT),
                 big = heap_caps_get_largest_free_block(MALLOC_CAP_8BIT);
  metric("heap_free", free_b, "B", stage);
  metric("heap_min", min_b, "B", stage);
  metric("heap_largest", big, "B", stage);
  if (strcmp(stage, "scenario_end")) return;  // stack_hwm: at scenario ends only
  UBaseType_t n = uxTaskGetNumberOfTasks() + 2;
  TaskStatus_t *ts = malloc(n * sizeof *ts);
  if (!ts) return;
  n = uxTaskGetSystemState(ts, n, NULL);
  for (UBaseType_t i = 0; i < n; i++) metric("stack_hwm", ts[i].usStackHighWaterMark, "B", ts[i].pcTaskName);  // bytes on IDF
  free(ts);
}
app_t *app_lock(void) {
  xSemaphoreTake(s_lock, portMAX_DELAY);
  return &s_app;
}
void app_unlock(void) { xSemaphoreGive(s_lock); }
void app_touch(void) { s_last_activity_ms = plat_ms(); }

void app_post_text(const char *utf8, size_t len) {
  app_lock();
  s_text_t0 = plat_us();
  s_text_len = len < sizeof s_text ? len : sizeof s_text;
  memcpy(s_text, utf8, s_text_len);
  s_text_pending = true;
  app_unlock();
  app_touch();
}

static void heap_log(const char *when, uint32_t out[2]) {
  out[0] = esp_get_free_heap_size();
  out[1] = esp_get_minimum_free_heap_size();
  ESP_LOGI(TAG, "[heap] %-12s free=%u min=%u largest=%u", when, (unsigned)out[0], (unsigned)out[1],
           (unsigned)heap_caps_get_largest_free_block(MALLOC_CAP_8BIT));
}

void metrics_mark(int which) {
  uint32_t *slot = which == MARK_WIFI ? s_marks.heap_wifi : which == MARK_BLE ? s_marks.heap_ble : s_marks.heap_http;
  if (slot[0] != 0) return;
  heap_log(which == MARK_WIFI ? "wifi up" : which == MARK_BLE ? "ble up" : "first http", slot);
  plat_snapshot(which == MARK_WIFI ? "after_wifi" : which == MARK_BLE ? "after_ble" : "after_http");
}

// Device 2026-12-02: polling in the main loop lost presses made during a 0.65-2 s refresh; this task keeps sampling.
// shortcut: one bit per button, so repeats of one button within a refresh count once and order is BTN_* order;
// use a FreeRTOS queue if fast repeated presses (e.g. page flipping) must all count.
static volatile uint8_t s_btn_down;  // press edges (BTN_* bits) not yet handled by the main loop
static void button_task(void *arg) {
  uint8_t prev = 0;
  for (;;) {
    int raw[2];
    const uint8_t now = buttons_read(raw), down = now & ~prev;
    prev = now;
    if (down) {
      __atomic_fetch_or(&s_btn_down, down, __ATOMIC_RELAXED);
      ESP_LOGI(TAG, "[btn] down=0x%02x adc1=%d adc2=%d", down, raw[0], raw[1]);
    }
    vTaskDelay(pdMS_TO_TICKS(20));
  }
}

static void console_task(void *arg) {  // "bench ..." lines from the serial console, run by the main task
  char line[sizeof s_cmd];
#ifdef X3_QEMU
  ESP_ERROR_CHECK(uart_driver_install(CONFIG_ESP_CONSOLE_UART_NUM, 256, 0, 0, NULL, 0));
  uart_vfs_dev_use_driver(CONFIG_ESP_CONSOLE_UART_NUM);
#else
  usb_serial_jtag_driver_config_t c = USB_SERIAL_JTAG_DRIVER_CONFIG_DEFAULT();
  ESP_ERROR_CHECK(usb_serial_jtag_driver_install(&c));
  usb_serial_jtag_vfs_use_driver();
#endif
  setvbuf(stdin, NULL, _IONBF, 0);
  for (;;) {
    if (!fgets(line, sizeof line, stdin)) {
      vTaskDelay(pdMS_TO_TICKS(50));
      continue;
    }
    line[strcspn(line, "\r\n")] = 0;
    if (!*line) continue;
    while (s_cmd_pending) vTaskDelay(pdMS_TO_TICKS(10));
    app_lock();
    strlcpy(s_cmd, line, sizeof s_cmd);
    s_cmd_pending = true;
    app_unlock();
    app_touch();
  }
}

int plat_battery_soc(void) {
  int soc, ma, mv;
  return bq27220_read(&soc, &ma, &mv) == ESP_OK ? soc : -1;
}

void plat_metrics(app_metrics_t *m) {
  *m = s_marks;
  m->free_heap = esp_get_free_heap_size();
  m->min_free_heap = esp_get_minimum_free_heap_size();
  m->uptime_ms = plat_ms();
  int mv;
  if (bq27220_read(&m->battery_soc, &m->battery_ma, &mv) != ESP_OK) m->battery_soc = -1, m->battery_ma = 0;
  struct tm t;
  if (ds3231_read(&t, &m->temp_c) != ESP_OK) m->temp_c = NAN;
}

static void go_to_sleep(const char *why, bool idle) {
  if (idle) {
    metric("idle_to_sleep", plat_ms() - s_last_activity_ms, "ms", "");
    if (s_idle_bench) bench_end("idle", NULL);
  }
  ESP_LOGI(TAG, "deep sleep (%s); wake on power button GPIO%d LOW", why, PIN_BTN_POWER);
  fflush(stdout);
  vTaskDelay(pdMS_TO_TICKS(100));  // let the console drain before the chip powers down
  while (buttons_read(NULL) & (1 << BTN_POWER)) vTaskDelay(pdMS_TO_TICKS(20));  // else it wakes at once
  app_lock();
  x3_display_sleep();
  ESP_ERROR_CHECK(esp_deep_sleep_enable_gpio_wakeup(BIT64(PIN_BTN_POWER), ESP_GPIO_WAKEUP_GPIO_LOW));
  esp_deep_sleep_start();
}

void app_main(void) {
  s_mlock = xSemaphoreCreateMutex();
#ifdef X3_QEMU
  metrics_init("qemu", plat_ms());  // boot_first_frame starts at app_main entry, like the host sim and the Rust build
#else
  metrics_init("device", plat_ms());
#endif
  plat_snapshot("boot");
  ESP_LOGI(TAG, "wake cause=%d", (int)esp_sleep_get_wakeup_cause());
  s_lock = xSemaphoreCreateMutex();
  ESP_ERROR_CHECK(buttons_init());
  periph_i2c_init();

  const char *panel = x3_display_begin();
  if (!app_init(&s_app, "X3 bake-off AB", panel, esp_get_free_heap_size())) {
    ESP_LOGE(TAG, "framebuffer alloc failed");
    abort();
  }
  s_marks.boot_to_first_frame_ms = metrics_t_ms();
  ESP_LOGI(TAG, "[boot] first frame at %u ms (app_main entry, excludes ROM/bootloader)", (unsigned)s_marks.boot_to_first_frame_ms);
  uint32_t h[2];
  heap_log("splash", h);
  plat_snapshot("after_display");
  xTaskCreate(console_task, "console", 3072, NULL, 4, NULL);

#ifndef X3_QEMU  // QEMU has no radio (and WiFi's ADC2 calibration hangs it)
  net_start();
  ble_start();
#else
  net_start_eth();  // open_eth: HTTP server reachable through QEMU user networking
  // QEMU script: exercise the app paths that need no radio; the runner then sends bench commands.
  app_post_text("Hello from QEMU", 15);
#endif

  app_touch();
  xTaskCreate(button_task, "buttons", 3072, NULL, 5, NULL);
  for (int tick = 0;; tick++) {
    vTaskDelay(pdMS_TO_TICKS(20));
    const uint8_t down = __atomic_exchange_n(&s_btn_down, 0, __ATOMIC_RELAXED);
    if (down) app_touch();
    if (down & (1 << BTN_POWER)) go_to_sleep("power button", false);
    for (int b = BTN_BACK; b <= BTN_RIGHT; b++)
      if (down & (1 << b)) {
        app_button(app_lock(), b);
        app_unlock();
      }
    if (s_text_pending) {
      app_t *a = app_lock();
      s_text_pending = false;
      app_draw_text(app_image_target(a), s_text, s_text_len);
      if (metrics_is_device()) metric("ble_write", (plat_us() - s_text_t0) / 1e3, "ms", "");  // QEMU text is scripted
      app_image_commit(a);
      app_unlock();
    }
    if (s_cmd_pending) {
      app_t *a = app_lock();
      if (!bench_command(s_cmd, a)) printf("unknown command: %s (bench render N|wifi-drop|idle|snapshot)\n", s_cmd);
      s_cmd_pending = false;
      app_unlock();
    }
#ifdef X3_QEMU
    if (tick == 10) {
      app_button(app_lock(), BTN_BACK);
      app_unlock();
      heap_log("qemu script", h);
    }
#endif
    if (plat_ms() - s_last_activity_ms > IDLE_MS) go_to_sleep("idle", true);
  }
}
