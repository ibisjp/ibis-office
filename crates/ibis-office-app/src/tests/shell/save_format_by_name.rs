// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What is written under a name is chosen by the name, in one place, for every way of saving (tasks/doc/test-design/web-save-format-by-name.md; the numbers T2...
//! and the cases C01... are that document's). The window's ⌘S (E1), 名前を付けて保存 (E2) and コピーを作成 (E7), and the host's (the browser's) Ctrl+S (E3),
//! file window (E4) and snapshot (E10) on the desktop build with a `MemoryHost`. Each case puts a mark (`SAVE-FMT-<case>`) in the document, saves it, checks the
//! bytes (the design's 9) and reads them again (the mark is there, the number of slides or sheets is the same).
use std::rc::Rc;

use crate::docx::scenarios::DocSteps;
use crate::shell::host::{self, HostCapabilities, HostOptions, MemoryHost};
use crate::shell::scenario::Scenario;
use crate::xlsx::scenarios::SheetSteps;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::save_format_t2_the_window_s_save_writes_what_the_file_s_name_says", t2_window_save),
        ("shell::save_format_t3_save_as_writes_what_the_name_says_or_refuses", t3_window_save_as),
        ("shell::save_format_t4_the_host_s_save_writes_what_the_file_s_name_says", t4_host_save),
        ("shell::save_format_t4_the_host_s_file_window_writes_what_the_name_says", t4_host_save_as),
        ("shell::save_format_t10_a_copy_writes_what_its_name_says", t10_copy),
        ("shell::save_format_t11_every_way_writes_the_same_bytes_for_a_name", t11_same_everywhere),
    ]
}

const LAWTEXT: &str = "crates/ibis-formats/tests/lawtext/administrative-procedure-act.lawtext";

