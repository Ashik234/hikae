//! Snippet placeholders (spec S3): `{date}`, `{time}`, `{clipboard}` and `{cursor}` in items
//! on the Snippets board, filled when they are pasted. Never logs snippet or clipboard text.

use unicode_segmentation::UnicodeSegmentation;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Globalization::{DATE_SHORTDATE, GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::PCWSTR;

use crate::clipboard::{self, ClipError};

/// More Left presses than this and `{cursor}` is skipped (the caret stays at the end).
pub const MAX_CURSOR_PRESSES: usize = 2000;

/// `LOCALE_NAME_USER_DEFAULT` (NULL): the user's locale.
const LOCALE_NAME_USER_DEFAULT: PCWSTR = PCWSTR::null();

/// The values placeholders are filled with, captured once per paste (or per queue).
/// Deliberately not `Debug`: it holds clipboard text.
#[derive(Clone)]
pub struct Fill {
    pub date: String,
    pub time: String,
    pub clipboard: String,
}

impl Fill {
    /// The date and time now (the user's short formats) and, only when `need_clipboard`,
    /// the clipboard's text: empty when it has none, is flagged private or cannot be read.
    /// Call it before Hikae writes the clipboard.
    pub fn capture(need_clipboard: bool) -> Fill {
        // SAFETY: plain Win32 query.
        let now = unsafe { GetLocalTime() };
        let clipboard = if need_clipboard {
            match clipboard::read_text_unless_private() {
                Ok(text) => text.unwrap_or_default(),
                Err(e) => {
                    let kind = match e {
                        ClipError::Busy => "busy",
                        ClipError::Win32(_) => "win32",
                    };
                    log::warn!("snippet: reading the clipboard failed ({kind}); {{clipboard}} left empty");
                    String::new()
                }
            }
        } else {
            String::new()
        };
        Fill { date: short_date(&now), time: short_time(&now), clipboard }
    }
}

/// A snippet's text with its placeholders filled.
#[derive(Debug, PartialEq, Eq)]
pub struct Expanded {
    pub text: String,
    /// Left presses that put the caret on the first `{cursor}`: the user-perceived
    /// characters (grapheme clusters, CRLF one) after it. `None` without a `{cursor}`, or
    /// above [`MAX_CURSOR_PRESSES`].
    pub cursor_left: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Name {
    Date,
    Time,
    Clipboard,
    Cursor,
}

const NAMES: [(&str, Name); 4] =
    [("date", Name::Date), ("time", Name::Time), ("clipboard", Name::Clipboard), ("cursor", Name::Cursor)];

/// A known name (any case) and its closing brace at the start of `s`: the name and the
/// length of `name}`.
fn known_at(s: &str) -> Option<(Name, usize)> {
    NAMES.iter().find_map(|&(word, name)| {
        let matched = s.get(..word.len()).is_some_and(|w| w.eq_ignore_ascii_case(word))
            && s.as_bytes().get(word.len()) == Some(&b'}');
        matched.then_some((name, word.len() + 1))
    })
}

enum Piece<'a> {
    Text(&'a str),
    Placeholder(Name),
}

/// One left-to-right scan of `text`: `{{name}}` with a known name gives the literal
/// `{name}`, a known `{name}` (any case) a placeholder, and every other character, braces
/// included, is text.
fn scan<'a>(text: &'a str, mut on: impl FnMut(Piece<'a>)) {
    let mut rest = text;
    while let Some(pos) = rest.find('{') {
        if pos > 0 {
            on(Piece::Text(&rest[..pos]));
        }
        let brace = &rest[pos..];
        if let Some(inner) = brace.strip_prefix("{{")
            && let Some((_, len)) = known_at(inner)
            && inner.as_bytes().get(len) == Some(&b'}')
        {
            // `{{name}}` → `{name}`, its case kept: the brace before `inner` and `name}`.
            on(Piece::Text(&brace[1..2 + len]));
            rest = &inner[len + 1..];
        } else if let Some((name, len)) = known_at(&brace[1..]) {
            on(Piece::Placeholder(name));
            rest = &brace[1 + len..];
        } else {
            on(Piece::Text("{"));
            rest = &brace[1..];
        }
    }
    if !rest.is_empty() {
        on(Piece::Text(rest));
    }
}

/// Fills `text`'s placeholders from `fill`. Only the first `{cursor}` sets the caret mark;
/// every `{cursor}` is removed.
pub fn expand(text: &str, fill: &Fill) -> Expanded {
    let mut out = String::with_capacity(text.len());
    let mut mark = None;
    scan(text, |piece| match piece {
        Piece::Text(t) => out.push_str(t),
        Piece::Placeholder(Name::Date) => out.push_str(&fill.date),
        Piece::Placeholder(Name::Time) => out.push_str(&fill.time),
        Piece::Placeholder(Name::Clipboard) => out.push_str(&fill.clipboard),
        Piece::Placeholder(Name::Cursor) => {
            mark.get_or_insert(out.len());
        }
    });
    let cursor_left = mark
        .map(|m| out[m..].graphemes(true).take(MAX_CURSOR_PRESSES + 1).count())
        .filter(|&n| n <= MAX_CURSOR_PRESSES);
    Expanded { text: out, cursor_left }
}

/// Whether `text` has a `{clipboard}` placeholder (any case; not the escaped `{{clipboard}}`).
pub fn mentions_clipboard(text: &str) -> bool {
    let mut found = false;
    scan(text, |piece| found |= matches!(piece, Piece::Placeholder(Name::Clipboard)));
    found
}

/// The first `n` UTF-16 units of `buf` (a count from a Win32 call that includes the NUL).
fn from_wide(buf: &[u16], n: i32) -> Option<String> {
    let len = usize::try_from(n).ok().filter(|&n| n > 0)?.min(buf.len());
    let units = &buf[..len];
    Some(String::from_utf16_lossy(units.strip_suffix(&[0]).unwrap_or(units)))
}

/// `st`'s date in the user's short date format (`GetDateFormatEx`, `DATE_SHORTDATE`);
/// ISO `yyyy-MM-dd` if Windows cannot format it.
pub fn short_date(st: &SYSTEMTIME) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: `st` and `buf` outlive the call; NULL locale, format and calendar mean the
    // user's defaults.
    let n = unsafe {
        GetDateFormatEx(
            LOCALE_NAME_USER_DEFAULT,
            DATE_SHORTDATE,
            Some(std::ptr::from_ref(st)),
            PCWSTR::null(),
            Some(&mut buf),
            PCWSTR::null(),
        )
    };
    from_wide(&buf, n).unwrap_or_else(|| {
        log::warn!("snippet: formatting the date failed");
        format!("{:04}-{:02}-{:02}", st.wYear, st.wMonth, st.wDay)
    })
}

/// `st`'s time in the user's short time format without seconds (`GetTimeFormatEx`,
/// `TIME_NOSECONDS`); `HH:mm` if Windows cannot format it.
pub fn short_time(st: &SYSTEMTIME) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: `st` and `buf` outlive the call; a NULL locale and format mean the user's.
    let n = unsafe {
        GetTimeFormatEx(LOCALE_NAME_USER_DEFAULT, TIME_NOSECONDS, Some(std::ptr::from_ref(st)), PCWSTR::null(), Some(&mut buf))
    };
    from_wide(&buf, n).unwrap_or_else(|| {
        log::warn!("snippet: formatting the time failed");
        format!("{:02}:{:02}", st.wHour, st.wMinute)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill() -> Fill {
        Fill { date: "2026/12/11".into(), time: "13:05".into(), clipboard: "CLIP".into() }
    }

    fn ex(text: &str) -> (String, Option<usize>) {
        let e = expand(text, &fill());
        (e.text, e.cursor_left)
    }

    #[test]
    fn date_and_time_any_case() {
        assert_eq!(ex("Hi {DATE} at {time}"), ("Hi 2026/12/11 at 13:05".into(), None));
    }

    #[test]
    fn clipboard_any_case() {
        assert_eq!(ex("{Clipboard}!").0, "CLIP!");
    }

    #[test]
    fn cursor_is_removed_and_counted() {
        assert_eq!(ex("a{cursor}bc"), ("abc".into(), Some(2)));
    }

    #[test]
    fn only_the_first_cursor_counts() {
        assert_eq!(ex("a{CURSOR}b{cursor}c"), ("abc".into(), Some(2)));
    }

    #[test]
    fn cursor_counts_filled_values() {
        assert_eq!(ex("{cursor} {date}").1, Some(11));
    }

    #[test]
    fn doubled_known_name_is_literal() {
        assert_eq!(ex("{{date}}"), ("{date}".into(), None));
        assert_eq!(ex("{{cursor}}"), ("{cursor}".into(), None));
        assert_eq!(ex("{{Time}}"), ("{Time}".into(), None));
    }

    #[test]
    fn other_braces_are_unchanged() {
        for s in ["{unknown} {", "}}", "}", "{{", "{{unknown}}", "{", "{date", "x{{}}y"] {
            assert_eq!(ex(s), (s.to_string(), None), "{s:?}");
        }
    }

    #[test]
    fn cursor_counts_graphemes_crlf_as_one() {
        assert_eq!(ex("x{cursor}é👍🏽\r\nb"), ("xé👍🏽\r\nb".into(), Some(4)));
        assert_eq!(ex("{cursor}e\u{301}").1, Some(1));
    }

    #[test]
    fn cursor_over_the_limit_is_skipped() {
        let at_limit = format!("{{cursor}}{}", "a".repeat(MAX_CURSOR_PRESSES));
        assert_eq!(ex(&at_limit).1, Some(MAX_CURSOR_PRESSES));
        let over = format!("{{cursor}}{}", "a".repeat(MAX_CURSOR_PRESSES + 1));
        let (text, left) = ex(&over);
        assert_eq!((text.len(), left), (MAX_CURSOR_PRESSES + 1, None));
    }

    #[test]
    fn cursor_at_the_end_needs_no_presses() {
        assert_eq!(ex("abc{cursor}"), ("abc".into(), Some(0)));
    }

    #[test]
    fn filled_values_are_not_expanded_again() {
        let f = Fill { clipboard: "{cursor}{date}".into(), ..fill() };
        let e = expand("{clipboard}", &f);
        assert_eq!((e.text.as_str(), e.cursor_left), ("{cursor}{date}", None));
    }

    #[test]
    fn json_snippet_braces() {
        assert_eq!(ex(r#"{"when": "{date}"}"#).0, r#"{"when": "2026/12/11"}"#);
        assert_eq!(ex(r#"{"a":{"b":1}}"#), (r#"{"a":{"b":1}}"#.into(), None));
    }

    #[test]
    fn non_ascii_after_a_brace_does_not_panic() {
        assert_eq!(ex("{é} {日付}"), ("{é} {日付}".into(), None));
    }

    #[test]
    fn mentions_clipboard_only_for_the_placeholder() {
        assert!(mentions_clipboard("x {CLIPBOARD}"));
        assert!(!mentions_clipboard("{clip}"));
        assert!(!mentions_clipboard("{{clipboard}}"), "an escaped name is literal text");
        assert!(!mentions_clipboard("{date} {cursor}"));
    }

    fn st(y: u16, mo: u16, d: u16, h: u16, mi: u16, s: u16) -> SYSTEMTIME {
        SYSTEMTIME { wYear: y, wMonth: mo, wDay: d, wHour: h, wMinute: mi, wSecond: s, ..Default::default() }
    }

    #[test]
    fn short_date_uses_the_locale_format() {
        let d = short_date(&st(2026, 12, 11, 13, 5, 59));
        assert!(d.contains("11"), "{d}");
        assert!(d.contains("2026") || d.contains("26"), "{d}");
    }

    #[test]
    fn short_time_has_no_seconds() {
        let t = short_time(&st(2026, 12, 11, 13, 5, 59));
        assert!(t.contains("05"), "{t}");
        assert!(!t.contains("59"), "{t}");
    }
}
