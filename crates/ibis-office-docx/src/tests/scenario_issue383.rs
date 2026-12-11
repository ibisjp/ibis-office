// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #383 (design: `tasks/doc/test-design/issue-383.md`): on 原稿用紙 the text being composed was shown twice, once in the
//! squares (the layout, which has it typed in) and once more over the line by the caret (the overlay that drew it again with its
//! underline). The text being composed is drawn once, by the page, in the squares, with the input method's underline.
//!
//! The way each test reads it: a picture of the page while "あいうえお" is being composed against one of the same text typed in and
//! underlined as the input method underlines it (the clauses' styles as the run's underline). The two are the same picture when the
//! composing text is drawn once, where the typed text is, in the same size and with the same lines; a second copy over the line, a
//! white box or a text in another size or place is a difference.

use super::scenarios::DocSteps as _;
use crate::ext::*;
use crate::render::ime_text::spans;
use crate::shell::scenario::Scenario;
use gpui_kit::{ImeClause, ImeLine};
use ibis_doc_model::FlowPos;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue383_t1_t4_t8_composing_on_horizontal_genko_is_drawn_once_in_the_squares", t1_horizontal_genko as fn()),
        ("docx::issue383_t2_composing_on_vertical_genko_is_drawn_once_in_the_squares", t2_vertical_genko),
        ("docx::issue383_t3_the_clauses_are_underlined_in_the_squares_and_the_typed_text_is_not", t3_clauses_underlined),
        ("docx::issue383_t5_composing_across_the_end_of_a_line_of_squares", t5_across_line_end),
        ("docx::issue383_t6_the_candidates_are_placed_at_the_squares", t6_candidates_at_squares),
        ("docx::issue383_t7_composing_in_a_plain_document_is_as_typed_and_underlined", t7_plain_document),
        ("docx::issue383_t9_cancel_and_commit_leave_the_text_once", t9_cancel_and_commit),
        ("docx::issue383_t10_composing_on_a_line_grid_without_genko", t10_line_grid),
        ("docx::issue383_t11_genko_saved_and_opened_again", t11_saved_and_opened),
        ("docx::issue383_t12_undo_while_composing_leaves_no_second_copy", t12_undo_while_composing),
        ("docx::issue383_t13_composing_across_the_end_of_a_page", t13_across_page_end),
        ("docx::issue383_t14_composing_at_200_percent", t14_zoom),
        ("docx::issue383_t15_composing_on_the_dark_page", t15_dark_page),
        ("docx::issue383_t16_one_path_draws_the_composing_text", t16_one_path),
        ("docx::issue383_vertical_genko_turns_the_page_and_keeps_its_squares", vertical_genko_turns_the_page),
        ("docx::issue383_vertical_text_turns_a_plain_page_too", vertical_text_turns_a_plain_page),
    ]
}

const GENKO: &str = "test/editing/genko-word-default.docx";
const PLAIN: &str = "test/editing/docx-report.docx";
const TEXT: &str = "あいうえお"; // i18n-ok: Japanese IME composition fixture from issue #383.

/// The page and the top of the line (points from the page's top) of a place in the text.
fn line_place(s: &mut Scenario, pos: FlowPos) -> (usize, f32) {
    s.with(|e, _| {
        let lines = e.flow_lines_arc();
        e.caret_box(&lines, pos).map(|(page, _, y, _)| (page, y))
    }).expect("the place is on a page")
}

