// WiFi STA (embassy-net DHCP) and BLE peripheral (Battery Service + writable text characteristic).
use crate::{Shared, bench};
use core::cell::Cell;
use core::sync::atomic::{AtomicBool, Ordering};
use embassy_futures::{
    join::join,
    select::{Either, select},
};
use embassy_net::{Runner, Stack};
use embassy_time::{Instant, Timer};
use esp_hal::peripherals::{BT, WIFI};
use esp_println::println;
use esp_radio::{
    ble::controller::BleConnector,
    wifi::{
        AuthenticationMethod, Config, ControllerConfig, Interface, WifiController,
        sta::StationConfig,
    },
};
use trouble_host::prelude::*;
// trouble-host 0.6 (the bt-hci 0.8 line esp-radio 0.18 needs) is on embassy-sync 0.7; its GATT macros name `embassy_sync`.
use embassy_sync_07 as embassy_sync;

// Credentials come only from the build environment (see BAKEOFF.md); nothing is stored in the repo.
const SSID: &str = match option_env!("X3_WIFI_SSID") {
    Some(s) => s,
    None => "X3-Lab",
};
const PASS: Option<&str> = option_env!("X3_WIFI_PASS");

pub fn wifi(wifi: WIFI<'static>) -> (WifiController<'static>, Interface<'static>) {
    // esp-radio 0.18 checks SSID (32) and password (64) lengths in set_config: "WiFi STA init" fails on them.
    let station = StationConfig::default().with_ssid(SSID);
    let station = match PASS {
        Some(p) => station
            .with_auth_method(AuthenticationMethod::Wpa2Personal)
            .with_password(p.into()),
        None => station.with_auth_method(AuthenticationMethod::None),
    };
    // Bench parity (PARITY.md): static RX 4, dynamic RX 16, dynamic TX 16, AMPDU TX off, BA window 4.
    let config = ControllerConfig::default()
        .with_static_rx_buf_num(4)
        .with_dynamic_rx_buf_num(16)
        .with_dynamic_tx_buf_num(16)
        .with_ampdu_tx_enable(false)
        .with_rx_ba_win(4)
        .with_initial_config(Config::Station(station));
    let (controller, interfaces) = esp_radio::wifi::new(wifi, config).expect("WiFi STA init");
    (controller, interfaces.station)
}

pub static WIFI_UP: AtomicBool = AtomicBool::new(false);

pub async fn wifi_run(
    mut controller: WifiController<'static>,
    mut runner: Runner<'_, Interface<'static>>,
    stack: Stack<'_>,
) {
    let start = Instant::now(); // STA started by WifiController::new just before this
    let dropped_at = Cell::new(None);
    let forced = Cell::new(false);
    let link = async {
        loop {
            match controller.connect_async().await {
                Ok(_) => {
                    println!("[wifi] associated to {}", SSID);
                    let gone = controller.wait_for_disconnect_async();
                    if let Either::Second(_) = select(gone, bench::WIFI_DROP.wait()).await {
                        let _ = controller.disconnect_async().await; // bench wifi-drop
                        forced.set(true);
                    }
                    dropped_at.set(Some(Instant::now()));
                    println!("[wifi] disconnected");
                    continue; // reconnect at once; wait only after a failed connect
                }
                Err(e) => println!("[wifi] connect {:?}", e),
            }
            Timer::after_secs(5).await;
        }
    };
    let up = async {
        let mut first = true;
        loop {
            stack.wait_config_up().await;
            WIFI_UP.store(true, Ordering::Relaxed);
            if let Some(c) = stack.config_v4() {
                println!("[wifi] up, address {}", c.address);
            }
            if first {
                first = false;
                bench::metric("wifi_connect", "", start.elapsed().as_micros() as u32);
                bench::sample("after_wifi");
            } else if let Some(t) = dropped_at.take() {
                bench::metric("wifi_reconnect", "", t.elapsed().as_micros() as u32);
                if forced.take() {
                    bench::end("wifi-drop", "ok");
                }
            }
            stack.wait_config_down().await;
            WIFI_UP.store(false, Ordering::Relaxed);
        }
    };
    let side = async {
        let diag = async {
            #[cfg(feature = "wifi-diag")]
            loop {
                Timer::after_secs(5).await;
                esp_radio::wifi::print_tx_diagnostics();
            }
        };
        let track = async {
            #[cfg(feature = "phy-track")]
            crate::radio_fix::phy_track().await;
        };
        join(diag, track).await;
    };
    join(runner.run(), join(link, join(up, side))).await;
}

