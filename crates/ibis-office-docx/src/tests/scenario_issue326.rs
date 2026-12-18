// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #326 (design: `tasks/doc/test-design/issue-326.md`): the six points of 原稿用紙設定.
//! `test/editing/genko-sample.docx`: three justified paragraphs in 游明朝 10.5 pt (mode 15): the 21 characters of the issue's sample (`…夏でも`), the same with `夏で？`, and a short one.

use super::scenarios::DocSteps as _;
use crate::ext::*;
use crate::flow_layout::Item;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{CellDirection, PageSetup};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue326_t1_vertical_genko_is_20_by_20", t1_vertical_is_20_by_20 as fn()),
        ("docx::issue326_t10_doc_genko_style_is_read", t10_doc_genko_is_read),
        ("docx::issue326_t2_across_genko_stays_20_by_20", t2_across_is_20_by_20),
        ("docx::issue326_t6_t7_characters_at_the_cell_boundary_as_word_sets_them", t6_t7_boundary_characters),
        ("docx::issue326_t3_counts_follow_the_setting_as_word_sets_them", t3_counts_follow_the_setting),
        ("docx::issue326_t11_a_doc_of_word_has_the_page_of_its_docx", t11_doc_has_the_page_of_its_docx),
        ("docx::issue326_t5_dialog_reopened_and_confirmed_keeps_the_setting", t5_dialog_shows_the_current_setting),
        ("docx::issue326_t14_t15_save_reopen_and_undo_redo_keep_genko", t14_t15_save_reopen_undo_redo),
        ("docx::issue326_t6_t7_word_dialog_documents_break_as_word_does", t6_t7_word_dialog_documents),
        ("docx::issue326_t3_t4_vertical_then_across_restores_the_page_and_the_short_line_is_not_spread", t4_vertical_then_across_restores_the_page),
        ("docx::issue326_t8_t9_the_size_is_fixed_in_genko_as_on_words_screen", t8_t9_size_is_fixed_in_genko),
        ("docx::issue326_t12_horizontal_genko_gap_has_no_dividers", t12_horizontal_genko_gap_has_no_dividers),
        ("docx::issue326_t12_vertical_genko_gap_has_no_dividers", t12_vertical_genko_gap_has_no_dividers),
        ("docx::issue326_genko_behind_text_and_watermark", t11_genko_behind_text_and_watermark),
        ("docx::issue326_genko_gap_respects_page_color_and_dark_page", t12_genko_gap_respects_page_color_and_dark_page),
    ]
}

const SAMPLE: &str = "test/editing/genko-sample.docx";

fn click(s: &mut Scenario, id: &str) {
    let id = id.to_string();
    let b = s.with(|e, _| *e.doc_state().unwrap().helper.page_setup.as_ref().expect("the dialog").ui.borrow().get(&id).unwrap_or_else(|| panic!("{id}")));
    s.click((f32::from(b.origin.x + b.size.width / 2.0), f32::from(b.origin.y + b.size.height / 2.0)));
}

fn page(s: &mut Scenario) -> PageSetup {
    s.with(|e, _| e.caret_page().expect("a page"))
}

/// What the layout of the first page makes of the text: the characters of each line (a column when vertical) with the distance of the first two.
fn lines(s: &mut Scenario) -> Vec<(usize, f32)> {
    let vertical = page(s).direction == CellDirection::TbRl;
    s.with(|e, _| {
        let pages = crate::flow_layout::pages(e.flow().expect("a document"), &e.resources);
        let mut rows: Vec<(f32, Vec<f32>)> = Vec::new();
        for it in &pages.pages[0].items {
            if let Item::Text { x, y, text, offsets, .. } = it {
                for (k, _) in text.chars().enumerate() {
                    let (line, along) = if vertical { (*x, *y + offsets[k]) } else { (*y, *x + offsets[k]) };
                    match rows.iter_mut().find(|r| (r.0 - line).abs() < 1.0) {
                        Some(r) => r.1.push(along),
                        None => rows.push((line, vec![along])),
                    }
                }
            }
        }
        rows.iter().map(|r| (r.1.len(), if r.1.len() > 1 { r.1[1] - r.1[0] } else { 0.0 })).collect()
    })
}

