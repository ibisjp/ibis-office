// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #292 F16 (the design `tasks/doc/test-design/issue-292-stencil-preview.md`, F16-01 to F16-16): each stencil's preview in the drawing window's palette is a small picture of the
//! shape it places (the same outline, fill, line and aspect, all at one scale), in light and dark, at every display scale and drawing zoom, and the tile is still pressed anywhere.
//! The pictures are compared pixel by pixel: the preview's pixels of the fill colour against the shape placed on the page (its label taken away so that its letters leave no holes).
use crate::shell::palette;
use crate::shell::scenario::{Scenario, button_probe as buttons, with_window_scale};
use gpui_kit::{Bounds, Pixels};
use ibis_doc_model::diagram::DiagramShapeKind;
use ibis_formats::Kind;
use ibis_office_vsdx::editor::{self, State};
use ibis_office_vsdx::stencil::{STENCILS, StencilItem, rgb};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue292_f16_01_02_each_stencil_preview_is_the_shape_it_places", each_is_its_shape),
        ("shell::issue292_f16_03_the_preview_has_the_fill_and_line_of_the_placed_shape", fill_and_line),
        ("shell::issue292_f16_04_a_quick_colour_colours_the_previews_and_the_shapes_alike", quick_colour),
        ("shell::issue292_f16_05_the_preview_has_the_aspect_of_the_shape", aspect),
        ("shell::issue292_f16_06_the_previews_share_one_scale", one_scale),
        ("shell::issue292_f16_07_the_preview_sits_in_its_tile", sits_in_tile),
        ("shell::issue292_f16_10_previews_in_dark_mode", dark),
        ("shell::issue292_f16_11_previews_at_display_scales", display_scales),
        ("shell::issue292_f16_12_the_drawing_zoom_does_not_change_the_previews", drawing_zoom),
        ("shell::issue292_f16_13_previews_scroll_with_the_palette", scrolls),
        ("shell::issue292_f16_14_15_a_click_or_tap_anywhere_on_the_tile_places_the_shape", click_anywhere),
        ("shell::issue292_f16_16_hover_keeps_the_preview", hover),
    ]
}

/// A new drawing, in a window big enough that the page's first two rows of shapes are in it at 100% and 200%.
fn new_window() -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, window, cx| e.new_file(Kind::Diagram, window, cx));
    s.size(1800., 1100.);
    s
}

/// A colour's distance: the largest of the three channels'.
fn distance(a: [u8; 3], b: [u8; 3]) -> i32 {
    (0..3).map(|i| (i32::from(a[i]) - i32::from(b[i])).abs()).max().unwrap_or(0)
}

/// The colour of the line of a shape of `fill` (the page's and the preview's, `editor::line_color`).
fn line_of(fill: [u8; 3]) -> [u8; 3] {
    editor::line_color(fill)
}

/// The fill colour of a stencil's shape, with the quick colour `fill` chosen or not.
fn fill_of(item: &StencilItem, fill: Option<u32>) -> [u8; 3] {
    rgb(fill.unwrap_or(item.color))
}

/// A picture of the window: its device pixels and the display scale.
struct Pic {
    w: usize,
    h: usize,
    rgba: Vec<u8>,
    f: f32,
}

fn pic(s: &mut Scenario) -> Pic {
    let f = s.update(|_, window, _| window.scale_factor());
    let (w, rgba) = s.picture();
    let w = w as usize;
    let h = rgba.len() / 4 / w;
    Pic { w, h, rgba, f }
}

/// A mask of device pixels (row by row), its top left in the picture.
#[derive(Clone)]
struct Mask {
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    on: Vec<bool>,
}

