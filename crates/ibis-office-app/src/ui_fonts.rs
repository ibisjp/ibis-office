// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! The UI fonts of the scripts the UI languages hi, th, ar and he are written in (K0129 Q3): Noto Sans Devanagari, Thai, Arabic and Hebrew (SIL OFL 1.1, `fonts/noto/README.md`).
//! Windows and macOS have their own (Nirmala UI, Leelawadee UI, Segoe UI, SF); Linux, the browser and Android may have none, and a letter with no font is drawn as a box. They are given
//! to the text system with the UI font, so a character the UI font does not have falls to them.

use std::borrow::Cow;

/// The fonts, regular and bold of each script.
pub(crate) fn script_fonts() -> Vec<Cow<'static, [u8]>> {
    macro_rules! font {
        ($file:literal) => {
            Cow::Borrowed(include_bytes!(concat!("../fonts/noto/", $file)) as &'static [u8])
        };
    }
    vec![
        font!("devanagari/NotoSansDevanagari-Regular.ttf"),
        font!("devanagari/NotoSansDevanagari-Bold.ttf"),
        font!("thai/NotoSansThai-Regular.ttf"),
        font!("thai/NotoSansThai-Bold.ttf"),
        font!("arabic/NotoSansArabic-Regular.ttf"),
        font!("arabic/NotoSansArabic-Bold.ttf"),
        font!("hebrew/NotoSansHebrew-Regular.ttf"),
        font!("hebrew/NotoSansHebrew-Bold.ttf"),
    ]
}

/// The family names the fonts above are known by (what the text system lists once they are added).
#[cfg(test)] // Only the tests count the fonts by it.
pub(crate) const FAMILIES: [&str; 4] = ["Noto Sans Devanagari", "Noto Sans Thai", "Noto Sans Arabic", "Noto Sans Hebrew"];

#[cfg(test)]
mod tests {
    use super::*;

    /// K0129 T35: the bundled UI fonts are fonts of an allowed licence (OFL 1.1) with their licence text and README beside them, and the disclosure of the licences (`scripts/gen-web-licenses.py`, which is
    /// generated into `www/license.md` and `linux/license.md`) names them.
    #[test]
    fn k0129_bundled_ui_fonts_are_listed_in_licenses() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let readme = std::fs::read_to_string(root.join("fonts/noto/README.md")).expect("fonts/noto/README.md");
        assert!(readme.contains("SIL Open Font License 1.1") && readme.contains("https://github.com/notofonts/"), "the README tells the source and the licence");
        let fonts = script_fonts();
        assert_eq!(fonts.len(), 2 * FAMILIES.len(), "regular and bold of each script");
        for font in &fonts {
            assert!(font.starts_with(&[0, 1, 0, 0]) || font.starts_with(b"OTTO"), "a TrueType or OpenType font");
        }
        for script in ["devanagari", "thai", "arabic", "hebrew"] {
            let ofl = std::fs::read_to_string(root.join("fonts/noto").join(script).join("OFL.txt")).unwrap_or_else(|e| panic!("{script}/OFL.txt: {e}"));
            assert!(ofl.contains("SIL OPEN FONT LICENSE Version 1.1") && ofl.contains("The Noto Project Authors"), "{script}: the licence text of the font");
        }
        // Every file is in the README with its SHA-256 (64 hex digits on its row).
        for entry in std::fs::read_dir(root.join("fonts/noto")).unwrap().flatten().filter(|e| e.path().is_dir()) {
            for file in std::fs::read_dir(entry.path()).unwrap().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".ttf")) {
                let row = readme.lines().find(|l| l.contains(&file)).unwrap_or_else(|| panic!("{file} is not in the README"));
                assert!(row.split(|c: char| !c.is_ascii_hexdigit()).any(|w| w.len() == 64), "{file}: no SHA-256 in its row");
            }
        }
        let generator = std::fs::read_to_string(root.join("../../scripts/gen-web-licenses.py")).expect("gen-web-licenses.py");
        assert!(generator.contains("Noto Sans Devanagari") && generator.contains("fonts\", \"noto\""), "the disclosure's generator lists the fonts");
        let web = std::fs::read_to_string(root.join("../../www/license.md")).expect("www/license.md");
        assert!(FAMILIES.iter().all(|family| web.contains(&family.replace("Noto Sans ", "### Noto Sans "))), "the web licence file has a section of each");
    }
}
