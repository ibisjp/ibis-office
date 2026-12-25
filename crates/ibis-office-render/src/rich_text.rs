// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A paragraph whose runs differ in size, laid out and wrapped as one text.
//!
//! GPUI's styled text has one font size, so a paragraph that mixes sizes
//! (a large number with a small unit, a superscript note mark) is laid out
//! here: it is broken into lines across its runs, each line is as high as
//! its largest run, and the runs of a line sit on a shared baseline or line
//! up as `a:pPr/@fontAlgn` asks.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::*;
use ibis_doc_model::{FontAlign, TextAlign};

use crate::line_break::{Kinsoku, LatinBreaks, may_break};
use crate::math_view::{self, MathBox};
use crate::font_metrics::{POWERPOINT_SINGLE, natural_below, powerpoint_below_baseline};

/// The size of a pixel of the device Office draws a PDF on, in points: 600 dpi. Its emboldened glyphs (Excel's PDF: `0.12 Tc` on a
/// bold of a typeface without one; PowerPoint's: a bold run 18.12 pt a character) are a pixel wider.
const OFFICE_PDF_DEVICE_PIXEL_PT: f32 = 72.0 / 600.0;

/// A run of the paragraph, ready to draw.
#[derive(Clone, Debug)]
pub struct Piece {
    /// 縦中横 of vertical writing: `None` sets the digits as PowerPoint does (two by two); `Some` as the run says (Word's).
    pub tate: Option<ibis_doc_model::TateChuYoko>,
    /// The run's 文字の拡大縮小 (`w:w`) as a factor: what a 縦中横 run is squeezed by (and all of it; 行の幅に合わせる adds none).
    pub(crate) tate_scale: f32,
    pub text: String,
    pub font: Font,
    /// The size drawn, in pixels (smaller than the run's size for a
    /// superscript or subscript).
    pub size: f32,
    /// The run says no size of its own (it takes the one the styles give). A line's height and baseline count such a run at the larger of
    /// that size and its paragraph's mark's (see `lay_out`).
    pub inherits_size: bool,
    pub color: Hsla,
    pub underline: bool,
    /// How the underline is drawn (`a:rPr/@u`).
    pub underline_kind: ibis_doc_model::Underline,
    /// How far the run is raised above the baseline, in pixels (negative
    /// lowers it).
    pub raise: f32,
    /// Added after each character, in pixels.
    pub spacing: f32,
    /// Added after each character of a bold the typeface does not have (drawn by thickening the regular glyphs), in
    /// pixels: Office's PDF device is 600 dpi and its emboldening widens a glyph by a pixel of it (0.12 pt). Set by
    /// `lay_out` from the typeface the text is shaped with.
    pub(crate) synthetic_bold: std::cell::Cell<f32>,
    /// Background colour behind the characters (a highlighter).
    pub highlight: Option<Hsla>,
    /// Outline around the characters: colour and width in pixels.
    pub outline: Option<(Hsla, f32)>,
    /// Shadow behind the characters: colour, offset (dx, dy) and blur radius in pixels.
    pub shadow: Option<(Hsla, f32, f32, f32)>,
    /// Inner shadow inside the characters (`a:innerShdw`): colour, offset (dx, dy) and blur radius in pixels.
    pub inner_shadow: Option<(Hsla, f32, f32, f32)>,
    /// A glow round the characters: colour, radius in pixels and the characters' font size in points (the glow's size depends on it,
    /// `text_glow_scale`).
    pub glow: Option<(Hsla, f32, f32)>,
    /// A reflection of the characters under them (`text_reflection`).
    pub reflection: Option<ibis_doc_model::Reflection>,
    /// The characters painted with a gradient or a pattern (`a:gradFill`,
    /// `a:pattFill`) instead of `color`, across the run's stretch of a line.
    pub fill: Option<ibis_doc_model::Fill>,
    /// The font's ascent and descent at `size`, in pixels.
    pub ascent: f32,
    pub descent: f32,
    /// A line through the characters (`a:rPr/@strike`).
    pub strike: ibis_doc_model::Strike,
    /// The run's size the strike is placed for, in pixels (the same for a
    /// small capital as for the capitals around it).
    pub strike_size: f32,
    /// A formula drawn typeset in place of `text` (which stays its one-line
    /// form, so that positions in it still count).
    pub math: Option<ibis_doc_model::math::Math>,
    /// Run border box (`w:bdr` inside a Word text box): `(color, width_px, space_px)`.
    pub border: Option<(Hsla, f32, f32)>,
    /// Fallback kana advance widths (U+3040..=U+30FF, in `1/256 em`) when
    /// substituting an uninstalled typeface such as `Meiryo UI`.
    pub(crate) kana_widths: Option<&'static [u16; 192]>,
    /// The advance widths of an uninstalled typeface (`UD デジタル 教科書体 NK`) whose characters are not as wide as the substitute font's
    /// (`fallback_widths`).
    pub(crate) advance_table: Option<&'static crate::fallback_widths::AdvanceTable>,
    /// Whether the piece substitutes an uninstalled proportional Japanese typeface
    /// (`ＭＳ Ｐ`, `HGP`, `Meiryo UI`), so full-width alphanumerics use proportional advances.
    pub(crate) proportional_alnum: bool,
    /// The East Asian language of the run (`a:rPr/@lang` and `altLang`, `ibis_doc_model::east_asian_language`): which line-start list it follows and
    /// whether its 、。 hang with `hangingPunct` (see `Kinsoku`, `hangs`).
    pub(crate) east_asian_lang: ibis_doc_model::EastAsianLang,
    /// A line of this piece on a worksheet's shape (`SheetLine`), or `None` where the lines are PowerPoint's.
    pub sheet_line_em: Option<SheetLine>,
    /// The line Word gives this piece in a Word document's shape, as `sheet_line_em` (Word's line of a typeface is Excel's: the Windows ascent with GDI's external leading,
    /// an East Asian typeface's room half above). Only what a reflection fades over is taken from it (`Line::above`); the shape's lines are laid out as they are.
    pub word_line: Option<SheetLine>,
}

/// A line of a worksheet's shape (Excel for Windows) for one piece: of the typeface its characters are drawn in, which for the Japanese characters of a Latin
/// typeface is the one that stands in for it (`Resources::default_east_asian_style`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SheetLine {
    /// The line in ems and whether it is cut to whole pixels of the printer (`Resources::sheet_line_em`).
    pub em: f32,
    pub whole: bool,
    /// That typeface's ascent and descent, pixels.
    pub ascent: f32,
    pub descent: f32,
}

impl Piece {
    /// The space added after each character, in pixels: the run's character spacing and the widening of an emboldened
    /// glyph.
    pub(crate) fn spacing_px(&self) -> f32 {
        self.spacing + self.synthetic_bold.get()
    }
}

/// How much the radius of a text's glow (`a:glow/@rad`) is scaled by in Windows PowerPoint, for characters `size_pt` points
/// high: the glow is the shape's (grown by half, blurred by a sixth) of a radius `rad * s`, and `s` depends on the font size
/// alone (not on the radius, the typeface or bold). Fitted `s = 0.0527 * size_pt^(2/3)` to 176 measurements of Windows
/// PowerPoint 16.0.20527 (8 to 130 pt, radii 2.5 to 50 pt, five typefaces, within 5 %; median per size rms 1.8 %):
/// `tasks/doc/glow-measurements-20261106.md`. Below 8 pt and above 130 pt it is an extrapolation. The user allowed this
/// fitted formula for the glow of text (2026-11-06), an exception to the rule against ad hoc factors.
pub fn text_glow_scale(size_pt: f32) -> f32 {
    0.0527 * size_pt.max(0.0).powf(2.0 / 3.0)
}

/// How much smaller PowerPoint draws a small capital than a capital.
pub(crate) const SMALL_CAPS_SCALE: f32 = 0.8;

/// `text` drawn with capitals `caps`: the pieces, each with the fraction of
/// the run's size it is drawn at. Each character becomes one (a letter whose
/// capital is several characters, like ß, is kept), so that the characters
/// keep their positions in the text.
pub fn capitals(text: &str, caps: ibis_doc_model::Caps) -> Vec<(String, f32)> {
    let upper = |c: char| {
        let mut u = c.to_uppercase();
        match (u.next(), u.next()) {
            (Some(one), None) => one,
            _ => c,
        }
    };
    match caps {
        ibis_doc_model::Caps::None => vec![(text.to_string(), 1.0)],
        ibis_doc_model::Caps::All => vec![(text.chars().map(upper).collect(), 1.0)],
        ibis_doc_model::Caps::Small => {
            let mut out: Vec<(String, f32)> = Vec::new();
            for c in text.chars() {
                let small = c.is_lowercase() && upper(c) != c;
                let k = if small { SMALL_CAPS_SCALE } else { 1.0 };
                match out.last_mut() {
                    Some((t, last)) if *last == k => t.push(upper(c)),
                    _ => out.push((upper(c).to_string(), k)),
                }
            }
            if out.is_empty() {
                out.push((String::new(), 1.0));
            }
            out
        }
    }
}

/// The lines through a piece's characters (`a:rPr/@strike`), as rectangles
/// (x, y, width, height) for a stretch from the baseline's start (`x`, `y`),
/// `advance` wide.
fn strike_rects(piece: &Piece, (x, y): (f32, f32), advance: f32) -> Vec<(f32, f32, f32, f32)> {
    let size = piece.strike_size;
    let thickness = (size * STRIKE_THICKNESS).max(0.5);
    let middle = y - size * STRIKE_HEIGHT;
    match piece.strike {
        ibis_doc_model::Strike::None => Vec::new(),
        ibis_doc_model::Strike::Single => vec![(x, middle - thickness / 2.0, advance, thickness)],
        ibis_doc_model::Strike::Double => {
            let gap = size * DOUBLE_STRIKE_GAP / 2.0;
            vec![(x, middle - gap - thickness / 2.0, advance, thickness), (x, middle + gap - thickness / 2.0, advance, thickness)]
        }
    }
}

/// Where PowerPoint puts a strike's middle above the baseline, and how thick
/// it draws it, in ems; and how far apart the middles of a double strike's
/// lines are (measured in PowerPoint's PDF: 20 pt Calibri and Yu Gothic, a
/// 1 pt line 4.35 pt above the baseline; a double strike's 2 pt apart).
const STRIKE_HEIGHT: f32 = 0.2175;
const STRIKE_THICKNESS: f32 = 0.05;
const DOUBLE_STRIKE_GAP: f32 = 0.1;

/// An underline's shape below the baseline, as PowerPoint for Mac draws it
/// (measured in its PDF at 14, 20, 28 and 32 pt, Calibri and 游ゴシック):
/// its lines are `t` thick, Calibri's underline thickness (0.0654 em) down
/// to whole points; a single line's top is the font's underline position
/// rounded to whole points below the baseline (`p`: Calibri's 0.1133 em,
/// 游ゴシック's 0.1001), a heavy one's, a double one's band's and a wave's `t`
/// higher; dashes are measured in `t` from where the underline starts.
/// Lengths here are in pixels.
enum UnderlineShape {
    /// Lines (top, height) across, dashed as `dashes` (on, off, …; none:
    /// solid).
    Lines { lines: Vec<(f32, f32)>, dashes: &'static [f32] },
    /// Zigzag bands: each band's top, how far it goes down and back (the
    /// zigzag's depth) and its vertical thickness; it peaks every `2t`.
    Wave { tops: Vec<f32>, depth: f32, thickness: f32 },
}

/// A run's underline thickness in pixels for a run `size` pixels high at
/// `px_per_point` (0: not rounded to points).
fn underline_thickness(size: f32, px_per_point: f32) -> f32 {
    const THICKNESS: f32 = 0.0654;
    if px_per_point > 0.0 {
        (size / px_per_point * THICKNESS).floor().max(1.0) * px_per_point
    } else {
        (size * THICKNESS).max(0.5)
    }
}

/// The underline position below the baseline, in ems: Calibri's, and
/// 游ゴシック's for East Asian text.
const UNDERLINE_POSITION: f32 = 0.1133;
const EAST_ASIAN_UNDERLINE_POSITION: f32 = 0.1001;

/// An underline's top below the baseline (`p` of `underline_shape`), in
/// pixels.
fn underline_position(piece: &Piece, px_per_point: f32) -> f32 {
    let em = if piece.text.chars().any(is_cjk) { EAST_ASIAN_UNDERLINE_POSITION } else { UNDERLINE_POSITION };
    let p = piece.strike_size * em;
    if px_per_point > 0.0 { (p / px_per_point).round() * px_per_point } else { p }
}

fn underline_shape(kind: ibis_doc_model::Underline, t: f32, p: f32, point: f32) -> UnderlineShape {
    use ibis_doc_model::Underline as U;
    const SOLID: &[f32] = &[];
    const DOTTED: &[f32] = &[1.0, 1.0];
    const DASH: &[f32] = &[3.0, 2.0];
    const LONG: &[f32] = &[7.0, 4.0];
    const DOT_DASH: &[f32] = &[3.0, 2.0, 1.0, 2.0];
    const DOT_DOT_DASH: &[f32] = &[3.0, 2.0, 1.0, 2.0, 1.0, 2.0];
    let thin = |dashes| UnderlineShape::Lines { lines: vec![(p, t)], dashes };
    let heavy = |dashes| UnderlineShape::Lines { lines: vec![(p - t, t)], dashes };
    match kind {
        U::Single | U::Words => thin(SOLID),
        U::Dotted => thin(DOTTED),
        U::Dash => thin(DASH),
        U::DashLong => thin(LONG),
        U::DotDash => thin(DOT_DASH),
        U::DotDotDash => thin(DOT_DOT_DASH),
        // The heavy dashed lines are as thick as the thin ones (measured).
        U::DottedHeavy => heavy(DOTTED),
        U::DashHeavy => heavy(DASH),
        U::DashLongHeavy => heavy(LONG),
        U::DotDashHeavy => heavy(DOT_DASH),
        U::DotDotDashHeavy => heavy(DOT_DOT_DASH),
        U::Heavy => UnderlineShape::Lines { lines: vec![(p - t, t + point.max(0.0))], dashes: SOLID },
        U::Double => {
            // Two lines at the top and the bottom of a band `2t` high.
            let line = (t / 2.0).max(point.min(t));
            UnderlineShape::Lines { lines: vec![(p - t, line), (p + t - line, line)], dashes: SOLID }
        }
        U::Wavy => UnderlineShape::Wave { tops: vec![p - t], depth: t, thickness: t },
        U::WavyHeavy => UnderlineShape::Wave { tops: vec![p - t], depth: t, thickness: 2.0 * t },
        U::WavyDouble => UnderlineShape::Wave { tops: vec![p - 2.0 * t, p], depth: t, thickness: t },
    }
}

/// Paint a stretch's underline and strike: from the baseline's start
/// (`x`, `y`), `advance` wide, the underline's dashes and waves running on
/// from `origin`; turned by `turn`.
fn paint_decorations(piece: &Piece, (x, y): (f32, f32), advance: f32, origin: f32, px_per_point: f32, turn: Option<Turn>, window: &mut Window) {
    let rect = |window: &mut Window, (rx, ry, rw, rh): (f32, f32, f32, f32)| match turn {
        Some(turn) => paint_turned_rect(window, (rx, ry, rw, rh), piece.color, turn),
        None => window.paint_quad(fill(Bounds::new(point(px(rx), px(ry)), size(px(rw), px(rh))), piece.color)),
    };
    if piece.underline && advance > 0.0 {
        let t = underline_thickness(piece.strike_size, px_per_point);
        let unit = t;
        let end = x + advance;
        match underline_shape(piece.underline_kind, t, underline_position(piece, px_per_point), px_per_point) {
            UnderlineShape::Lines { lines, dashes } => {
                for (top, height) in lines {
                    let top = y + top;
                    if dashes.is_empty() {
                        rect(window, (x, top, advance, height));
                        continue;
                    }
                    let period: f32 = dashes.iter().sum::<f32>() * unit;
                    let mut at = origin + ((x - origin) / period).floor() * period;
                    while at < end {
                        let mut d = at;
                        for (k, len) in dashes.iter().enumerate() {
                            let next = d + len * unit;
                            if k % 2 == 0 {
                                let (a, b) = (d.max(x), next.min(end));
                                if b > a {
                                    rect(window, (a, top, b - a, height));
                                }
                            }
                            d = next;
                        }
                        at += period;
                    }
                }
            }
            UnderlineShape::Wave { tops, depth, thickness } => {
                // A zigzag band: its top edge at a peak every `2t` from
                // where the underline starts, `depth` lower between, its
                // bottom edge `thickness` below its top edge.
                let half = unit;
                for top in tops {
                    let top = y + top;
                    let at = |a: f32| {
                        let phase = ((a - origin) / half).rem_euclid(2.0);
                        top + depth * (1.0 - (phase - 1.0).abs())
                    };
                    let mut xs = vec![x];
                    let mut k = ((x - origin) / half).floor() + 1.0;
                    while origin + k * half < end {
                        xs.push(origin + k * half);
                        k += 1.0;
                    }
                    xs.push(end);
                    let upper: Vec<(f32, f32)> = xs.iter().map(|&a| (a, at(a))).collect();
                    let mut corners: Vec<(f32, f32)> = upper.clone();
                    corners.extend(upper.iter().rev().map(|&(a, b)| (a, b + thickness)));
                    let corners: Vec<Point<Pixels>> = corners
                        .into_iter()
                        .map(|(a, b)| {
                            let (a, b) = turn.map_or((a, b), |t| t.apply(a, b));
                            point(px(a), px(b))
                        })
                        .collect();
                    if let Some(path) = crate::shape_view::polygon(&corners, None, true) {
                        window.paint_path(path, piece.color);
                    }
                }
            }
        }
    }
    for r in strike_rects(piece, (x, y), advance) {
        rect(window, r);
    }
}

/// The height of a line.
#[derive(Clone, Copy, Debug)]
pub enum LineRule {
    /// A multiple of the line's largest size.
    Multiple(f32),
    /// Exactly this many pixels.
    Fixed(f32),
}

/// What the lines of a text wrap round (GitHub issue #132): rectangles in the text's own layout frame (pixels from the
/// top-left corner of the text area, the lines running along x and following each other down y; vertical writing is laid out
/// turned, so its rectangles are given turned too).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineObstacles {
    pub rects: Vec<(ibis_doc_model::ObjectWrapKind, [f32; 4])>,
}

/// Where a line goes among the obstacles: from `offset` along the paragraph's width, `room` wide, after `drop` more space
/// above it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lane {
    offset: f32,
    room: f32,
    drop: f32,
    /// Text in columns: the line starts the next column; the space left in the column above it (not drawn, it is lost).
    jump: f32,
}

impl LineObstacles {
    /// The lane of a line `height` high whose top would be `y` (the text area's top = 0), in a text area `width` wide, when it
    /// must be at least `min_room` wide (one em of its largest characters). The widest stretch the obstacles leave
    /// beside the line takes it (as Word's wrap on the larger side); with none wide enough the line goes down to the bottom
    /// of the obstacle that is in its way (and 上下 leaves none beside it).
    fn lane(&self, y: f32, height: f32, width: f32, min_room: f32, x_shift: f32) -> Lane {
        use ibis_doc_model::ObjectWrapKind;
        let start = y;
        let mut y = y;
        loop {
            let mut blocked: Vec<(f32, f32)> = Vec::new();
            let mut bottom: Option<f32> = None;
            for (kind, [x0, y0, x1, y1]) in &self.rects {
                // An obstacle that is not over this column (text in columns: the picture lies over another column) is no obstacle of its lines: it neither blocks them nor
                // drops them below it (#132: a picture over the rear column made the first column's lines as wide as the room before it, and took the columns apart).
                if *x1 - x_shift <= 0.0 || *x0 - x_shift >= width {
                    continue;
                }
                if *y1 > y && *y0 < y + height {
                    blocked.push(match kind {
                        ObjectWrapKind::TopBottom | ObjectWrapKind::None => (0.0, width),
                        ObjectWrapKind::Square => ((x0 - x_shift).max(0.0), (x1 - x_shift).min(width)),
                    });
                    bottom = Some(bottom.map_or(*y1, |b: f32| b.min(*y1)));
                }
            }
            let Some(bottom) = bottom else { return Lane { offset: 0.0, room: width, drop: y - start, jump: 0.0 } };
            blocked.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut best = (0.0f32, 0.0f32);
            let mut at = 0.0f32;
            for (a, b) in blocked.iter().copied().chain(std::iter::once((width, width))) {
                if a - at > best.1 - best.0 {
                    best = (at, a);
                }
                at = at.max(b);
            }
            if best.1 - best.0 >= min_room.min(width) {
                return Lane { offset: best.0, room: best.1 - best.0, drop: y - start, jump: 0.0 };
            }
            y = bottom;
        }
    }
}

/// Text in columns among obstacles: the columns of a text are laid out one below the other in a strip of one column's width (`TextBlock::flow`),
/// the strip's position `s` being `column * height + the place in the column`. The lane of a line of `height` whose place in the strip
/// is `s`: a line that does not fit under the ones above in its column starts the next (`Lane::jump` is the space left), and the obstacles are
/// those of the column it is in, `pitch` further left for each column before it.
fn column_lane(o: &LineObstacles, s: f32, flow: (f32, f32, usize), height: f32, width: f32, min_room: f32, margin_left: f32) -> Lane {
    let (column_height, pitch, count) = flow;
    let mut s = s;
    let mut jump = 0.0f32;
    loop {
        let column = ((s / column_height.max(1.0)).floor().max(0.0) as usize).min(count.saturating_sub(1));
        let top = s - column as f32 * column_height;
        let last = column + 1 >= count;
        if !last && top > 0.5 && top + height > column_height + 0.5 {
            let next = (column + 1) as f32 * column_height;
            jump += next - s;
            s = next;
            continue;
        }
        let lane = o.lane(top, height, width, min_room, margin_left + column as f32 * pitch);
        if !last && top + lane.drop > 0.5 && top + lane.drop + height > column_height + 0.5 {
            let next = (column + 1) as f32 * column_height;
            jump += next - s;
            s = next;
            continue;
        }
        return Lane { jump, ..lane };
    }
}

#[derive(Clone, Debug)]
pub(crate) struct RichParagraph {
    /// What the lines wrap round, if anything.
    pub obstacles: Option<Rc<LineObstacles>>,
    /// A paragraph measured on its own (no painting) in a text in columns: the height of a column, the distance from one column's left edge
    /// to the next's and the number of columns, pixels (`TextBlock::flow`'s, for the paragraph's lines to be put in their columns).
    pub measure_flow: Option<(f32, f32, usize)>,
    pub pieces: Vec<Piece>,
    pub align: TextAlign,
    pub font_align: FontAlign,
    pub line: LineRule,
    /// The pitch of the line grid the paragraph is set on, in pixels (`Paragraph::grid_pitch`).
    pub grid_pitch: Option<f32>,
    pub wrap: bool,
    /// Whether the spaces at the end of a line count towards its width for centring and right alignment: in PowerPoint a text box that does not wrap
    /// (`wrap="none"`) keeps them (probe: 3 spaces after "ABCDEFGH" move a centred line half their width left and a right-aligned one all of it,
    /// before the end of the text, a line break and a paragraph break alike); one that wraps drops them.
    pub count_end_spaces: bool,
    /// Where the first line starts, from the element's left edge (negative
    /// for a hanging indent); the other lines start at the edge.
    pub first_line: f32,
    /// Left margin of the paragraph (`a:pPr/@marL`), in pixels.
    pub margin_left: f32,
    /// Tab stops (`a:pPr/a:tabLst`), in pixels from the text body's left inset.
    pub tabs: Vec<f32>,
    /// Default tab stop interval (`a:pPr/@defTabSz`), in pixels (0: unused).
    pub default_tab: f32,
    /// `a:pPr/@hangingPunct`: 、。，．,. may hang past the end of a line.
    pub hanging_punct: bool,
    /// `a:pPr/@latinLnBrk`: a line may break inside a Latin word.
    pub latin_line_break: bool,
    pub keep_hangul_words: bool,
    /// The width the lines are broken to, in pixels, when it is known
    /// exactly (else the element's width, which the layout rounds to
    /// pixels, so that the lines would break differently at each zoom).
    pub room: Option<f32>,
    /// Pixels per point: the baselines are put on whole points from the
    /// top of the text, as PowerPoint puts them (0: not rounded).
    pub px_per_point: f32,
    /// The text the paragraph is in, which places it and which its
    /// baselines are rounded from the top of (`None`: its own top).
    pub text_top: Option<TextTop>,
    /// The bullet, when the text is turned (`TextBlock::turn`).
    pub bullet: Option<BulletMark>,
    /// Where the paragraph's characters and lines are painted, written at
    /// each paint for a caret, a selection or a click (`None`: not kept).
    pub positions: Option<Rc<RefCell<ParagraphPositions>>>,
    /// Whether this is the last paragraph of its text: its last line ends
    /// at its font's descent below the baseline instead of at the line's
    /// bottom (PowerPoint's text is as high as that, for a text centred or
    /// at the bottom of its box).
    pub last: bool,
    /// Word's lines (`TextBody::word_lines`): a justified paragraph's last line is not spread.
    pub word_lines: bool,
    /// Lines as high as their font makes them (`TextBody::font_lines`): single spacing is the font's ascent plus descent.
    pub font_lines: bool,
    /// East Asian vertical writing (`eaVert`): the text is turned a quarter
    /// turn, its East Asian characters drawn upright.
    pub upright: bool,
    /// East Asian vertical writing bent to 四角 (`TextBody::stand_ccw`): laid out level, its East Asian characters turned a quarter turn counter-clockwise as they are collected for the warp.
    pub stand_ccw: bool,
    /// Lines from left to right in vertical writing (`mongolianVert`):
    /// placed mirrored across the text's area.
    pub mirror: bool,
    /// The paragraph runs from right to left (`a:pPr/@rtl`): the characters of a line are put in the order the Unicode bidirectional algorithm gives them with a right to left base (K0129 T67).
    pub rtl: bool,
    /// Where the paragraph's text is meant to start (window pixels, unrounded
    /// by layout): corrects for GPUI layout snapping to whole device pixels.
    pub at_x: Option<f32>,
    /// The ascent and descent, in ems, of the typeface of the paragraph's mark (its end-of-paragraph character, Latin).
    /// PowerPoint's last line of a paragraph is as the mark's typeface and the line's own typefaces make it: the baseline falls
    /// where the larger ascent and the larger descent of them put it (`None`: the line's own).
    pub mark: Option<(f32, f32, f32)>,
}

