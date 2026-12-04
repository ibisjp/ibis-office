// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The drag of a shape by hand, one for the document, sheet and slide screens (K0132): moving shapes, resizing one by a handle and turning one by its rotation handle, with the snapping
//! (to the grid, to the other shapes, to the guides) that decides where the shape is drawn while the pointer is down. A screen keeps the gesture in its own drag state and asks
//! `BaseEditor::gesture_preview` for the frame and rotation to draw; no screen has a gesture type or a preview of its own (`tests/shell/k0132_shapes.rs` checks that none comes back).

use gpui_kit::*;
use ibis_doc_model::{EmuPoint, EmuRect, ResizeHandle, Shape, ShapeId};

use crate::editor::BaseEditor;
use crate::format::with_format;
use crate::interaction::{self, P};

/// How far (pixels) the pointer has to go for a press to be a drag and not a click.
pub const DRAG_THRESHOLD: f32 = 3.0;

/// Whether the pointer went from `a` to `b` far enough for a drag.
// limit-ok: not a call of itself: calls the free function of the same name
pub fn moved(a: Point<Pixels>, b: Point<Pixels>) -> bool {
    (f32::from(a.x - b.x)).abs() >= DRAG_THRESHOLD || (f32::from(a.y - b.y)).abs() >= DRAG_THRESHOLD
}

/// What the drag does to the shapes.
#[derive(Clone, Debug)]
pub enum Gesture {
    /// The shapes carried, each with its frame when the press began.
    Move { origins: Vec<(ShapeId, EmuRect)> },
    /// A resize handle of one shape: its frame and rotation when the press began, and whether a corner keeps the aspect (a picture).
    Resize { shape: ShapeId, handle: ResizeHandle, origin: EmuRect, rotation: i32, keep_aspect_on_corners: bool },
    /// The rotation handle of one shape: the rotation it had and its centre (the same unit as the pointer's points).
    Rotate { shape: ShapeId, origin: i32, center: Point<Pixels> },
}

/// A gesture with the pointer's place when it began and now (in the unit of the screen's pointer: pixels of the window, or the points of a page).
#[derive(Clone, Debug)]
pub struct ShapeDrag {
    pub gesture: Gesture,
    pub start: Point<Pixels>,
    pub current: Point<Pixels>,
}

impl ShapeDrag {
    pub fn carry(origins: Vec<(ShapeId, EmuRect)>, at: Point<Pixels>) -> Self {
        Self { gesture: Gesture::Move { origins }, start: at, current: at }
    }

    pub fn resize(shape: ShapeId, handle: ResizeHandle, origin: EmuRect, rotation: i32, keep_aspect_on_corners: bool, at: Point<Pixels>) -> Self {
        Self { gesture: Gesture::Resize { shape, handle, origin, rotation, keep_aspect_on_corners }, start: at, current: at }
    }

    pub fn turn(shape: ShapeId, origin: i32, center: Point<Pixels>, at: Point<Pixels>) -> Self {
        Self { gesture: Gesture::Rotate { shape, origin, center }, start: at, current: at }
    }

    /// Whether the pointer has gone far enough for this to be a drag.
    // limit-ok: not a call of itself: calls the free function of the same name
    pub fn moved(&self) -> bool {
        moved(self.start, self.current)
    }

    /// The one shape a resize or a rotation is of.
    pub fn target(&self) -> Option<ShapeId> {
        match &self.gesture {
            Gesture::Resize { shape, .. } | Gesture::Rotate { shape, .. } => Some(*shape),
            Gesture::Move { .. } => None,
        }
    }

    /// The rotation the drag turns its shape to (Shift: 15° steps), where it is a rotation.
    pub fn rotation_now(&self, shift: bool) -> Option<i32> {
        let Gesture::Rotate { origin, center, .. } = &self.gesture else { return None };
        let p = |q: Point<Pixels>| P::new(f32::from(q.x) as f64, f32::from(q.y) as f64);
        Some(interaction::rotated(*origin, p(*center), p(self.start), p(self.current), shift))
    }
}

