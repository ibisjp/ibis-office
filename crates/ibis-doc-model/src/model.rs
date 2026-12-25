// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The presentation document: slides, shapes and pictures.

use std::sync::Arc;

use crate::chart::Chart;
use crate::table::Table;
use crate::drawing::{Color, Fill, Geometry, Stroke};
use crate::geometry::{EMU_PER_INCH, Emu, EmuPoint, EmuRect, EmuSize};
use crate::text::{RunStyle, TextBody, TextStyle};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SlideId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ShapeId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MediaId(pub u64);

/// A slide layout of a presentation (see [`Layout`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LayoutId(pub u64);

/// A slide master of a presentation (see [`Master`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MasterId(pub u64);

/// A drawing guide (ガイド線: `p15:guide` of a `p15:sldGuideLst`). `pos` is in
/// 1/8 point from the top (horizontal) or the left (vertical) edge of the
/// slide, as the file has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlideGuide {
    pub id: u32,
    /// Horizontal line (`orient="horz"`); the default is vertical.
    pub horizontal: bool,
    pub pos: i32,
    pub color: Option<u32>,
    /// Drawn by the user (`userDrawn`).
    pub user_drawn: bool,
}

impl SlideGuide {
    /// EMU per unit of `pos` (1/8 point; 12700 EMU per point).
    pub const EMU_PER_UNIT: f64 = 12700.0 / 8.0;

    pub fn emu(&self) -> i64 {
        (self.pos as f64 * Self::EMU_PER_UNIT).round() as i64
    }

    /// The unit of `pos` nearest to `emu`.
    pub fn pos_from_emu(emu: i64) -> i32 {
        (emu as f64 / Self::EMU_PER_UNIT).round() as i32
    }
}

/// A slide master (スライド マスター) the layouts follow: its name is the
/// theme's (`a:theme/@name`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Master {
    pub id: MasterId,
    pub name: String,
    /// The master this one was copied from, not yet saved (a writer makes its
    /// parts as copies of the original's, with its layouts); `None` for a
    /// master of a file.
    pub copy_of: Option<MasterId>,
}

/// A slide layout: what a new slide made from it looks like before
/// anything is put on it. Its placeholders are not shapes of the model
/// (an empty placeholder shows nothing); a writer makes them from the
/// layout's own file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub id: LayoutId,
    /// The layout's name, such as "タイトルとコンテンツ" (`p:cSld/@name`).
    pub name: String,
    /// The background of a slide made from it.
    pub background: Fill,
    /// The layout's and its master's own shapes, as a slide's
    /// [`Slide::backdrop`].
    pub backdrop: Vec<Shape>,
    /// The layout's placeholders, and its master's: where a slide's
    /// placeholder that takes its place from them goes.
    pub placeholders: Vec<LayoutPlaceholder>,
    pub master_placeholders: Vec<LayoutPlaceholder>,
    /// The layout this one was copied from, not yet saved (a writer makes
    /// its part as a copy of the original's); `None` for a layout of a file.
    pub copy_of: Option<LayoutId>,
    /// The master it follows (`None` for a layout brought in by a paste).
    pub master: Option<MasterId>,
    /// The layout's own guides (`p15:sldGuideLst` of the layout), and its master's:
    /// shown on the slides that follow it, not moved there.
    pub guides: Vec<SlideGuide>,
    pub master_guides: Vec<SlideGuide>,
}

/// Which placeholder a shape is (`p:nvPr/p:ph`): its type and index as
/// written (`None` when not written: a body, index 0).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PlaceholderRef {
    pub kind: Option<String>,
    pub index: Option<String>,
}

impl PlaceholderRef {
    /// The type as placeholders are matched: `ctrTitle` is a title, and
    /// no type, `obj` and `body` are a body.
    pub fn normalized(&self) -> &str {
        match self.kind.as_deref() {
            Some("ctrTitle") | Some("title") => "title",
            None | Some("obj") | Some("body") => "body",
            Some(other) => other,
        }
    }
}

/// A placeholder of a layout or master, and where it is (frame, rotation,
/// flips), if it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutPlaceholder {
    pub placeholder: PlaceholderRef,
    pub placement: Option<(EmuRect, i32, bool, bool)>,
    /// Its own prompt for slides (`p:ph/@hasCustomPrompt`: its text).
    pub prompt: Option<String>,
}

/// The prompt of an empty placeholder ([`Layout::prompt_for`]): the file's own words, or which of the usual ones. The usual ones' words are
/// the screen's (they are in the UI's language, #453): the model has no words of the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceholderPrompt<'a> {
    /// The layout's own prompt (`p:ph/@hasCustomPrompt`): the document's text, the same in every UI language.
    Own(&'a str),
    Title,
    Subtitle,
    Text,
}

/// A placeholder shape of a slide: which it is, and whether it has its own
/// place (else it takes its layout's, and a new layout moves it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlidePlaceholder {
    pub placeholder: PlaceholderRef,
    pub own_frame: bool,
}

impl Layout {
    /// The layout's placeholder a slide's placeholder `ph` follows: by
    /// index, then by type (a subtitle, picture, chart… falls back to a
    /// body), as PowerPoint matches them.
    fn matching<'a>(list: &'a [LayoutPlaceholder], ph: &PlaceholderRef, by_index: bool) -> Option<&'a LayoutPlaceholder> {
        Self::matching_position(list, ph, by_index).map(|i| &list[i])
    }

    /// The position in `list` of what [`Layout::matching`] finds.
    fn matching_position(list: &[LayoutPlaceholder], ph: &PlaceholderRef, by_index: bool) -> Option<usize> {
        if by_index
            && let Some(idx) = &ph.index
            && let Some(found) = list.iter().position(|p| p.placeholder.index.as_ref() == Some(idx))
        {
            return Some(found);
        }
        let kind = ph.normalized();
        if let Some(found) = list.iter().position(|p| p.placeholder.normalized() == kind) {
            return Some(found);
        }
        match kind {
            "subTitle" | "pic" | "chart" | "tbl" | "dgm" | "media" | "clipArt" => list.iter().position(|p| p.placeholder.normalized() == "body"),
            _ => None,
        }
    }

    /// What the editor shows in a slide's empty placeholder `ph` (案内文字),
    /// as PowerPoint does: its layout placeholder's own prompt, else the
    /// usual one for its type; nothing for those PowerPoint shows no text
    /// in (dates, footers, slide numbers; pictures, charts, tables… show
    /// icons).
    pub fn prompt_for(&self, ph: &PlaceholderRef) -> Option<PlaceholderPrompt<'_>> {
        if let Some(p) = Self::matching(&self.placeholders, ph, true).and_then(|l| l.prompt.as_deref()) {
            return Some(PlaceholderPrompt::Own(p));
        }
        match ph.kind.as_deref() {
            Some("ctrTitle") | Some("title") => Some(PlaceholderPrompt::Title),
            Some("subTitle") => Some(PlaceholderPrompt::Subtitle),
            None | Some("obj") | Some("body") => Some(PlaceholderPrompt::Text),
            _ => None,
        }
    }

    /// Where a slide's placeholder `ph` with no place of its own goes on a
    /// slide of this layout: its layout placeholder's place, else its
    /// master placeholder's. `None` if neither says.
    pub fn placement_for(&self, ph: &PlaceholderRef) -> Option<(EmuRect, i32, bool, bool)> {
        let layout = Self::matching(&self.placeholders, ph, true);
        if let Some(p) = layout.and_then(|l| l.placement) {
            return Some(p);
        }
        let key = layout.map_or(ph, |l| &l.placeholder);
        Self::matching(&self.master_placeholders, key, false).and_then(|m| m.placement)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaFormat {
    Png,
    Jpeg,
    Gif,
    Bmp,
    Tiff,
    Webp,
    Svg,
    /// Windows metafiles; kept for saving, not drawn yet.
    Emf,
    Wmf,
    /// Video and audio files (動画・音声): kept as the file has them.
    Mp4,
    M4v,
    Mov,
    Wmv,
    Avi,
    Mpeg,
    Mp3,
    M4a,
    Wav,
    Wma,
    Other,
}

impl MediaFormat {
    pub fn is_image(self) -> bool {
        matches!(self, Self::Png | Self::Jpeg | Self::Gif | Self::Bmp | Self::Tiff | Self::Webp | Self::Svg | Self::Emf | Self::Wmf)
    }

    pub fn is_video(self) -> bool {
        matches!(self, Self::Mp4 | Self::M4v | Self::Mov | Self::Wmv | Self::Avi | Self::Mpeg)
    }

    pub fn is_audio(self) -> bool {
        matches!(self, Self::Mp3 | Self::M4a | Self::Wav | Self::Wma)
    }

    /// The file extension and content type of a video or audio format.
    pub fn av_type(self) -> Option<(&'static str, &'static str)> {
        Some(match self {
            Self::Mp4 => ("mp4", "video/mp4"),
            Self::M4v => ("m4v", "video/mp4"),
            Self::Mov => ("mov", "video/quicktime"),
            Self::Wmv => ("wmv", "video/x-ms-wmv"),
            Self::Avi => ("avi", "video/avi"),
            Self::Mpeg => ("mpg", "video/mpeg"),
            Self::Mp3 => ("mp3", "audio/mpeg"),
            Self::M4a => ("m4a", "audio/mp4"),
            Self::Wav => ("wav", "audio/wav"),
            Self::Wma => ("wma", "audio/x-ms-wma"),
            _ => return None,
        })
    }

    /// The picture format a file's first bytes show (its magic number), for a file whose
    /// name does not say (such as a `.tmp` picture).
    pub fn sniff(data: &[u8]) -> Option<Self> {
        let starts = |m: &[u8]| data.starts_with(m);
        if starts(b"\x89PNG\r\n\x1a\n") {
            Some(Self::Png)
        } else if starts(&[0xff, 0xd8, 0xff]) {
            Some(Self::Jpeg)
        } else if starts(b"GIF87a") || starts(b"GIF89a") {
            Some(Self::Gif)
        } else if starts(b"BM") && data.len() > 14 {
            Some(Self::Bmp)
        } else if starts(b"II*\0") || starts(b"MM\0*") {
            Some(Self::Tiff)
        } else if starts(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
            Some(Self::Webp)
        } else if starts(&[0xd7, 0xcd, 0xc6, 0x9a]) {
            Some(Self::Wmf)
        } else if starts(&[1, 0, 0, 0]) && data.get(40..44) == Some(b" EMF") {
            Some(Self::Emf)
        } else {
            None
        }
    }

    /// The format of the part `path` holding `data`: what the first bytes show for a picture (a `.jpg` that holds a PNG is a PNG, which
    /// PowerPoint, Word and Excel read as such), else what the name says (#306). Video and audio, and a vector picture (SVG) that has no
    /// magic number, go by their names.
    pub fn of(path: &str, data: &[u8]) -> Self {
        let named = Self::from_path(path);
        match Self::sniff(data) {
            Some(shown) if named.is_image() || named == Self::Other => shown,
            _ => named,
        }
    }

    /// The format of a part named `path`, from its extension.
    pub fn from_path(path: &str) -> Self {
        let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        match ext.as_str() {
            "png" => Self::Png,
            "jpg" | "jpeg" | "jpe" => Self::Jpeg,
            "gif" => Self::Gif,
            "bmp" => Self::Bmp,
            "tif" | "tiff" => Self::Tiff,
            "webp" => Self::Webp,
            "svg" => Self::Svg,
            "emf" => Self::Emf,
            "wmf" => Self::Wmf,
            "mp4" => Self::Mp4,
            "m4v" => Self::M4v,
            "mov" => Self::Mov,
            "wmv" => Self::Wmv,
            "avi" => Self::Avi,
            "mpg" | "mpeg" => Self::Mpeg,
            "mp3" => Self::Mp3,
            "m4a" => Self::M4a,
            "wav" => Self::Wav,
            "wma" => Self::Wma,
            _ => Self::Other,
        }
    }
}

/// A picture file stored in the presentation, shared by the shapes using it.
#[derive(Clone, PartialEq, Eq)]
pub struct Media {
    pub id: MediaId,
    pub format: MediaFormat,
    pub data: Arc<[u8]>,
}

// `Debug` by hand: the bytes through `DebugBytes`, which the undo history counts by their length (#350).
impl std::fmt::Debug for Media {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Media").field("id", &self.id).field("format", &self.format).field("data", &crate::command::DebugBytes(&self.data)).finish()
    }
}

/// A font file embedded in the presentation, as stored (for PowerPoint, an
/// Embedded OpenType file). It may only be used to show and edit this
/// presentation, as its embedding permission allows.
#[derive(Clone, PartialEq, Eq)]
pub struct EmbeddedFont {
    /// The typeface name text refers to, such as "Poppins SemiBold".
    pub typeface: String,
    pub bold: bool,
    pub italic: bool,
    pub data: Arc<[u8]>,
}

// `Debug` by hand: the bytes through `DebugBytes` (#350).
impl std::fmt::Debug for EmbeddedFont {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EmbeddedFont")
            .field("typeface", &self.typeface)
            .field("bold", &self.bold)
            .field("italic", &self.italic)
            .field("data", &crate::command::DebugBytes(&self.data))
            .finish()
    }
}

/// The part of a picture that is shown, as fractions cut from each side in
/// 100 000ths (OOXML's `a:srcRect`). Negative values add empty space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Crop {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoShape {
    pub geometry: Geometry,
    pub fill: Fill,
    pub stroke: Option<Stroke>,
    pub text: Option<TextBody>,
    /// The shape seen tilted in 3D (`a:scene3d`), its text kept flat.
    pub tilt: Option<Tilt>,
    pub shadow: Option<crate::Shadow>,
    /// A soft glow around the shape (`a:glow`): colour and radius in EMU.
    pub glow: Option<(crate::Color, i64)>,
    /// A shadow inside the shape (`a:innerShdw`).
    pub inner_shadow: Option<crate::Shadow>,
    /// Soft edges (`a:softEdge`): the shape fades out over this radius (EMU)
    /// inside its edge.
    pub soft_edge: Option<i64>,
    /// A reflection under the shape (`a:reflection`).
    pub reflection: Option<crate::Reflection>,
    /// A 3D bevel effect on the shape (`a:sp3d/a:bevelT`).
    pub bevel: Option<crate::drawing::Bevel>,
    /// Made as a text box (`cNvSpPr/@txBox` in DrawingML, a VML shape of type 202, 挿入 > テキスト ボックス), not as a shape with text
    /// typed into it: a click anywhere in it edits its text (GitHub issue #366, `shell::shape_click`).
    pub text_box: bool,
}

impl AutoShape {
    /// A rectangle holding `text`, with `fill` and no outline: a text box
    /// as a presentation stores it.
    pub fn text_box(fill: Fill, text: TextBody) -> Self {
        Self { geometry: Geometry::Rect, fill, stroke: None, text: Some(text), tilt: None, shadow: None, glow: None, inner_shadow: None, soft_edge: None, reflection: None, bevel: None, text_box: true }
    }

    /// A shape of `geometry` with `fill` and `stroke`, and no text.
    pub fn new(geometry: Geometry, fill: Fill, stroke: Option<Stroke>) -> Self {
        Self { geometry, fill, stroke, text: None, tilt: None, shadow: None, glow: None, inner_shadow: None, soft_edge: None, reflection: None, bevel: None, text_box: false }
    }
}

/// Camera preset for 3-D rotation corresponding to PowerPoint's built-in 3D rotation presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CameraPreset {
    IsometricTopUp,
    IsometricTopDown,
    IsometricBottomUp,
    IsometricBottomDown,
    IsometricLeftUp,
    IsometricLeftDown,
    IsometricRightUp,
    IsometricRightDown,
    IsometricOffAxis1Top,
    IsometricOffAxis1Bottom,
    IsometricOffAxis1Left,
    IsometricOffAxis1Right,
    IsometricOffAxis2Top,
    IsometricOffAxis2Bottom,
    IsometricOffAxis2Left,
    IsometricOffAxis2Right,
    ObliqueTopLeft,
    ObliqueTopRight,
    ObliqueBottomLeft,
    ObliqueBottomRight,
    PerspectiveFront,
    PerspectiveLeft,
    PerspectiveRight,
    PerspectiveAbove,
    PerspectiveBelow,
    PerspectiveRelaxed,
    OrthographicFront,
}

