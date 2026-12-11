// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #388 (design: `tasks/doc/test-design/issue-388.md`): switching 禁則処理 (標準・厳密, the lists) did not set the lines again until
//! the paragraph was edited: the laid-out blocks were kept by a key without the settings. And a new document is 標準, as Word's is.
//!
//! The lines of the document are compared by where each starts (the paragraph and the place in it, `Item::Line`), in the body, the table's cell,
//! the header and the footnote. Right after a switch (no edit) they are the lines of the same document laid out afresh (its laid-out blocks
//! forgotten) and of the document saved and opened again. The test documents: `scripts/test-data/make-issue388-kinsoku.py` (厳密).

use crate::ext::*;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue388_t1_switching_to_normal_relays_at_once", t1 as fn()),
        ("docx::issue388_t2_switching_to_strict_relays_at_once", t2),
        ("docx::issue388_t3_panel_preset", t3),
        ("docx::issue388_t4_custom_lists_relay", t4),
        ("docx::issue388_t5_reset_to_standard", t5),
        ("docx::issue388_t6_command_search", t6),
        ("docx::issue388_t7_every_part_of_the_document", t7),
        ("docx::issue388_t8_relaid_equals_reopened", t8),
        ("docx::issue388_t9_with_the_character_grid", t9),
        ("docx::issue388_t10_caret_and_marked_text_survive", t10),
        ("docx::issue388_t11_undo_redo_relays", t11),
        ("docx::issue388_t12_undo_custom_lists", t12),
        ("docx::issue388_t13_paragraph_kinsoku_toggle", t13),
        ("docx::issue388_t15_cached_layout_equals_fresh_layout_for_every_setting", t15),
        ("docx::issue388_t16_new_document_is_standard", t16),
        ("docx::issue388_t18_existing_documents_keep_their_setting", t18),
        ("docx::issue388_t19_preset_lists_match_word", t19),
        ("docx::issue388_t20_menu_and_panel_show_the_mode", t20),
    ]
}

const PROBE: &str = "test/editing/issue388-kinsoku-probe.docx";
const PROBE_GRID: &str = "test/editing/issue388-kinsoku-probe-grid.docx";

/// Where each line of the pages starts: (page, the paragraph, the place in it), in the order laid out (the body, then the header and the notes).
fn line_starts(s: &mut Scenario) -> Vec<(usize, u32, usize)> {
    let pages = s.with(|e, _| super::flow_layout::pages(e.flow().expect("a document"), &e.resources));
    pages
        .pages
        .iter()
        .enumerate()
        .flat_map(|(n, p)| {
            p.items.iter().filter_map(move |i| match i {
                super::flow_layout::Item::Line { para, stops, .. } => Some((n, *para, stops.first().map_or(0, |s| s.0))),
                _ => None,
            })
        })
        .collect()
}

/// The lines of the document laid out afresh: what the layout kept of it forgotten first.
fn fresh_starts(s: &mut Scenario) -> Vec<(usize, u32, usize)> {
    s.with(|e, _| super::flow_layout::forget_document(e.presentation()));
    line_starts(s)
}

/// The lines right after a switch are the fresh ones (and the switch changed some line of the probe, else it tests nothing).
fn relaid(s: &mut Scenario, before: &[(usize, u32, usize)], what: &str) -> Vec<(usize, u32, usize)> {
    s.settle();
    let now = line_starts(s);
    let fresh = fresh_starts(s);
    assert_ne!(fresh.as_slice(), before, "{what}: the probe's lines differ between the settings");
    assert_eq!(now, fresh, "{what}: the lines right after the switch are the lines laid out afresh");
    now
}

fn strict(s: &mut Scenario) -> bool {
    s.with(|e, _| e.strict_kinsoku())
}

/// T1: 厳密 → 標準 by 書式 > 禁則処理の方式 > 標準.
fn t1() {
    let mut s = Scenario::open(PROBE);
    assert!(strict(&mut s), "the probe is 厳密");
    let before = line_starts(&mut s);
    s.menu("docx.kinsoku.mode.normal");
    assert!(!strict(&mut s));
    relaid(&mut s, &before, "厳密 → 標準");
    same_as_word(&mut s, "issue388-kinsoku-probe", 0);
}

