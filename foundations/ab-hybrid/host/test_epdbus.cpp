// Byte-stream test of the native EpdBus (components/freeink-x3/native/EpdBus.cpp): the vendored freeink X3
// drivers and EpdBus run against a recording fake of the ESP-IDF calls (idf_fake/), which logs every GPIO
// write, SPI byte (with the DC and CS levels at that moment), delay and BUSY read.
// 1. The recording, decoded to the fidelity line format, must equal c-rust-esphal/fidelity/expected/*.txt
//    byte for byte (recorded from the unmodified freeink drivers at the bus API level).
// 2. The pin-level framing must follow freeink's own bus/EpdBus.cpp @57cd928 (rules below).
// Run from foundations/ab-hybrid (make -C host test).
#include <assert.h>
#include <stdio.h>
#include <string.h>

#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include "../components/freeink-x3/vendor/FreeInkDisplay/src/driver/Uc8253X3Driver.h"
#include "../components/freeink-x3/vendor/FreeInkDisplay/src/driver/Uc8279Driver.h"
#include "board.h"
#include "bus/EpdBus.h"

using namespace freeink;

// ---- recording fake ----
struct Ev {
  char k;      // G gpio write, S spi byte, T delay, R busy read, M scenario marker
  int pin, v;  // G: pin/level; S: byte; T: ms; R: level read
  int dc, cs;  // S: DC and CS levels when the byte went out
  std::string text;
};
static std::vector<Ev> evs;
static int lvl[64];
static int64_t now_us;
static int busyLowLeft;  // BUSY model: LOW for kBusyPolls reads after each command byte, then HIGH (ready)
static const int kBusyPolls = 3;
static bool acquired;
static int failures;

