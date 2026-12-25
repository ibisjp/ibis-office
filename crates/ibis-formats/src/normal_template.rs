// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! ibisOffice's own default template (Normal), for a document with `w:linkStyles` (K0192 #400, the user's instruction d-400-linkstyles): Word updates the
//! document's styles from the PC's Normal.dotm when it opens one; ibisOffice does not read the PC's Normal.dotm, it takes these data instead, the values of the
//! Normal.dotm of a fresh Word (`data/normal-template/README.md`: what is in them and where they come from). Only the document defaults and the Normal style
//! are updated, as Word's PDFs show (the styles Normal.dotm does not have stay the document's).

/// The template of Windows' Japanese Word (`data/normal-template/win-ja.xml`).
const WIN_JA: &str = include_str!("../data/normal-template/win-ja.xml");

/// The template of Windows' English Word (`data/normal-template/win-en.xml`): the same PDF-verified minimal values as `mac-en.xml`, with Normal backed by `builtin_styles_en.xml` (the README's section of it).
const WIN_EN: &str = include_str!("../data/normal-template/win-en.xml");

/// The template of the English Word for Mac (`data/normal-template/mac-en.xml`): only what its PDFs show (the README's section of it).
const MAC_EN: &str = include_str!("../data/normal-template/mac-en.xml");

/// What the English Word gives a document whose `styles.xml` has no `w:docDefaults` (`data/normal-template/no-doc-defaults-en.xml`).
const NO_DOC_DEFAULTS_EN: &str = include_str!("../data/normal-template/no-doc-defaults-en.xml");

/// The template's data (an XML of `w:docDefaults`, the Normal `w:style` and `a:themeElements` with the fonts) for a document whose Normal style is the
/// Japanese Word's (`japanese`, its id `a`, as `builtin_styles` tells them apart) or another, on this platform (macOS and iOS have the Mac's Word's
/// template, the others Windows'). `None` where the data are not here yet (the Japanese Word for Mac's): the document's styles
/// are kept as they are.
pub(crate) fn template(japanese: bool) -> Option<&'static str> {
    template_of(cfg!(any(target_os = "macos", target_os = "ios")), japanese)
}

/// `template` of the platform `mac` (macOS and iOS) or another.
fn template_of(mac: bool, japanese: bool) -> Option<&'static str> {
    match (mac, japanese) {
        (false, true) => Some(WIN_JA),
        (false, false) => Some(WIN_EN),
        (true, false) => Some(MAC_EN),
        (true, true) => None,
    }
}

/// The defaults of the Word that opens a document whose `styles.xml` has no `w:docDefaults` (#400), in the language of the Word ibisOffice stands for
/// (`japanese`), the same on every platform: the Japanese Word's are win-ja's (Windows Word 365, Japanese UI, 2026-12-21: four documents with no docDefaults
/// drawn in 游明朝 10.5 pt, single, no space after, whatever their Normal), the English Word's what the bench's PDFs of Word for Mac (en-US, macOS 26.6.2)
/// show (`no-doc-defaults-en.xml`'s README section). The other platform's Word of each language is not measured.
pub(crate) fn defaults_without_doc_defaults(japanese: bool) -> &'static str {
    if japanese { WIN_JA } else { NO_DOC_DEFAULTS_EN }
}

/// The typefaces of the theme of the Word ibisOffice stands for: those a reference to the theme's (`w:asciiTheme`) means in a document with no theme part.
pub(crate) fn word_theme_fonts() -> Option<ibis_doc_model::ThemeFonts> {
    let doc = roxmltree::Document::parse(defaults_without_doc_defaults(word_is_japanese())).ok()?;
    let fonts = doc.root_element().children().find(|n| n.is_element() && n.tag_name().name() == "themeElements")?;
    Some(crate::theme::Theme::word_default().with_override(fonts).font_names())
}