impl Mask {
    fn get(&self, x: usize, y: usize) -> bool {
        self.on[y * self.w + x]
    }
    fn count(&self) -> usize {
        self.on.iter().filter(|o| **o).count()
    }
    /// The standard deviation of its pixels across and down (a shape's spread: its tips, where few pixels are, count little).
    fn spread(&self) -> (f64, f64) {
        let (mut n, mut sx, mut sy, mut sxx, mut syy) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for y in 0..self.h {
            for x in 0..self.w {
                if self.get(x, y) {
                    let (x, y) = (x as f64, y as f64);
                    n += 1.0;
                    sx += x;
                    sy += y;
                    sxx += x * x;
                    syy += y * y;
                }
            }
        }
        let (mx, my) = (sx / n, sy / n);
        ((sxx / n - mx * mx).max(0.0).sqrt(), (syy / n - my * my).max(0.0).sqrt())
    }
    /// Its pixels that are on, as a box of the picture (x0, y0, x1, y1; the ends past the last).
    fn bbox(&self) -> Option<(usize, usize, usize, usize)> {
        let mut b: Option<(usize, usize, usize, usize)> = None;
        for y in 0..self.h {
            for x in 0..self.w {
                if self.get(x, y) {
                    let (gx, gy) = (self.x0 + x, self.y0 + y);
                    b = Some(match b {
                        None => (gx, gy, gx + 1, gy + 1),
                        Some((a, b2, c, d)) => (a.min(gx), b2.min(gy), c.max(gx + 1), d.max(gy + 1)),
                    });
                }
            }
        }
        b
    }
    fn crop(&self) -> Mask {
        let (x0, y0, x1, y1) = self.bbox().expect("pixels of the colour");
        let (w, h) = (x1 - x0, y1 - y0);
        let mut on = Vec::with_capacity(w * h);
        for y in y0..y1 {
            for x in x0..x1 {
                on.push(self.get(x - self.x0, y - self.y0));
            }
        }
        Mask { x0, y0, w, h, on }
    }
    /// Made `w` x `h` (nearest pixel), its pixels at the middle of the new canvas of `cw` x `ch`.
    fn placed_in(&self, w: usize, h: usize, cw: usize, ch: usize) -> Vec<bool> {
        let (ox, oy) = ((cw as isize - w as isize) / 2, (ch as isize - h as isize) / 2);
        let mut on = vec![false; cw * ch];
        for y in 0..h {
            for x in 0..w {
                let (tx, ty) = (x as isize + ox, y as isize + oy);
                if tx < 0 || ty < 0 || tx >= cw as isize || ty >= ch as isize {
                    continue;
                }
                let (sx, sy) = (((x as f64 + 0.5) * self.w as f64 / w as f64) as usize, ((y as f64 + 0.5) * self.h as f64 / h as f64) as usize);
                on[ty as usize * cw + tx as usize] = self.get(sx.min(self.w - 1), sy.min(self.h - 1));
            }
        }
        on
    }
}

impl Pic {
    fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.w + x) * 4;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2]]
    }
    /// The device pixels of `b` (window points).
    fn region(&self, b: Bounds<Pixels>) -> (usize, usize, usize, usize) {
        let f = self.f;
        let x0 = (f32::from(b.origin.x) * f).floor().max(0.) as usize;
        let y0 = (f32::from(b.origin.y) * f).floor().max(0.) as usize;
        let x1 = ((f32::from(b.origin.x + b.size.width) * f).ceil() as usize).min(self.w);
        let y1 = ((f32::from(b.origin.y + b.size.height) * f).ceil() as usize).min(self.h);
        (x0, y0, x1.max(x0), y1.max(y0))
    }
    /// The pixels of `b` near (`tol` in every channel) one of `colours`.
    fn mask(&self, b: Bounds<Pixels>, colours: &[[u8; 3]], tol: i32) -> Mask {
        let (x0, y0, x1, y1) = self.region(b);
        let mut on = Vec::with_capacity((x1 - x0) * (y1 - y0));
        for y in y0..y1 {
            for x in x0..x1 {
                let c = self.at(x, y);
                on.push(colours.iter().any(|k| distance(c, *k) <= tol));
            }
        }
        Mask { x0, y0, w: x1 - x0, h: y1 - y0, on }
    }
}

/// How a shape of `fill` is drawn in `b`: its fill's pixels (cropped; for the corners), the pixels of the shape (fill, line and the edges' blends, at least half covered: cropped; for
/// the overlap and the share of its box), the box of its fill and the box of the shape, and how many of its pixels are of the line.
struct Look {
    fill: Mask,
    shape: Mask,
    fill_box: (usize, usize, usize, usize),
    union_box: (usize, usize, usize, usize),
    line: usize,
    centre: [u8; 3],
}

const TOL: i32 = 24;

fn look(p: &Pic, b: Bounds<Pixels>, fill: [u8; 3]) -> Look {
    let m = p.mask(b, &[fill], TOL);
    let fill_box = m.bbox().unwrap_or_else(|| panic!("no pixels of the fill {fill:?} in {b:?}"));
    // The ground: the region's top left pixel (outside the shape: the preview's box and the placed shape's region are larger than the outline).
    let (x0, y0, x1, y1) = p.region(b);
    let ground = p.at(x0, y0);
    let half = distance(fill, ground);
    let mut on = Vec::with_capacity((x1 - x0) * (y1 - y0));
    for y in y0..y1 {
        for x in x0..x1 {
            on.push(distance(p.at(x, y), ground) * 2 > half);
        }
    }
    let u = Mask { x0, y0, w: x1 - x0, h: y1 - y0, on };
    let union_box = u.bbox().expect("the fill is in the shape");
    let line = p.mask(b, &[line_of(fill)], TOL).count();
    let centre = p.at((fill_box.0 + fill_box.2) / 2, (fill_box.1 + fill_box.3) / 2);
    Look { fill: m.crop(), shape: u.crop(), fill_box, union_box, line, centre }
}

