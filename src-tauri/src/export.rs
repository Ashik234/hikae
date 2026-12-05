//! Saving an image item as a file: names, folders and the temp-file cleanup.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath};

/// Temp files older than this are removed at startup.
pub const TEMP_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// `Hikae-YYYY-MM-DD-HHMMSS.png` from a local (year, month, day, hour, minute, second).
pub fn file_name(local: (i32, u32, u32, u32, u32, u32)) -> String {
    let (y, mo, d, h, mi, s) = local;
    format!("Hikae-{y:04}-{mo:02}-{d:02}-{h:02}{mi:02}{s:02}.png")
}

/// The current local time as `file_name` takes it.
pub fn local_now() -> (i32, u32, u32, u32, u32, u32) {
    // SAFETY: plain Win32 query returning a value.
    let t = unsafe { GetLocalTime() };
    (
        i32::from(t.wYear),
        u32::from(t.wMonth),
        u32::from(t.wDay),
        u32::from(t.wHour),
        u32::from(t.wMinute),
        u32::from(t.wSecond),
    )
}

/// Writes `bytes` to `name` inside `dir`, or `stem-2.png`, `stem-3.png`, ... when that name
/// is taken. The file is created exclusively, so two saves can never overwrite each other.
pub fn write_unique(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::{ErrorKind, Write};
    let stem = name.strip_suffix(".png").unwrap_or(name);
    for n in 1u32.. {
        let path = if n == 1 { dir.join(name) } else { dir.join(format!("{stem}-{n}.png")) };
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                if let Err(e) = f.write_all(bytes) {
                    drop(f);
                    let _ = std::fs::remove_file(&path);
                    return Err(e);
                }
                return Ok(path);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!("the name counter does not run out")
}

/// The user's Downloads folder (`FOLDERID_Downloads`).
pub fn downloads_dir() -> Result<PathBuf, String> {
    // SAFETY: the returned string is copied out and then freed with CoTaskMemFree.
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).map_err(|e| e.to_string())?;
        let dir = p.to_string().map_err(|e| e.to_string());
        CoTaskMemFree(Some(p.0 as *const _));
        dir.map(PathBuf::from)
    }
}

/// `%TEMP%\Hikae`.
pub fn temp_dir() -> PathBuf {
    std::env::temp_dir().join("Hikae")
}

/// Deletes files in `dir` last modified more than `max_age` before `now`; returns how many.
pub fn clean_old(dir: &Path, now: SystemTime, max_age: Duration) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            let old = e
                .metadata()
                .ok()
                .filter(|m| m.is_file())
                .and_then(|m| m.modified().ok())
                .and_then(|t| now.duration_since(t).ok())
                .is_some_and(|age| age > max_age);
            old && std::fs::remove_file(e.path()).is_ok()
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_name_format() {
        assert_eq!(file_name((2026, 12, 5, 14, 32, 7)), "Hikae-2026-12-05-143207.png");
    }

    #[test]
    fn write_unique_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(write_unique(dir.path(), "a.png", b"one").unwrap(), dir.path().join("a.png"));
        assert_eq!(write_unique(dir.path(), "a.png", b"two").unwrap(), dir.path().join("a-2.png"));
        assert_eq!(write_unique(dir.path(), "a.png", b"three").unwrap(), dir.path().join("a-3.png"));
        assert_eq!(std::fs::read(dir.path().join("a.png")).unwrap(), b"one");
        assert_eq!(std::fs::read(dir.path().join("a-2.png")).unwrap(), b"two");
    }

    #[test]
    fn clean_old_removes_only_old_files() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("old.png");
        let fresh = dir.path().join("fresh.png");
        std::fs::write(&old, b"x").unwrap();
        std::fs::write(&fresh, b"x").unwrap();
        let set = |p: &Path, t: SystemTime| {
            std::fs::File::options().write(true).open(p).unwrap().set_modified(t).unwrap();
        };
        let now = SystemTime::now();
        set(&old, now - Duration::from_secs(25 * 3600));
        set(&fresh, now - Duration::from_secs(3600));
        assert_eq!(clean_old(dir.path(), now, TEMP_MAX_AGE), 1);
        assert!(!old.exists());
        assert!(fresh.exists());
    }

    #[test]
    fn clean_old_ignores_a_missing_dir() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(clean_old(&dir.path().join("nope"), SystemTime::now(), TEMP_MAX_AGE), 0);
    }
}