/// T2: 標準 → 厳密 by the same menu.
fn t2() {
    let mut s = Scenario::open(PROBE);
    s.menu("docx.kinsoku.mode.normal");
    s.settle();
    // What the switch to 標準 gave, laid out afresh (T1 tests that it is the same).
    let normal = fresh_starts(&mut s);
    s.menu("docx.kinsoku.mode.strict");
    assert!(strict(&mut s));
    relaid(&mut s, &normal, "標準 → 厳密");
    same_as_word(&mut s, "issue388-kinsoku-probe", 1);
}

/// T3: the panel's preset (標準), then 適用.
fn t3() {
    let mut s = Scenario::open(PROBE);
    let before = line_starts(&mut s);
    s.update(|e, w, cx| e.open_kinsoku_panel(w, cx));
    s.update(|e, w, cx| e.select_normal_kinsoku_panel(w, cx));
    s.update(|e, w, cx| e.apply_kinsoku_panel(w, cx));
    assert!(!strict(&mut s));
    relaid(&mut s, &before, "the panel's 標準");
}

/// T4: the panel's lists: ャ and ー taken out of the strict list (ユーザー設定), then 適用.
fn t4() {
    let mut s = Scenario::open(PROBE);
    let before = line_starts(&mut s);
    let start: String = super::flow_layout::STRICT_NO_LINE_START.chars().filter(|c| !"ャー".contains(*c)).collect();
    s.update(|e, w, cx| e.open_kinsoku_panel(w, cx));
    let typed = start.clone();
    s.update(move |e, w, cx| {
        let p = e.doc_state().and_then(|s| s.helper.kinsoku.as_ref()).expect("the panel").start.clone();
        p.update(cx, |i, cx| i.set_value(&typed, w, cx));
    });
    s.update(|e, w, cx| e.apply_kinsoku_panel(w, cx));
    assert_eq!(s.with(|e, _| e.flow().and_then(|d| d.no_line_start.clone())), Some(start));
    relaid(&mut s, &before, "the panel's lists");
    same_as_word(&mut s, "issue388-kinsoku-probe", 2);
}

/// T5: the panel's 標準に戻す, then 適用: 標準 (and its lists).
fn t5() {
    let mut s = Scenario::open(PROBE);
    let before = line_starts(&mut s);
    s.update(|e, w, cx| e.open_kinsoku_panel(w, cx));
    s.update(|e, w, cx| e.reset_kinsoku_panel(w, cx));
    s.update(|e, w, cx| e.apply_kinsoku_panel(w, cx));
    assert!(!strict(&mut s), "標準に戻す is 標準");
    assert_eq!(s.with(|e, _| e.flow().map(|d| (d.no_line_start.clone(), d.no_line_end.clone()))), Some((None, None)), "the standard lists");
    relaid(&mut s, &before, "標準に戻す");
}

/// T7: the cell's, the header's and the footnote's lines are set again too (each of them has a line that starts elsewhere after the switch).
fn t7() {
    let mut s = Scenario::open(PROBE);
    let parts = |s: &mut Scenario| {
        let pages = s.with(|e, _| super::flow_layout::pages(e.flow().expect("a document"), &e.resources));
        let first = &pages.pages[0];
        // The header's and the notes' lines are after the body's items.
        let rest: Vec<_> = first.items[first.body_items_count..]
            .iter()
            .filter_map(|i| match i {
                super::flow_layout::Item::Line { para, stops, .. } => Some((*para, stops.first().map_or(0, |s| s.0))),
                _ => None,
            })
            .collect();
        rest
    };
    let before = parts(&mut s);
    assert!(!before.is_empty(), "the header's and the note's lines");
    s.menu("docx.kinsoku.mode.normal");
    s.settle();
    let now = parts(&mut s);
    s.with(|e, _| super::flow_layout::forget_document(e.presentation()));
    let fresh = parts(&mut s);
    assert_eq!(now, fresh, "the header's and the notes' lines right after the switch are the fresh ones");
    // And the whole document (the cell's lines are in the body).
    let all_now = line_starts(&mut s);
    assert_eq!(all_now, fresh_starts(&mut s));
}

/// T8: switched and saved, the document opened again has the lines the switch gave.
fn t8() {
    let mut s = Scenario::open(PROBE);
    s.menu("docx.kinsoku.mode.normal");
    s.settle();
    let switched = line_starts(&mut s);
    s.save_as("switched.docx");
    s.reload_saved();
    assert!(!strict(&mut s), "saved as 標準");
    assert_eq!(line_starts(&mut s), switched, "the lines of the saved document");
}

