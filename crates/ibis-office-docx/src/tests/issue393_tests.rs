// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #393: table rows inserted or deleted as tracked changes (`w:trPr/w:ins`, `w:trPr/w:del`). The tests of the design
//! (tasks/doc/test-design/issue-393-deleted-table-rows.md) that need no Word, on `test/editing/docx-tracked-table-rows-xml.docx`
//! (`scripts/issue393/make_tracked_rows.py`: tables A to F between the paragraphs 前X and 後X, the cells' texts A1, A2…).

use ibis_doc_model::{Block, FlowDocument, FlowTable};

use super::scenarios::DocSteps as _;
use crate::ext::*;
use crate::shell::scenario::Scenario;

const FILE: &str = "test/editing/docx-tracked-table-rows-xml.docx";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue393_deleted_table_is_hidden_without_markup", issue393_deleted_table_is_hidden_without_markup),
        ("docx::issue393_deleted_table_is_hidden_in_simple_markup", issue393_deleted_table_is_hidden_in_simple_markup),
        ("docx::issue393_only_the_deleted_row_is_hidden", issue393_only_the_deleted_row_is_hidden),
        ("docx::issue393_all_markup_shows_every_row", issue393_all_markup_shows_every_row),
        ("docx::issue393_original_shows_deleted_rows_and_hides_inserted_rows", issue393_original_shows_deleted_rows_and_hides_inserted_rows),
        ("docx::issue393_inserted_rows_show_without_markup", issue393_inserted_rows_show_without_markup),
        ("docx::issue393_accept_all_removes_deleted_rows_and_tables", issue393_accept_all_removes_deleted_rows_and_tables),
        ("docx::issue393_reject_all_keeps_deleted_rows_and_removes_inserted_rows", issue393_reject_all_keeps_deleted_rows_and_removes_inserted_rows),
        ("docx::issue393_tracked_row_marks_survive_save", issue393_tracked_row_marks_survive_save),
        ("docx::issue393_hidden_reviewer_rows", issue393_hidden_reviewer_rows),
        ("docx::issue393_deleted_rows_in_merged_and_long_tables", issue393_deleted_rows_in_merged_and_long_tables),
        ("docx::issue393_row_deletion_is_accepted_alone", issue393_row_deletion_is_accepted_alone),
        ("docx::issue393_t9_t11_the_word_made_file_for_words_pdfs", issue393_t9_t11_the_word_made_file_for_words_pdfs),
    ]
}

/// The text of every paragraph of the document, in tables too, with its id.
fn texts(doc: &FlowDocument) -> Vec<(u32, String)> {
    ibis_doc_model::flow_command::all_paragraphs(doc).into_iter().map(|p| (p.id, p.text())).collect()
}

fn id(doc: &FlowDocument, text: &str) -> u32 {
    texts(doc).into_iter().find(|(_, t)| t == text).unwrap_or_else(|| panic!("no paragraph {text}")).0
}

/// The texts of the paragraphs that have a line on the pages, in order.
fn shown(s: &mut Scenario) -> Vec<String> {
    let doc = s.document();
    let all = texts(&doc);
    let mut ids: Vec<u32> = s.with(|e, _| e.flow_lines().iter().map(|l| l.para).collect());
    ids.dedup();
    ids.into_iter().filter_map(|i| all.iter().find(|(id, _)| *id == i).map(|(_, t)| t.clone())).collect()
}

/// The top of the first line of the paragraph `text` (page, y).
fn top(s: &mut Scenario, text: &str) -> (usize, f32) {
    let doc = s.document();
    let para = id(&doc, text);
    s.with(|e, _| e.flow_lines().iter().find(|l| l.para == para).map(|l| (l.page, l.y)).expect("a line"))
}

fn mode(s: &mut Scenario, which: &str) {
    s.menu(&format!("docx.track.display.{which}"));
}

fn tables(doc: &FlowDocument) -> Vec<&FlowTable> {
    doc.body.iter().filter_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).collect()
}

/// The table whose first cell's text is one of `firsts`.
fn table_with<'a>(doc: &'a FlowDocument, text: &str) -> Option<&'a FlowTable> {
    tables(doc).into_iter().find(|t| t.rows.iter().any(|r| r.cells.iter().any(|c| c.blocks.iter().any(|b| matches!(b, Block::Paragraph(p) if p.text() == text)))))
}

