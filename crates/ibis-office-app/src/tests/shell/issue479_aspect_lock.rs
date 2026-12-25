// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #479 (design: `tasks/doc/test-design/issue-479.md`; the numbers are that document's): a check box that keeps a shape's proportions in the shape format pane, off for a
//! shape and on for a picture until it is changed, alike on the document, the sheet, the slide and the diagram. The size is typed in the pane's fields; what is read is the shape.
//! The fields are found by the size they show, the check box by an id with `lock`, `ratio` or `aspect` in it: no function of the implementation is named.

use super::Scenario;
use super::k0142_gestures::{SCREENS, page_point, px_per_emu, screen};
use crate::docx::ext::*;
use crate::shell::scenario::button_probe as buttons;
use crate::shell::shape_format_pane::SHAPE_FORMAT_ITEM;
use crate::shell::text_field_registry::painted_fields;
use crate::xlsx::ext::*;
use gpui_kit::component::input::InputState;
use gpui_kit::{Entity, Modifiers};
use ibis_doc_model::{Block, FlowPos, FlowRunKind, ShapeKind};
use ibis_formats::Kind;
use ibis_formats::ibis_ooxml::Package;
use ibis_office_vsdx::editor::{self as vsdx_editor, Corner};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue479_g01_a_shape_takes_a_width_alone", g01_shape_width),
        ("shell::issue479_g02_a_corner_changes_a_shape_freely", g02_shape_corner),
        ("shell::issue479_g03_a_corner_keeps_a_new_pictures_proportions", g03_picture_corner),
        ("shell::issue479_g04_corners_of_the_diagram", g04_diagram_corners),
    ]
}

/// 実装待ち (`tasks/doc/test-design/issue-479.md`).
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue479_t01_the_check_box_is_off_for_a_shape_and_on_for_a_picture", t01_defaults),
        ("shell::issue479_t02_locked_the_other_side_follows", t02_locked_shape),
        ("shell::issue479_t03_a_new_pictures_other_side_follows", t03_picture),
        ("shell::issue479_t04_an_unlocked_picture_takes_a_width_alone", t04_unlocked_picture),
        ("shell::issue479_t05_the_steps_of_the_field_keep_the_proportions", t05_spinner),
        ("shell::issue479_t06_a_corner_follows_the_check_box", t06_corner),
        ("shell::issue479_t07_a_turned_shape", t07_turned),
        ("shell::issue479_t08_saved_and_opened_again", t08_saved),
        ("shell::issue479_t09_the_diagrams_pane", t09_diagram),
        ("shell::issue479_t10_the_diagram_saved", t10_diagram_saved),
    ]
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    Shape,
    Picture,
}

/// What is measured, on its screen.
struct Subject {
    s: Scenario,
    kind: Kind,
    what: What,
}

/// 200 x 100 px of one colour.
fn png() -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(200, 100, image::Rgb([200, 30, 30])).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// A shape of 200 x 100 px drawn, or a picture put, on a new file of `kind`; selected.
fn subject(kind: Kind, what: What) -> Subject {
    let mut s;
    match (kind, what) {
        (Kind::Document, What::Picture) => {
            s = Scenario::open("test/editing/picture-only-line.docx");
            s.size(1200.0, 1200.0);
            s.simulate_window_active(true);
        }
        _ => {
            s = screen(kind);
            s.size(1200.0, 1200.0);
            s.settle();
            s.simulate_window_active(true);
            if what == What::Shape {
                s.menu("shape.rect");
                let (a, b) = (page_point(&mut s, kind, 40.0, 40.0), page_point(&mut s, kind, 240.0, 140.0));
                s.drag(a, b);
            } else {
                s.update(move |e, _, cx| if kind == Kind::Workbook { e.insert_sheet_picture("red.png", png(), cx) } else { e.insert_picture("red.png", png(), cx) }).expect("the picture is put");
            }
        }
    }
    s.settle();
    let mut me = Subject { s, kind, what };
    me.open_pane();
    me
}

impl Subject {
    fn name(&self) -> String {
        format!("{:?} {:?}", self.kind, self.what)
    }

