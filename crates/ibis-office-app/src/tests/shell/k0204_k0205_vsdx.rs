// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0204 (the label's colour of the drawing screen follows the shape's Character Color, not a white drawn for every shape) and K0205 (the zoom the drawing screen shows right after opening is
//! the zoom it draws at). The numbers C1… and Z1… are of these tests.
use ibis_doc_model::diagram::{Diagram, DiagramShapeKind};
use ibis_formats::Kind;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0204_c1_a_shape_without_a_text_colour_draws_black_text", c1_black_by_default),
        ("shell::k0204_c2_a_shape_with_a_text_colour_draws_that_colour", c2_specified_colour),
        ("shell::k0204_c3_a_stencil_shape_draws_white_text", c3_stencil_white),
        ("shell::k0204_c4_the_colour_is_the_same_after_save_and_reopen", c4_saved_and_reopened),
        ("shell::k0205_z1_a_640x580pt_drawing_shows_its_real_zoom_after_opening", z1_shown_zoom_matches),
        ("shell::k0205_z2_the_shown_zoom_matches_after_a_zoom_step_too", z2_after_a_step),
        ("shell::k0206_enter_in_a_number_row_of_a_dialog_takes_the_number_and_then_presses_ok", enter_in_number_row_presses_ok),
        ("shell::enter_used_mark_a_field_that_took_enter_stops_the_default_button_once", enter_used_mark_stops_default_button_once),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

const YELLOW: [u8; 3] = [0xff, 0xe6, 0x99];
const BLUE: [u8; 3] = [0x44, 0x72, 0xc4];

fn new_drawing() -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, window, cx| e.new_file(Kind::Diagram, window, cx));
    s.settle();
    s
}

/// A drawing with one shape (a rectangle at 100, 100 of 240 x 120 points) with `label`, in `fill`; `colour` is the Character Color it is given (none: the default).
fn with_shape(s: &mut Scenario, fill: [u8; 3], colour: Option<[u8; 3]>) {
    s.update(|e, _, cx| {
        let mut d = Diagram::new();
        let id = d.place(DiagramShapeKind::Rectangle, 100.0, 100.0, 240.0, 120.0, fill, "HHHH HHHH").unwrap();
        if let Some(c) = colour {
            d.set_text_color(id, c).unwrap();
        }
        ibis_office_vsdx::editor::commit(e, d, cx);
    });
}

/// The pixels of the shape's rectangle in a screenshot of the window: how many are near `colour` (each channel within 40), counting the label's strokes.
fn pixels_near(s: &mut Scenario, colour: [u8; 3]) -> usize {
    let (x0, y0) = s.with(|e, _| ibis_office_vsdx::editor::window_point(e, 100.0, 100.0)).expect("the page is drawn");
    let (x1, y1) = s.with(|e, _| ibis_office_vsdx::editor::window_point(e, 340.0, 220.0)).expect("the page is drawn");
    let path = s.screenshot("k0204");
    let image = image::open(&path).expect("the screenshot").to_rgba8();
    // The screenshot is taken at the display's scale (the window is 1200 points wide).
    let k = image.width() as f32 / 1200.0;
    let (x0, y0, x1, y1) = ((x0 * k) as u32, (y0 * k) as u32, (x1 * k) as u32, (y1 * k) as u32);
    let mut n = 0;
    for y in (y0 + 4)..y1.saturating_sub(4) {
        for x in (x0 + 4)..x1.saturating_sub(4) {
            let p = image.get_pixel(x, y);
            if (0..3).all(|c| (i32::from(p[c]) - i32::from(colour[c])).abs() <= 40) {
                n += 1;
            }
        }
    }
    n
}

/// C1: a shape whose Character Color is not given draws its label in black (on a light fill the label is seen), not in white.
fn c1_black_by_default() {
    let mut s = new_drawing();
    with_shape(&mut s, YELLOW, None);
    let black = pixels_near(&mut s, [0, 0, 0]);
    let white = pixels_near(&mut s, [255, 255, 255]);
    assert!(black > 40, "the label is black on the light fill: {black} black pixels");
    assert!(white < black / 4, "and not white: {white} white pixels against {black}");
}

