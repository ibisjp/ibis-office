// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0142 (design: `tasks/doc/test-design/K0142-continued.md`; the numbers are that document's): inserting a shape, a text box and a line is the same gesture on the three screens
//! (the document, the sheet, the slide): a cross, a drag, a release; the state after it; Esc and Enter; switching what is armed.

use super::Scenario;
#[allow(unused_imports)]
use crate::docx::ext::*;
use ibis_doc_model::{Block, FlowRunKind};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0142_t01_insert_is_a_cross_drag_and_release_on_every_screen", t01_insert),
        ("shell::k0142_t06_state_after_insert_and_undo_redo", t06_state_after_insert),
        ("shell::k0142_t07_reverse_drags_make_the_same_frame", t07_reverse_drags),
        ("shell::k0142_t08_switching_insert_modes", t08_switching),
        ("shell::k0142_t25_enter_places_nothing_and_the_mode_stays", t25_enter),
        ("shell::k0142_t02c_line_click_and_the_drag_threshold", t02c_threshold),
        ("shell::k0142_t10_t11_t12_t13_t15_the_cursor_over_a_shape_on_every_screen", t10_cursors),
        ("shell::k0142_t05_touch_insert_matches_the_mouse", t05_touch),
        ("shell::k0142_t14_t18_the_rotation_handle_in_white_and_light_blue_alike", t14_t18_rotation),
        ("shell::k0142_t16_cursor_table_for_every_kind", t16_every_kind),
        ("shell::k0142_t17_multiple_rotated_vertical_overlapping_and_grouped", t17_harder_shapes),
        ("shell::k0142_t17b_a_group_is_resized_and_turned_as_one", t17b_group_gestures),
    ]
}

/// None failing now (T16, T17 and T17b pass since the groups are one box on the three screens).
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

pub(crate) const SCREENS: [(&str, Kind); 3] = [("document", Kind::Document), ("sheet", Kind::Workbook), ("slide", Kind::Presentation)];

/// What can be inserted with a drag: (name, menu item that arms it). The line is the shared grid's (`shape_items::shape_tile_items`), which the three screens' 挿入 > 図形 use.
const INSERTS: [(&str, &str); 3] = [("shape", "shape.rect"), ("text box", "insert.text-box"), ("line", "docx.shape.line")];

/// A new file of `kind` in a 1200 x 900 window.
pub(crate) fn screen(kind: Kind) -> Scenario {
    let mut s = Scenario::start_view();
    s.size(1200.0, 900.0);
    s.update(|e, w, cx| e.new_file(kind, w, cx));
    s.settle();
    if kind == Kind::Document {
        // The caret in the text (the menus of a document act where it is).
        let (o, _) = s.with(|e, _| e.page_origin(0)).expect("the first page");
        s.click((f32::from(o.x) + 120.0, f32::from(o.y) + 100.0));
        s.settle();
    }
    s
}

/// A point of the page (the document's first page, the sheet, the slide) `dx`, `dy` pixels from a place inside it where shapes can be put.
pub(crate) fn page_point(s: &mut Scenario, kind: Kind, dx: f32, dy: f32) -> (f32, f32) {
    if kind == Kind::Document {
        let (o, _) = s.with(|e, _| e.page_origin(0)).expect("the first page");
        (f32::from(o.x) + 120.0 + dx, f32::from(o.y) + 200.0 + dy)
    } else {
        let (x, y) = s.with(|e, _| {
            let l = e.slide_layout().expect("laid out");
            (f32::from(l.origin.x + l.to_px(1_000_000)), f32::from(l.origin.y + l.to_px(1_000_000)))
        });
        (x + dx, y + dy)
    }
}

/// Pixels per EMU on the page of this screen.
pub(crate) fn px_per_emu(s: &mut Scenario, kind: Kind) -> f32 {
    if kind == Kind::Document {
        let (_, k) = s.with(|e, _| e.page_origin(0)).expect("the first page");
        k / 12_700.0
    } else {
        s.with(|e, _| {
            let l = e.slide_layout().expect("laid out");
            f32::from(l.to_px(12_700_000)) / 12_700_000.0
        })
    }
}

/// A shape of the screen: its id, its place (the document's: the anchor's offset) and size, in EMU.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placed {
    pub(crate) id: u64,
    pub(crate) x: i64,
    pub(crate) y: i64,
    pub(crate) w: i64,
    pub(crate) h: i64,
}

/// The shapes of the screen (the document's floating ones of its body; the sheet's and the slide's, without the sheet's grid).
pub(crate) fn placed(s: &mut Scenario) -> Vec<Placed> {
    s.with(|e, _| {
        if let Some(flow) = e.presentation().flow.as_ref() {
            let mut out = Vec::new();
            for b in &flow.body {
                if let Block::Paragraph(p) = b {
                    for r in &p.runs {
                        if let FlowRunKind::Shape(sh) = &r.kind
                            && let Some(fl) = sh.floating.as_ref()
                        {
                            out.push(Placed { id: sh.id.0, x: fl.offset_x, y: fl.offset_y, w: sh.frame.width, h: sh.frame.height });
                        }
                    }
                }
            }
            out
        } else {
            e.slide()
                .shapes
                .iter()
                .filter(|sh| !matches!(sh.kind, ibis_doc_model::ShapeKind::Sheet(_) | ibis_doc_model::ShapeKind::Page { .. }))
                .map(|sh| Placed { id: sh.id.0, x: sh.frame.x, y: sh.frame.y, w: sh.frame.width, h: sh.frame.height })
                .collect()
        }
    })
}

/// The shape added since `before`.
fn added(s: &mut Scenario, before: &[Placed]) -> Vec<Placed> {
    placed(s).into_iter().filter(|p| !before.iter().any(|b| b.id == p.id)).collect()
}

/// Whether the text of a shape is being edited (light blue): the document's box, or the shell's text editing of the sheet and the slide.
pub(crate) fn editing_text(s: &mut Scenario) -> bool {
    s.with(|e, _| e.text_editing().is_some() || e.doc_state().is_some_and(|d| d.box_edit.is_some()))
}

/// Whether a shape is selected with white handles (selected, its text not edited).
pub(crate) fn white(s: &mut Scenario) -> bool {
    !editing_text(s) && s.with(|e, _| e.any_shape_selected())
}

/// The entries that arm `menu`: the menu bar's item, the same item through the command palette (its search runs the item's handler), and the toolbar's button where the screen has one.
fn arm(s: &mut Scenario, entry: &str, menu: &str) -> bool {
    match entry {
        "menu" => {
            s.menu(menu);
            true
        }
        "palette" => {
            let handler = s.with(|e, _| {
                let menus = e.menus();
                crate::shell::chrome::collect_searchable_menu_items(&menus).into_iter().find(|i| i.id == menu).and_then(|i| i.enabled().then_some(i.handler.clone()).flatten())
            });
            match handler {
                Some(h) => {
                    s.update(|e, w, cx| h(e, w, cx));
                    true
                }
                None => false,
            }
        }
        _ => false,
    }
}

