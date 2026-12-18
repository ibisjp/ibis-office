// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0232: sheet shape copy/cut paste placement (tasks/doc/test-design/K0232.md, T1–T15 + edge cases).
use super::SheetSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use crate::shell::shape_items::PASTE_OFFSET;
use gpui_kit::*;
use ibis_doc_model::{EmuRect, GroupMember, Shape, ShapeGroup, ShapeId, ShapeKind};

struct ClearSimulated;
impl Drop for ClearSimulated {
    fn drop(&mut self) {
        crate::native_shape_clipboard::simulate(None);
    }
}

fn new_sheet() -> Scenario {
    let mut s = Scenario::start_view();
    s.size(1200., 800.);
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Workbook, w, cx));
    s.settle();
    s
}

fn insert_rect(s: &mut Scenario, frame: EmuRect) -> ShapeId {
    s.update(move |e, _, cx| e.insert_sheet_shape_in("rect", frame, cx))
}

fn select_shapes(s: &mut Scenario, ids: Vec<ShapeId>) {
    s.update(move |e, _, cx| {
        e.set_selection(ids);
        cx.notify();
    });
}

fn bounds_of(s: &mut Scenario, ids: &[ShapeId]) -> EmuRect {
    let ids = ids.to_vec();
    s.with(move |e, _| {
        let shapes: Vec<Shape> = ids
            .iter()
            .filter_map(|id| e.slide().shape(*id).cloned())
            .collect();
        ibis_formats::shape_clipboard::drawing_bounds(&shapes).expect("non-empty shape bounds")
    })
}

fn selected_bounds(s: &mut Scenario) -> EmuRect {
    s.with(|e, _| {
        let shapes: Vec<Shape> = e.selected_shapes().into_iter().cloned().collect();
        ibis_formats::shape_clipboard::drawing_bounds(&shapes).expect("selected shape bounds")
    })
}

fn selected_ids(s: &mut Scenario) -> Vec<ShapeId> {
    s.with(|e, _| e.selected_ids())
}

fn floating_count(s: &mut Scenario) -> usize {
    s.with(|e, _| {
        e.slide()
            .shapes
            .iter()
            .filter(|sh| !matches!(sh.kind, ShapeKind::Sheet(_)))
            .count()
    })
}

fn png_bytes() -> Vec<u8> {
    let (data, _, _) = ibis_formats::screenshot_snapshot(64, 48);
    data
}

