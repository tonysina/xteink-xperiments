// Glue: controller detection + the vendored freeink drivers on the native EpdBus.
#include "x3_display.h"

#include "board.h"
#include "bus/EpdBus.h"
#include "esp_log.h"
#include "../vendor/FreeInkDisplay/src/driver/Uc8253X3Driver.h"
#include "../vendor/FreeInkDisplay/src/driver/Uc8279Driver.h"

extern "C" int x3_detect_is_uc8279(void);  // x3_detect.c

namespace {
freeink::EpdBus s_bus;
freeink::PanelDriver* s_drv;
}  // namespace

extern "C" const char* x3_display_begin(void) {
  s_drv = x3_detect_is_uc8279() ? &freeink::uc8279Driver() : &freeink::uc8253X3Driver();
#ifndef X3_QEMU  // QEMU does not emulate GPSPI2: transfers never complete
  s_bus.begin({PIN_EPD_SCLK, PIN_EPD_MOSI, PIN_EPD_CS, PIN_EPD_DC, PIN_EPD_RST, PIN_EPD_BUSY}, s_drv->spiHz(),
              s_drv->busyPolarity(), s_drv->spiMiso(), s_drv->coCs());
  s_drv->begin(s_bus);
#endif
  return s_drv->controllerName();
}

extern "C" void x3_display_show(const uint8_t* fb, x3_refresh_t kind) {
  const freeink::RefreshMode m = kind == X3_REFRESH_FULL   ? freeink::RefreshMode::Full
                                 : kind == X3_REFRESH_HALF ? freeink::RefreshMode::Half
                                                           : freeink::RefreshMode::Fast;
#ifdef X3_QEMU
  (void)fb;
  ESP_LOGI("x3_display", "QEMU: skip panel refresh mode=%d", (int)m);
#else
  s_drv->display(s_bus, fb, nullptr, m, /*turnOff=*/true);  // rails off between frames: e-ink holds the image
#endif
}

extern "C" void x3_display_sleep(void) {
#ifndef X3_QEMU
  s_drv->deepSleep(s_bus);
#endif
}
