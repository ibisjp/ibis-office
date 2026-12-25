// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Documents of other word processors that are shown read only, never written (一太郎 `.jtd`, Fujitsu OASYS `.oas` `.oa2` #375): which one a file is, its
//! reading, and what is said of it. Every way in (the file, the browser's bytes, the page's first file) asks [`ForeignFormat::detect`] and
//! [`ForeignFormat::read`]; the editor keeps the bytes (`foreign_original`) and the format, and is read only while it has them.

use gpui_kit::SharedString;
use ibis_doc_model::Presentation;

/// Dedicated external application for Ichitaro files (`.jtd`, `.jtt`, `.jttc`; K0293).
/// Uses a self-drawn 20×20 red「一」badge (`logo/open_in_ichitaro.svg`, no third-party brand logo).
pub const ICHITARO_APP: crate::format::OfficeApp = crate::format::OfficeApp {
    name: "Ichitaro",
    setting_key: "office_path.ichitaro",
    #[cfg(target_os = "macos")]
    bundle: "",
    #[cfg(target_os = "windows")]
    exe: "",
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    open_key: "window.open-in-ichitaro",
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    logo_svg: include_bytes!("../logo/open_in_ichitaro.svg"),
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ForeignFormat {
    #[default]
    Jtd,
    Oasys,
}

impl ForeignFormat {
    /// The format of a file named `name` holding `data`, when it is one of these. An OASYS name with bytes plainly of another kind (a ZIP package, an OLE
    /// file, a PDF) is left to the other readers: the bytes decide (the design's D8).
    pub fn detect(name: &str, data: &[u8]) -> Option<Self> {
        let extension = name.rsplit_once('.').map(|(_, e)| e);
        if extension.is_some_and(ibis_jtd::is_extension) || ibis_jtd::is_jtd(data) {
            return Some(Self::Jtd);
        }
        let other = data.starts_with(b"PK\x03\x04") || data.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) || data.starts_with(b"%PDF");
        // `.oa3` (OASYS V10) is not read: its name says OASYS, so the message says that this version is not opened (the design's T43), not that the file is unknown.
        let named = extension.is_some_and(|e| ibis_formats::oasys::is_extension(e) || e.eq_ignore_ascii_case("oa3"));
        if ibis_formats::oasys::is_oasys(data) || (named && !other) {
            return Some(Self::Oasys);
        }
        None
    }

    /// The document shown, and whether it is 一太郎's gallery of images (not its text).
    pub fn read(self, data: &[u8]) -> Result<(Presentation, bool), String> {
        match self {
            Self::Jtd => crate::jtd_preview::read(data),
            Self::Oasys => {
                let text = ibis_formats::oasys::read(data).map_err(|e| crate::i18n::text(oasys_error_key(e)).to_string())?;
                Ok((ibis_formats::oasys::open(&text)?.presentation, false))
            }
        }
    }

    /// What is said when the file would be written.
    pub fn read_only_message(self) -> SharedString {
        crate::i18n::text(match self {
            Self::Jtd => "file.jtd-read-only",
            Self::Oasys => "file.oasys-read-only",
        })
    }

    /// Dedicated external application for this foreign format when one exists (`Some(&ICHITARO_APP)` for `.jtd`/`.jtt`/`.jttc`; `None` for OASYS, K0293).
    pub fn office_app(self) -> Option<&'static crate::format::OfficeApp> {
        match self {
            Self::Jtd => Some(&ICHITARO_APP),
            Self::Oasys => None,
        }
    }
}

/// Auto-detect Windows Ichitaro executable (`<root>\JustSystems\TARO<N>\Taro<N>.exe`) in descending version order (newest version first, K0293 D2).
#[cfg(any(target_os = "windows", test))]
pub(crate) fn detect_ichitaro_in_roots(roots: &[std::path::PathBuf]) -> Option<std::path::PathBuf> {
    let mut found: Vec<(u32, std::path::PathBuf)> = Vec::new();
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root.join("JustSystems")) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name_str) = name.to_str() else { continue };
            let upper = name_str.to_ascii_uppercase();
            let Some(digits) = upper.strip_prefix("TARO") else { continue };
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let Ok(ver) = digits.parse::<u32>() else { continue };
            let exe = entry.path().join(format!("Taro{ver}.exe"));
            if exe.is_file() {
                found.push((ver, exe));
            }
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().next().map(|(_, path)| path)
}

/// The message of an OASYS file that is not read.
fn oasys_error_key(error: ibis_formats::oasys::OasysError) -> &'static str {
    match error {
        ibis_formats::oasys::OasysError::NotOasys => "file.oasys-not-oasys",
        ibis_formats::oasys::OasysError::Damaged => "file.oasys-damaged",
        ibis_formats::oasys::OasysError::TooLarge => "file.oasys-too-large",
    }
}

/// The notice of an OASYS document: what is left out, and how many characters are shown as `�`.
pub fn oasys_notice(data: &[u8]) -> String {
    let unsupported = ibis_formats::oasys::read(data).map(|t| t.unsupported).unwrap_or(0);
    if unsupported > 0 {
        crate::i18n::plural("view.oasys-read-only-notice-unsupported", Some(unsupported as u64), &[("count", &unsupported)]).to_string()
    } else {
        crate::i18n::text("view.oasys-read-only-notice").to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::{ForeignFormat, ICHITARO_APP, detect_ichitaro_in_roots};

    #[test]
    fn foreign_format_office_app_maps_jtd_only() {
        assert_eq!(ForeignFormat::Jtd.office_app().map(|a| a.setting_key), Some(ICHITARO_APP.setting_key));
        assert!(ForeignFormat::Oasys.office_app().is_none());
    }

    #[test]
    fn detect_ichitaro_picks_newest_version_across_roots() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!("test-k0293-ichitaro-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root_a = dir.join("Program Files");
        let root_b = dir.join("Program Files (x86)");
        let taro34 = root_b.join("JustSystems").join("TARO34");
        let taro36 = root_a.join("JustSystems").join("TARO36");
        let junk = root_a.join("JustSystems").join("TARO_OLD");
        std::fs::create_dir_all(&taro34).unwrap();
        std::fs::create_dir_all(&taro36).unwrap();
        std::fs::create_dir_all(&junk).unwrap();
        std::fs::write(taro34.join("Taro34.exe"), b"").unwrap();
        std::fs::write(taro36.join("Taro36.exe"), b"").unwrap();

        let detected = detect_ichitaro_in_roots(&[root_b.clone(), root_a.clone()]);
        assert_eq!(detected, Some(taro36.join("Taro36.exe")));

        // Empty root without JustSystems returns None.
        let empty = dir.join("Empty");
        std::fs::create_dir_all(&empty).unwrap();
        assert_eq!(detect_ichitaro_in_roots(&[empty]), None);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