impl CameraPreset {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::IsometricTopUp => "isometricTopUp",
            Self::IsometricTopDown => "isometricTopDown",
            Self::IsometricBottomUp => "isometricBottomUp",
            Self::IsometricBottomDown => "isometricBottomDown",
            Self::IsometricLeftUp => "isometricLeftUp",
            Self::IsometricLeftDown => "isometricLeftDown",
            Self::IsometricRightUp => "isometricRightUp",
            Self::IsometricRightDown => "isometricRightDown",
            Self::IsometricOffAxis1Top => "isometricOffAxis1Top",
            Self::IsometricOffAxis1Bottom => "isometricOffAxis1Bottom",
            Self::IsometricOffAxis1Left => "isometricOffAxis1Left",
            Self::IsometricOffAxis1Right => "isometricOffAxis1Right",
            Self::IsometricOffAxis2Top => "isometricOffAxis2Top",
            Self::IsometricOffAxis2Bottom => "isometricOffAxis2Bottom",
            Self::IsometricOffAxis2Left => "isometricOffAxis2Left",
            Self::IsometricOffAxis2Right => "isometricOffAxis2Right",
            Self::ObliqueTopLeft => "obliqueTopLeft",
            Self::ObliqueTopRight => "obliqueTopRight",
            Self::ObliqueBottomLeft => "obliqueBottomLeft",
            Self::ObliqueBottomRight => "obliqueBottomRight",
            Self::PerspectiveFront => "perspectiveFront",
            Self::PerspectiveLeft => "perspectiveLeft",
            Self::PerspectiveRight => "perspectiveRight",
            Self::PerspectiveAbove => "perspectiveAbove",
            Self::PerspectiveBelow => "perspectiveBelow",
            Self::PerspectiveRelaxed => "perspectiveRelaxed",
            Self::OrthographicFront => "orthographicFront",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "isometricTopUp" => Some(Self::IsometricTopUp),
            "isometricTopDown" => Some(Self::IsometricTopDown),
            "isometricBottomUp" => Some(Self::IsometricBottomUp),
            "isometricBottomDown" => Some(Self::IsometricBottomDown),
            "isometricLeftUp" => Some(Self::IsometricLeftUp),
            "isometricLeftDown" => Some(Self::IsometricLeftDown),
            "isometricRightUp" => Some(Self::IsometricRightUp),
            "isometricRightDown" => Some(Self::IsometricRightDown),
            "isometricOffAxis1Top" => Some(Self::IsometricOffAxis1Top),
            "isometricOffAxis1Bottom" => Some(Self::IsometricOffAxis1Bottom),
            "isometricOffAxis1Left" => Some(Self::IsometricOffAxis1Left),
            "isometricOffAxis1Right" => Some(Self::IsometricOffAxis1Right),
            "isometricOffAxis2Top" => Some(Self::IsometricOffAxis2Top),
            "isometricOffAxis2Bottom" => Some(Self::IsometricOffAxis2Bottom),
            "isometricOffAxis2Left" => Some(Self::IsometricOffAxis2Left),
            "isometricOffAxis2Right" => Some(Self::IsometricOffAxis2Right),
            "obliqueTopLeft" => Some(Self::ObliqueTopLeft),
            "obliqueTopRight" => Some(Self::ObliqueTopRight),
            "obliqueBottomLeft" => Some(Self::ObliqueBottomLeft),
            "obliqueBottomRight" => Some(Self::ObliqueBottomRight),
            "perspectiveFront" => Some(Self::PerspectiveFront),
            "perspectiveLeft" => Some(Self::PerspectiveLeft),
            "perspectiveRight" => Some(Self::PerspectiveRight),
            "perspectiveAbove" => Some(Self::PerspectiveAbove),
            "perspectiveBelow" => Some(Self::PerspectiveBelow),
            "perspectiveRelaxed" => Some(Self::PerspectiveRelaxed),
            "orthographicFront" => Some(Self::OrthographicFront),
            _ => None,
        }
    }

    /// Default rotation angles (lat, lon, rev) in 60,000ths of a degree.
    pub fn default_angles(self) -> (i32, i32, i32) {
        match self {
            Self::IsometricTopUp => (2115600, 2700000, 0),
            Self::IsometricTopDown => (-2115600, 2700000, 0),
            Self::IsometricBottomUp => (2115600, -2700000, 0),
            Self::IsometricBottomDown => (-2115600, -2700000, 0),
            Self::IsometricLeftUp => (2115600, 2700000, -2115600),
            Self::IsometricLeftDown => (-2115600, 2700000, 2115600),
            Self::IsometricRightUp => (2115600, -2700000, 2115600),
            Self::IsometricRightDown => (-2115600, -2700000, -2115600),
            Self::IsometricOffAxis1Top => (1800000, 1200000, 0),
            Self::IsometricOffAxis1Bottom => (-1800000, 1200000, 0),
            Self::IsometricOffAxis1Left => (1800000, 1200000, -1800000),
            Self::IsometricOffAxis1Right => (1800000, -1200000, 1800000),
            Self::IsometricOffAxis2Top => (1200000, 1800000, 0),
            Self::IsometricOffAxis2Bottom => (-1200000, 1800000, 0),
            Self::IsometricOffAxis2Left => (1200000, 1800000, -1200000),
            Self::IsometricOffAxis2Right => (1200000, -1800000, 1200000),
            Self::ObliqueTopLeft => (0, 0, 0),
            Self::ObliqueTopRight => (0, 0, 0),
            Self::ObliqueBottomLeft => (0, 0, 0),
            Self::ObliqueBottomRight => (0, 0, 0),
            Self::PerspectiveFront => (0, 0, 0),
            Self::PerspectiveLeft => (0, 2400000, 0),
            Self::PerspectiveRight => (0, -2400000, 0),
            Self::PerspectiveAbove => (2400000, 0, 0),
            Self::PerspectiveBelow => (-2400000, 0, 0),
            Self::PerspectiveRelaxed => (1800000, 1800000, 0),
            Self::OrthographicFront => (0, 0, 0),
        }
    }
}

/// A 3D view of a shape with rotation (`scene3d`), lift off the slide (`sp3d/@z`),
/// and extrusion depth (`sp3d/@extrusionH`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tilt {
    /// X rotation (pitch) in 60,000ths of a degree (-180°..180°).
    pub lat: i32,
    /// Y rotation (yaw) in 60,000ths of a degree (-180°..180°).
    pub lon: i32,
    /// Z rotation (roll) in 60,000ths of a degree (0°..360°).
    pub rev: i32,
    /// Lift/distance along Z axis off the slide in EMU (`a:sp3d/@z`).
    pub depth: i64,
    /// Extrusion depth (3D depth / 奥行きの深さ) in EMU (`a:sp3d/@extrusionH`).
    pub extrusion_h: i64,
    /// Extrusion color (奥行きの色, `a:sp3d/a:extrusionClr`), if custom.
    pub extrusion_color: Option<crate::Color>,
    /// Camera preset (e.g. `isometricTopUp`, `perspectiveFront`, `orthographicFront`).
    pub camera_preset: Option<CameraPreset>,
}

impl Tilt {
    pub const fn new(lat: i32, lon: i32, depth: i64) -> Self {
        Self {
            lat,
            lon,
            rev: 0,
            depth,
            extrusion_h: 0,
            extrusion_color: None,
            camera_preset: None,
        }
    }

    pub fn from_preset(preset: CameraPreset) -> Self {
        let (lat, lon, rev) = preset.default_angles();
        Self {
            lat,
            lon,
            rev,
            depth: 0,
            extrusion_h: 0,
            extrusion_color: None,
            camera_preset: Some(preset),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub media: MediaId,
    pub crop: Crop,
    /// Outline around the picture (`p:spPr/a:ln`).
    pub stroke: Option<crate::Stroke>,
    /// Corner radius of a rounded-rectangle frame, in 100 000ths of the
    /// shorter side; 0 for square corners.
    pub corner: u32,
    /// Recoloured from dark to light between two colours (`a:duotone`).
    pub duotone: Option<(crate::Rgb, crate::Rgb)>,
    /// A colour made transparent (`a:clrChange` to a clear colour, Office's
    /// "set transparent colour").
    pub clear: Option<crate::Rgb>,
    /// Luminance adjustment (`a:lum`): bright and contrast in 100 000ths (-100 000 to 100 000).
    pub luminance: Option<(i32, i32)>,
    /// A video or an audio clip this picture is the poster frame (or the
    /// speaker icon) of (`a:videoFile`, `a:audioFile`).
    pub clip: Option<Clip>,
    /// Shadow effect on the picture (`a:effectLst/a:outerShdw`).
    pub shadow: Option<crate::Shadow>,
    /// Reflection effect under the picture (`a:effectLst/a:reflection`).
    pub reflection: Option<crate::Reflection>,
    /// Soft edge blur radius in EMU (`a:effectLst/a:softEdge`).
    pub soft_edge: Option<i64>,
    /// Alternative text (`wp:docPr/@descr`, `@title`).
    pub alt_text: AltText,
    /// Whether the picture is marked as decorative (`a1611:decorative/@val="1"`).
    pub decorative: bool,
    /// Object name (`wp:docPr/@name`).
    pub name: String,
    /// The outline the picture is cut to (`p:spPr/a:prstGeom` other than a rectangle or a rounded one);
    /// `None`: the frame.
    pub geometry: Option<Geometry>,
    /// The other colour effects of the picture (`a:blip`'s children).
    pub effects: BlipEffects,
    /// The picture tiled over its frame instead of stretched (`a:blipFill/a:tile`).
    pub tile: Option<PictureTile>,
    /// Where the stretched picture goes in its frame (`a:stretch/a:fillRect`): the insets from the frame's
    /// left, top, right and bottom, 100 000ths of its size (negative: beyond it); `None`: the frame.
    pub fill_rect: Option<[i32; 4]>,
    /// Artistic effect on the picture (`a:blip/a:extLst/.../a14:imgEffect`).
    pub artistic_effect: Option<ArtisticEffect>,
}

/// Artistic effect applied to a picture (Office Drawing2010 `a14:imgEffect`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArtisticEffect {
    Blur { radius: i32 },
    Cement { crack_spacing: i32, trans: i32 },
    ChalkSketch { pressure: i32, trans: i32 },
    CrisscrossEtching { pressure: i32, trans: i32 },
    Cutout { number_of_shades: i32, trans: i32 },
    FilmGrain { grain_size: i32, trans: i32 },
    Glass { scaling: i32, trans: i32 },
    GlowDiffused { intensity: i32, trans: i32 },
    GlowEdges { smoothness: i32, trans: i32 },
    LightScreen { grid_size: i32, trans: i32 },
    LineDrawing { pencil_size: i32, trans: i32 },
    Marker { size: i32, trans: i32 },
    MosaicBubbles { pressure: i32, trans: i32 },
    PaintBrush { brush_size: i32, trans: i32 },
    PaintStrokes { intensity: i32, trans: i32 },
    PastelsSmooth { scaling: i32, trans: i32 },
    PencilGrayscale { pencil_size: i32, trans: i32 },
    PencilSketch { pressure: i32, trans: i32 },
    Photocopy { detail: i32, trans: i32 },
    PlasticWrap { smoothness: i32, trans: i32 },
    Texturizer { scaling: i32, trans: i32 },
    WatercolorSponge { brush_size: i32, trans: i32 },
}

impl ArtisticEffect {
    pub fn blur_default() -> Self { Self::Blur { radius: 10 } }
    pub fn cement_default() -> Self { Self::Cement { crack_spacing: 24, trans: 0 } }
    pub fn chalk_sketch_default() -> Self { Self::ChalkSketch { pressure: 24, trans: 0 } }
    pub fn crisscross_etching_default() -> Self { Self::CrisscrossEtching { pressure: 24, trans: 0 } }
    pub fn cutout_default() -> Self { Self::Cutout { number_of_shades: 6, trans: 0 } }
    pub fn film_grain_default() -> Self { Self::FilmGrain { grain_size: 40, trans: 0 } }
    pub fn glass_default() -> Self { Self::Glass { scaling: 25, trans: 0 } }
    pub fn glow_diffused_default() -> Self { Self::GlowDiffused { intensity: 5, trans: 0 } }
    pub fn glow_edges_default() -> Self { Self::GlowEdges { smoothness: 10, trans: 0 } }
    pub fn light_screen_default() -> Self { Self::LightScreen { grid_size: 4, trans: 0 } }
    pub fn line_drawing_default() -> Self { Self::LineDrawing { pencil_size: 2, trans: 0 } }
    pub fn marker_default() -> Self { Self::Marker { size: 15, trans: 0 } }
    pub fn mosaic_bubbles_default() -> Self { Self::MosaicBubbles { pressure: 15, trans: 0 } }
    pub fn paint_brush_default() -> Self { Self::PaintBrush { brush_size: 7, trans: 0 } }
    pub fn paint_strokes_default() -> Self { Self::PaintStrokes { intensity: 5, trans: 0 } }
    pub fn pastels_smooth_default() -> Self { Self::PastelsSmooth { scaling: 24, trans: 0 } }
    pub fn pencil_grayscale_default() -> Self { Self::PencilGrayscale { pencil_size: 20, trans: 0 } }
    pub fn pencil_sketch_default() -> Self { Self::PencilSketch { pressure: 24, trans: 0 } }
    pub fn photocopy_default() -> Self { Self::Photocopy { detail: 3, trans: 0 } }
    pub fn plastic_wrap_default() -> Self { Self::PlasticWrap { smoothness: 24, trans: 0 } }
    pub fn texturizer_default() -> Self { Self::Texturizer { scaling: 50, trans: 0 } }
    pub fn watercolor_sponge_default() -> Self { Self::WatercolorSponge { brush_size: 9, trans: 0 } }

    pub fn blur() -> Self { Self::blur_default() }
    pub fn cement() -> Self { Self::cement_default() }
    pub fn chalk_sketch() -> Self { Self::chalk_sketch_default() }
    pub fn crisscross_etching() -> Self { Self::crisscross_etching_default() }
    pub fn cutout() -> Self { Self::cutout_default() }
    pub fn film_grain() -> Self { Self::film_grain_default() }
    pub fn glass() -> Self { Self::glass_default() }
    pub fn glow_diffused() -> Self { Self::glow_diffused_default() }
    pub fn glow_edges() -> Self { Self::glow_edges_default() }
    pub fn light_screen() -> Self { Self::light_screen_default() }
    pub fn line_drawing() -> Self { Self::line_drawing_default() }
    pub fn marker() -> Self { Self::marker_default() }
    pub fn mosaic_bubbles() -> Self { Self::mosaic_bubbles_default() }
    pub fn paint_brush() -> Self { Self::paint_brush_default() }
    pub fn paint_strokes() -> Self { Self::paint_strokes_default() }
    pub fn pastels_smooth() -> Self { Self::pastels_smooth_default() }
    pub fn pencil_grayscale() -> Self { Self::pencil_grayscale_default() }
    pub fn pencil_sketch() -> Self { Self::pencil_sketch_default() }
    pub fn photocopy() -> Self { Self::photocopy_default() }
    pub fn plastic_wrap() -> Self { Self::plastic_wrap_default() }
    pub fn texturizer() -> Self { Self::texturizer_default() }
    pub fn watercolor_sponge() -> Self { Self::watercolor_sponge_default() }
}

/// How a picture is tiled (`a:tile`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PictureTile {
    pub tx: i64,
    pub ty: i64,
    pub sx: i32,
    pub sy: i32,
    pub flip: crate::TileFlip,
    pub align: crate::TileAlign,
}

/// The colour effects of a picture beyond duotone, a transparent colour and luminance (`a:blip`'s
/// `a:grayscl`, `a:biLevel`, `a:clrRepl`, `a:clrChange` to a colour, `a:alphaModFix`, `a:alphaRepl`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct BlipEffects {
    /// Shown in greys (`a:grayscl`).
    pub grayscale: bool,
    /// Black and white at a threshold (`a:biLevel/@thresh`, 100 000ths).
    pub bilevel: Option<i32>,
    /// Every colour replaced by this one, the opacity kept (`a:clrRepl`).
    pub replace: Option<crate::Rgb>,
    /// One colour changed into another (`a:clrChange`).
    pub change: Option<(crate::Rgb, crate::Rgb)>,
    /// The opacity (`a:alphaModFix/@amt`, `a:alphaRepl/@a`), 100 000ths.
    pub opacity: Option<i32>,
    /// Saturation modulation (`a:satMod/@amt`, 100 000ths, 100 000 is 100%).
    pub saturation: Option<i32>,
    /// Solid fill of the picture's shape properties (`p:spPr/a:solidFill`), shown behind transparent pixels.
    pub background: Option<crate::Color>,
}

