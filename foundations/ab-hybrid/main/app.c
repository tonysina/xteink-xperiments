// App layer (see app.h). Pure C: shared by the ESP-IDF build and the host simulator.
#include "app.h"

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "font5x7.h"
#include "metrics.h"

#define SCALE 3
#define CELL_W (6 * SCALE)
#define CELL_H (9 * SCALE)
#define MARGIN 24
#define TEXT_COLS ((X3_W - 2 * MARGIN) / CELL_W)  // 41
#define TEXT_ROWS ((X3_H - 2 * MARGIN) / CELL_H)  // 17

static void show(app_t *a, x3_refresh_t kind) {
  static bool first = true;
  if (first) first = false, metric("boot_first_frame", metrics_t_ms(), "ms", "");
  const uint32_t t0 = plat_ms();
  x3_display_show(a->fb[a->cur], kind);
  a->last_ms = plat_ms() - t0;
  a->last_kind = kind == X3_REFRESH_FULL ? "full" : kind == X3_REFRESH_HALF ? "half" : "fast";
  printf("[refresh] kind=%s ms=%u\n", a->last_kind, (unsigned)a->last_ms);
  if (metrics_is_device()) metric("refresh", a->last_ms, "ms", a->last_kind);  // sim/QEMU have no panel
}

static void ink(uint8_t *fb, int x, int y) {
  if (x >= 0 && x < X3_W && y >= 0 && y < X3_H) fb[y * X3_WB + x / 8] &= (uint8_t)~(0x80 >> (x % 8));
}

void draw_text(uint8_t *fb, int x, int y, int scale, const char *s) {
  for (; *s; s++, x += 6 * scale) {
    const int c = (*s >= 0x20 && *s <= 0x7E) ? *s - 0x20 : '?' - 0x20;
    for (int r = 0; r < 7; r++)
      for (int col = 0; col < 5; col++)
        if (FONT5X7[c][r * 5 + col] == '#')
          for (int dy = 0; dy < scale; dy++)
            for (int dx = 0; dx < scale; dx++) ink(fb, x + col * scale + dx, y + r * scale + dy);
  }
}

void app_draw_splash(const app_t *a, uint8_t *fb) {
  memset(fb, 0xFF, X3_FB_BYTES);
  char line[64];
  draw_text(fb, MARGIN, MARGIN, 5, a->build);
  snprintf(line, sizeof line, "Panel: %s", a->panel);
  draw_text(fb, MARGIN, MARGIN + 80, SCALE, line);
  snprintf(line, sizeof line, "Free heap: %u bytes", (unsigned)a->boot_heap);
  draw_text(fb, MARGIN, MARGIN + 80 + CELL_H, SCALE, line);
}

bool app_init(app_t *a, const char *build, const char *panel, uint32_t free_heap) {
  *a = (app_t){.panel = panel, .build = build, .boot_heap = free_heap, .last_kind = "none"};
  a->fb[0] = malloc(X3_FB_BYTES);
  a->fb[1] = malloc(X3_FB_BYTES);
  if (!a->fb[0] || !a->fb[1]) return false;
  memset(a->fb[1], 0xFF, X3_FB_BYTES);
  app_draw_splash(a, a->fb[0]);
  show(a, X3_REFRESH_FULL);
  return true;
}

void app_free(app_t *a) {
  free(a->fb[0]);
  free(a->fb[1]);
}

int app_image_check(long content_len) { return content_len == X3_FB_BYTES ? 200 : 400; }

uint8_t *app_image_target(app_t *a) { return a->fb[!a->cur]; }

void app_image_commit(app_t *a) {
  a->cur = !a->cur;
  a->back_bad = false;  // the back buffer is now the previous, complete image
  show(a, X3_REFRESH_FAST);
}

void app_image_abort(app_t *a) { a->back_bad = true; }

void fb_invert(uint8_t *fb) {
  for (size_t i = 0; i < X3_FB_BYTES; i++) fb[i] = (uint8_t)~fb[i];
}

void app_button(app_t *a, int btn) {
  switch (btn) {
    case BTN_CONFIRM: show(a, X3_REFRESH_FULL); break;  // clears ghosting
    case BTN_BACK: fb_invert(a->fb[a->cur]); show(a, X3_REFRESH_FAST); break;
    case BTN_LEFT:
    case BTN_RIGHT:
      if (a->back_bad) printf("[app] previous image lost to a failed upload; showing current\n");
      else a->cur = !a->cur;
      show(a, X3_REFRESH_FAST);
      break;
    default: break;
  }
}