/// T01: each of the three kinds, from the menu and the command palette, is a cross (the mode is on, nothing is placed yet), a drag (the frame follows) and a release (one shape of the
/// dragged size is placed and the mode is over), the same on the three screens.
fn t01_insert() {
    let mut missing = Vec::new();
    for (screen_name, kind) in SCREENS {
        for (what, menu) in INSERTS {
            for entry in ["menu", "palette"] {
                let label = format!("{screen_name} {what} from the {entry}");
                let mut s = screen(kind);
                let before = placed(&mut s);
                if !arm(&mut s, entry, menu) {
                    missing.push(label);
                    continue;
                }
                s.settle();
                assert!(s.with(|e, _| e.insert_mode_armed()), "{label}: the mode is on");
                assert_eq!(placed(&mut s).len(), before.len(), "{label}: arming places nothing");
                let from = page_point(&mut s, kind, 0.0, 0.0);
                let to = page_point(&mut s, kind, 150.0, 90.0);
                let mid = page_point(&mut s, kind, 60.0, 30.0);
                s.drag_through(&[from, mid, to]);
                s.settle();
                let new = added(&mut s, &before);
                assert_eq!(new.len(), 1, "{label}: the release placed one shape ({new:?})");
                assert!(s.with(|e, _| !e.insert_mode_armed()), "{label}: the mode is over");
                let k = px_per_emu(&mut s, kind);
                let (w, h) = (new[0].w as f32 * k, new[0].h as f32 * k);
                if what == "line" {
                    assert!((w - 150.0).abs() < 3.0 && (h - 90.0).abs() < 3.0, "{label}: the line spans the drag: {w} x {h} px");
                } else {
                    assert!((w - 150.0).abs() < 3.0 && (h - 90.0).abs() < 3.0, "{label}: the size is the dragged one: {w} x {h} px");
                }
            }
        }
    }
    println!("T01: entries not on a screen: {missing:?}");
    assert!(missing.is_empty(), "every screen offers the three from the menu and the palette: {missing:?}");
}

/// T06: right after the release a shape and a line are selected with white handles, a text box has its text edited (light blue); one undo takes it away, one redo puts it back.
fn t06_state_after_insert() {
    for (screen_name, kind) in SCREENS {
        for (what, menu) in INSERTS {
            let label = format!("{screen_name} {what}");
            let mut s = screen(kind);
            let before = placed(&mut s);
            s.menu(menu);
            let from = page_point(&mut s, kind, 0.0, 0.0);
            let to = page_point(&mut s, kind, 150.0, 90.0);
            s.drag(from, to);
            s.settle();
            assert_eq!(added(&mut s, &before).len(), 1, "{label}: placed");
            if what == "text box" {
                assert!(editing_text(&mut s), "{label}: its text is edited (light blue) after the release");
            } else {
                assert!(white(&mut s), "{label}: selected with white handles after the release");
            }
            // (A text box stays edited: Esc would leave it empty, and an empty text box is taken away when it is left, as Office's.)
            assert_eq!(s.menu_state("edit.undo").map(|m| m.0), Some(true), "{label}: 元に戻す is on after the insertion");
            s.menu("edit.undo");
            s.settle();
            assert_eq!(placed(&mut s).len(), before.len(), "{label}: one undo takes the insertion away");
            assert_eq!(s.menu_state("edit.redo").map(|m| m.0), Some(true), "{label}: やり直し is on after the undo");
            s.menu("edit.redo");
            s.settle();
            assert_eq!(placed(&mut s).len(), before.len() + 1, "{label}: one redo puts it back");
        }
    }
}

/// T07: a drag in each of the four directions over the same rectangle places the same frame (its place and size), on the three screens.
fn t07_reverse_drags() {
    for (screen_name, kind) in SCREENS {
        let mut frames = Vec::new();
        for (dir, (a, b)) in [("down-right", ((0.0, 0.0), (150.0, 90.0))), ("up-left", ((150.0, 90.0), (0.0, 0.0))), ("down-left", ((150.0, 0.0), (0.0, 90.0))), ("up-right", ((0.0, 90.0), (150.0, 0.0)))] {
            let mut s = screen(kind);
            let before = placed(&mut s);
            s.menu("shape.rect");
            let from = page_point(&mut s, kind, a.0, a.1);
            let to = page_point(&mut s, kind, b.0, b.1);
            s.drag(from, to);
            s.settle();
            let new = added(&mut s, &before);
            assert_eq!(new.len(), 1, "{screen_name} {dir}: placed");
            let k = px_per_emu(&mut s, kind);
            frames.push((dir, new[0], k));
        }
        let (_, first, k) = frames[0];
        for (dir, f, _) in &frames {
            let px = |v: i64| v as f32 * k;
            assert!(
                (px(f.x) - px(first.x)).abs() < 1.5 && (px(f.y) - px(first.y)).abs() < 1.5 && (px(f.w) - px(first.w)).abs() < 1.5 && (px(f.h) - px(first.h)).abs() < 1.5,
                "{screen_name} {dir}: the same frame as the drag down and right: {f:?} against {first:?}"
            );
        }
    }
}

/// T08: arming another kind while one is armed replaces it: the drag places only the last one armed, once, and the mode is over; no frame of the first is left.
fn t08_switching() {
    for (screen_name, kind) in SCREENS {
        for (first, second) in [("shape.rect", "insert.text-box"), ("insert.text-box", "shape.rect"), ("shape.rect", "docx.shape.line")] {
            let label = format!("{screen_name} {first} then {second}");
            let mut s = screen(kind);
            let before = placed(&mut s);
            s.menu(first);
            s.menu(second);
            s.settle();
            assert!(s.with(|e, _| e.insert_mode_armed()), "{label}: the mode is on");
            assert_eq!(placed(&mut s).len(), before.len(), "{label}: nothing placed by arming twice");
            let from = page_point(&mut s, kind, 0.0, 0.0);
            let to = page_point(&mut s, kind, 150.0, 90.0);
            s.drag(from, to);
            s.settle();
            assert_eq!(added(&mut s, &before).len(), 1, "{label}: one shape placed");
            assert!(s.with(|e, _| !e.insert_mode_armed()), "{label}: the mode is over");
            if second == "insert.text-box" {
                assert!(editing_text(&mut s), "{label}: the text box (the last armed) was placed");
            } else {
                assert!(white(&mut s), "{label}: a shape (the last armed) was placed, white");
            }
        }
    }
}

/// T25: Enter with something armed places nothing and the mode stays (Office's, measured 12-01), wherever the mouse is: inside the page, outside it, or not moved yet; Esc then ends the mode.
fn t25_enter() {
    for (screen_name, kind) in SCREENS {
        for mouse in ["not moved", "inside", "outside"] {
            let label = format!("{screen_name} mouse {mouse}");
            let mut s = screen(kind);
            let before = placed(&mut s);
            s.menu("shape.rect");
            match mouse {
                "inside" => {
                    let at = page_point(&mut s, kind, 40.0, 40.0);
                    s.hover(at);
                }
                "outside" => s.hover((1190.0, 890.0)),
                _ => {}
            }
            s.key("enter");
            s.settle();
            assert_eq!(placed(&mut s).len(), before.len(), "{label}: Enter placed nothing");
            assert!(s.with(|e, _| e.insert_mode_armed()), "{label}: the mode stays on");
            s.key("escape");
            s.settle();
            assert!(s.with(|e, _| !e.insert_mode_armed()), "{label}: Esc ended the mode");
            assert_eq!(placed(&mut s).len(), before.len(), "{label}: nothing placed");
        }
    }
}