impl BlipEffects {
    /// Whether none applies.
    pub fn is_none(&self) -> bool {
        Self { background: None, ..*self } == Self::default()
    }
}

impl Picture {
    /// The shape it is cut to, `None` for its whole frame: round corners (`corner`, how a slide's and a sheet's are kept) are one as any other (`geometry`, how a document's are). What says the
    /// picture's shape to a file asks this, not one of the two.
    pub fn cut_to(&self) -> Option<Geometry> {
        if self.corner > 0 { Some(Geometry::RoundRect { radius: self.corner }) } else { self.geometry.clone() }
    }

    /// Cut it to `shape`, `None` for its whole frame. It has one shape: what it was cut to before goes, round corners too (K0460).
    pub fn cut(&mut self, shape: Option<Geometry>) {
        (self.corner, self.geometry) = match shape {
            Some(Geometry::RoundRect { radius }) => (radius, None),
            shape => (0, shape),
        };
    }

    pub fn new(media: MediaId) -> Self {
        Self {
            media,
            crop: Crop::default(),
            stroke: None,
            corner: 0,
            duotone: None,
            clear: None,
            luminance: None,
            clip: None,
            shadow: None,
            reflection: None,
            soft_edge: None,
            alt_text: AltText::default(),
            decorative: false,
            name: String::new(),
            geometry: None,
            effects: BlipEffects::default(),
            tile: None,
            fill_rect: None,
            artistic_effect: None,
        }
    }
}

/// How a media clip starts playing in a slide show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MediaStart {
    #[default]
    OnClick,
    Automatically,
}

/// The playback volume of a media clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MediaVolume {
    Low,
    Medium,
    #[default]
    High,
    Mute,
}

/// A bookmark within a media clip (PPTX `<p14:bmk name="..." time="..."/>`).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct MediaBookmark {
    pub name: String,
    pub time_ms: u32,
}

impl MediaBookmark {
    pub fn new(name: impl Into<String>, time_ms: u32) -> Self {
        Self {
            name: name.into(),
            time_ms,
        }
    }
}

/// A closed caption track for a video or audio clip (PPTX `<p15:captionTrack>`).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct MediaCaptionTrack {
    /// 字幕の表示ラベル（例: "日本語", "English"）
    pub label: String,
    /// 言語コード（例: "ja-JP", "en-US"）
    pub lang: String,
    /// WebVTT 形式の字幕データまたはパス
    pub vtt: String,
}

impl MediaCaptionTrack {
    pub fn new(label: impl Into<String>, lang: impl Into<String>, vtt: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            lang: lang.into(),
            vtt: vtt.into(),
        }
    }
}

/// Playback options for a video or audio clip.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ClipOptions {
    pub start: MediaStart,
    pub volume: MediaVolume,
    pub loop_until_stopped: bool,
    pub rewind: bool,
    /// 全画面再生（スライドショー実行時に全画面で再生: `fullScreen="1"`）
    pub full_screen: bool,
    /// 再生していない時は非表示（`showWhenStopped="0"`）
    pub hide_while_not_playing: bool,
    /// スライドショー実行中に非表示（音声のアイコン非表示: `isNarration="1"`）
    pub hide_during_show: bool,
    /// スライドをまたいで再生（`numSlds="999"` / `playAcrossSlides="1"`）
    pub play_across_slides: bool,
    /// トリム開始時間（ミリ秒: `<p14:trim st="...">`）
    pub trim_start_ms: u32,
    /// トリム終了時間（ミリ秒: `<p14:trim end="...">`、0 はメディア終端まで）
    pub trim_end_ms: u32,
    /// フェードイン時間（ミリ秒: `<p14:fade in="...">`）
    pub fade_in_ms: u32,
    /// フェードアウト時間（ミリ秒: `<p14:fade out="...">`）
    pub fade_out_ms: u32,
    /// 再生ブックマーク一覧（`<p14:bmkLst>`）
    pub bookmarks: Vec<MediaBookmark>,
    /// 字幕・キャプショントラック一覧（`<p15:captionTracks>`）
    pub captions: Vec<MediaCaptionTrack>,
}

impl ClipOptions {
    /// トリミングされているか（開始または終了が設定されているか）
    pub fn is_trimmed(&self) -> bool {
        self.trim_start_ms > 0 || self.trim_end_ms > 0
    }

    /// 音量フェード（インまたはアウト）が設定されているか
    pub fn is_faded(&self) -> bool {
        self.fade_in_ms > 0 || self.fade_out_ms > 0
    }

    /// ブックマークを追加（時間昇順で挿入）。挿入位置インデックスを返す
    pub fn add_bookmark(&mut self, time_ms: u32, name: Option<String>) -> usize {
        let name = name.unwrap_or_else(|| {
            let n = self.bookmarks.len() + 1;
            format!("Bookmark {n}")
        });
        let idx = self.bookmarks.partition_point(|b| b.time_ms <= time_ms);
        self.bookmarks.insert(idx, MediaBookmark { name, time_ms });
        idx
    }

    /// 指定インデックスのブックマークを削除
    pub fn remove_bookmark(&mut self, index: usize) -> Option<MediaBookmark> {
        if index < self.bookmarks.len() {
            Some(self.bookmarks.remove(index))
        } else {
            None
        }
    }

    /// 指定ミリ秒のブックマークを削除
    pub fn remove_bookmark_at(&mut self, time_ms: u32) -> bool {
        let len_before = self.bookmarks.len();
        self.bookmarks.retain(|b| b.time_ms != time_ms);
        self.bookmarks.len() != len_before
    }

    /// 全ブックマークを消去
    pub fn clear_bookmarks(&mut self) {
        self.bookmarks.clear();
    }

    /// 字幕が設定されているか
    pub fn has_captions(&self) -> bool {
        !self.captions.is_empty()
    }

    /// 字幕トラックを追加
    pub fn add_caption(&mut self, label: impl Into<String>, lang: impl Into<String>, vtt: impl Into<String>) {
        self.captions.push(MediaCaptionTrack::new(label, lang, vtt));
    }

    /// 指定インデックスの字幕トラックを削除
    pub fn remove_caption(&mut self, index: usize) -> Option<MediaCaptionTrack> {
        if index < self.captions.len() {
            Some(self.captions.remove(index))
        } else {
            None
        }
    }

    /// 全字幕トラックを消去
    pub fn clear_captions(&mut self) {
        self.captions.clear();
    }

    /// バックグラウンド再生の条件（スライドをまたいで再生、ループ、スライドショー中非表示、自動再生）を満たしているか
    pub fn is_background_play(&self) -> bool {
        self.play_across_slides
            && self.loop_until_stopped
            && self.hide_during_show
            && self.start == MediaStart::Automatically
    }

    /// バックグラウンド再生プリセットの適用・解除
    pub fn set_background_play(&mut self, enabled: bool) {
        if enabled {
            self.play_across_slides = true;
            self.loop_until_stopped = true;
            self.hide_during_show = true;
            self.start = MediaStart::Automatically;
        } else {
            self.play_across_slides = false;
            self.loop_until_stopped = false;
            self.hide_during_show = false;
            self.start = MediaStart::OnClick;
        }
    }
}

/// A video or audio file on a slide (挿入 > ビデオ・オーディオ): its bytes
/// are a [`Media`] of the presentation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clip {
    pub media: MediaId,
    pub audio: bool,
    pub options: ClipOptions,
    /// The file it plays when it is linked, not kept in the presentation
    /// (`a:videoFile/@r:link` to an external file), as written: a path or a
    /// `file:` URL. `media` is then an empty medium of the file's format.
    pub link: Option<String>,
}

impl Clip {
    pub fn new(media: MediaId, audio: bool) -> Self {
        Self {
            media,
            audio,
            options: ClipOptions::default(),
            link: None,
        }
    }
}

/// Content that is kept in place but not drawn yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Placeholder {
    /// A chart that could not be read.
    Chart,
    /// A table that could not be read.
    Table,
    /// A picture in a format that is not drawn, such as EMF.
    Picture(MediaFormat),
    /// A SmartArt graphic's frame: its shapes are read from the drawing
    /// PowerPoint keeps of it (`dsp:drawing`) and attached to it; the frame
    /// draws nothing itself.
    Diagram,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShapeKind {
    TextBox(TextBody),
    Auto(AutoShape),
    Picture(Picture),
    /// A straight line across the frame, from its top-left to its
    /// bottom-right corner (other corners with [`Shape::flip_h`] / `flip_v`).
    Line(Stroke),
    Chart(Box<Chart>),
    Table(Box<Table>),
    /// A worksheet's cells.
    Sheet(std::sync::Arc<crate::sheet::Sheet>),
    /// A page of a flowing document, as the viewer lays it out.
    Page { document: std::sync::Arc<crate::flow::FlowDocument>, index: usize },
    /// A slicer (スライサー) over a table or pivot table.
    Slicer(std::sync::Arc<crate::slicer::Slicer>),
    /// A form control (フォーム コントロール) on a sheet.
    Control(std::sync::Arc<crate::form_control::FormControl>),
    /// A timeline (タイムライン) over pivot tables' date field.
    Timeline(std::sync::Arc<crate::timeline::Timeline>),
    Placeholder(Placeholder),
}

impl ShapeKind {
    /// Whether Office does not turn a shape of this kind at all (a rotation handle, the rotate menu and `Shape.Rotation` all refuse it; a group that holds one does not turn either). Measured on
    /// Windows, Microsoft 365 16.0 build 20625, 2026-12-09 (`tasks/doc/test-design/K0167-no-rotation-handle-for-charts.md` section 7): a chart (the treemap and the other new kinds too), a slide's
    /// table, a SmartArt graphic, a slicer, a timeline and a form control. A picture, a video, an audio clip, a text box, a shape, WordArt and an icon turn; a line and a connector have no handle
    /// but the menu turns them. The one judgment of the handle, the menus, the panel field and the MCP tools.
    pub fn is_unturnable(&self) -> bool {
        matches!(
            self,
            ShapeKind::Chart(_) | ShapeKind::Table(_) | ShapeKind::Slicer(_) | ShapeKind::Timeline(_) | ShapeKind::Control(_) | ShapeKind::Placeholder(Placeholder::Chart | Placeholder::Table | Placeholder::Diagram)
        )
    }
}

/// What a connector is attached to (`a:stCxn` / `a:endCxn`): at each end the id of a shape and the number of its connection
/// site (DOCX-IMAGE-014). The ends follow the shapes when they move.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Glue {
    pub start: Option<(u64, u32)>,
    pub end: Option<(u64, u32)>,
}

/// WordprocessingML floating object anchor (`wp:anchor`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FloatingAnchor {
    pub offset_x: Emu,
    pub offset_y: Emu,
    pub align_h: Option<String>,
    pub align_v: Option<String>,
    pub relative_h: String,
    pub relative_v: String,
    pub wrap: String,
    pub behind_doc: bool,
    pub dist_t: Emu,
    pub dist_b: Emu,
    pub dist_l: Emu,
    pub dist_r: Emu,
    pub wrap_text: Option<String>,
    pub locked: bool,
    pub allow_overlap: bool,
    pub layout_in_cell: bool,
    pub relative_height: u32,
    /// Wrap polygon vertices for tight or through text wrapping (`wp:wrapPolygon`).
    pub wrap_polygon: Option<WrapPolygon>,
    /// For a connector: the shapes its ends are attached to.
    pub glue: Glue,
    /// A shape that follows a frame (a SmartArt graphic's shapes): the frame's size. An alignment (`align_h`, `align_v`) then places the frame, and `offset_x`/`offset_y` are
    /// from the frame's corner.
    pub frame_size: Option<(Emu, Emu)>,
}

/// A 2D point (in EMUs or local coordinates) used in a text wrapping polygon (`wp:wrapPolygon`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct WrapPoint {
    pub x: i64,
    pub y: i64,
}

impl WrapPoint {
    pub const fn new(x: i64, y: i64) -> Self {
        Self { x, y }
    }
}

/// A text wrapping polygon outline (`wp:wrapPolygon`) for tight or through floating objects.
///
/// Follows ECMA-376 Part 1 §20.4.2.6 (wrapPolygon).
/// Contains a starting coordinate (`<wp:start>`) and zero or more line segments (`<wp:lineTo>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrapPolygon {
    /// True if the wrap points were edited by the user (`edited="1"`).
    pub edited: bool,
    /// Starting point of the polygon (`<wp:start>`).
    pub start: WrapPoint,
    /// Line-to coordinates forming the closed polygon outline (`<wp:lineTo>`).
    pub line_to: Vec<WrapPoint>,
}

impl WrapPolygon {
    /// Creates a new wrap polygon.
    pub fn new(start: WrapPoint, line_to: Vec<WrapPoint>, edited: bool) -> Self {
        Self { edited, start, line_to }
    }

    /// Constructs a standard default 4-point rectangle wrap polygon covering the object bounds.
    pub fn default_rect(width: Emu, height: Emu) -> Self {
        let w = width as i64;
        let h = height as i64;
        Self {
            edited: false,
            start: WrapPoint::new(0, 0),
            line_to: vec![
                WrapPoint::new(0, h),
                WrapPoint::new(w, h),
                WrapPoint::new(w, 0),
                WrapPoint::new(0, 0),
            ],
        }
    }

    /// Returns all points in order (`start` followed by all `line_to` points).
    pub fn all_points(&self) -> Vec<WrapPoint> {
        // limit-ok: sized by what is already in memory (a table, a sheet, the commands given), not by a number a file declares
        let mut pts = Vec::with_capacity(1 + self.line_to.len());
        pts.push(self.start);
        pts.extend_from_slice(&self.line_to);
        pts
    }

    /// Reconstructs a `WrapPolygon` from a slice of points.
    pub fn from_points(points: &[WrapPoint], edited: bool) -> Option<Self> {
        if points.is_empty() {
            return None;
        }
        let start = points[0];
        let line_to = points[1..].to_vec();
        Some(Self { edited, start, line_to })
    }

    /// Sets the coordinate of the point at `index` (0 is start, 1.. are line_to).
    pub fn set_point(&mut self, index: usize, point: WrapPoint) -> bool {
        if index == 0 {
            self.start = point;
            self.edited = true;
            true
        } else if index <= self.line_to.len() {
            self.line_to[index - 1] = point;
            self.edited = true;
            true
        } else {
            false
        }
    }

    /// Inserts a new point at `index`.
    pub fn insert_point(&mut self, index: usize, point: WrapPoint) {
        if index == 0 {
            let old_start = self.start;
            self.start = point;
            self.line_to.insert(0, old_start);
        } else {
            let target = (index - 1).min(self.line_to.len());
            self.line_to.insert(target, point);
        }
        self.edited = true;
    }

    /// Removes the point at `index` (ensuring at least 3 points remain).
    pub fn remove_point(&mut self, index: usize) -> bool {
        let total = 1 + self.line_to.len();
        if total <= 3 {
            return false;
        }
        if index == 0 {
            self.start = self.line_to.remove(0);
            self.edited = true;
            true
        } else if index <= self.line_to.len() {
            self.line_to.remove(index - 1);
            self.edited = true;
            true
        } else {
            false
        }
    }

    /// Standard ECMA-376 §20.4.2.6 21600x21600 coordinate space default rectangle.
    pub fn default_rect_21600() -> Self {
        Self::default_rect(21_600, 21_600)
    }

    /// Diamond wrap polygon in 21600x21600 coordinate space (`edited = true`).
    pub fn diamond_21600() -> Self {
        Self {
            edited: true,
            start: WrapPoint::new(10_800, 0),
            line_to: vec![
                WrapPoint::new(0, 10_800),
                WrapPoint::new(10_800, 21_600),
                WrapPoint::new(21_600, 10_800),
                WrapPoint::new(10_800, 0),
            ],
        }
    }

