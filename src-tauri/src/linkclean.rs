//! Strips known tracking parameters from a copied link. Works on the raw text so everything
//! that is kept (order, percent-encoding, host case, path) stays byte for byte as copied.
//! If in doubt a parameter is kept. Never logs a URL.

use url::Url;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanedUrl {
    pub url: String,
    /// How many tracking parameters were removed (query and fragment).
    pub removed: u32,
}

/// Removed on every host (compared case-insensitively, after percent-decoding the name).
const ALWAYS: [&str; 21] = [
    "fbclid", "gclid", "dclid", "gbraid", "wbraid", "msclkid", "yclid", "twclid", "ttclid", "li_fat_id", "mc_cid",
    "mc_eid", "_hsenc", "_hsmi", "mkt_tok", "igshid", "igsh", "ref_src", "ref_url", "spm", "scm",
];

/// `host` equals `domain` or is a subdomain of it.
fn on_domain(host: &str, domain: &str) -> bool {
    host == domain || host.strip_suffix(domain).is_some_and(|rest| rest.ends_with('.'))
}

fn is_youtube(host: &str) -> bool {
    on_domain(host, "youtube.com") || on_domain(host, "youtu.be")
}

/// Whether the query parameter `name` (lowercase, decoded) with `value` is a tracker on `host`.
fn is_tracker(host: &str, name: &str, value: &str) -> bool {
    if name.starts_with("utm_") || ALWAYS.contains(&name) {
        return true;
    }
    match name {
        "si" => is_youtube(host) || on_domain(host, "open.spotify.com"),
        "feature" => is_youtube(host) && value == "share",
        "s" | "t" => on_domain(host, "x.com") || on_domain(host, "twitter.com"),
        _ => false,
    }
}

fn pair_is_tracker(host: &str, pair: &str) -> bool {
    url::form_urlencoded::parse(pair.as_bytes())
        .next()
        .is_some_and(|(name, value)| is_tracker(host, &name.to_lowercase(), &value))
}

/// The link without its tracking parameters, or `None` when nothing was removed or `raw`
/// is not an http(s) URL.
pub fn clean_url(raw: &str) -> Option<CleanedUrl> {
    let raw = raw.trim();
    let parsed = Url::parse(raw).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?.to_lowercase();

    let (rest, fragment) = match raw.split_once('#') {
        Some((a, f)) => (a, Some(f)),
        None => (raw, None),
    };
    let (base, query) = match rest.split_once('?') {
        Some((b, q)) => (b, Some(q)),
        None => (rest, None),
    };

    let mut removed = 0u32;
    let kept: Vec<&str> = query
        .map(|q| {
            q.split('&')
                .filter(|p| {
                    let drop = pair_is_tracker(&host, p);
                    removed += u32::from(drop);
                    !drop
                })
                .collect()
        })
        .unwrap_or_default();

    // A fragment that is itself a list of tracking parameters goes; any other is kept.
    let fragment = match fragment {
        Some(f) if !f.is_empty() && f.split('&').all(|p| pair_is_tracker(&host, p)) => {
            removed += f.split('&').count() as u32;
            None
        }
        other => other,
    };

    if removed == 0 {
        return None;
    }
    // Something was removed, so stray `&&` / leading `&` left behind go too.
    let kept: Vec<&str> = kept.into_iter().filter(|p| !p.is_empty()).collect();
    let mut url = base.to_string();
    if !kept.is_empty() {
        url.push('?');
        url.push_str(&kept.join("&"));
    }
    if let Some(f) = fragment {
        url.push('#');
        url.push_str(f);
    }
    Some(CleanedUrl { url, removed })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(raw: &str) -> Option<(String, u32)> {
        clean_url(raw).map(|c| (c.url, c.removed))
    }

    #[test]
    fn empty_pairs_dropped_when_something_removed() {
        assert_eq!(c("https://x.com/p?a=1&&utm_source=x"), Some(("https://x.com/p?a=1".into(), 1)));
        assert_eq!(c("https://x.com/p?&utm_source=x"), Some(("https://x.com/p".into(), 1)));
    }

    #[test]
    fn empty_pairs_kept_when_nothing_removed() {
        assert_eq!(c("https://x.com/p?a=1&&b=2"), None);
    }

    #[test]
    fn removes_generic_trackers() {
        assert_eq!(
            c("https://ex.com/a?utm_source=x&utm_medium=y&id=5&fbclid=z#top"),
            Some(("https://ex.com/a?id=5#top".into(), 3))
        );
    }

    #[test]
    fn host_specific() {
        assert_eq!(c("https://youtu.be/abc?si=XYZ"), Some(("https://youtu.be/abc".into(), 1)));
        assert_eq!(
            c("https://www.youtube.com/watch?v=abc&feature=share&si=1"),
            Some(("https://www.youtube.com/watch?v=abc".into(), 2))
        );
        assert_eq!(c("https://music.youtube.com/watch?v=a&si=1"), Some(("https://music.youtube.com/watch?v=a".into(), 1)));
        assert_eq!(c("https://open.spotify.com/track/1?si=abc"), Some(("https://open.spotify.com/track/1".into(), 1)));
        assert_eq!(c("https://x.com/u/status/1?s=20&t=abc"), Some(("https://x.com/u/status/1".into(), 2)));
        assert_eq!(c("https://mobile.twitter.com/u?s=1"), Some(("https://mobile.twitter.com/u".into(), 1)));
        assert_eq!(c("https://example.com/?si=1"), None);
        assert_eq!(c("https://notyoutube.com/?si=1"), None);
        assert_eq!(c("https://www.youtube.com/watch?v=a&feature=related"), None);
    }

    #[test]
    fn case_insensitive_names() {
        assert_eq!(c("https://ex.com/?UTM_Source=x&FbClid=1"), Some(("https://ex.com/".into(), 2)));
    }

    #[test]
    fn nothing_to_clean_is_none() {
        assert_eq!(c("https://github.com/Ashik234/hikae"), None);
        assert_eq!(c("not a url"), None);
        assert_eq!(c("ftp://ex.com/?utm_source=x"), None);
    }

    #[test]
    fn keeps_order_and_encoding() {
        assert_eq!(
            c("https://ex.com/p?z=%20a+b&utm_campaign=1&a=%E2%9C%93&q=x%26y"),
            Some(("https://ex.com/p?z=%20a+b&a=%E2%9C%93&q=x%26y".into(), 1))
        );
        // The bare host is not normalised to add a slash.
        assert_eq!(c("https://ex.com?gclid=1"), Some(("https://ex.com".into(), 1)));
    }

    #[test]
    fn encoded_names_match() {
        assert_eq!(c("https://ex.com/?utm%5Fsource=x&a=1"), Some(("https://ex.com/?a=1".into(), 1)));
    }

    #[test]
    fn fragment_rules() {
        assert_eq!(c("https://ex.com/a?utm_source=x#section-2"), Some(("https://ex.com/a#section-2".into(), 1)));
        assert_eq!(c("https://ex.com/a#utm_source=x&utm_medium=y"), Some(("https://ex.com/a".into(), 2)));
        assert_eq!(c("https://ex.com/a#utm_source=x&page=2"), None);
    }
}