fn row_texts(t: &FlowTable) -> Vec<String> {
    t.rows.iter().map(|r| r.cells.iter().flat_map(|c| c.blocks.iter()).filter_map(|b| if let Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect::<Vec<_>>().join("|")).collect()
}

/// T1 (R1): with no markup the table whose rows are all deleted is not there, its frame and height too: 後A is on the line after 前A, as
/// 後A's next paragraph 前B is on the line after it.
fn issue393_deleted_table_is_hidden_without_markup() {
    let mut s = Scenario::open(FILE);
    mode(&mut s, "none");
    let lines = shown(&mut s);
    for cell in ["A1", "A2", "A3", "A4"] {
        assert!(!lines.iter().any(|t| t == cell), "{cell} is not shown: {lines:?}");
    }
    let (before, after, next) = (top(&mut s, "前A"), top(&mut s, "後A"), top(&mut s, "前B"));
    assert_eq!(before.0, after.0);
    assert!(((after.1 - before.1) - (next.1 - after.1)).abs() < 0.01, "no room left for the table: {before:?} {after:?} {next:?}");
}

/// T2 (R1): the same with simple markup (the final text).
fn issue393_deleted_table_is_hidden_in_simple_markup() {
    let mut s = Scenario::open(FILE);
    mode(&mut s, "simple");
    let lines = shown(&mut s);
    assert!(!lines.iter().any(|t| t.starts_with('A') && t.len() == 2), "{lines:?}");
    let (before, after, next) = (top(&mut s, "前A"), top(&mut s, "後A"), top(&mut s, "前B"));
    assert!(((after.1 - before.1) - (next.1 - after.1)).abs() < 0.01, "{before:?} {after:?} {next:?}");
}

/// T3 (R2): only the deleted row goes; the rows left are a table.
fn issue393_only_the_deleted_row_is_hidden() {
    let mut s = Scenario::open(FILE);
    mode(&mut s, "none");
    let lines = shown(&mut s);
    let b: Vec<&String> = lines.iter().filter(|t| t.starts_with('B') && t.len() == 2).collect();
    assert_eq!(b, ["B1", "B2", "B5", "B6"]);
}

/// T4's part without Word (R3): all markup shows every row, the deleted ones as well.
fn issue393_all_markup_shows_every_row() {
    let mut s = Scenario::open(FILE);
    mode(&mut s, "all");
    let lines = shown(&mut s);
    for cell in ["A1", "A4", "B3", "B4", "C1", "D1", "D5", "E1"] {
        assert!(lines.iter().any(|t| t == cell), "{cell}: {lines:?}");
    }
}

/// T5 (R4, R5): the original: the deleted rows are ordinary rows, the inserted ones are not there (table C, all inserted, not at all).
fn issue393_original_shows_deleted_rows_and_hides_inserted_rows() {
    let mut s = Scenario::open(FILE);
    mode(&mut s, "original");
    let lines = shown(&mut s);
    for cell in ["A1", "A4", "B3", "D1", "D4"] {
        assert!(lines.iter().any(|t| t == cell), "{cell}: {lines:?}");
    }
    for cell in ["C1", "C4", "D5", "D6"] {
        assert!(!lines.iter().any(|t| t == cell), "{cell} is inserted: {lines:?}");
    }
    let (before, after, next) = (top(&mut s, "前C"), top(&mut s, "後C"), top(&mut s, "前D"));
    assert!(((after.1 - before.1) - (next.1 - after.1)).abs() < 0.01, "table C takes no room: {before:?} {after:?} {next:?}");
}

/// T6 (R5): with no markup the inserted rows are ordinary rows.
fn issue393_inserted_rows_show_without_markup() {
    let mut s = Scenario::open(FILE);
    mode(&mut s, "none");
    let lines = shown(&mut s);
    for cell in ["C1", "C2", "C3", "C4", "D3", "D5", "D6"] {
        assert!(lines.iter().any(|t| t == cell), "{cell}: {lines:?}");
    }
    assert!(!lines.iter().any(|t| t == "D1"));
}

/// T7 (R6, R8): すべて承諾: the deleted rows go, table A with them; the inserted rows are ordinary rows; one undo brings it all back and redo
/// accepts again.
fn issue393_accept_all_removes_deleted_rows_and_tables() {
    let mut s = Scenario::open(FILE);
    let before = s.document();
    s.menu("docx.track.accept-all");
    let doc = s.document();
    assert!(table_with(&doc, "A1").is_none() && !texts(&doc).iter().any(|(_, t)| t == "A1"), "table A is gone");
    assert_eq!(row_texts(table_with(&doc, "B1").unwrap()), ["B1|B2", "B5|B6"]);
    assert_eq!(row_texts(table_with(&doc, "C1").unwrap()), ["C1|C2", "C3|C4"]);
    assert_eq!(row_texts(table_with(&doc, "D3").unwrap()), ["D3|D4", "D5|D6"]);
    assert!(tables(&doc).iter().all(|t| t.rows.iter().all(|r| r.revision.is_none())), "no row is marked");
    assert_eq!(tables(&doc).len(), 5);
    // The paragraphs around table A are next to each other.
    let order: Vec<String> = doc.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.text()) } else { None }).take(3).collect();
    assert_eq!(order, ["前A", "後A", "前B"]);
    let accepted = doc.body.clone();
    s.key("cmd-z");
    assert_eq!(s.document().body, before.body, "one undo brings the rows and their marks back");
    s.key("cmd-shift-z");
    assert_eq!(s.document().body, accepted, "redo accepts again");
}

