// Host unit tests: image upload validation, framebuffer invert/swap, text layout, button decoding.
#include <assert.h>
#include <math.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>

#include "app.h"
#include "metrics.h"

extern const char *sim_out_dir;

static void test_image_check(void) {
  assert(app_image_check(52272) == 200);
  assert(app_image_check(52271) == 400);
  assert(app_image_check(52273) == 400);
  assert(app_image_check(0) == 400);
  assert(app_image_check(-1) == 400);  // no Content-Length (chunked)
}

static void test_invert_swap(void) {
  app_t a;
  assert(app_init(&a, "test", "SIM", 0));
  uint8_t *splash = a.fb[a.cur];
  assert(memchr(splash, 0xFF, X3_FB_BYTES) && splash[0] == 0xFF);  // white margin
  uint8_t *dst = app_image_target(&a);
  assert(dst != splash);
  memset(dst, 0xF0, X3_FB_BYTES);
  app_image_commit(&a);
  assert(a.fb[a.cur] == dst && !strcmp(a.last_kind, "fast"));
  app_button(&a, BTN_BACK);  // invert
  for (int i = 0; i < X3_FB_BYTES; i++) assert(dst[i] == 0x0F);
  app_button(&a, BTN_LEFT);  // previous image
  assert(a.fb[a.cur] == splash);
  app_button(&a, BTN_RIGHT);
  assert(a.fb[a.cur] == dst);
  app_button(&a, BTN_CONFIRM);
  assert(!strcmp(a.last_kind, "full") && a.fb[a.cur] == dst);
  uint8_t once[16];
  memcpy(once, dst, 16);
  fb_invert(dst);
  fb_invert(dst);
  assert(!memcmp(once, dst, 16));
  app_free(&a);
}

// Issue #10: a broken-off upload must never be shown; the next good upload clears the mark.
static void test_failed_upload(void) {
  app_t a;
  assert(app_init(&a, "test", "SIM", 0));
  uint8_t *good = app_image_target(&a);
  memset(good, 0xAA, X3_FB_BYTES);
  app_image_commit(&a);
  uint8_t *back = app_image_target(&a);  // the splash
  memset(back, 0x00, X3_FB_BYTES / 2);   // half a body, then the client went away
  app_image_abort(&a);
  app_button(&a, BTN_LEFT);
  assert(a.fb[a.cur] == good && good[0] == 0xAA && !strcmp(a.last_kind, "fast"));
  app_button(&a, BTN_RIGHT);
  assert(a.fb[a.cur] == good);
  memset(app_image_target(&a), 0x55, X3_FB_BYTES);  // next good upload
  app_image_commit(&a);
  app_button(&a, BTN_LEFT);  // swaps again: previous is the complete 0xAA image
  assert(a.fb[a.cur] == good && !a.back_bad);
  app_free(&a);
}

static void test_text_layout(void) {
  char r[20][64];
  assert(text_layout("hello world", 11, 5, 10, r) == 2 && !strcmp(r[0], "hello") && !strcmp(r[1], "world"));
  assert(text_layout("ab cd ef", 8, 5, 10, r) == 2 && !strcmp(r[0], "ab cd") && !strcmp(r[1], "ef"));
  assert(text_layout("abcdefgh", 8, 5, 10, r) == 2 && !strcmp(r[0], "abcde") && !strcmp(r[1], "fgh"));  // hard break
  assert(text_layout("a\nb", 3, 5, 10, r) == 2 && !strcmp(r[0], "a") && !strcmp(r[1], "b"));
  assert(text_layout("h\xc3\xa9llo \xe2\x82\xac", 10, 41, 10, r) == 1 && !strcmp(r[0], "h?llo ?"));  // UTF-8 -> '?'
  assert(text_layout("a b c d e f", 11, 1, 3, r) == 3);  // row limit
  char big[300];
  memset(big, 'x', sizeof big);
  int n = text_layout(big, sizeof big, 41, 20, r), total = 0;
  for (int i = 0; i < n; i++) total += (int)strlen(r[i]);
  assert(total == APP_TEXT_MAX);  // capped at 200 bytes
  assert(text_layout("", 0, 41, 20, r) == 0);
}

static void test_buttons(void) {
  assert(app_buttons_decode(4095, 4095, false) == 0);
  assert(app_buttons_decode(3500, 4095, false) == 1 << BTN_BACK);
  assert(app_buttons_decode(2500, 4095, false) == 1 << BTN_CONFIRM);
  assert(app_buttons_decode(1500, 4095, false) == 1 << BTN_LEFT);
  assert(app_buttons_decode(100, 4095, false) == 1 << BTN_RIGHT);
  assert(app_buttons_decode(4095, 2000, false) == 1 << BTN_UP);
  assert(app_buttons_decode(4095, 500, false) == 1 << BTN_DOWN);
  assert(app_buttons_decode(4095, 4095, true) == 1 << BTN_POWER);
  assert(app_buttons_decode(3100, 4095, false) == 1 << BTN_CONFIRM);  // boundary: 3100 belongs to Confirm
}