/// The pixels of page `page` (or of the part of it in the window) in a screenshot, as (x, y, rgb), from `line_top` points below its
/// top (above the composed line the page is the same; over a page at 200 % the toolbar, whose underline button is on in the typed
/// text, is not the page's).
fn page_pixels(s: &mut Scenario, path: &std::path::Path, (page, line_top): (usize, f32)) -> Vec<(u32, u32, [u8; 3])> {
    let image = image::open(path).expect("the screenshot").to_rgba8();
    let (w, h) = image.dimensions();
    let viewport = s.update(|_, window, _| window.viewport_size());
    let scale = w as f32 / f32::from(viewport.width);
    let (origin, k) = s.with(|e, _| e.page_origin(page)).expect("the page's place");
    let size = s.with(|e, _| e.flow().expect("a document").page.size);
    let (pw, ph) = (size.width as f32 / ibis_doc_model::EMU_PER_POINT as f32 * k, size.height as f32 / ibis_doc_model::EMU_PER_POINT as f32 * k);
    // Only what the document's pane shows of it (not the toolbar or the status bar, which counts the typed characters and not the
    // composing ones, over a page scrolled under them).
    let ws = s.with(|e, _| e.workspace_bounds).expect("the document's pane");
    let (top, bottom) = (f32::from(ws.origin.y), f32::from(ws.origin.y + ws.size.height));
    let (left, right) = (f32::from(ws.origin.x), f32::from(ws.origin.x + ws.size.width));
    let x0 = (f32::from(origin.x).max(left) * scale).max(0.0) as u32;
    let y0 = ((f32::from(origin.y) + line_top * k).max(top) * scale).max(0.0) as u32;
    let x1 = (((f32::from(origin.x) + pw).min(right) * scale) as u32).min(w);
    let y1 = (((f32::from(origin.y) + ph).min(bottom) * scale) as u32).min(h);
    (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).map(|(x, y)| {
        let p = image.get_pixel(x, y);
        (x, y, [p.0[0], p.0[1], p.0[2]])
    }).collect()
}

/// How many pixels of the page differ between the two pictures (by more than a little in any colour).
fn differing(a: &[(u32, u32, [u8; 3])], b: &[(u32, u32, [u8; 3])]) -> usize {
    assert_eq!(a.len(), b.len(), "the same part of the page");
    a.iter().zip(b).filter(|((_, _, p), (_, _, q))| (0..3).any(|i| (p[i] as i32 - q[i] as i32).abs() > 40)).count()
}

/// Composes `text` at `pos` with the input method's `clauses`, takes a picture; then commits it, underlines it as the clauses say and
/// takes another. The number of pixels of the page that differ between the two.
fn composed_against_typed(s: &mut Scenario, pos: FlowPos, text: &str, clauses: Vec<ImeClause>, label: &str) -> usize {
    s.update(|e, _, cx| e.set_caret(pos, false, cx));
    s.update(|e, w, cx| e.doc_replace_and_mark_text_in_range(None, text, None, w, cx));
    if !clauses.is_empty() {
        let c = clauses.clone();
        s.update(|e, w, cx| e.doc_set_ime_clauses(c, w, cx));
    }
    s.settle();
    // The composed line's page from that line down, and the page the composition ends on (all of it) when it goes on to another.
    let first = line_place(s, pos);
    let last = line_place(s, FlowPos::new(pos.para, pos.offset + text.chars().count()));
    let mut parts = vec![first];
    if last.0 != first.0 {
        parts.push((last.0, 0.0));
    }
    let shot = s.screenshot(&format!("{label}-composing"));
    let composing: Vec<_> = parts.iter().flat_map(|&part| page_pixels(s, &shot, part)).collect();
    s.update(|e, w, cx| e.doc_replace_text_in_range(None, text, w, cx));
    for span in spans(text, &clauses) {
        s.update(|e, _, cx| {
            e.set_caret(FlowPos::new(pos.para, pos.offset + span.range.start), false, cx);
            e.set_caret(FlowPos::new(pos.para, pos.offset + span.range.end), true, cx);
            e.set_underline_style(Some(span.style()), cx);
        });
    }
    let end = FlowPos::new(pos.para, pos.offset + text.chars().count());
    // The caret blinks from when it last moved: moved away and back, it is shown, as it was just after the composing text came.
    s.update(|e, _, cx| e.set_caret(pos, false, cx));
    s.settle();
    s.update(|e, _, cx| e.set_caret(end, false, cx));
    s.settle();
    let shot = s.screenshot(&format!("{label}-typed"));
    let typed: Vec<_> = parts.iter().flat_map(|&part| page_pixels(s, &shot, part)).collect();
    let n = differing(&composing, &typed);
    eprintln!("issue383 {label}: {n} pixels of the page differ between composing and typed (of {} compared, pages {parts:?})", composing.len());
    assert!(!composing.is_empty(), "some of the page is in the window");
    n
}