/// What the bytes are (the design's 9).
#[derive(Clone, Copy, Debug)]
enum Expect {
    /// An OOXML package: the part and the end of its content type.
    Zip(&'static str, &'static str),
    /// OpenDocument: the end of the mimetype.
    Odf(&'static str),
    Xls,
    Csv,
    Tsv,
    Markdown,
    Marp,
    Lawtext,
    LawXml,
    Vsdx,
    /// The bytes of the file opened (a PDF).
    Same,
    /// Nothing is written; the words name the extension.
    Refused,
}

use Expect::*;

const DOC_MAIN: &str = "wordprocessingml.document.main+xml";
const DOC_MACRO: &str = "ms-word.document.macroEnabled.main+xml";
const DOC_TEMPLATE: &str = "wordprocessingml.template.main+xml";
const DOC_MACRO_TEMPLATE: &str = "ms-word.template.macroEnabled.main+xml";
const BOOK_MAIN: &str = "spreadsheetml.sheet.main+xml";
const BOOK_MACRO: &str = "ms-excel.sheet.macroEnabled.main+xml";
const BOOK_TEMPLATE: &str = "spreadsheetml.template.main+xml";
const BOOK_MACRO_TEMPLATE: &str = "ms-excel.template.macroEnabled.main+xml";
const DECK_MAIN: &str = "presentationml.presentation.main+xml";
const DECK_MACRO: &str = "ms-powerpoint.presentation.macroEnabled.main+xml";
const SHOW: &str = "presentationml.slideshow.main+xml";
const SHOW_MACRO: &str = "ms-powerpoint.slideshow.macroEnabled.main+xml";
const DECK_TEMPLATE: &str = "presentationml.template.main+xml";
const DECK_MACRO_TEMPLATE: &str = "ms-powerpoint.template.macroEnabled.main+xml";

/// The cases saved under a new name (E2, E4, E7): (case, file opened, name, what is written).
fn named_cases() -> Vec<(&'static str, &'static str, &'static str, Expect)> {
    vec![
        ("C02", "test/editing/save-as-sample.md", "saved.markdown", Markdown),
        ("C03", "test/editing/autospace-letters.docx", "saved.docx", Zip("word/document.xml", DOC_MAIN)),
        ("C04", "test/editing/docx-macro.docm", "saved.docm", Zip("word/document.xml", DOC_MACRO)),
        ("C05", "test/editing/autospace-letters.docx", "saved.dotx", Zip("word/document.xml", DOC_TEMPLATE)),
        ("C06", "test/editing/docx-macro.docm", "saved.dotm", Zip("word/document.xml", DOC_MACRO_TEMPLATE)),
        ("C07", "test/editing/autospace-letters.docx", "saved.odt", Odf("opendocument.text")),
        ("C08", "test/editing/autospace-letters.docx", "saved.md", Markdown),
        ("C09", LAWTEXT, "saved.lawtext", Lawtext),
        ("C09", LAWTEXT, "saved.xml", LawXml),
        ("C10", "test/editing/autospace-letters.docx", "saved.doc", Refused),
        ("C11", "test/editing/autospace-letters.docx", "saved.pptx", Refused),
        ("C11", "test/editing/autospace-letters.docx", "saved.xlsx", Refused),
        ("C11", "test/editing/autospace-letters.docx", "saved.txt", Refused),
        ("C20", "test/editing/active-tab-excel-style.xlsx", "saved.xlsx", Zip("xl/workbook.xml", BOOK_MAIN)),
        ("C21", "test/editing/xlsx-macro.xlsm", "saved.xlsm", Zip("xl/workbook.xml", BOOK_MACRO)),
        ("C22", "test/editing/active-tab-excel-style.xlsx", "saved.xltx", Zip("xl/workbook.xml", BOOK_TEMPLATE)),
        ("C22", "test/editing/xlsx-macro.xlsm", "saved.xltm", Zip("xl/workbook.xml", BOOK_MACRO_TEMPLATE)),
        ("C23", "test/editing/active-tab-excel-style.xlsx", "saved.xls", Xls),
        ("C24", "test/editing/active-tab-excel-style.xlsx", "saved.ods", Odf("opendocument.spreadsheet")),
        ("C25", "test/editing/xlsx-table.xlsx", "saved.csv", Csv),
        ("C26", "test/editing/xlsx-table.xlsx", "saved.tsv", Tsv),
        ("C26", "test/editing/xlsx-table.xlsx", "saved.tab", Tsv),
        ("C26", "test/editing/xlsx-table.xlsx", "saved.txt", Tsv),
        ("C29", "test/editing/active-tab-excel-style.xlsx", "saved.xlt", Refused),
        ("C30", "test/editing/active-tab-excel-style.xlsx", "saved.md", Refused),
        ("C30", "test/editing/active-tab-excel-style.xlsx", "saved.docx", Refused),
        ("C40", "test/editing/issue385-bullets.pptx", "saved.pptx", Zip("ppt/presentation.xml", DECK_MAIN)),
        ("C41", "test/editing/pptx-macro.pptm", "saved.pptm", Zip("ppt/presentation.xml", DECK_MACRO)),
        ("C42", "test/editing/issue385-bullets.pptx", "saved.ppsx", Zip("ppt/presentation.xml", SHOW)),
        ("C42", "test/editing/pptx-macro.pptm", "saved.ppsm", Zip("ppt/presentation.xml", SHOW_MACRO)),
        ("C43", "test/editing/issue385-bullets.pptx", "saved.potx", Zip("ppt/presentation.xml", DECK_TEMPLATE)),
        ("C43", "test/editing/pptx-macro.pptm", "saved.potm", Zip("ppt/presentation.xml", DECK_MACRO_TEMPLATE)),
        ("C44", "test/editing/issue385-bullets.pptx", "saved.odp", Odf("opendocument.presentation")),
        ("C46", "test/editing/issue404/basic.md", "saved.md", Marp),
        ("C46", "test/editing/issue404/basic.md", "saved.markdown", Marp),
        ("C47", "test/editing/issue404/basic.md", "saved.pptx", Zip("ppt/presentation.xml", DECK_MAIN)),
        ("C48", "test/editing/issue385-bullets.pptx", "saved.md", Refused),
        ("C49", "test/editing/issue385-bullets.pptx", "saved.ppt", Refused),
        ("C49", "test/editing/issue385-bullets.pptx", "saved.pps", Refused),
        ("C49", "test/editing/issue385-bullets.pptx", "saved.pot", Refused),
        ("C61", "test/editing/mac-office-shape.pdf", "saved.pdf", Same),
    ]
}

/// The cases saved under the file's own name (E1, E3): (case, file opened, what is written). C13, C14, C28 are files the window wrote (C07, C05, C25).
fn own_name_cases() -> Vec<(&'static str, &'static str, Expect)> {
    vec![
        ("C01", "test/editing/issue404/plain.md", Markdown),
        ("C20", "test/editing/active-tab-excel-style.xlsx", Zip("xl/workbook.xml", BOOK_MAIN)),
        ("C27", "test/editing/issue388-word-lines.tsv", Tsv),
        ("C40", "test/editing/issue385-bullets.pptx", Zip("ppt/presentation.xml", DECK_MAIN)),
        ("C45", "test/editing/issue404/basic.md", Marp),
        ("docm", "test/editing/docx-macro.docm", Zip("word/document.xml", DOC_MACRO)),
        ("xlsm", "test/editing/xlsx-macro.xlsm", Zip("xl/workbook.xml", BOOK_MACRO)),
        ("pptm", "test/editing/pptx-macro.pptm", Zip("ppt/presentation.xml", DECK_MACRO)),
    ]
}

/// The files made by a save first, for the cases that open them (C13 from C07, C14 from C05, C28 from C25).
fn made_cases() -> Vec<(&'static str, &'static str, &'static str, Expect)> {
    vec![
        ("C13", "test/editing/autospace-letters.docx", "c13.odt", Odf("opendocument.text")),
        ("C14", "test/editing/autospace-letters.docx", "c14.dotx", Zip("word/document.xml", DOC_TEMPLATE)),
        ("C28", "test/editing/xlsx-table.xlsx", "c28.csv", Csv),
    ]
}

fn mark_of(case: &str) -> String {
    format!("SAVE-FMT-{case}")
}

/// Puts the case's mark in the document as a person types it: a document's first paragraph, a sheet's A1, a slide's first shape.
fn put_mark(s: &mut Scenario, case: &str) {
    let mark = mark_of(case);
    match s.with(|e, _| e.kind()) {
        ibis_formats::Kind::Document => {
            let (id, _) = s.paragraph(0);
            s.click_text(ibis_doc_model::FlowPos::new(id, 0));
            s.type_text(&mark);
        }
        ibis_formats::Kind::Workbook => {
            s.click_cell("A1");
            s.type_text(&mark);
            s.key("enter");
        }
        ibis_formats::Kind::Presentation => {
            s.double_click_shape(0);
            s.type_text(&mark);
            s.key("escape");
        }
        _ => {}
    }
    s.settle();
}

/// The number of slides or sheets of a model (a document: 1; its pages are laid out again when it is read).
fn parts(model: &ibis_doc_model::Presentation) -> usize {
    if ibis_formats::Kind::of(model) == ibis_formats::Kind::Document { 1 } else { model.slides.len() }
}

/// Whether `bytes` are what `expect` says (the design's 9), or what is wrong.
fn check_bytes(expect: Expect, bytes: &[u8], original: &[u8]) -> Result<(), String> {
    let text = || String::from_utf8(bytes.to_vec()).map_err(|_| "not UTF-8".to_string());
    let zip = bytes.starts_with(b"PK\x03\x04");
    match expect {
        Zip(part, main) => {
            let package = ibis_ooxml::Package::open(bytes.to_vec()).map_err(|e| format!("not a package: {e}"))?;
            let ct = package.content_type(part).map_err(|e| e.to_string())?.unwrap_or_default();
            if ct.ends_with(main) { Ok(()) } else { Err(format!("{part} is {ct}, not …{main}")) }
        }
        Odf(mime) => {
            let at = bytes.windows(8).position(|w| w == b"mimetype").ok_or("no mimetype")?;
            let rest = String::from_utf8_lossy(&bytes[at + 8..(at + 8 + 60).min(bytes.len())]).into_owned();
            if zip && rest.starts_with("application/vnd.oasis.") && rest.contains(mime) { Ok(()) } else { Err(format!("the mimetype is {rest:?}")) }
        }
        Xls => if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) { Ok(()) } else { Err("not a CFB file".into()) },
        Csv => {
            let t = text()?;
            if t.starts_with('\u{feff}') && t.contains("\r\n") && t.contains(',') { Ok(()) } else { Err(format!("not a CSV: {:?}", &t[..t.len().min(60)])) }
        }
        Tsv => if !zip && text()?.contains('\t') { Ok(()) } else { Err("not tab separated text".into()) },
        Markdown | Lawtext => if !zip { text().map(|_| ()) } else { Err("a zip".into()) },
        Marp => {
            let t = text()?;
            if t.starts_with("---") && t.contains("marp: true") { Ok(()) } else { Err(format!("not a Marp deck: {:?}", &t[..t.len().min(60)])) }
        }
        LawXml => {
            let t = text()?;
            if t.starts_with("<?xml") && t.contains("<Law") { Ok(()) } else { Err("not a law XML".into()) }
        }
        Vsdx => ibis_ooxml::Package::open(bytes.to_vec()).and_then(|p| p.read("visio/document.xml")).map(|_| ()).map_err(|e| format!("not a vsdx: {e}")),
        Same => if bytes == original { Ok(()) } else { Err("not the bytes of the file".into()) },
        Refused => Err("bytes were written".into()),
    }
}

