// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 名前を付けて保存 of a Markdown file (the user's report, 2026-11-29): a .md opened, edited a little and saved as .docx (the name typed in the dialog with the .docx
//! extension, or the format picked there) must write a Word file, leave the .md as it was, and the title bar must show the new name with no change mark; the same
//! format (.md to .md) writes Markdown with the edit. `save_to` is what the dialog's result goes to (`Scenario::save_as`).
use super::Scenario;
use crate::docx::scenarios::DocSteps;
use ibis_doc_model::FlowPos;
use ibis_office_docx::ext::*;
use ibis_office_xlsx::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::save_as_markdown_to_docx_writes_a_word_file_and_leaves_the_markdown", to_docx),
        ("shell::save_as_markdown_to_markdown_writes_the_edit", to_markdown),
        ("shell::save_as_markdown_then_save_writes_the_new_docx", then_save),
        ("shell::save_as_another_format_text_to_xlsx", tsv_to_xlsx),
        ("shell::save_as_another_format_xls_to_xlsx", xls_to_xlsx),
        ("shell::save_as_another_format_ppt_to_pptx", ppt_to_pptx),
        ("shell::save_as_another_format_doc_to_docx", doc_to_docx),
        ("shell::a_failed_save_is_told_in_a_dialog", failure_is_told),
        ("shell::a_refused_save_does_not_replace_the_original_docx", refused_docx),
        ("shell::a_refused_save_does_not_replace_the_original_xlsx", refused_xlsx),
        ("shell::a_refused_save_does_not_replace_the_original_pptx", refused_pptx),
    ]
}

fn hash(path: &std::path::Path) -> Vec<u8> {
    std::fs::read(path).unwrap()
}

/// The markdown opened, its first paragraph edited: the copy under the scenario's folder (`Scenario::open` copies the file there).
fn edited() -> (Scenario, std::path::PathBuf, Vec<u8>) {
    let mut s = Scenario::open("test/editing/save-as-sample.md");
    s.size(1200., 900.);
    let original = s.with(|e, _| e.path.clone()).expect("the markdown has a path");
    let before = hash(&original);
    let (id, _) = s.paragraph(1);
    s.update(|e, _, cx| e.set_caret(FlowPos::new(id, 0), false, cx));
    s.type_text("EDITED ");
    s.settle();
    assert!(s.with(|e, _| e.is_dirty()), "the edit marks the document changed");
    (s, original, before)
}

fn to_docx() {
    let (mut s, original, before) = edited();
    let out = s.save_as("saved.docx");
    let bytes = std::fs::read(&out).expect("the .docx was written");
    assert_eq!(&bytes[..2], b"PK", "a Word file is a zip, not the markdown text: {:?}", String::from_utf8_lossy(&bytes[..bytes.len().min(60)]));
    // What was written is the document as edited: read it back.
    let again = ibis_formats::read(&bytes).expect("the .docx reads");
    let text: String = again.flow.as_ref().map(|f| f.body.iter().filter_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect::<Vec<_>>().join("\n")).unwrap_or_default();
    assert!(text.contains("EDITED The first paragraph"), "the edit is in the file: {text}");
    assert_eq!(hash(&original), before, "the markdown file is as it was");
    s.with(|e, _| {
        assert_eq!(e.path.as_deref(), Some(out.as_path()), "the document's path is the new file");
        assert_eq!(e.file_name.as_ref().map(|n| n.to_string()), Some("saved.docx".to_string()), "the title shows the new name");
        assert!(!e.is_dirty(), "the change mark is gone");
    });
}

fn to_markdown() {
    let (mut s, original, before) = edited();
    let out = s.save_as("copy.md");
    let text = std::fs::read_to_string(&out).expect("the .md was written");
    assert!(text.contains("EDITED The first paragraph"), "the edit is in the Markdown: {text}");
    assert_eq!(hash(&original), before, "the first markdown file is as it was");
    s.with(|e, _| {
        assert_eq!(e.file_name.as_ref().map(|n| n.to_string()), Some("copy.md".to_string()));
        assert!(!e.is_dirty(), "the change mark is gone");
    });
}

