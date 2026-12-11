use crate::model::{Detected, ItemKind, SecretKind};

/// Longer text is a document, not a secret (a 60-line `.env` is a deliberate miss).
const MAX_SECRET_LINES: usize = 50;
/// A PEM private key is allowed up to this many lines (a 4096-bit RSA key is about 51).
const MAX_PEM_LINES: usize = 200;

/// Spot likely secrets in copied text. Never logs or stores the text.
pub fn detect_secret(text: &str) -> Option<SecretKind> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    let lines = t.lines().count();
    // Before the general cap: a real key block is often longer than 50 lines.
    if lines <= MAX_PEM_LINES && is_pem_private_key(t) {
        return Some(SecretKind::PrivateKey);
    }
    if lines > MAX_SECRET_LINES {
        return None;
    }
    if has_private_key_header(t) {
        return Some(SecretKind::PrivateKey);
    }
    if has_known_prefix(t) {
        return Some(SecretKind::ApiKey);
    }
    if is_jwt(t) {
        return Some(SecretKind::Token);
    }
    if is_card(t) {
        return Some(SecretKind::Card);
    }
    if is_high_entropy_token(t) {
        return Some(SecretKind::Token);
    }
    None
}

fn has_private_key_header(t: &str) -> bool {
    t.lines().any(|l| {
        let l = l.trim();
        l.starts_with("-----BEGIN ") && (l.contains("PRIVATE KEY-----") || l.contains("PRIVATE KEY BLOCK-----"))
    })
}

/// The label of a `-----BEGIN <label>-----` line whose label ends in "PRIVATE KEY"
/// (PEM) or "PRIVATE KEY BLOCK" (PGP).
fn private_key_label(line: &str) -> Option<&str> {
    let label = line.trim().strip_prefix("-----BEGIN ")?.strip_suffix("-----")?;
    (label.ends_with("PRIVATE KEY") || label.ends_with("PRIVATE KEY BLOCK")).then_some(label)
}

/// A PEM private key: the text starts with its BEGIN line, or holds a BEGIN line followed
/// later by the matching END line. A document that merely mentions the header is not one.
fn is_pem_private_key(t: &str) -> bool {
    let lines: Vec<&str> = t.lines().collect();
    if lines.first().and_then(|l| private_key_label(l)).is_some() {
        return true;
    }
    lines.iter().enumerate().any(|(i, l)| {
        private_key_label(l).is_some_and(|label| {
            let end = format!("-----END {label}-----");
            lines[i + 1..].iter().any(|m| m.trim() == end)
        })
    })
}

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// What may follow a known prefix.
#[derive(Clone, Copy)]
enum Body {
    /// Letters and digits only.
    Alnum,
    /// Uppercase letters and digits only (AWS access key ids).
    UpperDigit,
    /// Letters, digits, `-` and `_`, nothing more asked (fixed-length formats).
    Token,
    /// Letters, digits, `-` and `_`; must hold letters and digits and must not read as a
    /// word slug ([`looks_like_identifier`]), so "sk-hynix-platinum-p41" is not a key.
    Mixed,
}

#[derive(Clone, Copy)]
enum Len {
    Exact(usize),
    AtLeast(usize),
}

/// Known token formats: prefix, what follows it, and its length after the prefix.
const PREFIXES: &[(&str, Body, Len)] = &[
    ("ghp_", Body::Alnum, Len::Exact(36)),
    ("gho_", Body::Alnum, Len::Exact(36)),
    ("ghu_", Body::Alnum, Len::Exact(36)),
    ("ghs_", Body::Alnum, Len::Exact(36)),
    ("ghr_", Body::Alnum, Len::Exact(36)),
    ("npm_", Body::Alnum, Len::Exact(36)),
    ("AKIA", Body::UpperDigit, Len::Exact(16)),
    ("AIza", Body::Token, Len::Exact(35)),
    ("sk_live_", Body::Alnum, Len::AtLeast(24)),
    ("sk_test_", Body::Alnum, Len::AtLeast(24)),
    ("rk_live_", Body::Alnum, Len::AtLeast(24)),
    ("rk_test_", Body::Alnum, Len::AtLeast(24)),
    ("github_pat_", Body::Mixed, Len::AtLeast(22)),
    ("glpat-", Body::Mixed, Len::AtLeast(20)),
    ("sk-", Body::Mixed, Len::AtLeast(20)),
    ("xoxa-", Body::Mixed, Len::AtLeast(8)),
    ("xoxb-", Body::Mixed, Len::AtLeast(8)),
    ("xoxp-", Body::Mixed, Len::AtLeast(8)),
    ("xoxr-", Body::Mixed, Len::AtLeast(8)),
    ("pypi-", Body::Mixed, Len::AtLeast(50)),
];