/// T02c (measured in PowerPoint and Word, `K0142-office.md`): a press moved 0, 1 or 2 px is a click, and puts the click's 72 pt shape (a line: 72 pt down and right); 3 px is a drag
/// (Windows' drag rectangle, SM_CXDRAG = 4 px about the point; `shape_gesture::DRAG_THRESHOLD`), and puts the dragged size, never smaller than 0.05 in (3.6 pt) for a shape. The same on
/// the three screens.
fn t02c_threshold() {
    const CLICK: i64 = 914_400;
    const SMALLEST: i64 = 45_720;
    let mut wrong = Vec::new();
    for (screen_name, kind) in SCREENS {
        for (what, menu) in [("shape", "shape.rect"), ("line", "docx.shape.line")] {
            for d in [0.0f32, 1.0, 2.0, 3.0, 5.0, 8.0, 24.0] {
                let mut s = screen(kind);
                let before = placed(&mut s);
                s.menu(menu);
                let from = page_point(&mut s, kind, 0.0, 0.0);
                let to = if what == "line" { page_point(&mut s, kind, d, 0.0) } else { page_point(&mut s, kind, d, d) };
                if d == 0.0 {
                    s.click(from);
                } else {
                    s.drag(from, to);
                }
                s.settle();
                let new = added(&mut s, &before);
                let label = format!("{screen_name} {what} moved {d} px");
                let Some(p) = new.first().copied() else {
                    wrong.push(format!("{label}: nothing placed"));
                    continue;
                };
                let k = px_per_emu(&mut s, kind);
                let ok = if d < 3.0 {
                    (p.w, p.h) == (CLICK, CLICK)
                } else if what == "line" {
                    // (Office makes a line shorter than 0.05 in of length 0; this asks only that it is not the click's line.)
                    (d < 6.0 && (p.w, p.h) != (CLICK, CLICK)) || ((p.w as f32 * k - d).abs() < 1.5 && (p.h as f32 * k) < 1.5)
                } else {
                    let want = |px: f32| ((px / k) as i64).max(SMALLEST);
                    (p.w - want(d)).abs() as f32 * k < 1.5 && (p.h - want(d)).abs() as f32 * k < 1.5
                };
                if !ok {
                    wrong.push(format!("{label}: {} x {} EMU ({:.1} x {:.1} px)", p.w, p.h, p.w as f32 * k, p.h as f32 * k));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "the click, the threshold and the smallest size as Office's: {wrong:#?}");
}

/// The cursor the window asks for with the mouse at `at` (the paint after the move decides it).
pub(crate) fn cursor_at(s: &mut Scenario, at: (f32, f32)) -> gpui_kit::CursorStyle {
    s.hover(at);
    s.settle();
    s.hover(at);
    s.settle();
    s.update(|_, w, _| w.requested_cursor_style())
}

/// A rectangle 200 x 100 px dragged on the screen, its text "ab" typed and left: its frame on the screen (x, y, w, h in window pixels).
pub(crate) fn cursor_shape(kind: Kind) -> (Scenario, (f32, f32, f32, f32)) {
    let mut s = screen(kind);
    s.menu("shape.rect");
    let from = page_point(&mut s, kind, 0.0, 0.0);
    let to = page_point(&mut s, kind, 200.0, 100.0);
    s.drag(from, to);
    s.settle();
    (s, (from.0, from.1, to.0 - from.0, to.1 - from.1))
}

/// Takes the selection away: nothing selected, no text edited.
pub(crate) fn deselect(s: &mut Scenario) {
    for _ in 0..3 {
        if editing_text(s) || s.with(|e, _| e.any_shape_selected()) {
            s.key("escape");
            s.settle();
        }
    }
}

/// T10 (the frame: the move cursor of Office (T26), in every state, 1 px inside, on it, 1 px and the slop outside; not past the slop), T11 (white: the whole rectangle takes it, as a press there moves it, K0015),
/// T12 (light blue: an I beam inside, the move cursor on the frame), T13 (the handles of a white shape: the arrow of their direction), T15 (outside: not the hand; the insert mode: the cross, over the
/// shape too). The same on the three screens; every wrong cursor is collected and shown at once.
fn t10_cursors() {
    use crate::shell::selection_handles::{rotated_cursor, BORDER_SLOP_PX};
    use gpui_kit::CursorStyle;
    use ibis_doc_model::ResizeHandle;
    let wrong = std::cell::RefCell::new(Vec::new());
    for (screen_name, kind) in SCREENS {
        let (mut s, (x, y, w, h)) = cursor_shape(kind);
        let frame_points = [
            ("frame left, on it", (x, y + h / 4.0)),
            ("frame left, 1 px inside", (x + 1.0, y + h / 4.0)),
            ("frame left, 1 px outside", (x - 1.0, y + h / 4.0)),
            ("frame top, on it", (x + w / 4.0, y)),
            ("frame right, slop outside", (x + w + BORDER_SLOP_PX - 0.5, y + h * 0.75)),
        ];
        let far = ("past the slop", (x - BORDER_SLOP_PX - 3.0, y + h / 4.0));
        let check = |s: &mut Scenario, state: &str, label: &str, at: (f32, f32), want: &dyn Fn(CursorStyle) -> bool, said: &str| {
            let got = cursor_at(s, at);
            if !want(got) {
                wrong.borrow_mut().push(format!("{screen_name} {state} {label}: {got:?}, not {said}"));
            }
        };
        // White (selected right after the drag).
        assert!(white(&mut s), "{screen_name}: the rectangle is white after the drag");
        for (label, at) in frame_points {
            check(&mut s, "white", label, at, &|c| c == CursorStyle::Move, "the move cursor");
        }
        for (label, at) in [("centre", (x + w / 2.0, y + h / 2.0)), ("inside the corner", (x + 10.0, y + 10.0)), ("inside the end", (x + w - 10.0, y + h / 2.0 + 10.0))] {
            check(&mut s, "white", label, at, &|c| c == CursorStyle::Move, "the move cursor (T11)");
        }
        for handle in ResizeHandle::ALL {
            let (a, b) = handle.anchor();
            let at = (x + w * a as f32 / 2.0, y + h * b as f32 / 2.0);
            let want = rotated_cursor(handle, 0);
            check(&mut s, "white", &format!("handle {handle:?}"), at, &|c| c == want, &format!("{want:?}"));
        }
        check(&mut s, "white", far.0, far.1, &|c| c != CursorStyle::Move, "not the move cursor");
        // Light blue: the text edited (a double click on the body of the white shape, #366; typing on a white shape does nothing, K0132 T4/T5).
        s.double_click((x + w / 2.0, y + h / 2.0));
        s.settle();
        if editing_text(&mut s) {
            check(&mut s, "light blue", "centre", (x + w / 2.0, y + h / 2.0), &|c| c == CursorStyle::IBeam, "the I beam");
            for (label, at) in frame_points {
                check(&mut s, "light blue", label, at, &|c| c == CursorStyle::Move, "the move cursor");
            }
        } else {
            wrong.borrow_mut().push(format!("{screen_name}: a double click on the body of the white rectangle did not edit its text"));
        }
        // Nothing selected: the frame is the move cursor (it moves the shape), past the slop it is not.
        deselect(&mut s);
        for (label, at) in frame_points {
            check(&mut s, "not selected", label, at, &|c| c == CursorStyle::Move, "the move cursor");
        }
        check(&mut s, "not selected", far.0, far.1, &|c| c != CursorStyle::Move, "not the move cursor");
        // The insert mode: the cross, over the shape too.
        s.menu("shape.rect");
        s.settle();
        check(&mut s, "insert mode", "centre", (x + w / 2.0, y + h / 2.0), &|c| c == CursorStyle::Crosshair, "the cross");
        check(&mut s, "insert mode", "frame left", (x, y + h / 4.0), &|c| c == CursorStyle::Crosshair, "the cross");
        check(&mut s, "insert mode", "away", (x - 60.0, y + h + 60.0), &|c| c == CursorStyle::Crosshair, "the cross");
        s.key("escape");
    }
    let wrong = wrong.into_inner();
    assert!(wrong.is_empty(), "the cursors over a shape, the same on the three screens: {wrong:#?}");
}

/// T05: a finger does what the mouse does in the insert mode, on the three screens: a tap puts the click's 72 pt shape, a drag puts the dragged frame, a second finger that comes down
/// while the first drags gives the drag up and nothing is placed (`shell/gesture.rs`, #209).
fn t05_touch() {
    use gpui_kit::{point, px, TouchPhase};
    let mut wrong = Vec::new();
    for (screen_name, kind) in SCREENS {
        // A tap.
        let mut s = screen(kind);
        let before = placed(&mut s);
        s.menu("shape.rect");
        let at = page_point(&mut s, kind, 0.0, 0.0);
        s.finger_tap(at);
        s.settle();
        match added(&mut s, &before).first() {
            Some(p) if (p.w, p.h) == (crate::shell::shape_items::CLICK_SHAPE_SIZE, crate::shell::shape_items::CLICK_SHAPE_SIZE) => {}
            other => wrong.push(format!("{screen_name}: a tap put {other:?}, not the click's 72 pt square")),
        }
        // A drag.
        drop(s);
        let mut s = screen(kind);
        let before = placed(&mut s);
        s.menu("shape.rect");
        let from = page_point(&mut s, kind, 0.0, 0.0);
        let to = page_point(&mut s, kind, 160.0, 90.0);
        s.finger_drag(from, to, 320);
        let k = px_per_emu(&mut s, kind);
        match added(&mut s, &before).first() {
            Some(p) if (p.w as f32 * k - 160.0).abs() < 2.0 && (p.h as f32 * k - 90.0).abs() < 2.0 => {}
            other => wrong.push(format!("{screen_name}: a finger's drag of 160 x 90 px put {other:?}")),
        }
        // A second finger gives the drag up.
        drop(s);
        let mut s = screen(kind);
        let before = placed(&mut s);
        s.menu("shape.rect");
        let from = page_point(&mut s, kind, 0.0, 0.0);
        let p0 = point(px(from.0), px(from.1));
        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, p0)]);
        for i in 1..=8 {
            s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Moved, point(px(from.0 + 15.0 * i as f32), px(from.1 + 8.0 * i as f32)))]);
            s.advance_ms(16);
        }
        let second = point(px(from.0 + 300.0), px(from.1 + 200.0));
        s.dispatch(vec![Scenario::finger_event(2, TouchPhase::Started, second)]);
        s.advance_ms(30);
        s.dispatch(vec![Scenario::finger_event(2, TouchPhase::Ended, second)]);
        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Ended, point(px(from.0 + 120.0), px(from.1 + 64.0)))]);
        s.advance_ms(100);
        s.settle();
        let new = added(&mut s, &before);
        if !new.is_empty() {
            wrong.push(format!("{screen_name}: a second finger did not give the drag up: {new:?}"));
        }
    }
    assert!(wrong.is_empty(), "a finger in the insert mode, as the mouse, on the three screens: {wrong:#?}");
}