static void test_status_json(void) {
  app_t a = {.panel = "UC8279", .last_kind = "fast", .last_ms = 412};
  app_metrics_t m = {.free_heap = 1, .battery_soc = 50, .temp_c = NAN};
  char j[640];
  assert(app_status_json(&a, &m, j, sizeof j) < (int)sizeof j);
  assert(strstr(j, "\"temp_c\":null") && strstr(j, "\"panel\":\"UC8279\"") && strstr(j, "{\"kind\":\"fast\",\"ms\":412}"));
}

static void test_draw_text(void) {
  static uint8_t fb[X3_FB_BYTES];
  memset(fb, 0xFF, sizeof fb);
  draw_text(fb, 0, 0, 1, "|");  // column 2 of rows 0..6
  for (int y = 0; y < 7; y++) assert(fb[y * X3_WB] == 0xDF);
  assert(fb[7 * X3_WB] == 0xFF);
  draw_text(fb, 790, 527, 3, "W");  // clipped at the edges, must not crash
}

static void test_metrics(void) {
  metric("heap_free", 1234, "B", "boot");
  metric("heap_free", 999, "B", "boot");  // replaces the latest value of the same name+stage
  metric("heap_free", 5, "B", "after_display");
  char j[1024];
  metrics_json(j, sizeof j);
  assert(!strncmp(j, "{\"build\":\"idf\",\"env\":\"sim\",\"metrics\":[{\"m\":\"boot_first_frame\",", 55));
  assert(strstr(j, ",{\"m\":\"heap_free\",\"v\":999,\"u\":\"B\",\"stage\":\"boot\",\"t_ms\":"));
  assert(strstr(j, "\"v\":5,\"u\":\"B\",\"stage\":\"after_display\"") && !strstr(j, "1234") && !strcmp(j + strlen(j) - 2, "]}"));
  assert(metrics_json(j, 20) == 19 && strlen(j) == 19);  // truncates, never overflows
  app_t a;
  assert(app_init(&a, "test", "SIM", 0));
  const uint8_t *shown = a.fb[a.cur];
  uint8_t keep[64];
  memcpy(keep, shown + 4000, sizeof keep);
  assert(bench_command("bench render 2", &a) && !bench_command("btn back", &a));
  assert(a.fb[a.cur] == shown && !memcmp(keep, shown + 4000, sizeof keep));  // render never touches the shown image
  metrics_json(j, sizeof j);
  assert(strstr(j, "\"m\":\"render\",\"v\":") && strstr(j, "\"stage\":\"invert\"") && strstr(j, "\"stage\":\"splash\""));
  app_free(&a);

  char rows[13][64];  // contract wrap: 38 columns
  assert(text_layout("The quick brown fox jumps over the lazy dog 0123456789", 54, 38, 13, rows) == 2);
  assert(!strcmp(rows[0], "The quick brown fox jumps over the") && !strcmp(rows[1], "lazy dog 0123456789"));
  static uint8_t fb[X3_FB_BYTES];
  bench_render_text(fb);
  // 'T' (10x20 glyph rows 3-15, bar on row 3 cols 1-8) at 2x from (0,0): ink at y 6-7, x 2-17; white at x 0-1, y 0-5.
  assert(!(fb[6 * X3_WB] & 0x20) && !(fb[7 * X3_WB + 2] & 0x40) && (fb[6 * X3_WB] & 0xC0) && fb[5 * X3_WB] == 0xFF);
  assert(fb[100 * X3_WB] == 0xFF && fb[X3_FB_BYTES - 1] == 0xFF);  // row 100 is below both text lines (0-79)
  FILE *f = fopen("sim-out/unit/render-text.pbm", "wb");
  fprintf(f, "P4\n%d %d\n", X3_W, X3_H);
  for (int i = 0; i < X3_FB_BYTES; i++) fputc((uint8_t)~fb[i], f);
  fclose(f);
}

int main(void) {
  metrics_init("sim", plat_ms());
  mkdir("sim-out", 0755);
  sim_out_dir = "sim-out/unit";
  mkdir(sim_out_dir, 0755);
  test_image_check();
  test_invert_swap();
  test_failed_upload();
  test_text_layout();
  test_buttons();
  test_status_json();
  test_draw_text();
  test_metrics();
  printf("all host unit tests passed\n");
  return 0;
}
