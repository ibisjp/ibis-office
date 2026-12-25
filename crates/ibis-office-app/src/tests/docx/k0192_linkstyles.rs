// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 (#400), the user's instruction d-400-linkstyles: ibisOffice does not read the PC's Normal.dotm; it has its own default template (Normal),
//! and a document with `w:linkStyles` takes its values when it is opened. The values are those of a fresh Word's Normal.dotm (Windows' and the
//! Mac's differ), kept as data files with their source in a README; Microsoft's Normal.dotm itself is not bundled.
//! Test design: `tasks/doc/test-design/K0192-linkstyles.md` (L01-L24).
//!
//! The fixtures are `test/fixtures/k0192-linkstyles/` (its `make_fixtures.py`); Word's numbers are
//! `test/fixtures/office-truth/2026-12-20-k0192-linkstyles.tsv` (its `extract_truth.py`, from Windows Word 16.0.20625's PDFs, Japanese UI).
//! The data are `crates/ibis-formats/data/normal-template/<win|mac>-<ja|en>.xml`: a combination whose file is not there yet keeps the document's
//! styles as they are.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use ibis_doc_model::{FlowDocument, FlowStyle, LineHeight};
use ibis_office_pdf::ibis_pdf::CharBox;

/// How far a baseline may be from Word's (pt): the DrK comparison's (testRule.md 10).
#[cfg(windows)]
const BASELINE_TOL: f32 = 0.25;
/// How far a line's width (the first character's left to the last one's right, with kerning) may be from Word's (pt). Word draws at its
/// PDF's sizes (11.04 for 11): 0.4 % of a 45 pt line is 0.18 pt. Kerning (the template's `w:kern` 2) moves TitleText 3.06 pt.
#[cfg(windows)]
const WIDTH_TOL: f32 = 0.3;
/// How far a character's size (the height of its cell in the PDF, one em) may be from the size the styles give (pt).
#[cfg(windows)]
const SIZE_TOL: f32 = 0.05;
/// The paragraphs of every probe, in order (`make_fixtures.py`).
#[cfg(windows)]
const PARAS: [&str; 5] = ["BodyText", "HeadText", "MineText", "TitleText", "BodyTwo"];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(root().join("test/fixtures/k0192-linkstyles").join(format!("{name}.docx"))).unwrap_or_else(|e| panic!("the fixture {name}: {e}"))
}

/// The template's data file for the platform (`mac`: macOS and iOS) and the document's language (`japanese`: its Normal's id is `a`), if it is here.
fn template_file(mac: bool, japanese: bool) -> Option<String> {
    let name = format!("{}-{}.xml", if mac { "mac" } else { "win" }, if japanese { "ja" } else { "en" });
    std::fs::read_to_string(root().join("crates/ibis-formats/data/normal-template").join(name)).ok()
}

/// The platform this runs on, as the template is chosen (macOS and iOS: the Mac's; the others: Windows').
const MAC: bool = cfg!(any(target_os = "macos", target_os = "ios"));

/// A line of page 1 of a PDF: its characters without spaces, its baseline from the page's top, its first character's left, its width and size.
// The places are compared with Word's on Windows only (L04-L08, L14, L19: the typefaces are Windows'); elsewhere a line is compared whole (L12, L15, L16).
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Debug, PartialEq)]
struct Line {
    text: String,
    baseline: f32,
    x0: f32,
    width: f32,
    size: f32,
}

#[cfg(windows)]
/// Word's line of `probe` (`ls0`..`ls4`) that reads `text`: (family, baseline, x0, width).
fn word(probe: &str, text: &str) -> (String, f32, f32, f32) {
    let tsv = std::fs::read_to_string(root().join("test/fixtures/office-truth/2026-12-20-k0192-linkstyles.tsv")).expect("Word's numbers");
    for line in tsv.lines().filter(|l| !l.starts_with('#') && !l.starts_with("probe\t") && !l.trim().is_empty()) {
        let c: Vec<&str> = line.split('\t').collect();
        if c[0] == probe && c[1] == text {
            return (c[2].to_string(), c[4].parse().unwrap(), c[5].parse().unwrap(), c[6].parse().unwrap());
        }
    }
    panic!("Word's numbers have no {probe} {text}");
}

/// The PDF `--export pdf` makes of `bytes`: the lines of page 1 and the names of the fonts it holds (without the subset's tag), and the page count.
fn export(bytes: &[u8], tag: &str) -> (Vec<Line>, BTreeSet<String>, usize) {
    let name = format!("{tag}.docx");
    let parsed = crate::parse_args_from(["--export".to_string(), "pdf".to_string(), name.clone()]).expect("the arguments");
    let out_dir = crate::test_support::private_dir(&format!("k0192_linkstyles_{tag}"));
    let options = crate::export_options(&parsed, crate::export::Format::Pdf, out_dir.clone(), tag.to_string(), Some(name), bytes).expect("export_options");
    let presentation = ibis_formats::read(bytes).expect("the fixture opens");
    crate::export::export(presentation, &options).expect("the PDF");
    let pdf = std::fs::read(out_dir.join(format!("{tag}.pdf"))).expect("the PDF made");
    let fonts = String::from_utf8_lossy(&pdf)
        .split("/BaseFont")
        .skip(1)
        .filter_map(|rest| rest.trim_start().strip_prefix('/')?.split(|c: char| c.is_whitespace() || "/<>[]()".contains(c)).next().map(|n| n.split_once('+').map_or(n, |(_, n)| n).to_string()))
        .collect();
    let mut container = ibis_office_pdf::ibis_pdf::PdfContainer::from_bytes(pdf).expect("a PDF");
    let count = ibis_office_pdf::ibis_pdf::scene::collect_pages(&mut container).expect("its pages").len();
    let chars: Vec<CharBox> = if count == 0 {
        Vec::new()
    } else {
        ibis_office_pdf::ibis_pdf::interpret::interpret_page_scene(&mut container, 0).expect("page 1").text_index.chars
    };
    (lines_of(&chars), fonts, count)
}

