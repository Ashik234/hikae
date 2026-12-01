//! Fetches a page's title and favicon under the privacy / SSRF rules (spec section 6.6).
//!
//! Every hop (redirects are followed by hand) is re-checked against the static rules, its
//! host is resolved here and every address must be public, and the connection is pinned to
//! those addresses so a second DNS answer cannot point it elsewhere.

use std::io::{Cursor, Read};
use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use reqwest::blocking::{Client, Response};
use reqwest::header::{ACCEPT, CONTENT_TYPE, LOCATION, USER_AGENT};
use reqwest::redirect;
use url::{Host, Url};

use super::parse::{PageMeta, parse_page};
use super::rules::{ip_is_public, shape_allowed, url_allowed};
use crate::store::LinkMetaRow;

const UA: &str = "Hikae-LinkPreview/1.0";
const ICON_PX: u32 = 64;
/// Favicons larger than this (declared size) are not decoded at all.
const ICON_MAX_SOURCE_PX: u32 = 1024;
const ICON_MAX_ALLOC: u64 = 16 * 1024 * 1024;

pub struct FetchPolicy {
    /// Allows loopback / private targets and IP-literal hosts. Tests only.
    pub allow_private: bool,
    pub timeout: Duration,
    pub max_bytes: usize,
    pub max_redirects: u8,
}

impl Default for FetchPolicy {
    fn default() -> Self {
        Self { allow_private: false, timeout: Duration::from_secs(3), max_bytes: 256 * 1024, max_redirects: 3 }
    }
}

enum FetchError {
    /// A rule forbids the request (status `skipped`).
    Blocked,
    /// Network error, bad status, too many redirects or timeout (status `failed`).
    Failed,
}

struct Fetched {
    url: Url,
    content_type: String,
    body: Vec<u8>,
}

/// Fetches title and favicon. Status: `ok` (page fetched, title / icon may still be absent),
/// `skipped` (a rule forbids fetching) or `failed`. Never panics.
pub fn fetch_meta(url: &Url, policy: &FetchPolicy) -> LinkMetaRow {
    let row = |status: &str| LinkMetaRow { title: None, favicon_png: None, status: status.into() };
    let page = match get(url, "text/html", policy) {
        Ok(p) => p,
        Err(FetchError::Blocked) => return row("skipped"),
        Err(FetchError::Failed) => return row("failed"),
    };
    let meta = if is_html(&page.content_type) {
        parse_page(&String::from_utf8_lossy(&page.body), &page.url)
    } else {
        PageMeta { title: None, icon_url: page.url.join("/favicon.ico").ok() }
    };
    let favicon_png = meta.icon_url.and_then(|u| get(&u, "image/*", policy).ok()).and_then(|f| icon_png(&f.body));
    LinkMetaRow { title: meta.title, favicon_png, status: "ok".into() }
}

fn is_html(content_type: &str) -> bool {
    content_type.split(';').next().is_some_and(|m| m.trim().eq_ignore_ascii_case("text/html"))
}

/// GET with manual redirects; the whole call (all hops and the body) shares one deadline.
fn get(start: &Url, accept: &str, policy: &FetchPolicy) -> Result<Fetched, FetchError> {
    let deadline = Instant::now() + policy.timeout;
    let mut url = start.clone();
    for _ in 0..=policy.max_redirects {
        let allowed = if policy.allow_private { shape_allowed(&url) } else { url_allowed(&url) };
        if !allowed {
            return Err(FetchError::Blocked);
        }
        let addrs = resolve(&url, deadline)?;
        if !policy.allow_private && !addrs.iter().all(|a| ip_is_public(a.ip())) {
            return Err(FetchError::Blocked);
        }
        let resp = send(&url, &addrs, accept, deadline)?;
        let status = resp.status();
        if status.is_redirection() {
            let location = resp.headers().get(LOCATION).and_then(|v| v.to_str().ok()).ok_or(FetchError::Failed)?;
            url = url.join(location).map_err(|_| FetchError::Failed)?;
            continue;
        }
        if !status.is_success() {
            return Err(FetchError::Failed);
        }
        let content_type =
            resp.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
        let body = read_capped(resp, policy.max_bytes, deadline)?;
        return Ok(Fetched { url, content_type, body });
    }
    Err(FetchError::Failed)
}

/// Resolves the host on a helper thread so a hanging resolver cannot outlive the deadline.
fn resolve(url: &Url, deadline: Instant) -> Result<Vec<SocketAddr>, FetchError> {
    let port = url.port_or_known_default().ok_or(FetchError::Failed)?;
    let domain = match url.host() {
        Some(Host::Domain(d)) => d.to_string(),
        Some(Host::Ipv4(ip)) => return Ok(vec![SocketAddr::new(ip.into(), port)]),
        Some(Host::Ipv6(ip)) => return Ok(vec![SocketAddr::new(ip.into(), port)]),
        None => return Err(FetchError::Failed),
    };
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send((domain.as_str(), port).to_socket_addrs().map(Iterator::collect::<Vec<_>>));
    });
    match rx.recv_timeout(remaining(deadline)?) {
        Ok(Ok(addrs)) if !addrs.is_empty() => Ok(addrs),
        _ => Err(FetchError::Failed),
    }
}

fn send(url: &Url, addrs: &[SocketAddr], accept: &str, deadline: Instant) -> Result<Response, FetchError> {
    let mut builder =
        Client::builder().redirect(redirect::Policy::none()).no_proxy().timeout(remaining(deadline)?);
    if let Some(Host::Domain(d)) = url.host() {
        builder = builder.resolve_to_addrs(d, addrs);
    }
    let client = builder.build().map_err(|_| FetchError::Failed)?;
    client
        .get(url.as_str())
        .header(USER_AGENT, UA)
        .header(ACCEPT, accept)
        .send()
        .map_err(|_| FetchError::Failed)
}

fn remaining(deadline: Instant) -> Result<Duration, FetchError> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() { Err(FetchError::Failed) } else { Ok(left) }
}

/// Reads at most `max` bytes of the body; the rest is never read.
fn read_capped(mut resp: Response, max: usize, deadline: Instant) -> Result<Vec<u8>, FetchError> {
    let mut body = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    while body.len() < max {
        remaining(deadline)?;
        let n = resp.read(&mut buf).map_err(|_| FetchError::Failed)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&buf[..n.min(max - body.len())]);
    }
    Ok(body)
}

/// Decodes a favicon (formats the `image` build supports: PNG, ICO, BMP) and re-encodes it
/// as PNG no larger than 64x64. Oversized or undecodable images yield `None`.
fn icon_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(ICON_MAX_SOURCE_PX);
    limits.max_image_height = Some(ICON_MAX_SOURCE_PX);
    limits.max_alloc = Some(ICON_MAX_ALLOC);
    reader.limits(limits);
    let mut img = reader.decode().ok()?;
    if img.width() > ICON_PX || img.height() > ICON_PX {
        img = img.thumbnail(ICON_PX, ICON_PX);
    }
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}
