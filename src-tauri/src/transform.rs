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
    ColorHex,
    ColorRgb,
    ColorHsl,
    JsonPretty,
    JsonMinify,
    /// A file item's paths (one per line) as their file names, one per line.
    FileNames,
    /// A file item's paths (one per line), each in double quotes, space-separated (for a
    /// command line).
    FilePathsQuoted,
    /// A Snippets board item as stored, its placeholders not filled (the identity here).
    NoPlaceholders,
}

/// Applies `t` to `text`. `title` is only used by `MarkdownLink` (the link's fetched title).
pub fn apply(t: Transform, text: &str, title: Option<&str>) -> String {
    // Whitespace-only text has nothing to reshape: every transform but the identities
    // (Plain, NoPlaceholders) and MarkdownLink (below) gives "".
    if !matches!(t, Transform::Plain | Transform::NoPlaceholders | Transform::MarkdownLink) && text.trim().is_empty() {
        return String::new();
    }
    match t {
        Transform::Plain | Transform::NoPlaceholders => text.to_string(),
        Transform::Upper => text.to_uppercase(),
        Transform::Lower => text.to_lowercase(),
        Transform::Title => title_case(text),
        Transform::Trimmed => trimmed(text),
        Transform::OneLine => text.split_whitespace().collect::<Vec<_>>().join(" "),
        Transform::MarkdownLink => {
            let url = text.trim();
            let label = title.map(str::trim).filter(|t| !t.is_empty()).unwrap_or(url);
            let label = label.replace('[', "\\[").replace(']', "\\]");
            let url = url.replace(' ', "%20").replace(')', "%29");
            if url.is_empty() { String::new() } else { format!("[{label}]({url})") }
        }
        // Not a colour / not JSON: the text comes back unchanged.
        Transform::ColorHex | Transform::ColorRgb | Transform::ColorHsl => {
            match crate::colorfmt::parse_color(text) {
                Some(c) => match t {
                    Transform::ColorHex => crate::colorfmt::to_hex(c),
                    Transform::ColorRgb => crate::colorfmt::to_rgb(c),
                    _ => crate::colorfmt::to_hsl(c),
                },
                None => text.to_string(),
            }
        }
        Transform::JsonPretty | Transform::JsonMinify => {
            let indent = (t == Transform::JsonPretty).then_some(2);
            crate::jsonfmt::reflow(text, indent).unwrap_or_else(|| text.to_string())
        }
        Transform::FileNames => path_lines(text).map(file_name).collect::<Vec<_>>().join("\r\n"),
        Transform::FilePathsQuoted => path_lines(text).map(quoted_path).collect::<Vec<_>>().join(" "),
    }
}

/// The non-empty lines of a file item's text (its paths).
fn path_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|l| !l.trim().is_empty())
}

/// The path's last component; a path without one (a drive root) is kept whole.
fn file_name(path: &str) -> &str {
    std::path::Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or(path)
}

/// `path` in double quotes. Trailing backslashes are doubled so the closing quote is not
/// read as escaped (`"E:\\"`). A Windows path cannot contain a quote itself.
fn quoted_path(path: &str) -> String {
    let trailing = path.len() - path.trim_end_matches('\\').len();
    format!("\"{path}{}\"", "\\".repeat(trailing))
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

/// Keeps each line's leading indentation, collapses runs of spaces and tabs between
/// words to one space, trims line ends, keeps at most one blank line in a row and trims
/// the whole text (which removes the first line's indentation).
fn trimmed(text: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in text.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        let line = line.trim_end_matches([' ', '\t']);
        let body = line.trim_start_matches([' ', '\t']);
        let indent = &line[..line.len() - body.len()];
        let body = body.split([' ', '\t']).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
        let line = if body.is_empty() { String::new() } else { format!("{indent}{body}") };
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
        // Rule R4 keeps each line's indentation, so the single space before "c" stays.
        assert_eq!(apply(Transform::Trimmed, "  a \t  b  \n\n\n\n c\t \n", None), "a b\n\n c");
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

    #[test]
    fn colour_and_json_transforms() {
        assert_eq!(apply(Transform::ColorHex, "#5b5bd6", None), "#5B5BD6");
        assert_eq!(apply(Transform::ColorRgb, "not a colour", None), "not a colour");
        assert_eq!(apply(Transform::JsonMinify, "{ \"a\" : 1 }", None), "{\"a\":1}");
        assert_eq!(apply(Transform::JsonPretty, "[1,", None), "[1,");
        let t: Transform = serde_json::from_str("\"jsonPretty\"").unwrap();
        assert_eq!(t, Transform::JsonPretty);
        let t: Transform = serde_json::from_str("\"colorHsl\"").unwrap();
        assert_eq!(t, Transform::ColorHsl);
    }

    #[test]
    fn file_names_and_quoted_paths() {
        let paths = "C:\\a\\x.txt\nD:\\y z.pdf";
        assert_eq!(apply(Transform::FileNames, paths, None), "x.txt\r\ny z.pdf");
        assert_eq!(apply(Transform::FilePathsQuoted, paths, None), "\"C:\\a\\x.txt\" \"D:\\y z.pdf\"");
        assert_eq!(apply(Transform::FileNames, "C:\\a\\x.txt", None), "x.txt");
        // A drive root has no file name: it stays whole.
        assert_eq!(apply(Transform::FileNames, "E:\\", None), "E:\\");
        // A trailing backslash would escape the closing quote on a command line: doubled.
        assert_eq!(apply(Transform::FilePathsQuoted, "E:\\\nC:\\a", None), "\"E:\\\\\" \"C:\\a\"");
        let t: Transform = serde_json::from_str("\"fileNames\"").unwrap();
        assert_eq!(t, Transform::FileNames);
        let t: Transform = serde_json::from_str("\"filePathsQuoted\"").unwrap();
        assert_eq!(t, Transform::FilePathsQuoted);
    }

    #[test]
    fn no_placeholders_is_the_identity() {
        assert_eq!(apply(Transform::NoPlaceholders, "{date}", None), "{date}");
        assert_eq!(apply(Transform::NoPlaceholders, " {cursor}\n ", None), " {cursor}\n ");
        assert_eq!(apply(Transform::NoPlaceholders, "  ", None), "  ");
        let t: Transform = serde_json::from_str("\"noPlaceholders\"").unwrap();
        assert_eq!(t, Transform::NoPlaceholders);
    }

    #[test]
    fn trimmed_keeps_indentation() {
        assert_eq!(apply(Transform::Trimmed, "a\n    b  c\t\td", None), "a\n    b c d");
    }

    #[test]
    fn markdown_link_escapes() {
        assert_eq!(
            apply(Transform::MarkdownLink, "https://x.y/a b(c)", Some("A [b]")),
            r"[A \[b\]](https://x.y/a%20b(c%29)"
        );
    }

    #[test]
    fn empty_and_whitespace_only_text() {
        use Transform::*;
        for t in [Plain, Upper, Lower, Title, Trimmed, OneLine] {
            // Plain is the identity; every other transform reduces whitespace-only text to "".
            let want = if t == Plain { "  \n " } else { "" };
            assert_eq!(apply(t, "", None), "");
            assert_eq!(apply(t, "  \n ", None), want, "{t:?}");
        }
        // Markdown link: an empty URL gives an empty string; otherwise the URL form.
        assert_eq!(apply(MarkdownLink, "", Some("T")), "");
        assert_eq!(apply(MarkdownLink, "  ", None), "");
    }
}
