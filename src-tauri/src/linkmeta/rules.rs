//! Static privacy / SSRF rules for link metadata fetching (spec section 6.6).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use url::{Host, Url};

/// Query keys containing any of these (case-insensitive) mark a URL as carrying a secret.
const SECRET_QUERY_KEYS: &[&str] = &[
    "token", "key", "sig", "signature", "code", "auth", "password", "secret", "session", "otp",
    "credential", "apikey", "access_token",
];

/// Path segments at least this long, opaque and alphanumeric, look like secrets.
const OPAQUE_SEGMENT_LEN: usize = 32;

/// ...and must contain a separator-free run at least this long.
const MIN_OPAQUE_RUN: usize = 16;

/// Static rules: http(s) only, no local or IP-literal hosts, nothing that looks secret.
pub fn url_allowed(url: &Url) -> bool {
    host_allowed(url) && shape_allowed(url)
}

/// The non-host half of [`url_allowed`]: scheme, credentials, secret-looking query keys
/// and path segments. Used alone only when private targets are explicitly allowed (tests).
pub(crate) fn shape_allowed(url: &Url) -> bool {
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let secret_key = url.query_pairs().any(|(k, _)| {
        let k = k.to_ascii_lowercase();
        SECRET_QUERY_KEYS.iter().any(|s| k.contains(s))
    });
    if secret_key || url.query_pairs().any(|(_, v)| is_opaque_segment(&v)) {
        return false;
    }
    !url.path_segments().is_some_and(|mut segs| segs.any(is_opaque_segment))
}

fn host_allowed(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(d)) => {
            let d = d.trim_end_matches('.').to_ascii_lowercase();
            !(d == "localhost" || d.ends_with(".localhost") || d.ends_with(".local"))
        }
        _ => false,
    }
}

/// Opaque token heuristic (Ruling R9): at least 32 chars of `[A-Za-z0-9_.-]` (optionally
/// followed by 1-2 `=` padding chars) mixing letters and digits, whose longest run between
/// separators is at least 16 chars and itself mixes letters and digits.
fn is_opaque_segment(seg: &str) -> bool {
    let body = seg.strip_suffix("==").or_else(|| seg.strip_suffix('=')).unwrap_or(seg);
    let has_letter_digit = |s: &str| {
        s.bytes().any(|b| b.is_ascii_alphabetic()) && s.bytes().any(|b| b.is_ascii_digit())
    };
    body.len() >= OPAQUE_SEGMENT_LEN
        && body.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
        && has_letter_digit(body)
        && body
            .split(['-', '_', '.'])
            .any(|run| run.len() >= MIN_OPAQUE_RUN && has_letter_digit(run))
}

/// True only for globally routable unicast addresses.
pub fn ip_is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4_is_public(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return v4_is_public(v4);
            }
            let seg = v6.segments();
            // NAT64 (64:ff9b::/96) embeds an IPv4 address in the low 32 bits.
            if seg[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                let o = v6.octets();
                return v4_is_public(Ipv4Addr::new(o[12], o[13], o[14], o[15]));
            }
            v6_is_public(v6, seg)
        }
    }
}

fn v4_is_public(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_broadcast()
        || ip.is_documentation()
        || o[0] == 0 // 0.0.0.0/8 "this network"
        || (o[0] == 100 && (o[1] & 0xc0) == 64) // CGNAT 100.64.0.0/10
        || (o[0] == 192 && o[1] == 0 && o[2] == 0) // IETF protocol assignments 192.0.0.0/24
        || (o[0] == 198 && (o[1] & 0xfe) == 18) // benchmarking 198.18.0.0/15
        || o[0] >= 240) // reserved 240.0.0.0/4
}