/// Few enough differing pixels: anti-aliasing at most, not a second text, a white box or a text in another place.
const SAME: usize = 40;

fn genko(vertical: bool) -> (Scenario, FlowPos) {
    let mut s = Scenario::open(GENKO);
    s.size(1200.0, 1000.0);
    if vertical {
        s.menu("docx.page.direction.vertical");
        s.settle();
    }
    assert!(s.with(|e, _| e.flow().unwrap().genko.is_some()), "the document is 原稿用紙");
    let (id, _) = s.paragraph(0);
    (s, FlowPos::new(id, 0))
}

fn word_like() -> Vec<ImeClause> {
    vec![ImeClause { range: 0..2, thick: true, line: ImeLine::Solid }, ImeClause { range: 2..5, thick: false, line: ImeLine::Dotted }]
}

/// T1, T4, T8: horizontal 原稿用紙: drawn once, in the squares the typed text takes, with the caret at its end.
fn t1_horizontal_genko() {
    let (mut s, pos) = genko(false);
    let n = composed_against_typed(&mut s, pos, TEXT, vec![], "t1");
    assert!(n <= SAME, "composing text drawn other than as typed: {n} pixels differ");
}

/// T2: vertical 原稿用紙.
fn t2_vertical_genko() {
    let (mut s, pos) = genko(true);
    let n = composed_against_typed(&mut s, pos, TEXT, vec![], "t2");
    assert!(n <= SAME, "composing text drawn other than as typed: {n} pixels differ");
}

/// T3: the clauses (あい being converted, thick; うえお still typed, dotted) are underlined in the squares; the typed text has no underline.
fn t3_clauses_underlined() {
    let (mut s, pos) = genko(false);
    let before = s.paragraph(0).1;
    s.update(|e, _, cx| e.set_caret(pos, false, cx));
    s.update(|e, w, cx| e.doc_replace_and_mark_text_in_range(None, TEXT, None, w, cx));
    s.update(|e, w, cx| e.doc_set_ime_clauses(word_like(), w, cx));
    s.settle();
    // Not in the document while composed.
    assert_eq!(s.paragraph(0).1, before, "composing text is not in the document");
    s.update(|e, w, cx| e.doc_replace_text_in_range(None, TEXT, w, cx));
    let doc = s.document();
    let para = doc.body.iter().find_map(|b| match b { ibis_doc_model::Block::Paragraph(p) if p.id == pos.para => Some(p.clone()), _ => None }).unwrap();
    assert_eq!(para.text(), format!("{TEXT}{before}"));
    let mut at = 0;
    for run in &para.runs {
        if at < TEXT.chars().count() {
            assert_ne!(run.format.underline, Some(true), "the committed text has no underline");
        }
        at += run.len();
    }
    drop(s);
    // The clauses drawn as the typed text underlined so.
    let (mut s, pos) = genko(false);
    let n = composed_against_typed(&mut s, pos, TEXT, word_like(), "t3");
    assert!(n <= SAME, "the clauses' lines are not drawn in the squares: {n} pixels differ");
}

/// T5: composed from the 19th square of a line of 20, it goes on in the next line as the typed text does.
fn t5_across_line_end() {
    let (mut s, pos) = genko(false);
    let n = composed_against_typed(&mut s, FlowPos::new(pos.para, 18), TEXT, vec![], "t5");
    assert!(n <= SAME, "{n} pixels differ");
}