/// After 名前を付けて保存 as .docx, a later save (⌘S) writes the new .docx, not the .md.
fn then_save() {
    let (mut s, original, before) = edited();
    let out = s.save_as("saved.docx");
    let (id, _) = s.paragraph(1);
    s.update(|e, _, cx| e.set_caret(FlowPos::new(id, 0), false, cx));
    s.type_text("AGAIN ");
    s.key("cmd-s");
    s.settle();
    let bytes = std::fs::read(&out).unwrap();
    assert_eq!(&bytes[..2], b"PK");
    let again = ibis_formats::read(&bytes).unwrap();
    let text: String = again.flow.as_ref().map(|f| f.body.iter().filter_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect::<Vec<_>>().join("
")).unwrap_or_default();
    assert!(text.contains("AGAIN EDITED"), "the later save went to the new file: {text}");
    assert_eq!(hash(&original), before, "the markdown is still as it was");
    assert!(!s.with(|e, _| e.is_dirty()));
}

/// A saved copy written by an ordinary format change: a zip, the original untouched, the name and the change mark of the title as for the new file.
fn changed_kind(source: &str, target: &str, edit: impl FnOnce(&mut Scenario)) {
    let mut s = Scenario::open(source);
    s.size(1200., 900.);
    // (An old binary format is opened as a new document: it has no path of its own to keep.)
    let original = s.with(|e, _| e.path.clone());
    let before = original.as_ref().map(|p| std::fs::read(p).unwrap());
    edit(&mut s);
    assert!(s.with(|e, _| e.is_dirty()), "{source}: edited");
    let out = s.save_as(target);
    let bytes = std::fs::read(&out).expect("written");
    assert_eq!(&bytes[..2], b"PK", "{source} as {target}: a zip");
    assert!(ibis_formats::read(&bytes).is_ok(), "{source} as {target}: reads back");
    if let (Some(original), Some(before)) = (&original, &before) {
        assert_eq!(&std::fs::read(original).unwrap(), before, "{source}: the original is as it was");
    }
    s.with(|e, _| {
        assert_eq!(e.file_name.as_ref().map(|n| n.to_string()), Some(target.to_string()));
        assert!(!e.is_dirty(), "{source} as {target}: no change mark");
    });
}

fn type_in_first_cell(s: &mut Scenario) {
    let c = s.with(|e, _| e.cell_center(1, 1)).expect("a cell");
    s.click((c.x.into(), c.y.into()));
    s.type_text("edited");
    s.key("enter");
    s.settle();
}

fn tsv_to_xlsx() {
    changed_kind("test/fixtures/xlsx-truth/xlsx-day-count-options.tsv", "saved.xlsx", type_in_first_cell);
}

fn xls_to_xlsx() {
    changed_kind("test/editing/legacy-compat.xls", "saved.xlsx", type_in_first_cell);
}

fn type_in_shape(s: &mut Scenario) {
    let index = s.with(|e, _| e.slide().shapes.iter().position(|sh| sh.text_body().is_some())).expect("a shape with text");
    s.double_click_shape(index);
    s.type_text("edited ");
    s.key("escape");
    s.settle();
}

fn ppt_to_pptx() {
    changed_kind("test/editing/pptx-legacy.ppt", "saved.pptx", type_in_shape);
}

fn doc_to_docx() {
    changed_kind("test/editing/legacy-compat.doc", "saved.docx", |s| {
        let (id, _) = s.paragraph(1);
        s.update(|e, _, cx| e.set_caret(FlowPos::new(id, 0), false, cx));
        s.type_text("edited ");
        s.settle();
    });
}

/// A save that fails is told in a message box (the file is not written: the window must not look as it did).
fn failure_is_told() {
    let (mut s, _, _) = edited();
    let dir = s.with(|e, _| e.path.clone()).unwrap().parent().unwrap().to_path_buf();
    std::fs::remove_dir_all(&dir).unwrap();
    s.key("cmd-s");
    s.settle();
    assert!(s.with(|e, _| e.alert.is_some()), "the failure is in a message box");
    assert!(s.with(|e, _| e.is_dirty()), "the document is still marked changed");
}

/// The source of another file of the same kind cannot place what the model has: its save is refused. The file saved over is not replaced (not by a blank document written with
/// the model either: the .docx branch of the save's bytes (`ibis_doc_service::save_bytes`) wrote that when the source refused), and the refusal comes back as the failure of the save.
fn refused_save_keeps_the_file(file: &str, other: &str) {
    let mut s = Scenario::open(file);
    s.size(1200., 900.);
    let path = s.with(|e, _| e.path.clone()).expect("the file has a path");
    let before = hash(&path);
    let other_source = ibis_formats::open(std::fs::read(crate::shell::scenario::repo_root().join(other)).unwrap()).expect("the other file opens").source;
    let refused = {
        let model = s.with(|e, _| e.presentation().clone());
        other_source.save(&model, ibis_formats::SaveOptions::default()).is_err()
    };
    assert!(refused, "the precondition: the other file's source refuses this model");
    s.update(|e, _, _| e.source = Some(std::sync::Arc::new(other_source)));
    let result = s.update(|e, window, _| e.save_to(path.clone(), window));
    assert!(result.is_err(), "the refused save is a failed save, not a written file");
    assert_eq!(hash(&path), before, "the file is as it was");
}

fn refused_docx() {
    refused_save_keeps_the_file("test/editing/autospace-letters.docx", "test/editing/docx-bullet-symbols.docx");
}

fn refused_xlsx() {
    refused_save_keeps_the_file("test/editing/active-tab-excel-style.xlsx", "test/editing/dup-row-control.xlsx");
}

fn refused_pptx() {
    refused_save_keeps_the_file("test/editing/88-review-order.pptx", "test/editing/89-review-order.pptx");
}
