// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #396, stages S1 to S6 (tasks/doc/test-design/issue-396-tracked-structure-changes.md): with the changes recorded, deleting a table,
//! deleting rows, a Delete or Backspace over a table, inserting rows and a table are recorded as Word records them (`w:trPr/w:del`,
//! `w:trPr/w:ins`), and 却下 puts the table back as it was. `test/editing/docx-tracked-table-rows-plain.docx`: 前, a 3x2 table P1..P6, 後
//! (`scripts/issue393/make_tracked_rows.py`).

use ibis_doc_model::{Block, FlowDocument, FlowTable, RevisionKind};

use super::scenarios::DocSteps as _;
use crate::ext::*;
use crate::shell::scenario::Scenario;

const FILE: &str = "test/editing/docx-tracked-table-rows-plain.docx";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue396_s1_tracked_delete_table_marks_every_row", issue396_s1_tracked_delete_table_marks_every_row),
        ("docx::issue396_s1_tracked_delete_rows_marks_the_rows", issue396_s1_tracked_delete_rows_marks_the_rows),
        ("docx::issue396_s1_tracked_delete_key_over_a_table", issue396_s1_tracked_delete_key_over_a_table),
        ("docx::issue396_s1_tracked_insert_rows_and_table", issue396_s1_tracked_insert_rows_and_table),
        ("docx::issue396_s1_reject_and_accept_restore_tables", issue396_s1_reject_and_accept_restore_tables),
        ("docx::issue396_s1_saved_marks_read_back", issue396_s1_saved_marks_read_back),
        ("docx::issue396_s2_tracked_enter_marks_the_paragraph_mark", issue396_s2_tracked_enter_marks_the_paragraph_mark),
        ("docx::issue396_s2_inserted_mark_saved_and_shown_by_mode", issue396_s2_inserted_mark_saved_and_shown_by_mode),
        ("docx::issue396_s3_tracked_paragraph_format", issue396_s3_tracked_paragraph_format),
        ("docx::issue396_s3_saved_and_shown_by_mode", issue396_s3_saved_and_shown_by_mode),
        ("docx::issue396_s4_tracked_table_format", issue396_s4_tracked_table_format),
        ("docx::issue396_s4_saved_marks", issue396_s4_saved_marks),
        ("docx::issue396_s5_cell_changes_follow_word", issue396_s5_cell_changes_follow_word),
        ("docx::issue396_s5_saved_and_read_back", issue396_s5_saved_and_read_back),
    ]
}

fn texts(doc: &FlowDocument) -> Vec<(u32, String)> {
    ibis_doc_model::flow_command::all_paragraphs(doc).into_iter().map(|p| (p.id, p.text())).collect()
}

fn id(doc: &FlowDocument, text: &str) -> u32 {
    texts(doc).into_iter().find(|(_, t)| t == text).unwrap_or_else(|| panic!("no paragraph {text}")).0
}

fn table(doc: &FlowDocument) -> Option<&FlowTable> {
    doc.body.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None })
}

/// Each row's mark: `-` none, `D` deleted, `I` inserted.
fn marks(doc: &FlowDocument) -> String {
    table(doc).map_or(String::new(), |t| {
        t.rows
            .iter()
            .map(|r| match r.revision.as_ref().map(|v| &v.kind) {
                None => '-',
                Some(RevisionKind::Delete) => 'D',
                Some(RevisionKind::Insert) => 'I',
                Some(_) => '?',
            })
            .collect()
    })
}

/// Opened with the changes recorded and the caret in the cell `text`.
fn recording_in(text: &str) -> Scenario {
    let mut s = Scenario::open(FILE);
    s.menu("docx.track.record");
    assert!(s.document().track_changes, "recording");
    let doc = s.document();
    s.click_text(ibis_doc_model::FlowPos::new(id(&doc, text), 1));
    s
}

/// The texts of the paragraphs with a line on the pages.
fn shown(s: &mut Scenario) -> Vec<String> {
    let doc = s.document();
    let all = texts(&doc);
    let mut ids: Vec<u32> = s.with(|e, _| e.flow_lines().iter().map(|l| l.para).collect());
    ids.dedup();
    ids.into_iter().filter_map(|i| all.iter().find(|(id, _)| *id == i).map(|(_, t)| t.clone())).collect()
}

