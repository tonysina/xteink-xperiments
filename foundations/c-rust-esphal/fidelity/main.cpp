// Drives the unmodified FreeInk X3 drivers against the recording bus and prints the transcript.
#include <stdio.h>
#include <string.h>
#include "driver/Uc8253X3Driver.h"
#include "driver/Uc8279Driver.h"
using namespace freeink;

unsigned long millis() { return 0; }
void delay(unsigned long ms) { extern EpdBus* g_bus; g_bus->event("DELAY " + std::to_string(ms)); }
int digitalRead(int) { return LOW; }  // BUSY already low: the driver's 50 ms assert poll ends at once
EpdBus* g_bus;

static char hexbuf[8];
void EpdBus::cmd(uint8_t c) { snprintf(hexbuf, sizeof hexbuf, "C %02x", c); event(hexbuf); }
void EpdBus::flush() {
  if (pending.empty()) return;
  std::string s = "D";
  if (pending.size() <= 64) {
    for (uint8_t b : pending) { snprintf(hexbuf, sizeof hexbuf, " %02x", b); s += hexbuf; }
  } else {
    uint32_t h = 2166136261u;  // FNV-1a
    for (uint8_t b : pending) h = (h ^ b) * 16777619u;
    char t[48]; snprintf(t, sizeof t, " n=%zu fnv=%08x", pending.size(), h); s += t;
  }
  pending.clear();
  log.push_back(s);
}

int main(int argc, char** argv) {
  static uint8_t a[52272], b[52272];
  for (uint32_t i = 0; i < sizeof a; i++) { a[i] = (uint8_t)(i * 7); b[i] = (uint8_t)(~a[i] ^ (i >> 8)); }
  EpdBus bus; g_bus = &bus;
  PanelDriver* d = argc > 1 && !strcmp(argv[1], "uc8279") ? (PanelDriver*)new Uc8279Driver() : new Uc8253X3Driver();
  bus.event("# init"); d->begin(bus);
  bus.event("# full"); d->display(bus, a, nullptr, RefreshMode::Full, false);
  bus.event("# full"); d->display(bus, a, nullptr, RefreshMode::Full, false);
  bus.event("# fast"); d->display(bus, b, nullptr, RefreshMode::Fast, false);
  bus.event("# sleep"); d->deepSleep(bus);
  bus.flush();
  for (auto& l : bus.log) puts(l.c_str());
}