ibis_tls::thread_local! {
    /// Where the window's origin is from the slide's, in pixels: a picture of a page (a sheet's print, with its margin and the part of the
    /// sheet it shows) draws the slide offset in the window, so `at_x` (from the slide's edge) is moved by as much.
    static AT_X_OFFSET: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

pub fn set_at_x_offset(offset: f32) {
    AT_X_OFFSET.with(|o| o.set(offset));
}

pub(crate) fn at_x_offset() -> f32 {
    AT_X_OFFSET.with(|o| o.get())
}

ibis_tls::thread_local! {
    /// The same down the page, for `text_body_element`'s exact top of a worksheet shape's text.
    static AT_Y_OFFSET: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

pub fn set_at_y_offset(offset: f32) {
    AT_Y_OFFSET.with(|o| o.set(offset));
}

pub(crate) fn at_y_offset() -> f32 {
    AT_Y_OFFSET.with(|o| o.get())
}

/// The paragraphs of one text, placed together: the layout rounds each
/// paragraph's height to pixels, which adds up over the paragraphs (and
/// moves a text centred or at the bottom of its box), so the paragraphs
/// are painted from their unrounded heights instead.
#[derive(Clone, Debug, Default)]
pub(crate) struct TextBlock {
    /// Each paragraph's height with its spaces above and below (pixels,
    /// unrounded), recorded as it is prepainted.
    pub heights: Rc<RefCell<Vec<f32>>>,
    /// Where the text's first line starts (window pixels), set after the
    /// paragraphs are prepainted (`TextBlock::place`).
    pub top: Rc<std::cell::Cell<f32>>,
    /// Where the next paragraph starts below `top`, pixels (as they are
    /// painted in order).
    pub next: Rc<std::cell::Cell<f32>>,
    /// Text in columns (`numCol`): the height of a column, the distance from one column's left edge to the next's, and
    /// the number of columns (pixels). The paragraphs go down a column to its end and on from the top of the next.
    pub flow: Rc<std::cell::Cell<Option<(f32, f32, usize)>>>,
    /// The column the paragraph painted last is in.
    pub column: Rc<std::cell::Cell<usize>>,
    /// Text in columns (bands, in vertical text): when the lines do not all fit the columns, PowerPoint does not fill them one after
    /// the other (the last one overflowing) but gives each of them `ceil(lines / columns)` from the first, the last one taking what is left
    /// (31 lines in 3 columns that hold 10: 11, 11, 9; Windows PowerPoint, `tasks/doc/issue77-vertical-overflow-measure-result.md`).
    pub balance: Rc<std::cell::Cell<bool>>,
    /// Each paragraph's lines (drop, height), pixels, recorded as the paragraphs are prepainted.
    pub(crate) line_boxes: Rc<RefCell<Vec<Vec<(f32, f32)>>>>,
    /// How many lines each band takes when they are shared out (`balance`); empty when they all fit and are filled in order.
    /// `None`: not worked out yet.
    pub(crate) quota: Rc<RefCell<Option<Vec<usize>>>>,
    /// The lines in the band now (`quota`).
    pub in_band: Rc<std::cell::Cell<usize>>,
    /// Text in columns among obstacles: where each paragraph ends in the strip of columns (`column * height + place in the column`,
    /// the space below it included), recorded as it is prepainted.
    pub(crate) strip_end: Rc<RefCell<Vec<f32>>>,
    /// How the text is turned (window pixels), set with `top`.
    pub turn: Rc<std::cell::Cell<Option<Turn>>>,
    /// The area the text is placed in (top and height, window pixels), set
    /// with `top`: lines laid out from left to right (`mongolianVert`) are
    /// mirrored in it.
    pub area: Rc<std::cell::Cell<(f32, f32)>>,
    /// Text bent to a preset warp (`a:prstTxWarp`): the glyphs and lines collected as the paragraphs paint,
    /// painted bent when the last is done (`paint_warp`). `None`: the text is painted as it is.
    pub warp: Rc<RefCell<Option<Warp>>>,
}

/// What a text bent to a warp collects while it is painted, in window pixels.
#[derive(Debug)]
pub struct Warp {
    pub geometry: ibis_doc_model::FormulaGeometry,
    /// Each glyph's contours with the colour of its text.
    pub glyphs: Vec<(Vec<Vec<(f32, f32)>>, Hsla, usize)>,
    /// Each line's left and right ends, top and bottom, and its baseline.
    pub lines: Vec<(f32, f32, f32, f32, f32)>,
    /// A text along a curve keeps its place across the box (a Word text box: Word's PDFs of an arch put left-aligned text at the start of the curve, not
    /// the middle of the text at the curve's middle, as PowerPoint's centred WordArt has it).
    pub in_place: bool,
    /// The outlines of the glyphs that have one (Word's text outline): their contours, the outline's colour and width in pixels, and the line.
    pub outlines: Vec<(Vec<Vec<(f32, f32)>>, Hsla, f32, usize)>,
    /// How the text is turned with its shape, after it is bent (set when it is painted).
    pub turn: Option<Turn>,
}

impl Warp {
    pub fn new(geometry: ibis_doc_model::FormulaGeometry, in_place: bool) -> Self {
        Self { geometry, glyphs: Vec::new(), lines: Vec::new(), in_place, outlines: Vec::new(), turn: None }
    }

    /// The window point for (`x`, `y`) of the bent text, turned as the text is.
    fn at(&self, x: f32, y: f32) -> Point<Pixels> {
        let (x, y) = self.turn.map_or((x, y), |t| t.apply(x, y));
        point(px(x), px(y))
    }
}

/// A point `u` (0 to 1) of the way along the polyline `curve`, by its length.
fn along(curve: &[(f32, f32)], lengths: &[f32], u: f32) -> (f32, f32) {
    let total = *lengths.last().unwrap_or(&0.0);
    if curve.is_empty() {
        return (0.0, 0.0);
    }
    if total <= 0.0 {
        return curve[0];
    }
    let target = u.clamp(0.0, 1.0) * total;
    let k = lengths.partition_point(|&l| l < target).clamp(1, curve.len() - 1);
    let (a, b) = (curve[k - 1], curve[k]);
    let span = lengths[k] - lengths[k - 1];
    let f = if span > 0.0 { (target - lengths[k - 1]) / span } else { 0.0 };
    (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)
}

/// The cumulative lengths of the polyline `curve`.
// limit-ok: sized by data already in memory (the shape's, chart's or text's own lengths), not by a number read from a file
fn cumulative(curve: &[(f32, f32)]) -> Vec<f32> {
    let mut out = Vec::with_capacity(curve.len());
    let mut total = 0.0;
    for (i, p) in curve.iter().enumerate() {
        if i > 0 {
            total += (p.0 - curve[i - 1].0).hypot(p.1 - curve[i - 1].1);
        }
        out.push(total);
    }
    out
}

/// A text along one guide curve (an arch): its baseline runs along the curve, scaled so that the text
/// is as long as the curve, each glyph standing at right angles to it.
// limit-ok: sized by data already in memory (the shape's, chart's or text's own lengths), not by a number read from a file
fn paint_warp_on_path(window: &mut Window, warp: &Warp, (ax, ay, aw, _ah): (f32, f32, f32, f32), curve: &[(f32, f32)], on_curve: &dyn Fn(usize) -> bool) {
    let lengths = cumulative(curve);
    let total = *lengths.last().unwrap_or(&0.0);
    let (x0, x1) = warp.glyphs.iter().filter(|g| on_curve(g.2)).flat_map(|(g, _, _)| g.iter().flatten()).fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
    if total <= 1.0 || x1 <= x0 {
        return;
    }
    // The first line's baseline is the curve.
    let baseline = warp.lines.iter().enumerate().find(|(i, _)| on_curve(*i)).map_or(0.0, |(_, l)| l.4);
    let k = 1.0f32;
    let map = |(x, y): (f32, f32)| -> (f32, f32) {
        // The text keeps its size, its middle at the curve's middle.
        // Word keeps the text's size and its place across the box: a distance along the curve is the distance across the box, with the curve's extra length shared out by where the
        // text stands in the box (flush left: the text starts at the curve's start; centred: its middle is at the curve's middle; flush right: it ends at the curve's end).
        let s = if warp.in_place {
            let room = (aw - (x1 - x0)).max(1.0);
            let fraction = ((x0 - ax) / room).clamp(0.0, 1.0);
            ((x - ax) + (total - aw) * fraction).clamp(0.0, total)
        } else {
            (total / 2.0 + (x - (x0 + x1) / 2.0) * k).clamp(0.0, total)
        };
        let at = along(curve, &lengths, s / total);
        let before = along(curve, &lengths, ((s - 0.5) / total).max(0.0));
        let after = along(curve, &lengths, ((s + 0.5) / total).min(1.0));
        let (tx, ty) = (after.0 - before.0, after.1 - before.1);
        let norm = tx.hypot(ty).max(1e-6);
        // Up from the baseline is at right angles to the way along the curve, to the left of it.
        let (ux, uy) = (ty / norm, -tx / norm);
        let up = (baseline - y) * k;
        (at.0 + ux * up, at.1 + uy * up)
    };
    // The bent text is as wide as the area (or as high), kept in its proportions: against the top for
    // a curve in the upper half, the bottom for one in the lower half (measured against PowerPoint).
    let mut shaped: Vec<(Vec<(f32, f32)>, usize)> = Vec::new();
    let mut colours: Vec<Hsla> = Vec::new();
    for (polygons, color, _) in warp.glyphs.iter().filter(|g| on_curve(g.2)) {
        let slot = match colours.iter().position(|c| c == color) {
            Some(i) => i,
            None => {
                colours.push(*color);
                colours.len() - 1
            }
        };
        for polygon in polygons {
            let mut points: Vec<(f32, f32)> = Vec::with_capacity(polygon.len() * 2);
            for (i, &a) in polygon.iter().enumerate() {
                let b = polygon[(i + 1) % polygon.len()];
                let n = ((b.0 - a.0).hypot(b.1 - a.1) / 2.0).ceil().max(1.0) as usize;
                for j in 0..n {
                    let f = j as f32 / n as f32;
                    points.push(map((a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)));
                }
            }
            shaped.push((points, slot));
        }
    }
    // (Where the curve is, in the area: the text is not moved to fit.)
    let (fit, ox, oy) = (1.0f32, ax, ay);
    let mut grouped: Vec<(Hsla, Vec<(Vec<Point<Pixels>>, bool)>)> = colours.into_iter().map(|c| (c, Vec::new())).collect();
    for (points, slot) in shaped {
        grouped[slot].1.push((points.into_iter().map(|(x, y)| warp.at(ox + x * fit, oy + y * fit)).collect(), true));
    }
    for (color, subpaths) in grouped {
        if let Some(path) = crate::shape_view::compound_path(&subpaths, None) {
            window.paint_path(path, color);
        }
    }
    // The outlines over the fills: the glyphs' contours bent the same way, stroked.
    for (polygons, color, width, _) in warp.outlines.iter().filter(|g| on_curve(g.3)) {
        let subpaths: Vec<(Vec<Point<Pixels>>, bool)> = polygons
            .iter()
            .map(|polygon| {
                let mut points: Vec<Point<Pixels>> = Vec::with_capacity(polygon.len() * 2);
                for (i, &a) in polygon.iter().enumerate() {
                    let b = polygon[(i + 1) % polygon.len()];
                    let n = ((b.0 - a.0).hypot(b.1 - a.1) / 2.0).ceil().max(1.0) as usize;
                    for j in 0..n {
                        let f = j as f32 / n as f32;
                        let (x, y) = map((a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f));
                        points.push(warp.at(ox + x * fit, oy + y * fit));
                    }
                }
                (points, true)
            })
            .collect();
        if let Some(path) = crate::shape_view::compound_path_styled(&subpaths, Some(px(*width)), ibis_doc_model::LineCap::Flat, ibis_doc_model::LineJoin::Round) {
            window.paint_path(path, *color);
        }
    }
}

/// Paint the glyphs collected in `warp`, bent: the box the text fills (the lines' union) is stretched over
/// the region between the warp's two guide curves, `area` (left, top, width, height in window pixels)
/// being the box the guides are drawn in. Nothing is painted if the warp has no two guide curves.
// limit-ok: sized by data already in memory (the shape's, chart's or text's own lengths), not by a number read from a file
pub(crate) fn paint_warp(window: &mut Window, warp: &Warp, (ax, ay, aw, ah): (f32, f32, f32, f32)) {
    if warp.glyphs.is_empty() || warp.lines.is_empty() {
        return;
    }
    let outlines = warp.geometry.outline(aw as f64, ah as f64);
    let curves: Vec<Vec<(f32, f32)>> = outlines.iter().filter_map(|o| o.subpaths.first()).map(|s| s.points.iter().map(|&(x, y)| (x as f32, y as f32)).collect()).collect();
    if curves.len() == 1 && curves[0].len() >= 2 {
        paint_warp_on_path(window, warp, (ax, ay, aw, ah), &curves[0], &|_| true);
        return;
    }
    // A button: an arch, a straight line and an arch, a line of text on each in turn.
    if curves.len() == 3 && curves.iter().all(|c| c.len() >= 2) {
        for (n, curve) in curves.iter().enumerate() {
            paint_warp_on_path(window, warp, (ax, ay, aw, ah), curve, &|line| line.min(2) == n);
        }
        return;
    }
    if curves.len() < 2 || curves.len() % 2 != 0 || curves.iter().any(|c| c.len() < 2) {
        return;
    }
    let lengths: Vec<Vec<f32>> = curves.iter().map(|c| cumulative(c)).collect();
    // The curves' own box is stretched to the area (the waves' swing is not left empty above and below).
    let (cx0, cx1) = curves.iter().flatten().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.0), hi.max(p.0)));
    let (cy0, cy1) = curves.iter().flatten().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.1), hi.max(p.1)));
    let _ = (cx0, cx1, cy0, cy1, aw, ah);
    let (fx, fy) = (1.0f32, 1.0f32);
    let (cx0, cy0) = (0.0f32, 0.0f32);
    // Each pair of curves takes the lines in turn (the first pair the first line, the second pair the
    // second line, ...; the last pair the rest).
    let pairs = curves.len() / 2;
    let line_count = warp.lines.len();
    let pair_of = |line: usize| -> usize { if pairs == 1 { 0 } else { line.min(pairs - 1) } };
    let _ = line_count;
    // By colour: one path each.
    let mut colours: Vec<(Hsla, Vec<(Vec<Point<Pixels>>, bool)>)> = Vec::new();
    for pair in 0..pairs {
        let members: Vec<&(Vec<Vec<(f32, f32)>>, Hsla, usize)> = warp.glyphs.iter().filter(|g| pair_of(g.2) == pair).collect();
        // What is stretched over the region is the ink (the glyphs' own box), not the lines' boxes.
        let (_, _, y0, y1) = members.iter().flat_map(|(g, _, _)| g.iter().flatten()).fold((f32::MAX, f32::MIN, f32::MAX, f32::MIN), |(a, b, c, d), p| (a.min(p.0), b.max(p.0), c.min(p.1), d.max(p.1)));
        // (Across, all the lines share the whole text's width.)
        let (x0, x1, _, _) = warp.glyphs.iter().flat_map(|(g, _, _)| g.iter().flatten()).fold((f32::MAX, f32::MIN, f32::MAX, f32::MIN), |(a, b, c, d), p| (a.min(p.0), b.max(p.0), c.min(p.1), d.max(p.1)));
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let (bw, bh) = (x1 - x0, y1 - y0);
        let (top, bottom, lt, lb) = (&curves[pair * 2], &curves[pair * 2 + 1], &lengths[pair * 2], &lengths[pair * 2 + 1]);
        let map = |(x, y): (f32, f32)| -> Point<Pixels> {
            let (u, v) = ((x - x0) / bw, (y - y0) / bh);
            let (ta, tb) = (along(top, lt, u), along(bottom, lb, u));
            let (mx, my) = (ta.0 + (tb.0 - ta.0) * v, ta.1 + (tb.1 - ta.1) * v);
            warp.at(ax + (mx - cx0) * fx, ay + (my - cy0) * fy)
        };
        for (polygons, color, _) in members {
            let slot = match colours.iter().position(|(c, _)| c == color) {
                Some(i) => i,
                None => {
                    colours.push((*color, Vec::new()));
                    colours.len() - 1
                }
            };
            for polygon in polygons {
                // Long edges cut short, for the bend.
                let mut points: Vec<Point<Pixels>> = Vec::with_capacity(polygon.len() * 2);
                for (i, &a) in polygon.iter().enumerate() {
                    let b = polygon[(i + 1) % polygon.len()];
                    let n = ((b.0 - a.0).hypot(b.1 - a.1) / 2.0).ceil().max(1.0) as usize;
                    for k in 0..n {
                        let f = k as f32 / n as f32;
                        points.push(map((a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)));
                    }
                }
                colours[slot].1.push((points, true));
            }
        }
    }
    for (color, subpaths) in colours {
        if let Some(path) = crate::shape_view::compound_path(&subpaths, None) {
            window.paint_path(path, color);
        }
    }
    // The outlines over the fills (bent with the pair of curves the glyph's line is on).
    for pair in 0..pairs {
        let members: Vec<&(Vec<Vec<(f32, f32)>>, Hsla, usize)> = warp.glyphs.iter().filter(|g| pair_of(g.2) == pair).collect();
        let (_, _, y0, y1) = members.iter().flat_map(|(g, _, _)| g.iter().flatten()).fold((f32::MAX, f32::MIN, f32::MAX, f32::MIN), |(a, b, c, d), p| (a.min(p.0), b.max(p.0), c.min(p.1), d.max(p.1)));
        let (x0, x1, _, _) = warp.glyphs.iter().flat_map(|(g, _, _)| g.iter().flatten()).fold((f32::MAX, f32::MIN, f32::MAX, f32::MIN), |(a, b, c, d), p| (a.min(p.0), b.max(p.0), c.min(p.1), d.max(p.1)));
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let (bw, bh) = (x1 - x0, y1 - y0);
        let (top, bottom, lt, lb) = (&curves[pair * 2], &curves[pair * 2 + 1], &lengths[pair * 2], &lengths[pair * 2 + 1]);
        let map = |(x, y): (f32, f32)| -> Point<Pixels> {
            let (u, v) = ((x - x0) / bw, (y - y0) / bh);
            let (ta, tb) = (along(top, lt, u), along(bottom, lb, u));
            let (mx, my) = (ta.0 + (tb.0 - ta.0) * v, ta.1 + (tb.1 - ta.1) * v);
            warp.at(ax + (mx - cx0) * fx, ay + (my - cy0) * fy)
        };
        for (polygons, color, width, _) in warp.outlines.iter().filter(|g| pair_of(g.3) == pair) {
            let subpaths: Vec<(Vec<Point<Pixels>>, bool)> = polygons
                .iter()
                .map(|polygon| {
                    let mut points: Vec<Point<Pixels>> = Vec::with_capacity(polygon.len() * 2);
                    for (i, &a) in polygon.iter().enumerate() {
                        let b = polygon[(i + 1) % polygon.len()];
                        let n = ((b.0 - a.0).hypot(b.1 - a.1) / 2.0).ceil().max(1.0) as usize;
                        for k in 0..n {
                            let f = k as f32 / n as f32;
                            points.push(map((a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)));
                        }
                    }
                    (points, true)
                })
                .collect();
            if let Some(path) = crate::shape_view::compound_path_styled(&subpaths, Some(px(*width)), ibis_doc_model::LineCap::Flat, ibis_doc_model::LineJoin::Round) {
                window.paint_path(path, *color);
            }
        }
    }
}

/// How many lines each of `count` columns of `column_height` takes. The lines are first filled in order; if they do not fit in the
/// columns, each column but the last takes `ceil(lines / count)` and the last the rest; if they fit, the result is empty (they are
/// filled in order as they are painted).
fn balanced_quota(paragraphs: &[Vec<(f32, f32)>], column_height: f32, count: usize) -> Vec<usize> {
    let (mut column, mut top, mut total, mut overflow) = (0usize, 0.0f32, 0usize, false);
    for &(drop, height) in paragraphs.iter().flatten() {
        if top > 0.5 && top + height > column_height + 0.5 {
            if column + 1 < count {
                column += 1;
                top = 0.0;
            } else {
                overflow = true;
            }
        }
        top += drop + height;
        total += 1;
    }
    if !overflow {
        return Vec::new();
    }
    let each = total.div_ceil(count);
    (0..count).map(|i| if i + 1 < count { each } else { total - each * (count - 1) }).collect()
}

impl TextBlock {
    /// Put the text in the area from `top` down `height` (window pixels),
    /// `anchor` of the way down the room left (0 top, 0.5 middle, 1 bottom).
    pub fn place(&self, top: f32, height: f32, anchor: f32) {
        let text: f32 = self.heights.borrow().iter().sum();
        // (Text in columns starts at the top: its height is not one column's.)
        self.top.set(if self.flow.get().is_some() { top } else { top + (height - text) * anchor });
        self.column.set(0);
        *self.quota.borrow_mut() = None;
        self.in_band.set(0);
        self.area.set((top, height));
        self.next.set(0.0);
    }

    /// Turn the text as `turn` says, its area's middle at (`cx`, `cy`).
    pub fn turn(&self, cx: f32, cy: f32, turn: Option<TextTurn>) {
        let columns = turn.is_some_and(|t| t.columns);
        let turn = turn
            .map(|t| {
                let mut trn = Turn::about(cx, cy, t.text).then(Turn::about(cx + t.frame.0, cy + t.frame.1, t.shape));
                trn.shape_turned = t.shape_turned;
                trn.shear = t.shear;
                trn.shear_cy = cy + t.frame.1;
                trn
            })
            .filter(|t| columns || t.turns());
        self.turn.set(turn);
    }
}

/// A turn of painted text, in window pixels: a rotation about some point
/// (`p` → `R·p + t`, clockwise as the screen's y runs down). Text is never
/// mirrored: PowerPoint turns a flipped shape's text instead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub cos: f32,
    pub sin: f32,
    pub tx: f32,
    pub ty: f32,
    pub(crate) shape_turned: bool,
    /// A lean before the turn (the slide show's ライト スピード): a point moves right by `shear` times how far it is below `shear_cy`.
    pub shear: f32,
    pub(crate) shear_cy: f32,
    /// The text's x and y swapped before the rotation (`p` → `R·F·p + t`): the stacked columns of WordArt vertical writing (`wordArtVert`), whose characters go down a column and whose columns
    /// follow each other to the right, are lines of a text laid out along x and stacked along y, seen across the diagonal. Only the positions of the text use it (nothing is painted with it).
    pub(crate) flip: bool,
}

impl Turn {
    /// The text's x and y swapped (a reflection across the diagonal).
    pub(crate) fn swapped() -> Self {
        Self { cos: 1.0, sin: 0.0, tx: 0.0, ty: 0.0, shape_turned: false, shear: 0.0, shear_cy: 0.0, flip: true }
    }

    /// `degrees` clockwise about (`cx`, `cy`).
    pub fn about(cx: f32, cy: f32, degrees: f32) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Self { cos, sin, tx: cx - cos * cx + sin * cy, ty: cy - sin * cx - cos * cy, shape_turned: false, shear: 0.0, shear_cy: 0.0, flip: false }
    }

    /// This turn, then `next`.
    pub fn then(self, next: Turn) -> Self {
        let (tx, ty) = next.apply(self.tx, self.ty);
        // (`next` after `self`: R2·F2·(R1·F1·p + t1) + t2 = R2·R1^(±1)·F1·F2... `next` has a swap only when it is the one that makes it: the rotation of `self` is then taken the other way.)
        let own_sin = if next.flip { -self.sin } else { self.sin };
        Self {
            cos: next.cos * self.cos - next.sin * own_sin,
            sin: next.sin * self.cos + next.cos * own_sin,
            tx,
            ty,
            shape_turned: self.shape_turned || next.shape_turned,
            shear: 0.0,
            shear_cy: 0.0,
            flip: self.flip != next.flip,
        }
    }

    /// Where the turn takes (`x`, `y`).
    pub fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        let x = x + self.shear * (y - self.shear_cy);
        let (x, y) = if self.flip { (y, x) } else { (x, y) };
        (self.cos * x - self.sin * y + self.tx, self.sin * x + self.cos * y + self.ty)
    }

    /// The point the turn takes to (`x`, `y`).
    pub fn invert(&self, x: f32, y: f32) -> (f32, f32) {
        let (dx, dy) = (x - self.tx, y - self.ty);
        let (ux, uy) = (self.cos * dx + self.sin * dy, -self.sin * dx + self.cos * dy);
        let (ux, uy) = if self.flip { (uy, ux) } else { (ux, uy) };
        (ux - self.shear * (uy - self.shear_cy), uy)
    }

    pub fn radians(&self) -> f32 {
        self.sin.atan2(self.cos)
    }

    /// Whether it moves anything.
    pub fn turns(&self) -> bool {
        self.flip || self.sin.abs() > 1e-6 || self.cos < 0.0 || self.tx.abs() > 1e-3 || self.ty.abs() > 1e-3 || self.shear.abs() > 1e-6
    }


}

/// How a text is turned with its shape (`TextBlock::place`): `text`
/// degrees about the middle of its area, then `shape` degrees about the
/// shape's middle, `frame` pixels from the area's middle (before turning).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TextTurn {
    pub text: f32,
    pub shape: f32,
    pub frame: (f32, f32),
    pub(crate) shape_turned: bool,
    /// The lean of the shape (see `Turn::shear`), about the shape's middle.
    pub shear: f32,
    /// East Asian vertical writing: kept as a turn (of nothing, when the turns add up to a whole one) so its characters are stood up.
    pub columns: bool,
}

/// A paragraph's bullet, painted with turned text (unturned text has its
/// bullet as an element of its own): its text and font, `x` from the
/// paragraph's left edge, and `drop` below the first line's baseline.
#[derive(Clone, Debug)]
pub(crate) struct BulletMark {
    pub text: String,
    pub font: Font,
    pub size: f32,
    pub color: Hsla,
    pub x: f32,
    /// In a right to left paragraph: how far the bullet's right edge is past the right end of the first line's text.
    pub rtl_hang: Option<f32>,
    pub drop: f32,
}

/// A paragraph's place in its text (`RichParagraph::text_top`).
#[derive(Clone, Debug)]
pub(crate) struct TextTop {
    pub block: TextBlock,
    pub index: usize,
    /// The space above and below this paragraph, pixels.
    pub before: f32,
    pub after: f32,
    /// The next paragraph is the rest of this one after a line break (`a:br`): this paragraph's last line is the one before the break.
    pub(crate) before_break: bool,
}

/// Where a painted paragraph's characters and lines are, in window
/// pixels, for drawing a caret or a selection and for finding the
/// character at a click; the same for every format.
///
/// Characters are counted as the document model counts them
/// (`TextBody::splice`): the Unicode scalar values of the paragraph's text,
/// its runs' texts joined in order. An empty paragraph has one line and no
/// characters.
#[derive(Clone, Debug, Default)]
#[allow(dead_code)] // For the formats' text editing, which is moving to it.
pub struct ParagraphPositions {
    /// The paragraph's element.
    pub bounds: Bounds<Pixels>,
    /// Each character's left edge and advance, and its line.
    pub chars: Vec<CharPosition>,
    pub lines: Vec<LinePosition>,
    /// How the text is turned. `bounds`, `chars` and `lines` are in the
    /// text's own coordinates: the window's before this turn (the same
    /// when it is `None`). Map them with `to_window` to draw (a turned
    /// caret or selection is a turned rectangle), and a click with
    /// `text_point` before `index_at`.
    pub turn: Option<Turn>,
    /// The paragraph runs from right to left (its base direction): the arrow keys, Home and End follow the drawn order (K0129 T71).
    pub rtl: bool,
    /// The boxes of the glyphs' ink are not read (`CharPosition::ink` stays `None`): positions kept only to tell where the letters are
    /// (`TextPositions::on_letters`, GitHub issue #366), painted for every shape, read the typeface's file for nothing.
    pub skip_ink: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharPosition {
    pub x: f32,
    pub advance: f32,
    pub line: usize,
    /// The character is drawn right to left (an odd embedding level of a right to left paragraph): `x` is still its left edge, and a caret before it is at its right edge (K0129 T71).
    pub rtl: bool,
    /// The box of the glyph's ink (the glyph's box in the typeface's file, `xMin`, `xMax`, `yMax`, `yMin`), as (left, right, top, bottom) in pixels: left and right from `x`,
    /// top and bottom from the line's baseline (down is positive). `None` for a character with no ink (a space) or a typeface whose file cannot be read.
    pub ink: Option<(f32, f32, f32, f32)>,
    /// The character is white space (a space, a tab, an ideographic space): no letter is drawn there (#366: a click there is not on the letters).
    pub blank: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinePosition {
    /// The characters of the line (`start..end`; the line's trailing spaces
    /// are in it).
    pub start: usize,
    pub end: usize,
    /// Where the line starts (after alignment and indent) and its top,
    /// baseline and height.
    pub x: f32,
    pub top: f32,
    pub baseline: f32,
    pub height: f32,
    /// The column the line is in (text in columns, `numCol`; 0 otherwise) and its left and right edges.
    pub column: usize,
    pub left: f32,
    pub right: f32,
}

#[allow(dead_code)] // For the formats' text editing, which is moving to it.
impl ParagraphPositions {
    /// (`x`, `y`) of the text's coordinates in the window.
    pub fn to_window(&self, x: f32, y: f32) -> (f32, f32) {
        self.turn.map_or((x, y), |t| t.apply(x, y))
    }

    /// A point of the window (`x`, `y`) in the text's coordinates.
    pub fn text_point(&self, x: f32, y: f32) -> (f32, f32) {
        self.turn.map_or((x, y), |t| t.invert(x, y))
    }

    /// The four corners (window pixels, clockwise from the top left before
    /// the turn) of a rectangle of the text's coordinates.
    pub fn corners(&self, x: f32, y: f32, w: f32, h: f32) -> [(f32, f32); 4] {
        [self.to_window(x, y), self.to_window(x + w, y), self.to_window(x + w, y + h), self.to_window(x, y + h)]
    }

    /// Where a caret before character `index` goes (`index` = the number
    /// of characters: after the last): its x and line.
    pub fn caret(&self, index: usize) -> (f32, usize) {
        if let Some(c) = self.chars.get(index) {
            // At a line's start, the caret is on that line. Before a character drawn right to left is its right edge.
            return (if c.rtl { c.x + c.advance } else { c.x }, c.line);
        }
        match self.chars.last() {
            Some(c) => (if c.rtl { c.x } else { c.x + c.advance }, c.line),
            None => (self.lines.first().map_or(f32::from(self.bounds.origin.x), |l| l.x), 0),
        }
    }

    /// The character a click at (`x`, `y`) puts the caret before: on the
    /// line at `y` (the nearest one), before the character whose middle is
    /// right of `x` (after the line's last character when none is; a
    /// wrapped line's end is before its first character on the next line,
    /// so it is the end of its text without its trailing space).
    pub fn index_at(&self, x: f32, y: f32) -> usize {
        let column = self.column_at(x);
        let Some(line) = self
            .lines
            .iter()
            .filter(|l| l.column == column)
            .find(|l| y < l.top + l.height)
            .or(self.lines.iter().rfind(|l| l.column == column))
        else {
            return 0;
        };
        self.index_in_line(x, line)
    }

    /// The column of this paragraph's lines at `x`: the one whose edges `x` is between, else the nearest.
    pub(crate) fn column_at(&self, x: f32) -> usize {
        let distance = |l: &LinePosition| if x < l.left { l.left - x } else { (x - l.right).max(0.0) };
        self.lines
            .iter()
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .map_or(0, |l| l.column)
    }

    /// The character before which a click at `x` on `line` puts the caret (see `index_at`).
    pub fn index_in_line(&self, x: f32, line: &LinePosition) -> usize {
        let wrapped = line.end < self.chars.len();
        if self.chars[line.start..line.end].iter().any(|c| c.rtl) {
            // Drawn out of the order of the text: the character under `x` (a left half of one drawn right to left is after it), else the one at the end where `x` is.
            let line_chars = line.start..line.end;
            let at = |i: usize| self.chars[i];
            let after = |i: usize, left_side: bool| if at(i).rtl == left_side { i + 1 } else { i };
            let found = line_chars.clone().find(|&i| x >= at(i).x && x < at(i).x + at(i).advance).map(|i| after(i, x < at(i).x + at(i).advance / 2.0));
            let edge = || {
                let leftmost = line_chars.clone().min_by(|&a, &b| at(a).x.total_cmp(&at(b).x)).unwrap();
                let rightmost = line_chars.clone().max_by(|&a, &b| (at(a).x + at(a).advance).total_cmp(&(at(b).x + at(b).advance))).unwrap();
                if x < at(leftmost).x { after(leftmost, true) } else { after(rightmost, false) }
            };
            let index = found.unwrap_or_else(edge);
            return if wrapped && line.end > line.start && index == line.end { line.end - 1 } else { index };
        }
        for i in line.start..line.end {
            let c = self.chars[i];
            if x < c.x + c.advance / 2.0 {
                return i;
            }
        }
        if wrapped && line.end > line.start { line.end - 1 } else { line.end }
    }
}

/// Where the paragraphs of a text body are painted
/// (`shape_view::text_body_element`): one `ParagraphPositions` a paragraph,
/// in order, each written as its paragraph is painted.
#[derive(Clone, Debug, Default)]
pub struct TextPositions {
    pub paragraphs: Rc<RefCell<Vec<Rc<RefCell<ParagraphPositions>>>>>,
    /// The paragraphs' slots skip the glyphs' ink (`ParagraphPositions::skip_ink`).
    pub skip_ink: bool,
}

impl TextPositions {
    /// The slot of each of `count` paragraphs (made or dropped to match).
    pub fn slots(&self, count: usize) -> Vec<Rc<RefCell<ParagraphPositions>>> {
        let mut list = self.paragraphs.borrow_mut();
        list.resize_with(count, Default::default);
        if self.skip_ink {
            for slot in list.iter() {
                slot.borrow_mut().skip_ink = true;
            }
        }
        list.clone()
    }

    /// Whether the window's point (`x`, `y`) is on the letters as they were last painted (GitHub issue #366, the test design's D1): in the
    /// box of a line, from its first letter's left edge to its last letter's right edge (white space at its ends is not a letter) and from
    /// its top to its bottom, `slop` pixels larger every way; between two lines where both boxes span `x`. The point is taken into the
    /// text's own coordinates first (a turned shape, vertical text: where the letters were drawn).
    pub fn on_letters(&self, x: f32, y: f32, slop: f32) -> bool {
        self.paragraphs.borrow().iter().any(|slot| slot.borrow().on_letters(x, y, slop))
    }
}

impl ParagraphPositions {
    /// The box of each line with letters (see `TextPositions::on_letters`): (left, right, top, bottom) in the text's coordinates.
    fn letter_boxes(&self) -> Vec<(f32, f32, f32, f32)> {
        self.lines
            .iter()
            .filter_map(|l| {
                let letters = self.chars.get(l.start..l.end.min(self.chars.len()))?.iter().filter(|c| !c.blank);
                let (left, right) = letters.fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), c| (a.min(c.x.min(c.x + c.advance)), b.max(c.x.max(c.x + c.advance))));
                (left <= right).then_some((left, right, l.top, l.top + l.height))
            })
            .collect()
    }

    /// See `TextPositions::on_letters`.
    pub fn on_letters(&self, x: f32, y: f32, slop: f32) -> bool {
        let (tx, ty) = self.text_point(x, y);
        let boxes = self.letter_boxes();
        let inside = |&(l, r, t, b): &(f32, f32, f32, f32)| tx >= l - slop && tx <= r + slop && ty >= t - slop && ty <= b + slop;
        boxes.iter().any(inside)
            || boxes.windows(2).any(|w| {
                let ((l0, r0, _, b0), (l1, r1, t1, _)) = (w[0], w[1]);
                ty >= b0.min(t1) && ty <= b0.max(t1) && tx >= l0.max(l1) - slop && tx <= r0.min(r1) + slop
            })
    }
}

/// The positions of the text of every shape as it was last painted, by the shape (GitHub issue #366): where its letters are, for the
/// one decision of a click on a shape (`shell::shape_click`). The three screens paint into it (the slide's and the sheet's shapes, the
/// document's floating shapes); its slots skip the glyphs' ink. Shared (`Rc`): the editor and its resources hold the same one.
#[derive(Clone, Debug, Default)]
pub struct DrawnTexts(Rc<RefCell<std::collections::HashMap<ibis_doc_model::ShapeId, TextPositions>>>);

impl DrawnTexts {
    /// The slot `shape`'s text is painted into (made the first time).
    pub fn slot(&self, shape: ibis_doc_model::ShapeId) -> TextPositions {
        self.0.borrow_mut().entry(shape).or_insert_with(|| TextPositions { skip_ink: true, ..Default::default() }).clone()
    }

    /// Where `shape`'s text was last painted, if it was.
    pub fn get(&self, shape: ibis_doc_model::ShapeId) -> Option<TextPositions> {
        self.0.borrow().get(&shape).cloned()
    }
}

/// One character of the paragraph.
#[derive(Clone, Copy, Debug)]
struct Char {
    piece: usize,
    /// Byte range in the piece's text.
    start: usize,
    end: usize,
    c: char,
    /// Unspaced advance from the shaper.
    raw: f32,
    advance: f32,
    /// How far the glyph is drawn right of the cell's left edge, where the cell was narrowed to a proportional typeface's advance
    /// (`glyph_shift`; 0 or negative). The glyph of the substitute typeface is cut for the full cell.
    shift: f32,
    /// How much narrower the glyph is drawn than the stand-in typeface cut it (1 when as cut): where the cell was narrowed to a proportional
    /// typeface's advance, a glyph whose ink is wider than that typeface's own is squeezed to it (`kana_ink_fit`).
    squeeze: f32,
    /// A typeset formula's ascent and descent, in place of the piece's.
    lift: Option<(f32, f32)>,
    /// In East Asian vertical writing, an ASCII digit that stands upright
    /// in a cell of its own (`Tcy`): the first of a pair, the second of a
    /// pair (which takes no room), or a digit alone.
    tcy: Tcy,
    /// The piece's run's East Asian language (`Piece::east_asian_lang`).
    east_asian: ibis_doc_model::EastAsianLang,
}

