use crate::model::{Detected, ItemKind};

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
}
