// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #478 (design: `tasks/doc/test-design/issue-478.md`; the numbers are that document's): drawing a line and a shape with Shift, dragging an end of a line past its
//! other end, keeping its angle with Shift, and dragging a copy of a shape with Option (macOS) or Ctrl (Windows, Linux). Everything is done with the mouse on what is drawn and
//! read back from the shapes; no function of the implementation is named.

use super::Scenario;
use super::k0142_gestures::{SCREENS, page_point, px_per_emu, screen};
use gpui_kit::{Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, PlatformInput, point, px};
use ibis_doc_model::{Block, FlowRunKind, ShapeKind};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue478_g01_a_line_drawn_without_shift_ends_at_the_pointer", g01_no_shift_line),
        ("shell::issue478_g02_an_end_dragged_short_of_the_other_moves_only_that_end", g02_end_inside),
        ("shell::issue478_g03_a_drag_without_keys_moves_and_copies_nothing", g03_plain_move),
        ("shell::issue478_g04_shift_on_the_sheet_and_the_slide", g04_shift_other_screens),
        ("shell::issue478_t01_shift_draws_a_line_flat_upright_or_at_45", t01_shift_line),
        ("shell::issue478_t02_shift_draws_as_wide_as_tall", t02_shift_square),
        ("shell::issue478_t03_either_end_goes_past_the_other_document", t03_document),
        ("shell::issue478_t04_either_end_goes_past_the_other_sheet", t04_sheet),
        ("shell::issue478_t05_either_end_goes_past_the_other_slide", t05_slide),
        ("shell::issue478_t06_a_flat_and_an_upright_line_can_be_tilted", t06_flat_and_upright),
        ("shell::issue478_t07_shift_keeps_the_angle_of_a_line", t07_keep_angle),
        ("shell::issue478_t08_the_copy_key_drags_a_copy", t08_copy_drag),
        ("shell::issue478_t09_the_copy_key_with_shift_copies_along_one_axis", t09_copy_axis),
        ("shell::issue478_t10_the_copy_key_copies_all_the_selected_shapes", t10_copy_many),
        ("shell::issue478_t11_esc_during_the_copy_drag_copies_nothing", t11_copy_escape),
        ("shell::issue478_t12_saved_and_opened_again", t12_saved),
        ("shell::issue478_t14_shift_turns_a_line_at_half_and_a_shape_takes_its_longer_side", t14_shift_rules),
        ("shell::issue478_t15_the_copy_key_pressed_or_let_go_in_the_middle_of_the_drag", t15_copy_key_mid_drag),
        ("shell::issue478_t16_copies_and_ends_of_each_kind_of_shape", t16_kinds),
    ]
}

/// None waits for the implementation any more.
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

const SHIFT: Modifiers = Modifiers { shift: true, control: false, alt: false, platform: false, function: false };

/// The key that drags a copy: Option on a Mac (⌃ is the right click there), Ctrl elsewhere.
fn copy_key(shift: bool) -> Modifiers {
    let mac = cfg!(target_os = "macos");
    Modifiers { alt: mac, control: !mac, shift, ..Default::default() }
}

/// A shape as the file has it, its two ends in pixels at the zoom shown: `a` where a line begins, `b` where it ends (a shape's corners).
#[derive(Clone, Debug, PartialEq)]
struct Ends {
    id: u64,
    a: (f32, f32),
    b: (f32, f32),
    line: bool,
    /// Everything of the shape but its id, place, size and flips.
    rest: String,
}

fn shapes(s: &mut Scenario, kind: Kind) -> Vec<Ends> {
    let k = px_per_emu(s, kind);
    let of = |sh: &ibis_doc_model::Shape, x: i64, y: i64| {
        let (l, t, r, b) = (x as f32 * k, y as f32 * k, (x + sh.frame.width) as f32 * k, (y + sh.frame.height) as f32 * k);
        let (x0, x1) = if sh.flip_h { (r, l) } else { (l, r) };
        let (y0, y1) = if sh.flip_v { (b, t) } else { (t, b) };
        Ends { id: sh.id.0, a: (x0, y0), b: (x1, y1), line: matches!(sh.kind, ShapeKind::Line(_)), rest: format!("{} {:?}", sh.rotation, sh.kind) }
    };
    s.with(|e, _| match e.presentation().flow.as_ref() {
        Some(flow) => flow
            .body
            .iter()
            .filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None })
            .flat_map(|p| p.runs.iter())
            .filter_map(|r| if let FlowRunKind::Shape(sh) = &r.kind { sh.floating.as_ref().map(|f| of(sh, f.offset_x, f.offset_y)) } else { None })
            .collect(),
        None => e.slide().shapes.iter().filter(|sh| !matches!(sh.kind, ShapeKind::Sheet(_) | ShapeKind::Page { .. })).map(|sh| of(sh, sh.frame.x, sh.frame.y)).collect(),
    })
}