/// The lines of a page, top to bottom: the characters (no spaces) of one baseline (the bottom of their cells, within 0.5 pt), left to right.
fn lines_of(chars: &[CharBox]) -> Vec<Line> {
    let mut sorted: Vec<&CharBox> = chars.iter().filter(|c| !c.ch.is_whitespace()).collect();
    sorted.sort_by(|a, b| a.rect_pt.y1.total_cmp(&b.rect_pt.y1));
    let mut bands: Vec<Vec<&CharBox>> = Vec::new();
    for c in sorted {
        match bands.last_mut() {
            Some(band) if (c.rect_pt.y1 - band[0].rect_pt.y1).abs() <= 0.5 => band.push(c),
            _ => bands.push(vec![c]),
        }
    }
    bands
        .into_iter()
        .map(|mut band| {
            band.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
            let (first, last) = (band[0], band[band.len() - 1]);
            Line {
                text: band.iter().map(|c| c.ch).collect(),
                baseline: first.rect_pt.y1,
                x0: first.rect_pt.x0,
                width: last.rect_pt.x1 - first.rect_pt.x0,
                size: first.rect_pt.y1 - first.rect_pt.y0,
            }
        })
        .collect()
}

#[cfg(windows)]
/// A font's name as a key: lower case, letters and digits only (`ArialMT` -> `arialmt`, `YuMincho-Regular` -> `yuminchoregular`).
fn key(name: &str) -> String {
    name.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

#[cfg(windows)]
fn holds(fonts: &BTreeSet<String>, family: &str) -> bool {
    fonts.iter().any(|f| key(f).contains(&key(family)))
}

#[cfg(windows)]
/// The sizes the styles give the five paragraphs (pt) where the document's own definitions are used (`ls0`) and where the template's are (`ls1`-`ls4`).
fn sizes(template: bool) -> [f32; 5] {
    let body = if template { 10.5 } else { 11.0 };
    [body, 20.0, 14.0, 18.0, body]
}

#[cfg(windows)]
/// The PDF of fixture `name` is Word's PDF of `probe`: every paragraph's line where Word puts it (baseline), as wide (the typeface and the
/// kerning), at the size the styles give; the fonts Word uses are held and the ones `not_held` are not. `edited` leaves out the width
/// of the lines whose text was edited (L14).
fn assert_as_word(lines: &[Line], fonts: &BTreeSet<String>, name: &str, probe: &str, not_held: &[&str], edited: &[&str]) {
    let template = probe != "ls0";
    let mut wrong = Vec::new();
    for (i, para) in PARAS.iter().enumerate() {
        let (family, baseline, x0, width) = word(probe, para);
        let Some(line) = lines.iter().find(|l| l.text.starts_with(para)) else {
            wrong.push(format!("{para}: not in the PDF (lines {:?})", lines.iter().map(|l| &l.text).collect::<Vec<_>>()));
            continue;
        };
        if (line.baseline - baseline).abs() > BASELINE_TOL {
            wrong.push(format!("{para}: baseline {:.2} pt, Word {baseline:.2}", line.baseline));
        }
        if (line.x0 - x0).abs() > BASELINE_TOL {
            wrong.push(format!("{para}: left {:.2} pt, Word {x0:.2}", line.x0));
        }
        if !edited.contains(para) && (line.width - width).abs() > WIDTH_TOL {
            wrong.push(format!("{para}: width {:.2} pt, Word {width:.2} ({family})", line.width));
        }
        let size = sizes(template)[i];
        if (line.size - size).abs() > SIZE_TOL {
            wrong.push(format!("{para}: size {:.2} pt, the styles {size}", line.size));
        }
        if !holds(fonts, &family) {
            wrong.push(format!("{para}: Word draws it in {family}; the PDF holds {fonts:?}"));
        }
    }
    for family in not_held {
        if holds(fonts, family) {
            wrong.push(format!("the PDF holds {family}, which Word does not use ({fonts:?})"));
        }
    }
    assert!(wrong.is_empty(), "{name} is not Word's {probe}:\n{}", wrong.join("\n"));
}

fn flow(bytes: &[u8]) -> FlowDocument {
    let opened = ibis_formats::read(bytes).expect("the fixture opens");
    (*opened.flow.expect("a document")).clone()
}

fn normal(doc: &FlowDocument) -> &FlowStyle {
    let id = doc.styles.default_paragraph.as_deref().expect("the document's Normal");
    doc.styles.styles.get(id).expect("the Normal style")
}

#[cfg(not(any(target_os = "macos", target_os = "ios")))]
/// The values of win-ja.xml, the Normal.dotm of Windows Word 16.0.20625 with a Japanese UI (2026-11-25), as the opened document has them:
/// docDefaults' rPr (the theme's minor fonts, kern 2, 10.5 pt, szCs 12 pt, en-US / ja-JP / ar-SA), an empty pPrDefault (no space after,
/// single lines) and a Normal with only `w:widowControl w:val="0"`.
fn assert_win_ja_values(doc: &FlowDocument, name: &str, minor_latin: &str) {
    let run = &doc.styles.defaults_run;
    assert_eq!(run.size, Some(1050), "{name}: docDefaults' size, Normal.dotm's sz 21");
    assert_eq!(run.cs_size, Some(1200), "{name}: docDefaults' szCs 24");
    assert_eq!(run.kern, Some(2), "{name}: docDefaults' kern 2");
    assert_eq!(run.font_theme.as_deref(), Some("minorHAnsi"), "{name}: asciiTheme");
    assert_eq!(run.h_ansi_font_theme.as_deref(), Some("minorHAnsi"), "{name}: hAnsiTheme");
    assert_eq!(run.east_asian_font_theme.as_deref(), Some("minorEastAsia"), "{name}: eastAsiaTheme");
    assert_eq!(run.cs_font_theme.as_deref(), Some("minorBidi"), "{name}: cstheme");
    assert_eq!(run.font.as_deref(), Some(minor_latin), "{name}: the minor Latin font the theme gives");
    assert_eq!((run.lang.as_deref(), run.lang_east_asia.as_deref(), run.lang_bidi.as_deref()), (Some("en-US"), Some("ja-JP"), Some("ar-SA")), "{name}: lang");
    let para = &doc.styles.defaults_para;
    assert_eq!(para.after.unwrap_or(0), 0, "{name}: no space after (an empty pPrDefault)");
    assert_eq!(para.before.unwrap_or(0), 0, "{name}: no space before");
    assert!(matches!(para.line, None | Some(LineHeight::Auto(240))), "{name}: single lines, not {:?}", para.line);
    let normal = normal(doc);
    assert_eq!(normal.para.widow_control, Some(false), "{name}: Normal's widowControl 0");
    assert_eq!((normal.run.font.as_deref(), normal.run.size), (None, None), "{name}: Normal has no font and no size of its own");
    assert_eq!((normal.para.after, normal.para.line), (None, None), "{name}: Normal has no spacing of its own");
}

/// The value of `attr` on the first `<w:tag` inside `<w:section ...>...</w:section>` of a template's data (none: `None`).
fn data_value(xml: &str, section: &str, tag: &str, attr: &str) -> Option<String> {
    let start = xml.find(&format!("<w:{section}"))?;
    let open_end = start + xml[start..].find('>')?;
    // `<w:pPrDefault/>`: nothing inside.
    let part = if xml[..open_end].ends_with('/') { &xml[start..=open_end] } else { &xml[start..start + xml[start..].find(&format!("</w:{section}>"))?] };
    let at = part.find(&format!("<w:{tag} "))?;
    let element = &part[at..at + part[at..].find('>')?];
    let rest = &element[element.find(&format!("{attr}=\""))? + attr.len() + 2..];
    Some(rest[..rest.find('"')?].to_string())
}

/// The opened document has the values of the template `xml` (any of the four data files): docDefaults' size, szCs and kern, the space after
/// and the line of pPrDefault, the Normal's widow control.
fn assert_template_values(doc: &FlowDocument, xml: &str, name: &str) {
    let num = |section: &str, tag: &str, attr: &str| data_value(xml, section, tag, attr).map(|v| v.parse::<u32>().expect("a number"));
    let run = &doc.styles.defaults_run;
    assert_eq!(run.size, num("rPrDefault", "sz", "w:val").map(|v| v * 50), "{name}: docDefaults' size");
    assert_eq!(run.cs_size, num("rPrDefault", "szCs", "w:val").map(|v| v * 50), "{name}: docDefaults' szCs");
    assert_eq!(run.kern, num("rPrDefault", "kern", "w:val"), "{name}: docDefaults' kern");
    let after_twips = num("pPrDefault", "spacing", "w:after").unwrap_or(0) as i64;
    assert_eq!(doc.styles.defaults_para.after.unwrap_or(0), after_twips * 635, "{name}: pPrDefault's space after");
    let line = num("pPrDefault", "spacing", "w:line").unwrap_or(240);
    let got = match doc.styles.defaults_para.line {
        None => 240,
        Some(LineHeight::Auto(v)) => v,
        Some(other) => panic!("{name}: pPrDefault's line {line} (auto), not {other:?}"),
    };
    assert_eq!(got, line, "{name}: pPrDefault's line");
    let widow = xml.find("w:widowControl w:val=\"0\"").is_some();
    assert_eq!(normal(doc).para.widow_control.unwrap_or(true), !widow, "{name}: Normal's widow control");
}

/// The styles other than Normal, the page and the body's own content (paragraphs, style references, direct formatting and runs — excluding
/// the resolved style fields that reflect the updated defaults/Normal) are those of the document without `w:linkStyles`.
fn assert_untouched(with: &FlowDocument, without: &FlowDocument, name: &str) {
    use ibis_doc_model::Block;
    let normal_id = with.styles.default_paragraph.clone();
    assert_eq!(normal_id, without.styles.default_paragraph, "{name}: the Normal's id");
    for (id, style) in &without.styles.styles {
        if Some(id) != normal_id.as_ref() {
            assert_eq!(with.styles.styles.get(id), Some(style), "{name}: the style {id} is the document's");
        }
    }
    assert_eq!(with.styles.styles.len(), without.styles.styles.len(), "{name}: no style added or taken away");
    assert_eq!(with.page, without.page, "{name}: the page");
    assert_eq!(with.body.len(), without.body.len(), "{name}: the body's block count");
    for (i, (a, b)) in with.body.iter().zip(&without.body).enumerate() {
        match (a, b) {
            (Block::Paragraph(pa), Block::Paragraph(pb)) => {
                assert_eq!(pa.id, pb.id, "{name}: para {i} id");
                assert_eq!(pa.style, pb.style, "{name}: para {i} style ref");
                assert_eq!(pa.direct, pb.direct, "{name}: para {i} direct formatting");
                assert_eq!(pa.mark_format, pb.mark_format, "{name}: para {i} mark formatting");
                assert_eq!(pa.runs.len(), pb.runs.len(), "{name}: para {i} run count");
                for (j, (ra, rb)) in pa.runs.iter().zip(&pb.runs).enumerate() {
                    assert_eq!(ra.kind, rb.kind, "{name}: para {i} run {j} kind");
                    assert_eq!(ra.format, rb.format, "{name}: para {i} run {j} direct format");
                    assert_eq!(ra.char_style, rb.char_style, "{name}: para {i} run {j} char style");
                    assert_eq!(ra.link, rb.link, "{name}: para {i} run {j} link");
                    assert_eq!(ra.revision, rb.revision, "{name}: para {i} run {j} revision");
                }
            }
            _ => assert_eq!(a, b, "{name}: block {i}"),
        }
    }
}

/// L01: win-ja.xml has the values of the PC's Normal.dotm (d-400-linkstyles: Windows Word 16.0.20625, Japanese UI, 2026-11-25), and only the
/// parts the design takes (docDefaults, the Normal style, the theme's fonts).
fn run_l01_win_ja_data_are_normal_dotm_values() {
    let xml = template_file(false, true).expect("crates/ibis-formats/data/normal-template/win-ja.xml");
    for (section, tag, attr, want) in [
        ("rPrDefault", "rFonts", "w:asciiTheme", "minorHAnsi"),
        ("rPrDefault", "rFonts", "w:eastAsiaTheme", "minorEastAsia"),
        ("rPrDefault", "rFonts", "w:hAnsiTheme", "minorHAnsi"),
        ("rPrDefault", "rFonts", "w:cstheme", "minorBidi"),
        ("rPrDefault", "kern", "w:val", "2"),
        ("rPrDefault", "sz", "w:val", "21"),
        ("rPrDefault", "szCs", "w:val", "24"),
        ("rPrDefault", "lang", "w:val", "en-US"),
        ("rPrDefault", "lang", "w:eastAsia", "ja-JP"),
        ("rPrDefault", "lang", "w:bidi", "ar-SA"),
    ] {
        assert_eq!(data_value(&xml, section, tag, attr).as_deref(), Some(want), "win-ja.xml: {section} {tag} {attr}");
    }
    assert!(data_value(&xml, "pPrDefault", "spacing", "w:after").is_none() && data_value(&xml, "pPrDefault", "spacing", "w:line").is_none(), "win-ja.xml: an empty pPrDefault");
    let normal = &xml[xml.find("w:styleId=\"a\"").expect("the Normal style, id a")..];
    let normal = &normal[..normal.find("</w:style>").expect("its end")];
    assert!(normal.contains("<w:name w:val=\"Normal\"/>") && normal.contains("w:widowControl w:val=\"0\""), "win-ja.xml: Normal {normal}");
    assert!(!normal.contains("<w:rPr") && !normal.contains("<w:spacing"), "win-ja.xml: Normal has only widowControl: {normal}");
    assert_eq!(xml.matches("<w:style ").count(), 1, "win-ja.xml: only the Normal style (the styles Normal.dotm does not have stay the document's)");
    let minor = &xml[xml.find("<a:minorFont>").expect("the minor fonts")..];
    let major = &xml[xml.find("<a:majorFont>").expect("the major fonts")..];
    assert!(minor.starts_with("<a:minorFont><a:latin typeface=\"游明朝\""), "win-ja.xml: the minor Latin font 游明朝");
    assert!(major.starts_with("<a:majorFont><a:latin typeface=\"游ゴシック Light\""), "win-ja.xml: the major Latin font 游ゴシック Light");
}

/// L02: the data say where they come from (a README naming each file and the Word it was taken from) and are not Microsoft's files: no
/// Normal.dotm, no .dotx, every file a text XML or the README.
fn run_l02_readme_and_no_microsoft_file() {
    let dir = root().join("crates/ibis-formats/data/normal-template");
    let readme = std::fs::read_to_string(dir.join("README.md")).expect("data/normal-template/README.md");
    assert!(readme.contains("Normal.dotm"), "README: says the values are Normal.dotm's");
    assert!(readme.contains("16.0.20625"), "README: the Word win-ja.xml was taken from (16.0.20625)");
    for entry in std::fs::read_dir(&dir).expect("the folder") {
        let path = entry.expect("an entry").path();
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        let lower = file.to_ascii_lowercase();
        assert!(!lower.ends_with(".dotm") && !lower.ends_with(".dotx") && !lower.ends_with(".dot"), "{file}: Microsoft's template is not bundled");
        if lower.ends_with(".xml") {
            // The four templates, and the English Word's defaults for a document with no docDefaults (#400).
            assert!(["win-ja.xml", "win-en.xml", "mac-ja.xml", "mac-en.xml", "no-doc-defaults-en.xml"].contains(&lower.as_str()), "{file}: a name of the data");
            let text = std::fs::read(&path).expect("the file");
            assert!(text.starts_with(b"<?xml") || text.starts_with(b"\xEF\xBB\xBF<?xml"), "{file}: an XML, not a package (a renamed .dotm)");
            assert!(readme.contains(&file), "README: names {file} and where it comes from");
        } else {
            assert_eq!(lower, "readme.md", "{file}: only the data and the README");
        }
    }
}

/// L03: which data a document takes: on this platform (macOS and iOS: mac-*, the others win-*), by the document's language (Normal's id `a`:
/// ja, else en). Where the file is here the opened document has its values; where it is not, the document's styles are kept (the same as
/// without `w:linkStyles`). Both languages on the platform it runs on (the Mac's are checked on the Mac).
fn run_l03_template_chosen_by_platform_and_language() {
    for (japanese, linked, unlinked) in [(true, "ls1-ja", "ls0-ja"), (false, "ls1-en", "ls0-en")] {
        let with = flow(&fixture(linked));
        let without = flow(&fixture(unlinked));
        match template_file(MAC, japanese) {
            Some(xml) => {
                assert_template_values(&with, &xml, linked);
                assert_untouched(&with, &without, linked);
            }
            None => assert_eq!(with.styles, without.styles, "{linked}: no data for (mac {MAC}, ja {japanese}): the document's styles as they are"),
        }
    }
}

/// L04 (the guard: passes before too): a document without `w:linkStyles` is drawn as Word draws it (ls0): its own defaults (Arial 11 pt,
/// 8 pt after, line 259) and styles, no kerning.
#[cfg(windows)]
fn run_l04_no_link_styles_as_word() {
    let (lines, fonts, _) = export(&fixture("ls0-ja"), "l04");
    assert_as_word(&lines, &fonts, "ls0-ja", "ls0", &["tahoma", "yumincho"], &[]);
}

/// L05: `w:linkStyles`: the defaults and Normal are the template's (10.5 pt, no space after, single lines, kerning on), the other styles the
/// document's; the fonts the document's theme gives (Arial).
#[cfg(windows)]
fn run_l05_link_styles_as_word() {
    let (lines, fonts, _) = export(&fixture("ls1-ja"), "l05");
    assert_as_word(&lines, &fonts, "ls1-ja", "ls1", &["tahoma", "yumincho"], &[]);
}

/// L06: `w:linkStyles` and no theme in the document: the template's theme (minor 游明朝) for Normal's text.
#[cfg(windows)]
fn run_l06_no_theme_takes_the_templates_theme_as_word() {
    let (lines, fonts, _) = export(&fixture("ls2-ja-notheme"), "l06");
    assert_as_word(&lines, &fonts, "ls2-ja-notheme", "ls2", &["arial", "tahoma"], &[]);
}

/// L07: `w:linkStyles` and a font written in docDefaults (Tahoma): the template's defaults replace it (Arial, the document's theme's minor).
#[cfg(windows)]
fn run_l07_explicit_defaults_replaced_as_word() {
    let (lines, fonts, _) = export(&fixture("ls3-ja-explicit"), "l07");
    assert_as_word(&lines, &fonts, "ls3-ja-explicit", "ls3", &["tahoma", "yumincho"], &[]);
}

/// L08: `w:linkStyles` and a Normal with Tahoma 15 pt: the template's Normal replaces it.
#[cfg(windows)]
fn run_l08_normal_replaced_as_word() {
    let (lines, fonts, _) = export(&fixture("ls4-ja-normalfont"), "l08");
    assert_as_word(&lines, &fonts, "ls4-ja-normalfont", "ls4", &["tahoma", "yumincho"], &[]);
}

/// L09: the opened ls1-ja has win-ja's values (docDefaults, Normal) with the document's theme (Arial), and nothing else changed: Heading1
/// (Courier New 20 pt red, no space), Mine and Title as written, the same page and body as ls0-ja.
#[cfg(not(any(target_os = "macos", target_os = "ios")))]
fn run_l09_model_has_template_values_and_the_rest_untouched() {
    use ibis_doc_model::Rgb;
    let with = flow(&fixture("ls1-ja"));
    let without = flow(&fixture("ls0-ja"));
    assert_win_ja_values(&with, "ls1-ja", "Arial");
    assert_untouched(&with, &without, "ls1-ja");
    let heading = with.styles.styles.get("Heading1").expect("Heading1");
    assert_eq!((heading.run.font.as_deref(), heading.run.size, heading.run.color), (Some("Courier New"), Some(2000), Some(Rgb(0xFF0000))), "Heading1");
    let mine = with.styles.styles.get("Mine").expect("Mine");
    assert_eq!((mine.run.font.as_deref(), mine.run.size, mine.based_on.as_deref()), (Some("Georgia"), Some(1400), Some("a")), "Mine");
    let title = with.styles.styles.get("Title").expect("Title");
    assert_eq!((title.run.font.as_deref(), title.run.size), (Some("Verdana"), Some(1800)), "Title");
    assert!(with.link_styles, "ls1-ja keeps w:linkStyles");
}

/// L10: the template replaces what the document wrote: docDefaults' Tahoma (ls3) and Normal's Tahoma 15 pt (ls4); without a theme the
/// template's minor font (ls2: 游明朝).
#[cfg(not(any(target_os = "macos", target_os = "ios")))]
fn run_l10_model_replaces_what_the_document_wrote() {
    let ls3 = flow(&fixture("ls3-ja-explicit"));
    assert_eq!(ls3.styles.defaults_run.font.as_deref(), Some("Arial"), "ls3: docDefaults' Tahoma replaced by the template's minorHAnsi (Arial)");
    assert_win_ja_values(&ls3, "ls3-ja-explicit", "Arial");
    let ls4 = flow(&fixture("ls4-ja-normalfont"));
    assert_win_ja_values(&ls4, "ls4-ja-normalfont", "Arial");
    let ls2 = flow(&fixture("ls2-ja-notheme"));
    assert_win_ja_values(&ls2, "ls2-ja-notheme", "游明朝");
    let ls9 = flow(&fixture("ls9-ja-all"));
    assert_win_ja_values(&ls9, "ls9-ja-all", "游明朝");
    assert_eq!(ls9.styles, ls2.styles, "ls9-ja-all: no theme + docDefaults Tahoma + Normal Tahoma 15 pt all replaced to match ls2-ja-notheme");
    assert_ne!(ls9.styles, flow(&fixture("ls9-ja-all-nolink")).styles, "ls9-ja-all differs from ls9-ja-all-nolink");
}

/// L11: the template's theme where the document has none: majorHAnsi is 游ゴシック Light (ls5-ja-major-notheme); where the document has a theme,
/// its own major font (Impact, ls5-ja-major).
#[cfg(not(any(target_os = "macos", target_os = "ios")))]
fn run_l11_template_theme_major_font() {
    let none = flow(&fixture("ls5-ja-major-notheme"));
    assert_eq!(none.styles.styles.get("Major").and_then(|s| s.run.font.as_deref()), Some("游ゴシック Light"), "no theme: the template's major font");
    assert_eq!(none.styles.defaults_run.font.as_deref(), Some("游明朝"), "no theme: the template's minor font");
    let own = flow(&fixture("ls5-ja-major"));
    assert_eq!(own.styles.styles.get("Major").and_then(|s| s.run.font.as_deref()), Some("Impact"), "the document's theme: its own major font");
    assert_eq!(own.styles.defaults_run.font.as_deref(), Some("Arial"), "the document's theme: its own minor font");
}

/// L12 (the guard): `w:linkStyles w:val="0"` and `w:val="false"` are off: the same document as without it (model and PDF); `w:val="true"` is on (as ls1-ja).
fn run_l12_link_styles_off_by_value() {
    let off = flow(&fixture("ls0-ja"));
    for name in ["ls1-ja-val0", "ls1-ja-false"] {
        assert_eq!(flow(&fixture(name)).styles, off.styles, "{name}: off, the document's styles");
        assert_eq!(export(&fixture(name), &format!("l12_{name}")).0, export(&fixture("ls0-ja"), "l12_ls0").0, "{name}: the PDF of ls0-ja");
    }
    assert_eq!(flow(&fixture("ls1-ja-true")).styles, flow(&fixture("ls1-ja")).styles, "ls1-ja-true: on, as ls1-ja");
}

/// L13: the window opens a file through `ibis_formats::open` (the MCP's app_open_document too), `--export` through `read`: the same styles.
fn run_l13_open_and_read_give_the_same() {
    for name in ["ls1-ja", "ls2-ja-notheme", "ls4-ja-normalfont", "ls1-en"] {
        let opened = ibis_formats::open(fixture(name)).expect("open").presentation.flow.expect("a document");
        assert_eq!(opened.styles, flow(&fixture(name)).styles, "{name}: open and read");
    }
}

/// L14: saved and opened again, the document is drawn as before and as Word: not edited (ls1, ls2), and with a paragraph's text edited (the
/// document written again; ls1's MineText becomes MineTextX).
#[cfg(windows)]
fn run_l14_saved_and_reopened_as_word() {
    use ibis_doc_model::{Block, FlowRunKind};
    for (name, probe, not_held) in [("ls1-ja", "ls1", &["tahoma", "yumincho"][..]), ("ls2-ja-notheme", "ls2", &["arial", "tahoma"][..])] {
        let opened = ibis_formats::open(fixture(name)).expect("open");
        let saved = opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).expect("saved");
        let (lines, fonts, _) = export(&saved, &format!("l14_{probe}_saved"));
        assert_as_word(&lines, &fonts, &format!("{name} saved"), probe, not_held, &[]);
        assert_eq!(lines, export(&fixture(name), &format!("l14_{probe}_before")).0, "{name}: saved, the same PDF as before");
    }
    let opened = ibis_formats::open(fixture("ls1-ja")).expect("open");
    let mut presentation = opened.presentation.clone();
    let doc = std::sync::Arc::make_mut(presentation.flow.as_mut().expect("a document"));
    let mut edited = false;
    for block in &mut doc.body {
        if let Block::Paragraph(p) = block
            && p.text() == "MineText"
            && let Some(run) = p.runs.first_mut()
        {
            run.kind = FlowRunKind::Text("MineTextX".into());
            edited = true;
        }
    }
    assert!(edited, "MineText found");
    let saved = opened.source.save(&presentation, ibis_formats::SaveOptions::default()).expect("saved");
    let (lines, fonts, _) = export(&saved, "l14_ls1_edited");
    assert!(lines.iter().any(|l| l.text == "MineTextX"), "the edit is saved");
    assert_as_word(&lines, &fonts, "ls1-ja edited and saved", "ls1", &["tahoma", "yumincho"], &["MineText"]);
}

