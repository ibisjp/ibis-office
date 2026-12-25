// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #400, a `styles.xml` with no `w:docDefaults` (as the bench's documents of AIHW's METEOR, 16e531d5a8 and 97ec0fecd2): the document has the defaults of the
//! Word that opens it, its Normal.dotm's, whatever the document's Normal is; the document's styles stay its own. The documents are
//! `test/fixtures/issue400-no-docdefaults` (its `make.py`, invented text).
//!
//! - Windows' Japanese Word (Word 365 16.0, Japanese UI, 2026-12-21, four documents of the Windows commander's: no Normal; a Normal `a` with and without
//!   `w:default`, empty; a Normal `a` in Segoe UI 11 pt): 游明朝 10.5 pt where the Normal says nothing, single lines, no space after (`win-ja.xml`'s).
//! - The English Word: the bench's PDFs of Word for Mac (en-US, macOS 26.6.2) of the documents of AIHW's METEOR (16e531d5a8): 8 pt after, lines of 278/240,
//!   the `hAnsi` slot in Aptos (`no-doc-defaults-en.xml`).

use std::path::{Path, PathBuf};

use ibis_doc_model::{FlowDocument, LineHeight};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(root().join("test/fixtures/issue400-no-docdefaults").join(format!("{name}.docx"))).unwrap_or_else(|e| panic!("the fixture {name}: {e}"))
}

/// The document `name` as the Word in `japanese` (or English) opens it.
fn flow(name: &str, japanese: bool) -> FlowDocument {
    let bytes = fixture(name);
    let opened = ibis_formats::with_word_language(japanese, || ibis_formats::read(&bytes).expect("the fixture opens"));
    (*opened.flow.expect("a document")).clone()
}

/// The Normal style (by its name: the fixtures' has no `w:default`).
fn normal(doc: &FlowDocument) -> &ibis_doc_model::FlowStyle {
    doc.styles.styles.get("Normal").expect("the style Normal")
}

/// N1 (the Japanese Word, on every platform): the documents with no docDefaults have win-ja's (10.5 pt, single, no space after); their Normal stays theirs (Arial 11 pt,
/// or nothing in empty.docx: the template's size).
#[test]
fn n1_a_document_with_no_doc_defaults_has_the_japanese_words() {
    for name in ["plain", "empty"] {
        let doc = flow(name, true);
        assert_eq!(doc.styles.defaults_run.size, Some(1050), "{name}: win-ja's 10.5 pt");
        assert_eq!(doc.styles.defaults_para.after.unwrap_or(0), 0, "{name}: no space after");
        assert!(matches!(doc.styles.defaults_para.line, None | Some(LineHeight::Auto(240))), "{name}: single, not {:?}", doc.styles.defaults_para.line);
    }
    assert_eq!(normal(&flow("plain", true)).run.size, Some(1100), "plain: its Normal's 11 pt");
    assert_eq!(normal(&flow("empty", true)).run.size, None, "empty: its Normal has no size");
}

/// N2: a document with docDefaults keeps them, whichever Word (the template is not taken).
#[test]
fn n2_a_document_with_doc_defaults_keeps_them() {
    for japanese in [true, false] {
        let doc = flow("defaults", japanese);
        assert_eq!(doc.styles.defaults_run.size, None, "defaults (ja {japanese}): no size of its docDefaults");
        assert_eq!(doc.styles.defaults_para.after, Some(0), "defaults (ja {japanese}): its after 0");
        assert_eq!(doc.styles.defaults_para.line, Some(LineHeight::Auto(240)), "defaults (ja {japanese}): its single lines");
    }
}

/// N3: only the defaults: the Normal and the body are the document's, whichever Word.
#[test]
fn n3_the_documents_styles_stay_its_own() {
    for japanese in [true, false] {
        let doc = flow("plain", japanese);
        let normal = normal(&doc);
        assert_eq!((normal.run.font.as_deref(), normal.run.size), (Some("Arial"), Some(1100)), "plain (ja {japanese}): its Normal");
        assert_eq!((normal.para.after, normal.para.line), (None, None), "plain (ja {japanese}): its Normal has no spacing");
    }
}

