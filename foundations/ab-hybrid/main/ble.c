// NimBLE peripheral "X3-AB": standard Battery Service (0x180F / Battery Level 0x2A19, read) and one
// custom writable characteristic; text written to it (<= 200 bytes UTF-8) is drawn on screen.
#include <string.h>

#include "esp_log.h"
#include "glue.h"
#include "host/ble_hs.h"
#include "nimble/nimble_port.h"
#include "nimble/nimble_port_freertos.h"
#include "services/gap/ble_svc_gap.h"
#include "services/gatt/ble_svc_gatt.h"

static const char *TAG = "ble";
// Custom service 5a3e0001-..., text characteristic 5a3e0002-... (random base, this project only).
static const ble_uuid128_t SVC_UUID =
    BLE_UUID128_INIT(0x4b, 0x1c, 0x7e, 0x20, 0x9a, 0x43, 0x5d, 0x86, 0x0e, 0x41, 0xc2, 0x6f, 0x01, 0x00, 0x3e, 0x5a);
static const ble_uuid128_t TEXT_UUID =
    BLE_UUID128_INIT(0x4b, 0x1c, 0x7e, 0x20, 0x9a, 0x43, 0x5d, 0x86, 0x0e, 0x41, 0xc2, 0x6f, 0x02, 0x00, 0x3e, 0x5a);

static int battery_access(uint16_t conn, uint16_t attr, struct ble_gatt_access_ctxt *ctxt, void *arg) {
  const int soc = plat_battery_soc();
  const uint8_t v = soc < 0 ? 0 : soc > 100 ? 100 : (uint8_t)soc;
  return os_mbuf_append(ctxt->om, &v, 1) == 0 ? 0 : BLE_ATT_ERR_INSUFFICIENT_RES;
}

static int text_access(uint16_t conn, uint16_t attr, struct ble_gatt_access_ctxt *ctxt, void *arg) {
  if (ctxt->op != BLE_GATT_ACCESS_OP_WRITE_CHR) return BLE_ATT_ERR_UNLIKELY;
  char buf[APP_TEXT_MAX];
  uint16_t len = 0;
  if (OS_MBUF_PKTLEN(ctxt->om) > sizeof buf) return BLE_ATT_ERR_INVALID_ATTR_VALUE_LEN;
  if (ble_hs_mbuf_to_flat(ctxt->om, buf, sizeof buf, &len) != 0) return BLE_ATT_ERR_UNLIKELY;
  app_post_text(buf, len);  // drawn by the main task: a refresh takes ~1 s, too long for the host task
  return 0;
}

static const struct ble_gatt_svc_def s_svcs[] = {
    {.type = BLE_GATT_SVC_TYPE_PRIMARY,
     .uuid = BLE_UUID16_DECLARE(0x180F),
     .characteristics = (struct ble_gatt_chr_def[]){{.uuid = BLE_UUID16_DECLARE(0x2A19),
                                                     .access_cb = battery_access,
                                                     .flags = BLE_GATT_CHR_F_READ},
                                                    {0}}},
    {.type = BLE_GATT_SVC_TYPE_PRIMARY,
     .uuid = &SVC_UUID.u,
     .characteristics = (struct ble_gatt_chr_def[]){{.uuid = &TEXT_UUID.u,
                                                     .access_cb = text_access,
                                                     .flags = BLE_GATT_CHR_F_WRITE | BLE_GATT_CHR_F_WRITE_NO_RSP},
                                                    {0}}},
    {0},
};

static void advertise(void);

static int gap_event(struct ble_gap_event *ev, void *arg) {
  if (ev->type == BLE_GAP_EVENT_CONNECT) {
    ESP_LOGI(TAG, "connect status=%d", ev->connect.status);
    app_touch();
    if (ev->connect.status != 0) advertise();
  } else if (ev->type == BLE_GAP_EVENT_DISCONNECT || ev->type == BLE_GAP_EVENT_ADV_COMPLETE) {
    advertise();
  }
  return 0;
}

static void advertise(void) {
  uint8_t own;
  ble_hs_id_infer_auto(0, &own);
  const char *name = ble_svc_gap_device_name();
  struct ble_hs_adv_fields f = {.flags = BLE_HS_ADV_F_DISC_GEN | BLE_HS_ADV_F_BREDR_UNSUP,
                                .name = (const uint8_t *)name, .name_len = strlen(name), .name_is_complete = 1,
                                .uuids16 = (ble_uuid16_t[]){BLE_UUID16_INIT(0x180F)}, .num_uuids16 = 1,
                                .uuids16_is_complete = 1};
  ble_gap_adv_set_fields(&f);
  const struct ble_gap_adv_params adv = {.conn_mode = BLE_GAP_CONN_MODE_UND, .disc_mode = BLE_GAP_DISC_MODE_GEN};
  const int rc = ble_gap_adv_start(own, NULL, BLE_HS_FOREVER, &adv, gap_event, NULL);
  ESP_LOGI(TAG, "adv start rc=%d", rc);
}

static void on_sync(void) {
  advertise();
  metrics_mark(MARK_BLE);
}

static void host_task(void *p) {
  nimble_port_run();
  nimble_port_freertos_deinit();
}

void ble_start(void) {
  ESP_ERROR_CHECK(nimble_port_init());
  ble_svc_gap_init();
  ble_svc_gatt_init();
  ESP_ERROR_CHECK(ble_gatts_count_cfg(s_svcs));
  ESP_ERROR_CHECK(ble_gatts_add_svcs(s_svcs));
  ble_svc_gap_device_name_set("X3-AB");
  ble_hs_cfg.sync_cb = on_sync;
  nimble_port_freertos_init(host_task);
}