/// T9: the grid of lines and characters.
fn t9() {
    let mut s = Scenario::open(PROBE_GRID);
    let before = line_starts(&mut s);
    s.menu("docx.kinsoku.mode.normal");
    let normal = relaid(&mut s, &before, "厳密 → 標準 on the grid");
    same_as_word(&mut s, "issue388-kinsoku-probe-grid", 0);
    s.menu("docx.kinsoku.mode.strict");
    relaid(&mut s, &normal, "標準 → 厳密 on the grid");
    same_as_word(&mut s, "issue388-kinsoku-probe-grid", 1);
}

/// T11: undo and redo bring the mode, the menu's check and the lines back and forth.
fn t11() {
    let mut s = Scenario::open(PROBE);
    let strict_lines = line_starts(&mut s);
    s.menu("docx.kinsoku.mode.normal");
    let normal_lines = relaid(&mut s, &strict_lines, "厳密 → 標準");
    s.key("cmd-z");
    s.settle();
    assert!(strict(&mut s), "undone: 厳密");
    assert_eq!(s.menu_state("docx.kinsoku.mode.strict").map(|(_, c)| c), Some(true), "the menu's check is 厳密");
    assert_eq!(line_starts(&mut s), strict_lines, "undone: the lines of 厳密");
    s.key("cmd-shift-z");
    s.settle();
    assert!(!strict(&mut s), "redone: 標準");
    assert_eq!(s.menu_state("docx.kinsoku.mode.normal").map(|(_, c)| c), Some(true), "the menu's check is 標準");
    assert_eq!(line_starts(&mut s), normal_lines, "redone: the lines of 標準");
}

/// T12: undo after the panel's lists: the lists and the lines come back.
fn t12() {
    let mut s = Scenario::open(PROBE);
    let before = line_starts(&mut s);
    let start: String = super::flow_layout::STRICT_NO_LINE_START.chars().filter(|c| !"ャー".contains(*c)).collect();
    s.update(move |e, _, cx| e.set_kinsoku_lists(Some(start), None, cx));
    relaid(&mut s, &before, "the lists");
    s.key("cmd-z");
    s.settle();
    assert_eq!(s.with(|e, _| e.flow().and_then(|d| d.no_line_start.clone())), None, "undone: the strict list");
    assert_eq!(line_starts(&mut s), before, "undone: the lines of 厳密");
}

/// T16: a new document is 標準: the mode, the menu's check and the panel's preset.
fn t16() {
    // As スタートの新しい文書・Ctrl+N・ファイル > 新規 make it (`BaseEditor::new_file`: the blank file of ibis_formats).
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Document, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.flow().is_some()), "the new document is in this window");
    assert!(!strict(&mut s), "a new document is 標準");
    assert_eq!(s.menu_state("docx.kinsoku.mode.normal").map(|(_, c)| c), Some(true), "the menu's check is 標準");
    assert_eq!(s.menu_state("docx.kinsoku.mode.strict").map(|(_, c)| c), Some(false));
    s.update(|e, w, cx| e.open_kinsoku_panel(w, cx));
    assert_eq!(s.with(|e, _| e.doc_state().and_then(|s| s.helper.kinsoku.as_ref()).map(|p| p.strict)), Some(false), "the panel's preset is 標準");
    assert_eq!(s.with(|e, _| e.kinsoku_lists()).0, super::flow_layout::NORMAL_NO_LINE_START, "the standard list");
}

/// T18: a document that says 厳密 is 厳密, one that does not is 標準, one with its own lists keeps them; each kept when saved.
fn t18() {
    for (path, want_strict) in [(PROBE, true), ("test/editing/docx-report.docx", false)] {
        let mut s = Scenario::open(path);
        assert_eq!(strict(&mut s), want_strict, "{path}");
        s.save_as("kept.docx");
        s.reload_saved();
        assert_eq!(strict(&mut s), want_strict, "{path} saved");
    }
    let mut s = Scenario::open(PROBE);
    s.update(|e, _, cx| e.set_kinsoku_lists(Some("ャー".to_string()), Some("（".to_string()), cx));
    s.save_as("lists.docx");
    s.reload_saved();
    assert_eq!(s.with(|e, _| e.flow().map(|d| (d.no_line_start.clone(), d.no_line_end.clone()))), Some((Some("ャー".to_string()), Some("（".to_string()))), "the document's lists");
}