impl Look {
    /// The spread of the outline (device pixels): the middle of the fill's and the shape's (the outline is the middle of its line).
    fn spread(&self) -> (f64, f64) {
        let (a, b) = (self.fill.spread(), self.shape.spread());
        ((a.0 + b.0) / 2., (a.1 + b.1) / 2.)
    }
    /// The box of the outline (device pixels): the middle of the box of the fill and the box with the line (the outline is the middle of its line).
    fn mid(&self) -> (f64, f64) {
        let (f, u) = (self.fill_box, self.union_box);
        (((f.2 - f.0) + (u.2 - u.0)) as f64 / 2., ((f.3 - f.1) + (u.3 - u.1)) as f64 / 2.)
    }
    fn mid_centre(&self) -> (f64, f64) {
        let (f, u) = (self.fill_box, self.union_box);
        ((f.0 + f.2 + u.0 + u.2) as f64 / 4., (f.1 + f.3 + u.1 + u.3) as f64 / 4.)
    }
    /// The shape's share of its box.
    fn ratio(&self) -> f64 {
        self.shape.count() as f64 / (self.shape.w * self.shape.h) as f64
    }
    /// Whether each corner of the fill's box (top left, top right, bottom right, bottom left) has its 2 x 2 pixels filled.
    fn corners(&self) -> [bool; 4] {
        let m = &self.fill;
        let (r, b) = (m.w - 2, m.h - 2);
        let full = |x: usize, y: usize| m.get(x, y) && m.get(x + 1, y) && m.get(x, y + 1) && m.get(x + 1, y + 1);
        [full(0, 0), full(r, 0), full(r, b), full(0, b)]
    }
}

/// The overlap (intersection over union) of a preview and a placed shape, the shape made as wide as the preview with its own aspect, both at the middle of one canvas.
fn iou(preview: &Mask, placed: &Mask) -> f64 {
    let w = preview.w;
    let h = ((placed.h as f64 * w as f64 / placed.w as f64).round() as usize).max(1);
    let ch = preview.h.max(h) + 2;
    let a = preview.placed_in(preview.w, preview.h, w, ch);
    let b = placed.placed_in(w, h, w, ch);
    let (i, u) = a.iter().zip(&b).fold((0usize, 0usize), |(i, u), (x, y)| (i + usize::from(*x && *y), u + usize::from(*x || *y)));
    i as f64 / u.max(1) as f64
}

fn tile(id: &str) -> Bounds<Pixels> {
    buttons::bounds(id).unwrap_or_else(|| panic!("the tile {id} is drawn"))
}

fn preview_box(item: &StencilItem) -> Bounds<Pixels> {
    buttons::bounds(&format!("{}#preview", item.id)).unwrap_or_else(|| panic!("the preview of {} is drawn", item.id))
}

/// The look of every stencil's preview (in the table's order).
fn previews(s: &mut Scenario, fill: Option<u32>) -> Vec<Look> {
    s.settle();
    let p = pic(s);
    STENCILS.iter().map(|item| look(&p, preview_box(item), fill_of(item, fill))).collect()
}

/// Each stencil placed on an empty page (nothing selected, so no connector) with no label, and how each is drawn; the page is emptied again after.
fn placed(s: &mut Scenario, fill: Option<u32>) -> Vec<Look> {
    let mut ids = Vec::new();
    for item in STENCILS.iter() {
        s.update(|e, _, cx| {
            if let Some(st) = e.format_state_mut::<State>() {
                st.selection = None;
            }
            editor::place_stencil(e, item.id, cx);
            let id = e.format_state::<State>().and_then(|st| st.selection).expect("placed and selected");
            let mut d = (*e.presentation().diagram.clone().unwrap()).clone();
            d.set_label(id, "").unwrap();
            editor::commit(e, d, cx);
            if let Some(st) = e.format_state_mut::<State>() {
                st.selection = None;
            }
            cx.notify();
        });
        ids.push(s.with(|e, _| e.presentation().diagram.as_ref().unwrap().shapes.last().unwrap().clone()));
    }
    s.settle();
    let p = pic(s);
    let looks = STENCILS
        .iter()
        .zip(&ids)
        .map(|(item, shape)| {
            assert_eq!(shape.kind, item.kind, "{} placed its kind", item.id);
            let (l, t) = s.with(|e, _| editor::window_point(e, shape.x, shape.y)).expect("the page is drawn");
            let (r, b) = s.with(|e, _| editor::window_point(e, shape.x + shape.width, shape.y + shape.height)).unwrap();
            assert!(r * p.f < p.w as f32 && b * p.f < p.h as f32, "{} is in the window: {r} {b}", item.id);
            let bounds = Bounds::new(gpui_kit::point(gpui_kit::px(l - 3.), gpui_kit::px(t - 3.)), gpui_kit::size(gpui_kit::px(r - l + 6.), gpui_kit::px(b - t + 6.)));
            look(&p, bounds, fill_of(item, fill))
        })
        .collect();
    s.update(|e, _, cx| editor::commit(e, ibis_doc_model::diagram::Diagram::new(), cx));
    looks
}

