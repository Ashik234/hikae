//! Text transforms for the popup's "Paste as…" submenu. Pure functions: the stored item
//! is never changed, and neither input nor output is logged.

use serde::Deserialize;

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Transform {
    Plain,
    Upper,
    Lower,
    Title,
    Trimmed,
    OneLine,
    MarkdownLink,
}

/// Applies `t` to `text`. `title` is only used by `MarkdownLink` (the link's fetched title).
pub fn apply(t: Transform, text: &str, title: Option<&str>) -> String {
    match t {
        Transform::Plain => text.to_string(),
        Transform::Upper => text.to_uppercase(),
        Transform::Lower => text.to_lowercase(),
        Transform::Title => title_case(text),
        Transform::Trimmed => trimmed(text),
        Transform::OneLine => text.split_whitespace().collect::<Vec<_>>().join(" "),
        Transform::MarkdownLink => {
            let url = text.trim();
            let label = title.map(str::trim).filter(|t| !t.is_empty()).unwrap_or(url);
            format!("[{label}]({url})")
        }
    }
}

/// First letter of each whitespace-separated word upper-case, the rest lower-case.
fn title_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at_start = true;
    for c in text.chars() {
        if c.is_whitespace() {
            at_start = true;
            out.push(c);
        } else if at_start {
            at_start = false;
            out.extend(c.to_uppercase());
        } else {
            out.extend(c.to_lowercase());
        }
    }
    out
}

/// Trims each line, collapses runs of spaces and tabs to one space, keeps at most one
/// blank line in a row, and trims the ends.
fn trimmed(text: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in text.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        let line = line.split([' ', '\t']).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
        if line.is_empty() && lines.last().is_some_and(String::is_empty) {
            continue;
        }
        lines.push(line);
    }
    lines.join("\n").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upper_and_lower_are_unicode() {
        assert_eq!(apply(Transform::Upper, "straße", None), "STRASSE");
        assert_eq!(apply(Transform::Lower, "ÀB", None), "àb");
    }

    #[test]
    fn title_case_simple() {
        assert_eq!(apply(Transform::Title, "hello wORLD of code", None), "Hello World Of Code");
    }

    #[test]
    fn trimmed_rules() {
        assert_eq!(apply(Transform::Trimmed, "  a \t  b  \n\n\n\n c\t \n", None), "a b\n\nc");
    }

    #[test]
    fn one_line_joins_crlf() {
        assert_eq!(apply(Transform::OneLine, "a\r\n  b\n\tc ", None), "a b c");
    }

    #[test]
    fn markdown_link() {
        assert_eq!(apply(Transform::MarkdownLink, "https://x.y", Some("X")), "[X](https://x.y)");
        assert_eq!(apply(Transform::MarkdownLink, "https://x.y", None), "[https://x.y](https://x.y)");
    }

    #[test]
    fn plain_is_unchanged_and_deserializes_camel_case() {
        assert_eq!(apply(Transform::Plain, " A ", None), " A ");
        let t: Transform = serde_json::from_str("\"markdownLink\"").unwrap();
        assert_eq!(t, Transform::MarkdownLink);
    }
}
