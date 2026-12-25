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
/// The key held to drag a copy of the shapes moved: Ctrl on Windows and Linux, Option on a Mac (where ⌃ with the click is the right click), as Office (#478).
pub fn is_copy_key(m: &Modifiers) -> bool {
    if crate::app::is_mac() { m.alt } else { m.control }
}

/// When the copy key decides a move into a copy (#478, measured on Windows): Word reads it when the shape is pressed (pressed in the middle of the drag it
/// still moves; let go before the release it still copies), Excel and PowerPoint when it is let go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyKeyRead {
    AtPress,
    AtRelease,
}

/// Whether a move drag ends in copies: the copy key at the time `read` says.
pub fn drags_a_copy(read: CopyKeyRead, at_press: bool, now: bool) -> bool {
    match read {
        CopyKeyRead::AtPress => at_press,
        CopyKeyRead::AtRelease => now,
    }
}

/// The cursor of shapes being moved: the + while the drag will leave copies (`drags_a_copy` as `read` has it now), the four-way arrow otherwise.
pub fn move_cursor(read: CopyKeyRead, at_press: bool, now: bool) -> CursorStyle {
    if drags_a_copy(read, at_press, now) { crate::cursor_place::CursorPlace::ShapeCopying.cursor() } else { crate::cursor_place::CursorPlace::Move.cursor() }
}

pub fn moved(a: Point<Pixels>, b: Point<Pixels>) -> bool {
    (f32::from(a.x - b.x)).abs() >= DRAG_THRESHOLD || (f32::from(a.y - b.y)).abs() >= DRAG_THRESHOLD
}

/// What the drag does to the shapes.
#[derive(Clone, Debug)]
pub enum Gesture {
    /// The shapes carried, each with its frame when the press began.
    Move { origins: Vec<(ShapeId, EmuRect)> },
    /// A resize handle of one shape: its frame and rotation when the press began, and whether a corner keeps the aspect (a picture).
    /// `line`: a straight line's flips when the press began (its ends are dragged, `interaction::line_end_dragged`; #478).
    Resize { shape: ShapeId, handle: ResizeHandle, origin: EmuRect, rotation: i32, keep_aspect_on_corners: bool, line: Option<(bool, bool)> },
    /// The rotation handle of one shape: the rotation it had and its centre (the same unit as the pointer's points).
    Rotate { shape: ShapeId, origin: i32, center: Point<Pixels> },
    /// A handle of a group's box (K0142, `group_box`): the box when the press began and each shape's frame then; every shape is resized by the box's ratios.
    ResizeGroup { leaves: Vec<(ShapeId, EmuRect)>, handle: ResizeHandle, origin: EmuRect },
    /// The rotation handle of a group's box: each shape's frame and turn when the press began, the box, and the box's centre on the screen; every shape turns about the box's centre.
    RotateGroup { leaves: Vec<(ShapeId, EmuRect, i32)>, origin: EmuRect, center: Point<Pixels> },
}

/// A gesture with the pointer's place when it began and now (in the unit of the screen's pointer: pixels of the window, or the points of a page).
#[derive(Clone, Debug)]
pub struct ShapeDrag {
    pub gesture: Gesture,
    pub start: Point<Pixels>,
    pub current: Point<Pixels>,
    /// The workspace's scroll offset when the press began (`at_scroll`): the sheet scrolled since (the wheel, the edge) carries
    /// the place the pointer pressed with it, so the shape follows the pointer over the cells it is on now (`following`).
    pub scroll0: Option<Point<Pixels>>,
}

impl ShapeDrag {
    /// The scroll offset of the workspace at the press.
    pub fn at_scroll(mut self, offset: Point<Pixels>) -> Self {
        self.scroll0 = Some(offset);
        self
    }

    /// This drag as it stands with the workspace scrolled to `offset`: the place pressed (and a rotation's centre) moves with the content.
    pub fn following(&self, offset: Point<Pixels>) -> Self {
        let mut drag = self.clone();
        if let Some(s0) = self.scroll0 {
            let moved = offset - s0;
            drag.start = drag.start + moved;
            if let Gesture::Rotate { center, .. } | Gesture::RotateGroup { center, .. } = &mut drag.gesture {
                *center = *center + moved;
            }
        }
        drag
    }

    pub fn carry(origins: Vec<(ShapeId, EmuRect)>, at: Point<Pixels>) -> Self {
        Self { gesture: Gesture::Move { origins }, start: at, current: at, scroll0: None }
    }

    pub fn resize(shape: ShapeId, handle: ResizeHandle, origin: EmuRect, rotation: i32, keep_aspect_on_corners: bool, at: Point<Pixels>) -> Self {
        Self { gesture: Gesture::Resize { shape, handle, origin, rotation, keep_aspect_on_corners, line: None }, start: at, current: at, scroll0: None }
    }