    /// Octagon wrap polygon in 21600x21600 coordinate space (`edited = true`).
    pub fn octagon_21600() -> Self {
        Self {
            edited: true,
            start: WrapPoint::new(6_300, 0),
            line_to: vec![
                WrapPoint::new(0, 6_300),
                WrapPoint::new(0, 15_300),
                WrapPoint::new(6_300, 21_600),
                WrapPoint::new(15_300, 21_600),
                WrapPoint::new(21_600, 15_300),
                WrapPoint::new(21_600, 6_300),
                WrapPoint::new(15_300, 0),
                WrapPoint::new(6_300, 0),
            ],
        }
    }

    /// Inset rectangle wrap polygon in 21600x21600 coordinate space (`edited = true`).
    pub fn inset_rect_21600(inset: i64) -> Self {
        let lo = inset.clamp(-10_800, 9_000);
        let hi = (21_600 - lo).max(lo + 100);
        Self {
            edited: true,
            start: WrapPoint::new(lo, lo),
            line_to: vec![
                WrapPoint::new(lo, hi),
                WrapPoint::new(hi, hi),
                WrapPoint::new(hi, lo),
                WrapPoint::new(lo, lo),
            ],
        }
    }

    /// Computes the horizontal `[min_x, max_x]` span of this wrap polygon intersecting the vertical
    /// band `[y0, y1]`, given the object's top-left `(sx, sy)` and size `(sw, sh)`.
    pub fn x_span_for_y_band(&self, sx: f32, sy: f32, sw: f32, sh: f32, y0: f32, y1: f32) -> Option<(f32, f32)> {
        let pts = self.all_points();
        if pts.len() < 3 || sw <= 0.0 || sh <= 0.0 {
            return None;
        }
        let coords: Vec<(f32, f32)> = pts
            .iter()
            .map(|p| {
                (
                    sx + (p.x as f32 / 21_600.0) * sw,
                    sy + (p.y as f32 / 21_600.0) * sh,
                )
            })
            .collect();
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut record = |x: f32| {
            if x.is_finite() {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
            }
        };
        let n = coords.len();
        for idx in 0..n {
            let (x1, py1) = coords[idx];
            let (x2, py2) = coords[(idx + 1) % n];
            if py1 >= y0 && py1 <= y1 {
                record(x1);
            }
            if py2 >= y0 && py2 <= y1 {
                record(x2);
            }
            if (py1 < y0 && py2 > y0) || (py2 < y0 && py1 > y0) {
                let t = (y0 - py1) / (py2 - py1);
                record(x1 + t * (x2 - x1));
            }
            if (py1 < y1 && py2 > y1) || (py2 < y1 && py1 > y1) {
                let t = (y1 - py1) / (py2 - py1);
                record(x1 + t * (x2 - x1));
            }
        }
        if min_x <= max_x {
            Some((min_x, max_x))
        } else {
            None
        }
    }
}

impl FloatingAnchor {
    /// Standard default relativeHeight value (Word uses 251658240).
    pub const DEFAULT_RELATIVE_HEIGHT: u32 = 251_658_240;

    /// Returns true if the object moves with text (relative to paragraph or line).
    pub fn moves_with_text(&self) -> bool {
        self.relative_v == "paragraph" || self.relative_v == "line"
    }
}

impl Default for FloatingAnchor {
    fn default() -> Self {
        Self {
            offset_x: 0,
            offset_y: 0,
            align_h: None,
            align_v: None,
            relative_h: "column".to_string(),
            relative_v: "paragraph".to_string(),
            wrap: "square".to_string(),
            behind_doc: false,
            dist_t: 0,
            dist_b: 0,
            dist_l: 114_300, // 9 pt
            dist_r: 114_300, // 9 pt
            wrap_text: Some("bothSides".to_string()),
            locked: false,
            allow_overlap: true,
            layout_in_cell: true,
            relative_height: Self::DEFAULT_RELATIVE_HEIGHT,
            wrap_polygon: None,
            glue: Glue::default(),
            frame_size: None,
        }
    }
}

/// Text wrapping style for an inline or floating picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureWrapType {
    /// In line with text (`wp:inline`).
    Inline,
    /// Square text wrapping around the picture (`wp:wrapSquare`).
    Square,
    /// Tight text wrapping around the picture (`wp:wrapTight`).
    Tight,
    /// Through text wrapping (`wp:wrapThrough`).
    Through,
    /// Top and bottom text wrapping (`wp:wrapTopAndBottom`).
    TopAndBottom,
    /// Behind text (`wp:wrapNone` + `behindDoc="1"`).
    BehindText,
    /// In front of text (`wp:wrapNone` + `behindDoc="0"`).
    InFrontOfText,
}

impl PictureWrapType {
    /// The wrapping style corresponding to DrawingML's floating anchor.
    pub fn from_anchor(anchor: &FloatingAnchor) -> Self {
        match anchor.wrap.as_str() {
            "square" => Self::Square,
            "tight" => Self::Tight,
            "through" => Self::Through,
            "topAndBottom" => Self::TopAndBottom,
            "none" if anchor.behind_doc => Self::BehindText,
            "none" => Self::InFrontOfText,
            _ => Self::Square,
        }
    }

    /// The anchor wrap name for DrawingML (`"square"`, `"tight"`, `"through"`, `"topAndBottom"`, `"none"`).
    pub fn to_anchor_wrap(self) -> &'static str {
        match self {
            Self::Inline => "none",
            Self::Square => "square",
            Self::Tight => "tight",
            Self::Through => "through",
            Self::TopAndBottom => "topAndBottom",
            Self::BehindText | Self::InFrontOfText => "none",
        }
    }
}


#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    pub id: ShapeId,
    pub frame: EmuRect,
    /// Clockwise rotation about the frame's centre, in 60 000ths of a degree.
    pub rotation: i32,
    pub flip_h: bool,
    pub flip_v: bool,
    pub kind: ShapeKind,
    pub floating: Option<FloatingAnchor>,
}

impl Shape {
    pub fn new(id: ShapeId, frame: EmuRect, kind: ShapeKind) -> Self {
        Self { id, frame, rotation: 0, flip_h: false, flip_v: false, kind, floating: None }
    }

    pub fn text_box(id: ShapeId, frame: EmuRect, text: impl Into<String>) -> Self {
        let body = TextBody::plain(&text.into(), TextStyle::default());
        Self::new(id, frame, ShapeKind::TextBox(body))
    }

    /// The colour of what is behind this shape's text (its fill's, see [`Fill::backdrop_rgb`]); `None` for a shape with no fill of its own (the
    /// text box, the line, the picture, ...) or one that does not say.
    pub fn backdrop_rgb(&self) -> Option<crate::Rgb> {
        match &self.kind {
            ShapeKind::Auto(shape) => shape.fill.backdrop_rgb(),
            _ => None,
        }
    }

    /// What to say of this shape where it is shown as a picture (the `alt` of an `<img>`): a chart's title; a SmartArt graphic's texts (those of `members`, the shapes attached
    /// to its frame: [`Slide::attached_to`]) in reading order, separated by ", ". `None` where there is nothing to say.
    pub fn picture_label(&self, members: &[Shape]) -> Option<String> {
        let text = match &self.kind {
            ShapeKind::Chart(chart) => chart.title.as_ref().map(|t| t.text.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default(),
            ShapeKind::Placeholder(Placeholder::Diagram) => {
                members.iter().filter_map(|m| m.text_body().map(|b| b.text().split_whitespace().collect::<Vec<_>>().join(" "))).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ")
            }
            _ => String::new(),
        };
        (!text.is_empty()).then_some(text)
    }

    pub fn text_body(&self) -> Option<&TextBody> {
        match &self.kind {
            ShapeKind::TextBox(body) => Some(body),
            ShapeKind::Auto(shape) => shape.text.as_ref(),
            _ => None,
        }
    }

    pub fn text_body_mut(&mut self) -> Option<&mut TextBody> {
        match &mut self.kind {
            ShapeKind::TextBox(body) => Some(body),
            ShapeKind::Auto(shape) => shape.text.as_mut(),
            _ => None,
        }
    }

    /// The box Word's and PowerPoint's PDFs put a shape's link over, in EMU (left, top, right, bottom), for the shape drawn in `frame`: the frame widened by half the outline's
    /// width on every side, turned about its centre (the box that holds the turned one), joined with the drop shadow's box (the frame moved by the shadow's distance towards its
    /// direction and widened by its blur: it reaches out to the right and below, and not to the left and above, when the distance is longer than the blur).
    pub fn link_box(&self, frame: EmuRect) -> [f64; 4] {
        let (half, shadow) = match &self.kind {
            ShapeKind::Auto(auto) => (auto.stroke.as_ref().map_or(0.0, |s| s.drawn_width() as f64 / 2.0), auto.shadow),
            _ => (0.0, None),
        };
        let (w, h) = (frame.width as f64 + 2.0 * half, frame.height as f64 + 2.0 * half);
        let angle = self.rotation as f64 / 60_000.0 * std::f64::consts::PI / 180.0;
        let (sin, cos) = (angle.sin().abs(), angle.cos().abs());
        let (bw, bh) = (w * cos + h * sin, w * sin + h * cos);
        let (cx, cy) = (frame.x as f64 + frame.width as f64 / 2.0, frame.y as f64 + frame.height as f64 / 2.0);
        let mut out = [cx - bw / 2.0, cy - bh / 2.0, cx + bw / 2.0, cy + bh / 2.0];
        if let Some(s) = shadow {
            let direction = s.direction as f64 / 60_000.0 * std::f64::consts::PI / 180.0;
            let (dx, dy) = (s.distance as f64 * direction.cos(), s.distance as f64 * direction.sin());
            let blur = s.blur as f64;
            out = [out[0].min(out[0] + dx - blur), out[1].min(out[1] + dy - blur), out[2].max(out[2] + dx + blur), out[3].max(out[3] + dy + blur)];
        }
        out
    }
}

/// A slide. Shapes are stored back to front: the last one is on top.
/// The original PowerPoint group hierarchy; leaf shapes stay in slide coordinates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShapeGroup {
    /// A native hidden/unread child or MC carrier keeps the group alive.
    pub has_unmodelled_children:bool,
    pub native_id:String,
    pub name:String,
    /// The group's own soft edge (`p:grpSpPr/a:effectLst/a:softEdge`), EMU: its children are faded as one picture. Read only: the file's
    /// `effectLst` stays as it is in a saved group; a group made here has none.
    pub soft_edge:Option<i64>,
    pub children:Vec<GroupMember>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroupMember {Shape(ShapeId),Group(Box<ShapeGroup>)}

impl ShapeGroup {
    pub fn from_shape_ids(native_id: impl Into<String>, name: impl Into<String>, ids: &[ShapeId]) -> Self {
        Self {
            has_unmodelled_children: false,
            soft_edge: None,
            native_id: native_id.into(),
            name: name.into(),
            children: ids.iter().copied().map(GroupMember::Shape).collect(),
        }
    }

    pub fn contains_shape(&self, id: ShapeId) -> bool {
        self.children.iter().any(|m| match m {
            GroupMember::Shape(sid) => *sid == id,
            GroupMember::Group(g) => g.contains_shape(id),
        })
    }

    pub fn leaf_shape_ids(&self) -> Vec<ShapeId> {
        let mut out = Vec::new();
        self.collect_leaves(&mut out);
        out
    }

    fn collect_leaves(&self, out: &mut Vec<ShapeId>) {
        for m in &self.children {
            match m {
                GroupMember::Shape(sid) => out.push(*sid),
                GroupMember::Group(g) => g.collect_leaves(out),
            }
        }
    }

    pub fn remove_shape(&mut self, id: ShapeId) {
        self.children.retain_mut(|m| match m {
            GroupMember::Shape(sid) => *sid != id,
            GroupMember::Group(g) => {
                g.remove_shape(id);
                g.leaf_shape_ids().len() >= 2 || g.has_unmodelled_children
            }
        });
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slide {
    pub id: SlideId,
    pub shapes: Vec<Shape>,
    pub groups: Vec<ShapeGroup>,
    pub background: Fill,
    /// Shapes of the slide's layout and master, drawn behind `shapes`. They
    /// cannot be selected or edited on the slide.
    pub backdrop: Vec<Shape>,
    /// The page's own size (a worksheet's used area); `None` uses the
    /// presentation's slide size.
    pub size: Option<EmuSize>,
    /// The page's name (a worksheet's tab).
    pub name: Option<String>,
    /// The layout the slide follows (presentations only; `None` for pages
    /// of other documents, or a new slide a writer gives a layout).
    pub layout: Option<LayoutId>,
    /// Shapes that are part of another shape and follow its frame, by that
    /// shape: the shapes drawn over a chart (`c:userShapes`), which come
    /// right after it in `shapes`. They are not selected or edited on their
    /// own. Entries of removed shapes may stay (ids are not reused).
    pub attached: std::collections::HashMap<ShapeId, Vec<ShapeId>>,
    /// The slide's placeholder shapes (presentations).
    pub placeholders: std::collections::HashMap<ShapeId, SlidePlaceholder>,
    /// Skipped in the slide show (`p:sld/@show="0"`).
    pub hidden: bool,
    /// The speaker notes' text (the notes page's body placeholder),
    /// paragraphs joined by `\n`; empty when there are none.
    pub notes: String,
    /// The shapes of the slide's notes page other than its placeholders (a
    /// picture or a shape put on it), as read; the notes page view draws them.
    pub notes_shapes: Vec<Shape>,
    /// How the slide comes in during the show (画面切り替え), if set.
    pub transition: Option<Transition>,
    /// The audio the transition's sound plays (`p:snd r:embed`: PowerPoint embeds the wav of a named sound), in the presentation's media; `None` for a sound with no
    /// audio in the file. Read for the slide show to play it (#224); the file's own part is saved as it was.
    pub transition_sound: Option<MediaId>,
    /// Its animations' effects in order (read from the file, played in the
    /// slide show; the file's timing is saved as it was).
    pub animations: Vec<crate::Animation>,
    /// Its comments (コメント), in the file's order.
    pub comments: Vec<crate::SlideComment>,
    /// The shapes' names (選択ウィンドウ; `cNvPr/@name`), those it has.
    pub shape_names: std::collections::HashMap<ShapeId, String>,
    /// Shapes not shown (選択ウィンドウ's eye; `cNvPr/@hidden`): kept in
    /// `shapes`, not drawn nor hit.
    pub hidden_shapes: std::collections::HashSet<ShapeId>,
    /// 背景グラフィックを表示しない (`p:sld/@showMasterSp="0"`): the
    /// backdrop is kept, not drawn.
    pub hide_backdrop: bool,
    /// The page's own guides (`p15:sldGuideLst` of its root): what a master or layout
    /// shown as a page in the master view has.
    pub guides: Vec<SlideGuide>,
    /// Shapes that are hyperlinks (図形のリンク, `cNvPr/a:hlinkClick`).
    pub shape_links: std::collections::HashMap<ShapeId, crate::text::SlideLink>,
    /// The links of groups (`p:grpSp/p:nvGrpSpPr/p:cNvPr/a:hlinkClick`, which PowerPoint's screen cannot set but writes into a PDF), by the group's native id
    /// (`ShapeGroup::native_id`). Read only: the saving leaves them as they are in the file.
    pub group_links: std::collections::HashMap<String, crate::text::SlideLink>,
    /// Tooltips / ScreenTips of shape hyperlinks (`cNvPr/a:hlinkClick/@tooltip`).
    pub shape_link_tooltips: std::collections::HashMap<ShapeId, String>,
    /// Shapes whose proportions are kept when they are resized (縦横比を
    /// 固定, the `noChangeAspect` of their locks).
    pub aspect_locked: std::collections::HashSet<ShapeId>,
    /// Alternative text for shapes (代替テキスト: `cNvPr/@descr`, `@title`).
    pub shape_alt_texts: std::collections::HashMap<ShapeId, AltText>,
    /// Shapes that are marked as decorative (装飾用オブジェクト: `cNvPr/a:extLst/a:ext[@uri='{C183D7F6-B498-43B3-948B-1728B52AA6E4}']/a1611:decorative/@val="1"`).
    pub decorative_shapes: std::collections::HashSet<ShapeId>,
    /// How shapes are anchored to cells in spreadsheets (セルに対する配置方式: `editAs`).
    pub shape_placements: std::collections::HashMap<ShapeId, ObjectPlacement>,
    /// Whether shapes are printed with the sheet (オブジェクトを印刷する: `fPrintsWithSheet`).
    /// Shapes not present are printed (default `true`).
    pub shape_prints: std::collections::HashMap<ShapeId, bool>,
    /// Shapes the file anchors by two cells (`xdr:twoCellAnchor`, whatever its `editAs`). Excel for Windows prints such a shape
    /// from the printed top-left cell to the printed bottom-right one, not at the size it is on the screen (a box of 6 rows of 15 pt
    /// prints 82.8 pt tall where the rows print 13.8 pt); a `oneCellAnchor` or `absoluteAnchor` shape keeps its own size.
    pub shape_two_cell: std::collections::HashSet<ShapeId>,
    /// Non-destructive worksheet cell anchors (`xdr:twoCellAnchor`/`oneCellAnchor`/`absoluteAnchor`) kept alongside shapes (#439 D1).
    pub shape_anchors: std::collections::HashMap<ShapeId, crate::sheet_anchor::SheetAnchor>,
    /// Formulas linked to shapes (セルの値を表示する数式連動: `xdr:f`).
    pub shape_formulas: std::collections::HashMap<ShapeId, String>,
    /// Shapes that return to the zoom source slide after viewing (ズーム後に元へ戻る: `p16:zoom/@returnToZoom="1"`).
    pub shape_return_to_zoom: std::collections::HashSet<ShapeId>,
    /// Whether zoom shapes show the slide background (ズームの背景: `p16:zoom/@showBg`).
    /// Shapes not present show background (default `true`). `false` makes the background transparent.
    pub shape_zoom_show_bg: std::collections::HashMap<ShapeId, bool>,
    /// Transition duration for zoom shapes, in milliseconds (ズームの継続時間: `p16:zoom/@dur`).
    /// Default is 1000ms.
    pub shape_zoom_durations: std::collections::HashMap<ShapeId, u32>,
    /// The shapes that are PowerPoint's ズーム objects (スライド/セクション/サマリー ズーム, `pslz:sldZm`, `psez:sectionZm`,
    /// `psuz:summaryZm`), by the picture shape that is their thumbnail (what the file's `mc:Fallback` draws).
    pub zoom_objects: std::collections::HashMap<ShapeId, ZoomObject>,
    /// Glue of connectors on the slide (`a:stCxn` / `a:endCxn`).
    pub shape_glues: std::collections::HashMap<ShapeId, Glue>,
    /// How text wraps round the pictures and videos (ibisOffice's own, `ibis_text`).
    pub ibis_wrap: std::collections::HashMap<ShapeId, crate::ObjectWrap>,
    /// The text boxes whose text ignores that wrap (回り込みを無視する).
    pub ibis_wrap_ignore: std::collections::HashSet<ShapeId>,
    /// The chains of text boxes (テキスト ボックスの連結).
    pub text_chains: Vec<crate::TextChain>,
}

/// オブジェクト（図形・画像・グラフ等）のセルに対する配置方式 (`editAs`).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ObjectPlacement {
    /// セルに合わせて移動やサイズ変更をする (`editAs="twoCell"`)
    #[default]
    MoveAndSize,
    /// セルに合わせて移動するがサイズ変更はしない (`editAs="oneCell"`)
    MoveOnly,
    /// セルに合わせて移動やサイズ変更をしない (`editAs="absolute"`)
    Free,
}

/// Alternative text for accessibility (`cNvPr/@descr`, `@title`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AltText {
    /// The title of the alternative text (`cNvPr/@title`).
    pub title: String,
    /// The detailed description (`cNvPr/@descr`).
    pub description: String,
}

/// A sound played during a slide transition (`p:sndAc`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransitionSound {
    /// Play a named sound effect (`p:stSnd/p:snd`).
    Play { name: String, loop_sound: bool },
    /// Stop any previously playing transition sound (`p:endSnd`).
    Stop,
}