/// How an ASCII digit of East Asian vertical writing is set (PowerPoint
/// sets the digits of a run two by two side by side upright, each pair in
/// one cell of the column, a last digit alone upright in a cell).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Tcy {
    #[default]
    No,
    First,
    Second,
    Alone,
    /// A character of a run set horizontal in vertical as a whole (Word's 縦中横): the first takes the cell of one em, the others none.
    Whole,
}

#[derive(Clone, Debug)]
struct Line {
    /// Range in the paragraph's characters.
    start: usize,
    end: usize,
    /// Without trailing spaces.
    width: f32,
    height: f32,
    /// Of the baseline, from the top of the line.
    baseline: f32,
    /// How far below the baseline the line's font reaches in single
    /// spacing (where the text ends after its last line).
    natural: f32,
    /// Text wrap round pictures (`LineObstacles`): how far the line starts to the right of the paragraph's left edge, the
    /// room it has (`None`: the paragraph's), and the space left empty above it (the lines before it were blocked).
    offset: f32,
    avail: Option<f32>,
    drop: f32,
    /// Text in columns among obstacles (`column_lane`): above 0, the line starts the next column and this is the space left in the one before.
    jump: f32,
    /// How far the line reaches above its baseline in single spacing (PowerPoint's 1.2 × its size divided as the ascent and descent divide
    /// it; a worksheet's shape's line as Excel makes it, `sheet_line_em`; a Word document's shape's as Word does, `Piece::word_line`): the
    /// length a reflection fades over (`text_reflection`).
    above: f32,
}

#[derive(Default)]
struct Layout {
    width: Option<f32>,
    chars: Vec<Char>,
    lines: Vec<Line>,
    /// The typeset formula of each piece that has one.
    maths: Vec<Option<MathBox>>,
}

pub(crate) fn rich_paragraph(paragraph: RichParagraph) -> RichParagraphElement {
    let paragraph = clusters_in_one_piece(&paragraph).unwrap_or(paragraph);
    RichParagraphElement { paragraph: Rc::new(paragraph), layout: Default::default() }
}

/// The texts of consecutive runs (an empty one stands for what no text moves across: a picture, a formula) with the characters that continue a cluster at the start of a text (a selector, a
/// joiner and what it joins, a skin tone, a combining mark) moved to the end of the text before it (K0121 R7: a cluster that crosses runs is laid out and drawn in the format of its first
/// character's run, whichever run the file keeps the rest in). Whether anything moved.
pub fn move_cluster_tails(texts: &mut [String]) -> bool {
    let mut moved_any = false;
    for i in 1..texts.len() {
        if texts[i - 1].is_empty() || texts[i].is_empty() {
            continue;
        }
        let before_chars = texts[i - 1].chars().count();
        let all: Vec<char> = texts[i - 1].chars().chain(texts[i].chars()).collect();
        let end = cluster_bounds(&all, before_chars - 1).1;
        if end <= before_chars {
            continue;
        }
        let moved: String = all[before_chars..end].iter().collect();
        texts[i] = all[end..].iter().collect();
        texts[i - 1].push_str(&moved);
        moved_any = true;
    }
    moved_any
}

/// `paragraph` with its cluster tails in the piece of the cluster's first character (`move_cluster_tails`). `None` when no piece starts with one.
pub(crate) fn clusters_in_one_piece(paragraph: &RichParagraph) -> Option<RichParagraph> {
    let mut texts: Vec<String> = paragraph.pieces.iter().map(|p| if p.math.is_some() { String::new() } else { p.text.clone() }).collect();
    if !move_cluster_tails(&mut texts) {
        return None;
    }
    let mut fixed = paragraph.clone();
    for (piece, text) in fixed.pieces.iter_mut().zip(texts) {
        if piece.math.is_none() {
            piece.text = text;
        }
    }
    Some(fixed)
}

pub(crate) struct RichParagraphElement {
    paragraph: Rc<RichParagraph>,
    layout: Rc<RefCell<Layout>>,
}

impl IntoElement for RichParagraphElement {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for RichParagraphElement {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        _cx: &mut App,
    ) -> (LayoutId, ()) {
        let paragraph = self.paragraph.clone();
        let layout = self.layout.clone();
        let id = window.request_measured_layout(Style::default(), move |known, available, window, _| {
            let width = if paragraph.wrap {
                known.width.or(match available.width {
                    AvailableSpace::Definite(w) => Some(w),
                    _ => None,
                })
            } else {
                None
            };
            let mut layout = layout.borrow_mut();
            *layout = lay_out(&paragraph, width.map(f32::from), text_above(&paragraph), window);
            let widest = layout.lines.iter().map(|l| l.width).fold(0.0, f32::max);
            let height = text_height(&paragraph, &layout.lines);
            size(known.width.unwrap_or(px(widest.ceil())), px(height))
        });
        (id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _cx: &mut App,
    ) {
        let paragraph = &self.paragraph;
        let box_width = f32::from(bounds.size.width);
        let stale = paragraph.obstacles.is_some() || (paragraph.wrap && self.layout.borrow().width.is_none_or(|w| (w - box_width).abs() > 0.5));
        if stale {
            *self.layout.borrow_mut() = lay_out(paragraph, paragraph.wrap.then_some(box_width), text_above(paragraph), window);
        }
        if let Some(t) = &paragraph.text_top {
            let mut heights = t.block.heights.borrow_mut();
            if heights.len() <= t.index {
                heights.resize(t.index + 1, 0.0);
            }
            heights[t.index] = t.before + text_height(paragraph, &self.layout.borrow().lines) + t.after;
            if paragraph.obstacles.is_some() && t.block.flow.get().is_some() {
                let layout = self.layout.borrow();
                let end = column_start(t) + layout.lines.iter().map(|l| l.jump).sum::<f32>() + text_height(paragraph, &layout.lines) + t.after;
                let mut ends = t.block.strip_end.borrow_mut();
                if ends.len() <= t.index {
                    ends.resize(t.index + 1, 0.0);
                }
                ends[t.index] = end;
            }
            let mut boxes = t.block.line_boxes.borrow_mut();
            if boxes.len() <= t.index {
                boxes.resize(t.index + 1, Vec::new());
            }
            boxes[t.index] = self.layout.borrow().lines.iter().map(|l| (l.drop, l.height)).collect();
        }
    }

    // limit-ok: sized by data already in memory (the shape's, chart's or text's own lengths), not by a number read from a file
    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let paragraph = &self.paragraph;
        let box_width = f32::from(bounds.size.width);
        let stale = {
            let layout = self.layout.borrow();
            paragraph.wrap && layout.width.is_none_or(|w| (w - box_width).abs() > 0.5)
        };
        if stale {
            *self.layout.borrow_mut() = lay_out(paragraph, paragraph.wrap.then_some(box_width), text_above(paragraph), window);
        }
        let layout = self.layout.borrow();
        let origin = f32::from(bounds.origin.y);
        // Baselines are rounded from the top of the text, the paragraph
        // starting where the ones above end (not where the layout, rounded
        // to pixels, puts it).
        // Text in columns goes down a column line by line: a line that does not fit under the ones above starts the next column
        // (a paragraph can be split between columns).
        let flow = paragraph.text_top.as_ref().and_then(|t| t.block.flow.get().map(|f| (t, f)));
        let (text_top, mut top) = match &paragraph.text_top {
            Some(t) => (t.block.top.get(), t.block.next.get() + t.before),
            None => (origin, 0.0),
        };
        let paragraph_top = top;
        let mut consumed = 0.0;
        if let Some(t) = &paragraph.text_top {
            t.block.next.set(top + text_height(paragraph, &layout.lines) + t.after);
        }
        let turn = paragraph.text_top.as_ref().and_then(|t| t.block.turn.get());
        let mut positions = paragraph.positions.as_ref().map(|_| ParagraphPositions { bounds, turn, rtl: paragraph.rtl, skip_ink: paragraph.positions.as_ref().is_some_and(|s| s.borrow().skip_ink), ..Default::default() });
        let x_correction = match (paragraph.at_x, paragraph.align) {
            // Where the text is meant to start, not where the box was snapped to (the box sits on its parent's snapped edge plus its
            // padding, which can round the other way than the exact position does: half a pixel off).
            (Some(at_x), TextAlign::Left) if (at_x - f32::from(bounds.origin.x)).abs() <= 1.5 => at_x - f32::from(bounds.origin.x),
            _ => 0.0,
        };
        let line_count = layout.lines.len();
        // The lines of all the paragraphs shared out among the bands when they do not fit (`TextBlock::balance`).
        let quota: Option<Vec<usize>> = flow.filter(|(t, _)| t.block.balance.get()).and_then(|(t, (column_height, _, count))| {
            let mut quota = t.block.quota.borrow_mut();
            let q = quota.get_or_insert_with(|| balanced_quota(&t.block.line_boxes.borrow(), column_height, count));
            (!q.is_empty()).then(|| q.clone())
        });
        // The embedding level of each character (UAX #9, with the paragraph's direction as the base) of a paragraph that runs right to left or has text that does.
        // limit-ok: one level for each character of `layout.chars`, which this paragraph has already laid out (the same length).
        let bidi_levels: Option<Vec<unicode_bidi::Level>> = (paragraph.rtl || layout.chars.iter().any(|c| is_rtl_base_letter(c.c))).then(|| bidi_levels_of(layout.chars.iter().map(|c| c.c), paragraph.rtl));
        for (n, line) in layout.lines.iter().enumerate() {
            let mut column_shift = 0.0;
            if let Some((t, (column_height, pitch, count))) = flow {
                // Among obstacles the layout has put each line in its column (`column_lane`).
                let full = if paragraph.obstacles.is_some() {
                    line.jump > 0.0
                } else {
                    match &quota {
                        Some(q) => t.block.in_band.get() >= q.get(t.block.column.get()).copied().unwrap_or(usize::MAX),
                        None => top > 0.5 && top + line.height > column_height + 0.5,
                    }
                };
                if full && (top > 0.0 || paragraph.obstacles.is_some()) && t.block.column.get() + 1 < count {
                    t.block.column.set(t.block.column.get() + 1);
                    t.block.in_band.set(0);
                    consumed += top;
                    top = 0.0;
                }
                t.block.in_band.set(t.block.in_band.get() + 1);
                column_shift = t.block.column.get() as f32 * pitch;
            }
            top += line.drop;
            let start = if n == 0 { paragraph.first_line } else { 0.0 };
            let room = if paragraph.room == Some(0.0) { 0.0 } else { line.avail.unwrap_or(box_width) } - start;
            // 両端揃え (but the last line) and 均等割り付け: the room left
            // shared out between the characters that show (a line of one is
            // centred).
            let shown_chars = layout.chars[line.start..line.end].iter().rposition(|c| !c.c.is_whitespace()).map_or(0, |k| k + 1);
            let shown_slice = &layout.chars[line.start..line.start + shown_chars];
            let shown_width: f32 = shown_slice.iter().map(|c| c.advance).sum();
            // A comma or full stop that hangs past the edge (the line broke because it did not fit) is not spread over the room: the characters before it
            // are, and it follows the last of them (PowerPoint's justified line of 032 p10 ends past the edge with its comma).
            let hang = shown_slice.last().filter(|c| paragraph.hanging_punct && hangs_char(c.c, c.east_asian, shown_slice.len().checked_sub(2).map(|i| shown_slice[i].c)) && shown_width > room + 0.01 && shown_chars > 2).map_or(0.0, |c| c.advance);
            let spread_chars = shown_chars - usize::from(hang > 0.0);
            let spread_width = shown_width - hang;
            let spread = match paragraph.align {
                TextAlign::Distributed => true,
                TextAlign::Justify => n + 1 < line_count || (!paragraph.word_lines && !paragraph.last && paragraph.text_top.as_ref().is_some_and(|t| t.before_break)),
                _ => false,
            } && room > spread_width
                && paragraph.room != Some(0.0);
            let word_spaces = if spread && paragraph.align == TextAlign::Justify && !shown_slice.iter().any(|c| is_cjk(c.c)) {
                shown_slice.iter().filter(|c| c.c == ' ').count()
            } else {
                0
            };
            let space_extra = if word_spaces > 0 { (room - spread_width) / word_spaces as f32 } else { 0.0 };
            let extra = if spread && word_spaces == 0 && spread_chars > 1 { (room - spread_width) / (spread_chars - 1) as f32 } else { 0.0 };
            let char_extra = |k: usize| -> f32 {
                if !spread || k >= line.start + spread_chars {
                    0.0
                } else if word_spaces > 0 {
                    if layout.chars[k].c == ' ' { space_extra } else { 0.0 }
                } else if k + 1 < line.start + spread_chars {
                    extra
                } else {
                    0.0
                }
            };
            let mut x = f32::from(bounds.origin.x)
                + column_shift
                + x_correction
                + line.offset
                + if paragraph.rtl { 0.0 } else { start }
                + match paragraph.align {
                    TextAlign::Left => 0.0,
                    // A justified line that is not spread (the last one) is at its paragraph's start side: the right one in a paragraph that runs right to left (PowerPoint 365's PDF).
                    TextAlign::Justify => if paragraph.rtl && !spread { room - line.width } else { 0.0 },
                    TextAlign::Distributed if shown_chars == 1 && spread => (room - shown_width) / 2.0,
                    TextAlign::Distributed => 0.0,
                    TextAlign::Center => (room - line.width) / 2.0,
                    TextAlign::Right => room - line.width,
                };
            // PowerPoint on a screen puts a line's baseline on a whole point from the top of the text; its PDF does not (Windows PowerPoint's PDF of 009:
            // two lines of 14 pt are 16.80 pt apart, 1.2 x 14, on the 0.12 pt grid of the 600 dpi page; whole points would make 17).
            // Excel does not put the lines of a worksheet's shape on whole points (its PDFs of test/editing/issue372/f10-fallback-shapes.xlsx: Calibri's lines 13.44 pt
            // apart; on whole points they were 14 and 13 in the picture exported at 288 dpi, 0.75 pt from Excel's).
            // Its baselines are on the printer's pixels (600 dpi) from the top of the text instead (the same PDFs of 8 Latin typefaces at 8 to 24 pt in text boxes, #372: the lines
            // of a box 105 and 106 pixels apart by turns where the line is 105.4, 12.65 pt of Times New Roman 11; the first baseline the line's part above it, rounded to a pixel).
            let on_sheet = paragraph.pieces.iter().any(|p| p.sheet_line_em.is_some());
            let baseline = if window.is_recording_paints_only() { top + line.baseline } else if on_sheet { snap(top + line.baseline, paragraph.px_per_point * 72.0 / 600.0) } else { snap(top + line.baseline, paragraph.px_per_point) };
            let mut baseline = text_top + baseline;
            let mut line_top = text_top + top;
            if paragraph.mirror && let Some(t) = &paragraph.text_top {
                // Lines from left to right: each line where it would be
                // mirrored in the text's area (its characters are not).
                let (area_top, area_height) = t.block.area.get();
                let mirrored = area_top + area_height - (line_top - area_top) - line.height;
                baseline += mirrored - line_top;
                line_top = mirrored;
            }
            if let Some(p) = &mut positions {
                let n = p.lines.len();
                let (left, column) = (f32::from(bounds.origin.x) + column_shift, flow.map_or(0, |(t, _)| t.block.column.get()));
                p.lines.push(LinePosition { start: line.start, end: line.end, x, top: line_top, baseline, height: line.height, column, left: left + line.offset, right: left + line.offset + line.avail.unwrap_or(box_width) });
                // Where each character is drawn: in the order the line is drawn in (UAX #9) in a paragraph that runs right to left, a stretch of an odd level from its right end.
                let drawn: Option<Vec<(f32, bool)>> = bidi_levels.as_ref().map(|_| {
                    // limit-ok: one slot for each character of a line of text that is already in memory (its length is not a number read from a file)
                    let mut at = vec![(0.0, false); line.end - line.start];
                    for (a, b, from, odd) in visual_segments(&layout.chars, line.start, line.end, bidi_levels.as_deref(), |k| layout.chars[k].advance + char_extra(k)) {
                        let from = from.unwrap_or(0.0);
                        let total: f32 = (a..b).map(|k| layout.chars[k].advance + char_extra(k)).sum();
                        let mut before = 0.0;
                        for k in a..b {
                            let w = layout.chars[k].advance + char_extra(k);
                            before += w;
                            at[k - line.start] = (if odd { from + total - before } else { from + before - w }, odd);
                        }
                    }
                    at
                });
                let mut at = x;
                for (k, c) in layout.chars[line.start..line.end].iter().enumerate() {
                    let adv = c.advance + char_extra(line.start + k);
                    let ink = if p.skip_ink { None } else { glyph_ink_box(window, &paragraph.pieces[c.piece], c) };
                    let (cx, rtl) = drawn.as_ref().map_or((at, false), |d| (x + d[k].0, d[k].1));
                    p.chars.push(CharPosition { x: cx, advance: adv, line: n, rtl, ink, blank: c.c.is_whitespace() });
                    at += adv;
                }
            }
            let reference = reference(paragraph, &layout.chars[line.start..line.end]);
            // Every line shares the shape transform: a line-specific pivot would
            // compress the spacing as the shape rotates.
            let line_turn = turn;
            // Text bent to a warp: the line's box is kept, the glyphs are collected as they come.
            let warp = paragraph.text_top.as_ref().map(|t| t.block.warp.clone()).filter(|w| w.borrow().is_some());
            if let Some(w) = &warp && let Some(w) = w.borrow_mut().as_mut() {
                w.lines.push((x, x + line.width, line_top, line_top + line.height, baseline));
            }
            if let (0, Some(b)) = (n, &paragraph.bullet) {
                // (A right to left paragraph's bullet is after the text's end: its right edge is `rtl_hang` past the end of the shown text.)
                let rtl_left = b.rtl_hang.map(|hang| x + shown_width + hang - bullet_width(b, window));
                match turn {
                    Some(turn) => paint_turned_bullet(b, rtl_left.unwrap_or(f32::from(bounds.origin.x) + b.x), baseline + b.drop, turn, window),
                    None => paint_bullet(b, rtl_left.unwrap_or(f32::from(bounds.origin.x) + column_shift + b.x), baseline + b.drop, window),
                }
            }
            // Where text painted with a gradient or a pattern spans along
            // the line: each run of stretches with the same fill (pieces of
            // one run), from its first character to its last, and the line's
            // ascent and descent.
            let mut fill_boxes: Vec<(usize, usize, f32, f32)> = Vec::new();
            {
                let (mut k, mut at) = (line.start, x);
                while k < line.end {
                    let fill = &paragraph.pieces[layout.chars[k].piece].fill;
                    let start = (k, at);
                    while k < line.end && paragraph.pieces[layout.chars[k].piece].fill == *fill {
                        at += layout.chars[k].advance + char_extra(k);
                        k += 1;
                    }
                    if fill.is_some() {
                        fill_boxes.push((start.0, k, start.1, at));
                    }
                }
            }
            let fill_box = |i: usize| {
                fill_boxes.iter().find(|b| b.0 <= i && i < b.1).map(|b| (b.2, baseline - reference.0, (b.3 - b.2).max(1.0), (reference.0 + reference.1).max(1.0)))
            };
            // Where the underline being drawn started on this line (its
            // dashes and waves run on from there across the pieces).
            let ul_state: std::cell::Cell<Option<(f32, f32, ibis_doc_model::Underline, f32)>> = std::cell::Cell::new(None);
            let ul_origin = |piece: &Piece, x: f32| -> f32 {
                let key = (piece.underline_kind, piece.strike_size);
                match ul_state.get() {
                    Some((origin, end, kind, size)) if piece.underline && (kind, size) == key && (end - x).abs() < 0.5 => {
                        origin
                    }
                    _ => x,
                }
            };
            // Each stretch of the line that belongs to one piece.
            let line_x = x;
            let segments = visual_segments(&layout.chars, line.start, line.end, bidi_levels.as_deref(), |k| layout.chars[k].advance + char_extra(k));
            for (seg_i, seg_j, seg_x, odd) in segments {
                let i = seg_i;
                let j = seg_j;
                if let Some(at) = seg_x {
                    x = line_x + at;
                }
                let piece_index = layout.chars[i].piece;
                let piece = &paragraph.pieces[piece_index];
                let text = &piece.text[layout.chars[i].start..layout.chars[j - 1].end];
                // The brackets of an odd level are drawn as their mirror images.
                let mirrored;
                let text: &str = if odd && !is_rtl_letter(layout.chars[i].c) { mirrored = mirror_brackets(text); &mirrored } else { text };
                if let Some(boxed) = &layout.maths[piece_index] {
                    // A formula, from its first character's place.
                    if layout.chars[i].start == 0 {
                        let y = baseline - piece.raise;
                        math_view::paint(boxed, point(px(x), px(y)), piece.color, &piece.font, window, cx);
                    }
                    x += (i..j).map(|k| layout.chars[k].advance + char_extra(k)).sum::<f32>();
                    continue;
                }
                let run = TextRun {
                    len: text.len(),
                    font: piece.font.clone(),
                    color: piece.color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let shaped = shape_line_cached(window.text_system(), text, piece.size, &run);
                let y = baseline - piece.raise + align_offset(paragraph.font_align, piece, reference);
                let turn = line_turn;
                let advance: f32 = (i..j).map(|k| layout.chars[k].advance + char_extra(k)).sum();
                // A strike stops at the line's last character that shows
                // (not through the spaces a wrapped line ends with; full-width
                // ideographic spaces and trailing underlined spaces at the end
                // of a paragraph are drawn in Word's lines; PowerPoint draws neither: its PDF of an underlined 'abc', 'abc ', 'abc' + U+3000 and
                // a Japanese word + U+3000 (twice) has the underline of the text without the spaces).
                let shown = layout.chars[line.start..line.end]
                    .iter()
                    .rposition(|c| !c.c.is_whitespace() || (paragraph.word_lines && (c.c == '\u{3000}' || (n + 1 == line_count && paragraph.pieces[c.piece].underline))))
                    .map_or(line.start, |k| line.start + k + 1);
                let end = j.min(shown).max(i);
                // (No room after the last character that shows.)
                let struck: f32 = (i..end).map(|k| layout.chars[k].advance + if k + 1 < shown { char_extra(k) } else { 0.0 }).sum();
                let origin = ul_origin(piece, x);
                ul_state.set(piece.underline.then_some((origin, x + advance, piece.underline_kind, piece.strike_size)));
                if let Some(w) = &warp {
                    let mut taken: Vec<(Vec<Vec<(f32, f32)>>, Hsla)> = Vec::new();
                    let mut taken_outlines: Vec<(Vec<Vec<(f32, f32)>>, Hsla, f32)> = Vec::new();
                    let mut readable = true;
                    'glyphs: for run in &shaped.runs {
                        let Some((data, index)) = window.text_system().font_data(run.font_id) else { readable = false; break };
                        let variations = window.text_system().font_variations(run.font_id);
                        for glyph in &run.glyphs {
                            let moved = moved_by(&shaped, text, glyph.index, |_| piece.spacing_px());
                            let (gx, gy) = (x + f32::from(glyph.position.x) + moved, y + f32::from(glyph.position.y));
                            let Some(polygons) = crate::glyph_outline::glyph_polygons(&data, index, glyph.id.0, piece.size, &variations) else { readable = false; break 'glyphs };
                            let polygons = slanted_if_synthetic(polygons, window.text_system().synthetic_style(run.font_id).1);
                            let mut polygons: Vec<Vec<(f32, f32)>> = polygons.into_iter().map(|p| p.into_iter().map(|(a, b)| (gx + a, gy + b)).collect()).collect();
                            // East Asian vertical writing bent to 四角: an East Asian character is turned a quarter turn counter-clockwise about the middle of its cell (the screen's y runs down:
                            // (x, y) goes to (y, -x) about it).
                            if paragraph.stand_ccw && text[glyph.index.min(text.len())..].chars().next().is_some_and(crate::vertical_text::powerpoint_upright) {
                                let (cx, cy) = (gx + piece.size / 2.0, gy - (f32::from(shaped.ascent) - f32::from(shaped.descent)) / 2.0);
                                for p in polygons.iter_mut().flatten() {
                                    let (dx, dy) = (p.0 - cx, p.1 - cy);
                                    *p = (cx + dy, cy - dx);
                                }
                            }
                            // A gradient fill (Word's text fill): the colour at the glyph's middle, along the gradient's direction over the stretch's box.
                            let color = match (&piece.fill, fill_box(i)) {
                                (Some(ibis_doc_model::Fill::Linear { angle, stops, .. }), Some((bx, by, bw, bh))) if !polygons.is_empty() => {
                                    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                                    for &(a, b) in polygons.iter().flatten() {
                                        (x0, y0, x1, y1) = (x0.min(a), y0.min(b), x1.max(a), y1.max(b));
                                    }
                                    let (cx, cy) = ((x0 + x1) / 2.0 - bx, (y0 + y1) / 2.0 - by);
                                    let theta = (*angle as f32 / 60_000.0).to_radians();
                                    let (dx, dy) = (theta.cos(), theta.sin());
                                    let (half_w, half_h) = (bw / 2.0, bh / 2.0);
                                    let reach = (dx.abs() * half_w + dy.abs() * half_h).max(0.001);
                                    let t = 0.5 + ((cx - half_w) * dx + (cy - half_h) * dy) / (2.0 * reach);
                                    crate::gradient::color_at(stops, t.clamp(0.0, 1.0))
                                }
                                _ => piece.color,
                            };
                            if let Some((outline_color, outline_width)) = piece.outline {
                                taken_outlines.push((polygons.clone(), outline_color, outline_width));
                            }
                            taken.push((polygons, color));
                        }
                    }
                    if readable && let Some(w) = w.borrow_mut().as_mut() {
                        let line_index = w.lines.len().saturating_sub(1);
                        w.glyphs.extend(taken.into_iter().map(|(g, c)| (g, c, line_index)));
                        w.outlines.extend(taken_outlines.into_iter().map(|(g, c, width)| (g, c, width, line_index)));
                        x += advance;
                        continue;
                    }
                }
                // The reflection under the characters (`text_reflection`), before anything of them.
                if let (Some(r), None) = (piece.reflection, turn) {
                    paint_reflection(&shaped, text, piece, extra, (x, y), advance, line.above, &r, paragraph.px_per_point, window);
                }
                // A gradient-filled piece with an outline, a glow or a shadow (Word's text effects) is painted where its plain text would be, over them.
                let has_effects = piece.outline.is_some() || piece.glow.is_some() || piece.shadow.is_some() || piece.inner_shadow.is_some();
                if let (Some(fill), Some(area), false) = (&piece.fill, fill_box(i), has_effects)
                    && paint_filled(&shaped, text, piece, fill, (x, y), area, turn, paragraph.px_per_point, window)
                {
                    paint_decorations(piece, (x, baseline - piece.raise), struck, origin, paragraph.px_per_point, turn, window);
                    x += advance;
                    continue;
                }
                if let Some(turn) = turn {
                    paint_turned(&shaped, text, &layout.chars[i..j], piece, (x, y), advance, line.height, turn, paragraph.upright, window);
                    paint_decorations(piece, (x, baseline - piece.raise), struck, origin, paragraph.px_per_point, Some(turn), window);
                    x += advance;
                    continue;
                }
                if let Some(color) = piece.highlight {
                    // Across the stretch, from the font's ascent to its descent.
                    let area = Bounds::new(point(px(x), px(y - piece.ascent)), size(px(advance), px(piece.ascent + piece.descent)));
                    window.paint_quad(fill(area, color));
                }
                if let Some((color, bw, space)) = piece.border {
                    let bx = x - space;
                    let by = y - piece.ascent - space;
                    let bw_total = advance + 2.0 * space;
                    let bh_total = piece.ascent + piece.descent + 2.0 * space;
                    window.paint_quad(fill(Bounds::new(point(px(bx), px(by)), size(px(bw_total), px(bw))), color));
                    window.paint_quad(fill(Bounds::new(point(px(bx), px(by + bh_total - bw)), size(px(bw_total), px(bw))), color));
                    window.paint_quad(fill(Bounds::new(point(px(bx), px(by)), size(px(bw), px(bh_total))), color));
                    window.paint_quad(fill(Bounds::new(point(px(bx + bw_total - bw), px(by)), size(px(bw), px(bh_total))), color));
                }
                if let Some((color, radius, size_pt)) = piece.glow.filter(|&(_, r, _)| r > 0.0) {
                    // The glow: PowerPoint's glow of text is the glyphs' outline (and the outline's stroke) grown by half the radius and
                    // blurred by a Gaussian of a sixth of it, then given the glow's alpha, as it is for a shape
                    // (`shape_view::glow_spread_blur`; tasks/doc/glow-measurements-20261030.md). That is one blurred picture of the
                    // piece (`blur_shadow`), not letters stacked in rings, which stepped. The glow surrounds the filled AND outlined
                    // glyph: DrawingML's centred outline adds half its width. A radius is not clamped by the font size.
                    let (spread, sigma) = crate::shape_view::glow_spread_blur(radius * text_glow_scale(size_pt));
                    let grow = spread + piece.outline.map_or(0., |(_, width)| width * 0.5);
                    let mut outlines: Vec<crate::blur_shadow::Polygons> = Vec::new();
                    let mut readable = true;
                    'glow_glyphs: for run in &shaped.runs {
                        let Some((data, index)) = window.text_system().font_data(run.font_id) else { readable = false; break };
                        let variations = window.text_system().font_variations(run.font_id);
                        for glyph in &run.glyphs {
                            let moved = moved_by(&shaped, text, glyph.index, |_| piece.spacing_px() + extra);
                            let (gx, gy) = (x + f32::from(glyph.position.x) + moved, y + f32::from(glyph.position.y));
                            let Some(polygons) = crate::glyph_outline::glyph_polygons(&data, index, glyph.id.0, piece.size, &variations) else { readable = false; break 'glow_glyphs };
                            let polygons = slanted_if_synthetic(polygons, window.text_system().synthetic_style(run.font_id).1);
                            let polygons: crate::blur_shadow::Polygons = polygons.into_iter().map(|p| p.into_iter().map(|(a, b)| (gx + a, gy + b)).collect()).collect();
                            if grow > 0.0 {
                                for contour in &polygons {
                                    outlines.extend(crate::blur_shadow::round_grow(contour, grow));
                                }
                            }
                            outlines.push(polygons);
                        }
                    }
                    if readable && !outlines.is_empty() {
                        crate::blur_shadow::paint(window, &outlines, sigma, color);
                    } else if !readable {
                        // The glyphs' outlines cannot be read: the web build draws the text the bundled fonts lack (Japanese) with the
                        // browser's fonts (#129). The browser draws the text into memory (`browser_raster`), grown by the same `grow` (a round
                        // stroke), and the coverage it reads back is blurred and painted as the outlines' is (`blur_shadow::paint_mask`).
                        #[cfg(target_family = "wasm")]
                        {
                            let margin = grow + 3.0 * sigma + 1.0;
                            let pitch = (sigma / 2.2).max(0.5).max((advance + 2.0 * margin) / 1500.0).max((piece.ascent + piece.descent + 2.0 * margin) / 1500.0);
                            let cols = ((advance + 2.0 * margin) / pitch).ceil() as usize + 1;
                            let rows = ((piece.ascent + piece.descent + 2.0 * margin) / pitch).ceil() as usize + 1;
                            let mut clusters: Vec<(String, f32)> = Vec::new();
                            for run in &shaped.runs {
                                for glyph in &run.glyphs {
                                    let start = glyph.index.min(text.len());
                                    let end = cluster_end(text, start);
                                    let cluster = &text[start..end];
                                    if cluster.trim().is_empty() {
                                        continue;
                                    }
                                    let moved = moved_by(&shaped, text, start, |_| piece.spacing_px() + extra);
                                    clusters.push((cluster.to_string(), margin + f32::from(glyph.position.x) + moved));
                                }
                            }
                            let css = crate::browser_raster::css_font(&piece.font, piece.size);
                            let baseline = margin + piece.ascent;
                            let mut hasher = std::collections::hash_map::DefaultHasher::new();
                            std::hash::Hash::hash(&(&css, grow.to_bits(), baseline.to_bits(), clusters.iter().map(|(t, x)| (t.clone(), (x * 16.0).round() as i32)).collect::<Vec<_>>()), &mut hasher);
                            let key = std::hash::Hasher::finish(&hasher);
                            crate::blur_shadow::paint_mask(window, key, (x - margin, y - piece.ascent - margin), pitch, (cols, rows), sigma, color, || {
                                crate::browser_raster::text_coverage(&css, &clusters, baseline, grow, pitch, cols, rows)
                            });
                        }
                    }
                }
                if let Some((color, dx, dy, blur)) = piece.shadow {
                    // The shadow's letters sit where the text's do: after the character spacing and
                    // the extra space a distributed line adds. PowerPoint blurs the glyph mask with a
                    // Gaussian of deviation `TEXT_SHADOW_SIGMA_PER_BLUR * blurRad` and paints it at the
                    // shadow's alpha inside the letters. The blur is the glyph drawn at offsets that follow that
                    // Gaussian (rings of equal probability), each at the alpha whose product over all of them
                    // leaves the shadow's alpha where every copy overlaps.
                    let offsets = text_shadow_offsets(blur);
                    let alpha = 1.0 - (1.0 - color.a).powf(1.0 / offsets.len() as f32);
                    let tint = Hsla { a: alpha, ..color };
                    for (ox, oy) in offsets {
                        let at = point(px(x + dx + ox), px(y + dy + oy));
                        for run in &shaped.runs {
                            for glyph in &run.glyphs {
                                let moved = moved_by(&shaped, text, glyph.index, |_| piece.spacing_px() + extra);
                                let _ = window.paint_glyph(at + glyph.position + point(px(moved), px(0.0)), run.font_id, glyph.id, px(piece.size), tint);
                            }
                        }
                    }
                }
                // The outline (`a:ln` of the run): DrawingML strokes the glyphs' outline (its centre line) over the fill, so half of the width
                // is outside the glyph and half inside. With the glyphs' outlines readable it is painted so, after the fill (below); where
                // they are not it is the text painted round itself out to half the width, under the fill.
                let outline_contours: Option<Vec<Vec<(f32, f32)>>> = piece.outline.and_then(|_| {
                    let mut all: Vec<Vec<(f32, f32)>> = Vec::new();
                    for run in &shaped.runs {
                        let (data, index) = window.text_system().font_data(run.font_id)?;
                        let variations = window.text_system().font_variations(run.font_id);
                        let italic = window.text_system().synthetic_style(run.font_id).1;
                        for glyph in &run.glyphs {
                            let before = text[..glyph.index.min(text.len())].chars().count();
                            let dx: f32 = moved_by(&shaped, text, glyph.index, |k| layout.chars.get(i + k).filter(|_| i + k < j).map_or(0.0, |c| c.advance + char_extra(i + k) - c.raw)) + layout.chars.get(i + before).filter(|_| i + before < j).map_or(0.0, |c| c.shift);
                            let polygons = crate::glyph_outline::glyph_polygons(&data, index, glyph.id.0, piece.size, &variations)?;
                            let (gx, gy) = (x + f32::from(glyph.position.x) + dx, y + f32::from(glyph.position.y));
                            all.extend(slanted_if_synthetic(polygons, italic).into_iter().map(|c| c.into_iter().map(|(a, b)| (gx + a, gy + b)).collect()));
                        }
                    }
                    Some(all)
                });
                if let (Some((color, width)), None) = (piece.outline, &outline_contours) {
                    let r = width / 2.0;
                    // Rings out to the line's half width, so the outline is solid.
                    let rings = (r / 0.75).ceil().max(1.0) as usize;
                    let spots = (1..=rings).flat_map(|ring| {
                        let radius = r * ring as f32 / rings as f32;
                        (0..12).map(move |k| (k as f32 / 12.0 * std::f32::consts::TAU).sin_cos()).map(move |(s, c)| (c * radius, s * radius))
                    });
                    for (ox, oy) in spots {
                        let at = point(px(x + ox), px(y + oy));
                        for run in &shaped.runs {
                            for glyph in &run.glyphs {
                                let before = text[..glyph.index.min(text.len())].chars().count();
                                let dx: f32 = moved_by(&shaped, text, glyph.index, |k| layout.chars.get(i + k).filter(|_| i + k < j).map_or(0.0, |c| c.advance + char_extra(i + k) - c.raw)) + layout.chars.get(i + before).filter(|_| i + before < j).map_or(0.0, |c| c.shift);
                                let _ = window.paint_glyph(at + glyph.position + point(px(dx), px(0.0)), run.font_id, glyph.id, px(piece.size), color);
                            }
                        }
                    }
                }
                let painted_filled = has_effects
                    && match (&piece.fill, fill_box(i)) {
                        (Some(fill), Some(area)) => paint_filled(&shaped, text, piece, fill, (x, y), area, turn, paragraph.px_per_point, window),
                        _ => false,
                    };
                if painted_filled {
                } else if piece.spacing_px() == 0.0 && extra == 0.0 && space_extra == 0.0 && piece.kana_widths.is_none() && piece.advance_table.is_none() && !piece.proportional_alnum && !text.contains('\t') && !(crate::glyph_text::recording() && piece.font.features.0.iter().any(|(tag, on)| tag.as_str() == "palt" && *on != 0)) {
                    let height = shaped.ascent + shaped.descent;
                    let _ = shaped.paint(point(px(x), px(y) - shaped.ascent), height, gpui_kit::TextAlign::Left, None, window, cx);
                } else {
                    paint_spaced(&shaped, text, &layout.chars[i..j], i, &char_extra, piece, point(px(x), px(y)), window);
                }
                if let (Some((color, width)), Some(contours)) = (piece.outline, &outline_contours) {
                    let subpaths: Vec<(Vec<Point<Pixels>>, bool)> = contours.iter().map(|c| (c.iter().map(|&(a, b)| point(px(a), px(b))).collect(), true)).collect();
                    if let Some(path) = crate::shape_view::compound_path_styled(&subpaths, Some(px(width)), ibis_doc_model::LineCap::Flat, ibis_doc_model::LineJoin::Round) {
                        window.paint_path(path, color);
                    }
                }
                if let Some(inner_sh) = piece.inner_shadow {
                    paint_inner_shadow(&shaped, text, &layout.chars[i..j], piece, extra, (x, y), inner_sh, window);
                }
                paint_decorations(piece, (x, baseline - piece.raise), struck, origin, paragraph.px_per_point, None, window);
                x += advance;
            }
            top += line.height;
        }
        if let (Some(t), true) = (&paragraph.text_top, consumed > 0.0) {
            t.block.next.set(paragraph_top + text_height(paragraph, &layout.lines) + t.after - consumed);
        }
        if let (Some(slot), Some(p)) = (&paragraph.positions, positions) {
            *slot.borrow_mut() = p;
        }
    }
}

/// Paint glyph `glyph` of `font_id` with its origin at (`x`, `y`) of the
/// text's coordinates, turned by `turn`: moved to where the turn takes its
/// origin and turned about it there (so its unturned box is where it ends
/// up, which is what clipping looks at).
fn paint_turned_glyph(window: &mut Window, (x, y): (f32, f32), font_id: FontId, glyph: GlyphId, size: f32, color: Hsla, turn: Turn, trace: Option<&Trace>) {
    let (mut tx, mut ty) = turn.apply(x, y);
    let is_net_rotated = (turn.cos - 1.0).abs() > 1e-3 || turn.sin.abs() > 1e-3;
    let is_orthogonal = turn.sin.abs() < 1e-3 || turn.cos.abs() < 1e-3;
    if is_net_rotated && is_orthogonal {
        let sf = window.scale_factor();
        tx = (tx * sf).round() / sf;
        ty = (ty * sf).round() / sf;
    }
    paint_glyph_sheared(window, (tx, ty), turn.radians(), 1.0, turn.shear, font_id, glyph, size, color, trace);
}

/// Where a glyph stands upright in a column of vertical writing is painted: the middle of its cell, a full width along the
/// line, is at (`cx`, `gy` - 0.38 em) of a line laid out across (`size` pixels), the cell turned back a quarter turn about its
/// middle (which stays where it is). The glyph's origin is `across` pixels from the cell's middle, to the right as it
/// stands (a full width character: half a width to the left). Returns the glyph's origin and the angle it is painted at.
fn upright_glyph((cx, gy): (f32, f32), size: f32, across: f32, (centre, along): (f32, f32), turn: Turn) -> ((f32, f32), f32) {
    // The em square's middle is `centre` em above the baseline (`upright_centre`); the origin is `along` ems from the middle of the cell
    // along the line (the font's Windows ascent less half an em).
    let cy = gy - centre * size;
    let (ox, oy) = (cx + along * size, cy - across);
    (turn.apply(ox, oy), turn.radians() - std::f32::consts::FRAC_PI_2)
}

/// Where PowerPoint puts an upright glyph of a vertical column, from the font's Windows ascent and descent (`OS/2`): the middle of the
/// glyph (its em square) is `0.5 - descent` em above the baseline, across the line, and the glyph's origin is `ascent - 0.5` em from the
/// middle of its cell along the line, so the origin is the font's Windows ascent from the cell's start. (Measured on Windows PowerPoint's
/// PDF with a vertical column of each of 30 typefaces: MS Gothic and Mincho 0.360 across, 0.359 predicted; BIZ UD 0.3825, 0.38; Meiryo UI
/// 0.2915, 0.29; Yu Gothic 0.203, 0.198; Yu Gothic UI 0.255, 0.249; Meiryo 0.061, 0.06; along the line, the upright origin is 1.06 em
/// (Meiryo UI), 0.86 (MS Gothic) from the cell's start, the fonts' ascents; `tasks/doc/handoff-pptx.md`.) Returns (across, along).
fn upright_centre(ascent_px: f32, descent_px: f32, size: f32) -> (f32, f32) {
    if size > 0.0 { (0.5 - descent_px / size, ascent_px / size - 0.5) } else { (0.38, 0.38) }
}

/// The vertical advance (`vmtx`'s advanceHeight) of glyph `glyph` of the font in `data` (the `index`th of a collection), in ems.
fn vertical_advance_em(data: &[u8], index: u32, glyph: u32) -> Option<f32> {
    let u16_at = |at: usize| data.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]));
    let u32_at = |at: usize| data.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    let offset = if data.starts_with(b"ttcf") { u32_at(12 + 4 * index as usize)? as usize } else { 0 };
    let tables = u16_at(offset + 4)? as usize;
    let find = |tag: &[u8; 4]| -> Option<usize> { (0..tables).find_map(|i| (data.get(offset + 12 + 16 * i..offset + 16 + 16 * i)? == tag).then(|| u32_at(offset + 12 + 16 * i + 8).map(|o| o as usize)).flatten()) };
    let em = f32::from(u16_at(find(b"head")? + 18)?);
    let metrics = usize::from(u16_at(find(b"vhea")? + 34)?);
    let vmtx = find(b"vmtx")?;
    if em <= 0.0 || metrics == 0 {
        return None;
    }
    let entry = (glyph as usize).min(metrics - 1);
    Some(f32::from(u16_at(vmtx + 4 * entry)?) / em)
}