/// The shape's fill's share and corners for its kind (the design's 3.0).
fn shape_marks(item: &StencilItem, l: &Look) -> Result<(), String> {
    let (r, c) = (l.ratio(), l.corners());
    let ok = match item.kind {
        DiagramShapeKind::Rectangle => r >= 0.95 && c.iter().all(|c| *c),
        DiagramShapeKind::RoundedRectangle => (0.93..0.99).contains(&r) && c.iter().all(|c| !*c),
        DiagramShapeKind::Ellipse => (0.72..0.86).contains(&r) && c.iter().all(|c| !*c),
        DiagramShapeKind::Diamond => (0.40..0.60).contains(&r) && c.iter().all(|c| !*c),
        DiagramShapeKind::Parallelogram => (0.72..0.88).contains(&r) && !c[0] && !c[2],
    };
    if ok { Ok(()) } else { Err(format!("{}: {:?} fill {r:.3} of its box, corners {c:?}", item.id, item.kind)) }
}

/// F16-01 and F16-02 on what is drawn now: each preview is its placed shape (IoU at least 0.85 and the best of the five kinds) and has its kind's marks.
fn check_shapes(previews: &[Look], placed: &[Look]) -> Vec<String> {
    let mut errors = Vec::new();
    for (i, item) in STENCILS.iter().enumerate() {
        let own = iou(&previews[i].shape, &placed[i].shape);
        if own < 0.85 {
            errors.push(format!("{}: IoU with its placed shape {own:.3}", item.id));
        }
        for (j, other) in STENCILS.iter().enumerate() {
            let theirs = iou(&previews[i].shape, &placed[j].shape);
            if other.kind != item.kind && theirs >= own {
                errors.push(format!("{}: nearer the placed {} ({theirs:.3}) than its own ({own:.3})", item.id, other.id));
            }
        }
        if let Err(e) = shape_marks(item, &previews[i]) {
            errors.push(format!("preview {e}"));
        }
    }
    errors
}

/// F16-01, F16-02.
fn each_is_its_shape() {
    let _probe = buttons::Probe::new();
    let mut s = new_window();
    let (v, p) = (previews(&mut s, None), placed(&mut s, None));
    // The placed shapes themselves have the marks of their kinds (the measure is right).
    for (item, l) in STENCILS.iter().zip(&p) {
        shape_marks(item, l).unwrap_or_else(|e| panic!("the placed shape {e}"));
    }
    let errors = check_shapes(&v, &p);
    assert!(errors.is_empty(), "F16-01/02:\n{}", errors.join("\n"));
}

/// F16-03: the fill of the preview is the placed shape's, and the preview has its line.
fn fill_and_line() {
    let _probe = buttons::Probe::new();
    let mut s = new_window();
    let (v, p) = (previews(&mut s, None), placed(&mut s, None));
    let mut errors = Vec::new();
    for (i, item) in STENCILS.iter().enumerate() {
        if distance(v[i].centre, p[i].centre) > 2 {
            errors.push(format!("{}: fill {:?}, the placed shape's {:?}", item.id, v[i].centre, p[i].centre));
        }
        let u = v[i].union_box;
        let perimeter = 2 * ((u.2 - u.0) + (u.3 - u.1));
        if (v[i].line as f64) < 0.3 * perimeter as f64 {
            errors.push(format!("{}: {} pixels of the line {:?} on a perimeter of {perimeter}", item.id, v[i].line, line_of(fill_of(item, None))));
        }
    }
    assert!(errors.is_empty(), "F16-03:\n{}", errors.join("\n"));
}

fn press(s: &mut Scenario, b: Bounds<Pixels>) {
    let (x, y) = (f32::from(b.origin.x + b.size.width / 2.), f32::from(b.origin.y + b.size.height / 2.));
    s.click((x, y));
}