#define CHECK(c, ...)                                     \
  do {                                                    \
    if (!(c)) {                                           \
      failures++;                                         \
      printf("FAIL %s:%d: %s: ", __FILE__, __LINE__, #c); \
      printf(__VA_ARGS__);                                \
      printf("\n");                                       \
    }                                                     \
  } while (0)

esp_err_t gpio_config(const gpio_config_t*) { return ESP_OK; }
esp_err_t gpio_hold_dis(gpio_num_t) { return ESP_OK; }
esp_err_t gpio_set_level(gpio_num_t pin, uint32_t v) {
  lvl[pin] = (int)v;
  evs.push_back({'G', pin, (int)v, 0, 0, ""});
  return ESP_OK;
}
int gpio_get_level(gpio_num_t pin) {
  assert(pin == PIN_EPD_BUSY);
  const int v = busyLowLeft > 0 ? (busyLowLeft--, 0) : 1;
  evs.push_back({'R', pin, v, 0, 0, ""});
  return v;
}
void vTaskDelay(TickType_t t) {
  now_us += (int64_t)t * 1000;
  evs.push_back({'T', 0, (int)t, 0, 0, ""});
}
int64_t esp_timer_get_time() { return now_us; }
static struct fake_spi_dev {
} dev;
esp_err_t spi_bus_initialize(spi_host_device_t, const spi_bus_config_t*, int) { return ESP_OK; }
esp_err_t spi_bus_add_device(spi_host_device_t, const spi_device_interface_config_t* c, spi_device_handle_t* h) {
  assert(c->spics_io_num == -1 && c->mode == 0);  // CS is a plain GPIO: the fake sees every edge
  *h = &dev;
  return ESP_OK;
}
esp_err_t spi_device_acquire_bus(spi_device_handle_t, TickType_t) {
  CHECK(!acquired, "nested bus acquire");
  acquired = true;
  return ESP_OK;
}
void spi_device_release_bus(spi_device_handle_t) {
  CHECK(acquired, "release without acquire");
  acquired = false;
}
esp_err_t spi_device_polling_transmit(spi_device_handle_t, spi_transaction_t* t) {
  CHECK(acquired && t->length % 8 == 0 && t->length, "bad SPI transaction (len %zu bits)", t->length);
  const int dc = lvl[PIN_EPD_DC], cs = lvl[PIN_EPD_CS];
  CHECK(cs == 0, "SPI byte sent with CS high");
  for (size_t i = 0; i < t->length / 8; i++) {
    const uint8_t b = ((const uint8_t*)t->tx_buffer)[i];
    evs.push_back({'S', 0, b, dc, cs, ""});
    if (!dc) busyLowLeft = kBusyPolls;
  }
  return ESP_OK;
}

static void reset_fake() {
  evs.clear();
  memset(lvl, 0, sizeof lvl);
  now_us = 0;
  busyLowLeft = 0;
}
static void mark(const char* m) { evs.push_back({'M', 0, 0, 0, 0, m}); }

// ---- decode the recording to the fidelity line format (c-rust-esphal/fidelity/main.cpp) ----
// C xx per command byte (DC low); D bytes merged until the next line; RESET on the RST falling edge, with the
// reset's own delays folded in; W when a run of BUSY reads ends HIGH after LOW (the wait's 1 ms poll delays
// folded in); any other delay is a driver delay() and prints as DELAY n.
static std::vector<std::string> decode() {
  std::vector<std::string> out;
  std::vector<uint8_t> pending;
  char h[8];
  auto flush = [&] {
    if (pending.empty()) return;
    std::string s = "D";
    if (pending.size() <= 64) {
      for (uint8_t b : pending) snprintf(h, sizeof h, " %02x", b), s += h;
    } else {
      uint32_t f = 2166136261u;
      for (uint8_t b : pending) f = (f ^ b) * 16777619u;
      char t[48];
      snprintf(t, sizeof t, " n=%zu fnv=%08x", pending.size(), f);
      s += t;
    }
    pending.clear();
    out.push_back(s);
  };
  auto line = [&](const std::string& l) { flush(), out.push_back(l); };
  bool inReset = false, sawLow = false;
  for (size_t i = 0; i < evs.size(); i++) {
    const Ev& e = evs[i];
    if (e.k != 'T' && e.k != 'G') inReset = false;
    if (e.k != 'R' && e.k != 'T') sawLow = false;
    switch (e.k) {
      case 'M': line(e.text); break;
      case 'G':
        if (e.pin == PIN_EPD_RST) {
          if (!inReset) line("RESET");
          inReset = true;
        }
        break;
      case 'S':
        if (e.dc) {
          pending.push_back((uint8_t)e.v);
        } else {
          snprintf(h, sizeof h, "C %02x", e.v);
          line(h);
        }
        break;
      case 'R':
        if (!e.v) sawLow = true;
        else if (sawLow) line("W"), sawLow = false;
        break;
      case 'T': {
        size_t j = i + 1;
        while (j < evs.size() && evs[j].k == 'T') j++;
        const bool waitPoll = j < evs.size() && evs[j].k == 'R';
        if (!inReset && !waitPoll) line("DELAY " + std::to_string(e.v));
        break;
      }
    }
  }
  flush();
  return out;
}

// Compact pin-level trace of events [from, end): cs0/cs1, dc0/dc1, rst0/rst1, d<ms>, b<busy level>, and SPI bytes
// as x<hex>; consecutive bytes are joined, so "x12,34" is two bytes with no pin change between them.
static std::string trace(size_t from) {
  std::string s;
  char h[16];
  for (size_t i = from; i < evs.size(); i++) {
    const Ev& e = evs[i];
    if (e.k == 'S') {
      snprintf(h, sizeof h, i > from && evs[i - 1].k == 'S' ? ",%02x" : " x%02x", e.v);
      s += h;
      continue;
    }
    if (e.k == 'G') {
      const char* n = e.pin == PIN_EPD_CS ? "cs" : e.pin == PIN_EPD_DC ? "dc" : e.pin == PIN_EPD_RST ? "rst" : "?";
      snprintf(h, sizeof h, " %s%d", n, e.v);
    } else if (e.k == 'T') {
      snprintf(h, sizeof h, " d%d", e.v);
    } else if (e.k == 'R') {
      snprintf(h, sizeof h, " b%d", e.v);
    } else {
      continue;
    }
    s += h;
  }
  return s.empty() ? s : s.substr(1);
}

static void beginBus(EpdBus& bus, PanelDriver& d) {
  bus.begin({PIN_EPD_SCLK, PIN_EPD_MOSI, PIN_EPD_CS, PIN_EPD_DC, PIN_EPD_RST, PIN_EPD_BUSY}, d.spiHz(),
            d.busyPolarity(), d.spiMiso(), d.coCs());
}

// ---- 1. the fidelity scenario, both panels ----
static void scenario(const char* name, PanelDriver& d) {
  static uint8_t a[52272], b[52272];
  for (uint32_t i = 0; i < sizeof a; i++) a[i] = (uint8_t)(i * 7), b[i] = (uint8_t)(~a[i] ^ (i >> 8));
  reset_fake();
  EpdBus bus;
  beginBus(bus, d);
  mark("# init"), d.begin(bus);
  mark("# full"), d.display(bus, a, nullptr, RefreshMode::Full, false);
  mark("# full"), d.display(bus, a, nullptr, RefreshMode::Full, false);
  mark("# fast"), d.display(bus, b, nullptr, RefreshMode::Fast, false);
  mark("# sleep"), d.deepSleep(bus);
  CHECK(!acquired, "%s: SPI bus still held at the end", name);

  const std::vector<std::string> got = decode();
  std::ifstream f(std::string("../c-rust-esphal/fidelity/expected/") + name + ".txt");
  CHECK(f.good(), "cannot open expected/%s.txt", name);
  std::vector<std::string> want;
  for (std::string l; std::getline(f, l);) want.push_back(l);
  size_t i = 0;
  while (i < got.size() && i < want.size() && got[i] == want[i]) i++;
  CHECK(i == got.size() && i == want.size(), "%s: stream differs at line %zu: got '%s', want '%s'", name, i + 1,
        i < got.size() ? got[i].c_str() : "<end>", i < want.size() ? want[i].c_str() : "<end>");
  size_t waits = 0;
  for (auto& l : got) waits += l == "W";
  printf("epdbus %s: %zu lines match expected/%s.txt (%zu BUSY waits)\n", name, got.size(), name, waits);
}

// ---- 2. framing rules from freeink libs/display/FreeInkDisplay/src/bus/EpdBus.cpp @57cd928 ----
static void framing() {
  reset_fake();
  EpdBus bus;
  beginBus(bus, uc8253X3Driver());
  size_t m = 0;
  auto expect = [&](const char* what, const std::string& want) {
    const std::string got = trace(m);
    CHECK(got == want, "%s:\n  got  %s\n  want %s", what, got.c_str(), want.c_str());
    CHECK(!acquired, "%s: SPI bus still held", what);
    m = evs.size();
  };
  // begin, EpdBus.cpp:198-199: CS and DC end HIGH before any transfer.
  expect("begin", "cs1 dc1");
  // reset, EpdBus.cpp:221-229: RST HIGH, 10 ms, LOW, 10 ms, HIGH, 10 ms, then the extra settle.
  bus.reset(50);
  expect("reset(50)", "rst1 d10 rst0 d10 rst1 d60");
  bus.reset();
  expect("reset()", "rst1 d10 rst0 d10 rst1 d10");
  // cmd, EpdBus.cpp:243-248: DC LOW before CS LOW, one byte, CS HIGH (Transaction::end, :111); DC stays LOW.
  bus.cmd(0x12);
  expect("cmd", "dc0 cs0 x12 cs1");
  // data(byte), EpdBus.cpp:250-255 and data(buf), :257-262: DC HIGH before CS LOW, bytes, CS HIGH.
  bus.data(0xab);
  expect("data(1)", "dc1 cs0 xab cs1");
  const uint8_t d3[3] = {1, 2, 3};
  bus.data(d3, 3);
  expect("data(3)", "dc1 cs0 x01,02,03 cs1");
  // cmdData, EpdBus.cpp:264-273: one frame: CS LOW, DC LOW, command, DC HIGH, data, CS HIGH; no data phase when
  // len is 0 or d is null. cmdData2, :275-278, is cmdData with two bytes.
  bus.cmdData(0x50, d3, 3);
  expect("cmdData", "cs0 dc0 x50 dc1 x01,02,03 cs1");
  bus.cmdData(0x50, nullptr, 3);
  expect("cmdData(null)", "cs0 dc0 x50 cs1");
  bus.cmdData2(0x61, 0x03, 0x18);
  expect("cmdData2", "cs0 dc0 x61 dc1 x03,18 cs1");
  // beginTxn + writeBytes + end, EpdBus.cpp:234-241, :130-133, :107-115: CS LOW once; DC HIGH before each
  // writeBytes; CS HIGH at end(), and only once (a second end() or the destructor does nothing).
  {
    auto t = bus.beginTxn();
    t.writeBytes(d3, 2);
    t.writeBytes(d3 + 2, 1);
    t.end();
    t.end();
  }
  expect("beginTxn", "cs0 dc1 x01,02 dc1 x03 cs1");
  // sendPlaneFlipped, EpdBus.cpp:477-483: the command in its own CS pulse, then the whole plane rows
  // bottom-first in ONE CS-low burst with DC HIGH. (freeink sets DC before each row; the native bus sets it
  // once: same pin level for every byte.) 3 rows x 2 bytes here.
  const uint8_t p[6] = {0x10, 0x11, 0x20, 0x21, 0x30, 0x31};
  bus.sendPlaneFlipped(0x10, p, 3, 2);
  expect("sendPlaneFlipped", "dc0 cs0 x10 cs1 cs0 dc1 x30,31,20,21,10,11 cs1");
  // sendPlaneFlippedInverted, EpdBus.cpp:485-505: same framing, bytes complemented.
  bus.sendPlaneFlippedInverted(0x13, p, 3, 2);
  expect("sendPlaneFlippedInverted", "dc0 cs0 x13 cs1 cs0 dc1 xcf,ce,df,de,ef,ee cs1");
  // fillPlane, EpdBus.cpp:507-522: same framing, height*widthBytes copies of fillByte.
  bus.fillPlane(0x10, 0xff, 2, 3);
  expect("fillPlane", "dc0 cs0 x10 cs1 cs0 dc1 xff,ff,ff,ff,ff,ff cs1");
  // Full-size plane (528 rows x 99 bytes) spans many SPI transactions but stays one CS-low burst.
  static uint8_t big[52272];
  for (size_t i = 0; i < sizeof big; i++) big[i] = (uint8_t)(i * 13);
  bus.sendPlaneFlipped(0x10, big, 528, 99);
  {
    size_t cs = 0, n = 0, ok = 1;
    for (size_t i = m; i < evs.size(); i++) {
      if (evs[i].k == 'G' && evs[i].pin == PIN_EPD_CS) cs++;
      if (evs[i].k == 'S' && evs[i].dc && n < sizeof big) {
        ok &= evs[i].v == big[(527 - n / 99) * 99 + n % 99];
        n++;
      }
    }
    CHECK(cs == 4 && n == sizeof big && ok, "full plane: %zu CS edges, %zu bytes, order ok=%zu", cs, n, ok);
    m = evs.size();
  }
  // waitBusy X3TwoPhase, EpdBus.cpp:363-385: poll every 1 ms for the LOW edge (<= 1 s), then poll every 1 ms until
  // HIGH (<= 30 s). freeink reads BUSY once more between the loops (:368, "b0 b0 b1" here, no delay); the native
  // bus enters the HIGH loop directly. Both return on the first HIGH after LOW, so the wire behavior is the same.
  busyLowLeft = 2;
  bus.waitBusy();
  expect("waitBusy (busy LOW 2 reads)", "b0 b0 d1 b1");
  // No LOW edge within 1 s: the command never asserted BUSY, return without waiting for HIGH (:364-368, :385).
  const int64_t t0 = now_us;
  bus.waitBusy();
  const std::string t = trace(m);
  CHECK(now_us - t0 >= 1000000 && now_us - t0 <= 1002000 && t.find("b0") == std::string::npos,
        "waitBusy without LOW edge: waited %lld us", (long long)(now_us - t0));
  m = evs.size();
  // waitRefreshComplete: freeink (:392-475) waits on a BUSY edge ISR; the native bus polls like waitBusy. Same
  // pin levels when BUSY is already LOW, which is how the X3 drivers call it (after their own assert poll).
  busyLowLeft = 1;
  bus.waitRefreshComplete();
  expect("waitRefreshComplete", "b0 b1");  // freeink :447 then :466 read the same two levels
  // isBusy, EpdBus.h:172-175: LOW reports busy.
  busyLowLeft = 1;
  CHECK(bus.isBusy() && !bus.isBusy(), "isBusy polarity");
  printf("epdbus framing: %s\n", failures ? "FAILED" : "all rules hold");
}

int main() {
  scenario("uc8253", uc8253X3Driver());
  scenario("uc8279", uc8279Driver());
  framing();
  if (failures) {
    printf("test_epdbus: %d failures\n", failures);
    return 1;
  }
  puts("test_epdbus OK");
  return 0;
}
