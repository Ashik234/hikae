//! Extracts the page title and icon URL from fetched HTML.

use scraper::{Html, Selector};
use url::Url;

const MAX_TITLE_CHARS: usize = 300;
const MAX_ICON_PX: u32 = 64;

pub struct PageMeta {
    pub title: Option<String>,
    pub icon_url: Option<Url>,
}

/// Title from `og:title`, then `<title>`; icon from `<link rel~=icon>` (see [`pick_icon`]),
/// else `/favicon.ico`.
pub fn parse_page(html: &str, base: &Url) -> PageMeta {
    let doc = Html::parse_document(html);
    let og = sel(r#"meta[property="og:title"], meta[name="og:title"]"#);
    let og_title = doc.select(&og).filter_map(|m| m.value().attr("content")).find_map(clean_title);
    // A <title> with no end tag was cut off by the byte cap; its text is not a title.
    let title = og_title.or_else(|| {
        if !contains_ignore_case(html, "</title") {
            return None;
        }
        doc.select(&sel("title")).next().and_then(|t| clean_title(&t.text().collect::<String>()))
    });
    PageMeta { title, icon_url: pick_icon(&doc, base).or_else(|| base.join("/favicon.ico").ok()) }
}

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("static selector")
}

fn clean_title(raw: &str) -> Option<String> {
    let t: String = raw.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_TITLE_CHARS).collect();
    (!t.is_empty()).then_some(t)
}

fn contains_ignore_case(hay: &str, needle: &str) -> bool {
    hay.as_bytes().windows(needle.len()).any(|w| w.eq_ignore_ascii_case(needle.as_bytes()))
}

/// How likely an icon link is to decode with our `image` build (PNG, ICO, BMP).
#[derive(Clone, Copy, PartialEq)]
enum IconKind {
    /// Declared or named as PNG / ICO / BMP.
    Decodable,
    /// Anything else except SVG (e.g. an extension-less URL that may still be PNG).
    Other,
}

fn icon_kind(url: &Url, mime: Option<&str>) -> Option<IconKind> {
    let mime = mime.map(|m| m.trim().to_ascii_lowercase()).unwrap_or_default();
    let ext = url.path().rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    if mime.contains("svg") || ext == "svg" {
        return None;
    }
    let decodable_mime = ["image/png", "image/x-icon", "image/vnd.microsoft.icon", "image/ico", "image/bmp"];
    if decodable_mime.contains(&mime.as_str()) || ["png", "ico", "bmp"].contains(&ext.as_str()) {
        Some(IconKind::Decodable)
    } else {
        Some(IconKind::Other)
    }
}

/// SVG icons are never chosen; decodable ones win over others; within a group the largest
/// declared size up to 64 px wins, else the first.
fn pick_icon(doc: &Html, base: &Url) -> Option<Url> {
    let icons: Vec<(Url, Option<u32>, IconKind)> = doc
        .select(&sel("link[rel][href]"))
        .filter(|l| l.value().attr("rel").is_some_and(|r| r.split_whitespace().any(|t| t.eq_ignore_ascii_case("icon"))))
        .filter_map(|l| {
            let url = base.join(l.value().attr("href")?.trim()).ok()?;
            if !matches!(url.scheme(), "http" | "https") {
                return None;
            }
            let kind = icon_kind(&url, l.value().attr("type"))?;
            Some((url, l.value().attr("sizes").and_then(largest_size), kind))
        })
        .collect();
    let pick = |kind: IconKind| {
        let group = || icons.iter().filter(move |(_, _, k)| *k == kind);
        group()
            .filter(|(_, s, _)| s.is_some_and(|px| px <= MAX_ICON_PX))
            .max_by_key(|(_, s, _)| *s)
            .or_else(|| group().next())
            .map(|(u, _, _)| u.clone())
    };
    pick(IconKind::Decodable).or_else(|| pick(IconKind::Other))
}

/// Largest edge among `sizes="16x16 32x32"`; `None` for `any` or unparseable values.
fn largest_size(sizes: &str) -> Option<u32> {
    sizes
        .split_whitespace()
        .filter_map(|s| {
            let (w, h) = s.split_once(['x', 'X'])?;
            Some(w.parse::<u32>().ok()?.max(h.parse().ok()?))
        })
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Url {
        Url::parse("https://example.com/a/page.html").unwrap()
    }

    #[test]
    fn parses_og_title_over_title() {
        let html = r#"<html><head><title>Plain</title><meta property="og:title" content="Open Graph"></head></html>"#;
        assert_eq!(parse_page(html, &base()).title.as_deref(), Some("Open Graph"));
    }

    #[test]
    fn parses_title_entities_and_whitespace() {
        let html = "<html><head><title>  A &amp;\n B </title></head></html>";
        assert_eq!(parse_page(html, &base()).title.as_deref(), Some("A & B"));
    }

    #[test]
    fn icon_falls_back_to_favicon_ico() {
        let m = parse_page("<html><head><title>T</title></head></html>", &base());
        assert_eq!(m.icon_url.unwrap().as_str(), "https://example.com/favicon.ico");
    }

    #[test]
    fn relative_icon_resolved_against_base() {
        let html = r#"<head><link rel="shortcut icon" href="img/fav.png"></head>"#;
        let m = parse_page(html, &base());
        assert_eq!(m.icon_url.unwrap().as_str(), "https://example.com/a/img/fav.png");
    }

    #[test]
    fn prefers_largest_icon_up_to_64() {
        let html = r#"<head>
            <link rel="icon" href="/16.png" sizes="16x16">
            <link rel="icon" href="/192.png" sizes="192x192">
            <link rel="icon" href="/32.png" sizes="32x32">
        </head>"#;
        assert_eq!(parse_page(html, &base()).icon_url.unwrap().path(), "/32.png");
    }

    #[test]
    fn svg_icons_are_never_picked() {
        let html = r#"<head>
            <link rel="icon" href="/logo.svg" sizes="any">
            <link rel="icon" href="/vector" type="image/svg+xml">
            <link rel="icon" href="/fav.ico">
        </head>"#;
        assert_eq!(parse_page(html, &base()).icon_url.unwrap().path(), "/fav.ico");
        let only_svg = r#"<head><link rel="icon" href="/logo.svg"></head>"#;
        assert_eq!(parse_page(only_svg, &base()).icon_url.unwrap().as_str(), "https://example.com/favicon.ico");
    }

    #[test]
    fn decodable_icon_preferred_over_unknown_type() {
        let html = r#"<head>
            <link rel="icon" href="/icon.webp" sizes="32x32">
            <link rel="icon" href="/icon-16.png" sizes="16x16">
        </head>"#;
        assert_eq!(parse_page(html, &base()).icon_url.unwrap().path(), "/icon-16.png");
        let unknown_only = r#"<head><link rel="icon" href="/icon?v=2"></head>"#;
        assert_eq!(parse_page(unknown_only, &base()).icon_url.unwrap().path(), "/icon");
    }

    #[test]
    fn unterminated_title_is_ignored() {
        assert_eq!(parse_page("<html><head><title>aaaaaaaa", &base()).title, None);
    }

    #[test]
    fn title_capped_at_300_chars() {
        let html = format!("<title>{}</title>", "é".repeat(400));
        assert_eq!(parse_page(&html, &base()).title.unwrap().chars().count(), 300);
    }
}
