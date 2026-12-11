// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/292)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The stencils of the diagram window: the six basic flowchart shapes (what they are, their size and colour, the words; the palette's preview of each is the outline of the shape it places, `editor::preview`), the quick fill colours, where a placed shape goes
//! (beside the selected shape and joined to it, or in the first free place of the page) and the two starter templates. The table, the sizes, the colours, the placement beside the
//! selection (to its right, or below when it does not fit) and the templates are from masanork's prototype of the diagram creation (`visio_stencil.rs`, #292); here they are on the
//! diagram model, in points, without the window: the placement takes the first free place (not the count of the shapes), so that shapes taken away or moved are not placed over, and the
//! template goes where the shapes are not. Everything is a pure function of the diagram: the caller keeps a copy of the diagram for its undo.

use ibis_doc_model::diagram::{Diagram, DiagramError, DiagramShape, DiagramShapeId, DiagramShapeKind, DiagramSide};

/// One EMU (the prototype's unit) in points.
const fn pt(emu: i64) -> f64 {
    emu as f64 / 12_700.0
}

#[derive(Clone, Copy, Debug)]
pub struct StencilItem {
    /// The element id of its button (`vsdx-stencil-<name>`).
    pub id: &'static str,
    pub kind: DiagramShapeKind,
    /// The i18n key of its name, and of the label a new shape has.
    pub label_key: &'static str,
    pub default_text_key: &'static str,
    pub color: u32,
    /// Points.
    pub width: f64,
    pub height: f64,
}

/// The basic flowchart shapes of the palette, in its order (two to a row).
pub const STENCILS: [StencilItem; 6] = [
    StencilItem { id: "vsdx-stencil-process", kind: DiagramShapeKind::Rectangle, label_key: "vsdx.stencil.process", default_text_key: "vsdx.stencil.default.process", color: 0x4472c4, width: pt(1_800_000), height: pt(900_000) },
    StencilItem { id: "vsdx-stencil-decision", kind: DiagramShapeKind::Diamond, label_key: "vsdx.stencil.decision", default_text_key: "vsdx.stencil.default.decision", color: 0xed7d31, width: pt(1_800_000), height: pt(1_100_000) },
    StencilItem { id: "vsdx-stencil-terminator", kind: DiagramShapeKind::Ellipse, label_key: "vsdx.stencil.terminator", default_text_key: "vsdx.stencil.default.start", color: 0x70ad47, width: pt(1_650_000), height: pt(820_000) },
    StencilItem { id: "vsdx-stencil-rounded", kind: DiagramShapeKind::RoundedRectangle, label_key: "vsdx.stencil.rounded", default_text_key: "vsdx.stencil.default.rounded", color: 0x2e8b8b, width: pt(1_800_000), height: pt(900_000) },
    StencilItem { id: "vsdx-stencil-data", kind: DiagramShapeKind::Parallelogram, label_key: "vsdx.stencil.data", default_text_key: "vsdx.stencil.default.data", color: 0x7030a0, width: pt(1_850_000), height: pt(900_000) },
    StencilItem { id: "vsdx-stencil-box", kind: DiagramShapeKind::Rectangle, label_key: "vsdx.stencil.box", default_text_key: "vsdx.stencil.default.box", color: 0x5b9bd5, width: pt(1_800_000), height: pt(900_000) },
];

/// The colour of the label of a shape placed from the palette or a template: white, on the stencils' own fills (the drawing itself has no colour of its own: a shape's label is in its Character Color,
/// which is black unless it was given another, so the stencil gives the shape the white here).
pub const STENCIL_TEXT_COLOR: u32 = 0xffffff;

/// The quick fill colours (element id, colour), in the palette's order.
pub const QUICK_COLORS: [(&str, u32); 6] = [
    ("vsdx-color-blue", 0x4472c4),
    ("vsdx-color-sky", 0x5b9bd5),
    ("vsdx-color-green", 0x70ad47),
    ("vsdx-color-orange", 0xed7d31),
    ("vsdx-color-gold", 0xbf9000),
    ("vsdx-color-slate", 0x595959),
];

/// The gap between a placed shape and the one it is placed beside: to the right, and below (the prototype's 680 000 and 600 000 EMU).
const GAP_X: f64 = pt(680_000);
const GAP_Y: f64 = pt(600_000);
/// The page's margin (a tenth of the page, at least 450 000 EMU).
const MIN_MARGIN: f64 = pt(450_000);

pub fn rgb(color: u32) -> [u8; 3] {
    [(color >> 16) as u8, (color >> 8) as u8, color as u8]
}