/// A slide's transition (`p:transition`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transition {
    /// The effect, by its element's name (`fade`, `push`, `wipe`, and the
    /// PowerPoint 2010 ones such as `vortex`); empty for none (only the timing).
    pub effect: String,
    /// The effect's direction (`dir`: `l`, `r`, `u`, `d`, `horz`, `in`, …).
    pub direction: Option<String>,
    /// How long it takes, milliseconds.
    pub duration: u32,
    /// A click moves on to the next slide (`advClick`).
    pub on_click: bool,
    /// The show moves on by itself after this long (`advTm`), milliseconds.
    pub after: Option<u32>,
    /// Sound played with the transition (`p:sndAc`).
    pub sound: Option<TransitionSound>,
}

impl Transition {
    /// How long the slide show plays this transition, milliseconds: its `duration` when it has an effect that moves (a cut that is
    /// not through black, or no effect, does not), else 0. A `p14:dur` left on a transition with no effect is not time to wait
    /// (K0071: PowerPoint moves on `advTm` after the slide came in, the leftover is ignored).
    pub fn played_ms(&self) -> u32 {
        let plays = !self.effect.is_empty() && (self.effect != "cut" || self.direction.as_deref() == Some("thruBlk")) && self.duration > 0;
        if plays { self.duration } else { 0 }
    }

    /// The effects of the base schema (the others are PowerPoint 2010's, `p14:`).
    pub const BASE_EFFECTS: [&'static str; 21] = [
        "blinds", "checker", "circle", "comb", "cover", "cut", "diamond", "dissolve", "fade", "newsflash", "plus", "pull", "push", "random",
        "randomBar", "split", "strips", "wedge", "wheel", "wipe", "zoom",
    ];

    /// A transition of `effect` taking PowerPoint's usual time.
    pub fn new(effect: &str) -> Self {
        Self { effect: effect.to_string(), direction: None, duration: 700, on_click: true, after: None, sound: None }
    }
}

impl Slide {
    pub fn new(id: SlideId) -> Self {
        Self { id, shapes: Vec::new(), groups: Vec::new(), background: Fill::Solid(Color::WHITE), backdrop: Vec::new(), size: None, name: None, layout: None, attached: Default::default(), placeholders: Default::default(), hidden: false, notes: String::new(), notes_shapes: Vec::new(), transition: None, transition_sound: None, animations: Vec::new(), comments: Vec::new(), shape_names: Default::default(), hidden_shapes: Default::default(), hide_backdrop: false, guides: Vec::new(), shape_links: Default::default(), group_links: Default::default(), shape_link_tooltips: Default::default(), aspect_locked: Default::default(), shape_alt_texts: Default::default(), decorative_shapes: Default::default(), shape_placements: Default::default(), shape_prints: Default::default(), shape_two_cell: Default::default(), shape_anchors: Default::default(), shape_formulas: Default::default(), shape_return_to_zoom: Default::default(), shape_zoom_show_bg: Default::default(), shape_zoom_durations: Default::default(), zoom_objects: Default::default(), shape_glues: Default::default(), ibis_wrap: Default::default(), ibis_wrap_ignore: Default::default(), text_chains: Vec::new() }
    }

    /// A new empty slide following `layout`, as PowerPoint's "New Slide"
    /// makes it (its empty placeholders are not shapes of the model).
    pub fn from_layout(id: SlideId, layout: &Layout) -> Self {
        Self { background: layout.background.clone(), backdrop: layout.backdrop.clone(), layout: Some(layout.id), ..Self::new(id) }
    }

    /// Remove deleted leaves and groups made empty by that deletion.
    /// Original empty groups are retained; this does not change child order.
    pub fn live_groups(&self,groups:&[ShapeGroup])->Vec<ShapeGroup> {
        crate::shape_group::live_groups(groups, &|id| self.shape(id).is_some())
    }

    /// A hierarchy names each live leaf once; empty original groups may exist.
    pub fn valid_groups(&self,groups:&[ShapeGroup])->bool {
        fn visit(slide:&Slide,group:&ShapeGroup,ids:&mut std::collections::HashSet<u32>,leaves:&mut std::collections::HashSet<ShapeId>)->bool {
            // Groups nested deeper than `MAX_PARSE_DEPTH` are refused (every way to make a group nest ends here; GitHub issues #350, #351).
            let Some(_depth)=crate::depth::Depth::enter() else {return false};
            let Some(id)=group.native_id.parse::<u32>().ok().filter(|&id|id>0) else {return false};
            if !ids.insert(id) || !group.name.chars().all(|c|matches!(c,'\t'|'\n'|'\r') || (c>=' ' && c!='\u{fffe}' && c!='\u{ffff}')) {return false;}
            group.children.iter().all(|child|match child {GroupMember::Shape(id)=>slide.shape(*id).is_some()&&!slide.is_attached(*id)&&leaves.insert(*id),GroupMember::Group(inner)=>visit(slide,inner,ids,leaves)})
        }
        let mut ids=std::collections::HashSet::new();let mut leaves=std::collections::HashSet::new();groups.iter().all(|g|visit(self,g,&mut ids,&mut leaves))
    }

    pub fn shape(&self, id: ShapeId) -> Option<&Shape> {
        self.shapes.iter().find(|s| s.id == id)
    }

    /// The backdrop drawn: none when hidden ([`Slide::hide_backdrop`]).
    pub fn shown_backdrop(&self) -> &[Shape] {
        if self.hide_backdrop { &[] } else { &self.backdrop }
    }

    /// Whether `shape` on a worksheet slide is collapsed to zero effective width or height by hidden
    /// rows/columns/outline/filter (#439 D3).
    pub fn is_shape_collapsed(&self, shape: &Shape) -> bool {
        crate::sheet_anchor::is_shape_collapsed(self, shape)
    }

    /// The shapes drawn: all but those hidden ([`Slide::hidden_shapes`]) or collapsed on a worksheet ([`Slide::is_shape_collapsed`]).
    pub fn shown_shapes(&self) -> impl Iterator<Item = &Shape> {
        self.shapes.iter().filter(|s| !self.hidden_shapes.contains(&s.id) && !self.is_shape_collapsed(s))
    }

    /// Capture missing worksheet cell anchors before a row/column edit (#439 D1).
    pub fn ensure_sheet_anchors(&mut self) {
        crate::sheet_anchor::ensure_sheet_anchors(self);
    }

    /// Resolve every anchored worksheet shape's frame from its preserved [`Slide::shape_anchors`] (#439 D1).
    pub fn sync_anchored_shapes(&mut self) {
        crate::sheet_anchor::sync_anchored_shapes(self);
    }

    pub fn shape_index(&self, id: ShapeId) -> Option<usize> {
        self.shapes.iter().position(|s| s.id == id)
    }

    /// The topmost shape under `p` (a shape attached to another one is
    /// part of it: see [`Slide::attached`]).
    pub fn hit_test(&self, p: EmuPoint) -> Option<ShapeId> {
        self.shown_shapes().collect::<Vec<_>>().into_iter().rev().filter(|s| !self.is_attached(s.id)).find(|s| s.frame.contains(p)).map(|s| s.id)
    }

    /// Whether `id` is part of another shape (see [`Slide::attached`]).
    pub fn is_attached(&self, id: ShapeId) -> bool {
        self.attached.values().any(|ids| ids.contains(&id))
    }

    /// The shapes attached to `id` that are on the slide.
    pub fn attached_to(&self, id: ShapeId) -> Vec<ShapeId> {
        self.attached.get(&id).map(|ids| ids.iter().copied().filter(|a| self.shape(*a).is_some()).collect()).unwrap_or_default()
    }
}

/// A PowerPoint section, with members in presentation order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub id: String,
    pub name: String,
    pub slides: Vec<SlideId>,
}

/// 書き込みパスワード (the password to modify: `p:modifyVerifier` of a presentation, `fileSharing` of a workbook,
/// `w:writeProtection` of a document): how the password was hashed and the hash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModifyVerifier {
    /// The hash's number (`cryptAlgorithmSid`: 4 SHA-1, 12 SHA-256, 13 SHA-384, 14 SHA-512; another number is read but cannot be checked).
    /// `LEGACY_SID` (0): the old 16-bit hash (`reservationPassword` of `fileSharing`), `hash` is its 4 hex digits and `salt` is empty.
    pub algorithm_sid: u32,
    pub spin_count: u32,
    /// Base64, as in the file (`saltData`, `hashData`).
    pub salt: String,
    pub hash: String,
}

impl ModifyVerifier {
    /// `algorithm_sid` of the old 16-bit hash.
    pub const LEGACY_SID: u32 = 0;
}

/// What a file says about a typeface that decides what Word, Excel and PowerPoint draw it with when the PC does not have it. They do not look
/// at the typeface's name (a Mincho or a Gothic in it) but at these (`tasks/doc/m56-missing-font-standins.md`): Excel at the `family` of the
/// font, PowerPoint at the `charset` of its `a:ea`, Word at the `w:charset` of its font table (`FontTableEntry`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TypefaceTraits {
    /// Excel's font family (`font/family`, BIFF `bFamily`): 1 Roman, 2 Swiss, 3 Modern, 4 Script, 5 Decorative; `None`: the font has none.
    pub family: Option<u8>,
    /// The character set (`a:ea/@charset`: -128 is Shift-JIS; BIFF `bCharSet`: 128).
    pub charset: Option<i16>,
}

/// What a PDF opened with its password keeps (GitHub issue #352): the encrypted file, and what the password lets a reader do (the owner password allows everything).
#[derive(Clone, PartialEq, Eq)]
pub struct PdfProtection {
    /// The file as it was read: encrypted. A copy of the file is these bytes.
    pub original: std::sync::Arc<[u8]>,
    /// The password the file was opened with (the file is written encrypted again with it).
    pub password: String,
    pub print: bool,
    /// Change the file (nothing in the window changes a PDF yet).
    pub modify: bool,
    /// Copy text and pictures out (copy, the text and Markdown conversions, the pictures of the pages).
    pub copy: bool,
    pub annotate: bool,
}

// `Debug` by hand: the bytes through `DebugBytes` (#350).
impl std::fmt::Debug for PdfProtection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PdfProtection")
            .field("original", &crate::command::DebugBytes(&self.original))
            .field("password", &self.password)
            .field("print", &self.print)
            .field("modify", &self.modify)
            .field("copy", &self.copy)
            .field("annotate", &self.annotate)
            .finish()
    }
}

/// Summary of items approximated or skipped while importing a foreign document format (e.g. WordPerfect #377 R2/R7/R8).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportNotice {
    /// Characters replaced with U+FFFD because no Unicode mapping was found (R2).
    pub unmapped_chars: usize,
    /// Embedded images that could not be imported (unsupported/corrupt/oversized; R7).
    pub skipped_images: usize,
    /// Non-image features outside the import scope, as `(feature_key, count)` (R8).
    pub skipped_features: Vec<(&'static str, usize)>,
}

impl ImportNotice {
    /// Whether nothing was skipped or replaced.
    pub fn is_empty(&self) -> bool {
        self.unmapped_chars == 0 && self.skipped_images == 0 && self.skipped_features.is_empty()
    }