/// The dialog's first tab: 縦書き or 横書き, 原稿用紙 (マス目付き), in the order given, then OK.
fn set(s: &mut Scenario, vertical: bool, direction_first: bool) {
    s.menu("docx.page.doc-grid");
    let direction = if vertical { "direction-vertical" } else { "direction-across" };
    if direction_first {
        click(s, direction);
        click(s, "genko-grid");
    } else {
        click(s, "genko-grid");
        click(s, direction);
    }
    click(s, "apply");
    s.settle();
}

/// The text area's cells: the number of characters along a line and of lines across, from the pitches the page has.
fn cells(p: &PageSetup) -> (i64, i64) {
    let vertical = p.direction == CellDirection::TbRl;
    let (along, across) = crate::page_setup::grid_area(p.size.width, p.size.height, p.top, p.bottom, p.left, p.right, p.gutter, p.gutter_at_top, vertical);
    let base = 105 * (ibis_doc_model::EMU_PER_POINT / 10);
    (crate::page_setup::count_in(along, base + p.char_space.unwrap_or(0)), crate::page_setup::count_in(across, p.line_pitch.unwrap_or(1)))
}

/// T1 (R1a): 縦書き 20 × 20 on the paper lying across: 20 characters in a column, 20 columns, whichever of the direction and the style is chosen first (the second order made
/// 21 × 19: the pitches of the 横書き page were kept). The sample's 21 characters are a column of 20 and one more.
fn t1_vertical_is_20_by_20() {
    for direction_first in [true, false] {
        let mut s = Scenario::open(SAMPLE);
        s.size(1200.0, 1000.0);
        set(&mut s, true, direction_first);
        let p = page(&mut s);
        assert!(p.size.width > p.size.height, "縦書き lies across the paper (direction first {direction_first}): {:?}", p.size);
        assert_eq!(cells(&p), (20, 20), "direction first {direction_first}: {p:?}");
        let l = lines(&mut s);
        assert_eq!((l[0].0, l[1].0), (20, 1), "the sample is 20 characters and 1 (direction first {direction_first}): {l:?}");
        assert!((l[0].1 - 451.3 / 20.0).abs() < 0.1, "a column's characters are a cell apart (direction first {direction_first}): {l:?}");
    }
}

/// T2 (R1b): 横書き 20 × 20, the same sample in a line of 20 and one more (nothing changed).
fn t2_across_is_20_by_20() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 1000.0);
    set(&mut s, false, true);
    let p = page(&mut s);
    assert!(p.size.width < p.size.height);
    assert_eq!(cells(&p), (20, 20), "{p:?}");
    let l = lines(&mut s);
    assert_eq!((l[0].0, l[1].0), (20, 1), "{l:?}");
}

/// T4 (R2): 縦書き then 横書き: the paper stands upright again, with the counts 20 × 20 of the first 横書き; twice over. T3 (R3) too: the line of `…夏で？` that is short of its 20 cells
/// (the で and ？ went to the next line) is not spread over them: its characters are a cell apart (Word's PDF: the 20th cell is empty), across and down.
fn t4_vertical_then_across_restores_the_page() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 1000.0);
    set(&mut s, false, true);
    let first = page(&mut s);
    let first_lines = lines(&mut s);
    assert!((first_lines[2].1 - 425.3 / 20.0).abs() < 0.1, "T3 across: the line of 19 is not spread: {first_lines:?}");
    assert_eq!(first_lines[2].0, 19);
    for round in 0..2 {
        set(&mut s, true, true);
        let v = page(&mut s);
        assert!(v.size.width > v.size.height, "round {round}");
        let l = lines(&mut s);
        assert_eq!(l[2].0, 19, "T3 down: {l:?}");
        assert!((l[2].1 - 451.3 / 20.0).abs() < 0.1, "T3 down: the column of 19 is not spread: {l:?}");
        set(&mut s, false, false);
        let p = page(&mut s);
        assert_eq!((p.size, p.direction, p.top, p.bottom, p.left, p.right), (first.size, first.direction, first.top, first.bottom, first.left, first.right), "round {round}: the paper is as at first");
        assert_eq!(cells(&p), (20, 20), "round {round}: {p:?}");
        assert_eq!((p.line_pitch, p.char_space), (first.line_pitch, first.char_space), "round {round}");
        assert_eq!(lines(&mut s).iter().map(|l| l.0).collect::<Vec<_>>(), first_lines.iter().map(|l| l.0).collect::<Vec<_>>(), "round {round}");
    }
}