/// Whether the Normal style of the Word that opens a document turns widow and orphan control on: what Word gives a document whose `styles.xml` has no default
/// paragraph style (Normal) of its own, whatever its `w:docDefaults` says (#400). Windows' Japanese Word's Normal.dotm has it off (Windows Word 16.0.20625's PDFs of
/// `test/fixtures/k0192-0814/widow-*.docx`, 2026-12-19); the English Word for Mac's has it on (the bench's fca2e2d2fb: Word for Mac en-US, macOS 26.6.2, kept a
/// widow's line on with its paragraph, 2026-12-21). The Word is the one ibisOffice stands for: this platform's (`mac`) in the language the UI shows
/// (`word_is_japanese`); the other languages' and the Japanese Word for Mac's Normal.dotm are not measured, and follow the language (decided 2026-12-21, #400).
pub(crate) fn widow_control_without_normal(mac: bool, japanese: bool) -> bool {
    match (mac, japanese) {
        (_, true) => false,
        (_, false) => true,
    }
}

ibis_tls::thread_local! {
    /// The language of the Word a test stands for on this thread (`with_word_language`), over the UI's.
    static WORD_JAPANESE_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether the Word ibisOffice stands for is the Japanese one: the language the UI shows (`crate::english_names`, which the app sets with the UI's language;
/// Japanese where nothing set it, as before), or what `with_word_language` says on this thread.
pub(crate) fn word_is_japanese() -> bool {
    WORD_JAPANESE_HERE.with(|here| here.get()).unwrap_or_else(|| !crate::english_names())
}

/// Run `f` with the Word ibisOffice stands for in Japanese (`japanese`) or another language on this thread, whatever the UI shows: for tests, whose results
/// must not depend on the PC's language.
pub fn with_word_language<R>(japanese: bool, f: impl FnOnce() -> R) -> R {
    let before = WORD_JAPANESE_HERE.with(|here| here.replace(Some(japanese)));
    let out = f();
    WORD_JAPANESE_HERE.with(|here| here.set(before));
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn widow_control_without_normal_follows_the_words_language() {
        for mac in [false, true] {
            assert!(!super::widow_control_without_normal(mac, true), "the Japanese Word's Normal has it off");
            assert!(super::widow_control_without_normal(mac, false), "the other Words' Normal has it on");
        }
        assert!(super::with_word_language(true, super::word_is_japanese));
        assert!(!super::with_word_language(false, super::word_is_japanese));
    }

    #[test]
    fn the_english_defaults_without_doc_defaults_parse() {
        let doc = roxmltree::Document::parse(super::NO_DOC_DEFAULTS_EN).expect("the data parse");
        let names: Vec<&str> = doc.root_element().children().filter(|n| n.is_element()).map(|n| n.tag_name().name()).collect();
        assert_eq!(names, ["docDefaults", "themeElements"]);
        assert_eq!(super::defaults_without_doc_defaults(true), super::WIN_JA);
    }

    #[test]
    fn en_templates_have_the_defaults_the_normal_style_and_the_fonts() {
        for (mac, label) in [(true, "English Word for Mac"), (false, "Windows' English Word")] {
            let xml = super::template_of(mac, false).unwrap_or_else(|| panic!("{label}'s template"));
            let doc = roxmltree::Document::parse(xml).expect("the data parse");
            let names: Vec<&str> = doc.root_element().children().filter(|n| n.is_element()).map(|n| n.tag_name().name()).collect();
            assert_eq!(names, ["docDefaults", "style", "themeElements"], "{label}");
            let normal = doc.root_element().children().find(|n| n.is_element() && n.tag_name().name() == "style").unwrap();
            assert_eq!(normal.attributes().find(|a| a.name() == "styleId").map(|a| a.value()), Some("Normal"), "{label}");
        }
        assert_eq!(super::template_of(true, true), None, "the Japanese Word for Mac is not measured");
    }

    #[test]
    fn win_ja_has_the_defaults_the_normal_style_and_the_fonts() {
        let doc = roxmltree::Document::parse(super::WIN_JA).expect("the data parse");
        let names: Vec<&str> = doc.root_element().children().filter(|n| n.is_element()).map(|n| n.tag_name().name()).collect();
        assert_eq!(names, ["docDefaults", "style", "themeElements"]);
        let normal = doc.root_element().children().find(|n| n.is_element() && n.tag_name().name() == "style").unwrap();
        assert_eq!(normal.attributes().find(|a| a.name() == "styleId").map(|a| a.value()), Some("a"));
    }
}
