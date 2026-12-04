use std::fmt::Write;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

use esp_idf_svc::{
    handle::RawHandle,
    http::server::{Configuration, EspHttpServer},
    sys,
};
use x3_core::{app, epd::Mode};

use crate::{bench, sensors, touch, Ui};

pub static ACTIVE: AtomicBool = AtomicBool::new(false);

struct Request;

impl Request {
    fn start() -> Self {
        ACTIVE.store(true, Ordering::Release);
        touch();
        Self
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        touch();
        ACTIVE.store(false, Ordering::Release);
    }
}

pub struct Server {
    // Stop and join httpd before dropping the context referenced by its handlers.
    _server: EspHttpServer<'static>,
    _ui: Arc<Mutex<Ui>>,
}

impl Server {
    pub fn start(ui: Arc<Mutex<Ui>>) -> anyhow::Result<Self> {
        let server = EspHttpServer::new(&Configuration {
            max_uri_handlers: 3,
            ..Default::default()
        })?;
        type Handler = unsafe extern "C" fn(*mut sys::httpd_req_t) -> sys::esp_err_t;
        for (uri, method, handler) in [
            (c"/status", sys::http_method_HTTP_GET, status as Handler),
            (c"/metrics", sys::http_method_HTTP_GET, metrics),
            (c"/image", sys::http_method_HTTP_POST, image),
        ] {
            let route = sys::httpd_uri_t {
                uri: uri.as_ptr(),
                method: method as _,
                handler: Some(handler),
                user_ctx: Arc::as_ptr(&ui).cast_mut().cast(),
                ..Default::default()
            };
            sys::esp!(unsafe { sys::httpd_register_uri_handler(server.handle(), &route) })?;
        }
        Ok(Self {
            _server: server,
            _ui: ui,
        })
    }
}

// The caller must hold a live httpd callback; Server owns the context until all callbacks exit.
unsafe fn ui<'a>(req: *const sys::httpd_req_t) -> std::sync::MutexGuard<'a, Ui> {
    let context = unsafe { &*(*req).user_ctx.cast::<Mutex<Ui>>() };
    let mut ui = context.lock().unwrap();
    if ui.heap_http.is_none() {
        ui.heap_http = Some(bench::sample("after_http"));
    }
    ui
}

unsafe fn json(req: *mut sys::httpd_req_t, body: &str) -> sys::esp_err_t {
    unsafe {
        sys::httpd_resp_set_type(req, c"application/json".as_ptr());
        sys::httpd_resp_send(req, body.as_ptr().cast(), body.len() as isize)
    }
}

unsafe extern "C" fn status(req: *mut sys::httpd_req_t) -> sys::esp_err_t {
    let start = bench::uptime_us();
    let _request = Request::start();
    let mut body = String::with_capacity(384);
    {
        let mut guard = unsafe { ui(req) };
        let ui = &mut *guard;
        if let Some(bus) = &mut ui.i2c {
            sensors::sample(bus, &mut ui.status);
        }
        let status = &mut ui.status;
        status.free_heap = bench::free_heap();
        status.min_free_heap = bench::min_free_heap();
        status.uptime_ms = bench::uptime_ms();
        status.write_json(&mut body).unwrap();
        body.pop();
        write!(
            body,
            ",\"heap_after_wifi\":{:?},\"heap_after_ble\":{:?},\"heap_after_first_http\":{:?}}}",
            ui.heap_wifi,
            ui.heap_ble,
            ui.heap_http.unwrap()
        )
        .unwrap();
    }
    let result = unsafe { json(req, &body) };
    if result == sys::ESP_OK {
        bench::metric("http_latency", "", bench::uptime_us() - start);
    }
    result
}

unsafe extern "C" fn metrics(req: *mut sys::httpd_req_t) -> sys::esp_err_t {
    let _request = Request::start();
    drop(unsafe { ui(req) });
    let mut body = String::with_capacity(5120);
    bench::snapshot().write_json(&mut body).unwrap();
    unsafe { json(req, &body) }
}

unsafe fn reject(req: *mut sys::httpd_req_t, message: &std::ffi::CStr) -> sys::esp_err_t {
    unsafe {
        sys::httpd_resp_send_err(
            req,
            sys::httpd_err_code_t_HTTPD_400_BAD_REQUEST,
            message.as_ptr(),
        )
    };
    // Leave the unread body on this socket. An error return makes httpd close it.
    sys::ESP_FAIL
}

unsafe extern "C" fn image(req: *mut sys::httpd_req_t) -> sys::esp_err_t {
    let start = bench::uptime_us();
    let _request = Request::start();
    if app::check_upload(unsafe { (*req).content_len }).is_err() {
        return unsafe { reject(req, c"bad length") };
    }

    // The Rust wrapper fixes the httpd receive timeout at five seconds.
    let fd = unsafe { sys::httpd_req_to_sockfd(req) };
    let timeout = sys::timeval {
        tv_sec: 3,
        tv_usec: 0,
    };
    let configured = unsafe {
        sys::lwip_setsockopt(
            fd,
            sys::SOL_SOCKET as _,
            sys::SO_RCVTIMEO as _,
            (&timeout as *const sys::timeval).cast(),
            std::mem::size_of_val(&timeout) as _,
        )
    };
    if configured != 0 {
        log::warn!("[http] could not set upload receive timeout");
        return sys::ESP_FAIL;
    }

    let mut ui = unsafe { ui(req) };
    ui.app.back_failed();
    let mut back = ui.app.back().as_mut_slice();
    while !back.is_empty() {
        let n = unsafe { sys::httpd_req_recv(req, back.as_mut_ptr().cast(), back.len()) };
        if n <= 0 {
            log::warn!("[http] image body failed: {n}");
            return sys::ESP_FAIL;
        }
        back = &mut back[n as usize..];
    }
    ui.app.show_back();
    let result = unsafe { sys::httpd_resp_send(req, c"ok".as_ptr(), 2) };
    if result == sys::ESP_OK {
        bench::metric("upload", "", bench::uptime_us() - start);
    }
    ui.refresh(Mode::Fast, "upload");
    result
}
