// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Themes: the colour scheme, the colour map and theme fonts.

use std::collections::HashMap;

use ibis_doc_model::{Color, Rgb};
use roxmltree::Node;

use crate::xml::{attr, child, children, drawing_number, drawing_whole, elements};

#[cfg(test)]
const DRAWING_NS:&str="http://schemas.openxmlformats.org/drawingml/2006/main";
fn colour_attribute<'a>(node:Node<'a,'_>,name:&str)->Option<&'a str> {
    node.attributes().find(|a|a.namespace().is_none() && a.name()==name).map(|a|a.value())
}

/// Theme colours by name (`dk1`, `accent1`, …) and theme fonts.
#[derive(Clone, Debug, Default)]
pub(crate) struct Theme {
    colors: HashMap<String, Rgb>,
    major_latin: Option<String>,
    major_east_asian: Option<String>,
    minor_latin: Option<String>,
    minor_east_asian: Option<String>,
    /// The fonts for Japanese text (`<a:font script="Jpan">`), which Word
    /// uses when the East Asian font is left empty.
    major_japanese: Option<String>,
    minor_japanese: Option<String>,
    major_complex: Option<String>,
    minor_complex: Option<String>,
    /// All `<a:font script="..." typeface="..."/>` entries in `<a:majorFont>` / `<a:minorFont>` (K0192 Phase H5, H5-6).
    major_script_fonts: HashMap<String, String>,
    minor_script_fonts: HashMap<String, String>,
    /// Resolved ISO 15924 script tag for `settings.xml` `<w:themeFontLang w:bidi="..."/>` (e.g. `"Arab"`, `"Hebr"`).
    bidi_script: Option<String>,
    /// The script of the document's East Asian theme font language (`<w:themeFontLang w:eastAsia="zh-CN"/>`: `Hans`), GitHub #491; none: the UI's.
    east_asian_script: Option<&'static str>,
    pub(crate) fmt_scheme_name: Option<String>,
}

impl Theme {
    /// The East Asian font of the theme's major (headings) or minor (body) fonts for the UI's language, if the theme names one: the font of the
    /// language's script (`<a:font script="Hans">`), else `ea`. Excel picks it by the language of Office, a workbook saying none (GitHub #491: Japanese
    /// Excel's PDFs of test/fixtures/issue491/xlsx-*: Jpan, even where `ea` is Meiryo).
    pub(crate) fn ui_east_asian_font(&self, major: bool) -> Option<&str> {
        self.script_or_ea(major, crate::ui_east_asian_script())
    }

    /// The font the theme gives the East Asian `script` (`Jpan`, `Hans`, `Hant`, `Hang`) in its major or minor fonts: that script's `<a:font>`, else a
    /// non-empty `ea`. Office takes the script's before `ea` (GitHub #491: Word's, PowerPoint's and Excel's PDFs of test/fixtures/issue491, whose themes
    /// with `ea` Meiryo and every script's font are drawn in the script's font).
    fn script_or_ea(&self, major: bool, script: &str) -> Option<&str> {
        let (scripts, ea) = if major { (&self.major_script_fonts, &self.major_east_asian) } else { (&self.minor_script_fonts, &self.minor_east_asian) };
        scripts.get(script).map(String::as_str).filter(|f| !f.is_empty()).or(ea.as_deref().filter(|f| !f.is_empty()))
    }

    /// The East Asian faces of the theme's major or minor fonts, for a run that names the theme's (`+mj-ea`, `+mn-ea`) and draws them by its language.
    pub(crate) fn east_asian_faces(&self, major: bool) -> std::sync::Arc<EastAsianFaces> {
        let (scripts, ea) = if major { (&self.major_script_fonts, &self.major_east_asian) } else { (&self.minor_script_fonts, &self.minor_east_asian) };
        let by_script = ["Jpan", "Hans", "Hant", "Hang"].into_iter().filter_map(|s| scripts.get(s).filter(|f| !f.is_empty()).map(|f| (s, f.clone()))).collect();
        std::sync::Arc::new(EastAsianFaces { by_script, ea: ea.clone().filter(|f| !f.is_empty()), major })
    }

    /// The theme as Word gives it to the DrawingML of a document: an East Asian font left empty is the one of the text of the document (K0399: the Japanese letters typed in a graphic with
    /// `+mn-ea` were saved in the theme's Latin font).
    pub(crate) fn for_word_drawing(&self) -> Self {
        let mut theme = self.clone();
        for (major, ea) in [(true, &mut theme.major_east_asian), (false, &mut theme.minor_east_asian)] {
            if ea.as_deref().is_none_or(str::is_empty) {
                *ea = self.word_east_asian_typeface(major);
            }
        }
        theme
    }

    /// Record the document's East Asian theme font language (`<w:themeFontLang w:eastAsia="..."/>`): Word draws the theme's East Asian fonts in the
    /// faces of its script (GitHub #491: the run's `w:lang` does not change them).
    pub(crate) fn set_east_asian_lang(&mut self, lang: Option<&str>) {
        self.east_asian_script = lang.and_then(east_asian_script);
    }

    /// The theme's typefaces as Word's theme font references (`majorHAnsi`, `minorEastAsia`, ...) resolve them.
    pub(crate) fn font_names(&self) -> ibis_doc_model::ThemeFonts {
        let set = |major: bool| ibis_doc_model::FontSet {
            latin: self.typeface(if major { "+mj-lt" } else { "+mn-lt" }),
            east_asian: self.word_east_asian_typeface(major),
            complex: self.complex_typeface(major),
        };
        ibis_doc_model::ThemeFonts { major: set(true), minor: set(false) }
    }