/// Paint `glyph` with its origin at (`tx`, `ty`) (window pixels), turned
/// `angle` radians clockwise about its origin.
pub(crate) fn paint_glyph_at(window: &mut Window, at: (f32, f32), angle: f32, font_id: FontId, glyph: GlyphId, size: f32, color: Hsla, trace: Option<&Trace>) {
    paint_glyph_scaled(window, at, angle, 1.0, font_id, glyph, size, color, trace);
}

/// `paint_glyph_at` with the glyph squeezed to `xscale` of its width (about its origin).
#[allow(clippy::too_many_arguments)]
fn paint_glyph_scaled(window: &mut Window, at: (f32, f32), angle: f32, xscale: f32, font_id: FontId, glyph: GlyphId, size: f32, color: Hsla, trace: Option<&Trace>) {
    paint_glyph_sheared(window, at, angle, xscale, 0.0, font_id, glyph, size, color, trace);
}

/// `paint_glyph_scaled` with the glyph leaned too: a point of the glyph moves right by `shear` times how far it is below its origin
/// (before the turn).
#[allow(clippy::too_many_arguments)]
fn paint_glyph_sheared(window: &mut Window, (tx, ty): (f32, f32), angle: f32, xscale: f32, shear: f32, font_id: FontId, glyph: GlyphId, size: f32, color: Hsla, trace: Option<&Trace>) {
    if let Some(trace) = trace {
        // The glyph's contours where it is painted (its outline is stroked over it once the line is painted).
        if let Some((data, index)) = window.text_system().font_data(font_id) {
            let variations = window.text_system().font_variations(font_id);
            if let Some(polygons) = crate::glyph_outline::glyph_polygons(&data, index, glyph.0, size, &variations) {
                let polygons = slanted_if_synthetic(polygons, window.text_system().synthetic_style(font_id).1);
                let (sin, cos) = angle.sin_cos();
                trace.borrow_mut().extend(polygons.into_iter().map(|contour| {
                    contour
                        .into_iter()
                        .map(|(a, b)| {
                            let x = a * xscale + shear * b;
                            (cos * x - sin * b + tx, sin * x + cos * b + ty)
                        })
                        .collect()
                }));
            }
        }
    }
    let scale = window.scale_factor();
    let pivot = point(ScaledPixels(tx * scale), ScaledPixels(ty * scale));
    // The renderer drops a glyph whose unturned box (from its origin, right and up by about a size) is
    // outside the window, whatever the turn does to it: a line of sideways text at the slide's edge lost
    // its letters one by one. So the glyph is drawn at an anchor inside the window and the turn carries
    // it from there to where it belongs.
    let viewport = window.viewport_size();
    let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
    let anchor = if tx >= 0.0 && tx <= vw - size && ty >= size && ty <= vh {
        (tx, ty)
    } else {
        (tx.clamp(0.0, (vw - size).max(0.0)), ty.clamp(size.min(vh), vh))
    };
    let from = point(ScaledPixels(anchor.0 * scale), ScaledPixels(anchor.1 * scale));
    let transformation = TransformationMatrix::unit()
        .translate(pivot)
        .rotate(Radians(angle))
        .compose(TransformationMatrix { rotation_scale: [[1.0, shear], [0.0, 1.0]], translation: [0.0, 0.0] })
        .scale(gpui_kit::size(xscale, 1.0))
        .translate(point(ScaledPixels(-from.x.0), ScaledPixels(-from.y.0)));
    let _ = window.paint_glyph_transformed(point(px(anchor.0), px(anchor.1)), font_id, glyph, px(size), color, transformation);
}

/// The contours of the glyphs a turned stretch paints, in window pixels.
type Trace = std::cell::RefCell<Vec<Vec<(f32, f32)>>>;

/// A rectangle of the text's coordinates painted turned.
fn paint_turned_rect(window: &mut Window, (x, y, w, h): (f32, f32, f32, f32), color: Hsla, turn: Turn) {
    let corners: Vec<Point<Pixels>> = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
        .into_iter()
        .map(|(a, b)| {
            let (a, b) = turn.apply(a, b);
            point(px(a), px(b))
        })
        .collect();
    if let Some(path) = crate::shape_view::polygon(&corners, None, true) {
        window.paint_path(path, color);
    }
}

/// A stretch of a turned line: `shaped` (of `text`, in `piece`) from its
/// baseline's start (`x`, `y`), `advance` wide, with its highlight and
/// outline (`paint_decorations` draws its underline and strike).
// limit-ok: sized by data already in memory (the shape's, chart's or text's own lengths), not by a number read from a file
fn paint_turned(shaped: &ShapedLine, text: &str, chars: &[Char], piece: &Piece, (x, y): (f32, f32), advance: f32, line_height: f32, turn: Turn, upright: bool, window: &mut Window) {
    if let Some(color) = piece.highlight {
        paint_turned_rect(window, (x, y - piece.ascent, advance, piece.ascent + piece.descent), color, turn);
    }
    let glyph_at = |index: usize, position: Point<Pixels>| {
        let moved = moved_by(shaped, text, index, |_| piece.spacing_px());
        (x + f32::from(position.x) + moved, y + f32::from(position.y))
    };
    // The outline (`a:ln`): the glyphs' contours stroked over the fill (as the unturned text's is), where they can be read; where they
    // cannot it is the glyphs painted round themselves, under the fill.
    let readable = piece.outline.is_some()
        && shaped.runs.iter().all(|run| {
            let variations = window.text_system().font_variations(run.font_id);
            window.text_system().font_data(run.font_id).is_some_and(|(data, index)| run.glyphs.iter().all(|g| crate::glyph_outline::glyph_polygons(&data, index, g.id.0, piece.size, &variations).is_some()))
        });
    let trace: Trace = Trace::default();
    let trace_ref = readable.then_some(&trace);
    if let (Some((color, width)), false) = (piece.outline, readable) {
        let r = width / 2.0;
        let rings = (r / 0.75).ceil().max(1.0) as usize;
        for ring in 1..=rings {
            let radius = r * ring as f32 / rings as f32;
            for k in 0..12 {
                let (s, c) = (k as f32 / 12.0 * std::f32::consts::TAU).sin_cos();
                for run in &shaped.runs {
                    for glyph in &run.glyphs {
                        let (gx, gy) = glyph_at(glyph.index, glyph.position);
                        paint_turned_glyph(window, (gx + c * radius, gy + s * radius), run.font_id, glyph.id, piece.size, color, turn, None);
                    }
                }
            }
        }
    }
    // What the digits set upright in cells (`Tcy`) of the stretch take or give along the line, before each character.
    let mut shift = vec![0.0f32; chars.len() + 1];
    for (k, c) in chars.iter().enumerate() {
        shift[k + 1] = shift[k] + if c.tcy == Tcy::No { 0.0 } else { c.advance - c.raw };
    }
    for run in &shaped.runs {
        let centre = upright_centre(piece.ascent, piece.descent, piece.size);
        for glyph in &run.glyphs {
            let at_char = text[..glyph.index.min(text.len())].chars().count();
            let (mut gx, gy) = glyph_at(glyph.index, glyph.position);
            gx += shift.get(at_char).copied().unwrap_or(0.0);
            let this = text[glyph.index.min(text.len())..].chars().next();
            let tcy = chars.get(at_char).map_or(Tcy::No, |c| c.tcy);
            if glyph.is_emoji {
                // Emoji are drawn unturned, where they belong.
                let (tx, ty) = turn.apply(gx, gy);
                let _ = window.paint_emoji(point(px(tx), px(ty)), run.font_id, glyph.id, px(piece.size));
            } else if upright && tcy == Tcy::Whole {
                // The run as one cell: its glyphs side by side across the line, centred, squeezed when 行の幅に合わせる is on and it is
                // wider than the line.
                let first = chars.iter().position(|c| c.tcy == Tcy::Whole).unwrap_or(0);
                let total: f32 = chars.iter().filter(|c| c.tcy == Tcy::Whole).map(|c| c.raw).sum();
                let before: f32 = chars[first..at_char].iter().map(|c| c.raw).sum();
                let _ = line_height;
                let squeeze = if matches!(piece.tate, Some(ibis_doc_model::TateChuYoko::Fit | ibis_doc_model::TateChuYoko::Grow)) && total > 0.0 { piece.tate_scale } else { 1.0 };
                let cell_start = x + chars[..first].iter().map(|c| c.raw).sum::<f32>() + shift[first];
                let (at, angle) = upright_glyph((cell_start + piece.size / 2.0, gy), piece.size, (-total / 2.0 + before) * squeeze, centre, turn);
                paint_glyph_scaled(window, at, angle, squeeze, run.font_id, glyph.id, piece.size, piece.color, trace_ref);
            } else if upright && tcy != Tcy::No {
                // A digit upright in a cell of one em along the line: the digits of a pair side by side, centred across the cell.
                // A pair a band of a vertical column ends in the middle of has one of its digits in this piece only: it is set alone, centred, as a
                // single digit (the piece's `chars` hold no neighbour to pair it with; `Tcy::First` at the end and `Tcy::Second` at the start panicked, #77).
                let (cell, pair, offset) = match tcy {
                    Tcy::Second if at_char > 0 => (gx - chars[at_char - 1].advance, chars[at_char - 1].raw + chars[at_char].raw, chars[at_char - 1].raw),
                    Tcy::First if at_char + 1 < chars.len() => (gx, chars[at_char].raw + chars[at_char + 1].raw, 0.0),
                    _ => (gx, chars[at_char].raw, 0.0),
                };
                let (at, angle) = upright_glyph((cell + piece.size / 2.0, gy), piece.size, -pair / 2.0 + offset, centre, turn);
                paint_glyph_at(window, at, angle, run.font_id, glyph.id, piece.size, piece.color, trace_ref);
            } else if upright && this.is_some_and(crate::vertical_text::powerpoint_upright) {
                let c = this.unwrap_or(' ');
                // Whether a character stands or lies in a column is UAX #50's orientation (`vertical_text::upright`), as in the document (DOCX) screen's
                // vertical text, not a range of code points (GitHub issue #188: the half-width katakana, UAX #50 R, lie in PowerPoint's vertical text, and
                // ☆ ♪ ❶ ➀ and the like, U, stand; a table of ranges had them the other way about).
                // The web build's browser draws the text the bundled fonts lack, and its `vert` glyphs cannot be asked for: the browser sets the
                // character in vertical text itself and its picture stands in the cell (#130; `browser_raster`). Which characters take the
                // vertical glyph is this module's table (`vertical_text::vertical_glyph`: UAX #50 Tu and Tr, ； U+FF1B excepted as Word does).
                #[cfg(target_family = "wasm")]
                if c != '\u{FF1B}' && crate::vertical_text::vertical_glyph(c) && window.text_system().font_data(run.font_id).is_none() {
                    let rgba = piece.color.to_rgb();
                    let css_color = format!("rgba({},{},{},{})", (rgba.r * 255.0).round(), (rgba.g * 255.0).round(), (rgba.b * 255.0).round(), rgba.a);
                    let css = crate::browser_raster::css_font(&piece.font, piece.size);
                    match crate::browser_raster::vertical_glyph(&css, &c.to_string(), piece.size, &css_color, false, window.scale_factor()) {
                        Some((picture, _)) => {
                            let (mx, my) = turn.apply(gx + piece.size / 2.0, gy - 0.38 * piece.size);
                            let area = Bounds::new(point(px(mx - piece.size), px(my - piece.size)), size(px(2.0 * piece.size), px(2.0 * piece.size)));
                            // body-picture-ok: a character of the browser's vertical text drawn as a picture, not a picture of the body.
                                        let _ = window.paint_image(area, area, Corners::default(), picture, 0, false);
                            continue;
                        }
                        None if crate::browser_raster::pending() => window.request_animation_frame(),
                        None => {}
                    }
                }
                // The font's vertical form of a mark (、。「」ー…): drawn in the same place as the upright character.
                let id = if crate::vertical_text::vertical_glyph(c) {
                    crate::vertical_text::vertical_glyph_id(window.text_system(), run.font_id, c).unwrap_or(glyph.id)
                } else {
                    glyph.id
                };
                // The cell of the character down the column: where the advances of the characters before it (a standing one's is its
                // vertical advance) put it, not where the line was shaped (horizontal advances).
                let cell = x + chars[..at_char.min(chars.len())].iter().map(|c| c.advance).sum::<f32>();
                let (at, angle) = upright_glyph((cell + piece.size / 2.0, gy), piece.size, -piece.size / 2.0, centre, turn);
                paint_glyph_at(window, at, angle, run.font_id, id, piece.size, piece.color, trace_ref);
            } else {
                paint_turned_glyph(window, (gx, gy), run.font_id, glyph.id, piece.size, piece.color, turn, trace_ref);
            }
        }
    }

    if let (Some((color, width)), true) = (piece.outline, readable) {
        let subpaths: Vec<(Vec<Point<Pixels>>, bool)> = trace.borrow().iter().map(|c| (c.iter().map(|&(a, b)| point(px(a), px(b))).collect(), true)).collect();
        if let Some(path) = crate::shape_view::compound_path_styled(&subpaths, Some(px(width)), ibis_doc_model::LineCap::Flat, ibis_doc_model::LineJoin::Round) {
            window.paint_path(path, color);
        }
    }
}

/// A glyph's polygons (from its baseline, y down) slanted as the text system draws an italic asked of a font without one
/// (x moves right by a fifth of the height above the baseline).
fn slanted_if_synthetic(polygons: Vec<Vec<(f32, f32)>>, italic: bool) -> Vec<Vec<(f32, f32)>> {
    if !italic {
        return polygons;
    }
    polygons.into_iter().map(|p| p.into_iter().map(|(a, b)| (a - 0.2 * b, b)).collect()).collect()
}

/// A stretch of text painted with a gradient or a pattern (`fill`): its
/// glyphs as polygons, the fill laid over `area` (x, y, width, height: the
/// run's extent along the line), turned by `turn`. False (nothing painted)
/// when a glyph's outline cannot be read: the text is then drawn in its
/// colour.
#[allow(clippy::too_many_arguments)]
fn paint_filled(
    shaped: &ShapedLine,
    text: &str,
    piece: &Piece,
    fill: &ibis_doc_model::Fill,
    (x, y): (f32, f32),
    (bx, by, bw, bh): (f32, f32, f32, f32),
    turn: Option<Turn>,
    px_per_point: f32,
    window: &mut Window,
) -> bool {
    // The glyphs' contours, in the area's own coordinates.
    let mut contours: Vec<Vec<(f32, f32)>> = Vec::new();
    for run in &shaped.runs {
        let Some((data, index)) = window.text_system().font_data(run.font_id) else { return false };
        let variations = window.text_system().font_variations(run.font_id);
        for glyph in &run.glyphs {
            let moved = moved_by(&shaped, text, glyph.index, |_| piece.spacing_px());
            let (gx, gy) = (x + f32::from(glyph.position.x) + moved, y + f32::from(glyph.position.y));
            let Some(polygons) = crate::glyph_outline::glyph_polygons(&data, index, glyph.id.0, piece.size, &variations) else { return false };
            let polygons = slanted_if_synthetic(polygons, window.text_system().synthetic_style(run.font_id).1);
            contours.extend(polygons.into_iter().map(|p| p.into_iter().map(|(px_, py)| (gx + px_ - bx, gy + py - by)).collect()));
        }
    }
    let to_window = move |pts: &[(f32, f32)]| -> Vec<Point<Pixels>> {
        pts.iter()
            .map(|&(a, b)| {
                let (a, b) = (a + bx, b + by);
                let (a, b) = turn.map_or((a, b), |t| t.apply(a, b));
                point(px(a), px(b))
            })
            .collect()
    };
    match fill {
        ibis_doc_model::Fill::Pattern { background, .. } => {
            let windowed: Vec<Vec<Point<Pixels>>> = contours.iter().map(|c| to_window(c)).collect();
            let closed: Vec<(Vec<Point<Pixels>>, bool)> = windowed.iter().map(|c| (c.clone(), true)).collect();
            if let Some(path) = crate::shape_view::compound_path(&closed, None) {
                window.paint_path(path, crate::shape_view::hsla(*background));
            }
            // The pattern's cells from the area's corner, 1 pt each.
            let scale = px_per_point.max(0.01) / ibis_doc_model::EMU_PER_POINT as f32;
            let (ox, oy) = turn.map_or((bx, by), |t| t.apply(bx, by));
            crate::shape_view::paint_pattern(window, fill, &windowed, point(px(ox), px(oy)), scale);
        }
        _ => crate::gradient::paint_gradient(window, fill, &contours, (bw, bh), 1.0, &to_window),
    }
    true
}

/// The reflection of a piece whose baseline starts at (`x`, `y`): its glyphs' outlines mirrored (`text_reflection::reflected_point`) and
/// filled with its fill mirrored and faded over the line's part above its baseline, `line_above` (`text_reflection::reflection_fill`).
/// Nothing is drawn when the outlines cannot be read.
#[allow(clippy::too_many_arguments)]
fn paint_reflection(shaped: &ShapedLine, text: &str, piece: &Piece, extra: f32, (x, y): (f32, f32), advance: f32, line_above: f32, r: &ibis_doc_model::Reflection, px_per_point: f32, window: &mut Window) {
    let mut contours: Vec<Vec<(f32, f32)>> = Vec::new();
    for run in &shaped.runs {
        let Some((data, index)) = window.text_system().font_data(run.font_id) else { return };
        let variations = window.text_system().font_variations(run.font_id);
        for glyph in &run.glyphs {
            let moved = moved_by(&shaped, text, glyph.index, |_| piece.spacing_px() + extra);
            let (gx, gy) = (x + f32::from(glyph.position.x) + moved, y + f32::from(glyph.position.y));
            let Some(polygons) = crate::glyph_outline::glyph_polygons(&data, index, glyph.id.0, piece.size, &variations) else { return };
            let polygons = slanted_if_synthetic(polygons, window.text_system().synthetic_style(run.font_id).1);
            contours.extend(polygons.into_iter().map(|p| p.into_iter().map(|(a, b)| crate::text_reflection::reflected_point(r, (gx + a, gy + b), x, y, px_per_point)).collect::<Vec<_>>()));
        }
    }
    if contours.is_empty() {
        return;
    }
    let rgba: Rgba = piece.color.into();
    let channel = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    let base = ibis_doc_model::Color { rgb: ibis_doc_model::Rgb::from_rgb(channel(rgba.r), channel(rgba.g), channel(rgba.b)), alpha: ibis_doc_model::Alpha::from_ooxml((rgba.a * 100_000.0).round() as i64), theme: None };
    let fill = piece.fill.clone().unwrap_or(ibis_doc_model::Fill::Solid(base));
    let (top, height) = crate::text_reflection::reflected_box(r, piece.ascent, piece.descent, y, px_per_point);
    let faded = crate::text_reflection::reflection_fill(r, &fill, base, piece.ascent, piece.descent, line_above, advance.max(1.0));
    let local: Vec<Vec<(f32, f32)>> = contours.iter().map(|c| c.iter().map(|&(a, b)| (a - x, b - top)).collect()).collect();
    crate::gradient::paint_gradient(window, &faded, &local, (advance.max(1.0), height.max(1.0)), 1.0, &|pts: &[(f32, f32)]| pts.iter().map(|&(a, b)| point(px(a + x), px(b + top))).collect());
}

ibis_tls::thread_local! {
    static LINE_SHAPES: std::cell::RefCell<(u64, std::collections::HashMap<u64, (Font, std::rc::Rc<ShapedLine>)>)> =
        std::cell::RefCell::new((0, std::collections::HashMap::new()));
}

/// Forget the shaped lines. Their keys hold the text system they were shaped by: a Quick Look request draws with a text system of its own, so what it shaped
/// is never found again by the next one and would stay (K0276).
pub fn clear_line_shapes() {
    LINE_SHAPES.with(|c| c.borrow_mut().1 = std::collections::HashMap::new());
}