/// T6: the candidates' place (`bounds_for_range`) of the first, a middle and the last character is that character's square.
fn t6_candidates_at_squares() {
    let (mut s, pos) = genko(false);
    s.update(|e, _, cx| e.set_caret(pos, false, cx));
    s.update(|e, w, cx| e.doc_replace_and_mark_text_in_range(None, TEXT, None, w, cx));
    s.settle();
    for i in [0usize, 2, 4] {
        let got = s.update(|e, w, cx| e.doc_bounds_for_range(i..i + 1, gpui_kit::Bounds::default(), w, cx)).expect("a place for the candidates");
        let (page, x, y, h) = s.with(|e, _| {
            let lines = e.flow_lines_arc();
            e.caret_box(&lines, FlowPos::new(pos.para, pos.offset + i))
        }).expect("the square");
        let (origin, k) = s.with(|e, _| e.page_origin(page)).unwrap();
        let (wx, wy) = (f32::from(origin.x) + x * k, f32::from(origin.y) + y * k);
        assert!((f32::from(got.origin.x) - wx).abs() <= 2.0 && (f32::from(got.origin.y) - wy).abs() <= h * k, "character {i}: candidates at {got:?}, the square at ({wx}, {wy})");
    }
}

/// T7: a document without 原稿用紙: the same (composing text drawn as the typed text underlined).
fn t7_plain_document() {
    let mut s = Scenario::open(PLAIN);
    s.size(1200.0, 1000.0);
    let (id, _) = s.paragraph(0);
    let n = composed_against_typed(&mut s, FlowPos::new(id, 0), TEXT, vec![], "t7");
    assert!(n <= SAME, "{n} pixels differ");
    drop(s);
    let mut s = Scenario::open(PLAIN);
    s.size(1200.0, 1000.0);
    s.menu("docx.page.direction.vertical");
    let (id, _) = s.paragraph(0);
    let n = composed_against_typed(&mut s, FlowPos::new(id, 0), TEXT, word_like(), "t7-vertical");
    assert!(n <= SAME, "vertical: {n} pixels differ");
}

/// T9: cancelled (the composition emptied), nothing is left; committed, the text is in the paragraph once.
fn t9_cancel_and_commit() {
    let (mut s, pos) = genko(false);
    let before = s.paragraph(0).1;
    s.update(|e, _, cx| e.set_caret(pos, false, cx));
    s.update(|e, w, cx| e.doc_replace_and_mark_text_in_range(None, TEXT, None, w, cx));
    s.update(|e, w, cx| e.doc_replace_and_mark_text_in_range(None, "", None, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.resources.ime_marked.is_none()), "nothing being composed in the layout");
    assert_eq!(s.paragraph(0).1, before);
    s.update(|e, w, cx| e.doc_replace_and_mark_text_in_range(None, TEXT, None, w, cx));
    s.update(|e, w, cx| e.doc_replace_text_in_range(None, TEXT, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.resources.ime_marked.is_none()));
    assert_eq!(s.paragraph(0).1, format!("{TEXT}{before}"), "the text once");
}

/// T10: a line grid with no 原稿用紙 (genko-sample.docx: `w:docGrid w:type="lines"`).
fn t10_line_grid() {
    let mut s = Scenario::open("test/editing/genko-sample.docx");
    s.size(1200.0, 1000.0);
    let (id, _) = s.paragraph(0);
    let n = composed_against_typed(&mut s, FlowPos::new(id, 0), TEXT, vec![], "t10");
    assert!(n <= SAME, "{n} pixels differ");
}

/// T11: 原稿用紙 saved and opened again.
fn t11_saved_and_opened() {
    let (mut s, _) = genko(false);
    let path = s.save_as("issue383-genko.docx");
    drop(s);
    let mut s = Scenario::open(path.to_str().unwrap());
    s.size(1200.0, 1000.0);
    assert!(s.with(|e, _| e.flow().unwrap().genko.is_some()));
    let (id, _) = s.paragraph(0);
    let n = composed_against_typed(&mut s, FlowPos::new(id, 0), TEXT, vec![], "t11");
    assert!(n <= SAME, "{n} pixels differ");
}