/// F16-04: a quick colour (blue; orange, the decision's own) colours every preview and every placed shape, the shapes keeping their forms.
fn quick_colour() {
    let _probe = buttons::Probe::new();
    let mut s = new_window();
    for (id, colour) in [("vsdx-color-blue", 0x4472c4u32), ("vsdx-color-orange", 0xed7d31)] {
        let b = buttons::bounds(id).unwrap_or_else(|| panic!("the quick colour {id} is drawn"));
        press(&mut s, b);
        assert_eq!(s.with(|e, _| e.format_state::<State>().and_then(|st| st.fill)), Some(colour), "{id} chosen");
        let (v, p) = (previews(&mut s, Some(colour)), placed(&mut s, Some(colour)));
        for (i, item) in STENCILS.iter().enumerate() {
            assert!(distance(v[i].centre, rgb(colour)) <= 2 && distance(p[i].centre, rgb(colour)) <= 2, "{id}: {} preview {:?}, placed {:?}", item.id, v[i].centre, p[i].centre);
        }
        let errors = check_shapes(&v, &p);
        assert!(errors.is_empty(), "F16-04 {id}:\n{}", errors.join("\n"));
    }
    // No quick colour again (the state the palette starts with; the palette has no button to take the choice away): each preview has its own colour.
    s.update(|e, _, cx| {
        e.format_state_mut::<State>().unwrap().fill = None;
        cx.notify();
    });
    let v = previews(&mut s, None);
    for (i, item) in STENCILS.iter().enumerate() {
        assert!(distance(v[i].centre, rgb(item.color)) <= 2, "{}: back to its own colour: {:?}", item.id, v[i].centre);
    }
}

/// F16-05: the preview's outline has the aspect of its shape.
fn aspect() {
    let _probe = buttons::Probe::new();
    let mut s = new_window();
    let (v, p) = (previews(&mut s, None), placed(&mut s, None));
    let errors = aspect_errors(&sizes(&mut s, &v, &p));
    assert!(errors.is_empty(), "F16-05:\n{}", errors.join("\n"));
}

/// The width and height (device pixels) of the outline of preview `v` of `item`, from its spread against that of the same shape placed on the page at 100% (`p`; its outline is
/// `item`'s size in points at 96 dpi): a shape of one kind spreads in proportion to its width and height, whatever its form, and its sharp tips (few pixels) count little.
fn size(v: &Look, p: &Look, item: &StencilItem, f: f64) -> (f64, f64) {
    let (a, b) = (v.spread(), p.spread());
    (a.0 / b.0 * item.width * 96. / 72. * f, a.1 / b.1 * item.height * 96. / 72. * f)
}

fn sizes(s: &mut Scenario, v: &[Look], p: &[Look]) -> Vec<(f64, f64)> {
    let f = f64::from(s.update(|_, w, _| w.scale_factor()));
    STENCILS.iter().enumerate().map(|(i, item)| size(&v[i], &p[i], item, f)).collect()
}

fn aspect_errors(sizes: &[(f64, f64)]) -> Vec<String> {
    let mut errors = Vec::new();
    for (i, item) in STENCILS.iter().enumerate() {
        let (w, h) = sizes[i];
        let want_h = w * item.height / item.width;
        if (want_h - h).abs() > 1.5 || w <= h {
            errors.push(format!("{}: outline {w:.1} x {h:.1} device px, {:.3} wide to high, the shape's {:.3}", item.id, w / h, item.width / item.height));
        }
    }
    errors
}

fn scale_errors(sizes: &[(f64, f64)]) -> Vec<String> {
    // The scale: the middle of each preview's own (its width's and its height's; the middle, so that one measured badly does not make the scale).
    let mut scales: Vec<f64> = STENCILS.iter().enumerate().flat_map(|(i, item)| [sizes[i].0 / item.width, sizes[i].1 / item.height]).collect();
    scales.sort_by(f64::total_cmp);
    let scale = scales[scales.len() / 2];
    let mut errors = Vec::new();
    for (i, item) in STENCILS.iter().enumerate() {
        let (w, h) = sizes[i];
        if (w - item.width * scale).abs() > 1.5 || (h - item.height * scale).abs() > 1.5 {
            errors.push(format!("{}: outline {w:.1} x {h:.1} device px, at the one scale {:.1} x {:.1}", item.id, item.width * scale, item.height * scale));
        }
    }
    errors
}

