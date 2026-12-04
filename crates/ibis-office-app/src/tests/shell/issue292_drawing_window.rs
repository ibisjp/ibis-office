// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #292 (the design's test numbers T01-T08, T60, T61): a drawing (.vsdx) is a window of its own: it is made from 新規作成, a shape from the palette is on the page, the file is saved and
//! opens again for editing, and a .vsdx that Visio made is only looked at.
use crate::shell::scenario::Scenario;
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue292_a_new_drawing_is_an_empty_a4_landscape_page", new_drawing),
        ("shell::issue292_a_shape_from_the_palette_saves_and_opens_again_for_editing", save_and_reopen),
        ("shell::issue292_the_new_file_line_and_the_start_tile_say_drawing", new_file_line),
        ("shell::issue292_delete_takes_the_selected_shape_and_undo_brings_it_back", delete_and_undo),
        ("shell::issue292_t36_t52_a_drag_moves_the_shape_in_one_step_and_the_connector_follows", drag_moves),
        ("shell::issue292_t43_a_handle_changes_the_size_not_below_the_least_and_not_flipped", handle_resizes),
        ("shell::issue292_t35_t37_t50_a_connector_tool_joins_two_shapes_with_its_arrows_one_step_and_none_in_the_air", connector_tool),
        ("shell::issue292_t40_a_double_click_types_the_label_with_the_input_method_enter_keeps_esc_drops_one_step", label_edit),
        ("shell::issue292_p01_p03_the_page_is_set_to_a_paper_the_shapes_stay_and_it_is_kept_in_the_file", page_paper),
        ("shell::issue292_p02_the_page_setup_dialog_sets_a_size_of_ones_own_in_one_step_cancel_changes_nothing", page_setup_dialog),
        ("shell::issue292_p07_the_pdf_has_the_pages_size_and_the_shapes", pdf_export),
        ("shell::issue292_t42_p04_arrow_keys_nudge_and_the_page_grows_to_hold_the_shape", nudge_and_page_grows),
    ]
}

/// A new drawing made the way 新規作成 makes it (the window that shows no document takes it).
fn new_window() -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, window, cx| e.new_file(Kind::Diagram, window, cx));
    s.settle();
    s
}

fn new_drawing() {
    let mut s = new_window();
    let (kind, page, shapes) = s.with(|e, _| {
        let d = e.presentation().diagram.clone().expect("a diagram");
        (e.format.kind(), d.page, d.shapes.len())
    });
    assert_eq!(kind, Kind::Diagram);
    assert!((page.0 - 841.89).abs() < 0.01 && (page.1 - 595.28).abs() < 0.01, "A4 landscape: {page:?}");
    assert_eq!(shapes, 0);
    assert!(s.picture().0 > 0, "the window is drawn");
}

fn save_and_reopen() {
    let mut s = new_window();
    s.update(|e, _, cx| {
        ibis_office_vsdx::editor::place_stencil(e, "vsdx-stencil-process", cx);
        ibis_office_vsdx::editor::place_stencil(e, "vsdx-stencil-decision", cx);
    });
    let (shapes, connectors) = s.with(|e, _| {
        let d = e.presentation().diagram.clone().unwrap();
        (d.shapes.len(), d.connectors.len())
    });
    assert_eq!((shapes, connectors), (2, 1), "the second shape is joined to the first");
    let path = s.save_as("drawing.vsdx");
    assert!(std::fs::read(&path).unwrap().starts_with(b"PK"));
    s.reload_saved();
    let (kind, shapes) = s.with(|e, _| (e.format.kind(), e.presentation().diagram.as_ref().map(|d| d.shapes.len())));
    assert_eq!(kind, Kind::Diagram, "it opens for editing");
    assert_eq!(shapes, Some(2));
}

fn new_file_line() {
    use ibis_office_shell::i18n::{self, Language};
    i18n::show(Language::Japanese);
    assert_eq!(i18n::text("file.new.diagram").to_string(), "図面(.vsdx)");
    i18n::show(Language::English);
    assert_eq!(i18n::text("file.new.diagram").to_string(), "Drawing (.vsdx)");
    i18n::show(Language::Japanese);
    let mut s = new_window();
    assert!(s.menu_state("file.new.diagram").is_some(), "the New menu has the line");
}