/// T10 (R5): a .doc saved by Word with 原稿用紙 (マス目付き, 縦書き, 20 × 20: `test/editing/genko-vertical.doc`, made by Word from this program's .docx) is read as 原稿用紙 (the style, the counts, the colour) and its page as
/// Word's (landscape, the text across the paper, 20 characters in a column); it was "原稿用紙の設定にしない" (the drawing of the header, a group named `Genko:…`, was not read).
fn t10_doc_genko_is_read() {
    let mut s = Scenario::open("test/editing/genko-vertical.doc");
    let genko = s.with(|e, _| e.flow().expect("a document").genko.clone()).expect("the 原稿用紙 of the .doc");
    assert_eq!((genko.style, genko.chars, genko.lines, genko.color, genko.paper.as_str()), (ibis_doc_model::GenkoStyle::Grid, 20, 20, ibis_doc_model::Rgb(0x009300), "A4"));
    let p = page(&mut s);
    assert!(p.size.width > p.size.height && p.direction == CellDirection::TbRl, "{p:?}");
    assert_eq!(cells(&p), (20, 20), "{p:?}");
    // The dialog shows it as the 原稿用紙 (マス目付き).
    s.menu("docx.page.doc-grid");
    assert_eq!(s.with(|e, _| e.doc_state().unwrap().helper.page_setup.as_ref().expect("the dialog").genko), Some(ibis_doc_model::GenkoStyle::Grid));
    drop(s);
    // The issue's own file (`test/github-issue/326/genko.doc`, not in the repository), when it is there: Word's headers of three shapes (Header, Footer and the paper).
    if crate::shell::scenario::fixture("test/github-issue/326/genko.doc").exists() {
        let mut s = Scenario::open("test/github-issue/326/genko.doc");
        let genko = s.with(|e, _| e.flow().expect("a document").genko.clone()).expect("the 原稿用紙 of the issue's .doc");
        assert_eq!((genko.style, genko.chars, genko.lines), (ibis_doc_model::GenkoStyle::Grid, 20, 20));
    }
}

/// T5 (R2, R9): the dialog opened again after a 縦書き 原稿用紙 was confirmed shows it (confirming it unchanged leaves the page as it was), and after 横書き the same.
fn t5_dialog_shows_the_current_setting() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 1000.0);
    for vertical in [true, false] {
        set(&mut s, vertical, true);
        let before = page(&mut s);
        s.menu("docx.page.doc-grid");
        click(&mut s, "apply");
        s.settle();
        let after = page(&mut s);
        assert_eq!((after.size, after.direction, after.top, after.bottom, after.left, after.right, after.line_pitch, after.char_space), (before.size, before.direction, before.top, before.bottom, before.left, before.right, before.line_pitch, before.char_space), "vertical {vertical}: confirming the dialog as it opened changed the page");
        assert_eq!(cells(&after), (20, 20), "vertical {vertical}");
    }
}

/// T14 (R7) and T15 (R8): 縦書き 原稿用紙, saved and opened again: the page and the 20 x 20 cells are as they were; the change undone and done again goes back and forth in one step, the round trip of
/// the direction too.
fn t14_t15_save_reopen_undo_redo() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 1000.0);
    set(&mut s, false, true);
    let across = page(&mut s);
    set(&mut s, true, true);
    let vertical = page(&mut s);
    assert!(s.with(|e, _| e.flow().is_some_and(|d| d.genko.is_some())), "原稿用紙 is set");
    // Undo: one step to the 横書き 原稿用紙, redo: the 縦書き again.
    s.menu("edit.undo");
    let undone = page(&mut s);
    assert_eq!((undone.size, undone.direction, undone.top, undone.left), (across.size, across.direction, across.top, across.left), "undo goes back to the 横書き page in one step");
    s.menu("edit.redo");
    let redone = page(&mut s);
    assert_eq!((redone.size, redone.direction, redone.top, redone.left), (vertical.size, vertical.direction, vertical.top, vertical.left), "redo");
    // Saved and read again.
    let saved = s.save_as("issue326-genko.docx");
    drop(s);
    let mut again = Scenario::open(saved.to_str().expect("a path"));
    again.size(1200.0, 1000.0);
    let p = page(&mut again);
    assert_eq!((p.size, p.direction, p.top, p.bottom, p.left, p.right, p.line_pitch, p.char_space), (vertical.size, vertical.direction, vertical.top, vertical.bottom, vertical.left, vertical.right, vertical.line_pitch, vertical.char_space), "reopened");
    assert_eq!(cells(&p), (20, 20));
    assert!(again.with(|e, _| e.flow().is_some_and(|d| d.genko.is_some())), "原稿用紙 survives the save");
}

