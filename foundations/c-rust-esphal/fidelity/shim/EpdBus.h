// Host shim replacing FreeInk bus/EpdBus.h: records the command/data stream.
#pragma once
#include <Arduino.h>
#include <vector>
#include <string>
namespace freeink {
enum class BusyPolarity : uint8_t { ActiveHigh, ActiveLow, ActiveLowReady, UcIdleHigh, X3TwoPhase };
struct EpdPins { int8_t busy = 6; };
class EpdBus {
 public:
  struct Txn {
    EpdBus* b;
    void writeBytes(const uint8_t* d, uint32_t n) { b->pending.insert(b->pending.end(), d, d + n); }
    void end() {}
  };
  std::vector<std::string> log;
  std::vector<uint8_t> pending;
  void flush();
  void event(const std::string& e) { flush(); log.push_back(e); }
  void cmd(uint8_t c);
  void data(uint8_t d) { pending.push_back(d); }
  void data(const uint8_t* d, uint16_t n) { pending.insert(pending.end(), d, d + n); }
  void cmdData(uint8_t c, const uint8_t* d, uint16_t n) { cmd(c); if (d) data(d, n); }
  void cmdData2(uint8_t c, uint8_t a, uint8_t b) { cmd(c); data(a); data(b); }
  void reset(uint16_t) { event("RESET"); }
  void waitBusy(const char*) { event("W"); }
  void waitBusy(BusyPolarity, const char*) { event("W"); }
  void waitRefreshComplete(const char*) { event("W"); }
  Txn beginTxn() { flush(); return Txn{this}; }
  EpdPins pins() const { return {}; }
  void fillPlane(uint8_t c, uint8_t v, uint16_t h, uint16_t wb) { cmd(c); pending.insert(pending.end(), (size_t)h * wb, v); }
  void sendPlaneFlipped(uint8_t c, const uint8_t* p, uint16_t h, uint16_t wb) {
    cmd(c);
    for (int y = h - 1; y >= 0; y--) data(p + (uint32_t)y * wb, wb);
  }
  void sendPlaneFlippedInverted(uint8_t c, const uint8_t* p, uint16_t h, uint16_t wb) {
    cmd(c);
    for (int y = h - 1; y >= 0; y--) for (int i = 0; i < wb; i++) pending.push_back(~p[(uint32_t)y * wb + i]);
  }
};
}  // namespace freeink