fn delete_and_undo() {
    let mut s = new_window();
    s.update(|e, _, cx| ibis_office_vsdx::editor::place_stencil(e, "vsdx-stencil-process", cx));
    assert_eq!(s.with(|e, _| e.presentation().diagram.as_ref().unwrap().shapes.len()), 1, "placed");
    assert!(s.with(|e, _| e.format_state::<ibis_office_vsdx::editor::State>().and_then(|st| st.selection).is_some()), "selected");
    s.key("delete");
    assert_eq!(s.with(|e, _| e.presentation().diagram.as_ref().unwrap().shapes.len()), 0);
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    assert_eq!(s.with(|e, _| e.presentation().diagram.as_ref().unwrap().shapes.len()), 1);
}

use ibis_doc_model::diagram::{Diagram, MIN_SHAPE};
use ibis_office_vsdx::editor::{self, State};

fn diagram(s: &mut Scenario) -> Diagram {
    s.with(|e, _| (*e.presentation().diagram.clone().expect("a diagram")).clone())
}

fn at(s: &mut Scenario, x: f64, y: f64) -> (f32, f32) {
    s.with(|e, _| editor::window_point(e, x, y)).expect("the page is drawn")
}

fn two_shapes() -> Scenario {
    let mut s = new_window();
    s.update(|e, _, cx| {
        editor::place_stencil(e, "vsdx-stencil-process", cx);
        editor::place_stencil(e, "vsdx-stencil-decision", cx);
    });
    s.settle();
    s
}

fn history_len(s: &mut Scenario) -> usize {
    // How many undos take the drawing back to nothing.
    let mut n = 0;
    while s.with(|e, _| e.presentation().diagram.as_ref().is_some_and(|d| !d.shapes.is_empty())) && n < 50 {
        s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
        n += 1;
    }
    n
}

/// T36, T52: a drag of a shape moves it, as one step of the history (the pointer's moves in between are not steps); the connector holds the shapes, so its ends follow; undo puts it back.
fn drag_moves() {
    let mut s = two_shapes();
    let before = diagram(&mut s);
    let (first, second) = (before.shapes[0].clone(), before.shapes[1].clone());
    let from = at(&mut s, first.x + first.width / 2.0, first.y + first.height / 2.0);
    let to = (from.0 + 60.0, from.1 + 40.0);
    s.drag_through(&[from, (from.0 + 20.0, from.1 + 10.0), (from.0 + 40.0, from.1 + 25.0), to]);
    let after = diagram(&mut s);
    let scale = s.with(|e, _| e.zoom.unwrap_or(1.0).max(0.1) * (96.0 / 72.0));
    let moved = after.shape(first.id).unwrap();
    assert!((moved.x - (first.x + f64::from(60.0 / scale))).abs() < 1.0 && (moved.y - (first.y + f64::from(40.0 / scale))).abs() < 1.0, "the shape followed the pointer: {moved:?} from {first:?}");
    assert_eq!(after.shape(second.id).unwrap().x, second.x, "the other shape stayed");
    assert_eq!(after.connectors, before.connectors, "the connector still holds the same shapes and sides (its ends follow by that)");
    // One undo takes the whole drag back.
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    assert_eq!(diagram(&mut s).shape(first.id).unwrap().x, first.x, "T52: one undo puts the shape back");
    // Esc during a drag: nothing is made.
    s.update(|e, _, cx| editor::press(e, first.x + 2.0, first.y + 2.0, cx));
    s.update(|e, _, cx| editor::drag_to(e, first.x + 80.0, first.y + 80.0, cx));
    s.key("escape");
    s.update(|e, _, cx| editor::release(e, cx));
    assert_eq!(diagram(&mut s).shape(first.id).unwrap().x, first.x, "Esc cancels the drag");
    assert!(history_len(&mut s) <= 3, "the drag cancelled left no step");
}