/// C2: a shape given a colour draws its label in it (dark red on the light fill).
fn c2_specified_colour() {
    let mut s = new_drawing();
    let red = [0xc0, 0x00, 0x00];
    with_shape(&mut s, YELLOW, Some(red));
    let drawn = pixels_near(&mut s, red);
    let black = pixels_near(&mut s, [0, 0, 0]);
    assert!(drawn > 40, "the label is in the colour it was given: {drawn} pixels");
    assert!(black < drawn / 4, "and not black: {black}");
}

/// C3: a shape placed from the palette (blue fill) draws white text: the stencil gave it the colour, the drawing has none of its own.
fn c3_stencil_white() {
    let mut s = new_drawing();
    s.update(|e, _, cx| ibis_office_vsdx::editor::place_stencil(e, "vsdx-stencil-process", cx));
    let (shape_x, shape_y, shape_w, shape_h) = s.with(|e, _| {
        let d = e.presentation().diagram.as_ref().unwrap().clone();
        let sh = d.shapes[0].clone();
        (sh.x, sh.y, sh.width, sh.height)
    });
    let (x0, y0) = s.with(|e, _| ibis_office_vsdx::editor::window_point(e, shape_x, shape_y)).unwrap();
    let (x1, y1) = s.with(|e, _| ibis_office_vsdx::editor::window_point(e, shape_x + shape_w, shape_y + shape_h)).unwrap();
    let path = s.screenshot("k0204-stencil");
    let image = image::open(&path).unwrap().to_rgba8();
    let k = image.width() as f32 / 1200.0;
    let (x0, y0, x1, y1) = ((x0 * k) as u32, (y0 * k) as u32, (x1 * k) as u32, (y1 * k) as u32);
    let mut white = 0;
    for y in (y0 + 4)..(y1 - 4) {
        for x in (x0 + 4)..(x1 - 4) {
            let p = image.get_pixel(x, y);
            if p[0] > 215 && p[1] > 215 && p[2] > 215 {
                white += 1;
            }
        }
    }
    assert!(white > 40, "the stencil shape's label is white on its {BLUE:?} fill: {white} white pixels");
}

/// C4: a drawing with a coloured label, saved and opened again, draws the same colour.
fn c4_saved_and_reopened() {
    let mut s = new_drawing();
    let red = [0xc0, 0x00, 0x00];
    with_shape(&mut s, YELLOW, Some(red));
    s.save_as("k0204.vsdx");
    s.reload_saved();
    assert_eq!(s.with(|e, _| e.presentation().diagram.as_ref().unwrap().shapes[0].text_color), red, "the model has the colour after opening");
    let drawn = pixels_near(&mut s, red);
    assert!(drawn > 40, "and it is drawn in it: {drawn} pixels");
}

/// A drawing of 640 x 580 points (as `sakura-city-flow.vsdx`), saved and opened from its file.
fn opened_640x580() -> Scenario {
    let mut s = new_drawing();
    s.update(|e, _, cx| {
        let mut d = Diagram::new();
        d.place(DiagramShapeKind::Rectangle, 40.0, 40.0, 140.0, 70.0, BLUE, "Start").unwrap();
        d.set_page(640.0, 580.0).unwrap();
        ibis_office_vsdx::editor::commit(e, d, cx);
    });
    s.save_as("k0205.vsdx");
    s.reload_saved();
    s
}

/// What the drawing is really drawn at, 1.0 being 100% (96 pixels to an inch): the pixels a page inch takes.
fn real_zoom(s: &mut Scenario) -> f32 {
    let (a, _) = s.with(|e, _| ibis_office_vsdx::editor::window_point(e, 0.0, 0.0)).expect("the page is drawn");
    let (b, _) = s.with(|e, _| ibis_office_vsdx::editor::window_point(e, 72.0, 0.0)).expect("the page is drawn");
    (b - a) / 96.0
}