/// What the page should lay the composing text out as now (the composing text at the caret, or nothing), against what it has: a page
/// laid out with a composition that is no longer there (or not with the one there is) would show a stale or second copy.
fn layout_follows_composition(s: &mut Scenario) {
    let (want, have) = s.with(|e, _| {
        let state = e.doc_state().unwrap();
        let want = match (state.marked.as_ref().filter(|m| !m.is_empty()), state.caret) {
            (Some(m), Some(c)) => Some((c.para, c.offset, m.clone())),
            _ => None,
        };
        (want, e.resources.ime_marked.as_ref().map(|(p, o, t, _)| (*p, *o, t.to_string())))
    });
    assert_eq!(have, want, "the page is laid out with the composition there is");
}

/// T12: undo and redo pressed while text is composed: the page has no composition left over (no stale or second copy), the
/// composing text is in the paragraph at most once, and composing again is drawn as typed.
fn t12_undo_while_composing() {
    let (mut s, pos) = genko(false);
    let before = s.paragraph(0).1.matches(TEXT).count();
    s.update(|e, _, cx| e.set_caret(pos, false, cx));
    s.update(|e, w, cx| e.doc_replace_text_in_range(None, "かき", w, cx)); // i18n-ok: committed text before the composition.
    s.update(|e, w, cx| e.doc_replace_and_mark_text_in_range(None, TEXT, None, w, cx));
    s.settle();
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    s.settle();
    layout_follows_composition(&mut s);
    let after = s.paragraph(0).1.matches(TEXT).count();
    assert!(after <= before + 1, "the composing text at most once: {} times", after - before);
    s.update(|e, w, cx| e.redo(&crate::Redo, w, cx));
    s.settle();
    layout_follows_composition(&mut s);
    let caret = s.selection().map(|(c, _)| c).expect("a caret");
    let n = composed_against_typed(&mut s, caret, TEXT, vec![], "t12");
    assert!(n <= SAME, "{n} pixels differ");
    layout_follows_composition(&mut s);
}

/// T13: composed from two squares before the end of the first page, it goes on to the next page as the typed text does, on both pages.
fn t13_across_page_end() {
    let (mut s, _) = genko(false);
    // Fill the first page and some of the second: 600 characters typed at the end of the last paragraph.
    let count = s.with(|e, _| e.flow().unwrap().body.len());
    let (id, text) = s.paragraph(count - 1);
    let end = FlowPos::new(id, text.chars().count());
    s.update(|e, _, cx| e.set_caret(end, false, cx));
    let fill: String = "かきくけこ".repeat(120); // i18n-ok: filler text for the page break.
    s.update(|e, w, cx| e.doc_replace_text_in_range(None, &fill, w, cx));
    s.settle();
    let len = end.offset + fill.chars().count();
    let first_on_next = (end.offset..len).find(|&o| line_place(&mut s, FlowPos::new(id, o)).0 == 1).expect("the text reaches the second page");
    let pos = FlowPos::new(id, first_on_next - 2);
    assert_eq!(line_place(&mut s, pos).0, 0);
    let n = composed_against_typed(&mut s, pos, TEXT, vec![], "t13");
    assert!(n <= SAME, "{n} pixels differ");
}

/// T14: at 200 % (and 50 %).
fn t14_zoom() {
    for zoom in ["view.zoom-200", "view.zoom-50"] {
        let (mut s, pos) = genko(false);
        s.menu(zoom);
        s.settle();
        let n = composed_against_typed(&mut s, pos, TEXT, vec![], &format!("t14-{zoom}"));
        assert!(n <= SAME, "{zoom}: {n} pixels differ");
    }
}

/// T15: the dark page: no white box behind the composing text.
fn t15_dark_page() {
    let (mut s, pos) = genko(false);
    s.update(|e, _, cx| e.toggle_dark_page(cx));
    s.settle();
    let n = composed_against_typed(&mut s, pos, TEXT, vec![], "t15");
    assert!(n <= SAME, "{n} pixels differ");
}

