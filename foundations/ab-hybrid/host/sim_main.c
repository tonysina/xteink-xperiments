// Host simulator: the whole app on macOS. HTTP on a real localhost port (POST /image, GET /status),
// stdin commands for buttons and BLE text, fake sensors, frames saved to sim-out/ as PBM.
//   ./build/sim [port]        stdin: "btn confirm|back|left|right|power", "ble <text>" ("\n" = newline),
//                             "bench render N|wifi-drop|idle|snapshot", "quit". Metrics: @M lines, GET /metrics.
// Env: SIM_IDLE_MS overrides the 5 min idle-sleep timeout (for tests).
#include <arpa/inet.h>
#include <errno.h>
#include <math.h>
#include <netinet/in.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <unistd.h>

#include "app.h"
#include "metrics.h"

extern const char *sim_label;
extern bool sim_idle_bench;
static app_t s_app;
static app_metrics_t s_m;  // fake sensors; heap fields stay 0 (no ESP heap on the host)
static uint32_t s_boot, s_last;
static bool s_first_http = true;

static void metrics(app_metrics_t *m) {
  *m = s_m;
  m->uptime_ms = plat_ms() - s_boot;
  m->battery_soc = 87;
  m->battery_ma = -120;
  m->temp_c = 23.25f;
}

static void reply(int c, int code, const char *type, const char *body) {
  char h[256];
  const int n = snprintf(h, sizeof h, "HTTP/1.1 %d %s\r\nContent-Type: %s\r\nContent-Length: %zu\r\nConnection: close\r\n\r\n",
                         code, code == 200 ? "OK" : code == 400 ? "Bad Request" : "Not Found", type, strlen(body));
  (void)!write(c, h, n);
  (void)!write(c, body, strlen(body));
}

static void http(int c) {
  char buf[4096];
  size_t got = 0;
  char *end = NULL;
  while (!end && got < sizeof buf - 1) {  // read the request head
    const ssize_t r = read(c, buf + got, sizeof buf - 1 - got);
    if (r <= 0) return;
    got += r;
    buf[got] = 0;
    end = strstr(buf, "\r\n\r\n");
  }
  if (!end) return reply(c, 400, "text/plain", "header too large\n");
  long len = -1;  // no Content-Length (e.g. chunked) -> rejected as a wrong size
  for (char *l = strstr(buf, "\r\n"); l && l < end; l = strstr(l + 2, "\r\n"))
    if (!strncasecmp(l + 2, "Content-Length:", 15)) len = strtol(l + 17, NULL, 10);
  const uint64_t received = plat_us();  // handler entry = headers parsed (as ESP-IDF: the first byte is not visible)
  const char *body = end + 4;
  const size_t have = got - (size_t)(body - buf);
  s_last = plat_ms();
  if (!strncmp(buf, "POST /image ", 12)) {
    if (app_image_check(len) != 200) return reply(c, 400, "text/plain", "body must be 52272 bytes (792x528, 1 bpp)\n");
    uint8_t *dst = app_image_target(&s_app);
    size_t n = have < X3_FB_BYTES ? have : X3_FB_BYTES;
    memcpy(dst, body, n);
    while (n < X3_FB_BYTES) {
      const ssize_t r = read(c, dst + n, X3_FB_BYTES - n);
      if (r <= 0) return app_image_abort(&s_app);  // client went away: the back buffer is partial
      n += r;
    }
    sim_label = "http-image";
    reply(c, 200, "text/plain", "ok\n");  // response first: the panel refresh is not part of `upload`
    metric("upload", (plat_us() - received) / 1e3, "ms", "");
    app_image_commit(&s_app);
  } else if (!strncmp(buf, "GET /status ", 12)) {
    app_metrics_t m;
    metrics(&m);
    char json[640];
    app_status_json(&s_app, &m, json, sizeof json);
    reply(c, 200, "application/json", json);
    metric("http_latency", (plat_us() - received) / 1e3, "ms", "");
  } else if (!strncmp(buf, "GET /metrics ", 13)) {
    static char json[8192];
    metrics_json(json, sizeof json);
    reply(c, 200, "application/json", json);
  } else {
    return reply(c, 404, "text/plain", "not found\n");
  }
  if (s_first_http) s_first_http = false, printf("[metric] first http request at %u ms\n", plat_ms() - s_boot);
}