/// T8 (R7, R8): すべて却下: the deleted rows stay as ordinary rows with their text; the inserted ones go, table C with them.
fn issue393_reject_all_keeps_deleted_rows_and_removes_inserted_rows() {
    let mut s = Scenario::open(FILE);
    let before = s.document();
    s.menu("docx.track.reject-all");
    let doc = s.document();
    assert_eq!(row_texts(table_with(&doc, "A1").unwrap()), ["A1|A2", "A3|A4"]);
    assert_eq!(row_texts(table_with(&doc, "B1").unwrap()), ["B1|B2", "B3|B4", "B5|B6"]);
    assert!(table_with(&doc, "C1").is_none(), "table C is gone");
    assert_eq!(row_texts(table_with(&doc, "D1").unwrap()), ["D1|D2", "D3|D4"]);
    assert!(tables(&doc).iter().all(|t| t.rows.iter().all(|r| r.revision.is_none())));
    s.key("cmd-z");
    assert_eq!(s.document().body, before.body);
}

/// The `w:del` or `w:ins` of each row's `w:trPr` in the saved document, as written (its id, author and date).
fn row_marks(path: &std::path::Path) -> Vec<String> {
    let bytes = std::fs::read(path).unwrap();
    let archive = ibis_formats::ibis_ooxml::zip::Archive::new(bytes.into()).unwrap();
    let entry = archive.entries().iter().find(|e| e.name == "word/document.xml").unwrap().clone();
    let xml = String::from_utf8(archive.read(&entry).unwrap()).unwrap();
    xml.split("<w:trPr>")
        .skip(1)
        .filter_map(|rest| {
            let pr = &rest[..rest.find("</w:trPr>")?];
            let at = pr.find("<w:del ").or_else(|| pr.find("<w:ins "))?;
            Some(pr[at..at + pr[at..].find("/>")? + 2].to_string())
        })
        .collect()
}

/// T10 (R9): saved as it is, and with a character typed outside the tables, every row's mark is as the file had it (id, author, date);
/// accepted and saved, none is left, and the file reads back as accepted.
fn issue393_tracked_row_marks_survive_save() {
    let mut s = Scenario::open(FILE);
    let original = row_marks(&s.with(|e, _| e.path.clone()).expect("the file's path"));
    assert_eq!(original.len(), 2 + 1 + 2 + 2 + 1 + 10);
    let path = s.save_as("as-it-is.docx");
    assert_eq!(row_marks(&path), original);
    let doc = s.document();
    s.click_text(ibis_doc_model::FlowPos::new(id(&doc, "前A"), 0));
    s.type_text("x");
    let path = s.save_as("typed.docx");
    assert_eq!(row_marks(&path), original);
    s.menu("docx.track.accept-all");
    let path = s.save_as("accepted.docx");
    assert!(row_marks(&path).is_empty());
    let saved = s.reopen();
    let doc = saved.flow.as_ref().unwrap();
    assert!(table_with(doc, "A1").is_none());
    assert_eq!(row_texts(table_with(doc, "B1").unwrap()), ["B1|B2", "B5|B6"]);
}