impl BaseEditor {
    /// The frame and rotation `shape` is drawn with while `drag` is on: moved (with Shift along one axis, snapped to the grid, to the other shapes or to the guides, a shape over a chart with it),
    /// resized by its handle (to the grid, to a guide) or turned. `emu` turns a distance of the pointer's unit into EMU; `shift` is Shift held.
    pub fn gesture_preview(&self, drag: &ShapeDrag, shape: &Shape, emu: &dyn Fn(Pixels) -> i64, shift: bool) -> (EmuRect, i32) {
        let (start, current) = (drag.start, drag.current);
        // A page shown turned over (a sheet that runs right to left): the pointer going left is the shape going right in the page's own x.
        let turned = self.mirror_span().is_some();
        let emu_x = |d: Pixels| if turned { -emu(d) } else { emu(d) };
        match &drag.gesture {
            Gesture::Move { origins } if drag.moved() => {
                let slide = self.slide();
                // Shapes over a chart move with it.
                let owner = slide.attached.iter().find(|(_, ids)| ids.contains(&shape.id)).map(|(c, _)| *c);
                let id = owner.unwrap_or(shape.id);
                if origins.iter().any(|(o, _)| *o == id) {
                    let (mut dx, mut dy) = (emu_x(current.x - start.x), emu(current.y - start.y));
                    if shift {
                        // Only along the axis moved most.
                        if dx.abs() > dy.abs() { dy = 0 } else { dx = 0 }
                    }
                    if self.is_pptx_snap_to_grid_enabled() {
                        let origin_p = origins.iter().find(|(o, _)| *o == id).map(|(_, f)| EmuPoint::new(f.x, f.y)).unwrap_or_else(|| EmuPoint::new(shape.frame.x, shape.frame.y));
                        let (sdx, sdy) = self.grid_snap_delta(origin_p, dx, dy);
                        dx = sdx;
                        dy = sdy;
                    } else if self.is_pptx_snap_to_shape_enabled() || self.is_pptx_guides_enabled() {
                        let origin_f = origins.iter().find(|(o, _)| *o == id).map(|(_, f)| *f).unwrap_or(shape.frame);
                        let candidate_rect = origin_f.translated(dx, dy);
                        let others: Vec<EmuRect> = slide.shapes.iter().filter(|s| !origins.iter().any(|(o, _)| *o == s.id)).map(|s| s.frame).collect();
                        let size = self.presentation().size_of(slide);
                        let slop = emu(px(8.0));
                        let (guide_xs, guide_ys) = with_format!(self, shape_guide_targets(self));
                        let shapes = self.is_pptx_snap_to_shape_enabled();
                        let (snap_dx, snap_dy, _) = interaction::snap_to_targets(candidate_rect, if shapes { &others } else { &[] }, size.width, size.height, slop, shapes, &guide_xs, &guide_ys, emu(px(interaction::GUIDE_SNAP_PX)));
                        dx += snap_dx;
                        dy += snap_dy;
                    }
                    return (shape.frame.translated(dx, dy), shape.rotation);
                }
                (shape.frame, shape.rotation)
            }
            Gesture::Resize { shape: id, handle, origin, rotation, keep_aspect_on_corners } if *id == shape.id => {
                let mut d_x = emu_x(current.x - start.x) as f64;
                let mut d_y = emu(current.y - start.y) as f64;
                if self.is_pptx_snap_to_grid_enabled() {
                    let spacing = self.grid_spacing();
                    d_x = interaction::snap_coord(d_x as i64, spacing.width) as f64;
                    d_y = interaction::snap_coord(d_y as i64, spacing.height) as f64;
                } else if self.is_pptx_guides_enabled() && *rotation == 0 {
                    // The edge being moved lies on a guide (the page's, its layout's or its master's) near it.
                    let (guide_xs, guide_ys) = with_format!(self, shape_guide_targets(self));
                    (d_x, d_y) = interaction::snap_resize_to_guides(*origin, *handle, d_x, d_y, &guide_xs, &guide_ys, emu(px(interaction::GUIDE_SNAP_PX)));
                }
                let frame = interaction::resize(*origin, *rotation, *handle, d_x, d_y, shift || *keep_aspect_on_corners);
                (frame, shape.rotation)
            }
            Gesture::Rotate { shape: id, .. } if *id == shape.id => (shape.frame, drag.rotation_now(shift).unwrap_or(shape.rotation)),
            _ => (shape.frame, shape.rotation),
        }
    }
}