/// T1 (R1), T19's author: 表の削除 with the changes recorded keeps the table, every row marked deleted by the user, the text marked deleted;
/// with no markup the table is not there.
fn issue396_s1_tracked_delete_table_marks_every_row() {
    let mut s = recording_in("P3");
    s.update(|e, _, cx| e.delete_table(cx));
    let doc = s.document();
    assert_eq!(marks(&doc), "DDD");
    let who = crate::shell::comments::comment_author();
    let t = table(&doc).unwrap();
    assert!(t.rows.iter().all(|r| r.revision.as_ref().unwrap().author == who.author));
    assert!(ibis_doc_model::flow_command::all_paragraphs(&doc).iter().filter(|p| p.text().starts_with('P')).all(|p| p.runs.iter().all(|r| r.revision.as_ref().is_some_and(|v| v.kind.is_delete()))));
    s.menu("docx.track.display.none");
    let lines = shown(&mut s);
    assert!(!lines.iter().any(|t| t.starts_with('P')), "{lines:?}");
}

/// T2 (R2): 行の削除 of the first, a middle and the last row marks that row only.
fn issue396_s1_tracked_delete_rows_marks_the_rows() {
    for (cell, expected) in [("P1", "D--"), ("P3", "-D-"), ("P5", "--D")] {
        let mut s = recording_in(cell);
        s.update(|e, _, cx| e.edit_table(|r, _, _| ibis_doc_model::TableEdit::DeleteRows { first: r, last: r }, cx));
        assert_eq!(marks(&s.document()), expected, "{cell}");
    }
}

/// T3 (R3): everything selected and Delete or Backspace: every row of the table marked deleted, not its text only.
fn issue396_s1_tracked_delete_key_over_a_table() {
    for key in ["backspace", "delete"] {
        let mut s = recording_in("P1");
        s.key("cmd-a");
        s.key(key);
        let doc = s.document();
        assert_eq!(marks(&doc), "DDD", "{key}");
        s.menu("docx.track.display.none");
        let lines = shown(&mut s);
        assert!(!lines.iter().any(|t| t.starts_with('P')), "{key}: {lines:?}");
    }
}

/// T4 (R4): a row inserted below and above, and a table inserted, are marked inserted; the original does not show them.
fn issue396_s1_tracked_insert_rows_and_table() {
    let mut s = recording_in("P3");
    s.update(|e, _, cx| e.edit_table(|r, _, _| ibis_doc_model::TableEdit::InsertRow { row: r, below: true }, cx));
    assert_eq!(marks(&s.document()), "--I-");
    s.update(|e, _, cx| e.edit_table(|r, _, _| ibis_doc_model::TableEdit::InsertRow { row: r, below: false }, cx));
    let doc = s.document();
    assert_eq!(marks(&doc).chars().filter(|c| *c == 'I').count(), 2, "{}", marks(&doc));
    s.menu("docx.track.display.original");
    let rows_shown = s.with(|e, _| e.flow_lines().len());
    s.menu("docx.track.display.none");
    assert!(s.with(|e, _| e.flow_lines().len()) > rows_shown, "the inserted rows are not in the original");
    // A table inserted in the paragraph 後.
    let doc = s.document();
    s.click_text(ibis_doc_model::FlowPos::new(id(&doc, "後"), 1));
    s.update(|e, _, cx| e.insert_table(2, 2, cx));
    let doc = s.document();
    let new = doc.body.iter().filter_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).nth(1).expect("the new table");
    assert!(new.rows.iter().all(|r| r.revision.as_ref().is_some_and(|v| v.kind.is_insert())));
}

/// T5 (R5, R14): each recorded change rejected puts the table back as it was (no mark, the same rows and text); accepted, it is settled (a
/// deleted table gone, an inserted row an ordinary row); undo brings the marks back.
fn issue396_s1_reject_and_accept_restore_tables() {
    let original = Scenario::open(FILE).document().body;
    type Act = fn(&mut Scenario);
    let acts: [(&str, Act); 3] = [
        ("delete table", |s| s.update(|e, _, cx| e.delete_table(cx))),
        ("delete row", |s| s.update(|e, _, cx| e.edit_table(|r, _, _| ibis_doc_model::TableEdit::DeleteRows { first: r, last: r }, cx))),
        ("insert row", |s| s.update(|e, _, cx| e.edit_table(|r, _, _| ibis_doc_model::TableEdit::InsertRow { row: r, below: true }, cx))),
    ];
    for (name, act) in acts {
        let mut s = recording_in("P3");
        act(&mut s);
        let recorded = s.document().body;
        s.menu("docx.track.reject-all");
        let doc = s.document();
        assert_eq!(marks(&doc), "---", "{name}: rejected");
        let rows: Vec<String> = texts(&doc).into_iter().map(|(_, t)| t).collect();
        let before: Vec<String> = ibis_doc_model::flow_command::all_paragraphs(&FlowDocument { body: original.clone(), ..Default::default() }).into_iter().map(|p| p.text()).collect();
        assert_eq!(rows, before, "{name}: the text as it was");
        s.key("cmd-z");
        assert_eq!(s.document().body, recorded, "{name}: undo");
        s.menu("docx.track.accept-all");
        let doc = s.document();
        match name {
            "delete table" => assert!(table(&doc).is_none(), "{name}: accepted"),
            "delete row" => assert_eq!(marks(&doc), "--", "{name}: accepted"),
            _ => assert_eq!(marks(&doc), "----", "{name}: accepted"),
        }
    }
}