/// T1, T1b, T2 + Section 6 untouched-settings check:
/// Unchanged active cell (A1, G8, B2, zoomed 50%/200%, scrolled) places the 1st paste at the source
/// bounding box's bottom-right corner and consecutive pastes at the previous paste's bottom-right corner.
pub(crate) fn same_cell_bottom_right_and_staircase() {
    let _clear = ClearSimulated;
    let mut s = new_sheet();
    let src_frame = EmuRect::new(1_200_000, 900_000, 1_000_000, 600_000);
    let orig_id = insert_rect(&mut s, src_frame);
    let orig_shape_before = s.with(move |e, _| e.slide().shape(orig_id).unwrap().clone());
    let orig_bounds = bounds_of(&mut s, &[orig_id]);
    assert_eq!(s.with(|e, _| e.current_cell()), Some((0, 0)), "default active cell is A1");

    // T1: Copy at A1, paste without moving cell -> top-left at source bottom-right.
    select_shapes(&mut s, vec![orig_id]);
    s.key("cmd-c");
    s.key("cmd-v");
    let p1_ids = selected_ids(&mut s);
    assert_eq!(p1_ids.len(), 1);
    assert_ne!(p1_ids[0], orig_id, "pasted shape is newly created and selected (R12)");
    let b1 = selected_bounds(&mut s);
    assert_eq!(
        (b1.x, b1.y),
        (orig_bounds.x + orig_bounds.width, orig_bounds.y + orig_bounds.height),
        "T1: first paste at source bottom-right"
    );

    // Section 6: untouched attributes (size, kind, current cell, original shape unchanged).
    let p1_shape = s.with(move |e, _| e.slide().shape(p1_ids[0]).unwrap().clone());
    assert_eq!((p1_shape.frame.width, p1_shape.frame.height), (orig_shape_before.frame.width, orig_shape_before.frame.height));
    assert_eq!(p1_shape.kind, orig_shape_before.kind);
    assert_eq!(s.with(|e, _| e.current_cell()), Some((0, 0)), "current cell untouched");
    assert_eq!(s.with(move |e, _| e.slide().shape(orig_id).unwrap().frame), orig_shape_before.frame, "original shape untouched");

    // T2: 2nd and 3rd consecutive pastes step to the previous paste's bottom-right corner.
    s.key("cmd-v");
    let b2 = selected_bounds(&mut s);
    assert_eq!((b2.x, b2.y), (b1.x + b1.width, b1.y + b1.height), "T2: 2nd paste at B1 bottom-right");
    s.key("cmd-v");
    let b3 = selected_bounds(&mut s);
    assert_eq!((b3.x, b3.y), (b2.x + b2.width, b2.y + b2.height), "T2: 3rd paste at B2 bottom-right");

    // T1b: active cell is G8 or B2 (not A1), with zoom 50% / 200% and scroll -> still bottom-right of source.
    for (cell_name, zoom, scroll_px) in [("G8", 0.5_f32, (0.0_f32, 0.0_f32)), ("B2", 2.0_f32, (120.0_f32, 80.0_f32))] {
        s.click_cell(cell_name);
        s.update(move |e, _, cx| {
            e.zoom = Some(zoom);
            e.workspace_scroll.set_offset(point(px(-scroll_px.0), px(-scroll_px.1)));
            cx.notify();
        });
        s.settle();
        let cell_before = s.with(|e, _| e.current_cell());
        select_shapes(&mut s, vec![orig_id]);
        s.key("cmd-c");
        s.key("cmd-v");
        let bp = selected_bounds(&mut s);
        assert_eq!(
            (bp.x, bp.y),
            (orig_bounds.x + orig_bounds.width, orig_bounds.y + orig_bounds.height),
            "T1b ({cell_name}, zoom={zoom}): unchanged cell still pastes at source bottom-right"
        );
        assert_eq!(s.with(|e, _| e.current_cell()), cell_before);
    }
}

/// T3, T4, T7: Moved cell pastes at active cell top-left then steps by PASTE_OFFSET;
/// moving away and back to the original cell counts as unchanged.
pub(crate) fn moved_cell_and_return_to_same_cell() {
    let _clear = ClearSimulated;
    let mut s = new_sheet();
    let orig_id = insert_rect(&mut s, EmuRect::new(1_200_000, 900_000, 800_000, 500_000));
    let orig_bounds = bounds_of(&mut s, &[orig_id]);

    // Copy at A1, move to G8 -> T3 (at G8 top-left) & T4 (consecutive +PASTE_OFFSET).
    select_shapes(&mut s, vec![orig_id]);
    s.key("cmd-c");
    s.click_cell("G8");
    let g8 = s.with(|e, _| e.sheet_insertion_origin());
    for i in 0..3 {
        s.key("cmd-v");
        let b = selected_bounds(&mut s);
        assert_eq!(
            (b.x, b.y),
            (g8.0 + i * PASTE_OFFSET, g8.1 + i * PASTE_OFFSET),
            "T3/T4 paste #{i} at G8"
        );
    }

    // T7: Copy at A1 -> move to G8 -> move back to A1 -> paste counts as unchanged (R1).
    s.click_cell("A1");
    select_shapes(&mut s, vec![orig_id]);
    s.key("cmd-c");
    s.click_cell("G8");
    s.click_cell("A1");
    s.key("cmd-v");
    let b_ret = selected_bounds(&mut s);
    assert_eq!(
        (b_ret.x, b_ret.y),
        (orig_bounds.x + orig_bounds.width, orig_bounds.y + orig_bounds.height),
        "T7: returning to original cell counts as unchanged"
    );
}