fn has_known_prefix(t: &str) -> bool {
    PREFIXES.iter().any(|&(prefix, body, len)| {
        t.match_indices(prefix).any(|(i, _)| {
            // The prefix must start a word, so "task-..." is not "sk-...".
            let boundary = t[..i].chars().next_back().is_none_or(|c| !c.is_ascii_alphanumeric());
            let rest = &t[i + prefix.len()..];
            let run = &rest[..rest.find(|c| !is_token_char(c)).unwrap_or(rest.len())];
            boundary && prefix_body_matches(run, body, len)
        })
    })
}

/// `run` is every token character after the prefix (ASCII, so `len` counts characters).
fn prefix_body_matches(run: &str, body: Body, len: Len) -> bool {
    let len_ok = match len {
        Len::Exact(n) => run.len() == n,
        Len::AtLeast(n) => run.len() >= n,
    };
    len_ok
        && match body {
            Body::Alnum => run.bytes().all(|c| c.is_ascii_alphanumeric()),
            Body::UpperDigit => run.bytes().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()),
            Body::Token => true,
            Body::Mixed => {
                run.bytes().any(|c| c.is_ascii_alphabetic())
                    && run.bytes().any(|c| c.is_ascii_digit())
                    && !looks_like_identifier(run)
            }
        }
}

/// Splits `t` into runs of ASCII letters or digits: at every other character, between a
/// letter and a digit, before an uppercase letter that follows a lowercase one, and before
/// the last capital of a capital run that goes on in lowercase ("HTMLParser" -> "HTML",
/// "Parser").
fn segments(t: &str) -> Vec<&str> {
    let b = t.as_bytes();
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (i, &c) in b.iter().enumerate() {
        if !c.is_ascii_alphanumeric() {
            if let Some(s) = start.take() {
                out.push(&t[s..i]);
            }
            continue;
        }
        let Some(s) = start else {
            start = Some(i);
            continue;
        };
        let prev = b[i - 1];
        let next = b.get(i + 1).copied().unwrap_or(0);
        let split = prev.is_ascii_digit() != c.is_ascii_digit()
            || (prev.is_ascii_lowercase() && c.is_ascii_uppercase())
            || (prev.is_ascii_uppercase() && c.is_ascii_uppercase() && next.is_ascii_lowercase());
        if split {
            out.push(&t[s..i]);
            start = Some(i);
        }
    }
    if let Some(s) = start {
        out.push(&t[s..]);
    }
    out
}

/// Whether `t` reads as a name built from words (an identifier, a file or branch name, a
/// slug) rather than random characters: at least 3/4 of its letters sit in word-like
/// segments, that is 3+ letters with a vowel (a, e, i, o, u, y) or an all-capital acronym.
/// Digit runs don't count either way. Random base62 of 32+ characters scores far lower.
fn looks_like_identifier(t: &str) -> bool {
    let (mut letters, mut wordy) = (0usize, 0usize);
    for s in segments(t) {
        if s.as_bytes()[0].is_ascii_digit() {
            continue;
        }
        letters += s.len();
        let has_vowel = s.bytes().any(|c| b"aeiouyAEIOUY".contains(&c));
        let acronym = s.bytes().all(|c| c.is_ascii_uppercase());
        if s.len() >= 3 && (has_vowel || acronym) {
            wordy += s.len();
        }
    }
    wordy * 4 >= letters * 3
}

/// Ends in `.` + 1-5 letters or digits, at least one a letter ("report.docx", "a.tar.gz").
fn has_file_extension(t: &str) -> bool {
    t.rsplit_once('.').is_some_and(|(stem, ext)| {
        !stem.is_empty()
            && (1..=5).contains(&ext.len())
            && ext.bytes().all(|c| c.is_ascii_alphanumeric())
            && ext.bytes().any(|c| c.is_ascii_alphabetic())
    })
}

fn is_jwt(t: &str) -> bool {
    if !t.starts_with("eyJ") {
        return false;
    }
    let parts: Vec<&str> = t.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| p.len() >= 10 && p.chars().all(is_token_char))
}

fn is_card(t: &str) -> bool {
    let mut digits: Vec<u32> = Vec::new();
    let mut prev_sep = true; // a leading separator is not allowed
    for c in t.chars() {
        if let Some(d) = c.to_digit(10).filter(|_| c.is_ascii_digit()) {
            digits.push(d);
            prev_sep = false;
        } else if (c == ' ' || c == '-') && !prev_sep {
            prev_sep = true;
        } else {
            return false;
        }
    }
    if prev_sep || !(13..=19).contains(&digits.len()) || !card_network_matches(&digits) {
        return false;
    }
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &d)| {
            if i % 2 == 1 {
                let x = d * 2;
                if x > 9 { x - 9 } else { x }
            } else {
                d
            }
        })
        .sum();
    sum.is_multiple_of(10)
}

