// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A diagram (a drawing of the `.vsdx` format, #292; the design `tasks/doc/design/292-vsdx-editor.md`): one page of shapes (a rectangle, a rounded rectangle, an ellipse, a diamond, a
//! parallelogram, each with a fill and a label) and the straight connectors between their connection points (the middle of a side). It is the model of the diagram window, not a
//! presentation's slide: what it holds is what the `.vsdx` writer can write (`ibis_vsdx::Drawing`), so a diagram is never in a state that cannot be saved.
//!
//! The page is a paper (A4 landscape for a new one) and, by the user's decision, grows by itself when a shape would go outside it: by whole papers (`grow_page`), the top left staying
//! where it is. All lengths are points (1/72 inch) from the page's top left.

/// A4 landscape in points (297 mm x 210 mm), the page of a new diagram.
pub const A4_LANDSCAPE: (f64, f64) = (841.89, 595.28);
/// The page is never larger than this in either direction (the writer's limit).
pub const MAX_PAGE: f64 = 72_000.0;
/// A shape is never smaller than this (points) in either direction.
pub const MIN_SHAPE: f64 = 8.0;
/// The most shapes and connectors a diagram holds (the writer's limit).
pub const MAX_ITEMS: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagramShapeKind {
    Rectangle,
    RoundedRectangle,
    Ellipse,
    Diamond,
    Parallelogram,
}

/// A connection point: the middle of a side of a shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagramSide {
    Left,
    Right,
    Top,
    Bottom,
}

/// A shape's id: its own number in the diagram, never used again by another shape of it.
pub type DiagramShapeId = u32;

/// The encoded format of a picture shape embedded in a `.vsdx` diagram (Visio-compatible PNG or JPEG, K0230 RV1/RV6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiagramPictureFormat {
    Png,
    Jpeg,
}

impl DiagramPictureFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
        }
    }
}

/// A picture stored inside a [`DiagramShape`]: shared across undo/redo snapshots via `Arc<[u8]>` so
/// history never copies image bytes (K0230 RV1/RV5).
#[derive(Clone, PartialEq, Eq)]
pub struct DiagramPicture {
    pub bytes: std::sync::Arc<[u8]>,
    pub format: DiagramPictureFormat,
    /// Original pixel dimensions `(width, height)`.
    pub pixels: (u32, u32),
}

// `Debug` by hand: the bytes through `DebugBytes`, which the undo history counts by their length (#350).
impl std::fmt::Debug for DiagramPicture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DiagramPicture")
            .field("bytes", &crate::command::DebugBytes(&self.bytes))
            .field("format", &self.format)
            .field("pixels", &self.pixels)
            .finish()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DiagramShape {
    pub id: DiagramShapeId,
    pub kind: DiagramShapeKind,
    /// The top left and the size, points.
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub fill: [u8; 3],
    /// The colour of the label (the Character Color of the file; black unless the shape was given another).
    pub text_color: [u8; 3],
    pub label: String,
    /// Present for a picture shape (`ForeignData` Bitmap in `.vsdx`); `None` for geometric stencil shapes.
    pub picture: Option<DiagramPicture>,
}

/// The colour a label has when nothing else is given: black, as Visio's Character Color is.
pub const DEFAULT_TEXT_COLOR: [u8; 3] = [0, 0, 0];