    /// `of_line` when `shape` is a straight line drawn from its frame's corner (`selection_handles::Outline`; `lineInv` keeps the box's resize).
    pub fn of_shape(self, shape: &Shape) -> Self {
        match crate::selection_handles::Outline::of(shape) {
            crate::selection_handles::Outline::Segment { flip_h, flip_v } if (flip_h, flip_v) == (shape.flip_h, shape.flip_v) => self.of_line(flip_h, flip_v),
            _ => self,
        }
    }

    /// This resize is of a straight line's end (its flips when the press began): the end goes where the pointer is, past the other end too (#478).
    pub fn of_line(mut self, flip_h: bool, flip_v: bool) -> Self {
        if let Gesture::Resize { line, rotation: 0, .. } = &mut self.gesture {
            *line = Some((flip_h, flip_v));
        }
        self
    }

    /// A line's end being dragged: its frame and flips now (`emu_x`, `emu` turn the pointer's travel into EMU; `shift`: the line keeps its angle).
    pub fn line_end_now(&self, emu_x: &dyn Fn(Pixels) -> i64, emu: &dyn Fn(Pixels) -> i64, shift: bool) -> Option<(EmuRect, bool, bool)> {
        let Gesture::Resize { handle, origin, line: Some((h, v)), .. } = &self.gesture else { return None };
        Some(interaction::line_end_dragged(*origin, *h, *v, *handle, emu_x(self.current.x - self.start.x), emu(self.current.y - self.start.y), shift))
    }

    pub fn turn(shape: ShapeId, origin: i32, center: Point<Pixels>, at: Point<Pixels>) -> Self {
        Self { gesture: Gesture::Rotate { shape, origin, center }, start: at, current: at, scroll0: None }
    }

    pub fn resize_group(leaves: Vec<(ShapeId, EmuRect)>, handle: ResizeHandle, origin: EmuRect, at: Point<Pixels>) -> Self {
        Self { gesture: Gesture::ResizeGroup { leaves, handle, origin }, start: at, current: at, scroll0: None }
    }

    pub fn turn_group(leaves: Vec<(ShapeId, EmuRect, i32)>, origin: EmuRect, center: Point<Pixels>, at: Point<Pixels>) -> Self {
        Self { gesture: Gesture::RotateGroup { leaves, origin, center }, start: at, current: at, scroll0: None }
    }

    /// The shapes a group's gesture is of (none for the other gestures).
    pub fn group_leaves(&self) -> Vec<ShapeId> {
        match &self.gesture {
            Gesture::ResizeGroup { leaves, .. } => leaves.iter().map(|(id, _)| *id).collect(),
            Gesture::RotateGroup { leaves, .. } => leaves.iter().map(|(id, _, _)| *id).collect(),
            _ => Vec::new(),
        }
    }

    /// Shape `id`'s frame and turn while a group's gesture is on: resized by the box's ratios (its turn kept: `None`), or turned about the box's centre (none: not one of the
    /// group's shapes, or the pointer has not gone far enough). `emu` turns a distance of the pointer's unit into EMU; `turned_over`: the page is shown turned over (x goes the other way).
    pub fn group_frame(&self, id: ShapeId, emu: &dyn Fn(Pixels) -> i64, turned_over: bool, shift: bool) -> Option<(EmuRect, Option<i32>)> {
        if !self.moved() {
            return None;
        }
        match &self.gesture {
            Gesture::ResizeGroup { leaves, handle, origin } => {
                let (_, from) = leaves.iter().find(|(l, _)| *l == id)?;
                let dx = emu(self.current.x - self.start.x);
                let dx = if turned_over { -dx } else { dx };
                let to = interaction::resize(*origin, 0, *handle, dx as f64, emu(self.current.y - self.start.y) as f64, shift);
                Some((crate::group_box::scaled(*from, *origin, to), None))
            }
            Gesture::RotateGroup { leaves, origin, .. } => {
                let (_, from, turn) = leaves.iter().find(|(l, _, _)| *l == id)?;
                let center = (origin.x as f64 + origin.width as f64 / 2.0, origin.y as f64 + origin.height as f64 / 2.0);
                let (frame, turn) = crate::group_box::turned_about(*from, *turn, center, self.group_turn_now(shift).unwrap_or(0));
                Some((frame, Some(turn)))
            }
            _ => None,
        }
    }