/// A real card network's number prefix (IIN) with a length that network issues.
fn card_network_matches(d: &[u32]) -> bool {
    let n = d.len();
    let lead = |k: usize| d.iter().take(k).fold(0u32, |a, &x| a * 10 + x);
    let between = |k: usize, lo: u32, hi: u32| (lo..=hi).contains(&lead(k));
    let visa = lead(1) == 4;
    let mastercard = between(2, 51, 55) || between(4, 2221, 2720);
    let amex = matches!(lead(2), 34 | 37);
    let diners = between(3, 300, 305) || matches!(lead(2), 36 | 38);
    let discover = lead(4) == 6011 || between(3, 644, 649) || lead(2) == 65;
    let jcb = between(4, 3528, 3589);
    let unionpay = lead(2) == 62;
    (visa && matches!(n, 13 | 16 | 19))
        || (mastercard && n == 16)
        || (amex && n == 15)
        || (diners && (14..=19).contains(&n))
        || ((discover || jcb || unionpay) && (16..=19).contains(&n))
}

fn is_uuid_shaped(t: &str) -> bool {
    let groups: Vec<&str> = t.split('-').collect();
    groups.len() == 5
        && groups.iter().zip([8, 4, 4, 4, 12]).all(|(g, n)| {
            g.len() == n && g.chars().all(|c| c.is_ascii_hexdigit())
        })
}

fn looks_like_email(t: &str) -> bool {
    match t.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty() && !domain.contains('@') && domain.contains('.')
        }
        None => false,
    }
}

fn looks_like_path(t: &str) -> bool {
    let b = t.as_bytes();
    t.contains('\\')
        || t.starts_with('/')
        || t.starts_with("~/")
        || t.starts_with("./")
        || (b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'/' || b[2] == b'\\'))
}

fn shannon_entropy(t: &str) -> f64 {
    use std::collections::HashMap;
    let mut counts: HashMap<char, usize> = HashMap::new();
    let mut n = 0usize;
    for c in t.chars() {
        *counts.entry(c).or_insert(0) += 1;
        n += 1;
    }
    let n = n as f64;
    counts
        .values()
        .map(|&c| {
            let p = c as f64 / n;
            -p * p.log2()
        })
        .sum()
}

/// A random-looking token with no known prefix: 32-200 characters with no whitespace or
/// `:`, upper- and lowercase letters and digits, entropy >= 3.5 bits per character, and not
/// a path, email, file name, hex digest, UUID or word-built identifier. `/` is allowed (a
/// base64 secret holds it); a path's `/`-separated words are caught by the identifier test.
fn is_high_entropy_token(t: &str) -> bool {
    let len = t.chars().count();
    if !(32..=200).contains(&len) || t.chars().any(|c| c.is_whitespace() || c == ':') {
        return false;
    }
    if looks_like_path(t) || looks_like_email(t) || has_file_extension(t) {
        return false;
    }
    if t.chars().all(|c| c.is_ascii_hexdigit()) || is_uuid_shaped(t) {
        return false;
    }
    let has = |f: fn(&u8) -> bool| t.as_bytes().iter().any(f);
    if !(has(u8::is_ascii_uppercase) && has(u8::is_ascii_lowercase) && has(u8::is_ascii_digit)) {
        return false;
    }
    shannon_entropy(t) >= 3.5 && !looks_like_identifier(t)
}

/// Whether the text read from a QR code is a secret: any line (or the whole text) that
/// [`detect_secret`] flags, or a Wi-Fi code (`WIFI:`) with a password (`P:`). It does not look
/// at the "hide secrets" setting: the code is not the item, so its text is always masked.
pub fn is_secret_qr(text: &str) -> bool {
    detect_secret(text).is_some() || text.lines().any(|l| detect_secret(l).is_some() || is_wifi_with_password(l))
}

/// A `WIFI:` code (any case) with a non-empty `P:` field. Fields are split on `;` not escaped
/// by a backslash, so `S:a\;P:b` is a network name, not a password.
fn is_wifi_with_password(line: &str) -> bool {
    let line = line.trim();
    if !line.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("WIFI:")) {
        return false;
    }
    let mut field = String::new();
    let mut fields = Vec::new();
    let mut chars = line[5..].chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                field.push(c);
                if let Some(next) = chars.next() {
                    field.push(next);
                }
            }
            ';' => fields.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    fields.push(field);
    fields.iter().any(|f| f.get(..2).is_some_and(|k| k.eq_ignore_ascii_case("P:")) && f.len() > 2)
}