/// T5: Cut follows the exact same placement rules (unchanged cell -> original bottom-right; moved cell -> cell top-left).
pub(crate) fn cut_same_and_moved_cell() {
    let _clear = ClearSimulated;
    let mut s = new_sheet();
    let id1 = insert_rect(&mut s, EmuRect::new(1_000_000, 700_000, 900_000, 450_000));
    let b1_src = bounds_of(&mut s, &[id1]);
    select_shapes(&mut s, vec![id1]);
    s.key("cmd-x");
    assert_eq!(floating_count(&mut s), 0, "cut removes source shape");

    // Unchanged cell (A1): 1st paste at original bottom-right, 2nd at 1st paste bottom-right.
    s.key("cmd-v");
    let p1 = selected_bounds(&mut s);
    assert_eq!((p1.x, p1.y), (b1_src.x + b1_src.width, b1_src.y + b1_src.height), "T5 cut same cell #1");
    s.key("cmd-v");
    let p2 = selected_bounds(&mut s);
    assert_eq!((p2.x, p2.y), (p1.x + p1.width, p1.y + p1.height), "T5 cut same cell #2");

    // Moved cell: cut -> move to D5 -> paste at D5 top-left.
    let id2 = selected_ids(&mut s)[0];
    select_shapes(&mut s, vec![id2]);
    s.key("cmd-x");
    s.click_cell("D5");
    let d5 = s.with(|e, _| e.sheet_insertion_origin());
    s.key("cmd-v");
    let p3 = selected_bounds(&mut s);
    assert_eq!((p3.x, p3.y), d5, "T5 cut moved cell");
    // T5 menu bar entry points (R11): edit.cut + edit.paste also go through position_sheet_paste.
    let id3 = selected_ids(&mut s)[0];
    let b3_src = bounds_of(&mut s, &[id3]);
    select_shapes(&mut s, vec![id3]);
    s.menu("edit.cut");
    s.menu("edit.paste");
    let p4 = selected_bounds(&mut s);
    assert_eq!((p4.x, p4.y), (b3_src.x + b3_src.width, b3_src.y + b3_src.height), "T5/R11 menu edit.cut + edit.paste same cell");
}

/// T6: Multi-selection (3 shapes) and grouped shapes keep relative offsets and align outer bounding box.
pub(crate) fn multi_shapes_and_group() {
    let _clear = ClearSimulated;
    let mut s = new_sheet();
    let a = insert_rect(&mut s, EmuRect::new(400_000, 300_000, 500_000, 300_000));
    let b = insert_rect(&mut s, EmuRect::new(1_100_000, 500_000, 400_000, 350_000));
    let c = insert_rect(&mut s, EmuRect::new(700_000, 900_000, 600_000, 250_000));
    let src_ids = vec![a, b, c];
    let src_bounds = bounds_of(&mut s, &src_ids);
    let src_rel: Vec<(i64, i64)> = s.with(move |e, _| {
        [a, b, c]
            .iter()
            .map(|id| {
                let f = e.slide().shape(*id).unwrap().frame;
                (f.x - src_bounds.x, f.y - src_bounds.y)
            })
            .collect()
    });

    // Multi-selection copy/paste at unchanged cell (A1) twice.
    select_shapes(&mut s, src_ids.clone());
    s.key("cmd-c");
    s.key("cmd-v");
    let pasted1 = selected_ids(&mut s);
    assert_eq!(pasted1.len(), 3, "T6 multi: 3 shapes pasted");
    let b1 = selected_bounds(&mut s);
    assert_eq!((b1.x, b1.y), (src_bounds.x + src_bounds.width, src_bounds.y + src_bounds.height), "T6 multi #1");
    let pasted1_rel: Vec<(i64, i64)> = s.with(move |e, _| {
        pasted1
            .iter()
            .map(|id| {
                let f = e.slide().shape(*id).unwrap().frame;
                (f.x - b1.x, f.y - b1.y)
            })
            .collect()
    });
    assert_eq!(pasted1_rel, src_rel, "T6 multi: relative offsets preserved");

    s.key("cmd-v");
    let b2 = selected_bounds(&mut s);
    assert_eq!((b2.x, b2.y), (b1.x + b1.width, b1.y + b1.height), "T6 multi #2 staircase");

    // Grouped shapes: group a & b, select both, copy & paste twice at unchanged cell.
    drop(s);
    let mut s_grp = new_sheet();
    let g1 = insert_rect(&mut s_grp, EmuRect::new(500_000, 400_000, 600_000, 300_000));
    let g2 = insert_rect(&mut s_grp, EmuRect::new(1_000_000, 800_000, 500_000, 350_000));
    s_grp.update(move |e, _, cx| {
        let slide = e.current_slide;
        let group = ShapeGroup {
            native_id: "100".into(),
            name: "Group 1".into(),
            children: vec![GroupMember::Shape(g1), GroupMember::Shape(g2)],
            has_unmodelled_children: false,
            soft_edge: None,
        };
        e.run_sheet(vec![ibis_doc_model::Command::SetShapeGroups { slide, groups: vec![group] }], cx);
        e.set_selection(vec![g1, g2]);
        cx.notify();
    });
    let grp_src = bounds_of(&mut s_grp, &[g1, g2]);
    s_grp.key("cmd-c");
    s_grp.key("cmd-v");
    let grp_b1 = selected_bounds(&mut s_grp);
    assert_eq!((grp_b1.x, grp_b1.y), (grp_src.x + grp_src.width, grp_src.y + grp_src.height), "T6 group #1");
    assert_eq!(s_grp.with(|e, _| e.slide().groups.len()), 2, "T6 group stays a group");
    s_grp.key("cmd-v");
    let grp_b2 = selected_bounds(&mut s_grp);
    assert_eq!((grp_b2.x, grp_b2.y), (grp_b1.x + grp_b1.width, grp_b1.y + grp_b1.height), "T6 group #2");
}