/// The largest turn of the shapes of the screen (60 000ths of a degree).
fn turn_of_shapes(s: &mut Scenario) -> i32 {
    s.with(|e, _| {
        if let Some(flow) = e.presentation().flow.as_ref() {
            let mut most = 0;
            for b in &flow.body {
                if let Block::Paragraph(p) = b {
                    for r in &p.runs {
                        if let FlowRunKind::Shape(sh) = &r.kind {
                            most = most.max(sh.rotation.abs());
                        }
                    }
                }
            }
            most
        } else {
            e.slide().shapes.iter().map(|sh| sh.rotation.abs()).max().unwrap_or(0)
        }
    })
}

/// T14 and T18: the rotation handle of a rectangle shows 22 px above the middle of its top edge in white and in light blue alike, on the three screens; the cursor there is the hand (Office's
/// turning cursor, T26, is in no system's set nor GPUI's, and no picture of our own is drawn: the user's rule "what a system lacks is not drawn", 2026-12-05), and a drag from it turns the shape.
fn t14_t18_rotation() {
    use gpui_kit::CursorStyle;
    let mut wrong = Vec::new();
    for (screen_name, kind) in SCREENS {
        for state in ["white", "light blue"] {
            let (mut s, (x, y, w, h)) = cursor_shape(kind);
            if state == "light blue" {
                s.double_click((x + w / 2.0, y + h / 2.0));
                s.settle();
                if !editing_text(&mut s) {
                    wrong.push(format!("{screen_name}: a double click on the body did not edit the text"));
                    continue;
                }
            }
            let handle = (x + w / 2.0, y - crate::shell::interaction::ROTATE_HANDLE_PX);
            let got = cursor_at(&mut s, handle);
            if got != CursorStyle::OpenHand {
                wrong.push(format!("{screen_name} {state}: the cursor on the rotation handle is {got:?}, not the hand (no handle there?)"));
            }
            let before = turn_of_shapes(&mut s);
            s.drag(handle, (x + w + 80.0, y + h / 2.0));
            s.settle();
            let after = turn_of_shapes(&mut s);
            if after == before {
                wrong.push(format!("{screen_name} {state}: a drag from the rotation handle did not turn the shape ({before} -> {after})"));
            }
        }
    }
    assert!(wrong.is_empty(), "the rotation handle, in white and light blue, on the three screens: {wrong:#?}");
}

/// A shape as the screen shows it: its kind, its frame in window pixels before its turn (x, y, w, h) and its turn (60 000ths of a degree).
#[derive(Clone, Copy, Debug)]
struct OnScreen {
    id: u64,
    what: &'static str,
    frame: (f32, f32, f32, f32),
    turn: i32,
}

fn kind_name(kind: &ibis_doc_model::ShapeKind) -> &'static str {
    use ibis_doc_model::ShapeKind as K;
    match kind {
        K::TextBox(_) => "text box",
        K::Auto(_) => "shape",
        K::Picture(_) => "picture",
        K::Line(_) => "line",
        K::Chart(_) => "chart",
        K::Placeholder(ibis_doc_model::Placeholder::Diagram) => "SmartArt",
        _ => "other",
    }
}

/// The shapes of the pages (the document's laid-out ones, its pictures in the text too) or of the sheet or the slide, with the frame of every group (the box of its leaves).
/// The window frame `(x, y, w, h)` of shape `id` as currently drawn on screen `kind`.
pub(crate) fn frame_of(s: &mut Scenario, kind: Kind, id: u64) -> (f32, f32, f32, f32) {
    shapes_on_screen(s, kind).into_iter().find(|o| o.id == id).map(|o| o.frame).unwrap_or_else(|| panic!("shape {id} not on screen {kind:?}"))
}

fn shapes_on_screen(s: &mut Scenario, kind: Kind) -> Vec<OnScreen> {
    if kind == Kind::Document {
        s.with(|e, _| {
            let Some(doc) = e.flow() else { return Vec::new() };
            let laid = crate::docx::flow_layout::pages(doc, &e.resources);
            let mut out = Vec::new();
            for (page, items) in laid.pages.iter().enumerate() {
                let Some((o, k)) = e.page_origin(page) else { continue };
                for item in &items.items {
                    let (id, what, x, y, w, h, turn) = match item {
                        crate::docx::flow_layout::Item::Shape { shape, x, y, w, h } => (shape.id.0, kind_name(&shape.kind), *x, *y, *w, *h, shape.rotation),
                        crate::docx::flow_layout::Item::Picture { x, y, w, h, .. } => (0, "inline picture", *x, *y, *w, *h, 0),
                        _ => continue,
                    };
                    out.push(OnScreen { id, what, frame: (f32::from(o.x) + x * k, f32::from(o.y) + y * k, w * k, h * k), turn });
                }
            }
            out
        })
    } else {
        s.with(|e, _| {
            let l = e.slide_layout().expect("laid out");
            let slide = e.slide();
            let on = |f: ibis_doc_model::EmuRect| (f32::from(l.origin.x + l.to_px(f.x)), f32::from(l.origin.y + l.to_px(f.y)), f32::from(l.to_px(f.width)), f32::from(l.to_px(f.height)));
            let mut out: Vec<OnScreen> = slide
                .shown_shapes()
                .filter(|sh| !matches!(sh.kind, ibis_doc_model::ShapeKind::Sheet(_) | ibis_doc_model::ShapeKind::Page { .. }))
                .map(|sh| OnScreen { id: sh.id.0, what: kind_name(&sh.kind), frame: on(sh.frame), turn: sh.rotation })
                .collect();
            for g in &slide.groups {
                let leaves: Vec<_> = g.leaf_shape_ids().into_iter().filter_map(|id| slide.shapes.iter().find(|sh| sh.id == id)).map(|sh| sh.frame).collect();
                if let (Some(x0), Some(y0), Some(x1), Some(y1)) = (
                    leaves.iter().map(|f| f.x).min(),
                    leaves.iter().map(|f| f.y).min(),
                    leaves.iter().map(|f| f.x + f.width).max(),
                    leaves.iter().map(|f| f.y + f.height).max(),
                ) {
                    out.push(OnScreen { id: 0, what: "group", frame: on(ibis_doc_model::EmuRect { x: x0, y: y0, width: x1 - x0, height: y1 - y0 }), turn: 0 });
                }
            }
            out
        })
    }
}