/// Classify clipboard text. Order: empty -> link -> color -> json -> code -> text.
pub fn detect_text(s: &str) -> Detected {
    let t = s.trim();
    let plain = |kind| Detected { kind, color: None };
    if t.is_empty() {
        return plain(ItemKind::Text);
    }
    if is_link(t) {
        return plain(ItemKind::Link);
    }
    if is_color(t) {
        return Detected { kind: ItemKind::Color, color: Some(t.to_string()) };
    }
    if is_json(t) {
        return plain(ItemKind::Json);
    }
    if is_code(t) {
        return plain(ItemKind::Code);
    }
    plain(ItemKind::Text)
}

fn is_link(t: &str) -> bool {
    if !(t.starts_with("http://") || t.starts_with("https://")) {
        return false;
    }
    if t.chars().any(char::is_whitespace) {
        return false;
    }
    url::Url::parse(t).map(|u| u.host_str().is_some()).unwrap_or(false)
}

/// Splits a `rgb(`/`rgba(`/`hsl(`/`hsla(` colour (case-insensitive) into `(is_rgb, parts)`:
/// 3 or 4 parts separated by commas, `/` or whitespace. Shared by `is_color` and
/// `colorfmt::parse_color` so the two cannot drift; the parts are not validated here.
pub(crate) fn color_func_parts(t: &str) -> Option<(bool, Vec<String>)> {
    let lower = t.to_ascii_lowercase();
    let (is_rgb, inner) = ["rgba(", "rgb("]
        .iter()
        .find_map(|p| lower.strip_prefix(p).map(|r| (true, r)))
        .or_else(|| {
            ["hsla(", "hsl("].iter().find_map(|p| lower.strip_prefix(p).map(|r| (false, r)))
        })?;
    let inner = inner.strip_suffix(')')?;
    let parts: Vec<String> = inner
        .split(|c: char| c == ',' || c == '/' || c.is_whitespace())
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect();
    (3..=4).contains(&parts.len()).then_some((is_rgb, parts))
}

fn is_color(t: &str) -> bool {
    if let Some(hex) = t.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit());
    }
    let Some((_, parts)) = color_func_parts(t) else { return false };
    parts.iter().all(|p| {
        let n = p.strip_suffix('%').or_else(|| p.strip_suffix("deg")).unwrap_or(p);
        n.parse::<f64>().is_ok()
    })
}

fn is_json(t: &str) -> bool {
    t.len() >= 8
        && matches!(
            serde_json::from_str::<serde_json::Value>(t),
            Ok(serde_json::Value::Object(_)) | Ok(serde_json::Value::Array(_))
        )
}

const KEYWORDS: &[&str] = &[
    "fn ", "function ", "const ", "let ", "def ", "class ", "import ", "return ", "public ",
    "#include",
];