    /// The colour scheme, by name.
    pub(crate) fn colors(&self) -> Vec<(String, Rgb)> {
        let mut out: Vec<(String, Rgb)> = self.colors.iter().map(|(k, v)| (k.clone(), *v)).collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// The colours Word 365 resolves a theme colour to in a document with no theme part (the "Office" theme of 2023: Windows Word's PDFs of probes with no `theme1.xml` draw `accent1` as
    /// #156082, as the `w:color` of the files Word 365 writes say: accent 1 to 5 #156082, #E97132, #196B24, #0F9ED5, #A02B93, background 2 #E8E8E8; the others are that theme's), no fonts.
    pub(crate) fn word_default() -> Self {
        let colors: Vec<(String, Rgb)> = [
            ("dk1", 0x000000),
            ("lt1", 0xFFFFFF),
            ("dk2", 0x0E2841),
            ("lt2", 0xE8E8E8),
            ("accent1", 0x156082),
            ("accent2", 0xE97132),
            ("accent3", 0x196B24),
            ("accent4", 0x0F9ED5),
            ("accent5", 0xA02B93),
            ("accent6", 0x4EA72E),
            ("hlink", 0x467886),
            ("folHlink", 0x96607D),
        ]
        .into_iter()
        .map(|(name, rgb)| (name.to_string(), Rgb(rgb)))
        .collect();
        Self::from_colors(&colors)
    }

    /// A theme of these colours only (no fonts).
    pub(crate) fn from_colors(colors: &[(String, Rgb)]) -> Self {
        Self { colors: colors.iter().cloned().collect(), ..Self::default() }
    }

    /// A theme of these colours and fonts.
    pub(crate) fn from_colors_and_fonts(colors: &[(String, Rgb)], fonts: Option<&ibis_doc_model::ThemeFonts>) -> Self {
        let mut t = Self::from_colors(colors);
        if let Some(f) = fonts {
            t.major_latin = f.major.latin.clone();
            t.major_east_asian = f.major.east_asian.clone();
            t.major_complex = f.major.complex.clone();
            t.minor_latin = f.minor.latin.clone();
            t.minor_east_asian = f.minor.east_asian.clone();
            t.minor_complex = f.minor.complex.clone();
        }
        t
    }

    pub(crate) fn read(theme: Node) -> Self {
        let mut out = Self::default();
        let Some(elements) = child(theme, "themeElements") else { return out };
        out.apply_elements(elements);
        out
    }

    /// A copy of this theme with the schemes of an `a:themeOverride` part applied.
    pub(crate) fn with_override(&self, override_root: Node) -> Self {
        let mut out = self.clone();
        out.apply_elements(override_root);
        out
    }

    fn apply_elements(&mut self, elements: Node) {
        if let Some(scheme) = child(elements, "clrScheme") {
            for entry in scheme.children().filter(Node::is_element) {
                // Theme colours are srgbClr or sysClr, without modifiers.
                let Some(value) = entry.children().find(Node::is_element) else { continue };
                let hex = if value.has_tag_name("sysClr") { attr(value, "lastClr") } else { attr(value, "val") };
                if let Some(rgb) = hex.and_then(parse_hex) {
                    self.colors.insert(entry.tag_name().name().to_string(), rgb);
                }
            }
        }
        if let Some(fonts) = child(elements, "fontScheme") {
            let typeface = |group: &str, script: &str| {
                child(fonts, group)
                    .and_then(|g| child(g, script))
                    .and_then(|f| attr(f, "typeface"))
                    .filter(|t| !t.is_empty())
                    .map(str::to_string)
            };
            self.major_latin = typeface("majorFont", "latin");
            self.major_east_asian = typeface("majorFont", "ea");
            self.minor_latin = typeface("minorFont", "latin");
            self.minor_east_asian = typeface("minorFont", "ea");
            let japanese = |group: &str| {
                child(fonts, group)
                    .and_then(|g| children(g, "font").find(|f| attr(*f, "script") == Some("Jpan")))
                    .and_then(|f| attr(f, "typeface"))
                    .filter(|t| !t.is_empty())
                    .map(str::to_string)
            };
            self.major_japanese = japanese("majorFont");
            self.minor_japanese = japanese("minorFont");
            self.major_complex = typeface("majorFont", "cs");
            self.minor_complex = typeface("minorFont", "cs");
            let collect_scripts = |group: &str, map: &mut HashMap<String, String>| {
                if let Some(g) = child(fonts, group) {
                    for f in children(g, "font") {
                        if let (Some(script), Some(face)) = (attr(f, "script"), attr(f, "typeface"))
                            && !script.is_empty()
                            && !face.is_empty()
                        {
                            map.insert(script.to_string(), face.to_string());
                        }
                    }
                }
            };
            collect_scripts("majorFont", &mut self.major_script_fonts);
            collect_scripts("minorFont", &mut self.minor_script_fonts);
        }
        if let Some(fmt) = child(elements, "fmtScheme") {
            self.fmt_scheme_name = attr(fmt, "name").map(str::to_string);
        }
    }

    /// The theme's fonts, for the model.
    /// The East Asian font is the one of the language's script (the document's, else the UI's; GitHub #491), else `ea`, else the Japanese one (as before).
    pub(crate) fn fonts(&self) -> ibis_doc_model::ThemeFonts {
        let script = self.east_asian_script.unwrap_or_else(crate::ui_east_asian_script);
        let set = |major: bool, latin: &Option<String>, japanese: &Option<String>, complex: &Option<String>| ibis_doc_model::FontSet {
            latin: latin.clone(),
            east_asian: self.script_or_ea(major, script).map(str::to_string).or_else(|| japanese.clone()),
            complex: complex.clone(),
        };
        ibis_doc_model::ThemeFonts {
            major: set(true, &self.major_latin, &self.major_japanese, &self.major_complex),
            minor: set(false, &self.minor_latin, &self.minor_japanese, &self.minor_complex),
        }
    }

    /// A scheme colour by its own name (`dk1`, `accent1`, …).
    pub(crate) fn color(&self, name: &str) -> Option<Rgb> {
        self.colors.get(name).copied()
    }

    /// Resolve a typeface that may name a theme font (`+mj-lt`, `+mn-ea`, …).
    pub(crate) fn typeface(&self, name: &str) -> Option<String> {
        let resolved = match name {
            "+mj-lt" => self.major_latin.clone(),
            "+mj-ea" => self.major_east_asian.clone().or_else(|| self.major_latin.clone()),
            "+mj-cs" => self.major_complex.clone().or_else(|| self.major_latin.clone()),
            "+mn-lt" => self.minor_latin.clone(),
            "+mn-ea" => self.minor_east_asian.clone().or_else(|| self.minor_latin.clone()),
            "+mn-cs" => self.minor_complex.clone().or_else(|| self.minor_latin.clone()),
            "" => None,
            other => Some(other.to_string()),
        };
        resolved.filter(|t| !t.is_empty())
    }

    /// For the theme's East Asian font `name` (`+mn-ea`, `+mj-ea`) left
    /// empty by the theme: its Japanese font, if it names one.
    pub(crate) fn empty_east_asian_japanese(&self, name: &str) -> Option<String> {
        let (ea, jpan) = match name {
            "+mn-ea" => (&self.minor_east_asian, &self.minor_japanese),
            "+mj-ea" => (&self.major_east_asian, &self.major_japanese),
            _ => return None,
        };
        ea.as_deref().filter(|f| !f.is_empty()).is_none().then(|| jpan.clone()).flatten()
    }

    /// A Word document's theme East Asian font (`+mj-ea`, `+mn-ea`): the
    /// `ea` font, else the Japanese script's font, else the Latin one (a
    /// document written in Japanese, as the reader assumes).
    pub(crate) fn east_asian_typeface(&self, major: bool) -> Option<String> {
        let (ea, jpan) = if major { (&self.major_east_asian, &self.major_japanese) } else { (&self.minor_east_asian, &self.minor_japanese) };
        ea.clone().or_else(|| jpan.clone()).or_else(|| self.typeface(if major { "+mj-lt" } else { "+mn-lt" }))
    }

    /// A Word document's theme East Asian font (`majorEastAsia`, `minorEastAsia`), GitHub #491: the face of the script of the document's East Asian
    /// theme font language (`w:themeFontLang w:eastAsia`, else the UI's as Office's), else a non-empty `ea`, else Word's own face for that language
    /// ([`word_own_east_asian`]); Japanese with neither, the Latin one (as before).
    pub(crate) fn word_east_asian_typeface(&self, major: bool) -> Option<String> {
        let script = self.east_asian_script.unwrap_or_else(crate::ui_east_asian_script);
        self.script_or_ea(major, script)
            .map(str::to_string)
            .or_else(|| word_own_east_asian(script, major).map(str::to_string))
            .or_else(|| self.typeface(if major { "+mj-lt" } else { "+mn-lt" }))
    }

    /// Record the document's complex-script theme font language (`settings.xml` `<w:themeFontLang w:bidi="..."/>`)
    /// so `majorBidi`/`minorBidi` resolve via `<a:font script="..."/>` when `<a:cs typeface=""/>` is empty (K0192 H5-6).
    pub(crate) fn set_bidi_lang(&mut self, lang: Option<&str>) {
        self.bidi_script = lang.and_then(bcp47_to_ooxml_script).map(str::to_string);
    }

    /// A Word document's theme Complex Script font (`majorBidi` / `minorBidi`, K0192 Phase H5 H5-6):
    /// 1. Explicit non-empty `<a:cs typeface="..."/>`
    /// 2. `<a:font script="<bidi_script>" typeface="..."/>` matching `<w:themeFontLang w:bidi="..."/>`
    /// 3. Word's default Complex Script fallback `"Times New Roman"` (never Latin `Cambria`/`Calibri`).
    pub(crate) fn complex_typeface(&self, major: bool) -> Option<String> {
        let (cs, scripts) = if major {
            (&self.major_complex, &self.major_script_fonts)
        } else {
            (&self.minor_complex, &self.minor_script_fonts)
        };
        if let Some(face) = cs.as_deref().filter(|t| !t.is_empty()) {
            return Some(face.to_string());
        }
        if let Some(script) = self.bidi_script.as_deref()
            && let Some(face) = scripts.get(script).filter(|t| !t.is_empty())
        {
            return Some(face.clone());
        }
        Some("Times New Roman".to_string())
    }
}

/// The East Asian faces a theme gives a run that names its East Asian font (`+mn-ea`, `+mj-ea`), drawn by the run's language (PowerPoint: `a:rPr@lang`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EastAsianFaces {
    /// The fonts of the scripts `Jpan`, `Hans`, `Hant` and `Hang` the theme names.
    by_script: Vec<(&'static str, String)>,
    /// A non-empty `ea`.
    ea: Option<String>,
    major: bool,
}

impl EastAsianFaces {
    /// PowerPoint's face for East Asian text in `script`: the theme's font of the script, else its `ea`, else PowerPoint's own ([`powerpoint_own_east_asian`]).
    pub(crate) fn face(&self, script: &str) -> String {
        self.by_script
            .iter()
            .find(|(s, _)| *s == script)
            .map(|(_, f)| f.clone())
            .or_else(|| self.ea.clone())
            .unwrap_or_else(|| powerpoint_own_east_asian(self.major).to_string())
    }
}

/// The ISO 15924 script of an East Asian language (BCP 47): `ja` Jpan, `ko` Hang, Chinese of Taiwan, Hong Kong and Macao (or `zh-Hant`) Hant, other
/// Chinese Hans; `None` for the other languages.
pub(crate) fn east_asian_script(lang: &str) -> Option<&'static str> {
    let lower = lang.trim().to_ascii_lowercase().replace('_', "-");
    let mut parts = lower.split('-');
    match parts.next()? {
        "ja" => Some("Jpan"),
        "ko" => Some("Hang"),
        "zh" => Some(if parts.any(|p| matches!(p, "tw" | "hk" | "mo" | "hant")) { "Hant" } else { "Hans" }),
        _ => None,
    }
}