/// L15 (no data yet: the guard): an English Word's document (Normal's id `Normal`, Word's probes as they are) with `w:linkStyles` keeps its
/// styles while win-en.xml (mac-en.xml on the Mac) is not here: the same model and PDF as without it. Skipped once the data are here (L21, L23).
fn run_l15_english_document_unchanged_without_data() {
    if template_file(MAC, false).is_some() {
        eprintln!("L15: the English template is here; L21/L23 check it");
        return;
    }
    assert_eq!(flow(&fixture("ls1-en")).styles, flow(&fixture("ls0-en")).styles, "ls1-en: the document's styles");
    assert_eq!(export(&fixture("ls1-en"), "l15_ls1en").0, export(&fixture("ls0-en"), "l15_ls0en").0, "ls1-en: the PDF of ls0-en");
}

/// L16: edges: no styles part (the same as without `w:linkStyles`: no Normal of a Japanese Word to tell the language); only a Normal and no
/// docDefaults (the template's defaults); an empty body (one page, nothing drawn, no failure).
fn run_l16_edges() {
    let none = fixture("ls6-nostyles");
    assert_eq!(flow(&none).styles, flow(&fixture("ls6-nostyles-nolink")).styles, "no styles part: as without linkStyles");
    assert_eq!(export(&none, "l16_nostyles").0, export(&fixture("ls6-nostyles-nolink"), "l16_nostyles_nolink").0, "no styles part: the same PDF");
    // Nor with a styles part that has no defaults and no Normal (Windows Word 16.0.20625 ja, 2026-12-24: the two PDFs are the same, Arial 10.5 pt of the theme).
    let (link, nolink) = (fixture("ls10-nonormal"), fixture("ls10-nonormal-nolink"));
    assert_eq!(flow(&link).styles, flow(&nolink).styles, "no Normal and no defaults: as without linkStyles");
    let run = flow(&link).styles.defaults_run.clone();
    assert_eq!((run.font.as_deref(), run.size), (Some("Arial"), Some(1050)), "Word's own defaults, in the document's theme");
    let only = flow(&fixture("ls7-ja-onlynormal"));
    match template_file(MAC, true) {
        Some(xml) => assert_template_values(&only, &xml, "ls7-ja-onlynormal"),
        None => assert_eq!(only.styles, flow(&fixture("ls7-ja-onlynormal-nolink")).styles, "ls7: no data on this platform"),
    }
    let empty = fixture("ls8-ja-empty");
    let (lines, _, pages) = export(&empty, "l16_empty");
    assert_eq!((pages, lines.len()), (1, 0), "an empty body: one page, no text");
    if let Some(xml) = template_file(MAC, true) {
        assert_template_values(&flow(&empty), &xml, "ls8-ja-empty");
    }
}