    /// The size (EMU) and everything else of the last shape (or picture).
    fn look(&mut self) -> ((i64, i64), String) {
        let what = self.what;
        self.s.with(|e, _| match e.presentation().flow.as_ref() {
            Some(flow) => flow
                .body
                .iter()
                .filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None })
                .flat_map(|p| p.runs.iter())
                .filter_map(|r| match &r.kind {
                    FlowRunKind::Shape(sh) => Some(((sh.frame.width, sh.frame.height), format!("{} {:?}", sh.rotation, sh.kind))),
                    FlowRunKind::Picture { size, look, .. } => Some(((size.width, size.height), format!("{look:?}"))),
                    _ => None,
                })
                .next_back()
                .expect("a shape"),
            None => {
                let sh = e.slide().shapes.iter().rfind(|sh| matches!(sh.kind, ShapeKind::Picture(_)) == (what == What::Picture)).expect("a shape");
                ((sh.frame.width, sh.frame.height), format!("{} {:?}", sh.rotation, sh.kind))
            }
        })
    }

    fn size(&mut self) -> (i64, i64) {
        self.look().0
    }

    /// The shape format pane of the shape, on the tab with the size.
    fn open_pane(&mut self) {
        let kind = self.kind;
        if (kind, self.what) == (Kind::Document, What::Picture) {
            let at = self.s.with(|e, _| {
                let flow = e.presentation().flow.as_ref().unwrap();
                flow.body.iter().find_map(|b| if let Block::Paragraph(p) = b { p.runs.iter().any(|r| matches!(r.kind, FlowRunKind::Picture { .. })).then_some(p.id) } else { None }).expect("the picture's paragraph")
            });
            self.s.update(move |e, _, cx| {
                e.set_caret(FlowPos::new(at, 0), false, cx);
                e.set_caret(FlowPos::new(at, 1), true, cx);
            });
        }
        for picture_tab in [false, true] {
            self.s.update(move |e, w, cx| {
                e.shape_pane_picture_tab = picture_tab;
                e.sidebar_open = true;
                match kind {
                    Kind::Document => e.open_doc_shape_format(w, cx),
                    Kind::Workbook => e.open_sheet_frame_panel(w, cx),
                    _ => {}
                }
                cx.notify();
            });
            self.s.settle();
            let (w, h) = self.size();
            if self.field_showing(w).is_some() && self.field_showing(h).is_some() {
                return;
            }
        }
        let shown = self.shown();
        panic!("{}: no field of the pane shows the size {:?}: {shown:?}", self.name(), self.size());
    }

    fn painted(&mut self) -> Vec<Entity<InputState>> {
        self.s.update(|_, _, cx| cx.notify());
        self.s.settle();
        self.s.update(|_, w, cx| painted_fields(w, cx))
    }

    fn shown(&mut self) -> Vec<String> {
        let all = self.painted();
        self.s.with(move |_, cx| all.iter().map(|f| f.read(cx).value().to_string()).collect())
    }

    /// The first field that shows a length of `emu`, in cm, mm or pt, and how many EMU its unit is.
    fn field_showing(&mut self, emu: i64) -> Option<(Entity<InputState>, f64)> {
        let units: &[f64] = if self.kind == Kind::Document { &[12_700.0, 36_000.0, 360_000.0] } else { &[360_000.0, 36_000.0, 12_700.0] };
        let (all, texts) = (self.painted(), self.shown());
        for unit in units {
            for (field, text) in all.iter().zip(&texts) {
                if text.parse::<f64>().is_ok_and(|v| (v * unit - emu as f64).abs() <= unit * 0.51 && (v * unit - emu as f64).abs() < emu as f64 * 0.01) {
                    return Some((field.clone(), *unit));
                }
            }
        }
        None
    }

    /// Types `times` the size there is over the width (or the height), as a hand does; the size asked for in EMU.
    fn type_side(&mut self, height: bool, times: f64) -> f64 {
        let (w, h) = self.size();
        let (field, unit) = self.field_showing(if height { h } else { w }).unwrap_or_else(|| panic!("{}: the field of the {}", self.name(), if height { "height" } else { "width" }));
        // A whole number of the unit's tenths (points: whole), which every field takes.
        let step = if unit == 12_700.0 { 1.0 } else { 10.0 };
        let value = (if height { h } else { w } as f64 * times / unit * step).round() / step;
        self.s.update(move |_, w, cx| field.update(cx, |i, cx| { i.focus(w, cx); i.select_all(w, cx); }));
        self.s.settle();
        self.s.type_text(&format!("{value}"));
        self.s.key("enter");
        self.s.settle();
        value * unit
    }

    fn lock_id(&mut self) -> Option<(String, bool)> {
        self.s.update(|_, _, cx| cx.notify());
        self.s.settle();
        lock_of()
    }

    /// Presses the check box if it does not say `on`.
    fn lock(&mut self, on: bool) {
        let name = self.name();
        let (id, now) = self.lock_id().unwrap_or_else(|| panic!("{name}: the pane has no check box for the proportions"));
        if now != on {
            buttons::click(&mut self.s, &id);
            self.s.settle();
        }
        assert_eq!(self.lock_id().map(|l| l.1), Some(on), "{name}: the check box turns");
    }

    /// The bottom right corner dragged by (`dx`, `dy`) px.
    fn drag_corner(&mut self, dx: f32, dy: f32) {
        assert!(self.kind != Kind::Document || self.what == What::Shape);
        let kind = self.kind;
        let what = self.what;
        let at = if kind == Kind::Document {
            page_point(&mut self.s, kind, 240.0, 140.0)
        } else {
            // (The page may be shown smaller now that the pane is open.)
            self.s.with(|e, _| {
                let l = e.slide_layout().expect("laid out");
                let f = e.slide().shapes.iter().rfind(|sh| matches!(sh.kind, ShapeKind::Picture(_)) == (what == What::Picture)).unwrap().frame;
                (f32::from(l.origin.x + l.to_px(f.x + f.width)), f32::from(l.origin.y + l.to_px(f.y + f.height)))
            })
        };
        self.s.drag_with(at, (at.0 + dx, at.1 + dy), Modifiers::default());
        self.s.settle();
    }
}

