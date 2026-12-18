// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What drawing shapes and pictures needs that is not a method of the window: the preset shape lists, the shapes new ones are made as,
//! the pictures' sizes (read from their headers), the icon categories, the order and alignment kinds. The three formats put shapes on their
//! pages and read pictures alike, so these are here and not in `pptx/editing.rs` (which keeps the old names as re-exports).

use crate::chrome::{MenuEntry, MenuItem};
use ibis_doc_model::{
    AutoShape, Color, EmuRect, Fill, Geometry, Rgb, Shape, ShapeId, ShapeKind, Stroke, TextBody,
};


/// The preset shapes the toolbar and 挿入 > 図形 offer: (preset, label,
/// icon, menu item id).
pub const SHAPES: &[(&str, &str, &str)] = &[
    ("rect", "rectangle", "shape.rect"),
    ("roundRect", "rounded_corner", "shape.roundRect"),
    ("ellipse", "circle", "shape.ellipse"),
    ("triangle", "change_history", "shape.triangle"),
    ("rtTriangle", "signal_cellular_4_bar", "shape.rtTriangle"),
    ("diamond", "diamond", "shape.diamond"),
    ("pentagon", "pentagon", "shape.pentagon"),
    ("hexagon", "hexagon", "shape.hexagon"),
    ("rightArrow", "arrow_forward", "shape.rightArrow"),
    ("leftArrow", "arrow_back", "shape.leftArrow"),
    ("upArrow", "arrow_upward", "shape.upArrow"),
    ("downArrow", "arrow_downward", "shape.downArrow"),
    ("star5", "star", "shape.star5"),
    ("wedgeRectCallout", "chat_bubble", "shape.wedgeRectCallout"),
    ("cloud", "cloud", "shape.cloud"),
    ("heart", "favorite", "shape.heart"),
];

/// A pasted copy on the same slide is moved this much down and right.
pub const PASTE_OFFSET: i64 = 182_880;

/// Fit `(w, h)` inside `(max_w, max_h)` preserving aspect ratio without upscaling (K0230 §2 / R4).
pub fn fit_within_aspect(w: i64, h: i64, max_w: i64, max_h: i64) -> (i64, i64) {
    if w <= 0 || h <= 0 || max_w <= 0 || max_h <= 0 {
        return (w.max(1), h.max(1));
    }
    if w <= max_w && h <= max_h {
        return (w, h);
    }
    let scale = (max_w as f64 / w as f64).min(max_h as f64 / h as f64);
    (((w as f64 * scale).round() as i64).max(1), ((h as f64 * scale).round() as i64).max(1))
}

/// Place a floating picture of natural/capped size `(w, h)` centered at `drop_at` (with
/// `step * PASTE_OFFSET` down-right cascade for the 2nd+ image in a multi-file drop),
/// shrunk to fit if larger than `visible` and clamped so the whole rectangle lies inside `visible` (K0230 §2 / R3-R5).
pub fn place_dropped_floating(w: i64, h: i64, drop_at: (i64, i64), visible: EmuRect, step: usize) -> EmuRect {
    let (fw, fh) = fit_within_aspect(w, h, visible.width, visible.height);
    let shift = PASTE_OFFSET.saturating_mul(step as i64);
    let raw_x = drop_at.0 - fw / 2 + shift;
    let raw_y = drop_at.1 - fh / 2 + shift;
    let max_x = visible.x + (visible.width - fw).max(0);
    let max_y = visible.y + (visible.height - fh).max(0);
    EmuRect::new(raw_x.clamp(visible.x, max_x), raw_y.clamp(visible.y, max_y), fw, fh)
}


/// ワードアートのプリセットスタイル (WordArt styles)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WordArtPreset {
    pub id: &'static str,
    pub insert_id: &'static str,
    pub apply_id: &'static str,
    pub(crate) name: &'static str,
    pub color: Rgb,
    pub bold: bool,
    pub outline: Option<(Rgb, i64)>,
    pub shadow: Option<(i32, i64, i64)>,
}

pub const WORDART_PRESETS: &[WordArtPreset] = &[
    WordArtPreset {
        id: "pptx.wordart.style1",
        insert_id: "pptx.insert.wordart.style1",
        apply_id: "pptx.text.wordart.style1",
        name: "",
        color: Rgb(0x000000),
        bold: true,
        outline: None,
        shadow: None,
    },
    WordArtPreset {
        id: "pptx.wordart.style2",
        insert_id: "pptx.insert.wordart.style2",
        apply_id: "pptx.text.wordart.style2",
        name: "",
        color: Rgb(0x4472C4),
        bold: true,
        outline: None,
        shadow: Some((2_700_000, 19_050, 25_400)),
    },
    WordArtPreset {
        id: "pptx.wordart.style3",
        insert_id: "pptx.insert.wordart.style3",
        apply_id: "pptx.text.wordart.style3",
        name: "",
        color: Rgb(0xED7D31),
        bold: true,
        outline: Some((Rgb(0xC55A11), 12_700)),
        shadow: None,
    },
    WordArtPreset {
        id: "pptx.wordart.style4",
        insert_id: "pptx.insert.wordart.style4",
        apply_id: "pptx.text.wordart.style4",
        name: "",
        color: Rgb(0xFFFFFF),
        bold: true,
        outline: Some((Rgb(0x000000), 19_050)),
        shadow: None,
    },
    WordArtPreset {
        id: "pptx.wordart.style5",
        insert_id: "pptx.insert.wordart.style5",
        apply_id: "pptx.text.wordart.style5",
        name: "",
        color: Rgb(0xFFC000),
        bold: true,
        outline: None,
        shadow: Some((5_400_000, 19_050, 25_400)),
    },
    WordArtPreset {
        id: "pptx.wordart.style6",
        insert_id: "pptx.insert.wordart.style6",
        apply_id: "pptx.text.wordart.style6",
        name: "",
        color: Rgb(0x4472C4),
        bold: true,
        outline: Some((Rgb(0xFFFFFF), 12_700)),
        shadow: Some((2_700_000, 19_050, 25_400)),
    },
];

/// A shape of preset `preset` as Office inserts it, in the colours of the file's theme `colors` (the pickers' order): accent 1 and its darker line, which follow the theme
/// (`ibis_doc_model::new_shape_colors`, GitHub issue #389).
pub fn new_shape(id: ShapeId, preset: &str, frame: EmuRect, colors: &[Rgb; 10]) -> Shape {
    let geometry = ibis_formats::preset_geometry(preset).unwrap_or(Geometry::Rect);
    let (fill, line) = ibis_doc_model::new_shape_colors(colors);
    let mut auto = AutoShape::new(geometry, Fill::Solid(fill), Some(Stroke::solid(line, 12_700)));
    auto.text = Some(TextBody::in_a_shape());
    Shape::new(id, frame, ShapeKind::Auto(auto))
}