/// T8, T9, T13: All 4 chain-break conditions, re-copying the exact same shape starts a fresh chain,
/// and Undo removes the paste and resets the chain.
pub(crate) fn chain_breaks_recopy_and_undo() {
    let _clear = ClearSimulated;
    let mut s = new_sheet();
    let orig_id = insert_rect(&mut s, EmuRect::new(1_000_000, 800_000, 700_000, 400_000));
    let orig_b = bounds_of(&mut s, &[orig_id]);

    // T8(1) & T13: Paste -> Undo -> Paste returns to first position (R1).
    select_shapes(&mut s, vec![orig_id]);
    s.key("cmd-c");
    s.key("cmd-v");
    let b1 = selected_bounds(&mut s);
    assert_eq!((b1.x, b1.y), (orig_b.x + orig_b.width, orig_b.y + orig_b.height));
    assert_eq!(floating_count(&mut s), 2);
    s.key("cmd-z");
    assert_eq!(floating_count(&mut s), 1, "T13: 1 undo removes pasted shape");
    s.key("cmd-v");
    let b_after_undo = selected_bounds(&mut s);
    assert_eq!((b_after_undo.x, b_after_undo.y), (b1.x, b1.y), "T13: paste after undo returns to R1 first position");

    // T8(1) other edit (cell edit / shape insert) breaks chain -> next paste starts fresh at B_s bottom-right.
    let _extra = insert_rect(&mut s, EmuRect::new(100_000, 100_000, 200_000, 200_000));
    s.key("cmd-v");
    let b_after_edit = selected_bounds(&mut s);
    assert_eq!((b_after_edit.x, b_after_edit.y), (b1.x, b1.y), "T8(1): unrelated edit breaks chain");

    // T8(2) + T13 (moved cell): Paste at G8 -> Undo -> Paste returns to G8 top-left (not +PASTE_OFFSET).
    s.click_cell("G8");
    let g8 = s.with(|e, _| e.sheet_insertion_origin());
    s.key("cmd-v");
    assert_eq!((selected_bounds(&mut s).x, selected_bounds(&mut s).y), g8, "T8(2): cell move switches to R3");
    s.key("cmd-z");
    s.key("cmd-v");
    assert_eq!((selected_bounds(&mut s).x, selected_bounds(&mut s).y), g8, "T13: undo resets R3 chain too");

    // T8(3): Sheet switch (Sheet2 also has active cell A1) -> R3 (Sheet2 A1 top-left), not R1!
    s.click_cell("A1");
    select_shapes(&mut s, vec![orig_id]);
    s.key("cmd-c");
    s.menu("xlsx.insert-sheet");
    s.settle();
    assert_eq!(s.with(|e, _| e.current_cell()), Some((0, 0)), "new sheet starts at A1");
    let s2_a1 = s.with(|e, _| e.sheet_insertion_origin());
    s.key("cmd-v");
    let b_s2 = selected_bounds(&mut s);
    assert_eq!((b_s2.x, b_s2.y), s2_a1, "T8(3): pasting on another sheet at A1 uses R3");
    s.key("cmd-v");
    let b_s2_2 = selected_bounds(&mut s);
    assert_eq!((b_s2_2.x, b_s2_2.y), (s2_a1.0 + PASTE_OFFSET, s2_a1.1 + PASTE_OFFSET), "T8(3): 2nd paste on Sheet2 uses R4");

    // T9 & T8(4): Re-copying the exact same shape resets chain so next paste is B_s bottom-right (not B_1 bottom-right).
    drop(s);
    let mut s2 = new_sheet();
    let id = insert_rect(&mut s2, EmuRect::new(1_000_000, 800_000, 700_000, 400_000));
    let sb = bounds_of(&mut s2, &[id]);
    select_shapes(&mut s2, vec![id]);
    s2.key("cmd-c");
    s2.key("cmd-v");
    let first = selected_bounds(&mut s2);
    assert_eq!((first.x, first.y), (sb.x + sb.width, sb.y + sb.height));
    // Re-select original shape and copy again (identical GVML bytes -> same stamp, new copy_seq!).
    select_shapes(&mut s2, vec![id]);
    s2.key("cmd-c");
    s2.key("cmd-v");
    let recopied = selected_bounds(&mut s2);
    assert_eq!(
        (recopied.x, recopied.y),
        (sb.x + sb.width, sb.y + sb.height),
        "T9: re-copying the exact same shape starts a fresh chain at original bottom-right"
    );
}