/// T6 and T7 (R3): the characters `あのイーハトーヴォのすきとおった風、夏で` (20) and one more, or the 19 and an opening bracket, in a 原稿用紙 of 20 by 20, across and down, as Word 365 (build
/// 16.0.20625, 游明朝 10.5 pt, 2026-11-30) lays out a document made in its 原稿用紙設定 dialog (`t6_t7_word_dialog_documents` has Word's own files and the three states of 禁則処理 and ぶら下げ):
/// a closer (。 、 ） 」) after the 20th cell hangs outside the grid (one line of 21: the dialog's 句読点のぶら下げを行う is on by default); ー and ぁ stay on the line (20 and 1); an opening bracket
/// (（ 「) as the 20th stays there (one line of 20). `？` and `！` take the で before them (19 and 2) with `w:kinsoku` on and start the next line (20 and 1) with it off (the default of the dialog).
fn t6_t7_boundary_characters() {
    let cases: [(&str, &str, &[usize]); 11] = [
        ("あのイーハトーヴォのすきとおった風、夏で", "も", &[20, 1]),
        ("あのイーハトーヴォのすきとおった風、夏で", "？", &[19, 2]),
        ("あのイーハトーヴォのすきとおった風、夏で", "！", &[19, 2]),
        ("あのイーハトーヴォのすきとおった風、夏で", "。", &[21]),
        ("あのイーハトーヴォのすきとおった風、夏で", "、", &[21]),
        ("あのイーハトーヴォのすきとおった風、夏で", "）", &[21]),
        ("あのイーハトーヴォのすきとおった風、夏で", "」", &[21]),
        ("あのイーハトーヴォのすきとおった風、夏で", "ー", &[20, 1]),
        ("あのイーハトーヴォのすきとおった風、夏で", "ぁ", &[20, 1]),
        ("あのイーハトーヴォのすきとおった風、夏", "（", &[20]),
        ("あのイーハトーヴォのすきとおった風、夏", "「", &[20]),
    ];
    for vertical in [false, true] {
        for (base, last, want) in cases {
            let mut s = Scenario::open(SAMPLE);
            s.size(1200.0, 1000.0);
            set(&mut s, vertical, true);
            let (id, _) = s.paragraph(0);
            s.click_text(ibis_doc_model::FlowPos::new(id, 0));
            s.key("cmd-a");
            s.type_text(&format!("{base}{last}"));
            let l = lines(&mut s);
            let got: Vec<usize> = l.iter().map(|x| x.0).collect();
            assert_eq!(got, want, "vertical {vertical}, `{last}` after `{base}`: the characters of each line {l:?}");
        }
    }
}