/// T12 (R10): the changes of a reviewer not shown read as accepted: with 甲 hidden in all markup, table A (deleted by 甲) is not there, the
/// row of table B deleted by 乙 is (struck out), and table C (inserted by 甲) is an ordinary table.
fn issue393_hidden_reviewer_rows() {
    let mut s = Scenario::open(FILE);
    mode(&mut s, "all");
    s.update(|e, _, cx| e.toggle_reviewer("甲", cx));
    let lines = shown(&mut s);
    assert!(!lines.iter().any(|t| t == "A1"), "{lines:?}");
    assert!(lines.iter().any(|t| t == "B3"));
    assert!(lines.iter().any(|t| t == "C1"));
}

/// T15 (R1, R2): the deleted first row of a column merged down three rows: the two rows left are still merged (the second starts the merge);
/// the ten deleted rows in the middle of a long table go and the rest run on.
fn issue393_deleted_rows_in_merged_and_long_tables() {
    let mut s = Scenario::open(FILE);
    let doc = s.document();
    let e = table_with(&doc, "E1").unwrap();
    let left = ibis_doc_model::flow_command::without_rows(e, &|r| r.revision.as_ref().is_some_and(|v| v.kind.is_delete())).unwrap();
    assert_eq!(left.rows.len(), 2);
    assert_eq!(left.rows[0].cells[0].merge, ibis_doc_model::VerticalMerge::Start);
    assert_eq!(left.rows[1].cells[0].merge, ibis_doc_model::VerticalMerge::Continue);
    mode(&mut s, "none");
    let lines = shown(&mut s);
    assert!(lines.iter().any(|t| t == "E4") && lines.iter().any(|t| t == "E6") && !lines.iter().any(|t| t == "E1"));
    let f: Vec<&String> = lines.iter().filter(|t| t.starts_with('F') && t.ends_with('a')).collect();
    let expected: Vec<String> = (1..=30).filter(|i| !(11..=20).contains(i)).map(|i| format!("F{i}a")).collect();
    assert_eq!(f, expected.iter().collect::<Vec<_>>());
}

/// T14 (R12), the window's part: with the caret in the deleted row of table B, 承諾 (this change) removes that row only; the other changes stay.
fn issue393_row_deletion_is_accepted_alone() {
    let mut s = Scenario::open(FILE);
    mode(&mut s, "all");
    let doc = s.document();
    s.click_text(ibis_doc_model::FlowPos::new(id(&doc, "B3"), 1));
    s.menu("docx.track.accept");
    let doc = s.document();
    assert_eq!(row_texts(table_with(&doc, "B1").unwrap()), ["B1|B2", "B5|B6"]);
    assert_eq!(row_texts(table_with(&doc, "A1").unwrap()), ["A1|A2", "A3|A4"], "table A's rows are still marked deleted");
    assert!(table_with(&doc, "A1").unwrap().rows.iter().all(|r| r.revision.is_some()));
}

/// T9, T11: the file Word made (T0, `scripts/issue393/make_tracked_rows_word.ps1`) for the comparison with Word's PDFs
/// (`office_truth_win.ps1 -SaveAs revisions`, compared by `scripts/issue393/pdf_tables.py`): ibisOffice's PDF after 承諾 and after 却下
/// (`ibis-accept.pdf`, `ibis-reject.pdf`, T9), and the file saved as it was read (`ibis-saved.docx`, T11: Word's none.pdf and accept.pdf of it).
/// Here: the tables A to F as Word made them (C inserted, A deleted), and after accepting, A gone and C kept; after rejecting, C gone and A kept.
fn issue393_t9_t11_the_word_made_file_for_words_pdfs() {
    let tables = |doc: &FlowDocument| doc.body.iter().filter(|b| matches!(b, Block::Table(_))).count();
    let mut s = Scenario::open("test/editing/docx-tracked-table-rows.docx");
    assert_eq!(tables(&s.document()), 6, "the tables A to F");
    let saved = s.save_as("ibis-saved.docx");
    let pdf = |s: &mut Scenario, name: &str| {
        let path = saved.with_file_name(name);
        let job = s.with(|e, _| e.write_pdf(path.clone())).expect("a PDF job");
        job().expect("the PDF written");
    };
    s.menu("docx.track.accept-all");
    assert_eq!(tables(&s.document()), 5, "accepted: A gone");
    pdf(&mut s, "ibis-accept.pdf");
    s.key("cmd-z");
    s.menu("docx.track.reject-all");
    assert_eq!(tables(&s.document()), 5, "rejected: C gone");
    pdf(&mut s, "ibis-reject.pdf");
}