/// #392 H2: cache `WindowTextSystem::shape_line` across `lay_out_in` and `paint` (and across frames
/// for unchanged text runs) so CoreText / DirectWrite shaping is not repeated twice per piece per frame.
/// Keyed by `(text system, fonts_generation, text, font, size_px.to_bits())` and restyled with the caller's color/decorations.
/// The text system is in the key because a shaped line holds its font numbers (`FontId`): a line shaped by the headless app that
/// drew the clipboard's picture was taken by that of the next copy, and DirectWrite panicked on a number it did not have.
fn shape_line_cached(text_system: &gpui_kit::WindowTextSystem, text: &str, size_px: f32, run: &TextRun) -> ShapedLine {
    use std::hash::{Hash, Hasher};
    let ts_gen = crate::shape_view::fonts_generation();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let system: &gpui_kit::TextSystem = text_system;
    std::ptr::from_ref(system).hash(&mut hasher);
    ts_gen.hash(&mut hasher);
    text.hash(&mut hasher);
    run.font.hash(&mut hasher);
    size_px.to_bits().hash(&mut hasher);
    let key = hasher.finish();
    if let Some(cached) = LINE_SHAPES.with(|c| {
        let state = c.borrow();
        (state.0 == ts_gen)
            .then(|| {
                state
                    .1
                    .get(&key)
                    .filter(|(f, l)| *f == run.font && l.text.as_ref() == text && l.font_size == px(size_px))
                    .map(|(_, l)| l.clone())
            })
            .flatten()
    }) {
        return cached.restyled(std::slice::from_ref(run));
    }
    ibis_office_base::frame_stats::count("rich_text_shape_line");
    let shaped = text_system.shape_line(SharedString::from(text.to_string()), px(size_px), &crate::shape_view::arabic_ligature_runs(text, std::slice::from_ref(run)), None);
    let rc = std::rc::Rc::new(shaped.clone());
    LINE_SHAPES.with(|c| {
        let mut state = c.borrow_mut();
        if state.0 != ts_gen || state.1.len() >= 16_384 {
            state.1.clear();
            state.0 = ts_gen;
        }
        state.1.insert(key, (run.font.clone(), rc));
    });
    shaped
}

/// How wide a bullet's text is, pixels.
fn bullet_width(b: &BulletMark, window: &mut Window) -> f32 {
    let run = TextRun { len: b.text.len(), font: b.font.clone(), color: b.color, background_color: None, underline: None, strikethrough: None };
    f32::from(shape_line_cached(window.text_system(), &b.text, b.size, &run).width)
}

/// A bullet (a number) with its baseline's start at (`x`, `y`).
fn paint_bullet(b: &BulletMark, x: f32, y: f32, window: &mut Window) {
    let run = TextRun { len: b.text.len(), font: b.font.clone(), color: b.color, background_color: None, underline: None, strikethrough: None };
    let shaped = shape_line_cached(window.text_system(), &b.text, b.size, &run);
    for run in &shaped.runs {
        for glyph in &run.glyphs {
            let _ = window.paint_glyph(point(px(x + f32::from(glyph.position.x)), px(y + f32::from(glyph.position.y))), run.font_id, glyph.id, px(b.size), b.color);
        }
    }
}

/// A turned text's bullet, its baseline's start at (`x`, `y`).
fn paint_turned_bullet(b: &BulletMark, x: f32, y: f32, turn: Turn, window: &mut Window) {
    let run = TextRun { len: b.text.len(), font: b.font.clone(), color: b.color, background_color: None, underline: None, strikethrough: None };
    let shaped = shape_line_cached(window.text_system(), &b.text, b.size, &run);
    for run in &shaped.runs {
        for glyph in &run.glyphs {
            paint_turned_glyph(window, (x + f32::from(glyph.position.x), y + f32::from(glyph.position.y)), run.font_id, glyph.id, b.size, b.color, turn, None);
        }
    }
}

/// Paint an inner shadow (`a:innerShdw`) inside the glyphs of `shaped`: pixels inside the glyph
/// whose shifted neighbours `(px - dx, py - dy)` within the blur radius lie outside the glyph
/// are tinted with `sh_color`.
// limit-ok: the mask is the glyph box of one text run on the screen (a size the layout has made), not a file number
fn paint_inner_shadow(
    shaped: &ShapedLine,
    text: &str,
    chars: &[Char],
    piece: &Piece,
    extra: f32,
    (x, y): (f32, f32),
    (sh_color, dx, dy, blur): (Hsla, f32, f32, f32),
    window: &mut Window,
) {
    let r1 = (blur * 0.25).max(0.5);
    let r2 = (blur * 0.5).max(1.0);
    let mut offsets = [(0.0f32, 0.0f32); 13];
    for k in 0..6 {
        let (s, c) = (k as f32 / 6.0 * std::f32::consts::TAU).sin_cos();
        offsets[1 + k] = (c * r1, s * r1);
        offsets[7 + k] = (c * r2, s * r2);
    }
    let spaced = !(piece.spacing_px() == 0.0 && extra == 0.0 && piece.kana_widths.is_none() && piece.advance_table.is_none() && !piece.proportional_alnum && !text.contains('\t'));
    for run in &shaped.runs {
        let Some((data, index)) = window.text_system().font_data(run.font_id) else { continue };
        let variations = window.text_system().font_variations(run.font_id);
        let synth_italic = window.text_system().synthetic_style(run.font_id).1;
        for glyph in &run.glyphs {
            if glyph.is_emoji {
                continue;
            }
            let Some(polygons) = crate::glyph_outline::glyph_polygons(&data, index, glyph.id.0, piece.size, &variations) else { continue };
            let polygons = slanted_if_synthetic(polygons, synth_italic);
            if polygons.is_empty() {
                continue;
            }
            let shift_x = if spaced {
                let before = text[..glyph.index.min(text.len())].chars().count();
                moved_by(shaped, text, glyph.index, |k| chars.get(k).map_or(0.0, |c| c.advance + extra - c.raw)) + chars.get(before).map_or(0.0, |c| c.shift)
            } else {
                0.0
            };
            let gx = x + f32::from(glyph.position.x) + shift_x;
            let gy = y + f32::from(glyph.position.y);
            let mut min_x = f32::INFINITY;
            let mut max_x = f32::NEG_INFINITY;
            let mut min_y = f32::INFINITY;
            let mut max_y = f32::NEG_INFINITY;
            for poly in &polygons {
                for &(px_, py_) in poly {
                    min_x = min_x.min(gx + px_);
                    max_x = max_x.max(gx + px_);
                    min_y = min_y.min(gy + py_);
                    max_y = max_y.max(gy + py_);
                }
            }
            if min_x >= max_x || min_y >= max_y {
                continue;
            }
            let x0 = min_x.floor() as i32;
            let x1 = max_x.ceil() as i32;
            let y0 = min_y.floor() as i32;
            let y1 = max_y.ceil() as i32;
            let gw = (x1 - x0).clamp(1, 512) as usize;
            let gh = (y1 - y0).clamp(1, 512) as usize;
            let mut mask = vec![false; gw * gh];
            let mut crossings: Vec<f32> = Vec::new();
            for row in 0..gh {
                let py_f = y0 as f32 + row as f32 + 0.5 - gy;
                crossings.clear();
                for poly in &polygons {
                    let n = poly.len();
                    if n < 3 {
                        continue;
                    }
                    for k in 0..n {
                        let (ax, ay) = poly[k];
                        let (bx, by) = poly[(k + 1) % n];
                        if (ay <= py_f && by > py_f) || (by <= py_f && ay > py_f) {
                            let t = (py_f - ay) / (by - ay);
                            crossings.push(gx + ax + t * (bx - ax));
                        }
                    }
                }
                crossings.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                for pair in crossings.chunks_exact(2) {
                    let c_start = ((pair[0] - x0 as f32 - 0.5).ceil() as i32).max(0) as usize;
                    let c_end = ((pair[1] - x0 as f32 - 0.5).floor() as i32 + 1).clamp(0, gw as i32) as usize;
                    for col in c_start..c_end.min(gw) {
                        mask[row * gw + col] = true;
                    }
                }
            }
            let is_inside = |wx: f32, wy: f32| -> bool {
                let col = (wx - x0 as f32).floor() as i32;
                let row = (wy - y0 as f32).floor() as i32;
                if col < 0 || row < 0 || col >= gw as i32 || row >= gh as i32 {
                    false
                } else {
                    mask[row as usize * gw + col as usize]
                }
            };
            for row in 0..gh {
                let wy = y0 as f32 + row as f32 + 0.5;
                for col in 0..gw {
                    if !mask[row * gw + col] {
                        continue;
                    }
                    let wx = x0 as f32 + col as f32 + 0.5;
                    let mut outside_count = 0usize;
                    for &(ox, oy) in &offsets {
                        if !is_inside(wx - dx + ox, wy - dy + oy) {
                            outside_count += 1;
                        }
                    }
                    if outside_count > 0 {
                        let frac = outside_count as f32 / offsets.len() as f32;
                        let tint = Hsla { a: sh_color.a * frac, ..sh_color };
                        let area = Bounds::new(point(px(x0 as f32 + col as f32), px(y0 as f32 + row as f32)), size(px(1.0), px(1.0)));
                        window.paint_quad(fill(area, tint));
                    }
                }
            }
        }
    }
}

/// How a stand-in's glyph is fitted to the ink of the proportional typeface's glyph it stands for: the stand-in's ink is `left..right` from
/// the glyph's origin, the typeface's `own_left..own_right` from the left edge of the cell (pixels). The glyph is drawn as wide as the
/// typeface's ink when its own is wider (squeezed by the ratio of the two widths; never widened), and the middle of its ink goes to the middle of
/// the typeface's. Returns the squeeze and how far the glyph's origin is from the cell's left edge; `None` when either has no ink.
fn kana_ink_fit(left: f32, right: f32, own_left: f32, own_right: f32) -> Option<(f32, f32)> {
    let (width, own_width) = (right - left, own_right - own_left);
    if !(width > 0.0 && own_width > 0.0) {
        return None;
    }
    let squeeze = if width > own_width { own_width / width } else { 1.0 };
    Some((squeeze, (own_left + own_right) / 2.0 - (left + right) / 2.0 * squeeze))
}

/// Paint `shaped` (the line of `text`) glyph by glyph from `baseline`,
/// placing each character at its laid-out advance (`c.advance + extra`).
/// How far a glyph is drawn from the left edge of its cell when the cell is narrowed from the shaper's advance `raw` to `cell`
/// (a proportional typeface's advance, `Meiryo UI`'s `hmtx`): the substitute typeface's glyph is cut for the full-width cell, and
/// the proportional typeface cut it for the narrow one, so it goes where that one's ink is. An opening bracket's ink is at the right
/// of a full-width cell (it goes the whole difference left); a closing bracket's and a stop's at the left (it stays); any other
/// (kana, `ー`, `・`, `：`, `；`) is in the middle of its cell (half the difference). The rule is the typesetting convention for
/// full-width glyphs, not a measured factor; a cell that is not narrower is left alone.
fn glyph_shift(c: char, raw: f32, cell: f32) -> f32 {
    let narrowed = raw - cell;
    if narrowed <= 0.0 {
        return 0.0;
    }
    if "（「『【〔〈《［｛〘〖".contains(c) { // i18n-ok（約物の字形の位置）
        -narrowed
    } else if "）」』】〕〉》］｝〙〗、。，．".contains(c) { // i18n-ok（約物の字形の位置）
        0.0
    } else {
        -0.5 * narrowed
    }
}

/// The box of the ink of `c`'s glyph (see `CharPosition::ink`) drawn in `piece`'s typeface and size, from the typeface's file (`glyf`'s box of the glyph); a superscript's or subscript's
/// glyph is moved with its baseline.
fn glyph_ink_box(window: &Window, piece: &Piece, c: &Char) -> Option<(f32, f32, f32, f32)> {
    if c.c.is_whitespace() {
        return None;
    }
    let system = window.text_system();
    let id = system.resolve_font(&piece.font);
    let (data, index) = system.font_data(id)?;
    let face = ttf_parser::Face::parse(&data, index).ok()?;
    let upem = f32::from(face.units_per_em());
    let r = face.glyph_bounding_box(face.glyph_index(c.c)?)?;
    let em = piece.size / upem;
    Some((f32::from(r.x_min) * em + c.shift, f32::from(r.x_max) * em + c.shift, -f32::from(r.y_max) * em - piece.raise, -f32::from(r.y_min) * em - piece.raise))
}

/// How far the glyph at byte `index` of `text` is moved along the line `shaped` by what its characters are wider than the shaper made them (`wider`, of character `k` of the text): the sum over the
/// characters at its left, which in right to left text are those after it, and its own there (the room after such a letter is at its left).
fn moved_by(shaped: &ShapedLine, text: &str, index: usize, wider: impl Fn(usize) -> f32) -> f32 {
    if shaped.bidi.is_empty() {
        return (0..text[..index.min(text.len())].chars().count()).map(wider).sum();
    }
    // What the characters of the text before each byte are wider by, summed: the letters below are not in the order of the text.
    let mut sums = vec![0.0f32; text.len() + 1]; // limit-ok: one entry per byte of the piece just shaped (in memory already)
    for (k, (at, c)) in text.char_indices().enumerate() {
        sums[at + c.len_utf8()] = sums[at] + wider(k);
    }
    let mut left = 0.0;
    for letter in &shaped.bidi {
        let own = sums[letter.end.min(text.len())] - sums[letter.start.min(text.len())];
        if letter.start == index {
            return if letter.right_to_left { left + own } else { left };
        }
        left += own;
    }
    left
}

fn paint_spaced(shaped: &ShapedLine, text: &str, chars: &[Char], start_index: usize, char_extra: &dyn Fn(usize) -> f32, piece: &Piece, baseline: Point<Pixels>, window: &mut Window) {
    for run in &shaped.runs {
        for glyph in &run.glyphs {
            let before = text[..glyph.index.min(text.len())].chars().count();
            let wider = |k: usize| chars.get(k).map_or(0.0, |c| c.advance + char_extra(start_index + k) - c.raw);
            let dx: f32 = moved_by(shaped, text, glyph.index, wider) + chars.get(before).map_or(0.0, |c| c.shift);
            let at = point(baseline.x + glyph.position.x + px(dx), baseline.y + glyph.position.y);
            if let Some(c) = text.get(glyph.index..).and_then(|t| t.chars().next()) {
                crate::glyph_text::note(run.font_id, glyph.id, at, c);
            }
            let squeeze = chars.get(before).map_or(1.0, |c| c.squeeze);
            let _ = if glyph.is_emoji {
                window.paint_emoji(at, run.font_id, glyph.id, px(piece.size))
            } else if squeeze < 1.0 {
                // Squeezed about the glyph's origin (the glyph's ink is fitted to the typeface's: `kana_ink_fit`).
                let scale = window.scale_factor();
                let pivot = point(ScaledPixels(f32::from(at.x) * scale), ScaledPixels(f32::from(at.y) * scale));
                let transformation = TransformationMatrix::unit()
                    .translate(pivot)
                    .scale(gpui_kit::size(squeeze, 1.0))
                    .translate(point(ScaledPixels(-pivot.x.0), ScaledPixels(-pivot.y.0)));
                window.paint_glyph_transformed(at, run.font_id, glyph.id, px(piece.size), piece.color, transformation)
            } else {
                window.paint_glyph(at, run.font_id, glyph.id, px(piece.size), piece.color)
            };
        }
    }
}

/// The ascent and descent of the largest piece among `chars`, which the
/// others line up with.
fn reference(paragraph: &RichParagraph, chars: &[Char]) -> (f32, f32) {
    chars
        .iter()
        .map(|c| c.lift.unwrap_or((paragraph.pieces[c.piece].ascent, paragraph.pieces[c.piece].descent)))
        .fold((0.0, 0.0), |m, v| if v.0 + v.1 > m.0 + m.1 { v } else { m })
}

/// How far below the shared baseline `piece` goes to line up with the
/// largest piece of its line.
fn align_offset(align: FontAlign, piece: &Piece, reference: (f32, f32)) -> f32 {
    match align {
        FontAlign::Top => piece.ascent - reference.0,
        FontAlign::Center => ((piece.ascent - piece.descent) - (reference.0 - reference.1)) / 2.0,
        FontAlign::Bottom => reference.1 - piece.descent,
        // Auto provisionally uses offset 0 (the previous baseline placement);
        // Office's automatic alignment semantics are not yet verified.
        FontAlign::Auto | FontAlign::Baseline => 0.0,
    }
}

/// How far below the top of the text area the paragraph's text starts (the paragraphs above it and the space before it), pixels:
/// what its lines are placed among obstacles by (0 with none).
fn text_above(paragraph: &RichParagraph) -> f32 {
    match (&paragraph.obstacles, &paragraph.text_top) {
        (Some(_), Some(t)) => t.block.heights.borrow().iter().take(t.index).sum::<f32>() + t.before,
        _ => 0.0,
    }
}

/// Where the paragraph of `t` starts in the strip of columns (`column_lane`): where the paragraph above it ended, and the space above it.
fn column_start(t: &TextTop) -> f32 {
    let ends = t.block.strip_end.borrow();
    t.index.checked_sub(1).and_then(|i| ends.get(i).copied()).unwrap_or(0.0) + t.before
}

/// The ascent and descent of a paragraph's last line (`line`, pixels at the size `largest`) once its mark's typeface (`mark`, ems) counts:
/// the larger ascent and the larger descent of the two.
pub(crate) fn with_mark(line: (f32, f32), mark: (f32, f32, f32), largest: f32) -> (f32, f32) {
    (line.0.max(mark.0 * largest), line.1.max(mark.1 * largest))
}

fn lay_out(paragraph: &RichParagraph, width: Option<f32>, top_above: f32, window: &mut Window) -> Layout {
    lay_out_in(paragraph, width, top_above, window.text_system())
}

/// `lay_out` with the text system alone (no window): the lines of a paragraph can be measured where nothing is painted
/// (the flow of linked text boxes).
// limit-ok: sized by data already in memory (the shape's, chart's or text's own lengths), not by a number read from a file
fn lay_out_in(paragraph: &RichParagraph, width: Option<f32>, top_above: f32, text: &gpui_kit::WindowTextSystem) -> Layout {
    let mut chars = Vec::new();
    let mut maths: Vec<Option<MathBox>> = vec![None; paragraph.pieces.len()];
    for (index, piece) in paragraph.pieces.iter().enumerate() {
        if piece.text.is_empty() {
            continue;
        }
        if let Some(math) = &piece.math {
            // The formula's width is shared out between its characters.
            let boxed = math_view::typeset(math, piece.size, &mut math_view::text_measure(piece.font.clone(), text));
            let count = piece.text.chars().count().max(1) as f32;
            for (start, c) in piece.text.char_indices() {
                chars.push(Char { piece: index, start, end: start + c.len_utf8(), c, raw: boxed.width / count, advance: boxed.width / count, shift: 0.0, squeeze: 1.0, lift: Some((boxed.ascent, boxed.descent)), tcy: Tcy::No, east_asian: piece.east_asian_lang });
            }
            maths[index] = Some(boxed);
            continue;
        }
        let run = TextRun {
            len: piece.text.len(),
            font: piece.font.clone(),
            color: piece.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let shaped = shape_line_cached(text, &piece.text, piece.size, &run);
        let emboldened = shaped.runs.first().is_some_and(|r| text.synthetic_style(r.font_id).0);
        piece.synthetic_bold.set(if emboldened { OFFICE_PDF_DEVICE_PIXEL_PT * paragraph.px_per_point } else { 0.0 });
        let first_of_piece = chars.len();
        let bounds: Vec<(usize, char)> = piece.text.char_indices().collect();
        for (k, &(start, c)) in bounds.iter().enumerate() {
            let end = bounds.get(k + 1).map_or(piece.text.len(), |b| b.0);
            // For the first character (`k == 0`), the piece starts at 0.0 (`shaped.x_for_index(0)`
            // returns `glyph[0].position.x`, which is negative when OpenType `palt` shifts an
            // opening bracket left by 0.5 em; using it as `x0` would inflate `x1 - x0` and make
            // the piece's character advances sum to more than `shaped.width`).
            let x0 = if k == 0 { 0.0 } else { f32::from(shaped.x_for_index(start)) };
            let x1 = if end == piece.text.len() { f32::from(shaped.width) } else { f32::from(shaped.x_for_index(end)) };
            let raw = if matches!(c, '\u{200c}' | '\u{200d}') { 0.0 } else { (x1 - x0).max(0.0) };
            let next_c = bounds.get(k + 1).map(|b| b.1);
            let mut shift = 0.0;
            let mut squeeze = 1.0;
            // A character standing in a vertical column takes the glyph's vertical advance (`vmtx`'s advanceHeight; an em for the
            // full-width characters). Windows PowerPoint's PDF: the hiragana of Meiryo UI, 0.86 to 0.94 em across a line, are a full
            // 28 pt apart down a column (077).
            let adv = if matches!(c, '\u{200c}' | '\u{200d}') {
                0.0
            } else if paragraph.upright && (c as u32) >= 0x2E80 && crate::vertical_text::powerpoint_upright(c) {
                let em = shaped
                    .runs
                    .iter()
                    .find_map(|r| r.glyphs.iter().find(|g| g.index == start).map(|g| (r.font_id, g.id.0)))
                    .and_then(|(font_id, glyph)| text.font_data(font_id).and_then(|(data, index)| vertical_advance_em(&data, index, glyph)))
                    .unwrap_or(1.0);
                em * piece.size + piece.spacing_px()
            } else if let Some(w) = piece.kana_widths
                && ((0x3041..=0x30fa).contains(&(c as usize)) || (0x30fc..=0x30fe).contains(&(c as usize)))
                && !next_c.is_some_and(|n| "（「『【〔〈《［｛〘〖".contains(n)) // i18n-ok（禁則の文字の並び）
            {
                let cell = (w[c as usize - 0x3040] as f32 / 256.0) * piece.size;
                shift = glyph_shift(c, raw, cell);
                // The typeface's own glyph is narrower than the stand-in's (the cell is narrower than the one the stand-in's glyph was cut
                // for): the stand-in's glyph is drawn as wide as that ink and centred on it.
                let drawn = shaped.runs.iter().find_map(|r| r.glyphs.iter().find(|g| g.index == start).map(|g| (r.font_id, g.id)));
                if let Some(((font_id, glyph), (own_left, own_right))) = drawn.zip(crate::font_metrics::meiryo_ui_kana_ink(c))
                    && let Some((left, right)) = text.glyph_ink_extent(font_id, glyph, px(piece.size))
                    && let Some((s, x)) = kana_ink_fit(f32::from(left), f32::from(right), own_left * piece.size, own_right * piece.size)
                {
                    squeeze = s;
                    shift = x;
                }
                cell + piece.spacing_px()
            } else if let Some(em) = piece.advance_table.and_then(|t| t.advance(c)) {
                em * piece.size + piece.spacing_px()
            } else if piece.proportional_alnum
                && let Some(w) = crate::font_metrics::fallback_fullwidth_alnum_width(c)
            {
                let cell = (w as f32 / 256.0) * piece.size;
                shift = glyph_shift(c, raw, cell);
                cell + piece.spacing_px()
            } else if c == ' ' && piece.spacing_px() == 0.0 && piece.text.chars().all(|ch| ch == ' ') {
                // Office (DirectWrite/GDI) snaps space advances to 96 DPI half-pixels:
                // (Points from pixels by the paragraph's own scale: below one pixel a point the space came out too narrow.)
                let size_pt = piece.size / paragraph.px_per_point.max(1e-3);
                if size_pt > 0.0 {
                    let em_adv = raw / piece.size;
                    let px96 = (size_pt * (96.0 / 72.0)) * em_adv;
                    let snapped_px96 = (px96 * 2.0).round() / 2.0;
                    let snapped_pt = snapped_px96 * (72.0 / 96.0);
                    snapped_pt * paragraph.px_per_point
                } else {
                    raw
                }
            } else {
                raw + piece.spacing_px()
            };
            chars.push(Char { piece: index, start, end, c, raw, advance: adv, shift, squeeze, lift: None, tcy: Tcy::No, east_asian: piece.east_asian_lang });
        }
        if paragraph.upright {
            match piece.tate {
                None => set_tcy(&mut chars[first_of_piece..], piece.size),
                Some(ibis_doc_model::TateChuYoko::Off) => {}
                Some(_) => {
                    // The cell of one em is shared out between the characters by their widths, so that the caret goes through it
                    // one character at a time.
                    let total: f32 = chars[first_of_piece..].iter().map(|c| c.raw).sum();
                    let n = chars[first_of_piece..].len().max(1) as f32;
                    for c in chars[first_of_piece..].iter_mut() {
                        c.tcy = Tcy::Whole;
                        c.advance = if total > 0.0 { c.raw * piece.size / total } else { piece.size / n };
                    }
                }
            }
        }
    }
    // Text that fills its box exactly (full-width characters, a box sized
    // to them) stays on one line despite rounding: a fiftieth of a point
    // over the exact width, or half a pixel over the rounded one.
    let (room, slack) = match (width, paragraph.room) {
        (Some(_), Some(room)) => (Some(room), 0.02 * paragraph.px_per_point.max(0.05)),
        _ => (width, 0.5),
    };
    let rules = Breaks { hang: paragraph.hanging_punct, latin: LatinBreaks { anywhere: paragraph.latin_line_break, ..LatinBreaks::default() }, hang_tab: !paragraph.word_lines, keep_hangul_words: paragraph.keep_hangul_words };
    // Among obstacles (text wrap round pictures): a line is looked for room at the place it would have, `top_above` pixels
    // below the top of the text area for the paragraph's first; the lines are taken to be as high as the paragraph's largest
    // characters make them (their real heights come after the breaks) and need room for one of them.
    let largest_piece = paragraph.pieces.iter().map(|p| p.size).fold(0.0f32, f32::max);
    let est_height = match paragraph.line {
        LineRule::Multiple(m) => m * largest_piece,
        LineRule::Fixed(h) => h,
    };
    // (A text painted: its columns are the block's; one measured by itself: the paragraph's own.)
    let columns = match &paragraph.text_top {
        Some(t) => t.block.flow.get().map(|f| (column_start(t), f)),
        None => paragraph.measure_flow.map(|f| (top_above, f)),
    }
    .filter(|_| paragraph.obstacles.is_some());
    let lane_of = |y: f32| {
        paragraph.obstacles.as_ref().map_or(Lane { offset: 0.0, room: room.unwrap_or(0.0), drop: 0.0, jump: 0.0 }, |o| match columns {
            Some((start, flow)) => column_lane(o, start + y, flow, est_height, room.unwrap_or(0.0), largest_piece, paragraph.margin_left),
            None => o.lane(top_above + y, est_height, room.unwrap_or(0.0), largest_piece, paragraph.margin_left),
        })
    };
    let lane = paragraph.obstacles.as_ref().filter(|_| room.is_some() && paragraph.wrap).map(|_| (&lane_of as &dyn Fn(f32) -> Lane, est_height));
    let (breaks, lanes) = break_lines_in(&mut chars, room, paragraph.first_line, paragraph.margin_left, &paragraph.tabs, paragraph.default_tab, slack, rules, lane);
    let lines = breaks
        .into_iter()
        .enumerate()
        .map(|(n, (start, end))| {
            let lane = lanes.get(n).copied();
            let visible = chars[start..end].iter().rposition(|c| !c.c.is_whitespace()).map_or(start, |p| start + p + 1);
            let counted = if paragraph.count_end_spaces { end } else { visible };
            let width = chars[start..counted].iter().map(|c| c.advance).sum();
            // An empty paragraph's line is its (empty) first piece's.
            let (a, d, largest) = match paragraph.pieces.first() {
                Some(p) if start == end => (p.ascent, p.descent, p.size),
                _ => {
                    let (a, d) = reference(paragraph, &chars[start..end]);
                    (a, d, chars[start..end].iter().map(|c| paragraph.pieces[c.piece].size).fold(0.0, f32::max))
                }
            };
            // The last line of a single-spaced paragraph is as high above its baseline as its mark's typeface and its own make it (the
            // larger ascent, the larger descent). (With other spacing a probe of 講演者 in Courier New agrees with the same rule at 80 to 150 %,
            // but corpus pages 099:1, 081:18 and 079:11 at other spacing do not lift: not understood, so kept to single.)
            let is_last = end == chars.len() && start != end;
            let single_spaced = match paragraph.line {
                LineRule::Multiple(m) => (m - POWERPOINT_SINGLE).abs() < POWERPOINT_SINGLE * 1e-4,
                LineRule::Fixed(h) => (h - POWERPOINT_SINGLE * largest).abs() < POWERPOINT_SINGLE * largest * 1e-4,
            };
            let mark = paragraph.mark.filter(|_| is_last && single_spaced);
            // A run that says no size of its own counts, for the height of the line, at the larger of its size and the mark's: PowerPoint's
            // PDFs of the pptx PowerPoint wrote of 018 page 10 (text of 16 pt and a run without a size, 18 pt; the mark's 24, 36 and 50 pt):
            // the line is 1.2 times the mark's size high and its baseline 0.94 of that below the top. With every run's size said (or the mark
            // smaller than the run) the mark's size does not count: the line is as high as its text.
            let sized_by_mark = mark.filter(|m| m.2 > largest && chars[start..end].iter().any(|c| paragraph.pieces[c.piece].inherits_size));
            let (a, d) = match mark {
                Some(mark) => with_mark((a, d), mark, sized_by_mark.map_or(largest, |m| m.2)),
                None => (a, d),
            };
            let largest = sized_by_mark.map_or(largest, |m| m.2);
            // (Word's SmartArt: a line of a font is the font's ascent plus descent, and the percentage is of that.)
            // A line of a shape on a worksheet (Excel for Windows): each typeface its characters are drawn in has its line, its em times the pixels of the printer the
            // run's size is (`sheet_line_em`), with its ascent and descent in it as below; the line is as high above its baseline as the highest of them and as deep below as the deepest. Excel 365's PDFs
            // of test/editing/issue372/f9-shape-text-11 and -20.xlsx (游ゴシック, ＭＳ ゴシック and メイリオ at 11 and 20 pt: the first baseline within 0.12 pt) and
            // f10-fallback-shapes.xlsx (Calibri and Arial: a line with a kanji, drawn in ＭＳ ゴシック, is 14.28 pt and its baseline ＭＳ ゴシック's, the lines without one
            // the Latin typeface's 13.44 and 12.7, in the same shape). (PowerPoint's single line is divided as the ascent and descent are.)
            let parts = |p: &Piece, l: SheetLine| {
                {
                    let single = if l.whole { (l.em * (p.size / paragraph.px_per_point * 600.0 / 72.0).round()).floor() * (72.0 / 600.0) * paragraph.px_per_point } else { l.em * p.size };
                    // (An East Asian typeface's extra, `cjk_extra_units`, is half above and half below; a Latin typeface's line, its `hhea` total, has its descent below
                    // the baseline and the rest above: its line gap is above the ascent, as GDI's external leading. Calibri, Arial and Times New Roman of F10: the first
                    // baseline within 0.15 pt; split in half, Arial's and Times New Roman's were 0.23 and 0.38 pt high.)
                    let below = if l.whole { l.descent + (single - l.ascent - l.descent).max(0.0) / 2.0 } else { l.descent.min(single) };
                    (single - below, below)
                }
            };
            let sheet_parts = |p: &Piece| p.sheet_line_em.map(|l| parts(p, l));
            // (A Word document's shape: the part of Word's line above the baseline, the highest of its pieces'.)
            let word_above = if start == end { paragraph.pieces.first().and_then(|p| p.word_line.map(|l| parts(p, l).0)) } else { chars[start..end].iter().filter_map(|c| { let p = &paragraph.pieces[c.piece]; p.word_line.map(|l| parts(p, l).0) }).reduce(f32::max) };
            let sheet_line = if start == end {
                paragraph.pieces.first().and_then(sheet_parts)
            } else {
                chars[start..end].iter().filter_map(|c| sheet_parts(&paragraph.pieces[c.piece])).reduce(|m, v| (m.0.max(v.0), m.1.max(v.1)))
            };
            let sheet_single = sheet_line.map(|(above, below)| above + below);
            let single = if let Some(h) = sheet_single { h } else if paragraph.font_lines && a + d > 0.0 { a + d } else { POWERPOINT_SINGLE * largest };
            let font_lines = paragraph.font_lines || sheet_single.is_some();
            let height = match paragraph.line {
                LineRule::Multiple(m) if font_lines => m / POWERPOINT_SINGLE * single,
                LineRule::Multiple(m) => m * largest,
                LineRule::Fixed(h) => h,
            };
            let natural = match sheet_line {
                Some((_, below)) => below,
                None => natural_below(single, a, d),
            };
            let baseline = height - powerpoint_below_baseline(height, single, natural);
            // Text horizontal in vertical that is not squeezed to the line (行の幅に合わせる off) makes its line as wide as it is.
            let grow = chars[start..end]
                .iter()
                .filter(|c| c.tcy == Tcy::Whole && paragraph.pieces[c.piece].tate == Some(ibis_doc_model::TateChuYoko::Grow))
                .map(|c| whole_width(&chars, c.piece) * paragraph.pieces[c.piece].tate_scale)
                .fold(0.0f32, f32::max);
            // (The line grows on both sides of the text, which stays in the middle of it.)
            // On a line grid the line takes whole pitches (Windows Word 16.0.20527, 縦中横 of 1 to 8 digits of MS Gothic 10.5, 12 and 20 pt in a
            // vertical text box on a 20 pt grid: the column was 20 pt for a width up to 20, 40 up to 40, 60 up to 60: the next pitch up).
            let grow = match paragraph.grid_pitch.filter(|p| *p > 0.0) {
                Some(pitch) if grow > 0.0 => (grow / pitch - 1e-3).ceil() * pitch,
                _ => grow,
            };
            let extra = (grow - height).max(0.0);
            let height = height + extra;
            let baseline = baseline + extra / 2.0;
            // A formula taller than the text makes its line taller.
            let (math_ascent, math_descent) = chars[start..end].iter().filter_map(|c| c.lift).fold((0.0f32, 0.0f32), |m, v| (m.0.max(v.0), m.1.max(v.1)));
            // A line of nothing but a formula is as high as the formula (PowerPoint's own); with other text the baseline is
            // the text's when that is lower.
            let only_math = chars[start..end].iter().all(|c| c.lift.is_some());
            let (height, baseline) = if math_ascent + math_descent > 0.0 {
                let base = if only_math { math_ascent } else { baseline.max(math_ascent) };
                (height.max(base + math_descent), base)
            } else {
                (height, baseline)
            };
            Line { start, end, width, height, baseline, natural, above: word_above.unwrap_or(single - natural), offset: lane.map_or(0.0, |l| l.offset), avail: lane.map(|l| l.room), drop: lane.map_or(0.0, |l| l.drop), jump: lane.map_or(0.0, |l| l.jump) }
        })
        .collect();
    Layout { width, chars, lines, maths }
}

/// Sets the ASCII digits among `chars` (one piece's) as PowerPoint sets them in East Asian vertical writing: each run of digits
/// is cut two by two, a pair of digits stands upright side by side and a last digit stands upright alone, each in a cell
/// of one em (`size`) along the column (found in PowerPoint: "26年" has 26 side by side, "2026年" has 20 and 26 one under the
/// other, "026" has 02 and 6, "5年" has the 5 upright; nothing in the file says so, the text is plain).
fn whole_width(chars: &[Char], piece: usize) -> f32 {
    chars.iter().filter(|c| c.piece == piece && c.tcy == Tcy::Whole).map(|c| c.raw).sum()
}

fn set_tcy(chars: &mut [Char], size: f32) {
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].c.is_ascii_digit() {
            i += 1;
            continue;
        }
        let run = chars[i..].iter().take_while(|c| c.c.is_ascii_digit()).count();
        // Digits in a stretch of Latin text ("ABC DEF 123") are part of it, turned with its letters: only a stretch of nothing but digits
        // (and the spaces and signs of numbers) between East Asian characters is set upright in cells (PowerPoint, eaVert, 16 shapes of
        // the long text of test/editing/pptx-text-turn-matrix2.pptx: "ABC DEF 123。" is one line of turned Latin text).
        let mut lo = i;
        while lo > 0 && chars[lo - 1].c.is_ascii() {
            lo -= 1;
        }
        let mut hi = i + run;
        while hi < chars.len() && chars[hi].c.is_ascii() {
            hi += 1;
        }
        if chars[lo..hi].iter().any(|c| c.c.is_ascii_alphabetic()) {
            i += run;
            continue;
        }
        let mut k = 0;
        while k < run {
            if k + 1 < run {
                // (The cell is shared out by the digits' widths, for the caret.)
                let (a, b) = (chars[i + k].raw, chars[i + k + 1].raw);
                let first = if a + b > 0.0 { size * a / (a + b) } else { size / 2.0 };
                chars[i + k].tcy = Tcy::First;
                chars[i + k].advance = first;
                chars[i + k + 1].tcy = Tcy::Second;
                chars[i + k + 1].advance = size - first;
                k += 2;
            } else {
                chars[i + k].tcy = Tcy::Alone;
                chars[i + k].advance = size;
                k += 1;
            }
        }
        i += run;
    }
}