pub fn item(id: &str) -> Option<&'static StencilItem> {
    STENCILS.iter().find(|s| s.id == id)
}

fn margins(diagram: &Diagram) -> (f64, f64) {
    ((diagram.page.0 / 12.0).max(MIN_MARGIN), (diagram.page.1 / 10.0).max(MIN_MARGIN))
}

fn overlaps(a: (f64, f64, f64, f64), s: &DiagramShape) -> bool {
    a.0 < s.right() && s.x < a.0 + a.2 && a.1 < s.bottom() && s.y < a.1 + a.3
}

/// The first place of the page, row by row, where a shape of `width` x `height` overlaps no shape (the page grows to hold it when the rows go past its end).
fn first_free_place(diagram: &Diagram, width: f64, height: f64) -> (f64, f64) {
    let (margin_x, margin_y) = margins(diagram);
    let widest = STENCILS.iter().map(|s| s.width).fold(0.0, f64::max);
    let highest = STENCILS.iter().map(|s| s.height).fold(0.0, f64::max);
    let (cell_w, cell_h) = (widest + GAP_X, highest + GAP_Y);
    let columns = (((diagram.page.0 - margin_x * 2.0 + GAP_X) / cell_w).floor() as usize).max(1);
    for index in 0..10_000usize {
        let (column, row) = (index % columns, index / columns);
        let (x, y) = (margin_x + column as f64 * cell_w, margin_y + row as f64 * cell_h);
        if !diagram.shapes.iter().any(|s| overlaps((x, y, width, height), s)) {
            return (x, y);
        }
    }
    (margin_x, margin_y)
}

/// What `place` made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub shape: DiagramShapeId,
    /// Joined to the shape it was placed beside by a connector (with an arrowhead at its end).
    pub joined: bool,
}