fn is_code(t: &str) -> bool {
    let lines: Vec<&str> = t.lines().collect();
    if lines.len() < 2 {
        return false;
    }
    let mut score: i32 = 0;

    // Statement/block terminators.
    if lines.iter().any(|l| {
        let l = l.trim_end();
        l.ends_with(';') || l.ends_with('{') || l.ends_with('}')
    }) {
        score += 1;
    }

    // Indented line following a block opener.
    if lines.windows(2).any(|w| {
        let prev = w[0].trim_end();
        (prev.ends_with('{') || prev.ends_with(':'))
            && (w[1].starts_with("  ") || w[1].starts_with('\t'))
    }) {
        score += 1;
    }

    // Keywords.
    if t.contains("=>") || lines.iter().any(|l| {
        let l = l.trim_start();
        KEYWORDS.iter().any(|k| l.starts_with(k))
    }) {
        score += 1;
    }

    // Balanced bracket pairs.
    let count = |c: char| t.chars().filter(|&x| x == c).count();
    let (ob, cb, op, cp) = (count('{'), count('}'), count('('), count(')'));
    if ob == cb && op == cp && ob + op >= 2 {
        score += 1;
    }

    // Prose penalty.
    let prose = lines
        .iter()
        .filter(|l| {
            let l = l.trim_end();
            (l.ends_with('.') || l.ends_with(',')) && l.split_whitespace().count() >= 4
        })
        .count();
    if prose * 10 > lines.len() * 6 {
        score -= 2;
    }

    score >= 3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_kinds() {
        use ItemKind::*;
        let cases: &[(&str, ItemKind)] = &[
            ("https://github.com/tauri-apps/tauri", Link),
            ("  http://example.com/a?b=1  ", Link),
            ("see https://example.com for more", Text),
            ("ftp://example.com", Text),
            ("#3B82F6", Color), ("#fff", Color), ("#11223344", Color),
            ("rgb(10, 20, 30)", Color), ("rgba(10,20,30,0.5)", Color),
            ("hsl(210 50% 40%)", Color), ("hsla(210, 50%, 40%, .3)", Color),
            ("#ggg", Text),
            ("{\"a\":1,\"b\":[1,2,3]}", Json), ("[1, 2, 3, 4, 5]", Json),
            ("{}", Text), ("42", Text), ("\"str\"", Text),
            ("fn main() {\n    println!(\"hi\");\n}\n", Code),
            ("const x = 1;\nfunction f(a) {\n  return a + x;\n}", Code),
            ("Hello there,\nthanks for the update.\nBest, A.", Text),
            ("", Text),
        ];
        for (input, want) in cases {
            assert_eq!(detect_text(input).kind, *want, "input: {input:?}");
        }
    }

    #[test]
    fn color_value_is_normalized() {
        assert_eq!(detect_text("  #3b82f6 ").color.as_deref(), Some("#3b82f6"));
        assert_eq!(detect_text("rgb(10, 20, 30)").color.as_deref(), Some("rgb(10, 20, 30)"));
    }

    #[test]
    fn detects_known_prefixes() {
        let env = format!("HOST=localhost
API_KEY=sk-live_{}
DEBUG=1", "a1B2c3D4".repeat(3));
        let cases = [
            format!("ghp_{}", "aB3".repeat(12)),
            format!("github_pat_11ABC{}", "x9Y".repeat(10)),
            // Was "glpat-" + 20 x "q": a letters-only run no longer counts (I3).
            concat!("gl", "pat-by9oZnS8yeWX_2YCpI6Y").to_string(),
            format!("sk-ant-{}", "k7".repeat(20)),
            // Was "xoxb-123-456-abc", which now reads as a slug (I3); a real-format token:
            concat!("xo", "xb-2048123456-1234567890123-5VrMxd3IE7WmaJZbc3HwvDf4").to_string(),
            concat!("AK", "IAIOSFODNN7EXAMPLE").to_string(),
            format!("AIza{}", "Z".repeat(35)),
            env,
        ];
        for c in &cases {
            assert_eq!(detect_secret(c), Some(SecretKind::ApiKey), "case kind");
        }
    }

    #[test]
    fn detects_private_key_block() {
        let t = format!("-----BEGIN RSA {}-----
MIIEabc
-----END RSA {}-----", "PRIVATE KEY", "PRIVATE KEY");
        assert_eq!(detect_secret(&t), Some(SecretKind::PrivateKey));
    }

    #[test]
    fn detects_jwt() {
        let t = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U";
        assert_eq!(detect_secret(t), Some(SecretKind::Token));
    }

    #[test]
    fn detects_luhn_cards() {
        assert_eq!(detect_secret("4111 1111 1111 1111"), Some(SecretKind::Card));
        assert_eq!(detect_secret("4111-1111-1111-1111"), Some(SecretKind::Card));
        assert_eq!(detect_secret("4111 1111 1111 1112"), None);
    }

    #[test]
    fn detects_high_entropy_token() {
        // Was 24 characters; the high-entropy floor is now 32 (C1).
        assert_eq!(detect_secret("aZ3$kP9!qL2@xV7#mN4%tR8&wB5^yC6*"), Some(SecretKind::Token));
    }

    #[test]
    fn does_not_flag_common_non_secrets() {
        // Deliberate false negative: the spec's 50-line cap skips this 60+ line `.env`.
        let long_env = format!("{}
API_KEY=sk-live_{}
", "A=1
".repeat(60), "a1B2c3D4".repeat(3));
        let cases = [
            "0123456789abcdef0123456789abcdef01234567".to_string(),
            "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08".to_string(),
            "123e4567-e89b-12d3-a456-426614174000".to_string(),
            "https://github.com/Ashik234/hikae/releases/latest/download/latest.json".to_string(),
            r"C:\Users\Planet\AppData\Local\Hikae\hikae.exe".to_string(),
            "someone@example.com".to_string(),
            "The quick brown fox jumps over the lazy dog".to_string(),
            "supercalifragilisticexpialidocious".to_string(),
            long_env,
        ];
        for c in &cases {
            assert_eq!(detect_secret(c), None, "case: {}", c.len());
        }
    }

    /// Everyday text that the old "3 of 4 classes + entropy" rule masked.
    const EVERYDAY: &[&str] = &[
        // The reviewer's corpus, verbatim.
        "2026-12-08-v0.1.4-design.md",
        "report-2024-final-v3.docx",
        "invoice_2024_03_customer.pdf",
        "IMG_20241208_153045_HDR.jpg",
        "feat/add-login-page-2024-v2",
        "ID-16012-fix-dashboard-crash",
        "ABC-1234-fix-login-redirect",
        "useEffectHookForUser42Data",
        "MyComponent.test.tsx:42:13",
        "Hikae_0.1.4_x64-setup.exe",
        // The rest of the reviewer's measurement set.
        "Screenshot_2024-12-08-15-30.png",
        "my-feature-branch-name-2024-v2",
        "2026-12-08T10:30:00.000Z",
        "getUserById2AndCacheResult",
        "node_modules/@types/react",
        "package-lock.json@3.2.1-beta",
        "Hikae_0.1.4_x64_en-US.msi",
        "rukkor-web/apps/web/src/index.ts",
        "C3PO-R2D2-BB8-K2SO-droids!",
        // Same families, 32+ characters so the length floor alone does not save them.
        "useEffectHookForUser42DataLoaderWithRetryV2",
        "getUserProfileById2AndCacheTheResultForLater",
        "TestUserCreateWithValidEmail42ReturnsCreated",
        "AbstractSingletonProxyFactoryBean2Configuration",
        "HTMLToPDFConverterForSVG2024Files",
        "XMLHttpRequestPolyfillForIE11Support",
        "OAuth2PKCEFlowWithS3BucketUploadTest",
        "ID-16012-fix-dashboard-crash-on-login-page-v2",
        "PROJ-1234_Implement_User_Authentication_v2_Final",
        "FEATURE_FLAG_enable_dark_mode_2024_v3_Rollout",
        "Q3-2024-Sales-Report-EMEA-NA-APAC-v2",
        "release-2024.12.08-HikaeClipboard-Win64-Build7",
        "Order-2024-000123-Customer-JohnSmith-Invoice42",
        "feature/JIRA-4821-add-OAuth2-login-for-Admins",
        "apps/web/src/features/Billing2024/InvoiceList",
        "src/components/UserProfileCard2024/index.tsx",
        "Screenshot_2024-12-08_at_15.30.45_Final_V2.png",
        "Hikae_0.1.4_x64_en-US-Setup-Release-Build.msi",
        "UserProfileCardWithAvatar2024.stories.tsx",
        "src/popup/ItemList.tsx:128:17",
        "SettingsPrivacyPanel2024Component.test.tsx:42:13",
        "iPhone15ProMaxCaseClearMagSafeCompatible2024",
    ];

    #[test]
    fn identifier_segments() {
        assert_eq!(segments("HTMLParser2Go_v3-x"), ["HTML", "Parser", "2", "Go", "v", "3", "x"]);
        assert_eq!(segments("useEffect東京Hook"), ["use", "Effect", "Hook"]);
        assert!(looks_like_identifier("useEffectHookForUser42DataLoaderWithRetryV2"));
        assert!(!looks_like_identifier("GkRcI1RxuhNCoMHHM3PPNqK4C6L7Ozxe"));
    }

    #[test]
    fn everyday_identifiers_file_names_and_branches_are_not_secrets() {
        for c in EVERYDAY {
            assert_eq!(detect_secret(c), None, "case: {c}");
        }
    }

    /// Fixed random literals (generated once, offline): the rule must keep flagging these.
    #[test]
    fn random_tokens_are_still_detected() {
        let cases = [
            "GkRcI1RxuhNCoMHHM3PPNqK4C6L7Ozxe",                                 // base62, 32
            "dHnEiTvf2SeCXuLTQjdlblvnUj0mf2kbAqpa8rPu",                         // base62, 40
            "7AutFjyrVUdNbUuqne1UkW5AriAKZVolLEwxjADSLGVDV2FLKsXaH3QKPZjRii8W", // base62, 64
            "oLlfzcSTnEsV4cvJRU2yxO4/+dczs4DPvJa7NZ6E",                         // AWS-secret style
            "aZ3$kP9!qL2@xV7#mN4%tR8&wB5^yC6*",                                 // with symbols, 32
        ];
        for c in cases {
            assert_eq!(detect_secret(c), Some(SecretKind::Token), "case: {c}");
        }
    }

    #[test]
    fn real_format_prefix_tokens_are_detected() {
        let cases = [
            concat!("gh", "p_BZPy8EpXkskflfK1ujlmOXl7Gk0pw7BwcLRS").to_string(),
            concat!("gh", "o_OvdPPK30tl5uzyfr8qzy3MpgTWjVMC8c3Rdp").to_string(),
            concat!("gi", "thub_pat_SccAxC31IcniM94hRbkEkj_8geVInSnmSF76sHvz4WfAhVAxzeuqSlbJSpMBNkgaZUMHCv78J0KQ2MSCHH").to_string(),
            concat!("np", "m_RziqHlUrt4eugUjjNJ5aHBDcV26LWIbLnJ8s").to_string(),
            concat!("AK", "IAAC1RR6EJW7OCSKLA").to_string(),
            concat!("AI", "zajj2tF7Rb7QyMXmZ8mAakhmN2l5XxmDjv8H8").to_string(),
            concat!("sk", "-proj-RpdanWnm5olffvQyQheIn6Iuf7FILfIR2MTDJhdn-DPk28c2gijCZqNX5b-NmTCMZFPbfv3OoKKV541CTbg-F71HgEsRemkToKp1weMLS5ndWE-m53CJLDdSlZ-vrlfdhLX8ayKcHDJZdM1z956cSZO9UUg4").to_string(),
            concat!("sk", "-ant-api03-1Pifq1eAfweiNcjp5rIIg-yBJTDrdk-ZYReyK8uxFutIl9DSFlE3VPxixl5wqmiBRYMK6OKSK531z1Ka4ghg9sbeoX7X5-4KrXhCAA").to_string(),
            concat!("sk", "_live_ueT9a598ggfLoUCxLj9qIHuB").to_string(),
            concat!("STRIPE_SECRET_KEY=sk", "_test_ueT9a598ggfLoUCxLj9qIHuBmJyRyVIZPAvxdX1OKFI5LgOczhpkIoE1cp52qKs7MfC7QX79LNpLt4OFD7Alrj8G6X2QBlyv5pF").to_string(),
            concat!("xo", "xb-2048123456-1234567890123-5VrMxd3IE7WmaJZbc3HwvDf4").to_string(),
            concat!("gl", "pat-by9oZnS8yeWX_2YCpI6Y").to_string(),
        ];
        for c in &cases {
            assert_eq!(detect_secret(c), Some(SecretKind::ApiKey), "case: {c}");
        }
        assert_eq!(
            detect_secret("eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U"),
            Some(SecretKind::Token)
        );
        assert_eq!(detect_secret("4111 1111 1111 1111"), Some(SecretKind::Card));
    }

    #[test]
    fn prefix_slugs_are_not_secrets() {
        let cases = [
            "example.com/products/sk-hynix-platinum-p41-2tb",
            "npm_config_cache_directory_override_path",
            "https://shop.example.com/sk-ii-facial-treatment-essence-230ml",
            "sk-proj-2024-roadmap-and-quarterly-planning-v2",
            "xoxb-123-456-abc",
        ];
        for c in cases {
            assert_eq!(detect_secret(c), None, "case: {c}");
        }
        // Fixed-length formats: one character short or long is not the format (such a
        // random run may still be caught as a plain token, but not as an API key).
        for c in [concat!("gh", "p_BZPy8EpXkskflfK1ujlmOXl7Gk0pw7BwcLR"), concat!("gh", "p_BZPy8EpXkskflfK1ujlmOXl7Gk0pw7BwcLRSx")] {
            assert!(!has_known_prefix(c), "case: {c}");
        }
    }

    fn pem(lines: usize) -> String {
        let label = format!("RSA {}", "PRIVATE KEY");
        let mut s = format!("-----BEGIN {label}-----\n");
        for _ in 0..lines - 2 {
            s.push_str("MIIEowIBAAKCAQEAu1SU1LfVLPHCozMxH2Mo4lgOEePzNm0tRgeLezV6ffAt0gun\n");
        }
        s.push_str(&format!("-----END {label}-----"));
        s
    }

    #[test]
    fn long_pem_private_keys_are_detected() {
        assert_eq!(pem(52).lines().count(), 52);
        assert_eq!(detect_secret(&pem(52)), Some(SecretKind::PrivateKey));
        assert_eq!(detect_secret(&pem(100)), Some(SecretKind::PrivateKey));
        assert_eq!(detect_secret(&format!("\n  {}\n", pem(200))), Some(SecretKind::PrivateKey));
        assert_eq!(detect_secret(&pem(201)), None, "over the PEM cap");
    }

    fn pgp(lines: usize) -> String {
        let label = concat!("PGP PRIVATE ", "KEY BLOCK");
        let mut s = format!("-----BEGIN {label}-----\n");
        for _ in 0..lines - 2 {
            s.push_str("lQdGBGPx3oQBEADCwq1nSd9Rk2uXyZ0aBcDeFgHiJkLmNoPqRsTuVwXyZ012345\n");
        }
        s.push_str(&format!("-----END {label}-----"));
        s
    }

    #[test]
    fn pgp_private_key_block_is_private_key() {
        assert_eq!(detect_secret(&pgp(32)), Some(SecretKind::PrivateKey));
        assert_eq!(detect_secret(&pgp(120)), Some(SecretKind::PrivateKey));
        let mention = format!(
            "Export it and the file starts with -----BEGIN {}----- then base64.\nSee the gpg docs.",
            concat!("PGP PRIVATE ", "KEY BLOCK")
        );
        assert_eq!(detect_secret(&mention), None);
    }

    #[test]
    fn long_document_quoting_a_key_header_is_not_a_secret() {
        let mut doc = String::new();
        for i in 0..60 {
            doc.push_str(&format!("Line {i} of the deployment notes.\n"));
        }
        doc.push_str(&format!("Keys start with -----BEGIN RSA {}----- in the file.\n", "PRIVATE KEY"));
        doc.push_str(&format!("-----BEGIN RSA {}-----\n", "PRIVATE KEY"));
        for i in 0..59 {
            doc.push_str(&format!("More notes, line {i}.\n"));
        }
        assert_eq!(doc.lines().count(), 121);
        assert_eq!(detect_secret(&doc), None);
    }

    #[test]
    fn general_line_cap_boundary() {
        let with_lines = |n: usize| {
            let mut s = concat!("gh", "p_BZPy8EpXkskflfK1ujlmOXl7Gk0pw7BwcLRS\n").to_string();
            for i in 1..n {
                s.push_str(&format!("note {i}\n"));
            }
            assert_eq!(s.trim().lines().count(), n);
            s
        };
        assert_eq!(detect_secret(&with_lines(49)), Some(SecretKind::ApiKey));
        assert_eq!(detect_secret(&with_lines(50)), Some(SecretKind::ApiKey));
        assert_eq!(detect_secret(&with_lines(51)), None);
    }

    #[test]
    fn card_needs_a_network_prefix_and_length() {
        for c in ["4111 1111 1111 1111", "5555 5555 5555 4444", "3782 822463 10005", "6011 1111 1111 1117"] {
            assert_eq!(detect_secret(c), Some(SecretKind::Card), "case: {c}");
        }
        // A Luhn-valid epoch-ms timestamp, a Luhn-valid IMEI, an order number.
        for c in ["1733650000008", "1733650000000", "490154203237518", "112-4567890-1234567"] {
            assert_eq!(detect_secret(c), None, "case: {c}");
        }
    }

    #[test]
    fn card_networks_by_prefix_and_length() {
        // Prefix and length alone; Luhn is checked separately.
        let yes = [
            ("4111111111111", true), ("4111111111111111", true), ("4111111111111111111", true),
            ("411111111111111", false), // Visa is never 15
            ("5105105105105100", true), ("2221000000000009", true), ("2720990000000000", true),
            ("2721000000000000", false), ("5605105105105100", false),
            ("378282246310005", true), ("371449635398431", true), ("3782822463100055", false),
            ("6011111111111117", true), ("6445644564456445", true), ("6500000000000000000", true),
            ("3530111333300000", true), ("3600000000000000", true), ("30569309025904", true),
            ("6200000000000000", true), ("1733650000008", false), ("490154203237518", false),
        ];
        for (digits, want) in yes {
            let d: Vec<u32> = digits.chars().map(|c| c.to_digit(10).unwrap()).collect();
            assert_eq!(card_network_matches(&d), want, "case: {digits}");
        }
    }

    #[test]
    fn wifi_code_with_password_is_a_secret_qr() {
        assert!(is_secret_qr("WIFI:T:WPA;S:home;P:hunter22;;"));
        assert!(is_secret_qr(&["Guest network", "WIFI:S:home;T:WPA;P:hunter22;;"].join("\n")));
    }

    #[test]
    fn open_wifi_code_is_not_a_secret_qr() {
        assert!(!is_secret_qr("WIFI:T:nopass;S:cafe;;"));
        // An escaped `;P:` inside the network name is not a password field.
        assert!(!is_secret_qr(r"WIFI:T:nopass;S:a\;P:b;;"));
    }

    #[test]
    fn token_in_a_qr_code_is_a_secret_qr() {
        let token = concat!("gh", "p_BZPy8EpXkskflfK1ujlmOXl7Gk0pw7BwcLRS");
        assert!(detect_secret(token).is_some());
        assert!(is_secret_qr(token));
        assert!(is_secret_qr(&["Your login token:", token].join("\n")));
    }

    #[test]
    fn link_is_not_a_secret_qr() {
        assert!(!is_secret_qr("https://example.com/menu"));
        assert!(!is_secret_qr(""));
    }
}