/// Word's own East Asian face for a language whose script the theme names no font for and whose `ea` is empty (GitHub #491: Word's PDFs of
/// test/fixtures/issue491/docx-{zh-CN,zh-TW,ko-KR}-jpan, a theme with only the Jpan fonts: headings SimHei, MingLiU, Dotum; body SimSun, PMingLiU,
/// Batang). Japanese is not measured (`None`: the Latin face, as before).
fn word_own_east_asian(script: &str, major: bool) -> Option<&'static str> {
    Some(match (script, major) {
        ("Hans", true) => "SimHei",
        ("Hans", false) => "SimSun",
        ("Hant", true) => "MingLiU",
        ("Hant", false) => "PMingLiU",
        ("Hang", true) => "Dotum",
        ("Hang", false) => "Batang",
        _ => return None,
    })
}

/// PowerPoint's own East Asian face where the theme names none for the run's language (GitHub #491: Japanese PowerPoint's PDFs of
/// test/fixtures/issue491/pptx-{zh-CN,zh-TW,ko-KR}-jpan: the heading MS Mincho, the body MS Gothic, whatever the language; PowerPoint in another
/// language was not measured, the design's D4).
fn powerpoint_own_east_asian(major: bool) -> &'static str {
    if major { "MS Mincho" } else { "MS Gothic" }
}

