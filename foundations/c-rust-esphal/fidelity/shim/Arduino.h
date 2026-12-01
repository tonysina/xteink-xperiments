// Host shim: just enough Arduino for the FreeInk X3 drivers to compile.
#pragma once
#include <stdint.h>
#include <string.h>
#define PROGMEM
#define HIGH 1
#define LOW 0
unsigned long millis();
void delay(unsigned long ms);
int digitalRead(int pin);