/// An empty text body as PowerPoint gives a shape: centred, in the middle.
pub(crate) fn centred_body() -> TextBody {
    TextBody::in_a_shape()
}

/// The side of the square a shape takes when it is put by a click without a drag: 72 pt (914 400 EMU), on the sheet, the slide and the page alike. Measured in Excel, PowerPoint and Word on Windows
/// (2026-12-01, `tasks/doc/test-design/K0142-office.md`): Insert > Shapes > the rectangle and the oval, then a click, gave 72 x 72 pt at the clicked point in all three.
pub const CLICK_SHAPE_SIZE: i64 = 914_400;

/// The end of a line or a connector put by a click without a drag, from the clicked point `a`: 72 pt to the right and 72 pt down, as a shape's square. Measured in PowerPoint, Word and Excel on
/// Windows (2026-12-05, `K0142-office.md` T02c): 挿入 > 図形 > 線, then a click (or a drag of 2 px or less), gave a line 72 x 72 pt from the clicked point in all three.
pub fn click_line_end(a: ibis_doc_model::EmuPoint) -> ibis_doc_model::EmuPoint {
    ibis_doc_model::EmuPoint::new(a.x + CLICK_SHAPE_SIZE, a.y + CLICK_SHAPE_SIZE)
}

/// The smallest side of a shape drawn with a drag: 0.05 in (45 720 EMU). Measured in PowerPoint and Word (2026-12-05, `K0142-office.md` T02c): drags of 3 to 5 px gave 3.6 pt squares,
/// larger ones the dragged size.
pub const SMALLEST_DRAWN_SIDE: i64 = 45_720;

/// Whether the rotation handle is shown for a shape of this kind, and a press on it turns the shape: not a line or a connector (Office gives them no handle; the rotate menu still
/// turns them), and not what [`ShapeKind::is_unturnable`] says. The one condition of the three screens (K0142 T19, K0167).
pub fn can_turn(kind: &ShapeKind) -> bool {
    !matches!(kind, ShapeKind::Line(_)) && !kind.is_unturnable() && !matches!(kind, ShapeKind::Auto(a) if is_connector_geometry(&a.geometry))
}

/// Whether a group of these leaves has the rotation handle: a shape of it turns and none is unturnable (Office: a group with a chart, a slicer or the like in it does not turn;
/// a group of lines and connectors only has no handle).
pub fn group_can_turn<'a>(leaves: impl IntoIterator<Item = &'a ShapeKind> + Clone) -> bool {
    leaves.clone().into_iter().any(can_turn) && !leaves.into_iter().any(ShapeKind::is_unturnable)
}

/// Returns true if the geometry is a connector/line preset (straight, bent, or curved).
pub fn is_connector_geometry(geom: &Geometry) -> bool {
    match geom {
        Geometry::Formula(f) => matches!(
            f.preset.as_deref(),
            Some(
                "line"
                    | "lineInv"
                    | "straightConnector1"
                    | "bentConnector2"
                    | "bentConnector3"
                    | "bentConnector4"
                    | "bentConnector5"
                    | "curvedConnector2"
                    | "curvedConnector3"
                    | "curvedConnector4"
                    | "curvedConnector5"
            )
        ),
        _ => false,
    }
}

/// A new line, from its frame and flips.
pub fn new_line(id: ShapeId, frame: EmuRect, flip_h: bool, flip_v: bool, arrow: bool) -> Shape {
    new_connector(id, frame, flip_h, flip_v, LineKind::Straight, if arrow { ArrowKind::Single } else { ArrowKind::None })
}

/// A new line or connector (straight, bent, curved) with optional single or double arrowheads.
pub fn new_connector(
    id: ShapeId,
    frame: EmuRect,
    flip_h: bool,
    flip_v: bool,
    kind: LineKind,
    arrow: ArrowKind,
) -> Shape {
    let mut stroke = Stroke::solid(Color::opaque(Rgb(0x4472c4)), 12_700);
    match arrow {
        ArrowKind::None => {}
        ArrowKind::Single => {
            stroke.tail = ibis_doc_model::LineEnd::Triangle(ibis_doc_model::EndSize { width: 1, length: 1 });
        }
        ArrowKind::Double => {
            stroke.head = ibis_doc_model::LineEnd::Triangle(ibis_doc_model::EndSize { width: 1, length: 1 });
            stroke.tail = ibis_doc_model::LineEnd::Triangle(ibis_doc_model::EndSize { width: 1, length: 1 });
        }
    }
    match kind {
        LineKind::Straight => {
            let mut shape = Shape::new(id, frame, ShapeKind::Line(stroke));
            shape.flip_h = flip_h;
            shape.flip_v = flip_v;
            shape
        }
        LineKind::Bent => {
            let geom = ibis_formats::preset_geometry("bentConnector3").unwrap_or(Geometry::Rect);
            let auto = AutoShape::new(geom, Fill::None, Some(stroke));
            let mut shape = Shape::new(id, frame, ShapeKind::Auto(auto));
            shape.flip_h = flip_h;
            shape.flip_v = flip_v;
            shape
        }
        LineKind::Curved => {
            let geom = ibis_formats::preset_geometry("curvedConnector3").unwrap_or(Geometry::Rect);
            let auto = AutoShape::new(geom, Fill::None, Some(stroke));
            let mut shape = Shape::new(id, frame, ShapeKind::Auto(auto));
            shape.flip_h = flip_h;
            shape.flip_v = flip_v;
            shape
        }
        LineKind::Freehand => {
            let pts = vec![(0, 0), (frame.width, frame.height)];
            new_freehand_shape(id, frame, &pts, Some(stroke))
        }
    }
}

