#pragma once
// App layer: everything above the drivers. Plain C, no ESP-IDF headers, so the host simulator and
// host tests compile it unchanged. Callers serialize access (device: one mutex; host: one thread).
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "x3_display.h"

#define APP_TEXT_MAX 200  // BLE text limit, bytes of UTF-8
#define APP_IDLE_SLEEP_MS (5u * 60u * 1000u)

enum { BTN_BACK, BTN_CONFIRM, BTN_LEFT, BTN_RIGHT, BTN_UP, BTN_DOWN, BTN_POWER };

typedef struct {  // values the platform measures; the app only formats them
  uint32_t free_heap, min_free_heap, uptime_ms;
  int battery_soc, battery_ma;  // -1 / 0 when the gauge is absent
  float temp_c;                 // NAN when the RTC is absent
  uint32_t boot_to_first_frame_ms;
  uint32_t heap_wifi[2], heap_ble[2], heap_http[2];  // {free, min}; 0 = not reached yet
} app_metrics_t;

typedef struct {
  uint8_t *fb[2];  // current and previous image
  int cur;
  bool back_bad;  // back buffer holds a broken-off upload: never shown or swapped in
  const char *panel, *build;
  uint32_t boot_heap;  // shown on the splash
  const char *last_kind;  // "full" / "fast" / "none"
  uint32_t last_ms;
} app_t;

uint32_t plat_ms(void);  // monotonic ms, provided by the platform

bool app_init(app_t *a, const char *build, const char *panel, uint32_t free_heap);  // allocs + splash
void app_free(app_t *a);
int app_image_check(long content_len);       // 200 when the body size is right, else 400
uint8_t *app_image_target(app_t *a);         // buffer to receive an upload (the previous image)
void app_image_commit(app_t *a);             // makes the received buffer current, fast refresh
void app_image_abort(app_t *a);              // upload body broke off: marks the back buffer invalid
void app_button(app_t *a, int btn);          // confirm/back/left/right actions
void app_text(app_t *a, const char *utf8, size_t len);  // BLE text -> new image, fast refresh
void app_draw_splash(const app_t *a, uint8_t *fb);           // no panel I/O
void app_draw_text(uint8_t *fb, const char *utf8, size_t len);  // layout + draw, no panel I/O
int app_status_json(const app_t *a, const app_metrics_t *m, char *out, size_t n);

// Pure helpers (unit-tested on the host).
uint8_t app_buttons_decode(int adc1, int adc2, bool power_low);  // bit mask of BTN_*
void fb_invert(uint8_t *fb);
int text_layout(const char *utf8, size_t len, int cols, int max_rows, char rows[][64]);  // returns rows used
void draw_text(uint8_t *fb, int x, int y, int scale, const char *ascii);