/// T17's part for S1: a recorded deletion and insertion saved are `w:trPr/w:del` and `w:trPr/w:ins`, read back the same.
fn issue396_s1_saved_marks_read_back() {
    let mut s = recording_in("P1");
    s.update(|e, _, cx| e.edit_table(|r, _, _| ibis_doc_model::TableEdit::DeleteRows { first: r, last: r }, cx));
    let doc = s.document();
    s.click_text(ibis_doc_model::FlowPos::new(id(&doc, "P5"), 1));
    s.update(|e, _, cx| e.edit_table(|r, _, _| ibis_doc_model::TableEdit::InsertRow { row: r, below: true }, cx));
    assert_eq!(marks(&s.document()), "D--I");
    s.save_as("recorded.docx");
    let saved = s.reopen();
    assert_eq!(marks(saved.flow.as_ref().unwrap()), "D--I");
}

fn all_texts(doc: &FlowDocument) -> Vec<String> {
    texts(doc).into_iter().map(|(_, t)| t).collect()
}

/// T7 (R6, R14): Enter with the changes recorded, at the end of a paragraph, in the middle of a cell's text and at a paragraph's start: the
/// mark of the paragraph it ends is inserted; rejecting makes it one paragraph again (text as it was), accepting keeps the two, unmarked;
/// one undo each.
fn issue396_s2_tracked_enter_marks_the_paragraph_mark() {
    let original = all_texts(&Scenario::open(FILE).document());
    for (text, offset, split) in [("前", 1, ["前", ""]), ("P3", 1, ["P", "3"]), ("後", 0, ["", "後"])] {
        let mut s = recording_in(text);
        let doc = s.document();
        let para = id(&doc, text);
        s.click_text(ibis_doc_model::FlowPos::new(para, offset));
        s.key("enter");
        let doc = s.document();
        let ps = ibis_doc_model::flow_command::all_paragraphs(&doc);
        let at = ps.iter().position(|p| p.id == para).unwrap();
        assert_eq!([ps[at].text(), ps[at + 1].text()], split, "{text}");
        assert!(ps[at].mark_revision.as_ref().is_some_and(|r| r.kind.is_insert()), "{text}: the mark it ends is inserted");
        assert!(ps[at + 1].mark_revision.is_none(), "{text}: the next keeps the mark it had");
        let recorded = doc.body.clone();
        s.menu("docx.track.reject-all");
        assert_eq!(all_texts(&s.document()), original, "{text}: rejected, one paragraph again");
        assert!(ibis_doc_model::flow_command::all_paragraphs(&s.document()).iter().all(|p| p.mark_revision.is_none()));
        s.key("cmd-z");
        assert_eq!(s.document().body, recorded, "{text}: undo");
        s.menu("docx.track.accept-all");
        let doc = s.document();
        assert_eq!(all_texts(&doc).len(), original.len() + 1, "{text}: accepted, two paragraphs");
        assert!(ibis_doc_model::flow_command::all_paragraphs(&doc).iter().all(|p| p.mark_revision.is_none()));
    }
}

