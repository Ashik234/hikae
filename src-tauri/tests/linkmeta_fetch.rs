use std::io::{Cursor, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use hikae_lib::linkmeta::{FetchPolicy, fetch_meta};
use tiny_http::{Header, Response, Server, StatusCode};
use url::Url;

enum Reply {
    Html(String),
    Png(Vec<u8>),
    Ico(Vec<u8>),
    Redirect(String),
    /// `<html><head><title>` followed by 5 MB of filler, never closed.
    Huge,
    /// Sleeps before answering.
    Slow(Duration),
    NotFound,
}

struct TestServer {
    base: String,
    hits: Arc<AtomicUsize>,
}

fn serve(route: impl Fn(&str) -> Reply + Send + Sync + 'static) -> TestServer {
    let server = Server::http("127.0.0.1:0").unwrap();
    let port = server.server_addr().to_ip().unwrap().port();
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = hits.clone();
    let route = Arc::new(route);
    std::thread::spawn(move || {
        for req in server.incoming_requests() {
            counter.fetch_add(1, Ordering::SeqCst);
            let route = route.clone();
            std::thread::spawn(move || {
                let reply = route(req.url());
                let _ = req.respond(build(reply));
            });
        }
    });
    TestServer { base: format!("http://127.0.0.1:{port}"), hits }
}

fn header(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap()
}

fn build(reply: Reply) -> Response<Box<dyn Read + Send>> {
    let boxed = |status: u16, ctype: &str, body: Vec<u8>| {
        let len = body.len();
        Response::new(
            StatusCode(status),
            vec![header("Content-Type", ctype)],
            Box::new(Cursor::new(body)) as Box<dyn Read + Send>,
            Some(len),
            None,
        )
    };
    match reply {
        Reply::Html(s) => boxed(200, "text/html; charset=utf-8", s.into_bytes()),
        Reply::Png(b) => boxed(200, "image/png", b),
        Reply::Ico(b) => boxed(200, "image/x-icon", b),
        Reply::Redirect(to) => boxed(302, "text/html", Vec::new()).with_header(header("Location", &to)),
        Reply::Huge => {
            let len = 5 * 1024 * 1024;
            let head = Cursor::new(b"<html><head><title>".to_vec());
            let body = head.chain(std::io::repeat(b'a').take(len as u64));
            Response::new(
                StatusCode(200),
                vec![header("Content-Type", "text/html")],
                Box::new(body) as Box<dyn Read + Send>,
                Some(len + 19),
                None,
            )
        }
        Reply::Slow(d) => {
            std::thread::sleep(d);
            boxed(200, "text/html", b"<title>late</title>".to_vec())
        }
        Reply::NotFound => boxed(404, "text/plain", b"nope".to_vec()),
    }
}

fn encoded(w: u32, h: u32, format: image::ImageFormat) -> Vec<u8> {
    let im = image::RgbaImage::from_pixel(w, h, image::Rgba([200, 30, 30, 255]));
    let mut out = Cursor::new(Vec::new());
    im.write_to(&mut out, format).unwrap();
    out.into_inner()
}

fn png(w: u32, h: u32) -> Vec<u8> {
    encoded(w, h, image::ImageFormat::Png)
}

#[test]
fn decodes_favicon_ico_fallback() {
    let srv = serve(|path| match path {
        "/" => Reply::Html(r#"<title>Ico</title><link rel="icon" href="/logo.svg">"#.into()),
        "/favicon.ico" => Reply::Ico(encoded(32, 32, image::ImageFormat::Ico)),
        // Were the SVG chosen, this 404 would leave the row without a favicon.
        _ => Reply::NotFound,
    });
    let row = fetch_meta(&url(&format!("{}/", srv.base)), &test_policy());
    assert_eq!(row.status, "ok");
    let icon = image::load_from_memory_with_format(&row.favicon_png.expect("favicon"), image::ImageFormat::Png)
        .unwrap();
    assert_eq!((icon.width(), icon.height()), (32, 32));
}

fn test_policy() -> FetchPolicy {
    FetchPolicy { allow_private: true, ..FetchPolicy::default() }
}

fn url(s: &str) -> Url {
    Url::parse(s).unwrap()
}

#[test]
fn fetches_title_and_favicon() {
    let srv = serve(|path| match path {
        "/" => Reply::Html(
            r#"<html><head><title>  Hello &amp;
                Co </title><link rel="icon" href="/icon.png"></head><body>x</body></html>"#
                .into(),
        ),
        "/icon.png" => Reply::Png(png(128, 96)),
        _ => Reply::NotFound,
    });
    let row = fetch_meta(&url(&format!("{}/", srv.base)), &test_policy());
    assert_eq!(row.status, "ok");
    assert_eq!(row.title.as_deref(), Some("Hello & Co"));
    let icon = image::load_from_memory_with_format(&row.favicon_png.expect("favicon"), image::ImageFormat::Png)
        .unwrap();
    assert!(icon.width() <= 64 && icon.height() <= 64, "{}x{}", icon.width(), icon.height());
    assert_eq!(icon.width(), 64);
}

#[test]
fn stops_after_three_redirects() {
    let srv = serve(|path| match path {
        "/r0" => Reply::Redirect("/r1".into()),
        "/r1" => Reply::Redirect("/r2".into()),
        "/r2" => Reply::Redirect("/r3".into()),
        "/r3" => Reply::Redirect("/end".into()),
        "/end" => Reply::Html("<title>End</title>".into()),
        _ => Reply::NotFound,
    });
    // Three hops are followed...
    let ok = fetch_meta(&url(&format!("{}/r1", srv.base)), &test_policy());
    assert_eq!(ok.status, "ok");
    assert_eq!(ok.title.as_deref(), Some("End"));
    // ...a fourth is not.
    let row = fetch_meta(&url(&format!("{}/r0", srv.base)), &test_policy());
    assert_eq!(row.status, "failed");
    assert_eq!(row.title, None);
}

#[test]
fn reads_at_most_max_bytes() {
    let srv = serve(|_| Reply::Huge);
    let started = Instant::now();
    let row = fetch_meta(&url(&format!("{}/big", srv.base)), &test_policy());
    assert!(started.elapsed() < Duration::from_secs(4), "{:?}", started.elapsed());
    assert!(row.status == "failed" || row.title.is_none(), "status {} title {:?}", row.status, row.title);
}

#[test]
fn times_out_after_3s() {
    let srv = serve(|_| Reply::Slow(Duration::from_secs(5)));
    let started = Instant::now();
    let row = fetch_meta(&url(&format!("{}/slow", srv.base)), &test_policy());
    let took = started.elapsed();
    assert_eq!(row.status, "failed");
    assert!(took < Duration::from_secs(4), "{took:?}");
}

#[test]
fn private_ip_blocked_by_default() {
    let srv = serve(|_| Reply::Html("<title>Secret intranet</title>".into()));
    let row = fetch_meta(&url(&format!("{}/", srv.base)), &FetchPolicy::default());
    assert_eq!(row.status, "skipped");
    assert_eq!(row.title, None);
    assert_eq!(srv.hits.load(Ordering::SeqCst), 0);
}
