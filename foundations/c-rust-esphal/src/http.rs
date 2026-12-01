// HTTP on port 80 (picoserve over embassy-net): POST /image, GET /status, GET /metrics.
use crate::{Shared, bench};
use embassy_net::Stack;
use embassy_time::Instant;
use esp_println::println;
use picoserve::{
    ResponseSent,
    io::Read,
    request::Request,
    response::{Content, IntoResponse, ResponseWriter, StatusCode},
    routing::{RequestHandlerService, get, get_service, post_service},
};
use x3_core::app::check_upload;
use x3_core::epd::Mode;

struct Image<'a, 'b>(&'a Shared<'b>);

impl RequestHandlerService<()> for Image<'_, '_> {
    async fn call_request_handler_service<R: Read, W: ResponseWriter<Error = R::Error>>(
        &self,
        _: &(),
        _: (),
        mut request: Request<'_, R>,
        w: W,
    ) -> Result<ResponseSent, W::Error> {
        let t = Instant::now(); // request headers parsed
        let len = request.body_connection.content_length();
        if check_upload(len).is_err() {
            let c = request.body_connection.finalize().await?;
            return (StatusCode::BAD_REQUEST, "body must be 52272 bytes\n")
                .write_to(c, w)
                .await;
        }
        let mut ui = self.0.lock().await;
        ui.touch();
        let ok = request
            .body_connection
            .body()
            .reader()
            .read_exact(ui.app.back())
            .await
            .is_ok();
        // Rule: the body lands in the back buffer (no RAM for a third); a broken-off body marks it invalid.
        if ok {
            ui.app.show_back();
        } else {
            ui.app.back_failed();
        }
        ui.note_http();
        drop(ui);
        let c = request.body_connection.finalize().await?;
        if ok {
            let sent = (StatusCode::OK, "ok\n").write_to(c, w).await;
            bench::metric("upload", "", t.elapsed().as_micros() as u32); // response sent; the refresh below is not part of upload
            self.0.lock().await.refresh(Mode::Fast, "upload").await;
            sent
        } else {
            (StatusCode::BAD_REQUEST, "short body\n")
                .write_to(c, w)
                .await
        }
    }
}

struct Status<'a, 'b>(&'a Shared<'b>);

impl RequestHandlerService<()> for Status<'_, '_> {
    async fn call_request_handler_service<R: Read, W: ResponseWriter<Error = R::Error>>(
        &self,
        _: &(),
        _: (),
        request: Request<'_, R>,
        w: W,
    ) -> Result<ResponseSent, W::Error> {
        let t = Instant::now();
        let mut json = heapless::String::<512>::new();
        let mut ui = self.0.lock().await;
        ui.status_json(&mut json).await;
        ui.note_http();
        drop(ui);
        let c = request.body_connection.finalize().await?;
        let sent = (("Content-Type", "application/json"), json)
            .write_to(c, w)
            .await;
        bench::metric("http_latency", "", t.elapsed().as_micros() as u32);
        sent
    }
}

/// GET /metrics body, formatted twice (length, then body) from one snapshot so both passes agree.
struct Json(x3_core::metrics::Metrics);
impl core::fmt::Display for Json {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        self.0.write_json(f)
    }
}
impl Content for Json {
    fn content_type(&self) -> &'static str {
        "application/json"
    }
    fn content_length(&self) -> usize {
        format_args!("{self}").content_length()
    }
    async fn write_content<W: picoserve::io::Write>(self, w: W) -> Result<(), W::Error> {
        format_args!("{self}").write_content(w).await
    }
}

pub async fn serve(stack: Stack<'_>, ui: &Shared<'_>) {
    let app = picoserve::Router::new()
        .route("/image", post_service(Image(ui)))
        .route("/status", get_service(Status(ui)))
        .route("/metrics", get(async || Json(bench::snapshot())));
    let config = picoserve::Config::const_default();
    // Bench parity: TCP receive window 5744 B (= 4 × MSS 1436).
    let (mut rx, mut tx, mut buf) = ([0; 5744], [0; 1536], [0; 2048]);
    println!("[http] listening on :80");
    picoserve::Server::new(&app, &config, &mut buf)
        .listen_and_serve("http", stack, 80, &mut rx, &mut tx)
        .await;
}
