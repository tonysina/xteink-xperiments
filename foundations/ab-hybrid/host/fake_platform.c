// Host stand-ins for the platform: a display that saves every refresh as a PBM file, and plat_ms().
#include <stdio.h>
#include <time.h>

#include "app.h"
#include "metrics.h"

const char *sim_out_dir = "sim-out";
const char *sim_label = "frame";  // set by the caller before each event; names the next frame
int sim_frames;

uint32_t plat_ms(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return (uint32_t)(t.tv_sec * 1000 + t.tv_nsec / 1000000);
}

uint64_t plat_us(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return (uint64_t)t.tv_sec * 1000000u + (uint64_t)t.tv_nsec / 1000u;
}
void plat_metrics_lock(void) {}  // the sim is single-threaded
void plat_metrics_unlock(void) {}
void plat_snapshot(const char *stage) { (void)stage; }  // no ESP heap or FreeRTOS tasks on the host
const char *plat_wifi_drop(void) { return "no-wifi-in-sim"; }
bool sim_idle_bench;  // set by `bench idle`; sim_main restarts its idle timer and ends the scenario at sleep
void plat_idle_now(void) { sim_idle_bench = true; }

const char *x3_display_begin(void) { return "SIM-UC8253"; }

void x3_display_show(const uint8_t *fb, x3_refresh_t kind) {
  char path[256];
  snprintf(path, sizeof path, "%s/%02d-%s-%s.pbm", sim_out_dir, ++sim_frames, sim_label,
           kind == X3_REFRESH_FULL ? "full" : kind == X3_REFRESH_HALF ? "half" : "fast");
  FILE *f = fopen(path, "wb");
  if (!f) {
    perror(path);
    return;
  }
  fprintf(f, "P4\n%d %d\n", X3_W, X3_H);
  for (int i = 0; i < X3_FB_BYTES; i++) fputc((uint8_t)~fb[i], f);  // PBM: 1 = black; ours: 1 = white
  fclose(f);
  printf("[sim] frame %s\n", path);
}

void x3_display_sleep(void) { printf("[sim] display deep sleep\n"); }