/// Runs the item `id` of the command search (as choosing it in the list does).
fn search_and_run(s: &mut Scenario, id: &str) {
    let handler = s
        .with(|e, _| e.command_search_items().into_iter().find(|i| i.id == id).and_then(|i| i.handler.clone()))
        .unwrap_or_else(|| panic!("the command search has {id}"));
    s.update(move |e, w, cx| handler(e, w, cx));
}

/// T6: the command search's 標準 and 厳密, and its 禁則文字の設定… (the panel).
fn t6() {
    let mut s = Scenario::open(PROBE);
    let before = line_starts(&mut s);
    search_and_run(&mut s, "docx.kinsoku.mode.normal");
    assert!(!strict(&mut s));
    let normal = relaid(&mut s, &before, "the command search's 標準");
    search_and_run(&mut s, "docx.kinsoku.mode.strict");
    assert!(strict(&mut s));
    relaid(&mut s, &normal, "the command search's 厳密");
    search_and_run(&mut s, "docx.kinsoku.menu");
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.helper.kinsoku.is_some())), "the command search opens the panel");
}

/// T10: with the caret in a paragraph and text being composed there, the switch keeps the caret after the same character and the composing
/// text, laid out with the new lines.
fn t10() {
    use super::scenarios::DocSteps as _;
    let mut s = Scenario::open(PROBE);
    let (id, text) = s.paragraph(5);
    let at = ibis_doc_model::FlowPos::new(id, text.chars().count() / 2);
    s.update(move |e, _, cx| e.set_caret(at, false, cx));
    let caret = |s: &mut Scenario| s.with(|e, _| e.doc_state().and_then(|d| d.caret)).expect("a caret");
    s.update(|e, w, cx| e.doc_replace_and_mark_text_in_range(None, "かな", None, w, cx));
    s.settle();
    let composing = caret(&mut s);
    s.menu("docx.kinsoku.mode.normal");
    s.settle();
    assert_eq!(caret(&mut s), composing, "the caret is after the same character");
    assert!(s.with(|e, _| e.resources.ime_marked.is_some()), "the text is still being composed");
    let now = line_starts(&mut s);
    assert_eq!(now, fresh_starts(&mut s), "the lines with the composing text are the fresh ones");
    s.update(|e, w, cx| e.doc_replace_text_in_range(None, "かな", w, cx));
    s.settle();
    assert!(s.paragraph(5).1.contains("かな"), "committed once");
}

/// T13: 段落 > 禁則処理を行う off and on: the paragraph's lines are set again at once (the paragraph is in the key).
fn t13() {
    use super::scenarios::DocSteps as _;
    let mut s = Scenario::open(PROBE);
    let before = line_starts(&mut s);
    let (id, _) = s.paragraph(3);
    s.update(move |e, _, cx| e.set_caret(ibis_doc_model::FlowPos::new(id, 1), false, cx));
    s.menu("docx.paragraph.kinsoku");
    s.settle();
    let off = line_starts(&mut s);
    assert_eq!(off, fresh_starts(&mut s), "off: the fresh lines");
    s.menu("docx.paragraph.kinsoku");
    s.settle();
    let on = line_starts(&mut s);
    assert_eq!(on, fresh_starts(&mut s), "on: the fresh lines");
    assert_eq!(on, before, "on again: the lines of before");
}