/// The height of the paragraph's `lines`: the last paragraph of a text
/// ends at its last line's font's descent below the baseline.
fn text_height(paragraph: &RichParagraph, lines: &[Line]) -> f32 {
    let mut height: f32 = lines.iter().map(|l| l.height + l.drop).sum();
    if let (true, Some(last)) = (paragraph.last, lines.last()) {
        height += last.baseline + last.natural - last.height;
    }
    height
}

/// `y` (pixels) on the nearest whole point, `px_per_point` pixels a point
/// (as it is when that is 0).
fn snap(y: f32, px_per_point: f32) -> f32 {
    if px_per_point > 0.0 { (y / px_per_point).round() * px_per_point } else { y }
}

/// Next tab stop position (in pixels from the text body's left inset) strictly after `x`.
fn next_tab_stop(x: f32, tabs: &[f32], default_tab: f32) -> Option<f32> {
    if let Some(&stop) = tabs.iter().find(|&&pos| pos > x + 1e-3) {
        return Some(stop);
    }
    if default_tab > 0.0 {
        let k = ((x + 1e-3) / default_tab).floor() + 1.0;
        return Some((k * default_tab).max(x));
    }
    None
}

/// The tab stop after `x` on a paragraph's first line: a hanging indent (the first line starts left of `margin_left`) makes the margin a
/// tab stop, so a tab at the start of the first line goes to the margin (PowerPoint's PDF of 058.ppt, 17th slide: "<tab>(注)…" under a
/// "※１ …" paragraph with a hanging indent starts at the margin, not at the next default stop).
fn first_line_tab_stop(x: f32, margin_left: f32, first_line: f32, enabled: bool, tabs: &[f32], default_tab: f32) -> Option<f32> {
    let stop = next_tab_stop(x, tabs, default_tab);
    if enabled && first_line < 0.0 && margin_left > x + 1e-3 {
        return Some(stop.map_or(margin_left, |s| s.min(margin_left)));
    }
    stop
}

/// Ranges of `chars` that make up each line within `width` (and `slack`
/// over it), the first line starting `first_line` in.
#[cfg(test)]
fn break_lines(
    chars: &mut [Char],
    width: Option<f32>,
    first_line: f32,
    margin_left: f32,
    tabs: &[f32],
    default_tab: f32,
    slack: f32,
    rules: Breaks,
) -> Vec<(usize, usize)> {
    break_lines_in(chars, width, first_line, margin_left, tabs, default_tab, slack, rules, None).0
}

/// `break_lines`, with the lines going among obstacles when `lane` is given: it says where a line whose top is at `y` below the
/// paragraph's top goes (the lines are `est_height` high for that, the real heights not being known before they are broken).
/// The lanes of the lines come with them.
fn break_lines_in(
    chars: &mut [Char],
    width: Option<f32>,
    first_line: f32,
    margin_left: f32,
    tabs: &[f32],
    default_tab: f32,
    slack: f32,
    rules: Breaks,
    lane: Option<(&dyn Fn(f32) -> Lane, f32)>,
) -> (Vec<(usize, usize)>, Vec<Lane>) {
    if chars.is_empty() {
        let lanes = width.zip(lane).map(|(_, (f, _))| f(0.0)).into_iter().collect();
        return (vec![(0, 0)], lanes);
    }
    if width.is_none() {
        let mut used = 0.0;
        for c in chars.iter_mut() {
            if c.c == '\t' {
                let abs_x = margin_left + first_line + used;
                if let Some(stop) = first_line_tab_stop(abs_x, margin_left, first_line, rules.hang_tab, tabs, default_tab) {
                    c.advance = (stop - abs_x).max(0.0);
                }
            }
            used += c.advance;
        }
        return (vec![(0, chars.len())], Vec::new());
    }
    let Some(width) = width else { return (vec![(0, chars.len())], Vec::new()) };
    let full = width;
    let mut lanes: Vec<Lane> = Vec::new();
    let mut here = lane.map(|(f, _)| f(0.0));
    let mut line_y = 0.0f32;
    if let Some(l) = here {
        lanes.push(l);
    }
    let mut lines = Vec::new();
    let mut start = 0;
    let mut used = 0.0;
    // The last place a line may end before the current character.
    let mut last_break = None;
    let mut i = 0;
    while i < chars.len() {
        if chars[i].c == '\t' {
            let line_offset = if lines.is_empty() { first_line } else { 0.0 };
            let abs_x = margin_left + line_offset + used;
            let stop = if lines.is_empty() { first_line_tab_stop(abs_x, margin_left, first_line, rules.hang_tab, tabs, default_tab) } else { next_tab_stop(abs_x, tabs, default_tab) };
            if let Some(stop) = stop {
                chars[i].advance = (stop - abs_x).max(0.0);
            }
        }
        let c = chars[i];
        if i > start && may_break_between(chars, i, rules) {
            last_break = Some(i);
        }
        // Spaces, and with `hangingPunct` the commas and full stops, hang past the edge: one of them, after characters that fit (PowerPoint's
        // PDFs of `kinsoku-*-hang1-probe.pptx`: a second 。 of 。。 takes the character before them to the next line, as without `hangingPunct`).
        let width = here.map_or(full, |l| l.room);
        let room = if lines.is_empty() { width - first_line } else { width };
        // Only where the line may end after it (or after the spaces that follow it): the full stop inside "figshare.com" does not hang, the word
        // breaks before it (PowerPoint's PDF of corpus 152); "words, and" hangs its comma (`kinsoku-*-hang1-probe.pptx`).
        let ends_here = chars.get(i + 1).is_none_or(|n| n.c.is_whitespace() || may_break_between(chars, i + 1, rules));
        // The Latin comma and full stop hang only in a run of an East Asian language (PowerPoint's PDFs: "words," of `kinsoku-*-hang1-probe.pptx`,
        // lang ja-JP, hangs; "range," of corpus 139, English, goes down with its word).
        // Hanging punctuation is, like the kinsoku lists, for a run of an East Asian language: in en-US or with no lang a 。 that does not fit goes
        // down (PowerPoint's PDF of test/editing/pptx-text-turn-matrix4.pptx, slide 4).
        let hang = rules.hang && hangs_char(c.c, c.east_asian, i.checked_sub(1).map(|p| chars[p].c)) && ends_here && used <= room + slack;
        // A tab that does not fit does not hang past the edge as a space does: it starts the next line, where it goes to that line's first tab stop
        // and the spaces after it follow (PowerPoint's PDF of 079.ppt, slide 13: "…その時期<tab>    に取組め…", the second line begins in from the margin).
        let tab_wraps = c.c == '\t';
        if (!c.c.is_whitespace() || tab_wraps) && !hang && used + c.advance > room + slack && i > start {
            let end = if tab_wraps {
                i
            } else {
                // No place to break: the line is cut at the character that does not fit, but not inside a cluster (K0121 E03): before it, or after it when it is the line's only one.
                last_break.filter(|&b| b > start).unwrap_or_else(|| cluster_safe_cut(&chars.iter().map(|c| c.c).collect::<Vec<_>>(), start, i))
            };
            lines.push((start, end));
            if let (Some((f, est_height)), Some(l)) = (lane, here) {
                line_y += l.drop + l.jump + est_height;
                let next = f(line_y);
                lanes.push(next);
                here = Some(next);
            }
            start = end;
            used = 0.0;
            i = i.max(end);
            for k in start..i {
                if chars[k].c == '\t' {
                    let abs_x = margin_left + used;
                    if let Some(stop) = next_tab_stop(abs_x, tabs, default_tab) {
                        chars[k].advance = (stop - abs_x).max(0.0);
                    }
                }
                used += chars[k].advance;
            }
            last_break = None;
            continue;
        }
        used += c.advance;
        i += 1;
    }
    lines.push((start, chars.len()));
    (lines, lanes)
}

/// Where a line that starts at `start` and has no place to break is cut when `plain[i]` does not fit (`plain` the line's characters): at `i`, moved back to the beginning of its cluster, or
/// past the cluster when that is `start` (a cluster wider than the line stands alone on it). K0121 E03.
pub fn cluster_safe_cut(plain: &[char], start: usize, i: usize) -> usize {
    let (first, end) = cluster_bounds(plain, i);
    if first > start {
        first
    } else if first == start {
        end
    } else {
        i
    }
}

/// Whether a line may break between `chars[at - 1]` and `chars[at]` in PowerPoint's text: the rule of `may_break`, and a run of
/// ideographic spaces is not parted from the character after it when a line may not start with that character ("(　　　)": the
/// brackets and the spaces go to the next line together, and a line does not start with the spaces and a lone ")": PowerPoint's PDF of
/// corpus pptx-C011-b1).
fn may_break_between(chars: &[Char], at: usize, rules: Breaks) -> bool {
    let left = chars[at - 1].c;
    let right = chars[at].c;
    let hangul = |c| matches!(c, '\u{1100}'..='\u{11ff}' | '\u{3130}'..='\u{318f}' | '\u{ac00}'..='\u{d7ff}');
    if rules.keep_hangul_words && left.is_alphanumeric() && right.is_alphanumeric() && (hangul(left) || hangul(right)) {
        return false;
    }
    // The line-start and line-end lists (禁則, `p:kinsoku` of a language) apply to the text of a Japanese, Chinese or Korean run (`a:rPr@lang`): a
    // line may start with 。 in a run of lang en-US or with none (PowerPoint's PDF of test/editing/pptx-text-turn-matrix4.pptx: the same sentence in
    // ja-JP breaks before the word the 。 follows, in en-US and without lang it breaks before the 。).
    if splits_flag(chars[..at].iter().map(|c| c.c), right) {
        return false;
    }
    let kinsoku = kinsoku_of(chars[at].east_asian);
    if !may_break(left, right, kinsoku, rules.latin) {
        return false;
    }
    if chars[at].c == '\u{3000}'
        && let Some(next) = chars[at..].iter().map(|c| c.c).find(|&c| c != '\u{3000}')
    {
        return !Kinsoku::POWERPOINT.no_start.contains(next);
    }
    true
}

/// How a paragraph's lines break: whether punctuation hangs (`hangingPunct`) and where Latin text breaks (`latinLnBrk`).
#[derive(Clone, Copy, Debug)]
pub struct Breaks {
    pub hang: bool,
    pub latin: LatinBreaks,
    pub keep_hangul_words: bool,
    /// The hanging indent's margin is a tab stop on the first line (PowerPoint's lines; TODO: Word's lines too, where the hanging indent's position
    /// is an implicit tab stop, once the docx corpus is measured with it).
    pub(crate) hang_tab: bool,
}

impl Default for Breaks {
    fn default() -> Self {
        Breaks { hang: true, latin: LatinBreaks::default(), hang_tab: false, keep_hangul_words: false }
    }
}

/// Punctuation that may hang past the end of a line (`hangingPunct`): the Japanese and the Latin commas and full stops (PowerPoint's PDFs of
/// `kinsoku-*-hang1-probe.pptx`; not the closing brackets, nor ｡ ､).
fn hangs_in(language: ibis_doc_model::EastAsianLang) -> bool {
    use ibis_doc_model::EastAsianLang::*;
    // PowerPoint 365 (test/editing/pptx-text-turn-matrix5.pptx, slides 2 and 3): the 。 hangs past the edge in zh-CN and zh-TW text; in ja-JP the 。
    // before a ー goes down with its character (ー may not start a line, so a 。 hung before it would leave ー there); ko-KR and the rest do not
    // hang it (the 。 and the . , start the line). Not measured: ja-JP with a 。 followed by a character that may start a line (the older
    // `kinsoku-*-hang1-probe.pptx` PDFs, ja-JP, show the hanging of ja-JP text).
    matches!(language, Japanese | Chinese)
}

/// The lists of characters a line may not start or end with in a run of `language`: PowerPoint's (Japanese) lists for Japanese, those without ー for
/// Chinese, none for Korean and the others (a line may start with 。, 「.」 and 「,」 there; PowerPoint 365, matrix 5, slides 1 to 3).
fn kinsoku_of(language: ibis_doc_model::EastAsianLang) -> Option<Kinsoku<'static>> {
    use ibis_doc_model::EastAsianLang::*;
    match language {
        Japanese => Some(Kinsoku::POWERPOINT),
        Chinese => Some(Kinsoku::POWERPOINT_CHINESE),
        Korean | Other => None,
    }
}

fn hangs(c: char) -> bool {
    matches!(c, '、' | '。' | '，' | '．' | ',' | '.')
}

/// Whether `c` hangs past the end of a line in a run of `language`, `before` being the character in front of it. PowerPoint's PDFs of a justified Latin line one
/// punctuation mark too long (30 pt Calibri, altLang set): zh-CN and ko-KR let `: ; ! ? )` and the comma and full stop hang (the line stays one line, the mark past
/// the edge), ja-JP only the comma and full stop, en-US none (the last word goes down); `-` hangs in none. A ko-KR run with a Latin "." or "," after kana does not hang
/// it: the mark starts the next line (matrix 5, `tasks/doc/m64-text-turn-matrix.md`: 141 pt gives あ…こ／.あ), so in ko-KR the Latin marks hang only after a character
/// that is not East Asian (the two measurements together; zh-CN with a Latin mark after kana is not measured and keeps hanging).
fn hangs_char(c: char, language: ibis_doc_model::EastAsianLang, before: Option<char>) -> bool {
    use ibis_doc_model::EastAsianLang::*;
    match language {
        Japanese | Chinese if hangs(c) => hangs_in(language),
        Korean if before.is_some_and(is_cjk) => false,
        Chinese | Korean => matches!(c, ',' | '.' | ':' | ';' | '!' | '?' | ')'),
        _ => false,
    }
}

pub fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x2460..=0x24ff | 0x25a0..=0x25ff | 0x2e80..=0x9fff | 0xf900..=0xfaff | 0xfe30..=0xfe4f | 0xff00..=0xffef | 0x20000..=0x3ffff)
}

pub use ibis_doc_model::cluster::{is_cluster_extender, one_cluster};

/// Whether `c` is a character of Hangul's jamo or a syllable, which join by their own rules (L V T, LV T).
fn is_hangul(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x11FF | 0xA960..=0xA97F | 0xD7B0..=0xD7FF | 0xAC00..=0xD7A3)
}

/// Whether `c` is a pictograph (UAX #29's Extended_Pictographic): what a joiner joins to the character before it.
fn is_pictograph(c: char) -> bool {
    ibis_tls::thread_local! {
        static PICTOGRAPHS: RefCell<std::collections::HashMap<char, bool>> = RefCell::new(std::collections::HashMap::new());
    }
    PICTOGRAPHS.with(|cache| {
        *cache.borrow_mut().entry(c).or_insert_with(|| {
            use unicode_segmentation::UnicodeSegmentation;
            let s: String = ['\u{1F468}', '\u{200D}', c].iter().collect();
            s.graphemes(true).count() == 1
        })
    })
}

/// Whether `c` is a control (UAX #29's Control, CR and LF): nothing joins to it and it joins to nothing, but CR LF.
fn is_control(c: char) -> bool {
    !is_cluster_extender(c) && c != '\u{200D}' && !one_cluster(c, '\u{301}')
}

/// Whether `c` is a combining mark of the Latin range (U+0300..036F) that ＭＳ 明朝 and ＭＳ ゴシック have a glyph of, an ordinary 0.5 em one (the half of
/// `ms_fixed_advance.tsv`): Word sets such a mark in its own cell instead of joining it to the character before.
pub fn is_font_spaced_mark(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F) && crate::font_metrics::ms_fixed_advance_em(c) == Some(0.5)
}

/// Whether the last character of `cluster` (a base and the marks after it) composes with what is before it under Unicode's NFC (e + U+0301 is é, は + U+309A is ぱ):
/// Word draws such a pair as the one composed character, which takes no more room than its base. A mark that composes with nothing (the one after έ, after another
/// mark, after a symbol) is a character of its own, set in the typeface's own advance (#M125; `combining-chars.docx`).
pub fn mark_composes(cluster: &[char]) -> bool {
    let nfc = icu_normalizer::ComposingNormalizerBorrowed::new_nfc();
    let count = |chars: &[char]| nfc.normalize(&chars.iter().collect::<String>()).chars().count();
    cluster.len() >= 2 && count(&cluster[..cluster.len() - 1]) == count(cluster)
}

/// Whether the mark `c` at the start of an item is drawn alone (the item has no character before it): a mark that stands in a cell of its own, or one
/// whose base is in another item (a vertical line's characters are an item each; a base in another run).
pub fn mark_stands_alone(prev: Option<char>, c: char) -> bool {
    prev.is_none() && matches!(c as u32, 0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0x302A..=0x302F | 0x3099..=0x309A | 0xFE20..=0xFE2F)
}

/// Whether `c` (after `prev` in a text drawn one cluster at a time; `None` at its start) is not drawn by itself: it is a part of the glyph before it.
pub fn drawn_with_previous(prev: Option<char>, c: char) -> bool {
    joins_previous(prev, c) && !mark_stands_alone(prev, c)
}

/// Whether `c` is a variation selector: U+FE00..FE0F, or an ideographic one (U+E0100..E01EF) that makes an IVS with a kanji. The caret and Backspace
/// take the base character and the selector as one character (Word does the same with an IVS).
pub fn is_variation_selector(c: char) -> bool {
    matches!(c as u32, 0xFE00..=0xFE0F | 0xE0100..=0xE01EF)
}

/// Whether PowerPoint's Find takes `a` of the text for `b` of the searched string (K0121 C02, measured with 365: `pptx_find_truth_win.ps1`): the same character, or two variation
/// selectors of any kind (an IVS finds another IVS of the kanji, a text selector finds an emoji selector). Word's and Excel's Find compare code points.
pub fn find_chars_match_pptx(a: char, b: char) -> bool {
    a == b || (is_variation_selector(a) && is_variation_selector(b))
}

/// Whether a line break between `before` (the characters of the line's text before the break, nearest last) and `after` would split a flag: `after` is a regional indicator
/// and an odd number of them come right before it (they pair two by two, `cluster_bounds`). `line_break::may_break` knows one pair of characters; the layouts ask this too.
pub fn splits_flag(before: impl DoubleEndedIterator<Item = char>, after: char) -> bool {
    is_regional_indicator(after) && before.rev().take_while(|&c| is_regional_indicator(c)).count() % 2 == 1
}

/// The caret position after the character cluster that holds `chars[i]` (the base character with its variation selectors, joiners, skin tone, combining marks; a flag; a keycap;
/// a sequence of emoji joined): the step of the caret, Backspace and Delete in every editor (K0121: one part for all of them, the layout and the drawing use `cluster_bounds` too).
/// `chars.len()` stays put.
pub fn next_cluster_boundary(chars: &[char], i: usize) -> usize {
    if i >= chars.len() {
        return chars.len();
    }
    cluster_bounds(chars, i).1
}

/// The caret position before the character cluster that ends at `i` of `chars` (or holds `chars[i - 1]`). 0 stays put.
pub fn prev_cluster_boundary(chars: &[char], i: usize) -> usize {
    let i = i.min(chars.len());
    if i == 0 {
        return 0;
    }
    cluster_bounds(chars, i - 1).0
}

/// Where Backspace from `i` of `chars` cuts: the start of the cluster before `i`, except what Word's Backspace leaves behind (measured on Word 365, K0121 B06,
/// `scripts/corpus/word_cluster_truth_win.ps1`): a flag loses its last regional indicator only, a base with combining marks (e + U+0301, か + U+3099) loses its last mark only.
/// Every other cluster (an IVS, a skin tone, a ZWJ sequence, a keycap, a variation selector) goes whole. Delete and the caret take the whole cluster (`next_cluster_boundary`).
pub fn backspace_boundary(chars: &[char], i: usize) -> usize {
    let i = i.min(chars.len());
    let start = prev_cluster_boundary(chars, i);
    if i - start >= 2 {
        let last = chars[i - 1];
        let is_mark = is_cluster_extender(last) && !is_variation_selector(last) && !matches!(last as u32, 0x200D | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F | 0x20E3);
        let is_flag = matches!(chars[start] as u32, 0x1F1E6..=0x1F1FF);
        if is_mark || is_flag {
            return i - 1;
        }
    }
    start
}

/// `i` moved back to the start of the cluster it is inside (an `i` at a cluster boundary, 0 and the end stay): the start of a range an IME or the system gives, which must not cut a cluster.
pub fn snap_back_to_cluster(chars: &[char], i: usize) -> usize {
    if i == 0 || i >= chars.len() {
        return i.min(chars.len());
    }
    cluster_bounds(chars, i).0
}

/// `i` moved on to the end of the cluster it is inside (a boundary stays): the end of a range.
pub fn snap_on_to_cluster(chars: &[char], i: usize) -> usize {
    if i == 0 || i >= chars.len() {
        return i.min(chars.len());
    }
    let (start, end) = cluster_bounds(chars, i);
    if start < i { end } else { i }
}

/// Whether `c` (after `prev`) is a part of the character cluster `prev` is in (UAX #29's rules for pairs: an Extend or a SpacingMark after anything but a control, CR LF, the Hangul
/// jamo, a pictograph after a joiner; a joiner's pictograph joins whatever the character before the joiner was, a difference from UAX #29's GB11 that costs nothing here).
pub fn joins_previous(prev: Option<char>, c: char) -> bool {
    let Some(p) = prev else { return is_cluster_extender(c) };
    if (p as u32) < 0x300 && (c as u32) < 0x300 {
        return p == '\r' && c == '\n';
    }
    if is_cluster_extender(c) {
        return !is_control(p);
    }
    if p == '\u{200D}' {
        return is_pictograph(c);
    }
    (is_hangul(p) || is_hangul(c)) && one_cluster(p, c)
}

/// Whether `c` is drawn on or in the glyph of `before`, whatever run it is in: a mark, a selector or a joiner, or the picture a joiner puts to another (not the jamo of a Hangul syllable, which
/// are letters of their own).
pub fn is_drawn_on(before: char, c: char) -> bool {
    (before == '\u{200D}' || is_cluster_extender(c)) && joins_previous(Some(before), c)
}

/// A regional indicator (U+1F1E6..1F1FF): two of them, one after the other, are a flag (🇯🇵), one cluster.
fn is_regional_indicator(c: char) -> bool {
    matches!(c as u32, 0x1F1E6..=0x1F1FF)
}

/// The start and the end (exclusive) of the cluster that holds `chars[at]`.
pub fn cluster_bounds(chars: &[char], at: usize) -> (usize, usize) {
    let mut start = at;
    while start > 0 && joins_previous(Some(chars[start - 1]), chars[start]) {
        start -= 1;
    }
    // A run of regional indicators is flags two by two: the cluster begins at the first of its pair.
    if is_regional_indicator(chars[start]) {
        let mut run = start;
        while run > 0 && is_regional_indicator(chars[run - 1]) {
            run -= 1;
        }
        start = run + (start - run) / 2 * 2;
    }
    let mut end = start + 1;
    let mut flag_open = is_regional_indicator(chars[start]);
    while end < chars.len() && (joins_previous(Some(chars[end - 1]), chars[end]) || (flag_open && is_regional_indicator(chars[end]))) {
        flag_open = false;
        end += 1;
    }
    (start, end)
}

/// The end (byte offset, exclusive) of the cluster that starts at byte `start` of `text`.
pub fn cluster_end(text: &str, start: usize) -> usize {
    let mut prev: Option<char> = None;
    let mut flag_open = false;
    for (i, c) in text[start..].char_indices() {
        if i > 0 && !(joins_previous(prev, c) || (flag_open && is_regional_indicator(c))) {
            return start + i;
        }
        if i == 0 {
            flag_open = is_regional_indicator(c);
        } else {
            flag_open = false;
        }
        prev = Some(c);
    }
    text.len()
}

/// Whether the cluster is an emoji: it has the emoji presentation selector (U+FE0F) or a joiner, or a character of the
/// pictograph blocks (U+1F300..1FAFF), or one Unicode draws as an emoji by default outside them.
pub fn is_emoji_cluster(cluster: &[char]) -> bool {
    // The text presentation selector (U+FE0E) keeps a character an emoji by default (⌛ ♈) a plain glyph.
    !cluster.contains(&'\u{fe0e}') && cluster.iter().any(|&c| matches!(c as u32, 0xFE0F | 0x200D | 0x1F300..=0x1FAFF) || emoji_presentation(c))
}

/// Whether the cluster is a character that is an emoji by default (`Emoji_Presentation`) with the text presentation selector (U+FE0E): the request for its plain glyph.
pub fn asks_text_presentation(cluster: &[char]) -> bool {
    cluster.contains(&'\u{fe0e}') && cluster.first().is_some_and(|&c| matches!(c as u32, 0x1F300..=0x1FAFF) || emoji_presentation(c))
}

/// The characters below U+1F300 whose `Emoji_Presentation` is `Yes` (Unicode's emoji-data.txt): drawn as an emoji without
/// the selector (✨ ⌛ ⚽ ⭐ ❌ …), so the emoji typeface draws them as it draws the pictographs.
fn emoji_presentation(c: char) -> bool {
    matches!(c as u32,
        0x231A..=0x231B | 0x23E9..=0x23EC | 0x23F0 | 0x23F3 | 0x25FD..=0x25FE | 0x2614..=0x2615 | 0x2648..=0x2653 | 0x267F
        | 0x2693 | 0x26A1 | 0x26AA..=0x26AB | 0x26BD..=0x26BE | 0x26C4..=0x26C5 | 0x26CE | 0x26D4 | 0x26EA | 0x26F2..=0x26F3
        | 0x26F5 | 0x26FA | 0x26FD | 0x2705 | 0x270A..=0x270B | 0x2728 | 0x274C | 0x274E | 0x2753..=0x2755 | 0x2757
        | 0x2795..=0x2797 | 0x27B0 | 0x27BF | 0x2B1B..=0x2B1C | 0x2B50 | 0x2B55 | 0x1F004 | 0x1F0CF | 0x1F18E
        | 0x1F191..=0x1F19A | 0x1F1E6..=0x1F1FF | 0x1F201 | 0x1F21A | 0x1F22F | 0x1F232..=0x1F236 | 0x1F238..=0x1F23A
        | 0x1F250..=0x1F251)
}

/// The colour emoji typeface of the OS: what Word draws emoji with (Segoe UI Emoji on Windows; Apple Color Emoji on a Mac).
pub(crate) fn emoji_family() -> &'static str {
    emoji_family_of(std::env::consts::OS)
}

/// The colour emoji typeface of the OS named `os` (`std::env::consts::OS`). iOS has Apple Color Emoji too (K0066: it was the Noto name, which no iPhone has, so no emoji
/// was drawn there).
pub fn emoji_family_of(os: &str) -> &'static str {
    match os {
        "macos" | "ios" => "Apple Color Emoji",
        "windows" => "Segoe UI Emoji",
        // Linux, Android (the Noto Color Emoji of the system).
        _ => "Noto Color Emoji",
    }
}

/// The typeface an emoji cluster is drawn in on the OS `os` when the colour emoji typeface may be missing (K0066 E9): `installed` says whether a typeface is on this machine, `has_glyph` whether it
/// has the character (true when not known). The colour emoji typeface when it is there; else the monochrome emoji or symbol typeface of the OS that has the cluster's characters, so that a
/// missing colour typeface gives a plain glyph and not a box; when none is there, the colour one as before (the system's own fallback finds what it can).
pub fn emoji_family_with(os: &str, cluster: &[char], installed: &dyn Fn(&str) -> bool, has_glyph: &dyn Fn(&str, char) -> bool) -> &'static str {
    let chain = emoji_family_chain(os);
    // The characters that need a glyph of their own: not the selectors, the joiner, the skin tones and the keycap (a plain typeface draws those parts as they are, or not at all).
    let needed: Vec<char> = cluster.iter().copied().filter(|&c| !matches!(c as u32, 0xFE0E | 0xFE0F | 0x200D | 0x20E3 | 0x1F3FB..=0x1F3FF)).collect();
    chain
        .iter()
        .copied()
        .find(|family| installed(family) && needed.iter().all(|&c| has_glyph(family, c)))
        // Nothing has it: the first that is there (the system's fallback does what it can), else the colour typeface as before.
        .or_else(|| chain.iter().copied().find(|family| installed(family)))
        .unwrap_or(chain[0])
}

