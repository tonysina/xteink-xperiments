//! `bench https`: one verified HTTPS GET (ESP-IDF certificate bundle, no insecure mode, no credentials).
use std::time::Duration;

use esp_idf_svc::http::client::{Configuration, EspHttpConnection};
use esp_idf_svc::http::Method;
use esp_idf_svc::sys::{self, EspError};

use crate::bench::{metric, min_free_heap, uptime_us};

const URL: &str = "https://www.howsmyssl.com/a/check";

pub fn bench(wifi_ready: bool) -> String {
    if !wifi_ready {
        return "fail not-connected".into();
    }
    // mbedTLS needs several KB of stack for the handshake; a request task of its own, as an app would have.
    let run = std::thread::Builder::new()
        .name("https".into())
        .stack_size(10 * 1024)
        .spawn(get);
    match run.map(|task| task.join()) {
        Ok(Ok(Ok(()))) => "ok".into(),
        Ok(Ok(Err(error))) => format!("fail {error}"),
        _ => "fail task".into(),
    }
}

fn get() -> Result<(), EspError> {
    let mut conn = EspHttpConnection::new(&Configuration {
        // With a bundle and no other CA, esp-tls refuses an unverified server.
        crt_bundle_attach: Some(sys::esp_crt_bundle_attach),
        timeout: Some(Duration::from_secs(15)),
        ..Default::default()
    })?;
    let start = uptime_us();
    // esp_http_client_open: DNS, TCP connect and the TLS handshake with certificate check, then the request headers.
    conn.initiate_request(Method::Get, URL, &[])?;
    let connected = uptime_us();
    metric("heap_min", "https_handshake", min_free_heap() as u64);
    conn.initiate_response()?;
    let status = conn.status();
    let mut buf = [0u8; 512];
    let mut body = 0;
    loop {
        match conn.read(&mut buf)? {
            0 => break,
            n => body += n,
        }
    }
    println!(
        "[https] GET {URL} status={status} body={body} B connect+tls={} ms total={} ms verified=crt-bundle",
        (connected - start) / 1000,
        (uptime_us() - start) / 1000
    );
    if status == 200 {
        Ok(())
    } else {
        Err(EspError::from_infallible::<{ sys::ESP_ERR_INVALID_RESPONSE }>())
    }
}