    /// Record one skipped non-image feature by its stable key (`"header"`, `"footer"`, `"footnote"`, etc.).
    pub fn record_feature(&mut self, key: &'static str) {
        if let Some((_, count)) = self.skipped_features.iter_mut().find(|(k, _)| *k == key) {
            *count = count.saturating_add(1);
        } else {
            self.skipped_features.push((key, 1));
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Presentation {
    pub slide_size: EmuSize,
    pub slides: Vec<Slide>,
    pub sections: Vec<Section>,
    pub media: Vec<Media>,
    pub fonts: Vec<EmbeddedFont>,
    /// フォントの代替（フォント代替マップ: 要求フォント名 -> 代替フォント名）。
    pub font_substitutions: std::collections::BTreeMap<String, String>,
    /// What the file says about each typeface it names that decides what draws it when the PC does not have it (`TypefaceTraits`):
    /// read, not written (the file keeps its own).
    pub typeface_traits: std::collections::BTreeMap<String, TypefaceTraits>,
    /// A flowing document (Word), laid out into the slides as pages by the
    /// viewer.
    pub flow: Option<std::sync::Arc<crate::flow::FlowDocument>>,
    /// A workbook's (Excel's) own things beside its worksheets.
    pub workbook: Option<std::sync::Arc<crate::sheet::Workbook>>,
    /// The slide masters the layouts follow.
    pub masters: Vec<Master>,
    /// The notes page's size (`p:notesSz`).
    pub notes_size: EmuSize,
    /// What the notes pages carry in their header, date, footer and number.
    pub notes_marks: NotesMarks,
    /// Where the notes master puts those four (`hdr`, `dt`, `ftr`, `sldNum`).
    pub notes_frames: Vec<(String, EmuRect)>,
    /// The slide layouts a presentation's slides can follow.
    pub layouts: Vec<Layout>,
    /// The theme's fonts, for text with no typeface of its own (`None`:
    /// the app's default font).
    pub theme_fonts: Option<crate::text::ThemeFonts>,
    /// The theme's colour scheme (`dk1`, `lt1`, `dk2`, `lt2`, `accent1`…
    /// `accent6`, `hlink`, `folHlink`; presentations).
    pub theme_colors: Vec<(String, crate::drawing::Rgb)>,
    /// The theme's format / effect scheme name (`a:fmtScheme/@name`, e.g. "Office", "Aspect", "Metro", etc.).
    pub theme_effects: Option<String>,
    /// The number of the first slide, for slide number fields
    /// (`p:presentation/@firstSlideNum`).
    pub first_slide_number: usize,
    /// ヘッダーとフッター's marks for the whole presentation.
    pub header_footer: HeaderFooterMarks,
    /// How the layouts and masters in the model differ from their parts in
    /// the file (スライドのサイズを拡大縮小したとき): a writer scales the
    /// parts the same way.
    pub layout_scale: LayoutScale,
    /// The guides of the normal view (`p15:sldGuideLst` of `presentation.xml`).
    pub guides: Vec<SlideGuide>,
    /// グリッドとガイドの設定 (`viewProps.xml`: `p:gridSpacing`, `p:cSldViewPr@snapToGrid|snapToObjects|showGuides`). Not part of the
    /// model's equality (a view setting is not an edit); the saving compares it with what was read.
    pub view_grid: ViewGrid,
    /// The zoom the file was saved at, in percent (a document's `w:zoom/@w:percent` of `settings.xml`, a presentation's slide view scale
    /// `p:scale` of `viewProps.xml`), or the zoom the window has been put at since: written by the saving when it differs from what was read.
    /// Not part of the model's equality (a zoom is not an edit).
    pub view_zoom: Option<u16>,
    /// The file asks to be opened fitted to the window: a document's `w:zoom/@w:val` of `bestFit`, `fullPage` or `textFit`. (A presentation is not read
    /// at its slide view's scale (`p:cViewPr`): PowerPoint opens it fitted whatever `varScale` and `scale` say.) Not part of the equality.
    pub view_fit: bool,
    /// How the notes pane stands when the file is opened (`normalViewPr` of `viewProps.xml`): read, not written (the file keeps its own).
    pub notes_pane: NotesPaneOpening,
    /// What the user did to the notes pane (moved its border, hid or showed it), written to `normalViewPr`; None: not touched, the file keeps its own.
    pub notes_pane_save: Option<NotesPaneSave>,
    /// How the slide list stands when the file is opened (`normalViewPr` of `viewProps.xml`, #356).
    pub slide_list: SlideListView,
    /// What the user did to the slide list (hid, showed or widened it), written to `normalViewPr`; None: not touched, the file keeps its own.
    pub slide_list_save: Option<SlideListView>,
    /// スライド ショーの設定 (`p:showPr`).
    pub show_properties: ShowProperties,
    /// 目的別スライド ショーのリスト (`p:custShowLst`).
    pub custom_shows: Vec<CustomShow>,
    /// 最終版としてマーク（PowerPoint の「最終版にする」: `docProps/custom.xml` の `_MarkAsFinal`）。
    pub mark_as_final: bool,
    /// 読み取り専用を推奨（PowerPoint の「読み取り専用を推奨」: `p1710:readonlyRecommended`）。
    pub read_only_recommended: bool,
    /// The file was read from an old binary format (.xls, .ppt, .pps, .pot, .doc, .dot): set by the reader, not written. The
    /// window shows the compatibility bar (and asks for a new .xlsx / .pptx on saving) while it is true.
    pub opened_from_legacy: bool,
    /// Non-fatal import notice populated by foreign document importers (not saved to OOXML; #377 R2/R7/R8).
    pub import_notice: ImportNotice,
    /// External HTTP(S) resources detected when opening an `.eml` email file (K0260 R9–R12).
    /// Never fetched automatically on open; populated for InfoBar "Load Resources" and ignored by model equality.
    pub external_resources: Vec<ExternalResourceRef>,
    /// The CMYK mode of the file (ibisOffice's own; `cmyk`): on or off, the profile's name and the colours given as CMYK.
    pub cmyk: crate::cmyk::CmykMode,
    /// ibisOffice's own features PowerPoint does not have (text wrap round pictures and videos, linked text boxes) are on for
    /// this file (the user answered the question once; saved in `presentation.xml`'s `p:extLst`, PowerPoint ignores it).
    pub ibis_extensions: bool,
    /// 書き込みパスワード（`p:modifyVerifier`）: the hash of the password to modify the file.
    pub modify_verifier: Option<ModifyVerifier>,
    /// ドキュメント プロパティ（タイトル・作成者・カスタムプロパティ等: `docProps/core.xml`, `docProps/app.xml`, `docProps/custom.xml`）.
    pub properties: crate::flow::DocProperties,
    /// 既定の図形・線の書式（PowerPoint の「既定の図形に設定」「既定の線に設定」: `ppt/theme/theme1.xml` の `<a:objectDefaults>`）。
    pub object_defaults: ObjectDefaults,
    /// フォトアルバムの設定 (`p:photoAlbum`)。
    pub photo_album: Option<PhotoAlbum>,
    /// Raw PDF bytes when opened as a PDF document (`Kind::Pdf`).
    pub pdf_bytes: Option<std::sync::Arc<[u8]>>,
    /// A PDF opened with its password (GitHub issue #352): `pdf_bytes` is the file read in the clear (the viewer reads the pages from it), this keeps the file as it
    /// was (encrypted, written back as it is) and what the password allows.
    pub pdf_protection: Option<PdfProtection>,
    /// The diagram when opened or made as a drawing (`Kind::Diagram`, #292): the one page of shapes and connectors (`crate::diagram`).
    pub diagram: Option<std::sync::Arc<crate::diagram::Diagram>>,
    /// A presentation opened from a Marp Markdown file (GitHub #404): the file's text and where each slide came from, so that saving it as Markdown
    /// writes the slides that were not changed as they were. Not a part of a .pptx.
    pub marp: Option<std::sync::Arc<crate::marp::MarpOrigin>>,
    next_id: u64,
}

/// External HTTP(S) resource reference detected in an `.eml` email or Markdown file (K0260 R9–R12 / K0188 R5-6).
/// Policy is explicit per entry: `.eml` uses `auto_load = false` (zero network requests until user InfoBar click),
/// while Markdown `<img>` uses `auto_load = true` (automatic safe fetch via the shared `eml_fetch` pipeline).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalResourceRef {
    /// Canonical `http://` or `https://` URL (protocol-relative `//...` normalized to `https://...`).
    pub url: String,
    /// Placeholder picture `MediaId` in [`Presentation::media`] for inline `<img>` elements (replaced in place on load).
    pub placeholder_media: Option<MediaId>,
    /// Optional `alt` text from the HTML tag.
    pub alt: String,
    /// Whether this resource has been loaded (or attempted for auto-load).
    pub loaded: bool,
    /// Whether this resource is eligible for automatic fetch on open (`true` for Markdown `<img>`, `false` for `.eml`).
    pub auto_load: bool,
    /// Explicit HTML `width` attribute in EMU (preserved instead of overwritten when the fetched image replaces the placeholder).
    pub explicit_width: Option<Emu>,
    /// Explicit HTML `height` attribute in EMU (preserved instead of overwritten when the fetched image replaces the placeholder).
    pub explicit_height: Option<Emu>,
}

/// How the notes pane stands when a presentation is opened, as PowerPoint's normal view keeps it (`p:normalViewPr` of
/// `viewProps.xml`: `restoredTop@sz`, the slide pane's share in 1/1000 %, and `horzBarState`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NotesPaneOpening {
    /// A thin strip (about 5%): no `viewProps.xml`, no `normalViewPr`, or a slide pane of 95% or more. PowerPoint's own default.
    #[default]
    Folded,
    /// Open, this many percent of the slide and notes panes together (100 less the slide pane's share); the screen keeps it within its least
    /// heights of the two panes.
    Open(u8),
    /// No notes pane (`horzBarState="maximized"`: the slide pane takes all).
    Hidden,
}

/// What the saving writes into `p:normalViewPr` of `viewProps.xml` after the user touched the notes pane, as PowerPoint 365 writes it
/// (tasks/doc/m101-softedge-1b-notes-pane.md, (3)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotesPaneSave {
    /// The border was moved: `restoredTop@sz` is the slide pane's share in 1/1000 % (rounded to a pixel of the pane), `autoAdjust="0"`,
    /// and `horzBarState` goes.
    Moved(u32),
    /// The border was taken to the top (the notes pane the largest): `horzBarState="minimized"`. `restoredTop` is the border as it stood before
    /// (PowerPoint: the last position that was neither minimized nor hidden; tasks/doc/m114-pptx-notes-pane-save.md): `Some(share)` (1/1000 %)
    /// when the border had been moved (written with `autoAdjust="0"`), None: the file's own.
    Minimized(Option<u32>),
    /// The notes pane was hidden (or the border taken down until the notes pane would be under half its least height): `horzBarState="maximized"`, `restoredTop` as
    /// for `Minimized`.
    Maximized(Option<u32>),
    /// The notes pane was shown again without moving the border: no `horzBarState`, `restoredTop` as it was.
    Shown,
}

/// The slide list (the thumbnails or the outline, left of the slide) in `p:normalViewPr` of `viewProps.xml` (#356), as PowerPoint 365 keeps it: hidden is
/// `vertBarState="minimized"`; the width the user gave it is `restoredLeft@sz`, its share of the window in 1/1000 %, with `autoAdjust="0"` (a width
/// PowerPoint sets itself, without `autoAdjust="0"`, is not read: the screen's own width stays).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SlideListView {
    pub hidden: bool,
    pub width_share: Option<u32>,
}

impl NotesPaneOpening {
    /// The opening state `normalViewPr`'s `restoredTop@sz` (1/1000 %) and `horzBarState` say (tasks/doc/m96-pptx-m74-fixes-check.md, (4)):
    /// `minimized` asks for the largest notes pane (`Open(100)`), `maximized` hides it; otherwise the slide pane is `restoredTop` and the
    /// notes pane open unless that is 95% or more (PowerPoint's thin strip). How small the slide pane may go is the screen's own rule
    /// (the application's least heights of the panes), not the file's: the share is not limited here.
    pub fn from_view(restored_top: Option<i64>, horz_bar_state: Option<&str>) -> Self {
        match horz_bar_state {
            Some("maximized") => return Self::Hidden,
            Some("minimized") => return Self::Open(100),
            _ => {}
        }
        match restored_top {
            // The share is rounded to a whole percent first (PowerPoint's own 94606 is 95).
            Some(sz) if (sz.max(0) + 500) / 1000 < 95 => Self::Open((100 - ((sz.max(0) + 500) / 1000).min(100)) as u8),
            _ => Self::Folded,
        }
    }
}

impl Presentation {
    /// Effective theme fonts for this document/workbook/presentation (`workbook.theme_fonts`
    /// when present on a workbook, otherwise `self.theme_fonts`).
    pub fn effective_theme_fonts(&self) -> Option<&crate::text::ThemeFonts> {
        self.workbook
            .as_ref()
            .and_then(|w| w.theme_fonts.as_ref())
            .or(self.theme_fonts.as_ref())
    }

    /// Whether `other` has the same content as `self` in everything a presentation file holds (the layouts and masters, whose
    /// renaming and copying the saving looks at itself, and a document's or a workbook's own models aside).
    ///
    /// Every field is named here: compared, or listed as one the saving does not write from here. A field added to the model does
    /// not compile until it is put in one of the two, so an edit to it cannot be left out of the saving.
    pub fn same_saved_content(&self, other: &Presentation) -> bool {
        let Presentation {
            // Compared: what the file holds.
            slide_size,
            slides,
            sections,
            fonts,
            font_substitutions,
            theme_fonts,
            theme_colors,
            theme_effects,
            first_slide_number,
            header_footer,
            notes_marks,
            layout_scale,
            guides,
            notes_pane_save,
            slide_list_save,
            show_properties,
            custom_shows,
            mark_as_final,
            read_only_recommended,
            cmyk,
            ibis_extensions,
            modify_verifier,
            properties,
            object_defaults,
            photo_album,
            // Looked at by the saving itself: layouts and masters (renamed, copied, deleted), a document's flow, a workbook.
            layouts: _,
            masters: _,
            flow: _,
            workbook: _,
            pdf_bytes: _,
            pdf_protection: _,
            diagram: _,
            // Not written to a .pptx: where a Marp deck came from (its Markdown is written by its own writer).
            marp: _,
            // Not written: what the file says about its typefaces; where the file was read from; the media are the slides' (compared through them); the notes master's size and frames; a counter.
            media: _,
            typeface_traits: _,
            notes_size: _,
            notes_frames: _,
            next_id: _,
            opened_from_legacy: _,
            import_notice: _,
            external_resources: _,
            // Not written: how the notes pane stood when the file was opened (the saving leaves `viewProps.xml`'s `normalViewPr` as it is).
            notes_pane: _,
            slide_list: _,
            // Not compared: the window's zoom is not an edit (the saving compares it with what was read).
            view_zoom: _,
            view_fit: _,
            view_grid: _,
        } = self;
        *slide_size == other.slide_size
            && *slides == other.slides
            && *sections == other.sections
            && *fonts == other.fonts
            && *font_substitutions == other.font_substitutions
            && *theme_fonts == other.theme_fonts
            && *theme_colors == other.theme_colors
            && *theme_effects == other.theme_effects
            && *first_slide_number == other.first_slide_number
            && *header_footer == other.header_footer
            && *notes_marks == other.notes_marks
            && *layout_scale == other.layout_scale
            && *guides == other.guides
            && *notes_pane_save == other.notes_pane_save
            && *slide_list_save == other.slide_list_save
            && *show_properties == other.show_properties
            && *custom_shows == other.custom_shows
            && *mark_as_final == other.mark_as_final
            && *read_only_recommended == other.read_only_recommended
            && *cmyk == other.cmyk
            && *ibis_extensions == other.ibis_extensions
            && *modify_verifier == other.modify_verifier
            && *properties == other.properties
            && *object_defaults == other.object_defaults
            && *photo_album == other.photo_album
    }
}

/// グリッドとガイドの設定（PowerPoint の「グリッドとガイド」）。`viewProps.xml` の `p:gridSpacing`（EMU）と
/// `p:cSldViewPr` の `snapToGrid`・`snapToObjects`・`showGuides`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewGrid {
    /// The grid's spacing (`p:gridSpacing@cx|cy`, EMU).
    pub spacing: EmuSize,
    /// オブジェクトをグリッドに合わせる (`snapToGrid`).
    pub snap_to_grid: bool,
    /// 他のオブジェクトに合わせる (`snapToObjects`).
    pub snap_to_objects: bool,
    /// ガイドを表示 (`showGuides`).
    pub show_guides: bool,
}

impl ViewGrid {
    /// PowerPoint's own spacing: 1/12 inch (`<p:gridSpacing cx="76200" cy="76200"/>`).
    pub const DEFAULT_SPACING: i64 = 76_200;
    /// The least and the most a spacing is in the dialog (limits ibisOffice puts: 0.03 cm to 14.2 cm; a file's own value is kept as it is).
    pub const MIN_SPACING: i64 = 10_800;
    pub const MAX_SPACING: i64 = 5_112_000;
}

impl Default for ViewGrid {
    fn default() -> Self {
        Self { spacing: EmuSize::new(Self::DEFAULT_SPACING, Self::DEFAULT_SPACING), snap_to_grid: false, snap_to_objects: false, show_guides: false }
    }
}

/// 既定の図形・線の書式設定（`<a:objectDefaults>`）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObjectDefaults {
    pub shape: Option<ShapeDefault>,
    pub line: Option<Stroke>,
    /// テキスト ボックスの既定（`<a:txDef>`）: what the next text box drawn has.
    pub text_box: Option<ShapeDefault>,
}