fn added(s: &mut Scenario, kind: Kind, before: &[Ends]) -> Ends {
    let new: Vec<Ends> = shapes(s, kind).into_iter().filter(|x| !before.iter().any(|b| b.id == x.id)).collect();
    assert_eq!(new.len(), 1, "one shape was placed: {new:?}");
    new[0].clone()
}

/// Draw what `menu` arms from `a` to `b` (pixels from the place of `page_point`), with `keys` held.
fn draw(s: &mut Scenario, kind: Kind, menu: &str, a: (f32, f32), b: (f32, f32), keys: Modifiers) -> Ends {
    let before = shapes(s, kind);
    s.menu(menu);
    drag(s, kind, a, b, keys);
    added(s, kind, &before)
}

fn drag(s: &mut Scenario, kind: Kind, a: (f32, f32), b: (f32, f32), keys: Modifiers) {
    let (from, to) = (page_point(s, kind, a.0, a.1), page_point(s, kind, b.0, b.1));
    s.modifiers_changed(keys);
    s.drag_with(from, to, keys);
    s.modifiers_changed(Modifiers::default());
    s.settle();
}

fn the(s: &mut Scenario, kind: Kind, id: u64) -> Ends {
    shapes(s, kind).into_iter().find(|x| x.id == id).unwrap_or_else(|| panic!("shape {id} is there"))
}

fn near(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() < 2.0 && (a.1 - b.1).abs() < 2.0
}

fn plus(a: (f32, f32), d: (f32, f32)) -> (f32, f32) {
    (a.0 + d.0, a.1 + d.1)
}

fn minus(a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    (a.0 - b.0, a.1 - b.1)
}

const LINE: &str = "docx.shape.line";
const ARROW: &str = "docx.shape.arrow";
const RECT: &str = "shape.rect";
const ELLIPSE: &str = "shape.ellipse";

/// Drags a few degrees off the 8 directions, where steps of 45° (and of 15°) both take the nearest of them: (the drag, the direction's signs).
const DIRECTIONS: [((f32, f32), (f32, f32)); 8] = [
    ((160.0, 6.0), (1.0, 0.0)),
    ((-160.0, -6.0), (-1.0, 0.0)),
    ((6.0, 140.0), (0.0, 1.0)),
    ((-6.0, -140.0), (0.0, -1.0)),
    ((120.0, 112.0), (1.0, 1.0)),
    ((-112.0, -120.0), (-1.0, -1.0)),
    ((120.0, -112.0), (1.0, -1.0)),
    ((-112.0, 120.0), (-1.0, 1.0)),
];

fn check_shift_line(kind: Kind, name: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    for (d, sign) in DIRECTIONS {
        let mut s = screen(kind);
        let from = (200.0, 200.0);
        let line = draw(&mut s, kind, LINE, from, plus(from, d), SHIFT);
        let got = minus(line.b, line.a);
        let ok = match sign {
            (sx, 0.0) => got.1.abs() < 1.0 && got.0 * sx > 100.0,
            (0.0, sy) => got.0.abs() < 1.0 && got.1 * sy > 100.0,
            (sx, sy) => (got.0.abs() - got.1.abs()).abs() < 1.5 && got.0 * sx > 80.0 && got.1 * sy > 80.0,
        };
        if !ok {
            wrong.push(format!("{name}: Shift and a drag of {d:?} px drew a line of {got:?} px"));
        }
    }
    wrong
}