impl DiagramShape {
    pub fn is_picture(&self) -> bool {
        self.picture.is_some()
    }
    pub fn right(&self) -> f64 {
        self.x + self.width
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }
    /// Where a connector meets the shape at `side`.
    pub fn connection_point(&self, side: DiagramSide) -> (f64, f64) {
        match side {
            DiagramSide::Left => (self.x, self.y + self.height / 2.0),
            DiagramSide::Right => (self.right(), self.y + self.height / 2.0),
            DiagramSide::Top => (self.x + self.width / 2.0, self.y),
            DiagramSide::Bottom => (self.x + self.width / 2.0, self.bottom()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiagramConnector {
    pub start: (DiagramShapeId, DiagramSide),
    pub end: (DiagramShapeId, DiagramSide),
    /// An arrowhead at the start, at the end.
    pub arrows: (bool, bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiagramError {
    NoSuchShape(DiagramShapeId),
    /// Too many items, a size or a place the writer cannot write, or a label it cannot hold.
    Refused,
}

/// A diagram (or none) as a command carries it (`Command::SetDiagram`): the command is compared whole, and no length of a diagram is not a number (the checks keep NaN out), so the
/// comparison is an equivalence.
#[derive(Clone, Debug, PartialEq)]
pub struct DiagramSnapshot(pub Option<std::sync::Arc<Diagram>>);

impl Eq for DiagramSnapshot {}

// The lengths of a diagram are finite numbers (every operation refuses a NaN or an infinity), so equality of diagrams is an equivalence.
impl Eq for Diagram {}
impl Eq for DiagramShape {}

/// A diagram: its page and what is on it, the shapes in the order they were placed (the order they are drawn and written in).
#[derive(Clone, Debug, PartialEq)]
pub struct Diagram {
    pub page: (f64, f64),
    pub shapes: Vec<DiagramShape>,
    pub connectors: Vec<DiagramConnector>,
    next_id: DiagramShapeId,
}

impl Default for Diagram {
    fn default() -> Self {
        Self::new()
    }
}

impl Diagram {
    /// A new diagram: an empty A4 landscape page.
    pub fn new() -> Self {
        Self { page: A4_LANDSCAPE, shapes: Vec::new(), connectors: Vec::new(), next_id: 1 }
    }

    pub fn shape(&self, id: DiagramShapeId) -> Option<&DiagramShape> {
        self.shapes.iter().find(|s| s.id == id)
    }

    fn shape_mut(&mut self, id: DiagramShapeId) -> Result<&mut DiagramShape, DiagramError> {
        self.shapes.iter_mut().find(|s| s.id == id).ok_or(DiagramError::NoSuchShape(id))
    }

    /// Put a shape on the page (the page grows to hold it); its id. The frame is clamped to the page's top left and the least size.
    pub fn place(&mut self, kind: DiagramShapeKind, x: f64, y: f64, width: f64, height: f64, fill: [u8; 3], label: &str) -> Result<DiagramShapeId, DiagramError> {
        if self.shapes.len() >= MAX_ITEMS || label.chars().count() > 4096 || !(x.is_finite() && y.is_finite() && width.is_finite() && height.is_finite()) {
            return Err(DiagramError::Refused);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.shapes.push(DiagramShape { id, kind, x: x.max(0.0), y: y.max(0.0), width: width.max(MIN_SHAPE), height: height.max(MIN_SHAPE), fill, text_color: DEFAULT_TEXT_COLOR, label: label.to_string(), picture: None });
        self.grow_page()?;
        Ok(id)
    }

    /// Put a picture shape on the page (Z-order shared with other shapes; never carries a label, K0230 RV1).
    pub fn place_picture(&mut self, x: f64, y: f64, width: f64, height: f64, picture: DiagramPicture) -> Result<DiagramShapeId, DiagramError> {
        if self.shapes.len() >= MAX_ITEMS
            || picture.bytes.is_empty()
            || picture.pixels.0 == 0
            || picture.pixels.1 == 0
            || !(x.is_finite() && y.is_finite() && width.is_finite() && height.is_finite())
        {
            return Err(DiagramError::Refused);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.shapes.push(DiagramShape {
            id,
            kind: DiagramShapeKind::Rectangle,
            x: x.max(0.0),
            y: y.max(0.0),
            width: width.max(MIN_SHAPE),
            height: height.max(MIN_SHAPE),
            fill: [255, 255, 255],
            text_color: DEFAULT_TEXT_COLOR,
            label: String::new(),
            picture: Some(picture),
        });
        self.grow_page()?;
        Ok(id)
    }

    /// Total encoded media bytes across all placed picture shapes (matches the `.vsdx` page decode budget).
    pub fn total_picture_bytes(&self) -> usize {
        self.shapes
            .iter()
            .filter_map(|s| s.picture.as_ref())
            .fold(0usize, |acc, p| acc.saturating_add(p.bytes.len()))
    }

    /// Give a shape the colour its label is drawn in.
    pub fn set_text_color(&mut self, id: DiagramShapeId, color: [u8; 3]) -> Result<(), DiagramError> {
        self.shape_mut(id)?.text_color = color;
        Ok(())
    }

    /// Move a shape so that its top left is at (`x`, `y`) (not left of or above the page; the page grows to hold it). The connectors follow it: they hold the shape, not a place.
    pub fn move_to(&mut self, id: DiagramShapeId, x: f64, y: f64) -> Result<(), DiagramError> {
        if !(x.is_finite() && y.is_finite()) {
            return Err(DiagramError::Refused);
        }
        let shape = self.shape_mut(id)?;
        shape.x = x.max(0.0);
        shape.y = y.max(0.0);
        self.grow_page()
    }

    /// Change the size of a shape (never less than the least size, never flipped).
    pub fn resize(&mut self, id: DiagramShapeId, width: f64, height: f64) -> Result<(), DiagramError> {
        if !(width.is_finite() && height.is_finite()) {
            return Err(DiagramError::Refused);
        }
        let shape = self.shape_mut(id)?;
        shape.width = width.max(MIN_SHAPE);
        shape.height = height.max(MIN_SHAPE);
        self.grow_page()
    }

    pub fn set_fill(&mut self, id: DiagramShapeId, fill: [u8; 3]) -> Result<(), DiagramError> {
        self.shape_mut(id)?.fill = fill;
        Ok(())
    }

    pub fn set_label(&mut self, id: DiagramShapeId, label: &str) -> Result<(), DiagramError> {
        if label.chars().count() > 4096 {
            return Err(DiagramError::Refused);
        }
        let shape = self.shape_mut(id)?;
        if shape.is_picture() {
            return Err(DiagramError::Refused);
        }
        shape.label = label.to_string();
        Ok(())
    }

    /// Take a shape away, and with it the connectors that hold it (none is left hanging).
    pub fn delete(&mut self, id: DiagramShapeId) -> Result<(), DiagramError> {
        let before = self.shapes.len();
        self.shapes.retain(|s| s.id != id);
        if self.shapes.len() == before {
            return Err(DiagramError::NoSuchShape(id));
        }
        self.connectors.retain(|c| c.start.0 != id && c.end.0 != id);
        Ok(())
    }

    /// A straight connector from a side of one shape to a side of another (both must be there).
    pub fn connect(&mut self, start: (DiagramShapeId, DiagramSide), end: (DiagramShapeId, DiagramSide), arrows: (bool, bool)) -> Result<(), DiagramError> {
        for id in [start.0, end.0] {
            if self.shape(id).is_none() {
                return Err(DiagramError::NoSuchShape(id));
            }
        }
        if self.connectors.len() >= MAX_ITEMS {
            return Err(DiagramError::Refused);
        }
        self.connectors.push(DiagramConnector { start, end, arrows });
        Ok(())
    }

    /// Make the page `width` x `height` (points; never below the least size of a shape, never above `MAX_PAGE`). The shapes keep their places (from the page's top left); a page
    /// too small for them grows again to hold them (`grow_page`).
    pub fn set_page(&mut self, width: f64, height: f64) -> Result<(), DiagramError> {
        if !(width.is_finite() && height.is_finite()) || width < MIN_SHAPE || height < MIN_SHAPE || width > MAX_PAGE || height > MAX_PAGE {
            return Err(DiagramError::Refused);
        }
        self.page = (width, height);
        self.grow_page()
    }

    /// The page grown to hold every shape: by whole papers (`A4_LANDSCAPE`) in the direction that is short, the top left staying where it is (the user's decision, 2026-11-29: a
    /// diagram that is drawn past its page makes the page larger, a paper at a time). A page already large enough is left as it is.
    pub fn grow_page(&mut self) -> Result<(), DiagramError> {
        let (need_x, need_y) = self.shapes.iter().fold((0.0f64, 0.0f64), |(x, y), s| (x.max(s.right()), y.max(s.bottom())));
        let step = |have: f64, need: f64, paper: f64| if need <= have { have } else { have + ((need - have) / paper).ceil() * paper };
        let page = (step(self.page.0, need_x, A4_LANDSCAPE.0), step(self.page.1, need_y, A4_LANDSCAPE.1));
        if page.0 > MAX_PAGE || page.1 > MAX_PAGE {
            return Err(DiagramError::Refused);
        }
        self.page = page;
        Ok(())
    }

    /// The same diagram with its shapes numbered 1 to n in order (what a diagram read from a file has).
    pub fn renumbered(&self) -> Diagram {
        let map: std::collections::HashMap<DiagramShapeId, DiagramShapeId> = self.shapes.iter().enumerate().map(|(i, s)| (s.id, i as DiagramShapeId + 1)).collect();
        Diagram {
            page: self.page,
            shapes: self.shapes.iter().map(|s| DiagramShape { id: map[&s.id], ..s.clone() }).collect(),
            connectors: self.connectors.iter().map(|c| DiagramConnector { start: (map[&c.start.0], c.start.1), end: (map[&c.end.0], c.end.1), ..*c }).collect(),
            next_id: self.shapes.len() as DiagramShapeId + 1,
        }
    }

    /// A diagram from shapes and connectors given in order (numbered 1 to n): what a reader of a file builds.
    pub fn from_parts(page: (f64, f64), shapes: Vec<(DiagramShapeKind, f64, f64, f64, f64, [u8; 3], [u8; 3], String)>, connectors: Vec<DiagramConnector>) -> Diagram {
        let shapes = shapes.into_iter().map(|(kind, x, y, width, height, fill, text_color, label)| (kind, x, y, width, height, fill, text_color, label, None)).collect();
        Self::from_parts_with_pictures(page, shapes, connectors)
    }

    /// A diagram from shapes (including picture shapes) and connectors given in order (numbered 1 to n).
    pub fn from_parts_with_pictures(
        page: (f64, f64),
        shapes: Vec<(DiagramShapeKind, f64, f64, f64, f64, [u8; 3], [u8; 3], String, Option<DiagramPicture>)>,
        connectors: Vec<DiagramConnector>,
    ) -> Diagram {
        let shapes: Vec<DiagramShape> = shapes
            .into_iter()
            .enumerate()
            .map(|(i, (kind, x, y, width, height, fill, text_color, label, picture))| DiagramShape {
                id: i as DiagramShapeId + 1,
                kind,
                x,
                y,
                width,
                height,
                fill,
                text_color,
                label,
                picture,
            })
            .collect();
        let next_id = shapes.len() as DiagramShapeId + 1;
        Diagram { page, shapes, connectors, next_id }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLUE: [u8; 3] = [0x44, 0x72, 0xc4];

    #[test]
    fn a_new_diagram_is_an_empty_a4_landscape_page() {
        let d = Diagram::new();
        assert_eq!(d.page, (841.89, 595.28));
        assert!(d.shapes.is_empty() && d.connectors.is_empty());
    }

    #[test]
    fn shapes_get_ids_that_are_not_used_again_and_connectors_follow_deletion() {
        let mut d = Diagram::new();
        let a = d.place(DiagramShapeKind::Rectangle, 40.0, 40.0, 120.0, 60.0, BLUE, "a").unwrap();
        let b = d.place(DiagramShapeKind::Diamond, 240.0, 40.0, 120.0, 60.0, BLUE, "b").unwrap();
        let c = d.place(DiagramShapeKind::Ellipse, 440.0, 40.0, 120.0, 60.0, BLUE, "c").unwrap();
        assert_eq!((a, b, c), (1, 2, 3));
        d.connect((a, DiagramSide::Right), (b, DiagramSide::Left), (false, true)).unwrap();
        d.connect((b, DiagramSide::Right), (c, DiagramSide::Left), (true, true)).unwrap();
        // Taking b away takes both connectors, and the id is not given again.
        d.delete(b).unwrap();
        assert!(d.connectors.is_empty());
        let e = d.place(DiagramShapeKind::Rectangle, 40.0, 200.0, 120.0, 60.0, BLUE, "e").unwrap();
        assert_eq!(e, 4);
        assert_eq!(d.delete(b), Err(DiagramError::NoSuchShape(b)));
        assert_eq!(d.connect((a, DiagramSide::Top), (99, DiagramSide::Top), (false, false)), Err(DiagramError::NoSuchShape(99)));
    }

    #[test]
    fn a_shape_is_kept_on_the_page_and_never_smaller_than_the_least() {
        let mut d = Diagram::new();
        let a = d.place(DiagramShapeKind::Rectangle, -50.0, -5.0, 1.0, 2.0, BLUE, "").unwrap();
        let s = d.shape(a).unwrap();
        assert_eq!((s.x, s.y, s.width, s.height), (0.0, 0.0, MIN_SHAPE, MIN_SHAPE));
        d.resize(a, -3.0, 100.0).unwrap();
        assert_eq!((d.shape(a).unwrap().width, d.shape(a).unwrap().height), (MIN_SHAPE, 100.0), "never flipped");
        assert!(d.place(DiagramShapeKind::Rectangle, f64::NAN, 0.0, 10.0, 10.0, BLUE, "").is_err());
    }

    #[test]
    fn a_page_is_set_to_a_size_and_grows_again_for_the_shapes_on_it() {
        let mut d = Diagram::new();
        let id = d.place(DiagramShapeKind::Rectangle, 500.0, 300.0, 100.0, 50.0, [0, 0, 0], "").unwrap();
        d.set_page(595.28, 841.89).unwrap();
        assert_eq!(d.page.1, 841.89, "taller: as set");
        assert_eq!(d.shape(id).unwrap().x, 500.0, "the shape did not move");
        assert!(d.page.0 >= 600.0, "the shape is still on the page: {:?}", d.page);
        assert_eq!(d.set_page(f64::NAN, 10.0), Err(DiagramError::Refused));
        assert_eq!(d.set_page(1.0, 600.0), Err(DiagramError::Refused));
        assert_eq!(d.set_page(MAX_PAGE + 1.0, 600.0), Err(DiagramError::Refused));
    }

    #[test]
    fn the_page_grows_by_whole_papers_when_a_shape_goes_past_it() {
        let mut d = Diagram::new();
        let a = d.place(DiagramShapeKind::Rectangle, 700.0, 500.0, 100.0, 60.0, BLUE, "").unwrap();
        assert_eq!(d.page, A4_LANDSCAPE, "inside: not changed");
        d.move_to(a, 800.0, 500.0).unwrap();
        assert_eq!(d.page, (A4_LANDSCAPE.0 * 2.0, A4_LANDSCAPE.1), "to the right: one paper wider");
        d.move_to(a, 800.0, 560.0).unwrap();
        assert_eq!(d.page, (A4_LANDSCAPE.0 * 2.0, A4_LANDSCAPE.1 * 2.0), "down: one paper higher");
        // Moved back: the page is not made smaller (a drawn page keeps its size).
        d.move_to(a, 10.0, 10.0).unwrap();
        assert_eq!(d.page, (A4_LANDSCAPE.0 * 2.0, A4_LANDSCAPE.1 * 2.0));
        // Far away: as many papers as it takes, to the limit.
        d.move_to(a, 5000.0, 10.0).unwrap();
        assert!((d.page.0 - A4_LANDSCAPE.0 * 7.0).abs() < 1e-6, "{}", d.page.0);
        let before = d.clone();
        assert!(d.move_to(a, 1.0e9, 0.0).is_err(), "beyond the limit");
        assert_eq!(d.page, before.page, "a refused move leaves the page");
    }

    #[test]
    fn connection_points_are_the_middles_of_the_sides() {
        let mut d = Diagram::new();
        let a = d.place(DiagramShapeKind::Rectangle, 100.0, 50.0, 80.0, 40.0, BLUE, "").unwrap();
        let s = d.shape(a).unwrap();
        assert_eq!(s.connection_point(DiagramSide::Left), (100.0, 70.0));
        assert_eq!(s.connection_point(DiagramSide::Right), (180.0, 70.0));
        assert_eq!(s.connection_point(DiagramSide::Top), (140.0, 50.0));
        assert_eq!(s.connection_point(DiagramSide::Bottom), (140.0, 90.0));
    }

    /// T50, T51, T54: a diagram changed through `Command::SetDiagram` is undone and redone by the document's own history, one step each; the first state has nothing to undo.
    #[test]
    fn the_history_undoes_and_redoes_a_diagram_step_by_step() {
        let mut presentation = crate::Presentation::empty(crate::EmuSize::new(1, 1));
        presentation.diagram = Some(std::sync::Arc::new(Diagram::new()));
        let mut document = crate::Document::new(presentation);
        let mut diagram = Diagram::new();
        for i in 0..20 {
            diagram.place(DiagramShapeKind::Rectangle, 40.0 + i as f64 * 10.0, 40.0, 60.0, 30.0, BLUE, "").unwrap();
            document.execute(vec![crate::Command::SetDiagram { diagram: DiagramSnapshot(Some(std::sync::Arc::new(diagram.clone()))) }]).unwrap();
        }
        assert_eq!(document.presentation().diagram.as_ref().unwrap().shapes.len(), 20);
        for left in (0..20).rev() {
            assert!(document.undo());
            assert_eq!(document.presentation().diagram.as_ref().unwrap().shapes.len(), left);
        }
        assert!(!document.undo(), "nothing before the first state");
        for n in 1..=20 {
            assert!(document.redo());
            assert_eq!(document.presentation().diagram.as_ref().unwrap().shapes.len(), n);
        }
    }
}