/// F16-06: one scale for all (D2 A): their sizes are the shapes' sizes to one another (the decision higher than the process).
fn one_scale() {
    let _probe = buttons::Probe::new();
    let mut s = new_window();
    let (v, p) = (previews(&mut s, None), placed(&mut s, None));
    let sizes = sizes(&mut s, &v, &p);
    let errors = scale_errors(&sizes);
    assert!(errors.is_empty(), "F16-06:\n{}", errors.join("\n"));
    let (process, decision) = (STENCILS.iter().position(|i| i.kind == DiagramShapeKind::Rectangle).unwrap(), STENCILS.iter().position(|i| i.kind == DiagramShapeKind::Diamond).unwrap());
    assert!(sizes[decision].1 > sizes[process].1 + 1.0, "the decision's preview is higher than the process's");
}

/// F16-07: the preview is in the middle of its tile, above its name, inside the tile; the tiles are of one height.
fn sits_in_tile() {
    let _probe = buttons::Probe::new();
    let mut s = new_window();
    let v = previews(&mut s, None);
    let f = s.update(|_, w, _| w.scale_factor());
    let mut errors = Vec::new();
    let mut heights = Vec::new();
    for (i, item) in STENCILS.iter().enumerate() {
        let (t, b) = (tile(item.id), preview_box(item));
        let label = buttons::bounds(&format!("{}#label", item.id)).expect("the name is drawn");
        heights.push(f32::from(t.size.height));
        let inside = |r: Bounds<Pixels>| r.origin.x >= t.origin.x && r.origin.y >= t.origin.y && r.origin.x + r.size.width <= t.origin.x + t.size.width + gpui_kit::px(0.01) && r.origin.y + r.size.height <= t.origin.y + t.size.height + gpui_kit::px(0.01);
        if !inside(b) || !inside(label) {
            errors.push(format!("{}: preview {b:?} or name {label:?} not in the tile {t:?}", item.id));
        }
        if (f32::from(b.origin.x + b.size.width / 2.) - f32::from(t.origin.x + t.size.width / 2.)).abs() > 0.5 {
            errors.push(format!("{}: the preview is not in the middle of the tile", item.id));
        }
        if label.origin.y < b.origin.y + b.size.height {
            errors.push(format!("{}: the name {label:?} is over the preview {b:?}", item.id));
        }
        // The picture is in the middle of its box.
        let (cx, cy) = v[i].mid_centre();
        let (bx, by) = (f32::from(b.origin.x + b.size.width / 2.) * f, f32::from(b.origin.y + b.size.height / 2.) * f);
        if (cx - f64::from(bx)).abs() > 1.0 || (cy - f64::from(by)).abs() > 1.0 {
            errors.push(format!("{}: the picture's middle ({cx:.1}, {cy:.1}) is not the box's ({bx:.1}, {by:.1})", item.id));
        }
    }
    if heights.iter().any(|h| (h - heights[0]).abs() > 0.01) {
        errors.push(format!("the tiles' heights differ: {heights:?}"));
    }
    assert!(errors.is_empty(), "F16-07:\n{}", errors.join("\n"));
}