fn lock_of() -> Option<(String, bool)> {
    buttons::toggles().into_iter().find(|(id, _, _, radio)| !radio && buttons::bounds(id).is_some() && ["lock", "ratio", "aspect"].iter().any(|w| id.contains(w))).map(|(id, on, _, _)| (id, on))
}

/// `now` has the proportions of `was`.
fn same_shape(was: (i64, i64), now: (i64, i64)) -> bool {
    let (a, b) = (was.0 as f64 / was.1 as f64, now.0 as f64 / now.1 as f64);
    (a / b - 1.0).abs() < 0.01
}

fn close(got: i64, wanted: f64) -> bool {
    (got as f64 - wanted).abs() <= wanted * 0.01
}

/// Runs `case` for each of `cases`: one that fails does not hide the others.
fn each<C: Copy + std::fmt::Debug>(cases: &[C], case: impl Fn(C)) {
    let _probe = buttons::Probe::new();
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|c| {
            let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| case(*c))).err()?;
            Some(failed.downcast_ref::<String>().cloned().or_else(|| failed.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| format!("{c:?}")))
        })
        .collect();
    assert!(wrong.is_empty(), "{} of {}: {wrong:#?}", wrong.len(), cases.len());
}

const KINDS: [Kind; 3] = [Kind::Document, Kind::Workbook, Kind::Presentation];

/// Every screen with every subject.
fn subjects() -> Vec<(Kind, What)> {
    SCREENS.iter().flat_map(|(_, k)| [(*k, What::Shape), (*k, What::Picture)]).collect()
}

/// G01: a new shape's width is typed: its height and everything else stay; the height the same.
fn g01_shape_width() {
    let _probe = buttons::Probe::new();
    for (_, kind) in SCREENS {
        for height in [false, true] {
            let mut me = subject(kind, What::Shape);
            let (was, rest) = me.look();
            let asked = me.type_side(height, 1.5);
            let (now, now_rest) = me.look();
            let (typed, other, other_was) = if height { (now.1, now.0, was.0) } else { (now.0, now.1, was.1) };
            assert!(close(typed, asked), "{}: {was:?} became {now:?}, asked {asked}", me.name());
            assert!(close(other, other_was as f64), "{}: the other side stays: {was:?} became {now:?}", me.name());
            assert_eq!(now_rest, rest, "{}", me.name());
        }
    }
}