/// T16: one path: the page lays the composing text out and draws it (`flow_layout::with_ime_text`, with the clauses' underlines); no
/// second drawing of it over the page in the document screen.
fn t16_one_path() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let doc_ui = std::fs::read_to_string(root.join("doc_ui.rs")).unwrap();
    for drawn in ["vertical_text::marked(", "vertical_text::marked_horizontal("] {
        assert!(!doc_ui.contains(drawn), "doc_ui.rs draws the composing text again ({drawn})");
    }
    let layout = std::fs::read_to_string(root.join("flow_layout.rs")).unwrap();
    assert_eq!(layout.matches("res.ime_marked.as_ref()").count(), 1, "one place puts the composing text in the layout");
    assert!(!layout.contains("genko") || !layout[layout.find("fn with_ime_text").unwrap()..][..1500].contains("genko"), "no 原稿用紙 branch for the composing text");
}

/// The rectangles of the document's 原稿用紙 on its text area, and the page.
fn genko_drawing(s: &mut Scenario) -> (ibis_doc_model::PageSetup, Vec<ibis_doc_model::GenkoPart>, u32, u32) {
    s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let g = doc.genko.as_ref().expect("the document is 原稿用紙");
        let m = &doc.page;
        let (w, h) = (m.size.width - m.left - m.right - m.gutter, m.size.height - m.top - m.bottom);
        (doc.page, g.parts(w, h, m.direction == ibis_doc_model::CellDirection::TbRl), g.chars, g.lines)
    })
}

/// 縦書き on a plain document (no 原稿用紙) turns the page as well: Word 365 turned a plain A4 portrait document to landscape, its margins a quarter turn clockwise,
/// and back (`scripts/corpus/genko_vertical_word_win.ps1`, the case `plain`, 2026-12-06).
fn vertical_text_turns_a_plain_page() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    let page = |s: &mut Scenario| s.with(|e, _| {
        let doc = e.flow().expect("a document");
        assert!(doc.genko.is_none(), "a plain document");
        doc.page
    });
    let across = page(&mut s);
    assert!(across.size.width < across.size.height, "portrait across");
    s.menu("docx.page.direction.vertical");
    s.settle();
    let down = page(&mut s);
    assert_eq!((down.size.width, down.size.height), (across.size.height, across.size.width), "the page turned to landscape");
    assert_eq!((down.top, down.right, down.bottom, down.left), (across.left, across.top, across.right, across.bottom), "the margins a quarter turn clockwise");
    s.menu("docx.page.direction.horizontal");
    s.settle();
    let again = page(&mut s);
    assert_eq!((again.size, again.top, again.right, again.bottom, again.left), (across.size, across.top, across.right, across.bottom, across.left), "back across, the page is as it was");
}

/// 縦書き on a 原稿用紙 made across an A4 portrait page (Word's 20 x 20): Word turns the page to landscape and the margins a quarter turn clockwise (measured,
/// `scripts/corpus/genko_vertical_word_win.ps1`), so the lines of squares run down the page; the drawing keeps its squares: a rectangle for each character
/// of a line, one for each gap between the lines (and at the two ends) and the frame, as across. Back to across, the page is as it was.
fn vertical_genko_turns_the_page() {
    let mut s = Scenario::open(GENKO);
    s.size(1200.0, 1000.0);
    let (across, parts_across, chars, lines) = genko_drawing(&mut s);
    assert!(across.size.width < across.size.height, "the paper is portrait across");
    let squares = (chars + (lines + 1) + 1) as usize;
    assert_eq!(parts_across.len(), squares, "across: the characters' rectangles, the gaps between the lines and the frame");
    s.menu("docx.page.direction.vertical");
    s.settle();
    let (down, parts_down, _, _) = genko_drawing(&mut s);
    assert_eq!((down.size.width, down.size.height), (across.size.height, across.size.width), "the page turned to landscape");
    assert_eq!((down.top, down.right, down.bottom, down.left), (across.left, across.top, across.right, across.bottom), "the margins a quarter turn clockwise (the top's to the right)");
    assert_eq!(parts_down.len(), squares, "down the page: squares again, not rectangles across the whole width ({} parts)", parts_down.len());
    s.menu("docx.page.direction.horizontal");
    s.settle();
    let (again, _, _, _) = genko_drawing(&mut s);
    assert_eq!((again.size, again.top, again.right, again.bottom, again.left), (across.size, across.top, across.right, across.bottom, across.left), "back across, the page is as it was");
}