/// T6 and T7 on Word's own files (`test/editing/genko-word-*.docx`, made with the dialog of Word 365 build 16.0.20625, 20 by 20, 游明朝 10.5 pt, left aligned, one paragraph for each of `。 、 ） 」 ？ ！ ー ぁ`
/// after 20 characters and `（ 「` as the 20th; the lines of the page are those of Word's PDF, 2026-11-30): the characters of each line, two lines for each paragraph. Down is not measured (the dialog's 縦
/// would not take an automated click).
fn t6_t7_word_dialog_documents() {
    // (file, the lines of the eight closers and the two openers)
    let hang = [21, 1];
    let go_with = [19, 3];
    let start = [20, 2];
    let open_stays = [20, 1];
    let open_goes = [19, 2];
    let files: [(&str, [&[usize]; 10]); 3] = [
        // 禁則処理 off, ぶら下げ on (the dialog's first state): the closers hang, nothing else moves.
        ("test/editing/genko-word-default.docx", [&hang, &hang, &hang, &hang, &start, &start, &start, &start, &open_stays, &open_stays]),
        // both on: ？ ！ take the character before them.
        ("test/editing/genko-word-k1h1.docx", [&hang, &hang, &hang, &hang, &go_with, &go_with, &start, &start, &open_goes, &open_goes]),
        // 禁則処理 on, ぶら下げ off: every closer takes the character before it.
        ("test/editing/genko-word-k0h0.docx", [&go_with, &go_with, &go_with, &go_with, &go_with, &go_with, &start, &start, &open_goes, &open_goes]),
    ];
    for (file, want) in files {
        let mut s = Scenario::open(file);
        s.size(1200.0, 1000.0);
        let got: Vec<usize> = lines(&mut s).iter().map(|x| x.0).collect();
        let want: Vec<usize> = want.iter().flat_map(|w| w.iter().copied()).collect();
        assert_eq!(got, want, "{file}: the characters of each line");
    }
}

/// T3 (R1a): the characters and lines of the 原稿用紙 set in the dialog (文字数 and 行数) are the cells, across and down: Word 365 (build 16.0.20625, 游明朝 10.5 pt, A4, COM `CharsLine` and `LinesPage`, the PDF):
/// a line of 10, 20, 25, 30 or 40 characters, the pitch of the cells (42.48, 21.24, 17.04, 14.16 and 10.56 pt) across; down the line is the same number of characters.
fn t3_counts_follow_the_setting() {
    let lines_of = lines;
    let text = "あのイーハトーヴォのすきとおった風、夏でも、うつくしい森で飾られたモリーオ市、郊外のぎらぎらひかる草の波。";
    for vertical in [false, true] {
        for (chars, lines, pitch) in [(10, 10, 42.48f32), (20, 25, 21.24), (25, 20, 17.04), (30, 30, 14.16), (40, 40, 10.56)] {
            let mut s = Scenario::open(SAMPLE);
            s.size(1200.0, 1000.0);
            s.menu("docx.page.doc-grid");
            click(&mut s, if vertical { "direction-vertical" } else { "direction-across" });
            click(&mut s, "genko-grid");
            // The fields of the dialog (文字数 and 行数) as typed.
            s.update(move |e, window, cx| {
                let p = e.doc_state().and_then(|d| d.helper.page_setup.as_ref()).expect("the dialog");
                let (c, l) = (p.chars.clone(), p.lines.clone());
                c.update(cx, |f, cx| f.set_value(chars.to_string(), window, cx));
                l.update(cx, |f, cx| f.set_value(lines.to_string(), window, cx));
            });
            click(&mut s, "apply");
            s.settle();
            let p = page(&mut s);
            assert_eq!(cells(&p), (chars, lines), "vertical {vertical}: {chars} x {lines}: {p:?}");
            let (id, _) = s.paragraph(0);
            s.click_text(ibis_doc_model::FlowPos::new(id, 0));
            s.key("cmd-a");
            s.type_text(text);
            let l = lines_of(&mut s);
            assert_eq!(l[0].0, chars as usize, "vertical {vertical}: {chars} x {lines}: a line of {chars}: {l:?}");
            // The pitch is the text area's over the count: Word's across (the A4 margins of its own, 424.8 pt wide) is compared; down the area is the 原稿用紙 page's own (the margins the dialog sets).
            if !vertical {
                assert!((l[0].1 - pitch).abs() < 0.1, "{chars} x {lines}: the cells are {pitch} pt apart (Word's PDF): {l:?}");
            }
        }
    }
}

