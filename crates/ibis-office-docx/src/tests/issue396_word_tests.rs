// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #396 against Word (tasks/doc/test-design/issue-396-tracked-structure-changes.md, T6, T11 and T18). The documents Word
//! recorded the changes in (`test/editing/docx-tracked-structure/<stage>-word.docx`, `scripts/issue396/t0b_word.ps1`; S1's is #393's
//! `test/editing/docx-tracked-table-rows.docx`), and what Word shows of each as it is, after Accept All and after Reject All
//! (`word-state.tsv` there, `scripts/issue396/word_state.ps1`: Word's windowless PDF export hangs on a development PC since 2026-12-08, so
//! the answers are read from Word's model, not its PDFs).

use std::collections::BTreeMap;

use ibis_doc_model::{Block, FlowAlign, FlowDocument};

use super::scenarios::DocSteps as _;
use crate::ext::*;
use crate::shell::scenario::{Scenario, repo_root};

const DIR: &str = "test/editing/docx-tracked-structure";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue396_word_recorded_files_accept_and_reject_as_word", issue396_word_recorded_files_accept_and_reject_as_word),
        ("docx::issue396_word_recorded_paragraph_format_saved_as_it_was", issue396_word_recorded_paragraph_format_saved_as_it_was),
        ("docx::issue396_t18_recorded_as_word_records", issue396_t18_recorded_as_word_records),
    ]
}

/// What Word shows of `file` in `state` (`shown`, `accept`, `reject`): its keys and values (`word-state.tsv`).
fn word(file: &str, state: &str) -> BTreeMap<String, String> {
    let tsv = ibis_doc_model::test_fixture::require("editing/docx-tracked-structure/word-state.tsv");
    let text = std::fs::read_to_string(tsv).expect("Word's answers");
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() == 4 && f[0] == file && f[1] == state).then(|| (f[2].to_string(), f[3].to_string()))
        })
        .collect()
}

/// Points, as Word gives them (to 2 places, no trailing zeros).
fn pt(emu: i64) -> String {
    let v = (emu as f64 / 12_700.0 * 100.0).round() / 100.0;
    format!("{v}")
}

/// The keys `scripts/issue396/word_state.ps1` writes, of the document ibisOffice holds: the paragraphs outside the tables (text,
/// alignment, built-in style, left and first line indents), the tables (rows, alignment, each cell's width and shading) and the page.
fn view(doc: &FlowDocument) -> BTreeMap<String, String> {
    let mut v = BTreeMap::new();
    let style = |id: Option<&String>| -> i32 {
        let name = id.and_then(|id| doc.styles.styles.get(id)).map(|s| s.name.to_lowercase());
        match name.as_deref() {
            None | Some("normal") => -1,
            Some(n) => n.strip_prefix("heading ").and_then(|k| k.parse::<i32>().ok()).map_or(0, |k| -(k + 1)),
        }
    };
    let (mut p, mut t) = (0, 0);
    v.insert("tables".into(), doc.body.iter().filter(|b| matches!(b, Block::Table(_))).count().to_string());
    for b in &doc.body {
        match b {
            Block::Paragraph(para) => {
                p += 1;
                let align = match para.align {
                    FlowAlign::Left => 0,
                    FlowAlign::Center => 1,
                    FlowAlign::Right => 2,
                    FlowAlign::Justify => 3,
                    FlowAlign::Distribute => 4,
                };
                v.insert(format!("p{p}.text"), para.text());
                v.insert(format!("p{p}.align"), align.to_string());
                v.insert(format!("p{p}.style"), style(para.style.as_ref()).to_string());
                v.insert(format!("p{p}.left"), pt(para.left));
                v.insert(format!("p{p}.first"), pt(para.first_line));
            }
            Block::Table(table) => {
                t += 1;
                v.insert(format!("t{t}.rows"), table.rows.len().to_string());
                let align = match table.align {
                    FlowAlign::Center => 1,
                    FlowAlign::Right => 2,
                    _ => 0,
                };
                v.insert(format!("t{t}.align"), align.to_string());
                for (r, row) in table.rows.iter().enumerate() {
                    let mut column = 0;
                    for (c, cell) in row.cells.iter().enumerate() {
                        let span = cell.span.max(1) as usize;
                        let width: i64 = table.columns.iter().skip(column).take(span).sum();
                        column += span;
                        v.insert(format!("t{t}.w{}.{}", r + 1, c + 1), pt(width));
                        // Word's BackgroundPatternColor: blue, green, red from the high byte down; -16777216 for none.
                        let shading = cell.shading.map_or(-16_777_216, |s| {
                            let (r, g, b) = ((s.0 >> 16) & 0xFF, (s.0 >> 8) & 0xFF, s.0 & 0xFF);
                            ((b << 16) | (g << 8) | r) as i64
                        });
                        v.insert(format!("t{t}.shd{}.{}", r + 1, c + 1), shading.to_string());
                    }
                }
            }
        }
    }
    let page = &doc.page;
    v.insert("s1.orient".into(), u8::from(page.size.width > page.size.height).to_string());
    v.insert("s1.left".into(), pt(page.left));
    v.insert("s1.width".into(), pt(page.size.width));
    v.insert("s1.height".into(), pt(page.size.height));
    v
}

