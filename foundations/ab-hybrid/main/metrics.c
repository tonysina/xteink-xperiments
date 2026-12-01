// Bench metrics and the bench command (see metrics.h). Pure C: firmware, QEMU and host sim.
#include "metrics.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "font10x20.h"

// `bench render` text workload, fixed by the bench contract (section 5) so both builds draw the same pixels:
// this string, X11 misc-fixed 10x20 at 2x, word-wrapped at 38 columns, from (0,0) on a white frame.
static const char RENDER_TEXT[] = "The quick brown fox jumps over the lazy dog 0123456789";
#define RENDER_SCALE 2
#define RENDER_COLS 38
#define RENDER_ROWS (X3_H / (20 * RENDER_SCALE))  // 13

void bench_render_text(uint8_t *fb) {
  char rows[RENDER_ROWS][64];
  const int nr = text_layout(RENDER_TEXT, sizeof RENDER_TEXT - 1, RENDER_COLS, RENDER_ROWS, rows);
  memset(fb, 0xFF, X3_FB_BYTES);
  for (int r = 0; r < nr; r++)
    for (int i = 0; rows[r][i]; i++) {
      const uint16_t *g = FONT10X20[rows[r][i] - 0x20];  // text_layout only yields 0x20-0x7E
      const int x0 = i * 10 * RENDER_SCALE, y0 = r * 20 * RENDER_SCALE;
      for (int gy = 0; gy < 20; gy++)
        for (int gx = 0; gx < 10; gx++)
          if (g[gy] >> (15 - gx) & 1)
            for (int dy = 0; dy < RENDER_SCALE; dy++)
              for (int dx = 0; dx < RENDER_SCALE; dx++) {
                const int x = x0 + gx * RENDER_SCALE + dx, y = y0 + gy * RENDER_SCALE + dy;
                fb[y * X3_WB + x / 8] &= (uint8_t)~(0x80 >> (x % 8));  // 38 cols x 20 px fit in 792
              }
    }
}

#define MAX_LATEST 48
typedef struct {
  const char *name, *unit;  // string literals
  char stage[20];           // copied: task names live in TCBs
  double v;
  uint32_t t;
} latest_t;
static latest_t s_latest[MAX_LATEST];
static int s_n;
static const char *s_env = "sim";
static uint32_t s_boot;

void metrics_init(const char *env, uint32_t boot_ms) { s_env = env, s_boot = boot_ms; }
bool metrics_is_device(void) { return !strcmp(s_env, "device"); }
uint32_t metrics_t_ms(void) { return plat_ms() - s_boot; }

static int fmt(char *out, int n, const char *name, double v, const char *unit, const char *stage, uint32_t t) {
  return snprintf(out, n, "{\"m\":\"%s\",\"v\":%.15g,\"u\":\"%s\",\"stage\":\"%s\",\"t_ms\":%u,\"env\":\"%s\",\"build\":\"idf\"}",
                  name, v, unit, stage, (unsigned)t, s_env);
}

void metric(const char *name, double v, const char *unit, const char *stage) {
  const uint32_t t = metrics_t_ms();
  char line[200];
  fmt(line, sizeof line, name, v, unit, stage, t);
  plat_metrics_lock();
  printf("@M %s\n", line);
  int i = 0;
  while (i < s_n && (strcmp(s_latest[i].name, name) || strcmp(s_latest[i].stage, stage))) i++;
  if (i < MAX_LATEST) {
    if (i == s_n) s_n++;
    s_latest[i] = (latest_t){.name = name, .unit = unit, .v = v, .t = t};
    snprintf(s_latest[i].stage, sizeof s_latest[i].stage, "%s", stage);
  }  // shortcut: a 49th name+stage is printed but not kept for /metrics; raise MAX_LATEST if a runner needs it
  plat_metrics_unlock();
}

int metrics_json(char *out, int n) {
  plat_metrics_lock();
  int len = snprintf(out, n, "{\"build\":\"idf\",\"env\":\"%s\",\"metrics\":[", s_env);
  for (int i = 0; i < s_n && len < n; i++) {
    if (i) len += snprintf(out + len, n - len, ",");
    if (len < n) len += fmt(out + len, n - len, s_latest[i].name, s_latest[i].v, s_latest[i].unit, s_latest[i].stage, s_latest[i].t);
  }
  if (len < n) len += snprintf(out + len, n - len, "]}");
  plat_metrics_unlock();
  return len < n ? len : n - 1;
}

void bench_end(const char *scenario, const char *fail_reason) {
  plat_snapshot("scenario_end");
  if (fail_reason) printf("@B end %s fail %s\n", scenario, fail_reason);
  else printf("@B end %s ok\n", scenario);
  fflush(stdout);
}

static void render(app_t *a, long n) {
  uint8_t *fb = app_image_target(a);  // the back buffer: the shown image stays, the previous one is overwritten
  for (long i = 0; i < n; i++) {
    uint64_t t0 = plat_us();
    bench_render_text(fb);
    metric("render", (double)(plat_us() - t0), "us", "text");
    t0 = plat_us();
    fb_invert(fb);
    metric("render", (double)(plat_us() - t0), "us", "invert");
    t0 = plat_us();
    app_draw_splash(a, fb);
    metric("render", (double)(plat_us() - t0), "us", "splash");
  }
}

bool bench_command(const char *line, app_t *a) {
  char scenario[24] = "";
  long arg = -1;
  if (sscanf(line, "bench %23s %ld", scenario, &arg) < 1) return false;
  printf("@B start %s\n", scenario);
  if (!strcmp(scenario, "render")) {
    if (arg < 1) return bench_end(scenario, "need-N"), true;
    render(a, arg);
    bench_end(scenario, NULL);
  } else if (!strcmp(scenario, "wifi-drop")) {
    const char *err = plat_wifi_drop();
    if (err) bench_end(scenario, err);
  } else if (!strcmp(scenario, "idle")) {
    plat_idle_now();
  } else if (!strcmp(scenario, "snapshot")) {  // extension: heap_* + stack_hwm at scenario_end, on demand
    bench_end(scenario, NULL);
  } else {
    bench_end(scenario, "unknown-scenario");
  }
  return true;
}