/// The typefaces an emoji may be drawn in on `os`, the best first: the colour emoji typeface (`emoji_family_of`), then the monochrome emoji and symbol typefaces of the OS (their glyphs are
/// plain, in the text's colour: Unicode's emoji drawn as text), which a machine may have when it has not the colour one (Windows N editions, a minimal Linux, an old Android).
pub fn emoji_family_chain(os: &str) -> &'static [&'static str] {
    match os {
        "macos" | "ios" => &["Apple Color Emoji", "Apple Symbols"],
        "windows" => &["Segoe UI Emoji", "Segoe UI Symbol"],
        "linux" => &["Noto Color Emoji", "Twemoji Mozilla", "Noto Emoji", "Symbola", "Noto Sans Symbols2", "DejaVu Sans"],
        "android" => &["Noto Color Emoji", "Noto Emoji", "Noto Sans Symbols"],
        // The browser (and any other): its own colour emoji typefaces, then a plain one.
        _ => &["Noto Color Emoji", "Apple Color Emoji", "Segoe UI Emoji", "Noto Emoji", "Segoe UI Symbol", "Apple Symbols"],
    }
}

/// `font` in the colour emoji typeface.
pub fn emoji_font(font: &Font) -> Font {
    let mut f = font.clone();
    f.family = emoji_family().into();
    f
}

/// The deviation of PowerPoint's text shadow blur per unit of `blurRad`. Measured on the shadow bitmaps of PowerPoint
/// 16.0.20527.20088's PDFs (`a:rPr/a:effectLst/a:outerShdw`, black 43%, 54pt text): PowerPoint draws the shadow at a resolution
/// (200 dpi for blurRad 1.5pt and 3pt, 100 dpi for 6pt, 50 dpi for 12pt, 28.7 dpi for 24pt) that keeps the blur radius at 8.3 to
/// 9.5 bitmap pixels, and the blur is about 2.2 to 2.5 pixels' deviation (0.264 of the radius in every case). Fitted
/// (the deviation of an extra Gaussian that turns the 1.5pt shadow's mask into the 6pt and 24pt masks, pixel footprint included;
/// and the edge of the 3pt mask, and of the 12pt mask from the 3pt mask): 0.79pt for 3pt, 3.2pt for 12pt, 1.58pt for 6pt,
/// 6.45pt for 24pt, that is 0.263, 0.266, 0.263 and 0.269 of blurRad.
const TEXT_SHADOW_SIGMA_PER_BLUR: f32 = 0.265;

/// The offsets (pixels) at which a text shadow of blur radius `blur` is drawn: one at (0, 0) when the blur is under a
/// pixel, else 3 rings of 8 points whose radii cut the Gaussian of deviation `TEXT_SHADOW_SIGMA_PER_BLUR * blur` into 3 parts of equal
/// probability (the radius of the middle of each part: `sigma * sqrt(-2 ln(1 - p))` at p = 1/6, 1/2, 5/6), the rings turned
/// by a third of the angle between points so that the points do not line up, and the radii scaled so that the offsets' variance is sigma^2 in each direction.
pub(crate) fn text_shadow_offsets(blur: f32) -> Vec<(f32, f32)> {
    if blur < 1.0 {
        return vec![(0.0, 0.0)];
    }
    let sigma = blur * TEXT_SHADOW_SIGMA_PER_BLUR;
    let mut offsets = Vec::with_capacity(24);
    let ps = [1.0f32 / 6.0, 0.5, 5.0 / 6.0];
    // The rings' mean square radius is made 2 * sigma^2 (the variance of the 2-D Gaussian), as the middles of the parts alone fall short of it.
    let mean_square = ps.iter().map(|p| -2.0 * (1.0 - p).ln()).sum::<f32>() / ps.len() as f32;
    let fit = (2.0 / mean_square).sqrt();
    for (ring, p) in ps.into_iter().enumerate() {
        let radius = sigma * fit * (-2.0 * (1.0 - p).ln()).sqrt();
        for k in 0..8 {
            let angle = (k as f32 + ring as f32 / 3.0) / 8.0 * std::f32::consts::TAU;
            let (s, c) = angle.sin_cos();
            offsets.push((c * radius, s * radius));
        }
    }
    offsets
}

#[cfg(test)]
mod tests {
    use super::glyph_shift;

    /// A line of a right to left cell, from the left: the parts in the order they are seen, the signs between them turned (Excel 365's PDFs of `readingOrder="2"`).
    #[test]
    fn a_right_to_left_line_begins_at_the_right() {
        let seen = |text: &str| super::parts_as_seen(&[text], true).into_iter().map(|p| (text[p.range].to_string(), p.text, p.turned)).collect::<Vec<_>>();
        let part = |text: &str, drawn: &str, turned| (text.to_string(), drawn.to_string(), turned);
        assert_eq!(seen("mm \u{5d5}\u{5e9}"), [part("\u{5d5}\u{5e9}", "\u{5d5}\u{5e9}", false), part(" ", " ", true), part("mm", "mm", false)]);
        assert_eq!(seen("ab ("), [part(" (", ") ", true), part("ab", "ab", false)]);
        // (A pair of brackets after a word takes its direction: UAX #9, rule N0.)
        assert_eq!(seen("ab (12)"), [part("ab (12)", "ab (12)", false)]);
        assert_eq!(seen("abc"), [part("abc", "abc", false)]);
    }

    /// Words cut from each other by a piece of a space (a substitute draws it in a size of its own) are seen in the order they have in one piece, whichever side the line begins at.
    #[test]
    fn the_pieces_of_a_line_are_put_in_order_as_one_text() {
        let seen = |pieces: &[&str], rtl: bool| super::parts_as_seen(pieces, rtl).into_iter().map(|p| p.text).collect::<String>();
        let cut: &[&[&str]] = &[
            &["\u{5d0}\u{5d1}", " ", "\u{5d2}\u{5d3}", " ", "\u{5d4}\u{5d5}"],
            &["abc ", "\u{5d0}\u{5d1}", " ", "\u{5d2}\u{5d3}", " def"],
            &["\u{5d0}\u{5d1}", " 12 ", "\u{5d2}\u{5d3}", " 34"],
            &["(", "\u{5d0}\u{5d1}", " (12) ", "\u{5d2}\u{5d3}", ")!"],
            &["\u{645}\u{631}", " 12-34 ", "\u{628}\u{643}"],
            &["\u{65e5}\u{672c}", " ", "\u{5d0}\u{5d1}", "\u{3000}", "\u{5d2}\u{5d3}"],
        ];
        for pieces in cut {
            for rtl in [false, true] {
                assert_eq!(seen(pieces, rtl), seen(&[&pieces.concat()], rtl), "{pieces:?} {rtl}");
            }
        }
        assert_eq!(seen(cut[0], false), "\u{5d4}\u{5d5} \u{5d2}\u{5d3} \u{5d0}\u{5d1}");
        // Text with nothing from right to left stays in the pieces it was cut in.
        assert_eq!(super::parts_as_seen(&["ab", " ", "\u{65e5}"], false).len(), 3);
    }

    /// A cell narrowed from a full em: an opening bracket goes the whole difference left, a closing bracket stays, kana and `・` go half;
    /// a cell not narrower is not moved. Two sizes and two cells (Meiryo UI's `ア` 209/256 and `・` 128/256 of 1 em; 76/256 of 2 em).
    #[test]
    fn glyphs_in_narrowed_cells_go_where_the_proportional_ink_is() {
        for em in [10.0f32, 24.0] {
            let cell = |w: f32| w / 256.0 * em;
            assert!((glyph_shift('ア', em, cell(209.0)) + 0.5 * (em - cell(209.0))).abs() < 1e-5);
            assert!((glyph_shift('ー', em, cell(209.0)) + 0.5 * (em - cell(209.0))).abs() < 1e-5);
            assert!((glyph_shift('・', em, cell(128.0)) + 0.5 * (em - cell(128.0))).abs() < 1e-5);
            assert!((glyph_shift('（', em, cell(76.0)) + (em - cell(76.0))).abs() < 1e-5);
            assert_eq!(glyph_shift('）', em, cell(76.0)), 0.0);
            assert_eq!(glyph_shift('ア', em, em), 0.0);
            assert_eq!(glyph_shift('ア', em, em * 1.2), 0.0);
        }
    }

    /// A stand-in's glyph is fitted to Meiryo UI's ink: squeezed by the ratio of the ink widths only when its own is wider, and its ink's
    /// middle goes to the middle of Meiryo UI's. `ン` (Meiryo UI's ink 119..1476 of 2048, the cell 1528) at two sizes with a stand-in whose
    /// ink is 0.14 to 0.91 em, and a narrower one.
    #[test]
    fn a_stand_ins_glyph_is_fitted_to_the_ink_of_the_typeface_it_stands_for() {
        let (own_left, own_right) = crate::font_metrics::meiryo_ui_kana_ink('ン').unwrap();
        assert!((own_left - 119.0 / 2048.0).abs() < 1e-6 && (own_right - 1476.0 / 2048.0).abs() < 1e-6);
        for em in [10.0f32, 24.0] {
            let (squeeze, origin) = super::kana_ink_fit(0.14 * em, 0.91 * em, own_left * em, own_right * em).unwrap();
            assert!((squeeze - (own_right - own_left) / 0.77).abs() < 1e-5, "{squeeze}");
            // the squeezed ink is as wide as Meiryo UI's and its middle is Meiryo UI's middle
            let (l, r) = (origin + 0.14 * em * squeeze, origin + 0.91 * em * squeeze);
            assert!((r - l - (own_right - own_left) * em).abs() < 1e-4);
            assert!(((l + r) / 2.0 - (own_left + own_right) / 2.0 * em).abs() < 1e-4);
            // a glyph whose ink is narrower than Meiryo UI's is not widened, only centred
            let (squeeze, origin) = super::kana_ink_fit(0.3 * em, 0.5 * em, own_left * em, own_right * em).unwrap();
            assert_eq!(squeeze, 1.0);
            assert!((origin + 0.4 * em - (own_left + own_right) / 2.0 * em).abs() < 1e-4);
        }
        assert!(super::kana_ink_fit(1.0, 1.0, 0.1, 0.8).is_none());
        assert!(crate::font_metrics::meiryo_ui_kana_ink('A').is_none());
        assert!(crate::font_metrics::meiryo_ui_kana_ink('\u{3040}').is_none());
    }

    use super::{Breaks, Char, CharPosition, LinePosition, ParagraphPositions, break_lines, text_shadow_offsets, TEXT_SHADOW_SIGMA_PER_BLUR};

    /// The shadow's blur is a Gaussian of deviation 0.265 blurRad (PowerPoint's PDFs of blurRad 3pt, 6pt, 12pt and 24pt): the offsets' variance in each direction, whatever the radius.
    #[test]
    fn text_shadow_offsets_have_the_deviation_of_the_blur_fraction() {
        for blur in [4.0f32, 8.3, 33.0] {
            let offsets = text_shadow_offsets(blur);
            let n = offsets.len() as f32;
            let var_x = offsets.iter().map(|o| o.0 * o.0).sum::<f32>() / n;
            let var_y = offsets.iter().map(|o| o.1 * o.1).sum::<f32>() / n;
            let sigma = blur * TEXT_SHADOW_SIGMA_PER_BLUR;
            assert!((var_x / (sigma * sigma) - 1.0).abs() < 0.08 && (var_y / (sigma * sigma) - 1.0).abs() < 0.08, "{blur}: {var_x} {var_y} against {}", sigma * sigma);
        }
        assert_eq!(text_shadow_offsets(0.5), vec![(0.0, 0.0)]);
    }

    /// "ab c" wrapped after "ab " (10 px a character), then "de".
    fn positions() -> ParagraphPositions {
        let chars = [(0.0, 0), (10.0, 0), (20.0, 0), (0.0, 1), (10.0, 1)]
            .map(|(x, line)| CharPosition { x, advance: 10.0, line, rtl: false, ink: None, blank: false })
            .to_vec();
        let lines = vec![
            LinePosition { start: 0, end: 3, x: 0.0, top: 0.0, baseline: 8.0, height: 12.0, column: 0, left: 0.0, right: 100.0 },
            LinePosition { start: 3, end: 5, x: 0.0, top: 12.0, baseline: 20.0, height: 12.0, column: 0, left: 0.0, right: 100.0 },
        ];
        ParagraphPositions { chars, lines, ..Default::default() }
    }

    #[test]
    fn turns_compose_and_invert() {
        use super::Turn;
        let close = |a: (f32, f32), b: (f32, f32)| assert!((a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3, "{a:?} {b:?}");
        // A quarter turn clockwise about (10, 10): right of it goes below.
        let q = Turn::about(10.0, 10.0, 90.0);
        close(q.apply(20.0, 10.0), (10.0, 20.0));
        close(q.invert(10.0, 20.0), (20.0, 10.0));
        // Half a turn about one point, then back about another: a move.
        let t = Turn::about(0.0, 0.0, 180.0).then(Turn::about(5.0, 0.0, 180.0));
        close(t.apply(1.0, 1.0), (11.0, 1.0));
        assert!(t.turns() && t.radians().abs() < 1e-3);
        assert!(!Turn::about(3.0, 4.0, 0.0).turns());
    }

    #[test]
    fn caret_positions() {
        let p = positions();
        assert_eq!(p.caret(0), (0.0, 0));
        assert_eq!(p.caret(3), (0.0, 1));
        assert_eq!(p.caret(5), (20.0, 1));
    }

    #[test]
    fn click_positions() {
        let p = positions();
        assert_eq!(p.index_at(4.0, 5.0), 0);
        assert_eq!(p.index_at(6.0, 5.0), 1);
        // Past a wrapped line's end: before its trailing space.
        assert_eq!(p.index_at(100.0, 5.0), 2);
        assert_eq!(p.index_at(100.0, 15.0), 5);
        assert_eq!(p.index_at(12.0, 100.0), 4);
    }

    /// K0129 T71: a line of three Hebrew letters is drawn from the right (the first at x 20), a caret before a letter is at its right edge, after the last at the left edge of the line's
    /// drawing, and a click in the left half of a letter puts the caret after it.
    #[test]
    fn a_right_to_left_line_has_its_caret_from_the_right() {
        let chars = [20.0, 10.0, 0.0].map(|x| CharPosition { x, advance: 10.0, line: 0, rtl: true, ink: None, blank: false }).to_vec();
        let lines = vec![LinePosition { start: 0, end: 3, x: 0.0, top: 0.0, baseline: 8.0, height: 12.0, column: 0, left: 0.0, right: 30.0 }];
        let p = ParagraphPositions { chars, lines, ..Default::default() };
        assert_eq!([0, 1, 2, 3].map(|i| p.caret(i).0), [30.0, 20.0, 10.0, 0.0]);
        assert_eq!(p.index_at(28.0, 5.0), 0, "the right half of the first letter");
        assert_eq!(p.index_at(22.0, 5.0), 1, "its left half");
        assert_eq!(p.index_at(-5.0, 5.0), 3, "left of the line: its end");
        assert_eq!(p.index_at(100.0, 5.0), 0, "right of the line: its start");
        // A Latin word in it (logical 0..2, left to right) at the left of a letter at the right: the word's letters go left to right.
        let mixed = [(0.0, false), (10.0, false), (20.0, true)].map(|(x, rtl)| CharPosition { x, advance: 10.0, line: 0, rtl, ink: None, blank: false }).to_vec();
        let q = ParagraphPositions { chars: mixed, lines: p.lines.clone(), ..Default::default() };
        assert_eq!([0, 1, 2].map(|i| q.caret(i).0), [0.0, 10.0, 30.0]);
        assert_eq!(q.index_at(4.0, 5.0), 0);
        assert_eq!(q.index_at(16.0, 5.0), 2, "the right half of the second Latin letter");
    }

    fn chars(text: &str, advance: f32) -> Vec<Char> {
        text.char_indices().map(|(i, c)| Char { piece: 0, start: i, end: i + c.len_utf8(), c, raw: advance, advance, shift: 0.0, squeeze: 1.0, lift: None, tcy: super::Tcy::No, east_asian: ibis_doc_model::EastAsianLang::Japanese }).collect()
    }

    /// PowerPoint's vertical text sets the digits two by two upright (found in PowerPoint: 26年 has 26 side by side, 2026年 has 20 and
    /// 26 one under the other, 026 has 02 and 6, 5年 has the 5 upright); a fullwidth digit and other characters are not set so.
    #[test]
    fn digits_of_vertical_text_are_set_two_by_two() {
        use super::{Tcy, set_tcy};
        let tcy = |text: &str| {
            let mut c = chars(text, 1.0);
            set_tcy(&mut c, 2.0);
            c.iter().map(|c| (c.tcy, c.advance)).collect::<Vec<_>>()
        };
        assert_eq!(tcy("26年"), vec![(Tcy::First, 1.0), (Tcy::Second, 1.0), (Tcy::No, 1.0)]);
        assert_eq!(tcy("2026年").iter().map(|t| t.0).collect::<Vec<_>>(), vec![Tcy::First, Tcy::Second, Tcy::First, Tcy::Second, Tcy::No]);
        assert_eq!(tcy("026").iter().map(|t| t.0).collect::<Vec<_>>(), vec![Tcy::First, Tcy::Second, Tcy::Alone]);
        assert_eq!(tcy("5年").iter().map(|t| t.0).collect::<Vec<_>>(), vec![Tcy::Alone, Tcy::No]);
        // A digit in a stretch of Latin text turns with its letters ("ABC DEF 123" of the long text of test/editing/pptx-text-turn-matrix2.pptx).
        assert_eq!(tcy("A1B２").iter().map(|t| t.0).collect::<Vec<_>>(), vec![Tcy::No, Tcy::No, Tcy::No, Tcy::No]);
        assert_eq!(tcy("設計 ABC 123。").iter().map(|t| t.0).collect::<Vec<_>>(), vec![Tcy::No; 11]);
    }

    /// PowerPoint 365's line breaking by language (test/editing/pptx-text-turn-matrix5.pptx, `tasks/doc/m64-text-turn-matrix.md` "#M70"): boxes of 10.07, 10.57 and
    /// 11.07 em (141, 148 and 155 pt of 14 pt text) holding the ten characters あいうえおかきくけこ and what follows. Each row is the lines of the 141 pt and 148 pt
    /// boxes together (they agree) and of the 155 pt one.
    #[test]
    fn line_breaks_follow_the_language_of_the_character_that_would_start_the_line() {
        use ibis_doc_model::EastAsianLang::{Chinese, Japanese, Korean, Other};
        let ja = "あいうえおかきくけこ";
        // (the runs: text and language, the lines at 141 and 148 pt, at 155 pt)
        let cases: Vec<(Vec<(String, ibis_doc_model::EastAsianLang)>, Vec<(usize, usize)>, Vec<(usize, usize)>, &str)> = vec![
            (vec![(format!("{ja}。ー"), Japanese)], vec![(0, 9), (9, 12)], vec![(0, 9), (9, 12)], "ja-JP: ー may not start a line, so 。 goes down with こ; no hanging"),
            (vec![(format!("{ja}。ー"), Other)], vec![(0, 10), (10, 12)], vec![(0, 11), (11, 12)], "en-US or no lang: no lists"),
            (vec![(format!("{ja}。ー"), Korean)], vec![(0, 10), (10, 12)], vec![(0, 11), (11, 12)], "ko-KR: no lists, no hanging"),
            (vec![(format!("{ja}.あ"), Korean)], vec![(0, 10), (10, 12)], vec![(0, 11), (11, 12)], "ko-KR ."),
            (vec![(format!("{ja},あ"), Korean)], vec![(0, 10), (10, 12)], vec![(0, 11), (11, 12)], "ko-KR ,"),
            (vec![(format!("{ja}。ー"), Chinese)], vec![(0, 11), (11, 12)], vec![(0, 11), (11, 12)], "zh: 。 hangs, ー may start a line"),
            (vec![(format!("{ja}，あ"), Chinese)], vec![(0, 11), (11, 12)], vec![(0, 11), (11, 12)], "zh-CN ，"),
            (vec![(format!("{ja}ーあ"), Japanese)], vec![(0, 9), (9, 12)], vec![(0, 11), (11, 12)], "ja-JP ー"),
            (vec![(format!("{ja}っあ"), Japanese)], vec![(0, 9), (9, 12)], vec![(0, 11), (11, 12)], "ja-JP っ"),
            (vec![(format!("{ja}）あ"), Japanese)], vec![(0, 9), (9, 12)], vec![(0, 11), (11, 12)], "ja-JP ）"),
            // Two runs in a paragraph: the language of the character that would start the line decides.
            (vec![(ja.to_string(), Japanese), ("。ー".to_string(), Other)], vec![(0, 10), (10, 12)], vec![(0, 11), (11, 12)], "ja run, then en-US from 。"),
            (vec![(ja.to_string(), Other), ("。ー".to_string(), Japanese)], vec![(0, 9), (9, 12)], vec![(0, 9), (9, 12)], "en-US run, then ja-JP from 。"),
            (vec![(ja[..27].to_string(), Japanese), ("こ。ー".to_string(), Other)], vec![(0, 10), (10, 12)], vec![(0, 11), (11, 12)], "ja run of 9, en-US run of こ。ー"),
            (vec![(ja[..27].to_string(), Other), ("こ。ー".to_string(), Japanese)], vec![(0, 9), (9, 12)], vec![(0, 9), (9, 12)], "en-US run of 9, ja-JP run of こ。ー"),
        ];
        for (runs, narrow, wide, what) in cases {
            for (room, want) in [(141.0 / 14.0, &narrow), (148.0 / 14.0, &narrow), (155.0 / 14.0, &wide)] {
                let mut c: Vec<Char> = Vec::new();
                for (text, language) in &runs {
                    let at = c.len();
                    let _ = at;
                    for (i, ch) in text.char_indices() {
                        c.push(Char { piece: 0, start: i, end: i + ch.len_utf8(), c: ch, raw: 1.0, advance: 1.0, shift: 0.0, squeeze: 1.0, lift: None, tcy: super::Tcy::No, east_asian: *language });
                    }
                }
                let lines = break_lines(&mut c, Some(room), 0.0, 0.0, &[], 0.0, 0.01, Breaks::default());
                assert_eq!(&lines, want, "{what} in {room:.2} em");
            }
        }
    }

    /// A Latin "." or "," hangs in ko-KR after Latin text (pptx 157's justified lines), not after kana (matrix 5).
    #[test]
    fn korean_latin_marks_hang_only_after_latin_text() {
        use ibis_doc_model::EastAsianLang::{Chinese, Korean, Other};
        assert!(super::hangs_char('.', Korean, Some('d')));
        assert!(super::hangs_char(',', Korean, Some('d')));
        assert!(!super::hangs_char('.', Korean, Some('こ')));
        assert!(!super::hangs_char(',', Korean, Some('こ')));
        assert!(super::hangs_char('.', Chinese, Some('こ')), "zh-CN after kana is not measured and keeps hanging");
        assert!(!super::hangs_char('.', Other, Some('d')));
    }

    /// K0121 E03: a line breaks between clusters only (an IVS, a combining mark, a ZWJ family, a flag), also where the word has no place to break and is cut at the edge; a cluster
    /// wider than the line stands on a line of its own.
    #[test]
    fn k0121_e03_a_line_never_breaks_inside_a_cluster() {
        let wrap = |text: &str, width: f32| break_lines(&mut chars(text, 1.0), Some(width), 0.0, 0.0, &[], 0.0, 0.01, Breaks::default());
        // A kanji and its IVS selector (index 1, 2) are not parted: the line breaks before the kanji.
        assert_eq!(wrap("あ葛\u{E0100}い", 2.0), [(0, 1), (1, 3), (3, 4)]);
        // A Latin word cut at the edge: not between e and its accent.
        assert_eq!(wrap("abcde\u{301}f", 5.0), [(0, 4), (4, 7)]);
        // A family wider than the line: alone on its line.
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}";
        assert_eq!(wrap(&format!("ab{family}cd"), 3.0), [(0, 2), (2, 9), (9, 11)]);
        // Two flags: a line may break between them, not between the indicators of one.
        let flags = "\u{1F1EF}\u{1F1F5}\u{1F1FA}\u{1F1F8}";
        assert_eq!(wrap(flags, 3.0), [(0, 2), (2, 4)]);
        // A skin tone and a keycap stay with their base.
        assert_eq!(wrap("あ\u{1F44D}\u{1F3FD}い", 2.0), [(0, 1), (1, 3), (3, 4)]);
        assert_eq!(wrap("あ1\u{FE0F}\u{20E3}い", 2.0), [(0, 1), (1, 4), (4, 5)]);
    }

    #[test]
    fn breaks_at_spaces() {
        let mut c = chars("ab cd ef", 1.0);
        // The space after "cd" hangs past the edge.
        assert_eq!(break_lines(&mut c, Some(5.0), 0.0, 0.0, &[], 0.0, 0.5, Breaks::default()), vec![(0, 6), (6, 8)]);
    }

    #[test]
    fn hangul_word_wrap_reflows_when_the_text_or_width_changes() {
        let rules = Breaks { keep_hangul_words: true, ..Breaks::default() };
        let wrap = |text, width| {
            break_lines(&mut chars(text, 1.0), Some(width), 0.0, 0.0, &[], 0.0, 0.01, rules)
        };
        assert_eq!(wrap("묶음 안 글상자 가나다", 5.0), [(0, 5), (5, 9), (9, 12)]);
        assert_eq!(wrap("묶음 안 글상자 가나다", 8.0), [(0, 9), (9, 12)]);
        assert_eq!(wrap("묶음 글상자 가나다", 6.0), [(0, 7), (7, 10)]);
        assert_eq!(wrap("대한민국", 3.0), [(0, 3), (3, 4)]);
    }

    #[test]
    fn breaks_between_japanese_characters_but_not_before_punctuation() {
        let mut c = chars("あいうーえお", 1.0);
        // "うー" stays together: the first line breaks before "う".
        assert_eq!(break_lines(&mut c, Some(3.0), 0.0, 0.0, &[], 0.0, 0.5, Breaks::default()), vec![(0, 2), (2, 5), (5, 6)]);
    }

    #[test]
    fn a_hanging_indent_gives_the_first_line_more_room() {
        let mut c = chars("abcdef", 1.0);
        assert_eq!(break_lines(&mut c, Some(4.0), -2.0, 0.0, &[], 0.0, 0.5, Breaks::default()), vec![(0, 6)]);
        assert_eq!(break_lines(&mut c, Some(4.0), 1.0, 0.0, &[], 0.0, 0.5, Breaks::default()), vec![(0, 3), (3, 6)]);
    }

    /// PowerPoint's PDFs of 講演者 (40 pt, HGPｺﾞｼｯｸE, ascent 0.8594 and descent 0.1406) with a Latin mark in Courier New (0.8325, 0.3003): the
    /// baseline is 8 px (at 58.3 px/em) higher at 100 % line spacing, 6 px at 90 %, 4 px at 80 % and the same at 125 %.
    #[test]
    fn a_marks_typeface_lifts_the_last_line_as_powerpoint_does() {
        use crate::font_metrics::{POWERPOINT_SINGLE, natural_below, powerpoint_below_baseline};
        let baseline = |m: f32, a: f32, d: f32| {
            let (single, height) = (POWERPOINT_SINGLE, m * POWERPOINT_SINGLE);
            height - powerpoint_below_baseline(height, single, natural_below(single, a, d))
        };
        let own = (0.8594, 0.1406);
        let marked = super::with_mark(own, (0.8325, 0.3003, 1.0), 1.0);
        for (m, lift_px) in [(1.0, 8.0), (0.9, 6.0), (0.8, 4.0), (1.25, 0.0)] {
            let lift = (baseline(m, own.0, own.1) - baseline(m, marked.0, marked.1)) * 58.3;
            assert!((lift - lift_px).abs() < 2.5, "at {m}: lifted {lift} px, PowerPoint {lift_px}");
        }
    }

    #[test]
    fn a_comma_hangs_past_the_end_of_a_line() {
        let mut c = chars("あいう、え", 1.0);
        assert_eq!(break_lines(&mut c, Some(3.0), 0.0, 0.0, &[], 0.0, 0.5, Breaks::default()), vec![(0, 4), (4, 5)]);
    }

    /// K0066 (E8): each OS draws emoji in its own typeface; iOS's is Apple Color Emoji (it was Noto's name, which no iPhone has: nothing was drawn).
    #[test]
    fn the_emoji_typeface_of_each_os() {
        for (os, family) in [("macos", "Apple Color Emoji"), ("ios", "Apple Color Emoji"), ("windows", "Segoe UI Emoji"), ("linux", "Noto Color Emoji"), ("android", "Noto Color Emoji")] {
            assert_eq!(super::emoji_family_of(os), family, "{os}");
        }
        assert_eq!(super::emoji_family(), super::emoji_family_of(std::env::consts::OS));
    }

    /// K0066 (E9): where the colour emoji typeface is missing an emoji is drawn in a monochrome emoji or symbol typeface the OS has, not in a box; where it is there, nothing changes.
    #[test]
    fn a_missing_colour_emoji_typeface_gives_a_plain_glyph_not_a_box() {
        let smile: Vec<char> = "😀".chars().collect();
        let all_glyphs = |_: &str, _: char| true;
        // The colour typeface is there: it is drawn in (every OS).
        for os in ["macos", "ios", "windows", "linux", "android", "unknown"] {
            let colour = super::emoji_family_of(os);
            assert_eq!(super::emoji_family_with(os, &smile, &|f| f == colour, &all_glyphs), colour, "{os}: the colour typeface when there");
        }
        // It is not: the first plain emoji or symbol typeface that is there (Windows' Segoe UI Symbol, a Mac's Apple Symbols, Linux's Noto Emoji, Android's Noto Sans Symbols).
        assert_eq!(super::emoji_family_with("windows", &smile, &|f| f == "Segoe UI Symbol", &all_glyphs), "Segoe UI Symbol");
        assert_eq!(super::emoji_family_with("macos", &smile, &|f| f == "Apple Symbols", &all_glyphs), "Apple Symbols");
        assert_eq!(super::emoji_family_with("ios", &smile, &|f| f == "Apple Symbols", &all_glyphs), "Apple Symbols");
        assert_eq!(super::emoji_family_with("linux", &smile, &|f| f == "Noto Emoji", &all_glyphs), "Noto Emoji");
        assert_eq!(super::emoji_family_with("android", &smile, &|f| f == "Noto Sans Symbols", &all_glyphs), "Noto Sans Symbols");
        // Linux: a monochrome emoji typeface before the general ones.
        assert_eq!(super::emoji_family_with("linux", &smile, &|f| f == "Noto Emoji" || f == "DejaVu Sans", &all_glyphs), "Noto Emoji");
        assert_eq!(super::emoji_family_with("linux", &smile, &|f| f == "DejaVu Sans", &all_glyphs), "DejaVu Sans");
    }

    /// K0066 (E9): a typeface that is there but has not the character (an old Noto Color Emoji without a new emoji) is passed over; one that has it is taken; and with none there the colour
    /// typeface is named as before.
    #[test]
    fn a_typeface_without_the_character_is_passed_over() {
        let new: Vec<char> = "🫨".chars().collect(); // U+1FAE8, Unicode 15
        let colour_lacks = |f: &str, _: char| f != "Segoe UI Emoji";
        assert_eq!(super::emoji_family_with("windows", &new, &|_| true, &colour_lacks), "Segoe UI Symbol");
        assert_eq!(super::emoji_family_with("windows", &new, &|f| f == "Segoe UI Emoji", &colour_lacks), "Segoe UI Emoji", "only the colour one is there: it is named (the system's fallback does what it can)");
        assert_eq!(super::emoji_family_with("windows", &new, &|_| false, &|_, _| true), "Segoe UI Emoji", "none is there: the colour one, as before");
    }