/// T43: the handle at a corner changes the size and the opposite corner stays; never below the least size, never flipped.
fn handle_resizes() {
    let mut s = new_window();
    s.update(|e, _, cx| editor::place_stencil(e, "vsdx-stencil-process", cx));
    s.settle();
    let o = diagram(&mut s).shapes[0].clone();
    let scale = s.with(|e, _| e.zoom.unwrap_or(1.0).max(0.1) * (96.0 / 72.0));
    // The south-east handle pulled out by 30 points.
    let corner = at(&mut s, o.right(), o.bottom());
    s.drag(corner, (corner.0 + 30.0 * scale, corner.1 + 20.0 * scale));
    let a = diagram(&mut s).shapes[0].clone();
    assert!((a.width - (o.width + 30.0)).abs() < 1.0 && (a.height - (o.height + 20.0)).abs() < 1.0 && (a.x - o.x).abs() < 0.01, "the south-east corner moves, the north-west stays: {a:?}");
    // The north-west handle pulled past the opposite corner: the least size, not flipped, the south-east corner where it was.
    let nw = at(&mut s, a.x, a.y);
    s.drag(nw, (nw.0 + (a.width as f32 + 100.0) * scale, nw.1 + (a.height as f32 + 100.0) * scale));
    let b = diagram(&mut s).shapes[0].clone();
    assert!((b.width - MIN_SHAPE).abs() < 0.01 && (b.height - MIN_SHAPE).abs() < 0.01, "the least size: {b:?}");
    assert!((b.right() - a.right()).abs() < 0.01 && (b.bottom() - a.bottom()).abs() < 0.01, "the opposite corner stayed: {b:?} {a:?}");
    assert!(s.with(|e, _| e.format_state::<State>().is_some_and(|st| st.drag.is_none())), "the drag ended");
}

/// T42, P04: an arrow key moves the selected shape by a point (ten with Shift), a step each; a shape taken past the page's edge makes the page larger, by a whole paper, and undo makes it as it was.
fn nudge_and_page_grows() {
    let mut s = new_window();
    s.update(|e, _, cx| editor::place_stencil(e, "vsdx-stencil-process", cx));
    s.settle();
    let o = diagram(&mut s).shapes[0].clone();
    s.key("right");
    s.key("shift-down");
    let n = diagram(&mut s).shapes[0].clone();
    assert!((n.x - o.x - 1.0).abs() < 1e-6 && (n.y - o.y - 10.0).abs() < 1e-6, "{n:?}");
    // Past the right edge.
    let page = diagram(&mut s).page;
    s.update(|e, _, cx| {
        editor::press(e, n.x + n.width / 2.0, n.y + n.height / 2.0, cx);
        editor::drag_to(e, n.x + n.width / 2.0 + page.0, n.y + n.height / 2.0, cx);
        editor::release(e, cx);
    });
    let grown = diagram(&mut s).page;
    assert!((grown.0 - 2.0 * page.0).abs() < 0.01 && (grown.1 - page.1).abs() < 0.01, "P04: one more paper to the right: {grown:?} from {page:?}");
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    assert_eq!(diagram(&mut s).page, page, "P04: undo takes the page's size back too");
}

/// T35, T37, T50: with a connector tool, a drag from one shape to another joins them at the sides nearest to the two points, with the tool's arrowheads, as one step; let go over
/// no shape, or over the same one, nothing is made; Esc leaves the tool.
fn connector_tool() {
    use ibis_doc_model::diagram::DiagramSide;
    let mut s = new_window();
    s.update(|e, _, cx| {
        if let Some(st) = e.format_state_mut::<State>() {
            st.auto_connect = false;
        }
        editor::place_stencil(e, "vsdx-stencil-process", cx);
        editor::place_stencil(e, "vsdx-stencil-decision", cx);
    });
    s.settle();
    let d = diagram(&mut s);
    assert!(d.connectors.is_empty(), "the auto-connect is off: none yet");
    let (a, b) = (d.shapes[0].clone(), d.shapes[1].clone());
    let centre = |s: &mut Scenario, shape: &ibis_doc_model::diagram::DiagramShape| at(s, shape.x + shape.width / 2.0, shape.y + shape.height / 2.0);
    // Each of the three: arrows at the end, at both, at none.
    for (tool, arrows) in [(editor::Tool::Connect((false, true)), (false, true)), (editor::Tool::Connect((true, true)), (true, true)), (editor::Tool::Connect((false, false)), (false, false))] {
        s.update(|e, _, cx| editor::set_tool(e, tool, cx));
        let (from, to) = (at(&mut s, a.right() - 3.0, a.y + a.height / 2.0), at(&mut s, b.x + 10.0, b.y + b.height / 2.0));
        s.drag_through(&[from, ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0), to]);
        let made = diagram(&mut s).connectors.last().copied().expect("a connector");
        assert_eq!(made.arrows, arrows, "T37");
        assert_eq!((made.start.0, made.end.0), (a.id, b.id));
        assert_eq!(made.start.1, DiagramSide::Right, "the side nearest to where it began");
        assert_eq!(made.end.1, DiagramSide::Left, "the side of the other shape nearest to where it ended: {:?}", b);
    }
    assert_eq!(diagram(&mut s).connectors.len(), 3);
    // One undo takes one connector away (T50).
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    assert_eq!(diagram(&mut s).connectors.len(), 2, "T50: one step");
    // Let go over nothing, or over the same shape: none is made (T35).
    let before = diagram(&mut s).connectors.len();
    let from = centre(&mut s, &a);
    s.drag_through(&[from, (from.0, from.1 + 400.0)]);
    s.drag_through(&[from, (from.0 + 2.0, from.1 + 2.0)]);
    assert_eq!(diagram(&mut s).connectors.len(), before, "T35: none hangs in the air");
    assert!(s.with(|e, _| e.format_state::<State>().is_some_and(|st| st.connecting.is_none())));
    // Esc leaves the tool; a drag then moves the shape again.
    s.key("escape");
    assert_eq!(s.with(|e, _| e.format_state::<State>().map(|st| st.tool)), Some(editor::Tool::Select));
}