fn luminance(c: [u8; 3]) -> f64 {
    let ch = |v: u8| {
        let v = f64::from(v) / 255.;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * ch(c[0]) + 0.7152 * ch(c[1]) + 0.0722 * ch(c[2])
}

/// F16-10: in dark mode (D1 A: on the tile's dark ground, as they are) the previews are the shapes, of the same colours as in light, and each stands out from the ground.
fn dark() {
    let _probe = buttons::Probe::new();
    let mut s = new_window();
    let light = previews(&mut s, None);
    s.with_app(|app| palette::follow(gpui_kit::WindowAppearance::Dark, None, app));
    assert!(palette::is_dark());
    s.settle();
    let (v, p) = (previews(&mut s, None), placed(&mut s, None));
    let ground = s.with(|_, cx| {
        use gpui_kit::component::ActiveTheme as _;
        let c: gpui_kit::Rgba = cx.theme().background.into();
        [(c.r * 255.).round() as u8, (c.g * 255.).round() as u8, (c.b * 255.).round() as u8]
    });
    s.with_app(|app| palette::follow(gpui_kit::WindowAppearance::Light, None, app));
    let mut errors = check_shapes(&v, &p);
    for (i, item) in STENCILS.iter().enumerate() {
        if distance(v[i].centre, light[i].centre) > 2 {
            errors.push(format!("{}: {:?} in dark, {:?} in light", item.id, v[i].centre, light[i].centre));
        }
        let (a, b) = (luminance(fill_of(item, None)), luminance(ground));
        let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
        if ratio < 1.5 {
            errors.push(format!("{}: {ratio:.2} to the ground {ground:?}", item.id));
        }
    }
    assert!(errors.is_empty(), "F16-10:\n{}", errors.join("\n"));
}

/// F16-11: at display scales 1, 1.5 and 2 the previews are of one size in window points and are the shapes; at 2 the line is a band of at most 3 pixels.
fn display_scales() {
    let _probe = buttons::Probe::new();
    let mut sizes: Vec<(f32, Vec<(f64, f64)>)> = Vec::new();
    let mut errors = Vec::new();
    for scale in [1.0f32, 1.5, 2.0] {
        with_window_scale(scale, || {
            let mut s = new_window();
            let (v, p) = (previews(&mut s, None), placed(&mut s, None));
            let f = f64::from(s.update(|_, w, _| w.scale_factor()));
            assert!((f - f64::from(scale)).abs() < 0.01, "the window's scale {f}");
            errors.extend(check_shapes(&v, &p).into_iter().map(|e| format!("scale {scale}: {e}")));
            let measured = STENCILS.iter().enumerate().map(|(i, item)| size(&v[i], &p[i], item, f)).map(|(w, h)| (w / f, h / f)).collect();
            sizes.push((scale, measured));
            if scale == 2.0 {
                // The band of the line at the middle of the process's top edge.
                let process = STENCILS.iter().position(|i| i.kind == DiagramShapeKind::Rectangle).unwrap();
                let l = &v[process];
                let p = pic(&mut s);
                let x = (l.union_box.0 + l.union_box.2) / 2;
                let band = (l.union_box.1..l.fill_box.1 + 1).filter(|y| distance(p.at(x, *y), fill_of(&STENCILS[process], None)) > TOL).count();
                if band > 3 {
                    errors.push(format!("scale 2: the line is a band of {band} pixels"));
                }
            }
        });
    }
    // The size in window points at every scale: the outline at the palette's one scale, within half a point and a device pixel (the edge's rounding to the pixels).
    let one = ibis_office_vsdx::editor::preview_scale(&STENCILS);
    for (scale, v) in &sizes {
        for (i, item) in STENCILS.iter().enumerate() {
            let (want, got) = ((item.width * f64::from(one), item.height * f64::from(one)), v[i]);
            let tol = 0.5 + 1.0 / f64::from(*scale);
            if (want.0 - got.0).abs() > tol || (want.1 - got.1).abs() > tol {
                errors.push(format!("{}: {got:?} points at scale {scale}, the outline {want:?}", item.id));
            }
        }
    }
    assert!(errors.is_empty(), "F16-11:\n{}", errors.join("\n"));
}

/// F16-12: the drawing's zoom (25%, 200%, 400%) changes the page, not the previews; at 200% the previews are still the placed shapes.
fn drawing_zoom() {
    let _probe = buttons::Probe::new();
    let mut s = new_window();
    let before: Vec<(f64, f64)> = previews(&mut s, None).iter().map(Look::mid).collect();
    let mut errors = Vec::new();
    for zoom in [0.25f32, 2.0, 4.0] {
        s.update(|e, _, cx| {
            e.zoom = Some(zoom);
            cx.notify();
        });
        let v = previews(&mut s, None);
        for (i, item) in STENCILS.iter().enumerate() {
            let m = v[i].mid();
            if (m.0 - before[i].0).abs() > 1.0 || (m.1 - before[i].1).abs() > 1.0 {
                errors.push(format!("{} at {zoom}: {m:?}, {:?} at 100%", item.id, before[i]));
            }
        }
        if zoom == 2.0 {
            // The first two rows of the page's shapes in the window at 200%.
            s.size(2700., 1500.);
            let p = placed(&mut s, None);
            s.size(1800., 1100.);
            errors.extend(check_shapes(&v, &p).into_iter().map(|e| format!("zoom 200%: {e}")));
        }
    }
    assert!(errors.is_empty(), "F16-12:\n{}", errors.join("\n"));
}

/// F16-13: in a low window the palette scrolls, and each preview is drawn in its own tile before, after scrolling down and back.
fn scrolls() {
    let _probe = buttons::Probe::new();
    let mut s = new_window();
    s.size(900., 420.);
    let palette = buttons::bounds("vsdx-palette").expect("the palette is drawn");
    let at = (f32::from(palette.origin.x + palette.size.width / 2.), f32::from(palette.origin.y + palette.size.height / 2.));
    let mut checked = 0;
    let mut first_tile = Vec::new();
    for (step, dy) in [(0, 0.0f32), (1, -200.0), (2, 200.0)] {
        if dy != 0.0 {
            s.wheel(at, dy);
            s.settle();
        }
        let p = pic(&mut s);
        first_tile.push(f32::from(tile(STENCILS[0].id).origin.y));
        // (The palette's place in the window is `palette`, taken before it scrolled: its probe moves with what it scrolls.)
        for item in STENCILS.iter() {
            let t = tile(item.id);
            if t.origin.y < palette.origin.y || t.origin.y + t.size.height > palette.origin.y + palette.size.height {
                continue;
            }
            checked += 1;
            // The pixels of its colour in the palette's width at the tile's rows are all inside the tile's preview box.
            let band = Bounds::new(gpui_kit::point(palette.origin.x, t.origin.y), gpui_kit::size(palette.size.width, t.size.height));
            let m = p.mask(band, &[fill_of(item, None)], TOL);
            let bb = m.bbox().unwrap_or_else(|| panic!("step {step}: {} has no picture", item.id));
            let (x0, y0, x1, y1) = p.region(preview_box(item));
            assert!(bb.0 + 1 >= x0 && bb.1 + 1 >= y0 && bb.2 <= x1 + 1 && bb.3 <= y1 + 1, "step {step}: {}'s picture {bb:?} is not in its box {:?}", item.id, (x0, y0, x1, y1));
        }
    }
    assert!(first_tile[1] < first_tile[0] - 50., "the palette scrolled: {first_tile:?}");
    assert!((first_tile[2] - first_tile[0]).abs() < 0.5, "and back: {first_tile:?}");
    assert!(checked >= 6, "tiles checked: {checked}");
}

fn shape_count(s: &mut Scenario) -> usize {
    s.with(|e, _| e.presentation().diagram.as_ref().map_or(0, |d| d.shapes.len()))
}

/// F16-14, F16-15: a click on the picture, on the tile's margin and on the corner of the preview's box outside a diamond each place one shape; one undo takes one away; a tap places too.
fn click_anywhere() {
    let _probe = buttons::Probe::new();
    let mut s = new_window();
    let mut n = 0;
    for item in STENCILS.iter().filter(|i| matches!(i.kind, DiagramShapeKind::Diamond | DiagramShapeKind::Parallelogram)) {
        let (t, b) = (tile(item.id), preview_box(item));
        let points = [
            (f32::from(b.origin.x + b.size.width / 2.), f32::from(b.origin.y + b.size.height / 2.)),
            (f32::from(t.origin.x) + 4., f32::from(t.origin.y) + 4.),
            (f32::from(b.origin.x) + 1., f32::from(b.origin.y) + 1.),
        ];
        for at in points {
            s.click(at);
            n += 1;
            assert_eq!(shape_count(&mut s), n, "{} pressed at {at:?}", item.id);
            assert_eq!(s.with(|e, _| e.presentation().diagram.as_ref().unwrap().shapes.last().unwrap().kind), item.kind);
        }
    }
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    assert_eq!(shape_count(&mut s), n - 1, "one undo takes one shape away");
    let process = STENCILS.iter().find(|i| i.kind == DiagramShapeKind::Rectangle).unwrap();
    let b = preview_box(process);
    s.finger_tap((f32::from(b.origin.x + b.size.width / 2.), f32::from(b.origin.y + b.size.height / 2.)));
    assert_eq!(shape_count(&mut s), n, "F16-15: a tap on the picture places it");
}

/// F16-16: the pointer over a tile colours the tile; the preview stays, of its colour.
fn hover() {
    let _probe = buttons::Probe::new();
    let mut s = new_window();
    let item = &STENCILS[0];
    let before = previews(&mut s, None);
    let t = tile(item.id);
    let corner = |p: &Pic| p.at((f32::from(t.origin.x + gpui_kit::px(3.)) * p.f) as usize, (f32::from(t.origin.y + gpui_kit::px(3.)) * p.f) as usize);
    let ground = corner(&pic(&mut s));
    s.hover((f32::from(t.origin.x + t.size.width / 2.), f32::from(t.origin.y + t.size.height - gpui_kit::px(3.))));
    assert_eq!(buttons::bounds(item.id), Some(t));
    let after = previews(&mut s, None);
    let hovered = corner(&pic(&mut s));
    let (background, accent) = s.with(|_, cx| {
        use gpui_kit::component::ActiveTheme as _;
        (cx.theme().background, cx.theme().accent)
    });
    if background != accent {
        assert!(distance(ground, hovered) > 0, "the tile is coloured under the pointer: {ground:?}");
    }
    let (a, b) = (before[0].fill.count() as f64, after[0].fill.count() as f64);
    assert!((a - b).abs() <= a * 0.05, "the preview stays: {a} pixels, {b} under the pointer");
    assert!(distance(before[0].centre, after[0].centre) <= 2, "of its colour");
}