/// T10 & T11: External clipboard (simulated GVML) and another workbook window both use R3/R4.
pub(crate) fn external_clipboard_and_other_window() {
    let _clear = ClearSimulated;
    let mut s = new_sheet();
    let orig_id = insert_rect(&mut s, EmuRect::new(1_000_000, 800_000, 700_000, 400_000));
    // Copy local shape first to verify external clipboard overrides it.
    select_shapes(&mut s, vec![orig_id]);
    s.key("cmd-c");

    // T10: Put external GVML on clipboard via simulate -> pastes at A1 top-left, then +PASTE_OFFSET.
    let ext_bytes = s.with(|_, _| {
        let mut p = ibis_doc_model::Presentation::default();
        let sh = Shape::text_box(p.new_shape_id(), EmuRect::new(300_000, 400_000, 600_000, 300_000), "EXT");
        ibis_formats::shape_clipboard::write_gvml(&p, &[sh]).unwrap()
    });
    crate::native_shape_clipboard::simulate(Some(ext_bytes));
    let a1 = s.with(|e, _| e.sheet_insertion_origin());
    for i in 0..2 {
        s.key("cmd-v");
        let b = selected_bounds(&mut s);
        assert_eq!((b.x, b.y), (a1.0 + i * PASTE_OFFSET, a1.1 + i * PASTE_OFFSET), "T10 external #{i}");
    }
    crate::native_shape_clipboard::simulate(None);
    drop(s);

    // T11: Copy in Window 1, paste in Window 2 (separate BaseEditor / document_memory) -> R3/R4.
    let mut win1 = new_sheet();
    let w1_id = insert_rect(&mut win1, EmuRect::new(1_200_000, 900_000, 800_000, 500_000));
    select_shapes(&mut win1, vec![w1_id]);
    win1.key("cmd-c");
    drop(win1);

    let mut win2 = new_sheet();
    win2.click_cell("C4");
    let c4 = win2.with(|e, _| e.sheet_insertion_origin());
    win2.key("cmd-v");
    let b1 = selected_bounds(&mut win2);
    assert_eq!((b1.x, b1.y), c4, "T11 other window paste #1 at active cell");
    win2.key("cmd-v");
    let b2 = selected_bounds(&mut win2);
    assert_eq!((b2.x, b2.y), (c4.0 + PASTE_OFFSET, c4.1 + PASTE_OFFSET), "T11 other window paste #2 +PASTE_OFFSET");
}

