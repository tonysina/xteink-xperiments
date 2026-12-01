#pragma once
// C interface to the X3 panel. Device: native/x3_display.cpp (vendored freeink drivers).
// Host simulator: host/fake_display.c. Framebuffer: 792x528, row-major, MSB first, 1 = white.
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define X3_W 792
#define X3_H 528
#define X3_WB (X3_W / 8)          // 99-byte row stride
#define X3_FB_BYTES (X3_WB * X3_H)  // 52,272

typedef enum { X3_REFRESH_FULL, X3_REFRESH_HALF, X3_REFRESH_FAST } x3_refresh_t;

const char *x3_display_begin(void);  // detects the controller; returns "UC8253" or "UC8279"
void x3_display_show(const uint8_t *fb, x3_refresh_t kind);
void x3_display_sleep(void);

#ifdef __cplusplus
}
#endif