/// T8's part without Word, T17's for S2: the inserted mark is saved as `w:pPr/w:rPr/w:ins` and read back; the original shows one paragraph
/// (the two joined), no markup two.
fn issue396_s2_inserted_mark_saved_and_shown_by_mode() {
    let mut s = recording_in("前");
    let doc = s.document();
    let para = id(&doc, "前");
    s.click_text(ibis_doc_model::FlowPos::new(para, 1));
    s.key("enter");
    s.type_text("新");
    let path = s.save_as("enter.docx");
    let saved = s.reopen();
    let doc = saved.flow.as_ref().unwrap();
    let ps = ibis_doc_model::flow_command::all_paragraphs(doc);
    assert!(ps[0].mark_revision.as_ref().is_some_and(|r| r.kind.is_insert()), "read back");
    assert_eq!(ps[1].text(), "新");
    let bytes = std::fs::read(&path).unwrap();
    let archive = ibis_formats::ibis_ooxml::zip::Archive::new(bytes.into()).unwrap();
    let entry = archive.entries().iter().find(|e| e.name == "word/document.xml").unwrap().clone();
    let xml = String::from_utf8(archive.read(&entry).unwrap()).unwrap();
    assert!(xml.contains("<w:rPr><w:ins "), "w:pPr/w:rPr/w:ins");
    let lines = |s: &mut Scenario| {
        let doc = s.document();
        let mut ids: Vec<u32> = s.with(|e, _| e.flow_lines().iter().map(|l| l.para).collect());
        ids.dedup();
        ids.into_iter().filter(|i| texts(&doc).iter().any(|(id, t)| id == i && (t == "前" || t == "新"))).count()
    };
    s.menu("docx.track.display.none");
    assert_eq!(lines(&mut s), 2, "no markup: two paragraphs");
    s.menu("docx.track.display.original");
    assert_eq!(lines(&mut s), 1, "the original: one");
}

/// Each paragraph's style and direct formatting, and whether its formatting change is recorded.
fn formats(doc: &FlowDocument) -> Vec<(Option<String>, ibis_doc_model::flow::ParaFormat)> {
    ibis_doc_model::flow_command::all_paragraphs(doc).into_iter().map(|p| (p.style.clone(), p.direct.clone())).collect()
}

/// The paragraph formatting changes of T10 (R8), as the user makes them.
fn paragraph_changes() -> Vec<(&'static str, fn(&mut Scenario))> {
    vec![
        ("style", |s| s.toolbar_menu("style", "docx.style.heading1")),
        ("alignment", |s| s.update(|e, _, cx| e.set_alignment(ibis_doc_model::flow::FlowAlign::Center, cx))),
        ("left indent", |s| s.toolbar("indent-more")),
        ("first line", |s| s.update(|e, _, cx| e.apply_para_change(ibis_doc_model::ParaChange::FirstLineIndent(127_000), cx))),
        ("line spacing", |s| s.toolbar_menu("line-spacing", "docx.spacing.1.5")),
        ("space before", |s| s.toolbar_menu("line-spacing", "docx.spacing.before-add")),
        ("list", |s| s.toolbar("bullets")),
    ]
}

/// T10 (R8): with the changes recorded, each paragraph formatting change (style, alignment, left indent, first line indent, line spacing,
/// space before, a list), on one paragraph and on all of them (the table's too): the paragraphs show the change and keep the formatting
/// before as the change's; 却下 puts the formatting before back, 承諾 keeps the change, either with no change left.
fn issue396_s3_tracked_paragraph_format() {
    for (name, change) in paragraph_changes() {
        for all in [false, true] {
            let mut s = recording_in("前");
            let before = formats(&s.document());
            if all {
                s.update(|e, _, cx| e.select_all(cx));
            }
            change(&mut s);
            let doc = s.document();
            let after = formats(&doc);
            let ps = ibis_doc_model::flow_command::all_paragraphs(&doc);
            let changed: Vec<usize> = (0..ps.len()).filter(|&i| after[i] != before[i]).collect();
            assert!(!changed.is_empty(), "{name} {all}: changed");
            if all {
                assert_eq!(changed.len(), ps.len(), "{name}: every paragraph changed");
            }
            for &i in &changed {
                let r = ps[i].format_revision.as_ref().unwrap_or_else(|| panic!("{name} {all}: paragraph {i} recorded"));
                assert_eq!((r.style.clone(), r.direct.clone()), before[i], "{name} {all}: paragraph {i} keeps the formatting before");
                assert!(!r.author.is_empty() && !r.date.is_empty(), "{name}: author and date");
            }
            let recorded = doc.body.clone();
            s.menu("docx.track.reject-all");
            let doc = s.document();
            assert_eq!(formats(&doc), before, "{name} {all}: rejected, the formatting before");
            assert!(ibis_doc_model::flow_command::all_paragraphs(&doc).iter().all(|p| p.format_revision.is_none()), "{name} {all}: none left");
            s.key("cmd-z");
            assert_eq!(s.document().body, recorded, "{name} {all}: undo");
            s.menu("docx.track.accept-all");
            let doc = s.document();
            assert_eq!(formats(&doc), after, "{name} {all}: accepted, the change");
            assert!(ibis_doc_model::flow_command::all_paragraphs(&doc).iter().all(|p| p.format_revision.is_none()), "{name} {all}: none left");
        }
    }
}