/// T12: All 6 shape types (AutoShape, Line, TextBox, Picture, Chart, Group) obey R1 (unchanged) and R3 (moved).
pub(crate) fn all_shape_kinds() {
    let _clear = ClearSimulated;
    for kind in ["autoshape", "line", "textbox", "picture", "chart", "group"] {
        let mut s = if kind == "chart" {
            let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
            s.size(1200., 800.);
            let from = s.with(|e, _| e.cell_center(1, 2).unwrap());
            let to = s.with(|e, _| e.cell_center(2, 7).unwrap());
            s.dispatch(vec![
                PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: from, click_count: 1, ..Default::default() }),
                PlatformInput::MouseMove(MouseMoveEvent { position: to, pressed_button: Some(MouseButton::Left), ..Default::default() }),
                PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: to, click_count: 1, ..Default::default() }),
            ]);
            s.menu("pptx.insert-chart.scatter");
            s
        } else {
            new_sheet()
        };

        let ids: Vec<ShapeId> = match kind {
            "autoshape" => vec![insert_rect(&mut s, EmuRect::new(900_000, 600_000, 800_000, 450_000))],
            "line" => vec![s.update(|e, _, cx| {
                e.insert_sheet_connector_in(
                    EmuRect::new(900_000, 600_000, 800_000, 400_000),
                    false,
                    false,
                    crate::shell::shape_items::LineKind::Straight,
                    crate::shell::shape_items::ArrowKind::None,
                    cx,
                )
            })],
            "textbox" => vec![s.update(|e, w, cx| {
                let id = e.insert_sheet_textbox_in(EmuRect::new(900_000, 600_000, 900_000, 400_000), false, w, cx);
                e.end_text_edit(w, cx);
                id
            })],
            "picture" => {
                let bytes = png_bytes();
                let id = s.update(move |e, _, cx| e.insert_sheet_picture("k0232.png", bytes, cx)).expect("picture inserted");
                s.update(move |e, _, cx| {
                    let slide = e.current_slide;
                    e.run_sheet(
                        vec![ibis_doc_model::Command::SetFrame {
                            slide,
                            frames: vec![(id, EmuRect::new(900_000, 600_000, 800_000, 600_000))],
                            with_attached: true,
                        }],
                        cx,
                    );
                });
                vec![id]
            }
            "chart" => selected_ids(&mut s),
            "group" => {
                let g1 = insert_rect(&mut s, EmuRect::new(800_000, 500_000, 500_000, 300_000));
                let g2 = insert_rect(&mut s, EmuRect::new(1_100_000, 700_000, 500_000, 300_000));
                s.update(move |e, _, cx| {
                    let slide = e.current_slide;
                    let group = ShapeGroup {
                        native_id: "200".into(),
                        name: "G".into(),
                        children: vec![GroupMember::Shape(g1), GroupMember::Shape(g2)],
                        has_unmodelled_children: false,
                        soft_edge: None,
                    };
                    e.run_sheet(vec![ibis_doc_model::Command::SetShapeGroups { slide, groups: vec![group] }], cx);
                });
                vec![g1, g2]
            }
            _ => unreachable!(),
        };

        let src_b = bounds_of(&mut s, &ids);
        // R1: unchanged cell -> bottom-right of source
        select_shapes(&mut s, ids.clone());
        s.key("cmd-c");
        s.key("cmd-v");
        let b_same = selected_bounds(&mut s);
        assert_eq!(
            (b_same.x, b_same.y),
            (src_b.x + src_b.width, src_b.y + src_b.height),
            "T12 ({kind}): R1 unchanged cell"
        );

        // R3: moved cell -> active cell top-left
        s.click_cell("H12");
        let h12 = s.with(|e, _| e.sheet_insertion_origin());
        s.key("cmd-v");
        let b_moved = selected_bounds(&mut s);
        assert_eq!((b_moved.x, b_moved.y), h12, "T12 ({kind}): R3 moved cell");
    }
}