/// G02: the corner of a new shape goes with the pointer.
fn g02_shape_corner() {
    let _probe = buttons::Probe::new();
    for (_, kind) in SCREENS {
        let mut me = subject(kind, What::Shape);
        let was = me.size();
        me.drag_corner(60.0, 5.0);
        let (now, k) = (me.size(), px_per_emu(&mut me.s, kind));
        let grew = ((now.0 - was.0) as f32 * k, (now.1 - was.1) as f32 * k);
        assert!((grew.0 - 60.0).abs() < 2.0 && (grew.1 - 5.0).abs() < 2.0, "{}: grew by {grew:?} px", me.name());
    }
}

/// G03: the corner of a picture just put on the slide keeps its proportions.
fn g03_picture_corner() {
    let _probe = buttons::Probe::new();
    let mut me = subject(Kind::Presentation, What::Picture);
    let was = me.size();
    me.drag_corner(60.0, 5.0);
    let now = me.size();
    assert!(now.0 > was.0 && same_shape(was, now), "{}: {was:?} became {now:?}", me.name());
}

/// A new diagram with a shape, or a picture, selected.
fn diagram(what: What) -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, window, cx| e.new_file(Kind::Diagram, window, cx));
    s.size(1200., 1000.);
    s.settle();
    s.simulate_window_active(true);
    s.update(|e, _, cx| match what {
        What::Shape => vsdx_editor::place_stencil(e, "vsdx-stencil-process", cx),
        What::Picture => assert!(ibis_office_vsdx::picture::insert_picture_bytes(e, "red.png", png(), Some((300.0, 220.0)), cx).is_some()),
    });
    s.settle();
    s
}

fn diagram_size(s: &mut Scenario) -> (f64, f64) {
    let d = s.with(|e, _| vsdx_editor::diagram_of(e));
    (d.shapes[0].width, d.shapes[0].height)
}

fn diagram_corner(s: &mut Scenario, dx: f64, dy: f64) {
    let shape = s.with(|e, _| vsdx_editor::diagram_of(e)).shapes[0].clone();
    let (_, x, y) = vsdx_editor::handles(&shape).into_iter().find(|(c, _, _)| *c == Corner::SouthEast).unwrap();
    s.update(|e, _, cx| {
        vsdx_editor::press(e, x, y, cx);
        vsdx_editor::drag_to(e, x + dx, y + dy, cx);
        vsdx_editor::release(e, cx);
    });
    s.settle();
}

/// G04: in the diagram a shape's corner goes with the pointer, a picture's keeps its proportions.
fn g04_diagram_corners() {
    let mut s = diagram(What::Shape);
    let was = diagram_size(&mut s);
    diagram_corner(&mut s, 60.0, 5.0);
    let now = diagram_size(&mut s);
    assert!((now.0 - was.0 - 60.0).abs() < 0.1 && (now.1 - was.1 - 5.0).abs() < 0.1, "{was:?} became {now:?}");
    drop(s);
    let mut s = diagram(What::Picture);
    let was = diagram_size(&mut s);
    diagram_corner(&mut s, 60.0, 5.0);
    let now = diagram_size(&mut s);
    assert!(now.0 > was.0 + 20.0 && (was.0 / was.1 - now.0 / now.1).abs() < 0.02, "{was:?} became {now:?}");
}

