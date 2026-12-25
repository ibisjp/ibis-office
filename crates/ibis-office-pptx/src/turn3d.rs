// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The 3D transitions drawn with GPUI's offscreen textures (`Window::paint_offscreen`, `paint_textured_quad`): 立方体 (cube) and
//! 反転 (flip). Each slide is painted to a texture and drawn as a card placed in 3D by a 4x4 transform.
//!
//! The geometry is fitted to PowerPoint for Windows (Microsoft 365 16.0.20527): a slide show of 4-colour test slides with
//! each effect exported to video (`Presentation.CreateVideo`, 1280 x 720, 30 frames a second, 2 s transitions; the
//! frames of `target/fbo3d/trans3d.mp4`), then, for each frame, the two cards rendered by the model below and compared with
//! the frame (blurred squared difference), the angle and, for 立方体, the camera's distance fitted per frame.
//!
//! * 立方体 (`cube`): the two slides are faces of a cube whose side is the slide's size along the turn (the pivot is half that
//!   behind the slide's plane, `c`); the cube turns about its vertical (or horizontal) axis and is seen from outside by a
//!   camera of focal length `F` (the scale of the plane z = 0 at rest) whose distance from the pivot's plane is
//!   `F (1 + K sin 2a)` (`a` the angle turned: the camera backs off a little in the middle of the turn). Fitted to each
//!   direction's frames (26 of the 78 around each transition, the angle free for every frame): left and right `F` = 900 and 905
//!   px of a 640 px slide (so about the slide's diagonal over the width, sqrt 2), `K` = 0.169 and 0.169, the pivot `c` = -322.6
//!   (-W/2); up `F` = 1399, `K` = 0.089, `c` = -182.8 (-H/2); down the same with the other sign. The picture's error, with
//!   the constants below: the mean squared difference of the blurred pictures 0.025, 0.025, 0.027 and 0.020 per pixel for left,
//!   right, up and down (the colours and the edges are 0 to 1; a wrong model, for example the camera inside the cube, 0.3).
//! * 反転 (`flip`): the slide turns about its own vertical middle (`c` = 0) in perspective `F` = 660 px (a 640 px slide); the
//!   new slide is the card's back.
//! * Shading: a face turned `a` from the viewer is darker by `1 - 0.24 smoothstep(0.4, 1.5, |a|)` (see `DARKEST`).
//! * Time: the angle follows the transition's `cubic-bezier` (see `transition_plan::progress`): 立方体
//!   `(0.326, 0, 0.691, 1)` (rms 0.0023 of the angle), 反転 `(0.593, 0, 0.358, 1)` (0.0087).

use gpui_kit::{MeshVertex, Transform3D};
use std::sync::Arc;

/// 立方体's camera for a turn about the vertical axis: the focal length is a multiple of the slide's HEIGHT that depends on the slide's
/// shape (fitted on 16:9 slides: 905 px of 360 = 2.51 H, and on 4:3 slides 1323 px of 480 = 2.76 H; the same width, 640 px) and
/// the share it backs off by (0.169 and 0.122), each interpolated by the aspect ratio. Four 4:3 and 16:9 videos, 26 frames each:
/// 4:3 mean error 0.029 (blurred squared difference, 0 to 1), 16:9 0.025.
pub(crate) fn cube_horizontal_camera(w: f32, h: f32) -> (f32, f32) {
    let aspect = w / h;
    let focal = (2.51 - 0.562 * (aspect - 1.778)).clamp(2.0, 3.2) * h;
    let back_off = (0.169 + 0.1056 * (aspect - 1.778)).clamp(0.05, 0.25);
    (focal, back_off)
}
/// The same for a turn about the horizontal axis: the focal length over the slide's WIDTH (fitted 1399 px of 640 on 16:9 and 1444 on
/// 4:3, so it does not follow the height: 2.22) and the share it backs off by (0.089 and 0.087: 0.088).
pub(crate) const CUBE_FOCAL_VERTICAL: f32 = 2.22;
pub(crate) const CUBE_BACK_OFF_VERTICAL: f32 = 0.088;
/// 箱 (`box`, the cube seen from inside; the pivot is in front of the slide's plane): horizontal turns, over the slide's width:
/// the focal length (fitted 613, 608 and, with the white background of 軌道, 489 of 640 px: 550), the camera's back off (0.637,
/// 0.641 and 0.627: 0.635) and the pivot's distance in front of the plane (371 of 640 px, 0.58).
pub(crate) const BOX_FOCAL_HORIZONTAL: f32 = 0.86;
pub(crate) const BOX_BACK_OFF_HORIZONTAL: f32 = 0.635;
pub(crate) const BOX_PIVOT_HORIZONTAL: f32 = 0.58;
/// The same for turns about the horizontal axis: the focal length over the slide's width (1023 and 981 of 640: 1000), the back off (0.241,
/// 0.238) and the pivot over the slide's height (202 and 201 of 360 px: 0.56).
pub(crate) const BOX_FOCAL_VERTICAL: f32 = 1.5625;
pub(crate) const BOX_BACK_OFF_VERTICAL: f32 = 0.24;
pub(crate) const BOX_PIVOT_VERTICAL: f32 = 0.56;
/// 反転's focal length over the slide's width (fitted 660 of 640 px).
pub(crate) const FLIP_FOCAL: f32 = 1.031;
/// The brightness of a face turned `a` from the viewer: `1 - DARKEST smoothstep(0.4, 1.5, |a|)`. Measured on the video frames of
/// 反転 (the brightness of the slides' white, 0.99 at 0.47 rad, 0.94 at 0.89, 0.85 at 1.07, 0.79 at 1.27, 0.77 at 1.47: 27
/// frames) and of 立方体 (the colours of the faces are not darkened up to 1 rad; the nearly edge-on face is 0.74).
pub(crate) const DARKEST: f32 = 0.24;

/// Where (in frames from the first frame the picture moves) and how long (frames) 回転 and 軌道's backdrop goes from the old slide's background to the new one's.
const BACKDROP_START: f32 = -0.8;
const BACKDROP_LENGTH: f32 = 61.6;

/// The four effects of the cube family (PowerPoint's `p14:prism`): the cube seen from outside (立方体) or from inside (箱), with
/// the slides as they are or with their contents alone turning over the slide's own background (回転 and 軌道).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Prism {
    Cube,
    Box,
    Rotate,
    Orbit,
}

impl Prism {
    /// Seen from inside the cube.
    pub(crate) fn inside(self) -> bool {
        matches!(self, Prism::Box | Prism::Orbit)
    }

    /// Only the slides' shapes turn; their background stays.
    pub(crate) fn content_only(self) -> bool {
        matches!(self, Prism::Rotate | Prism::Orbit)
    }

