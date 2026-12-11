// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A diagram (`ibis_doc_model::diagram::Diagram`, #292) as a `.vsdx` file and back: the model is written through `write::Drawing` (the page, the shapes in order, the straight connectors),
//! and a file `Drawing::from_vsdx` accepts (one ibisOffice wrote) is read into a model. Anything else is not a diagram of ibisOffice's (the viewer shows it).

use ibis_doc_model::diagram::{Diagram, DiagramConnector, DiagramShapeKind, DiagramSide};
use ibis_pdf::PdfRect;

use ibis_pdf::Result;
use crate::write::{Drawing, ShapeId, ShapeKind, Side};

fn kind_out(kind: DiagramShapeKind) -> ShapeKind {
    match kind {
        DiagramShapeKind::Rectangle => ShapeKind::Rectangle,
        DiagramShapeKind::RoundedRectangle => ShapeKind::RoundedRectangle,
        DiagramShapeKind::Ellipse => ShapeKind::Ellipse,
        DiagramShapeKind::Diamond => ShapeKind::Diamond,
        DiagramShapeKind::Parallelogram => ShapeKind::Parallelogram,
    }
}

fn kind_in(kind: ShapeKind) -> DiagramShapeKind {
    match kind {
        ShapeKind::Rectangle => DiagramShapeKind::Rectangle,
        ShapeKind::RoundedRectangle => DiagramShapeKind::RoundedRectangle,
        ShapeKind::Ellipse => DiagramShapeKind::Ellipse,
        ShapeKind::Diamond => DiagramShapeKind::Diamond,
        ShapeKind::Parallelogram => DiagramShapeKind::Parallelogram,
    }
}

fn side_out(side: DiagramSide) -> Side {
    match side {
        DiagramSide::Left => Side::Left,
        DiagramSide::Right => Side::Right,
        DiagramSide::Top => Side::Top,
        DiagramSide::Bottom => Side::Bottom,
    }
}

fn side_in(side: Side) -> DiagramSide {
    match side {
        Side::Left => DiagramSide::Left,
        Side::Right => DiagramSide::Right,
        Side::Top => DiagramSide::Top,
        Side::Bottom => DiagramSide::Bottom,
    }
}

/// The diagram as the writer's drawing (the shapes in the diagram's order, numbered 1 to n).
pub fn to_drawing(diagram: &Diagram) -> Result<Drawing> {
    let mut drawing = Drawing::new(diagram.page.0, diagram.page.1)?;
    let mut ids = std::collections::HashMap::new();
    for shape in &diagram.shapes {
        let frame = PdfRect { x0: shape.x as f32, y0: shape.y as f32, x1: shape.right() as f32, y1: shape.bottom() as f32 };
        let id = drawing.add_shape(kind_out(shape.kind), frame, shape.label.clone(), shape.fill)?;
        drawing.set_text_color(id, shape.text_color)?;
        ids.insert(shape.id, id);
    }
    let find = |id: u32| -> Result<ShapeId> { ids.get(&id).copied().ok_or_else(|| ibis_pdf::Error::new("Unknown diagram shape")) };
    for c in &diagram.connectors {
        drawing.connect_with_arrows((find(c.start.0)?, side_out(c.start.1)), (find(c.end.0)?, side_out(c.end.1)), c.arrows)?;
    }
    Ok(drawing)
}

/// The bytes of a `.vsdx` file for the diagram.
pub fn to_vsdx(diagram: &Diagram) -> Result<Vec<u8>> {
    to_drawing(diagram)?.to_vsdx()
}

/// The diagram a drawing holds (its shapes numbered 1 to n in order).
pub fn from_drawing(drawing: &Drawing) -> Diagram {
    let shapes = drawing.shapes().map(|(kind, frame, fill, text_color, label)| (kind_in(kind), f64::from(frame.x0), f64::from(frame.y0), f64::from(frame.x1 - frame.x0), f64::from(frame.y1 - frame.y0), fill, text_color, label.to_string())).collect();
    let connectors = drawing.connectors().map(|((a, sa), (b, sb), arrows)| DiagramConnector { start: (a as u32 + 1, side_in(sa)), end: (b as u32 + 1, side_in(sb)), arrows }).collect();
    Diagram::from_parts(drawing.page_size(), shapes, connectors)
}