impl ObjectDefaults {
    /// A text box just made, with the look of 既定のテキスト ボックス (`a:txDef`): the text's style, where it sits, its margins and wrapping;
    /// a fill or an outline makes it a rectangle with text (as a presentation stores a text box that has them). Without a definition: as it is.
    pub fn apply_to_text_box(&self, mut shape: Shape) -> Shape {
        let (Some(d), ShapeKind::TextBox(body)) = (&self.text_box, &mut shape.kind) else { return shape };
        body.style = d.text.clone();
        body.anchor = d.anchor;
        body.insets = d.insets;
        body.wrap = d.wrap;
        if d.fill != Fill::None || d.stroke.is_some() {
            let mut auto = AutoShape::text_box(d.fill.clone(), body.clone());
            auto.stroke = d.stroke.clone();
            auto.shadow = d.shadow;
            auto.glow = d.glow;
            auto.reflection = d.reflection;
            auto.soft_edge = d.soft_edge;
            shape.kind = ShapeKind::Auto(auto);
        }
        shape
    }
}

/// 既定の図形の書式（`<a:spDef>`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShapeDefault {
    pub fill: Fill,
    pub stroke: Option<Stroke>,
    pub text: TextStyle,
    pub shadow: Option<crate::Shadow>,
    pub glow: Option<(Color, i64)>,
    pub reflection: Option<crate::Reflection>,
    pub soft_edge: Option<i64>,
    /// Where the text sits in the shape (`a:bodyPr@anchor`), the margins round it (`lIns`, `tIns`, `rIns`, `bIns`) and whether lines wrap (`wrap`).
    pub anchor: crate::VerticalAnchor,
    pub insets: crate::Insets,
    pub wrap: bool,
}

/// A custom slide show (目的別スライド ショー, `<p:custShow>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomShow {
    /// The unique numeric identifier (`id="..."`).
    pub id: u32,
    /// The display name of this custom show (`name="..."`).
    pub name: String,
    /// The slides included in this custom show, in presentation order.
    pub slides: Vec<SlideId>,
}

/// フォトアルバムのレイアウト種別 (`ST_PhotoAlbumLayout`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PhotoAlbumLayout {
    #[default]
    FitToSlide,
    OnePic,
    TwoPic,
    FourPic,
    OnePicTitle,
    TwoPicTitle,
    FourPicTitle,
}

impl PhotoAlbumLayout {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::FitToSlide => "fitToSlide",
            Self::OnePic => "1pic",
            Self::TwoPic => "2pic",
            Self::FourPic => "4pic",
            Self::OnePicTitle => "1picTitle",
            Self::TwoPicTitle => "2picTitle",
            Self::FourPicTitle => "4picTitle",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "fitToSlide" => Some(Self::FitToSlide),
            "1pic" => Some(Self::OnePic),
            "2pic" => Some(Self::TwoPic),
            "4pic" => Some(Self::FourPic),
            "1picTitle" => Some(Self::OnePicTitle),
            "2picTitle" => Some(Self::TwoPicTitle),
            "4picTitle" => Some(Self::FourPicTitle),
            _ => None,
        }
    }

    pub fn pictures_per_slide(&self) -> usize {
        match self {
            Self::FitToSlide | Self::OnePic | Self::OnePicTitle => 1,
            Self::TwoPic | Self::TwoPicTitle => 2,
            Self::FourPic | Self::FourPicTitle => 4,
        }
    }

    pub fn has_title(&self) -> bool {
        matches!(self, Self::OnePicTitle | Self::TwoPicTitle | Self::FourPicTitle)
    }
}

/// フォトアルバムの枠の形状 (`ST_PhotoAlbumFrameShape`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PhotoAlbumFrame {
    #[default]
    FrameStyle1, // 長方形 (Rectangle)
    FrameStyle2, // 角丸長方形 (Rounded Rectangle)
    FrameStyle3, // 単純な枠、白 (Simple Frame, White)
    FrameStyle4, // 単純な枠、黒 (Simple Frame, Black)
    FrameStyle5, // 二重枠、黒 (Compound Frame, Black)
    FrameStyle6, // 中心の影、四角形 (Center Shadow Rectangle)
    FrameStyle7, // ソフト エッジ四角形 (Soft Edge Rectangle)
}

impl PhotoAlbumFrame {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::FrameStyle1 => "frameStyle1",
            Self::FrameStyle2 => "frameStyle2",
            Self::FrameStyle3 => "frameStyle3",
            Self::FrameStyle4 => "frameStyle4",
            Self::FrameStyle5 => "frameStyle5",
            Self::FrameStyle6 => "frameStyle6",
            Self::FrameStyle7 => "frameStyle7",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "frameStyle1" => Some(Self::FrameStyle1),
            "frameStyle2" => Some(Self::FrameStyle2),
            "frameStyle3" => Some(Self::FrameStyle3),
            "frameStyle4" => Some(Self::FrameStyle4),
            "frameStyle5" => Some(Self::FrameStyle5),
            "frameStyle6" => Some(Self::FrameStyle6),
            "frameStyle7" => Some(Self::FrameStyle7),
            _ => None,
        }
    }
}

/// フォトアルバムの設定 (`p:photoAlbum`)。
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PhotoAlbum {
    /// すべての写真を白黒で表示 (`bw="1"`)。
    pub bw: bool,
    /// すべての写真の下にキャプションを表示 (`showCaptions="1"`)。
    pub show_captions: bool,
    /// 写真のレイアウト (`layout`)。
    pub layout: PhotoAlbumLayout,
    /// 枠の形状 (`frame`)。
    pub frame: PhotoAlbumFrame,
}

/// The presentation show type (スライド ショーの種類).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ShowType {
    /// 発表者として使用する (フル スクリーン / 発表者ツール, <p:present/>).
    #[default]
    Presenter,
    /// 個人として閲覧する (ウィンドウ表示, <p:browse/>).
    Browse,
    /// キオスク端末で表示する (フル スクリーン・自動リスタート, <p:kiosk/>).
    Kiosk {
        /// 自動再起動までの時間（ミリ秒、既定は 300,000 = 5分）。None の場合は属性なしまたは既定値。
        restart: Option<u32>,
    },
}

/// The slide range to show (表示するスライド).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ShowSlideRange {
    /// すべてのスライド (<p:sldAll/>).
    #[default]
    All,
    /// 指定範囲 (<p:sldRg st="..." end="..."/>, 1-based index).
    Range {
        start: usize,
        end: usize,
    },
    /// 目的別スライド ショー (<p:custShow id="..."/>).
    Custom(u32),
}

/// Presentation show properties (`p:showPr`, スライド ショーの設定).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShowProperties {
    /// スライド ショーの種類 (<p:present/>, <p:browse/>, <p:kiosk/>).
    pub show_type: ShowType,
    /// Esc キーが押されるまで繰り返す (`loop="1"`).
    pub loop_continuously: bool,
    /// ナレーションなしで再生する (`showNarration="0"` なら false).
    pub show_narration: bool,
    /// アニメーションなしで再生する (`showAnimation="0"` なら false).
    pub show_animation: bool,
    /// タイミングを使用する (`useTimings="0"` なら false).
    pub use_timings: bool,
    /// 表示するスライド (<p:sldAll/>, <p:sldRg/>, <p:custShow/>).
    pub slide_range: ShowSlideRange,
    /// ペンの色 (<p:penClr>).
    pub pen_color: Option<crate::drawing::Rgb>,
}

impl Default for ShowProperties {
    fn default() -> Self {
        Self {
            show_type: ShowType::Presenter,
            loop_continuously: false,
            show_narration: true,
            show_animation: true,
            use_timings: true,
            slide_range: ShowSlideRange::All,
            pen_color: None,
        }
    }
}

/// A scaling of the slide canvas's contents: `x' = x * ppm / 1 000 000 +
/// dx` (and the same for `y`), sizes by `ppm` only. The identity is the
/// default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutScale {
    pub ppm: i64,
    pub dx: i64,
    pub dy: i64,
}

impl Default for LayoutScale {
    fn default() -> Self {
        Self { ppm: 1_000_000, dx: 0, dy: 0 }
    }
}

impl LayoutScale {
    pub fn is_identity(&self) -> bool {
        *self == Self::default()
    }
    fn scale(&self, v: i64) -> i64 {
        (v as i128 * self.ppm as i128 / 1_000_000) as i64
    }
    pub fn rect(&self, r: EmuRect) -> EmuRect {
        EmuRect { x: self.scale(r.x) + self.dx, y: self.scale(r.y) + self.dy, width: self.scale(r.width), height: self.scale(r.height) }
    }
    /// This scaling, then `next`.
    pub fn then(&self, next: LayoutScale) -> LayoutScale {
        LayoutScale { ppm: (self.ppm as i128 * next.ppm as i128 / 1_000_000) as i64, dx: next.scale(self.dx) + next.dx, dy: next.scale(self.dy) + next.dy }
    }
    /// The scaling that fits (`maximize`: fills) `from` into `to`, centred.
    pub fn between(from: EmuSize, to: EmuSize, maximize: bool) -> LayoutScale {
        let (sx, sy) = (to.width as f64 / from.width as f64, to.height as f64 / from.height as f64);
        let k = if maximize { sx.max(sy) } else { sx.min(sy) };
        let ppm = (k * 1_000_000.0).round() as i64;
        let dx = ((to.width as f64 - from.width as f64 * k) / 2.0).round() as i64;
        let dy = ((to.height as f64 - from.height as f64 * k) / 2.0).round() as i64;
        LayoutScale { ppm, dx, dy }
    }
}

impl Slide {
    /// The slide with its shapes and backdrop scaled.
    pub fn scaled(&self, by: LayoutScale) -> Slide {
        let mut s = self.clone();
        for shape in s.shapes.iter_mut().chain(s.backdrop.iter_mut()) {
            shape.frame = by.rect(shape.frame);
        }
        s
    }
}

impl Layout {
    pub fn scaled(&self, by: LayoutScale) -> Layout {
        let mut l = self.clone();
        for shape in &mut l.backdrop {
            shape.frame = by.rect(shape.frame);
        }
        for p in l.placeholders.iter_mut().chain(l.master_placeholders.iter_mut()) {
            if let Some(pl) = &mut p.placement {
                pl.0 = by.rect(pl.0);
            }
        }
        l
    }
}

/// ヘッダーとフッター's marks for the whole presentation (what PowerPoint's
/// すべてに適用 writes): whether title slides show the date, footer and
/// slide number (`p:presentation/@showSpecialPlsOnTitleSld`), and which of
/// them the masters show (their `p:hf`). They decide nothing drawn; the
/// slides' own placeholders do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeaderFooterMarks {
    pub on_title_slides: bool,
    pub header: bool,
    pub date: bool,
    pub footer: bool,
    pub number: bool,
}

/// The date on the notes pages (ノートと配布資料のヘッダーとフッター).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotesDate {
    /// 自動的に更新: a field, with the text it showed when it was made.
    Auto(String),
    /// 固定: the text typed.
    Fixed(String),
}

/// What the notes pages carry in their header, date, footer and page
/// number placeholders (ヘッダーとフッター > ノートと配布資料).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NotesMarks {
    pub header: Option<String>,
    pub date: Option<NotesDate>,
    pub footer: Option<String>,
    pub number: bool,
}

impl NotesMarks {
    /// Whether the notes pages carry nothing.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl Default for HeaderFooterMarks {
    fn default() -> Self {
        Self { on_title_slides: true, header: true, date: true, footer: true, number: true }
    }
}

impl Presentation {
    /// The size of `slide`: its own, or the presentation's.
    pub fn size_of(&self, slide: &Slide) -> EmuSize {
        slide.size.unwrap_or(self.slide_size)
    }

    /// Sections cover the slide list in order; empty sections are permitted.
    pub fn valid_sections(&self, sections: &[Section]) -> bool {
        if sections.is_empty() {return true;}
        let mut ids=std::collections::HashSet::new();
        sections.iter().all(|section| {
            let id=section.id.as_bytes();
            id.len()==38 && id[0]==b'{' && id[37]==b'}'
                && id[1..37].iter().enumerate().all(|(i,b)|if [8,13,18,23].contains(&i) {*b==b'-'} else {b.is_ascii_hexdigit()})
                && ids.insert(section.id.to_ascii_uppercase())
                && section.name.chars().all(|c|matches!(c,'\t'|'\n'|'\r') || (c>=' ' && c!='\u{fffe}' && c!='\u{ffff}'))
        }) && sections.iter().flat_map(|section|section.slides.iter().copied()).eq(self.slides.iter().map(|slide|slide.id))
    }

    /// Follow the existing section boundaries when the slide list changes.
    pub(crate) fn reconcile_sections(&mut self) {
        if self.sections.is_empty() {return;}
        let membership=self.sections.iter().enumerate().flat_map(|(i,s)|s.slides.iter().map(move |&id|(id,i))).collect::<std::collections::HashMap<_,_>>();
        for section in &mut self.sections {section.slides.clear();}
        let mut at=0;for slide in &self.slides {if let Some(&i)=membership.get(&slide.id) {at=at.max(i);}self.sections[at].slides.push(slide.id);}
    }

    /// Whether any sheet in the presentation contains an Excel table (`<table>`).
    pub fn has_tables(&self) -> bool {
        self.slides.iter().any(|s| {
            s.shapes.iter().any(|sh| {
                if let ShapeKind::Sheet(sheet) = &sh.kind {
                    !sheet.tables.is_empty()
                } else {
                    false
                }
            })
        }) || self.workbook.as_ref().map_or(false, |wb| wb.has_tables())
    }

    /// Whether the workbook's window is hidden (`<bookViews><workbookView visibility="hidden"/>`).
    pub fn is_workbook_window_hidden(&self) -> bool {
        self.workbook.as_ref().map_or(false, |wb| wb.window_hidden)
    }

    /// Whether the workbook's windows are locked by workbook protection (`<workbookProtection lockWindows="1"/>`).
    pub fn is_workbook_windows_locked(&self) -> bool {
        self.workbook.as_ref().and_then(|wb| wb.protection.as_ref()).is_some_and(|p| p.lock_windows)
    }

    /// Whether the workbook's structure is locked by workbook protection (`<workbookProtection lockStructure="1"/>`).
    pub fn is_workbook_structure_locked(&self) -> bool {
        self.workbook.as_ref().and_then(|wb| wb.protection.as_ref()).is_some_and(|p| p.lock_structure)
    }

    /// A widescreen presentation with one empty slide.
    pub fn new() -> Self {
        let mut p = Self::empty(EmuSize::WIDESCREEN);
        let id = p.new_slide_id();
        p.slides.push(Slide::new(id));
        p
    }

    /// A presentation with no slides yet, for a reader to fill. It must end up
    /// with at least one slide.
    pub fn empty(slide_size: EmuSize) -> Self {
        Self { slide_size, slides: Vec::new(), sections: Vec::new(), media: Vec::new(), fonts: Vec::new(), font_substitutions: std::collections::BTreeMap::new(), typeface_traits: std::collections::BTreeMap::new(), flow: None, workbook: None, notes_size: EmuSize::new(6_858_000, 9_144_000), notes_marks: NotesMarks::default(), notes_frames: Vec::new(), masters: Vec::new(), layouts: Vec::new(), theme_fonts: None, theme_colors: Vec::new(), theme_effects: None, first_slide_number: 1, header_footer: HeaderFooterMarks::default(), layout_scale: LayoutScale::default(), guides: Vec::new(), view_grid: ViewGrid::default(), notes_pane: NotesPaneOpening::default(), view_zoom: None, view_fit: false, pdf_bytes: None, pdf_protection: None, diagram: None, notes_pane_save: None, slide_list: SlideListView::default(), slide_list_save: None, show_properties: ShowProperties::default(), custom_shows: Vec::new(), mark_as_final: false, read_only_recommended: false, opened_from_legacy: false, import_notice: ImportNotice::default(), external_resources: Vec::new(), ibis_extensions: false, cmyk: Default::default(), modify_verifier: None, properties: crate::flow::DocProperties::default(), object_defaults: ObjectDefaults::default(), photo_album: None, marp: None, next_id: 1 }
    }

    /// Look up a custom show by its numeric identifier.
    pub fn custom_show(&self, id: u32) -> Option<&CustomShow> {
        self.custom_shows.iter().find(|s| s.id == id)
    }