/// A new freehand scribble shape from its frame, local EMU coordinates, and optional stroke.
// limit-ok: sized by data already in memory (the input's own length), not by a number read from a file
pub fn new_freehand_shape(
    id: ShapeId,
    frame: EmuRect,
    points: &[(i64, i64)],
    stroke: Option<Stroke>,
) -> Shape {
    use ibis_doc_model::{FormulaGeometry, GeometryDef, GeometryPath, PathFill, PathOp};
    let stroke = stroke.unwrap_or_else(|| Stroke::solid(Color::opaque(Rgb(0x4472c4)), 12_700));
    let mut ops = Vec::with_capacity(points.len().max(2));
    if let Some(&(x, y)) = points.first() {
        ops.push(PathOp::MoveTo(x.to_string(), y.to_string()));
    }
    for &(x, y) in points.iter().skip(1) {
        ops.push(PathOp::LineTo(x.to_string(), y.to_string()));
    }
    let path = GeometryPath {
        width: frame.width,
        height: frame.height,
        fill: PathFill::None,
        stroke: true,
        ops,
    };
    let def = GeometryDef {
        adjust: Vec::new(),
        guides: Vec::new(),
        paths: vec![path],
        text_rect: None,
    };
    let geom = FormulaGeometry {
        preset: None,
        adjust: Vec::new(),
        def: std::sync::Arc::new(def),
    };
    let auto = AutoShape::new(Geometry::Formula(geom), Fill::None, Some(stroke));
    Shape::new(id, frame, ShapeKind::Auto(auto))
}

/// Parse width and height from SVG data (attributes `width`, `height`, or `viewBox`).
pub(crate) fn svg_pixels(data: &[u8]) -> Option<(u32, u32)> {
    let text = std::str::from_utf8(data).ok()?;
    let svg_start = text.find("<svg")?;
    let svg_tag = &text[svg_start..];
    let tag_end = svg_tag.find('>')?;
    let header = &svg_tag[..tag_end];

    let parse_dim = |attr_name: &str| -> Option<f64> {
        let pattern_dq = format!("{attr_name}=\"");
        let pattern_sq = format!("{attr_name}='");
        let (val_str, quote) = if let Some(pos) = header.find(&pattern_dq) {
            (&header[pos + pattern_dq.len()..], '"')
        } else if let Some(pos) = header.find(&pattern_sq) {
            (&header[pos + pattern_sq.len()..], '\'')
        } else {
            return None;
        };
        let end = val_str.find(quote)?;
        let raw = val_str[..end].trim();
        if raw.ends_with('%') {
            return None;
        }
        let num_str = raw.trim_end_matches(|c: char| c.is_alphabetic());
        let val = num_str.parse::<f64>().ok()?;
        if raw.ends_with("pt") {
            Some(val * 96.0 / 72.0)
        } else if raw.ends_with("in") {
            Some(val * 96.0)
        } else if raw.ends_with("mm") {
            Some(val * 96.0 / 25.4)
        } else if raw.ends_with("cm") {
            Some(val * 96.0 / 2.54)
        } else {
            Some(val)
        }
    };

    let w = parse_dim("width");
    let h = parse_dim("height");
    if let (Some(w), Some(h)) = (w, h) {
        if w > 0.0 && h > 0.0 {
            return Some((w.round() as u32, h.round() as u32));
        }
    }

    // Fallback to viewBox: "min-x min-y width height"
    let pattern_dq = "viewBox=\"";
    let pattern_sq = "viewBox='";
    let (val_str, quote) = if let Some(pos) = header.find(pattern_dq) {
        (&header[pos + pattern_dq.len()..], '"')
    } else if let Some(pos) = header.find(pattern_sq) {
        (&header[pos + pattern_sq.len()..], '\'')
    } else {
        return None;
    };
    let end = val_str.find(quote)?;
    let raw = val_str[..end].trim();
    let parts: Vec<f64> = raw
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f64>().ok())
        .collect();
    if parts.len() == 4 && parts[2] > 0.0 && parts[3] > 0.0 {
        Some((parts[2].round() as u32, parts[3].round() as u32))
    } else {
        None
    }
}

fn is_svg_header(data: &[u8]) -> bool {
    data.starts_with(b"<svg")
        || data.starts_with(b"<?xml")
        || (data.len() > 4 && data[..1024.min(data.len())].windows(4).any(|w| w == b"<svg"))
}

/// The pixel size of a PNG, JPEG, GIF, BMP, TIFF, SVG, EMF or WMF picture, validated against headers,
/// container integrity, and `ibis_formats::image_limit::within`.
pub fn validated_picture_size(format: ibis_doc_model::MediaFormat, data: &[u8]) -> Option<(u32, u32)> {
    use ibis_doc_model::MediaFormat;
    // A metafile is as large as the picture it draws (an EMF or WMF of a freeform pasted from Office).
    // Embedded raster bitmaps inside EMF are checked against `image_limit::within`; scalable vector SVG
    // logical coordinates (e.g. 0.01 mm units > 16384) are allowed here and bounded at rasterization time.
    if matches!(format, MediaFormat::Emf | MediaFormat::Wmf) {
        return metafile_picture_size(format, data);
    }
    let signature = match format {
        MediaFormat::Png => data.starts_with(b"\x89PNG\r\n\x1a\n"),
        MediaFormat::Jpeg => data.starts_with(&[0xff, 0xd8, 0xff]),
        MediaFormat::Gif => data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a"),
        MediaFormat::Bmp => data.starts_with(b"BM"),
        MediaFormat::Tiff => data.starts_with(b"II*\0") || data.starts_with(b"MM\0*"),
        MediaFormat::Svg => is_svg_header(data),
        _ => false,
    };
    if !signature { return None; }
    if format == MediaFormat::Tiff {
        #[cfg(not(target_family = "wasm"))]
        {
            let (width, height) = image::ImageReader::with_format(std::io::Cursor::new(data), image::ImageFormat::Tiff).into_dimensions().ok()?;
            if width == 0 || height == 0 || !ibis_formats::image_limit::within(width, height) {
                return None;
            }
            // Full decode rejects truncated strips on small/medium TIFFs while avoiding gigabyte allocations on very large valid TIFFs.
            if (width as u64).saturating_mul(height as u64) <= 4096 * 4096 {
                let decoded = image::load_from_memory_with_format(data, image::ImageFormat::Tiff).ok()?;
                return Some((decoded.width(), decoded.height()));
            }
            return Some((width, height));
        }
        #[cfg(target_family = "wasm")]
        return None;
    }
    let (width, height) = picture_size(data)?;
    if width == 0 || height == 0 || !ibis_formats::image_limit::within(width, height) {
        return None;
    }
    if format == MediaFormat::Png {
        // Reject truncated containers on every platform before storing media.
        let mut at = 8usize;
        let mut have_data = false;
        let mut have_end = false;
        while at < data.len() {
            let length = u32::from_be_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize;
            let kind = data.get(at + 4..at + 8)?;
            let end = at.checked_add(12)?.checked_add(length)?;
            if end > data.len() { return None; }
            if at == 8 && (kind != b"IHDR" || length != 13) { return None; }
            have_data |= kind == b"IDAT";
            if kind == b"IEND" { have_end = length == 0 && end == data.len(); break; }
            at = end;
        }
        if !have_data || !have_end { return None; }
    }
    #[cfg(all(any(target_os = "macos", windows, target_os = "linux"), feature = "export"))]
    {
        if format == MediaFormat::Svg {
            return Some((width, height));
        }
        // All five raster codecs are enabled by the native dependency graph.
        let decoder = match format {
            MediaFormat::Png => image::ImageFormat::Png,
            MediaFormat::Jpeg => image::ImageFormat::Jpeg,
            MediaFormat::Gif => image::ImageFormat::Gif,
            MediaFormat::Bmp => image::ImageFormat::Bmp,
            MediaFormat::Tiff => image::ImageFormat::Tiff,
            _ => return None,
        };
        // The size is read from the header first: a picture past the limit is refused before anything is decoded (`image_limit`). One inside it is then decoded whole, so that a
        // broken or cut-short file (a JPEG, GIF or BMP with half its bytes, whose header is whole) is refused, not stored (fe6201ee0 read the header only and let them in).
        let (width, height) = image::ImageReader::with_format(std::io::Cursor::new(data), decoder).into_dimensions().ok()?;
        if !ibis_formats::image_limit::within(width, height) {
            return None;
        }
        // jpeg-ok: only whether it can be read, and its size
        let decoded = image::load_from_memory_with_format(data, decoder).ok()?;
        Some((decoded.width(), decoded.height()))
    }
    #[cfg(not(all(any(target_os = "macos", windows, target_os = "linux"), feature = "export")))]
    Some((width, height))
}

