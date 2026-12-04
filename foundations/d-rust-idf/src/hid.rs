//! BLE HID keyboard (HID over GATT) next to the X3-R text service, in the same NimBLE host.
//! esp-idf-svc's `gatt_services!` has no descriptors and no notify, so this module builds its
//! services and sends reports with raw NimBLE calls. Just Works pairing, bonds kept in NVS.
use core::ffi::{c_int, c_void};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};

use esp_idf_svc::ble::gap::GapEvent;
use esp_idf_svc::ble::gatt::server::GattsEvent;
use esp_idf_svc::ble::BleUuid;
use esp_idf_svc::sys::*;

use x3_core::app::Button;

pub const APPEARANCE_KEYBOARD: u16 = 0x03C1;

const NONE: u16 = u16::MAX;
static CONN: AtomicU16 = AtomicU16::new(NONE);
static ENCRYPTED: AtomicBool = AtomicBool::new(false);
static SUBSCRIBED: AtomicBool = AtomicBool::new(false);
static REPORT_HANDLE: AtomicU16 = AtomicU16::new(0);

static HID: BleUuid = BleUuid::uuid16(0x1812);
static HID_INFO: BleUuid = BleUuid::uuid16(0x2A4A);
static REPORT_MAP: BleUuid = BleUuid::uuid16(0x2A4B);
static CONTROL_POINT: BleUuid = BleUuid::uuid16(0x2A4C);
static REPORT: BleUuid = BleUuid::uuid16(0x2A4D);
static REPORT_REF: BleUuid = BleUuid::uuid16(0x2908);
static DIS: BleUuid = BleUuid::uuid16(0x180A);
static PNP_ID: BleUuid = BleUuid::uuid16(0x2A50);
static BATTERY: BleUuid = BleUuid::uuid16(0x180F);
static BATTERY_LEVEL: BleUuid = BleUuid::uuid16(0x2A19);

/// Boot-keyboard layout without the LED output report: modifiers, reserved, six key codes.
static KEYBOARD_MAP: [u8; 45] = [
    0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, // Usage Page (Generic Desktop), Usage (Keyboard), Collection (Application)
    0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x08, 0x81, 0x02, // modifiers
    0x95, 0x01, 0x75, 0x08, 0x81, 0x01, // reserved byte
    0x95, 0x06, 0x75, 0x08, 0x15, 0x00, 0x25, 0x65, 0x05, 0x07, 0x19, 0x00, 0x29, 0x65, 0x81, 0x00, // keys
    0xC0, // End Collection
];
static HID_INFO_VALUE: [u8; 4] = [0x11, 0x01, 0x00, 0x02]; // HID 1.11, no country, normally connectable
static REPORT_REF_VALUE: [u8; 2] = [0, 1]; // report ID 0, input
static PNP_ID_VALUE: [u8; 7] = [0x02, 0x3A, 0x30, 0x01, 0x40, 0x00, 0x01]; // USB VID 0x303A (Espressif), PID 0x4001
static BATTERY_VALUE: [u8; 1] = [100];
static EMPTY_REPORT: [u8; 8] = [0; 8];

const KEY_RIGHT: u8 = 0x4F;
const KEY_LEFT: u8 = 0x50;

