//! Extracts the page title and icon URL from fetched HTML.

use scraper::{Html, Selector};
use url::Url;

const MAX_TITLE_CHARS: usize = 300;
const MAX_ICON_PX: u32 = 64;

pub struct PageMeta {
    pub title: Option<String>,
    pub icon_url: Option<Url>,
}

/// Title from `og:title`, then `<title>`; icon from `<link rel~=icon>` (largest declared
/// size up to 64 px, else the first), else `/favicon.ico`.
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

fn pick_icon(doc: &Html, base: &Url) -> Option<Url> {
    let icons: Vec<(Url, Option<u32>)> = doc
        .select(&sel("link[rel][href]"))
        .filter(|l| l.value().attr("rel").is_some_and(|r| r.split_whitespace().any(|t| t.eq_ignore_ascii_case("icon"))))
        .filter_map(|l| {
            let url = base.join(l.value().attr("href")?.trim()).ok()?;
            matches!(url.scheme(), "http" | "https").then(|| (url, l.value().attr("sizes").and_then(largest_size)))
        })
        .collect();
    let best_fitting = icons
        .iter()
        .filter(|(_, s)| s.is_some_and(|px| px <= MAX_ICON_PX))
        .max_by_key(|(_, s)| *s)
        .map(|(u, _)| u.clone());
    best_fitting.or_else(|| icons.into_iter().next().map(|(u, _)| u))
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
    fn unterminated_title_is_ignored() {
        assert_eq!(parse_page("<html><head><title>aaaaaaaa", &base()).title, None);
    }

    #[test]
    fn title_capped_at_300_chars() {
        let html = format!("<title>{}</title>", "é".repeat(400));
        assert_eq!(parse_page(&html, &base()).title.unwrap().chars().count(), 300);
    }
}