// Greedy word wrap into at most max_rows rows of cols chars. '\n' breaks a line; each non-ASCII
// UTF-8 sequence becomes one '?' (the font is ASCII only).
int text_layout(const char *s, size_t len, int cols, int max_rows, char rows[][64]) {
  char ascii[APP_TEXT_MAX + 1];
  size_t n = 0;
  for (size_t i = 0; i < len && n < APP_TEXT_MAX; i++) {
    const unsigned char c = (unsigned char)s[i];
    if (c >= 0x80) {
      if ((c & 0xC0) != 0x80) ascii[n++] = '?';  // lead byte; skip continuation bytes
    } else if (c == '\n' || (c >= 0x20 && c < 0x7F)) {
      ascii[n++] = (char)c;
    }
  }
  ascii[n] = 0;
  int r = 0;
  size_t i = 0;
  while (i < n && r < max_rows) {
    size_t end = i, last_space = 0;
    while (end < n && ascii[end] != '\n' && (int)(end - i) < cols) {
      if (ascii[end] == ' ') last_space = end;
      end++;
    }
    size_t next = end;
    if (end < n && ascii[end] != '\n' && ascii[end] != ' ' && last_space > i) end = last_space, next = last_space + 1;
    else if (end < n && (ascii[end] == '\n' || ascii[end] == ' ')) next = end + 1;
    memcpy(rows[r], ascii + i, end - i);
    rows[r][end - i] = 0;
    r++;
    i = next;
  }
  return r;
}

void app_draw_text(uint8_t *fb, const char *utf8, size_t len) {
  char rows[TEXT_ROWS][64];
  const int nr = text_layout(utf8, len, TEXT_COLS, TEXT_ROWS, rows);
  memset(fb, 0xFF, X3_FB_BYTES);
  for (int r = 0; r < nr; r++) draw_text(fb, MARGIN, MARGIN + r * CELL_H, SCALE, rows[r]);
}

void app_text(app_t *a, const char *utf8, size_t len) {
  app_draw_text(app_image_target(a), utf8, len);
  app_image_commit(a);
}

// Raw 12-bit thresholds from freeink-sdk InputManager.cpp (measured on devices, 12 dB attenuation).
static int ladder(int raw, const int *r, int n) {
  for (int i = 0; i < n; i++)
    if (r[i + 1] < raw && raw <= r[i]) return i;
  return -1;
}

uint8_t app_buttons_decode(int adc1, int adc2, bool power_low) {
  static const int R1[] = {3900, 3100, 2090, 750, -1};  // Back, Confirm, Left, Right
  static const int R2[] = {3900, 1120, -1};             // Up, Down
  uint8_t s = 0;
  int i = ladder(adc1, R1, 4);
  if (i >= 0) s |= 1 << i;
  i = ladder(adc2, R2, 2);
  if (i >= 0) s |= 1 << (i + 4);
  if (power_low) s |= 1 << BTN_POWER;
  return s;
}

int app_status_json(const app_t *a, const app_metrics_t *m, char *out, size_t n) {
  char temp[16];
  if (isnan(m->temp_c)) snprintf(temp, sizeof temp, "null");
  else snprintf(temp, sizeof temp, "%.2f", (double)m->temp_c);
  return snprintf(out, n,
                  "{\"free_heap\":%u,\"min_free_heap\":%u,\"uptime_ms\":%u,"
                  "\"battery_soc\":%d,\"battery_ma\":%d,\"temp_c\":%s,\"panel\":\"%s\","
                  "\"last_refresh\":{\"kind\":\"%s\",\"ms\":%u},\"boot_to_first_frame_ms\":%u,"
                  "\"heap_after_wifi\":[%u,%u],\"heap_after_ble\":[%u,%u],\"heap_after_first_http\":[%u,%u]}",
                  (unsigned)m->free_heap, (unsigned)m->min_free_heap, (unsigned)m->uptime_ms, m->battery_soc,
                  m->battery_ma, temp, a->panel, a->last_kind, (unsigned)a->last_ms,
                  (unsigned)m->boot_to_first_frame_ms, (unsigned)m->heap_wifi[0], (unsigned)m->heap_wifi[1],
                  (unsigned)m->heap_ble[0], (unsigned)m->heap_ble[1], (unsigned)m->heap_http[0],
                  (unsigned)m->heap_http[1]);
}