    /// The share (0 to 1) of the new slide's own background in the backdrop of 回転 and 軌道 at `t` (0 to 1, linear in the transition's time): a
    /// half cosine `(1 - cos(pi u)) / 2` of `u` = (frame - `BACKDROP_START`) / `BACKDROP_LENGTH` (frames at 30 a second: the backdrop goes from the old slide's
    /// background to the new one's, as 観覧車's does). Fitted to the backdrop's grey at each frame of PowerPoint for Windows' video (`CreateVideo`, 2 s,
    /// audit deck: a white slide into a black one; rotate/l frames 6 to 54, rms 0.004 of the brightness).
    pub(crate) fn background_mix(self, t: f32) -> Option<f32> {
        if !self.content_only() {
            return None;
        }
        let u = ((t * 60.0 - BACKDROP_START) / BACKDROP_LENGTH).clamp(0.0, 1.0);
        Some((1.0 - (std::f32::consts::PI * u).cos()) / 2.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Face {
    Old,
    New,
}

/// The card of one slide: the transform placing the slide (at its own size, top left at 0, 0, on the plane z = 0), whether
/// the face turned away is left out, and its brightness.
#[derive(Clone, Debug)]
pub(crate) struct Card {
    pub face: Face,
    pub transform: Transform3D,
    pub cull_back: bool,
    pub shade: f32,
    /// A sheet that is not flat (a curled or bent page): its vertices (x, y, z in the slide's own pixels, the slide's top left at 0, 0)
    /// and texture points, and the triangles; the transform places it as it places a flat card. `None`: the flat card.
    pub mesh: Option<Mesh>,
    /// The share of white laid over the card (the paper's back is paler than its front: see `BACK_WHITE`); 0 for none.
    pub white: f32,
    /// The opacity the card is drawn at over what is behind it (1 for the opaque cards; the ripple's new slide fades in across the wave).
    pub opacity: f32,
}

/// How many times longer than wide a slide can be (GitHub issues #350, #351): PowerPoint's Slide Size takes 1 to 56 inches on a side, so the ratio is at most 56. The meshes of the page turns
/// have a row for every so many columns of the slide's shape, and a slide size read from a file that says 1 EMU wide would ask for billions of rows.
pub(crate) const MAX_SLIDE_ASPECT: f32 = 56.0;

/// `h / w` of a slide, held to between 1/56 and 56.
pub(crate) fn slide_aspect(w: f32, h: f32) -> f32 {
    (h / w).clamp(1.0 / MAX_SLIDE_ASPECT, MAX_SLIDE_ASPECT)
}

pub(crate) const TRI_INDICES: &[u32] = &[0, 1, 2];
pub(crate) const QUAD_INDICES: &[u32] = &[0, 1, 2, 1, 3, 2];

/// Vertex storage for a [`Mesh`]: inline 4-vertex array for quad tiles (zero heap allocation) or shared `Arc<Vec<MeshVertex>>` for larger sheets.
#[derive(Clone, Debug)]
pub(crate) enum MeshVertices {
    Quad([MeshVertex; 4]),
    Shared(Arc<Vec<MeshVertex>>),
}

impl std::ops::Deref for MeshVertices {
    type Target = [MeshVertex];
    fn deref(&self) -> &[MeshVertex] {
        match self {
            Self::Quad(q) => q,
            Self::Shared(v) => v,
        }
    }
}

impl From<Arc<Vec<MeshVertex>>> for MeshVertices {
    fn from(v: Arc<Vec<MeshVertex>>) -> Self {
        Self::Shared(v)
    }
}

impl From<Vec<MeshVertex>> for MeshVertices {
    fn from(v: Vec<MeshVertex>) -> Self {
        Self::Shared(Arc::new(v))
    }
}

/// A triangle mesh of a sheet that is not flat: the vertices (shared by the several draws of one sheet, each with the triangles it
/// shows) and the triangles' corners.
#[derive(Clone, Debug)]
pub(crate) struct Mesh {
    pub vertices: MeshVertices,
    pub indices: std::borrow::Cow<'static, [u32]>,
}

impl Card {
    /// A flat card.
    pub(crate) fn flat(face: Face, transform: Transform3D, cull_back: bool, shade: f32) -> Self {
        Self { face, transform, cull_back, shade, mesh: None, white: 0.0, opacity: 1.0 }
    }
}

/// The way a turn is made: about the vertical axis (the slide moves sideways) or the horizontal one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Axis {
    Vertical,
    Horizontal,
}

/// The axis and the sign of the turn for the option's motion (`motion`: the way the content moves, as `transition_plan`),
/// as fitted: left `-1` and right `+1` about the vertical axis, up `+1` and down `-1` about the horizontal one.
fn axis_of(motion: (f64, f64)) -> (Axis, f32) {
    if motion.0.abs() >= motion.1.abs() && motion.0 != 0.0 {
        (Axis::Vertical, if motion.0 < 0.0 { -1.0 } else { 1.0 })
    } else if motion.1 != 0.0 {
        (Axis::Horizontal, if motion.1 < 0.0 { 1.0 } else { -1.0 })
    } else {
        (Axis::Vertical, -1.0)
    }
}

fn turn(axis: Axis, radians: f32) -> Transform3D {
    match axis {
        Axis::Vertical => Transform3D::rotate_y(radians),
        Axis::Horizontal => Transform3D::rotate_x(radians),
    }
}

fn shade(angle: f32) -> f32 {
    let t = ((angle.abs() - 0.4) / (1.5 - 0.4)).clamp(0.0, 1.0);
    1.0 - DARKEST * t * t * (3.0 - 2.0 * t)
}

/// A card turned `angle` about the axis through (`w` / 2, `h` / 2, `pivot_z`) seen by a camera of focal length `focal` at
/// `eye` from the plane z = 0 (`eye` = `focal` at rest).
fn card(face: Face, axis: Axis, sign: f32, angle: f32, pivot_z: f32, focal: f32, eye: f32, w: f32, h: f32, cull_back: bool) -> Card {
    Card::flat(
        face,
        Transform3D::translate(-w / 2.0, -h / 2.0, 0.0)
            .then(Transform3D::translate(0.0, 0.0, -pivot_z))
            .then(turn(axis, sign * angle))
            .then(Transform3D::translate(0.0, 0.0, pivot_z))
            .then(Transform3D::translate(0.0, 0.0, focal - eye))
            .then(Transform3D::perspective(focal))
            .then(Transform3D::translate(w / 2.0, h / 2.0, 0.0)),
        cull_back,
        shade(angle),
    )
}

/// The cube family for the angle turned `angle` (0 to a quarter turn) on a slide of `w` x `h` logical pixels: the old slide and the new
/// one.
pub(crate) fn prism_at(kind: Prism, motion: (f64, f64), angle: f32, w: f32, h: f32) -> [Card; 2] {
    let (axis, mut sign) = axis_of(motion);
    let (side, focal, back_off, pivot_z) = match (kind.inside(), axis) {
        (false, Axis::Vertical) => {
            let (focal, back_off) = cube_horizontal_camera(w, h);
            (w, focal, back_off, -w / 2.0)
        }
        (false, Axis::Horizontal) => (h, CUBE_FOCAL_VERTICAL * w, CUBE_BACK_OFF_VERTICAL, -h / 2.0),
        (true, Axis::Vertical) => (w, BOX_FOCAL_HORIZONTAL * w, BOX_BACK_OFF_HORIZONTAL, BOX_PIVOT_HORIZONTAL * w),
        (true, Axis::Horizontal) => (h, BOX_FOCAL_VERTICAL * w, BOX_BACK_OFF_VERTICAL, BOX_PIVOT_VERTICAL * h),
    };
    let _ = side;
    // Seen from inside the turn is the other way.
    if kind.inside() {
        sign = -sign;
    }
    let eye = focal * (1.0 + back_off * (2.0 * angle).sin());
    [
        // Seen from outside, a face that turns away from the camera is not drawn (the cube's side is not seen before it turns toward it).
        card(Face::Old, axis, sign, angle, pivot_z, focal, eye, w, h, !kind.inside()),
        card(Face::New, axis, sign, angle - std::f32::consts::FRAC_PI_2, pivot_z, focal, eye, w, h, !kind.inside()),
    ]
}

/// The cube family at `q` (0 to 1 of the turn).
pub(crate) fn prism(kind: Prism, motion: (f64, f64), q: f32, w: f32, h: f32) -> [Card; 2] {
    prism_at(kind, motion, q.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2, w, h)
}

/// 立方体 for the angle turned `angle`.
#[cfg(test)]
pub(crate) fn cube_at(motion: (f64, f64), angle: f32, w: f32, h: f32) -> [Card; 2] {
    prism_at(Prism::Cube, motion, angle, w, h)
}

/// 立方体 at `q` (0 to 1 of the turn).
#[cfg(test)]
pub(crate) fn cube(motion: (f64, f64), q: f32, w: f32, h: f32) -> [Card; 2] {
    prism(Prism::Cube, motion, q, w, h)
}

/// 反転 for the angle turned `angle` (0 to a half turn): the old slide turns to edge-on at a quarter, then the new one (on its
/// back) turns to face.
pub(crate) fn flip_at(motion: (f64, f64), angle: f32, w: f32, h: f32) -> [Card; 2] {
    let (axis, sign) = axis_of(motion);
    let focal = FLIP_FOCAL * w;
    [
        card(Face::Old, axis, sign, angle, 0.0, focal, focal, w, h, true),
        card(Face::New, axis, sign, angle - std::f32::consts::PI, 0.0, focal, focal, w, h, true),
    ]
}

/// 反転 at `q` (0 to 1 of the turn).
pub(crate) fn flip(motion: (f64, f64), q: f32, w: f32, h: f32) -> [Card; 2] {
    flip_at(motion, q.clamp(0.0, 1.0) * std::f32::consts::PI, w, h)
}

/// コンベヤー's ground, between the cards: the old slide's background colour going to the new one's (the share of the new one's at the video frame `frame`). Measured on PowerPoint for
/// Windows' video of `conveyor/r` and `conveyor/l` (slides 24 and 23 of `audit-trans-3d-16x9-dur2000-720p-30fps.mp4`, 1280 x 720, 30 frames a second; the audit deck's slides have a black and a white background
/// in turn): the most common grey that is neither the slides' black nor white in each frame went from black to white for the one and white to black for the other, the same share of the way in both (the
/// rows are their mean, the sRGB values themselves, to 0.005). It is not a straight line (as 観覧車's half cosine, `Rigid::background_mix`, is not): 0.09 of the way at the frame 24, 0.34 at 36,
/// 0.65 at 48, 0.90 at 60 and all of it at 69. ibisOffice's ground was white throughout (PowerPoint's is a grey at the same time: 2026-11-29, the user's picture).
pub(crate) const CONVEYOR_GROUND: &[(f32, f32)] = &[
    (12.0, 0.0), (18.0, 0.016), (20.0, 0.038), (24.0, 0.091), (28.0, 0.162), (32.0, 0.245), (36.0, 0.340), (40.0, 0.441), (44.0, 0.541), (48.0, 0.654),
    (52.0, 0.743), (56.0, 0.832), (60.0, 0.903), (64.0, 0.956), (68.0, 0.990), (69.0, 1.0), (72.0, 1.0),
];

/// The share (0 to 1) of the new slide's background in コンベヤー's ground at `t` (0 to 1, linear in the video's frames 12 to 72).
pub(crate) fn conveyor_ground_mix(t: f32) -> f32 {
    let frame = 12.0 + t.clamp(0.0, 1.0) * 60.0;
    let i = CONVEYOR_GROUND.windows(2).position(|p| frame <= p[1].0).unwrap_or(CONVEYOR_GROUND.len() - 2);
    let (a, b) = (CONVEYOR_GROUND[i], CONVEYOR_GROUND[i + 1]);
    a.1 + (b.1 - a.1) * ((frame - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)
}

/// コンベヤー (`conveyor`): the cards of the two slides ride a belt. Not a rotation of one rigid body but a path of each card: the old
/// card backs off and turns a little (-0.38 rad about the vertical axis), both slide to the side, and the new one comes forward and
/// turns back. Fitted per frame (the card's shift along x and z in px of a 640 px slide and its turn about the vertical axis, the
/// camera's focal length fixed at 1000 px, NOT fitted) on the frames of the left variant, 76 frames in steps of 2 (the 24 frames of
/// each card that show it; the per-frame mean squared difference of the pictures 0.0003 to 0.006 on a white background, with
/// five frames of the old card's leaving and of the new card's arrival unreliable and left out); the right variant is its mirror
/// (the shift and the turn change sign). The table is in video frames (a transition begins at frame 12 and lasts 60 frames); the
/// time is linear (`transition_plan::progress`).
const CONVEYOR_FOCAL: f32 = 1000.0 / 640.0;
/// (frame, shift x, shift z, turn)
const CONVEYOR_OLD: &[(f32, f32, f32, f32)] = &[
    (12.0, 0.0, 0.0, 0.0),
    (14.0, 0.0, -21.0, -0.08),
    (16.0, 0.3, -35.0, -0.12),
    (20.0, 4.7, -58.0, -0.20),
    (24.0, 10.5, -85.0, -0.27),
    (28.0, 17.8, -106.0, -0.32),
    (32.0, 14.0, -107.0, -0.38),
    (34.0, -12.0, -127.0, -0.38),
    (36.0, -62.0, -143.0, -0.37),
    (38.0, -142.0, -190.0, -0.38),
    (40.0, -241.0, -241.0, -0.32),
    (42.0, -357.0, -298.0, -0.36),
    (44.0, -450.0, -330.0, -0.36),
    (46.0, -600.0, -360.0, -0.36),
    (50.0, -900.0, -400.0, -0.36),
];
const CONVEYOR_NEW: &[(f32, f32, f32, f32)] = &[
    (38.0, 700.0, 0.0, -0.1),
    (40.0, 434.0, 25.0, -0.25),
    (42.0, 318.0, -1.0, -0.25),
    (44.0, 212.0, -36.0, -0.32),
    (46.0, 125.0, -74.0, -0.37),
    (48.0, 68.0, -101.0, -0.37),
    (50.0, 36.0, -99.5, -0.37),
    (52.0, 24.0, -107.0, -0.38),
    (54.0, 19.0, -98.0, -0.36),
    (56.0, 12.0, -91.0, -0.32),
    (58.0, 9.7, -81.5, -0.28),
    (60.0, 7.5, -62.0, -0.26),
    (62.0, 5.5, -59.0, -0.22),
    (64.0, 3.0, -49.0, -0.17),
    (66.0, 2.7, -38.0, -0.12),
    (68.0, 0.6, -25.0, -0.09),
    (70.0, 0.5, -11.5, -0.04),
    (72.0, 0.0, 0.0, 0.0),
];

/// The track's shift and turn at the video frame `frame`: `None` outside the table at the side where the card is out of the picture.
fn track_at(track: &[(f32, f32, f32, f32)], frame: f32) -> Option<(f32, f32, f32)> {
    let (first, last) = (track.first()?, track.last()?);
    if frame < first.0 || frame > last.0 {
        return None;
    }
    let i = track.windows(2).position(|w| frame <= w[1].0).unwrap_or(track.len() - 2);
    let (a, b) = (track[i], track[i + 1]);
    let u = if b.0 > a.0 { (frame - a.0) / (b.0 - a.0) } else { 0.0 };
    Some((a.1 + (b.1 - a.1) * u, a.2 + (b.2 - a.2) * u, a.3 + (b.3 - a.3) * u))
}

/// コンベヤー at `t` (0 to 1, linear) for the content moving by `motion` (left: the table as it is; right: its mirror): the cards that
/// are in the picture (the old card before it leaves, the new card from when it arrives).
pub(crate) fn conveyor(motion: (f64, f64), t: f32, w: f32, h: f32) -> Vec<Card> {
    let mirror = if motion.0 > 0.0 { -1.0 } else { 1.0 };
    let frame = 12.0 + t.clamp(0.0, 1.0) * 60.0;
    let focal = CONVEYOR_FOCAL * w;
    let mut out = Vec::new();
    for (face, track) in [(Face::Old, CONVEYOR_OLD), (Face::New, CONVEYOR_NEW)] {
        let Some((tx, tz, turn)) = track_at(track, frame) else { continue };
        let (tx, turn) = (tx * w / 640.0 * mirror, turn * mirror);
        out.push(Card::flat(
            face,
            Transform3D::translate(-w / 2.0, -h / 2.0, 0.0)
                .then(Transform3D::rotate_y(turn))
                .then(Transform3D::translate(tx, 0.0, tz * w / 640.0))
                .then(Transform3D::perspective(focal))
                .then(Transform3D::translate(w / 2.0, h / 2.0, 0.0)),
            false,
            shade(turn),
        ));
    }
    out
}

/// ギャラリー (`gallery`): the two slides are two cards side by side in one strip, a gap apart, that backs off, tilts, scrolls by one
/// slide and the gap and comes back. Measured from PowerPoint's video (audit deck, 2 s, 16:9; the strip of the slide that goes
/// right, mirrored): the gap between the cards is the distance in space of the two facing edges, from the edges' places on the screen
/// and the cards' heights there (focal length 800 px of a 640 px slide, the camera in front of the middle of the slide): in 18 frames in
/// which both cards are in the picture (video frames 24 to 41 of the transition) 64.0 to 71.6 px, 66.2 on average (the cross of the
/// two edges needs no turn of the strip: the same number in frames of tilts from 0.30 to 0.44 rad), so the cards are not side by side
/// without a gap (before the gap the new card's colour showed at the picture's left edge in the first tenth of the time, and PowerPoint
/// shows none: the card is hidden left of the picture by the gap). With the gap, each frame's strip (scroll in px of a 640 px slide,
/// turn about the vertical axis, depth, height shift) was fitted to the edges of the cards in the picture (the left and right ends of
/// the strip and the two facing edges, the cards' top edge heights and, where the black gap of the reflection shows it, the bottom edge's height, which
/// tells the height shift apart from the scale; in frames 25 to 41, where the bottom is not found, the shift is carried between its
/// neighbours), then the turn, depth, shift (and the scroll after the strip stops) were smoothed over five frames. Time is linear (video frames
/// 12 to 72); the right variant is the mirror. The floor's reflection under the cards is drawn after them (`GALLERY_REFLECTION_*`).
const GALLERY_FOCAL: f32 = 800.0 / 640.0;
/// The gap between the two cards of the strip, in px of a 640 px slide.
const GALLERY_GAP: f32 = 66.2;
/// (frame, scroll, turn, shift z, shift y)
const GALLERY: &[(f32, f32, f32, f32, f32)] = &[
    (12.0, 0.0, 0.00, -9.0, 0.0),
    (15.0, -1.1, -0.08, -37.2, 0.0),
    (18.0, -5.7, -0.13, -65.8, -0.0),
    (21.0, -11.4, -0.18, -93.1, 0.4),
    (24.0, -18.5, -0.23, -119.5, 0.9),
    (27.0, -27.8, -0.28, -146.2, 1.3),
    (30.0, -39.7, -0.31, -169.2, 1.6),
    (33.0, -20.0, -0.33, -178.9, 1.4),
    (36.0, 53.2, -0.33, -183.6, 1.1),
    (39.0, 179.5, -0.37, -190.6, 1.3),
    (42.0, 362.0, -0.40, -190.8, 1.4),
    (45.0, 524.6, -0.41, -184.5, 1.5),
    (48.0, 630.7, -0.41, -177.0, 1.7),
    (51.0, 666.4, -0.38, -175.2, 1.8),
    (54.0, 673.6, -0.30, -159.0, 1.7),
    (57.0, 685.6, -0.25, -126.6, 1.2),
    (60.0, 693.8, -0.20, -99.4, 0.7),
    (63.0, 699.7, -0.15, -71.7, 0.2),
    (66.0, 703.7, -0.09, -43.1, 0.2),
    (69.0, 705.3, -0.02, -20.4, 0.2),
    (72.0, 706.2, 0.00, 0.0, 0.0),
];

/// The floor's reflection under each card of the gallery: the card upside down below its bottom edge, a thin black gap away, fading
/// out downward. Measured on PowerPoint's video (audit deck, 2 s, 720p) in the frames in which the card's bottom edge is in the
/// picture (video frames 6 to 54 of the transition, a column of the lowest row of tiles, the colour just under the gap against the
/// colour just above it): the gap is 4.4 px on average between the bottom edge and the first row of the reflection (0.0089 of the
/// card's 495 px; 3 to 5 px in every frame, the card's size there changing by 7 percent); the reflection is as opaque as the card at
/// its start (0.985 to 1.02) and its opacity falls in a line of 0.0166 of it per px (0.0154 to 0.0180 in 15 frames), that is 8.0
/// (7.7 to 9.1) per card height: it reaches nothing at 0.125 of the card's height (the frame's bottom cuts it off earlier).
const GALLERY_REFLECTION_GAP: f32 = 0.0089;
const GALLERY_REFLECTION_FADE: f32 = 0.125;
/// How many strips the fade is drawn in (each at one opacity, the middle of its part of the line).
const GALLERY_REFLECTION_STRIPS: usize = 24;

/// ギャラリー at `t` (0 to 1, linear): both cards of the strip, then the strips of their reflections.
pub(crate) fn gallery(motion: (f64, f64), t: f32, w: f32, h: f32) -> Vec<Card> {
    let mirror = if motion.0 > 0.0 { -1.0 } else { 1.0 };
    let frame = 12.0 + t.clamp(0.0, 1.0) * 60.0;
    let i = GALLERY.windows(2).position(|p| frame <= p[1].0).unwrap_or(GALLERY.len() - 2);
    let (a, b) = (GALLERY[i], GALLERY[i + 1]);
    let u = if b.0 > a.0 { ((frame - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 0.0 };
    let lerp = |x: f32, y: f32| x + (y - x) * u;
    let (scroll, turn, depth, shift) = (lerp(a.1, b.1), lerp(a.2, b.2), lerp(a.3, b.3), lerp(a.4, b.4));
    let k = w / 640.0;
    let focal = GALLERY_FOCAL * w;
    let (scroll, turn) = (scroll * k * mirror, turn * mirror);
    let cards = [(Face::Old, 0.0), (Face::New, mirror * (w + GALLERY_GAP * k))];
    let place = |offset: f32| {
        Transform3D::translate(offset - scroll - w / 2.0, -h / 2.0, 0.0)
            .then(Transform3D::rotate_y(turn))
            .then(Transform3D::translate(0.0, shift * k, depth * k))
            .then(Transform3D::perspective(focal))
            .then(Transform3D::translate(w / 2.0, h / 2.0, 0.0))
    };
    let mut out: Vec<Card> = cards.iter().map(|&(face, offset)| Card::flat(face, place(offset), false, shade(turn))).collect();
    let (top, length) = (h * (1.0 + GALLERY_REFLECTION_GAP), h * GALLERY_REFLECTION_FADE);
    for &(face, offset) in &cards {
        for n in 0..GALLERY_REFLECTION_STRIPS {
            let (d0, d1) = (n as f32 / GALLERY_REFLECTION_STRIPS as f32, (n + 1) as f32 / GALLERY_REFLECTION_STRIPS as f32);
            // The card's rows upside down: the strip at depth d (0 to 1 of the fade) shows the row at h - d * length.
            let vertex = |x: f32, d: f32| MeshVertex::new([x, top + d * length, 0.0], [x / w, 1.0 - d * GALLERY_REFLECTION_FADE]);
            let vertices = vec![vertex(0.0, d0), vertex(w, d0), vertex(0.0, d1), vertex(w, d1)];
            out.push(Card {
                face,
                transform: place(offset),
                cull_back: false,
                shade: shade(turn),
                mesh: Some(Mesh { vertices: vertices.into(), indices: vec![0u32, 1, 2, 1, 3, 2].into() }),
                white: 0.0,
                opacity: 1.0 - (d0 + d1) / 2.0,
            });
        }
    }
    out
}

/// A card's rigid pose: the shift (x, y, z, px of a 640 px slide; z toward the viewer is positive) of the card's middle and the turns
/// about its middle: about x, about y, about z (radians; applied in the order y, x, z, as `turn3d_tracks` documents).
pub(crate) type Pose = [f32; 6];

/// The effects drawn as rigid cards, each at a pose of its own per video frame: スイッチ (`switch`), 観覧車 (`ferris`), 倒れる (`fallOver`;
/// the old slide falls, the new one stays), 風 (`wind`; the old slide is blown off, the new one stays), ドレープ (`drape`; the new slide falls
/// onto the old one, which stays).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rigid {
    Switch,
    Ferris,
    FallOver,
    Wind,
    Drape,
}

impl Rigid {
    /// The slide's background behind the cards in PowerPoint's video: black for the switch, white for the others.
    pub(crate) fn dark_background(self) -> bool {
        self == Rigid::Switch
    }

    /// The share (0 to 1) of the new slide's own background in the background behind the cards at `t` (0 to 1, linear in the transition's time), for
    /// the effects whose background is neither black nor white throughout: 観覧車's goes from the old slide's background to the new slide's along a
    /// half cosine, `(1 - cos(pi t)) / 2`. PowerPoint for Windows, 2 s: in the audit deck (slides with a white and a black background in turn) the
    /// gray of the background in each frame went white to black for the slide that is black and black to white for the one that is white (left frames
    /// 14 to 55: least-squares start 8.4 (the transition begins at frame 9) and length 59.95 of 60 frames, rms 0.005 of the brightness; right frames
    /// 22 to 60: length 59.96, rms 0.005; a smoothstep gave rms 0.005 with lengths of 57.9 and 57.7, a straight line 0.018 and 0.008). The grays are
    /// the sRGB values themselves (a blend in linear light fitted 0.016). The same effect between a white slide and one with no background of its own
    /// (white, 1920 x 1080 at 62.5 frames a second) keeps the background white: it is the slides' backgrounds that are mixed, not white and black.
    pub(crate) fn background_mix(self, t: f32) -> Option<f32> {
        if self != Rigid::Ferris {
            return None;
        }
        Some((1.0 - (std::f32::consts::PI * t.clamp(0.0, 1.0)).cos()) / 2.0)
    }
}

/// The poses of a card at the video frame `frame`, linearly between the table's rows; `None` before the first row and after the last (the
/// card is not in the picture).
fn pose_at(track: &[(f32, Pose)], frame: f32) -> Option<Pose> {
    let (first, last) = (track.first()?, track.last()?);
    if frame < first.0 || frame > last.0 {
        return None;
    }
    let i = track.windows(2).position(|p| frame <= p[1].0).unwrap_or(track.len().saturating_sub(2));
    let (a, b) = (track.get(i)?, track.get(i + 1).unwrap_or(&track[i]));
    let u = if b.0 > a.0 { ((frame - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 0.0 };
    let mut out = [0.0; 6];
    for (k, o) in out.iter_mut().enumerate() {
        *o = a.1[k] + (b.1[k] - a.1[k]) * u;
    }
    Some(out)
}

/// A card at `pose` seen by the camera of focal length `RIGID_FOCAL` x width; `mirror` -1 for the table's mirror image.
pub(crate) fn pose_card(face: Face, pose: Pose, mirror: f32, w: f32, h: f32) -> Card {
    let k = w / 640.0;
    Card::flat(
        face,
        Transform3D::translate(-w / 2.0, -h / 2.0, 0.0)
            .then(Transform3D::rotate_y(pose[4] * mirror))
            .then(Transform3D::rotate_x(pose[3]))
            .then(Transform3D::rotate_z(pose[5] * mirror))
            .then(Transform3D::translate(pose[0] * mirror * k, pose[1] * k, pose[2] * k))
            .then(Transform3D::perspective(RIGID_FOCAL * w))
            .then(Transform3D::translate(w / 2.0, h / 2.0, 0.0)),
        false,
        1.0,
    )
}

/// The camera's focal length of the rigid effects' tables over the slide's width (fitted 800 of 640 px; 1200 gave nearly the same errors).
const RIGID_FOCAL: f32 = 800.0 / 640.0;

/// The rigid effects at `t` (0 to 1, linear in the video's frames 12 to 72) for the content moving by `motion` (the tables are the
/// right (`motion.0 > 0`) option's; the left one is their mirror): the cards in the picture, the farther one first.
pub(crate) fn rigid(kind: Rigid, motion: (f64, f64), t: f32, w: f32, h: f32) -> Vec<Card> {
    use super::turn3d_tracks as tracks;
    let mirror = if motion.0 < 0.0 { -1.0 } else { 1.0 };
    let frame = 12.0 + t.clamp(0.0, 1.0) * 60.0;
    let (old, new): (&[(f32, Pose)], &[(f32, Pose)]) = match kind {
        Rigid::Switch => (tracks::SWITCH_OLD, tracks::SWITCH_NEW),
        Rigid::Ferris => (tracks::FERRIS_OLD, tracks::FERRIS_NEW),
        Rigid::FallOver => (tracks::FALL_OVER_OLD, &[]),
        Rigid::Wind => (tracks::WIND_OLD, &[]),
        Rigid::Drape => (&[], tracks::DRAPE_NEW),
    };
    let mut cards: Vec<(f32, Card)> = Vec::new();
    // 風's old slide is cloth (a mesh measured on the video, `turn3d_wind`): the new slide at rest, the cloth over it.
    if kind == Rigid::Wind {
        let mut out = vec![pose_card(Face::New, [0.0; 6], 1.0, w, h)];
        out.extend(super::turn3d_wind::wind_old(mirror, frame, w, h));
        return out;
    }
    // ドレープ's new slide is a bent sheet while it comes down (a mesh measured on the video, `turn3d_drape`): the old slide at rest under it. Before and after the mesh's
    // frames the rigid card of the table carries it.
    if kind == Rigid::Drape {
        if let Some(sheet) = super::turn3d_drape::drape_new(mirror, frame, w, h) {
            return vec![pose_card(Face::Old, [0.0; 6], 1.0, w, h), sheet];
        }
    }
    for (face, track) in [(Face::Old, old), (Face::New, new)] {
        let pose = if track.is_empty() { Some([0.0; 6]) } else { pose_at(track, frame) };
        if let Some(pose) = pose {
            let card = pose_card(face, pose, mirror, w, h);
            // The sheet that comes down is shaded (the back is dark, then its lower edge: `turn3d_drape::FALL_SHADE`).
            let card = if kind == Rigid::Drape && face == Face::New && frame <= 23.5 { super::turn3d_drape::shade_falling(card, frame, w, h) } else { card };
            cards.push((pose[2], card));
        }
    }
    // The nearer card is drawn last; the falling slide is drawn over the new one.
    if matches!(kind, Rigid::FallOver | Rigid::Wind) {
        cards.sort_by_key(|(_, c)| c.face == Face::Old);
    } else if kind == Rigid::Drape {
        cards.sort_by_key(|(_, c)| c.face == Face::New);
    } else {
        cards.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    cards.into_iter().map(|(_, c)| c).collect()
}

/// ページめくり (単一, `pageCurlSingle`): the old slide slides off while its leading edge lifts toward the viewer as a bent sheet whose height is
/// `lift x (u / width) ^ power` (u along the slide from the edge that stays) and whose length is kept (a bent sheet's shadow is shorter). The
/// rows are (frame, shift, lift, power) in px of a 640 px slide, fitted per frame; the new slide stays under it.
// limit-ok: the vertex counts are constants of the transition (and the rows follow the slide's shape, held to 1/56 .. 56 by `slide_aspect`)
pub(crate) fn page_curl_single(motion: (f64, f64), t: f32, w: f32, h: f32) -> Vec<Card> {
    use super::turn3d_tracks::PAGE_CURL_SINGLE;
    let mirror = motion.0 < 0.0;
    let frame = 12.0 + t.clamp(0.0, 1.0) * 60.0;
    let mut cards = vec![pose_card(Face::New, [0.0; 6], 1.0, w, h)];
    // The old slide is a curled sheet, a mesh measured on the video (`turn3d_curl`), in its frames; after the last it has gone.
    if let Some(sheet) = super::turn3d_curl::curl_old(if mirror { -1.0 } else { 1.0 }, frame, w, h) {
        cards.push(sheet);
        return cards;
    }
    // Before the first row the slide is at rest (the first row is nearly so); after the last it is gone.
    let frame = frame.max(PAGE_CURL_SINGLE[0].0);
    let Some(i) = PAGE_CURL_SINGLE.windows(2).position(|p| frame <= p[1].0) else { return cards };
    let (a, b) = (PAGE_CURL_SINGLE[i], PAGE_CURL_SINGLE[i + 1]);
    let u = if b.0 > a.0 { ((frame - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 0.0 };
    let (shift, lift, power) = (a.1 + (b.1 - a.1) * u, a.2 + (b.2 - a.2) * u, a.3 + (b.3 - a.3) * u);
    if shift >= 639.0 {
        return cards;
    }
    let k = w / 640.0;
    const COLUMNS: usize = 48;
    // The profile along the page: height by u and the x by its arc length.
    let mut profile = Vec::with_capacity(COLUMNS);
    let (mut x, mut prev) = (0.0_f32, (0.0_f32, 0.0_f32));
    for c in 0..COLUMNS {
        let u = c as f32 / (COLUMNS - 1) as f32;
        let z = lift * u.powf(power);
        let px = u * 640.0;
        if c > 0 {
            x += ((px - prev.0).powi(2) + (z - prev.1).powi(2)).sqrt();
        }
        prev = (px, z);
        profile.push((u, x, z));
    }
    let mut vertices = Vec::with_capacity(COLUMNS * 2);
    for &(u, x, z) in &profile {
        // The mirror image: the lift grows toward the left edge.
        let ux = if mirror { 1.0 - u } else { u };
        let px = if mirror { 640.0 - (x + shift) } else { x + shift };
        for v in [0.0, 1.0] {
            vertices.push(MeshVertex::new([(px - 320.0) * k, v * h - h / 2.0, z * k], [ux, v]));
        }
    }
    // One card for each column of the bent sheet, each as bright as its slope lets it be (the sheet's lift is darker where it rises: `surface_shade`).
    let vertices = Arc::new(vertices);
    for c in 0..COLUMNS - 1 {
        let (tl, bl, tr, br) = ((c * 2) as u32, (c * 2 + 1) as u32, (c * 2 + 2) as u32, (c * 2 + 3) as u32);
        let indices = if mirror { vec![tr, tl, br, tl, bl, br] } else { vec![tl, tr, bl, tr, br, bl] };
        let (p, q) = (profile[c], profile[c + 1]);
        let shade = surface_shade(((q.0 - p.0) * 640.0).hypot(q.2 - p.2).max(1e-6), (q.0 - p.0) * 640.0);
        cards.push(Card {
            face: Face::Old,
            transform: Transform3D::perspective(RIGID_FOCAL * w).then(Transform3D::translate(w / 2.0, h / 2.0, 0.0)),
            cull_back: false,
            shade,
            mesh: Some(Mesh { vertices: vertices.clone().into(), indices: indices.into() }),
            white: 0.0,
            opacity: 1.0,
        });
    }
    cards
}

/// How much darker a page that rises edge-on to the viewer is than one that faces it, in PowerPoint's page curls and origami (a measured constant, an exception of
/// `implimentationRule.md`'s 3D transitions). Measured on the videos of K0071's W3 (PowerPoint for Windows 16.0.20625, `CreateVideo` 1280 x 720, frames at 1000/33 a second, 775 frames each,
/// a red slide over a blue one, every transition of 1, 2 and 3 s in both directions): the darkest red or blue pixel (its own channel, 150 to 244 of 255 counted as shaded) over the 2 s transitions
/// (slides 6 and 8, 7.0 s to 9.7 s and 11.0 s to 13.7 s of each video) is 150 of 255 in `w3_pageCurlDouble` (at 7.66 s), 181 in `w3_pageCurlSingle` (at 8.42 s) and 154 in `w3_origami`
/// (at 7.46 s): 0.59, 0.71 and 0.60 of the flat page's. A surface turned to the viewer by an angle is `1 - PAGE_CURL_DARK (1 - |cos|)` as bright, edge-on `1 - PAGE_CURL_DARK`: 0.6 is 153 of
/// 255, 3 and 1 off the double's and the origami's darkest (the single's sheet does not rise edge-on: 181 is as dark as it gets). The fit of the shaded share of the picture (red or blue made darker) to
/// the video, a 2 s transition sampled every 8 frames: PowerPoint 0.33, 0.22, 0.09, 0.19, 0.16 for the double at its peak and after, ibisOffice 0.14, 0.18, 0.10, 0.07, 0.16 (the leaf's own
/// shape is `PAGE_CURL_DOUBLE`'s, fitted earlier; the shading is this constant's alone); the single 0.44 at the most against 0.32. It is the airplane's `AIRPLANE_SHADE` too: the one light of the 3D transitions.
pub(crate) const PAGE_CURL_DARK: f32 = 0.4;

/// The brightness of a piece of a bent sheet whose run is `dx` along a length `len` (its slope: `cos` of the angle to the plane of the page is `|dx| / len`).
fn surface_shade(len: f32, dx: f32) -> f32 {
    1.0 - PAGE_CURL_DARK * (1.0 - (dx / len).abs().clamp(0.0, 1.0))
}

/// The camera of the rolled sheet over the slide's width (fitted 1000 of 640 px: 500, 2000 and 6000 gave larger errors).
const ROLL_FOCAL: f32 = 1000.0 / 640.0;
/// How much darker the part of a rolled sheet that rises from the page is, at its steepest: `1 - ROLL_DARK (1 - |cos phi|)`, `phi` the angle
/// round the roll (fitted with the radius and the roll's place per frame on peelOff: 0.6 gave 0.0141, 0.3 0.0142 and none 0.0147).
const ROLL_DARK: f32 = 0.6;

/// A point of a page rolled over on a cylinder: see `roll_point_led` with no lead.
#[cfg(test)]
pub(crate) fn roll_point(c: f32, r: f32, theta: f32, u: f32, v: f32) -> ([f32; 3], f32) {
    roll_point_led(c, r, 0.0, theta, u, v)
}

/// The profile of a sheet that bends round a roll, in its own plane (`along` the sheet's direction, `z` toward the viewer) at the arc length `s` from where it begins to bend, and the
/// angle `phi` the sheet has turned through. The sheet is flat before `s = 0`; over the lead `lead` its curvature grows from 0 to `1 / r` (a clothoid: the paper does not go from flat
/// to a cylinder at one line, it curls: PowerPoint's grid lines bend in front of the roll, the frames 36 to 44 of `peelOff`); then it is a cylinder of radius `r` until it has turned
/// through `pi` and goes back over itself, flat at the height it has reached. With `lead` 0 it is the cylinder from the line itself.
fn roll_profile(s: f32, r: f32, lead: f32) -> (f32, f32, f32) {
    use std::f32::consts::PI;
    if s <= 0.0 {
        return (s, 0.0, 0.0);
    }
    // The end of the lead (the heading `phi` is `s^2 / (2 lead r)` over it: Simpson's rule on 12 steps for the position).
    let (mut x0, mut z0, mut phi0) = (0.0_f32, 0.0_f32, 0.0_f32);
    if lead > 0.0 {
        let heading = |q: f32| q * q / (2.0 * lead * r);
        let upto = s.min(lead);
        const STEPS: usize = 12;
        let h = upto / STEPS as f32;
        let (mut sx, mut sz) = (1.0 + heading(upto).cos(), heading(upto).sin());
        for i in 1..STEPS {
            let w = if i % 2 == 1 { 4.0 } else { 2.0 };
            let ph = heading(h * i as f32);
            sx += w * ph.cos();
            sz += w * ph.sin();
        }
        x0 = sx * h / 3.0;
        z0 = sz * h / 3.0;
        phi0 = heading(upto);
        if s <= lead {
            return (x0, z0, phi0);
        }
    }
    let start = lead.max(0.0).min(s);
    let phi = phi0 + (s - start) / r;
    if phi <= PI {
        (x0 + r * (phi.sin() - phi0.sin()), z0 + r * (phi0.cos() - phi.cos()), phi)
    } else {
        let (xp, zp) = (x0 + r * (0.0 - phi0.sin()), z0 + r * (phi0.cos() + 1.0));
        let s_pi = start + (PI - phi0) * r;
        (xp - (s - s_pi), zp, phi)
    }
}

/// A point of a page rolled over on a cylinder: the page's point (u, v) (px of a 640 px slide) for a roll whose axis line is the line at
/// the distance `c` along the direction `theta` (the side beyond it, positive, is the rolled one), of radius `r`, with the lead `lead` before it where the sheet curls (`roll_profile`).
/// Returns the position (x, y, z; z toward the viewer) and the angle round the roll `phi` (0 where the page is flat, up to pi at the top, then
/// the page goes back over itself at the height it reached).
pub(crate) fn roll_point_led(c: f32, r: f32, lead: f32, theta: f32, u: f32, v: f32) -> ([f32; 3], f32) {
    let (n, t) = ((theta.cos(), theta.sin()), (-theta.sin(), theta.cos()));
    let s = u * n.0 + v * n.1 - c;
    let a = u * t.0 + v * t.1;
    let (along, z, phi) = roll_profile(s, r, lead);
    ([(c + along) * n.0 + a * t.0, (c + along) * n.1 + a * t.1, z], phi)
}

/// How far along the roll's direction the sheet reaches (px of a 640 px slide): the front edge of the rolled sheet, beyond which the new slide shows.
#[cfg(test)]
pub(crate) fn roll_front_edge(c: f32, r: f32, lead: f32) -> f32 {
    let steps = 1024;
    let longest = 3.2 * std::f32::consts::PI * r + lead;
    let reach = (0..=steps).map(|i| roll_profile(longest * i as f32 / steps as f32, r, lead).0).fold(f32::MIN, f32::max);
    c + reach
}

/// The sheet of the old slide rolled as `roll_point_led` says, as one mesh over the new slide (the first card): the flat part, the part that curls and rises, the part past the top and the
/// back over the roll. Its brightness is at the vertices, from their normals (`turn3d_shade::facing_shade`: a part turned from the viewer is darker by `1 - ROLL_DARK (1 - |n_z|)`), and the
/// renderers interpolate it across each triangle (Gouraud), so it varies smoothly over the sheet, the front and the back alike. `mirror` for the roll in the mirror image of the picture.
// limit-ok: the vertex counts are constants of the transition (and the rows follow the slide's shape, held to 1/56 .. 56 by `slide_aspect`)
pub(crate) fn rolled_sheet(c: f32, r: f32, lead: f32, theta: f32, mirror: bool, w: f32, h: f32) -> Vec<Card> {
    const NX: usize = 96;
    let k = w / 640.0;
    let hh = h / k;
    let ny = ((NX as f32 * slide_aspect(w, h)).round() as usize).max(2);
    let model_u = |u: f32| if mirror { 640.0 - u } else { u };
    let (gx, gy) = (NX + 1, ny + 1);
    let mut vertices = Vec::with_capacity(gx * gy);
    for j in 0..gy {
        for i in 0..gx {
            let (u, v) = (640.0 * i as f32 / NX as f32, hh * j as f32 / ny as f32);
            let ([x, y, z], _) = roll_point_led(c, r, lead, theta, model_u(u), v);
            let x = if mirror { 640.0 - x } else { x };
            vertices.push(MeshVertex::new([(x - 320.0) * k, (y - hh / 2.0) * k, z * k], [u / 640.0, v / hh]));
        }
    }
    let id = |i: usize, j: usize| (j * gx + i) as u32;
    let mut indices: Vec<u32> = Vec::with_capacity(NX * ny * 6);
    for j in 0..ny {
        for i in 0..NX {
            let (tl, tr, bl, br) = (id(i, j), id(i + 1, j), id(i, j + 1), id(i + 1, j + 1));
            indices.extend([tl, tr, bl, tr, br, bl]);
        }
    }
    let normals = super::turn3d_shade::vertex_normals(&vertices, &indices);
    for (vertex, normal) in vertices.iter_mut().zip(normals) {
        vertex.shade = super::turn3d_shade::facing_shade(normal, ROLL_DARK);
    }
    vec![
        pose_card(Face::New, [0.0; 6], 1.0, w, h),
        Card {
            face: Face::Old,
            transform: Transform3D::perspective(ROLL_FOCAL * w).then(Transform3D::translate(w / 2.0, h / 2.0, 0.0)),
            cull_back: false,
            shade: 1.0,
            mesh: Some(Mesh { vertices: vertices.into(), indices: indices.into() }),
            white: 0.0,
            opacity: 1.0,
        },
    ]
}

/// ピールオフ (`peelOff`): the old slide is peeled off by a roll along a slanted line that goes across the slide. The rows of `PEEL_OFF` are
/// (video frame, the roll's place `c`, its radius `r`), the direction `PEEL_OFF_THETA` is the same throughout (fitted per frame;
/// the angle came out 2.35 to 2.43 when free).
pub(crate) fn peel_off(motion: (f64, f64), t: f32, w: f32, h: f32) -> Vec<Card> {
    use super::turn3d_tracks::{PEEL_OFF_LEAD, PEEL_OFF_THETA};
    let mirror = motion.0 < 0.0;
    let frame = 12.0 + t.clamp(0.0, 1.0) * 60.0;
    match peel_off_roll(frame) {
        Some((c, r)) => rolled_sheet(c, r, PEEL_OFF_LEAD * r, PEEL_OFF_THETA, mirror, w, h),
        None => vec![pose_card(Face::New, [0.0; 6], 1.0, w, h)],
    }
}

/// The roll of `peelOff` at the video frame `frame`: its line's place `c` and its radius `r` (`PEEL_OFF`, linearly between the rows; before the first row the slide
/// is about to be peeled), `None` once the new slide shows alone.
pub(crate) fn peel_off_roll(frame: f32) -> Option<(f32, f32)> {
    use super::turn3d_tracks::PEEL_OFF;
    let (first, last) = (PEEL_OFF[0], PEEL_OFF[PEEL_OFF.len() - 1]);
    if frame < first.0 {
        return Some((2000.0, 30.0));
    }
    if frame > last.0 {
        return None;
    }
    let i = PEEL_OFF.windows(2).position(|p| frame <= p[1].0).unwrap_or(PEEL_OFF.len() - 2);
    let (a, b) = (PEEL_OFF[i], PEEL_OFF[i + 1]);
    let u = if b.0 > a.0 { ((frame - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 0.0 };
    Some((a.1 + (b.1 - a.1) * u, a.2 + (b.2 - a.2) * u))
}

/// The row of a table of (video frame, numbers) at `frame`, linearly between the rows (the first or last row outside them).
pub(crate) fn row_at<const N: usize>(table: &[(f32, [f32; N])], frame: f32) -> [f32; N] {
    let (first, last) = (table[0], table[table.len() - 1]);
    if frame <= first.0 {
        return first.1;
    }
    if frame >= last.0 {
        return last.1;
    }
    let i = table.windows(2).position(|p| frame <= p[1].0).unwrap_or(table.len() - 2);
    let (a, b) = (table[i], table[i + 1]);
    let u = if b.0 > a.0 { ((frame - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 0.0 };
    let mut out = [0.0; N];
    for (k, o) in out.iter_mut().enumerate() {
        *o = a.1[k] + (b.1[k] - a.1[k]) * u;
    }
    out
}

/// A half of a slide (`left`, or the right) as a flat sheet of the face `face`, at rest in the slide's plane.
fn half_sheet(face: Face, left: bool, w: f32, h: f32) -> Card {
    let (x0, x1) = if left { (0.0, 0.5) } else { (0.5, 1.0) };
    let vertices = vec![
        MeshVertex::new([(x0 - 0.5) * w, -h / 2.0, 0.0], [x0, 0.0]),
        MeshVertex::new([(x1 - 0.5) * w, -h / 2.0, 0.0], [x1, 0.0]),
        MeshVertex::new([(x0 - 0.5) * w, h / 2.0, 0.0], [x0, 1.0]),
        MeshVertex::new([(x1 - 0.5) * w, h / 2.0, 0.0], [x1, 1.0]),
    ];
    Card {
        face,
        transform: Transform3D::perspective(ROLL_FOCAL * w).then(Transform3D::translate(w / 2.0, h / 2.0, 0.0)),
        cull_back: false,
        shade: 1.0,
        mesh: Some(Mesh { vertices: vertices.into(), indices: std::borrow::Cow::Borrowed(QUAD_INDICES) }),
        white: 0.0,
        opacity: 1.0,
    }
}

/// ページめくり（両側） (`pageCurlDouble`): the old slide's right half is a leaf of a book hinged at the slide's vertical middle. It lifts, bends
/// and turns over to the left, its front the old slide's right half and its back the new slide's left half, and lands on the left half; the
/// new slide's right half shows where it was. The leaf's shape is the angle of its tangent in the plane of the turn (0 pointing right, pi
/// pointing left, up toward the viewer) at five points along it, `PAGE_CURL_DOUBLE` rows (frame, angles at 0, 80, 160, 240 and 320 px
/// of the leaf's length in px of a 640 px slide). Fitted per frame by minimising the blurred squared difference of the picture of this
/// model (camera 1000 px) to the video's frame (see `turn3d_tracks`). The table is the left option's (the file without `invX`); the other is
/// its mirror.
pub(crate) fn page_curl_double(motion: (f64, f64), t: f32, w: f32, h: f32) -> Vec<Card> {
    use super::turn3d_tracks::PAGE_CURL_DOUBLE;
    let mirror = motion.0 > 0.0;
    let frame = 12.0 + t.clamp(0.0, 1.0) * 60.0;
    if frame >= PAGE_CURL_DOUBLE[PAGE_CURL_DOUBLE.len() - 1].0 {
        return vec![pose_card(Face::New, [0.0; 6], 1.0, w, h)];
    }
    let angles = row_at(PAGE_CURL_DOUBLE, frame);
    let k = w / 640.0;
    let hh = h / k;
    const COLUMNS: usize = 64;
    let ds = 320.0 / COLUMNS as f32;
    let angle_at = |s: f32| {
        let x = (s / 80.0).clamp(0.0, 3.999);
        let i = x as usize;
        angles[i] + (angles[i + 1] - angles[i]) * (x - i as f32)
    };
    let mut points = Vec::with_capacity(COLUMNS + 1);
    let (mut x, mut z) = (320.0_f32, 0.0_f32);
    points.push((x, z));
    let mut faces_front = Vec::with_capacity(COLUMNS);
    for j in 0..COLUMNS {
        let a = angle_at((j as f32 + 0.5) * ds);
        x += a.cos() * ds;
        z += a.sin() * ds;
        points.push((x, z));
        faces_front.push(a.cos() > 0.0);
    }
    // The picture's own coordinates: the mirror image has the leaf on the other side.
    let place = |mx: f32| if mirror { 640.0 - mx } else { mx };
    let transform = Transform3D::perspective(ROLL_FOCAL * w).then(Transform3D::translate(w / 2.0, h / 2.0, 0.0));
    // The leaf is cut into its columns, each a card of its own (its front the old slide's picture, its back the new slide's), and all are
    // drawn far to near by their depth (the camera is on the side of +z), with the slide's flat halves (depth 0): a leaf that bends over
    // itself would otherwise show its back through its front, as one list of triangles drawn front list first does.
    // The flat halves are the book's pages and the leaf is over them whatever its depth: a leaf lying nearly flat has columns a little below depth 0 (a tangent
    // past pi: the rows at frames 50 to 62), which sorted them behind the old slide's left half and let the old slide show over the leaf in the last frames
    // (the green and yellow band, the half-black circle: #88 41).
    let mut drawn: Vec<(f32, Card)> = vec![(f32::MIN, half_sheet(Face::Old, !mirror, w, h)), (f32::MIN, half_sheet(Face::New, mirror, w, h))];
    for (j, &is_front) in faces_front.iter().enumerate() {
        let ((x0, z0), (x1, z1)) = (points[j], points[j + 1]);
        let (s0, s1) = (j as f32 * ds, (j + 1) as f32 * ds);
        let source = |s: f32| if is_front { place(320.0 + s) / 640.0 } else { place(320.0 - s) / 640.0 };
        let mut vertices = Vec::with_capacity(4);
        for (px, pz, s) in [(x0, z0, s0), (x1, z1, s1)] {
            for v in [0.0_f32, 1.0] {
                vertices.push(MeshVertex::new([(place(px) - 320.0) * k, (v * hh - hh / 2.0) * k, pz * k], [source(s), v]));
            }
        }
        // The vertices are (left top, left bottom, right top, right bottom).
        let face = if is_front { Face::Old } else { Face::New };
        // The column's slope (the tangent's angle `a` in the plane of the turn): a column facing the viewer is as bright as the flat page, one rising edge-on is `PAGE_CURL_DARK` darker.
        let shade = surface_shade(((x1 - x0).powi(2) + (z1 - z0).powi(2)).sqrt().max(1e-6), x1 - x0);
        drawn.push(((z0 + z1) / 2.0, Card { face, transform, cull_back: false, shade, mesh: Some(Mesh { vertices: vertices.into(), indices: vec![0u32, 2, 1, 2, 3, 1].into() }), white: 0.0, opacity: 1.0 }));
    }
    drawn.sort_by(|p, q| p.0.total_cmp(&q.0));
    drawn.into_iter().map(|(_, c)| c).collect()
}

/// A 3 x 3 rotation (the turns about x, y, z applied in the order y, x, z, as `Pose` documents).
fn euler(rx: f32, ry: f32, rz: f32) -> [[f32; 3]; 3] {
    let (cx, sx, cy, sy, cz, sz) = (rx.cos(), rx.sin(), ry.cos(), ry.sin(), rz.cos(), rz.sin());
    let rxm = [[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]];
    let rym = [[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]];
    let rzm = [[cz, -sz, 0.0], [sz, cz, 0.0], [0.0, 0.0, 1.0]];
    let mul = |a: [[f32; 3]; 3], b: [[f32; 3]; 3]| {
        let mut m = [[0.0_f32; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
            }
        }
        m
    };
    mul(rzm, mul(rxm, rym))
}

fn apply(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

/// 紙飛行機 (`airplane`): the old slide is cut along two creases from the middle of its top edge A to the bottom edge at B and C (`AIRPLANE_CREASE`
/// px from the corners of a 640 px slide) into a middle triangle ABC and two wings. The wings slide out sideways, flat, and leave the
/// picture; the triangle, bent along its middle line (A to the middle M of the bottom edge) into the plane's two faces, moves and turns as
/// a rigid body (the folded wings' white edges are not drawn) and flies off to the upper right. `AIRPLANE` rows give the pose per video
/// frame (see `turn3d_tracks`); the table is the file without `invX`, the other is its mirror image. The new slide lies behind. The
/// paper's back is white, and a face's brightness is `1 - 0.4 (1 - |n_z|)`.
pub(crate) fn airplane(motion: (f64, f64), t: f32, w: f32, h: f32) -> Vec<Card> {
    use super::turn3d_tracks::AIRPLANE;
    let mirror = motion.0 > 0.0;
    let frame = 12.0 + t.clamp(0.0, 1.0) * 60.0;
    let mut cards = vec![pose_card(Face::New, [0.0; 6], 1.0, w, h)];
    if frame >= AIRPLANE[AIRPLANE.len() - 1].0 {
        return cards;
    }
    let [tx, ty, tz, rx, ry, rz, phi, side] = row_at(AIRPLANE, frame);
    let k = w / 640.0;
    let hh = h / k;
    let (a, b, c, m) = ([320.0_f32, 0.0, 0.0], [AIRPLANE_CREASE, hh, 0.0], [640.0 - AIRPLANE_CREASE, hh, 0.0], [320.0_f32, hh, 0.0]);
    let (tl, tr, bl, br) = ([0.0_f32, 0.0, 0.0], [640.0_f32, 0.0, 0.0], [0.0_f32, hh, 0.0], [640.0_f32, hh, 0.0]);
    let rotation = euler(rx, ry, rz);
    let center = [320.0_f32, hh / 2.0, 0.0];
    // Rotation about the middle line (the vertical line through A and M) by `angle`.
    let fold = |v: [f32; 3], angle: f32| {
        let (s, co) = (angle.sin(), angle.cos());
        let (x, z) = (v[0] - 320.0, v[2]);
        [320.0 + co * x + s * z, v[1], -s * x + co * z]
    };
    let put = |v: [f32; 3]| {
        let r = apply(&rotation, [v[0] - center[0], v[1] - center[1], v[2] - center[2]]);
        [r[0] + center[0] + tx, r[1] + center[1] + ty, r[2] + center[2] + tz]
    };
    // (the corners at rest, the way each is placed)
    let mut faces: Vec<([[f32; 3]; 3], [[f32; 3]; 3])> = Vec::new();
    let slid = |v: [f32; 3], d: f32| [v[0] + d, v[1], v[2]];
    if side < 600.0 {
        for tri in [[tl, a, b], [tl, b, bl]] {
            faces.push((tri, tri.map(|v| slid(v, -side))));
        }
        for tri in [[a, tr, c], [tr, br, c]] {
            faces.push((tri, tri.map(|v| slid(v, side))));
        }
    }
    faces.push(([a, b, m], [a, b, m].map(|v| put(fold(v, phi / 2.0)))));
    faces.push(([a, m, c], [a, m, c].map(|v| put(fold(v, -phi / 2.0)))));
    const FOCAL: f32 = 1000.0;
    let transform = Transform3D::perspective(ROLL_FOCAL * w).then(Transform3D::translate(w / 2.0, h / 2.0, 0.0));
    // Far to near.
    let mut drawn: Vec<(f32, Card)> = Vec::new();
    for (rest, placed) in faces {
        let screen = |v: [f32; 3]| {
            let s = FOCAL / (FOCAL - v[2]);
            [(v[0] - 320.0) * s, (v[1] - hh / 2.0) * s]
        };
        if placed.iter().any(|v| v[2] > FOCAL - 40.0) {
            continue;
        }
        let area = |p: [[f32; 2]; 3]| (p[1][1] - p[2][1]) * (p[0][0] - p[2][0]) + (p[2][0] - p[1][0]) * (p[0][1] - p[2][1]);
        let rest_area = area(rest.map(|v| [v[0], v[1]]));
        let placed_area = area(placed.map(screen));
        let front = rest_area * placed_area > 0.0;
        let normal = {
            let (u, v) = ([placed[1][0] - placed[0][0], placed[1][1] - placed[0][1], placed[1][2] - placed[0][2]], [placed[2][0] - placed[0][0], placed[2][1] - placed[0][1], placed[2][2] - placed[0][2]]);
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            n[2].abs() / (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6)
        };
        let vertices: Vec<MeshVertex> = rest
            .iter()
            .zip(placed.iter())
            .map(|(r, p)| {
                let place = |x: f32| if mirror { 640.0 - x } else { x };
                MeshVertex::new([(place(p[0]) - 320.0) * k, (p[1] - hh / 2.0) * k, p[2] * k], [place(r[0]) / 640.0, r[1] / hh])
            })
            .collect();
        let depth = placed.iter().map(|v| v[2]).sum::<f32>() / 3.0;
        drawn.push((
            depth,
            Card {
                face: Face::Old,
                transform,
                cull_back: false,
                shade: 1.0 - AIRPLANE_SHADE * (1.0 - normal),
                mesh: Some(Mesh { vertices: vertices.into(), indices: std::borrow::Cow::Borrowed(TRI_INDICES) }),
                white: if front { 0.0 } else { 1.0 },
                opacity: 1.0,
            },
        ));
    }
    drawn.sort_by(|p, q| p.0.total_cmp(&q.0));
    cards.extend(drawn.into_iter().map(|(_, c)| c));
    cards
}

/// 折り紙 (`origami`): the old slide folds into a paper crane that flies off to the upper right. The slide is cut into the crane's faces
/// (`CRANE`, from PowerPoint's video): each corner goes from its place on the slide to its place on the crane by `lam` (a straight line), the
/// crane being turned, scaled and moved by an affine map (`ORIGAMI_POSE`, fitted per video frame); the paper's back faces show the old slide too (not white: K0071 W3), each face as bright as it is in PowerPoint's crane (`CRANE_SHADE`). Seen from
/// the front, without perspective. Linear in time; the table is the file without `invX`, the other is its mirror image (the texture too).
// limit-ok: the vertex counts are constants of the transition (and the rows follow the slide's shape, held to 1/56 .. 56 by `slide_aspect`)
pub(crate) fn origami(motion: (f64, f64), t: f32, w: f32, h: f32) -> Vec<Card> {
    use super::turn3d_tracks::{CRANE, ORIGAMI_POSE};
    let mirror = motion.0 > 0.0;
    let frame = 12.0 + t.clamp(0.0, 1.0) * 60.0;
    let mut cards = vec![pose_card(Face::New, [0.0; 6], 1.0, w, h)];
    if frame >= ORIGAMI_POSE[ORIGAMI_POSE.len() - 1].0 {
        return cards;
    }
    // Before the first row the slide is whole and flat.
    if frame < ORIGAMI_POSE[0].0 {
        cards.push(pose_card(Face::Old, [0.0; 6], 1.0, w, h));
        return cards;
    }
    let [lam, scale, turn, shift_x, shift_y, shear, stretch] = row_at(ORIGAMI_POSE, frame);
    let k = w / 640.0;
    let hh = h / k;
    let ky = hh / 360.0;
    let (cos, sin) = (turn.cos(), turn.sin());
    // A point of the 640 x 360 picture of the model, as the affine map of the crane puts it (in px of a 640 px slide).
    let place = |x: f32, y: f32| -> (f32, f32) {
        let (px, py) = (x - 320.0, y - 180.0);
        let (px, py) = (px + shear * py, stretch * py);
        (320.0 + scale * (cos * px - sin * py) + shift_x, 180.0 + scale * (sin * px + cos * py) + shift_y)
    };
    let transform = Transform3D::perspective(ROLL_FOCAL * w).then(Transform3D::translate(w / 2.0, h / 2.0, 0.0));
    let flip = |x: f32| if mirror { 640.0 - x } else { x };
    // The colour faces first, the white backs over them.
    for white in [false, true] {
        for (n, face) in CRANE.iter().enumerate().filter(|(_, f)| (f.color == 4) == white) {
            if white && lam < 0.3 {
                continue;
            }
            let count = face.poly.len() as f32;
            let (cx, cy) = (face.poly.iter().map(|p| p[0]).sum::<f32>() / count, face.poly.iter().map(|p| p[1]).sum::<f32>() / count);
            let (bx0, bx1) = face.poly.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
            let (by0, by1) = face.poly.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p[1]), a.1.max(p[1])));
            let mut vertices = Vec::with_capacity(face.poly.len());
            for p in face.poly {
                let (bird_x, bird_y) = (p[0], p[1]);
                let (flat_x, flat_y, u, v) = if white {
                    // A back grows from its middle; it shows the old slide (the paper's two sides are one picture: the back of the crane in PowerPoint's video of a red slide is red, not
                    // white), the part of it that lies where the back lies on the crane.
                    (cx + lam * (bird_x - cx), cy + lam * (bird_y - cy), (bird_x / 640.0).clamp(0.0, 1.0), (bird_y / 360.0).clamp(0.0, 1.0))
                } else {
                    let [u0, v0, u1, v1] = face.rect;
                    let u = u0 + (p[0] - bx0) / (bx1 - bx0).max(1e-6) * (u1 - u0);
                    let v = v0 + (p[1] - by0) / (by1 - by0).max(1e-6) * (v1 - v0);
                    (u * 640.0 * (1.0 - lam) + bird_x * lam, v * 360.0 * (1.0 - lam) + bird_y * lam, u, v)
                };
                let (x, y) = place(flat_x, flat_y);
                let u = if mirror { 1.0 - u } else { u };
                vertices.push(MeshVertex::new([(flip(x) - 320.0) * k, (y * ky - hh / 2.0) * k, 0.01 * n as f32], [u, v]));
            }
            let indices: Vec<u32> = face.tris.iter().flat_map(|t| t.iter().map(|&i| i as u32)).collect();
            cards.push(Card {
                face: Face::Old,
                transform,
                cull_back: false,
                // As bright as that face of the crane is (`CRANE_SHADE`) by how far the folding went: the flat slide is whole bright.
                shade: 1.0 - (1.0 - CRANE_SHADE[n.min(CRANE_SHADE.len() - 1)]) * lam.clamp(0.0, 1.0),
                mesh: Some(Mesh { vertices: vertices.into(), indices: indices.into() }),
                white: 0.0,
                opacity: 1.0,
            });
        }
    }
    cards
}

/// The brightness of each face of `CRANE` once the crane is folded, as a share of the flat slide's (measured values, an exception of `measuredConstantsRule.md`: 3D transitions): the median of the
/// red channel of the pixels inside each face's outline (a 3 px grid of the outline in the 640 x 360 picture, read from the 1280 x 720 frame) in the frame of the folded crane, t = 7.66 s (frame 232
/// at 1000/33 a second) of `w3_origami.mp4` (PowerPoint for Windows 16.0.20625, a red slide over a blue one): 218, 215, 211, 216, 208, 205 of 255 for the six faces of the slide's own colours (452, 610, 41, 1711,
/// 754 and 243 pixels; each face's own spread 142 to 231 at the most), and 219, 214, 211 for the three backs (540, 662 and 30 pixels). The share is the median over 255, so the fit's error is
/// the faces' own spread, 12 of 255 inside a face (0.05) and 0.01 to 0.03 between the faces. The folding's brightness between the flat slide (1) and the folded crane follows `lam` (the share of
/// the folding): ibisOffice's crane has 0.21 of the picture shaded red at the most, PowerPoint's 0.23 (0.37 at the first frames of the folding, where the faces tilt: not drawn).
const CRANE_SHADE: [f32; 9] = [0.855, 0.843, 0.827, 0.847, 0.816, 0.804, 0.859, 0.839, 0.827];

/// 紙飛行機's creases end at x = 80 and 560 on the bottom edge of a 640 px slide (measured on the video's first frames of the motion: the line
/// from the top edge's middle slopes 0.69 px across per px down, 0.125 of the width in).
const AIRPLANE_CREASE: f32 = 80.0;
/// How much darker a face turned edge-on is than one facing the viewer (0.2, 0.4 and 0.5 gave 0.0102, 0.0096 and 0.0098 over frames 3524 to 3562).
const AIRPLANE_SHADE: f32 = 0.4;

/// カーテン (`curtains`): see `turn3d_cloth`.
pub(crate) fn curtains(t: f32, w: f32, h: f32) -> Vec<Card> {
    crate::turn3d_cloth::curtains(t, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corner(card: &Card, x: f32, y: f32) -> Option<(f32, f32)> {
        card.transform.project(x, y, 0.0)
    }

    #[test]
    fn at_rest_the_old_slide_is_where_it_is_and_the_new_one_is_at_the_side() {
        let [old, new] = cube((-1.0, 0.0), 0.0, 640.0, 360.0);
        let p = corner(&old, 100.0, 50.0).unwrap();
        assert!((p.0 - 100.0).abs() < 0.01 && (p.1 - 50.0).abs() < 0.01, "{p:?}");
        // The new slide to the right, turned a quarter: its left edge at the old one's right edge.
        let left_edge = corner(&new, 0.0, 180.0).unwrap();
        assert!((left_edge.0 - 640.0).abs() < 0.5, "{left_edge:?}");
        let [old, new] = cube((-1.0, 0.0), 1.0, 640.0, 360.0);
        let p = corner(&new, 100.0, 50.0).unwrap();
        assert!((p.0 - 100.0).abs() < 0.01 && (p.1 - 50.0).abs() < 0.01, "{p:?}");
        let right_edge = corner(&old, 640.0, 180.0).unwrap();
        assert!(right_edge.0.abs() < 0.5, "{right_edge:?}");
    }


    /// #88 ピールオフ (peelOff): the front edge of the roll, `c + r` (beyond it the new slide shows), only ever moves on (the edge between the rolled page and the next did not shake
    /// over the last frames), and follows the edge that PowerPoint's video shows at every second frame (the line along the roll's direction that leaves the share of the slide's area that
    /// the video's frame has shown as the new slide: `target/k88p`, from `audit-trans-3d-16x9-dur2000-720p-30fps.mp4`, slide 41; the values are of 2026-11-29).
    #[test]
    fn the_front_edge_of_the_peeled_roll_moves_on_and_never_back() {
        let edge = |frame: f32| peel_off_roll(frame).map(|(c, r)| roll_front_edge(c, r, crate::turn3d_tracks::PEEL_OFF_LEAD * r));
        let mut last = f32::MAX;
        let mut frame = 12.0_f32;
        while frame <= 60.0 {
            if let Some(b) = edge(frame) {
                assert!(b <= last + 0.01, "the edge goes back at the frame {frame}: {b} after {last}");
                last = b;
            }
            frame += 0.25;
        }
        assert!(edge(60.5).is_none(), "the new slide shows alone after the last row");
    }

    /// #88 ピールオフ: the lead before the roll (the sheet curls: its curvature grows from 0 to `1 / r`): the profile has no kink where the lead ends (the heading is continuous), is flat before it begins, and with the lead 0 is the cylinder from
    /// the line itself.
    #[test]
    fn the_lead_of_the_roll_curls_the_sheet_without_a_kink() {
        let (r, lead) = (60.0_f32, 36.0_f32);
        let (before, _, _) = (roll_profile(-5.0, r, lead), 0, 0);
        assert_eq!(before, (-5.0, 0.0, 0.0), "flat before it begins");
        let end = lead;
        let (x1, z1, phi1) = roll_profile(end - 0.01, r, lead);
        let (x2, z2, phi2) = roll_profile(end + 0.01, r, lead);
        assert!((x2 - x1 - 0.02).abs() < 0.01 && (z2 - z1).abs() < 0.02, "no step where the lead ends: {x1} {z1} to {x2} {z2}");
        assert!((phi2 - phi1 - 0.02 / r).abs() < 1e-3, "the heading goes on at the curvature 1 / r: {phi1} to {phi2}");
        assert!((phi1 - lead / (2.0 * r)).abs() < 1e-3, "the heading at the end of the lead is lead / 2 r: {phi1}");
        let (x, z, _) = roll_profile(std::f32::consts::FRAC_PI_2 * r, r, 0.0);
        assert!((x - r).abs() < 1e-3 && (z - r).abs() < 1e-3, "a lead of 0 is the cylinder: {x} {z}");
        let rise = |lead: f32| roll_profile(lead + std::f32::consts::FRAC_PI_2 * r, r, lead).1;
        assert!(rise(36.0) > rise(0.0) - 1.0, "the sheet is at least as high a quarter turn after the lead");
    }

    /// #88 スイッチ (switch): the new slide comes out from behind the old one flat: its top edge stays level (it does not turn: the slant of its top edge stays under 0.2 radians, the perspective of the turn about y being 0.1), and its four corners
    /// do not jump from one sample to the next (the video: the new slide's edges stay level, `switch/r`, slide 8 of `audit-trans-3d-16x9-dur2000-720p-30fps.mp4`; ibisOffice's turned by up
    /// to 1.2 radians as it came out, 2026-11-29). Both options (the left one is the mirror).
    #[test]
    fn the_new_slide_of_the_switch_comes_out_flat_and_its_corners_do_not_jump() {
        for motion in [(1.0, 0.0), (-1.0, 0.0)] {
            let mut last: Option<[(f32, f32); 4]> = None;
            let mut frame = 12.0_f32;
            while frame <= 72.0 {
                let t = (frame - 12.0) / 60.0;
                let cards = rigid(Rigid::Switch, motion, t, 640.0, 360.0);
                if let Some(new) = cards.iter().find(|c| c.face == Face::New) {
                    let corners = [(0.0, 0.0), (640.0, 0.0), (640.0, 360.0), (0.0, 360.0)].map(|(x, y)| new.transform.project(x - 320.0, y - 180.0, 0.0).unwrap_or((f32::NAN, f32::NAN)));
                    let top = (corners[1].1 - corners[0].1).atan2(corners[1].0 - corners[0].0);
                    assert!(top.abs() < 0.2 || (top.abs() - std::f32::consts::PI).abs() < 0.2, "the new slide's top edge is tilted by {top} radians at the frame {frame} ({motion:?})");
                    if let Some(before) = last {
                        for (a, b) in before.iter().zip(&corners) {
                            let jump = (a.0 - b.0).hypot(a.1 - b.1);
                            assert!(jump < 30.0, "a corner of the new slide jumps by {jump} px to the frame {frame} ({motion:?})");
                        }
                    }
                    last = Some(corners);
                }
                frame += 0.5;
            }
        }
    }


    /// #88 コンベヤー: the ground goes from the old slide's background to the new one's, only ever towards it, following the grey PowerPoint's video shows (the share of the way at the frames
    /// 24, 36, 48 and 60 of the video's `conveyor/r` and `conveyor/l`: 0.09, 0.34, 0.65, 0.90).
    #[test]
    fn the_ground_of_the_conveyor_goes_from_the_old_background_to_the_new() {
        let at = |frame: f32| conveyor_ground_mix((frame - 12.0) / 60.0);
        assert!(at(12.0) < 0.001 && at(72.0) > 0.999);
        let mut last = 0.0;
        let mut frame = 12.0_f32;
        while frame <= 72.0 {
            assert!(at(frame) >= last - 1e-6, "the ground goes back at the frame {frame}");
            last = at(frame);
            frame += 0.25;
        }
        for (frame, video) in [(24.0, 0.091), (36.0, 0.340), (48.0, 0.654), (60.0, 0.903)] {
            assert!((at(frame) - video).abs() < 0.01, "the ground at the frame {frame}: {} against the video's {video}", at(frame));
        }
    }

    #[test]
    fn the_corner_of_the_cube_is_the_nearest_line_in_the_middle_of_the_turn() {
        let [old, new] = cube((-1.0, 0.0), 0.5, 640.0, 360.0);
        // The shared corner: the old slide's right edge, the new one's left edge, at the same place.
        let a = corner(&old, 640.0, 0.0).unwrap();
        let b = corner(&new, 0.0, 0.0).unwrap();
        assert!((a.0 - b.0).abs() < 0.5 && (a.1 - b.1).abs() < 0.5, "{a:?} {b:?}");
        // Nearer means taller on the screen: the edge at the corner is taller than at the far side of the old slide.
        let tall = |c: &Card, x: f32| corner(c, x, 360.0).unwrap().1 - corner(c, x, 0.0).unwrap().1;
        assert!(tall(&old, 640.0) > tall(&old, 0.0));
        assert!(tall(&new, 0.0) > tall(&new, 640.0));
        // The corner is in the middle of the picture.
        assert!((a.0 - 320.0).abs() < 5.0, "{a:?}");
    }

    #[test]
    fn the_cube_matches_a_measured_frame() {
        // PowerPoint's 立方体 (left) at the angle where the old red rectangle's right edge (slide x 300) reached the picture's
        // quarter: fitted frame 28 of 78, angle 0.51 rad; the same rectangle's left edge (slide x 20) was at x = 0.4 of 640 px.
        let [old, _] = cube_at((-1.0, 0.0), 0.51, 640.0, 360.0);
        let (l, r) = (corner(&old, 20.0, 20.0).unwrap(), corner(&old, 300.0, 20.0).unwrap());
        assert!(r.0 > l.0 && r.0 - l.0 < 280.0, "{l:?} {r:?}");
    }

    #[test]
    fn the_backdrop_of_rotate_and_orbit_goes_from_the_old_background_to_the_new_on_a_half_cosine() {
        for kind in [Prism::Rotate, Prism::Orbit] {
            assert!(kind.background_mix(0.0).unwrap() < 0.001);
            assert!((kind.background_mix(0.5).unwrap() - 0.5).abs() < 0.01);
            assert!(kind.background_mix(1.0).unwrap() > 0.999);
            let (a, b) = (kind.background_mix(0.3).unwrap(), kind.background_mix(0.7).unwrap());
            assert!(a < 0.5 && b > 0.5, "{a} {b}");
        }
        assert_eq!(Prism::Cube.background_mix(0.5), None);
        assert_eq!(Prism::Box.background_mix(0.5), None);
    }

    #[test]
    fn the_side_of_a_cube_seen_from_outside_is_not_drawn_before_it_turns_toward_the_camera() {
        // The projected quad's signed area: the face turned toward the camera has one sign; the cards cull the other (`cull_back`).
        let area = |c: &Card| {
            let pts: Vec<_> = [(0.0, 0.0), (640.0, 0.0), (640.0, 360.0), (0.0, 360.0)].iter().filter_map(|&(x, y)| c.transform.project(x, y, 0.0)).collect();
            (0..pts.len()).map(|i| pts[i].0 * pts[(i + 1) % pts.len()].1 - pts[(i + 1) % pts.len()].0 * pts[i].1).sum::<f32>()
        };
        for kind in [Prism::Cube, Prism::Rotate] {
            for motion in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                let front = area(&prism(kind, motion, 0.5, 640.0, 360.0)[0]);
                let [old, new] = prism(kind, motion, 0.02, 640.0, 360.0);
                assert!(old.cull_back && new.cull_back);
                assert!(area(&new) * front < 0.0, "{kind:?} {motion:?}: the side faces away at the start");
                let new_late = prism(kind, motion, 0.8, 640.0, 360.0)[1].clone();
                assert!(area(&new_late) * front > 0.0, "{kind:?} {motion:?}: the side faces the camera late");
            }
        }
    }

    #[test]
    fn the_box_has_its_corner_far_and_the_cube_near() {
        let tall = |c: &Card, x: f32| corner(c, x, 360.0).unwrap().1 - corner(c, x, 0.0).unwrap().1;
        let [old, _] = prism(Prism::Box, (-1.0, 0.0), 0.5, 640.0, 360.0);
        assert!(tall(&old, 640.0) < tall(&old, 0.0), "a box's corner is the farthest line");
        let [old, _] = prism(Prism::Cube, (-1.0, 0.0), 0.5, 640.0, 360.0);
        assert!(tall(&old, 640.0) > tall(&old, 0.0));
        // At rest each is the slide in its place.
        for kind in [Prism::Box, Prism::Orbit, Prism::Rotate] {
            let [old, _] = prism(kind, (-1.0, 0.0), 0.0, 640.0, 360.0);
            let p = corner(&old, 100.0, 50.0).unwrap();
            assert!((p.0 - 100.0).abs() < 0.01 && (p.1 - 50.0).abs() < 0.01, "{kind:?} {p:?}");
        }
    }

    #[test]
    fn conveyor_rests_at_both_ends_and_carries_both_cards_in_between() {
        let start = conveyor((-1.0, 0.0), 0.0, 640.0, 360.0);
        assert_eq!(start.len(), 1);
        assert_eq!(start[0].face, Face::Old);
        let p = start[0].transform.project(100.0, 50.0, 0.0).unwrap();
        assert!((p.0 - 100.0).abs() < 0.01 && (p.1 - 50.0).abs() < 0.01, "{p:?}");
        let end = conveyor((-1.0, 0.0), 1.0, 640.0, 360.0);
        assert_eq!(end.len(), 1);
        assert_eq!(end[0].face, Face::New);
        let middle = conveyor((-1.0, 0.0), 0.5, 640.0, 360.0);
        assert_eq!(middle.len(), 2);
        // The mirror: the old card goes to the right for the other option.
        let left = conveyor((-1.0, 0.0), 0.55, 640.0, 360.0)[0].transform.project(320.0, 180.0, 0.0).unwrap().0;
        let right = conveyor((1.0, 0.0), 0.55, 640.0, 360.0)[0].transform.project(320.0, 180.0, 0.0).unwrap().0;
        assert!(left < 320.0 && right > 320.0, "{left} {right}");
    }

    #[test]
    fn gallery_rests_at_both_ends_and_scrolls_the_strip() {
        let start = gallery((-1.0, 0.0), 0.0, 640.0, 360.0);
        let p = start[0].transform.project(100.0, 50.0, 0.0).unwrap();
        assert!((p.0 - 100.0).abs() < 8.0, "{p:?}");
        let end = gallery((-1.0, 0.0), 1.0, 640.0, 360.0);
        let q = end[1].transform.project(100.0, 50.0, 0.0).unwrap();
        assert!((q.0 - 100.0).abs() < 0.5 && (q.1 - 50.0).abs() < 0.5, "{q:?}");
        // In the middle the strip is backed off and turned: the old card is left of the middle, the new one right of it.
        // A gap apart (not side by side: the new card shows at the picture's edge before the middle).
        let mid = gallery((-1.0, 0.0), 0.5, 640.0, 360.0);
        let (old, new) = (mid[0].transform.project(640.0, 180.0, 0.0).unwrap().0, mid[1].transform.project(0.0, 180.0, 0.0).unwrap().0);
        assert!(new - old > 30.0 && new - old < 90.0, "{old} {new}");
        // The reflections are the strips after the two cards, each paler than the one above it.
        assert_eq!(mid.len(), 2 + 2 * GALLERY_REFLECTION_STRIPS);
        assert!(mid[2].opacity > mid[3].opacity && mid[2].opacity < 1.0 && mid[1 + GALLERY_REFLECTION_STRIPS].opacity > 0.0);
    }

    #[test]
    fn the_rigid_effects_rest_at_both_ends() {
        let at = |c: &Card, x: f32, y: f32| c.transform.project(x, y, 0.0).unwrap();
        for kind in [Rigid::Switch, Rigid::Ferris, Rigid::FallOver, Rigid::Wind, Rigid::Drape] {
            let start = rigid(kind, (1.0, 0.0), 0.0, 640.0, 360.0);
            let old = start.iter().find(|c| c.face == Face::Old).expect("the old card at the start");
            if kind == Rigid::Wind {
                // The cloth: a mesh whose corners are the slide's (`turn3d_wind`).
                assert!(old.mesh.is_some());
            } else {
                let p = at(old, 100.0, 50.0);
                assert!((p.0 - 100.0).abs() < 8.0 && (p.1 - 50.0).abs() < 4.0, "{kind:?} {p:?}");
            }
            let end = rigid(kind, (1.0, 0.0), 1.0, 640.0, 360.0);
            let new = end.iter().find(|c| c.face == Face::New).expect("the new card at the end");
            let q = at(new, 100.0, 50.0);
            assert!((q.0 - 100.0).abs() < 8.0 && (q.1 - 50.0).abs() < 4.0, "{kind:?} {q:?}");
        }
    }

    #[test]
    fn the_leaf_of_the_double_page_curl_is_drawn_over_the_flat_halves_in_every_frame() {
        let (w, h) = (640.0f32, 360.0f32);
        for motion in [(1.0, 0.0), (-1.0, 0.0)] {
            for k in 0..=60 {
                let cards = page_curl_double(motion, k as f32 / 60.0, w, h);
                if cards.len() > 1 {
                    // The first two are the flat halves (the old slide's, the new one's: each over half of the picture); the leaf's columns come after them.
                    assert!(cards[0].face == Face::Old && cards[1].face == Face::New && cards[..2].iter().all(|c| c.mesh.as_ref().is_some_and(|m| (m.vertices[1].position[0] - m.vertices[0].position[0] - w / 2.0).abs() < 0.01)), "{motion:?} frame {k}: the flat halves come first");
                    assert!(cards[2..].iter().all(|c| c.mesh.as_ref().is_some_and(|m| (m.vertices[2].position[0] - m.vertices[0].position[0]).abs() < w / 2.0 - 0.01)), "{motion:?} frame {k}: the leaf's columns are over the halves");
                }
            }
        }
        // After the last row only the new slide is there.
        let end = page_curl_double((1.0, 0.0), 1.0, w, h);
        assert!(end.iter().all(|c| c.face == Face::New));
    }

    #[test]
    fn the_cloth_of_the_wind_is_over_the_new_slide_in_every_frame() {
        let (w, h) = (640.0f32, 360.0f32);
        for motion in [(1.0, 0.0), (-1.0, 0.0)] {
            for k in 0..=60 {
                let cards = rigid(Rigid::Wind, motion, k as f32 / 60.0, w, h);
                // The new slide at rest is the first card and every card of the old slide's cloth is drawn after it: in front, to the last frame that has any cloth.
                assert!(cards.first().is_some_and(|c| c.face == Face::New), "{motion:?} frame {k}: the new slide first");
                assert!(cards[1..].iter().all(|c| c.face == Face::Old), "{motion:?} frame {k}: the cloth after it");
            }
        }
    }

    #[test]
    fn the_falling_slide_moves_smoothly_from_frame_to_frame() {
        // No frame (30 a second, a 2 s transition) puts the slide where its neighbours do not: each corner of the old slide is within 6 per cent of the width of
        // the middle of its neighbours' places (before, the rows 58 and 60 of the table put the corners through turns the slide never makes: 20 to 40 per cent).
        let (w, h) = (640.0, 360.0);
        for motion in [(1.0, 0.0), (-1.0, 0.0)] {
            for kind in [Rigid::FallOver] {
                let place = |k: usize, corner: (f32, f32)| {
                    let cards = rigid(kind, motion, k as f32 / 60.0, w, h);
                    cards.iter().find(|c| c.face == if kind == Rigid::Drape { Face::New } else { Face::Old }).and_then(|c| c.transform.project(corner.0, corner.1, 0.0))
                };
                for corner in [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)] {
                    // (After the frame 50 the slide is out of the picture but for the sliver PowerPoint keeps at the bottom: the sliver comes in at once.)
                    for k in 1..50 {
                        let (Some(a), Some(b), Some(c)) = (place(k - 1, corner), place(k, corner), place(k + 1, corner)) else { continue };
                        let off = ((b.0 - (a.0 + c.0) / 2.0).powi(2) + (b.1 - (a.1 + c.1) / 2.0).powi(2)).sqrt();
                        assert!(off < 0.06 * w, "{kind:?} {motion:?} corner {corner:?} at frame {k}: {off} px off the middle of {a:?} and {c:?} ({b:?})");
                    }
                }
            }
        }
    }

    #[test]
    fn the_left_option_is_the_mirror_of_the_right() {
        let mid = |m: (f64, f64)| rigid(Rigid::Switch, m, 0.5, 640.0, 360.0).iter().map(|c| c.transform.project(320.0, 180.0, 0.0).unwrap().0).collect::<Vec<_>>();
        let (r, l) = (mid((1.0, 0.0)), mid((-1.0, 0.0)));
        for (a, b) in r.iter().zip(&l) {
            assert!((a + b - 640.0).abs() < 0.5, "{a} {b}");
        }
    }

    /// K0071 P6: a column of the bent sheet that rises is darker than one that lies flat (`PAGE_CURL_DARK`), edge-on at the darkest.
    #[test]
    fn a_page_that_rises_is_darker_than_one_that_lies_flat() {
        assert!((surface_shade(10.0, 10.0) - 1.0).abs() < 1e-6, "flat");
        assert!((surface_shade(10.0, 0.0) - (1.0 - PAGE_CURL_DARK)).abs() < 1e-6, "edge-on");
        assert!(surface_shade(10.0, 7.0) > surface_shade(10.0, 3.0));
        let mid = page_curl_single((1.0, 0.0), 0.5, 640.0, 360.0);
        assert!(mid[1..].iter().any(|c| c.shade < 0.95), "the lifted part is shaded");
        assert!(mid[1..].iter().all(|c| c.shade >= 1.0 - PAGE_CURL_DARK - 1e-6 && c.shade <= 1.0), "every column is between the edge-on and the flat brightness");
        let double = page_curl_double((-1.0, 0.0), 0.4, 640.0, 360.0);
        assert!(double.iter().any(|c| c.shade < 0.9), "the leaf's bent columns are shaded");
    }

    #[test]
    fn the_page_curl_lifts_the_leading_edge_and_leaves() {
        let start = page_curl_single((1.0, 0.0), 0.0, 640.0, 360.0);
        assert!(start.len() >= 2 && start[0].mesh.is_none() && start[1..].iter().all(|c| c.mesh.is_some()), "the new slide under the old one, cut into columns");
        let mid = page_curl_single((1.0, 0.0), 0.5, 640.0, 360.0);
        let sheet = mid.iter().find(|c| c.mesh.is_some()).expect("the sheet");
        let mesh = sheet.mesh.as_ref().unwrap();
        let height = |v: &MeshVertex| v.position[2];
        assert!(mesh.vertices.iter().map(height).fold(0.0_f32, f32::max) > 50.0, "the edge is lifted");
        assert!(mesh.vertices[0].position[2] < 1.0, "the far edge stays on the table");
        let end = page_curl_single((1.0, 0.0), 1.0, 640.0, 360.0);
        assert!(end.iter().all(|c| c.mesh.is_none()), "the old slide is gone");
    }

    /// ページめくり（片面） is its own fitted sheet (`PAGE_CURL_SINGLE`), whatever the double leaf does: at the fitted frames the sheet's
    /// leading edge is where the table says (#88: 0.0032 / 0.0044 against PowerPoint's video; a change in `page_curl_double` must not move it).
    #[test]
    fn the_single_page_curl_follows_its_fitted_rows() {
        use crate::turn3d_tracks::PAGE_CURL_SINGLE;
        // (The rows' frames outside the mesh's, `turn3d_curl::frames`: inside them the old slide is the measured mesh.)
        let (mesh_first, mesh_last) = crate::turn3d_curl::frames();
        let fitted: Vec<_> = PAGE_CURL_SINGLE.iter().filter(|r| r.0 < mesh_first || r.0 > mesh_last).collect();
        for &&(frame, shift, lift, power) in &[fitted[2], fitted[fitted.len() / 2], fitted[fitted.len() - 3]] {
            let t = (frame - 12.0) / 60.0;
            let cards = page_curl_single((1.0, 0.0), t, 640.0, 360.0);
            assert!(cards.len() > 2 && cards[0].mesh.is_none() && cards[1..].iter().all(|c| c.mesh.is_some()), "the new slide under the sheet of the old one, cut into columns (frame {frame})");
            let v = &cards[1].mesh.as_ref().unwrap().vertices;
            // The sheet starts at the shift (x of the first column, the slide's centre at 320) and ends at the lift x 1 (u = 1).
            assert!((v[0].position[0] - (shift - 320.0)).abs() < 0.01, "frame {frame}: {:?}", v[0].position);
            assert!((v[v.len() - 1].position[2] - lift).abs() < 0.01 * lift.max(1.0), "frame {frame}: height {}", v[v.len() - 1].position[2]);
            assert!(power > 1.0);
            // The mirror image has the same sheet on the other side.
            let m = page_curl_single((-1.0, 0.0), t, 640.0, 360.0);
            let mv = &m[1].mesh.as_ref().unwrap().vertices;
            assert!((mv[0].position[0] + v[0].position[0]).abs() < 0.01);
        }
    }

    #[test]
    fn a_rolled_page_is_flat_before_the_roll_and_rises_round_it() {
        let (r, c) = (50.0_f32, 300.0_f32);
        // The roll's direction along x: the page beyond x = 300 is rolled.
        let (p, _) = roll_point(c, r, 0.0, 200.0, 40.0);
        assert_eq!(p, [200.0, 40.0, 0.0]);
        let (top, phi) = roll_point(c, r, 0.0, c + std::f32::consts::FRAC_PI_2 * r, 40.0);
        assert!((top[2] - r).abs() < 1e-3 && (top[0] - (c + r)).abs() < 1e-3 && (phi - std::f32::consts::FRAC_PI_2).abs() < 1e-5, "{top:?}");
        let (back, _) = roll_point(c, r, 0.0, c + std::f32::consts::PI * r + 30.0, 40.0);
        assert!((back[2] - 2.0 * r).abs() < 1e-3 && (back[0] - (c - 30.0)).abs() < 1e-3, "{back:?}");
    }

    #[test]
    fn the_rolled_sheet_is_one_mesh_over_the_new_slide_shaded_at_its_vertices() {
        let cards = rolled_sheet(200.0, 40.0, 0.0, 0.0, false, 640.0, 360.0);
        assert_eq!(cards.len(), 2, "the new slide, and the sheet as one mesh");
        assert_eq!(cards[0].face, Face::New);
        let mesh = cards[1].mesh.as_ref().unwrap();
        // Facing the viewer (the flat part, and the back flat over the roll) is shade 1; the rising part is darker, down to 1 - ROLL_DARK edge-on; the shades vary across the mesh with no
        // jump between neighbours (Gouraud: no flat band).
        let shades: Vec<f32> = mesh.vertices.iter().map(|v| v.shade).collect();
        assert!(shades.iter().all(|&s| (1.0 - ROLL_DARK - 0.02..=1.0).contains(&s)), "{:?}", (shades.iter().cloned().fold(f32::MAX, f32::min), shades.iter().cloned().fold(f32::MIN, f32::max)));
        assert!(shades.iter().cloned().fold(f32::MAX, f32::min) < 0.6, "the steepest part is dark");
        assert_eq!(mesh.vertices[0].shade, 1.0, "the flat part is as it is");
        let columns = 97;
        let worst = shades.chunks(columns).flat_map(|row| row.windows(2).map(|w| (w[1] - w[0]).abs())).fold(0.0_f32, f32::max);
        assert!(worst < 0.2, "neighbours do not jump: {worst}");
        // The flat part comes first in the mesh's rows: no vertex is lower than the sheet's own plane.
        assert!(mesh.vertices.iter().all(|v| v.position[2] >= -1e-3));
        // At rest (the roll beyond the slide) the sheet is all flat and as bright as it is.
        let rest = rolled_sheet(2000.0, 40.0, 0.0, 0.0, false, 640.0, 360.0);
        assert_eq!(rest.len(), 2);
        assert!(rest[1].mesh.as_ref().unwrap().vertices.iter().all(|v| v.shade == 1.0));
    }

    #[test]
    fn flip_shows_one_face_at_a_time() {
        for (q, old_front, new_front) in [(0.25, true, false), (0.75, false, true)] {
            let [old, new] = flip((-1.0, 0.0), q, 640.0, 360.0);
            let winding = |c: &Card| {
                let p0 = corner(c, 0.0, 0.0).unwrap();
                let p1 = corner(c, 640.0, 0.0).unwrap();
                let p2 = corner(c, 0.0, 360.0).unwrap();
                (p1.0 - p0.0) * (p2.1 - p0.1) - (p1.1 - p0.1) * (p2.0 - p0.0) > 0.0
            };
            assert_eq!(winding(&old), old_front, "old at {q}");
            assert_eq!(winding(&new), new_front, "new at {q}");
        }
    }

    #[test]
    fn faces_are_darker_the_more_they_turn() {
        let [a, b] = cube((-1.0, 0.0), 0.5, 640.0, 360.0);
        assert!((a.shade - b.shade).abs() < 1e-5 && a.shade <= 1.0 && a.shade > 0.7);
        let [edge_on, _] = cube_at((-1.0, 0.0), 1.55, 640.0, 360.0);
        assert!((edge_on.shade - 0.76).abs() < 0.01);
        let [at_rest, _] = cube((-1.0, 0.0), 0.0, 640.0, 360.0);
        assert!((at_rest.shade - 1.0).abs() < 1e-6);
    }

    #[test]
    fn the_ferris_background_goes_from_the_old_slides_to_the_new_slides_along_a_half_cosine() {
        let at = |t: f32| Rigid::Ferris.background_mix(t).unwrap();
        assert!(at(0.0).abs() < 1e-6 && (at(1.0) - 1.0).abs() < 1e-6 && (at(0.5) - 0.5).abs() < 1e-6);
        assert!((at(0.25) + at(0.75) - 1.0).abs() < 1e-6);
        assert!(Rigid::Switch.background_mix(0.5).is_none());
    }

    #[test]
    fn vertical_options_turn_about_the_horizontal_axis() {
        let [old, _] = cube((0.0, -1.0), 0.3, 640.0, 360.0);
        let (l, r) = (corner(&old, 0.0, 180.0).unwrap(), corner(&old, 640.0, 180.0).unwrap());
        assert!((l.1 - r.1).abs() < 1.0, "{l:?} {r:?}");
        let (t, b) = (corner(&old, 320.0, 0.0).unwrap(), corner(&old, 320.0, 360.0).unwrap());
        assert!((b.1 - t.1 - 360.0).abs() > 1.0, "{t:?} {b:?}");
    }

    #[test]
    fn curtains_gather_at_the_sides_and_leave_the_new_slide() {
        // The halves are the cards of their shade bands, the left half's first (the cloth's vertices are shared by the bands).
        let halves = |cards: &[Card]| -> (Vec<f32>, Vec<f32>) {
            let old: Vec<&Card> = cards.iter().filter(|c| c.face == Face::Old).collect();
            let half = old.len() / 2;
            let xs = |cs: &[&Card]| cs.iter().flat_map(|c| c.mesh.as_ref().unwrap().vertices.iter().map(|v| v.position[0] + 320.0)).collect::<Vec<f32>>();
            (xs(&old[..half]), xs(&old[half..]))
        };
        let start = curtains(0.0, 640.0, 360.0);
        assert_eq!(start[0].face, Face::New, "the new slide under the two halves");
        let (l, r) = halves(&start);
        assert!((l.iter().cloned().fold(f32::MIN, f32::max) - 320.0).abs() < 0.5 && (r.iter().cloned().fold(f32::MAX, f32::min) - 320.0).abs() < 0.5);
        assert_eq!(curtains(1.0, 640.0, 360.0).len(), 1, "gone at the end");
    }

    #[test]
    fn the_double_curl_turns_a_leaf_over_to_the_other_half() {
        let start = page_curl_double((-1.0, 0.0), 0.0, 640.0, 360.0);
        // The old slide's two halves are at rest and the leaf lies flat on the right half.
        assert!(start.iter().all(|c| c.mesh.as_ref().unwrap().vertices.iter().all(|v| v.position[2].abs() < 1e-3)), "flat at the start");
        let mid = page_curl_double((-1.0, 0.0), 0.45, 640.0, 360.0);
        let lift = mid.iter().flat_map(|c| c.mesh.as_ref().unwrap().vertices.iter()).map(|v| v.position[2]).fold(0.0_f32, f32::max);
        assert!(lift > 40.0, "the leaf is lifted: {lift}");
        // The mirror image has the leaf on the other side of the hinge (at 0.2 of the time it is still mostly on its own side).
        let mean_x = |m: (f64, f64)| {
            let cards = page_curl_double(m, 0.2, 640.0, 360.0);
            let xs: Vec<f32> = cards.iter().skip(2).flat_map(|c| c.mesh.as_ref().unwrap().vertices.iter()).map(|v| v.position[0]).collect();
            xs.iter().sum::<f32>() / xs.len() as f32
        };
        let (l, r) = (mean_x((-1.0, 0.0)), mean_x((1.0, 0.0)));
        assert!((l + r).abs() < 0.5 && l.abs() > 20.0, "{l} {r}");
        let end = page_curl_double((-1.0, 0.0), 1.0, 640.0, 360.0);
        assert_eq!(end.len(), 1);
        assert_eq!(end[0].face, Face::New);
    }

    #[test]
    fn the_airplane_slides_its_wings_out_and_folds_the_middle_into_a_plane() {
        // At the start the old slide is whole and flat (the new slide behind it, six faces: two wings and two halves of the middle).
        let start = airplane((-1.0, 0.0), 0.0, 640.0, 360.0);
        assert_eq!(start[0].face, Face::New);
        assert!(start[1..].iter().all(|c| c.face == Face::Old && c.white == 0.0), "the front of the paper");
        assert!(start[1..].iter().all(|c| c.mesh.as_ref().unwrap().vertices.iter().all(|v| v.position[2].abs() < 1e-3)), "flat");
        // The wings slide out: at 0.3 of the time the leftmost corner of the old slide is outside the picture; in the mirror the rightmost.
        let reach = |m: (f64, f64), sign: f32| {
            airplane(m, 0.3, 640.0, 360.0)[1..].iter().flat_map(|c| c.mesh.as_ref().unwrap().vertices.iter()).map(|v| v.position[0] * sign).fold(f32::MIN, f32::max)
        };
        assert!(reach((-1.0, 0.0), -1.0) > 320.0 + 40.0 && reach((1.0, 0.0), 1.0) > 320.0 + 40.0); // touch-size-ok: 3D geometry, not a finger
        // The plane is tilted (no longer flat), and its tilted faces are darker.
        let mid = airplane((-1.0, 0.0), 0.6, 640.0, 360.0);
        assert!(mid[1..].iter().any(|c| c.shade < 0.95));
        assert!(mid[1..].iter().flat_map(|c| c.mesh.as_ref().unwrap().vertices.iter()).any(|v| v.position[2].abs() > 5.0));
        let end = airplane((-1.0, 0.0), 1.0, 640.0, 360.0);
        assert_eq!(end.len(), 1);
    }

    #[test]
    fn the_origami_slide_folds_into_a_crane_of_faces_and_leaves() {
        // Flat and whole at the start; the crane's faces (the colour ones and the white backs) after the folding.
        let start = origami((-1.0, 0.0), 0.0, 640.0, 360.0);
        assert_eq!(start.len(), 2);
        let crane = origami((-1.0, 0.0), 0.3, 640.0, 360.0);
        assert!(crane.len() > 5, "{} cards", crane.len());
        assert!(crane[1..].iter().all(|c| c.white == 0.0), "the paper's back shows the old slide, not white (K0071 W3: PowerPoint's crane of a red slide has no white)");
        assert!(crane[1..].iter().all(|c| c.mesh.as_ref().is_some_and(|m| m.indices.len() % 3 == 0 && m.indices.iter().all(|&i| (i as usize) < m.vertices.len()))));
        // The mirror image is on the other side.
        let x_of = |m: (f64, f64)| {
            let cards = origami(m, 0.3, 640.0, 360.0);
            let xs: Vec<f32> = cards[1..].iter().flat_map(|c| c.mesh.as_ref().unwrap().vertices.iter()).map(|v| v.position[0]).collect();
            xs.iter().sum::<f32>() / xs.len() as f32
        };
        assert!((x_of((-1.0, 0.0)) + x_of((1.0, 0.0))).abs() < 0.5);
        assert_eq!(origami((-1.0, 0.0), 1.0, 640.0, 360.0).len(), 1, "gone at the end");
    }

    /// K0220 T09: `ORIGAMI_POSE` is strictly monotonic (no duplicate tail rows), still draws the crane
    /// up to row 67 (`t = 55/60`, matching PowerPoint 365's 88.0% visible span from row 14), and leaves
    /// only the new slide at row 68 (`t >= 56/60`) for both normal and `invX` mirror motion.
    #[test]
    fn k0220_t09_origami_pose_monotonic_and_tail_matches_powerpoint() {
        use super::super::turn3d_tracks::ORIGAMI_POSE;
        assert!(ORIGAMI_POSE.len() >= 50);
        for w in ORIGAMI_POSE.windows(2) {
            assert!(w[1].0 > w[0].0, "ORIGAMI_POSE frame numbers must be strictly increasing: {} then {}", w[0].0, w[1].0);
        }
        assert_eq!(ORIGAMI_POSE.first().map(|r| r.0), Some(14.0));
        assert_eq!(ORIGAMI_POSE.last().map(|r| r.0), Some(68.0));
        for motion in [(-1.0, 0.0), (1.0, 0.0)] {
            // Before row 14: flat old slide on top of new slide.
            assert_eq!(origami(motion, 0.0, 640.0, 360.0).len(), 2);
            // At row 67 (t = 55/60): crane tail still present.
            assert!(origami(motion, 55.0 / 60.0, 640.0, 360.0).len() > 1, "crane still visible at row 67 for motion {motion:?}");
            // At row 68 (t = 56/60) and t = 1.0: crane has left, only new slide remains.
            assert_eq!(origami(motion, 56.0 / 60.0, 640.0, 360.0).len(), 1, "crane gone at row 68 for motion {motion:?}");
            assert_eq!(origami(motion, 1.0, 640.0, 360.0).len(), 1);
        }
    }
}