/// The differences between Word's answer and ibisOffice's view, on the keys `keep` takes.
fn differences(name: &str, answer: &BTreeMap<String, String>, got: &BTreeMap<String, String>, keep: fn(&str) -> bool) -> Vec<String> {
    assert!(!answer.is_empty(), "{name}: Word's answer");
    let keys: std::collections::BTreeSet<&String> = answer.keys().chain(got.keys()).filter(|k| k.as_str() != "revisions" && keep(k)).collect();
    keys.into_iter()
        .filter(|k| answer.get(*k) != got.get(*k))
        .map(|k| format!("{name} {k}: Word {:?}, ibisOffice {:?}", answer.get(k), got.get(k)))
        .collect()
}

/// The Word files and the keys each is checked on: S1 the tables and their rows (T6), S3 the paragraphs (T11), S4 the table's
/// formatting, S6 the page.
fn files() -> Vec<(&'static str, &'static str, fn(&str) -> bool)> {
    vec![
        ("test/editing/docx-tracked-table-rows.docx", "docx-tracked-table-rows.docx", |k| k == "tables" || k.ends_with(".rows")),
        ("test/editing/docx-tracked-structure/s3-word.docx", "s3-word.docx", |k| k.starts_with('p')),
        ("test/editing/docx-tracked-structure/s4-word.docx", "s4-word.docx", |k| k.starts_with('t')),
        ("test/editing/docx-tracked-structure/s6-word.docx", "s6-word.docx", |k| k.starts_with('s')),
    ]
}

