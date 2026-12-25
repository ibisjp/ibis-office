// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #460 (design: `tasks/doc/test-design/issue-460.md`, T01 to T09): "Always open read-only" is read from, kept in, and
//! written to the place each Office application uses (measured on Microsoft 365, 2026-12-19):
//! - Excel: `<fileSharing readOnlyRecommended="1"/>` in xl/workbook.xml (ECMA-376 Part 1, 18.2.12), after fileVersion, before workbookPr.
//! - Word: `<w:writeProtection w:recommended="1"/>` in word/settings.xml (17.15.1.93). Word does not read `w:readOnlyRecommended`.
//! - PowerPoint: `<p:ext uri="{1BD7E111-0CB8-44D6-8891-C1BB2F81B7CC}"><p1710:readonlyRecommended val="1"/></p:ext>` in ppt/presProps.xml.
//!   PowerPoint does not read the form ibisOffice 0.8.12 writes (ppt/presentation.xml, uri {D42A27BB-...}).
//!
//! The setting is `Presentation::read_only_recommended` for the three formats here (the field the presentation already has; the document's
//! is `FlowDocument::read_only_recommended`, checked too). An implementation that keeps it elsewhere changes the two helpers below and says so.
//! Ignored until #460 is implemented (written without a build).
use std::path::{Path, PathBuf};

use ibis_formats::SaveOptions;

const URI_PPT: &str = "{1BD7E111-0CB8-44D6-8891-C1BB2F81B7CC}";
const URI_IBIS_OLD: &str = "{D42A27BB-41C6-473E-B5CE-A1CE805E0A31}";

fn file(name: &str) -> Option<PathBuf> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/issue460").join(name);
    // The company's own test files are not in the public repository (GitHub issue #348): the test ends there.
    p.exists().then_some(p)
}

/// The setting as the model has it.
fn recommended(p: &ibis_doc_model::Presentation) -> bool {
    p.read_only_recommended || p.flow.as_ref().is_some_and(|f| f.read_only_recommended)
}

fn set_recommended(p: &mut ibis_doc_model::Presentation, on: bool) {
    p.read_only_recommended = on;
    if let Some(flow) = p.flow.as_mut() {
        std::sync::Arc::make_mut(flow).read_only_recommended = on;
    }
}

fn part(bytes: &[u8], name: &str) -> String {
    let package = ibis_ooxml::Package::open(bytes.to_vec()).expect("a package");
    package.read(name).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}

fn save(bytes: Vec<u8>, change: impl FnOnce(&mut ibis_doc_model::Presentation)) -> Vec<u8> {
    let opened = ibis_formats::open(bytes).expect("open");
    let mut p = opened.presentation.clone();
    change(&mut p);
    opened.source.save(&p, SaveOptions::default()).expect("save")
}

/// The setting in the file, read as the Office application reads it.
fn office_form(name: &str, bytes: &[u8]) -> bool {
    if name.ends_with(".xlsx") || name.ends_with(".xlsm") {
        let wb = part(bytes, "xl/workbook.xml");
        wb.contains("readOnlyRecommended=\"1\"") || wb.contains("readOnlyRecommended=\"true\"")
    } else if name.ends_with(".docx") || name.ends_with(".docm") {
        let st = part(bytes, "word/settings.xml");
        st.contains("<w:writeProtection") && (st.contains("w:recommended=\"1\"") || st.contains("w:recommended=\"true\""))
    } else {
        let pp = part(bytes, "ppt/presProps.xml");
        pp.contains(URI_PPT) && pp.contains("readonlyRecommended") && pp.contains("val=\"1\"")
    }
}

