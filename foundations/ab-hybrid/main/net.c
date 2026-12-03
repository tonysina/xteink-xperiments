// WiFi STA + HTTP server (POST /image, GET /status). Credentials come from the build environment
// (X3_WIFI_SSID / X3_WIFI_PASS, default SSID "X3-Lab") via the generated wifi_config.h; never hardcoded.
#include <stdlib.h>
#include <string.h>

#include "esp_event.h"
#include "esp_http_server.h"
#include "esp_log.h"
#include "esp_netif.h"
#include "esp_wifi.h"
#ifdef X3_QEMU
#include "esp_eth.h"
#endif
#include "glue.h"
#include "metrics.h"
#include "nvs_flash.h"
#include "wifi_config.h"

static const char *TAG = "net";
// QEMU build: no WiFi code at all. Linking esp_wifi pulls in an ADC2 calibration constructor that hangs QEMU at boot.
#ifndef X3_QEMU
static bool s_wifi_on, s_ever_up, s_drop_bench;
static uint64_t s_sta_start_us, s_down_us;  // 0 = not waiting

static void on_event(void *arg, esp_event_base_t base, int32_t id, void *data) {
  if (base == WIFI_EVENT && (id == WIFI_EVENT_STA_START || id == WIFI_EVENT_STA_DISCONNECTED)) {
    if (id == WIFI_EVENT_STA_START) s_sta_start_us = plat_us();
    if (id == WIFI_EVENT_STA_DISCONNECTED) {
      ESP_LOGW(TAG, "disconnected, retrying");
      if (s_ever_up && !s_down_us) s_down_us = plat_us();  // first disconnect of an outage
    }
    esp_wifi_connect();
  } else if (base == IP_EVENT && id == IP_EVENT_STA_GOT_IP) {
    const ip_event_got_ip_t *e = data;
    ESP_LOGI(TAG, "got IP " IPSTR, IP2STR(&e->ip_info.ip));
    if (s_sta_start_us) metric("wifi_connect", (plat_us() - s_sta_start_us) / 1e3, "ms", ""), s_sta_start_us = 0;
    if (s_down_us) {
      metric("wifi_reconnect", (plat_us() - s_down_us) / 1e3, "ms", "");
      s_down_us = 0;
      if (s_drop_bench) s_drop_bench = false, bench_end("wifi-drop", NULL);
    }
    s_ever_up = true;
    metrics_mark(MARK_WIFI);
  }
}

const char *plat_wifi_drop(void) {
  if (!s_wifi_on) return "no-wifi";
  if (!s_ever_up || s_down_us) return "not-connected";
  s_drop_bench = true;
  s_down_us = plat_us();  // the outage starts now, not at the event
  return esp_wifi_disconnect() == ESP_OK ? NULL : (s_drop_bench = false, s_down_us = 0, "disconnect-failed");
}
#else
const char *plat_wifi_drop(void) { return "no-wifi-in-qemu"; }
#endif

static esp_err_t post_image(httpd_req_t *req) {
  const uint64_t t0 = plat_us();  // upload start: handler entry = headers parsed (esp_http_server cannot see the first byte)
  app_touch();
  if (app_image_check((long)req->content_len) != 200) {
    httpd_resp_send_err(req, HTTPD_400_BAD_REQUEST, "body must be 52272 bytes (792x528, 1 bpp)");
    return ESP_OK;
  }
  app_t *a = app_lock();
  // Rule: the body lands in the back buffer (no RAM for a third); a broken-off body marks it invalid (app_image_abort).
  uint8_t *dst = app_image_target(a);
  size_t got = 0;
  while (got < X3_FB_BYTES) {
    const int r = httpd_req_recv(req, (char *)dst + got, X3_FB_BYTES - got);
    if (r <= 0) {  // closed, error, or no data for recv_wait_timeout: a stalled client must not hold the app lock
      app_image_abort(a);
      app_unlock();
      return ESP_FAIL;  // closes the connection
    }
    got += r;
  }
  httpd_resp_sendstr(req, "ok\n");  // response first: the panel refresh is not part of `upload`
  metric("upload", (plat_us() - t0) / 1e3, "ms", "");
  app_image_commit(a);
  app_unlock();
  metrics_mark(MARK_HTTP);
  return ESP_OK;
}

static esp_err_t get_status(httpd_req_t *req) {
  const uint64_t t0 = plat_us();
  app_touch();
  app_metrics_t m;
  plat_metrics(&m);
  char json[640];
  app_status_json(app_lock(), &m, json, sizeof json);
  app_unlock();
  httpd_resp_set_type(req, "application/json");
  httpd_resp_sendstr(req, json);
  metric("http_latency", (plat_us() - t0) / 1e3, "ms", "");
  metrics_mark(MARK_HTTP);
  return ESP_OK;
}