/// The bytes read again under `name` (as a window opens a file of that name): the mark is in them and the number of slides or sheets is `parts`.
fn check_reopen(case: &str, name: &str, bytes: &[u8], expect: Expect, before: usize) -> Result<(), String> {
    if matches!(expect, Same | Refused) {
        return Ok(());
    }
    let dir = crate::shell::scenario::repo_root().join("target/scenario/save-format-reopen");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{case}-{name}"));
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    let loaded = crate::shell::read_file::read_file(&path).map_err(|e| format!("does not open again: {e}"))?;
    let shown = format!("{:?}", loaded.presentation);
    if !shown.contains(&mark_of(case)) {
        return Err(format!("the mark {} is not in it again", mark_of(case)));
    }
    let now = parts(&loaded.presentation);
    // A sheet written as text is the sheet shown only.
    let expected = if matches!(expect, Csv | Tsv) { 1 } else { before };
    if now != expected {
        return Err(format!("{now} slides or sheets again, {expected} before"));
    }
    Ok(())
}

fn report(failures: Vec<String>, ran: usize, label: &str) {
    println!("{label}: {}/{ran}", ran - failures.len());
    assert!(failures.is_empty(), "{label}: {} of {ran} cases failed:\n{}", failures.len(), failures.join("\n"));
}