/// T01–T03: each file's setting is read (the Office forms, `1` and `true`; `0` and none are off; ibisOffice's own earlier forms are read too).
#[test]
fn issue460_t01_t03_the_setting_is_read_where_office_writes_it() {
    let cases = [
        ("ro.xlsx", true),
        ("ro-true.xlsx", true),
        ("ro-off.xlsx", false),
        ("plain.xlsx", false),
        ("ro.xlsm", true),
        ("ro-password.xlsx", true),
        ("ro.docx", true),
        ("ro-true.docx", true),
        ("plain.docx", false),
        ("ro.docm", true),
        ("ro-element.docx", true),
        ("ro.pptx", true),
        ("ro-off.pptx", false),
        ("plain.pptx", false),
        ("ro.pptm", true),
        ("ro-ibis-old.pptx", true),
    ];
    for (name, want) in cases {
        let Some(path) = file(name) else { return };
        let p = ibis_formats::read(&std::fs::read(&path).unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(recommended(&p), want, "{name}");
    }
}

/// T04: saved without a change, the setting stays in the Office application's form, and the contents stay (sheets, values, paragraphs, slides).
#[test]
fn issue460_t04_a_save_without_a_change_keeps_the_setting() {
    for name in ["ro.xlsx", "ro-true.xlsx", "ro.xlsm", "ro-password.xlsx", "ro.docx", "ro.docm", "ro.pptx", "ro.pptm"] {
        let Some(path) = file(name) else { return };
        let bytes = std::fs::read(&path).unwrap();
        let before = ibis_formats::read(&bytes).unwrap();
        let saved = save(bytes, |_| {});
        assert!(office_form(name, &saved), "{name}: the setting stays where Office reads it");
        let after = ibis_formats::read(&saved).unwrap();
        assert_eq!(after.slides.len(), before.slides.len(), "{name}: the same sheets/slides");
        assert_eq!(after.flow.as_ref().map(|f| f.body.len()), before.flow.as_ref().map(|f| f.body.len()), "{name}: the same paragraphs");
        assert_eq!(after.modify_verifier, before.modify_verifier, "{name}: a password to modify stays");
    }
}

/// T05: set on a file without it, the setting is written in the Office application's form, and only there.
#[test]
fn issue460_t05_set_writes_the_office_form() {
    for name in ["plain.xlsx", "plain.docx", "plain.pptx"] {
        let Some(path) = file(name) else { return };
        let saved = save(std::fs::read(&path).unwrap(), |p| set_recommended(p, true));
        assert!(office_form(name, &saved), "{name}: written where Office reads it");
        assert!(recommended(&ibis_formats::read(&saved).unwrap()), "{name}: read back");
        if name.ends_with(".xlsx") {
            let wb = part(&saved, "xl/workbook.xml");
            let (fv, fs, wp) = (wb.find("<fileVersion"), wb.find("<fileSharing"), wb.find("<workbookPr"));
            assert!(fs.is_some(), "{name}: fileSharing: {wb}");
            assert!(fv.map_or(true, |fv| fv < fs.unwrap()) && wp.map_or(true, |wp| fs.unwrap() < wp), "{name}: after fileVersion, before workbookPr (the schema's order)");
        }
        if name.ends_with(".docx") {
            let st = part(&saved, "word/settings.xml");
            assert!(!st.contains("readOnlyRecommended"), "{name}: not w:readOnlyRecommended (Word does not read it): {st}");
        }
        if name.ends_with(".pptx") {
            let pr = part(&saved, "ppt/presentation.xml");
            assert!(!pr.contains("readonlyRecommended"), "{name}: not in presentation.xml (PowerPoint does not read it there)");
        }
    }
}

/// T06: cleared, nothing of the setting is left; Word's `w:writeProtection` is taken off (one with `recommended="0"` and no hash makes Word
/// ask for a password to modify, measured), and a book's password to modify stays.
#[test]
fn issue460_t06_clear_leaves_nothing_and_keeps_the_password() {
    for name in ["ro.xlsx", "ro-password.xlsx", "ro.docx", "ro.pptx", "ro-element.docx", "ro-ibis-old.pptx"] {
        let Some(path) = file(name) else { return };
        let bytes = std::fs::read(&path).unwrap();
        let verifier = ibis_formats::read(&bytes).unwrap().modify_verifier;
        let saved = save(bytes, |p| set_recommended(p, false));
        let back = ibis_formats::read(&saved).unwrap();
        assert!(!recommended(&back), "{name}: off");
        assert!(!office_form(name, &saved), "{name}: not in the file");
        assert_eq!(back.modify_verifier, verifier, "{name}: the password to modify stays");
        if name.ends_with(".docx") {
            let st = part(&saved, "word/settings.xml");
            assert!(!st.contains("w:recommended") && !st.contains("readOnlyRecommended"), "{name}: {st}");
            assert!(!st.contains("<w:writeProtection") || st.contains("w:hash") || st.contains("w:hashValue"), "{name}: no writeProtection without a hash: {st}");
        }
        if name == "ro-password.xlsx" {
            let wb = part(&saved, "xl/workbook.xml");
            assert!(wb.contains("hashValue=") && !wb.contains("readOnlyRecommended=\"1\""), "{name}: the password stays, the setting goes: {wb}");
        }
        if name.ends_with(".pptx") {
            let pr = part(&saved, "ppt/presentation.xml");
            assert!(!pr.contains("readonlyRecommended") && !pr.contains(URI_IBIS_OLD), "{name}: the old form is gone too");
        }
    }
}

/// T07: ibisOffice's own earlier forms (`w:readOnlyRecommended`, presentation.xml `{D42A27BB-...}`) are written in the Office form when the
/// file is saved, and the old one is taken out (a file ibisOffice 0.8.12 marked opens read-only in Office after the next save).
#[test]
fn issue460_t07_the_old_forms_are_written_in_the_office_form() {
    for name in ["ro-element.docx", "ro-ibis-old.pptx"] {
        let Some(path) = file(name) else { return };
        let saved = save(std::fs::read(&path).unwrap(), |_| {});
        assert!(office_form(name, &saved), "{name}: the Office form");
        if name.ends_with(".docx") {
            assert!(!part(&saved, "word/settings.xml").contains("readOnlyRecommended"), "{name}: the old element is gone");
        } else {
            let pr = part(&saved, "ppt/presentation.xml");
            assert!(!pr.contains(URI_IBIS_OLD) && !pr.contains("readonlyRecommended"), "{name}: the old extension is gone");
        }
    }
}

/// T08: setting it twice writes it once (one fileSharing, one writeProtection, one extension).
#[test]
fn issue460_t08_set_on_a_file_that_has_it_writes_it_once() {
    for name in ["ro.xlsx", "ro.docx", "ro.pptx"] {
        let Some(path) = file(name) else { return };
        let once = save(std::fs::read(&path).unwrap(), |p| set_recommended(p, true));
        let twice = save(once, |p| set_recommended(p, true));
        let count = |hay: &str, needle: &str| hay.matches(needle).count();
        if name.ends_with(".xlsx") {
            assert_eq!(count(&part(&twice, "xl/workbook.xml"), "<fileSharing"), 1, "{name}");
        } else if name.ends_with(".docx") {
            assert_eq!(count(&part(&twice, "word/settings.xml"), "<w:writeProtection"), 1, "{name}");
        } else {
            assert_eq!(count(&part(&twice, "ppt/presProps.xml"), URI_PPT), 1, "{name}");
        }
    }
}