static esp_err_t get_metrics(httpd_req_t *req) {
  enum { N = 8192 };
  char *json = malloc(N);
  if (!json) return httpd_resp_send_err(req, HTTPD_500_INTERNAL_SERVER_ERROR, "no memory");
  const int len = metrics_json(json, N);
  httpd_resp_set_type(req, "application/json");
  httpd_resp_send(req, json, len);
  free(json);
  return ESP_OK;
}

static void http_start(void) {
  httpd_config_t hc = HTTPD_DEFAULT_CONFIG();
  hc.stack_size = 6144;     // display refresh runs inside the handler
  hc.max_open_sockets = 4;  // parity: 4 sockets for the HTTP server
  hc.recv_wait_timeout = 3; // parity with the Rust build: drop an upload after 3 s with no data
  httpd_handle_t srv;
  ESP_ERROR_CHECK(httpd_start(&srv, &hc));
  const httpd_uri_t uris[] = {{.uri = "/image", .method = HTTP_POST, .handler = post_image},
                              {.uri = "/status", .method = HTTP_GET, .handler = get_status},
                              {.uri = "/metrics", .method = HTTP_GET, .handler = get_metrics}};
  for (size_t i = 0; i < sizeof uris / sizeof uris[0]; i++) httpd_register_uri_handler(srv, &uris[i]);
}

static void netif_base_init(void) {
  esp_err_t err = nvs_flash_init();
  if (err == ESP_ERR_NVS_NO_FREE_PAGES || err == ESP_ERR_NVS_NEW_VERSION_FOUND) {
    ESP_ERROR_CHECK(nvs_flash_erase());
    err = nvs_flash_init();
  }
  ESP_ERROR_CHECK(err);
  ESP_ERROR_CHECK(esp_netif_init());
  ESP_ERROR_CHECK(esp_event_loop_create_default());
}

#ifdef X3_QEMU
// QEMU only: Ethernet through QEMU's OpenCores MAC (-nic user,model=open_eth) so the HTTP server runs in QEMU.
static void on_eth_ip(void *arg, esp_event_base_t base, int32_t id, void *data) {  // no wifi_* metrics
  ESP_LOGI(TAG, "open_eth got IP " IPSTR, IP2STR(&((const ip_event_got_ip_t *)data)->ip_info.ip));
}

void net_start_eth(void) {
  netif_base_init();
  const esp_netif_config_t nc = ESP_NETIF_DEFAULT_ETH();
  esp_netif_t *netif = esp_netif_new(&nc);
  eth_mac_config_t mac_cfg = ETH_MAC_DEFAULT_CONFIG();
  eth_phy_config_t phy_cfg = ETH_PHY_DEFAULT_CONFIG();
  phy_cfg.autonego_timeout_ms = 100;
  esp_eth_config_t ec = ETH_DEFAULT_CONFIG(esp_eth_mac_new_openeth(&mac_cfg), esp_eth_phy_new_dp83848(&phy_cfg));
  esp_eth_handle_t eth;
  ESP_ERROR_CHECK(esp_eth_driver_install(&ec, &eth));
  ESP_ERROR_CHECK(esp_netif_attach(netif, esp_eth_new_netif_glue(eth)));
  esp_event_handler_register(IP_EVENT, IP_EVENT_ETH_GOT_IP, on_eth_ip, NULL);
  ESP_ERROR_CHECK(esp_eth_start(eth));
  http_start();
}
#endif

#ifndef X3_QEMU
void net_start(void) {
  netif_base_init();
  esp_netif_create_default_wifi_sta();
  const wifi_init_config_t cfg = WIFI_INIT_CONFIG_DEFAULT();
  ESP_ERROR_CHECK(esp_wifi_init(&cfg));
  esp_event_handler_register(WIFI_EVENT, ESP_EVENT_ANY_ID, on_event, NULL);
  esp_event_handler_register(IP_EVENT, IP_EVENT_STA_GOT_IP, on_event, NULL);
  wifi_config_t wc = {0};
  strlcpy((char *)wc.sta.ssid, X3_WIFI_SSID, sizeof wc.sta.ssid);
  strlcpy((char *)wc.sta.password, X3_WIFI_PASS, sizeof wc.sta.password);
  ESP_ERROR_CHECK(esp_wifi_set_mode(WIFI_MODE_STA));
  ESP_ERROR_CHECK(esp_wifi_set_config(WIFI_IF_STA, &wc));
  ESP_ERROR_CHECK(esp_wifi_start());
  s_wifi_on = true;
  ESP_LOGI(TAG, "WiFi STA connecting to \"%s\"", X3_WIFI_SSID);
  http_start();
}
#endif