#[gatt_server]
struct Server {
    battery: BatteryService,
    text: TextService,
}

#[gatt_service(uuid = service::BATTERY)]
struct BatteryService {
    #[characteristic(uuid = characteristic::BATTERY_LEVEL, read, notify, value = 0)]
    level: u8,
}

#[gatt_service(uuid = "6e400001-b5a3-f393-e0a9-e50e24dc0c3e")]
struct TextService {
    /// UTF-8 text, up to 200 bytes, drawn on the panel.
    #[characteristic(uuid = "6e400002-b5a3-f393-e0a9-e50e24dc0c3e", write)]
    text: heapless::Vec<u8, 200>,
}

pub async fn ble(bt: BT<'static>, ui: &Shared<'_>) {
    let transport = BleConnector::new(bt, Default::default()).expect("BLE init");
    let controller = ExternalController::<_, 1>::new(transport);
    let mut resources = HostResources::<DefaultPacketPool, 1, 2>::new();
    let stack = trouble_host::new(controller, &mut resources);
    let Host {
        mut runner,
        mut peripheral,
        ..
    } = stack.build();
    let server = Server::new_with_config(GapConfig::Peripheral(PeripheralConfig {
        name: "X3-C",
        appearance: &appearance::UNKNOWN,
    }))
    .expect("GATT server");
    let app = async {
        let mut adv = [0; 31];
        let len = AdStructure::encode_slice(
            &[
                AdStructure::Flags(LE_GENERAL_DISCOVERABLE | BR_EDR_NOT_SUPPORTED),
                // 0x03 Complete List of 16-bit UUIDs (0x180F): 0.6 has only the incomplete-list variant.
                AdStructure::Unknown {
                    ty: 0x03,
                    data: &[0x0f, 0x18],
                },
                AdStructure::CompleteLocalName(b"X3-C"),
            ],
            &mut adv,
        )
        .expect("adv data");
        let mut logged = false;
        loop {
            let Ok(advertiser) = peripheral
                .advertise(
                    &Default::default(),
                    Advertisement::ConnectableScannableUndirected {
                        adv_data: &adv[..len],
                        scan_data: &[],
                    },
                )
                .await
            else {
                Timer::after_secs(1).await;
                continue;
            };
            if !logged {
                bench::sample("after_ble");
                logged = true;
            }
            let Ok(conn) = advertiser
                .accept()
                .await
                .and_then(|c| c.with_attribute_server(&server).map_err(Into::into))
            else {
                continue;
            };
            println!("[ble] connected");
            ui.lock().await.touch();
            let soc = ui.lock().await.status.battery_soc.unwrap_or(0).min(100) as u8;
            let _ = server.battery.level.set(&server, &soc);
            loop {
                match conn.next().await {
                    GattConnectionEvent::Disconnected { .. } => break,
                    GattConnectionEvent::Gatt { event } => {
                        let t = Instant::now();
                        let wrote = matches!(&event, GattEvent::Write(w) if w.handle() == server.text.text.handle);
                        if let Ok(reply) = event.accept() {
                            reply.send().await;
                        }
                        if wrote {
                            if let Ok(bytes) = server.get(&server.text.text) {
                                // Invalid UTF-8: draw the valid prefix.
                                let s = match core::str::from_utf8(&bytes) {
                                    Ok(s) => s,
                                    Err(e) => core::str::from_utf8(&bytes[..e.valid_up_to()])
                                        .unwrap_or(""),
                                };
                                let mut ui = ui.lock().await;
                                ui.touch();
                                let mode = ui.app.show_text(s);
                                bench::metric("ble_write", "", t.elapsed().as_micros() as u32);
                                ui.refresh(mode, "ble-text").await;
                            }
                        }
                    }
                    _ => {}
                }
            }
            println!("[ble] disconnected");
        }
    };
    let _ = select(runner.run(), app).await;
    println!("[ble] runner stopped");
}
