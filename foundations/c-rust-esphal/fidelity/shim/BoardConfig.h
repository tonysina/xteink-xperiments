#pragma once
#include <stdint.h>
struct BoardProfile { uint16_t displayWidth, displayHeight; uint32_t displaySpiHz; };
struct BoardConfig { static constexpr BoardProfile ACTIVE = {792, 528, 0}; };