/// T01: the check box is beside the size on every screen: off for a shape just drawn, on for a picture.
fn t01_defaults() {
    let _probe = buttons::Probe::new();
    let mut wrong = Vec::new();
    for (kind, what) in subjects() {
        let mut me = subject(kind, what);
        let got = me.lock_id().map(|l| l.1);
        if got != Some(what == What::Picture) {
            wrong.push(format!("{}: {}", me.name(), match got { None => "no check box", Some(true) => "on", Some(false) => "off" }));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T02: turned on for a shape: a width typed changes the height with it and the other way round, bigger and smaller; one undo takes it back; nothing else changes.
fn t02_locked_shape() {
    each(&KINDS, |kind| {
        for (height, times) in [(false, 2.0), (true, 2.0), (false, 0.5), (true, 0.5)] {
            let mut me = subject(kind, What::Shape);
            me.lock(true);
            let (was, rest) = me.look();
            let asked = me.type_side(height, times);
            let (now, now_rest) = me.look();
            assert!(close(if height { now.1 } else { now.0 }, asked) && same_shape(was, now), "{} height {height} x {times}: {was:?} became {now:?}", me.name());
            assert_eq!(now_rest, rest, "{}: nothing else changes", me.name());
            // The other field shows the new size too.
            assert!(me.field_showing(now.0).is_some() && me.field_showing(now.1).is_some(), "{}: the pane shows {now:?}: {:?}", me.name(), me.shown());
            me.s.menu("edit.undo");
            me.s.settle();
            assert_eq!(me.size(), was, "{}: one undo", me.name());
        }
    });
}

/// T03: a picture's other side follows without the check box being touched.
fn t03_picture() {
    let _probe = buttons::Probe::new();
    let mut wrong = Vec::new();
    for (_, kind) in SCREENS {
        for height in [false, true] {
            let mut me = subject(kind, What::Picture);
            let was = me.size();
            let asked = me.type_side(height, 1.5);
            let now = me.size();
            if !close(if height { now.1 } else { now.0 }, asked) || !same_shape(was, now) {
                wrong.push(format!("{} height {height}: {was:?} became {now:?}", me.name()));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T04: turned off, a picture's width is typed alone.
fn t04_unlocked_picture() {
    each(&KINDS, |kind| {
        let mut me = subject(kind, What::Picture);
        me.lock(false);
        let was = me.size();
        let asked = me.type_side(false, 1.5);
        let now = me.size();
        assert!(close(now.0, asked) && close(now.1, was.1 as f64), "{}: {was:?} became {now:?}", me.name());
    });
}

/// T05: ▲ of the width (the Up key in its field) ten times: the proportions are kept, not lost little by little.
fn t05_spinner() {
    each(&KINDS, |kind| {
        let mut me = subject(kind, What::Shape);
        me.lock(true);
        let was = me.size();
        let (field, _) = me.field_showing(was.0).expect("the width");
        me.s.update(move |_, w, cx| field.update(cx, |i, cx| i.focus(w, cx)));
        me.s.settle();
        for _ in 0..10 {
            me.s.key("up");
            me.s.settle();
        }
        let now = me.size();
        assert!(now.0 > was.0 && same_shape(was, now), "{}: {was:?} became {now:?}", me.name());
    });
}

/// T06: the corner follows the check box: on for a shape, off for a picture.
fn t06_corner() {
    each(&[(Kind::Document, What::Shape), (Kind::Workbook, What::Shape), (Kind::Presentation, What::Shape), (Kind::Workbook, What::Picture), (Kind::Presentation, What::Picture)], |(kind, what)| {
        let mut me = subject(kind, what);
        let on = what == What::Shape;
        me.lock(on);
        let was = me.size();
        me.drag_corner(60.0, 5.0);
        let now = me.size();
        assert!(now.0 > was.0 && same_shape(was, now) == on, "{} locked {on}: {was:?} became {now:?}", me.name());
    });
}

/// T07: a shape turned by 90 degrees keeps the proportions of its own sides.
fn t07_turned() {
    each(&KINDS[1..], |kind| {
        let mut me = subject(kind, What::Shape);
        me.s.update(|e, _, cx| {
            let (slide, id) = (e.current_slide, e.slide().shapes.last().unwrap().id);
            e.run(vec![ibis_doc_model::Command::SetTransform { slide, shape: id, rotation: 90 * 60_000, flip_h: false, flip_v: false }], cx);
        });
        me.s.settle();
        me.open_pane();
        me.lock(true);
        let was = me.size();
        let asked = me.type_side(false, 2.0);
        let now = me.size();
        assert!(close(now.0, asked) && same_shape(was, now), "{}: {was:?} became {now:?}", me.name());
    });
}

/// Every XML part of a file, one after another.
fn xml_of(path: &std::path::Path) -> String {
    let package = Package::open(std::fs::read(path).unwrap()).unwrap();
    let names: Vec<String> = package.names().filter(|n| n.ends_with(".xml")).map(str::to_owned).collect();
    names.iter().map(|n| String::from_utf8_lossy(&package.read(n).unwrap()).into_owned()).collect::<Vec<_>>().join("\n")
}

/// T08: a shape locked and a picture unlocked are so in the file (`noChangeAspect`) and when it is opened again.
fn t08_saved() {
    each(&subjects(), |(kind, what)| {
        let mut me = subject(kind, what);
        let on = what == What::Shape;
        me.lock(on);
        let name = me.name();
        let count = |xml: &str| xml.matches("noChangeAspect=\"1\"").count() + xml.matches("noChangeAspect=\"true\"").count();
        let extension = match kind { Kind::Document => "docx", Kind::Workbook => "xlsx", _ => "pptx" };
        let path = me.s.save_as(&format!("issue479-t08-{what:?}.{extension}"));
        // (A master may have locks of its own: only the part of the shape is counted.)
        let part = match kind { Kind::Document => "word/document.xml", Kind::Workbook => "xl/drawings/drawing1.xml", _ => "ppt/slides/slide1.xml" };
        let package = Package::open(std::fs::read(&path).unwrap()).unwrap();
        let xml = String::from_utf8(package.read(part).unwrap().to_vec()).unwrap();
        assert_eq!(count(&xml) > 0, on, "{name}: noChangeAspect in {part}");
        // Opened again, selected again.
        drop(me);
        let mut s = Scenario::open(&path.to_string_lossy());
        s.size(1200.0, 1200.0);
        s.settle();
        s.simulate_window_active(true);
        let mut again = Subject { s, kind, what };
        if (kind, what) == (Kind::Document, What::Shape) {
            let at = page_point(&mut again.s, kind, 140.0, 90.0);
            again.s.click(at);
        } else if kind != Kind::Document {
            again.s.update(|e, _, cx| {
                let id = e.slide().shapes.last().unwrap().id;
                e.set_selection(vec![id]);
                cx.notify();
            });
        }
        again.s.settle();
        again.open_pane();
        assert_eq!(again.lock_id().map(|l| l.1), Some(on), "{name}: opened again");
    });
}

/// Opens the pane of the diagram's selected shape by the command of the other screens.
fn diagram_pane(s: &mut Scenario) {
    s.menu(SHAPE_FORMAT_ITEM);
    s.settle();
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

/// T09: the diagram has the pane with the check box too: off for a shape, on for a picture; its corner follows it.
fn t09_diagram() {
    each(&[What::Shape, What::Picture], |what| {
        let mut s = diagram(what);
        diagram_pane(&mut s);
        let (id, on) = lock_of().unwrap_or_else(|| panic!("diagram {what:?}: no check box"));
        assert_eq!(on, what == What::Picture, "diagram {what:?}: at first");
        buttons::click(&mut s, &id);
        s.settle();
        let was = diagram_size(&mut s);
        diagram_corner(&mut s, 60.0, 5.0);
        let now = diagram_size(&mut s);
        let same = (was.0 / was.1 - now.0 / now.1).abs() < 0.02;
        assert_eq!(same, what == What::Shape, "diagram {what:?}, turned: {was:?} became {now:?}");
    });
}

/// T10: turned, it is in the file (Visio's `LockAspect` cell) and there when the file is opened again.
fn t10_diagram_saved() {
    each(&[What::Shape, What::Picture], |what| {
        let mut s = diagram(what);
        diagram_pane(&mut s);
        let (id, _) = lock_of().unwrap_or_else(|| panic!("diagram {what:?}: no check box"));
        buttons::click(&mut s, &id);
        s.settle();
        let path = s.save_as(&format!("issue479-t10-{what:?}.vsdx"));
        let xml = xml_of(&path);
        let locked = xml.split("<Cell ").any(|c| c.contains("N=\"LockAspect\"") && c.contains("V=\"1\""));
        assert_eq!(locked, what == What::Shape, "diagram {what:?}: LockAspect in the file");
        drop(s);
        let mut s = Scenario::open(&path.to_string_lossy());
        s.size(1200.0, 1000.0);
        s.settle();
        let shape = s.with(|e, _| vsdx_editor::diagram_of(e)).shapes[0].clone();
        s.update(|e, _, cx| {
            vsdx_editor::press(e, shape.x + shape.width / 2.0, shape.y + shape.height / 2.0, cx);
            vsdx_editor::release(e, cx);
        });
        diagram_pane(&mut s);
        assert_eq!(lock_of().map(|l| l.1), Some(what == What::Shape), "diagram {what:?}: opened again");
    });
}
