#pragma once
// Native stand-in for freeink's BoardConfig: only the fields the vendored X3 drivers read.
// Values are freeink BoardConfig XTEINK_X3 (792x528, XTEINK_DISPLAY_SPI_HZ = 10 MHz).
#include <stdint.h>

namespace BoardConfig {
struct ActiveProfile {
  uint16_t displayWidth;
  uint16_t displayHeight;
  uint32_t displaySpiHz;
};
inline constexpr ActiveProfile ACTIVE{792, 528, 10000000};
}  // namespace BoardConfig
