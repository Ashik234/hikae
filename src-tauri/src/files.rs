//! Copied files: helpers for the path lists of `file` items. Hikae stores paths only, never
//! file contents. Never logs a path.

use crate::store::MAX_TEXT_BYTES;

/// The most paths one file item keeps; a larger drop keeps the first ones.
pub const MAX_FILES: usize = 1000;

/// A Windows path split into its last part and the folder holding it: `(name, folder)`.
/// A drive root keeps its backslash as the folder (`C:\a.txt` -> `("a.txt", "C:\")`), and a
/// bare root is all name (`D:\` -> `("D:\", "")`).
pub fn split_path(p: &str) -> (String, String) {
    let is_sep = |c: char| c == '\\' || c == '/';
    // A trailing separator does not start an empty name (`C:\dir\` is "dir").
    let trimmed = p.trim_end_matches(is_sep);
    if trimmed.is_empty() || trimmed.ends_with(':') {
        return (p.to_string(), String::new());
    }
    let Some(i) = trimmed.rfind(is_sep) else {
        return (trimmed.to_string(), String::new());
    };
    let name = &trimmed[i + 1..];
    let folder = &trimmed[..i];
    // `C:` alone is the drive's current folder, so a root keeps its separator.
    let folder = if folder.is_empty() || folder.ends_with(':') { &trimmed[..=i] } else { folder };
    (name.to_string(), folder.to_string())
}

/// Keeps whole paths from the start while there are at most [`MAX_FILES`] and their
/// `\n`-joined text is at most [`MAX_TEXT_BYTES`]; returns the kept paths and how many were
/// dropped.
pub fn cap_paths(mut paths: Vec<String>) -> (Vec<String>, u32) {
    let mut joined = 0usize;
    let mut keep = 0;
    for p in paths.iter().take(MAX_FILES) {
        let next = joined + usize::from(keep > 0) + p.len();
        if next > MAX_TEXT_BYTES {
            break;
        }
        joined = next;
        keep += 1;
    }
    let dropped = u32::try_from(paths.len() - keep).unwrap_or(u32::MAX);
    paths.truncate(keep);
    (paths, dropped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(p: &str, name: &str, folder: &str) {
        assert_eq!(split_path(p), (name.to_string(), folder.to_string()), "{p}");
    }

    #[test]
    fn split_path_cases() {
        check(r"C:\Users\me\a b.txt", "a b.txt", r"C:\Users\me");
        check(r"C:\a.txt", "a.txt", r"C:\");
        check(r"\\srv\share\x.pdf", "x.pdf", r"\\srv\share");
        check(r"D:\", r"D:\", "");
        check(r"C:\Users\me\folder", "folder", r"C:\Users\me");
    }

    #[test]
    fn split_path_odd_input_never_panics() {
        check("", "", "");
        check("name.txt", "name.txt", "");
        check(r"C:\Users\me\folder\", "folder", r"C:\Users\me");
        check(r"D:\データ\写真 1.png", "写真 1.png", r"D:\データ");
        check(r"\a.txt", "a.txt", r"\");
    }

    #[test]
    fn cap_paths_keeps_at_most_1000() {
        let paths: Vec<String> = (0..1001).map(|n| format!(r"C:\f\{n}.txt")).collect();
        let (kept, dropped) = cap_paths(paths.clone());
        assert_eq!((kept.len(), dropped), (1000, 1));
        assert_eq!(kept[..], paths[..1000]);
    }

    #[test]
    fn cap_paths_keeps_whole_paths_within_the_text_cap() {
        let long = |c: char| c.to_string().repeat(400_000);
        let (kept, dropped) = cap_paths(vec![long('a'), long('b'), long('c')]);
        assert_eq!((kept, dropped), (vec![long('a'), long('b')], 1));
    }

    #[test]
    fn cap_paths_of_nothing() {
        assert_eq!(cap_paths(Vec::new()), (Vec::new(), 0));
    }
}