    /// How far a group's rotation turns it now (Shift: 15° steps).
    pub fn group_turn_now(&self, shift: bool) -> Option<i32> {
        let Gesture::RotateGroup { center, .. } = &self.gesture else { return None };
        let p = |q: Point<Pixels>| P::new(f32::from(q.x) as f64, f32::from(q.y) as f64);
        Some(interaction::rotated(0, p(*center), p(self.start), p(self.current), shift))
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
            Gesture::Move { .. } | Gesture::ResizeGroup { .. } | Gesture::RotateGroup { .. } => None,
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
    /// What a group's gesture (`ResizeGroup`, `RotateGroup`) leaves on slide `slide`: each shape at the frame and turn the drag shows (the sheet and the slide alike).
    pub fn group_gesture_commands(&self, drag: &ShapeDrag, slide: ibis_doc_model::SlideId, emu: &dyn Fn(Pixels) -> i64, shift: bool) -> Vec<ibis_doc_model::Command> {
        let mut out = Vec::new();
        for id in drag.group_leaves() {
            let Some(s) = self.slide().shape(id) else { continue };
            let (frame, rotation) = self.gesture_preview(drag, s, emu, shift);
            if frame != s.frame {
                out.push(ibis_doc_model::Command::SetFrame { slide, frames: vec![(id, frame)], with_attached: true });
            }
            if rotation != s.rotation {
                out.push(ibis_doc_model::Command::SetTransform { slide, shape: id, rotation, flip_h: s.flip_h, flip_v: s.flip_v });
            }
        }
        out
    }

    /// The cursor shapes carried on the sheet or the slide show now (Excel and PowerPoint read the copy key at the release, #478); `None` when none is carried.
    pub fn shape_move_cursor_now(&self) -> Option<CursorStyle> {
        let carried = |d: &ShapeDrag| matches!(d.gesture, Gesture::Move { .. }) && d.moved();
        let sheet = matches!(&self.drag, Some(crate::editor::Drag::Shape(d)) if carried(d));
        let slide = matches!(&self.shape_edit.drag, Some(crate::shape_state::Drag::Shape(d)) if carried(d));
        (sheet || slide).then(|| move_cursor(CopyKeyRead::AtRelease, self.shape_edit.copy_at_press, self.shape_edit.copy_key))
    }

    /// Shapes carried on the sheet or the slide will leave copies: they are drawn where they were, and their outlines where the copies go (#478).
    pub fn copying_shapes_now(&self) -> bool {
        self.shape_move_cursor_now() == Some(crate::cursor_place::CursorPlace::ShapeCopying.cursor())
    }

    /// The frame and rotation `shape` is drawn with while `drag` is on: moved (with Shift along one axis, snapped to the grid, to the other shapes or to the guides, a shape over a chart with it),
    /// resized by its handle (to the grid, to a guide) or turned. `emu` turns a distance of the pointer's unit into EMU; `shift` is Shift held.
    pub fn gesture_preview(&self, drag: &ShapeDrag, shape: &Shape, emu: &dyn Fn(Pixels) -> i64, shift: bool) -> (EmuRect, i32) {
        let (frame, rotation, _) = self.gesture_preview_flips(drag, shape, emu, shift);
        (frame, rotation)
    }

    /// `gesture_preview` with the flips the shape is drawn with: a line whose end went past the other end turns over (#478).
    pub fn gesture_preview_flips(&self, drag: &ShapeDrag, shape: &Shape, emu: &dyn Fn(Pixels) -> i64, shift: bool) -> (EmuRect, i32, (bool, bool)) {
        let flips = {
            let following = drag.following(self.workspace_scroll.offset());
            let turned = self.mirror_span().is_some();
            let emu_x = |d: Pixels| if turned { -emu(d) } else { emu(d) };
            match &following.gesture {
                Gesture::Resize { shape: id, line: Some(_), .. } if *id == shape.id => following.line_end_now(&emu_x, emu, shift).map_or((shape.flip_h, shape.flip_v), |(_, h, v)| (h, v)),
                _ => (shape.flip_h, shape.flip_v),
            }
        };
        let (frame, rotation) = self.gesture_preview_frame(drag, shape, emu, shift);
        (frame, rotation, flips)
    }

    fn gesture_preview_frame(&self, drag: &ShapeDrag, shape: &Shape, emu: &dyn Fn(Pixels) -> i64, shift: bool) -> (EmuRect, i32) {
        let following = drag.following(self.workspace_scroll.offset());
        let drag = &following;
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
            Gesture::Resize { shape: id, line: Some(_), .. } if *id == shape.id => {
                (drag.line_end_now(&emu_x, emu, shift).map_or(shape.frame, |(f, _, _)| f), shape.rotation)
            }
            Gesture::Resize { shape: id, handle, origin, rotation, keep_aspect_on_corners, line: None } if *id == shape.id => {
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
            Gesture::ResizeGroup { .. } | Gesture::RotateGroup { .. } => drag.group_frame(shape.id, emu, turned, shift).map_or((shape.frame, shape.rotation), |(frame, turn)| (frame, turn.unwrap_or(shape.rotation))),
            _ => (shape.frame, shape.rotation),
        }
    }
}