/// T11 (R5): the .doc and the .docx Word 365 (build 16.0.20625) saved of the same 原稿用紙 grid documents (`test/editing/docgrid-*`: across 20 x 25, down 10 x 10; the document information removed) give
/// the same page: the paper and its orientation, the direction, the margins, the grid's type and its pitches (the .docx says `linesAndChars`, `linePitch` 526 across and 1315 down).
fn t11_doc_has_the_page_of_its_docx() {
    for (name, vertical, line_pitch) in [("h-20x25", false, 526), ("v-10x10", true, 1315)] {
        let mut docx = Scenario::open(&format!("test/editing/docgrid-{name}.docx"));
        let from_docx = page(&mut docx);
        drop(docx);
        let mut doc = Scenario::open(&format!("test/editing/docgrid-{name}.doc"));
        let from_doc = page(&mut doc);
        assert_eq!(from_docx.direction == CellDirection::TbRl, vertical, "{name}: the docx");
        assert_eq!(from_docx.line_pitch.map(|e| e / 635), Some(line_pitch), "{name}: the docx's line pitch in twips");
        assert_eq!((from_doc.size, from_doc.direction, from_doc.top, from_doc.bottom, from_doc.left, from_doc.right, from_doc.doc_grid_type), (from_docx.size, from_docx.direction, from_docx.top, from_docx.bottom, from_docx.left, from_docx.right, from_docx.doc_grid_type), "{name}: the .doc's page is the .docx's");
        assert_eq!((from_doc.line_pitch, from_doc.char_space), (from_docx.line_pitch, from_docx.char_space), "{name}: the .doc's grid pitches are the .docx's");
    }
}

/// The toolbar's size control (its value and whether it is greyed) and whether the style box is greyed.
fn size_tools(s: &mut Scenario) -> (Option<String>, bool, bool) {
    s.with(|e, _| {
        let items = crate::toolbar::toolbar_right(e);
        let size = items.iter().find_map(|it| if let crate::shell::chrome::ToolItem::FontSize { value, disabled, .. } = it { Some((value.as_ref().map(|v| v.to_string()), *disabled)) } else { None }).expect("the size control");
        let style = items.iter().find_map(|it| if let crate::shell::chrome::ToolItem::Select { id: "style", disabled, .. } = it { Some(*disabled) } else { None }).expect("the style box");
        (size.0, size.1, style)
    })
}

/// T8 and T9 (R4): Word 365's screen (16.0.20625, 12-08, `scripts/corpus/issue326_word_genko_size_win.ps1`) greys the size box, grow and shrink (Ctrl+] and Ctrl+Shift+. leave
/// the size), the styles and the font and paragraph dialogs of a 原稿用紙 made in its dialog, and of one saved and opened again (`genko-word-default.docx`, Word's own file); its COM sets any size. So here: the
/// document set to 原稿用紙 in the dialog and Word's file both show the size greyed with its value and the style box greyed, and the size box, − +, the keys, the mini toolbar's
/// way (`step_text_size`) and the styles change nothing and the two dialogs do not open; the model still takes a size (what an automation does). Before 原稿用紙 the same keys work (the control).
fn t8_t9_size_is_fixed_in_genko() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 1000.0);
    s.menu("edit.select-all");
    let (value, greyed, style_greyed) = size_tools(&mut s);
    assert_eq!((value.as_deref(), greyed, style_greyed), (Some("10.5"), false, false), "before 原稿用紙");
    s.key("cmd-]");
    assert_eq!(size_tools(&mut s).0.as_deref(), Some("11"), "Ctrl+] grows outside 原稿用紙");
    s.menu("edit.undo");
    set(&mut s, false, true);
    size_is_fixed(&mut s, "the dialog's");
    s.screenshot("issue326-genko-size-greyed");
    drop(s);
    let mut word = Scenario::open("test/editing/genko-word-default.docx");
    word.size(1200.0, 1000.0);
    size_is_fixed(&mut word, "Word's file");
}