/// The point `(dx, dy)` pixels from the centre of `frame` before its turn, turned with the shape (clockwise, as OOXML turns).
fn turned((x, y, w, h): (f32, f32, f32, f32), turn: i32, (dx, dy): (f32, f32)) -> (f32, f32) {
    let t = (turn as f32 / 60_000.0).to_radians();
    (x + w / 2.0 + dx * t.cos() - dy * t.sin(), y + h / 2.0 + dx * t.sin() + dy * t.cos())
}

/// Whether `p` is inside the turned rectangle of `frame`.
fn inside_turned((x, y, w, h): (f32, f32, f32, f32), turn: i32, p: (f32, f32)) -> bool {
    let t = (-turn as f32 / 60_000.0).to_radians();
    let (dx, dy) = (p.0 - x - w / 2.0, p.1 - y - h / 2.0);
    let (u, v) = (dx * t.cos() - dy * t.sin(), dx * t.sin() + dy * t.cos());
    u.abs() <= w / 2.0 && v.abs() <= h / 2.0
}

/// Where the rotation handle is wanted (4 節): text boxes, shapes, floating pictures and groups have it; lines and pictures in the text do not; charts and SmartArt are recorded (未決 6).
#[derive(Clone, Copy, PartialEq)]
enum Turns {
    Yes,
    No,
    Recorded,
}

#[derive(Clone, Copy, PartialEq)]
enum WhiteBody {
    /// A shape whose interior selects on one click (an empty shape, a picture, a chart, SmartArt, a group): move cursor everywhere inside.
    Move,
    /// A text box, where one click anywhere inside edits text (#366 T24): I beam inside, move cursor on the frame.
    TextBox,
    /// A shape with centred letters (`k0116-vertical-shape.docx`, #366 T24): I beam on its letters in the centre, move cursor beside them and on the frame.
    LetteredCentre,
}

/// The white rows of 4 節 for one shape (selected, its text not edited): its frame takes the move cursor, its interior follows `#366` T24 (`body`), the 8 handles take the arrow of
/// their turned direction, the rotation handle the rotation cursor (`turns`), past the slop not the move cursor. Collects every wrong cursor into `wrong`, what was only recorded into `notes`.
fn white_rows(s: &mut Scenario, label: &str, frame: (f32, f32, f32, f32), turn: i32, turns: Turns, body: WhiteBody, wrong: &mut Vec<String>, notes: &mut Vec<String>) {
    use crate::shell::selection_handles::{rotated_cursor, BORDER_SLOP_PX};
    use gpui_kit::CursorStyle;
    use ibis_doc_model::ResizeHandle;
    let (_, _, w, h) = frame;
    let centre_want = match body {
        WhiteBody::Move => CursorStyle::Move,
        WhiteBody::TextBox | WhiteBody::LetteredCentre => CursorStyle::IBeam,
    };
    let corner_want = match body {
        WhiteBody::Move | WhiteBody::LetteredCentre => CursorStyle::Move,
        WhiteBody::TextBox => CursorStyle::IBeam,
    };
    let mut points = vec![
        ("centre", (0.0, 0.0), centre_want),
        ("frame left, on it", (-w / 2.0, -h / 4.0), CursorStyle::Move),
        ("frame top, on it", (-w / 4.0, -h / 2.0), CursorStyle::Move),
    ];
    if w > 40.0 && h > 40.0 {
        points.push(("inside the corner", (-w / 2.0 + 12.0, -h / 2.0 + 12.0), corner_want));
    }
    for (name, d, want) in points {
        let got = cursor_at(s, turned(frame, turn, d));
        if got != want {
            wrong.push(format!("{label} white {name}: {got:?}, not {want:?}"));
        }
    }
    for handle in ResizeHandle::ALL {
        let (a, b) = handle.anchor();
        let at = turned(frame, turn, ((a as f32 - 1.0) * w / 2.0, (b as f32 - 1.0) * h / 2.0));
        let want = rotated_cursor(handle, turn);
        let got = cursor_at(s, at);
        if got != want {
            wrong.push(format!("{label} white handle {handle:?}: {got:?}, not {want:?}"));
        }
    }
    let handle = turned(frame, turn, (0.0, -h / 2.0 - crate::shell::interaction::ROTATE_HANDLE_PX));
    let got = cursor_at(s, handle);
    match turns {
        Turns::Yes if got != CursorStyle::OpenHand => wrong.push(format!("{label} white rotation handle: {got:?}, not the rotation cursor (no handle?)")),
        Turns::No if got == CursorStyle::OpenHand => wrong.push(format!("{label} white: a rotation handle where none is wanted")),
        Turns::Recorded => notes.push(format!("{label}: the cursor where the rotation handle would be is {got:?}")),
        _ => {}
    }
    let far = turned(frame, turn, (-w / 2.0 - BORDER_SLOP_PX - 3.0, -h / 4.0));
    let got = cursor_at(s, far);
    if got == CursorStyle::Move {
        wrong.push(format!("{label} white past the slop: the move cursor"));
    }
}

/// The light blue rows (4 節): the I beam inside (a vertical one is allowed for vertical text, 未決 4), the move cursor on the frame.
fn light_blue_rows(s: &mut Scenario, label: &str, frame: (f32, f32, f32, f32), turn: i32, wrong: &mut Vec<String>, notes: &mut Vec<String>) {
    use gpui_kit::CursorStyle;
    let (_, _, w, h) = frame;
    match cursor_at(s, turned(frame, turn, (0.0, 0.0))) {
        CursorStyle::IBeam => {}
        CursorStyle::IBeamCursorForVerticalLayout => notes.push(format!("{label}: the vertical I beam")),
        got => wrong.push(format!("{label} light blue centre: {got:?}, not the I beam")),
    }
    for (name, d) in [("frame left, on it", (-w / 2.0, -h / 4.0)), ("frame top, on it", (-w / 4.0, -h / 2.0))] {
        let got = cursor_at(s, turned(frame, turn, d));
        if got != CursorStyle::Move {
            wrong.push(format!("{label} light blue {name}: {got:?}, not the move cursor"));
        }
    }
}

/// A shape of `menu` dragged from `(0, 0)` to `(w, h)` of the page: the screen and its frame as the screen shows it (the dragged frame if it is not found).
fn inserted(kind: Kind, menu: &str, (w, h): (f32, f32)) -> (Scenario, (f32, f32, f32, f32)) {
    let mut s = screen(kind);
    let f = drag_in(&mut s, kind, menu, (0.0, 0.0), (w, h));
    (s, f)
}

