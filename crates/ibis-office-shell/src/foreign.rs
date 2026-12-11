// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Documents of other word processors that are shown read only, never written (一太郎 `.jtd`, Fujitsu OASYS `.oas` `.oa2` #375): which one a file is, its
//! reading, and what is said of it. Every way in (the file, the browser's bytes, the page's first file) asks [`ForeignFormat::detect`] and
//! [`ForeignFormat::read`]; the editor keeps the bytes (`foreign_original`) and the format, and is read only while it has them.

use gpui_kit::SharedString;
use ibis_doc_model::Presentation;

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