/// The pixel size (96 dpi) of what an EMF or WMF draws: of its SVG, or of the one bitmap it holds.
fn metafile_picture_size(format: ibis_doc_model::MediaFormat, data: &[u8]) -> Option<(u32, u32)> {
    match format {
        ibis_doc_model::MediaFormat::Emf => match ibis_emf::emf_picture(data)? {
            ibis_emf::Picture::Svg(svg) => picture_size(svg.as_bytes()).filter(|&(w, h)| w > 0 && h > 0),
            ibis_emf::Picture::Image(_, bytes) => {
                picture_size(&bytes).filter(|&(w, h)| ibis_formats::image_limit::within(w, h))
            }
        },
        _ => picture_size(ibis_emf::wmf_to_svg(data)?.as_bytes()).filter(|&(w, h)| w > 0 && h > 0),
    }
}

pub fn picture_size(data: &[u8]) -> Option<(u32, u32)> {
    if is_svg_header(data) {
        if let Some((w, h)) = svg_pixels(data) {
            return Some((w, h));
        }
    }
    let be32 = |i: usize| Some(u32::from_be_bytes(data.get(i..i + 4)?.try_into().ok()?));
    let le = |i: usize, n: usize| -> Option<u32> { Some(data.get(i..i + n)?.iter().rev().fold(0u32, |a, &b| (a << 8) | b as u32)) };
    if data.starts_with(b"\x89PNG") {
        return Some((be32(16)?, be32(20)?));
    }
    if data.starts_with(b"GIF8") {
        return Some((le(6, 2)?, le(8, 2)?));
    }
    if data.starts_with(b"BM") {
        // The height of a top-down bitmap is negative.
        return Some((le(18, 4)?, (le(22, 4)? as i32).unsigned_abs()));
    }
    if data.starts_with(&[0xff, 0xd8]) {
        // The first start-of-frame marker.
        let mut i = 2;
        while i + 9 < data.len() {
            if data[i] != 0xff {
                i += 1;
                continue;
            }
            let marker = data[i + 1];
            let len = ((data[i + 2] as usize) << 8) | data[i + 3] as usize;
            if matches!(marker, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) {
                let h = ((data[i + 5] as u32) << 8) | data[i + 6] as u32;
                let w = ((data[i + 7] as u32) << 8) | data[i + 8] as u32;
                return Some((w, h));
            }
            i += 2 + len;
        }
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Front,
    Forward,
    Backward,
    Back,
}

/// The stack `units` (back to front) after `order` of the selected ones: the one rule of 前面へ・背面へ・1 つ前へ・1 つ後ろへ on the three screens (the slide's and the sheet's
/// list of shapes, the document's `relativeHeight`s; K0142).
pub fn reorder<T>(units: Vec<T>, is_selected: impl Fn(&T) -> bool, order: Order) -> Vec<T> {
    let mut units = units;
    match order {
        Order::Front => {
            let (sel, rest): (Vec<_>, Vec<_>) = units.into_iter().partition(|u| is_selected(u));
            units = rest.into_iter().chain(sel).collect();
        }
        Order::Back => {
            let (sel, rest): (Vec<_>, Vec<_>) = units.into_iter().partition(|u| is_selected(u));
            units = sel.into_iter().chain(rest).collect();
        }
        Order::Forward => {
            for i in (0..units.len().saturating_sub(1)).rev() {
                if is_selected(&units[i]) && !is_selected(&units[i + 1]) {
                    units.swap(i, i + 1);
                }
            }
        }
        Order::Backward => {
            for i in 1..units.len() {
                if is_selected(&units[i]) && !is_selected(&units[i - 1]) {
                    units.swap(i, i - 1);
                }
            }
        }
    }
    units
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
}

/// A category grouping of bundled icons for the Insert Icon menu.
pub struct IconCategory {
    pub label_key: &'static str,
    pub icon: &'static str,
    pub items: &'static [(&'static str, &'static str)],
}

pub const ICON_CATEGORIES: &[IconCategory] = &[
    IconCategory {
        label_key: "pptx.icon-category.arrows",
        icon: "arrow_forward",
        items: &[
            ("arrow_forward", "pptx.icon.arrow-right"),
            ("arrow_left", "pptx.icon.arrow-left"),
            ("arrow_upward", "pptx.icon.arrow-up"),
            ("arrow_downward", "pptx.icon.arrow-down"),
            ("arrow_right_alt", "pptx.icon.arrow-right-alt"),
            ("turn_right", "pptx.icon.turn-right"),
            ("swap_horiz", "pptx.icon.swap-horiz"),
        ],
    },
    IconCategory {
        label_key: "pptx.icon-category.business",
        icon: "description",
        items: &[
            ("description", "pptx.icon.document"),
            ("folder_open", "pptx.icon.folder"),
            ("insert_chart", "pptx.icon.chart"),
            ("table_chart", "pptx.icon.table"),
            ("bar_chart", "pptx.icon.bar-chart"),
            ("schedule", "pptx.icon.schedule"),
            ("edit", "pptx.icon.edit"),
            ("save", "pptx.icon.save"),
            ("print", "pptx.icon.print"),
            ("search", "pptx.icon.search"),
        ],
    },
    IconCategory {
        label_key: "pptx.icon-category.media",
        icon: "image",
        items: &[
            ("image", "pptx.icon.image"),
            ("movie", "pptx.icon.movie"),
            ("music_note", "pptx.icon.music"),
            ("photo_camera", "pptx.icon.camera"),
            ("play_circle", "pptx.icon.play"),
            ("link", "pptx.icon.link"),
            ("language", "pptx.icon.globe"),
            ("chat_bubble", "pptx.icon.chat"),
            ("co_present", "pptx.icon.presentation"),
        ],
    },
    IconCategory {
        label_key: "pptx.icon-category.symbols",
        icon: "auto_awesome",
        items: &[
            ("check", "pptx.icon.check"),
            ("close", "pptx.icon.close"),
            ("add", "pptx.icon.add"),
            ("info", "pptx.icon.info"),
            ("help", "pptx.icon.help"),
            ("settings", "pptx.icon.settings"),
            ("palette", "pptx.icon.palette"),
            ("lock", "pptx.icon.lock"),
            ("auto_awesome", "pptx.icon.sparkle"),
            ("new_releases", "pptx.icon.badge"),
        ],
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Straight,
    Bent,
    Curved,
    Freehand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrowKind {
    None,
    Single,
    Double,
}

/// What a tile of the 挿入 > 図形 menu inserts (each screen turns it into its own action: a document draws it on the page, a
/// presentation arms the drawing tool, a sheet puts it at the selected cell).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeTile {
    /// A closed preset shape (`rect`, `star5`…).
    Preset(&'static str),
    /// A line or connector, with its arrow head ([`ArrowKind::None`] or [`ArrowKind::Single`] in this menu).
    Line(LineKind, ArrowKind),
}

/// How many tiles a row of the 挿入 > 図形 menu has (K0031).
pub const SHAPE_TILE_COLUMNS: usize = 4;

/// The 挿入 > 図形 menu of the three screens (K0031): the lines and connectors, then the preset shapes, each a small 4:3 picture over
/// its name, [`SHAPE_TILE_COLUMNS`] to a row. The screen supplies what choosing a tile does (`insert`) and whether the tiles are enabled.
pub fn shape_tile_items(enabled: bool, insert: fn(&mut crate::editor::BaseEditor, ShapeTile, &mut gpui_kit::Window, &mut gpui_kit::Context<crate::editor::BaseEditor>)) -> Vec<MenuEntry> {
    let tile = |id: &'static str, icon: &'static str, kind: ShapeTile| -> MenuEntry {
        let thumb = match kind {
            ShapeTile::Preset(preset) => ShapeThumb::Preset(preset),
            ShapeTile::Line(line, arrow) => ShapeThumb::Line {
                preset: match line {
                    LineKind::Bent => "bentConnector3",
                    LineKind::Curved => "curvedConnector3",
                    _ => "line",
                },
                arrow: arrow != ArrowKind::None,
            },
        };
        MenuItem::tr(id)
            .icon(icon)
            .disabled(!enabled)
            .on(move |this, window, cx| insert(this, kind, window, cx))
            .thumb(move |editor, width| shape_thumb(editor, thumb, width))
            .tile_columns(SHAPE_TILE_COLUMNS)
            .tile_width(crate::menu_tiles::SMALL_TILE_WIDTH)
            .into()
    };
    let mut items = vec![
        tile("docx.shape.line", "remove", ShapeTile::Line(LineKind::Straight, ArrowKind::None)),
        tile("docx.shape.arrow", "arrow_right_alt", ShapeTile::Line(LineKind::Straight, ArrowKind::Single)),
        tile("docx.shape.elbow", "turn_right", ShapeTile::Line(LineKind::Bent, ArrowKind::None)),
        tile("docx.shape.elbow-arrow", "turn_right", ShapeTile::Line(LineKind::Bent, ArrowKind::Single)),
        tile("docx.shape.curved", "gesture", ShapeTile::Line(LineKind::Curved, ArrowKind::None)),
        tile("docx.shape.curved-arrow", "gesture", ShapeTile::Line(LineKind::Curved, ArrowKind::Single)),
        MenuEntry::Separator,
    ];
    items.extend(SHAPES.iter().map(|&(preset, icon, id)| tile(id, icon, ShapeTile::Preset(preset))));
    items
}

pub fn smartart_insert_items() -> Vec<MenuEntry> {
    vec![
        MenuItem::tr("pptx.insert.smartart.list").icon("view_list").on(|e, _, cx| e.insert_smartart(crate::smartart::SmartArtKind::BasicBlockList, cx)).into(),
        MenuItem::tr("pptx.insert.smartart.vlist").icon("format_list_bulleted").on(|e, _, cx| e.insert_smartart(crate::smartart::SmartArtKind::VerticalList, cx)).into(),
        MenuEntry::Separator,
        MenuItem::tr("pptx.insert.smartart.process").icon("arrow_forward").on(|e, _, cx| e.insert_smartart(crate::smartart::SmartArtKind::BasicProcess, cx)).into(),
        MenuItem::tr("pptx.insert.smartart.chevron").icon("double_arrow").on(|e, _, cx| e.insert_smartart(crate::smartart::SmartArtKind::ContinuousChevronProcess, cx)).into(),
        MenuEntry::Separator,
        MenuItem::tr("pptx.insert.smartart.cycle").icon("autorenew").on(|e, _, cx| e.insert_smartart(crate::smartart::SmartArtKind::BasicCycle, cx)).into(),
        MenuItem::tr("pptx.insert.smartart.hierarchy").icon("account_tree").on(|e, _, cx| e.insert_smartart(crate::smartart::SmartArtKind::OrganizationChart, cx)).into(),
        MenuItem::tr("pptx.insert.smartart.relationship").icon("sync_alt").on(|e, _, cx| e.insert_smartart(crate::smartart::SmartArtKind::BasicRelationship, cx)).into(),
        MenuItem::tr("pptx.insert.smartart.matrix").icon("grid_view").on(|e, _, cx| e.insert_smartart(crate::smartart::SmartArtKind::BasicMatrix, cx)).into(),
        MenuItem::tr("pptx.insert.smartart.pyramid").icon("change_history").on(|e, _, cx| e.insert_smartart(crate::smartart::SmartArtKind::BasicPyramid, cx)).into(),
        MenuItem::tr("pptx.insert.smartart.picture").icon("image").on(|e, _, cx| e.insert_smartart(crate::smartart::SmartArtKind::PictureList, cx)).into(),
    ]
}


/// The kinds of picture a shape gallery draws (`shape_thumb`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeThumb {
    /// A closed preset shape (`rect`, `star5`…) as a new one is made: filled, with an outline.
    Preset(&'static str),
    /// A line or connector preset (`line`, `bentConnector3`, `curvedConnector3`…): an outline only, from the bottom left to the top
    /// right, with an arrow head at its end or not.
    Line { preset: &'static str, arrow: bool },
}

/// The picture of a shape in a gallery of the menus (挿入 > 図形 of each screen), `width` pixels wide and 4:3: the shape drawn by the
/// shapes' own drawing (the preset definitions of ECMA-376, `ibis_formats::preset_geometry`), as it is when inserted (the fill and
/// outline of a new shape), inside a margin. The three screens' galleries are made of this one part.
pub fn shape_thumb(editor: &crate::editor::BaseEditor, thumb: ShapeThumb, width: f32) -> gpui_kit::AnyElement {
    use gpui_kit::{div, IntoElement as _, ParentElement as _, Styled as _};
    let scale = width / THUMB_WIDTH_EMU as f32;
    // The colours a shape is inserted in, of the file's theme (they change with its colour scheme, GitHub issue #389).
    let shape = thumb_shape(&crate::format::theme_ten(editor), thumb);
    div().size_full().child(ibis_office_render::shape_view::shape_element(&shape, shape.frame, scale, &editor.resources, None)).into_any_element()
}

/// The width of a gallery's picture in EMU (the same unit the shapes are laid out in); it is 4:3.
pub const THUMB_WIDTH_EMU: i64 = 4_572_000;

/// The shape a gallery's picture draws (`shape_thumb`), at its place in a picture [`THUMB_WIDTH_EMU`] wide and 4:3, in the colours of the theme `ten` (the pickers' order).
pub fn thumb_shape(ten: &[ibis_doc_model::Rgb; 10], thumb: ShapeThumb) -> Shape {
    let height_emu = THUMB_WIDTH_EMU * 3 / 4;
    // The margin: a tenth of the width at the sides and of the height above and below.
    let (mx, my) = (THUMB_WIDTH_EMU / 10, height_emu / 10);
    let room = EmuRect::new(mx, my, THUMB_WIDTH_EMU - 2 * mx, height_emu - 2 * my);
    let mut frame = room;
    let (fill_color, line_color) = ibis_doc_model::new_shape_colors(ten);
    let kind = match thumb {
        ShapeThumb::Preset(preset) => {
            let geometry = ibis_formats::preset_geometry(preset).unwrap_or(Geometry::Rect);
            // A shape that reaches out of its frame (the point of a callout, GitHub issue #452) is made smaller, so that all of it is in the picture's room.
            if let Geometry::Formula(formula) = &geometry {
                frame = frame_holding_outline(formula, room);
            }
            ShapeKind::Auto(AutoShape::new(geometry, Fill::Solid(fill_color), Some(Stroke::solid(line_color, 12_700))))
        }
        ShapeThumb::Line { preset, arrow } => {
            // A line has no fill, and the picture's white turns dark in the dark appearance (`palette::rgb`): there the theme's dark line is drawn in the chrome's
            // counterpart of it (the lightness turned over, the hue kept), or it is about as dark as the picture under it (GitHub issue #452).
            let line_color = if crate::palette::is_dark() { ibis_doc_model::Color { rgb: ibis_doc_model::Rgb(crate::palette::darker(line_color.rgb.0)), theme: None, ..line_color } } else { line_color };
            let mut stroke = Stroke::solid(line_color, 19_050);
            if arrow {
                stroke.tail = ibis_doc_model::LineEnd::parse(Some("triangle"), None, None);
            }
            match ibis_formats::preset_geometry(preset).filter(|_| preset != "line") {
                Some(geometry) => ShapeKind::Auto(AutoShape::new(geometry, Fill::None, Some(stroke))),
                None => ShapeKind::Line(stroke),
            }
        }
    };
    let mut shape = Shape::new(ShapeId(u64::MAX), frame, kind);
    // A line runs from the bottom left to the top right, as Word's gallery draws them.
    if matches!(thumb, ShapeThumb::Line { .. }) {
        shape.flip_v = true;
    }
    shape
}

/// The frame for `formula` that puts the whole of its outline inside `room`: `room` itself when the outline stays in its frame, otherwise a frame made smaller about
/// the same proportions (the preset's formulas are of the frame's size, so the shape keeps its form) and moved so that the outline's box is centred in `room`.
fn frame_holding_outline(formula: &ibis_doc_model::FormulaGeometry, room: EmuRect) -> EmuRect {
    let (w, h) = (room.width as f64, room.height as f64);
    let (mut x0, mut y0, mut x1, mut y1) = (0.0f64, 0.0f64, w, h);
    for outline in formula.outline(w, h) {
        for (x, y) in outline.subpaths.iter().flat_map(|p| p.points.iter().copied()) {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    let scale = (w / (x1 - x0)).min(h / (y1 - y0));
    if !(scale.is_finite() && scale < 1.0) {
        return room;
    }
    let (nw, nh) = (w * scale, h * scale);
    // The outline's box in the smaller frame, and its centre put on the room's centre.
    let (bx0, by0, bw, bh) = (x0 * scale, y0 * scale, (x1 - x0) * scale, (y1 - y0) * scale);
    let x = room.x as f64 + (w - bw) / 2.0 - bx0;
    let y = room.y as f64 + (h - bh) / 2.0 - by0;
    EmuRect::new(x.round() as i64, y.round() as i64, nw.round() as i64, nh.round() as i64)
}

/// Encode RGBA pixels as PNG bytes (K0230 RV10).
fn encode_rgba_png(rgba: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    use image::ImageEncoder as _;
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(rgba, width, height, image::ExtendedColorType::Rgba8)
        .ok()?;
    Some(png)
}

/// Rasterize an SVG to PNG bytes at its validated natural pixel size using GPUI's built-in `SvgRenderer` (no extra dependencies).
fn rasterize_svg_to_png(svg_bytes: &[u8], (w, h): (u32, u32)) -> Option<(Vec<u8>, (u32, u32))> {
    if w == 0 || h == 0 || !ibis_formats::image_limit::within(w, h) {
        return None;
    }
    let renderer = gpui_kit::SvgRenderer::new(std::sync::Arc::new(()));
    let parsed = renderer.parse_svg(svg_bytes).ok()?;
    let target = gpui_kit::SvgSize::ExactSize(gpui_kit::size(
        gpui_kit::DevicePixels(w as i32),
        gpui_kit::DevicePixels(h as i32),
    ));
    let rendered = renderer.render_parsed(&parsed, target).ok()?;
    let px_size = rendered.size(0);
    let rw = u32::try_from(px_size.width.0).ok().filter(|&v| v > 0)?;
    let rh = u32::try_from(px_size.height.0).ok().filter(|&v| v > 0)?;
    if !ibis_formats::image_limit::within(rw, rh) {
        return None;
    }
    let bgra = rendered.pixels(0)?;
    let bgra_slice: &[u8] = &bgra;
    if bgra_slice.len() != (rw as usize).saturating_mul(rh as usize).saturating_mul(4) {
        return None;
    }
    // limit-ok: rw * rh is bounded by ibis_formats::image_limit::within(rw, rh) above.
    let mut rgba = Vec::with_capacity(bgra_slice.len());
    for chunk in bgra_slice.chunks_exact(4) {
        rgba.extend_from_slice(&[chunk[2], chunk[1], chunk[0], chunk[3]]);
    }
    let png = encode_rgba_png(&rgba, rw, rh)?;
    Some((png, (rw, rh)))
}

/// Read EXIF Orientation tag (1..=8) from a JPEG APP1 segment if present.
fn jpeg_exif_orientation(data: &[u8]) -> Option<u16> {
    let mut i = 2usize;
    while i + 4 <= data.len() {
        if data[i] != 0xff {
            i += 1;
            continue;
        }
        let marker = data[i + 1];
        if marker == 0xda || marker == 0xd9 {
            break;
        }
        if marker == 0xd8 || marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
            i += 2;
            continue;
        }
        let len = ((data[i + 2] as usize) << 8) | data[i + 3] as usize;
        if len < 2 || i + 2 + len > data.len() {
            break;
        }
        if marker == 0xe1 && len >= 16 && data.get(i + 4..i + 10) == Some(b"Exif\0\0") {
            let tiff = &data[i + 10..i + 2 + len];
            let le = match tiff.get(0..2) {
                Some(b"II") => true,
                Some(b"MM") => false,
                _ => return None,
            };
            let u16_at = |o: usize| -> Option<u16> {
                let b: [u8; 2] = tiff.get(o..o + 2)?.try_into().ok()?;
                Some(if le { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) })
            };
            let u32_at = |o: usize| -> Option<u32> {
                let b: [u8; 4] = tiff.get(o..o + 4)?.try_into().ok()?;
                Some(if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
            };
            let ifd0 = u32_at(4)? as usize;
            let count = u16_at(ifd0)? as usize;
            for idx in 0..count {
                let entry = ifd0 + 2 + idx * 12;
                if u16_at(entry)? == 0x0112 {
                    return u16_at(entry + 8);
                }
            }
            return None;
        }
        i += 2 + len;
    }
    None
}

/// Detect media format from filename extension or magic header bytes (K0230 RV10).
fn detect_picture_format(name: &str, data: &[u8]) -> ibis_doc_model::MediaFormat {
    use ibis_doc_model::MediaFormat;
    let by_ext = MediaFormat::from_path(name);
    if !matches!(by_ext, MediaFormat::Other) {
        return by_ext;
    }
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        MediaFormat::Png
    } else if data.starts_with(&[0xff, 0xd8, 0xff]) {
        MediaFormat::Jpeg
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        MediaFormat::Gif
    } else if data.starts_with(b"BM") {
        MediaFormat::Bmp
    } else if data.starts_with(b"II*\0") || data.starts_with(b"MM\0*") {
        MediaFormat::Tiff
    } else if is_svg_header(data) {
        MediaFormat::Svg
    } else {
        MediaFormat::Other
    }
}

/// Normalize a validated raster format (PNG/JPEG/GIF/BMP/TIFF) into PNG or RGB JPEG without recursion.
fn prepare_raster_vsdx_bitmap(
    format: ibis_doc_model::MediaFormat,
    data: Vec<u8>,
    pixels: (u32, u32),
) -> Option<(ibis_doc_model::diagram::DiagramPicture, bool)> {
    use ibis_doc_model::MediaFormat;
    use ibis_doc_model::diagram::{DiagramPicture, DiagramPictureFormat};
    match format {
        MediaFormat::Png => Some((
            DiagramPicture {
                bytes: std::sync::Arc::from(data),
                format: DiagramPictureFormat::Png,
                pixels,
            },
            false,
        )),
        MediaFormat::Jpeg => {
            let orient = jpeg_exif_orientation(&data).unwrap_or(1);
            let needs_norm = ibis_office_render::cmyk_jpeg::is_cmyk(&data) || matches!(orient, 2..=8);
            if !needs_norm {
                return Some((
                    DiagramPicture {
                        bytes: std::sync::Arc::from(data),
                        format: DiagramPictureFormat::Jpeg,
                        pixels,
                    },
                    false,
                ));
            }
            #[cfg(not(target_family = "wasm"))]
            {
                let mut img = ibis_office_render::cmyk_jpeg::jpeg_pixels(&data)?;
                img = match orient {
                    2 => img.fliph(),
                    3 => img.rotate180(),
                    4 => img.flipv(),
                    5 => img.rotate90().fliph(),
                    6 => img.rotate90(),
                    7 => img.rotate270().fliph(),
                    8 => img.rotate270(),
                    _ => img,
                };
                let rgba = img.to_rgba8();
                let (w, h) = rgba.dimensions();
                if !ibis_formats::image_limit::within(w, h) {
                    return None;
                }
                let png = encode_rgba_png(rgba.as_raw(), w, h)?;
                Some((
                    DiagramPicture {
                        bytes: std::sync::Arc::from(png),
                        format: DiagramPictureFormat::Png,
                        pixels: (w, h),
                    },
                    true,
                ))
            }
            #[cfg(target_family = "wasm")]
            {
                if let Some(png) = ibis_office_render::cmyk_jpeg::as_png(&data) {
                    return Some((DiagramPicture { bytes: std::sync::Arc::from(png), format: DiagramPictureFormat::Png, pixels }, true));
                }
                Some((
                    DiagramPicture {
                        bytes: std::sync::Arc::from(data),
                        format: DiagramPictureFormat::Jpeg,
                        pixels,
                    },
                    false,
                ))
            }
        }
        MediaFormat::Gif | MediaFormat::Bmp | MediaFormat::Tiff => {
            #[cfg(not(target_family = "wasm"))]
            {
                let img_fmt = match format {
                    MediaFormat::Gif => image::ImageFormat::Gif,
                    MediaFormat::Bmp => image::ImageFormat::Bmp,
                    MediaFormat::Tiff => image::ImageFormat::Tiff,
                    _ => return None,
                };
                // jpeg-ok: a GIF, a BMP or a TIFF
                let rgba = image::load_from_memory_with_format(&data, img_fmt).ok()?.to_rgba8();
                let (w, h) = rgba.dimensions();
                if !ibis_formats::image_limit::within(w, h) {
                    return None;
                }
                let png = encode_rgba_png(rgba.as_raw(), w, h)?;
                Some((
                    DiagramPicture {
                        bytes: std::sync::Arc::from(png),
                        format: DiagramPictureFormat::Png,
                        pixels: (w, h),
                    },
                    true,
                ))
            }
            #[cfg(target_family = "wasm")]
            {
                let _ = data;
                None
            }
        }
        _ => None,
    }
}

/// Validate and normalize an image into a Visio-compatible bitmap (PNG or JPEG) for `.vsdx` diagrams (K0230 RV9/RV10/Q3-a).
/// Returns `(picture, converted_to_png)`. Non-PNG/JPEG formats (GIF, BMP, TIFF, SVG, EMF, WMF) and
/// CMYK/EXIF-rotated JPEGs are converted to PNG via the shared decoders (`validated_picture_size`, `ibis_emf`, `image`, `SvgRenderer`).
pub fn prepare_vsdx_bitmap(
    name: &str,
    data: Vec<u8>,
) -> Option<(ibis_doc_model::diagram::DiagramPicture, bool)> {
    use ibis_doc_model::MediaFormat;
    use ibis_doc_model::diagram::{DiagramPicture, DiagramPictureFormat};
    if data.is_empty() {
        return None;
    }
    let format = detect_picture_format(name, &data);
    let pixels = validated_picture_size(format, &data)?;
    if !ibis_formats::image_limit::within(pixels.0, pixels.1) {
        return None;
    }
    match format {
        MediaFormat::Png | MediaFormat::Jpeg | MediaFormat::Gif | MediaFormat::Bmp | MediaFormat::Tiff => {
            prepare_raster_vsdx_bitmap(format, data, pixels)
        }
        MediaFormat::Svg => {
            let (png, (w, h)) = rasterize_svg_to_png(&data, pixels)?;
            Some((
                DiagramPicture {
                    bytes: std::sync::Arc::from(png),
                    format: DiagramPictureFormat::Png,
                    pixels: (w, h),
                },
                true,
            ))
        }
        MediaFormat::Emf => {
            let (png, (w, h)) = match ibis_emf::emf_picture(&data)? {
                ibis_emf::Picture::Svg(svg) => rasterize_svg_to_png(svg.as_bytes(), pixels)?,
                ibis_emf::Picture::Image(fmt, img_bytes) => {
                    let media_fmt = match fmt {
                        ibis_emf::ImageFormat::Png => MediaFormat::Png,
                        ibis_emf::ImageFormat::Jpeg => MediaFormat::Jpeg,
                        ibis_emf::ImageFormat::Gif => MediaFormat::Gif,
                        ibis_emf::ImageFormat::Bmp => MediaFormat::Bmp,
                        ibis_emf::ImageFormat::Tiff => MediaFormat::Tiff,
                    };
                    let inner_px = validated_picture_size(media_fmt, &img_bytes)?;
                    if !ibis_formats::image_limit::within(inner_px.0, inner_px.1) {
                        return None;
                    }
                    let (pic, _) = prepare_raster_vsdx_bitmap(media_fmt, img_bytes, inner_px)?;
                    if pic.format == DiagramPictureFormat::Png {
                        (pic.bytes.to_vec(), pic.pixels)
                    } else {
                        #[cfg(not(target_family = "wasm"))]
                        {
                            let rgba = ibis_office_render::cmyk_jpeg::jpeg_pixels(&pic.bytes)?.to_rgba8();
                            let (rw, rh) = rgba.dimensions();
                            (encode_rgba_png(rgba.as_raw(), rw, rh)?, (rw, rh))
                        }
                        #[cfg(target_family = "wasm")]
                        return Some((pic, true));
                    }
                }
            };
            Some((
                DiagramPicture {
                    bytes: std::sync::Arc::from(png),
                    format: DiagramPictureFormat::Png,
                    pixels: (w, h),
                },
                true,
            ))
        }
        MediaFormat::Wmf => {
            let svg = ibis_emf::wmf_to_svg(&data)?;
            let (png, (w, h)) = rasterize_svg_to_png(svg.as_bytes(), pixels)?;
            Some((
                DiagramPicture {
                    bytes: std::sync::Arc::from(png),
                    format: DiagramPictureFormat::Png,
                    pixels: (w, h),
                },
                true,
            ))
        }
        _ => None,
    }
}

/// Decode a PNG or JPEG diagram bitmap into a GPUI [`gpui_kit::RenderImage`] for rendering on the VSDX canvas (K0230).
pub fn decode_diagram_render_image(
    format: ibis_doc_model::diagram::DiagramPictureFormat,
    bytes: &[u8],
) -> Option<std::sync::Arc<gpui_kit::RenderImage>> {
    use ibis_doc_model::diagram::DiagramPictureFormat;
    #[cfg(not(target_family = "wasm"))]
    {
        let fmt = match format {
            DiagramPictureFormat::Png => image::ImageFormat::Png,
            DiagramPictureFormat::Jpeg => image::ImageFormat::Jpeg,
        };
        let (w, h) = image::ImageReader::with_format(std::io::Cursor::new(bytes), fmt)
            .into_dimensions()
            .ok()?;
        if !ibis_formats::image_limit::within(w, h) {
            return None;
        }
        let mut rgba = match format {
            DiagramPictureFormat::Jpeg => ibis_office_render::cmyk_jpeg::jpeg_pixels(bytes)?,
            // jpeg-ok: a PNG
            DiagramPictureFormat::Png => image::load_from_memory_with_format(bytes, fmt).ok()?,
        }
        .to_rgba8();
        // GPUI RenderImage expects BGRA byte order.
        for px in rgba.pixels_mut() {
            px.0.swap(0, 2);
        }
        Some(std::sync::Arc::new(gpui_kit::RenderImage::new([image::Frame::new(rgba)])))
    }
    #[cfg(target_family = "wasm")]
    {
        let gpui_fmt = match format {
            DiagramPictureFormat::Png => gpui_kit::ImageFormat::Png,
            DiagramPictureFormat::Jpeg => gpui_kit::ImageFormat::Jpeg,
        };
        let img = gpui_kit::Image::from_bytes(gpui_fmt, bytes.to_vec());
        img.to_image_data(gpui_kit::SvgRenderer::new(std::sync::Arc::new(()))).ok()
    }
}