/// T6 (R5), T11 (a) (R8) and the like for S4 and S6: each document Word recorded the changes in shows, accepted and rejected, what
/// Word shows (the tables and rows; the paragraphs' alignment, style and indents; the table's alignment, widths and shading; the page).
fn issue396_word_recorded_files_accept_and_reject_as_word() {
    let mut wrong = Vec::new();
    for (path, name, keep) in files() {
        wrong.extend(as_word_shows(path, name, keep, name));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// How many tracked changes of formatting `doc` holds: its paragraphs', its tables' and its page's.
fn format_changes(doc: &FlowDocument) -> usize {
    let paragraphs = ibis_doc_model::flow_command::all_paragraphs(doc).iter().filter(|p| p.format_revision.is_some()).count();
    let tables = doc.body.iter().filter(|b| matches!(b, Block::Table(t) if t.format_revision.is_some())).count();
    paragraphs + tables + usize::from(doc.page_revision.is_some())
}

/// The differences between what Word shows of its document `name` (as it is, accepted, rejected) and what ibisOffice shows of `path`
/// opened, then accepted, and opened again and rejected (each from the file, so that one cannot pass for the other), with no change of
/// formatting left after either; a document Word recorded formatting changes in (not S1's rows) has them read.
fn as_word_shows(path: &str, name: &str, keep: fn(&str) -> bool, label: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    for state in ["accept", "reject"] {
        let mut s = Scenario::open(path);
        if state == "accept" {
            let doc = s.document();
            wrong.extend(differences(&format!("{label} shown"), &word(name, "shown"), &view(&doc), keep));
            if format_changes(&doc) == 0 && !name.starts_with("docx-tracked-table-rows") {
                wrong.push(format!("{label}: no change of formatting read"));
            }
        }
        s.menu(if state == "accept" { "docx.track.accept-all" } else { "docx.track.reject-all" });
        let doc = s.document();
        wrong.extend(differences(&format!("{label} {state}"), &word(name, state), &view(&doc), keep));
        if format_changes(&doc) != 0 {
            wrong.push(format!("{label} {state}: {} changes of formatting left", format_changes(&doc)));
        }
    }
    wrong
}

/// The `w:pPrChange` elements of a saved document's body: their author and date and what they hold.
fn paragraph_changes(path: &std::path::Path) -> Vec<(String, String, String)> {
    let bytes = std::fs::read(path).unwrap();
    let archive = ibis_formats::ibis_ooxml::zip::Archive::new(bytes.into()).unwrap();
    let entry = archive.entries().iter().find(|e| e.name == "word/document.xml").unwrap().clone();
    let xml = String::from_utf8(archive.read(&entry).unwrap()).unwrap();
    let attr = |tag: &str, name: &str| tag.split(&format!(" w:{name}=\"")).nth(1).and_then(|r| r.split('"').next()).unwrap_or("").to_string();
    xml.split("<w:pPrChange ")
        .skip(1)
        .map(|rest| {
            let (tag, body) = rest.split_once('>').unwrap();
            let inner = body.split("</w:pPrChange>").next().unwrap().to_string();
            (attr(tag, "author"), attr(tag, "date"), inner)
        })
        .collect()
}

/// T11 (b) (R8, R15): the paragraph format changes Word recorded are saved with their author, date and the formatting before as they
/// were, with nothing edited and with a letter added.
fn issue396_word_recorded_paragraph_format_saved_as_it_was() {
    let path = format!("{DIR}/s3-word.docx");
    let original = paragraph_changes(&repo_root().join(&path));
    assert_eq!(original.len(), 3, "Word's three changes: {original:?}");
    let mut s = Scenario::open(&path);
    assert_eq!(paragraph_changes(&s.save_as("s3-saved.docx")), original, "saved with nothing edited");
    let doc = s.document();
    let p1 = ibis_doc_model::flow_command::all_paragraphs(&doc).iter().find(|p| p.text() == "P1").unwrap().id;
    s.click_text(ibis_doc_model::FlowPos::new(p1, 2));
    s.type_text("x");
    assert_eq!(paragraph_changes(&s.save_as("s3-typed.docx")), original, "saved with a letter added");
}

/// T18 (R16): ibisOffice records on the documents as they were before (`<stage>-plain.docx`) the changes Word recorded, and saves
/// them as `target/issue396-t18/<stage>-ibis.docx`, for `scripts/issue396/word_state.ps1` to show in Word (accepted and rejected) and
/// `scripts/issue396/compare_state.py` to compare with Word's own (`<stage>-word.docx`). Here: what ibisOffice shows of them, opened again, and
/// accepted and rejected, is what Word shows of its own.
fn issue396_t18_recorded_as_word_records() {
    use ibis_doc_model::TableEdit as E;
    let out = repo_root().join("target/issue396-t18");
    std::fs::create_dir_all(&out).unwrap();
    let stages: Vec<(&str, fn(&mut Scenario), fn(&str) -> bool)> = vec![
        (
            "s3",
            |s| {
                let doc = s.document();
                let id = |t: &str| ibis_doc_model::flow_command::all_paragraphs(&doc).iter().find(|p| p.text() == t).unwrap().id;
                let (p1, p2, p3) = (id("P1"), id("P2"), id("P3"));
                s.click_text(ibis_doc_model::FlowPos::new(p1, 1));
                s.update(|e, _, cx| e.set_alignment(FlowAlign::Center, cx));
                s.click_text(ibis_doc_model::FlowPos::new(p2, 1));
                s.toolbar_menu("style", "docx.style.heading1");
                s.click_text(ibis_doc_model::FlowPos::new(p3, 1));
                s.update(|e, _, cx| e.apply_para_change(ibis_doc_model::ParaChange::LeftIndent(36 * 12_700), cx));
            },
            |k| k.starts_with('p'),
        ),
        (
            "s4",
            |s| {
                let doc = s.document();
                let t1 = ibis_doc_model::flow_command::all_paragraphs(&doc).iter().find(|p| p.text() == "T1").unwrap().id;
                s.click_text(ibis_doc_model::FlowPos::new(t1, 1));
                s.update(|e, _, cx| e.edit_table(|_, _, _| E::Align(FlowAlign::Center), cx));
                s.update(|e, _, cx| e.edit_table(|_, _, _| E::ColumnWidth { column: 0, width: 100 * 12_700 }, cx));
                s.update(|e, _, cx| e.edit_table(|_, _, _| E::Shading { cells: vec![(0, 0)], color: Some(ibis_doc_model::Rgb(0xFFFF00)) }, cx));
            },
            |k| k.starts_with('t'),
        ),
        (
            "s6",
            |s| {
                s.update(|e, _, cx| {
                    e.set_page(
                        |p| {
                            p.size = ibis_doc_model::EmuSize { width: p.size.height, height: p.size.width };
                            p.left = 36 * 12_700;
                        },
                        cx,
                    )
                });
            },
            |k| k.starts_with('s'),
        ),
    ];
    let mut wrong = Vec::new();
    for (stage, change, keep) in stages {
        let mut s = Scenario::open(&format!("{DIR}/{stage}-plain.docx"));
        s.menu("docx.track.record");
        assert!(s.document().track_changes, "{stage}: recording");
        change(&mut s);
        let saved = out.join(format!("{stage}-ibis.docx"));
        s.save_as(saved.to_str().unwrap());
        drop(s);
        wrong.extend(as_word_shows(saved.to_str().unwrap(), &format!("{stage}-word.docx"), keep, &format!("{stage} recorded by ibisOffice")));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