/// Map a BCP-47 language tag (e.g. `ar-SA`, `he-IL`, `fa-IR`, `th-TH`, `hi-IN`) to the ISO 15924
/// script code used in DrawingML `<a:font script="..."/>` (ECMA-376 Part 1 §20.1.4.1.16, K0192 H5-6).
pub(crate) fn bcp47_to_ooxml_script(lang: &str) -> Option<&'static str> {
    let trimmed = lang.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut parts = trimmed.split(['-', '_']);
    let primary = parts.next()?.to_ascii_lowercase();
    // Explicit 4-letter ISO 15924 script subtag (e.g. `pa-Arab-PK`, `sr-Cyrl-RS`).
    if let Some(sub) = parts.next()
        && sub.len() == 4
        && sub.bytes().all(|b| b.is_ascii_alphabetic())
    {
        return match sub.to_ascii_lowercase().as_str() {
            "arab" => Some("Arab"),
            "hebr" => Some("Hebr"),
            "syrc" => Some("Syrc"),
            "thaa" => Some("Thaa"),
            "thai" => Some("Thai"),
            "deva" => Some("Deva"),
            "beng" => Some("Beng"),
            "guru" => Some("Guru"),
            "gujr" => Some("Gujr"),
            "orya" => Some("Orya"),
            "taml" => Some("Taml"),
            "telu" => Some("Telu"),
            "knda" => Some("Knda"),
            "mlym" => Some("Mlym"),
            "sinh" => Some("Sinh"),
            "laoo" => Some("Laoo"),
            "tibt" => Some("Tibt"),
            "mymr" => Some("Mymr"),
            "khmr" => Some("Khmr"),
            "viet" => Some("Viet"),
            _ => None,
        };
    }
    match primary.as_str() {
        "ar" | "fa" | "ur" | "ps" | "ku" | "sd" | "ug" | "prs" | "ckb" => Some("Arab"),
        "he" | "iw" | "yi" => Some("Hebr"),
        "syr" => Some("Syrc"),
        "dv" => Some("Thaa"),
        "th" => Some("Thai"),
        "hi" | "mr" | "ne" | "sa" | "kok" => Some("Deva"),
        "bn" | "as" => Some("Beng"),
        "pa" => Some("Guru"),
        "gu" => Some("Gujr"),
        "or" => Some("Orya"),
        "ta" => Some("Taml"),
        "te" => Some("Telu"),
        "kn" => Some("Knda"),
        "ml" => Some("Mlym"),
        "si" => Some("Sinh"),
        "lo" => Some("Laoo"),
        "bo" | "dz" => Some("Tibt"),
        "my" => Some("Mymr"),
        "km" => Some("Khmr"),
        "vi" => Some("Viet"),
        _ => None,
    }
}

/// The colours of Office's default theme ("Office", 2013 and later).
fn office_default_colour(name: &str) -> Option<Rgb> {
    Some(Rgb(match name {
        "dk1" => 0x000000,
        "lt1" => 0xFFFFFF,
        "dk2" => 0x44546A,
        "lt2" => 0xE7E6E6,
        "accent1" => 0x4472C4,
        "accent2" => 0xED7D31,
        "accent3" => 0xA5A5A5,
        "accent4" => 0xFFC000,
        "accent5" => 0x5B9BD5,
        "accent6" => 0x70AD47,
        "hlink" => 0x0563C1,
        "folHlink" => 0x954F72,
        _ => return None,
    }))
}

/// Resolves colour elements for one slide: its theme plus the colour map that
/// turns `tx1`, `bg1`, … into theme colour names.
#[derive(Clone, Debug)]
pub(crate) struct Colors<'t> {
    theme: &'t Theme,
    map: HashMap<String, String>,
    /// Keep the theme reference of a `a:schemeClr` on the colour it gives (presentations: the colour follows the theme).
    refs: bool,
}

impl<'t> Colors<'t> {
    /// The colour map of a master (`p:clrMap`), optionally overridden by a
    /// layout's or slide's `p:clrMapOvr`.
    pub(crate) fn new(theme: &'t Theme, master_map: Option<Node>, overrides: &[Option<Node>]) -> Self {
        let mut map: HashMap<String, String> = [
            ("bg1", "lt1"),
            ("tx1", "dk1"),
            ("bg2", "lt2"),
            ("tx2", "dk2"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let mut apply = |node: Node| {
            for a in node.attributes() {
                map.insert(a.name().to_string(), a.value().to_string());
            }
        };
        if let Some(node) = master_map {
            apply(node);
        }
        for over in overrides.iter().flatten() {
            if let Some(node) = child(*over, "overrideClrMapping") {
                apply(node);
            }
        }
        Self { theme, map, refs: false }
    }

    /// These colours keep the theme reference of every `a:schemeClr` they resolve (see [`ibis_doc_model::ThemeRef`]).
    pub(crate) fn keeping_theme_refs(mut self) -> Self {
        self.refs = true;
        self
    }

    pub(crate) fn theme(&self) -> &Theme {
        self.theme
    }

    pub(crate) fn with_theme<'u>(&self, theme: &'u Theme) -> Colors<'u> {
        Colors { theme, map: self.map.clone(), refs: self.refs }
    }

    /// A theme colour by name (`accent1`, `tx1`, …), through the colour map.
    pub(crate) fn named(&self, name: &str) -> Color {
        Color::opaque(self.scheme(name).unwrap_or(Rgb::BLACK))
    }

    /// A theme colour by name as a colour that keeps its reference (when references are kept): what a hyperlink's colour is.
    pub(crate) fn named_ref(&self, name: &str) -> Option<Color> {
        let rgb = self.scheme(name)?;
        let mut color = Color::opaque(rgb);
        if self.refs {
            let slot = ibis_doc_model::ThemeSlot::from_name(name)?;
            let mapped = self.map.get(name).map(String::as_str).unwrap_or(name);
            let via = ibis_doc_model::ThemeSlot::from_name(mapped)?;
            color.theme = ibis_doc_model::ThemeRef::new(slot, via, &[]).map(|t| t.resolved_to(rgb, ibis_doc_model::Alpha::OPAQUE));
        }
        Some(color)
    }

    pub(crate) fn scheme(&self, name: &str) -> Option<Rgb> {
        let mapped = self.map.get(name).map(String::as_str).unwrap_or(name);
        // A file with no theme part (or a theme without colours) is drawn with Office's own default theme, as Office does: a chart's
        // automatic series colours are accent 1, 2, ... of it, not black.
        self.theme.colors.get(mapped).copied().or_else(|| self.theme.colors.is_empty().then(|| office_default_colour(mapped)).flatten())
    }