/// The text service table followed by the HID, Device Information and Battery services.
/// Leaked: NimBLE keeps pointers into it for the life of the host.
pub fn services(text: &[ble_gatt_svc_def]) -> &'static [ble_gatt_svc_def] {
    let enc = BLE_GATT_CHR_F_READ | BLE_GATT_CHR_F_READ_ENC;
    let report_dsc = leak(vec![
        ble_gatt_dsc_def {
            uuid: REPORT_REF.as_ptr(),
            att_flags: (BLE_ATT_F_READ | BLE_ATT_F_READ_ENC) as u8,
            access_cb: Some(access),
            arg: value(&REPORT_REF_VALUE),
            ..Default::default()
        },
        Default::default(),
    ]);
    let hid = leak(vec![
        chr(&HID_INFO, enc, value(&HID_INFO_VALUE)),
        chr(&REPORT_MAP, enc, value(&KEYBOARD_MAP)),
        chr(&CONTROL_POINT, BLE_GATT_CHR_F_WRITE_NO_RSP | BLE_GATT_CHR_F_WRITE_ENC, core::ptr::null_mut()),
        ble_gatt_chr_def {
            descriptors: report_dsc.as_ptr() as *mut _,
            val_handle: REPORT_HANDLE.as_ptr(),
            ..chr(&REPORT, enc | BLE_GATT_CHR_F_NOTIFY, value(&EMPTY_REPORT))
        },
        Default::default(),
    ]);
    let dis = leak(vec![chr(&PNP_ID, BLE_GATT_CHR_F_READ, value(&PNP_ID_VALUE)), Default::default()]);
    let battery = leak(vec![
        chr(&BATTERY_LEVEL, BLE_GATT_CHR_F_READ | BLE_GATT_CHR_F_NOTIFY, value(&BATTERY_VALUE)),
        Default::default(),
    ]);
    let mut all: Vec<ble_gatt_svc_def> = text.iter().copied().take_while(|s| s.type_ != 0).collect();
    for (uuid, chrs) in [(&HID, hid), (&DIS, dis), (&BATTERY, battery)] {
        all.push(ble_gatt_svc_def {
            type_: BLE_GATT_SVC_TYPE_PRIMARY as u8,
            uuid: uuid.as_ptr(),
            characteristics: chrs.as_ptr(),
            ..Default::default()
        });
    }
    all.push(Default::default());
    leak(all)
}

/// Before `BleDriver::start`: bonding with Just Works.
pub fn init() {
    unsafe {
        let cfg = &mut *core::ptr::addr_of_mut!(ble_hs_cfg);
        cfg.sm_io_cap = BLE_HS_IO_NO_INPUT_OUTPUT as u8;
        cfg.set_sm_bonding(1);
        cfg.set_sm_sc(1);
        cfg.sm_our_key_dist = (BLE_SM_PAIR_KEY_DIST_ENC | BLE_SM_PAIR_KEY_DIST_ID) as u8;
        cfg.sm_their_key_dist = (BLE_SM_PAIR_KEY_DIST_ENC | BLE_SM_PAIR_KEY_DIST_ID) as u8;
        // NimBLE's privacy init calls ble_store_config_init at host start; it loads bonds from NVS (sdkconfig.caps).
        cfg.store_status_cb = Some(ble_store_util_status_rr);
    }
}

pub fn on_gap(event: &GapEvent) {
    match *event {
        GapEvent::Connect { conn_handle, status: Ok(()) } => CONN.store(conn_handle, Ordering::Relaxed),
        GapEvent::Disconnect { .. } => {
            CONN.store(NONE, Ordering::Relaxed);
            ENCRYPTED.store(false, Ordering::Relaxed);
            SUBSCRIBED.store(false, Ordering::Relaxed);
        }
        GapEvent::EncChange { conn_handle, ref status } => {
            ENCRYPTED.store(status.is_ok(), Ordering::Relaxed);
            println!("[hid] encryption {} bonded={}", status.is_ok(), bonded(conn_handle));
        }
        _ => {}
    }
}

/// A bonded host that lost its keys pairs again: drop the old bond and let it.
pub fn repeat_pairing(conn_handle: u16) -> i32 {
    let mut desc = ble_gap_conn_desc::default();
    unsafe {
        if ble_gap_conn_find(conn_handle, &mut desc) == 0 {
            ble_store_util_delete_peer(&desc.peer_id_addr);
        }
    }
    println!("[hid] repeat pairing: old bond deleted");
    BLE_GAP_REPEAT_PAIRING_RETRY as i32
}

pub fn on_gatts(event: &GattsEvent) {
    if let GattsEvent::SubscriptionChanged { attr_handle, cur_notify, .. } = *event {
        if attr_handle == REPORT_HANDLE.load(Ordering::Relaxed) {
            SUBSCRIBED.store(cur_notify, Ordering::Relaxed);
            println!("[hid] input report notify={cur_notify}");
        }
    }
}