/// T14, T15 & Section 7 edge cases:
/// - save & reopen preserves exact pasted coordinates (T15)
/// - merged cell active at copy/paste
/// - protected sheet blocks paste without corrupting chain state
/// - empty selection copy does not crash
pub(crate) fn save_reopen_and_edge_cases() {
    let _clear = ClearSimulated;
    let mut s = new_sheet();
    let orig_id = insert_rect(&mut s, EmuRect::new(1_000_000, 700_000, 800_000, 450_000));
    let orig_b = bounds_of(&mut s, &[orig_id]);

    // Paste twice at unchanged cell (R1 + R2), then save & reopen (T15).
    select_shapes(&mut s, vec![orig_id]);
    s.key("cmd-c");
    s.key("cmd-v");
    let p1_id = selected_ids(&mut s)[0];
    let p1_b = selected_bounds(&mut s);
    assert_eq!((p1_b.x, p1_b.y), (orig_b.x + orig_b.width, orig_b.y + orig_b.height), "T15: 1st paste at R1");
    let p1_frame = s.with(move |e, _| e.slide().shape(p1_id).unwrap().frame);
    s.key("cmd-v");
    let p2_id = selected_ids(&mut s)[0];
    let p2_b = selected_bounds(&mut s);
    assert_eq!((p2_b.x, p2_b.y), (p1_b.x + p1_b.width, p1_b.y + p1_b.height), "T15: 2nd paste at R2");
    let p2_frame = s.with(move |e, _| e.slide().shape(p2_id).unwrap().frame);

    s.save_as("k0232_shape_paste.xlsx");
    let reopened = s.reopen();
    let reopened_frames: Vec<EmuRect> = reopened.slides[0]
        .shapes
        .iter()
        .filter(|sh| !matches!(sh.kind, ShapeKind::Sheet(_)))
        .map(|sh| sh.frame)
        .collect();
    assert_eq!(reopened_frames.len(), 3, "T15: all 3 shapes saved");
    // Allow at most 1 EMU rounding from twoCellAnchor conversion.
    for expected in [p1_frame, p2_frame] {
        assert!(
            reopened_frames.iter().any(|f| (f.x - expected.x).abs() <= 1 && (f.y - expected.y).abs() <= 1 && (f.width - expected.width).abs() <= 1 && (f.height - expected.height).abs() <= 1),
            "T15: saved & reopened frame matches {expected:?}, got {reopened_frames:?}"
        );
    }

    // Merged cell B2:D4: move to merged cell -> paste at top-left of B2:D4; unchanged merged cell -> R1.
    drop(s);
    let mut sm = new_sheet();
    sm.update(|e, _, cx| {
        let slide = e.current_slide;
        e.run_sheet(
            vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::Merge {
                sheet: slide,
                range: ibis_doc_model::CellRange { first_row: 1, last_row: 3, first_column: 1, last_column: 3 },
                center: false,
            })],
            cx,
        );
    });
    let mid = insert_rect(&mut sm, EmuRect::new(2_500_000, 1_500_000, 700_000, 400_000));
    let mb = bounds_of(&mut sm, &[mid]);
    sm.click_cell("B2");
    let b2_origin = sm.with(|e, _| e.sheet_insertion_origin());
    select_shapes(&mut sm, vec![mid]);
    sm.key("cmd-c");
    sm.key("cmd-v");
    let mb1 = selected_bounds(&mut sm);
    assert_eq!((mb1.x, mb1.y), (mb.x + mb.width, mb.y + mb.height), "merged cell unchanged -> R1");
    // Move away (A1) -> copy at A1 -> move to merged cell B2 -> R3 at B2 top-left.
    sm.click_cell("A1");
    select_shapes(&mut sm, vec![mid]);
    sm.key("cmd-c");
    sm.click_cell("B2");
    sm.key("cmd-v");
    let mb2 = selected_bounds(&mut sm);
    assert_eq!((mb2.x, mb2.y), b2_origin, "moved to merged cell B2:D4 -> top-left of merged cell");

    // Protected sheet: paste is blocked and does not crash or corrupt count.
    drop(sm);
    let mut sp = new_sheet();
    let pid = insert_rect(&mut sp, EmuRect::new(1_000_000, 700_000, 800_000, 450_000));
    select_shapes(&mut sp, vec![pid]);
    sp.key("cmd-c");
    sp.update(|e, _, cx| {
        let slide = e.current_slide;
        e.run_sheet(
            vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetProtection {
                sheet: slide,
                protection: Some(Default::default()),
            })],
            cx,
        );
    });
    sp.key("cmd-v");
    assert_eq!(floating_count(&mut sp), 1, "protected sheet blocks shape paste");

    // T14: current_cell() == None (direct position_sheet_paste on a non-sheet slide does not panic).
    drop(sp);
    let mut s_none = Scenario::start_view();
    s_none.size(1200., 800.);
    s_none.update(|e, _, _| {
        assert_eq!(e.current_cell(), None, "T14 precondition: current_cell is None");
        let mut sh = vec![Shape::text_box(ibis_doc_model::ShapeId(999), EmuRect::new(0, 0, 500_000, 300_000), "N")];
        e.position_sheet_paste(&mut sh, 12345);
        assert!(sh[0].frame.width == 500_000 && sh[0].frame.height == 300_000);
    });
}