fn check_shift_square(kind: Kind, name: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    for menu in [RECT, ELLIPSE] {
        for d in [(180.0, 70.0), (-70.0, 180.0), (-180.0, -70.0), (70.0, -180.0)] {
            let mut s = screen(kind);
            let from = (220.0, 220.0);
            let got = draw(&mut s, kind, menu, from, plus(from, d), SHIFT);
            let (w, h) = ((got.b.0 - got.a.0).abs(), (got.b.1 - got.a.1).abs());
            if (w - h).abs() > 1.0 || w < 60.0 {
                wrong.push(format!("{name} {menu}: Shift and a drag of {d:?} px drew {w} x {h} px"));
            }
        }
    }
    wrong
}

/// G01: without Shift the line ends where the pointer is let go, in the 8 directions, on the three screens.
fn g01_no_shift_line() {
    for (name, kind) in SCREENS {
        for (d, _) in DIRECTIONS {
            let mut s = screen(kind);
            let line = draw(&mut s, kind, LINE, (200.0, 200.0), plus((200.0, 200.0), d), Modifiers::default());
            assert!(line.line && near(minus(line.b, line.a), d), "{name}: a drag of {d:?} drew {:?}", minus(line.b, line.a));
        }
    }
}

/// G02: an end dragged without passing the other: that end goes with the pointer, the other stays, nothing else of the line changes.
fn g02_end_inside() {
    for (name, kind) in SCREENS {
        for end in [false, true] {
            let mut s = screen(kind);
            let (a, b) = ((60.0, 60.0), (260.0, 200.0));
            let was = draw(&mut s, kind, LINE, a, b, Modifiers::default());
            let grab = if end { b } else { a };
            drag(&mut s, kind, grab, plus(grab, (30.0, 40.0)), Modifiers::default());
            let now = the(&mut s, kind, was.id);
            let (moved, was_moved, kept, was_kept) = if end { (now.b, was.b, now.a, was.a) } else { (now.a, was.a, now.b, was.b) };
            assert!(near(kept, was_kept) && near(moved, plus(was_moved, (30.0, 40.0))), "{name} end {end}: {was:?} to {now:?}");
            assert_eq!(now.rest, was.rest, "{name}: nothing else changed");
        }
    }
}

/// G03: a drag without a key moves the shape, its size and look kept, and makes no copy.
fn g03_plain_move() {
    for (name, kind) in SCREENS {
        let mut s = screen(kind);
        let was = draw(&mut s, kind, RECT, (40.0, 40.0), (160.0, 120.0), Modifiers::default());
        let count = shapes(&mut s, kind).len();
        drag(&mut s, kind, (100.0, 80.0), (190.0, 150.0), Modifiers::default());
        let now = the(&mut s, kind, was.id);
        assert_eq!(shapes(&mut s, kind).len(), count, "{name}: no copy");
        assert!(near(now.a, plus(was.a, (90.0, 70.0))) && near(now.b, plus(was.b, (90.0, 70.0))), "{name}: {was:?} to {now:?}");
        assert_eq!(now.rest, was.rest, "{name}");
    }
}

