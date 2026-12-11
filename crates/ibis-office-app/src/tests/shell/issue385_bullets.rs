// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #385 (`tasks/doc/test-design/issue-385.md`): the bullets of symbol typefaces on a slide and in a sheet's shape (T9 to T11),
//! in an exported PDF (T12) and in the saved file (T14). The bullet drawn is what the one question answers here
//! (`Resources::symbol_bullet`): the typeface's glyph where it has it (Windows), else the character that stands in for it (macOS's Symbol,
//! no Symbol). The test files: `scripts/test-data/make-issue385.py`.
use crate::shell::scenario::{Scenario, drawn_texts, forget_drawn_texts};
use ibis_office_render::symbol_glyph::SymbolBullet;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("pptx::issue385_t9_symbol_bullet_on_a_slide", t9 as fn()),
        ("xlsx::issue385_t10_symbol_bullet_in_a_sheet_shape", t10),
        ("pptx::issue385_t11_wingdings_bullet_is_unchanged", t11),
        ("docx::issue385_t12_pdf_has_no_notdef", t12),
        ("formats::issue385_t14_saved_bullet_keeps_symbol_and_its_code", t14),
    ]
}

/// The character the bullet of `face` and `code` is drawn with here.
fn expected(s: &mut Scenario, face: &str, code: char) -> char {
    match s.with(|e, _| e.resources.symbol_bullet(face, code)) {
        SymbolBullet::Own(c) | SymbolBullet::StandIn(c) => c,
    }
}

/// What the window laid out as text since it was opened (`open`: the lines laid out once are kept and not laid out again).
fn texts_drawn(s: &mut Scenario, label: &str) -> Vec<String> {
    s.settle();
    s.screenshot(label);
    drawn_texts()
}

/// The bullet `want` is drawn (as a line of its own), and no U+F000-range character where the stand-in is drawn.
fn check(texts: &[String], want: char, own: char, what: &str) {
    assert!(texts.iter().any(|t| t.contains(want)), "{what}: the bullet {want:?} (U+{:04X}) is drawn: {texts:?}", want as u32);
    if want != own {
        assert!(!texts.iter().any(|t| t.contains(own)), "{what}: no U+{:04X} where the typeface has no glyph for it: {texts:?}", own as u32);
    }
}

/// Opens `path` with the record of the laid-out lines started from nothing.
fn open(path: &str) -> Scenario {
    forget_drawn_texts();
    Scenario::open(path)
}

fn open_slide_two() -> Scenario {
    let mut s = open("test/editing/issue385-bullets.pptx");
    let id = s.with(|e, _| e.presentation().slides[1].id);
    s.update(move |e, w, cx| e.select_slide(id, w, cx));
    s.settle();
    s
}

/// T9: the slide's paragraph bulleted with Symbol U+F0B7.
fn t9() {
    let mut s = open_slide_two();
    let want = expected(&mut s, "Symbol", '\u{f0b7}');
    let texts = texts_drawn(&mut s, "t9");
    assert!(texts.iter().any(|t| t.contains("駅前店の改装")), "the slide's text is drawn: {texts:?}"); // i18n-ok: the test slide's text
    check(&texts, want, '\u{f0b7}', "slide");
}

/// T10: a sheet's text box with a paragraph bulleted with Symbol U+F0B7.
fn t10() {
    let mut s = open("test/editing/issue385-bullets.xlsx");
    let want = expected(&mut s, "Symbol", '\u{f0b7}');
    let texts = texts_drawn(&mut s, "t10");
    assert!(texts.iter().any(|t| t.contains("in a sheet shape")), "the shape's text is drawn: {texts:?}");
    check(&texts, want, '\u{f0b7}', "sheet shape");
}

/// T11: the slide's paragraph bulleted with Wingdings U+F0A7: Wingdings' own glyph where it has it (as before), else its stand-in ▪.
fn t11() {
    let mut s = open_slide_two();
    let want = expected(&mut s, "Wingdings", '\u{f0a7}');
    if cfg!(windows) {
        assert_eq!(want, '\u{f0a7}', "Windows' Wingdings has U+F0A7: its own glyph, as before");
    }
    let texts = texts_drawn(&mut s, "t11");
    check(&texts, want, '\u{f0a7}', "Wingdings on a slide");
}

/// T12: the document exported as a PDF: the bullet is the one the screen draws (no box: U+F0B7 only in a Symbol that has it).
fn t12() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = root.join("target/issue385-pdf");
    let _ = std::fs::remove_dir_all(&out);
    let args = crate::parse_args_from(vec!["--export".into(), "pdf".into(), "--out-dir".into(), out.display().to_string(), crate::shell::scenario::fixture("test/editing/issue385-bullets.docx").display().to_string()]).unwrap();
    crate::run_export(&args, "pdf").unwrap();
    let pdf = out.join("issue385-bullets.pdf");
    assert!(pdf.exists(), "the PDF is written");
    // The PDF's text (its characters' Unicode, as a reader copies them out).
    let text = ibis_office_pdf::markdown::export(&std::fs::read(&pdf).unwrap()).unwrap().unwrap_or_default();
    assert!(text.contains("first level"), "the PDF's text: {text}");
    let mut s = open("test/editing/issue385-bullets.docx");
    let want = expected(&mut s, "Symbol", '\u{f0b7}');
    if want != '\u{f0b7}' {
        assert!(text.contains(want), "the stand-in {want:?} is in the PDF: {text}");
        assert!(!text.contains('\u{f0b7}'), "no U+F0B7 (a box in a Symbol without it) in the PDF: {text}");
    }
    s.screenshot("t12");
}

/// T14: opened and saved as it is, and with one more item: the list's level keeps Symbol and U+F0B7 (not the stand-in).
fn t14() {
    let mut s = Scenario::open("test/editing/issue385-bullets.docx");
    let level_of = |path: &std::path::Path| {
        let loaded = crate::shell::read_file::read_file(path).expect("the saved file reads");
        let flow = loaded.presentation.flow.expect("a document");
        flow.styles.numbering.level(1, 0).and_then(|l| l.symbol.clone())
    };
    let saved = s.save_as("as-it-is.docx");
    assert_eq!(level_of(&saved), Some(("Symbol".to_string(), '\u{f0b7}')), "saved as it is");
    let bytes = std::fs::read(&saved).unwrap();
    let zip = ibis_formats::ibis_ooxml::zip::Archive::new(bytes.into()).expect("a zip");
    let entry = zip.entries().iter().find(|e| e.name == "word/numbering.xml").expect("numbering.xml").clone();
    let numbering = String::from_utf8(zip.read(&entry).expect("numbering.xml reads")).unwrap();
    assert!(numbering.contains("w:ascii=\"Symbol\"") && numbering.contains('\u{f0b7}'), "numbering.xml keeps Symbol and U+F0B7: {numbering}");
    assert!(!numbering.contains('•'), "the stand-in is not written");
    use crate::docx::scenarios::DocSteps as _;
    let (id, text) = s.paragraph(0);
    s.click_text(ibis_doc_model::FlowPos::new(id, text.chars().count()));
    s.key("enter");
    s.type_text("added");
    let saved = s.save_as("one-more.docx");
    assert_eq!(level_of(&saved), Some(("Symbol".to_string(), '\u{f0b7}')), "saved with one more item");
}