static bool command(char *line) {
  line[strcspn(line, "\r\n")] = 0;
  s_last = plat_ms();
  static const char *names[] = {"back", "confirm", "left", "right"};
  if (!strncmp(line, "btn ", 4)) {
    if (!strcmp(line + 4, "power")) return printf("[sim] power button -> deep sleep\n"), false;
    for (int b = 0; b < 4; b++)
      if (!strcmp(line + 4, names[b])) {
        char label[32];
        snprintf(label, sizeof label, "btn-%s", names[b]);
        sim_label = label;
        app_button(&s_app, b);
        sim_label = "frame";
        return true;
      }
    printf("unknown button: %s\n", line + 4);
  } else if (!strncmp(line, "ble ", 4)) {
    char t[512];
    size_t n = 0;
    for (const char *p = line + 4; *p && n < sizeof t; p++) t[n++] = (p[0] == '\\' && p[1] == 'n') ? (p++, '\n') : *p;
    if (n > APP_TEXT_MAX) {
      printf("[ble] write rejected: %zu > %d bytes\n", n, APP_TEXT_MAX);
      return true;
    }
    sim_label = "ble-text";
    const uint64_t t0 = plat_us();
    app_draw_text(app_image_target(&s_app), t, n);
    metric("ble_write", (plat_us() - t0) / 1e3, "ms", "");
    app_image_commit(&s_app);
  } else if (!strncmp(line, "bench ", 6)) {
    sim_label = "bench";
    bench_command(line, &s_app);
    sim_label = "frame";
    if (sim_idle_bench) s_last = plat_ms();  // bench idle: the idle timer starts now
  } else if (!strcmp(line, "quit")) {
    return false;
  } else if (*line) {
    printf("commands: btn confirm|back|left|right|power, ble <text>, bench render N|idle|snapshot, quit\n");
  }
  return true;
}

int main(int argc, char **argv) {
  const int port = argc > 1 ? atoi(argv[1]) : 8080;
  const uint32_t idle_ms = getenv("SIM_IDLE_MS") ? (uint32_t)atol(getenv("SIM_IDLE_MS")) : APP_IDLE_SLEEP_MS;
  setvbuf(stdout, NULL, _IOLBF, 0);
  mkdir("sim-out", 0755);
  s_boot = plat_ms();
  metrics_init("sim", s_boot);
  sim_label = "splash";
  if (!app_init(&s_app, "X3 bake-off AB", x3_display_begin(), 0)) return 1;
  s_m.boot_to_first_frame_ms = plat_ms() - s_boot;
  printf("[metric] boot to first frame %u ms (host)\n", (unsigned)s_m.boot_to_first_frame_ms);

  const int s = socket(AF_INET, SOCK_STREAM, 0);
  setsockopt(s, SOL_SOCKET, SO_REUSEADDR, &(int){1}, sizeof(int));
  struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(port), .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
  if (bind(s, (struct sockaddr *)&a, sizeof a) || listen(s, 4)) return perror("bind"), 1;
  printf("[sim] http://127.0.0.1:%d  (POST /image, GET /status)\n", port);

  s_last = plat_ms();
  struct pollfd fds[2] = {{.fd = s, .events = POLLIN}, {.fd = 0, .events = POLLIN}};
  char line[1024];
  for (;;) {
    if (poll(fds, 2, 100) < 0 && errno != EINTR) break;
    if (fds[0].revents & POLLIN) {
      const int c = accept(s, NULL, NULL);
      if (c >= 0) http(c), close(c);
    }
    if (fds[1].revents & (POLLIN | POLLHUP)) {
      if (!fgets(line, sizeof line, stdin)) fds[1].fd = -1;  // stdin closed: keep serving HTTP
      else if (!command(line)) break;
    }
    if (plat_ms() - s_last > idle_ms) {
      printf("[sim] idle %u ms -> deep sleep\n", (unsigned)idle_ms);
      metric("idle_to_sleep", plat_ms() - s_last, "ms", "");
      if (sim_idle_bench) bench_end("idle", NULL);
      break;
    }
  }
  x3_display_sleep();
  close(s);
  app_free(&s_app);
  return 0;
}