    /// The colour given by the first colour element among `parent`'s children.
    /// `placeholder` is the colour `phClr` stands for, from a style reference.
    pub(crate) fn in_parent(&self, parent: Node, placeholder: Option<Color>) -> Option<Color> {
        parent.children().filter(Node::is_element).find_map(|n| self.resolve(n, placeholder))
    }

    /// Resolve one colour element (`a:srgbClr`, `a:schemeClr`, …) with its
    /// modifiers. `None` if `node` is not a colour element.
    pub(crate) fn resolve(&self, node: Node, placeholder: Option<Color>) -> Option<Color> {
        if !crate::package::is_drawing_ns(node.tag_name().namespace()) {return None;}
        let base = match node.tag_name().name() {
            "srgbClr" => Color::opaque(colour_attribute(node, "val").and_then(parse_hex)?),
            "sysClr" => Color::opaque(colour_attribute(node, "lastClr").and_then(parse_hex).unwrap_or(Rgb::BLACK)),
            "schemeClr" => match colour_attribute(node, "val")? {
                "phClr" => placeholder.unwrap_or(Color::BLACK),
                name => Color::opaque(self.scheme(name).unwrap_or(Rgb::BLACK)),
            },
            "prstClr" => Color::opaque(preset_color(colour_attribute(node, "val")?)),
            "scrgbClr" => {
                let channel = |name| {
                    let linear = colour_attribute(node, name).and_then(drawing_number).unwrap_or(0.0) as f32 / 100_000.0;
                    (linear_to_srgb(linear) * 255.0).round() as u8
                };
                Color::opaque(Rgb::from_rgb(channel("r"), channel("g"), channel("b")))
            }
            "hslClr" => {
                let get = |name| colour_attribute(node, name).and_then(drawing_number).unwrap_or(0.0) as f32;
                let (r, g, b) = hsl_to_rgb(get("hue") / 21_600_000.0, get("sat") / 100_000.0, get("lum") / 100_000.0);
                Color::opaque(Rgb::from_rgb(r, g, b))
            }
            _ => return None,
        };
        let mut color = apply_modifiers(base, node);
        if self.refs && node.tag_name().name() == "schemeClr" {
            color.theme = match colour_attribute(node, "val") {
                // `phClr` of a theme's style (`fillStyleLst`, `lnStyleLst`): the style reference's colour (`a:fillRef`/`a:lnRef` of the shape) with the style's transforms after its
                // own, so a shape drawn by its style follows the theme too (GitHub issue #389: the default shape's fill and line).
                Some("phClr") => placeholder.and_then(|p| p.theme_ref().copied()).and_then(|p| {
                    let mut mods: Vec<ibis_doc_model::ThemeMod> = p.mods().collect();
                    for m in elements(node) {
                        let val = match colour_attribute(m, "val") {
                            Some(v) => i32::try_from(drawing_whole(v)?).ok()?,
                            None => 0,
                        };
                        mods.push(ibis_doc_model::ThemeMod::new(m.tag_name().name(), val)?);
                    }
                    ibis_doc_model::ThemeRef::new(p.name, p.via, &mods)
                }),
                _ => self.theme_ref(node),
            }
            .map(|t| t.resolved_to(color.rgb, color.alpha));
        }
        Some(color)
    }

    /// The reference a `a:schemeClr` makes (its name as written, as the colour map turns it, and its transforms). `None` for
    /// `phClr`, a name that is no slot, or transforms the reference cannot hold (they stay in the file's element).
    fn theme_ref(&self, node: Node) -> Option<ibis_doc_model::ThemeRef> {
        let name = ibis_doc_model::ThemeSlot::from_name(colour_attribute(node, "val")?)?;
        let mapped = self.map.get(name.name()).map(String::as_str).unwrap_or(name.name());
        let via = ibis_doc_model::ThemeSlot::from_name(mapped)?;
        let mut mods = Vec::new();
        for m in elements(node) {
            if !crate::package::is_drawing_ns(m.tag_name().namespace()) {
                return None;
            }
            let val = match colour_attribute(m, "val") {
                Some(v) => i32::try_from(drawing_whole(v)?).ok()?,
                None => 0,
            };
            mods.push(ibis_doc_model::ThemeMod::new(m.tag_name().name(), val)?);
        }
        // A colour the theme does not name (a file without a theme part) is drawn with Office's defaults; it still follows the slot.
        ibis_doc_model::ThemeRef::new(name, via, &mods)
    }
}

fn parse_hex(value: &str) -> Option<Rgb> {
    (value.len() == 6).then(|| u32::from_str_radix(value, 16).ok()).flatten().map(Rgb)
}

