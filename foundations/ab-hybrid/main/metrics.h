#pragma once
// Bench metrics (contract sections 1-3), shared by firmware, QEMU and the host simulator. Plain C.
//   @M {"m":"<name>","v":<n>,"u":"<unit>","stage":"<stage>","t_ms":<ms>,"env":"<env>","build":"idf"}
#include <stdbool.h>
#include <stdint.h>

#include "app.h"

void metrics_init(const char *env, uint32_t boot_ms);  // env: "sim" | "qemu" | "device"; boot_ms: plat_ms() at boot
bool metrics_is_device(void);                         // true only where a real panel and radios exist
uint32_t metrics_t_ms(void);                          // ms since boot
void metric(const char *name, double v, const char *unit, const char *stage);  // print @M + keep latest
int metrics_json(char *out, int n);  // GET /metrics body; returns length (truncated at n-1)

// "bench <scenario> [arg]": render runs here; wifi-drop, idle and snapshot call the platform hooks below.
// Returns false when the line is not a bench command. The caller holds the app (device: app_lock).
bool bench_command(const char *line, app_t *a);
void bench_render_text(uint8_t *fb);  // the contract text workload into fb (white frame first)
void bench_end(const char *scenario, const char *fail_reason);  // NULL = ok; also emits a scenario_end snapshot

// Platform hooks.
uint64_t plat_us(void);
void plat_metrics_lock(void);
void plat_metrics_unlock(void);
void plat_snapshot(const char *stage);  // heap_* and stack_hwm where the platform has them (sim: nothing)
const char *plat_wifi_drop(void);       // NULL: started, platform calls bench_end later; else fail reason
void plat_idle_now(void);               // restart the idle timer; platform calls bench_end("idle") at sleep entry
