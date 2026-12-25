// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! version.txt: a platform, a tab and its version per line (`macOS<TAB>0.8.0`,
//! `Windows<TAB>0.8.0`, `wasm<TAB>0.8.0`), and comparing versions.

/// This platform's name in version.txt and in the zip's file name; empty on a system version.txt has no line for.
pub const PLATFORM: &str = platform_of(std::env::consts::OS);

/// The name in version.txt of the system `os` (`std::env::consts::OS`), empty for one it has no line for: such a system never takes another one's version.
pub const fn platform_of(os: &str) -> &'static str {
    match os.as_bytes() {
        b"windows" => "Windows",
        b"linux" => "Linux",
        b"macos" => "macOS",
        b"android" => "Android",
        b"ios" => "iOS",
        _ => "",
    }
}

/// `platform`'s version in the text of version.txt (none for the empty name of a system it has no line for).
pub fn find(text: &str, platform: &str) -> Option<String> {
    if platform.is_empty() {
        return None;
    }
    text.lines()
        .filter_map(|line| line.trim_end_matches('\r').split_once('\t'))
        .find(|(name, _)| name.trim() == platform)
        .map(|(_, version)| version.trim().to_string())
        .filter(|v| valid(v))
}

/// Digits and dots only (`0.9.0`): the version goes into a file name and a URL.
pub fn valid(version: &str) -> bool {
    !version.is_empty() && version.split('.').all(|part| !part.is_empty() && part.len() <= 9 && part.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether `candidate` is newer than `current`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    parts(candidate) > parts(current)
}

fn parts(version: &str) -> Vec<u64> {
    let mut parts: Vec<u64> = version.split('.').map(|p| p.trim().parse().unwrap_or(0)).collect();
    while parts.len() > 1 && parts.last() == Some(&0) {
        parts.pop();
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_platform() {
        let text = "Windows\t0.8.1\r\nmacOS\t0.9.0\r\nwasm\t0.8.0\r\n";
        assert_eq!(find(text, "macOS").as_deref(), Some("0.9.0"));
        assert_eq!(find(text, "Windows").as_deref(), Some("0.8.1"));
        assert_eq!(find(text, "Linux"), None);
        assert_eq!(find("macOS\t../../etc\n", "macOS"), None);
    }

    /// Each system reads its own line and no other's: Android once read macOS's. One without a line has no newer version.
    #[test]
    fn each_system_reads_its_own_line() {
        let text = "Windows\t1.0.1\nmacOS\t1.0.2\nwasm\t1.0.3\nLinux\t1.0.4\nAndroid\t1.0.5\niOS\t1.0.6\n";
        for (os, version) in [("windows", "1.0.1"), ("macos", "1.0.2"), ("linux", "1.0.4"), ("android", "1.0.5"), ("ios", "1.0.6")] {
            assert_eq!(find(text, platform_of(os)).as_deref(), Some(version), "{os}");
        }
        assert_eq!(find("macOS\t1.0.2\n", platform_of("android")), None, "no line of its own");
        for os in ["freebsd", "", "unknown"] {
            assert_eq!(find(text, platform_of(os)), None, "{os:?}");
            assert_eq!(find("\t9.9.9\n", platform_of(os)), None, "{os:?}: a line without a name");
        }
        assert_eq!(PLATFORM, platform_of(std::env::consts::OS));
    }

    #[test]
    fn compares_numbers_not_text() {
        assert!(is_newer("0.9.0", "0.8.0"));
        assert!(is_newer("0.10.0", "0.9.0"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("0.8.0", "0.8.0"));
        assert!(!is_newer("0.8.0", "0.8"));
        assert!(!is_newer("0.8.0", "0.8.1"));
    }
}