/// L17: Normal.dotm's Normal has `w:widowControl w:val="0"`: a paragraph of Normal (ls1-ja) has widow control off, one of the document without
/// linkStyles (ls0-ja) on (Word's default); Heading1 based on Normal inherits it.
#[cfg(not(any(target_os = "macos", target_os = "ios")))]
fn run_l17_widow_control_from_the_template() {
    let with = flow(&fixture("ls1-ja"));
    let without = flow(&fixture("ls0-ja"));
    assert_eq!(normal(&with).para.widow_control, Some(false), "ls1-ja: off");
    assert_ne!(normal(&without).para.widow_control, Some(false), "ls0-ja: Word's default (on)");
    let chain_off = with.styles.chain("Heading1").iter().find_map(|s| s.para.widow_control);
    assert_eq!(chain_off, Some(false), "Heading1 inherits Normal's widow control");
}

/// L18 (the Mac, no data yet: the guard): on macOS and iOS a Japanese Word's document with `w:linkStyles` keeps its styles while mac-ja.xml
/// is not here (win-ja's values are not taken on the Mac).
#[cfg(any(target_os = "macos", target_os = "ios"))]
fn run_l18_mac_unchanged_without_data() {
    if template_file(true, true).is_some() {
        eprintln!("L18: mac-ja.xml is here; L22 checks it");
        return;
    }
    assert_eq!(flow(&fixture("ls1-ja")).styles, flow(&fixture("ls0-ja")).styles, "the Mac: no mac-ja.xml, the document's styles");
}