/// T17's part for S3 (T11 needs Word): the change is saved as `w:pPrChange` with the formatting before, read back the same; 元の文書 shows
/// the formatting before (the indent), the other modes the change.
fn issue396_s3_saved_and_shown_by_mode() {
    let mut s = recording_in("前");
    let para = id(&s.document(), "前");
    let x = |s: &mut Scenario| s.with(|e, _| e.flow_lines().iter().find(|l| l.para == para).map(|l| l.x)).unwrap();
    let plain = x(&mut s);
    s.toolbar("indent-more");
    let indented = x(&mut s);
    assert!(indented > plain + 1.0, "indented: {plain} -> {indented}");
    let path = s.save_as("pprchange.docx");
    let bytes = std::fs::read(&path).unwrap();
    let archive = ibis_formats::ibis_ooxml::zip::Archive::new(bytes.into()).unwrap();
    let entry = archive.entries().iter().find(|e| e.name == "word/document.xml").unwrap().clone();
    let xml = String::from_utf8(archive.read(&entry).unwrap()).unwrap();
    assert!(xml.contains("<w:pPrChange "), "w:pPrChange: {xml}");
    let recorded = ibis_doc_model::flow_command::all_paragraphs(&s.document()).iter().find(|p| p.id == para).unwrap().format_revision.clone();
    let saved = s.reopen();
    let doc = saved.flow.as_ref().unwrap();
    let back = ibis_doc_model::flow_command::all_paragraphs(doc).iter().find(|p| p.text() == "前").unwrap().format_revision.clone();
    assert_eq!(back.map(|r| (r.style, r.direct, r.author)), recorded.map(|r| (r.style, r.direct, r.author)), "read back");
    s.menu("docx.track.display.original");
    assert!((x(&mut s) - plain).abs() < 0.5, "the original: the indent before");
    s.menu("docx.track.display.none");
    assert!((x(&mut s) - indented).abs() < 0.5, "no markup: the change");
}

/// The table's formatting, its rows' and cells' (the contents left out).
fn table_format(doc: &FlowDocument) -> FlowTable {
    table(doc).unwrap().format_snapshot()
}

/// The table formatting changes of T12 (R9), made in the cell P3 (row 1, cell 0) as the user makes them: the table's alignment (its place
/// in the width), a column's width, a row's height, a cell's shading and its borders.
fn table_changes() -> Vec<(&'static str, fn(&mut Scenario))> {
    use ibis_doc_model::TableEdit as E;
    vec![
        ("alignment", |s| s.update(|e, _, cx| e.edit_table(|_, _, _| E::Align(ibis_doc_model::flow::FlowAlign::Center), cx))),
        ("column width", |s| s.update(|e, _, cx| e.edit_table(|_, _, column| E::ColumnWidth { column, width: 25_400 * 30 }, cx))),
        ("row height", |s| s.update(|e, _, cx| e.edit_table(|row, _, _| E::RowHeight { row, height: ibis_doc_model::RowHeight::Exact(12_700 * 40) }, cx))),
        ("shading", |s| s.update(|e, _, cx| e.edit_table(|row, cell, _| E::Shading { cells: vec![(row, cell)], color: Some(ibis_doc_model::Rgb(0xFFCC00)) }, cx))),
        ("borders", |s| s.update(|e, _, cx| e.set_cell_border_width(12_700 * 3, cx))),
    ]
}