/// T8 T9 on one 原稿用紙 document (`name` says which).
fn size_is_fixed(s: &mut Scenario, name: &str) {
    assert!(s.with(|e, _| e.genko_fixes_text_size()), "{name}: 原稿用紙");
    s.menu("edit.select-all");
    let (value, greyed, style_greyed) = size_tools(s);
    assert!(greyed && style_greyed, "{name}: the size and the styles are greyed");
    assert_eq!(value.as_deref(), Some("10.5"), "{name}: the value is still shown");
    let style = |s: &mut Scenario| s.with(|e, _| crate::toolbar::toolbar_right(e).into_iter().find_map(|it| if let crate::shell::chrome::ToolItem::Select { id: "style", value, .. } = it { Some(value.to_string()) } else { None }));
    let before = style(s);
    s.key("cmd-]");
    s.key("cmd-shift-.");
    s.key("cmd-[");
    s.update(|e, w, cx| {
        e.set_toolbar_font_size(20.0, w, cx);
        e.step_text_size(true, cx);
        e.apply_named_style(Some("heading 1"), cx);
        e.apply_builtin_style("Quote", cx);
        e.open_font_edit(w, cx);
        e.open_paragraph_edit(None, w, cx);
    });
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.font_edit.is_none() && d.paragraph_edit.is_none())), "{name}: the font and paragraph dialogs do not open");
    assert_eq!(size_tools(s).0.as_deref(), Some("10.5"), "{name}: no way of the screen changes the size");
    assert_eq!(style(s), before, "{name}: nor the style");
    // The model is not limited (Word's COM sets any size).
    s.update(|e, _, cx| e.apply_text_properties(ibis_doc_model::RunFormat { size: Some(2000), ..Default::default() }, cx));
    s.settle();
    assert_eq!(size_tools(s).0.as_deref(), Some("20"), "{name}: a size set to the text itself");
}

/// Inspect the 42 原稿用紙 `Item::Shape` entries at the front of page 0:
/// - `[0..20]` transparent character strips (`behind_doc == true`, 0.5pt)
/// - `[20..41]` opaque gap strips filled with `expected_paper` (`behind_doc == true`, 0.5pt)
/// - `[41]` transparent 1pt outer frame (`behind_doc == true`).
fn assert_genko_42_shapes(items: &[Item], expected_paper: ibis_doc_model::Rgb, label: &str) {
    assert!(items.len() >= 42, "{label}: expected at least 42 items, got {}", items.len());
    for (i, it) in items[..42].iter().enumerate() {
        let Item::Shape { shape, .. } = it else { panic!("{label}: item {i} is not Item::Shape") };
        assert!(shape.floating.as_ref().is_some_and(|f| f.behind_doc), "{label}: shape {i} must have behind_doc=true");
        let ibis_doc_model::ShapeKind::Auto(auto) = &shape.kind else { panic!("{label}: shape {i} is not AutoShape") };
        let stroke = auto.stroke.as_ref().expect("genko stroke");
        if i < 20 {
            assert_eq!(auto.fill, ibis_doc_model::Fill::None, "{label}: char strip {i} must be transparent");
            assert_eq!(stroke.width, 6_350, "{label}: char strip {i} stroke width");
        } else if i < 41 {
            assert_eq!(
                auto.fill,
                ibis_doc_model::Fill::Solid(ibis_doc_model::Color::opaque(expected_paper)),
                "{label}: gap strip {i} must be filled with effective paper color {expected_paper:?}"
            );
            assert_eq!(stroke.width, 6_350, "{label}: gap strip {i} stroke width");
        } else {
            assert_eq!(auto.fill, ibis_doc_model::Fill::None, "{label}: outer frame must be transparent");
            assert_eq!(stroke.width, 12_700, "{label}: outer frame stroke width");
        }
    }
}

/// #326 T02: horizontal 20x20 マス目付き原稿用紙 lays out 21 opaque gap strips after 20 transparent char strips, all behind body text.
fn t12_horizontal_genko_gap_has_no_dividers() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 1000.0);
    set(&mut s, false, true);
    s.with(|e, _| {
        let pg = &crate::flow_layout::pages(e.flow().expect("doc"), &e.resources).pages[0];
        assert_genko_42_shapes(&pg.items, ibis_doc_model::Rgb::WHITE, "horizontal 20x20");
        assert!(pg.hf_behind_count >= 42, "genko items must sit in hf_behind range");
        assert!(pg.items[42..].iter().any(|it| matches!(it, Item::Text { .. })), "body text must follow genko shapes");
    });
}

