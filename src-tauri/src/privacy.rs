#[derive(Default, Clone, Debug)]
pub struct PrivacyFlags {
    pub exclude_monitor: bool,
    pub can_include_history: Option<u32>,
    pub can_upload_cloud: Option<u32>,
    pub viewer_ignore: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    ExcludeMonitor,
    HistoryDisallowed,
    CloudDisallowed,
    ViewerIgnore,
    IgnoredApp,
    Paused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Record,
    Skip(SkipReason),
}

pub const DEFAULT_IGNORE_APPS: &[&str] = &[
    "keepass.exe",
    "keepassxc.exe",
    "1password.exe",
    "bitwarden.exe",
    "enpass.exe",
    "dashlane.exe",
    "nordpass.exe",
];

/// Lowercase file name of a bare name or a Windows/POSIX path.
fn file_name_lower(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_lowercase()
}

pub fn decide(
    flags: &PrivacyFlags,
    source_exe: Option<&str>,
    ignore_list: &[String],
    paused: bool,
) -> Decision {
    if paused {
        return Decision::Skip(SkipReason::Paused);
    }
    if flags.exclude_monitor {
        return Decision::Skip(SkipReason::ExcludeMonitor);
    }
    if flags.can_include_history == Some(0) {
        return Decision::Skip(SkipReason::HistoryDisallowed);
    }
    if flags.can_upload_cloud == Some(0) {
        return Decision::Skip(SkipReason::CloudDisallowed);
    }
    if flags.viewer_ignore {
        return Decision::Skip(SkipReason::ViewerIgnore);
    }
    if let Some(exe) = source_exe {
        let name = file_name_lower(exe);
        if ignore_list.iter().any(|e| file_name_lower(e) == name) {
            return Decision::Skip(SkipReason::IgnoredApp);
        }
    }
    Decision::Record
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flags() -> PrivacyFlags { PrivacyFlags::default() }
    fn ig() -> Vec<String> { vec!["keepass.exe".into()] }

    #[test] fn records_plain_content() { assert!(matches!(decide(&flags(), Some("notepad.exe"), &ig(), false), Decision::Record)); }
    #[test] fn skips_exclude_monitor() { let f = PrivacyFlags { exclude_monitor: true, ..flags() }; assert!(matches!(decide(&f, None, &[], false), Decision::Skip(SkipReason::ExcludeMonitor))); }
    #[test] fn skips_history_zero_but_not_one() {
        let zero = PrivacyFlags { can_include_history: Some(0), ..flags() };
        let one  = PrivacyFlags { can_include_history: Some(1), ..flags() };
        assert!(matches!(decide(&zero, None, &[], false), Decision::Skip(SkipReason::HistoryDisallowed)));
        assert!(matches!(decide(&one,  None, &[], false), Decision::Record));
    }
    #[test] fn skips_cloud_zero() { let f = PrivacyFlags { can_upload_cloud: Some(0), ..flags() }; assert!(matches!(decide(&f, None, &[], false), Decision::Skip(SkipReason::CloudDisallowed))); }
    #[test] fn skips_viewer_ignore() { let f = PrivacyFlags { viewer_ignore: true, ..flags() }; assert!(matches!(decide(&f, None, &[], false), Decision::Skip(SkipReason::ViewerIgnore))); }
    #[test] fn ignore_list_is_case_insensitive() { assert!(matches!(decide(&flags(), Some("KeePass.EXE"), &ig(), false), Decision::Skip(SkipReason::IgnoredApp))); }
    #[test] fn ignore_list_matches_full_path() { assert!(matches!(decide(&flags(), Some(r"C:\Program Files\KeePass\KeePass.EXE"), &ig(), false), Decision::Skip(SkipReason::IgnoredApp))); }
    #[test] fn paused_skips_everything() { assert!(matches!(decide(&flags(), Some("notepad.exe"), &ig(), true), Decision::Skip(SkipReason::Paused))); }
}