/// T12 (R9): with the changes recorded, each table formatting change keeps the formatting before; 却下 puts it back (the table, its rows
/// and cells as they were), 承諾 keeps the change, with no change left either way; one undo each.
fn issue396_s4_tracked_table_format() {
    let original = texts(&Scenario::open(FILE).document());
    for (name, change) in table_changes() {
        let mut s = recording_in("P3");
        let before = table_format(&s.document());
        change(&mut s);
        let doc = s.document();
        let after = table_format(&doc);
        assert_ne!(after, before, "{name}: changed");
        let r = table(&doc).unwrap().format_revision.clone().unwrap_or_else(|| panic!("{name}: recorded"));
        assert_eq!(*r.before, before, "{name}: keeps the formatting before");
        assert!(!r.author.is_empty() && !r.date.is_empty(), "{name}: author and date");
        assert_eq!(texts(&doc), original, "{name}: the text as it was");
        let recorded = doc.body.clone();
        s.menu("docx.track.reject-all");
        let doc = s.document();
        assert_eq!(table_format(&doc), before, "{name}: rejected, as before");
        assert!(table(&doc).unwrap().format_revision.is_none(), "{name}: none left");
        s.key("cmd-z");
        assert_eq!(s.document().body, recorded, "{name}: undo");
        s.menu("docx.track.accept-all");
        let doc = s.document();
        assert_eq!(table_format(&doc), after, "{name}: accepted, the change");
        assert!(table(&doc).unwrap().format_revision.is_none(), "{name}: none left");
    }
}

/// T17's part for S4: the changes are saved as `w:tblPrChange`, `w:tblGridChange`, `w:trPrChange` and `w:tcPrChange` holding the formatting
/// before, each where it changed (every cell of a column made narrower); accepted and saved, none is left.
fn issue396_s4_saved_marks() {
    let mut s = recording_in("P3");
    for (_, change) in table_changes() {
        change(&mut s);
    }
    let path = s.save_as("tblprchange.docx");
    let xml = |path: &std::path::Path| {
        let bytes = std::fs::read(path).unwrap();
        let archive = ibis_formats::ibis_ooxml::zip::Archive::new(bytes.into()).unwrap();
        let entry = archive.entries().iter().find(|e| e.name == "word/document.xml").unwrap().clone();
        String::from_utf8(archive.read(&entry).unwrap()).unwrap()
    };
    let saved = xml(&path);
    // (A column's width changed changes each of its cells' widths: Word records each, `test/editing/docx-tracked-structure/s4-word.docx`; the
    // 3 cells of the first column, one of them shaded too.)
    for (tag, n) in [("<w:tblPrChange ", 1), ("<w:tblGridChange ", 1), ("<w:trPrChange ", 1), ("<w:tcPrChange ", 3)] {
        assert_eq!(saved.matches(tag).count(), n, "{tag}: {saved}");
    }
    // The formatting before: the table not centred, the cell not shaded.
    let change = saved.split("<w:tblPrChange ").nth(1).unwrap().split("</w:tblPrChange>").next().unwrap();
    assert!(!change.contains("w:val=\"center\""), "{change}");
    let cell = saved.split("<w:tcPrChange ").nth(1).unwrap().split("</w:tcPrChange>").next().unwrap();
    assert!(!cell.contains("FFCC00"), "{cell}");
    assert!(saved.contains("FFCC00"), "the shading now");
    s.menu("docx.track.accept-all");
    let path = s.save_as("tblprchange-accepted.docx");
    let accepted = xml(&path);
    for tag in ["PrChange", "tblGridChange"] {
        assert!(!accepted.contains(tag), "{tag}: {accepted}");
    }
}

const CELLS: &str = "test/editing/docx-tracked-cells-plain.docx";

/// The table's text: its rows split by ` / `, their cells by `|`.
fn grid(doc: &FlowDocument) -> String {
    let t = table(doc).unwrap();
    t.rows
        .iter()
        .map(|r| r.cells.iter().map(|c| c.blocks.iter().map(|b| if let Block::Paragraph(p) = b { p.text() } else { String::from("[table]") }).collect::<Vec<_>>().join("\n")).collect::<Vec<_>>().join("|"))
        .collect::<Vec<_>>()
        .join(" / ")
}

/// How many tracked changes the table holds: of its format, its rows, its paragraph marks and its text.
fn changes_in_table(doc: &FlowDocument) -> usize {
    let t = table(doc).unwrap();
    let mut n = usize::from(t.format_revision.is_some());
    for row in &t.rows {
        n += usize::from(row.revision.is_some());
        for p in row.cells.iter().flat_map(|c| &c.blocks).filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }) {
            n += usize::from(p.mark_revision.is_some()) + usize::from(p.format_revision.is_some()) + p.runs.iter().filter(|r| r.revision.is_some()).count();
        }
    }
    n
}