/// E2: 名前を付けて保存 (`Scenario::save_as`'s `save_to`) of every case; the refused ones write nothing and say the extension.
fn t3_window_save_as() {
    let mut failures = Vec::new();
    let cases = named_cases();
    for (case, file, name, expect) in &cases {
        let mut s = Scenario::open(file);
        put_mark(&mut s, case);
        let before = s.with(|e, _| parts(e.presentation()));
        let original = std::fs::read(crate::shell::scenario::repo_root().join(file)).unwrap();
        let path = s.dir().join(name);
        let _ = std::fs::remove_file(&path);
        let result = s.update(|e, window, _| e.save_to(path.clone(), window));
        let outcome = match (expect, result) {
            (Refused, Err(why)) => {
                let ext = name.rsplit('.').next().unwrap();
                if path.exists() { Err("a file was written".to_string()) } else if !why.contains(&format!(".{ext}")) { Err(format!("the words do not name .{ext}: {why}")) } else { Ok(()) }
            }
            (Refused, Ok(())) => Err("written, not refused".into()),
            (_, Err(why)) => Err(format!("refused: {why}")),
            (_, Ok(())) => {
                let bytes = std::fs::read(&path).unwrap_or_default();
                check_bytes(*expect, &bytes, &original).and_then(|()| check_reopen(case, name, &bytes, *expect, before)).and_then(|()| {
                    // R10: the window is the new file, unchanged.
                    let (title, dirty) = s.with(|e, _| (e.file_name.as_ref().map(|n| n.to_string()), e.is_dirty()));
                    if title.as_deref() != Some(*name) || dirty { Err(format!("the window is {title:?}, changed {dirty}")) } else { Ok(()) }
                })
            }
        };
        if let Err(why) = outcome {
            failures.push(format!("{case} {file} -> {name}: {why}"));
        }
    }
    report(failures, cases.len(), "T3 (E2)");
}

