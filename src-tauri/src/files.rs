//! Copied files: helpers for the path lists of `file` items. Hikae stores paths only, never
//! file contents. Never logs a path.

use std::collections::HashMap;
use std::path::{Component, Path, Prefix};

use crate::store::MAX_TEXT_BYTES;

/// The most paths one file item keeps; a larger drop keeps the first ones.
pub const MAX_FILES: usize = 1000;

/// The most paths one call checks on disk; later paths are unknown (counted as present).
pub const MAX_PROBES: usize = 50;

/// Where a path lives, read from its text alone (the filesystem is not touched).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathPlace {
    /// A UNC or device path (`\\host\share`, `\\?\UNC\…`, `\\.\…`): never probed, since
    /// checking it opens SMB to that host and sends the user's credentials.
    Network,
    /// A path on a drive letter (upper case); probed unless it is a mapped network drive.
    Drive(u8),
    /// Anything else (a relative path, or one rooted on the current drive).
    Local,
}

/// Classifies `p` without touching the filesystem.
pub fn path_place(p: &Path) -> PathPlace {
    let is_sep = |b: u8| b == b'\\' || b == b'/';
    if let [a, b, ..] = p.as_os_str().as_encoded_bytes()
        && is_sep(*a)
        && is_sep(*b)
    {
        return PathPlace::Network;
    }
    match p.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(d) | Prefix::VerbatimDisk(d) => PathPlace::Drive(d.to_ascii_uppercase()),
            Prefix::UNC(..) | Prefix::VerbatimUNC(..) | Prefix::DeviceNS(_) | Prefix::Verbatim(_) => PathPlace::Network,
        },
        _ => PathPlace::Local,
    }
}

/// Whether drive `letter`'s root is a mapped network drive (`GetDriveTypeW` = `DRIVE_REMOTE`).
fn drive_is_remote(letter: u8) -> bool {
    use windows::Win32::Storage::FileSystem::GetDriveTypeW;
    use windows::core::HSTRING;
    /// `DRIVE_REMOTE` (WinBase.h).
    const DRIVE_REMOTE: u32 = 4;
    let root = HSTRING::from(format!("{}:\\", char::from(letter)));
    // SAFETY: `root` is a valid null-terminated wide string that outlives the call.
    unsafe { GetDriveTypeW(&root) == DRIVE_REMOTE }
}

/// Whether each of `paths` exists, checking at most [`MAX_PROBES`] of them: `None` (unknown)
/// for a network path (UNC, or on a mapped network drive) and for every path past the cap.
/// Callers count unknown as present. Each drive's type is read once per call.
pub fn probe_paths<P: AsRef<Path>>(paths: &[P]) -> Vec<Option<bool>> {
    probe_paths_with(paths, drive_is_remote, |p| p.exists())
}

/// [`probe_paths`] with the drive-type check and the existence check passed in.
pub(crate) fn probe_paths_with<P: AsRef<Path>>(
    paths: &[P],
    mut is_remote: impl FnMut(u8) -> bool,
    exists: impl Fn(&Path) -> bool,
) -> Vec<Option<bool>> {
    let mut remote: HashMap<u8, bool> = HashMap::new();
    paths
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let p = p.as_ref();
            let probe = i < MAX_PROBES
                && match path_place(p) {
                    PathPlace::Network => false,
                    PathPlace::Drive(d) => !*remote.entry(d).or_insert_with(|| is_remote(d)),
                    PathPlace::Local => true,
                };
            probe.then(|| exists(p))
        })
        .collect()
}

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

    #[test]
    fn path_place_cases() {
        let place = |p: &str| path_place(Path::new(p));
        for unc in [
            r"\\srv\share\a.txt",
            "//srv/share/a.txt",
            r"\/srv\share\a.txt",
            r"\\?\UNC\srv\share\a.txt",
            r"\\.\pipe\x",
            r"\\?\C:\a.txt",
            r"\\?\Volume{0}\a.txt",
        ] {
            assert_eq!(place(unc), PathPlace::Network, "{unc}");
        }
        assert_eq!(place(r"C:\a.txt"), PathPlace::Drive(b'C'));
        assert_eq!(place("d:/a.txt"), PathPlace::Drive(b'D'));
        assert_eq!(place(r"rel\a.txt"), PathPlace::Local);
        assert_eq!(place(r"\a.txt"), PathPlace::Local);
    }

    #[test]
    fn a_unc_path_is_never_probed() {
        let never = |_: &Path| -> bool { panic!("probed a network path") };
        let got = probe_paths_with(&[r"\\srv\share\a.txt", r"\\?\UNC\srv\share\b.txt"], |_| false, never);
        assert_eq!(got, [None, None]);
        // The real check too: no network is touched, so it answers at once.
        assert_eq!(probe_paths(&[r"\\nonexistent.invalid\share\a.txt"]), [None]);
    }

    #[test]
    fn a_remote_drive_is_not_probed_and_each_drive_is_checked_once() {
        let mut asked = Vec::new();
        let paths = [r"Z:\a.txt", r"z:\b.txt", r"C:\c.txt", r"C:\d.txt"];
        let got = probe_paths_with(
            &paths,
            |d| {
                asked.push(d);
                d == b'Z'
            },
            |_| true,
        );
        assert_eq!(got, [None, None, Some(true), Some(true)]);
        assert_eq!(asked, [b'Z', b'C']);
    }

    #[test]
    fn a_local_path_is_probed() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real.txt");
        std::fs::write(&real, b"x").unwrap();
        let gone = dir.path().join("gone.txt");
        assert_eq!(probe_paths(&[gone, real]), [Some(false), Some(true)]);
    }

    #[test]
    fn at_most_50_paths_are_probed() {
        let paths: Vec<String> = (0..60).map(|n| format!(r"C:\many\{n}.txt")).collect();
        let probed = std::cell::Cell::new(0);
        let got = probe_paths_with(&paths, |_| false, |_| {
            probed.set(probed.get() + 1);
            false
        });
        assert_eq!(probed.get(), MAX_PROBES);
        assert_eq!(got, [vec![Some(false); 50], vec![None; 10]].concat());
    }
}