/// What Word records for an operation (T0a's list, tasks/doc/test-design/issue-396-tracked-structure-changes.md).
enum Recorded {
    /// Nothing: the operation is done, with no change recorded.
    Nothing,
    /// A change of the table's formatting; rejecting it keeps the new cells.
    Format,
    /// The text moved as tracked insertions and deletions; accepting gives the first table, rejecting the table as it was.
    Text(&'static str),
}

/// The cell operations of T0a, made at P5 (row 1, cell 1) as the user makes them, each with the row of T0a's list, what Word records and
/// the table after the operation (as it shows with every change accepted, for `Text`).
fn cell_operations() -> Vec<(usize, &'static str, &'static str, fn(&mut Scenario), Recorded, &'static str)> {
    use ibis_doc_model::TableEdit as E;
    vec![
        (1, "P5", "delete a cell, shift left", |s| s.menu("docx.table.cell-delete.shift-left"), Recorded::Nothing, "P1|P2|P3 / P4|P6 / P7|P8|P9"),
        (2, "P5", "delete a cell, shift up", |s| s.menu("docx.table.cell-delete.shift-up"), Recorded::Text("P1|P2|P3 / P4|P8|P6 / P7||P9"), "P1|P2|P3 / P4|P8P5|P6 / P7|P8|P9"),
        (3, "P5", "insert a cell, shift right", |s| s.menu("docx.table.cell-insert.shift-right"), Recorded::Format, "P1|P2|P3 / P4||P5|P6 / P7|P8|P9"),
        (5, "P5", "insert a cell, shift down", |s| s.menu("docx.table.cell-insert.shift-down"), Recorded::Text("P1|P2|P3 / P4||P6 / P7|P5|P9 / |P8|"), "P1|P2|P3 / P4|P5|P6 / P7|P5P8|P9 / |P8|"),
        (6, "P5", "merge across", |s| s.update(|e, _, cx| e.merge_right_cell(cx)), Recorded::Nothing, "P1|P2|P3 / P4|P5\nP6 / P7|P8|P9"),
        // (ibisOffice splits a cell that spans columns: P5 and P6 merged first, the changes not recorded.)
        (
            8,
            "P5",
            "split",
            |s| {
                s.menu("docx.track.record");
                s.update(|e, _, cx| e.merge_right_cell(cx));
                s.menu("docx.track.record");
                assert!(s.document().track_changes);
                s.update(|e, _, cx| e.split_cell_grid(cx));
            },
            Recorded::Nothing,
            "P1|P2|P3 / P4|P5
P6| / P7|P8|P9",
        ),
        (9, "P5", "delete a column", |s| s.update(|e, _, cx| e.edit_table(|_, _, column| E::DeleteColumn { column }, cx)), Recorded::Nothing, "P1|P3 / P4|P6 / P7|P9"),
        (10, "P5", "insert a column", |s| s.update(|e, _, cx| e.edit_table(|_, _, column| E::InsertColumn { column, right: false }, cx)), Recorded::Format, "P1||P2|P3 / P4||P5|P6 / P7||P8|P9"),
    ]
}

/// Opened with the changes recorded and the caret in the cell `text` of the 3x3 table.
fn recording_cells_in(text: &str) -> Scenario {
    let mut s = Scenario::open(CELLS);
    s.menu("docx.track.record");
    let doc = s.document();
    s.click_text(ibis_doc_model::FlowPos::new(id(&doc, text), 1));
    s
}

/// T13 (R10): each cell operation of T0a, with the changes recorded, is recorded as Word records it (T0a's row): not at all (done as it is),
/// as a change of the table's formatting (rejected, the new cells stay), or as the text moved (accepted, Word's table; rejected, the table as
/// it was). Word's row 4 (`Cells.Add`) is row 3's operation; row 7 (merge down) is below, the cell under P5 emptied first (ibisOffice merges
/// down into an empty cell only). One undo each.
fn issue396_s5_cell_changes_follow_word() {
    const ORIGINAL: &str = "P1|P2|P3 / P4|P5|P6 / P7|P8|P9";
    for (row, at, name, operation, recorded, after) in cell_operations() {
        let name = format!("T0a row {row} ({name})");
        let mut s = recording_cells_in(at);
        assert_eq!(grid(&s.document()), ORIGINAL);
        operation(&mut s);
        let doc = s.document();
        let made = grid(&doc);
        assert_ne!(made, ORIGINAL, "{name}: done");
        if !after.is_empty() {
            assert_eq!(made, after, "{name}: the table");
        }
        let done = doc.body.clone();
        match recorded {
            Recorded::Nothing => {
                assert_eq!(changes_in_table(&doc), 0, "{name}: nothing recorded, as Word");
                continue;
            }
            Recorded::Format => {
                let t = table(&doc).unwrap();
                assert!(t.format_revision.is_some(), "{name}: a change of the table's formatting");
                assert_eq!(changes_in_table(&doc), 1, "{name}: that alone");
                s.menu("docx.track.reject-all");
                assert_eq!(grid(&s.document()), made, "{name}: rejected, the new cells stay (as Word)");
                assert_eq!(changes_in_table(&s.document()), 0, "{name}: rejected, none left");
                s.key("cmd-z");
                assert_eq!(s.document().body, done, "{name}: undo");
                s.menu("docx.track.accept-all");
                assert_eq!(grid(&s.document()), made, "{name}: accepted");
            }
            Recorded::Text(accepted) => {
                assert!(table(&doc).unwrap().format_revision.is_none(), "{name}: no change of formatting");
                assert!(doc.body.iter().all(|b| !matches!(b, Block::Table(t) if t.rows.iter().flat_map(|r| &r.cells).any(|c| c.blocks.is_empty()))), "{name}: no cell without a paragraph");
                s.menu("docx.track.reject-all");
                assert_eq!(grid(&s.document()), ORIGINAL, "{name}: rejected, as it was");
                assert_eq!(changes_in_table(&s.document()), 0, "{name}: rejected, none left");
                s.key("cmd-z");
                assert_eq!(s.document().body, done, "{name}: undo");
                s.menu("docx.track.accept-all");
                assert_eq!(grid(&s.document()), accepted, "{name}: accepted, Word's table");
                assert_eq!(changes_in_table(&s.document()), 0, "{name}: accepted, none left");
            }
        }
        s.key("cmd-z");
        assert_eq!(s.document().body, done, "{name}: undo of the accepting");
    }
    // T0a row 7: merged down (P5 with the cell below it, emptied before recording), nothing recorded.
    let mut s = Scenario::open(CELLS);
    let doc = s.document();
    s.click_text(ibis_doc_model::FlowPos::new(id(&doc, "P8"), 2));
    s.key("backspace");
    s.key("backspace");
    s.menu("docx.track.record");
    let doc = s.document();
    s.click_text(ibis_doc_model::FlowPos::new(id(&doc, "P5"), 1));
    s.update(|e, _, cx| e.merge_below_cell(cx));
    let doc = s.document();
    assert!(table(&doc).unwrap().rows[1].cells[1].merge != ibis_doc_model::flow::VerticalMerge::None, "T0a row 7: merged down");
    assert_eq!(changes_in_table(&doc), 0, "T0a row 7: nothing recorded, as Word");
}

/// T17's part for S5: the text moved by a cell deleted shifting up, saved, is `w:ins` and `w:del` in the cells (no `w:cellDel`, as Word),
/// and read back with the same changes; a column inserted is a `w:tblGridChange`.
fn issue396_s5_saved_and_read_back() {
    let xml = |path: &std::path::Path| {
        let bytes = std::fs::read(path).unwrap();
        let archive = ibis_formats::ibis_ooxml::zip::Archive::new(bytes.into()).unwrap();
        let entry = archive.entries().iter().find(|e| e.name == "word/document.xml").unwrap().clone();
        String::from_utf8(archive.read(&entry).unwrap()).unwrap()
    };
    let mut s = recording_cells_in("P5");
    s.menu("docx.table.cell-delete.shift-up");
    let made = s.document();
    let path = s.save_as("cell-shift-up.docx");
    let saved = xml(&path);
    for tag in ["cellDel", "cellIns", "cellMerge"] {
        assert!(!saved.contains(tag), "{tag}: {saved}");
    }
    assert_eq!(saved.matches("<w:ins ").count(), 1, "P8 inserted in P5's cell: {saved}");
    assert_eq!(saved.matches("<w:del ").count(), 2, "P5 and P8 deleted: {saved}");
    let back = s.reopen();
    let back = back.flow.as_ref().unwrap();
    assert_eq!(grid(back), grid(&made), "read back");
    assert_eq!(changes_in_table(back), changes_in_table(&made), "the same changes");

    drop(s);
    let mut s = recording_cells_in("P5");
    s.update(|e, _, cx| e.edit_table(|_, _, column| ibis_doc_model::TableEdit::InsertColumn { column, right: false }, cx));
    let saved = xml(&s.save_as("column-inserted.docx"));
    assert_eq!(saved.matches("<w:tblGridChange ").count(), 1, "{saved}");
}