/// L19: the template's kerning (w:kern 2, 1 pt and up) kerns Verdana's TitleText and Arial's BodyText as Word does (TitleText 3.06 pt narrower than ls0).
#[cfg(windows)]
fn run_l19_kerning_from_the_template() {
    let (ls0, _, _) = export(&fixture("ls0-ja"), "l19_ls0");
    let (ls1, _, _) = export(&fixture("ls1-ja"), "l19_ls1");
    let width = |lines: &[Line], t: &str| lines.iter().find(|l| l.text == t).map(|l| l.width).unwrap_or_else(|| panic!("{t}"));
    let (word0, word1) = (word("ls0", "TitleText").3, word("ls1", "TitleText").3);
    let (ours0, ours1) = (width(&ls0, "TitleText"), width(&ls1, "TitleText"));
    assert!(((ours0 - ours1) - (word0 - word1)).abs() <= WIDTH_TOL, "TitleText kerned: {:.2} pt narrower, Word {:.2}", ours0 - ours1, word0 - word1);
}

/// L20: what the user sees in the window: the document's styles the panel and the style list show (the model) for Normal are the template's
/// size (10.5 pt) and the other styles' sizes are the document's (the same model the window lays out and the PDF is made of).
#[cfg(not(any(target_os = "macos", target_os = "ios")))]
fn run_l20_effective_sizes_of_each_style() {
    let doc = flow(&fixture("ls1-ja"));
    let size_of = |id: &str| doc.styles.chain(id).iter().find_map(|s| s.run.size).or(doc.styles.defaults_run.size);
    assert_eq!(size_of("a"), Some(1050), "Normal: 10.5 pt");
    assert_eq!(size_of("Heading1"), Some(2000), "Heading1: 20 pt");
    assert_eq!(size_of("Mine"), Some(1400), "Mine: 14 pt");
    assert_eq!(size_of("Title"), Some(1800), "Title: 18 pt");
}