/// The colour of a preset colour name (`a:prstClr`, ST_PresetColorVal of ECMA-376 Part 1: the 140 names of
/// the CSS colour keywords, `dk`/`lt`/`med` for dark/light/medium).
pub(crate) fn preset_color(name: &str) -> Rgb {
    // The long names (`darkBlue`, `lightBlue`, `mediumBlue`) are the short ones' (`dkBlue`, `ltBlue`, `medBlue`).
    let short;
    let name = match (name.strip_prefix("dark"), name.strip_prefix("light"), name.strip_prefix("medium")) {
        (Some(rest), _, _) => {
            short = format!("dk{rest}");
            short.as_str()
        }
        (_, Some(rest), _) => {
            short = format!("lt{rest}");
            short.as_str()
        }
        (_, _, Some(rest)) => {
            short = format!("med{rest}");
            short.as_str()
        }
        _ => name,
    };
    Rgb(match name {
        "aliceBlue" => 0xf0f8ff,
        "antiqueWhite" => 0xfaebd7,
        "aqua" => 0x00ffff,
        "aquamarine" => 0x7fffd4,
        "azure" => 0xf0ffff,
        "beige" => 0xf5f5dc,
        "bisque" => 0xffe4c4,
        "black" => 0x000000,
        "blanchedAlmond" => 0xffebcd,
        "blue" => 0x0000ff,
        "blueViolet" => 0x8a2be2,
        "brown" => 0xa52a2a,
        "burlyWood" => 0xdeb887,
        "cadetBlue" => 0x5f9ea0,
        "chartreuse" => 0x7fff00,
        "chocolate" => 0xd2691e,
        "coral" => 0xff7f50,
        "cornflowerBlue" => 0x6495ed,
        "cornsilk" => 0xfff8dc,
        "crimson" => 0xdc143c,
        "cyan" => 0x00ffff,
        "dkBlue" => 0x00008b,
        "dkCyan" => 0x008b8b,
        "dkGoldenrod" => 0xb8860b,
        "dkGray" => 0xa9a9a9,
        "dkGreen" => 0x006400,
        "dkGrey" => 0xa9a9a9,
        "dkKhaki" => 0xbdb76b,
        "dkMagenta" => 0x8b008b,
        "dkOliveGreen" => 0x556b2f,
        "dkOrange" => 0xff8c00,
        "dkOrchid" => 0x9932cc,
        "dkRed" => 0x8b0000,
        "dkSalmon" => 0xe9967a,
        "dkSeaGreen" => 0x8fbc8f,
        "dkSlateBlue" => 0x483d8b,
        "dkSlateGray" => 0x2f4f4f,
        "dkSlateGrey" => 0x2f4f4f,
        "dkTurquoise" => 0x00ced1,
        "dkViolet" => 0x9400d3,
        "deepPink" => 0xff1493,
        "deepSkyBlue" => 0x00bfff,
        "dimGray" => 0x696969,
        "dimGrey" => 0x696969,
        "dodgerBlue" => 0x1e90ff,
        "firebrick" => 0xb22222,
        "floralWhite" => 0xfffaf0,
        "forestGreen" => 0x228b22,
        "fuchsia" => 0xff00ff,
        "gainsboro" => 0xdcdcdc,
        "ghostWhite" => 0xf8f8ff,
        "gold" => 0xffd700,
        "goldenrod" => 0xdaa520,
        "gray" => 0x808080,
        "grey" => 0x808080,
        "green" => 0x008000,
        "greenYellow" => 0xadff2f,
        "honeydew" => 0xf0fff0,
        "hotPink" => 0xff69b4,
        "indianRed" => 0xcd5c5c,
        "indigo" => 0x4b0082,
        "ivory" => 0xfffff0,
        "khaki" => 0xf0e68c,
        "lavender" => 0xe6e6fa,
        "lavenderBlush" => 0xfff0f5,
        "lawnGreen" => 0x7cfc00,
        "lemonChiffon" => 0xfffacd,
        "ltBlue" => 0xadd8e6,
        "ltCoral" => 0xf08080,
        "ltCyan" => 0xe0ffff,
        "ltGoldenrodYellow" => 0xfafad2,
        "ltGray" => 0xd3d3d3,
        "ltGreen" => 0x90ee90,
        "ltGrey" => 0xd3d3d3,
        "ltPink" => 0xffb6c1,
        "ltSalmon" => 0xffa07a,
        "ltSeaGreen" => 0x20b2aa,
        "ltSkyBlue" => 0x87cefa,
        "ltSlateGray" => 0x778899,
        "ltSlateGrey" => 0x778899,
        "ltSteelBlue" => 0xb0c4de,
        "ltYellow" => 0xffffe0,
        "lime" => 0x00ff00,
        "limeGreen" => 0x32cd32,
        "linen" => 0xfaf0e6,
        "magenta" => 0xff00ff,
        "maroon" => 0x800000,
        "medAquamarine" => 0x66cdaa,
        "medBlue" => 0x0000cd,
        "medOrchid" => 0xba55d3,
        "medPurple" => 0x9370db,
        "medSeaGreen" => 0x3cb371,
        "medSlateBlue" => 0x7b68ee,
        "medSpringGreen" => 0x00fa9a,
        "medTurquoise" => 0x48d1cc,
        "medVioletRed" => 0xc71585,
        "midnightBlue" => 0x191970,
        "mintCream" => 0xf5fffa,
        "mistyRose" => 0xffe4e1,
        "moccasin" => 0xffe4b5,
        "navajoWhite" => 0xffdead,
        "navy" => 0x000080,
        "oldLace" => 0xfdf5e6,
        "olive" => 0x808000,
        "oliveDrab" => 0x6b8e23,
        "orange" => 0xffa500,
        "orangeRed" => 0xff4500,
        "orchid" => 0xda70d6,
        "paleGoldenrod" => 0xeee8aa,
        "paleGreen" => 0x98fb98,
        "paleTurquoise" => 0xafeeee,
        "paleVioletRed" => 0xdb7093,
        "papayaWhip" => 0xffefd5,
        "peachPuff" => 0xffdab9,
        "peru" => 0xcd853f,
        "pink" => 0xffc0cb,
        "plum" => 0xdda0dd,
        "powderBlue" => 0xb0e0e6,
        "purple" => 0x800080,
        "red" => 0xff0000,
        "rosyBrown" => 0xbc8f8f,
        "royalBlue" => 0x4169e1,
        "saddleBrown" => 0x8b4513,
        "salmon" => 0xfa8072,
        "sandyBrown" => 0xf4a460,
        "seaGreen" => 0x2e8b57,
        "seaShell" => 0xfff5ee,
        "sienna" => 0xa0522d,
        "silver" => 0xc0c0c0,
        "skyBlue" => 0x87ceeb,
        "slateBlue" => 0x6a5acd,
        "slateGray" => 0x708090,
        "slateGrey" => 0x708090,
        "snow" => 0xfffafa,
        "springGreen" => 0x00ff7f,
        "steelBlue" => 0x4682b4,
        "tan" => 0xd2b48c,
        "teal" => 0x008080,
        "thistle" => 0xd8bfd8,
        "tomato" => 0xff6347,
        "turquoise" => 0x40e0d0,
        "violet" => 0xee82ee,
        "wheat" => 0xf5deb3,
        "white" => 0xffffff,
        "whiteSmoke" => 0xf5f5f5,
        "yellow" => 0xffff00,
        "yellowGreen" => 0x9acd32,
        _ => 0x000000,
    })
}

/// Apply DrawingML colour transforms in document order as PowerPoint does.
fn apply_modifiers(color: Color, node: Node) -> Color {
    let mods: Vec<(&str, f32)> = elements(node)
        .filter(|m| crate::package::is_drawing_ns(m.tag_name().namespace()))
        .map(|m| (m.tag_name().name(), colour_attribute(m, "val").and_then(drawing_number).unwrap_or(0.0) as f32))
        .collect();
    ibis_doc_model::apply_color_modifiers(color, &mods)
}

use ibis_doc_model::theme_color::{hsl_to_rgb_f32, linear_to_srgb};

/// `h`, `s` and `l` in 0..=1.
fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let (r, g, b) = hsl_to_rgb_f32(h, s, l);
    let to8 = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    (to8(r), to8(g), to8(b))
}