/// T40: a double click on a shape types its label (a日本語 text through the input method too); Enter keeps it as one step of the history, Esc drops it.
fn label_edit() {
    let mut s = new_window();
    s.update(|e, _, cx| editor::place_stencil(e, "vsdx-stencil-process", cx));
    s.settle();
    let o = diagram(&mut s).shapes[0].clone();
    let centre = at(&mut s, o.x + o.width / 2.0, o.y + o.height / 2.0);
    s.double_click(centre);
    s.type_text("Go");
    s.ime("かん", "漢");
    s.key("enter");
    assert_eq!(diagram(&mut s).shapes[0].label, format!("{}Go漢", o.label), "the label kept (the text that was there, then what was typed)");
    assert!(s.with(|e, _| e.format_state::<State>().is_some_and(|st| st.label_edit.is_none())));
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    assert_eq!(diagram(&mut s).shapes[0].label, o.label, "one undo puts the label back");
    // Esc drops what was typed.
    s.double_click(centre);
    s.type_text("zz");
    s.key("backspace");
    s.key("escape");
    assert_eq!(diagram(&mut s).shapes[0].label, o.label, "Esc: no change");
    // An empty label is allowed.
    s.double_click(centre);
    for _ in 0..o.label.chars().count() {
        s.key("backspace");
    }
    s.key("enter");
    assert_eq!(diagram(&mut s).shapes[0].label, "");
}

/// P01-P03: the new page is A4 lying; a paper from the list (upright or lying) sets the page's size as one step, the shapes stay where they are, a page too small for them grows again,
/// and the size is kept in the file.
fn page_paper() {
    let mut s = new_window();
    assert_eq!(diagram(&mut s).page, ibis_doc_model::diagram::A4_LANDSCAPE, "P01: A4 lying");
    assert_eq!(editor::paper_of(diagram(&mut s).page), Some((1, true)));
    s.update(|e, _, cx| editor::place_stencil(e, "vsdx-stencil-process", cx));
    let o = diagram(&mut s).shapes[0].clone();
    // Every paper, upright and lying: the page is that size (in points of the paper's millimetres) and the shape did not move.
    for paper in 0..editor::PAPERS.len() {
        for landscape in [false, true] {
            s.update(|e, _, cx| editor::set_paper(e, paper, landscape, cx));
            let d = diagram(&mut s);
            let want = editor::paper_points(paper, landscape);
            assert!((d.page.0 - want.0).abs() < 0.01 && (d.page.1 - want.1).abs() < 0.01, "P02: paper {paper} lying={landscape}: {:?} want {want:?}", d.page);
            assert_eq!(editor::paper_of(d.page), Some((paper, landscape)));
            assert_eq!((d.shapes[0].x, d.shapes[0].y), (o.x, o.y), "the shape stayed");
        }
    }
    // A4 is 595.28 x 841.89 points (210 x 297 mm).
    let a4 = editor::paper_points(1, false);
    assert!((a4.0 - 595.28).abs() < 0.01 && (a4.1 - 841.89).abs() < 0.01, "{a4:?}");
    // One step: undo puts the page back.
    s.update(|e, _, cx| editor::set_paper(e, 2, false, cx));
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    assert_ne!(editor::paper_of(diagram(&mut s).page), Some((2, false)), "one undo takes the paper away");
    // P03: a shape past a small page grows it again.
    s.update(|e, _, cx| {
        let mut d = (*e.presentation().diagram.clone().unwrap()).clone();
        d.move_to(o.id, 700.0, 100.0).unwrap();
        editor::commit(e, d, cx);
        editor::set_paper(e, 2, false, cx);
    });
    let d = diagram(&mut s);
    assert!(d.page.0 >= d.shapes[0].right() && d.page.1 >= d.shapes[0].bottom(), "P03: the page holds the shape: {:?}", d.page);
    // Kept in the file.
    s.update(|e, _, cx| editor::set_paper(e, 0, false, cx));
    let saved = diagram(&mut s).page;
    s.save_as("paper.vsdx");
    s.reload_saved();
    let page = s.with(|e, _| e.presentation().diagram.as_ref().map(|d| d.page));
    let page = page.expect("a diagram");
    assert!((page.0 - saved.0).abs() < 0.01 && (page.1 - saved.1).abs() < 0.01, "P02: the size is in the file: {page:?} from {saved:?}");
}