/// N4 (the English Word, on every platform): the documents with no docDefaults have 8 pt after, lines of 278/240 and Aptos for the `hAnsi` slot (the theme's
/// minor font: they have no theme); their Normal stays theirs.
#[test]
fn n4_a_document_with_no_doc_defaults_has_the_english_words() {
    for name in ["plain", "empty"] {
        let doc = flow(name, false);
        let para = &doc.styles.defaults_para;
        assert_eq!(para.after, Some(160 * 635), "{name}: 8 pt after");
        assert_eq!(para.line, Some(LineHeight::Auto(278)), "{name}: lines of 278/240");
        let run = &doc.styles.defaults_run;
        assert_eq!(run.h_ansi_font_theme.as_deref(), Some("minorHAnsi"), "{name}: hAnsiTheme");
        assert_eq!(run.font.as_deref(), Some("Aptos"), "{name}: the theme's minor font");
    }
}

/// N5: a `w:docDefaults` with no `w:pPrDefault` (the bench's 37d8f80c24, FullPicture.app's reports) takes the paragraphs' defaults of the Word that opens it
/// (the English Word's 8 pt after and lines of 278/240; the Japanese Word's are none), and keeps its runs' defaults.
#[test]
fn n5_no_paragraph_defaults_are_the_words() {
    let en = flow("no-ppr", false);
    assert_eq!(en.styles.defaults_para.after, Some(160 * 635), "en: 8 pt after");
    assert_eq!(en.styles.defaults_para.line, Some(LineHeight::Auto(278)), "en: lines of 278/240");
    assert_eq!((en.styles.defaults_run.font.as_deref(), en.styles.defaults_run.size), (Some("Calibri"), Some(1200)), "en: its runs' defaults");
    let ja = flow("no-ppr", true);
    assert_eq!(ja.styles.defaults_para.after.unwrap_or(0), 0, "ja: no space after");
    assert!(matches!(ja.styles.defaults_para.line, None | Some(LineHeight::Auto(240))), "ja: single, not {:?}", ja.styles.defaults_para.line);
}

/// N6: an empty `<w:pPrDefault/>` (233 of the bench's documents) keeps the specification's defaults, whichever Word.
#[test]
fn n6_an_empty_paragraph_defaults_keeps_the_specifications() {
    for japanese in [true, false] {
        let doc = flow("empty-ppr", japanese);
        assert_eq!(doc.styles.defaults_para.after.unwrap_or(0), 0, "ja {japanese}: no space after");
        assert!(matches!(doc.styles.defaults_para.line, None | Some(LineHeight::Auto(240))), "ja {japanese}: single, not {:?}", doc.styles.defaults_para.line);
    }
}

/// N7: a document with no `word/styles.xml` part at all (the bench's `5d848a2e1c`, Word for Mac en-US: Aptos 12 pt Latin,
/// Arial 12 pt Arabic via `minorBidi`, 8 pt after, lines of 278/240) takes the opening Word's defaults in the same way.
#[test]
fn n7_no_styles_xml_has_the_words_defaults() {
    let mut pkg = ibis_ooxml::Package::open(fixture("plain")).expect("the fixture opens as a zip");
    pkg.remove("word/styles.xml");
    pkg.remove("word/theme/theme1.xml");
    let bytes = pkg.save(ibis_ooxml::SaveOptions::default()).expect("the zip writes");

    let en = (*ibis_formats::with_word_language(false, || ibis_formats::read(&bytes).expect("en opens")).flow.expect("doc")).clone();
    assert_eq!(en.styles.defaults_run.font.as_deref(), Some("Aptos"), "en: Latin minorHAnsi");
    assert_eq!(en.styles.defaults_run.cs_font.as_deref(), Some("Arial"), "en: Arabic minorBidi");
    assert_eq!(en.styles.defaults_run.size, Some(1200), "en: 12 pt");
    assert_eq!(en.styles.defaults_run.cs_size, Some(1200), "en: 12 pt CS");
    assert_eq!(en.styles.defaults_para.after, Some(160 * 635), "en: 8 pt after");
    assert_eq!(en.styles.defaults_para.line, Some(LineHeight::Auto(278)), "en: lines of 278/240");
    assert_eq!(en.styles.defaults_run.kern, Some(2), "en: kerning on");

    let ja = (*ibis_formats::with_word_language(true, || ibis_formats::read(&bytes).expect("ja opens")).flow.expect("doc")).clone();
    assert_eq!(ja.styles.defaults_run.size, Some(1050), "ja: 10.5 pt");
    assert_eq!(ja.styles.defaults_para.after.unwrap_or(0), 0, "ja: no space after");
    assert!(matches!(ja.styles.defaults_para.line, None | Some(LineHeight::Auto(240))), "ja: single, not {:?}", ja.styles.defaults_para.line);
}