/// Line widths of the theme's `a:lnStyleLst`, for `p:style/a:lnRef idx`.
pub(crate) fn line_style<'a, 'i>(theme: Node<'a, 'i>, idx: usize) -> Option<Node<'a, 'i>> {
    let list = child(child(child(theme, "themeElements")?, "fmtScheme")?, "lnStyleLst")?;
    children(list, "ln").nth(idx.checked_sub(1)?)
}

/// The fill style `idx` refers to: 1–999 index `a:fillStyleLst`, 1001 and up
/// `a:bgFillStyleLst`.
pub(crate) fn fill_style<'a, 'i>(theme: Node<'a, 'i>, idx: usize) -> Option<Node<'a, 'i>> {
    let scheme = child(child(theme, "themeElements")?, "fmtScheme")?;
    let (list, index) = if idx > 1000 { ("bgFillStyleLst", idx - 1001) } else { ("fillStyleLst", idx.checked_sub(1)?) };
    elements(child(scheme, list)?).nth(index)
}

/// The background fill style `p:bgRef idx` refers to (ECMA-376 20.1.4.2.1):
/// 1–999 index `a:fillStyleLst`, 1001 and up `a:bgFillStyleLst`, the same
/// numbering as `fill_style`.
pub(crate) fn bg_fill_style<'a, 'i>(theme: Node<'a, 'i>, idx: usize) -> Option<Node<'a, 'i>> {
    fill_style(theme, idx)
}