/// E1: ⌘S of a file under its own name (and of the files a save made: C13, C14, C28).
fn t2_window_save() {
    let mut failures = Vec::new();
    let mut cases: Vec<(String, String, Expect)> = own_name_cases().into_iter().map(|(c, f, e)| (c.to_string(), f.to_string(), e)).collect();
    // K0173 R2: .odp now also overwrites in place on desktop ⌘S, matching the host (C50).
    cases.push(("C50".to_string(), "test/editing/pptx-plan.odp".to_string(), Odf("opendocument.presentation")));
    // C14: a template (.dotx) opens as a new document, whose ⌘S asks for a name.
    for (case, from, name, expect) in made_cases().into_iter().filter(|(case, ..)| *case != "C14") {
        let mut s = Scenario::open(from);
        let path = s.save_as(name);
        let input = crate::shell::scenario::repo_root().join("target/scenario-input");
        std::fs::create_dir_all(&input).unwrap();
        crate::shell::scenario::write_input(input.join(name), std::fs::read(&path).unwrap()).unwrap();
        cases.push((case.to_string(), format!("target/scenario-input/{name}"), expect));
    }
    let ran = cases.len();
    for (case, file, expect) in cases {
        let mut s = Scenario::open(&file);
        put_mark(&mut s, &case);
        let before = s.with(|e, _| parts(e.presentation()));
        s.update(|e, w, cx| e.save(&crate::shell::actions::Save, w, cx));
        s.settle();
        let path = s.with(|e, _| e.path.clone()).unwrap_or_else(|| panic!("{case} {file}: the window has no file after the save"));
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let bytes = std::fs::read(&path).unwrap_or_default();
        let outcome = check_bytes(expect, &bytes, &[]).and_then(|()| check_reopen(&case, &name, &bytes, expect, before)).and_then(|()| {
            if s.with(|e, _| e.is_dirty()) { Err("still marked changed".into()) } else { Ok(()) }
        });
        if let Err(why) = outcome {
            failures.push(format!("{case} {file}: {why}"));
        }
    }
    report(failures, ran, "T2 (E1)");
}

/// E7: コピーを作成 under every name (the window stays as it was).
fn t10_copy() {
    let mut failures = Vec::new();
    let cases = named_cases();
    for (case, file, name, expect) in &cases {
        let mut s = Scenario::open(file);
        put_mark(&mut s, case);
        let before = s.with(|e, _| parts(e.presentation()));
        let own = s.with(|e, _| (e.path.clone(), e.file_name.clone()));
        let original = std::fs::read(crate::shell::scenario::repo_root().join(file)).unwrap();
        let path = s.dir().join(format!("copy-{name}"));
        let _ = std::fs::remove_file(&path);
        let result = s.with(|e, _| e.copy_to(&path));
        let outcome = match (expect, result) {
            (Refused, Err(_)) => if path.exists() { Err("a file was written".to_string()) } else { Ok(()) },
            (Refused, Ok(())) => Err("written, not refused".into()),
            (_, Err(why)) => Err(format!("refused: {why}")),
            (_, Ok(())) => {
                let bytes = std::fs::read(&path).unwrap_or_default();
                check_bytes(*expect, &bytes, &original).and_then(|()| check_reopen(case, &format!("copy-{name}"), &bytes, *expect, before))
            }
        };
        let after = s.with(|e, _| (e.path.clone(), e.file_name.clone()));
        let outcome = outcome.and_then(|()| if after != own { Err("the window's file changed".into()) } else { Ok(()) });
        if let Err(why) = outcome {
            failures.push(format!("{case} {file} -> copy {name}: {why}"));
        }
    }
    report(failures, cases.len(), "T10 (E7)");
}