/// The diagram in a `.vsdx` file ibisOffice wrote; an error for any other file (a Visio drawing, a damaged one: they are shown, not edited).
pub fn from_vsdx(bytes: &[u8]) -> Result<Diagram> {
    Ok(from_drawing(&Drawing::from_vsdx(bytes)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Diagram {
        let mut d = Diagram::new();
        let a = d.place(DiagramShapeKind::RoundedRectangle, 40.0, 40.0, 140.0, 70.0, [0x44, 0x72, 0xc4], "Start").unwrap();
        let b = d.place(DiagramShapeKind::Diamond, 260.0, 30.0, 120.0, 90.0, [0xed, 0x7d, 0x31], "判断?").unwrap();
        let c = d.place(DiagramShapeKind::Parallelogram, 460.0, 40.0, 150.0, 70.0, [0x70, 0xad, 0x47], "data\nline two").unwrap();
        let e = d.place(DiagramShapeKind::Ellipse, 40.0, 300.0, 140.0, 70.0, [0xa5, 0xa5, 0xa5], "").unwrap();
        d.connect((a, DiagramSide::Right), (b, DiagramSide::Left), (false, true)).unwrap();
        d.connect((b, DiagramSide::Right), (c, DiagramSide::Left), (true, true)).unwrap();
        d.connect((a, DiagramSide::Bottom), (e, DiagramSide::Top), (false, false)).unwrap();
        d
    }

    /// T31, T37, T65: every kind, the arrows of each connector, a Japanese and a two-line label, an empty one: written and read back it is the same diagram; written again the bytes are the same.
    #[test]
    fn a_diagram_written_and_read_again_is_the_same_and_the_bytes_are_the_same() {
        let d = sample();
        let bytes = to_vsdx(&d).unwrap();
        let again = from_vsdx(&bytes).unwrap();
        assert_eq!(again, d.renumbered(), "the same diagram");
        assert_eq!(to_vsdx(&again).unwrap(), bytes, "T65: the same bytes");
        assert_eq!(to_vsdx(&d).unwrap(), bytes, "and the same on a second writing");
        assert_eq!(again.connectors.iter().map(|c| c.arrows).collect::<Vec<_>>(), vec![(false, true), (true, true), (false, false)]);
    }

    /// K0204: the label's colour is the shape's Character Color: black when none is given (and no cell is written, so a file written before the colour was kept reads and writes back the same), another colour
    /// written as the cell and read back, also for a shape with no label.
    #[test]
    fn the_label_colour_is_the_character_color_and_survives_writing() {
        let mut d = Diagram::new();
        let plain = d.place(DiagramShapeKind::Rectangle, 40.0, 40.0, 140.0, 70.0, [0xff, 0xe6, 0x99], "plain").unwrap();
        let red = d.place(DiagramShapeKind::Rectangle, 240.0, 40.0, 140.0, 70.0, [0xff, 0xe6, 0x99], "red").unwrap();
        let bare = d.place(DiagramShapeKind::Ellipse, 440.0, 40.0, 140.0, 70.0, [0xff, 0xe6, 0x99], "").unwrap();
        d.set_text_color(red, [0xc0, 0x00, 0x00]).unwrap();
        d.set_text_color(bare, [0xff, 0xff, 0xff]).unwrap();
        assert_eq!(d.shape(plain).unwrap().text_color, [0, 0, 0], "black by default");
        let bytes = to_vsdx(&d).unwrap();
        let again = from_vsdx(&bytes).unwrap();
        assert_eq!(again, d.renumbered(), "the colours come back");
        assert_eq!(again.shapes.iter().map(|s| s.text_color).collect::<Vec<_>>(), vec![[0, 0, 0], [0xc0, 0, 0], [0xff, 0xff, 0xff]]);
        assert_eq!(to_vsdx(&again).unwrap(), bytes, "the same bytes");
    }

    /// The page grown to hold the shapes is the page that is written.
    #[test]
    fn a_page_that_grew_is_written_as_it_is() {
        let mut d = Diagram::new();
        d.place(DiagramShapeKind::Rectangle, 900.0, 40.0, 100.0, 60.0, [1, 2, 3], "far").unwrap();
        assert!(d.page.0 > 1600.0);
        let again = from_vsdx(&to_vsdx(&d).unwrap()).unwrap();
        assert_eq!(again.page, d.page);
        assert_eq!(again.shapes.len(), 1);
    }

    /// T72 and T74: a file that is not one ibisOffice wrote (empty, broken, not a zip) is an error and not a panic.
    #[test]
    fn what_ibisoffice_did_not_write_is_an_error() {
        assert!(from_vsdx(b"").is_err());
        assert!(from_vsdx(b"PK\x03\x04 not really").is_err());
        let mut bytes = to_vsdx(&sample()).unwrap();
        let middle = bytes.len() / 2;
        bytes.truncate(middle);
        assert!(from_vsdx(&bytes).is_err());
    }
}