/// T15: every command that changes a setting of the document the layout reads (the 禁則処理's mode and lists, the field codes) and each
/// document value of 禁則処理, run one by one: the lines kept by the layout are the fresh ones. (T14 tests that every setting is in the key.)
fn t15() {
    use ibis_doc_model::FlowCommand;
    let strict_without: String = super::flow_layout::STRICT_NO_LINE_START.chars().filter(|c| !"ャー".contains(*c)).collect();
    let commands: Vec<(&str, Vec<FlowCommand>)> = vec![
        ("SetStrictFirstAndLastChars(false)", vec![FlowCommand::SetStrictFirstAndLastChars(false)]),
        ("SetStrictFirstAndLastChars(true)", vec![FlowCommand::SetStrictFirstAndLastChars(true)]),
        ("SetKinsokuLists(start)", vec![FlowCommand::SetKinsokuLists { start: Some(strict_without), end: None }]),
        ("SetKinsokuLists(end)", vec![FlowCommand::SetKinsokuLists { start: None, end: Some("（".to_string()) }]),
        ("SetKinsokuLists(none)", vec![FlowCommand::SetKinsokuLists { start: None, end: None }]),
        ("SetShowFieldCodes(true)", vec![FlowCommand::SetShowFieldCodes(true)]),
        ("SetShowFieldCodes(false)", vec![FlowCommand::SetShowFieldCodes(false)]),
    ];
    let mut s = Scenario::open(PROBE);
    line_starts(&mut s);
    for (what, command) in commands {
        s.update(move |e, _, cx| e.run_flow(command, cx));
        s.settle();
        let now = line_starts(&mut s);
        assert_eq!(now, fresh_starts(&mut s), "{what}");
    }
    for (what, strict) in [("STRICT_KINSOKU false", false), ("STRICT_KINSOKU true", true)] {
        s.update(move |e, _, cx| crate::document_values::STRICT_KINSOKU.set(e, strict, cx));
        s.settle();
        let now = line_starts(&mut s);
        assert_eq!(now, fresh_starts(&mut s), "{what}");
    }
    for (what, strict) in [("APPLY_KINSOKU_PRESET 標準", false), ("APPLY_KINSOKU_PRESET 厳密", true)] {
        s.update(move |e, _, cx| crate::document_values::APPLY_KINSOKU_PRESET.run(e, strict, cx));
        s.settle();
        let now = line_starts(&mut s);
        assert_eq!(now, fresh_starts(&mut s), "{what}");
    }
    s.update(|e, _, cx| crate::document_values::KINSOKU_LISTS.run(e, (Some("ャ".to_string()), None), cx));
    s.settle();
    let now = line_starts(&mut s);
    assert_eq!(now, fresh_starts(&mut s), "KINSOKU_LISTS");
}

/// T20: the menu shows the mode by the i18n keys' text, checked as the document is, and both items stay whatever the mode; the panel's
/// preset says 標準 or 厳密.
fn t20() {
    let mut s = Scenario::open(PROBE);
    let label = |s: &mut Scenario, id: &'static str| s.with(move |e, _| e.menus().find_mut(id).map(|i| i.label.to_string())).unwrap_or_default();
    for (strict_now, normal_checked) in [(true, false), (false, true)] {
        if !strict_now {
            s.menu("docx.kinsoku.mode.normal");
        }
        for (id, checked) in [("docx.kinsoku.mode.normal", normal_checked), ("docx.kinsoku.mode.strict", !normal_checked)] {
            assert_eq!(label(&mut s, id), crate::shell::i18n::text(id).to_string(), "{id} shows its text");
            assert_eq!(s.menu_state(id), Some((true, checked)), "{id}");
        }
        s.update(|e, w, cx| e.open_kinsoku_panel(w, cx));
        assert_eq!(s.with(|e, _| e.doc_state().and_then(|d| d.helper.kinsoku.as_ref()).map(|p| p.strict)), Some(strict_now), "the panel's preset");
        s.update(|e, w, cx| e.close_kinsoku_panel(w, cx));
    }
}

/// The length of the probe's paragraph (characters): Word reports the end-of-cell mark as the start of a line of its own after it, which is no line.
const PROBE_TEXT_LEN: usize = 99;

/// Where the lines of the body's paragraphs (the 21 and the cell's) start, in Word 365 with `level` (0 標準, 1 厳密, 2 ユーザー設定: the strict list
/// without ャ and ー): `test/editing/issue388-word-lines.tsv` (`scripts/corpus/issue388_word_kinsoku_win.ps1`).
fn word_lines(probe: &str, level: u32) -> Vec<Vec<usize>> {
    let tsv = std::fs::read_to_string(crate::shell::scenario::repo_root().join("test/editing/issue388-word-lines.tsv")).expect("Word's lines");
    tsv.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let cols: Vec<_> = l.split('\t').collect();
            (cols.len() == 4 && cols[0] == probe && cols[1] == level.to_string()).then(|| cols[3].split(',').filter_map(|n| n.parse().ok()).filter(|&n| n < PROBE_TEXT_LEN).collect())
        })
        .collect()
}