    /// Look up a custom show by its name.
    pub fn custom_show_by_name(&self, name: &str) -> Option<&CustomShow> {
        self.custom_shows.iter().find(|s| s.name == name)
    }

    /// Generate an unused custom show id.
    pub fn new_custom_show_id(&self) -> u32 {
        let mut id = 0;
        while self.custom_shows.iter().any(|s| s.id == id) {
            id += 1;
        }
        id
    }

    /// Allocate a slide id. Ids are never reused within a document.
    ///
    /// In collaborative editing each client will need its own id space (for
    /// example a client id in the high bits); this counter is the local part.
    pub fn new_slide_id(&mut self) -> SlideId {
        SlideId(self.next_id())
    }

    /// The next id this model gives (`new_shape_id`...): what a model read alongside it (a workbook's sheets read later, #418) brings is
    /// numbered from there on, and `take_ids_to` keeps this one past it.
    pub fn next_free_id(&self) -> u64 {
        self.next_id
    }

    /// The ids up to `next` (not included) are taken (by what a model read alongside this one brings in, #418): the next id given is past them.
    pub fn take_ids_to(&mut self, next: u64) {
        self.next_id = self.next_id.max(next);
    }

    pub fn new_shape_id(&mut self) -> ShapeId {
        ShapeId(self.next_id())
    }

    pub fn new_master_id(&mut self) -> MasterId {
        MasterId(self.next_id())
    }

    pub fn new_layout_id(&mut self) -> LayoutId {
        LayoutId(self.next_id())
    }

    /// Set the text of every slide number field (on the slides and their
    /// backdrops) to the number of its slide, after slides are added,
    /// removed or moved.
    /// Date fields (日付と時刻, 自動的に更新) set to `t`, as PowerPoint
    /// shows them when it opens the file; whether any changed.
    pub fn refresh_dates(&mut self, t: &crate::date_field::LocalTime, segments: &dyn Fn(&str) -> Vec<(String, bool)>) -> bool {
        let mut changed = false;
        for slide in &mut self.slides {
            for shape in slide.shapes.iter_mut().chain(slide.backdrop.iter_mut()) {
                if let Some(body) = shape.text_body_mut() {
                    changed |= body.set_dates(t, segments);
                }
                if let ShapeKind::Table(table) = &mut shape.kind {
                    for cell in table.rows.iter_mut().flat_map(|r| r.cells.iter_mut()) {
                        changed |= cell.text.set_dates(t, segments);
                    }
                }
            }
        }
        changed
    }

    pub fn renumber_slides(&mut self) {
        let first = self.first_slide_number;
        for (i, slide) in self.slides.iter_mut().enumerate() {
            renumber(slide, i + first);
        }
    }

    /// A new empty slide `id` following the layout of slide `like` (as
    /// PowerPoint's "New Slide" does), or a plain one if it has none.
    pub fn new_slide_like(&self, id: SlideId, like: SlideId) -> Slide {
        match self.slide(like).and_then(|s| s.layout).and_then(|l| self.layout(l)) {
            Some(layout) => Slide::from_layout(id, layout),
            None => Slide::new(id),
        }
    }

    /// The layout a new slide follows when added after a slide that follows `layout` (新しいスライド, as PowerPoint picks it, measured
    /// on Microsoft PowerPoint): the same layout, except after a title slide (a layout with a centred title, `ctrTitle`): the 2nd layout
    /// of the same master, by its place in the master's list (not by its name or its structure: moving or deleting layouts changes it).
    /// Where the master has no 2nd layout, the same layout again.
    pub fn layout_after(&self, layout: LayoutId) -> LayoutId {
        let Some(current) = self.layout(layout) else { return layout };
        let ctr_title = current.placeholders.iter().any(|p| p.placeholder.kind.as_deref() == Some("ctrTitle"));
        if !ctr_title {
            return layout;
        }
        self.layouts.iter().filter(|l| l.master == current.master).nth(1).map_or(layout, |l| l.id)
    }

    /// The layouts to look for one in where no slide says which: those of the first slide's master, then the others, each in the list's order.
    /// The list is in the file's order, where a master no slide uses may come first (K0509).
    pub fn layouts_in_use_first(&self) -> impl Iterator<Item = &Layout> {
        let master = self.slides.first().and_then(|s| s.layout).and_then(|l| self.layout(l)).map(|l| l.master);
        self.layouts.iter().filter(move |l| Some(l.master) == master).chain(self.layouts.iter().filter(move |l| Some(l.master) != master))
    }

    /// A copy of slide `slide` as slide `id`. Its shapes keep their ids
    /// (ids are unique on a slide), which tells a writer the copy's
    /// original.
    pub fn duplicate_slide(&self, slide: SlideId, id: SlideId) -> Option<Slide> {
        self.slide(slide).map(|s| Slide { id, ..s.clone() })
    }

    /// Slide `slide` following layout `layout` instead (レイアウトの適用):
    /// the layout's backdrop, its background if the slide had its old
    /// layout's, and its placeholders' places for the slide's placeholders
    /// that take them (one the new layout has no place for keeps its own).
    pub fn with_layout(&self, slide: SlideId, layout: LayoutId) -> Option<Slide> {
        let mut last = self.slides.iter().flat_map(|s| s.shapes.iter()).map(|s| s.id.0).max().unwrap_or(0);
        self.with_layout_ids(slide, layout, &mut || {
            last += 1;
            ShapeId(last)
        })
    }

    /// [`Presentation::with_layout`], numbering the empty placeholders the new
    /// layout has and the slide has none for (as PowerPoint gives a slide
    /// what its layout defines, whatever the slide was before: a slide made
    /// blank and then given a layout again gets its placeholders back) by
    /// `new_id`.
    pub fn with_layout_ids(&self, slide: SlideId, layout: LayoutId, new_id: &mut dyn FnMut() -> ShapeId) -> Option<Slide> {
        let old = self.slide(slide)?;
        let new_layout = self.layout(layout)?;
        let mut out = old.clone();
        out.layout = Some(layout);
        // A slide that hides its layout's and master's shapes keeps hiding them.
        let old_layout = old.layout.and_then(|l| self.layout(l));
        let hidden = old.backdrop.is_empty() && old_layout.is_some_and(|l| !l.backdrop.is_empty());
        if old.layout != Some(layout) {
            out.backdrop = if hidden { Vec::new() } else { new_layout.backdrop.clone() };
        }
        let old_background = old_layout.map(|l| &l.background);
        if old_background.is_none_or(|b| *b == old.background) {
            out.background = new_layout.background.clone();
        }
        // Empty placeholders with no destination in the new layout disappear.
        // Content already entered by the user stays as an ordinary shape.
        if old.layout != Some(layout) {
            let unmatched: Vec<_> = out.placeholders.iter().filter(|(_,ph)|Layout::matching(&new_layout.placeholders,&ph.placeholder,true).is_none()).map(|(id,_)|*id).collect();
            out.shapes.retain(|shape|!unmatched.contains(&shape.id)||!shape.text_body().is_some_and(|body|body.is_empty() && body.paragraphs.iter().all(|p|p.runs.iter().all(|r|r.style.field.is_none()))));
            for id in unmatched {out.placeholders.remove(&id);}
        }
        for shape in &mut out.shapes {
            let Some(ph) = out.placeholders.get_mut(&shape.id) else { continue };
            if ph.own_frame {
                continue;
            }
            match new_layout.placement_for(&ph.placeholder) {
                Some((frame, rotation, flip_h, flip_v)) => {
                    shape.frame = frame;
                    shape.rotation = rotation;
                    shape.flip_h = flip_h;
                    shape.flip_v = flip_v;
                }
                None => ph.own_frame = true,
            }
        }
        // The layout's placeholders no placeholder of the slide follows get
        // empty ones (date, footer, slide number and header are the user's to add).
        if old.layout != Some(layout) {
            // limit-ok: sized by what is already in memory (a table, a sheet, the commands given), not by a number a file declares
            let mut taken = vec![false; new_layout.placeholders.len()];
            for ph in out.placeholders.values() {
                if let Some(i) = Layout::matching_position(&new_layout.placeholders, &ph.placeholder, true) {
                    taken[i] = true;
                }
            }
            for (i, lp) in new_layout.placeholders.iter().enumerate() {
                if taken[i] || matches!(lp.placeholder.kind.as_deref(), Some("dt" | "ftr" | "sldNum" | "hdr")) {
                    continue;
                }
                let id = new_id();
                let (frame, rotation, flip_h, flip_v) = new_layout.placement_for(&lp.placeholder).unwrap_or_default();
                let mut shape = Shape::new(id, frame, ShapeKind::Auto(AutoShape { text: Some(TextBody::plain("", Default::default())), ..AutoShape::new(Geometry::Rect, Fill::None, None) }));
                shape.rotation = rotation;
                shape.flip_h = flip_h;
                shape.flip_v = flip_v;
                out.shapes.push(shape);
                out.placeholders.insert(id, SlidePlaceholder { placeholder: lp.placeholder.clone(), own_frame: false });
            }
        }
        let index = self.slide_index(slide)?;
        renumber(&mut out, index + self.first_slide_number);
        Some(out)
    }

    /// Reset only placeholders' placement to their current layout/master.
    /// Text, character formats and unrelated shapes are kept.
    pub fn reset_slide_frames(&self, id: SlideId) -> Option<Slide> {
        let mut slide = self.slide(id)?.clone();
        let layout = self.layout(slide.layout?)?;
        for shape in &mut slide.shapes {
            let Some(ph) = slide.placeholders.get_mut(&shape.id) else { continue };
            let Some((frame, rotation, flip_h, flip_v)) = layout.placement_for(&ph.placeholder) else { continue };
            shape.frame = frame;
            shape.rotation = rotation;
            shape.flip_h = flip_h;
            shape.flip_v = flip_v;
            ph.own_frame = false;
        }
        Some(slide)
    }

    /// Reset placeholders' placement, shape styling, and text formatting to their layout defaults (スライドのリセット).
    /// Text content and unrelated user-added shapes are preserved.
    pub fn reset_slide(&self, id: SlideId) -> Option<Slide> {
        let mut slide = self.slide(id)?.clone();
        let layout = self.layout(slide.layout?)?;
        for shape in &mut slide.shapes {
            let Some(ph) = slide.placeholders.get_mut(&shape.id) else { continue };
            if let Some((frame, rotation, flip_h, flip_v)) = layout.placement_for(&ph.placeholder) {
                shape.frame = frame;
                shape.rotation = rotation;
                shape.flip_h = flip_h;
                shape.flip_v = flip_v;
                ph.own_frame = false;
            }
            if let ShapeKind::Auto(auto) = &mut shape.kind {
                if let Some(text) = &mut auto.text {
                    for para in &mut text.paragraphs {
                        for run in &mut para.runs {
                            run.style = RunStyle::default();
                        }
                    }
                }
                auto.shadow = None;
                auto.glow = None;
                auto.inner_shadow = None;
                auto.soft_edge = None;
                auto.reflection = None;
                auto.bevel = None;
            }
        }
        Some(slide)
    }

    pub fn master(&self, id: MasterId) -> Option<&Master> {
        self.masters.iter().find(|m| m.id == id)
    }

    pub fn layout(&self, id: LayoutId) -> Option<&Layout> {
        self.layouts.iter().find(|l| l.id == id)
    }

    fn next_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Store a picture file and return its id.
    pub fn add_media(&mut self, format: MediaFormat, data: impl Into<Arc<[u8]>>) -> MediaId {
        let id = MediaId(self.next_id());
        self.media.push(Media { id, format, data: data.into() });
        id
    }

    pub fn media(&self, id: MediaId) -> Option<&Media> {
        self.media.iter().find(|m| m.id == id)
    }

    pub fn slide(&self, id: SlideId) -> Option<&Slide> {
        self.slides.iter().find(|s| s.id == id)
    }

    pub fn slide_mut(&mut self, id: SlideId) -> Option<&mut Slide> {
        self.slides.iter_mut().find(|s| s.id == id)
    }

    pub fn slide_index(&self, id: SlideId) -> Option<usize> {
        self.slides.iter().position(|s| s.id == id)
    }

    /// A text box frame the size PowerPoint gives a click-inserted text box,
    /// centred on `at` and kept inside the slide.
    pub fn default_text_box_frame(&self, at: EmuPoint) -> EmuRect {
        let width = EMU_PER_INCH * 3;
        let height = EMU_PER_INCH / 2;
        let x = (at.x - width / 2).clamp(0, (self.slide_size.width - width).max(0));
        let y = (at.y - height / 2).clamp(0, (self.slide_size.height - height).max(0));
        EmuRect::new(x, y, width, height)
    }
}

/// Set slide `slide`'s slide number fields to `number`.
fn renumber(slide: &mut Slide, number: usize) {
    for shape in slide.shapes.iter_mut().chain(slide.backdrop.iter_mut()) {
        if let Some(body) = shape.text_body_mut() { body.set_slide_number(number); }
        if let ShapeKind::Table(table) = &mut shape.kind {
            for row in &mut table.rows { for cell in &mut row.cells { cell.text.set_slide_number(number); } }
        }
    }
}

impl Default for Presentation {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_test_returns_topmost() {
        let mut p = Presentation::new();
        let a = p.new_shape_id();
        let b = p.new_shape_id();
        let slide = &mut p.slides[0];
        slide.shapes.push(Shape::text_box(a, EmuRect::new(0, 0, 100, 100), "a"));
        slide.shapes.push(Shape::text_box(b, EmuRect::new(50, 50, 100, 100), "b"));
        assert_eq!(slide.hit_test(EmuPoint::new(60, 60)), Some(b));
        assert_eq!(slide.hit_test(EmuPoint::new(10, 10)), Some(a));
        assert_eq!(slide.hit_test(EmuPoint::new(500, 500)), None);
    }

    #[test]
    fn default_text_box_stays_on_slide() {
        let p = Presentation::new();
        let r = p.default_text_box_frame(EmuPoint::new(0, 0));
        assert_eq!((r.x, r.y), (0, 0));
        let r = p.default_text_box_frame(EmuPoint::new(p.slide_size.width, p.slide_size.height));
        assert_eq!(r.right(), p.slide_size.width);
        assert_eq!(r.bottom(), p.slide_size.height);
    }

    #[test]
    fn media_ids_do_not_clash_with_shapes() {
        let mut p = Presentation::new();
        let media = p.add_media(MediaFormat::Png, vec![1, 2, 3]);
        let shape = p.new_shape_id();
        assert_ne!(media.0, shape.0);
        assert_eq!(p.media(media).map(|m| &*m.data), Some(&[1u8, 2, 3][..]));
    }

    #[test]
    fn media_format_from_extension() {
        assert_eq!(MediaFormat::from_path("ppt/media/image1.JPEG"), MediaFormat::Jpeg);
        assert_eq!(MediaFormat::from_path("ppt/media/image2.emf"), MediaFormat::Emf);
    }
}

/// What a ズーム object zooms to (MS-PPTX `CT_SlideZoomObject`, `CT_SectionZoomObject`, `CT_SummaryZoomObject`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ZoomTarget {
    /// スライド ズーム: a slide (`sldId`), with the slide's creation id (`cId`, its `p14:creationId`) when the file names it.
    Slide { slide: SlideId, creation_id: Option<u32> },
    /// セクション ズーム: a section, by its GUID (`sectionId`, `p14:section/@id`).
    Section { section_id: String },
    /// サマリー ズーム: one card of the summary, a section by its GUID. `index` is its place among the summary's cards.
    Summary { section_id: String, index: usize },
}

/// A ズーム object read from a file (`zmPr` of MS-PPTX `CT_ZoomObjectProperties`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZoomObject {
    pub target: ZoomTarget,
    /// The object's GUID (`zmPr/@id`).
    pub id: String,
    /// Whether the show returns to the slide of the object after the target (`returnToParent`; true when absent).
    pub return_to_parent: bool,
    /// The transition's duration in milliseconds (`transitionDur`); `None` takes the target slide's transition.
    pub transition_dur: Option<u32>,
    /// Whether the zoom shows the target slide's background (`showBg`; true when absent).
    pub show_bg: bool,
    /// Whether the picture is the file's own cover image instead of the slide preview (`imageType="cover"`).
    pub cover_image: bool,
}