/// Left/Right as arrow keys while a host is subscribed; false = the button keeps its usual action.
pub fn send(button: Button) -> bool {
    let key = match button {
        Button::Left => KEY_LEFT,
        Button::Right => KEY_RIGHT,
        _ => return false,
    };
    let conn = CONN.load(Ordering::Relaxed);
    if conn == NONE || !SUBSCRIBED.load(Ordering::Relaxed) {
        return false;
    }
    let handle = REPORT_HANDLE.load(Ordering::Relaxed);
    let ok = [[0, 0, key, 0, 0, 0, 0, 0], EMPTY_REPORT]
        .iter()
        .all(|report| unsafe {
            let om = ble_hs_mbuf_from_flat(report.as_ptr() as *const c_void, report.len() as u16);
            !om.is_null() && ble_gatts_notify_custom(conn, handle, om) == 0
        });
    println!("[hid] key 0x{key:02x} sent={ok}");
    true
}

/// `bench hid`: connection, bond and subscription state. Ok once a host is subscribed to key reports.
pub fn bench() -> String {
    let conn = CONN.load(Ordering::Relaxed);
    let connected = conn != NONE;
    let encrypted = ENCRYPTED.load(Ordering::Relaxed);
    let subscribed = SUBSCRIBED.load(Ordering::Relaxed);
    let bonded = connected && bonded(conn);
    let mut stored = 0;
    unsafe { ble_store_util_count(BLE_STORE_OBJ_TYPE_OUR_SEC as c_int, &mut stored) };
    println!("[hid] connected={connected} encrypted={encrypted} bonded={bonded} subscribed={subscribed} stored_bonds={stored}");
    match (connected, subscribed) {
        (false, _) => "fail not-connected".into(),
        (true, false) => "fail not-subscribed".into(),
        _ => "ok".into(),
    }
}

/// `bench hid-clear`: erase NimBLE's bond namespace in NVS (only that one), then restart.
/// A stale entry from older firmware (size mismatch) stops NimBLE loading any bond.
pub fn clear_bonds() -> String {
    let mut handle = 0;
    let rc = unsafe {
        let rc = esp_idf_svc::sys::nvs_open(c"nimble_bond".as_ptr(), esp_idf_svc::sys::nvs_open_mode_t_NVS_READWRITE, &mut handle);
        if rc != 0 {
            rc
        } else {
            let rc = esp_idf_svc::sys::nvs_erase_all(handle);
            let rc = if rc == 0 { esp_idf_svc::sys::nvs_commit(handle) } else { rc };
            esp_idf_svc::sys::nvs_close(handle);
            rc
        }
    };
    if rc != 0 {
        return format!("fail nvs {rc}");
    }
    println!("[hid] bonds erased; restarting");
    println!("@B end hid-clear ok");
    unsafe { esp_idf_svc::sys::esp_restart() }
}

fn bonded(conn_handle: u16) -> bool {
    let mut desc = ble_gap_conn_desc::default();
    unsafe { ble_gap_conn_find(conn_handle, &mut desc) == 0 && desc.sec_state.bonded() != 0 }
}

fn chr(uuid: &'static BleUuid, flags: u32, arg: *mut c_void) -> ble_gatt_chr_def {
    ble_gatt_chr_def {
        uuid: uuid.as_ptr(),
        access_cb: Some(access),
        arg,
        flags: flags as ble_gatt_chr_flags,
        ..Default::default()
    }
}

fn value(bytes: &'static [u8]) -> *mut c_void {
    Box::leak(Box::new(bytes)) as *mut &'static [u8] as *mut c_void
}

fn leak<T>(v: Vec<T>) -> &'static [T] {
    Box::leak(v.into_boxed_slice())
}

/// Reads return the attribute's static value (NimBLE applies the read offset); writes are accepted.
unsafe extern "C" fn access(
    _conn_handle: u16,
    _attr_handle: u16,
    ctxt: *mut ble_gatt_access_ctxt,
    arg: *mut c_void,
) -> c_int {
    match (*ctxt).op as u32 {
        BLE_GATT_ACCESS_OP_READ_CHR | BLE_GATT_ACCESS_OP_READ_DSC if !arg.is_null() => {
            let bytes = *(arg as *const &'static [u8]);
            if os_mbuf_append((*ctxt).om, bytes.as_ptr() as *const c_void, bytes.len() as u16) == 0 {
                0
            } else {
                BLE_ATT_ERR_INSUFFICIENT_RES as c_int
            }
        }
        BLE_GATT_ACCESS_OP_WRITE_CHR => 0,
        _ => BLE_ATT_ERR_UNLIKELY as c_int,
    }
}