    /// K0066 (E2, E7): two regional indicators are one cluster (a flag), pair by pair; a lone one is a cluster of its own.
    #[test]
    fn regional_indicators_make_flags_two_by_two() {
        let jp: Vec<char> = "🇯🇵".chars().collect();
        assert_eq!(super::cluster_bounds(&jp, 0), (0, 2));
        assert_eq!(super::cluster_bounds(&jp, 1), (0, 2));
        let two: Vec<char> = "🇯🇵🇺🇸".chars().collect();
        assert_eq!(super::cluster_bounds(&two, 1), (0, 2));
        assert_eq!(super::cluster_bounds(&two, 2), (2, 4));
        assert_eq!(super::cluster_bounds(&two, 3), (2, 4));
        let odd: Vec<char> = "🇯🇵🇺".chars().collect();
        assert_eq!(super::cluster_bounds(&odd, 2), (2, 3));
        let text = "a🇯🇵b";
        assert_eq!(super::cluster_end(text, 1), 1 + 8, "the flag is 8 bytes and one cluster");
        assert!(super::is_emoji_cluster(&jp));
    }

    /// #66: a character Unicode draws as an emoji by default is an emoji without the selector; one drawn as text by
    /// default is not, unless the selector asks for the emoji.
    #[test]
    fn default_emoji_need_no_selector() {
        for c in ['✨', '⌛', '⚽', '⭐', '❌', '🀄', '🎈'] {
            assert!(super::is_emoji_cluster(&[c]), "{c} is an emoji");
        }
        for c in ['♠', '✂', '☎', 'A', '字'] {
            assert!(!super::is_emoji_cluster(&[c]), "{c} is text");
        }
        assert!(super::is_emoji_cluster(&['♠', '\u{FE0F}']));
    }

    #[test]
    fn a_full_stop_inside_a_word_does_not_hang() {
        // "figshare.com" in a box of 8: the stop does not hang, the word breaks before it (PowerPoint's PDF of corpus 152).
        let mut c = chars("figshare.com", 1.0);
        assert_eq!(break_lines(&mut c, Some(8.0), 0.0, 0.0, &[], 0.0, 0.5, Breaks::default()), vec![(0, 8), (8, 12)]);
        // Before a space it does: the line breaks after the space.
        let mut c = chars("abcdefgh, ij", 1.0);
        assert_eq!(break_lines(&mut c, Some(8.0), 0.0, 0.0, &[], 0.0, 0.5, Breaks::default()), vec![(0, 10), (10, 12)]);
    }

    #[test]
    fn a_long_word_breaks_where_it_must() {
        let mut c = chars("abcdef", 1.0);
        assert_eq!(break_lines(&mut c, Some(4.0), 0.0, 0.0, &[], 0.0, 0.5, Breaks::default()), vec![(0, 4), (4, 6)]);
    }

    fn lines(text: &str, room: f32) -> Vec<(usize, usize)> {
        let mut c = chars(text, 1.0);
        break_lines(&mut c, Some(room), 0.0, 0.0, &[], 0.0, 0.5, Breaks::default())
    }

    /// Issue 68, P1: `℃ ° ′ ″` and the half-width `｡ ｣ ､ ･ ﾞ ｯ ｰ` do not start a line in PowerPoint; `― 〜 ‐` do.
    #[test]
    fn powerpoint_line_start_characters() {
        assert_eq!(lines("あいうえ℃お", 4.0), vec![(0, 3), (3, 6)]);
        assert_eq!(lines("あいうえｯお", 4.0), vec![(0, 3), (3, 6)]);
        assert_eq!(lines("あいう―え", 3.0), vec![(0, 3), (3, 5)]);
        assert_eq!(lines("あいう〜え", 3.0), vec![(0, 3), (3, 5)]);
    }

    /// Issue 68, P2: `＄ ￥ $` do not end a line.
    #[test]
    fn powerpoint_line_end_characters() {
        assert_eq!(lines("あいう＄えお", 4.0), vec![(0, 3), (3, 6)]);
        assert_eq!(lines("あいう$えお", 4.0), vec![(0, 3), (3, 6)]);
    }

    /// Issue 68, P3 and P4: the ASCII comma and full stop hang as the Japanese ones do; only one mark hangs, a second takes the
    /// character before the first down with it.
    #[test]
    fn powerpoint_hanging_marks() {
        assert_eq!(lines("あいう,え", 3.0), vec![(0, 4), (4, 5)]);
        assert_eq!(lines("あいう.え", 3.0), vec![(0, 4), (4, 5)]);
        assert_eq!(lines("あいうえ。。お", 4.0), vec![(0, 3), (3, 7)]);
    }

    /// Issue 68, P5, P6, P7 and P8: no break after `/` (`latinLnBrk="0"`), none inside `――`, one after an em dash, none after a no-break space.
    #[test]
    fn powerpoint_breaks_inside_latin_text_and_pairs() {
        assert_eq!(lines("あa/b/c/dいう", 4.0)[0], (0, 1));
        assert_eq!(lines("あいう――え", 4.0)[0], (0, 3));
        assert_eq!(lines("abc—def", 5.0)[0], (0, 4));
        assert_eq!(lines("あいう10\u{a0}kgえ", 6.0)[0], (0, 3));
        assert_eq!(lines("あいう10\u{202f}kgえ", 6.0)[0], (0, 3));
    }

    #[test]
    fn a_leaning_turn_moves_points_sideways_by_their_height_and_inverts() {
        use super::Turn;
        // ライト スピード's -1: the top (above the middle, y smaller) leans right by the distance, the bottom left.
        let mut t = Turn::about(0.0, 0.0, 0.0);
        (t.shear, t.shear_cy) = (-1.0, 100.0);
        assert_eq!(t.apply(10.0, 0.0), (110.0, 0.0));
        assert_eq!(t.apply(10.0, 200.0), (-90.0, 200.0));
        assert!(t.turns());
        // Turned too, it is the lean first and then the turn; `invert` undoes both.
        let t = Turn { shear: 0.5, shear_cy: 40.0, ..Turn::about(30.0, 20.0, 25.0) };
        let (x, y) = t.apply(12.0, 7.0);
        let (bx, by) = t.invert(x, y);
        assert!((bx - 12.0).abs() < 1e-3 && (by - 7.0).abs() < 1e-3, "{bx} {by}");
    }

    /// The swapped turn of WordArt vertical writing (`wordArtVert`: the characters go down a column, the columns to the right): along the text (x) is down, across (y) is to the right; with a
    /// shape's turn after it, `invert` undoes it all, and a quarter turn then the swap is the swap then the quarter turn the other way.
    #[test]
    fn a_swapped_turn_maps_the_text_down_and_across() {
        let swapped = crate::rich_text::Turn::swapped();
        assert!(swapped.turns());
        assert_eq!(swapped.apply(10.0, 3.0), (3.0, 10.0), "(x along, y across) is x = across, y = along");
        let shape = crate::rich_text::Turn::about(50.0, 40.0, 30.0);
        let both = swapped.then(shape);
        for (x, y) in [(10.0, 3.0), (-4.0, 22.0), (0.0, 0.0)] {
            let by_steps = { let (a, b) = swapped.apply(x, y); shape.apply(a, b) };
            let (wx, wy) = both.apply(x, y);
            assert!((wx - by_steps.0).abs() < 1e-3 && (wy - by_steps.1).abs() < 1e-3, "{x} {y}: {wx} {wy} against {by_steps:?}");
            let (bx, by) = both.invert(wx, wy);
            assert!((bx - x).abs() < 1e-3 && (by - y).abs() < 1e-3, "invert {bx} {by}");
        }
        // The other way round: the turn first and then the swap.
        let quarter = crate::rich_text::Turn::about(0.0, 0.0, 90.0);
        let turned_then_swapped = quarter.then(swapped);
        let (x, y) = (7.0, 2.0);
        let (qx, qy) = quarter.apply(x, y);
        let want = swapped.apply(qx, qy);
        let got = turned_then_swapped.apply(x, y);
        assert!((got.0 - want.0).abs() < 1e-3 && (got.1 - want.1).abs() < 1e-3, "{got:?} against {want:?}");
    }
}

/// The lines of a paragraph as they are broken: for each, its first and last character (`start..end` of the paragraph's text,
/// counted in characters) and its height in pixels; `top` pixels below the top of the text area (for obstacles) and `width`
/// wide (`None`: no wrap). What a text box's lines are without painting it.
pub(crate) fn measure_lines(paragraph: &RichParagraph, width: Option<f32>, top: f32, text: &gpui_kit::WindowTextSystem) -> Vec<MeasuredLine> {
    let fixed = clusters_in_one_piece(paragraph);
    let layout = lay_out_in(fixed.as_ref().unwrap_or(paragraph), width, top, text);
    let to_char = |byte_index: usize| -> usize {
        // (`chars` are the paragraph's characters in order: a line's index into them is its number of characters.)
        byte_index
    };
    layout.lines.iter().map(|l| MeasuredLine { start: to_char(l.start), end: to_char(l.end), height: l.height + l.drop + l.jump, width: l.width }).collect()
}

/// The box of one character of a text laid out without painting (`Resources::char_boxes`), in pixels from the top left of the
/// text area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharBox {
    /// The paragraph and the character's index in it (Unicode scalar values).
    pub paragraph: usize,
    pub index: usize,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// The line's baseline, from the same top as `y`.
    pub baseline: f32,
    /// The size its run is drawn at, in pixels.
    pub size: f32,
}

pub(crate) struct ParagraphBoxes {
    pub chars: Vec<CharBox>,
    /// The paragraph's height from its first line's top to its last line's bottom.
    pub height: f32,
}

/// Where the characters of `paragraph` are when it is laid out `width` wide with its first line `top` pixels below the text's top.
// limit-ok: sized by data already in memory (the shape's, chart's or text's own lengths), not by a number read from a file
pub(crate) fn paragraph_char_boxes(paragraph: &RichParagraph, width: Option<f32>, top: f32, text: &gpui_kit::WindowTextSystem) -> ParagraphBoxes {
    let fixed = clusters_in_one_piece(paragraph);
    let paragraph = fixed.as_ref().unwrap_or(paragraph);
    let layout = lay_out_in(paragraph, width, top, text);
    let mut chars = Vec::with_capacity(layout.chars.len());
    let mut y = top;
    for (n, line) in layout.lines.iter().enumerate() {
        y += line.drop;
        let start = if n == 0 { paragraph.first_line } else { 0.0 };
        let box_width = width.unwrap_or(line.width);
        let room = line.avail.unwrap_or(box_width) - start;
        let shift = match paragraph.align {
            TextAlign::Center => (room - line.width) / 2.0,
            TextAlign::Right => room - line.width,
            TextAlign::Justify if paragraph.rtl => room - line.width,
            _ => 0.0,
        };
        let mut x = paragraph.margin_left + line.offset + if paragraph.rtl { 0.0 } else { start } + shift;
        for (k, c) in layout.chars[line.start..line.end].iter().enumerate() {
            chars.push(CharBox { paragraph: 0, index: line.start + k, x, y, width: c.advance, height: line.height, baseline: y + line.baseline, size: paragraph.pieces.get(c.piece).map_or(0.0, |p| p.size) });
            x += c.advance;
        }
        y += line.height;
    }
    ParagraphBoxes { chars, height: y - top }
}

/// A line `measure_lines` found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MeasuredLine {
    pub start: usize,
    pub end: usize,
    pub height: f32,
    /// Without trailing spaces, from where the line starts.
    pub width: f32,
}

#[cfg(test)]
#[path = "tests/k0121_clusters.rs"]
mod k0121_clusters;

#[cfg(test)]
mod marks_after_letters_tests {
    use super::marks_after_letters;

    fn of(seen: &str) -> (String, Vec<f32>, Option<(String, f32)>) {
        marks_after_letters(seen.to_owned(), (0..seen.chars().count()).map(|k| k as f32).collect())
    }

    #[test]
    fn a_mark_is_drawn_with_the_letter_it_is_written_after() {
        // A Thaana word (meem, ibifili, alifu, eebeefili) seen from the left, and a Hebrew bet with a dagesh and a qamats after a he with a patah.
        assert_eq!(of("\u{7a9}\u{787}\u{7a8}\u{789}"), ("\u{787}\u{7a9}\u{789}\u{7a8}".into(), vec![1.0, 0.0, 3.0, 2.0], None));
        assert_eq!(of("\u{5b8}\u{5bc}\u{5d1}\u{5b7}\u{5d4}"), ("\u{5d1}\u{5bc}\u{5b8}\u{5d4}\u{5b7}".into(), vec![2.0, 1.0, 0.0, 4.0, 3.0], None));
    }

    #[test]
    fn letters_without_marks_are_as_they_were() {
        assert_eq!(of("\u{5d2}\u{5d1}\u{5d0}"), ("\u{5d2}\u{5d1}\u{5d0}".into(), vec![0.0, 1.0, 2.0], None));
    }

    #[test]
    fn a_mark_with_no_letter_is_not_put_on_the_letter_on_its_left() {
        assert_eq!(of("\u{5d0}\u{5b7}"), ("\u{5d0}".into(), vec![0.0], Some(("\u{5b7}".into(), 1.0))));
        assert_eq!(of("\u{200c}"), (String::new(), vec![], None));
    }
}

#[cfg(test)]
mod mark_composes_tests {
    use super::mark_composes;

    // e + U+0301 and は + U+309A compose (é, ぱ); the marks after έ, after another mark and after a symbol do not.
    #[test]
    fn a_mark_that_composes_takes_no_cell() {
        assert!(mark_composes(&['e', '\u{301}']));
        assert!(mark_composes(&['\u{306f}', '\u{309a}']));
        assert!(!mark_composes(&['\u{1f73}', '\u{361}']));
        assert!(!mark_composes(&['e', '\u{301}', '\u{301}']));
        assert!(!mark_composes(&['\u{2e5}', '\u{300}']));
    }
}

/// The embedding levels (UAX #9, with the base level of a paragraph that runs right to left, `rtl`, or left to right) of `chars`, one for each.
fn bidi_levels_of(chars: impl Iterator<Item = char>, rtl: bool) -> Vec<unicode_bidi::Level> {
    let text: String = chars.collect();
    let info = unicode_bidi::BidiInfo::new(&text, Some(if rtl { unicode_bidi::Level::rtl() } else { unicode_bidi::Level::ltr() }));
    text.char_indices().map(|(at, _)| info.levels[at]).collect()
}

/// The stretches of a line (`start..end`) of characters, each of one piece and one level, in the order they are drawn from the left, with where each begins
/// from the line's start (`None`: where the one before it ended, a left to right line) and whether its level is odd. `advance` is a character's width.
fn visual_segments(chars: &[Char], start: usize, end: usize, levels: Option<&[unicode_bidi::Level]>, advance: impl Fn(usize) -> f32) -> Vec<(usize, usize, Option<f32>, bool)> {
    let level = |k: usize| levels.and_then(|l| l.get(k)).copied();
    let mut logical: Vec<(usize, usize)> = Vec::new();
    let mut i = start;
    while i < end {
        let mut j = i;
        // In a right to left level the letters of a right to left script and what lies between them are drawn apart: the text system sets each piece it is given from the left,
        // so a run is only left to the system when it is of one kind, and the runs are put in the order the level gives.
        let letters = |k: usize| level(k).is_some_and(|l| l.is_rtl()) && is_rtl_letter(chars[k].c);
        while j < end && chars[j].piece == chars[i].piece && level(j) == level(i) && letters(j) == letters(i) {
            j += 1;
        }
        logical.push((i, j));
        i = j;
    }
    let Some(_) = levels else {
        return logical.into_iter().map(|(a, b)| (a, b, None, false)).collect();
    };
    let seg_levels: Vec<unicode_bidi::Level> = logical.iter().map(|&(a, _)| level(a).unwrap_or(unicode_bidi::Level::rtl())).collect();
    let order = unicode_bidi::BidiInfo::reorder_visual(&seg_levels);
    let mut at = 0.0;
    order
        .into_iter()
        .map(|n| {
            let (a, b) = logical[n];
            let from = at;
            at += (a..b).map(&advance).sum::<f32>();
            (a, b, Some(from), seg_levels[n].is_rtl())
        })
        .collect()
}

/// K0129 T71: the order a line of text is drawn in (UAX #9 with the paragraph's base level), for a line that is laid out one unit at a time (the document screen's flow): the logical
/// index of each unit from the left, and whether its level is odd (a right to left one, which is drawn mirrored where it has a mirror image: `mirrored`). `None` when the line is
/// drawn in the order it is written (no unit of a right to left level and a left to right paragraph, or an order that is the same). A unit that is not a character (a tab, a picture)
/// is given as U+FFFC (a neutral), a tab as itself.
pub fn line_bidi_order(chars: &[char], rtl_base: bool) -> Option<Vec<(usize, bool)>> {
    if chars.is_empty() || (!rtl_base && !chars.iter().any(|&c| is_rtl_base_letter(c))) {
        return None;
    }
    let text: String = chars.iter().collect();
    let info = unicode_bidi::BidiInfo::new(&text, Some(if rtl_base { unicode_bidi::Level::rtl() } else { unicode_bidi::Level::ltr() }));
    let para = info.paragraphs.first()?;
    let levels = info.reordered_levels_per_char(para, para.range.clone());
    if levels.len() != chars.len() {
        return None;
    }
    let order = unicode_bidi::BidiInfo::reorder_visual(&levels);
    if levels.iter().all(|l| !l.is_rtl()) && order.iter().enumerate().all(|(i, &k)| i == k) {
        return None;
    }
    Some(order.into_iter().map(|k| (k, levels[k].is_rtl())).collect())
}

/// [`line_bidi_order`] for the line `line` (indices of `chars`) of a paragraph whose characters are `chars`: the levels are resolved over the whole paragraph (UAX #9 rules up to I2),
/// and only then is the line reordered (L1 and L2 on its characters), so that a run of a direction cut by the line's end keeps the levels the paragraph gave it (Word's PDF of
/// `test/fixtures/issue461/w03_bidi_rtl_runs.docx`: "Link-State Database –" broken after the dash keeps the dash on the right of "Database", #461 R4). `strong_rtl`: characters that are
/// taken as a right to left letter whatever they are (the spaces and brackets of a run marked right to left, `w:rtl`, #461 R3). The indices returned are the line's own.
pub fn paragraph_line_bidi_order(chars: &[char], line: std::ops::Range<usize>, rtl_base: bool, strong_rtl: &dyn Fn(usize) -> bool) -> Option<Vec<(usize, bool)>> {
    let in_line = chars.get(line.clone())?;
    if in_line.is_empty() || (!rtl_base && !in_line.iter().any(|&c| is_rtl_base_letter(c))) {
        return None;
    }
    // The text with each forced character as U+200F (RIGHT-TO-LEFT MARK, a strong R of its own), and where each character's bytes start.
    let mut text = String::new();
    let mut starts = Vec::with_capacity(chars.len() + 1); // limit-ok: sized by the line already held, not by a number read from a file
    for (k, &c) in chars.iter().enumerate() {
        starts.push(text.len());
        text.push(if strong_rtl(k) { '\u{200f}' } else { c });
    }
    starts.push(text.len());
    let info = unicode_bidi::BidiInfo::new(&text, Some(if rtl_base { unicode_bidi::Level::rtl() } else { unicode_bidi::Level::ltr() }));
    // The text holds no paragraph separator of its own (a line break is U+FFFC here): one paragraph.
    let para = info.paragraphs.first()?;
    // (By byte of the whole text, the line's reordered: one for each character of the line.)
    let by_byte = info.reordered_levels(para, starts[line.start]..starts[line.end]);
    let levels: Vec<unicode_bidi::Level> = (line.start..line.end).map(|k| by_byte[starts[k]]).collect();
    let order = unicode_bidi::BidiInfo::reorder_visual(&levels);
    if levels.iter().all(|l| !l.is_rtl()) && order.iter().enumerate().all(|(i, &k)| i == k) {
        return None;
    }
    Some(order.into_iter().map(|k| (k, levels[k].is_rtl())).collect())
}

/// A part of a line as it is seen: the piece of the line it is of, its bytes in that piece, what is drawn for them, and whether that is the characters turned.
#[derive(Clone, Debug, PartialEq)]
pub struct SeenPart {
    pub piece: usize,
    pub range: std::ops::Range<usize>,
    pub text: String,
    pub turned: bool,
}

/// The parts a line is drawn in, from the left (UAX #9), for a line that is cut into `pieces` (a substitute typeface, a size of its own): right to left letters as they are written, for the
/// text system turns them; the signs between them turned and mirrored here (`turned`). The pieces are read as one text, so that words cut from each other by a piece of a space still go from
/// right to left. `rtl_base`: the line begins at the right.
pub fn parts_as_seen(pieces: &[&str], rtl_base: bool) -> Vec<SeenPart> {
    // (Of each character: its piece, where it is in it, and itself.)
    let chars: Vec<(usize, usize, char)> = pieces.iter().enumerate().flat_map(|(p, text)| text.char_indices().map(move |(at, c)| (p, at, c))).collect();
    let plain: Vec<char> = chars.iter().map(|c| c.2).collect();
    let Some(order) = line_bidi_order(&plain, rtl_base) else {
        return pieces.iter().enumerate().map(|(piece, text)| SeenPart { piece, range: 0..text.len(), text: (*text).to_owned(), turned: false }).collect();
    };
    // (The first and the last character of each part, in the order of the text, and whether it is of signs or of letters of an odd level.)
    let mut parts: Vec<(usize, usize, bool, bool)> = Vec::new();
    for (k, odd) in order {
        let letters = odd && is_rtl_letter(plain[k]);
        match parts.last_mut() {
            Some((first, last, o, l)) if *o == odd && *l == letters && chars[*first].0 == chars[k].0 && if odd { k + 1 == *first } else { *last + 1 == k } => (*first, *last) = ((*first).min(k), (*last).max(k)),
            _ => parts.push((k, k, odd, letters)),
        }
    }
    parts
        .into_iter()
        .map(|(first, last, odd, letters)| {
            let piece = chars[first].0;
            let range = chars[first].1..chars[last].1 + plain[last].len_utf8();
            let part = &pieces[piece][range.clone()];
            let turned = odd && !letters;
            SeenPart { piece, text: if turned { mirror_brackets(part) } else { part.to_owned() }, range, turned }
        })
        .collect()
}

/// The mirror image of a bracket or angle sign drawn in a right to left level (UAX #9 rule L4, the ASCII ones as `mirror_brackets`).
pub fn mirrored(c: char) -> char {
    match c { '(' => ')', ')' => '(', '[' => ']', ']' => '[', '{' => '}', '}' => '{', '<' => '>', '>' => '<', c => c }
}

/// A run of a right to left level, given as it is seen from the left (its last character first) with where each character is, with the marks of each letter after it, as they are written
/// (UAX #9 rule L3): the letters keep their order from the left, and every character its place. The marks at the run's start, which have no letter in it, are given apart, with where the first of
/// them is: after the letter on their left they would be drawn on it. (A joiner or a selector there has nothing to show and is left out.)
#[allow(clippy::type_complexity)]
pub fn marks_after_letters(seen: String, places: Vec<f32>) -> (String, Vec<f32>, Option<(String, f32)>) {
    if !seen.chars().any(is_cluster_extender) {
        return (seen, places, None);
    }
    let mut written: Vec<(char, f32)> = seen.chars().zip(places).collect();
    written.reverse();
    let mut clusters: Vec<&[(char, f32)]> = written.chunk_by(|a, b| joins_previous(Some(a.0), b.0)).collect();
    let alone = if written.first().is_some_and(|(c, _)| is_cluster_extender(*c)) { Some(clusters.remove(0)) } else { None };
    let (text, places) = clusters.into_iter().rev().flatten().copied().unzip();
    let alone = alone.filter(|marks| marks.iter().any(|&(c, _)| is_mark(c) && !is_variation_selector(c)));
    (text, places, alone.map(|marks| (marks.iter().map(|(c, _)| *c).collect(), marks[0].1)))
}

/// A letter of a right to left script (a mark is of none of its own).
/// A space or a sign of no direction of its own (UAX #9 classes WS and ON: brackets, dashes, most punctuation).
pub fn is_space_or_sign(c: char) -> bool {
    matches!(unicode_bidi::bidi_class(c), unicode_bidi::BidiClass::WS | unicode_bidi::BidiClass::ON)
}

fn is_rtl_base_letter(c: char) -> bool {
    matches!(unicode_bidi::bidi_class(c), unicode_bidi::BidiClass::R | unicode_bidi::BidiClass::AL)
}

/// A letter of a right to left script (or a mark on one, or a zero-width joiner / non-joiner inside one: #461 A2).
fn is_rtl_letter(c: char) -> bool {
    matches!(unicode_bidi::bidi_class(c), unicode_bidi::BidiClass::R | unicode_bidi::BidiClass::AL | unicode_bidi::BidiClass::NSM)
        || matches!(c, '\u{200c}' | '\u{200d}')
}

/// A mark that stands on the letter before it.
pub fn is_mark(c: char) -> bool {
    unicode_bidi::bidi_class(c) == unicode_bidi::BidiClass::NSM
}

/// A letter of a script whose letters join (Arabic, Syriac, N'Ko and the like): its glyph, and how wide it is, is that of its place in the word, not the one of the letter alone.
pub fn joins(c: char) -> bool {
    unicode_bidi::bidi_class(c) == unicode_bidi::BidiClass::AL || ('\u{07C0}'..='\u{07FF}').contains(&c)
}

/// What lies between the letters of a right to left level (spaces, brackets, signs) as it is drawn from the left: in the reverse order, with the brackets and angle signs swapped
/// for their mirror images (UAX #9 rules L2 and L4, ASCII ones).
pub fn mirror_brackets(text: &str) -> String {
    text.chars().rev().map(|c| match c { '(' => ')', ')' => '(', '[' => ']', ']' => '[', '{' => '}', '}' => '{', '<' => '>', '>' => '<', c => c }).collect()
}

/// K0129 T67: the characters of a right to left paragraph's line are drawn in the order UAX #9 gives with a right to left base (Hebrew from the right, a Latin word and its digits kept
/// left to right, brackets mirrored), and a left to right paragraph's line is drawn as it was.
#[cfg(test)]
mod k0129_rtl_paragraph_layout {
    use super::{Char, Tcy, bidi_levels_of, is_rtl_letter, mirror_brackets, visual_segments};

    fn chars_of(text: &str) -> Vec<Char> {
        text.char_indices()
            .map(|(at, c)| Char { piece: 0, start: at, end: at + c.len_utf8(), c, raw: 10.0, advance: 10.0, shift: 0.0, squeeze: 1.0, lift: None, tcy: Tcy::No, east_asian: Default::default() })
            .collect()
    }

    /// The text of each stretch in the order drawn from the left (the characters of the right to left levels as they are drawn).
    fn drawn(text: &str, rtl: bool) -> Vec<String> {
        let chars = chars_of(text);
        let levels = rtl.then(|| bidi_levels_of(chars.iter().map(|c| c.c), true));
        let all: Vec<char> = text.chars().collect();
        visual_segments(&chars, 0, chars.len(), levels.as_deref(), |_| 10.0)
            .into_iter()
            .map(|(a, b, _, odd)| {
                let part: String = all[a..b].iter().collect();
                if odd && !is_rtl_letter(all[a]) { mirror_brackets(&part) } else { part }
            })
            .collect()
    }

    const WORD: &str = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}"; // i18n-ok（試験の入力のヘブライ語）

    #[test]
    fn a_right_to_left_line_is_drawn_in_the_order_of_a_right_to_left_base() {
        // Logical: the word, a space, "ab 12", a space, the word in brackets. From the left: the bracketed word, a space, "ab 12" (kept left to right), a space, the word.
        let text = format!("{WORD} ab 12 ({WORD})");
        assert_eq!(drawn(&text, true).concat(), format!("({WORD}) ab 12 {WORD}"));
    }

    #[test]
    fn a_left_to_right_line_is_drawn_as_it_is() {
        let text = format!("{WORD} ab 12 ({WORD})");
        assert_eq!(drawn(&text, false), vec![text]);
    }

    #[test]
    fn the_stretches_of_a_right_to_left_line_start_after_the_widths_of_those_drawn_before_them() {
        let chars = chars_of(&format!("{WORD} ab"));
        let levels = bidi_levels_of(chars.iter().map(|c| c.c), true);
        let segments = visual_segments(&chars, 0, chars.len(), Some(&levels), |_| 10.0);
        // From the left: "ab" (2 characters), the space, the word: they start at 0, 20 and 30.
        let starts: Vec<f32> = segments.iter().map(|s| s.2.unwrap()).collect();
        assert_eq!(starts, vec![0.0, 20.0, 30.0]);
    }

    /// K0192 Phase H3 T16: `line_bidi_order` uses logical-order levels (post-L1, with UAX #9 Rule N0
    /// paired-bracket resolution) to compute both the visual index order and each logical index's
    /// `is_rtl` flag across mixed Hebrew/Arabic/Latin/digit/bracket strings.
    #[test]
    fn k0192_h3_t16_line_bidi_order_mixed_and_brackets() {
        use super::line_bidi_order;

        // (1) Hebrew + "(2026)" + "Test" in an RTL paragraph:
        // Visual order left-to-right: "Test" (even) + ' ' (odd) + ')' (odd) + "2026" (even) + '(' (odd) + ' ' (odd) + Hebrew (odd, reversed).
        let s1: Vec<char> = "שלום עולם (2026) Test".chars().collect();
        let ord1 = line_bidi_order(&s1, true).expect("RTL base returns visual order");
        assert_eq!(ord1.len(), s1.len());
        let vis1: String = ord1.iter().map(|&(k, _)| s1[k]).collect();
        assert_eq!(vis1, "Test )2026( םלוע םולש");
        let open_k1 = s1.iter().position(|&c| c == '(').unwrap();
        let close_k1 = s1.iter().position(|&c| c == ')').unwrap();
        let t_k1 = s1.iter().position(|&c| c == 'T').unwrap();
        let d_k1 = s1.iter().position(|&c| c == '2').unwrap();
        let is_rtl1 = |k: usize| ord1.iter().find(|&&(idx, _)| idx == k).unwrap().1;
        assert!(is_rtl1(open_k1), "'(' in RTL paragraph must have odd level for L4 mirroring");
        assert!(is_rtl1(close_k1), "')' in RTL paragraph must have odd level for L4 mirroring");
        assert!(!is_rtl1(t_k1), "'T' in 'Test' must have even level");
        assert!(!is_rtl1(d_k1), "'2' in '2026' must have even level");

        // (2) Arabic + "(123)" + "ABC-456" + Arabic in an RTL paragraph:
        let s2: Vec<char> = "العربية (123) ABC-456 نهاية".chars().collect();
        let ord2 = line_bidi_order(&s2, true).expect("RTL base returns visual order");
        assert_eq!(ord2.len(), s2.len());
        let vis2: String = ord2.iter().map(|&(k, _)| s2[k]).collect();
        assert_eq!(vis2, "ةياهن ABC-456 )123( ةيبرعلا");
        let open_k2 = s2.iter().position(|&c| c == '(').unwrap();
        let close_k2 = s2.iter().position(|&c| c == ')').unwrap();
        let is_rtl2 = |k: usize| ord2.iter().find(|&&(idx, _)| idx == k).unwrap().1;
        assert!(is_rtl2(open_k2));
        assert!(is_rtl2(close_k2));

        // (3) LTR base with embedded Arabic:
        let s3: Vec<char> = "LTR نص عربي LTR".chars().collect();
        let ord3 = line_bidi_order(&s3, false).expect("embedded RTL returns visual order");
        assert_eq!(ord3.len(), s3.len());
        let vis3: String = ord3.iter().map(|&(k, _)| s3[k]).collect();
        assert_eq!(vis3, "LTR يبرع صن LTR");
        let is_rtl3 = |k: usize| ord3.iter().find(|&&(idx, _)| idx == k).unwrap().1;
        assert!(!is_rtl3(0), "leading LTR 'L' must be even");
        assert!(is_rtl3(4), "Arabic letter must be odd");
        assert!(!is_rtl3(s3.len() - 1), "trailing LTR 'R' must be even");

        // (4) Boundary: empty and punctuation-only RTL "( ) [ ]":
        assert!(line_bidi_order(&[], true).is_none());
        let s4: Vec<char> = "( ) [ ]".chars().collect();
        let ord4 = line_bidi_order(&s4, true).expect("RTL punctuation line");
        assert!(ord4.iter().all(|&(_, rtl)| rtl), "all neutral brackets in RTL base are odd");
        let vis4: String = ord4.iter().map(|&(k, _)| s4[k]).collect();
        assert_eq!(vis4, "] [ ) (");
    }
}