/// #326 T03: vertical 20x20 マス目付き原稿用紙 lays out 21 opaque gap strips after 20 transparent char strips, all behind body text.
fn t12_vertical_genko_gap_has_no_dividers() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 1000.0);
    set(&mut s, true, true);
    s.with(|e, _| {
        let pg = &crate::flow_layout::pages(e.flow().expect("doc"), &e.resources).pages[0];
        assert_genko_42_shapes(&pg.items, ibis_doc_model::Rgb::WHITE, "vertical 20x20");
        assert!(pg.items[42..].iter().any(|it| matches!(it, Item::Text { .. })), "body text must follow genko shapes");
    });
}

/// #326 T11: 原稿用紙 (including opaque gap strips) renders behind both watermark and body text.
fn t11_genko_behind_text_and_watermark() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 1000.0);
    set(&mut s, false, true);
    s.update(|e, _, cx| {
        let _ = e.run_flow(
            vec![ibis_doc_model::FlowCommand::SetWatermark {
                watermark: Some(ibis_doc_model::Watermark {
                    text: "SAMPLE".into(),
                    font: "Calibri".into(),
                    color: ibis_doc_model::Rgb(0xC0C0C0),
                    semitransparent: true,
                    rotation: 315,
                    size: None,
                }),
                sections: Vec::new(),
            }],
            cx,
        );
    });
    s.settle();
    s.with(|e, _| {
        let pg = &crate::flow_layout::pages(e.flow().expect("doc"), &e.resources).pages[0];
        assert_genko_42_shapes(&pg.items, ibis_doc_model::Rgb::WHITE, "genko+watermark");
        let wm_idx = pg
            .items
            .iter()
            .position(|it| matches!(it, Item::Shape { shape, .. } if matches!(shape.kind, ibis_doc_model::ShapeKind::TextBox(_))))
            .expect("watermark shape present");
        let text_idx = pg.items.iter().position(|it| matches!(it, Item::Text { .. })).expect("body text present");
        assert!(wm_idx >= 42, "watermark (idx={wm_idx}) must render AFTER all 42 genko shapes");
        assert!(text_idx > wm_idx, "body text (idx={text_idx}) must render AFTER watermark (idx={wm_idx})");
    });
}

/// #326 T12: gap-strip mask colour follows `page_color` and `dark_page` on screen (and `print_backgrounds` in print)
/// so no mismatched white stripes appear over tinted or dark paper.
fn t12_genko_gap_respects_page_color_and_dark_page() {
    let mut s = Scenario::open(SAMPLE);
    s.size(1200.0, 1000.0);
    set(&mut s, false, true);
    let cream = ibis_doc_model::Rgb(0xFFF8E7);
    s.update(|e, _, cx| e.set_page_color(Some(cream), cx));
    s.settle();
    s.with(|e, _| {
        let pg = &crate::flow_layout::pages(e.flow().expect("doc"), &e.resources).pages[0];
        assert_genko_42_shapes(&pg.items, cream, "screen with page_color=FFF8E7");
    });

    // Print with print_backgrounds=false uses white paper -> gap strips must match white.
    s.update(|e, _, _| {
        e.resources.print = true;
        e.resources.print_backgrounds = false;
        let pg_print_white = &crate::flow_layout::pages(e.flow().expect("doc"), &e.resources).pages[0];
        assert_genko_42_shapes(&pg_print_white.items, ibis_doc_model::Rgb::WHITE, "print without backgrounds");

        // Print with print_backgrounds=true uses cream paper -> gap strips must match cream.
        e.resources.print_backgrounds = true;
        let pg_print_bg = &crate::flow_layout::pages(e.flow().expect("doc"), &e.resources).pages[0];
        assert_genko_42_shapes(&pg_print_bg.items, cream, "print with backgrounds");

        e.resources.print = false;
        e.resources.print_backgrounds = false;
    });

    // Dark page on screen -> gap strips must match DARK_PAPER (0x262626), not white!
    s.update(|e, _, cx| e.toggle_dark_page(cx));
    s.settle();
    s.with(|e, _| {
        assert!(e.resources.dark_page, "dark_page enabled");
        let pg_dark = &crate::flow_layout::pages(e.flow().expect("doc"), &e.resources).pages[0];
        assert_genko_42_shapes(&pg_dark.items, crate::caret_backdrop::DARK_PAPER, "screen dark_page");
    });
}