/// A host with the file `name` (bytes `data`) in the folder Sales, opened from it.
fn start_with(name: &str, data: &[u8]) -> (Scenario, MemoryHost, String, String) {
    crate::shell::host_file_dialog::forget_last_folder();
    let host = MemoryHost::new();
    let folder = host.add_folder(None, "Sales", true);
    let file = host.add_file(Some(&folder), name, data);
    host::install(Rc::new(host.clone()), HostCapabilities::all(), HostOptions::default());
    host.set_current(Some(&file));
    let mut s = Scenario::start_view();
    let version = host.version_of(&file).expect("version");
    let (n, d, f) = (name.to_string(), data.to_vec(), folder.clone());
    s.update(|e, w, cx| e.host_load(n, d, version, Some(f), false, None, true, w, cx).expect("the host's document opens"));
    s.quit_with_last_window();
    s.settle();
    (s, host, folder, file)
}

fn file_name(file: &str) -> String {
    file.rsplit('/').next().unwrap().to_string()
}

/// E3 (and E10): the host's Ctrl+S under the file's own name; the snapshot is the same bytes.
fn t4_host_save() {
    let mut failures = Vec::new();
    let mut own = own_name_cases();
    own.push(("C50", "test/editing/pptx-plan.odp", Odf("opendocument.presentation")));
    let mut cases: Vec<(String, Vec<u8>, String, Expect)> = own
        .into_iter()
        .map(|(c, f, e)| (c.to_string(), std::fs::read(crate::shell::scenario::repo_root().join(f)).unwrap(), file_name(f), e))
        .collect();
    for (case, from, name, expect) in made_cases() {
        let mut s = Scenario::open(from);
        let path = s.save_as(name);
        cases.push((case.to_string(), std::fs::read(path).unwrap(), name.to_string(), expect));
    }
    let ran = cases.len();
    for (case, data, name, expect) in cases {
        let (mut s, host, _folder, file) = start_with(&name, &data);
        put_mark(&mut s, &case);
        let before = s.with(|e, _| parts(e.presentation()));
        s.update(|e, w, cx| e.save(&crate::shell::actions::Save, w, cx));
        s.settle();
        let bytes = host.bytes_of(&file).unwrap_or_default();
        let snapshot = s.update(|e, w, cx| e.host_bytes(w, cx));
        let outcome = check_bytes(expect, &bytes, &[])
            .and_then(|()| check_reopen(&case, &name, &bytes, expect, before))
            .and_then(|()| if snapshot.as_deref() == Ok(bytes.as_slice()) { Ok(()) } else { Err("the snapshot (E10) is not what was saved".into()) })
            .and_then(|()| if s.with(|e, _| e.is_dirty()) { Err("still marked changed".into()) } else { Ok(()) });
        if let Err(why) = outcome {
            failures.push(format!("{case} {name}: {why}"));
        }
        host::uninstall();
    }
    report(failures, ran, "T4 (E3, E10)");
}