/// Drags a shape of `menu` from `a` to `b` of the page; its frame as the screen shows it: the shape that was not there before (a new slide's placeholders are), else the dragged frame.
pub(crate) fn drag_in(s: &mut Scenario, kind: Kind, menu: &str, a: (f32, f32), b: (f32, f32)) -> (f32, f32, f32, f32) {
    let before: Vec<(f32, f32, f32, f32)> = shapes_on_screen(s, kind).iter().map(|o| o.frame).collect();
    s.menu(menu);
    let from = page_point(s, kind, a.0, a.1);
    let to = page_point(s, kind, b.0, b.1);
    s.drag(from, to);
    s.settle();
    shapes_on_screen(s, kind).into_iter().map(|o| o.frame).find(|f| !before.contains(f)).unwrap_or((from.0, from.1, to.0 - from.0, to.1 - from.1))
}

/// Makes the selected shape white: Esc out of its text (K0132).
fn to_white(s: &mut Scenario) {
    if editing_text(s) {
        s.key("escape");
        s.settle();
    }
}

fn selected_count(s: &mut Scenario, kind: Kind) -> usize {
    s.with(|e, _| if kind == Kind::Document { e.all_selected_shapes().len() } else { e.selected_ids().len() })
}

/// The files with a picture, a chart and SmartArt on each screen (the document's first page, the sheet, the first slide).
fn fixture_of(kind: Kind, what: &str) -> &'static str {
    match (kind, what) {
        (Kind::Document, "picture") => "test/editing/docx-menu-states.docx",
        (Kind::Document, "chart") => "test/editing/docx-chart.docx",
        (Kind::Document, _) => "test/editing/docx-smartart-word-align.docx",
        (Kind::Workbook, _) => "test/editing/xlsx-smartart.xlsx",
        (_, "picture") => "test/editing/text-chain-all-in-first.pptx",
        (_, "chart") => "test/editing/pptx-menu-states.pptx",
        _ => "test/editing/pptx-smartart.pptx",
    }
}

/// Two rectangles, the second selected: `(0, 0)–a` and `b0–b1` of the page.
fn two_rects(kind: Kind, a: (f32, f32), b0: (f32, f32), b1: (f32, f32)) -> (Scenario, (f32, f32, f32, f32), (f32, f32, f32, f32)) {
    let (mut s, fa) = inserted(kind, "shape.rect", a);
    let fb = drag_in(&mut s, kind, "shape.rect", b0, b1);
    (s, fa, fb)
}

/// The group's command of the screen.
fn group_menu(kind: Kind) -> &'static str {
    match kind {
        Kind::Document => "docx.shape.group",
        Kind::Workbook => "xlsx.group-shapes.group",
        _ => "pptx.group",
    }
}

/// Two rectangles grouped and the group selected: the screen and the group's frame (the box of the two), or why it could not be made.
fn grouped(kind: Kind) -> Result<(Scenario, (f32, f32, f32, f32), (f32, f32, f32, f32)), String> {
    let (mut s, fa, fb) = two_rects(kind, (120.0, 80.0), (200.0, 120.0), (320.0, 200.0));
    to_white(&mut s);
    s.shift_click((fa.0 + fa.2 / 2.0, fa.1 + fa.3 / 2.0));
    s.settle();
    if selected_count(&mut s, kind) < 2 {
        return Err(format!("a Shift+click did not add the first rectangle to the selection ({} selected)", selected_count(&mut s, kind)));
    }
    s.menu(group_menu(kind));
    s.settle();
    if kind != Kind::Document && s.with(|e, _| e.slide().groups.is_empty()) {
        return Err(format!("{} made no group", group_menu(kind)));
    }
    deselect(&mut s);
    s.click((fa.0 + fa.2 / 2.0, fa.1 + fa.3 / 2.0));
    s.settle();
    to_white(&mut s);
    Ok((s, (fa.0, fa.1, fb.0 + fb.2 - fa.0, fb.1 + fb.3 - fa.1), fa))
}

/// T16: 4 節's table by kind, on the three screens: text box, shape, line, picture, chart, SmartArt, group. White: the whole rectangle and the frame take the move cursor (a line only
/// along itself), the handles their arrows, the rotation handle where the kind turns; light blue only for the kinds with text. Every failure is collected and shown at once.
fn t16_every_kind() {
    use gpui_kit::CursorStyle;
    let mut wrong = Vec::new();
    let mut notes = Vec::new();
    for (screen_name, kind) in SCREENS {
        // Text box and shape: white, then light blue.
        for (what, menu) in [("text box", "insert.text-box"), ("shape", "shape.rect")] {
            let (mut s, frame) = inserted(kind, menu, (200.0, 100.0));
            // A text box is given its text first (an empty new one may be taken away when it is left, as PowerPoint does; that is not this test's).
            if editing_text(&mut s) {
                s.type_text("ab");
                s.settle();
            }
            to_white(&mut s);
            let label = format!("{screen_name} {what}");
            if !white(&mut s) {
                wrong.push(format!("{label}: not white after Esc"));
                continue;
            }
            white_rows(&mut s, &label, frame, 0, Turns::Yes, if what == "text box" { WhiteBody::TextBox } else { WhiteBody::Move }, &mut wrong, &mut notes);
            s.double_click((frame.0 + frame.2 / 2.0, frame.1 + frame.3 / 2.0));
            s.settle();
            if editing_text(&mut s) {
                light_blue_rows(&mut s, &label, frame, 0, &mut wrong, &mut notes);
            } else {
                wrong.push(format!("{label}: a double click on the white body did not edit its text"));
            }
        }
        // Line: only along itself, its two ends, no rotation handle, no light blue.
        {
            let (mut s, (x, y, w, h)) = inserted(kind, "docx.shape.line", (200.0, 100.0));
            to_white(&mut s);
            let label = format!("{screen_name} line");
            let along = cursor_at(&mut s, (x + w / 2.0, y + h / 2.0));
            if along != CursorStyle::Move {
                wrong.push(format!("{label} white on the line: {along:?}, not the move cursor"));
            }
            let off = cursor_at(&mut s, (x + w * 0.8, y + h * 0.2));
            if off == CursorStyle::Move {
                wrong.push(format!("{label} white: the move cursor off the line inside its box (the whole rectangle)"));
            }
            for (end, at) in [("start", (x, y)), ("end", (x + w, y + h))] {
                let got = cursor_at(&mut s, at);
                if !matches!(got, CursorStyle::ResizeLeftRight | CursorStyle::ResizeUpDown | CursorStyle::ResizeUpLeftDownRight | CursorStyle::ResizeUpRightDownLeft | CursorStyle::Crosshair) {
                    wrong.push(format!("{label} white {end} handle: {got:?}, not an arrow"));
                }
            }
            let got = cursor_at(&mut s, (x + w / 2.0, y - crate::shell::interaction::ROTATE_HANDLE_PX));
            if got == CursorStyle::OpenHand {
                wrong.push(format!("{label}: a rotation handle on a line"));
            }
            s.click((x + w / 2.0, y + h / 2.0));
            s.settle();
            if editing_text(&mut s) {
                wrong.push(format!("{label}: light blue on a line (it has no text)"));
            }
        }
        // Picture, chart, SmartArt: from files.
        for what in ["picture", "chart", "SmartArt"] {
            let path = fixture_of(kind, what);
            let mut s = Scenario::open(path);
            s.size(1200.0, 900.0);
            if kind == Kind::Workbook && what == "SmartArt" {
                // At 96 pixels an inch (100% on Windows, #431) the sheet's SmartArt is larger than the window: shown a point a pixel.
                s.update(|e, window, cx| e.set_zoom(Some(72.0 / crate::shell::editor::SHEET_PX_PER_INCH_AT_100), window, cx));
            }
            s.settle();
            let shapes = shapes_on_screen(&mut s, kind);
            let visible = |o: &OnScreen| o.frame.0 > 30.0 && o.frame.1 > 60.0 && o.frame.0 + o.frame.2 < 1170.0 && o.frame.1 + o.frame.3 < 870.0 && o.frame.2 > 30.0 && o.frame.3 > 30.0;
            let wanted = |o: &OnScreen| o.what == what || (what == "picture" && o.what == "inline picture");
            let Some(found) = shapes.iter().copied().find(|o| wanted(o) && visible(o)) else {
                wrong.push(format!("{screen_name} {what}: none shown whole in the window from {path} ({:?})", shapes.iter().map(|o| o.what).collect::<Vec<_>>()));
                continue;
            };
            let label = format!("{screen_name} {}", found.what);
            let centre = turned(found.frame, found.turn, (0.0, 0.0));
            // The slide's SmartArt (pptx-smartart.pptx) has its middle on the top edge of a rectangle drawn over it: the click is put where only the SmartArt is (the press says
            // which shape a click is on, GitHub issue #366).
            let at = if kind == Kind::Presentation && what == "SmartArt" { turned(found.frame, found.turn, (-found.frame.2 * 0.4, -found.frame.3 * 0.4)) } else { centre };
            s.click(at);
            s.settle();
            to_white(&mut s);
            if !white(&mut s) {
                let drawn = if kind == Kind::Document { s.with(|e, _| e.all_selected_shapes().len()) } else { 0 };
                wrong.push(format!("{label} at {:?}: a click on it did not select it (the document's selected frames: {drawn})", found.frame));
                continue;
            }
            let turns = match found.what {
                "inline picture" => Turns::No,
                "picture" => Turns::Yes,
                // K0167: Office does not turn a chart, so it has no rotation handle (SmartArt is recorded until the design's T10).
                "chart" => Turns::No,
                _ => Turns::Recorded,
            };
            white_rows(&mut s, &label, found.frame, found.turn, turns, WhiteBody::Move, &mut wrong, &mut notes);
            s.click(at);
            s.settle();
            if editing_text(&mut s) {
                wrong.push(format!("{label}: light blue (it has no text of its own)"));
            }
        }
        // Group: the whole box of its members.
        match grouped(kind) {
            Ok((mut s, frame, _)) => {
                let label = format!("{screen_name} group");
                if white(&mut s) {
                    white_rows(&mut s, &label, frame, 0, Turns::Yes, WhiteBody::Move, &mut wrong, &mut notes);
                    let between = (frame.0 + frame.2 * 0.8, frame.1 + frame.3 * 0.15);
                    let got = cursor_at(&mut s, between);
                    if got != CursorStyle::Move {
                        wrong.push(format!("{label} white between its members: {got:?}, not the move cursor (the whole box)"));
                    }
                } else {
                    wrong.push(format!("{label}: a click on a member did not select the group"));
                }
            }
            Err(why) => wrong.push(format!("{screen_name} group: {why}")),
        }
    }
    eprintln!("K0142 T16 recorded: {notes:#?}");
    assert!(wrong.is_empty(), "the cursor table by kind, on the three screens: {wrong:#?}");
}

