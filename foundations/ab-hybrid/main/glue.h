#pragma once
// Device glue shared by main.c, net.c and ble.c.
#include "app.h"

enum { MARK_WIFI, MARK_BLE, MARK_HTTP };

app_t *app_lock(void);  // takes the app mutex; every app_* call from a task goes through it
void app_unlock(void);
void app_touch(void);   // input or request seen: restart the idle-sleep timer
void app_post_text(const char *utf8, size_t len);  // queue BLE text for the main task
void metrics_mark(int which);                      // log + record heap free/min once
void plat_metrics(app_metrics_t *m);               // heap, uptime, sensors, marks
int plat_battery_soc(void);

void net_start(void);      // WiFi STA + HTTP server on port 80
void net_start_eth(void);  // QEMU only: open_eth + HTTP server on port 80
void ble_start(void);  // NimBLE peripheral "X3-AB": Battery Service + text characteristic