/// E4: the host's file window under every name (and a name typed without an extension: C12, C31, C51); the refused ones send nothing.
fn t4_host_save_as() {
    let mut failures = Vec::new();
    let mut cases = named_cases();
    // The PDF is not saved through the file window here (C61 is the window's and the copy's).
    cases.retain(|(case, ..)| *case != "C61");
    cases.push(("C12", "test/editing/autospace-letters.docx", "saved", Zip("word/document.xml", DOC_MAIN)));
    cases.push(("C31", "test/editing/active-tab-excel-style.xlsx", "saved", Zip("xl/workbook.xml", BOOK_MAIN)));
    cases.push(("C51", "test/editing/issue385-bullets.pptx", "saved", Zip("ppt/presentation.xml", DECK_MAIN)));
    let ran = cases.len();
    for (case, file, typed, expect) in cases {
        let data = std::fs::read(crate::shell::scenario::repo_root().join(file)).unwrap();
        let (mut s, host, folder, _file) = start_with(&file_name(file), &data);
        put_mark(&mut s, case);
        let before = s.with(|e, _| parts(e.presentation()));
        s.update(|e, w, cx| e.save_as(&crate::shell::actions::SaveAs, w, cx));
        s.settle();
        s.update(|e, w, cx| e.host_fd_select_folder(Some(folder.clone()), w, cx));
        s.settle();
        s.update(|e, w, cx| e.host_fd_set_name(typed, w, cx));
        s.update(|e, w, cx| e.host_fd_confirm(w, cx));
        s.settle();
        let saved_name = if typed == "saved" { format!("saved.{}", ibis_formats::save_format::own_extension(s.with(|e, _| e.kind()))) } else { typed.to_string() };
        let found = host.find_file(Some(&folder), &saved_name);
        let outcome = match (expect, found) {
            (Refused, None) => {
                let ext = typed.rsplit('.').next().unwrap();
                let said = s.status_texts().join(" / ") + &s.with(|e, _| e.alert.as_ref().map(|a| format!("{a:?}")).unwrap_or_default());
                if said.contains(&format!(".{ext}")) { Ok(()) } else { Err(format!("the refusal is not said: {said}")) }
            }
            (Refused, Some(_)) => Err("written, not refused".into()),
            (_, None) => Err(format!("{saved_name} was not saved: {}", s.status_texts().join(" / "))),
            (_, Some(id)) => {
                let bytes = host.bytes_of(&id).unwrap_or_default();
                check_bytes(expect, &bytes, &data).and_then(|()| check_reopen(case, &saved_name, &bytes, expect, before)).and_then(|()| {
                    let title = s.with(|e, _| e.file_name.as_ref().map(|n| n.to_string()));
                    if title.as_deref() != Some(saved_name.as_str()) { Err(format!("the window is {title:?}")) } else { Ok(()) }
                })
            }
        };
        if let Err(why) = outcome {
            failures.push(format!("{case} {file} -> {typed}: {why}"));
        }
        host::uninstall();
    }
    report(failures, ran, "T4 (E4)");
}

/// T11: the window's save (E2), the host's file window's bytes (E4, `host_bytes_named`) and the copy (E7) of one document under one name: the same format; text
/// formats the same bytes.
fn t11_same_everywhere() {
    let mut failures = Vec::new();
    let cases: Vec<_> = named_cases().into_iter().filter(|(_, _, _, e)| !matches!(e, Refused)).collect();
    for (case, file, name, expect) in &cases {
        let mut s = Scenario::open(file);
        put_mark(&mut s, case);
        let copy_path = s.dir().join(format!("t11-copy-{name}"));
        let copied = s.with(|e, _| e.copy_to(&copy_path)).map(|()| std::fs::read(&copy_path).unwrap_or_default());
        let named = s.update(|e, w, cx| e.host_bytes_named(Some(name), w, cx));
        let path = s.dir().join(format!("t11-{name}"));
        let saved = s.update(|e, w, _| e.save_to(path.clone(), w)).map(|()| std::fs::read(&path).unwrap_or_default());
        let outcome = match (saved, named, copied) {
            (Ok(saved), Ok(named), Ok(copied)) => {
                let text = matches!(expect, Markdown | Marp | Csv | Tsv | Lawtext | LawXml | Same);
                let all = [("E2", &saved), ("E4", &named), ("E7", &copied)];
                let wrong: Vec<String> = all.iter().filter_map(|(way, b)| check_bytes(*expect, b, &std::fs::read(crate::shell::scenario::repo_root().join(file)).unwrap()).err().map(|e| format!("{way}: {e}"))).collect();
                if !wrong.is_empty() {
                    Err(wrong.join("; "))
                } else if text && !(saved == named && named == copied) {
                    Err("the text differs between the ways".into())
                } else {
                    Ok(())
                }
            }
            (a, b, c) => Err(format!("E2 {:?} E4 {:?} E7 {:?}", a.err(), b.err(), c.err())),
        };
        if let Err(why) = outcome {
            failures.push(format!("{case} {name}: {why}"));
        }
    }
    report(failures, cases.len(), "T11");
}