/// The lines of the body's paragraphs here, in the same order (the 21 and the cell's).
fn body_lines(s: &mut Scenario) -> Vec<Vec<usize>> {
    let pages = s.with(|e, _| super::flow_layout::pages(e.flow().expect("a document"), &e.resources));
    // The body's paragraphs and the cell's (not the notes', the headers' or the text box's).
    let ids: Vec<u32> = s.with(|e, _| {
        e.flow().expect("a document").body.iter().flat_map(|b| match b {
            ibis_doc_model::Block::Paragraph(p) => vec![p.id],
            ibis_doc_model::Block::Table(t) => t.rows.iter().flat_map(|r| r.cells.iter()).flat_map(|c| c.blocks.iter()).filter_map(|b| match b {
                ibis_doc_model::Block::Paragraph(p) => Some(p.id),
                _ => None,
            }).collect(),
        }).collect()
    });
    let mut out: Vec<(u32, Vec<usize>)> = Vec::new();
    for page in &pages.pages {
        for item in &page.items[..page.body_items_count] {
            if let super::flow_layout::Item::Line { para, stops, .. } = item
                && ids.contains(para)
            {
                let at = stops.first().map_or(0, |s| s.0);
                match out.iter_mut().find(|(p, _)| p == para) {
                    Some((_, starts)) => starts.push(at),
                    None => out.push((*para, vec![at])),
                }
            }
        }
    }
    out.into_iter().map(|(_, starts)| starts).take(22).collect()
}

/// The lines of the body are Word's with the same setting (paragraph by paragraph).
fn same_as_word(s: &mut Scenario, probe: &str, level: u32) {
    let word = word_lines(probe, level);
    assert_eq!(word.len(), 22, "Word's lines of {probe} {level}");
    let here = body_lines(s);
    let differ: Vec<_> = (0..22).filter(|&i| here.get(i) != word.get(i)).map(|i| format!("paragraph {i}: here {:?}, Word {:?}", here.get(i), word[i])).collect();
    assert!(differ.is_empty(), "{probe} level {level}: the lines differ from Word's:\n{}", differ.join("\n"));
}

/// T19: the lists of 標準 and 厳密 are Word's (Word 365 16.0.20625's `NoLineBreakBefore`/`After` with `FarEastLineBreakLevel` 0 and 1, read by
/// `scripts/corpus/issue388_word_kinsoku_win.ps1`; the code points as it wrote them).
fn t19() {
    let hex = |s: &str| s.chars().map(|c| format!("{:04X}", c as u32)).collect::<Vec<_>>().join(" ");
    assert_eq!(hex(super::flow_layout::NORMAL_NO_LINE_START), "0021 0025 0029 002C 002E 003A 003B 003F 005D 007D 00A2 00B0 2019 201D 2030 2032 2033 2103 3001 3002 3005 3009 300B 300D 300F 3011 3015 309B 309C 309D 309E 30FB 30FD 30FE FF01 FF05 FF09 FF0C FF0E FF1A FF1B FF1F FF3D FF5D FF61 FF63 FF64 FF65 FF9E FF9F FFE0");
    assert_eq!(hex(super::flow_layout::STRICT_NO_LINE_START), "0021 0025 0029 002C 002E 003A 003B 003F 005D 007D 00A2 00B0 2019 201D 2030 2032 2033 2103 3001 3002 3005 3009 300B 300D 300F 3011 3015 3041 3043 3045 3047 3049 3063 3083 3085 3087 308E 309B 309C 309D 309E 30A1 30A3 30A5 30A7 30A9 30C3 30E3 30E5 30E7 30EE 30F5 30F6 30FB 30FC 30FD 30FE FF01 FF05 FF09 FF0C FF0E FF1A FF1B FF1F FF3D FF5D FF61 FF63 FF64 FF65 FF67 FF68 FF69 FF6A FF6B FF6C FF6D FF6E FF6F FF70 FF9E FF9F FFE0");
    assert_eq!(hex(super::flow_layout::NO_LINE_END), "0024 0028 005B 005C 007B 00A3 00A5 2018 201C 3008 300A 300C 300E 3010 3014 FF04 FF08 FF3B FF5B FF62 FFE1 FFE5");
}