/// L21 (when win-en.xml arrives): an English Word's document with `w:linkStyles` on Windows has win-en's values, the rest untouched.
#[cfg(not(any(target_os = "macos", target_os = "ios")))]
fn run_l21_win_en_values() {
    let xml = template_file(false, false).expect("crates/ibis-formats/data/normal-template/win-en.xml");
    let with = flow(&fixture("ls1-en"));
    assert_template_values(&with, &xml, "ls1-en");
    assert_untouched(&with, &flow(&fixture("ls0-en")), "ls1-en");
}

/// L22 (when mac-ja.xml arrives, on the Mac): a Japanese Word's document with `w:linkStyles` has mac-ja's values, the rest untouched.
#[cfg(any(target_os = "macos", target_os = "ios"))]
fn run_l22_mac_ja_values() {
    let xml = template_file(true, true).expect("crates/ibis-formats/data/normal-template/mac-ja.xml");
    let with = flow(&fixture("ls1-ja"));
    assert_template_values(&with, &xml, "ls1-ja (Mac)");
    assert_untouched(&with, &flow(&fixture("ls0-ja")), "ls1-ja (Mac)");
}

/// L23 (on the Mac): an English Word's document with `w:linkStyles` has mac-en's values, the rest untouched (mac-en.xml: the values Word for Mac's PDFs
/// of the bench show, 2026-12-22, #400; its README).
#[cfg(any(target_os = "macos", target_os = "ios"))]
fn run_l23_mac_en_values() {
    let xml = template_file(true, false).expect("crates/ibis-formats/data/normal-template/mac-en.xml");
    let with = flow(&fixture("ls1-en"));
    assert_template_values(&with, &xml, "ls1-en (Mac)");
    assert_untouched(&with, &flow(&fixture("ls0-en")), "ls1-en (Mac)");
}