/// T17: several selected (each shape's own handles and body), a shape turned 30° (the turned frame and arrows; the corner of the unturned frame is outside), vertical text (the same
/// rows; the I beam may be the vertical one), overlapping shapes (the upper one is hit; handles of the selected one win over the body below) and a group (one box: its corners have
/// handles, its members' do not).
fn t17_harder_shapes() {
    use crate::shell::selection_handles::rotated_cursor;
    use gpui_kit::CursorStyle;
    use ibis_doc_model::ResizeHandle;
    let mut wrong = Vec::new();
    let mut notes = Vec::new();
    for (screen_name, kind) in SCREENS {
        // Several selected.
        {
            let (mut s, fa, fb) = two_rects(kind, (160.0, 80.0), (240.0, 160.0), (400.0, 240.0));
            to_white(&mut s);
            s.shift_click((fa.0 + fa.2 / 2.0, fa.1 + fa.3 / 2.0));
            s.settle();
            if selected_count(&mut s, kind) == 2 {
                for (name, f) in [("first", fa), ("second", fb)] {
                    white_rows(&mut s, &format!("{screen_name} several, the {name}"), f, 0, Turns::Yes, WhiteBody::Move, &mut wrong, &mut notes);
                }
            } else {
                wrong.push(format!("{screen_name} several: a Shift+click did not select both ({})", selected_count(&mut s, kind)));
            }
        }
        // Turned 30°.
        {
            let (mut s, (x, y, w, h)) = inserted(kind, "shape.rect", (200.0, 100.0));
            to_white(&mut s);
            let (cx, cy) = (x + w / 2.0, y + h / 2.0);
            let t = 30f32.to_radians();
            s.drag((cx, y - crate::shell::interaction::ROTATE_HANDLE_PX), (cx + 250.0 * t.sin(), cy - 250.0 * t.cos()));
            s.settle();
            let shown = shapes_on_screen(&mut s, kind);
            let (x0, y0) = (x, y);
            match shown.iter().copied().filter(|o| o.what == "shape").min_by(|p, q| {
                let d = |o: &OnScreen| (o.frame.0 - x0).abs() + (o.frame.1 - y0).abs();
                d(p).total_cmp(&d(q))
            }) {
                Some(o) if o.turn != 0 => {
                    let label = format!("{screen_name} turned {}°", o.turn as f32 / 60_000.0);
                    to_white(&mut s);
                    if !white(&mut s) {
                        wrong.push(format!("{label}: not selected after the turn"));
                    } else {
                        white_rows(&mut s, &label, o.frame, o.turn, Turns::Yes, WhiteBody::Move, &mut wrong, &mut notes);
                        let corner = (o.frame.0 + 3.0, o.frame.1 + 3.0);
                        if !inside_turned(o.frame, o.turn, corner) {
                            let got = cursor_at(&mut s, corner);
                            if got == CursorStyle::Move {
                                wrong.push(format!("{label}: the move cursor at the corner of the unturned frame (outside the turned one)"));
                            }
                        }
                        s.double_click(turned(o.frame, o.turn, (0.0, 0.0)));
                        s.settle();
                        if editing_text(&mut s) {
                            light_blue_rows(&mut s, &label, o.frame, o.turn, &mut wrong, &mut notes);
                        } else {
                            wrong.push(format!("{label}: a double click on the white body did not edit its text"));
                        }
                    }
                }
                other => wrong.push(format!("{screen_name}: a drag from the rotation handle did not turn the rectangle ({other:?})")),
            }
        }
        // Vertical text.
        {
            let (mut s, frame) = if kind == Kind::Document {
                let mut s = Scenario::open("test/editing/k0116-vertical-shape.docx");
                s.size(1200.0, 900.0);
                s.settle();
                let pick = |s: &mut Scenario| shapes_on_screen(s, kind).into_iter().find(|o| matches!(o.what, "text box" | "shape") && o.frame.2 > 30.0 && o.frame.3 > 30.0);
                // The shape is on a later page: the wheel brings it into the window (positive scrolls up).
                for _ in 0..40 {
                    match pick(&mut s) {
                        Some(o) if o.frame.1 + o.frame.3 > 860.0 => s.wheel((600.0, 450.0), -(o.frame.1 - 300.0).min(400.0)),
                        Some(o) if o.frame.1 < 80.0 => s.wheel((600.0, 450.0), 200.0),
                        _ => break,
                    }
                    s.settle();
                }
                let shapes = shapes_on_screen(&mut s, kind);
                match pick(&mut s) {
                    Some(o) => {
                        let f = o.frame;
                        s.click((f.0 + f.2 / 2.0, f.1 + f.3 / 2.0));
                        s.settle();
                        (s, f)
                    }
                    None => {
                        wrong.push(format!("{screen_name} vertical: no shape in k0116-vertical-shape.docx ({:?})", shapes.iter().map(|o| o.what).collect::<Vec<_>>()));
                        continue;
                    }
                }
            } else {
                let (mut s, f) = inserted(kind, "insert.text-box", (120.0, 200.0));
                s.type_text("ab");
                s.settle();
                s.menu(if kind == Kind::Workbook { "xlsx.text-direction.vertical" } else { "pptx.text.vertical" });
                s.settle();
                (s, f)
            };
            to_white(&mut s);
            let label = format!("{screen_name} vertical");
            if white(&mut s) {
                let body = if kind == Kind::Document { WhiteBody::LetteredCentre } else { WhiteBody::TextBox };
                white_rows(&mut s, &label, frame, 0, Turns::Yes, body, &mut wrong, &mut notes);
                s.double_click((frame.0 + frame.2 / 2.0, frame.1 + frame.3 / 2.0));
                s.settle();
                if editing_text(&mut s) {
                    light_blue_rows(&mut s, &label, frame, 0, &mut wrong, &mut notes);
                } else {
                    wrong.push(format!("{label}: a double click on the white body did not edit its text"));
                }
            } else {
                wrong.push(format!("{label}: the text box at {frame:?} is not selected"));
            }
        }
        // Overlapping: the second (upper) rectangle covers the first's bottom right.
        {
            let (mut s, fa, fb) = two_rects(kind, (200.0, 120.0), (100.0, 60.0), (300.0, 180.0));
            to_white(&mut s);
            let label = format!("{screen_name} overlapping");
            let upper_corner = (fb.0, fb.1);
            let got = cursor_at(&mut s, upper_corner);
            let want = rotated_cursor(ResizeHandle::TopLeft, 0);
            if got != want {
                wrong.push(format!("{label}: the upper one selected, its corner handle over the lower one's body is {got:?}, not {want:?}"));
            }
            // The lower one selected: its corner handle under the upper one's body still wins (the handles are drawn over the shapes).
            deselect(&mut s);
            s.click((fa.0 + 20.0, fa.1 + 20.0));
            s.settle();
            to_white(&mut s);
            let lower_corner = (fa.0 + fa.2, fa.1 + fa.3);
            let got = cursor_at(&mut s, lower_corner);
            let want = rotated_cursor(ResizeHandle::BottomRight, 0);
            if got != want {
                wrong.push(format!("{label}: the lower one selected, its corner handle under the upper one is {got:?}, not {want:?}"));
            }
            // A click where both are hits the upper one: its handle shows.
            deselect(&mut s);
            s.click(((fa.0 + fa.2 + fb.0) / 2.0, (fa.1 + fa.3 + fb.1) / 2.0));
            s.settle();
            to_white(&mut s);
            let got = cursor_at(&mut s, upper_corner);
            if got != rotated_cursor(ResizeHandle::TopLeft, 0) {
                wrong.push(format!("{label}: a click where both are did not select the upper one (its corner is {got:?})"));
            }
        }
        // A group: one box.
        match grouped(kind) {
            Ok((mut s, frame, fa)) => {
                let label = format!("{screen_name} group");
                for handle in [ResizeHandle::TopLeft, ResizeHandle::BottomRight] {
                    let (a, b) = handle.anchor();
                    let at = (frame.0 + frame.2 * a as f32 / 2.0, frame.1 + frame.3 * b as f32 / 2.0);
                    let got = cursor_at(&mut s, at);
                    if got != rotated_cursor(handle, 0) {
                        wrong.push(format!("{label}: the box's {handle:?} handle is {got:?}"));
                    }
                }
                let member_corner = (fa.0 + fa.2, fa.1 + fa.3);
                let got = cursor_at(&mut s, member_corner);
                if got != CursorStyle::Move {
                    wrong.push(format!("{label}: a member's own corner inside the box is {got:?}, not the move cursor (a handle of its own?)"));
                }
            }
            Err(why) => wrong.push(format!("{screen_name} group: {why}")),
        }
    }
    eprintln!("K0142 T17 recorded: {notes:#?}");
    assert!(wrong.is_empty(), "several, turned, vertical, overlapping and grouped shapes, on the three screens: {wrong:#?}");
}