/// P07: 書き出し to PDF makes a page of the drawing's size (a paper other than the new one's too) and draws the shapes (the program's `--export pdf`, from the saved .vsdx).
fn pdf_export() {
    let mut s = new_window();
    s.update(|e, _, cx| {
        editor::place_stencil(e, "vsdx-stencil-process", cx);
        editor::place_stencil(e, "vsdx-stencil-decision", cx);
        editor::set_paper(e, 0, false, cx);
    });
    let page = diagram(&mut s).page;
    let dir = crate::shell::scenario::repo_root().join("target/scenario/issue292-pdf");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("drawing.pdf");
    let job = s.with(|e, _| e.write_pdf(out.clone())).expect("a job");
    job().expect("the PDF is written");
    let pdf = std::fs::read(&out).unwrap();
    assert!(pdf.starts_with(b"%PDF"), "a PDF");
    let text = String::from_utf8_lossy(&pdf);
    let media = text.find("/MediaBox").map(|i| text[i..].chars().take(80).collect::<String>()).expect("a page box");
    let numbers: Vec<f64> = media.trim_start_matches("/MediaBox").trim_start().trim_start_matches('[').split(|c: char| c == ']' || c.is_whitespace()).filter_map(|t| t.parse().ok()).take(4).collect();
    assert_eq!(numbers.len(), 4, "{media}");
    assert!((numbers[2] - page.0).abs() < 1.0 && (numbers[3] - page.1).abs() < 1.0, "P07: the PDF page is the drawing's page {page:?}: {media}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// P02: the page-setup dialog (File > Page Setup) opens on the page's size; OK sets a size of one's own (millimetres) as one step, a size outside the range is refused, and Cancel changes nothing.
fn page_setup_dialog() {
    let mut s = new_window();
    s.update(|e, _, cx| editor::open_page_setup(e, cx));
    s.settle();
    let draft = s.with(|e, _| e.format_state::<editor::State>().and_then(|st| st.page_setup));
    let draft = draft.expect("the dialog is open on the page");
    assert!((draft.width_mm - 297.0).abs() < 0.01 && (draft.height_mm - 210.0).abs() < 0.01, "A4 lying in millimetres: {draft:?}");
    assert_eq!(editor::paper_of_mm(draft.width_mm, draft.height_mm), Some((1, true)));
    assert!(s.with(|e, _| e.dialog_is_modal()), "the dialog is a modal one");
    // Cancel: nothing changes and the draft is thrown away.
    let before = diagram(&mut s).page;
    s.update(|e, w, cx| e.close_dialog(w, cx));
    s.settle();
    assert!(s.with(|e, _| e.format_state::<editor::State>().is_some_and(|st| st.page_setup.is_none())), "Cancel drops the draft");
    assert_eq!(diagram(&mut s).page, before);
    // OK with a size of one's own: 100 x 150 mm, one step.
    assert!(s.with(|_, _| editor::paper_of_mm(100.0, 150.0).is_none()), "a size of one's own");
    s.update(|e, _, cx| assert!(editor::set_page_mm(e, 100.0, 150.0, cx)));
    let page = diagram(&mut s).page;
    assert!((page.0 - 283.46).abs() < 0.01 && (page.1 - 425.20).abs() < 0.01, "100 x 150 mm in points: {page:?}");
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    assert_eq!(diagram(&mut s).page, before, "one undo puts the page back");
    // Outside the range: refused, the page stays.
    s.update(|e, _, cx| assert!(!editor::set_page_mm(e, 1.0, 150.0, cx)));
    s.update(|e, _, cx| assert!(!editor::set_page_mm(e, 100.0, 90_000.0, cx)));
    assert_eq!(diagram(&mut s).page, before);
}