/// Put the shape of `stencil` on the page with `label`, in `fill` (a colour override) or the stencil's own. With an `anchor` (the one selected shape) it goes to the anchor's right, and
/// below it where the right does not fit the page (the prototype's rule), and with `auto_connect` a connector from the anchor to it is made; without, it goes to the first free
/// place of the page.
pub fn place(diagram: &mut Diagram, stencil: &StencilItem, anchor: Option<DiagramShapeId>, auto_connect: bool, fill: Option<u32>, label: &str) -> Result<Placed, DiagramError> {
    let colour = rgb(fill.unwrap_or(stencil.color));
    let anchor_shape = match anchor {
        Some(id) => Some(diagram.shape(id).ok_or(DiagramError::NoSuchShape(id))?.clone()),
        None => None,
    };
    let (margin_x, _) = margins(diagram);
    let (x, y, sides) = match &anchor_shape {
        Some(prev) => {
            let right_x = prev.right() + GAP_X;
            if right_x + stencil.width <= diagram.page.0 - margin_x / 2.0 {
                (right_x, prev.y + (prev.height - stencil.height) / 2.0, Some((DiagramSide::Right, DiagramSide::Left)))
            } else {
                let below_x = (prev.x + (prev.width - stencil.width) / 2.0).clamp(margin_x / 2.0, (diagram.page.0 - stencil.width - margin_x / 2.0).max(margin_x / 2.0));
                (below_x, prev.bottom() + GAP_Y, Some((DiagramSide::Bottom, DiagramSide::Top)))
            }
        }
        None => {
            let (x, y) = first_free_place(diagram, stencil.width, stencil.height);
            (x, y, None)
        }
    };
    let id = diagram.place(stencil.kind, x, y.max(0.0), stencil.width, stencil.height, colour, label)?;
    diagram.set_text_color(id, rgb(STENCIL_TEXT_COLOR))?;
    let joined = match (&anchor_shape, sides) {
        (Some(prev), Some((from, to))) if auto_connect => {
            diagram.connect((prev.id, from), (id, to), (false, true))?;
            true
        }
        _ => false,
    };
    Ok(Placed { shape: id, joined })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Template {
    BasicFlow,
    DecisionFlow,
}

/// Put a starter template on the page: its shapes and the connectors between them, where no shape is (below what the page holds, from the left margin; on an empty page where the
/// prototype put it). The words are `text(key)`. The ids of the shapes put.
pub fn insert_template(diagram: &mut Diagram, template: Template, text: &dyn Fn(&str) -> String) -> Result<Vec<DiagramShapeId>, DiagramError> {
    let (margin_x, margin_y) = margins(diagram);
    let page = diagram.page;
    // The shapes of the template as (kind, x, y, width, height, colour, key), then the joins (from, from side, to, to side), all from the template's own top left.
    type Part = (DiagramShapeKind, f64, f64, f64, f64, u32, &'static str);
    let (parts, joins, centre): (Vec<Part>, Vec<(usize, DiagramSide, usize, DiagramSide)>, bool) = match template {
        Template::BasicFlow => {
            let w = (page.0 / 6.0).clamp(pt(1_300_000), pt(1_850_000));
            let h = (page.1 / 7.0).clamp(pt(720_000), pt(960_000));
            let gap = ((page.0 - w * 4.0) / 5.0).clamp(pt(320_000), pt(750_000));
            let step = w + gap;
            (
                vec![
                    (DiagramShapeKind::Ellipse, 0.0, 0.0, w, h, 0x70ad47, "vsdx.stencil.default.start"),
                    (DiagramShapeKind::Rectangle, step, 0.0, w, h, 0x4472c4, "vsdx.template.step1"),
                    (DiagramShapeKind::Rectangle, step * 2.0, 0.0, w, h, 0x4472c4, "vsdx.template.step2"),
                    (DiagramShapeKind::Ellipse, step * 3.0, 0.0, w, h, 0x595959, "vsdx.stencil.default.end"),
                ],
                vec![(0, DiagramSide::Right, 1, DiagramSide::Left), (1, DiagramSide::Right, 2, DiagramSide::Left), (2, DiagramSide::Right, 3, DiagramSide::Left)],
                true,
            )
        }
        Template::DecisionFlow => {
            let w = (page.0 / 6.0).clamp(pt(1_300_000), pt(1_800_000));
            let h = (page.1 / 7.0).clamp(pt(740_000), pt(960_000));
            let dh = h * 1.25;
            let gap = ((page.0 - w * 3.0) / 4.0).clamp(pt(400_000), pt(850_000));
            let step = w + gap;
            let drop = dh + pt(650_000);
            (
                vec![
                    (DiagramShapeKind::Ellipse, 0.0, (dh - h) / 2.0, w, h, 0x70ad47, "vsdx.stencil.default.start"),
                    (DiagramShapeKind::Diamond, step, 0.0, w, dh, 0xed7d31, "vsdx.stencil.default.decision"),
                    (DiagramShapeKind::Rectangle, step * 2.0, (dh - h) / 2.0, w, h, 0x4472c4, "vsdx.template.approve"),
                    (DiagramShapeKind::Rectangle, step, drop, w, h, 0x5b9bd5, "vsdx.template.revise"),
                ],
                vec![(0, DiagramSide::Right, 1, DiagramSide::Left), (1, DiagramSide::Right, 2, DiagramSide::Left), (1, DiagramSide::Bottom, 3, DiagramSide::Top)],
                false,
            )
        }
    };
    let (template_w, _) = parts.iter().fold((0.0f64, 0.0f64), |(w, h), p| (w.max(p.1 + p.3), h.max(p.2 + p.4)));
    let empty = diagram.shapes.is_empty();
    // On an empty page the flow is centred across the page (the prototype); otherwise it starts at the left margin below what the page holds.
    let origin_x = if empty && centre { ((page.0 - template_w) / 2.0).max(margin_x / 2.0) } else { margin_x };
    let origin_y = if empty { (page.1 / 4.0).max(margin_y) } else { diagram.shapes.iter().map(|s| s.bottom()).fold(0.0, f64::max) + GAP_Y };
    let mut ids = Vec::new();
    for (kind, x, y, w, h, colour, key) in &parts {
        let id = diagram.place(*kind, origin_x + x, origin_y + y, *w, *h, rgb(*colour), &text(key))?;
        diagram.set_text_color(id, rgb(STENCIL_TEXT_COLOR))?;
        ids.push(id);
    }
    for (from, from_side, to, to_side) in joins {
        diagram.connect((ids[from], from_side), (ids[to], to_side), (false, true))?;
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(key: &str) -> String {
        key.to_string()
    }

    fn frames_do_not_cross(d: &Diagram) -> bool {
        d.shapes.iter().enumerate().all(|(i, a)| d.shapes.iter().skip(i + 1).all(|b| !overlaps((a.x, a.y, a.width, a.height), b)))
    }

    /// T30, T31: the six stencils are there, each makes a shape of its kind and colour on the page.
    #[test]
    fn every_stencil_places_its_kind_and_colour() {
        let mut d = Diagram::new();
        for stencil in &STENCILS {
            let placed = place(&mut d, stencil, None, true, None, stencil.default_text_key).unwrap();
            let s = d.shape(placed.shape).unwrap();
            assert_eq!((s.kind, s.fill), (stencil.kind, rgb(stencil.color)), "{}", stencil.id);
            assert!(!placed.joined, "nothing was selected: no connector");
        }
        assert_eq!(d.shapes.len(), 6);
        assert_eq!(STENCILS.iter().map(|s| s.id).collect::<Vec<_>>().len(), 6);
    }

    /// T32: six placed one after another, on a page that is not growing, never cross; the first is inside the page.
    #[test]
    fn shapes_placed_one_after_another_do_not_cross() {
        let mut d = Diagram::new();
        for i in 0..12 {
            place(&mut d, &STENCILS[i % 6], None, false, None, "").unwrap();
        }
        assert!(frames_do_not_cross(&d), "{:?}", d.shapes.iter().map(|s| (s.x, s.y)).collect::<Vec<_>>());
        let first = &d.shapes[0];
        assert!(first.x >= 0.0 && first.right() <= d.page.0 && first.bottom() <= d.page.1);
        // A shape taken away leaves its place free: the next one goes there.
        let gone = d.shapes[2].id;
        let (x, y) = (d.shapes[2].x, d.shapes[2].y);
        d.delete(gone).unwrap();
        let again = place(&mut d, &STENCILS[0], None, false, None, "").unwrap();
        assert_eq!((d.shape(again.shape).unwrap().x, d.shape(again.shape).unwrap().y), (x, y));
    }

    /// T33: beside the selected shape and joined to it, to the right; below when the right does not fit; with auto-connect off, beside it and not joined.
    #[test]
    fn a_shape_is_placed_beside_the_selected_one_and_joined() {
        let mut d = Diagram::new();
        let a = place(&mut d, &STENCILS[0], None, true, None, "a").unwrap().shape;
        let b = place(&mut d, &STENCILS[1], Some(a), true, None, "b").unwrap();
        assert!(b.joined);
        let (sa, sb) = (d.shape(a).unwrap().clone(), d.shape(b.shape).unwrap().clone());
        assert!(sb.x > sa.right(), "to the right");
        assert_eq!((d.connectors[0].start, d.connectors[0].end, d.connectors[0].arrows), ((a, DiagramSide::Right), (b.shape, DiagramSide::Left), (false, true)));
        let c = place(&mut d, &STENCILS[2], Some(b.shape), false, None, "c").unwrap();
        assert!(!c.joined && d.connectors.len() == 1, "auto-connect off");
        // T34: a shape near the right edge: the next goes below, and the page is not left.
        let mut d = Diagram::new();
        let far = d.place(DiagramShapeKind::Rectangle, d.page.0 - 140.0 - 30.0, 100.0, 140.0, 70.0, [1, 2, 3], "").unwrap();
        let below = place(&mut d, &STENCILS[0], Some(far), true, None, "").unwrap();
        let s = d.shape(below.shape).unwrap();
        assert!(s.y > d.shape(far).unwrap().bottom(), "below");
        assert!(s.x >= 0.0 && s.right() <= d.page.0, "inside the page");
        assert_eq!(d.connectors[0].start.1, DiagramSide::Bottom);
    }

    /// T39: a colour override makes the shape of that colour.
    #[test]
    fn a_colour_override_is_the_colour_of_the_placed_shape() {
        let mut d = Diagram::new();
        let a = place(&mut d, &STENCILS[0], None, true, Some(QUICK_COLORS[2].1), "").unwrap().shape;
        assert_eq!(d.shape(a).unwrap().fill, rgb(0x70ad47));
    }

    /// T41: a template on an empty page is its shapes and connectors; on a page with shapes it goes where none are (below them), and the two flows are the shapes and joins they say.
    #[test]
    fn a_template_goes_where_no_shape_is() {
        let mut d = Diagram::new();
        let ids = insert_template(&mut d, Template::BasicFlow, &text).unwrap();
        assert_eq!((ids.len(), d.connectors.len()), (4, 3));
        assert!(frames_do_not_cross(&d));
        let ids = insert_template(&mut d, Template::DecisionFlow, &text).unwrap();
        assert_eq!((ids.len(), d.shapes.len(), d.connectors.len()), (4, 8, 6));
        assert!(frames_do_not_cross(&d), "the second template is not over the first");
        let top = ids.iter().map(|i| d.shape(*i).unwrap().y).fold(f64::MAX, f64::min);
        let first_bottom = d.shapes[..4].iter().map(|s| s.bottom()).fold(0.0, f64::max);
        assert!(top >= first_bottom, "below the first");
        // Every shape is within the page the diagram has (the page grew to hold the second flow).
        assert!(d.shapes.iter().all(|s| s.x >= 0.0 && s.right() <= d.page.0 + 1e-6 && s.bottom() <= d.page.1 + 1e-6));
    }
}
