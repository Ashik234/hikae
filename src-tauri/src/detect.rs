use crate::model::{Detected, ItemKind, SecretKind};

const MAX_SECRET_LINES: usize = 50;

/// Spot likely secrets in copied text. Never logs or stores the text.
pub fn detect_secret(text: &str) -> Option<SecretKind> {
    let t = text.trim();
    if t.is_empty() || t.lines().count() > MAX_SECRET_LINES {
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
        l.starts_with("-----BEGIN ") && l.contains("PRIVATE KEY-----")
    })
}

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// (prefix, minimum count of token chars after it, require upper/digit only)
fn has_known_prefix(t: &str) -> bool {
    const RULES: &[(&str, usize, bool)] = &[
        ("ghp_", 36, false),
        ("gho_", 36, false),
        ("ghu_", 36, false),
        ("ghs_", 36, false),
        ("ghr_", 36, false),
        ("github_pat_", 22, false),
        ("glpat-", 20, false),
        ("sk-", 20, false),
        ("xoxa-", 8, false),
        ("xoxb-", 8, false),
        ("xoxp-", 8, false),
        ("xoxr-", 8, false),
        ("AKIA", 16, true),
        ("AIza", 35, false),
        ("npm_", 36, false),
        ("pypi-", 50, false),
    ];
    for &(prefix, min, upper_digit) in RULES {
        for (i, _) in t.match_indices(prefix) {
            // The prefix must start a word, so "task-..." is not "sk-...".
            let boundary = t[..i].chars().next_back().is_none_or(|c| !c.is_ascii_alphanumeric());
            if !boundary {
                continue;
            }
            let rest = &t[i + prefix.len()..];
            let run: Vec<char> = rest.chars().take_while(|&c| is_token_char(c)).collect();
            if upper_digit {
                let n = run
                    .iter()
                    .take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                    .count();
                if n >= min {
                    return true;
                }
            } else if run.len() >= min {
                return true;
            }
        }
    }
    false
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
    if prev_sep || !(13..=19).contains(&digits.len()) {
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

fn is_high_entropy_token(t: &str) -> bool {
    let len = t.chars().count();
    if !(24..=200).contains(&len) || t.chars().any(char::is_whitespace) {
        return false;
    }
    if t.contains("://") || looks_like_path(t) || looks_like_email(t) {
        return false;
    }
    if t.chars().all(|c| c.is_ascii_hexdigit()) || is_uuid_shaped(t) {
        return false;
    }
    let classes = [
        t.chars().any(|c| c.is_uppercase()),
        t.chars().any(|c| c.is_lowercase()),
        t.chars().any(|c| c.is_ascii_digit()),
        t.chars().any(|c| !c.is_alphanumeric()),
    ]
    .iter()
    .filter(|&&x| x)
    .count();
    classes >= 3 && shannon_entropy(t) >= 3.5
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

fn is_color(t: &str) -> bool {
    if let Some(hex) = t.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit());
    }
    let lower = t.to_ascii_lowercase();
    let inner = ["rgba(", "rgb(", "hsla(", "hsl("]
        .iter()
        .find_map(|p| lower.strip_prefix(p))
        .and_then(|r| r.strip_suffix(')'));
    let Some(inner) = inner else { return false };
    let parts: Vec<&str> = inner
        .split(|c: char| c == ',' || c == '/' || c.is_whitespace())
        .filter(|p| !p.is_empty())
        .collect();
    (3..=4).contains(&parts.len())
        && parts.iter().all(|p| {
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
            format!("glpat-{}", "q".repeat(20)),
            format!("sk-ant-{}", "k7".repeat(20)),
            "xoxb-123-456-abc".to_string(),
            "AKIAIOSFODNN7EXAMPLE".to_string(),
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
        assert_eq!(detect_secret("aZ3$kP9!qL2@xV7#mN4%tR8&"), Some(SecretKind::Token));
    }

    #[test]
    fn does_not_flag_common_non_secrets() {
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
}