fn v6_is_public(ip: Ipv6Addr, seg: [u16; 8]) -> bool {
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_multicast()
        || (seg[0] & 0xfe00) == 0xfc00 // unique local fc00::/7
        || (seg[0] & 0xffc0) == 0xfe80 // link-local fe80::/10
        || (seg[0] & 0xffc0) == 0xfec0 // deprecated site-local fec0::/10
        || (seg[0] == 0x2001 && seg[1] == 0x0db8) // documentation 2001:db8::/32
        || seg[..6] == [0, 0, 0, 0, 0, 0]) // IPv4-compatible / other ::/96 forms
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn allows_normal_https() {
        assert!(url_allowed(&u("https://github.com/tauri-apps/tauri")));
    }

    #[test]
    fn rejects_non_http_local_and_ip() {
        for s in ["ftp://x.com", "http://localhost:3000", "http://printer.local", "http://192.168.1.1", "http://[::1]/"] {
            assert!(!url_allowed(&u(s)), "{s}");
        }
    }

    #[test]
    fn rejects_secret_looking_urls() {
        for s in [
            "https://x.com/reset?token=abc",
            "https://x.com/?Signature=1",
            "https://x.com/cb?code=123",
            "https://x.com/s/Ab3dEf9hIj2kLm5nOp8qRs1tUv4wXy7z",
        ] {
            assert!(!url_allowed(&u(s)), "{s}");
        }
    }

    #[test]
    fn public_ip_rules() {
        assert!(ip_is_public("8.8.8.8".parse().unwrap()));
        for s in ["10.0.0.1", "172.16.0.1", "192.168.0.1", "127.0.0.1", "169.254.1.1", "100.64.0.1", "::1", "fd00::1", "0.0.0.0"] {
            assert!(!ip_is_public(s.parse().unwrap()), "{s}");
        }
    }

    #[test]
    fn mapped_and_reserved_ips_are_not_public() {
        assert!(ip_is_public("2606:4700::1111".parse().unwrap()));
        for s in ["::ffff:127.0.0.1", "64:ff9b::a00:1", "fe80::1", "2001:db8::1", "ff02::1", "192.0.2.1", "240.0.0.1", "255.255.255.255"] {
            assert!(!ip_is_public(s.parse().unwrap()), "{s}");
        }
    }

    #[test]
    fn blocks_jwt_path() {
        assert!(!url_allowed(&u("https://example.com/verify/eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U")));
    }

    #[test]
    fn blocks_opaque_query_token() {
        assert!(!url_allowed(&u("https://example.com/login?t=Zm9vYmFyYmF6cXV4cXV1eHF1dXhxdXV4cXV1eHF1dXg")));
    }

    #[test]
    fn blocks_opaque_query_token_with_padding() {
        assert!(!url_allowed(&u("https://example.com/login?t=Zm9vYmFyYmF6cXV4cXV1eHF1dXhxdXV4cXV1eHF1dXg%3D")));
    }

    #[test]
    fn allows_github_repo() {
        assert!(url_allowed(&u("https://github.com/tauri-apps/tauri")));
    }

    #[test]
    fn allows_youtube_watch() {
        assert!(url_allowed(&u("https://www.youtube.com/watch?v=dQw4w9WgXcQ")));
    }

    #[test]
    fn allows_wikipedia_parens() {
        assert!(url_allowed(&u("https://en.wikipedia.org/wiki/Clipboard_(computing)")));
    }

    #[test]
    fn allows_blog_html() {
        assert!(url_allowed(&u("https://example.com/blog/2026/12/my-post-title.html")));
    }

    #[test]
    fn allows_long_dotted_slug() {
        assert!(url_allowed(&u("https://example.com/posts/my-very-long-article-title-2026.html")));
    }

    #[test]
    fn allows_release_installer() {
        assert!(url_allowed(&u("https://example.com/releases/app-v1.2.3-windows-x64-installer-setup.exe")));
    }

    #[test]
    fn allows_utm_campaign() {
        assert!(url_allowed(&u("https://example.com/?utm_campaign=spring-sale-2026-newsletter-promo")));
    }

    #[test]
    fn allows_file_param() {
        assert!(url_allowed(&u("https://example.com/dl?file=annual-report-2026-final-version.pdf")));
    }

    #[test]
    fn allows_ref_slug() {
        assert!(url_allowed(&u("https://example.com/a?ref=my-long-article-slug-2026-edition")));
    }

    #[test]
    fn pinned_overblock_youtube_playlist_id() {
        // Accepted over-block (Ruling R9): a 34-char single-run id with letters and digits
        // is indistinguishable from an opaque token.
        assert!(!url_allowed(&u("https://www.youtube.com/playlist?list=PLrAXtmErZgOeiKm4sgNOknGvNjby9efdf")));
    }

    #[test]
    fn allows_plain_queries_and_rejects_credentials() {
        assert!(url_allowed(&u("https://www.google.com/search?q=rust+lang&hl=en")));
        assert!(url_allowed(&u("https://example.com/posts/a-fairly-long-readable-slug-without-numbers")));
        assert!(!url_allowed(&u("https://user:pw@example.com/")));
        assert!(!url_allowed(&u("http://dev.localhost/")));
    }
}