/// G04: the sheet and the slide draw with Shift as they did.
fn g04_shift_other_screens() {
    let mut wrong = Vec::new();
    for (name, kind) in &SCREENS[1..] {
        wrong.extend(check_shift_line(*kind, name));
        wrong.extend(check_shift_square(*kind, name));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T01: with Shift a line in the document is flat, upright or at 45°, the nearest to the drag.
fn t01_shift_line() {
    let wrong = check_shift_line(Kind::Document, "document");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T02: with Shift a rectangle and an ellipse in the document are as wide as they are tall, whichever way they are drawn.
fn t02_shift_square() {
    let wrong = check_shift_square(Kind::Document, "document");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Each end of a line drawn each of the four ways, dragged past the other end up or down, left or right, and both: the end is where the pointer is, the other has not moved,
/// a line's beginning stays its beginning (its arrow), and one undo puts it back.
fn check_past(kind: Kind, name: &str) {
    let mut wrong = Vec::new();
    for (a, b) in [((150.0, 150.0), (290.0, 250.0)), ((290.0, 250.0), (150.0, 150.0)), ((290.0, 150.0), (150.0, 250.0)), ((150.0, 250.0), (290.0, 150.0))] {
        for end in [false, true] {
            let (grab, other) = if end { (b, a) } else { (a, b) };
            // As far past the other end as it was before it: up or down, left or right, both.
            let past = (2.0 * other.0 - grab.0, 2.0 * other.1 - grab.1);
            for (what, to) in [("up or down", (grab.0, past.1)), ("left or right", (past.0, grab.1)), ("both", past)] {
                let mut s = screen(kind);
                let was = draw(&mut s, kind, LINE, a, b, Modifiers::default());
                drag(&mut s, kind, grab, to, Modifiers::default());
                let now = the(&mut s, kind, was.id);
                let d = minus(to, grab);
                let want = if end { (was.a, plus(was.b, d)) } else { (plus(was.a, d), was.b) };
                if !near(now.a, want.0) || !near(now.b, want.1) || now.rest != was.rest {
                    wrong.push(format!("{name} {a:?}-{b:?} end {end} past {what}: {:?}-{:?}, wanted {want:?}", now.a, now.b));
                    continue;
                }
                s.menu("edit.undo");
                s.settle();
                let back = the(&mut s, kind, was.id);
                assert_eq!(back, was, "{name}: one undo puts the line back");
            }
        }
    }
    assert!(wrong.is_empty(), "{} of 24: {wrong:#?}", wrong.len());
}

fn t03_document() {
    check_past(Kind::Document, "document");
}

fn t04_sheet() {
    check_past(Kind::Workbook, "sheet");
}

fn t05_slide() {
    check_past(Kind::Presentation, "slide");
}

/// T06: a line with no height (or no width) has its end dragged off it, to both sides.
fn t06_flat_and_upright() {
    let mut wrong = Vec::new();
    for (name, kind) in SCREENS {
        for (b, moves) in [((300.0, 150.0), [(0.0, -80.0), (0.0, 80.0)]), ((150.0, 300.0), [(-80.0, 0.0), (80.0, 0.0)])] {
            for d in moves {
                let mut s = screen(kind);
                let was = draw(&mut s, kind, LINE, (150.0, 150.0), b, Modifiers::default());
                drag(&mut s, kind, b, plus(b, d), Modifiers::default());
                let now = the(&mut s, kind, was.id);
                if !near(now.a, was.a) || !near(now.b, plus(was.b, d)) {
                    wrong.push(format!("{name} to {b:?} by {d:?}: {:?}-{:?} became {:?}-{:?}", was.a, was.b, now.a, now.b));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T07: Shift and an end of a line in the document: longer or shorter at the angle it had, the other end kept, for lines of every slant.
fn t07_keep_angle() {
    let mut wrong = Vec::new();
    for v in [(140.0, 100.0), (-140.0, 100.0), (140.0, -100.0), (60.0, 150.0), (150.0, 0.0), (0.0, 150.0)] {
        for end in [false, true] {
            for longer in [true, false] {
                let mut s = screen(Kind::Document);
                let (a, b) = ((220.0, 220.0), plus((220.0, 220.0), v));
                let was = draw(&mut s, Kind::Document, LINE, a, b, Modifiers::default());
                let grab = if end { b } else { a };
                let along = if end == longer { 0.4 } else { -0.4 };
                // Along the line, and 12 px off it (more than a hand strays).
                let to = plus(grab, (v.0 * along + 12.0, v.1 * along - 5.0));
                drag(&mut s, Kind::Document, grab, to, SHIFT);
                let now = the(&mut s, Kind::Document, was.id);
                let (d0, d1) = (minus(was.b, was.a), minus(now.b, now.a));
                let length = |d: (f32, f32)| d.0.hypot(d.1);
                // How far the new end is off the old line.
                let off = (d0.0 * d1.1 - d0.1 * d1.0).abs() / length(d0);
                let kept = if end { near(now.a, was.a) } else { near(now.b, was.b) };
                let ratio = length(d1) / length(d0);
                // Word's ratio (M3 of `tasks/doc/test-design/issue-478-office.md`): the smaller of the pointer's travel from the end that stays over the
                // line's, axis by axis (an axis the line has no extent on does not count).
                let fixed = if end { was.a } else { was.b };
                let (o, p) = (minus(if end { was.b } else { was.a }, fixed), minus(plus(to, minus(was.a, a)), fixed));
                let want = [(o.0, p.0), (o.1, p.1)].iter().filter(|(o, _)| o.abs() > 0.5).map(|(o, p)| p.abs() / o.abs()).fold(f32::INFINITY, f32::min);
                let sized = (ratio - want).abs() < 0.03 && if longer { ratio > 1.1 } else { ratio < 0.8 && ratio > 0.3 };
                if off > 1.5 || !kept || !sized || d0.0 * d1.0 + d0.1 * d1.1 <= 0.0 {
                    wrong.push(format!("line {v:?} end {end} longer {longer}: {d0:?} became {d1:?} ({off} px off, other end kept: {kept})"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} of 24: {wrong:#?}", wrong.len());
}

/// T08: a shape and a line dragged with the copy key: the original stays, a copy like it is where it was let go and is the one selected; one undo, one redo.
fn t08_copy_drag() {
    let mut wrong = Vec::new();
    for (name, kind) in SCREENS {
        for menu in [RECT, LINE] {
            let mut s = screen(kind);
            let was = draw(&mut s, kind, menu, (40.0, 40.0), (160.0, 120.0), Modifiers::default());
            let before = shapes(&mut s, kind);
            let d = (110.0, 130.0);
            drag(&mut s, kind, (100.0, 80.0), plus((100.0, 80.0), d), copy_key(false));
            let after = shapes(&mut s, kind);
            let copies: Vec<&Ends> = after.iter().filter(|x| !before.iter().any(|b| b.id == x.id)).collect();
            let stayed = after.iter().any(|x| *x == was);
            if copies.len() != 1 || !stayed || !near(copies[0].a, plus(was.a, d)) || !near(copies[0].b, plus(was.b, d)) || copies[0].rest != was.rest {
                wrong.push(format!("{name} {menu}: original stayed {stayed}, copies {copies:?} of {was:?}"));
                continue;
            }
            s.menu("edit.undo");
            s.settle();
            let undone = shapes(&mut s, kind);
            if undone != before {
                wrong.push(format!("{name} {menu}: one undo leaves {} shapes of {}", undone.len(), before.len()));
                continue;
            }
            s.menu("edit.redo");
            s.settle();
            if shapes(&mut s, kind) != after {
                wrong.push(format!("{name} {menu}: one redo does not put the copy back"));
            }
            // The copy is what is selected: again, and Delete takes the copy, not the original.
            drop(s);
            let mut s = screen(kind);
            let was = draw(&mut s, kind, menu, (40.0, 40.0), (160.0, 120.0), Modifiers::default());
            drag(&mut s, kind, (100.0, 80.0), plus((100.0, 80.0), d), copy_key(false));
            s.key("delete");
            s.settle();
            let left = shapes(&mut s, kind);
            if !left.contains(&was) || left.len() != before.len() {
                wrong.push(format!("{name} {menu}: Delete did not take the copy: {left:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T09: with Shift too, the copy is level with the original (dragged more sideways) or straight over or under it.
fn t09_copy_axis() {
    let mut wrong = Vec::new();
    for (name, kind) in SCREENS {
        for (d, want) in [((190.0, 30.0), (190.0, 0.0)), ((30.0, 190.0), (0.0, 190.0)), ((-120.0, 20.0), (-120.0, 0.0)), ((-20.0, -120.0), (0.0, -120.0))] {
            let mut s = screen(kind);
            let was = draw(&mut s, kind, RECT, (150.0, 150.0), (250.0, 220.0), Modifiers::default());
            let before = shapes(&mut s, kind);
            drag(&mut s, kind, (200.0, 185.0), plus((200.0, 185.0), d), copy_key(true));
            let after = shapes(&mut s, kind);
            let copies: Vec<&Ends> = after.iter().filter(|x| !before.iter().any(|b| b.id == x.id)).collect();
            if copies.len() != 1 || !after.contains(&was) || !near(copies[0].a, plus(was.a, want)) || !near(copies[0].b, plus(was.b, want)) {
                wrong.push(format!("{name} by {d:?}: copies {copies:?} of {was:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T10: two shapes selected: both are copied, as far apart as they were.
fn t10_copy_many() {
    let mut wrong = Vec::new();
    for (name, kind) in SCREENS {
        let mut s = screen(kind);
        let one = draw(&mut s, kind, RECT, (20.0, 20.0), (100.0, 80.0), Modifiers::default());
        let two = draw(&mut s, kind, RECT, (140.0, 40.0), (220.0, 100.0), Modifiers::default());
        let at = page_point(&mut s, kind, 60.0, 50.0);
        s.shift_click(at);
        s.settle();
        let before = shapes(&mut s, kind);
        let d = (40.0, 160.0);
        drag(&mut s, kind, (60.0, 50.0), plus((60.0, 50.0), d), copy_key(false));
        let after = shapes(&mut s, kind);
        let copies: Vec<&Ends> = after.iter().filter(|x| !before.iter().any(|b| b.id == x.id)).collect();
        let placed = |of: &Ends| copies.iter().any(|c| near(c.a, plus(of.a, d)) && near(c.b, plus(of.b, d)));
        if copies.len() != 2 || !after.contains(&one) || !after.contains(&two) || !placed(&one) || !placed(&two) {
            wrong.push(format!("{name}: {before:?} became {after:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T11: Esc with the button still down in a copy's drag: no copy, the original where it was, nothing to undo from the drag. (With T08's copy made by the same drag let go.)
fn t11_copy_escape() {
    for (name, kind) in SCREENS {
        for escape in [false, true] {
            let mut s = screen(kind);
            draw(&mut s, kind, RECT, (40.0, 40.0), (160.0, 120.0), Modifiers::default());
            let before = shapes(&mut s, kind);
            let (from, to) = (page_point(&mut s, kind, 100.0, 80.0), page_point(&mut s, kind, 200.0, 200.0));
            let (from, to, modifiers) = (point(px(from.0), px(from.1)), point(px(to.0), px(to.1)), copy_key(false));
            s.modifiers_changed(modifiers);
            s.dispatch(vec![
                PlatformInput::MouseMove(MouseMoveEvent { position: from, modifiers, ..Default::default() }),
                PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: from, click_count: 1, modifiers, ..Default::default() }),
                PlatformInput::MouseMove(MouseMoveEvent { position: to, pressed_button: Some(MouseButton::Left), modifiers, ..Default::default() }),
            ]);
            s.settle();
            if escape {
                s.key("escape");
            }
            s.dispatch(vec![PlatformInput::MouseUp(gpui_kit::MouseUpEvent { button: MouseButton::Left, position: to, click_count: 1, modifiers, ..Default::default() })]);
            s.modifiers_changed(Modifiers::default());
            s.settle();
            let after = shapes(&mut s, kind);
            if escape {
                assert_eq!(after, before, "{name}: Esc left everything as it was");
            } else {
                assert_eq!(after.len(), before.len() + 1, "{name}: let go, the drag made a copy");
            }
        }
    }
}

/// T12: a line whose end went past the other, and a copy, are the same after saving and opening again, with an id each.
fn t12_saved() {
    for (name, kind, extension) in [("document", Kind::Document, "docx"), ("sheet", Kind::Workbook, "xlsx"), ("slide", Kind::Presentation, "pptx")] {
        let mut s = screen(kind);
        draw(&mut s, kind, LINE, (150.0, 150.0), (290.0, 250.0), Modifiers::default());
        drag(&mut s, kind, (290.0, 250.0), (290.0, 50.0), Modifiers::default());
        draw(&mut s, kind, RECT, (40.0, 300.0), (140.0, 360.0), Modifiers::default());
        drag(&mut s, kind, (90.0, 330.0), (290.0, 350.0), copy_key(false));
        let was = shapes(&mut s, kind);
        assert_eq!(was.iter().filter(|x| !x.line).count(), if kind == Kind::Presentation { was.len() - 1 } else { 2 }, "{name}: a rectangle and its copy: {was:?}");
        let line = was.iter().find(|x| x.line).expect("the line");
        assert!(line.b.1 < line.a.1 - 90.0, "{name}: the line's end is over its beginning: {line:?}");
        let path = s.save_as(&format!("issue478-t12.{extension}"));
        drop(s);
        let mut s = Scenario::open(&path.to_string_lossy());
        s.size(1200.0, 900.0);
        s.settle();
        let k = px_per_emu(&mut s, kind);
        let now = shapes(&mut s, kind);
        assert_eq!(now.len(), was.len(), "{name}: all the shapes are back");
        let ids: std::collections::HashSet<u64> = now.iter().map(|x| x.id).collect();
        assert_eq!(ids.len(), now.len(), "{name}: each has its own id");
        for (w, n) in was.iter().zip(&now) {
            // (The window may show the file at another zoom: only the ways and the proportions are compared then.)
            let (dw, dn) = (minus(w.b, w.a), minus(n.b, n.a));
            assert!(dw.0 * dn.0 >= 0.0 && dw.1 * dn.1 >= 0.0 && (dw.0 * dn.1 - dw.1 * dn.0).abs() <= 3.0 * dw.0.hypot(dw.1), "{name}: {w:?} came back {n:?} (k {k})");
        }
    }
}

/// T14 (`tasks/doc/test-design/issue-478-office.md` M1, M2: Word, Excel and PowerPoint alike): with Shift a line stays flat while the drag goes
/// less than half as far down as across (26° flat, 27° at 45°; 63° at 45°, 64° upright), its length the drag's own axis (flat: across; 45°: the shorter
/// of the two); a rectangle takes the longer side of the drag (the line's 45° takes the shorter: they differ). On the three screens.
fn t14_shift_rules() {
    let mut wrong = Vec::new();
    for (name, kind) in SCREENS {
        // (drag, the line it draws)
        for (d, want) in [((180.0, -88.0), (180.0, 0.0)), ((178.0, -91.0), (91.0, -91.0)), ((91.0, -178.0), (91.0, -91.0)), ((88.0, -180.0), (0.0, -180.0)), ((-160.0, 70.0), (-160.0, 0.0))] {
            let mut s = screen(kind);
            let from = (200.0, 300.0);
            let line = draw(&mut s, kind, LINE, from, plus(from, d), SHIFT);
            let got = minus(line.b, line.a);
            if !near(got, want) {
                wrong.push(format!("{name}: Shift and a line dragged {d:?} drew {got:?}, wanted {want:?}"));
            }
        }
        for d in [(180.0, 70.0), (70.0, -180.0)] {
            let mut s = screen(kind);
            let from = (200.0, 300.0);
            let got = draw(&mut s, kind, RECT, from, plus(from, d), SHIFT);
            let (w, h) = ((got.b.0 - got.a.0).abs(), (got.b.1 - got.a.1).abs());
            if (w - 180.0).abs() > 1.5 || (h - 180.0).abs() > 1.5 {
                wrong.push(format!("{name}: Shift and a rectangle dragged {d:?} drew {w} x {h}, wanted the longer side 180"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Press at `a` with `at_press` held, go half way, change the keys to `mid`, go on to `b`; before the release the cursor kept and whether the
/// shape pressed is drawn where it was (`None` for the document, whose shape stays in both cases while the box goes with the drag); then let go.
fn drag_changing_keys(s: &mut Scenario, kind: Kind, a: (f32, f32), b: (f32, f32), at_press: Modifiers, mid: Modifiers, id: u64) -> (Option<gpui_kit::CursorStyle>, Option<bool>) {
    let (pa, pm, pb) = (page_point(s, kind, a.0, a.1), page_point(s, kind, (a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0), page_point(s, kind, b.0, b.1));
    let p = |q: (f32, f32)| point(px(q.0), px(q.1));
    s.modifiers_changed(at_press);
    s.dispatch(vec![
        PlatformInput::MouseMove(MouseMoveEvent { position: p(pa), modifiers: at_press, ..Default::default() }),
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: p(pa), click_count: 1, modifiers: at_press, ..Default::default() }),
        PlatformInput::MouseMove(MouseMoveEvent { position: p(pm), pressed_button: Some(MouseButton::Left), modifiers: at_press, ..Default::default() }),
    ]);
    s.settle();
    s.modifiers_changed(mid);
    s.dispatch(vec![PlatformInput::MouseMove(MouseMoveEvent { position: p(pb), pressed_button: Some(MouseButton::Left), modifiers: mid, ..Default::default() })]);
    s.settle();
    let cursor = s.with(|e, _| e.drag_cursor.kept());
    let stays = (kind != Kind::Document).then(|| s.with(|e, _| e.copying_shapes_now() && e.slide().shape(ibis_doc_model::ShapeId(id)).is_some()));
    s.dispatch(vec![PlatformInput::MouseUp(gpui_kit::MouseUpEvent { button: MouseButton::Left, position: p(pb), click_count: 1, modifiers: mid, ..Default::default() })]);
    s.modifiers_changed(Modifiers::default());
    s.settle();
    (cursor, stays)
}

/// T15 (M5): the copy key pressed in the middle of the drag, and held at the press but let go before the release. Word reads it at the press (the first moves,
/// the second copies), Excel and PowerPoint at the release (the first copies, the second moves). Before the release the cursor is the + exactly when the
/// release will copy, and on the sheet and the slide the shape stays drawn where it was exactly then (its outline goes with the drag).
fn t15_copy_key_mid_drag() {
    let mut wrong = Vec::new();
    for (name, kind) in SCREENS {
        let word = kind == Kind::Document;
        for (how, at_press, mid, copies) in [("pressed in the middle", Modifiers::default(), copy_key(false), !word), ("let go in the middle", copy_key(false), Modifiers::default(), word)] {
            let mut s = screen(kind);
            let was = draw(&mut s, kind, RECT, (40.0, 40.0), (160.0, 120.0), Modifiers::default());
            let before = shapes(&mut s, kind);
            let (cursor, stays) = drag_changing_keys(&mut s, kind, (100.0, 80.0), (220.0, 200.0), at_press, mid, was.id);
            let after = shapes(&mut s, kind);
            let copied = after.len() == before.len() + 1 && after.contains(&was);
            let moved = after.len() == before.len() && !after.contains(&was);
            let plus_cursor = cursor == Some(gpui_kit::CursorStyle::DragCopy);
            if copied != copies || (!copies && !moved) {
                wrong.push(format!("{name} {how}: copied {copied}, moved {moved}; wanted a copy {copies}"));
            }
            if plus_cursor != copies {
                wrong.push(format!("{name} {how}: the cursor before the release was {cursor:?}, the release copies {copies}"));
            }
            if let Some(stays) = stays
                && stays != copies
            {
                wrong.push(format!("{name} {how}: the shape drawn where it was {stays}, the release copies {copies}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T16: each kind of shape on the three screens: a line, an arrow, a rectangle and an ellipse dragged with the copy key are copied (one undo takes the copy
/// away); a line's and an arrow's end dragged past the other end goes there and turns the line over, and one undo puts it back.
fn t16_kinds() {
    let mut wrong = Vec::new();
    for (name, kind) in SCREENS {
        for menu in [LINE, ARROW, RECT, ELLIPSE] {
            let mut s = screen(kind);
            let was = draw(&mut s, kind, menu, (40.0, 40.0), (160.0, 120.0), Modifiers::default());
            let before = shapes(&mut s, kind);
            // A line is pressed on itself (its middle), a shape inside.
            let grab = (100.0, 80.0);
            drag(&mut s, kind, grab, plus(grab, (150.0, 90.0)), copy_key(false));
            let after = shapes(&mut s, kind);
            let copies: Vec<&Ends> = after.iter().filter(|x| !before.iter().any(|b| b.id == x.id)).collect();
            if copies.len() != 1 || !after.contains(&was) || copies[0].rest != was.rest || !near(copies[0].a, plus(was.a, (150.0, 90.0))) {
                wrong.push(format!("{name} {menu}: copy drag left {after:?} of {was:?}"));
                continue;
            }
            s.menu("edit.undo");
            s.settle();
            if shapes(&mut s, kind) != before {
                wrong.push(format!("{name} {menu}: one undo did not take the copy away"));
            }
            if menu == LINE || menu == ARROW {
                drop(s);
                let mut s = screen(kind);
                let was = draw(&mut s, kind, menu, (60.0, 60.0), (200.0, 160.0), Modifiers::default());
                drag(&mut s, kind, (200.0, 160.0), (20.0, 260.0), Modifiers::default());
                let now = the(&mut s, kind, was.id);
                if !near(now.a, was.a) || !near(now.b, (20.0 + was.a.0 - 60.0, 260.0 + was.a.1 - 60.0)) || now.rest != was.rest {
                    wrong.push(format!("{name} {menu}: its end past the other: {now:?} from {was:?}"));
                    continue;
                }
                s.menu("edit.undo");
                s.settle();
                if the(&mut s, kind, was.id) != was {
                    wrong.push(format!("{name} {menu}: one undo did not put the line back"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