/// Z1: right after opening a 640 x 580 pt drawing the zoom the window shows (its status bar's percentage) is the zoom it is drawn at (it showed 1270000%).
fn z1_shown_zoom_matches() {
    let mut s = opened_640x580();
    let shown = s.with(|e, _| e.current_zoom());
    let real = real_zoom(&mut s);
    assert!((shown - real).abs() < 0.01, "shown {shown} (as a percentage {}%), drawn at {real}", shown * 100.0);
    assert!(shown <= crate::shell::editor::MAX_ZOOM, "within the zoom range: {shown}");
}

/// Z2: the shown zoom still matches the drawn one after the zoom is stepped.
fn z2_after_a_step() {
    let mut s = opened_640x580();
    s.update(|e, window, cx| e.set_zoom(Some(2.0), window, cx));
    let (shown, real) = (s.with(|e, _| e.current_zoom()), real_zoom(&mut s));
    assert!((shown - 2.0).abs() < 0.01 && (real - 2.0).abs() < 0.01, "set to 200%: shown {shown}, drawn {real}");
    s.update(|e, window, cx| e.set_zoom(None, window, cx));
    let (shown, real) = (s.with(|e, _| e.current_zoom()), real_zoom(&mut s));
    assert!((shown - real).abs() < 0.01, "fit: shown {shown}, drawn {real}");
}

/// K0206 (the order of Enter in a dialog: the field first, then the dialog's default button): the page setup dialog of the drawing screen has two number rows and an OK (a form of more than one
/// field: its Enter is Cmd+Enter, `form::shortcut`); a width typed in the row and Cmd+Enter takes the number and presses OK: the page is that wide and the dialog is closed.
fn enter_in_number_row_presses_ok() {
    let mut s = new_drawing();
    s.menu("file.page-setup");
    assert!(s.with(|e, _| e.dialog_is_modal()), "setup: the page setup dialog is open");
    let input = crate::shell::chrome::number_field::input_of("vsdx-page-width").expect("the width row is drawn");
    s.update(|_, w, cx| {
        input.update(cx, |i, cx| {
            i.focus(w, cx);
            i.select_all(w, cx);
        });
    });
    s.settle();
    s.type_text("200");
    s.key("cmd-enter");
    assert!(!s.with(|e, _| e.dialog_is_modal()), "OK was pressed: the dialog is closed");
    let width = s.with(|e, _| ibis_office_vsdx::editor::diagram_of(e).page.0);
    assert!((width - 200.0 * 72.0 / 25.4).abs() < 0.5, "the page is 200 mm wide: {width} pt");
}

/// The common part of the dialog Enter (`on_field_enter`): the field that took the Enter marks it used, `dialog_enter` then does not press the default button and puts the mark down; the next Enter
/// presses it. (1) with the mark, Cmd+Enter does not press OK; (2) the mark is gone, and the next Cmd+Enter presses OK.
fn enter_used_mark_stops_default_button_once() {
    let mut s = new_drawing();
    s.menu("file.page-setup");
    assert!(s.with(|e, _| e.dialog_is_modal()), "setup: the page setup dialog is open");
    let input = crate::shell::chrome::number_field::input_of("vsdx-page-width").expect("the width row is drawn");
    s.update(|_, w, cx| input.update(cx, |i, cx| i.focus(w, cx)));
    s.settle();
    let mut pressed_with_mark = true;
    s.update(|e, w, cx| {
        e.field_took_enter(w, cx);
        pressed_with_mark = e.dialog_enter(true, false, w, cx);
    });
    s.settle();
    assert!(!pressed_with_mark, "the mark is up: the default button is not pressed");
    assert!(s.with(|e, _| e.dialog_is_modal()), "the dialog is still open after the marked Enter");
    let mut pressed_next = false;
    s.update(|e, w, cx| pressed_next = e.dialog_enter(true, false, w, cx));
    s.settle();
    assert!(pressed_next, "the next Enter presses the default button");
    assert!(!s.with(|e, _| e.dialog_is_modal()), "OK was pressed: the dialog is closed");
}