/// The effect style `idx` refers to: 1-based index in `a:effectStyleLst`.
pub(crate) fn effect_style<'a, 'i>(theme: Node<'a, 'i>, idx: usize) -> Option<Node<'a, 'i>> {
    let scheme = child(child(theme, "themeElements")?, "fmtScheme")?;
    let list = child(scheme, "effectStyleLst")?;
    children(list, "effectStyle").nth(idx.checked_sub(1)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_without_a_theme_uses_the_office_default_colours() {
        let theme = Theme::default();
        let colors = Colors::new(&theme, None, &[]);
        assert_eq!(colors.named("accent1").rgb, Rgb(0x4472C4));
        assert_eq!(colors.named("tx2").rgb, Rgb(0x44546A));
    }

    fn color_of(xml: &str) -> Color {
        // Colour fixtures use the same DrawingML URI as a real Office part.
        let xml=format!("<root xmlns=\"{DRAWING_NS}\">{xml}</root>");
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let theme = Theme::default();
        let colors = Colors::new(&theme, None, &[]);
        colors.resolve(doc.root_element().first_element_child().unwrap(), None).unwrap()
    }

    #[test]
    fn lum_mod_and_off_lighten() {
        // 0x4472C4 at lumMod 60% / lumOff 40% is PowerPoint's 0x8FAADC.
        let c = color_of(r#"<srgbClr val="4472C4"><lumMod val="60000"/><lumOff val="40000"/></srgbClr>"#);
        let (r, g, b) = (c.rgb.r() as i32, c.rgb.g() as i32, c.rgb.b() as i32);
        assert!((r - 0x8f).abs() <= 2 && (g - 0xaa).abs() <= 2 && (b - 0xdc).abs() <= 2, "{:06x}", c.rgb.0);
    }

    #[test]
    fn alpha_modifier() {
        let c = color_of(r#"<srgbClr val="FF0000"><alpha val="50000"/></srgbClr>"#);
        assert_eq!(c.rgb, Rgb(0xff0000));
        assert_eq!(c.alpha.u8(), 128);
    }

    #[test]
    fn alpha_offset_is_ordered_clamped_and_namespace_scoped() {
        for (transforms,expected) in [
            (r#"<alpha val="50000"/><alphaOff val="10000"/>"#,60_000),
            (r#"<alpha val="50000"/><alphaMod val="50000"/><alphaOff val="10000"/>"#,35_000),
            (r#"<alpha val="50000"/><alphaOff val="10000"/><alphaMod val="50000"/>"#,30_000),
            (r#"<alpha val="50000"/><alphaOff val="-100000"/>"#,0),
            (r#"<alpha val="50000"/><alphaOff val="100000"/>"#,100_000),
            (r#"<alpha val="50000"/><x:alphaOff xmlns:x="urn:ibis:test:alpha" val="100000"/>"#,50_000),
            (r#"<alpha val="50000"/><alphaOff xmlns:x="urn:ibis:test:alpha" x:val="100000" val="0"/>"#,50_000),
        ] {
            let color=color_of(&format!("<srgbClr val=\"112233\">{transforms}</srgbClr>"));
            assert_eq!(color.rgb,Rgb(0x112233));assert_eq!(color.alpha.ooxml(), expected,"{transforms}");
        }
    }

    #[test]
    fn scheme_colors_follow_color_map() {
        let doc = roxmltree::Document::parse(
            r#"<theme xmlns="http://schemas.openxmlformats.org/drawingml/2006/main"><themeElements><clrScheme><dk1><sysClr lastClr="000000"/></dk1><lt1><srgbClr val="FFFFFF"/></lt1></clrScheme></themeElements></theme>"#,
        )
        .unwrap();
        let theme = Theme::read(doc.root_element());
        let map = roxmltree::Document::parse(r#"<clrMap bg1="dk1" tx1="lt1"/>"#).unwrap();
        let colors = Colors::new(&theme, Some(map.root_element()), &[]);
        let tx1 = roxmltree::Document::parse(r#"<schemeClr xmlns="http://schemas.openxmlformats.org/drawingml/2006/main" val="tx1"/>"#).unwrap();
        assert_eq!(colors.resolve(tx1.root_element(), None).unwrap().rgb, Rgb(0xffffff));
    }

    /// The preset colour names (`a:prstClr`), short and long forms, as the specification names them.
    #[test]
    fn preset_colors_have_their_values() {
        assert_eq!(preset_color("moccasin"), Rgb(0xffe4b5));
        assert_eq!(preset_color("tomato"), Rgb(0xff6347));
        assert_eq!(preset_color("dkRed"), Rgb(0x8b0000));
        assert_eq!(preset_color("darkRed"), Rgb(0x8b0000));
        assert_eq!(preset_color("lightGoldenrodYellow"), Rgb(0xfafad2));
        assert_eq!(preset_color("medVioletRed"), Rgb(0xc71585));
        assert_eq!(preset_color("mediumVioletRed"), Rgb(0xc71585));
        assert_eq!(preset_color("slateGrey"), Rgb(0x708090));
        assert_eq!(preset_color("green"), Rgb(0x008000));
        assert_eq!(preset_color("lime"), Rgb(0x00ff00));
    }

    /// GitHub #491: the East Asian face of a theme by the language (the script's font, then a non-empty `ea`, then the application's own face).
    #[test]
    fn issue491_east_asian_face_follows_the_language() {
        assert_eq!(east_asian_script("zh-CN"), Some("Hans"));
        assert_eq!(east_asian_script("zh-TW"), Some("Hant"));
        assert_eq!(east_asian_script("zh-Hant-HK"), Some("Hant"));
        assert_eq!(east_asian_script("ko-KR"), Some("Hang"));
        assert_eq!(east_asian_script("ja-JP"), Some("Jpan"));
        assert_eq!(east_asian_script("en-US"), None);
        let doc = |ea: &str, scripts: &str| {
            format!(
                r#"<theme xmlns="http://schemas.openxmlformats.org/drawingml/2006/main"><themeElements><fontScheme name="t"><majorFont><latin typeface="Cambria"/><ea typeface="{ea}"/><cs typeface=""/>{scripts}</majorFont><minorFont><latin typeface="Calibri"/><ea typeface="{ea}"/><cs typeface=""/>{scripts}</minorFont></fontScheme></themeElements></theme>"#
            )
        };
        let all = r#"<font script="Jpan" typeface="Yu Gothic"/><font script="Hans" typeface="Microsoft YaHei"/>"#;
        let jpan = r#"<font script="Jpan" typeface="Yu Gothic"/>"#;
        let theme_of = |xml: String, lang: &str| {
            let d = roxmltree::Document::parse(&xml).unwrap();
            let mut t = Theme::read(d.root_element());
            t.set_east_asian_lang(Some(lang));
            t
        };
        // The script's font wins over a non-empty ea (Word's PDFs of docx-*-ea).
        assert_eq!(theme_of(doc("Meiryo", all), "zh-CN").word_east_asian_typeface(false).as_deref(), Some("Microsoft YaHei"));
        assert_eq!(theme_of(doc("Meiryo", all), "ja-JP").word_east_asian_typeface(false).as_deref(), Some("Yu Gothic"));
        // No font of the script: the ea; neither: Word's own face, never the Jpan font.
        assert_eq!(theme_of(doc("Meiryo", jpan), "zh-CN").word_east_asian_typeface(true).as_deref(), Some("Meiryo"));
        assert_eq!(theme_of(doc("", jpan), "zh-CN").word_east_asian_typeface(true).as_deref(), Some("SimHei"));
        assert_eq!(theme_of(doc("", jpan), "ko-KR").word_east_asian_typeface(false).as_deref(), Some("Batang"));
        // PowerPoint's faces of a run by its language.
        let t = theme_of(doc("", jpan), "ja-JP");
        assert_eq!(t.east_asian_faces(false).face("Jpan"), "Yu Gothic");
        assert_eq!(t.east_asian_faces(false).face("Hans"), "MS Gothic");
        assert_eq!(t.east_asian_faces(true).face("Hant"), "MS Mincho");
    }

    #[test]
    fn complex_typeface_resolves_cs_then_bidi_script_then_times_new_roman() {
        assert_eq!(bcp47_to_ooxml_script("ar-SA"), Some("Arab"));
        assert_eq!(bcp47_to_ooxml_script("fa-IR"), Some("Arab"));
        assert_eq!(bcp47_to_ooxml_script("he-IL"), Some("Hebr"));
        assert_eq!(bcp47_to_ooxml_script("iw-IL"), Some("Hebr"));
        assert_eq!(bcp47_to_ooxml_script("th-TH"), Some("Thai"));
        assert_eq!(bcp47_to_ooxml_script("hi-IN"), Some("Deva"));
        assert_eq!(bcp47_to_ooxml_script("pa-Arab-PK"), Some("Arab"));
        assert_eq!(bcp47_to_ooxml_script("en-US"), None);

        let xml = r#"<theme xmlns="http://schemas.openxmlformats.org/drawingml/2006/main"><themeElements><fontScheme name="Office">
            <majorFont><latin typeface="Cambria"/><ea typeface=""/><cs typeface=""/><font script="Jpan" typeface="MS Gothic"/><font script="Arab" typeface="Times New Roman"/><font script="Hebr" typeface="David"/></majorFont>
            <minorFont><latin typeface="Calibri"/><ea typeface=""/><cs typeface=""/><font script="Jpan" typeface="Yu Mincho"/><font script="Arab" typeface="Arial"/><font script="Hebr" typeface="David"/></minorFont>
        </fontScheme></themeElements></theme>"#;
        let doc = roxmltree::Document::parse(xml).unwrap();
        let mut theme = Theme::read(doc.root_element());
        // Without themeFontLang/@w:bidi: falls back to Times New Roman (never Cambria/Calibri).
        assert_eq!(theme.complex_typeface(true).as_deref(), Some("Times New Roman"));
        assert_eq!(theme.complex_typeface(false).as_deref(), Some("Times New Roman"));
        // Jpan east Asian resolution untouched.
        assert_eq!(theme.east_asian_typeface(true).as_deref(), Some("MS Gothic"));
        assert_eq!(theme.east_asian_typeface(false).as_deref(), Some("Yu Mincho"));
        // With ar-SA: picks Arab script fonts.
        theme.set_bidi_lang(Some("ar-SA"));
        assert_eq!(theme.complex_typeface(true).as_deref(), Some("Times New Roman"));
        assert_eq!(theme.complex_typeface(false).as_deref(), Some("Arial"));
        // With he-IL: picks Hebr script fonts.
        theme.set_bidi_lang(Some("he-IL"));
        assert_eq!(theme.complex_typeface(false).as_deref(), Some("David"));
        // Explicit <a:cs typeface="Tahoma"/> overrides script map.
        let xml_cs = xml.replace(r#"<cs typeface=""/>"#, r#"<cs typeface="Tahoma"/>"#);
        let doc_cs = roxmltree::Document::parse(&xml_cs).unwrap();
        let mut theme_cs = Theme::read(doc_cs.root_element());
        theme_cs.set_bidi_lang(Some("ar-SA"));
        assert_eq!(theme_cs.complex_typeface(true).as_deref(), Some("Tahoma"));
        assert_eq!(theme_cs.complex_typeface(false).as_deref(), Some("Tahoma"));
    }
}
