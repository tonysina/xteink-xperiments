#pragma once
// Native ESP-IDF EpdBus (spi_master + gpio + esp_timer): same class and method names as freeink's
// bus/EpdBus.h so the vendored drivers compile unchanged. Only the subset those drivers call exists.
// Framing matches freeink EpdBus.cpp at 57cd928: cmd/data each in their own CS pulse, cmdData and
// plane bursts in one CS-low frame, X3TwoPhase BUSY wait (<=1 s for LOW, then <=30 s for HIGH).
#include <stdint.h>

#include "driver/spi_master.h"

namespace freeink {

enum class BusyPolarity : uint8_t { ActiveHigh, ActiveLow, X3TwoPhase, UcIdleHigh, ActiveLowReady };

struct EpdPins {
  int8_t sclk;
  int8_t mosi;
  int8_t cs;
  int8_t dc;
  int8_t rst;
  int8_t busy;
  int8_t powerEnable = -1;
};

class EpdBus {
 public:
  class Transaction {  // CS low + SPI bus held until end()/destruction
   public:
    Transaction() = default;
    explicit Transaction(EpdBus& bus);
    ~Transaction() { end(); }
    Transaction(const Transaction&) = delete;
    Transaction& operator=(const Transaction&) = delete;
    Transaction(Transaction&& o) noexcept : _bus(o._bus) { o._bus = nullptr; }
    void end();
    void writeBytes(const uint8_t* d, uint16_t len);

   private:
    EpdBus* _bus = nullptr;
  };

  void begin(const EpdPins& pins, uint32_t spiHz, BusyPolarity busy, int8_t spiMiso = -1, int8_t coCs = -1);
  void reset(uint16_t extraSettleMs = 0);
  void cmd(uint8_t c);
  void data(uint8_t d) { data(&d, 1); }
  void data(const uint8_t* d, uint16_t len);
  void cmdData(uint8_t c, const uint8_t* d, uint16_t len);
  void cmdData2(uint8_t c, uint8_t d0, uint8_t d1) {
    const uint8_t d[2] = {d0, d1};
    cmdData(c, d, 2);
  }
  [[nodiscard]] Transaction beginTxn() { return Transaction(*this); }
  void waitBusy(const char* tag = nullptr) { waitBusy(_busy, tag); }
  void waitBusy(BusyPolarity p, const char* tag = nullptr);
  // shortcut: polls BUSY every 1 ms like waitBusy (freeink sleeps on a BUSY-edge ISR); add the ISR if CPU/power matters.
  void waitRefreshComplete(const char* tag = nullptr) { waitBusy(_busy, tag); }
  bool isBusy() const;
  void sendPlaneFlipped(uint8_t ramCmd, const uint8_t* plane, uint16_t height, uint16_t widthBytes);
  void sendPlaneFlippedInverted(uint8_t ramCmd, const uint8_t* plane, uint16_t height, uint16_t widthBytes);
  void fillPlane(uint8_t ramCmd, uint8_t fillByte, uint16_t height, uint16_t widthBytes);

  const EpdPins& pins() const { return _pins; }
  uint32_t spiHz() const { return _spiHz; }
  BusyPolarity busyPolarity() const { return _busy; }

 private:
  void tx(const uint8_t* d, size_t n);
  void sendPlane(uint8_t ramCmd, const uint8_t* plane, uint16_t height, uint16_t widthBytes, int mode);

  EpdPins _pins{-1, -1, -1, -1, -1, -1};
  BusyPolarity _busy = BusyPolarity::X3TwoPhase;
  uint32_t _spiHz = 0;
  spi_device_handle_t _dev = nullptr;
  uint8_t* _bounce = nullptr;  // DMA-capable staging buffer for plane bursts
};

}  // namespace freeink