/// T17b (指揮官 12-05): a group's box is resized by its handle and turned by its rotation handle as one, the same on the three screens: each shape keeps its place and size in
/// the box by the box's ratios (as Office scales a group's shapes), and each turns as much about the box's centre.
fn t17b_group_gestures() {
    let mut wrong = Vec::new();
    for (screen_name, kind) in SCREENS {
        let (mut s, (x, y, w, h), _) = match grouped(kind) {
            Ok(g) => g,
            Err(why) => {
                wrong.push(format!("{screen_name}: {why}"));
                continue;
            }
        };
        let inside = |o: &OnScreen| o.frame.0 >= x - 2.0 && o.frame.1 >= y - 2.0 && o.frame.0 + o.frame.2 <= x + w + 2.0 && o.frame.1 + o.frame.3 <= y + h + 2.0 && o.what == "shape";
        let before: Vec<OnScreen> = shapes_on_screen(&mut s, kind).into_iter().filter(inside).collect();
        if before.len() != 2 {
            wrong.push(format!("{screen_name}: {} shapes in the group's box, not 2", before.len()));
            continue;
        }
        // The box's bottom-right handle dragged 100 px right and 50 px down.
        s.drag((x + w, y + h), (x + w + 100.0, y + h + 50.0));
        s.settle();
        let (kx, ky) = ((w + 100.0) / w, (h + 50.0) / h);
        let after = shapes_on_screen(&mut s, kind);
        for b in &before {
            let Some(a) = after.iter().find(|a| a.id == b.id) else {
                wrong.push(format!("{screen_name}: shape {} is gone after the resize", b.id));
                continue;
            };
            let want = (x + (b.frame.0 - x) * kx, y + (b.frame.1 - y) * ky, b.frame.2 * kx, b.frame.3 * ky);
            let off = [(a.frame.0 - want.0).abs(), (a.frame.1 - want.1).abs(), (a.frame.2 - want.2).abs(), (a.frame.3 - want.3).abs()];
            if off.iter().any(|d| *d > 2.0) {
                wrong.push(format!("{screen_name}: after the box's resize shape {} is {:?}, not {want:?} (the box's ratios {kx:.3} x {ky:.3})", b.id, a.frame));
            }
        }
        // The rotation handle of the resized box turned a quarter right.
        let (nx, ny, nw, nh) = (x, y, w + 100.0, h + 50.0);
        let (cx, cy) = (nx + nw / 2.0, ny + nh / 2.0);
        let mid: Vec<OnScreen> = shapes_on_screen(&mut s, kind).into_iter().filter(|o| before.iter().any(|b| b.id == o.id)).collect();
        s.drag((cx, ny - crate::shell::interaction::ROTATE_HANDLE_PX), (cx + 300.0, cy));
        s.settle();
        let turned_now = shapes_on_screen(&mut s, kind);
        for m in &mid {
            let Some(a) = turned_now.iter().find(|a| a.id == m.id) else { continue };
            let centre = |o: &OnScreen| (o.frame.0 + o.frame.2 / 2.0, o.frame.1 + o.frame.3 / 2.0);
            let (mx, my) = centre(m);
            let want = (cx - (my - cy), cy + (mx - cx));
            let got = centre(a);
            if (a.turn - m.turn - 5_400_000).rem_euclid(21_600_000) != 0 || (got.0 - want.0).abs() > 3.0 || (got.1 - want.1).abs() > 3.0 {
                wrong.push(format!("{screen_name}: after a quarter turn of the box shape {} turns {} and its centre is {got:?}, not 5400000 and {want:?}", m.id, a.turn - m.turn));
            }
        }
    }
    assert!(wrong.is_empty(), "a group resized and turned as one, on the three screens: {wrong:#?}");
}