/// L24: the template is not cached across documents in a way that leaks: ls1-ja, then ls0-ja, then ls2-ja-notheme, then ls0-ja again, each
/// opened as on its own (the theme of one is not the next one's).
fn run_l24_documents_do_not_leak_into_each_other() {
    let alone: Vec<_> = ["ls0-ja", "ls2-ja-notheme", "ls1-ja"].iter().map(|n| flow(&fixture(n)).styles).collect();
    for _ in 0..2 {
        for (i, n) in ["ls0-ja", "ls2-ja-notheme", "ls1-ja"].iter().enumerate() {
            assert_eq!(flow(&fixture(n)).styles, alone[i], "{n}: opened after the others");
        }
    }
}

#[cfg(all(test, headless_export))]
mod unit_tests {
    use super::*;

    #[test]
    fn k0192_l01_win_ja_data_are_normal_dotm_values() { run_l01_win_ja_data_are_normal_dotm_values(); }
    #[test]
    fn k0192_l02_readme_and_no_microsoft_file() { run_l02_readme_and_no_microsoft_file(); }
    #[test]
    fn k0192_l03_template_chosen_by_platform_and_language() { run_l03_template_chosen_by_platform_and_language(); }
    #[cfg(windows)]
    #[test]
    fn k0192_l04_no_link_styles_as_word() { run_l04_no_link_styles_as_word(); }
    #[cfg(windows)]
    #[test]
    fn k0192_l05_link_styles_as_word() { run_l05_link_styles_as_word(); }
    #[cfg(windows)]
    #[test]
    fn k0192_l06_no_theme_takes_the_templates_theme_as_word() { run_l06_no_theme_takes_the_templates_theme_as_word(); }
    #[cfg(windows)]
    #[test]
    fn k0192_l07_explicit_defaults_replaced_as_word() { run_l07_explicit_defaults_replaced_as_word(); }
    #[cfg(windows)]
    #[test]
    fn k0192_l08_normal_replaced_as_word() { run_l08_normal_replaced_as_word(); }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    #[test]
    fn k0192_l09_model_has_template_values_and_the_rest_untouched() { run_l09_model_has_template_values_and_the_rest_untouched(); }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    #[test]
    fn k0192_l10_model_replaces_what_the_document_wrote() { run_l10_model_replaces_what_the_document_wrote(); }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    #[test]
    fn k0192_l11_template_theme_major_font() { run_l11_template_theme_major_font(); }
    #[test]
    fn k0192_l12_link_styles_off_by_value() { run_l12_link_styles_off_by_value(); }
    #[test]
    fn k0192_l13_open_and_read_give_the_same() { run_l13_open_and_read_give_the_same(); }
    #[cfg(windows)]
    #[test]
    fn k0192_l14_saved_and_reopened_as_word() { run_l14_saved_and_reopened_as_word(); }
    #[test]
    fn k0192_l15_english_document_unchanged_without_data() { run_l15_english_document_unchanged_without_data(); }
    #[test]
    fn k0192_l16_edges() { run_l16_edges(); }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    #[test]
    fn k0192_l17_widow_control_from_the_template() { run_l17_widow_control_from_the_template(); }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    #[test]
    fn k0192_l18_mac_unchanged_without_data() { run_l18_mac_unchanged_without_data(); }
    #[cfg(windows)]
    #[test]
    fn k0192_l19_kerning_from_the_template() { run_l19_kerning_from_the_template(); }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    #[test]
    fn k0192_l20_effective_sizes_of_each_style() { run_l20_effective_sizes_of_each_style(); }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    #[test]
    fn k0192_l21_win_en_values() { run_l21_win_en_values(); }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    #[test]
    #[ignore = "K0192: mac-ja.xml のデータ待ち（届いたら外す）"]
    fn k0192_l22_mac_ja_values() { run_l22_mac_ja_values(); }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    #[test]
    fn k0192_l23_mac_en_values() { run_l23_mac_en_values(); }
    #[test]
    fn k0192_l24_documents_do_not_leak_into_each_other() { run_l24_documents_do_not_leak_into_each_other(); }
}
