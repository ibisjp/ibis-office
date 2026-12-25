// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Drawing worksheets: cell fills, grid lines, text and borders, painted on
//! one canvas (a sheet can hold tens of thousands of cells).
//!
//! Text follows Excel's rules: numbers go to the right and text to the left
//! unless aligned otherwise, text runs on over empty cells beside it, and a
//! number too wide for its cell shows as `###`.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::*;
use ibis_office_base::body_picture;
use ibis_doc_model::{
    BorderLine, CellAlign, CellKind, CellRange, CellStyle, CellUnderline, CellVerticalAlign, EMU_PER_POINT, EmuRect, Sheet, TextStyle, VerticalPosition,
};

use crate::render::shape_view::{Resources, hsla, polygon};

/// Space between a cell's edge and its text, in points.
const CELL_PADDING_PT: f32 = 2.0;

/// The padding each side of a cell's text in the room it has to fit in (a number that does not fit shows `#`).
/// A column's width counts 5 pixels of padding besides its characters (ECMA-376 Part 1 18.3.1.13: 2 px a
/// side and 1 for the grid line), so a text has the column less 5 px: 2.5 px = 1.875 pt a side on Windows
/// (0.75 pt a pixel). Excel for Mac counts a pixel as a point and 4 pt in all.
const ROOM_PADDING_PT: f32 = match ibis_formats::EXCEL_METRICS {
    ibis_formats::ExcelMetrics::Windows => 2.5 * 0.75,
    ibis_formats::ExcelMetrics::Mac => 2.0,
};
/// Where a printed cell's text starts: 21 of the printer's pixels (1/600 inch) from the column's left, whatever the Normal font (Excel for
/// Windows' PDFs of `pad-*.xlsx`: Calibri 11 and 20, ＭＳ Ｐゴシック 11, 游ゴシック 11, Arial 10).
const PRINTED_TEXT_PADDING_PT: f32 = 21.0 * 72.0 / 600.0;
/// How far a printed cell's wrapped text stops short of the column's width (`Sheet::printed_text_extra`: ECMA-376's width in the printer's pixels): `2 * ceil(digit / 4) + 6` pixels
/// of the printer (1/600 inch), `digit` the widest digit of the cell's own font at its size (`printed_text_start_pt`'s `ceil(digit / 4 + 4)` at the left, `ceil(digit / 4) + 2` at the right).
/// Excel 365's PDFs (COM `ExportAsFixedFormat`) of a column of 10 to 30 characters of 游ゴシック 11, wrapped kana of 9, 10, 10.5, 11, 12 and 14 pt (digit 42, 46, 49, 51, 56, 65 px) each break
/// at the width that leaves 28 to 29, 26 to 30, 31 to 33, 31 to 34, 33 to 34 and 40 to 41 pixels, and 2 * ceil(digit / 4) + 6 is 28, 30, 32, 32, 34 and 40 (Arial and Calibri Normal fonts, 30 to 50
/// characters, 10.5 and 11 pt: 31 to 35). Without GDI the 21 pixels of `PRINTED_TEXT_PADDING_PT`.
fn printed_text_room_padding_pt(font: Option<&str>, size_hundredths: u32) -> f32 {
    let pt = f64::from(size_hundredths) / 100.0;
    match font.filter(|_| size_hundredths > 0).and_then(|font| ibis_formats::font_digit::max_digit_px(font, pt, 600.0)) {
        Some(digit) => ((2.0 * (f64::from(digit) / 4.0).ceil() + 6.0) * 72.0 / 600.0) as f32,
        None => PRINTED_TEXT_PADDING_PT,
    }
}
/// Where a printed cell's left-aligned text starts, in points from the grid line's centre (GitHub issue #189): `ceil(digit / 4 + 4)` pixels of the printer, `digit` the widest digit
/// of the cell's own font at its size (the same GDI measure as a column's width; the Normal font does not matter), 4 half the grid line's 8 pixels. Excel 365's PDFs: 12 fonts
/// and sizes, 14 to 26 pixels (Arial 8 14, ＭＳ 明朝 10.5 15, Calibri 11 16, 游ゴシック 11 17, Calibri 20 26), and the same under three other Normal fonts. Without GDI the 21 pixels above.
/// The room between a stacked (255 degrees) text's columns and the cell's sides, left and right, in pixels of the layout. Printed by Excel for Windows, a column is a box as wide as the
/// font's row (`standard_row_px_from_metrics`, the pitch of its columns) with the character centred in it, and the boxes are set in from either side by the printed text's start
/// (`printed_text_start_pt`, as a left-aligned horizontal line starts): Excel 365's PDFs of 8 typefaces (ＭＳ ゴシック, BIZ UDPゴシック, 游ゴシック, 游明朝, Yu Gothic UI, メイリオ, Meiryo UI,
/// Segoe UI) at 6 sizes (9 to 40 pt), one character left and right aligned and three columns left and right aligned, 192 positions within 1 printer pixel of the box's (2 on the right),
/// `tasks/doc/requests/2026-12-05-h13-stacked-column-position.md`. The difference between ＭＳ ゴシック and BIZ UDPゴシック (the same row, `ppem + 10`) is their digits' widths in the start.
/// On the screen, the padding of a horizontal line as before.
fn stacked_side_pads(printed: bool, font: Option<&str>, size_hundredths: u32, px_per_point: f32) -> (f32, f32) {
    if printed {
        let start = printed_text_start_pt(font, size_hundredths) * px_per_point;
        (start, start)
    } else {
        (TEXT_PAD_LEFT_PT * px_per_point, TEXT_PAD_RIGHT_PT * px_per_point)
    }
}

fn printed_text_start_pt(font: Option<&str>, size_hundredths: u32) -> f32 {
    let pt = f64::from(size_hundredths) / 100.0;
    match font.filter(|_| size_hundredths > 0).and_then(|font| ibis_formats::font_digit::max_digit_px(font, pt, 600.0)) {
        Some(digit) => ((f64::from(digit) / 4.0 + 4.0).ceil() * 72.0 / 600.0) as f32,
        None => PRINTED_TEXT_PADDING_PT,
    }
}
// The text's distance from the cell's sides and its shift from the padded
// box, in points, as Excel for Mac prints a cell: in its PDF of xlsx-XALN
// (columns by ECMA-376's width formula) the pen of left-aligned text starts
// 2.0 pt from the grid line, right-aligned text ends 3.0 pt from it (its
// glyphs' advances rounded to whole points, whole_point_advances), and a
// left-aligned number starts where text does.
const TEXT_PAD_LEFT_PT: f32 = 2.0;
const TEXT_PAD_RIGHT_PT: f32 = 3.0;
/// How far above the centre of a cell's printed line Excel for Windows' grid line is: the top edge of the line's pixels (a thin line is 8 pixels of 600 dpi, 0.96 pt, and half of
/// it is 0.48 pt). A turned line's room is counted from it.
const WIN_GRID_ABOVE_LINE_CENTRE_PT: f32 = 0.48;
/// How much less room a line turned 90 degrees has at the bottom of its cell than at the top (Excel for Windows' printer EMF of 70 typeface and size pairs,
/// `tasks/doc/requests/2026-11-25-189-rotated-mechanism-result.md`: the line's box is `rotated_pad_left` from the top and that less 1.8 pt = 15 pixels from the bottom, whatever the text,
/// typeface, size, row height; its PDF has the same two rooms from the grid line, and the 0.48 pt of `WIN_GRID_ABOVE_LINE_CENTRE_PT` makes the numbers 0.4 and 1.3 pt less from the lines'
/// centres: 4 typefaces at 9, 11 and 14 pt, 12 strings, rows of 90 and 120 pt). Its source is not known.
const ROTATED_90_BOTTOM_LESS_PT: f32 = 1.8;
/// Additional left padding for left-aligned numbers (points): none in Excel's PDF.
const TEXT_PAD_NUM_LEFT_PT: f32 = 0.0;
const TEXT_SHIFT_TOP_PT: f32 = 0.9;
const TEXT_SHIFT_CENTER_PT: f32 = 0.0;
const TEXT_SHIFT_BOTTOM_PT: f32 = 0.9;
/// A horizontal offset in pixels (none: positions are Excel's, in points).
const TEXT_LEFT_OFFSET_PX: f32 = 0.0;
/// How far right of the cell's middle (between its grid lines) Excel for Windows prints the middle of a stacked (255 degrees) text: none. Its PDFs of 12 fonts and sizes (ＭＳ 明朝 10.5, 14,
/// 20, Calibri 11, 20, Arial 8, 游ゴシック 11, 18, メイリオ 11, Courier New 10, Verdana 10, ＭＳ Ｐゴシック 11; GitHub issue #189) have the text's start on a whole printer pixel and its middle within
/// 0.11 pt (one pixel is 0.12 pt) of the cell's, 0.02 pt right on average (it was 0.48 pt in an earlier measure that counted from another cell edge).
const STACKED_CENTRE_SHIFT_PT: f32 = 0.0;
/// Whether a printed sheet's first line (left of its first column, above its first row) is centred on its grid line like the others, reaching half its width over the page's
/// margin (GitHub issue #189: Excel 365's PDFs of 4 workbooks, the first vertical line [50.4, 51.36] pt, the first horizontal one [54.0, 54.96] pt, the columns' second lines within
/// 0.02 pt); it was drawn from the grid line inward, 0.48 pt in.
const CENTRE_FIRST_LINE: bool = true;

/// Whether a printed page draws a row's border: one of a cell on it (its rows `(top, bottom)` in the page's band `(from, to)`). Excel for Windows draws a line on the
/// edge between two pages only on the page of the cell that has it (GitHub issue #189: its PDFs of 128 rows of a thin line under (over) each cell, broken over 6 pages,
/// have the last row's line on its page and none at the top (bottom) of the next (previous); a line centred on the edge reached half its width into the other page here).
/// A cell off the page is in its band no more than the window's rounding of the page's edge: less than half its height (or a pixel).
fn border_on_page((top, bottom): (f32, f32), (from, to): (f32, f32)) -> bool {
    let inside = bottom.min(to) - top.max(from);
    inside > (0.5 * (bottom - top)).min(1.0)
}

/// Excel's grid lines on screen.
const GRID_COLOR: u32 = 0xd4d4d4;

/// The advances of the typeface a document names, for a typeface the PC draws another one for (`render::fallback_widths`; here the Hangul of the Korean typefaces of Office, an em wide, #297): the characters it
/// has an advance for are set that wide when the line is laid out and drawn, whichever glyph the system's typeface has for them.
type Advances = Option<&'static crate::render::fallback_widths::AdvanceTable>;

/// A line of a cell's text, ready to paint: its pieces (text and size in
/// pixels) are placed side by side when painted, by their shaped widths (a
/// substitute's proportional widths are known only then), and the line is
/// aligned between `left` and `right`.
/// A piece of a line: text at a size in pixels, in the plain font or not,
/// or (with `advance`) room of that width with nothing drawn.
#[derive(Clone, Debug)]
struct Piece {
    text: String,
    size: f32,
    plain: bool,
    advance: Option<f32>,
    /// A part of the text in its own font (rich text).
    run: Option<Rc<RunPaint>>,
    /// Where its text begins in the line's (bytes of the text of the pieces): they are kept in the order they are seen in.
    place: usize,
    /// Its characters are drawn in the reverse order (the signs of a right to left stretch).
    turned: bool,
}

/// `pieces` of one font of a line (in the order of the text) in the order they are seen from the left (UAX #9), cut where the direction changes: the one place for the sheet, its print and
/// the cell being edited. A line left to right in one piece is put in order by the text system.
fn pieces_as_seen(pieces: Vec<Piece>, right_to_left: bool) -> Vec<Piece> {
    if !right_to_left && (pieces.len() < 2 || !pieces.iter().any(|p| p.text.chars().any(ibis_doc_model::is_right_to_left_script))) {
        return pieces;
    }
    // (Room with nothing drawn is an ideographic space.)
    let texts: Vec<&str> = pieces.iter().map(|p| if p.advance.is_some() { "\u{3000}" } else { p.text.as_str() }).collect();
    crate::render::rich_text::parts_as_seen(&texts, right_to_left)
        .into_iter()
        .map(|part| {
            let piece = &pieces[part.piece];
            if piece.advance.is_some() {
                return piece.clone();
            }
            Piece { text: part.text, place: piece.place + part.range.start, turned: part.turned, ..piece.clone() }
        })
        .collect()
}

/// What a part of a cell's text (a `CellRun`) is drawn in.
#[derive(Debug)]
struct RunPaint {
    font: Font,
    advances: Advances,
    color: Option<Hsla>,
    strike: bool,
    underline: CellUnderline,
}

struct TextItem {
    pieces: Vec<Piece>,
    font: Font,
    plain: Font,
    /// The advances of the cell's typeface (`CellFont::advances`).
    advances: Advances,
    color: Hsla,
    align: CellAlign,
    left: f32,
    right: f32,
    baseline: f32,
    underline: CellUnderline,
    strike: bool,
    /// What the text may cover: the cell, and the empty cells it runs on to.
    clip: (f32, f32, f32, f32),
    /// The cell's left and right.
    cell: (f32, f32),
    /// The left and right of a turned text as far as it counts for the columns printed (`measure_printed_text_regions`).
    reach: Option<(f32, f32)>,
    font_size: f32,
    rotation: u8,
    /// Laid out as Excel for Windows prints it (`CellText::printed`).
    /// `true` for a stacked-cell character (`rotation == 255`) that Excel rotates 90 degrees clockwise
    /// (`StackedOrientation::Rotated90`: `( ) < > [ ] { } ｢ ｣ ｰ`, K0237).
    stacked_rotate: bool,
    printed: bool,
    /// A check box (ticked or not, and the colour of its tick) drawn in the room of the one piece, in place of text.
    checkbox: Option<(bool, Hsla, f32)>,
}

/// A filled rectangle (a cell fill or a border line), relative to the sheet.
/// Excel lays a cell's text out with each glyph's advance rounded to a
/// whole point (half up) of the sheet: in Excel's PDFs every advance (the
/// font's width plus the `Tc` and TJ adjustments) is one, 43 893 of the
/// 43 902 advances in the xlsx references. `px_per_point` is the pixels of
/// one sheet point. `printed`: laid out as Excel for Windows prints it, each advance a whole pixel of the printer (1/600 inch): its PDFs of
/// `colw-sweep.xlsx` draw 10.5 pt 游ゴシック at 10.56 pt, a kana 10.56 pt on, and break the lines by those (GitHub issue #68).
///
/// `kern`: the text and whether it is drawn bold, when the text is laid out with its font's pair kerning (`kern_of`): each glyph moves by the pairs before it, as Excel for Windows lays out
/// the text of a printed sheet that has no printed cell past Latin-1 that is not wrapped (GitHub issue #305).
///
/// `advances`: the text and the table of the typeface the cell names (`CellFont::advances`): a character the table has an advance for is as wide as the table says (before the rounding), where the glyph of
/// the typeface drawn for it is another width (a Hangul syllable of Malgun Gothic is an em in Excel, 0.865 em in Apple SD Gothic Neo).
/// `cells`: the text system and the font the line was shaped in, for the glyphs of a fixed-pitch Japanese typeface (`fixed_pitch_cells`): each is one or two of the typeface's half-width
/// advance in the device's pixels, as GDI lays them out (GitHub issue #407 T14).
fn whole_point_advances(line: &mut ShapedLine, px_per_point: f32, print_scale: f32, printed: bool, screen: bool, kern: Option<(&str, crate::render::font_metrics::YuFace)>, advances: Option<(&str, &crate::render::fallback_widths::AdvanceTable)>, cells: Option<(&TextSystem, &Font)>) {
    if px_per_point <= 0.0 {
        return;
    }
    // Excel for Windows rounds to a whole pixel (0.75 pt) on the screen and to the printer's (0.12 pt) in print, the Mac's to a point.
    // A printed sheet is drawn at `px_per_point` pixels (page points) to a sheet point, the print scale: the printer's pixel is 0.12 pt of the page, whatever the scale (Excel 365's PDFs at 85 %: a column of 10 kana of 78 pixels
    // each is full at 780, not at the 10 x 78.2 that rounding to 0.12 sheet points gave: `kern-new.xlsx`, issue #305).
    // `px_per_point` is the pixels of a sheet point, the picture's own scale times the print scale: the printer's pixel (0.12 page pt) is 0.12 / print scale sheet points, `0.12 * px_per_point / print_scale` pixels
    // of the picture, whatever the picture's size (a 400 or 8192 pixel wide picture of one page lays its text out in the same printer pixels; the em the printer's GDI hints at, `size_px / unit`, is the same).
    // `screen`: laid out for the window, where a layout pixel is a screen pixel at the sheet's zoom; Excel for Windows rounds to whole screen pixels at the zoom and hints at the zoomed em (K0179 E4).
    let unit = if printed {
        printer_pixel(px_per_point, print_scale)
    } else if screen && matches!(ibis_formats::EXCEL_METRICS, ibis_formats::ExcelMetrics::Windows) {
        1.0
    } else {
        px_per_point * ibis_formats::EXCEL_METRICS.pixel_pt() as f32
    };
    let old: Vec<f32> = line.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| f32::from(g.position.x))).collect();
    if old.is_empty() {
        return;
    }
    let width = f32::from(line.width);
    let size_px = f32::from(line.font_size);
    // A turned line's advances are its outline's, rounded: GDI hints a font's advances only when its escapement is 0 or 180 degrees (`turned_font`).
    let turned_rot = cells.and_then(|(_, font)| turned_rotation(font));
    let turned = turned_rot.is_some();
    let fixed = cells.filter(|_| !turned).and_then(|(ts, font)| fixed_pitch_cells(ts, font, (size_px / unit).round() as u32));
    // Drawn by Excel for Windows (in print, on screen at the sheet's zoom, or when measuring lines for row fit),
    // a glyph of the cell's own typeface (regular, upright) is as wide as the hinted advance at the device's em
    // (`gdi_hinted_advance`, using GDI on Windows or OpenType hdmx/LTSH/TrueType hinting without GDI), not its outline's rounded (K0179 E4).
    let hinted_face = cells.filter(|(_, font)| !turned && font.weight == FontWeight::NORMAL && font.style == FontStyle::Normal).map(|(_, font)| (font.family.to_string(), (size_px / unit).round() as u32));
    let text = line.text.clone();
    // The pair kerning after each glyph, in pixels of the line (the pair of its character and the next): rounded to a whole pixel of its own, as the characters' advances are.
    // limit-ok: one entry per glyph of the line just shaped (`old`, in memory already)
    let mut after = vec![0.0f32; old.len()];
    if let Some((text, face)) = kern {
        let mut pairs: Vec<(usize, f32)> = Vec::new();
        let mut chars = text.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            pairs.push((at, chars.peek().map_or(0.0, |&(_, next)| crate::render::font_metrics::yugothic_face_kern_em(face, c, next))));
        }
        let size = f32::from(line.font_size);
        let mut i = 0;
        for run in &line.runs {
            for g in &run.glyphs {
                if let Ok(k) = pairs.binary_search_by_key(&g.index, |b| b.0) {
                    after[i] = pairs[k].1 * size;
                }
                i += 1;
            }
        }
    }
    // In a line with right to left text, the glyph each mark stands on (by its place in `old`; `None`: not a mark): it goes where that one goes, as far from it as the shaper put it (a mark can have no
    // width of its own or one to the left, and an index of its own or that of its letter).
    let on: Vec<Option<usize>> = if line.bidi.is_empty() { Vec::new() } else { marks_on(&text, line.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| g.index))) };
    let on = |i: usize| on.get(i).copied().flatten();
    // A character drawn as several glyphs (a ligature of one character, U+FDFD in Calibri: 6 glyphs, GitHub issue #461) keeps its glyphs' own advances: the character's advance belongs to none of them.
    let indices: Vec<usize> = line.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| g.index)).collect(); // limit-ok: one entry per glyph of the line just shaped
    let shared = |i: usize| (i > 0 && indices[i - 1] == indices[i]) || indices.get(i + 1) == Some(&indices[i]);
    let mut runs = line.runs.clone();
    let mut placed = vec![0.0f32; old.len()]; // limit-ok: one entry per glyph of the line just shaped (`old`, in memory already)
    let (mut i, mut x) = (0, 0.0f32);
    for run in &mut runs {
        for g in run.glyphs.iter_mut() {
            if on(i).is_some() {
                i += 1;
                continue;
            }
            let half = fixed.and_then(|f| {
                let c = text.get(g.index..)?.chars().next()?;
                f.half_for(cells?.0, size_px, c)
            });
            let next = (i + 1..old.len()).find(|&k| on(k).is_none()).map_or(width, |k| old[k]);
            // A letter that joins is as wide as its glyph in the word, rounded, and not as the letter alone (Excel 365's PDFs of Arabic words in Arial, Segoe UI, Times New Roman and Calibri at 10, 11 and 20 pt).
            let joined = text.get(g.index..).and_then(|t| t.chars().next()).is_some_and(crate::render::rich_text::joins) || shared(i);
            let set = advances.filter(|_| !joined).and_then(|(text, table)| text.get(g.index..)?.chars().next().and_then(|c| table.advance(c))).map(|em| em * size_px);
            let own = match (set, half) {
                (Some(set), _) => (set / unit + 0.5).floor() * unit,
                // One or two half-width cells (a glyph of no advance stays so).
                (None, Some(half)) => ((next - old[i]) / (size_px / 2.0)).round() * half as f32 * unit,
                (None, None) => match hinted_face.as_ref().filter(|_| !joined).and_then(|(face, ppem)| ibis_formats::font_digit::gdi_hinted_advance(face, *ppem, text.get(g.index..)?.chars().next()?)) {
                    Some(hinted) => hinted as f32 * unit,
                    None => ((next - old[i]) / unit + 0.5).floor() * unit,
                },
            };
            let own = match turned_rot {
                Some(rot) if printed && own > 0.0 => oblique_step_px(turned_lpdx_px((own / unit).round(), rot), rot) * unit,
                _ => own,
            };
            let advance = own + ((after[i] / unit) + 0.5).floor() * unit;
            g.position.x = px(x);
            placed[i] = x;
            x += advance.max(0.0);
            i += 1;
        }
    }
    for (i, g) in runs.iter_mut().flat_map(|r| r.glyphs.iter_mut()).enumerate() {
        if let Some(base) = on(i) {
            g.position.x = px(placed[base] + old[i] - old[base]);
        }
    }
    let laid: &mut Arc<LineLayout> = &mut *line;
    *laid = Arc::new(LineLayout { font_size: laid.font_size, width: px(x), ascent: laid.ascent, descent: laid.descent, runs, len: laid.len, ligatures: Vec::new(), bidi: laid.bidi.clone() });
}

/// For each glyph of a line of `text` (their `indexes`, in the order of the glyphs) that is a mark on a letter, the place of that letter's glyph; `None` for the others.
fn marks_on(text: &str, indexes: impl Iterator<Item = usize>) -> Vec<Option<usize>> {
    let indexes: Vec<usize> = indexes.collect();
    let mut first: HashMap<usize, usize> = HashMap::new();
    for (i, &index) in indexes.iter().enumerate() {
        first.entry(index).or_insert(i);
    }
    let letter_of = |index: usize| {
        let before = text.get(..index)?.char_indices().rev();
        let is_mark = text.get(index..)?.chars().next().is_some_and(crate::render::rich_text::is_mark);
        if is_mark { before.into_iter().find(|(_, c)| !crate::render::rich_text::is_mark(*c)).map(|(at, _)| at) } else { Some(index) }
    };
    let base = |i: usize| letter_of(indexes[i]).and_then(|index| first.get(&index).copied()).filter(|&base| base != i);
    (0..indexes.len()).map(base).collect()
}

/// The printer's pixel (1/600 inch) in the pixels of the picture a printed sheet is drawn in: `px_per_point` is the pixels of a sheet point (the picture's scale times the print scale), the
/// printer's pixel 0.12 page points, that is 0.12 / `print_scale` sheet points. So the em a text is laid out in (`size / printer_pixel`) is the printer's, at any picture size and zoom.
fn printer_pixel(px_per_point: f32, print_scale: f32) -> f32 {
    72.0 / 600.0 * px_per_point / if print_scale > 0.0 { print_scale } else { 1.0 }
}

#[cfg(test)]
mod fixed_pitch_known_tests {
    use super::fixed_pitch_known;
    use ibis_formats::font_digit::GDI_FACE_CLASS_CALLS as CALLS;
    use std::sync::atomic::Ordering::Relaxed;

    /// A typeface is asked of GDI once for a generation of the fonts, however many lines ask; a new generation asks again; the answers are those of `is_fixed_pitch_japanese`.
    #[test]
    fn a_typeface_is_asked_of_gdi_once_for_a_generation_of_the_fonts() {
        let names = ["MS Gothic", "ＭＳ ゴシック", "Calibri", "no such typeface 407"];
        let generation = 0x4070_0001_u64;
        let before = CALLS.load(Relaxed);
        let answers: Vec<bool> = names.iter().map(|n| fixed_pitch_known(n, generation)).collect();
        let first = CALLS.load(Relaxed) - before;
        for _ in 0..200 {
            for (n, a) in names.iter().zip(&answers) {
                assert_eq!(fixed_pitch_known(n, generation), *a, "{n}");
            }
        }
        assert_eq!(CALLS.load(Relaxed) - before, first, "200 lines of each typeface do not ask GDI again");
        assert!(first <= names.len(), "at most one ask for a typeface ({first})");
        for (n, a) in names.iter().zip(&answers) {
            assert_eq!(ibis_formats::font_digit::is_fixed_pitch_japanese(n), *a, "{n}");
        }
        let again = CALLS.load(Relaxed);
        for n in names {
            fixed_pitch_known(n, generation + 1);
        }
        assert_eq!(CALLS.load(Relaxed) - again, first, "a new generation of the fonts asks again");
    }
}

#[cfg(test)]
mod printer_pixel_tests {
    use super::printer_pixel;

    /// The same page drawn 400, 1920 and 8192 pixels wide (A4, 595.3 pt) at the print scales 0.5, 0.85, 1 and 1.5: a 11 pt text is the same number of printer pixels (the em) and
    /// an advance of 6.5 pt the same number of printer pixels, whatever the picture's size; the sheet's zoom (50, 100, 150, 400 %) is not an input.
    #[test]
    fn the_em_in_printer_pixels_is_the_same_at_every_picture_size() {
        for s in [0.5f32, 0.85, 1.0, 1.5] {
            let em = |picture_px: f32| {
                let per_page_point = picture_px / 595.3;
                let ppp = per_page_point * s;
                (11.0 * ppp / printer_pixel(ppp, s), 6.5 * ppp / printer_pixel(ppp, s))
            };
            let reference = em(8192.0);
            for w in [400.0f32, 1920.0] {
                let got = em(w);
                assert!((got.0 / reference.0 - 1.0).abs() < 1e-4 && (got.1 / reference.1 - 1.0).abs() < 1e-4, "{w} px at {s}: {got:?} against {reference:?}");
            }
            assert!((reference.0 - 11.0 * s / 0.12).abs() < 1e-3 * reference.0, "the em is pt x print scale / 0.12 printer pixels: {reference:?}");
        }
    }
}

/// The feature that marks the font of a turned line (`turned_font`) with its Excel rotation angle (`1..=180`): no font has it, so the shaping does not change.
const TURNED_FEATURE: &str = "ibtn";

/// The font of a line turned by `rotation` (a cell's rotation 1 to 180): the cell's, marked (`TURNED_FEATURE`, value `rotation`) so that its advances are laid out as GDI lays out a font
/// with an escapement (`whole_point_advances`): the outline's, rounded to a printer pixel, not hinted, and at oblique angles shortened by GDI's integer-pixel origin placement (`oblique_step_px`).
fn turned_font(base: &Font, rotation: u8) -> Font {
    let mut font = base.clone();
    let mut features = base.features.tag_value_list().to_vec();
    if let Some((_, val)) = features.iter_mut().find(|(tag, _)| tag == TURNED_FEATURE) {
        *val = u32::from(rotation);
    } else {
        features.push((TURNED_FEATURE.into(), u32::from(rotation)));
    }
    font.features = FontFeatures(std::sync::Arc::new(features));
    font
}

fn turned_rotation(font: &Font) -> Option<u8> {
    font.features.tag_value_list().iter().find(|(tag, _)| tag == TURNED_FEATURE).and_then(|(_, v)| u8::try_from(*v).ok()).filter(|&r| r > 0)
}

/// Printer-pixel threshold (at 600 dpi) from which Windows GDI / Excel 365 shortens turned-glyph `lpDx` by 1 pixel at non-multiples of 45 degrees.
/// Measured Windows GDI exception (2026-12-11 user decision, board `d-189-lpdx`, `docs/rule/measuredConstantsRule.md`, GitHub issue #189):
/// kept in this single place; replace with the formula once the Windows GDI mechanism is found.
const TURNED_LPDX_SHORTEN_MIN_PX: f32 = 117.0;

/// The printer-pixel advance (`lpDx` of `EMR_EXTTEXTOUTW`) of a turned glyph before the oblique integer-pixel projection (`oblique_step_px`).
///
/// Measured Windows GDI / Excel 365 exception (2026-12-11 user decision, board `d-189-lpdx`, `docs/rule/measuredConstantsRule.md`, GitHub issue #189):
/// at angles that are not multiples of 45 degrees (`rotation % 45 != 0`; in Excel's `textRotation` encoding 0 = 0 deg, 45 = +45 deg, 90 = +90 deg, 135 = -45 deg, 180 = -90 deg),
/// advances up to 116 printer pixels stay `own_px` and advances from 117 printer pixels (`TURNED_LPDX_SHORTEN_MIN_PX`) upward are `own_px - 1.0`;
/// multiples of 45 degrees always stay `own_px`.
/// Measured on Windows 11 / Excel 365 (100% scale, 600 dpi, fresh Excel per cell) EMF `EMR_EXTTEXTOUTW` `lpDx` across 8, 10.5, 11, 12, 13, 14, 15, 16, 18 and 20 pt
/// (ＭＳ 明朝, 游ゴシック, メイリオ) and Windows GDI `GetTextExtentPoint32W` / `ScriptPlace` sweep (`lfHeight = -108..-117, -120, -125, -133, -150, -167, -200, -250, -300`,
/// `tasks/doc/reports/2026-12-11-189-emf.md`). No font table (`hdmx`/`VDMX`/`LTSH`/`gasp`/`EBLC`/`head`) explains the 116/117 boundary;
/// this reflects Windows GDI's internal behaviour and should be replaced with the exact formula once that mechanism is uncovered.
pub(crate) fn turned_lpdx_px(own_px: f32, rotation: u8) -> f32 {
    if own_px >= TURNED_LPDX_SHORTEN_MIN_PX && rotation % 45 != 0 {
        own_px - 1.0
    } else {
        own_px
    }
}

/// The advance along the text baseline (in printer pixels) of a glyph whose `EMR_EXTTEXTOUTW` `lpDx` is `advance_px` at Excel cell rotation `rotation` (`1..=180`):
/// GDI places each subsequent glyph at integer printer coordinates `(floor(lpDx * cos(theta)), floor(lpDx * sin(theta)))` using single-precision (`f32`) trigonometry
/// (`sinf(30 deg) == 0.5`, `cosf(60 deg) < 0.5`), so oblique lines shorten by `lpDx - hypot(floor(lpDx * cos), floor(lpDx * sin))` per glyph while 90 and 180 degrees keep `lpDx`
/// (GitHub issue #189, Excel 365 EMF `EMR_EXTTEXTOUTW` and PDF `Tc` across 5 typefaces, 5 sizes and 12 angles: `tasks/doc/reports/2026-12-11-189-emf.md`).
pub(crate) fn oblique_step_px(advance_px: f32, rotation: u8) -> f32 {
    if advance_px <= 0.0 || rotation == 0 || rotation % 90 == 0 {
        return advance_px;
    }
    let deg = if rotation < 90 { rotation } else { rotation - 90 };
    let rad = f32::from(deg) * std::f32::consts::PI / 180.0;
    let (sin, cos) = rad.sin_cos();
    (advance_px * cos).floor().hypot((advance_px * sin).floor())
}

/// Fixed-pitch Japanese half-width cell rule for a cell's font at the device's `ppem` (`fixed_pitch_cells`).
#[derive(Clone, Copy)]
struct FixedPitchCells {
    primary: FontId,
    /// `None` when `primary` itself is a fixed-pitch Japanese typeface; `Some(fallback)` when its first fallback is.
    fallback: Option<FontId>,
    half: u32,
}

impl FixedPitchCells {
    /// Half-width cell advance in device pixels when `c` is actually drawn by the fixed-pitch Japanese typeface.
    /// Characters missing from both `primary` and `fallback` (e.g. Arabic drawn via OS fallback such as Noto Sans Arabic
    /// when `Arial` resolves to Liberation Sans on Linux) must not be snapped to Japanese half-width cells (K0129).
    fn half_for(self, ts: &TextSystem, size_px: f32, c: char) -> Option<u32> {
        if crate::render::rich_text::joins(c) {
            return None;
        }
        let applies = match self.fallback {
            None => ts.advance(self.primary, px(size_px), c).is_ok(),
            Some(fallback) => ts.advance(self.primary, px(size_px), c).is_err() && ts.advance(fallback, px(size_px), c).is_ok(),
        };
        applies.then_some(self.half)
    }
}

/// Where a line's glyphs are laid out in a fixed-pitch Japanese typeface's half-width cells (`ibis_formats::font_digit::fixed_pitch_half_px`), at the device's `ppem`: the glyphs the
/// font has where it is such a typeface (ＭＳ ゴシック), or the glyphs the font lacks that its fixed-pitch Japanese fallback actually covers (a Calibri cell's kana in ＭＳ ゴシック,
/// `cell_font`); `None` where neither is such a typeface. (The glyphs are told by their characters, not by the face the shaping gives them: the text system's id of a face is the last
/// font that asked for it.)
fn fixed_pitch_cells(ts: &TextSystem, font: &Font, ppem: u32) -> Option<FixedPitchCells> {
    if ppem == 0 {
        return None;
    }
    let mut face = gpui_kit::font(font.family.clone());
    (face.weight, face.style) = (font.weight, font.style);
    let generation = crate::render::shape_view::fonts_generation();
    if fixed_pitch_known(&font.family, generation) {
        return Some(FixedPitchCells { primary: ts.resolve_font(&face), fallback: None, half: ppem.div_ceil(2) });
    }
    // The first fallback is the typeface Excel takes for the glyphs the font lacks (`cell_font`), the last the one this PC draws it with (itself where the PC has it).
    let fallbacks = font.fallbacks.as_ref()?.fallback_list();
    let (fallback, drawn) = (fallbacks.first()?, fallbacks.last()?);
    if !fixed_pitch_known(fallback, generation) {
        return None;
    }
    let mut fallback_face = gpui_kit::font(drawn.clone());
    (fallback_face.weight, fallback_face.style) = (font.weight, font.style);
    Some(FixedPitchCells { primary: ts.resolve_font(&face), fallback: Some(ts.resolve_font(&fallback_face)), half: ppem.div_ceil(2) })
}

/// Whether `family` is a fixed-pitch Japanese typeface (`ibis_formats::font_digit::is_fixed_pitch_japanese`), asked once for a typeface and a generation of the fonts. The answer is of the
/// name alone (GDI's class of the face it chooses for the name at weight 400, upright: the size, the weight and the slant of the cell are not inputs) and of what GDI and the tables know,
/// which changes when fonts are added (`fonts_generation`: a download of セットアップ, a font a document embeds) or GDI is switched off (a scenario), so both are in the key; an answer
/// of a past generation is not used. (A line asked this of GDI in each shaping made a zoom of the sheet 3 to 5 times slower than before #407 T14: 0.8.12.)
fn fixed_pitch_known(family: &str, generation: u64) -> bool {
    ibis_tls::thread_local! {
        // limit-ok: one entry per typeface name of the cells shown, and the table is emptied when the generation moves
        static KNOWN: std::cell::RefCell<(u64, std::collections::HashMap<(String, bool), bool>)> = std::cell::RefCell::new((0, std::collections::HashMap::new()));
    }
    let key = (family.trim().to_string(), ibis_formats::font_digit::gdi_available());
    KNOWN.with(|known| {
        let mut known = known.borrow_mut();
        if known.0 != generation {
            *known = (generation, std::collections::HashMap::new());
        }
        if let Some(fixed) = known.1.get(&key) {
            return *fixed;
        }
        let fixed = ibis_formats::font_digit::is_fixed_pitch_japanese(&key.0);
        known.1.insert(key, fixed);
        fixed
    })
}

/// What `whole_point_advances` takes to kern `text` in `font`, when the sheet is printed with the font's kerning (`Sheet::printed_kerned`) and the font is 游ゴシック.
fn kern_of<'a>(sheet: &Sheet, text: &'a str, font: &Font) -> Option<(&'a str, crate::render::font_metrics::YuFace)> {
    if *sheet.printed_kerned { kern_drawn(sheet, text, font) } else { None }
}

/// What it takes to kern the text as it is drawn: Excel for Windows draws a printed 游ゴシック text with the pairs closer (`し`と`て`) whether or not it broke the lines with them (`kern_of`;
/// GitHub issue #305: the issue's a9.xlsx A9 is 97.6 pt wide in its PDF, 99.4 pt without the kerning).
fn kern_drawn<'a>(sheet: &Sheet, text: &'a str, font: &Font) -> Option<(&'a str, crate::render::font_metrics::YuFace)> {
    if !*sheet.printed || !text.chars().any(kerns_the_text) {
        return None;
    }
    crate::render::font_metrics::YuFace::of(font.family.as_ref(), font.weight.0 >= 600.0).map(|face| (text, face))
}

/// Whether a character makes Excel for Windows kern a 游ゴシック text: Excel kerns no text of Latin letters alone ("AVAVAV", "Yu Gothic UI": A→V 7.2 pt at 11 pt, the advance), and all the
/// pairs of a text with one of these in it ("AV①AV", "Yuして": A→V 6.72, Y→u the font's kerning). They are the blocks of the symbols and of the Japanese characters: Arrows to Dingbats
/// (U+2190 – U+27BF; not General Punctuation, Letterlike Symbols, Number Forms, Latin, Greek, Cyrillic: é — × € ° ‥ … ‰ ℃ № Ⅰ Α А do not), CJK Radicals to CJK Compatibility, the
/// Unified Ideographs, the Compatibility Ideographs, the Compatibility Forms, the Halfwidth and Fullwidth Forms. Not the blocks the face has no glyphs for, which Excel draws in
/// another typeface (Hangul, Yi, CJK Extension A, the symbols above U+2900). Excel 365's PDFs of a character of each block (`kernexp*.xlsx`, 2026-12-09). Not modelled: ― † ※ of
/// General Punctuation kern the text too, where the other characters of their block do not.
fn kerns_the_text(c: char) -> bool {
    matches!(c as u32, 0x2190..=0x27bf | 0x2e80..=0x312f | 0x3190..=0x33ff | 0x4e00..=0x9fff | 0xf900..=0xfaff | 0xfe30..=0xfe4f | 0xff00..=0xffef)
}

struct Quad {
    rect: (f32, f32, f32, f32),
    color: Hsla,
}

/// A dashed line of a printed border: one path, and in a PDF one line with its dash pattern.
#[derive(Clone)]
struct DashedLine {
    /// Where it runs (pixels).
    points: Vec<(f32, f32)>,
    width: f32,
    color: Hsla,
    /// The lengths of its dashes and gaps in turn, and how far into them it starts (pixels).
    pattern: Vec<f32>,
    phase: f32,
}

fn on_pixels_bounds(r: Bounds<Pixels>, across_y: bool, scale_factor: f32) -> Bounds<Pixels> {
    let k = scale_factor;
    let (x0, y0, x1, y1) = (
        f32::from(r.origin.x) * k,
        f32::from(r.origin.y) * k,
        f32::from(r.origin.x + r.size.width) * k,
        f32::from(r.origin.y + r.size.height) * k,
    );
    let ((a0, a1), (c0, c1)) = if across_y { ((x0, x1), (y0, y1)) } else { ((y0, y1), (x0, x1)) };
    let (a0, a1) = (a0.round(), a1.round());
    // Anchor `c1` (the cell grid boundary edge) to `c1.round()`, matching `snap_fill`,
    // and step back by the integer pixel thickness `w_px`.
    let w_px = (c1 - c0 + 1e-3).round().max(1.0);
    let c1_snapped = c1.round();
    let (c0, c1) = (c1_snapped - w_px, c1_snapped);
    let ((x0, x1), (y0, y1)) = if across_y { ((a0, a1), (c0, c1)) } else { ((c0, c1), (a0, a1)) };
    Bounds::new(point(px(x0 / k), px(y0 / k)), size(px((x1 - x0) / k), px((y1 - y0) / k)))
}

fn snap_fill_bounds(r: Bounds<Pixels>, scale_factor: f32) -> Bounds<Pixels> {
    let k = scale_factor;
    let (x0, y0) = ((f32::from(r.origin.x) * k).round(), (f32::from(r.origin.y) * k).round());
    let (x1, y1) = ((f32::from(r.origin.x + r.size.width) * k).round(), (f32::from(r.origin.y + r.size.height) * k).round());
    Bounds::new(point(px(x0 / k), px(y0 / k)), size(px((x1 - x0) / k), px((y1 - y0) / k)))
}

/// Draw `sheet` from the frame's top-left corner. `print` leaves out the
/// grid lines, as Excel prints.
/// Screen zoom ratio (1.0 = 100%) corresponding to a worksheet pixel-per-EMU `scale`.
/// Printing (`ctx.print == true`) never applies screen zoom quantization (`1.0`).
pub(crate) fn screen_zoom_for_scale(scale: f32) -> f64 {
    scale as f64 * (ibis_doc_model::EMU_PER_INCH as f64 / crate::shell::editor::SHEET_PX_PER_INCH_AT_100 as f64)
}

/// The size in pixels of the window the sheet is drawn in (its cells and a screenful of columns and rows past them): `scale` is the pixels of an EMU.
/// A right to left sheet is turned over in this width (`Layout::mirrored`), and a pointer on it is turned back with it (`sheet_ui::cell_under`).
pub(crate) fn canvas_size(sheet: &Sheet, frame: EmuRect, scale: f32, res: &Resources) -> (f32, f32) {
    let zoom = if res.print { 1.0 } else { screen_zoom_for_scale(scale) };
    let extra_cols_px = if !res.print { 50.0 * (sheet.zoomed_default_column(zoom) as f32 * scale) } else { 0.0 };
    let extra_rows_px = if !res.print { 1000.0 * (sheet.zoomed_default_row(zoom) as f32 * scale) } else { 0.0 };
    // 限られたグリッド表示 (#273): the grid is only the used range and its margin.
    let limit = if res.print { None } else { super::limited_grid::limit_px(sheet, scale, res.grid_limit.get()) };
    // A right to left sheet has its columns' extent fixed (its columns and 50 more, `workspace_content`): column A is at the right end of it, the window is scrolled to there.
    let width = if sheet.right_to_left && !res.print && res.sheet_page_width.get() > 0 { (res.sheet_page_width.get() - frame.x).max(1) as f32 * scale } else { (frame.width as f32 * scale).max(extra_cols_px) };
    match limit {
        Some((lw, lh)) => (if sheet.right_to_left { width.max(lw) } else { lw }, lh),
        None => (width, (frame.height as f32 * scale).max(extra_rows_px)),
    }
}

pub fn sheet_element(sheet: &Arc<Sheet>, frame: EmuRect, scale: f32, res: &Resources) -> Div {
    let limit = if res.print { None } else { super::limited_grid::limit_px(sheet, scale, res.grid_limit.get()) };
    let (w, h) = canvas_size(sheet, frame, scale, res);
    let sheet_layout = cached_layout(sheet, scale, res);
    let px_per_point = EMU_PER_POINT as f32 * scale;
    let print_scale = res.print_scale.get() as f32;
    // Printed, a page shows its cells once: the text measured for the
    // layout is kept to be drawn (GPUI keeps the last frame's only).
    let keep_measured = res.print;
    let print = res.print;
    let line_room = if print { res.print_line_room.get() } else { 0.0 };
    // A right to left sheet (column A at the right edge) is laid out left to right and drawn turned over a vertical line (`Layout::mirrored`).
    // (Printed too: a page of such a sheet has its columns from the right, `ibis-office-app`'s `print_sheet` puts the page where it is turned over.)
    let direction = ibis_office_base::text_direction::Direction::from_right_to_left(sheet.right_to_left);
    let turned = direction.is_right_to_left();
    let pictures: Vec<_> = web_pictures(&sheet_layout, scale).into_iter().map(|((x, y, pw, ph), spec)| ((direction.span_left(x, pw, w), y, pw, ph), spec)).collect();
    let sheet = sheet.clone();
    let root = div().absolute().left_0().top_0().w(px(w)).h(px(h)).child(
        canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                let painting = crate::debug_timing::start();
                let scale_factor = window.scale_factor();
                let o = if print {
                    bounds.origin
                } else {
                    point(
                        px((f32::from(bounds.origin.x) * scale_factor).round() / scale_factor),
                        px((f32::from(bounds.origin.y) * scale_factor).round() / scale_factor),
                    )
                };
                // Printed, the clip reaches past the page's cells by `line_room` for the lines on the page's edges; all else is kept to the page.
                let reach = window.content_mask().bounds;
                let visible = Bounds::new(point(reach.origin.x + px(line_room), reach.origin.y + px(line_room)), size((reach.size.width - px(2.0 * line_room)).max(px(0.0)), (reach.size.height - px(2.0 * line_room)).max(px(0.0))));
                // The limited grid (#273, K0172): single clipped box for grid lines, fills, borders, and overflowing text.
                let grid_box = super::limited_grid::grid_clip_bounds(o, limit, w, turned, scale_factor);
                let visible = match grid_box {
                    Some(b) => visible.intersect(&b),
                    None => visible,
                };
                // The cells of a right to left sheet start at the right: what leans past the last column is past the page's left edge.
                let visible = if print && turned {
                    let past = (o.x - visible.origin.x).max(px(0.0));
                    Bounds::new(point(visible.origin.x + past, visible.origin.y), size((visible.size.width - past).max(px(0.0)), visible.size.height))
                } else {
                    visible
                };
                let page_mask = ContentMask { bounds: visible };
                let shown = |(x, y, w, h): (f32, f32, f32, f32)| {
                    let r = Bounds::new(point(o.x + px(x), o.y + px(y)), size(px(w), px(h)));
                    r.intersects(&visible).then_some(r)
                };
                // Printed, a line on the page's edge is drawn where it lies in the clip's `line_room` past the page (a hair line or a grid line on the page's
                // last grid line is all under it, [g, g + 1 printer pixel]: Excel's PDFs of `test/fixtures/office-truth/k0177/page-edge-borders.xlsx`, K0177).
                // (Above and below the page only: the cells right of a page's last column start on its edge and are the next page's.)
                let below_above = Bounds::new(point(visible.origin.x, reach.origin.y), size(visible.size.width, reach.size.height));
                let reach_shown = |(x, y, w, h): (f32, f32, f32, f32)| {
                    let r = Bounds::new(point(o.x + px(x), o.y + px(y)), size(px(w), px(h)));
                    r.intersects(&below_above).then_some(r)
                };
                let in_grid = |r: Bounds<Pixels>| match grid_box {
                    Some(b) => r.intersects(&b).then(|| r.intersect(&b)),
                    None => Some(r),
                };
                // What lies in the bands shown, relative to the sheet.
                let (top, bottom) = (f32::from(visible.top() - o.y), f32::from(visible.bottom() - o.y));
                let (left, right) = (f32::from(visible.left() - o.x), f32::from(visible.right() - o.x));
                // The parts of the layout for the rows shown.
                let parts = if turned {
                    // The view's right edge, from the sheet's start, is its left edge from the window's right.
                    let parts = sheet_layout.parts(top, bottom, direction.x(left, w));
                    parts.iter().map(|part| sheet_layout.mirrored(part, w)).collect()
                } else {
                    sheet_layout.parts(top, bottom, right)
                };
                // On the screen a border or grid line is a whole number of the
                // screen's pixels thick, the same at every place for a style
                // and zoom (#2): its far edge anchored to the integer-snapped
                // grid line (`c1.round()`) and its width rounded (at least one)
                // so borders, grid lines and cell fills share the exact same
                // integer pixel boundary with zero 1px gaps or overlaps.
                // Printed, lines stay where Excel prints them (the PDF has no pixels).
                let on_pixels = |r: Bounds<Pixels>, across_y: bool| -> Bounds<Pixels> {
                    if print {
                        return r;
                    }
                    on_pixels_bounds(r, across_y, scale_factor)
                };
                let snap_fill = |r: Bounds<Pixels>| -> Bounds<Pixels> {
                    if print {
                        return r;
                    }
                    snap_fill_bounds(r, scale_factor)
                };
                for &(rect, ref fill) in parts.iter().flat_map(|l| l.gradients.iter()) {
                    if let Some(r) = shown(rect) {
                        let r = snap_fill(r);
                        let (w, h) = (f32::from(r.size.width), f32::from(r.size.height));
                        let subpaths = &[vec![(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]];
                        crate::render::gradient::paint_gradient_mode(
                            window,
                            fill,
                            subpaths,
                            (w, h),
                            1.0,
                            false,
                            &|pts| pts.iter().map(|&(px_x, px_y)| point(r.origin.x + px(px_x), r.origin.y + px(px_y))).collect(),
                        );
                    }
                }
                for (is_grid, bands, quads) in parts.iter().map(|l| (true, &l.bands[1], &l.grid)).chain(parts.iter().map(|l| (false, &l.bands[0], &l.fills))) {
                    // (The printed grid lines in the clip with `line_room`, as the borders; the fills kept to the page.)
                    let mask = if print && is_grid { ContentMask { bounds: reach } } else { page_mask.clone() };
                    window.with_content_mask(Some(mask), |window| {
                    for i in bands.find(top, bottom + if print && is_grid { line_room } else { 0.0 }) {
                        let rect = quads[i as usize].rect;
                        if let Some(r) = (if print && is_grid && rect.2 > rect.3 { reach_shown(rect) } else if print && is_grid { shown(rect).map(|r| r.intersect(&visible)) } else { shown(rect) }).and_then(|r| if is_grid { in_grid(r) } else { Some(r) }) {
                            let r = if is_grid { on_pixels(r, r.size.width > r.size.height) } else { snap_fill(r) };
                            window.paint_quad(fill(r, quads[i as usize].color));
                        }
                    }
                    });
                }
                for (outline, color) in parts.iter().flat_map(|l| l.slanted_fills.iter()) {
                    let (x0, x1) = outline.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
                    let (y0, y1) = outline.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
                    if shown((x0, y0, x1 - x0, y1 - y0)).is_none() {
                        continue;
                    }
                    let points: Vec<_> = outline.iter().map(|&(x, y)| point(o.x + px(x), o.y + px(y))).collect();
                    if let Some(path) = polygon(&points, None, true) {
                        window.with_content_mask(Some(page_mask.clone()), |window| window.paint_path(path, *color));
                    }
                }
                if !print && sheet.grid_lines {
                    let color = hsla(opaque(ibis_doc_model::Rgb(GRID_COLOR)));
                    let zoom = screen_zoom_for_scale(scale);
                    let z_default_row = sheet.zoomed_default_row(zoom);
                    let z_default_col = sheet.zoomed_default_column(zoom);
                    let default_row_px = z_default_row as f32 * scale;
                    let default_col_px = z_default_col as f32 * scale;
                    let xs = &sheet_layout.column_offsets;
                    let ys = &sheet_layout.row_offsets;
                    let extra_cols = 50u32;
                    let extra_rows = 1000u32;
                    let base_max_row = (sheet.rows.len() as u32 + extra_rows).min(1_048_576);
                    let base_max_col = ((xs.len().saturating_sub(1) as u32) + extra_cols).min(16_384);

                    let y_of = |r: u32| -> f32 {
                        let len = ys.len();
                        let raw = if (r as usize) < len {
                            ys[r as usize] as f32 * scale
                        } else {
                            let last = ys.last().copied().unwrap_or(0);
                            (last + (r as usize - (len - 1)) as i64 * z_default_row) as f32 * scale
                        };
                        raw.round()
                    };
                    let x_of = |c: u32| -> f32 {
                        let len = xs.len();
                        let raw = if (c as usize) < len {
                            xs[c as usize] as f32 * scale
                        } else {
                            let last = xs.last().copied().unwrap_or(0);
                            (last + (c as usize - (len - 1)) as i64 * z_default_col) as f32 * scale
                        };
                        raw.round()
                    };

                    let base_bottom_y = y_of(base_max_row);
                    let base_right_x = x_of(base_max_col);

                    if bottom > base_bottom_y {
                        let first_r = base_max_row + 1;
                        let last_r = (base_max_row + ((bottom - base_bottom_y) / default_row_px.max(1.0)).ceil() as u32 + 2).min(1_048_576);
                        let w_extent = w.max(base_right_x);
                        for r in first_r..=last_r {
                            let y = y_of(r);
                            if y >= top - default_row_px && y <= bottom + default_row_px {
                                if let Some(rect) = shown((0.0, y - 1.0, w_extent, 1.0)).and_then(in_grid) {
                                    window.paint_quad(fill(on_pixels(rect, true), color));
                                }
                            }
                        }
                        let max_col_view = ((right.max(w_extent) / default_col_px.max(1.0)).ceil() as u32 + 2).min(16_384);
                        let seg_top = top.max(base_bottom_y);
                        let seg_bottom = bottom.min(y_of(last_r));
                        let seg_h = (seg_bottom - seg_top).max(0.0);
                        if seg_h > 0.0 {
                            for c in 1..=max_col_view {
                                let x = x_of(c);
                                // The columns past the sheet's are laid out as a left to right sheet's, then drawn turned over with the rest of it.
                                let at = if turned { direction.span_left(x - 1.0, 1.0, w) } else { x - 1.0 };
                                if at >= left - default_col_px && at <= right + default_col_px {
                                    if let Some(rect) = shown((at, seg_top, 1.0, seg_h)).and_then(in_grid) {
                                        window.paint_quad(fill(on_pixels(rect, false), color));
                                    }
                                }
                            }
                        }
                    }
                }
                // The spans of text running on past its cell: left, right,
                // top and bottom, relative to the sheet.
                let mut run_on: Vec<(f32, f32, f32, f32)> = Vec::new();
                window.with_content_mask(Some(page_mask.clone()), |window| {
                for layout in parts.iter() {
                // The text of the cells shown, laid out (measured) as they
                // are first shown: a long sheet's cells are not all
                // measured at once (a screenful is the first paint's).
                let cell_bands = layout.cell_bands.get_or_init(|| Bands::new(layout.cells.iter().map(|c| (c.rect.0, c.rect.1, c.rect.2 - c.rect.0, c.rect.3 - c.rect.1))));
                let found = cell_bands.find(top, bottom);
                shaped_texts_seen(found.len());
                // Fonts that came later (the browser version reads the downloaded fonts behind the first drawing, GitHub issue #157) change what a text measures.
                let ts_key = ((std::sync::Arc::as_ptr(window.text_system()) as usize as u64) ^ crate::render::shape_view::fonts_generation().wrapping_mul(0xA24B_AED4_963E_E407)).wrapping_mul(0x517C_C1B7_2722_0A95);
                {
                    let mut items = layout.items.borrow_mut();
                    if items.len() != layout.cells.len() {
                        items.resize_with(layout.cells.len(), || None);
                    }
                    let printed_mix = if *sheet.printed { 0xD1B5_4A32_D192_ED03u64 } else { 0 };
                    let measure = |text: &str, font: &Font, advances: Advances, size: f32| -> f32 {
                        let key = measured_key(text, font, size, advances) ^ ts_key;
                        // A text shaped before (the same characters, font and size, in this scale) keeps its width and
                        // shaping: the sheet's cells hold few different texts (a printed 5,000-page sheet shaped 590,000
                        // cells, 70 % of its export's time).
                        let cache_key = key ^ (px_per_point.to_bits() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ printed_mix ^ (print_scale.to_bits() as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93);
                        if let Some((width, line)) = shaped_text(cache_key) {
                            if keep_measured {
                                layout.measured.borrow_mut().insert(key, line);
                            }
                            return width;
                        }
                        let run = TextRun { len: text.len(), font: font.clone(), color: black(), background_color: None, underline: None, strikethrough: None };
                        let mut line = window.text_system().shape_line(SharedString::from(text.to_string()), px(size), &crate::render::shape_view::arabic_ligature_runs(text, &[run]), None);
                        // A stacked text's font asks for the vertical glyphs (`text_items`): put them where the text system's shaping did not (K0145).
                        if font.features.tag_value_list().iter().any(|(tag, value)| tag == "vert" && *value == 1) {
                            crate::render::vertical_text::use_vertical_glyphs(window.text_system(), &mut line);
                        }
                        whole_point_advances(&mut line, px_per_point, print_scale, *sheet.printed, !*sheet.printed, kern_of(&sheet, text, font), advances.map(|a| (text, a)), Some((window.text_system(), font)));
                        let width = f32::from(line.width);
                        let line = Rc::new(line);
                        keep_shaped_text(cache_key, width, line.clone());
                        if keep_measured {
                            layout.measured.borrow_mut().insert(key, line);
                        }
                        width
                    };
                    let measuring = crate::debug_timing::start();
                    let _device = DeviceScale::set(window.scale_factor());
                    for &i in &found {
                        let slot = &mut items[i as usize];
                        if slot.is_none() {
                            let mut out = Vec::new();
                            text_items_in(&layout.cells[i as usize], px_per_point, !*sheet.printed, &measure, &mut out);
                            *slot = Some(out);
                        }
                    }
                    crate::debug_timing::report("sheet paint: text measured", measuring);
                }
                let items = layout.items.borrow();
                let measured = layout.measured.borrow();
                // The hyperlinks of the cells shown: where their text is drawn is kept for the pointer (`link_text_at`).
                let links: Vec<&ibis_doc_model::Hyperlink> = if print || sheet.hyperlinks.is_empty() {
                    Vec::new()
                } else {
                    let rows = found.iter().map(|&i| layout.cell_ids[i as usize].0);
                    let (lo, hi) = (rows.clone().min().unwrap_or(0), rows.max().unwrap_or(0));
                    sheet.hyperlinks.iter().filter(|h| h.range.first_row <= hi && lo <= h.range.last_row).collect()
                };
                let mut link_polys: HashMap<(u32, u32), Vec<Vec<(f64, f64)>>> = HashMap::new();
                if !links.is_empty() {
                    for &i in &found {
                        let (r, c) = layout.cell_ids[i as usize];
                        if links.iter().any(|h| (h.range.first_row..=h.range.last_row).contains(&r) && (h.range.first_column..=h.range.last_column).contains(&c)) {
                            link_polys.insert((r, c), Vec::new());
                        }
                    }
                }
                let printed_mix = if *sheet.printed { 0xD1B5_4A32_D192_ED03u64 } else { 0 };
                for (ci, t) in found.iter().flat_map(|&i| items[i as usize].as_deref().unwrap_or(&[]).iter().map(move |t| (i as usize, t))) {
                    let Some(clip) = shown(t.clip) else { continue };
                    // A cell on the preceding or following printed page can touch `visible`'s edge by `f32` cancellation (`(a - b) + b`); skip a zero-area sliver so its text is not painted clipped onto the neighbouring page.
                    let overlap = clip.intersect(&visible);
                    if f32::from(overlap.size.width) <= 1e-2 || f32::from(overlap.size.height) <= 1e-2 {
                        continue;
                    }
                    // Shaped pieces, or room of a fixed width.
                    let shaped: Vec<Result<ShapedLine, f32>> = t
                        .pieces
                        .iter()
                        .map(|p| {
                            if let Some(a) = p.advance {
                                return Err(a);
                            }
                            let size = p.size;
                            let (piece_color, piece_strike) = match &p.run {
                                Some(r) => (r.color.unwrap_or(t.color), r.strike),
                                None => (t.color, t.strike),
                            };
                            let font = match &p.run {
                                Some(r) => &r.font,
                                None if p.plain => &t.plain,
                                None => &t.font,
                            };
                            let run = TextRun {
                                len: p.text.len(),
                                font: font.clone(),
                                color: piece_color,
                                background_color: None,
                                underline: None,
                                strikethrough: piece_strike.then(|| StrikethroughStyle { thickness: px((size / 14.0).max(0.5)), color: Some(piece_color) }),
                            };
                            let piece_advances = p.run.as_ref().map_or(t.advances, |r| r.advances);
                            let key = measured_key(&p.text, font, size, piece_advances) ^ ts_key;
                            // A printed 游ゴシック text is drawn kerned even where its lines were broken without (`kern_drawn`): that drawing is shaped on its own, not the measured line.
                            let draw_kern = kern_drawn(&sheet, &p.text, font);
                            let drawn_apart = draw_kern.is_some() && !*sheet.printed_kerned;
                            let cache_key = key ^ (px_per_point.to_bits() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ printed_mix ^ (print_scale.to_bits() as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93) ^ if drawn_apart { 0x2545_F491_4F6C_DD1D } else { 0 };
                            let cached_line = measured
                                .get(&key)
                                .filter(|l| !drawn_apart && l.text.as_ref() == p.text)
                                .cloned()
                                .or_else(|| {
                                    shaped_text(cache_key).filter(|(_, l)| l.text.as_ref() == p.text).map(|(_, l)| l)
                                });
                            Ok(match cached_line {
                                Some(line) => line.restyled(&[run]),
                                None => {
                                    let mut line = window.text_system().shape_line(SharedString::from(p.text.clone()), px(size), &crate::render::shape_view::arabic_ligature_runs(&p.text, &[run.clone()]), None);
                                    if run.font.features.tag_value_list().iter().any(|(tag, value)| tag == "vert" && *value == 1) {
                                        crate::render::vertical_text::use_vertical_glyphs(window.text_system(), &mut line);
                                    }
                                    whole_point_advances(&mut line, px_per_point, print_scale, *sheet.printed, !*sheet.printed, draw_kern, piece_advances.map(|a| (p.text.as_str(), a)), Some((window.text_system(), &run.font)));
                                    let width = f32::from(line.width);
                                    let rc = Rc::new(line);
                                    keep_shaped_text(cache_key, width, rc.clone());
                                    rc.restyled(&[run])
                                }
                            })
                        })
                        .collect();
                    let piece_width = |l: &Result<ShapedLine, f32>| match l {
                        Ok(l) => f32::from(l.width),
                        Err(a) => *a,
                    };
                    let total: f32 = shaped.iter().map(piece_width).sum();
                    let count = shaped.len();
                    let trailing = t.pieces.last().is_some_and(|p| p.advance.is_none() && p.text.ends_with(' '));
                    // A turned line is placed by its upright extent (`t.right - t.left`), not by the turned advances it is drawn with (`turned_font`).
                    let placed = if (1..=180).contains(&t.rotation) { t.right - t.left } else { total };
                    let (mut x, gap) = compute_text_x(t.align, t.left, t.right, placed, count, trailing, t.rotation, t.printed, px_per_point);
                    let d_px = 1.0 / window.scale_factor();
                    let (clip_left, clip_top, clip_w, clip_h) = t.clip;
                    let (start, end) = (x.max(clip_left), (x + total + gap * count.saturating_sub(1) as f32).min(clip_left + clip_w));
                    let is_angled = t.rotation >= 1 && t.rotation <= 180;
                    if let Some(polys) = link_polys.get_mut(&layout.cell_ids[ci]) {
                        let lines = shaped.iter().filter_map(|l| l.as_ref().ok());
                        let ascent = lines.clone().map(|l| f32::from(l.ascent)).fold(0.0, f32::max);
                        let descent = lines.map(|l| f32::from(l.descent)).fold(0.0, f32::max);
                        if ascent + descent > 0.0 {
                            let span = total + gap * count.saturating_sub(1) as f32;
                            let corners = [(0.0, -ascent), (span, -ascent), (span, descent), (0.0, descent)];
                            let (sin, cos) = if is_angled { text_angle(t.rotation).to_radians().sin_cos() } else { (0.0, 1.0) };
                            let (ox, oy) = if is_angled { (t.left, t.baseline) } else { (x, t.baseline) };
                            let turned: Vec<(f32, f32)> = corners.iter().map(|&(u, v)| (ox + u * cos - v * sin, oy + u * sin + v * cos)).collect();
                            let cut = clip_to_box(&turned, (clip_left, clip_top, clip_left + clip_w, clip_top + clip_h));
                            if cut.len() >= 3 {
                                polys.push(cut.iter().map(|&(a, b)| (a as f64 / scale as f64, b as f64 / scale as f64)).collect());
                            }
                        }
                    }
                    if !is_angled && (start < t.cell.0 - 0.5 || end > t.cell.1 + 0.5) {
                        run_on.push((start, end, clip_top, clip_top + clip_h));
                    }
                    let mask_bounds = if grid_box.is_some() { overlap } else { Bounds::new(clip.origin, clip.size) };
                    window.with_content_mask(Some(ContentMask { bounds: mask_bounds }), |window| {
                        if print && !is_angled && t.cell.1 <= left + 0.5 && end > left + 0.5 {
                            let bg_left = left.max(clip_left);
                            let bg_w = (end - bg_left).max(0.0);
                            if bg_w > 0.0 {
                                window.paint_quad(fill(
                                    Bounds::new(point(o.x + px(bg_left), o.y + px(clip_top)), size(px(bg_w), px(clip_h))),
                                    gpui_kit::white(),
                                ));
                            }
                        }
                        if is_angled {
                            let angle = text_angle(t.rotation).to_radians();
                            let (sin, cos) = angle.sin_cos();
                            let scale = window.scale_factor();
                            let x0 = t.left;
                            let y0 = t.baseline;
                            let mut x_along = 0.0;
                            for (p_idx, piece) in shaped.iter().enumerate() {
                                if let Ok(line) = piece {
                                    let p_size = t.pieces.get(p_idx).map_or(t.font_size, |p| p.size);
                                    for run in &line.runs {
                                        for glyph in &run.glyphs {
                                            let gx = x_along + f32::from(glyph.position.x);
                                            let gy = f32::from(glyph.position.y);
                                            let turned_x = o.x + px(x0 + gx * cos - gy * sin);
                                            let turned_y = o.y + px(y0 + gx * sin + gy * cos);
                                            let turned = point(turned_x, turned_y);
                                            let pivot = point(ScaledPixels(f32::from(turned.x) * scale), ScaledPixels(f32::from(turned.y) * scale));
                                            let transformation = TransformationMatrix::unit()
                                                .translate(pivot)
                                                .rotate(Radians(angle))
                                                .translate(point(ScaledPixels(-pivot.x.0), ScaledPixels(-pivot.y.0)));
                                            if let Some(c) = t.pieces.get(p_idx).and_then(|p| p.text.get(glyph.index..)).and_then(|t| t.chars().next()) {
                                        crate::render::glyph_text::note(run.font_id, glyph.id, turned, c);
                                    }
                                    let _ = window.paint_glyph_transformed(turned, run.font_id, glyph.id, px(p_size), t.color, transformation);
                                        }
                                    }
                                }
                                x_along += piece_width(piece);
                            }
                        } else {
                            let text_start_x = x;
                            // Spread text: each piece moved by its share of
                            // the room on a whole point (half up), as Excel.
                            let (mut natural, mut k) = (x, 0.0f32);
                            let mut piece_lines: Vec<(f32, f32, CellUnderline, Hsla)> = Vec::new();
                            for (pi, piece) in shaped.iter().enumerate() {
                                if let Some(r) = t.pieces.get(pi).and_then(|p| p.run.as_ref())
                                    && r.underline != CellUnderline::None
                                {
                                    piece_lines.push((x, piece_width(piece), r.underline, r.color.unwrap_or(t.color)));
                                }
                                if t.align == CellAlign::Distributed && gap > 0.0 {
                                    x = natural + (k * gap / px_per_point + 0.5 + 1e-3).floor() * px_per_point;
                                }
                                if let Ok(line) = piece {
                                    // A box the font's height, its top the ascent above the baseline.
                                    let origin = point(o.x + px(x), o.y + px(t.baseline) - line.ascent);
                                    // A PDF being written copies the glyphs as the characters asked for, not as the characters their glyph ids reverse-map to (a stand-in for a
                                    // proportional typeface draws オ, （ and １ with the glyphs of ｵ, ( and 1): painted where `paint` puts them, each noted (`glyph_text`).
                                    let text = t.pieces.get(pi).map(|p| p.text.as_str());
                                    let (piece_color, piece_strike) = match t.pieces.get(pi).and_then(|p| p.run.as_ref()) {
                                        Some(r) => (r.color.unwrap_or(t.color), r.strike),
                                        None => (t.color, t.strike),
                                    };
                                    if t.stacked_rotate {
                                        for r in &line.runs {
                                            for g in &r.glyphs {
                                                let at = point(origin.x + g.position.x, origin.y + line.ascent + g.position.y);
                                                if let Some(c) = text.and_then(|s| s.get(g.index..)).and_then(|s| s.chars().next()) {
                                                    crate::render::glyph_text::note(r.font_id, g.id, at, c);
                                                    let _ = crate::render::vertical_text::paint_stacked_rotated_90_glyph(
                                                        window,
                                                        at,
                                                        r.font_id,
                                                        g.id,
                                                        c,
                                                        f32::from(line.font_size),
                                                        piece_color,
                                                    );
                                                }
                                            }
                                        }
                                    } else if crate::render::glyph_text::recording()
                                        && !piece_strike
                                        && let Some(text) = text
                                        && text.chars().any(|c| ('\u{3000}'..='\u{ffef}').contains(&c))
                                        && line.runs.iter().all(|r| r.glyphs.iter().all(|g| !g.is_emoji))
                                    {
                                        for r in &line.runs {
                                            for g in &r.glyphs {
                                                let at = point(origin.x + g.position.x, origin.y + line.ascent + g.position.y);
                                                if let Some(c) = text.get(g.index..).and_then(|t| t.chars().next()) {
                                                    crate::render::glyph_text::note(r.font_id, g.id, at, c);
                                                }
                                                let _ = window.paint_glyph(at, r.font_id, g.id, line.font_size, piece_color);
                                            }
                                        }
                                    } else {
                                        line.paint(origin, line.ascent + line.descent, TextAlign::Left, None, window, cx).ok();
                                    }
                                } else if let Some((on, tick, descent)) = t.checkbox {
                                    // The box stands on the bottom of the text's line (the baseline and the font's descent below it): Excel's
                                    // boxes at 6, 12 and 18 pt are 0.26 em lower than one standing on the baseline, the descent of the font.
                                    let bottom = t.baseline + descent;
                                    paint_checkbox(window, point(o.x + px(x), o.y + px(bottom)), t.font_size, on, t.color, tick);
                                    // Where the box is, for the pointer (`checkbox_at`): sheet-local EMU, as the hyperlink text's.
                                    let (r, c) = layout.cell_ids[ci];
                                    CHECKBOX_BOX.with(|m| {
                                        let mut m = m.borrow_mut();
                                        if m.len() > LINK_TEXT_MAX {
                                            m.clear();
                                        }
                                        let s = scale as f64;
                                        m.insert((Arc::as_ptr(&sheet) as usize, r, c), (x as f64 / s, (bottom - t.font_size) as f64 / s, (x + t.font_size) as f64 / s, bottom as f64 / s));
                                    });
                                }
                                x += piece_width(piece) + gap;
                                natural += piece_width(piece);
                                k += 1.0;
                            }
                            let pad = CELL_PADDING_PT * px_per_point;
                            let font_pt = t.font_size / px_per_point;
                            let u_off_pt = (0.75 + (font_pt - 11.0) / 9.0).max(0.75);
                            let u_offset = u_off_pt * px_per_point;
                            let snap = |val: Pixels| px((f32::from(val) * window.scale_factor()).round() / window.scale_factor());
                            let u_y = snap(o.y + px(t.baseline + u_offset));
                            // Printed, as Excel does (its PDFs of xlsx-XFNT, Calibri 11 and 20 pt): the lines are the
                            // font's underline thickness (Calibri's 0.0654 em) down to whole sheet points, at least 1,
                            // the top the font's underline position (0.1133 em, 游ゴシック's 0.1001 for East Asian
                            // text) rounded to whole points below the baseline; a double underline's second line is
                            // at twice that position (rounded down) and its first two thicknesses above it (Excel's
                            // PDFs at 11 and 20 pt, Calibri and East Asian text).
                            let has_east_asian = t.pieces.iter().any(|p| !p.text.is_ascii());
                            let printed = print.then(|| {
                                let em = if has_east_asian { 0.1001 } else { 0.1133 };
                                let thick = ((font_pt * 0.0654).floor().max(1.0)) * px_per_point;
                                let top = o.y + px(t.baseline + (font_pt * em).round() * px_per_point);
                                let second = o.y + px(t.baseline + (font_pt * 2.0 * em + 1e-3).floor() * px_per_point);
                                (thick, top, second)
                            });
                            match t.underline {
                                CellUnderline::None => {}
                                CellUnderline::Single if printed.is_some() => {
                                    let (thick, top, _) = printed.unwrap();
                                    let x = o.x + px(text_start_x);
                                    window.paint_quad(fill(Bounds::new(point(x, top), size(px(total), px(thick))), t.color));
                                }
                                CellUnderline::Double if printed.is_some() => {
                                    let (thick, _, second) = printed.unwrap();
                                    let x = o.x + px(text_start_x);
                                    window.paint_quad(fill(Bounds::new(point(x, second - px(2.0 * thick)), size(px(total), px(thick))), t.color));
                                    window.paint_quad(fill(Bounds::new(point(x, second), size(px(total), px(thick))), t.color));
                                }
                                CellUnderline::Single => {
                                    let x = snap(o.x + px(text_start_x));
                                    let r = Bounds::new(point(x, u_y), size(px(total), px(d_px)));
                                    window.paint_quad(fill(r, t.color));
                                }
                                CellUnderline::Double => {
                                    let x = snap(o.x + px(text_start_x));
                                    let y2 = u_y;
                                    let y1 = y2 - px(2.0 * d_px);
                                    let r1 = Bounds::new(point(x, y1), size(px(total), px(d_px)));
                                    let r2 = Bounds::new(point(x, y2), size(px(total), px(d_px)));
                                    window.paint_quad(fill(r1, t.color));
                                    window.paint_quad(fill(r2, t.color));
                                }
                                CellUnderline::SingleAccounting => {
                                    let lx = snap(o.x + px(t.cell.0 + pad));
                                    let rx = snap(o.x + px(t.cell.1 - pad));
                                    let lw = (rx - lx).max(px(0.0));
                                    let acc_baseline = t.baseline + 3.5 * px_per_point;
                                    let y2 = snap(o.y + px(acc_baseline + u_offset));
                                    let y = y2 - px(2.0 * d_px);
                                    let r = Bounds::new(point(lx, y), size(lw, px(d_px)));
                                    window.paint_quad(fill(r, t.color));
                                }
                                CellUnderline::DoubleAccounting => {
                                    let lx = snap(o.x + px(t.cell.0 + pad));
                                    let rx = snap(o.x + px(t.cell.1 - pad));
                                    let lw = (rx - lx).max(px(0.0));
                                    let acc_baseline = t.baseline + 3.5 * px_per_point;
                                    let y2 = snap(o.y + px(acc_baseline + u_offset));
                                    let y1 = y2 - px(2.0 * d_px);
                                    let r1 = Bounds::new(point(lx, y1), size(lw, px(d_px)));
                                    let r2 = Bounds::new(point(lx, y2), size(lw, px(d_px)));
                                    window.paint_quad(fill(r1, t.color));
                                    window.paint_quad(fill(r2, t.color));
                                }
                            }
                            let sf = window.scale_factor();
                            let u_y2 = px((f32::from(o.y + px(t.baseline + u_offset)) * sf).round() / sf);
                            for (lx, lw, kind, color) in piece_lines {
                                let x = px((f32::from(o.x + px(lx)) * sf).round() / sf);
                                let double = matches!(kind, CellUnderline::Double | CellUnderline::DoubleAccounting);
                                window.paint_quad(fill(Bounds::new(point(x, u_y2), size(px(lw), px(d_px))), color));
                                if double {
                                    window.paint_quad(fill(Bounds::new(point(x, u_y2 - px(2.0 * d_px)), size(px(lw), px(d_px))), color));
                                }
                            }
                        }
                    });
                }
                if !link_polys.is_empty() {
                    let key = Arc::as_ptr(&sheet) as usize;
                    LINK_TEXT.with(|m| {
                        let mut m = m.borrow_mut();
                        if m.len() > LINK_TEXT_MAX {
                            m.clear();
                        }
                        // A pane that shows none of a cell's text (the other side of a frozen row or column, scrolled away) draws
                        // nothing of it, but the text is still where the pane that shows it put it (sheet-local, not window-local):
                        // only a pane that drew some of it writes.
                        for ((r, c), polys) in link_polys.into_iter().filter(|(_, polys)| !polys.is_empty()) {
                            m.insert((key, r, c), polys);
                        }
                    });
                }
                }
                });
                let sheets_end = (print && turned).then(|| {
                    // The page's left edge of a right to left sheet, with the room of the lines on it.
                    let left = o.x - px(line_room);
                    ContentMask { bounds: Bounds::new(point(left, reach.origin.y), size((reach.right() - left).max(px(0.0)), reach.size.height)) }
                });
                window.with_content_mask(sheets_end.or_else(|| grid_box.map(|_| page_mask.clone())), |window| {
                for (q, &rows) in parts.iter().flat_map(|l| l.bands[2].find(top, bottom + if print { line_room } else { 0.0 }).into_iter().map(move |i| (&l.borders[i as usize], &l.border_rows[i as usize]))) {
                    if print && !border_on_page(rows, (top, bottom)) {
                        continue;
                    }
                    // A page's line is drawn whole, half of it over the page's edge, wherever the window's pixels end the page's band (a line within its own thickness of
                    // the band counts: the band of page 5 of `test/fixtures/office-truth/189-custom-rows/cr-3.xlsx` ended above the top of its last row's line).
                    let (x, y, w, h) = q.rect;
                    let r = if print { shown((x, y - h, w, 3.0 * h)).or_else(|| reach_shown(q.rect)).map(|_| Bounds::new(point(o.x + px(x), o.y + px(y)), size(px(w), px(h)))) } else { shown(q.rect) };
                    if let Some(r) = r {
                        window.paint_quad(fill(on_pixels(r, true), q.color));
                    }
                }
                for q in parts.iter().flat_map(|l| l.bands[3].find(top, bottom).into_iter().map(move |i| &l.vertical_borders[i as usize])) {
                    let (x, y, w, h) = q.rect;
                    let (middle, row) = (x + w / 2.0, y + h / 2.0);
                    if run_on.iter().any(|&(l, r, t, b)| l < middle && middle < r && t < row && row < b) {
                        continue;
                    }
                    let r = if print { shown((x - w, y, 3.0 * w, h)).map(|_| Bounds::new(point(o.x + px(x), o.y + px(y)), size(px(w), px(h)))) } else { shown(q.rect) };
                    if let Some(r) = r {
                        window.paint_quad(fill(on_pixels(r, false), q.color));
                    }
                }
                for (outline, pen, color) in parts.iter().flat_map(|l| l.diagonal_shapes.iter()) {
                    let (x0, x1) = outline.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
                    let (y0, y1) = outline.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
                    if shown((x0, y0, x1 - x0, y1 - y0)).is_none() {
                        continue;
                    }
                    let points: Vec<_> = outline.iter().map(|&(x, y)| point(o.x + px(x), o.y + px(y))).collect();
                    if let Some(path) = polygon(&points, None, true) {
                        window.paint_path(path, *color);
                    }
                    if *pen > 0.0
                        && let Some(path) = polygon(&points, Some(px(*pen)), true)
                    {
                        window.paint_path(path, *color);
                    }
                }
                for line in parts.iter().flat_map(|l| l.dashed_lines.iter()) {
                    let (x0, x1) = line.points.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
                    let (y0, y1) = line.points.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
                    if shown((x0, y0, x1 - x0, y1 - y0)).is_none() {
                        continue;
                    }
                    let moved: Vec<_> = line.points.iter().map(|&(x, y)| point(o.x + px(x), o.y + px(y))).collect();
                    if let Some(path) = crate::render::shape_view::dashed_line_path(&moved, px(line.width), &line.pattern, line.phase) {
                        window.paint_path(path, line.color);
                    }
                }
                for (a, b, width, color) in parts.iter().flat_map(|l| l.diagonals.iter()) {
                    let rect = (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs());
                    if shown(rect).is_none() {
                        continue;
                    }
                    // Not clipped to the cell: Excel's thick line ends run
                    // past the corners.
                    let ends = [point(o.x + px(a.0), o.y + px(a.1)), point(o.x + px(b.0), o.y + px(b.1))];
                    if let Some(path) = polygon(&ends, Some(px(width.max(1.0 / window.scale_factor()))), false) {
                        window.paint_path(path, *color);
                    }
                }
                for (p1, p2, p3, color) in parts.iter().flat_map(|l| l.comments.iter()) {
                    let tri = [
                        point(o.x + px(p1.0), o.y + px(p1.1)),
                        point(o.x + px(p2.0), o.y + px(p2.1)),
                        point(o.x + px(p3.0), o.y + px(p3.1)),
                    ];
                    if let Some(path) = polygon(&tri, None, true) {
                        window.paint_path(path, *color);
                    }
                }
                });
                crate::debug_timing::report("sheet paint", painting);
            },
        )
        .absolute()
        .size_full(),
    );
    if pictures.is_empty() {
        return root;
    }
    // The pictures IMAGE shows, over the cells (their text is not drawn).
    root.child(
        canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                let o = bounds.origin;
                let visible = window.content_mask().bounds;
                let mut waiting = false;
                for (rect, spec) in &pictures {
                    let cell = Bounds::new(point(o.x + px(rect.0), o.y + px(rect.1)), size(px(rect.2), px(rect.3)));
                    if !cell.intersects(&visible) || rect.2 < 2.0 || rect.3 < 2.0 {
                        continue;
                    }
                    let (cw, ch) = (rect.2 - 1.0, rect.3 - 1.0);
                    // The picture is decoded at the size the cell shows it at (a photograph of 12 million pixels in a cell is not made at its own size, #323): its stored size, from its header,
                    // gives the place it takes, which is what is asked for.
                    let stored = crate::render::web_image::stored_size(&spec.source).map(|(w, h)| (w as f32, h as f32));
                    let shown = stored.map(|(iw, ih)| {
                        let (w, h, _, _) = picture_box(spec, (iw, ih), (cw, ch), px_per_point);
                        let scale = window.scale_factor();
                        (((w * scale).ceil() as u32).max(1), ((h * scale).ceil() as u32).max(1))
                    });
                    match crate::render::web_image::poll_at(&spec.source, shown, cx) {
                        crate::render::web_image::Poll::Pending => waiting = true,
                        crate::render::web_image::Poll::Failed => {}
                        crate::render::web_image::Poll::Ready(image) => {
                            // (The picture may have been made smaller than it is stored: the layout is by the stored size.)
                            let natural = image.size(0);
                            let (iw, ih) = stored.unwrap_or((natural.width.0 as f32, natural.height.0 as f32));
                            if iw <= 0.0 || ih <= 0.0 {
                                continue;
                            }
                            let (w, h, dx, dy) = picture_box(spec, (iw, ih), (cw, ch), px_per_point);
                            let area = Bounds::new(point(o.x + px(rect.0), o.y + px(rect.1)), size(px(cw), px(ch)));
                            let at = Bounds::new(point(o.x + px(rect.0 + dx), o.y + px(rect.1 + dy)), size(px(w), px(h)));
                            let _ = body_picture::paint(window, area, at, Corners::default(), image, 0, false);
                        }
                    }
                }
                if waiting {
                    crate::shell::frame_stats::count("sheet_pictures_waiting");
                    window.request_animation_frame();
                }
            },
        )
        .absolute()
        .size_full(),
    )
}

/// Where a picture of IMAGE goes in its cell of `cw` x `ch` pixels, from the cell's left and top: its width and
/// height and the offset of its left and top. `natural` is the picture's own size in pixels (96 to the inch),
/// `px_per_point` the screen pixels in a point.
fn picture_box(spec: &ibis_calc::eval::ImageSpec, natural: (f32, f32), (cw, ch): (f32, f32), px_per_point: f32) -> (f32, f32, f32, f32) {
    let (iw, ih) = natural;
    // A pixel of the picture is 0.75 point.
    let own = |w: f32, h: f32| (w * 0.75 * px_per_point, h * 0.75 * px_per_point);
    match spec.sizing {
        // Fills the cell, the proportions not kept.
        1 => (cw, ch, 0.0, 0.0),
        // Its own size, from the cell's corner (what is past the cell is cut).
        2 => {
            let (w, h) = own(iw, ih);
            (w, h, 0.0, 0.0)
        }
        // The height and width given.
        3 => {
            let (w, h) = own(spec.width as f32, spec.height as f32);
            (w, h, 0.0, 0.0)
        }
        // As large as fits the cell with its proportions, in the middle.
        _ => {
            let k = (cw / iw).min(ch / ih);
            let (w, h) = (iw * k, ih * k);
            (w, h, (cw - w) / 2.0, (ch - h) / 2.0)
        }
    }
}

/// The cells' places in pixels from the sheet's corner, with what each shows.
fn web_pictures(layout: &SheetLayout, scale: f32) -> Vec<((f32, f32, f32, f32), ibis_calc::eval::ImageSpec)> {
    if layout.images.is_empty() {
        return Vec::new();
    }
    let sheet = layout.sheet();
    let (xs, ys) = (&layout.column_offsets, &layout.row_offsets);
    let x = |c: u32| xs[(c as usize).min(xs.len() - 1)] as f32 * scale;
    let y = |r: u32| ys[(r as usize).min(ys.len() - 1)] as f32 * scale;
    layout
        .images
        .iter()
        .map(|((row, column), image)| {
            let range = sheet.merge_at(*row, *column).unwrap_or(CellRange { first_row: *row, first_column: *column, last_row: *row, last_column: *column });
            let (x0, y0) = (x(range.first_column), y(range.first_row));
            ((x0, y0, x(range.last_column + 1) - x0, y(range.last_row + 1) - y0), image.clone())
        })
        .collect()
}

ibis_tls::thread_local! {
    /// Layouts of the sheets drawn lately, by the sheet, the scale and
    /// whether printed: GPUI draws the whole window again on every scroll.
    static LAYOUTS: std::cell::RefCell<Vec<CachedLayout>> = const { std::cell::RefCell::new(Vec::new()) };
    pub static PRINT_REGIONS: std::cell::RefCell<Vec<(LayoutKey, std::sync::Weak<Sheet>, Vec<EmuRect>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// How many layouts are kept (the scenarios use it).
pub fn layouts_kept() -> usize {
    LAYOUTS.with(|cache| cache.borrow().len())
}

/// For the tests (#401 H2): how many parts of the screen's layouts are kept, over every layout kept (`SheetLayout::parts`), and how many lines are kept shaped for measuring (`SHAPED_TEXTS`).
pub fn kept_counts() -> (usize, usize) {
    let parts = LAYOUTS.with(|cache| cache.borrow().iter().map(|(_, _, l)| l.parts.borrow().len()).sum());
    (parts, SHAPED_TEXTS.with(|c| c.borrow().iter().map(|g| g.len()).sum()))
}

/// Forget the layouts kept: they hold their sheets, so that an edit would copy every cell of a big sheet before changing one (the layout of the changed sheet is made again at the next draw).
pub fn release_layouts() {
    LAYOUTS.with(|cache| cache.borrow_mut().clear());
    LINK_TEXT.with(|m| m.borrow_mut().clear());
    PRINT_REGIONS.with(|cache| cache.borrow_mut().clear());
    SHAPED_TEXTS.with(|cache| cache.borrow_mut().iter_mut().for_each(|g| g.clear()));
    SHAPED_TEXTS_LIMIT.with(|l| l.set(SHAPED_TEXTS_MIN));
    SHAPED_TEXTS_HELD.with(|h| h.set(0));
    super::sheet_ui::clear_header_cache();
}

/// The text displayed for a cell on screen: evaluates show_formulas and show_zeros.
pub(crate) fn cell_shown_text(sheet: &Sheet, cell: &ibis_doc_model::SheetCell) -> String {
    if let Some(formula) = sheet.show_formulas.then(|| sheet.shown_formula(cell)).flatten() {
        formula
    } else if *sheet.calc_waiting && cell.formula.is_some() && matches!(cell.value, ibis_doc_model::CellValue::Empty) {
        // A formula with no value yet, while the sheets it may refer to are read (GitHub issue #418, T15, D5): not shown as empty or as 0.
        crate::shell::i18n::text("xlsx.cell.calculating").to_string()
    } else if !sheet.show_zeros && matches!(cell.value, ibis_doc_model::CellValue::Number(n) if n == 0.0) {
        String::new()
    } else {
        cell.text.clone()
    }
}

/// A layout by its key (the sheet's address, the scale's bits and whether
/// printed), with the sheet it was made for.
pub(crate) type LayoutKey = (usize, usize, usize, u32, bool, u64, i64, u64);
type CachedLayout = (LayoutKey, Arc<Sheet>, Rc<SheetLayout>);

/// How many layouts to keep (a workbook's sheets at a zoom or two).
pub const CACHED_LAYOUTS: usize = 8;

pub fn layout_key(sheet: &Arc<Sheet>, scale: f32, res: &Resources) -> LayoutKey {
    // Keyed by the cell content generation so zoom changes on `Sheet`
    // retain cached layouts across zoom levels.
    let breaks = res.print_breaks.borrow();
    let breaks_key = breaks.0.iter().chain(&breaks.1).fold(breaks.0.len() as i64, |h, v| h.wrapping_mul(31).wrapping_add(*v));
    drop(breaks);
    (sheet.cells.content_id(), Arc::as_ptr(sheet) as usize, res.layout_generation.wrapping_add((crate::render::shape_view::fonts_generation() as usize).wrapping_mul(0x9E37_79B1)), scale.to_bits(), res.print, res.print_scale.get().to_bits(), breaks_key, crate::render::web_image::generation())
}

fn cached_layout(sheet: &Arc<Sheet>, scale: f32, res: &Resources) -> Rc<SheetLayout> {
    let key = layout_key(sheet, scale, res);
    LAYOUTS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(i) = cache.iter().position(|(k, _, _)| *k == key) {
            let entry = cache.remove(i);
            let layout = entry.2.clone();
            cache.push(entry);
            return layout;
        }
        // Conditional formats: the sheet drawn with them applied
        // (the same at every zoom: kept apart, and worked out ahead).
        let started = crate::debug_timing::start();
        let applied = super::conditional::applied(sheet);
        crate::debug_timing::report("sheet conditional formats", started);
        let started = crate::debug_timing::start();
        let layout = Rc::new(SheetLayout::new(sheet.clone(), applied, scale, res));
        crate::debug_timing::report(&format!("sheet layout base ({} cells)", sheet.cells.len()), started);
        if cache.len() >= CACHED_LAYOUTS {
            cache.remove(0);
        }
        cache.push((key, sheet.clone(), layout.clone()));
        layout
    })
}

/// What a layout holds: the whole sheet (printed: a page is drawn once),
/// the grid lines and comment marks only (the screen's base), or the
/// cells of the rows from the first up to the second (the screen's parts).
#[derive(Clone, Copy, PartialEq)]
enum Part {
    All,
    Base,
    Rows(u32, u32),
}

/// How many rows a part of the screen's layout holds.
const PART_ROWS: u32 = 64;

/// How many parts of the screen's layout a sheet keeps at most (#401): a screen shows one to a few (a 4K window at 100% shows about 100 rows, two parts or three), the
/// panes of a frozen or split sheet a few more; the others drawn lately are kept up to this many, for scrolling back a little.
const PARTS_KEPT: usize = 12;

/// What laying out takes from the resources: whether printed, and the
/// fonts of the sheet's formats (by index; the last for a missing one).
struct LayoutContext {
    print: bool,
    print_scale: f64,
    breaks: Arc<(Vec<i64>, Vec<i64>)>,
    fonts: Vec<CellFont>,
    sheets: HashMap<String, Arc<Sheet>>,
    /// The cells that show a picture from an address (IMAGE): their text (the file's `#VALUE!`) is not drawn.
    images: HashMap<(u32, u32), String>,
    /// The last column the styles of the file's `<col style>` (`Sheet::column_styles`) are drawn to in the cells no one wrote; 0: none. On the screen, a screenful past the sheet's columns;
    /// printed, the last column the text of a cell reaches.
    column_style_to: std::cell::Cell<u32>,
}

impl LayoutContext {
    fn font(&self, style: u32) -> CellFont {
        self.fonts.get(style as usize).or(self.fonts.last()).cloned().expect("the default font")
    }
}

/// A sheet laid out at a scale: on the screen, the rows laid out as they
/// are first shown (a zoom or a sheet changed lays out a screenful, not
/// the whole sheet); printed, all at once.
struct SheetLayout {
    source: Arc<Sheet>,
    applied: super::conditional::Applied,
    scale: f32,
    context: LayoutContext,
    base: Rc<Layout>,
    /// Cumulative column and row offsets in EMU, matching `source`.
    column_offsets: std::sync::Arc<[i64]>,
    row_offsets: std::sync::Arc<[i64]>,
    /// Each row's top, and the bottom of the last, in pixels.
    row_tops: Vec<f32>,
    /// Merged ranges' first and last rows.
    merges: Vec<(u32, u32)>,
    /// The parts by their index, each with the last column its empty cells of a column style go to (`LayoutContext::column_style_to`): it grows as the view is scrolled to the right.
    parts: std::cell::RefCell<HashMap<u32, (u32, Rc<Layout>)>>,
    /// When each part was last drawn (`uses`, counted up at every `parts`): the parts drawn longest ago are let go past `PARTS_KEPT` (#401).
    part_uses: std::cell::RefCell<HashMap<u32, u64>>,
    uses: std::cell::Cell<u64>,
    /// The pictures IMAGE shows in cells.
    images: Vec<((u32, u32), ibis_calc::eval::ImageSpec)>,
    /// A right to left sheet's parts turned over to be drawn (`Layout::mirrored`), by the part (kept so that it stays the same one) and the width.
    mirrored: std::cell::RefCell<Vec<(Rc<Layout>, u32, Rc<Layout>)>>,
}

impl SheetLayout {
    fn new(source: Arc<Sheet>, applied: super::conditional::Applied, scale: f32, res: &Resources) -> Self {
        let sheet: &Sheet = match applied.as_ref() {
            Some((s, _)) => s,
            None => &source,
        };
        let fonts = sheet_fonts(sheet, res);
        // What the calculation asked IMAGE for, of the cells that still hold a formula.
        let images: Vec<((u32, u32), ibis_calc::eval::ImageSpec)> = source.web_images.iter().filter(|((r, c), _)| source.cell(*r, *c).is_some_and(|x| x.formula.is_some())).map(|(k, v)| (*k, v.clone())).collect();
        let context = LayoutContext { print: res.print, print_scale: res.print_scale.get(), breaks: res.print_breaks.borrow().clone(), fonts, sheets: res.sheets.clone(), images: images.iter().map(|(k, i)| (*k, i.source.clone())).collect(), column_style_to: std::cell::Cell::new(column_style_to(sheet, &source, res)) };
        let zoom = if res.print { 1.0 } else { screen_zoom_for_scale(scale) };
        let column_offsets = if res.print { sheet.column_offsets() } else { sheet.zoomed_column_offsets(zoom) };
        let row_offsets = if res.print { sheet.row_offsets() } else { sheet.zoomed_row_offsets(zoom) };
        let row_tops = row_offsets
            .iter()
            .map(|&y| {
                let raw = y as f32 * scale;
                if res.print { raw } else { raw.round() }
            })
            .collect();
        let merges = sheet.merges.iter().map(|m| (m.first_row, m.last_row)).collect();
        let overlay = applied.as_ref().as_ref().map(|(_, o)| o);
        let part = if res.print { Part::All } else { Part::Base };
        let base = Rc::new(layout(sheet, scale, &context, overlay, part));
        Self { source: source.clone(), applied: applied.clone(), scale, context, base, column_offsets, row_offsets, row_tops, merges, parts: Default::default(), part_uses: Default::default(), uses: Default::default(), images, mirrored: Default::default() }
    }

    /// `part` turned over a vertical line in a window `width` wide (a right to left sheet: column A at the right edge), made once for the width.
    fn mirrored(&self, part: &Rc<Layout>, width: f32) -> Rc<Layout> {
        let mut kept = self.mirrored.borrow_mut();
        if let Some((_, _, turned)) = kept.iter().find(|(p, w, _)| Rc::ptr_eq(p, part) && *w == width.to_bits()) {
            return turned.clone();
        }
        // The parts the layout no longer holds are let go.
        let live: Vec<Rc<Layout>> = std::iter::once(self.base.clone()).chain(self.parts.borrow().values().map(|(_, l)| l.clone())).collect();
        kept.retain(|(p, _, _)| live.iter().any(|l| Rc::ptr_eq(l, p)));
        let turned = Rc::new(part.mirrored(width));
        kept.push((part.clone(), width.to_bits(), turned.clone()));
        turned
    }

    fn sheet(&self) -> &Sheet {
        match self.applied.as_ref() {
            Some((s, _)) => s,
            None => &self.source,
        }
    }

    /// The layouts to draw the band from `top` to `bottom` (pixels from
    /// the sheet's top): the base, and the parts of the rows in it (with a
    /// row more each way, whose lines and fills reach over, and the rows
    /// of merged ranges reaching into it from above).
    fn parts(&self, top: f32, bottom: f32, right: f32) -> Vec<Rc<Layout>> {
        let mut out = vec![self.base.clone()];
        if self.context.print {
            return out;
        }
        let rows = self.row_tops.len().saturating_sub(1) as u32;
        let row_at = |y: f32| self.row_tops.partition_point(|&t| t <= y).saturating_sub(1) as u32;
        let mut first = row_at(top).saturating_sub(1);
        let styled = !self.sheet().column_styles.is_empty();
        let zoom = if self.context.print { 1.0 } else { screen_zoom_for_scale(self.scale) };
        // Where a column style is drawn in the cells no one wrote, the parts go on past the sheet's last row, as far as the view shows.
        let last = if styled && self.row_tops.last().is_some_and(|&end| bottom > end) {
            let end = self.row_tops.last().copied().unwrap_or(0.0);
            rows.saturating_add(((bottom - end) / (self.sheet().zoomed_default_row(zoom) as f32 * self.scale).max(1.0)).ceil() as u32 + 1).min(1_048_576)
        } else {
            row_at(bottom).saturating_add(1).min(rows)
        };
        // And as far as the columns shown: one more screenful to the right is drawn, so that a scroll does not show the end of it.
        let columns_needed = if styled {
            let offsets = &self.column_offsets;
            let at = right.max(0.0) / self.scale;
            let last_offset = offsets.last().copied().unwrap_or(0) as f32;
            let known = offsets.len().saturating_sub(1) as u32;
            let column = if at <= last_offset {
                offsets.partition_point(|&o| (o as f32) <= at) as u32
            } else {
                known + ((at - last_offset) / (self.sheet().zoomed_default_column(zoom) as f32).max(1.0)).ceil() as u32
            };
            (column + 8).min(16_383)
        } else {
            0
        };
        for &(a, b) in &self.merges {
            if a < first && b >= first {
                first = a;
            }
        }
        let sheet_last_part = rows / PART_ROWS;
        // The parts past the sheet's own last one hold only the cells of the column styles.
        let last_part = if styled { (last / PART_ROWS).max(sheet_last_part) } else { sheet_last_part };
        let mut parts = self.parts.borrow_mut();
        for index in (first / PART_ROWS).min(last_part)..=(last / PART_ROWS).min(last_part) {
            // A part made for fewer columns than the view shows is made again.
            if parts.get(&index).is_some_and(|(to, _)| *to < columns_needed) {
                parts.remove(&index);
            }
            let (_, part) = parts.entry(index).or_insert_with(|| {
                let started = crate::debug_timing::start();
                let from = index * PART_ROWS;
                // The last part takes any cells past the sheet's rows.
                let to = if index == sheet_last_part { u32::MAX } else { from + PART_ROWS };
                let overlay = self.applied.as_ref().as_ref().map(|(_, o)| o);
                let extent = self.context.column_style_to.get().max(columns_needed);
                self.context.column_style_to.set(extent);
                let laid = Rc::new(layout(self.sheet(), self.scale, &self.context, overlay, Part::Rows(from, to)));
                crate::debug_timing::report("sheet layout part", started);
                (extent, laid)
            });
            out.push(part.clone());
        }
        // The parts drawn longest ago are let go (GitHub issue #401): a sheet scrolled through kept every part it had shown, and the memory grew with the distance
        // scrolled (the browser's wasm memory never shrinks). Those of this call stay, and the others drawn lately (other panes of a frozen or split sheet, the
        // rows just scrolled past) up to `PARTS_KEPT`; a part let go is laid out again when it is shown again.
        let now = self.uses.get() + 1;
        self.uses.set(now);
        let mut uses = self.part_uses.borrow_mut();
        let range = (first / PART_ROWS).min(last_part)..=(last / PART_ROWS).min(last_part);
        for index in range.clone() {
            uses.insert(index, now);
        }
        if parts.len() > PARTS_KEPT {
            let mut others: Vec<(u64, u32)> = parts.keys().filter(|i| !range.contains(i)).map(|i| (uses.get(i).copied().unwrap_or(0), *i)).collect();
            others.sort_unstable();
            let excess = parts.len() - PARTS_KEPT.max(range.clone().count());
            for &(_, index) in others.iter().take(excess) {
                parts.remove(&index);
                uses.remove(&index);
            }
        }
        out
    }
}

struct Layout {
    fills: Vec<Quad>,
    /// The fills of slanted cells (`SlantedCell`): parallelograms over the other fills, under the lines.
    slanted_fills: Vec<(Vec<(f32, f32)>, Hsla)>,
    /// Gradient fills: the rectangle (left, top, width, height) and drawing Fill.
    gradients: Vec<((f32, f32, f32, f32), ibis_doc_model::Fill)>,
    grid: Vec<Quad>,
    /// The cells' text, laid out at the first paint (by shaped widths).
    cells: Vec<CellText>,
    /// The (row, column) of each of `cells`.
    cell_ids: Vec<(u32, u32)>,
    /// The cells by the bands of the sheet they are in.
    cell_bands: std::cell::OnceCell<Bands>,
    /// Each cell's text items, made as the cell is first shown.
    items: std::cell::RefCell<Vec<Option<Vec<TextItem>>>>,
    /// The lines measured, by `measured_key` (printed only).
    measured: std::cell::RefCell<HashMap<u64, Rc<ShapedLine>>>,
    borders: Vec<Quad>,
    /// The rows (top and bottom, pixels of the sheet) of the cell each of `borders` is of: a printed page draws only the lines of its own cells (`border_on_page`).
    border_rows: Vec<(f32, f32)>,
    /// Vertical border lines, apart: text running on over cells hides
    /// those it crosses, as in Excel.
    vertical_borders: Vec<Quad>,
    diagonals: Vec<Diagonal>,
    /// Solid diagonal lines as Excel prints them: outlines filled and
    /// stroked with a pen this wide.
    diagonal_shapes: Vec<(Vec<(f32, f32)>, f32, Hsla)>,
    /// Lines of short dashes (the dots of dotted borders): the dashes, the line's width and its colour.
    dashed_lines: Vec<DashedLine>,
    comments: Vec<((f32, f32), (f32, f32), (f32, f32), Hsla)>,
    /// The fills, grid lines, borders and vertical borders by band.
    bands: [Bands; 4],
}

/// The fewest lines a generation of `SHAPED_TEXTS` holds (#401): a screen of cells (about 45 rows of 15 columns at 100%) many times over.
const SHAPED_TEXTS_MIN: usize = 8_192;
/// The most bytes of shaped lines a generation of `SHAPED_TEXTS` holds (#350 T35): its lines are counted (`SHAPED_TEXTS_LIMIT`), but a line costs what its text is
/// long (a glyph of every character, `shaped_bytes`): 8,192 lines of 1,000 characters are 8 million glyphs a generation, so a workbook whose long texts change (a
/// tool writing them again and again) grew by every text it showed until 8,192 more had been shaped. With this a generation also turns when its lines hold 32 MiB, half of what the undo history of a
/// document keeps (`UNDO_HISTORY_BYTES`, 64 MiB), so both generations together hold at most as much as the history. A screen's lines are far less (a cell shows what
/// its width holds; a screen of 15 columns by 45 rows of 100 characters is about 2 MB).
const SHAPED_TEXTS_BYTES: usize = 32 << 20;

const LINK_TEXT_MAX: usize = 50_000;

ibis_tls::thread_local! {
    /// Where the text of the cells with a hyperlink was drawn, as the paint laid it out: the sheet (its address), row and column
    /// give the rectangles (corners, sheet-local EMU) the text covers, turned for rotated text, cut to what is shown of the cell
    /// and the empty cells it runs on to. The pointer asks `link_text_at`, so the click and the pointer use what is drawn.
    static LINK_TEXT: std::cell::RefCell<HashMap<(usize, u32, u32), Vec<Vec<(f64, f64)>>>> = std::cell::RefCell::new(HashMap::new());
}

/// The angle (degrees, counter-clockwise negative as the canvas turns) of text of the cell's rotation (1 to 180).
fn text_angle(rotation: u8) -> f32 {
    if rotation <= 90 { -(rotation as f32) } else { (rotation - 90) as f32 }
}

/// The cell (column, row) whose hyperlink text is drawn at the point (sheet-local EMU), if any.
pub(crate) fn link_text_at(sheet: &Arc<Sheet>, x: f64, y: f64) -> Option<(u32, u32)> {
    let key = Arc::as_ptr(sheet) as usize;
    LINK_TEXT.with(|m| {
        m.borrow().iter().find_map(|(&(k, r, c), polys)| {
            (k == key && sheet.hyperlinks.iter().any(|h| (h.range.first_row..=h.range.last_row).contains(&r) && (h.range.first_column..=h.range.last_column).contains(&c))
                && polys.iter().any(|poly| point_in_convex(poly, x, y)))
            .then_some((c, r))
        })
    })
}

ibis_tls::thread_local! {
    /// Where the check boxes were drawn: the sheet (its address), row and column give the square (left, top, right, bottom; sheet-local
    /// EMU). The pointer asks `checkbox_at`, so a press turns the box where it is drawn.
    static CHECKBOX_BOX: std::cell::RefCell<HashMap<(usize, u32, u32), (f64, f64, f64, f64)>> = std::cell::RefCell::new(HashMap::new());
}

/// The cell (column, row) whose check box is drawn at the sheet-local EMU point.
pub(crate) fn checkbox_at(sheet: &Arc<Sheet>, x: f64, y: f64) -> Option<(u32, u32)> {
    let key = Arc::as_ptr(sheet) as usize;
    CHECKBOX_BOX.with(|m| m.borrow().iter().find_map(|(&(k, r, c), &(l, t, rt, b))| (k == key && l <= x && x <= rt && t <= y && y <= b).then_some((c, r))))
}

/// For the scenarios: the square (left, top, right, bottom; sheet-local EMU) the check box of the cell was drawn in.
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
pub(crate) fn checkbox_box(sheet: &Arc<Sheet>, row: u32, column: u32) -> Option<(f64, f64, f64, f64)> {
    let key = Arc::as_ptr(sheet) as usize;
    CHECKBOX_BOX.with(|m| m.borrow().get(&(key, row, column)).copied())
}

/// For the scenarios: the box (left, top, right, bottom; sheet-local EMU) around the first piece of hyperlink text drawn for the cell (stacked text is one per letter).
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
pub(crate) fn link_text_box(sheet: &Arc<Sheet>, row: u32, column: u32) -> Option<(f64, f64, f64, f64)> {
    let key = Arc::as_ptr(sheet) as usize;
    LINK_TEXT.with(|m| {
        let m = m.borrow();
        let points = m.get(&(key, row, column))?.first()?.iter();
        points.fold(None, |b, &(x, y)| Some(b.map_or((x, y, x, y), |(l, t, r, bo): (f64, f64, f64, f64)| (l.min(x), t.min(y), r.max(x), bo.max(y)))))
    })
}

fn point_in_convex(poly: &[(f64, f64)], x: f64, y: f64) -> bool {
    let (mut pos, mut neg) = (false, false);
    for k in 0..poly.len() {
        let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
        let cross = (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0);
        pos |= cross > 0.0;
        neg |= cross < 0.0;
    }
    !(pos && neg)
}

ibis_tls::thread_local! {
    /// The texts shaped lately for measuring: (width, the shaped line), by `measured_key` and the scale, in two generations (#401): the lines shaped or used since the
    /// last turn, and those of the turn before. When the newer is full (`SHAPED_TEXTS_LIMIT`) it becomes the older and the older is let go, so the lines of the cells
    /// drawn lately stay (a line used again moves to the newer) and those scrolled past long ago go. Before, every line was kept up to 100,000 and then all were let go.
    static SHAPED_TEXTS: std::cell::RefCell<[HashMap<u64, (f32, Rc<ShapedLine>)>; 2]> = std::cell::RefCell::new([HashMap::new(), HashMap::new()]);
    /// The lines a generation holds: `SHAPED_TEXTS_MIN`, or twice the cells the biggest pane of the last paints showed (a sheet zoomed out shows many), so that
    /// what is on the screen fits in one.
    static SHAPED_TEXTS_LIMIT: std::cell::Cell<usize> = const { std::cell::Cell::new(SHAPED_TEXTS_MIN) };
    /// The bytes the lines of the newer generation hold (`shaped_bytes`), up to `SHAPED_TEXTS_BYTES`.
    static SHAPED_TEXTS_HELD: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// What a shaped line holds: its glyphs (one for each character, as the vector was made) and its text.
fn shaped_bytes(line: &ShapedLine) -> usize {
    line.text.len() + line.runs.iter().map(|run| run.glyphs.capacity() * std::mem::size_of::<ShapedGlyph>()).sum::<usize>()
}

/// A pane of the paint shows `cells` cells' texts: a generation of `SHAPED_TEXTS` holds at least twice as many.
fn shaped_texts_seen(cells: usize) {
    SHAPED_TEXTS_LIMIT.with(|l| l.set(l.get().max(cells.saturating_mul(2))));
}

/// The line shaped for `key`, if it is kept (moved to the newer generation).
fn shaped_text(key: u64) -> Option<(f32, Rc<ShapedLine>)> {
    let found = SHAPED_TEXTS.with(|c| {
        let c = c.borrow();
        c[0].get(&key).cloned().map(|v| (v, false)).or_else(|| c[1].get(&key).cloned().map(|v| (v, true)))
    });
    match found {
        Some(((width, line), true)) => {
            keep_shaped_text(key, width, line.clone());
            Some((width, line))
        }
        Some((value, false)) => Some(value),
        None => None,
    }
}

/// Keeps the line shaped for `key` in the newer generation, turning the generations when it is full.
fn keep_shaped_text(key: u64, width: f32, line: Rc<ShapedLine>) {
    let limit = SHAPED_TEXTS_LIMIT.with(|l| l.get());
    let bytes = shaped_bytes(&line);
    SHAPED_TEXTS.with(|c| {
        let mut c = c.borrow_mut();
        let held = SHAPED_TEXTS_HELD.with(|h| h.get());
        if c[0].len() >= limit || (held > 0 && held + bytes > SHAPED_TEXTS_BYTES) {
            c[1] = std::mem::take(&mut c[0]);
            SHAPED_TEXTS_HELD.with(|h| h.set(0));
        }
        c[0].insert(key, (width, line));
        SHAPED_TEXTS_HELD.with(|h| h.set(h.get() + bytes));
    });
}

/// A measured line's key: a hash of its text, font and size in pixels.
fn measured_key(text: &str, font: &Font, size: f32, advances: Advances) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    // (The table is in the key: the same text in the same font is another width with the typeface's advances.)
    (text, font, size.to_bits(), advances.map(|t| t as *const _ as usize)).hash(&mut h);
    h.finish()
}

/// A diagonal border line: its two ends, its width and its colour.
type Diagonal = ((f32, f32), (f32, f32), f32, Hsla);

/// Empty contiguous Fill cells repeat the entry to their left. Do not cross
/// unstyled gaps, values, formulas with an empty result, or merged cells.
/// `cells` are whole rows of the sheet (a part's), in order: the entries stay within a row.
fn fill_sources<'a>(sheet: &Sheet, cells: &'a [ibis_doc_model::SheetCell]) -> HashMap<(u32, u32), &'a ibis_doc_model::SheetCell> {
    let mut sources = HashMap::new();
    let mut previous = None;
    let mut source = None;
    for cell in cells {
        if previous != cell.column.checked_sub(1).map(|c| (cell.row, c)) {
            source = None;
        }
        previous = Some((cell.row, cell.column));
        if !sheet.styles.get(cell.style as usize).is_some_and(|s| s.align == CellAlign::Fill)
            || sheet.merge_at(cell.row, cell.column).is_some() {
            source = None;
        } else if !cell.text.is_empty() {
            source = Some(cell);
        } else if cell.value.is_empty() && cell.formula.is_none() {
            if let Some(entry) = source { sources.insert((cell.row, cell.column), entry); }
        } else {
            source = None;
        }
    }
    sources
}

/// The empty cells the `<col style>`s of the file (`Sheet::column_styles`) show in the rows of `part`, up to `ctx.column_style_to`, where no one wrote a cell: `own` and these, in order.
/// `None` when there is none to add (the used range of the sheet does not change: they are not cells of it).
fn column_style_cells(sheet: &Sheet, part: Part, ctx: &LayoutContext, own: &[ibis_doc_model::SheetCell]) -> Option<Vec<ibis_doc_model::SheetCell>> {
    if sheet.column_styles.is_empty() || ctx.column_style_to.get() == 0 {
        return None;
    }
    let (from, to) = match part {
        Part::Base => return None,
        // Printed, the rows of the used range (the sheet's own cells): Excel prints no row past them.
        Part::All => (0, own.iter().map(|c| c.row + 1).max().unwrap_or(0)),
        // The last part is open ended: the rows of a screenful past the sheet's.
        Part::Rows(from, to) => (from, to.min(from.saturating_add(PART_ROWS))),
    };
    let written: std::collections::HashSet<(u32, u32)> = own.iter().map(|c| (c.row, c.column)).collect();
    let mut added = Vec::new();
    for row in from..to {
        for &(first, last, style) in sheet.column_styles.iter() {
            for column in first..=last.min(ctx.column_style_to.get()) {
                if !written.contains(&(row, column)) {
                    added.push(ibis_doc_model::SheetCell {
                        runs: None,
                        phonetic: None,
                        row,
                        column,
                        value: ibis_doc_model::CellValue::Empty,
                        text: String::new(),
                        kind: ibis_doc_model::CellKind::Empty,
                        formula: None,
                        style,
                    });
                }
            }
        }
    }
    if added.is_empty() {
        return None;
    }
    let mut all: Vec<ibis_doc_model::SheetCell> = own.iter().cloned().chain(added).collect();
    all.sort_by_key(|c| (c.row, c.column));
    Some(all)
}

/// The last column `column_style_cells` draws to (`LayoutContext::column_style_to`): on the screen the sheet's columns (the parts draw further as the view reaches it: `SheetLayout::parts`), printed the last column the text of a cell reaches
/// (Excel prints the empty cells there with the style of their column, and no column past it).
fn column_style_to(sheet: &Sheet, source: &Arc<Sheet>, res: &Resources) -> u32 {
    if sheet.column_styles.is_empty() {
        return 0;
    }
    let columns = sheet.columns.len() as u32;
    if !res.print {
        return columns;
    }
    let right = printed_text_regions(source, res).iter().map(EmuRect::right).max().unwrap_or(0);
    let offsets = sheet.column_offsets();
    let mut last = columns.saturating_sub(1);
    let mut column = 0u32;
    loop {
        let at = offsets.get(column as usize).copied().unwrap_or_else(|| offsets.last().copied().unwrap_or(0) + (i64::from(column) - offsets.len() as i64 + 1) * sheet.default_column);
        if at >= right || column >= 16_383 {
            break;
        }
        last = last.max(column);
        column += 1;
    }
    last
}

fn layout(sheet: &Sheet, scale: f32, ctx: &LayoutContext, overlay: Option<&super::conditional::Overlay>, part: Part) -> Layout {
    let in_part = |row: u32| match part {
        Part::All => true,
        Part::Base => false,
        Part::Rows(from, to) => from <= row && row < to,
    };
    let own_cells: &[ibis_doc_model::SheetCell] = match part {
        Part::All => &sheet.cells,
        Part::Base => &[],
        Part::Rows(from, to) => {
            let (a, b) = (sheet.cells.partition_point(|c| c.row < from), sheet.cells.partition_point(|c| c.row < to));
            &sheet.cells[a..b]
        }
    };
    // The cells no one wrote of the columns that have a style of their own, as empty cells of that style.
    let with_column_styles = column_style_cells(sheet, part, ctx, own_cells);
    let part_cells: &[ibis_doc_model::SheetCell] = with_column_styles.as_deref().unwrap_or(own_cells);
    // The cells of the rows and columns that are 0 wide or high (hidden, collapsed in a group, left out by a filter) show nothing: no
    // border, fill or text, on the screen and printed (Excel: #429, a hidden row's borders printed as a line at the table's head; Excel
    // 365's PDFs of test/editing/issue429 print nothing of a hidden cell, its borders on a side it shares with a cell shown included). They
    // are not laid out, but for the top left cell of a merged range that reaches into rows and columns that show. (On the screen this
    // also keeps a filter that leaves a row in hundreds of a sheet of 40,000 from laying out all its hidden cells: #37/#49 with K0187.)
    let (hidden_ys, hidden_xs) = (sheet.row_offsets(), sheet.column_offsets());
    let row_hidden = |r: u32| hidden_ys.get(r as usize + 1).is_some_and(|&b| b == hidden_ys[r as usize]);
    let col_hidden = |c: u32| hidden_xs.get(c as usize + 1).is_some_and(|&b| b == hidden_xs[c as usize]);
    let shown_cells: Option<Vec<ibis_doc_model::SheetCell>> = (ctx.print || matches!(part, Part::Rows(..)))
        .then(|| {
            let hidden = |c: &ibis_doc_model::SheetCell| row_hidden(c.row) || col_hidden(c.column);
            part_cells.iter().any(hidden).then(|| {
                let anchors: std::collections::HashSet<(u32, u32)> = sheet
                    .merges
                    .iter()
                    .filter(|m| (m.first_row..=m.last_row).any(|r| !row_hidden(r)) && (m.first_column..=m.last_column).any(|c| !col_hidden(c)))
                    .map(|m| (m.first_row, m.first_column))
                    .collect();
                part_cells.iter().filter(|c| !hidden(c) || anchors.contains(&(c.row, c.column))).cloned().collect()
            })
        })
        .flatten();
    // A hidden cell that holds something still stops the text beside it from running on (`filled`), as it did before it was left out.
    let cells_with_hidden = part_cells;
    let part_cells: &[ibis_doc_model::SheetCell] = shown_cells.as_deref().unwrap_or(part_cells);
    let whole = matches!(part, Part::All | Part::Base);
    let anchors = dash_anchors(sheet, if ctx.print { ctx.print_scale } else { 1.0 });
    DASH_ANCHOR.with(|a| a.set(anchors));
    PRINT_GRID.with(|g| g.set(ctx.print.then(|| (ctx.print_scale as f32, -anchors.0, -anchors.1))));
    BORDER_SHAPES.with(|s| s.borrow_mut().clear());
    BORDER_DASHES.with(|s| s.borrow_mut().clear());
    let zoom = if ctx.print { 1.0 } else { screen_zoom_for_scale(scale) };
    let (xs, ys) = if ctx.print { (sheet.column_offsets(), sheet.row_offsets()) } else { (sheet.zoomed_column_offsets(zoom), sheet.zoomed_row_offsets(zoom)) };
    let default_col = if ctx.print { sheet.default_column } else { sheet.zoomed_default_column(zoom) };
    let default_row = if ctx.print { sheet.default_row } else { sheet.zoomed_default_row(zoom) };
    let x = |c: u32| {
        let len = xs.len();
        let raw = if (c as usize) < len {
            xs[c as usize] as f32 * scale
        } else {
            let last = xs.last().copied().unwrap_or(0);
            (last + (c as usize - (len - 1)) as i64 * default_col) as f32 * scale
        };
        if ctx.print { raw } else { raw.round() }
    };
    let y = |r: u32| {
        let len = ys.len();
        let raw = if (r as usize) < len {
            ys[r as usize] as f32 * scale
        } else {
            let last = ys.last().copied().unwrap_or(0);
            (last + (r as usize - (len - 1)) as i64 * default_row) as f32 * scale
        };
        if ctx.print { raw } else { raw.round() }
    };
    let px_per_point = EMU_PER_POINT as f32 * scale;
    let page_height_emu = sheet.print.page_size().1;
    let default_style = CellStyle::default();
    // A sheet printed in black and white prints every cell's text, fill and lines in black and white, whatever made their colour (the style,
    // a conditional format, which is in the styles of the sheet laid out here, a number format's colour, a run's colour: `CellStyle::black_and_white`).
    let monochrome = ctx.print && sheet.print.black_and_white;
    let monochrome_styles: Vec<CellStyle> = if monochrome { sheet.styles.iter().map(CellStyle::black_and_white).collect() } else { Vec::new() }; // limit-ok: one a style of the sheet
    let style_of = |i: u32| if monochrome { monochrome_styles.get(i as usize) } else { sheet.styles.get(i as usize) }.unwrap_or(&default_style);
    // Pivot tables' row labels, drawn in by Excel's own indent.
    let pivot_pads: HashMap<(u32, u32), f32> = sheet.pivots.iter().flat_map(|p| p.label_pads()).map(|(r, c, pt)| ((r, c), pt)).collect();

    // Merged ranges by their top-left cell; the other cells they cover.
    let mut merge_at: HashMap<(u32, u32), CellRange> = HashMap::new();
    let mut covered: std::collections::HashSet<(u32, u32)> = Default::default();
    for m in &sheet.merges {
        merge_at.insert((m.first_row, m.first_column), *m);
        for r in m.first_row..=m.last_row {
            for c in m.first_column..=m.last_column {
                if (r, c) != (m.first_row, m.first_column) {
                    covered.insert((r, c));
                }
            }
        }
    }
    // Cells holding a value or a formula stop text running on from beside them (only the part's own rows matter: the text runs along a row).
    let filled: std::collections::HashSet<(u32, u32)> =
        cells_with_hidden.iter().filter(|c| !c.text.is_empty() || c.formula.is_some()).map(|c| (c.row, c.column)).chain(covered.iter().copied()).collect();

    let mut out = Layout {
        fills: Vec::new(),
        slanted_fills: Vec::new(),
        gradients: Vec::new(),
        grid: Vec::new(),
        cells: Vec::new(),
        cell_ids: Vec::new(),
        cell_bands: Default::default(),
        items: Default::default(),
        measured: Default::default(),
        borders: Vec::new(),
        border_rows: Vec::new(),
        vertical_borders: Vec::new(),
        diagonals: Vec::new(),
        diagonal_shapes: Vec::new(),
        dashed_lines: Vec::new(),
        comments: Vec::new(),
        bands: Default::default(),
    };
    let fill_sources = fill_sources(sheet, part_cells);
    let columns = sheet.columns.len() as u32;
    let mut center_across_inner: std::collections::HashSet<(u32, u32)> = Default::default();
    // The fills (indices in `out.fills`) of the turned cells: those that turn out slanted get theirs again as a parallelogram.
    let mut turned_fills: HashMap<(u32, u32), usize> = HashMap::new();
    for cell in part_cells {
        if covered.contains(&(cell.row, cell.column)) {
            continue;
        }
        let style = style_of(cell.style);
        let range = merge_at.get(&(cell.row, cell.column)).copied().unwrap_or(CellRange {
            first_row: cell.row,
            first_column: cell.column,
            last_row: cell.row,
            last_column: cell.column,
        });
        let (left, top) = (x(range.first_column), y(range.first_row));
        let (right, bottom) = (x(range.last_column + 1), y(range.last_row + 1));
        // Where a cell has a fill, it covers the grid line before the cell
        // (`[left - 1, right] x [top - 1, bottom]`, in points when printed and
        // in pixels on screen) so default grid lines never show around a
        // filled cell and borders painted on `[grid - t, grid]` meet the fill
        // without a 1px gap or overlap.
        let fill_unit = if ctx.print { px_per_point } else { 1.0 };
        let (grow_left, grow_top) = (1.0, 1.0);
        // A page's first row and column: the fill does not reach back over its edge (it is the previous page's).
        let (grow_left, grow_top) = (
            if ctx.print && ctx.breaks.1.contains(&xs[(range.first_column as usize).min(xs.len() - 1)]) { 0.0 } else { grow_left },
            if ctx.print && ctx.breaks.0.contains(&ys[(range.first_row as usize).min(ys.len() - 1)]) { 0.0 } else { grow_top },
        );
        // Printed by Excel for Windows, a fill runs from its cell's top and left edge to one pixel of the printer (1/600 inch) past the
        // bottom and right edge, over the grid line after it, and not back over the line before it (its PDFs of 40 probes with a fill
        // in each cell, 100, 95 and 75 %: a fill 12.36 pt high in a row of 12.24).
        let win_print = ctx.print && *sheet.printed && ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows && ctx.print_scale > 0.0;
        let (grow_left, grow_top) = if win_print { (0.0, 0.0) } else { (grow_left, grow_top) };
        let fill_past = if win_print { (72.0 / 600.0 / ctx.print_scale) as f32 * px_per_point } else { 0.0 };
        let fill_left = if range.first_column == 0 { left } else { left - grow_left * fill_unit };
        let fill_top = if range.first_row == 0 { top } else { top - grow_top * fill_unit };
        if bottom <= top || right <= left {
            // A hidden row or column (one a filter hides): no fill, though
            // the fill's grown edge would show as a line (XAF-00003).
        } else if let Some(grad) = &style.gradient {
            out.gradients.push(((fill_left, fill_top, right + fill_past - fill_left, bottom + fill_past - fill_top), grad.to_fill()));
        } else if let Some((preset, fg, bg)) = &style.pattern {
            out.fills.push(Quad { rect: (fill_left, fill_top, right + fill_past - fill_left, bottom + fill_past - fill_top), color: hsla(opaque(*bg)) });
            // Excel's tiles for a cell's patterns (not PowerPoint's), 1 pt per cell.
            let tile = ibis_doc_model::spreadsheet_pattern_of_preset(preset).and_then(ibis_doc_model::spreadsheet_pattern_tile).or_else(|| ibis_doc_model::pattern_tile(preset));
            if let Some(tile) = tile {
                let fg_color = hsla(opaque(*fg));
                // Printed, the tile is anchored at the paper's corner and its cells are paper points (not the sheet's, which
                // the print scale shrinks): the cell a paper point `i` along and `j` down is `tile[(j + 8 - height % 8) % 8]`'s
                // bit `i % 8` (Excel's PDFs of xlsx-XFIL: the tile is laid up from the paper's bottom edge). On screen
                // the cells are the sheet's points from the sheet's corner.
                let paper = PRINT_GRID.with(|g| g.get());
                let (cell, ox, oy, row_shift) = match paper {
                    Some((sc, kx, ky)) => {
                        let height = (page_height_emu as f64 / 12_700.0).round() as i64;
                        (px_per_point / sc, sc * kx, sc * ky, (8 - height.rem_euclid(8)).rem_euclid(8))
                    }
                    None => (px_per_point, 0.0, 0.0, 0),
                };
                let first_row = ((fill_top / cell) + oy).floor() as i64;
                let last_row = (((bottom / cell) + oy)).ceil() as i64;
                let first_col = ((fill_left / cell) + ox).floor() as i64;
                let last_col = (((right / cell) + ox)).ceil() as i64;
                for r in first_row..last_row {
                    let bits = tile[(r + row_shift).rem_euclid(8) as usize];
                    if bits == 0 { continue; }
                    let y0 = ((r as f32 - oy) * cell).max(fill_top);
                    let y1 = (((r + 1) as f32 - oy) * cell).min(bottom);
                    if y1 <= y0 { continue; }
                    let mut c = first_col;
                    while c < last_col {
                        if bits & (0x80 >> c.rem_euclid(8)) != 0 {
                            let start = c;
                            while c + 1 < last_col && (bits & (0x80 >> (c + 1).rem_euclid(8)) != 0) {
                                c += 1;
                            }
                            let x0 = ((start as f32 - ox) * cell).max(fill_left);
                            let x1 = (((c + 1) as f32 - ox) * cell).min(right);
                            if x1 > x0 {
                                out.fills.push(Quad { rect: (x0, y0, x1 - x0, y1 - y0), color: fg_color });
                            }
                        }
                        c += 1;
                    }
                }
            }
        } else if let Some(color) = style.fill {
            if leans(style.rotation).is_some() {
                turned_fills.insert((cell.row, cell.column), out.fills.len());
            }
            out.fills.push(Quad { rect: (fill_left, fill_top, right + fill_past - fill_left, bottom + fill_past - fill_top), color: hsla(opaque(color)) });
        }
        let display = fill_sources.get(&(cell.row, cell.column)).copied().unwrap_or(cell);
        // Printed, Excel leaves out text of more than 32 pt that is well over its row's height (its PDFs of xlsx-XFNT:
        // a 26 pt row shows 28 pt text but nothing of 36, 48, 72, 96 and 409 pt text; xlsx-XBASE: a 15 pt row shows
        // its 28 pt text cut at the row's edges, so it is not the ratio alone; between 28 and 36 pt is not measured).
        let too_big = ctx.print && style.font_size > 3200 && style.font_size as f32 / 100.0 * px_per_point > (bottom - top) * 1.3;
        // IMAGE: the picture is drawn over the cell (its text is not), or the error Excel shows when it is not there.
        // While it is fetched Excel shows #BUSY!.
        let image_failure = ctx.images.get(&(cell.row, cell.column)).and_then(|u| match crate::render::web_image::status(u) {
            crate::render::web_image::Status::Failed(f) => Some(f.error()),
            crate::render::web_image::Status::Pending => Some(ibis_calc::CellError::Busy),
            crate::render::web_image::Status::Ready => None,
        });
        let hidden_by_image = ctx.images.contains_key(&(cell.row, cell.column)) && image_failure.is_none();
        let is_formula_display = sheet.show_formulas && cell.formula.is_some();
        let shown_text = if let Some(e) = image_failure {
            e.as_str().to_string()
        } else {
            cell_shown_text(sheet, display)
        };
        if !shown_text.is_empty() && bottom > top && right > left && !too_big && !hidden_by_image {
            // How far the text may run on: over the empty, unmerged cells
            // beside it, up to the sheet's edge (left, right, both).
            let run_on = |dir: i32| {
                let (mut from, mut to) = (range.first_column, range.last_column);
                if dir <= 0 {
                    while from > 0 && !filled.contains(&(cell.row, from - 1)) && range.first_row == range.last_row {
                        from -= 1;
                    }
                }
                if dir >= 0 {
                    while to + 1 < columns && !filled.contains(&(cell.row, to + 1)) && range.first_row == range.last_row {
                        to += 1;
                    }
                }
                // Printed text can reach unused columns beyond the stored grid.
                // The export measures its actual shaped end before choosing pages.
                let end = if ctx.print && dir >= 0 && to + 1 == columns && range.first_row == range.last_row { 16_384 } else { to + 1 };
                (x(from), x(end))
            };
            // The number format's colour ([Red]) over the font's.
            let mut style = style.clone();
            if !is_formula_display && !monochrome {
                // A number format names a colour only in brackets ([Red], [Color 3]): without a bracket there is nothing to work out.
                if style.number_format.contains('[')
                    && let Some(c) = ibis_calc::numfmt::format(&display.value, &style.number_format, false).color
                {
                    style.color = ibis_doc_model::Rgb(c.rgb());
                }
            }
            let general = match display.value {
                ibis_doc_model::CellValue::Number(n) if !is_formula_display && style.number_format.eq_ignore_ascii_case("General") => Some(n),
                _ => None,
            };
            let pivot_pad = pivot_pads.get(&(cell.row, cell.column)).map(|pt| {
                style.indent = 0;
                pt * px_per_point
            });
            let style = &style;
            // Centred across the selection (centerContinuous): the cell and the
            // empty cells after it that are centred across too are one box.
            if style.align == CellAlign::CenterAcross && range.first_row == range.last_row {
                let mut to = range.last_column;
                while to + 1 < columns
                    && !filled.contains(&(cell.row, to + 1))
                    && sheet.cell(cell.row, to + 1).is_some_and(|next| style_of(next.style).align == CellAlign::CenterAcross)
                {
                    to += 1;
                    center_across_inner.insert((cell.row, to));
                }
            }
            let across_right = if style.align == CellAlign::CenterAcross && range.first_row == range.last_row {
                let mut to = range.last_column;
                while to + 1 < columns
                    && !filled.contains(&(cell.row, to + 1))
                    && sheet.cell(cell.row, to + 1).is_some_and(|next| style_of(next.style).align == CellAlign::CenterAcross)
                {
                    to += 1;
                }
                x(to + 1)
            } else {
                right
            };
            // A logical value in a cell with the check box format shows as a check box, in the room of one character
            // (the text is a placeholder for the layout).
            let checkbox = match display.value {
                ibis_doc_model::CellValue::Bool(on) if style.checkbox && !is_formula_display && image_failure.is_none() => Some(on),
                _ => None,
            };
            out.cell_ids.push((cell.row, cell.column));
            out.cells.push(CellText {
                text: if checkbox.is_some() { "\u{3000}".to_string() } else { shown_text },
                checkbox,
                kind: if image_failure.is_some() { CellKind::Error } else if is_formula_display { CellKind::Text } else { display.kind },
                general,
                style: style.clone(),
                font: ctx.font(cell.style),
                rect: (left + pivot_pad.unwrap_or(0.0), top, across_right, bottom),
                spans: [run_on(-1), run_on(0), run_on(1)],
                row_gap: None, row_below: None,
                runs: if image_failure.is_some() || is_formula_display {
                    None
                } else if monochrome {
                    // limit-ok: one a run of the cell
                    cell.runs.as_ref().map(|runs| std::sync::Arc::new(runs.iter().map(|r| ibis_doc_model::CellRun { color: None, ..r.clone() }).collect()))
                } else {
                    cell.runs.clone()
                },
                phonetic: if checkbox.is_some() { None } else { sheet.phonetic_shown.contains(&(cell.row, cell.column)).then(|| CellPhonetic::of(sheet, cell)).flatten() },
                printed: *sheet.printed,
                text_extra: (range.first_column..=range.last_column).filter_map(|c| sheet.printed_text_extra.get(c as usize)).sum::<i64>() as f32 * scale,
                scaled: (*sheet.printed && ctx.print && ctx.print_scale > 0.0 && ctx.print_scale != 1.0).then(|| sheet.printed_font_sizes.get(cell.style as usize).map(|&h| (ctx.print_scale as f32, h as f32 / 100.0))).flatten(),
                merged: merge_at.contains_key(&(cell.row, cell.column)),
                lined: false,
                row_fits: super::row_fit::row_holds_turned_text(sheet, cell.row, style, merge_at.contains_key(&(cell.row, cell.column))),
            });
        }
        let diag_up = style.diagonal_up.as_ref().or_else(|| {
            if merge_at.contains_key(&(cell.row, cell.column)) {
                for r in range.first_row..=range.last_row {
                    for c in range.first_column..=range.last_column {
                        if (r, c) != (range.first_row, range.first_column) {
                            if let Some(sc) = sheet.cell(r, c) {
                                if let Some(d) = &style_of(sc.style).diagonal_up {
                                    return Some(d);
                                }
                            }
                        }
                    }
                }
            }
            None
        });
        let diag_down = style.diagonal_down.as_ref().or_else(|| {
            if merge_at.contains_key(&(cell.row, cell.column)) {
                for r in range.first_row..=range.last_row {
                    for c in range.first_column..=range.last_column {
                        if (r, c) != (range.first_row, range.first_column) {
                            if let Some(sc) = sheet.cell(r, c) {
                                if let Some(d) = &style_of(sc.style).diagonal_down {
                                    return Some(d);
                                }
                            }
                        }
                    }
                }
            }
            None
        });
        for (b, up) in [(diag_up, true), (diag_down, false)] {
            let Some(b) = b else { continue };
            // Solid lines: the outline Excel for Mac prints (its PDFs of
            // xlsx-XBRD), a pen `pw` wide and `ph` tall drawn along the
            // diagonal, the whole within [left - ½, right - ½] ×
            // [top - ½, bottom - ½] pt: thin 1 × 0, medium 2 × 1, thick 4 × 1,
            // filled and its outline stroked 1 pt wide;
            // double the thick one with a thin line of the cell's
            // background down its middle.
            let pen = match b.line {
                BorderLine::Thin => Some((1.0, 0.0)),
                BorderLine::Medium => Some((2.0, 1.0)),
                BorderLine::Thick | BorderLine::Double => Some((4.0, 1.0)),
                _ => None,
            };
            if let Some((pw, ph)) = pen {
                let p = px_per_point;
                let outline = |pw: f32, ph: f32| -> Vec<(f32, f32)> {
                    let (hw, hh) = (pw * p / 2.0, ph * p / 2.0);
                    let (x0, x1) = (left - 0.5 * p, right - 0.5 * p);
                    let (y0, y1) = (top - 0.5 * p, bottom - 0.5 * p);
                    let s = (x0 + hw, y1 - hh);
                    let e = (x1 - hw, y0 + hh);
                    let pts = [(e.0 + hw, e.1 - hh), (e.0 - hw, e.1 - hh), (s.0 - hw, s.1 - hh), (s.0 - hw, s.1 + hh), (s.0 + hw, s.1 + hh), (e.0 + hw, e.1 + hh)];
                    // Down: the up line mirrored across the cell's middle.
                    pts.iter().map(|&(x, y)| if up { (x, y) } else { (x0 + x1 - x, y) }).collect()
                };
                out.diagonal_shapes.push((outline(pw, ph), px_per_point, hsla(opaque(b.color))));
                if b.line == BorderLine::Double {
                    let gap = style.fill.unwrap_or(ibis_doc_model::Rgb::WHITE);
                    out.diagonal_shapes.push((outline(1.0, 0.0), px_per_point, hsla(opaque(gap))));
                }
                continue;
            }
            // Hair, printed: the thin line's outline (pen 1 × 0, not
            // stroked) filled with the paper's checkerboard of points, as
            // the straight hair line (Excel's PDFs of xlsx-XBRD: a pattern
            // fill of that outline).
            if ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Mac
                && let (BorderLine::Hair, Some((sc, kx, ky))) = (b.line, PRINT_GRID.with(|g| g.get()))
            {
                let p = px_per_point;
                let (x0, x1) = (left / p - 0.5, right / p - 0.5);
                let (y0, y1) = (top / p - 0.5, bottom / p - 0.5);
                let pts = [(x1 + 0.0, y0), (x1 - 1.0, y0), (x0, y1), (x0 + 1.0, y1)];
                let outline: Vec<(f32, f32)> = pts.iter().map(|&(x, y)| if up { (x, y) } else { (x0 + x1 - x, y) }).collect();
                let color = hsla(opaque(b.color));
                let cell = |v: f32, k: f32| (sc * (k + v)).floor() as i64;
                for i in cell(x0, kx)..=cell(x1, kx) {
                    for j in cell(y0, ky)..=cell(y1, ky) {
                        if (i + j).rem_euclid(2) != 0 {
                            continue;
                        }
                        let (ca, cb) = (i as f32 / sc - kx, (i + 1) as f32 / sc - kx);
                        let (cc, cd) = (j as f32 / sc - ky, (j + 1) as f32 / sc - ky);
                        let piece = clip_to_box(&outline, (ca, cc, cb, cd));
                        if piece.len() >= 3 {
                            out.diagonal_shapes.push((piece.iter().map(|&(x, y)| (x * p, y * p)).collect(), 0.0, color));
                        }
                    }
                }
                continue;
            }
            // Dashed and dotted ones, printed: the same pen drawn along the
            // pieces of the pattern, which Excel counts along x (not along
            // the line), from the line's top end, a point outside the
            // outline's box (its PDFs of xlsx-XBRD: a right-down `dashDot`
            // from x = left − 1½ pt, [9, 3, 3, 3] there; a right-up one the
            // same from the right).
            let dashed_pen = match b.line {
                BorderLine::Dashed | BorderLine::Dotted | BorderLine::DashDot | BorderLine::DashDotDot => Some((0.0, 1.0)),
                BorderLine::MediumDashed | BorderLine::MediumDashDot | BorderLine::MediumDashDotDot => Some((1.0, 2.0)),
                // slantDashDot: a pen 3 × 1, its pieces those of the thin
                // lines a point to the right (Excel's PDFs of xlsx-XBRD).
                // (Right-up not measured to the point yet: as before.)
                BorderLine::SlantDashDot if up => Some((1.0, 2.0)),
                BorderLine::SlantDashDot => Some((3.0, 1.0)),
                _ => None,
            };
            if let (Some((pw, ph)), true) = (dashed_pen, ctx.print) {
                // Each piece [a, z] (x, from the top end) an outline whose
                // top edge runs at y0 + ceil((x − x0 − pw) · h / w) and whose
                // bottom edge is `ph` lower and `pw` back (thin 0 × 1, medium
                // 1 × 2), filled and stroked 1 pt (measured on the PDFs).
                let p = px_per_point;
                let pattern: &[f32] = match b.line {
                    BorderLine::SlantDashDot => &[9.0, 3.0, 3.0, 3.0],
                    line => dash_pattern(line).unwrap_or(&[]),
                };
                let (x0, x1) = ((left / p - 0.5), (right / p - 0.5));
                let (y0, y1) = ((top / p - 0.5), (bottom / p - 0.5));
                let (w, h) = (x1 - x0, (y1 - y0).max(0.0));
                let slant = b.line == BorderLine::SlantDashDot && !up;
                let old_slant = b.line == BorderLine::SlantDashDot && up;
                let pe = if slant { 0.0 } else { pw };
                let edge = |x: f32| y0 + ((x - x0 - pe) * h / w - 1e-3).ceil();
                // Medium pens (not slantDashDot): the start's top on the
                // whole point at or above the slope, and a right-up line not
                // moved up (measured on the PDFs).
                let medium_rule = pw > 0.0 && b.line != BorderLine::SlantDashDot;
                let edge_start = |x: f32| if medium_rule { y0 + ((x - x0 - pw) * h / w + 1e-3).floor() } else if b.line != BorderLine::Dashed && !old_slant { y0 + ((x - 0.5 - x0 - pe) * h / w - 1e-3).ceil() } else { edge(x) };
                let edge_end = |x: f32| if medium_rule { y0 + ((x - x0 - pw) * h / w + 0.5 - 1e-3).floor() } else if !matches!(b.line, BorderLine::Dashed | BorderLine::Dotted) && !old_slant { y0 + ((x - 0.5 - x0 - pe) * h / w - 1e-3).ceil() } else { edge(x) };
                let color = hsla(opaque(b.color));
                let mut at = x0 - 1.0;
                let mut first_period = true;
                'pieces: loop {
                    for (i, &len) in pattern.iter().enumerate() {
                        let (a, z) = (at, at + len);
                        at = z;
                        if a >= x1 {
                            break 'pieces;
                        }
                        if i % 2 == 1 {
                            continue;
                        }
                        // In the first round of the pattern, the pieces after
                        // the first start a point later (Excel's PDFs of
                        // xlsx-XBRD: the dots of dashDot and dashDotDot).
                        let a = if first_period && i > 0 && !old_slant { a + 1.0 } else { a };
                        let z_whole = z;
                        let (a, z) = (a.max(x0), z.min(x1));
                        if z <= a {
                            continue;
                        }
                        // A thin dash cut at the line's end keeps the slope of
                        // its whole length there (Excel's PDFs of xlsx-XBRD).
                        let end_y = if b.line == BorderLine::Dashed { edge_end(z_whole) } else { edge_end(z) };
                        let shift = if slant { 1.0 } else { 0.0 };
                        let pts = [(a + shift, edge_start(a)), (z + shift, end_y), (z + shift - pw, end_y + ph), (a + shift - pw, edge_start(a) + ph)];
                        // Right-up: the right-down one mirrored, a point up and
                        // the pen's width left (measured on the PDFs).
                        let rise = if medium_rule { 0.0 } else { 1.0 };
                        let outline = pts.iter().map(|&(x, y)| if up { ((x0 + x1 - x - pw) * p, (y - rise) * p) } else { (x * p, y * p) }).collect();
                        out.diagonal_shapes.push((outline, p, color));
                    }
                    first_period = false;
                }
                continue;
            }
            let (from, to) = if up { ((left, bottom), (right, top)) } else { ((left, top), (right, bottom)) };
            {
                let dx = to.0 - from.0;
                let dy = to.1 - from.1;
                let len = (dx * dx + dy * dy).sqrt();
                let (from, to) = if len > 0.0 && b.line.width() <= 1.0 {
                    let w = (b.line.width() * px_per_point).max(thinnest_line());
                    let min_trig = (dx.abs() / len).min(dy.abs() / len).max(0.2);
                    let ext = ((0.5 * w) / min_trig).min(2.0 * px_per_point);
                    let ux = dx / len * ext;
                    let uy = dy / len * ext;
                    let f = (from.0 - ux - 0.5 * px_per_point, (from.1 - uy).min(bottom));
                    let t = (to.0 + ux + 0.5 * px_per_point, (to.1 + uy).min(bottom));
                    (f, t)
                } else {
                    (from, to)
                };
                out.diagonals.push((from, to, (b.line.width() * px_per_point).max(thinnest_line()), hsla(opaque(b.color))));
            }
        }
    }
    // Conditional formats' data bars and icons, over the fills.
    if let Some(o) = overlay {
        for bar in o.bars.iter().filter(|b| in_part(b.cell.0)) {
            let (r, c) = bar.cell;
            let (left, right, top, bottom) = (x(c), x(c + 1), y(r), y(r + 1));
            let (w, inset) = (right - left, px_per_point.max(1.0));
            let (from, to) = if bar.mirrored { (1.0 - bar.to, 1.0 - bar.from) } else { (bar.from, bar.to) };
            let a = left + inset + (w - 2.0 * inset) * from;
            let z = left + inset + (w - 2.0 * inset) * to;
            // A gradient bar fades from its colour to white at its end, in steps.
            let (h, steps) = ((bottom - top - 2.0 * inset).max(0.0), if bar.gradient { 32 } else { 1 });
            let width = (z - a).max(0.0);
            for k in 0..steps {
                let fade_ratio = if bar.is_negative {
                    0.9 * (steps - 1 - k) as f32 / (steps - 1).max(1) as f32
                } else {
                    0.9 * k as f32 / (steps - 1).max(1) as f32
                };
                let shade = if bar.gradient { mix_white(bar.color, fade_ratio) } else { bar.color };
                let (s0, s1) = (a + width * k as f32 / steps as f32, a + width * (k + 1) as f32 / steps as f32);
                out.fills.push(Quad { rect: (s0, top + inset, (s1 - s0).max(0.0), h), color: hsla(opaque(shade)) });
            }
            // The border: a line of 0.75 pt round the bar.
            if let (Some(border), true) = (bar.border, width > 0.0) {
                let t = (0.75 * px_per_point).min(width / 2.0).min(h / 2.0);
                let c = hsla(opaque(border));
                let top_y = top + inset;
                out.fills.push(Quad { rect: (a, top_y, width, t), color: c });
                out.fills.push(Quad { rect: (a, top_y + h - t, width, t), color: c });
                out.fills.push(Quad { rect: (a, top_y + t, t, (h - 2.0 * t).max(0.0)), color: c });
                out.fills.push(Quad { rect: (z - t, top_y + t, t, (h - 2.0 * t).max(0.0)), color: c });
            }
            if let Some(axis_pos) = bar.axis {
                let axis_pos = if bar.mirrored { 1.0 - axis_pos } else { axis_pos };
                let axis_x = left + inset + (w - 2.0 * inset) * axis_pos;
                out.fills.push(Quad {
                    rect: (axis_x - 0.5 * px_per_point, top + inset, px_per_point.max(1.0), h),
                    color: hsla(opaque(bar.axis_color)),
                });
            }
        }
        for &((r, c), color, shape) in o.icons.iter().filter(|i| in_part(i.0 .0)) {
            let (left, top, bottom) = (x(c), y(r), y(r + 1));
            let size = ((bottom - top) * 0.6).min(11.0 * px_per_point);
            let (x0, y0) = (left + 2.0 * px_per_point, top + (bottom - top - size) / 2.0);
            // The icon's outline in a unit square: arrows, geometric shapes, symbols, flags, ratings.
            let unit: Vec<(f32, f32)> = match shape {
                1 => vec![(0.5, 0.0), (1.0, 0.5), (0.68, 0.5), (0.68, 1.0), (0.32, 1.0), (0.32, 0.5), (0.0, 0.5)],
                2 => vec![(1.0, 0.5), (0.5, 0.0), (0.5, 0.32), (0.0, 0.32), (0.0, 0.68), (0.5, 0.68), (0.5, 1.0)],
                3 => vec![(0.5, 1.0), (1.0, 0.5), (0.68, 0.5), (0.68, 0.0), (0.32, 0.0), (0.32, 0.5), (0.0, 0.5)],
                4 => vec![(1.0, 0.0), (1.0, 0.55), (0.78, 0.33), (0.35, 0.76), (0.24, 0.65), (0.67, 0.22), (0.45, 0.0)],
                5 => vec![(1.0, 1.0), (0.45, 1.0), (0.67, 0.78), (0.24, 0.35), (0.35, 0.24), (0.78, 0.67), (1.0, 0.45)],
                6 => vec![(0.5, 0.05), (0.95, 0.95), (0.05, 0.95)],
                7 => vec![(0.5, 0.05), (0.95, 0.5), (0.5, 0.95), (0.05, 0.5)],
                8 => vec![(0.12, 0.05), (0.88, 0.35), (0.12, 0.65), (0.12, 0.95), (0.05, 0.95), (0.05, 0.05)],
                9 => vec![(0.38, 0.92), (0.95, 0.15), (0.82, 0.05), (0.35, 0.68), (0.15, 0.48), (0.05, 0.58)],
                10 => vec![(0.12, 0.26), (0.36, 0.5), (0.12, 0.74), (0.26, 0.88), (0.5, 0.64), (0.74, 0.88), (0.88, 0.74), (0.64, 0.5), (0.88, 0.26), (0.74, 0.12), (0.5, 0.36), (0.26, 0.12)],
                11 => vec![(0.4, 0.05), (0.6, 0.05), (0.56, 0.62), (0.44, 0.62), (0.44, 0.75), (0.56, 0.75), (0.56, 0.95), (0.44, 0.95)],
                12 => vec![(0.1, 0.1), (0.9, 0.1), (0.9, 0.9), (0.1, 0.9)],
                13 => vec![(0.1, 0.7), (0.25, 0.7), (0.25, 0.9), (0.1, 0.9)],
                14 => vec![(0.1, 0.7), (0.25, 0.7), (0.25, 0.5), (0.45, 0.5), (0.45, 0.9), (0.1, 0.9)],
                15 => vec![(0.1, 0.7), (0.25, 0.7), (0.25, 0.5), (0.45, 0.5), (0.45, 0.3), (0.65, 0.3), (0.65, 0.9), (0.1, 0.9)],
                16 => vec![(0.1, 0.7), (0.25, 0.7), (0.25, 0.5), (0.45, 0.5), (0.45, 0.3), (0.65, 0.3), (0.65, 0.1), (0.85, 0.1), (0.85, 0.9), (0.1, 0.9)],
                17 => vec![(0.05, 0.8), (0.2, 0.8), (0.2, 0.6), (0.4, 0.6), (0.4, 0.4), (0.6, 0.4), (0.6, 0.2), (0.8, 0.2), (0.8, 0.05), (0.95, 0.05), (0.95, 0.95), (0.05, 0.95)],
                18 => (0..20).map(|k| { let a = k as f32 / 20.0 * std::f32::consts::TAU; (0.5 + 0.45 * a.cos(), 0.5 + 0.45 * a.sin()) }).collect(),
                19 => vec![(0.5, 0.5), (0.5, 0.05), (0.95, 0.05), (0.95, 0.5)],
                20 => vec![(0.5, 0.05), (0.95, 0.05), (0.95, 0.95), (0.5, 0.95)],
                21 => vec![(0.5, 0.05), (0.95, 0.05), (0.95, 0.95), (0.05, 0.95), (0.05, 0.5), (0.5, 0.5)],
                // A five-pointed star, a triangle pointing down, a bar.
                23 => (0..10).map(|k| { let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0; let r = if k % 2 == 0 { 0.5 } else { 0.2 }; (0.5 + r * a.cos(), 0.55 + r * a.sin()) }).collect(),
                24 => vec![(0.05, 0.1), (0.95, 0.1), (0.5, 0.9)],
                // A box filled by none, a quarter, a half, three quarters and all of it (5Boxes).
                26 => vec![(0.1, 0.1), (0.9, 0.1), (0.9, 0.9), (0.1, 0.9), (0.1, 0.8), (0.8, 0.8), (0.8, 0.2), (0.2, 0.2), (0.2, 0.8), (0.1, 0.8)],
                27 => vec![(0.1, 0.5), (0.5, 0.5), (0.5, 0.9), (0.1, 0.9)],
                28 => vec![(0.1, 0.5), (0.9, 0.5), (0.9, 0.9), (0.1, 0.9)],
                29 => vec![(0.1, 0.1), (0.5, 0.1), (0.5, 0.5), (0.9, 0.5), (0.9, 0.9), (0.1, 0.9)],
                30 => vec![(0.1, 0.1), (0.9, 0.1), (0.9, 0.9), (0.1, 0.9)],
                25 => vec![(0.05, 0.4), (0.95, 0.4), (0.95, 0.6), (0.05, 0.6)],
                _ => (0..20).map(|k| { let a = k as f32 / 20.0 * std::f32::consts::TAU; (0.5 + 0.5 * a.cos(), 0.5 + 0.5 * a.sin()) }).collect(),
            };
            let polygon = unit.into_iter().map(|(u, v)| (x0 + u * size, y0 + v * size)).collect();
            out.diagonal_shapes.push((polygon, 0.0, hsla(opaque(color))));
        }
    }
    // Borders: unmerged cells and merged ranges draw their own outer edges.
    let mut in_merge: HashMap<(u32, u32), CellRange> = HashMap::new();
    let mut merge_fallback_tl: std::collections::HashSet<(u32, u32)> = Default::default();
    for m in &sheet.merges {
        let mut has_covered = false;
        for r in m.first_row..=m.last_row {
            for c in m.first_column..=m.last_column {
                in_merge.insert((r, c), *m);
                if (r, c) != (m.first_row, m.first_column) && sheet.cell(r, c).is_some() {
                    has_covered = true;
                }
            }
        }
        if !has_covered {
            merge_fallback_tl.insert((m.first_row, m.first_column));
        }
    }
    let row_break = |r: u32| ctx.print && r > 0 && (r as usize) < ys.len() && ctx.breaks.0.contains(&ys[r as usize]);
    let col_break = |c: u32| ctx.print && c > 0 && (c as usize) < xs.len() && ctx.breaks.1.contains(&xs[c as usize]);
    // A page's first row (column) after a break has its lines centred on its grid line as the sheet's first has (`CENTRE_FIRST_LINE`) when Excel for Windows prints it
    // (GitHub issue #189: its PDFs of 4 workbooks of 128 rows of 10 to 30 pt and 60 to 70 pt, a thin box round each cell, the first line of pages 2 to 6 at [54.0, 54.96] pt
    // as page 1's, not from the grid line down, [54.48, 55.44]; a sheet of 8 columns broken after the 4th, the first column's line of page 2 at [54.0, 54.96] pt as page 1's).
    let centred_page_start = ctx.print && ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows && CENTRE_FIRST_LINE;
    let (page_start_row, page_start_column) = (|r: u32| !centred_page_start && row_break(r), |c: u32| !centred_page_start && col_break(c));
    let side_of = |s: &CellStyle, edge: u8| -> Option<ibis_doc_model::Border> {
        match edge {
            0 => s.top,
            1 => s.bottom,
            2 => s.left,
            _ => s.right,
        }
    };
    let column_style_of = |c: u32| -> Option<u32> {
        if c > ctx.column_style_to.get() {
            return None;
        }
        sheet.column_styles.iter().find(|&&(first, last, _)| first <= c && c <= last).map(|&(_, _, style)| style)
    };
    let border_at = |r: Option<u32>, c: Option<u32>, edge: u8| -> Option<ibis_doc_model::Border> {
        let (r, c) = (r?, c?);
        if let Some(m) = in_merge.get(&(r, c)) {
            let on_perimeter = match edge {
                0 => r == m.first_row,
                1 => r == m.last_row,
                2 => c == m.first_column,
                _ => c == m.last_column,
            };
            if !on_perimeter {
                return None;
            }
            let own = sheet.cell(r, c).and_then(|cell| side_of(style_of(cell.style), edge));
            if own.is_some() || !merge_fallback_tl.contains(&(m.first_row, m.first_column)) {
                return own;
            }
            return sheet.cell(m.first_row, m.first_column).and_then(|cell| side_of(style_of(cell.style), edge));
        }
        if (edge == 2 && center_across_inner.contains(&(r, c)))
            || (edge == 3 && center_across_inner.contains(&(r, c + 1)))
        {
            return None;
        }
        // A cell no one wrote shows the style of its column (`Sheet::column_styles`), as the empty cells `column_style_cells` made do.
        let style = sheet.cell(r, c).map(|cell| cell.style).or_else(|| column_style_of(c));
        style.and_then(|style| side_of(style_of(style), edge))
    };
    // A cell of a row or column that is 0 high or wide (hidden, collapsed, filtered out) has no line on the screen or on paper, not even on
    // the side it shares with a cell shown: it neither draws its line there nor beats the shown cell's (#429; Excel 365's PDFs of
    // test/editing/issue429, thick, double and medium lines of hidden rows and columns included).
    let neighbour_edge = |r: u32, c: u32, edge: u8| -> Option<ibis_doc_model::Border> {
        let (nr, nc) = match edge {
            0 => (r.checked_sub(1), Some(c)),
            1 => (Some(r + 1), Some(c)),
            2 => (Some(r), c.checked_sub(1)),
            _ => (Some(r), Some(c + 1)),
        };
        if nr.is_some_and(&row_hidden) || nc.is_some_and(&col_hidden) {
            return None;
        }
        match edge {
            0 => (!row_break(r)).then(|| border_at(nr, nc, 1)).flatten(),
            1 => (!row_break(r + 1)).then(|| border_at(nr, nc, 0)).flatten(),
            2 => (!col_break(c)).then(|| border_at(nr, nc, 3)).flatten(),
            _ => (!col_break(c + 1)).then(|| border_at(nr, nc, 2)).flatten(),
        }
    };
    let beaten = |own: &Option<ibis_doc_model::Border>, other: Option<ibis_doc_model::Border>, other_first: bool| match (own, other) {
        (Some(o), Some(n)) => {
            let (a, b) = (border_rank(o.line), border_rank(n.line));
            b > a || (b == a && other_first)
        }
        _ => false,
    };
    // The line that shows on the edge `edge` of the cell at (`r`, `c`) (the one that wins the cell's own and its neighbour's), for the ends
    // of the lines that meet it at a corner (`win_corner_end`); none for a cell outside the sheet or in a row or column that is not shown.
    let edge_line = |r: Option<u32>, c: Option<u32>, edge: u8| -> Option<BorderLine> {
        let (r, c) = (r?, c?);
        if row_hidden(r) || col_hidden(c) {
            return None;
        }
        let (own, other) = (border_at(Some(r), Some(c), edge), neighbour_edge(r, c, edge));
        if beaten(&own, other, edge % 2 == 0) { other.map(|b| b.line) } else { own.or(other).map(|b| b.line) }
    };
    let has_turned = sheet.styles.iter().any(|s| leans(s.rotation).is_some());
    // Whether the neighbour's line shows on an edge instead of the cell's own. On the edges of a turned cell the darker of two lines of the same style shows, whichever
    // cell it is of (Excel 365's PDF of `slanted-lines-3.xlsx`, sheet ties: 12 pairs of colours, both ways, on a side and on a top).
    let turned_at = |r: Option<u32>, c: Option<u32>| r.zip(c).and_then(|(r, c)| sheet.cell(r, c)).is_some_and(|cell| leans(style_of(cell.style).rotation).is_some());
    let loses = |r: u32, c: u32, edge: u8| -> bool {
        let (own, other) = (border_at(Some(r), Some(c), edge), neighbour_edge(r, c, edge));
        if has_turned && let (Some(o), Some(n)) = (own, other) && o.line == n.line && o.color.luma() != n.color.luma() {
            let (nr, nc) = match edge {
                0 => (r.checked_sub(1), Some(c)),
                1 => (Some(r + 1), Some(c)),
                2 => (Some(r), c.checked_sub(1)),
                _ => (Some(r), Some(c + 1)),
            };
            if turned_at(Some(r), Some(c)) || turned_at(nr, nc) {
                return n.color.luma() < o.color.luma();
            }
        }
        beaten(&own, other, edge % 2 == 0)
    };
    // The line that shows on an edge, as `edge_line`, with its colour.
    let shown_at = |r: u32, c: u32, edge: u8| -> Option<ibis_doc_model::Border> {
        let own = border_at(Some(r), Some(c), edge);
        let other = neighbour_edge(r, c, edge);
        if loses(r, c, edge) { other } else { own.or(other) }
    };
    // A turned cell with a line on an edge, its own or its neighbour's, is slanted: its bottom edge stays and its top edge moves by its height times this, `cot(turn)`
    // the way its text leans (`leans`); a merged range never is. Excel 365's PDFs of `test/fixtures/office-truth/498-rotated-short-row/slanted-lines.xlsx` and `-2.xlsx`.
    let lean = |r: u32, c: u32| -> Option<f32> {
        if !has_turned || in_merge.contains_key(&(r, c)) || row_hidden(r) || col_hidden(c) {
            return None;
        }
        let style = sheet.cell(r, c).map(|cell| cell.style).or_else(|| column_style_of(c))?;
        leans(style_of(style).rotation).filter(|_| (0..4).any(|edge| edge_line(Some(r), Some(c), edge).is_some()))
    };
    // Whether a slanted cell moves the edge `edge` of the cell at (`r`, `c`) off the grid line: a slanted cell's top and sides, and those edges as the cells around
    // it share them. (The slanted cell draws them, `slanted` below; a line that ends on such an edge ends as where no line meets it.)
    let moved = |r: u32, c: u32, edge: u8| -> bool {
        has_turned
            && match edge {
                0 => lean(r, c).is_some(),
                1 => !row_break(r + 1) && lean(r + 1, c).is_some(),
                2 => lean(r, c).is_some() || (c > 0 && !col_break(c) && lean(r, c - 1).is_some()),
                _ => lean(r, c).is_some() || (!col_break(c + 1) && lean(r, c + 1).is_some()),
            }
    };
    let edge_line = |r: Option<u32>, c: Option<u32>, edge: u8| edge_line(r, c, edge).filter(|_| !r.zip(c).is_some_and(|(r, c)| moved(r, c, edge)));
    if has_turned {
        for (&(r, c), cell) in out.cell_ids.iter().zip(out.cells.iter_mut()) {
            cell.lined = lean(r, c).is_some();
        }
    }
    // The line a corner's end follows: of the two that meet it from either side of the line (a row's line meets the column lines of the
    // rows above and below it), the one that wins at a corner. Excel's PDF of #429's book: the bottom line of B17:E17 (E17 has no line on
    // its right) runs over the thin line on the right of E18:E20 below it, as far as the top line of F18 begins.
    let meeting = |a: Option<BorderLine>, b: Option<BorderLine>| if corner_priority(b) > corner_priority(a) { b } else { a };
    // The slanted cells of the part. Their sides lean with them (the side a cell shares with the one after it with that one, when it is slanted too), up to a merged range,
    // which covers what leans over it. `slant_off`: Excel draws the sides half a thin line before the grid line's centre, in a right to left sheet too; on the screen the
    // lines are the pixel before the grid line.
    let slant_half = if ctx.print { WIN_GRID_ABOVE_LINE_CENTRE_PT * px_per_point } else { 0.5 };
    let slant_off = if ctx.print && sheet.right_to_left { slant_half } else { -slant_half };
    let mut row_merges: HashMap<u32, Vec<CellRange>> = HashMap::new();
    for m in sheet.merges.iter().filter(|_| has_turned) {
        for r in m.first_row..=m.last_row {
            row_merges.entry(r).or_default().push(*m);
        }
    }
    let merges_of = |r: u32| row_merges.get(&r).into_iter().flatten();
    let mut slanted: HashMap<(u32, u32), SlantedCell> = HashMap::new();
    // The straight lines between two columns that a slanted side crosses are not drawn (Excel 365's PDF of `slanted-lines-4.xlsx`): how far the sides of a row reach.
    let mut crossed: HashMap<u32, Vec<(f32, f32)>> = HashMap::new();
    for cell in part_cells.iter().filter(|_| has_turned) {
        let (r, c) = (cell.row, cell.column);
        let (left, right, top, bottom) = (x(c), x(c + 1), y(r), y(r + 1));
        let Some(own) = lean(r, c).filter(|_| bottom > top && right > left) else { continue };
        let before = (c > 0 && !col_break(c)).then(|| lean(r, c - 1));
        let after = (!col_break(c + 1)).then(|| lean(r, c + 1));
        let next = after.flatten();
        let (move_left, move_right) = (own * (bottom - top), next.unwrap_or(own) * (bottom - top));
        let foot_y = if ctx.print { bottom } else { bottom - slant_half };
        let room = (
            merges_of(r).filter(|m| m.last_column < c).map(|m| x(m.last_column + 1)).fold(f32::MIN, f32::max),
            merges_of(r).filter(|m| m.first_column > c).map(|m| x(m.first_column)).fold(f32::MAX, f32::min),
        );
        let side = |at: f32, moved: f32| ((at + slant_off, foot_y), (at + slant_off + moved, foot_y - (bottom - top)));
        // The part of a side before the merged range it leans over.
        let kept = |(foot, end): ((f32, f32), (f32, f32))| {
            let limit = end.0.clamp(room.0, room.1);
            let share = if end.0 == foot.0 { 1.0 } else { ((limit - foot.0) / (end.0 - foot.0)).clamp(0.0, 1.0) };
            (foot, (foot.0 + (end.0 - foot.0) * share, foot.1 + (end.1 - foot.1) * share))
        };
        let (left_side, right_side) = (side(left, move_left), side(right, move_right));
        let lines = [shown_at(r, c, 2).map(|b| (b, kept(left_side))), shown_at(r, c, 3).filter(|_| next.is_none()).map(|b| (b, kept(right_side)))];
        for (_, (foot, end)) in lines.iter().flatten() {
            let (a, z) = (foot.0 - slant_off, end.0 - slant_off);
            crossed.entry(r).or_default().push((a.min(z), a.max(z)));
        }
        slanted.insert((r, c), SlantedCell { left: left_side, right: right_side, move_left, move_right, lines, room, plain_before: before == Some(None), plain_after: after == Some(None) });
    }
    let is_crossed = |r: u32, at: f32| crossed.get(&r).is_some_and(|sides| sides.iter().any(|&(from, to)| from < at && at < to));
    let (mut slanted_tops, mut slanted_top_rows): (Vec<Quad>, Vec<(f32, f32)>) = Default::default();
    for cell in part_cells {
        let (r, c) = (cell.row, cell.column);
        if in_merge.contains_key(&(r, c)) {
            continue;
        }
        let own_top = border_at(Some(r), Some(c), 0);
        let own_bottom = border_at(Some(r), Some(c), 1);
        let own_left = border_at(Some(r), Some(c), 2);
        let own_right = border_at(Some(r), Some(c), 3);
        let (left, right, top, bottom) = (x(c), x(c + 1), y(r), y(r + 1));
        // Excel's PDF of xlsx-XBRD: a row's line runs [left - 1, right] pt,
        // whatever its style and the cell's other lines; a column's line
        // from the top of the line above its top end ([top − 1] for none or
        // a thin one, top − 2 for a medium or thick one) down to the
        // bottom of the line below its bottom end (bottom, or bottom + 1
        // under a thick or double one).
        let effective_top_border = own_top.or_else(|| neighbour_edge(r, c, 0));
        let effective_bottom_border = own_bottom.or_else(|| neighbour_edge(r, c, 1));
        let border_unit = if ctx.print { px_per_point } else { 1.0 };
        let line_units = |line: BorderLine| if ctx.print { line.width() } else { screen_border_pixels(line) };
        let near = |b: &Option<ibis_doc_model::Border>| b.map_or(1.0, |b| line_units(b.line).min(2.0).max(1.0)) * border_unit;
        let far = |b: &Option<ibis_doc_model::Border>| b.map_or(0.0, |b| (line_units(b.line) - line_units(b.line).min(2.0)).max(0.0)) * border_unit;
        // Where lines meet, the left one reaches over the top one's end
        // and the top one starts at the grid line; the right one starts
        // under the top line, which runs on over it (Excel's PDF of
        // xlsx-XBRD, "all" of each style: the dashes there show it).
        // border_quads takes a column's line from a point above `from`.
        let effective_left_line = own_left.or_else(|| neighbour_edge(r, c, 2));
        let effective_right_line = own_right.or_else(|| neighbour_edge(r, c, 3));
        let v_from = top - (near(&effective_top_border) - border_unit);
        let v_from_right = if effective_top_border.is_some() { top + border_unit + far(&effective_top_border) } else { top };
        let v_to = bottom + far(&effective_bottom_border);
        let h_from = if effective_left_line.is_some() { left + far(&effective_left_line) } else { left - border_unit };
        let h_to = right + far(&effective_right_line);
        let win_ends = (ctx.print && ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows && ctx.print_scale > 0.0).then_some(ctx.print_scale as f32);
        let edges = [
            (&own_top, true, page_start_row(r), top, h_from, h_to, moved(r, c, 0) || loses(r, c, 0)),
            (&own_bottom, true, false, bottom, h_from, h_to, moved(r, c, 1) || loses(r, c, 1)),
            (&own_left, false, page_start_column(c), left, v_from, v_to, moved(r, c, 2) || is_crossed(r, left) || loses(r, c, 2)),
            (&own_right, false, false, right, v_from_right, v_to, moved(r, c, 3) || is_crossed(r, right) || loses(r, c, 3)),
        ];
        // Where two double lines meet, Excel draws two boxes: the outer
        // lines run on to the outer corner, the inner ones stop at the inner
        // one (its PDF of xlsx-XBRD, "double all").
        let is_double = |b: &Option<ibis_doc_model::Border>| b.is_some_and(|b| b.line == BorderLine::Double);
        let effective_left = own_left.or_else(|| neighbour_edge(r, c, 2));
        let effective_right = own_right.or_else(|| neighbour_edge(r, c, 3));
        let corners = [
            (is_double(&effective_left), is_double(&effective_right)),
            (is_double(&effective_left), is_double(&effective_right)),
            (is_double(&effective_top_border), is_double(&effective_bottom_border)),
            (is_double(&effective_top_border), is_double(&effective_bottom_border)),
        ];
        for (i, (b, horizontal, at_page_start, at, from, to, edge_beaten)) in edges.into_iter().enumerate() {
            if edge_beaten {
                continue;
            }
            if let Some(b) = b {
                let lines = if horizontal { &mut out.borders } else { &mut out.vertical_borders };
                let (start_double, end_double) = corners[i];
                // Excel for Windows: the ends follow the lines that meet at each corner (`win_corner_end`).
                let (from, to) = if let Some(s) = win_ends {
                    // The line that shows on a shared edge (the one that wins the cell's own and its neighbour's).
                    let shown = |edge: u8| shown_at(r, c, edge).filter(|_| !moved(r, c, edge)).map(|b| b.line);
                    let (left_line, right_line) = (shown(2), shown(3));
                    let (top_line, bottom_line) = (shown(0), shown(1));
                    // The lines across the line from this cell meet the same corners: the row above's or below's columns, the column before's or after's rows.
                    let across_row = if i == 0 { r.checked_sub(1) } else { Some(r + 1) };
                    let across_column = if i == 2 { c.checked_sub(1) } else { Some(c + 1) };
                    let (left_line, right_line) = match i {
                        0 | 1 => (meeting(left_line, edge_line(across_row, Some(c), 2)), meeting(right_line, edge_line(across_row, Some(c), 3))),
                        _ => (left_line, right_line),
                    };
                    let (top_line, bottom_line) = match i {
                        2 | 3 => (meeting(top_line, edge_line(Some(r), across_column, 0)), meeting(bottom_line, edge_line(Some(r), across_column, 1))),
                        _ => (top_line, bottom_line),
                    };
                    let end = |other: Option<BorderLine>, start: bool, wins_tie: bool| win_corner_end(b.line, other, start, wins_tie, s, px_per_point);
                    match i {
                        0 | 1 => (left + end(left_line, true, false), right + end(right_line, false, true)),
                        2 => (top + end(top_line, true, true), bottom + end(bottom_line, false, true)),
                        _ => (top + end(top_line, true, false), bottom + end(bottom_line, false, true)),
                    }
                } else {
                    (from, to)
                };
                if b.line == BorderLine::Double && (start_double || end_double) && win_ends.is_none() {
                    // Excel for Windows prints each of the two lines (and the gap) as round(8 s) printer pixels (see `border_quads`).
                    let win_unit = (ctx.print && ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows && ctx.print_scale > 0.0).then(|| {
                        let s = ctx.print_scale as f32;
                        (8.0 * s + 0.5).floor().max(1.0) * (72.0 / 600.0) * border_unit / s
                    });
                    let p = win_unit.unwrap_or(border_unit);
                    let color = hsla(opaque(b.color));
                    // The line nearer the cell's start side ([at − 2, at − 1])
                    // and the one after it ([at, at + 1]); which is outer
                    // depends on the side (top and left: the first).
                    let first_outer = i == 0 || i == 2;
                    let (lo, hi) = if horizontal { (left, right) } else { (top, bottom) };
                    let at_shifted = if at_page_start { at + 2.0 * p } else { at };
                    // Excel for Windows centres the pair on the grid line ([at − 1½, at − ½] and [at + ½, at + 1½]; see `border_quads`).
                    let win_print = ctx.print && ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows && !at_page_start;
                    let offsets = if win_print { [(-1.5, first_outer), (0.5, !first_outer)] } else { [(-2.0, first_outer), (0.0, !first_outer)] };
                    for (offset, outer) in offsets {
                        let a = if start_double { if outer { lo - 2.0 * p } else { lo } } else if horizontal || win_print { from } else { from - p };
                        let z = if end_double { if outer { hi + p } else { hi - p } } else { to };
                        let edge = at_shifted + offset * p;
                        let rect = if horizontal { (a, edge, z - a, p) } else { (edge, a, p, z - a) };
                        lines.push(Quad { rect, color });
                    }
                    continue;
                }
                border_quads(b, horizontal, at_page_start, at, from, to, px_per_point, lines);
            }
        }
        if let Some(cell) = slanted.get(&(r, c)) {
            // A slanted cell: its sides, its top between their upper ends, and where a cell beside it is not slanted and the top moved away from it, that cell's top line
            // runs on to there. Drawn over the lines of the plain cells.
            if let Some(i) = turned_fills.get(&(r, c)) {
                let color = std::mem::replace(&mut out.fills[*i], Quad { rect: (left, top, 0.0, 0.0), color: Hsla::default() }).color;
                let ((x0, y0), (x1, y1)) = cell.left;
                let ((x2, _), (x3, _)) = cell.right;
                let mut shapes = vec![vec![(x0, y0), (x2, y0), (x3, y1), (x1, y1)]];
                if ctx.print {
                    // Excel fills a thin line's height under the bottom line's centre too.
                    let under = y0 + 2.0 * slant_half;
                    shapes.push(vec![(x0, y0), (x2, y0), (x2, under), (x0, under)]);
                }
                for shape in shapes {
                    let shape = clip_to_box(&shape, (cell.room.0, f32::MIN, cell.room.1, f32::MAX));
                    if shape.len() >= 3 {
                        out.slanted_fills.push((shape, color));
                    }
                }
            }
            for (b, (foot, end)) in cell.lines.iter().flatten() {
                slanted_line(b, *foot, *end, px_per_point, &mut out);
            }
            if let Some(b) = shown_at(r, c, 0) {
                let mut line = |b: &ibis_doc_model::Border, from: f32, to: f32| {
                    if to > from {
                        border_quads(b, true, page_start_row(r), top, from, to, px_per_point, &mut slanted_tops);
                    }
                };
                if cell.plain_before && cell.move_left > 0.0 && let Some(plain) = shown_at(r, c - 1, 0) {
                    line(&plain, left, left + cell.move_left);
                }
                if cell.plain_after && cell.move_right < 0.0 && let Some(plain) = shown_at(r, c + 1, 0) {
                    line(&plain, right + cell.move_right, right);
                }
                // From the left side's upper end (on the screen its pixel) to half a line past the right one's.
                line(&b, left + slant_off + cell.move_left - if ctx.print { 0.0 } else { slant_half }, right + slant_off + cell.move_right + slant_half);
                slanted_top_rows.resize(slanted_tops.len(), (top, bottom));
            }
        }
        out.border_rows.resize(out.borders.len(), (top, bottom));
    }
    // Merged ranges: draw outer perimeter borders. If perimeter cells define their own
    // borders, use them; otherwise (when covered cells are omitted) fall back to the top-left cell's border styling.
    // Adjacent cells with identical borders along an edge are grouped into contiguous segments.
    for m in sheet.merges.iter().filter(|m| in_part(m.first_row)) {
        // Excel for Windows: a merged range's outer lines end by the lines that meet at its corners (`win_corner_end`).
        let win_ends = (ctx.print && ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows && ctx.print_scale > 0.0).then_some(ctx.print_scale as f32);
        let shown_at = |r: u32, c: u32, edge: u8| shown_at(r, c, edge).filter(|_| !moved(r, c, edge));
        let (left_line, right_line) = (shown_at(m.first_row, m.first_column, 2).map(|b| b.line), shown_at(m.first_row, m.last_column, 3).map(|b| b.line));
        let (top_line, bottom_line) = (shown_at(m.first_row, m.first_column, 0).map(|b| b.line), shown_at(m.last_row, m.first_column, 1).map(|b| b.line));
        // The shift of an edge's first and last coordinate: [start, end] for the border (of the edge's own style) at those cells.
        let ends = |first: Option<ibis_doc_model::Border>, last: Option<ibis_doc_model::Border>, start_line: Option<BorderLine>, end_line: Option<BorderLine>, start_tie: bool| -> (f32, f32) {
            match win_ends {
                Some(s) => (
                    first.map_or(0.0, |b| win_corner_end(b.line, start_line, true, start_tie, s, px_per_point)),
                    last.map_or(0.0, |b| win_corner_end(b.line, end_line, false, true, s, px_per_point)),
                ),
                None => (0.0, 0.0),
            }
        };
        // As a cell's: the lines across each edge meet its corners too (`meeting`).
        let (above, below, before, after) = (m.first_row.checked_sub(1), Some(m.last_row + 1), m.first_column.checked_sub(1), Some(m.last_column + 1));
        let top_ends = ends(
            border_at(Some(m.first_row), Some(m.first_column), 0),
            border_at(Some(m.first_row), Some(m.last_column), 0),
            meeting(left_line, edge_line(above, Some(m.first_column), 2)),
            meeting(right_line, edge_line(above, Some(m.last_column), 3)),
            false,
        );
        let bottom_ends = ends(
            border_at(Some(m.last_row), Some(m.first_column), 1),
            border_at(Some(m.last_row), Some(m.last_column), 1),
            meeting(left_line, edge_line(below, Some(m.first_column), 2)),
            meeting(right_line, edge_line(below, Some(m.last_column), 3)),
            false,
        );
        let left_ends = ends(
            border_at(Some(m.first_row), Some(m.first_column), 2),
            border_at(Some(m.last_row), Some(m.first_column), 2),
            meeting(top_line, edge_line(Some(m.first_row), before, 0)),
            meeting(bottom_line, edge_line(Some(m.last_row), before, 1)),
            true,
        );
        let right_ends = ends(
            border_at(Some(m.first_row), Some(m.last_column), 3),
            border_at(Some(m.last_row), Some(m.last_column), 3),
            meeting(top_line, edge_line(Some(m.first_row), after, 0)),
            meeting(bottom_line, edge_line(Some(m.last_row), after, 1)),
            false,
        );
        let (xs_shifted, ys_shifted) = (
            |ends: (f32, f32)| move |c: u32| x(c) + if c == m.first_column { ends.0 } else if c == m.last_column + 1 { ends.1 } else { 0.0 },
            |ends: (f32, f32)| move |r: u32| y(r) + if r == m.first_row { ends.0 } else if r == m.last_row + 1 { ends.1 } else { 0.0 },
        );
        // A piece of an edge that is a hidden cell's (its row or column 0 high or wide) is not drawn, as a cell's own line is not (#429).
        // Top edge: at y(m.first_row), from x(m.first_column) to x(m.last_column + 1)
        draw_contiguous_borders(
            m.first_column,
            m.last_column,
            xs_shifted(top_ends),
            |c| {
                let own = border_at(Some(m.first_row), Some(c), 0).filter(|_| !row_hidden(m.first_row) && !col_hidden(c));
                (!moved(m.first_row, c, 0) && !loses(m.first_row, c, 0)).then_some(own).flatten()
            },
            true,
            page_start_row(m.first_row),
            y(m.first_row),
            px_per_point,
            &mut out.borders,
        );

        // Bottom edge: at y(m.last_row + 1), from x(m.first_column) to x(m.last_column + 1)
        draw_contiguous_borders(
            m.first_column,
            m.last_column,
            xs_shifted(bottom_ends),
            |c| {
                let own = border_at(Some(m.last_row), Some(c), 1).filter(|_| !row_hidden(m.last_row) && !col_hidden(c));
                (!moved(m.last_row, c, 1) && !loses(m.last_row, c, 1)).then_some(own).flatten()
            },
            true,
            false,
            y(m.last_row + 1),
            px_per_point,
            &mut out.borders,
        );
        out.border_rows.resize(out.borders.len(), (y(m.first_row), y(m.last_row + 1)));

        // Left edge: at x(m.first_column), from y(m.first_row) to y(m.last_row + 1)
        draw_contiguous_borders(
            m.first_row,
            m.last_row,
            ys_shifted(left_ends),
            |r| {
                let own = border_at(Some(r), Some(m.first_column), 2).filter(|_| !row_hidden(r) && !col_hidden(m.first_column));
                (!moved(r, m.first_column, 2) && !loses(r, m.first_column, 2)).then_some(own).flatten()
            },
            false,
            page_start_column(m.first_column),
            x(m.first_column),
            px_per_point,
            &mut out.vertical_borders,
        );

        // Right edge: at x(m.last_column + 1), from y(m.first_row) to y(m.last_row + 1)
        draw_contiguous_borders(
            m.first_row,
            m.last_row,
            ys_shifted(right_ends),
            |r| {
                let own = border_at(Some(r), Some(m.last_column), 3).filter(|_| !row_hidden(r) && !col_hidden(m.last_column));
                (!moved(r, m.last_column, 3) && !loses(r, m.last_column, 3)).then_some(own).flatten()
            },
            false,
            false,
            x(m.last_column + 1),
            px_per_point,
            &mut out.vertical_borders,
        );
    }
    out.borders.append(&mut slanted_tops);
    out.border_rows.append(&mut slanted_top_rows);
    let show_grid = if ctx.print { sheet.print.grid_lines } else { sheet.grid_lines };
    if show_grid && whole {
        // Printed, black and round the sheet's edge too (Excel for Mac's
        // PDF of xlsx-XPAGE-26: 1 pt black lines, a box round the cells).
        let color = hsla(opaque(ibis_doc_model::Rgb(if ctx.print { 0 } else { GRID_COLOR })));
        let first = if ctx.print { 0 } else { 1 };
        let extra_cols = if !ctx.print { 50 } else { 0 };
        let extra_rows = if !ctx.print { 1000 } else { 0 };
        let total_cols = (columns + extra_cols).min(16_384);
        let total_rows = (sheet.rows.len() as u32 + extra_rows).min(1_048_576);
        let (w, h) = (x(total_cols), y(total_rows));
        let t = 1.0;
        // Both printed and on screen, a grid line takes the unit before the
        // cell's edge (`[grid - back, grid]`), matching thin borders and cell fills.
        let back = if ctx.print { px_per_point } else { t };
        for c in first..=total_cols {
            let cutouts: Vec<(f32, f32)> = sheet
                .merges
                .iter()
                .filter(|m| m.first_column < c && c <= m.last_column)
                .map(|m| (y(m.first_row), y(m.last_row + 1)))
                .collect();
            push_segmented_line(false, x(c) - back, if ctx.print { px_per_point } else { t }, h, cutouts, color, &mut out.grid);
        }
        for r in first..=total_rows {
            let cutouts: Vec<(f32, f32)> = sheet
                .merges
                .iter()
                .filter(|m| m.first_row < r && r <= m.last_row)
                .map(|m| (x(m.first_column), x(m.last_column + 1)))
                .collect();
            push_segmented_line(true, y(r) - back, if ctx.print { px_per_point } else { t }, w, cutouts, color, &mut out.grid);
        }
    }
    // Printed by Excel for Windows, the grid is lines of one printer pixel (1/600 inch: the printer's own pixel, the PDF's 0.12 pt) from each grid line on, and a box of 8 printer pixels
    // (0.96 pt) centred on the edges of each page's cells, whatever the scale, the paper and the Normal font (the 8 is not derived from anything: it is the width Excel's thin pen has on
    // a 600 dpi printer at 100 %, the same 8 as `border_quads`' thin border measured over 141 files; unlike a border's it does not follow the scale). Measured, K0177: Excel 365's PDFs
    // (a development PC, 2026-12-09) of `scripts/corpus/k0177_books.py`'s page-edge-borders.xlsx (i-gridlines, A4, 100 %, Calibri 11), grid-a4-calibri.xlsx (A4, 50, 75, 100 and 130 %,
    // Calibri 11) and grid-letter-meiryo.xlsx (Letter, the same scales, Meiryo UI 9): all 51 pages have every row's line [g, g + 0.12] pt with a stroke of 0.14 pt and the box
    // [g - 0.48, g + 0.48] round the page's cells, at its first and last row and column. (Excel for Mac's are 1 pt lines, above.)
    if show_grid && whole && ctx.print && ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows {
        out.grid.clear();
        let color = hsla(opaque(ibis_doc_model::Rgb(0)));
        let s = (ctx.print_scale as f32).max(0.01);
        // (A length of `n` printer pixels on the paper, in the sheet's units, which the scale `s` draws `s` times as long.)
        let pixels = |n: f32| n * (72.0 / 600.0) * px_per_point / s;
        let (hair, edge) = (pixels(1.0), pixels(8.0));
        // The printed range's grid: to the last row and column a cell is written in (Excel's PDF of the i-gridlines sheet: the box under row 80, nothing below).
        let total_cols = sheet.cells.iter().map(|c| c.column + 1).max().unwrap_or(0).min(columns.min(16_384));
        let total_rows = sheet.cells.iter().map(|c| c.row + 1).max().unwrap_or(0).min(1_048_576);
        let (w, h) = (x(total_cols), y(total_rows));
        for c in 0..=total_cols {
            let cutouts: Vec<(f32, f32)> = sheet.merges.iter().filter(|m| m.first_column < c && c <= m.last_column).map(|m| (y(m.first_row), y(m.last_row + 1))).collect();
            push_segmented_line(false, x(c), hair, h, cutouts, color, &mut out.grid);
            if c == 0 || c == total_cols || col_break(c) {
                push_segmented_line(false, x(c) - edge / 2.0, edge, h, Vec::new(), color, &mut out.grid);
            }
        }
        for r in 0..=total_rows {
            let cutouts: Vec<(f32, f32)> = sheet.merges.iter().filter(|m| m.first_row < r && r <= m.last_row).map(|m| (x(m.first_column), x(m.last_column + 1))).collect();
            push_segmented_line(true, y(r), hair, w, cutouts, color, &mut out.grid);
            if r == 0 || r == total_rows || row_break(r) {
                push_segmented_line(true, y(r) - edge / 2.0, edge, w, Vec::new(), color, &mut out.grid);
            }
        }
    }
    if !ctx.print && whole {
        // A cell with a threaded comment shows the thread's mark, not its
        // placeholder note's (Excel 365 keeps a note on such a cell for
        // older versions).
        let threaded = |r: u32, c: u32| sheet.threads.iter().any(|t| t.row == r && t.column == c);
        for thread in &sheet.threads {
            let range = merge_at.get(&(thread.row, thread.column)).copied().unwrap_or(CellRange {
                first_row: thread.row,
                first_column: thread.column,
                last_row: thread.row,
                last_column: thread.column,
            });
            let (right, top) = (x(range.last_column + 1), y(range.first_row));
            if right <= x(range.first_column) || y(range.last_row + 1) <= top {
                continue;
            }
            // Excel 365's purple mark (its colour and size not measured);
            // a resolved thread's in grey.
            let size = 6.0 * px_per_point;
            let color = hsla(opaque(ibis_doc_model::Rgb(if thread.done { 0xA6A6A6 } else { 0x7B3FBF })));
            out.comments.push(((right, top), (right - size, top), (right, top + size), color));
        }
        for comment in sheet.comments.iter().filter(|c| !threaded(c.row, c.column)) {
            let range = merge_at.get(&(comment.row, comment.column)).copied().unwrap_or(CellRange {
                first_row: comment.row,
                first_column: comment.column,
                last_row: comment.row,
                last_column: comment.column,
            });
            let right = x(range.last_column + 1);
            let top = y(range.first_row);
            let size = 4.5 * px_per_point;
            let red = hsla(opaque(ibis_doc_model::Rgb(0xED1C24)));
            out.comments.push(((right, top), (right - size, top), (right, top + size), red));
        }
    }
    // エラー チェック: the green triangle at the top left of a cell with an
    // error not ignored. Each part of rows has those of its own cells (the
    // check of every cell of a sheet at once took 0.5 to 1 s for each sheet
    // of a large workbook switched to).
    if !ctx.print && !whole {
        let green = hsla(opaque(ibis_doc_model::Rgb(0x00B050)));
        let size = 4.5 * px_per_point;
        super::error_check::ensure_rules();
        for (row, column, _) in ibis_doc_model::error_check::flagged_among(sheet, part_cells) {
            let range = merge_at.get(&(row, column)).copied().unwrap_or(CellRange { first_row: row, first_column: column, last_row: row, last_column: column });
            let (left, top) = (x(range.first_column), y(range.first_row));
            if x(range.last_column + 1) <= left || y(range.last_row + 1) <= top {
                continue;
            }
            out.comments.push(((left, top), (left + size, top), (left, top + size), green));
        }
    }
    let rects = |quads: &[Quad]| Bands::new(quads.iter().map(|q| q.rect));
    out.diagonal_shapes.extend(BORDER_SHAPES.with(|s| std::mem::take(&mut *s.borrow_mut())));
    out.dashed_lines.extend(BORDER_DASHES.with(|s| std::mem::take(&mut *s.borrow_mut())));
    row_gaps(&mut out.cells);
    if ctx.print {
        printed_row_belows(sheet, &mut out.cells, &out.cell_ids);
    }
    // Each part draws the sparklines in its rows (the base none).
    for group in &sheet.sparklines {
        sparkline_marks(sheet, group, &x, &y, &in_part, px_per_point, &ctx.sheets, &mut out);
    }
    out.border_rows.resize(out.borders.len(), (f32::MIN, f32::MAX));
    out.bands = [rects(&out.fills), rects(&out.grid), rects(&out.borders), rects(&out.vertical_borders)];
    out
}

/// Items by the bands of the sheet, from top to bottom, that they reach
/// into: a page or screenful of a long sheet paints only what is in it.
#[derive(Default, Clone)]
struct Bands {
    bands: Vec<Vec<u32>>,
    /// Each item's first band (`u32::MAX` for tall items kept in `tall`).
    first: Vec<u32>,
    /// Tall items spanning more than `TALL_BANDS` bands (e.g. full-sheet vertical grid lines when `XFD1048576` is edited):
    /// stored once as `(index, top, bottom)` so `Bands::new` stays O(N) instead of O(N * rows / 256).
    tall: Vec<(u32, f32, f32)>,
}

impl Bands {
    /// A band's height in pixels.
    const HEIGHT: f32 = 256.0;
    /// Items spanning more than this many bands go into `tall` instead of duplicating into every band.
    const TALL_BANDS: usize = 64;

    fn band(y: f32) -> usize {
        (y / Self::HEIGHT).max(0.0) as usize
    }

    /// Index the items at `rects` (left, top, width, height).
    fn new(rects: impl Iterator<Item = (f32, f32, f32, f32)>) -> Self {
        let mut out = Self::default();
        for (i, (_, top, _, height)) in rects.enumerate() {
            let bottom = top + height.max(0.0);
            let (first, last) = (Self::band(top), Self::band(bottom));
            if last.saturating_sub(first) > Self::TALL_BANDS {
                out.tall.push((i as u32, top, bottom));
                out.first.push(u32::MAX);
                continue;
            }
            if out.bands.len() <= last {
                out.bands.resize_with(last + 1, Vec::new);
            }
            for band in &mut out.bands[first..=last] {
                band.push(i as u32);
            }
            out.first.push(first as u32);
        }
        out
    }

    /// The items in the bands between `top` and `bottom`, each once: tall items
    /// overlapping `[top, bottom]`, then band by band, in their order within each.
    fn find(&self, top: f32, bottom: f32) -> Vec<u32> {
        if bottom < top || (self.bands.is_empty() && self.tall.is_empty()) {
            return Vec::new();
        }
        let mut out = Vec::new();
        for &(idx, t, b) in &self.tall {
            if b >= top && t <= bottom {
                out.push(idx);
            }
        }
        if !self.bands.is_empty() {
            let (first, last) = (Self::band(top), Self::band(bottom).min(self.bands.len() - 1));
            for b in first..=last.max(first) {
                let Some(band) = self.bands.get(b) else { break };
                // An item reaching over several bands comes with the first.
                out.extend(band.iter().copied().filter(|i| b == first || self.first[*i as usize] as usize == b));
            }
        }
        out
    }
}

/// The thinnest a border is drawn, in pixels: half a pixel on screen and in
/// pictures; in a PDF (drawn a pixel a point), under a third of a point, as
/// thin as Excel prints a thin border shrunk to fit its page.
fn thinnest_line() -> f32 {
    if crate::render::chart_view::VECTOR_EXPORT.with(|v| v.get()) { 0.3 } else { 0.5 }
}

// The rectangles of a border line along an edge from `from` to `to` at
// `at`: solid, two thin lines (double), or dots and dashes.
ibis_tls::thread_local! {
    /// Where the dash patterns start along a row and a column, in points
    /// from the sheet's origin, for the sheet being laid out (`layout`
    /// sets it: see `dash_anchors`).
    static DASH_ANCHOR: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((-39.0, -39.0)) };
    /// For a printed sheet, its scale on the paper and where its origin is
    /// on the paper in sheet points (`dash_anchors`, negated): dotted and
    /// hair lines are drawn on the paper's point grid (`hair_cells`).
    static PRINT_GRID: std::cell::Cell<Option<(f32, f32, f32)>> = const { std::cell::Cell::new(None) };
    /// Outlines `border_quads` makes besides rectangles (slanted dashes),
    /// moved into the layout's `diagonal_shapes`.
    static BORDER_SHAPES: std::cell::RefCell<Vec<(Vec<(f32, f32)>, f32, Hsla)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The dashed lines of printed borders (`border_quads`), moved into the layout's `dashed_lines`.
    static BORDER_DASHES: std::cell::RefCell<Vec<DashedLine>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Cut a dotted or hair line's rectangle (sheet points, x0, y0, x1, y1) as
/// Excel prints it: patterns of whole points of the paper, from its top-left
/// corner (its PDFs of xlsx-XBRD fill these lines with 8×8 pt tiles in the
/// page's own space): a dotted line along a row on the paper's even points
/// across, down a column on its even points down; a hair line on the
/// paper's checkerboard (column + row even). `grid` is (scale, origin x,
/// origin y) from `PRINT_GRID`.
/// `poly` (convex) cut to the box `(x0, y0, x1, y1)` (Sutherland–Hodgman).
fn clip_to_box(poly: &[(f32, f32)], (x0, y0, x1, y1): (f32, f32, f32, f32)) -> Vec<(f32, f32)> {
    let mut out: Vec<(f32, f32)> = poly.to_vec();
    let sides: [(usize, f32, bool); 4] = [(0, x0, true), (0, x1, false), (1, y0, true), (1, y1, false)];
    for (axis, at, keep_above) in sides {
        let input = std::mem::take(&mut out);
        let n = input.len();
        let inside = |q: (f32, f32)| {
            let v = if axis == 0 { q.0 } else { q.1 };
            if keep_above { v >= at } else { v <= at }
        };
        for k in 0..n {
            let (a, b) = (input[k], input[(k + 1) % n]);
            let (ia, ib) = (inside(a), inside(b));
            if ia {
                out.push(a);
            }
            if ia != ib {
                let (va, vb) = if axis == 0 { (a.0, b.0) } else { (a.1, b.1) };
                let t = (at - va) / (vb - va);
                out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
            }
        }
    }
    out
}

/// A hair line's squares on the paper's checkerboard (`r`: the line's rectangle in sheet points).
fn hair_cells(r: (f32, f32, f32, f32), grid: (f32, f32, f32)) -> Vec<(f32, f32, f32, f32)> {
    let (s, kx, ky) = grid;
    let (x0, y0, x1, y1) = r;
    let cells = |a: f32, b: f32, k: f32| -> Vec<(i64, f32, f32)> {
        let (first, last) = ((s * (k + a)).floor() as i64, (s * (k + b)).ceil() as i64);
        (first..last)
            .filter_map(|i| {
                let (lo, hi) = ((i as f32 / s - k).max(a), ((i + 1) as f32 / s - k).min(b));
                (hi > lo).then_some((i, lo, hi))
            })
            .collect()
    };
    let mut out = Vec::new();
    for (i, xa, xb) in cells(x0, x1, kx) {
        for (j, ya, yb) in cells(y0, y1, ky) {
            if (i + j).rem_euclid(2) == 0 {
                out.push((xa, ya, xb, yb));
            }
        }
    }
    out
}

/// The step, on the paper in points, of the tile Excel 365 fills a dotted border with: 8 x 8 pixels drawn 0.96 pt
/// square (its PDF's pattern: `XStep 0.96`), each row 4 pixels grey and 4 white, from the paper's corner: dots of
/// half the step, a step apart.
const DOT_STEP: f32 = 0.96;

/// The width of the stroke Excel for Windows draws a hair border with in a PDF, in paper points: the least line width of the format (the fill under it is 0.12 pt, one pixel of
/// 600 dpi; the two together look 0.14 pt thick).
const WIN_HAIR_STROKE_PT: f32 = 0.14;

/// The thinnest a printed hair line is drawn in pixels when the output is a raster, as it was drawn before (a quarter of the dotted tile's step).
const WIN_HAIR_FLOOR_PX: f32 = DOT_STEP / 4.0;

/// The dash pattern of a dotted border printed at `scale` (paper points per sheet point), in pixels (`px_per_point`
/// a sheet point): the lengths of a dot and a gap, and how far into them the line starts, `start` sheet points
/// from the sheet's origin, which is `origin` sheet points from the paper's corner.
fn dotted_pattern(scale: f32, origin: f32, start: f32, px_per_point: f32) -> (Vec<f32>, f32) {
    let px_per_paper_point = px_per_point / scale;
    let half = DOT_STEP / 2.0 * px_per_paper_point;
    (vec![half, half], (scale * (origin + start)).rem_euclid(DOT_STEP) * px_per_paper_point)
}

/// Where Excel starts the dash patterns of a sheet's borders, along a row
/// and down a column, in points from the sheet's origin: at the paper's
/// top-left corner, counted in the sheet's points, the sheet printed at
/// `scale`. Excel puts the sheet's origin `floor(ceil(margin) / scale)` sheet
/// points from the paper's edge: its PDFs (left and top margins 0.4 in =
/// 28.8 pt) put it 39, 33, 35, 34, 30 and 29 sheet points in at 73, 87, 81,
/// 83, 96 and 100 % (xlsx-XBRD, XALN, XFNT), and the dashes of `dashed`
/// (4 pt) and `mediumDashed` (12 pt) on those borders run on from there.
/// On screen (not printed) the same as printed at 100 %.
fn dash_anchors(sheet: &Sheet, scale: f64) -> (f32, f32) {
    let [left, _, top, _] = sheet.print.margins;
    let inset = |margin: i64| -((margin as f64 / 12_700.0).ceil() / scale.max(0.1)).floor() as f32;
    (inset(left), inset(top))
}

/// On and off lengths, in points, of a dashed border as Excel prints it
/// (measured from its PDF); `None` for a solid one. SlantDashDot prints solid.
fn dash_pattern(line: BorderLine) -> Option<&'static [f32]> {
    Some(match line {
        BorderLine::Dashed => &[3.0, 1.0],
        BorderLine::Dotted => &[1.0, 1.0],
        BorderLine::Hair => &[0.75, 0.75],
        BorderLine::MediumDashed => &[9.0, 3.0],
        BorderLine::DashDot | BorderLine::MediumDashDot => &[9.0, 3.0, 3.0, 3.0],
        BorderLine::DashDotDot | BorderLine::MediumDashDotDot => &[9.0, 3.0, 3.0, 3.0, 3.0, 3.0],
        _ => return None,
    })
}

/// Where a printed border line of Excel for Windows ends at a corner, as an offset from the grid line (printed pixels' worth of
/// `px_per_point` units, along the line: start = left/top end, else right/bottom end). Excel for Windows' PDFs of a cell with
/// every pair of styles on the two lines that meet (none, thin, medium, thick, double, hair; at 100 % and 75 %,
/// tasks/doc/xls-goal-20261112.md 10.): a line either runs over the other line (to its outer edge: the left/top one at a start,
/// the right/bottom one at an end) or stops at its inner edge, by priority: thick > medium > thin > hair > double > no line,
/// and a tie goes to the line that was named `wins_tie` for that corner (a horizontal line stops at a vertical one on the
/// left; the vertical lines run over a horizontal one at their bottom end and, on the left, at their top end; on the right a
/// horizontal one runs over the vertical line's top). A line's edges are those of its drawing: thin, medium and thick are
/// round(8 s), round(16 s), round(24 s) printer pixels wide centred on the grid line, a double is three round(8 s) pixels, a
/// hair and no line are one printer pixel to the right/below the grid line.
/// Which line wins at a corner of Excel for Windows' print (`win_corner_end`): thick > medium > thin > hair > double > no line.
fn corner_priority(line: Option<BorderLine>) -> i32 {
    match line {
        None => -1,
        Some(BorderLine::Hair) => 1,
        Some(BorderLine::Double) => 0,
        Some(l) => l.width() as i32 + 1,
    }
}

fn win_corner_end(own: BorderLine, other: Option<BorderLine>, start: bool, wins_tie: bool, print_scale: f32, px_per_point: f32) -> f32 {
    let s = print_scale.max(0.01);
    let px = 72.0 / 600.0 * px_per_point / s;
    let count = |n: f32| (n * s + 0.5).floor().max(1.0);
    let extent = |l: Option<BorderLine>| -> (f32, f32, i32) {
        let (low, high) = match l {
            None | Some(BorderLine::Hair) => (0.0, px),
            Some(BorderLine::Double) => {
                let h = 1.5 * count(8.0) * px;
                (-h, h)
            }
            Some(l) => {
                let h = count(8.0 * l.width()) * px / 2.0;
                (-h, h)
            }
        };
        (low, high, corner_priority(l))
    };
    let (_, _, own_priority) = extent(Some(own));
    let (low, high, other_priority) = extent(other);
    // Two doubles: the line that meets another stops (Excel's PDF: both lines of a double stop at the other double's outer edge).
    let both_double = own == BorderLine::Double && other == Some(BorderLine::Double);
    let runs_over = own_priority > other_priority || (wins_tie && own_priority == other_priority && !(both_double && !start));
    match (start, runs_over) {
        (true, true) | (false, false) => low,
        _ => high,
    }
}

/// Which of two lines on a shared edge Excel shows: the higher rank (as its
/// PDF prints every pair of styles).
fn border_rank(line: BorderLine) -> u8 {
    match line {
        BorderLine::Hair => 0,
        BorderLine::DashDotDot => 1,
        BorderLine::DashDot => 2,
        BorderLine::Dotted => 3,
        BorderLine::Dashed => 4,
        BorderLine::Thin => 5,
        BorderLine::MediumDashDotDot => 6,
        BorderLine::SlantDashDot => 7,
        BorderLine::MediumDashDot => 8,
        BorderLine::MediumDashed => 9,
        BorderLine::Medium => 10,
        BorderLine::Thick => 11,
        BorderLine::Double => 12,
    }
}

/// A slanted cell of a part of the layout (`leans`), in pixels.
struct SlantedCell {
    /// Its sides, each from its foot to its upper end, and how far over that is.
    left: ((f32, f32), (f32, f32)),
    right: ((f32, f32), (f32, f32)),
    move_left: f32,
    move_right: f32,
    /// The lines it draws on its sides, as far as they show: the left one, and the right one when the cell after it is not slanted.
    lines: [Option<(ibis_doc_model::Border, ((f32, f32), (f32, f32)))>; 2],
    /// The x between which it shows: a merged range in its row covers it.
    room: (f32, f32),
    /// The cell before (after) it on the page is not slanted.
    plain_before: bool,
    plain_after: bool,
}

/// How far to the right, times its height, the top of a slanted cell of this rotation (1 to 180) moves: `cot(turn)`, to the right when the text runs up and to the left
/// when it runs down. None for a cell that never is slanted (not turned, 90 or 180 degrees, or stacked).
fn leans(rotation: u8) -> Option<f32> {
    let turn = match rotation {
        1..=89 => rotation as f32,
        91..=179 => 90.0 - rotation as f32,
        _ => return None,
    };
    Some(1.0 / turn.to_radians().tan())
}

/// The side of a slanted cell, from its foot to its upper end, in the style of `b` as Excel for Windows prints it (its PDF of
/// `test/fixtures/office-truth/498-rotated-short-row/slanted-lines-2.xlsx`: each style at 30, 60 and 120 degrees, and at 45 in `slanted-lines.xlsx`): as wide as a straight
/// line, square to the line. The dashes and gaps are the straight line's (in units of a thin line's width, 8 printer pixels), counted along the line for `dashed`, from its
/// foot, and along the axis it is nearer to for the others (18.5 pixels a dot at 30 and 60 degrees, 22.6 at 45), from the foot for dots and from the upper end for the rest.
fn slanted_line(b: &ibis_doc_model::Border, foot: (f32, f32), end: (f32, f32), px_per_point: f32, out: &mut Layout) {
    let (dx, dy) = (end.0 - foot.0, end.1 - foot.1);
    let length = dx.hypot(dy);
    if length <= 0.0 {
        return;
    }
    let screen = !printing();
    let (ux, uy) = (dx / length, dy / length);
    let color = hsla(opaque(b.color));
    let width = border_thickness(b.line, px_per_point);
    let unit = if screen { px_per_point } else { border_thickness(BorderLine::Thin, px_per_point) };
    let pattern = match b.line {
        BorderLine::Double => {
            // Two lines and the gap between them, a third each.
            let (sx, sy) = (-uy * width / 3.0, ux * width / 3.0);
            for side in [-1.0, 1.0] {
                out.diagonals.push(((foot.0 + side * sx, foot.1 + side * sy), (end.0 + side * sx, end.1 + side * sy), width / 3.0, color));
            }
            return;
        }
        BorderLine::Hair if !screen => None,
        BorderLine::SlantDashDot => dash_pattern(BorderLine::MediumDashDot),
        line => dash_pattern(line),
    };
    let Some(pattern) = pattern else {
        out.diagonals.push((foot, end, width, color));
        return;
    };
    let step = if b.line == BorderLine::Dashed { unit } else { unit / ux.abs().max(uy.abs()) };
    let pattern: Vec<f32> = pattern.iter().map(|l| l * step).collect();
    if b.line == BorderLine::SlantDashDot && !screen {
        // Dashes with their ends slanted across the line, as the straight line's: as far along as the line is wide.
        let half = unit;
        let (sx, sy) = (-uy * half, ux * half);
        let (period, mut at) = (pattern.iter().sum::<f32>(), 0.0);
        while at < length {
            let mut from = at;
            for (i, len) in pattern.iter().enumerate() {
                let to = (from + len).min(length);
                if i % 2 == 0 && to > from {
                    let along = |t: f32| (end.0 - ux * t, end.1 - uy * t);
                    let corner = |t: f32, side: f32| {
                        let (x, y) = along(t - side * half);
                        (x + side * sx, y + side * sy)
                    };
                    out.diagonal_shapes.push((vec![corner(from, -1.0), corner(to, -1.0), corner(to, 1.0), corner(from, 1.0)], 0.0, color));
                }
                from += len;
            }
            at += period;
        }
        return;
    }
    let points = if matches!(b.line, BorderLine::Dashed | BorderLine::Dotted | BorderLine::Hair) { vec![foot, end] } else { vec![end, foot] };
    out.dashed_lines.push(DashedLine { points, width, color, pattern, phase: 0.0 });
}

/// How many of the screen's (logical) pixels thick Excel draws a border of
/// each style, at every zoom (#2, the user's decision 2026-10-07): thin,
/// hair, dotted and dashed ones 1, medium ones 2, thick 3, double two lines
/// of 1 with 1 between.
fn screen_border_pixels(line: BorderLine) -> f32 {
    match line {
        BorderLine::Medium | BorderLine::MediumDashed | BorderLine::MediumDashDot | BorderLine::MediumDashDotDot => 2.0,
        BorderLine::Thick | BorderLine::Double => 3.0,
        _ => 1.0,
    }
}

/// Whether the lines are laid out for the paper (or a drawing in vectors), not for the screen.
fn printing() -> bool {
    PRINT_GRID.with(|g| g.get()).is_some() || crate::render::chart_view::VECTOR_EXPORT.with(|v| v.get())
}

/// Excel for Windows prints a border 8 (thin, dotted, dashed, each line of a double), 16 (medium) or 24 (thick)
/// printer pixels (600 dpi) wide at 100 %, and at another scale rounds that count to whole pixels, at least 1: its
/// PDFs of 4-side borders at every scale from 10 % to 150 % (141 files, tasks/doc/xls-goal-20261112.md 9.) have
/// thin, medium and thick lines of round(8 s), round(16 s) and round(24 s) pixels, a double line's two lines and the
/// gap between them of round(8 s) each (a printer pixel is 72/600 pt).
fn win_pixels(per_full: f32, px_per_point: f32) -> Option<f32> {
    let s = PRINT_GRID.with(|g| g.get()).filter(|_| ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows)?.0.max(0.01);
    Some((per_full * s + 0.5).floor().max(1.0) * (72.0 / 600.0) * px_per_point / s)
}

/// How thick a border of this style is drawn (pixels), the whole of a double one.
fn border_thickness(line: BorderLine, px_per_point: f32) -> f32 {
    let win_pixels = |per_full: f32| win_pixels(per_full, px_per_point);
    let screen = !printing();
    let win_printed_hair = !screen && line == BorderLine::Hair && ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows;
    if screen {
        screen_border_pixels(line)
    } else if win_printed_hair {
        // Excel for Windows' PDF (Windows measurement, xlsx hair at zoom 100, 75 and 50 %): each edge is a fill of 0.12 pt (one pixel of 600 dpi) and a stroke of 0.14 pt
        // (square caps) on the same centre line and the same range, a solid line of 0.14 pt whatever the zoom (a thin line is 0.96, 0.72, 0.48: it follows the zoom). `px_per_point`
        // is the pixels of a sheet point, which is `scale` paper points.
        let scale = PRINT_GRID.with(|g| g.get()).map_or(1.0, |g| g.0).max(0.01);
        (WIN_HAIR_STROKE_PT / scale * px_per_point).max(WIN_HAIR_FLOOR_PX)
    } else if line == BorderLine::Double && win_pixels(8.0).is_some() {
        3.0 * win_pixels(8.0).unwrap_or(0.0)
    } else if let Some(t) = win_pixels(8.0 * line.width()) {
        t
    } else {
        (line.width() * px_per_point).max(thinnest_line())
    }
}

fn border_quads(b: &ibis_doc_model::Border, horizontal: bool, at_page_start: bool, at: f32, from: f32, to: f32, px_per_point: f32, out: &mut Vec<Quad>) {
    // On the screen (not printed) a fixed number of pixels, whatever the zoom.
    let screen = !printing();
    let win_printed_hair = !screen && b.line == BorderLine::Hair && ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows;
    let t = border_thickness(b.line, px_per_point);
    let border_unit = if screen { 1.0 } else { px_per_point };
    let color = hsla(opaque(b.color));
    // Across the line, Excel's printed borders lie on the cell grid by their
    // width w (Excel for Mac's PDFs, xlsx-XBRD): w = 1 pt and 2 pt end on the
    // grid line ([g - w, g]), 3 pt (thick) is [g - 2, g + 1], and a double
    // line is two 1 pt lines, [g - 2, g - 1] and [g, g + 1]; the same on
    // every side of a cell. `rect` takes the near edge of the line.
    // On a page's first row or column after a break (`at_page_start`), shift
    // so the line starts at `at` on its own page instead of reaching into the previous page.
    // Excel for Windows prints every style centred on the grid line (its PDFs of probes of the 10 styles at 100 % and
    // 75 %, and of thin, medium and thick ones at 25 % to 100 %: thin [g - 0.48, g + 0.48] pt, medium [g - 0.96, g + 0.96],
    // thick [g - 1.44, g + 1.44], double two lines [g - 1.44, g - 0.48] and [g + 0.48, g + 1.44], the dashes and dots
    // likewise; the cell's fill starts at g). The sheet's first row and column keep their lines on the sheet, from g
    // (the page shows nothing above or left of its cells).
    let win_print = PRINT_GRID.with(|g| g.get()).is_some() && ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows;
    // A column's line starts a unit above its top end on Excel for Mac (below); Excel for Windows' ends are set by the caller (`win_corner_end`).
    let v_back = if win_print { 0.0 } else { border_unit };
    let grid = at;
    let near = |t: f32| if at_page_start { grid } else if win_print { grid - t / 2.0 } else { grid - t.min(2.0 * border_unit) };
    let rect = |lo: f32, t: f32, a: f32, z: f32| {
        if horizontal {
            (a, if win_print && !CENTRE_FIRST_LINE { lo.max(0.0) } else { lo }, z - a, t)
        } else {
            (if win_print && CENTRE_FIRST_LINE { lo } else { lo.max(0.0) }, a, t, z - a)
        }
    };
    if (b.line == BorderLine::Dotted || (b.line == BorderLine::Hair && ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Mac))
        && let Some(grid) = PRINT_GRID.with(|g| g.get())
    {
        // Printed: a 1 pt line, on the paper's points (Excel for Windows: 8 printer pixels at 100 %, rounded at another scale).
        let t = win_pixels(8.0, px_per_point).unwrap_or(px_per_point);
        let (from, to) = if horizontal { (from, to) } else { (from - if win_print { 0.0 } else { px_per_point }, to) };
        let (x, y, w, h) = rect(near(t), t, from, to);
        let p = px_per_point;
        if b.line == BorderLine::Dotted {
            // The dots as the dashes of one line (a drawing of each is thousands of objects in a page of notes).
            let (scale, kx, ky) = grid;
            let (origin, start) = if horizontal { (kx, x / p) } else { (ky, y / p) };
            let (pattern, phase) = dotted_pattern(scale, origin, start, p);
            let (points, width) = if horizontal { (vec![(x, y + h / 2.0), (x + w, y + h / 2.0)], h) } else { (vec![(x + w / 2.0, y), (x + w / 2.0, y + h)], w) };
            BORDER_DASHES.with(|d| d.borrow_mut().push(DashedLine { points, width, color, pattern, phase }));
            return;
        }
        for (a, b2, c, d) in hair_cells((x / p, y / p, (x + w) / p, (y + h) / p), grid) {
            out.push(Quad { rect: (a * p, b2 * p, (c - a) * p, (d - b2) * p), color });
        }
        return;
    }
    if b.line == BorderLine::SlantDashDot && !screen {
        // The dash-dot pattern of `mediumDashDot` (from the paper's corner) in a
        // 2 pt band [g − 2, g], each dash a parallelogram slanted 2 pt across the band,
        // clipped to the line's ends.
        let p = px_per_point;
        let (anchor_x, anchor_y) = DASH_ANCHOR.with(|a| a.get());
        let anchor = if horizontal { anchor_x } else { anchor_y };
        let (from, to) = if horizontal { (from, to) } else { (from - if win_print { 0.0 } else { p }, to) };
        let (start, end) = (from / p, to / p);
        let far = if at_page_start { grid / p + 2.0 } else if win_print { grid / p + 1.0 } else { grid / p };
        let nearer = if at_page_start { grid / p } else if win_print { grid / p - 1.0 } else { grid / p - 2.0 };
        let (y_lo, y_hi) = (nearer.min(far), nearer.max(far));
        let pattern = [9.0f32, 3.0, 3.0, 3.0];
        let period: f32 = pattern.iter().sum();
        let mut q0 = start - 3.0 - (start - 3.0 - anchor).rem_euclid(period);
        let mut shapes = Vec::new();
        while q0 < end {
            let mut q = q0;
            for (i, &len) in pattern.iter().enumerate() {
                if i % 2 == 0 {
                    let pts = [(q, far), (q + len, far), (q + len + 2.0, nearer), (q + 2.0, nearer)];
                    let clipped = clip_to_box(&pts, (start, y_lo, end, y_hi));
                    if clipped.len() >= 3 {
                        let outline: Vec<(f32, f32)> = clipped
                            .into_iter()
                            .map(|(along, across)| if horizontal { (along * p, across * p) } else { (across * p, along * p) })
                            .collect();
                        shapes.push((outline, 0.0, color));
                    }
                }
                q += len;
            }
            q0 += period;
        }
        BORDER_SHAPES.with(|s| s.borrow_mut().extend(shapes));
        return;
    }
    match b.line {
        BorderLine::Double => {
            let thin = t / 3.0;
            let (from, to) = if horizontal { (from, to) } else { (from - v_back, to) };
            let g0 = if at_page_start { grid } else if win_print { (grid - 1.5 * thin).max(0.0) } else { grid - 2.0 * thin };
            out.push(Quad { rect: rect(g0, thin, from, to), color });
            out.push(Quad { rect: rect(g0 + 2.0 * thin, thin, from, to), color });
        }
        line if (!win_printed_hair && dash_pattern(line).is_some()) || (screen && line == BorderLine::SlantDashDot) => {
            // The pattern runs on from the paper's corner (Excel prints a
            // dashed edge continuous across cells), in points. On the
            // screen a slanted dash-dot is drawn as a dash-dot, 1 pixel.
            let pattern = dash_pattern(line).unwrap_or(&[9.0, 3.0, 3.0, 3.0]);
            let period: f32 = pattern.iter().sum();
            let (anchor_x, anchor_y) = DASH_ANCHOR.with(|a| a.get());
            let anchor = if horizontal { anchor_x } else { anchor_y };
            // A column's dashes start, as its solid line does, a unit
            // above (Excel's PDF of xlsx-XBRD).
            let from = if horizontal { from } else { from - v_back };
            let (start, end) = (from / px_per_point, to / px_per_point);
            if !screen {
                // Printed, the dashes are one line with its pattern, from where the pattern's period starts.
                let across = if horizontal { near(t) } else { near(t).max(0.0) } + t / 2.0;
                let points = if horizontal { vec![(start * px_per_point, across), (end * px_per_point, across)] } else { vec![(across, start * px_per_point), (across, end * px_per_point)] };
                let phase = (start - anchor).rem_euclid(period) * px_per_point;
                if end > start {
                    BORDER_DASHES.with(|d| d.borrow_mut().push(DashedLine { points, width: t, color, pattern: pattern.iter().map(|l| l * px_per_point).collect(), phase }));
                }
                return;
            }
            // On the screen each dash is a rectangle on whole pixels.
            let mut p = start - (start - anchor).rem_euclid(period);
            while p < end {
                let mut q = p;
                for (i, &len) in pattern.iter().enumerate() {
                    let (a, z) = (q.max(start), (q + len).min(end));
                    if i % 2 == 0 && z > a {
                        out.push(Quad { rect: rect(near(t), t, a * px_per_point, z * px_per_point), color });
                    }
                    q += len;
                }
                p += period;
            }
        }
        _ => {
            // Along a column a line of any width runs from the top grid
            // line's 1 unit to the bottom one: [g - 1, g'] (Excel's PDF of
            // xlsx-XBRD).
            let (from, to) = if horizontal {
                (from, to)
            } else {
                (from - v_back, to)
            };
            // The square caps of a hair's stroke reach half its width past the range at each end.
            let (from, to) = if win_printed_hair { (from - t / 2.0, to + t / 2.0) } else { (from, to) };
            out.push(Quad { rect: rect(near(t), t, from, to), color });
        }
    }
}

/// Groups contiguous spans having identical borders along an edge and draws each
/// as a single quad, avoiding pattern resets and seams between adjacent cells.
fn draw_contiguous_borders<F, G>(
    start: u32,
    end: u32,
    get_coord: F,
    get_border: G,
    horizontal: bool,
    is_left: bool,
    at: f32,
    px_per_point: f32,
    out: &mut Vec<Quad>,
) where
    F: Fn(u32) -> f32,
    G: Fn(u32) -> Option<ibis_doc_model::Border>,
{
    let mut current_border: Option<ibis_doc_model::Border> = None;
    let mut start_idx = start;

    for idx in start..=end {
        let border = get_border(idx);
        match current_border {
            Some(cur) => {
                if Some(cur) != border {
                    border_quads(&cur, horizontal, is_left, at, get_coord(start_idx), get_coord(idx), px_per_point, out);
                    current_border = border;
                    start_idx = idx;
                }
            }
            None => {
                if border.is_some() {
                    current_border = border;
                    start_idx = idx;
                }
            }
        }
    }
    if let Some(cur) = current_border {
        border_quads(&cur, horizontal, is_left, at, get_coord(start_idx), get_coord(end + 1), px_per_point, out);
    }
}

/// Push a line segmented across cutout intervals (e.g. skipping merged cells).
fn push_segmented_line(
    horizontal: bool,
    line_coord: f32,
    thickness: f32,
    total_len: f32,
    mut cutouts: Vec<(f32, f32)>,
    color: gpui_kit::Hsla,
    out: &mut Vec<Quad>,
) {
    if cutouts.is_empty() {
        let rect = if horizontal {
            (0.0, line_coord, total_len, thickness)
        } else {
            (line_coord, 0.0, thickness, total_len)
        };
        out.push(Quad { rect, color });
        return;
    }

    cutouts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut cursor = 0.0;
    for (start, end) in cutouts {
        let s = start.max(0.0).min(total_len);
        let e = end.max(0.0).min(total_len);
        if s > cursor {
            let rect = if horizontal {
                (cursor, line_coord, s - cursor, thickness)
            } else {
                (line_coord, cursor, thickness, s - cursor)
            };
            out.push(Quad { rect, color });
        }
        cursor = cursor.max(e);
    }
    if cursor < total_len {
        let rect = if horizontal {
            (cursor, line_coord, total_len - cursor, thickness)
        } else {
            (line_coord, cursor, thickness, total_len - cursor)
        };
        out.push(Quad { rect, color });
    }
}


fn mix_white(c: ibis_doc_model::Rgb, t: f32) -> ibis_doc_model::Rgb {
    let ch = |shift: u32| {
        let v = ((c.0 >> shift) & 0xff) as f32;
        ((v + (255.0 - v) * t).round() as u32) << shift
    };
    ibis_doc_model::Rgb(ch(16) | ch(8) | ch(0))
}

fn opaque(rgb: ibis_doc_model::Rgb) -> ibis_doc_model::Color {
    ibis_doc_model::Color::opaque(rgb)
}

/// A cell's text and what laying it out needs.
struct CellText {
    text: String,
    kind: CellKind,
    /// A number shown in General, which shows fewer digits in a narrow cell.
    general: Option<f64>,
    style: CellStyle,
    font: CellFont,
    /// Left, top, right, bottom.
    rect: (f32, f32, f32, f32),
    /// The horizontal span the text may cover when wider than the cell,
    /// running on to the left, both ways and to the right.
    spans: [(f32, f32); 3],
    /// Bottom-aligned single lines: the points from the row's bottom to the
    /// baseline the row's such lines share (`row_gaps`).
    row_gap: Option<f32>,
    /// A printed bottom-aligned cell (Excel for Windows' rules): the room under the last baseline its row's bottom-aligned cells share, in printer pixels (`printed_row_belows`).
    row_below: Option<i32>,
    /// The text's parts in their own fonts (rich text).
    runs: Option<Arc<Vec<ibis_doc_model::CellRun>>>,
    /// The phonetic reading of the cell (furigana/ruby), when the cell shows it (`Sheet::phonetic_shown`).
    phonetic: Option<CellPhonetic>,
    /// A check box in place of the text (the cell has the check box format and a logical value): ticked or not.
    checkbox: Option<bool>,
    /// Laid out as Excel for Windows prints it (`Sheet::printed`).
    printed: bool,
    /// How much wider than its box the text may be printed (`Sheet::printed_text_extra`), in pixels.
    text_extra: f32,
    /// The scale the sheet is printed at and the font's size before the printer's rounding (points): Excel rounds the font to whole pixels of the printer at that scale, and a stacked text's
    /// pitch is the row of the font at that size (`text_items`). `None` where the sheet is not printed by Excel for Windows' rules or has no scale.
    scaled: Option<(f32, f32)>,
    /// The cell is a merged range: Excel for Windows' print holds one character fewer in a column of a merged cell than of a single one (`text_items`).
    merged: bool,
    /// A turned, unmerged cell that shows a line on one of its edges: Excel draws it slanted along its text (`SlantedCell`, `text_items_in`).
    lined: bool,
    /// The row is as high as this turned text needs (`row_fit::row_holds_turned_text`).
    row_fits: bool,
}

/// The font a cell's text is drawn in, with its measures.
#[derive(Clone)]
pub(crate) struct CellFont {
    font: Font,
    /// The advances of the typeface the cell names where the PC draws another one for it (`Advances`).
    advances: Advances,
    /// The same without proportional widths, for the characters `palt`
    /// narrows more than the typeface does (the middle dot).
    plain: Font,
    /// How much smaller its Latin letters and digits are drawn (see
    /// `Resources::substitute_scale`).
    latin_scale: f32,
    ascent: f32,
    descent: f32,
    /// How far above its baseline Excel prints the furigana of text in this font, in ems (`ruby_rise`).
    rise: f32,
    /// The font's external leading in ems (`external_leading`; 0 where the font cannot be measured).
    leading: f32,
    /// The font's `usWinAscent` in ems (0 where the font cannot be measured): GDI's `tmAscent` of a turned line's box (`rotated_box_margin`).
    win_ascent: f32,
    /// The top of all the font's glyphs (`head`'s yMax) in ems, 0 where the file has none: GDI's ascent of the font turned other than by right angles (`turned_ascent_px`).
    glyph_top: f32,
    /// The typefaces the sheet's rich text names for parts of a cell (`<rPr><rFont>`), by name.
    runs: Arc<Vec<(String, Font, Advances)>>,
    /// The fonts the sheet's furigana are drawn in (`PhoneticDetail::font`), by typeface.
    ruby: Arc<Vec<(String, CellFont)>>,
    /// Where the typeface Excel takes for the glyphs the font lacks (`missing_glyph_typeface`) lacks an ideograph of a cell's text, the font and
    /// the plain font that draw the East Asian text whole in Microsoft JhengHei (`Resources::whole_run_east_asian`, #400 R4), and the question.
    whole_run: Option<(Arc<dyn Fn(&str) -> bool + Send + Sync>, Font, Font)>,
    /// The typefaces Excel draws the box drawing characters and block elements the typeface lacks in (`BoxFallbacks`).
    pub(crate) boxes: Arc<BoxFallbacks>,
}

/// The first of the box drawing characters and block elements (2500-259F) `BoxFallbacks` knows of, and how many there are.
const BOX_FIRST: u32 = Resources::BOX_DRAWING_FIRST;
const BOX_COUNT: usize = Resources::BOX_DRAWING_COUNT;

/// Where a cell's typeface has no glyph for a box drawing character or a block element (2500-259F), Excel for Windows draws it in the typeface of
/// `ibis_doc_model::flow::excel_fallback_typeface` (─ in Arial, ┌ in ＭＳ ゴシック), or in the typeface the character before it was drawn in instead of the cell's
/// when that typeface has it (Excel 365's PDFs, K0279: 「x─┌x」 in Segoe UI and Candara cells is all Arial, 「x┌─x」 all ＭＳ ゴシック, 「あ─そ」 all ＭＳ ゴシック,
/// kana being drawn in ＭＳ ゴシック, `missing_glyph_typeface`). Made once for a cell's font (`cell_font`): which characters the typeface lacks, the fonts of
/// those typefaces and which characters each has. Empty (nothing changed) without Excel for Windows' metrics, where `missing_glyph_typeface` knows no typeface, or for a
/// serif typeface (not measured: Georgia's ━ is in ＭＳ 明朝 and ═ in Times New Roman).
#[derive(Default)]
pub(crate) struct BoxFallbacks {
    /// For each character from `BOX_FIRST`: the index in `faces` of its typeface in the table, where the cell's typeface lacks it.
    table: Option<Arc<[Option<usize>; BOX_COUNT]>>,
    /// The fonts (in the cell's weight and slant) and, for each character from `BOX_FIRST`, whether the typeface has it (shared from `Resources::box_drawing_coverage`).
    faces: Vec<(Font, Arc<[bool; BOX_COUNT]>)>,
    /// The index in `faces` of the typeface the cell's kana and kanji are drawn in (`missing_glyph_typeface`), whose box drawing characters they carry.
    missing: Option<usize>,
}

impl BoxFallbacks {
    fn new(style: &CellStyle, own_family: &str, res: &Resources) -> BoxFallbacks {
        // Measured in sans serif typefaces only (Excel draws a serif one's in ＭＳ 明朝 and Times New Roman: ━ and ═ in Georgia).
        let sans_serif = style.font.as_deref().map(str::trim).and_then(ibis_formats::font_digit::excel_font_is_sans_serif) == Some(true);
        let Some(missing) = missing_glyph_typeface(style.font.as_deref()).filter(|_| sans_serif && ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows) else {
            return BoxFallbacks::default();
        };
        let own = res.box_drawing_coverage(own_family);
        // The typefaces by their index in `faces`: the table's (in the order the characters first name them) and `missing`, each once.
        let mut names: Vec<&'static str> = Vec::new(); // limit-ok: bounded by distinct Excel fallback faces in 2500-259F (<= 5)
        let mut table = [None; BOX_COUNT];
        for (i, &has_glyph) in own.iter().enumerate() {
            if has_glyph {
                continue;
            }
            let Some(name) = char::from_u32(BOX_FIRST + i as u32).and_then(ibis_doc_model::flow::excel_fallback_typeface) else {
                continue;
            };
            let at = names.iter().position(|n| *n == name).unwrap_or_else(|| { // typeface-ok: the table's own names, each kept once
                names.push(name);
                names.len() - 1
            });
            table[i] = Some(at);
        }
        if names.is_empty() {
            return BoxFallbacks::default();
        }
        let face_font = |name: &str| res.font(&TextStyle { bold: style.bold, italic: style.italic, font: Some(name.to_string()), ..TextStyle::default() });
        let faces: Vec<(Font, Arc<[bool; BOX_COUNT]>)> = names
            .iter()
            .copied()
            .chain(std::iter::once(missing))
            .map(|n| {
                let f = face_font(n);
                let h = res.box_drawing_coverage(f.family.as_ref());
                (f, h)
            })
            .collect();
        BoxFallbacks { table: Some(Arc::new(table)), missing: Some(faces.len() - 1), faces }
    }

    /// The index in `faces` of the typeface `c` is drawn in, `None` for the cell's own; `carried` is the typeface the character before was drawn in, and becomes this one's.
    pub(crate) fn face_for(&self, c: char, carried: &mut Option<usize>) -> Option<usize> {
        let table = self.table.as_deref()?;
        if self.faces.is_empty() {
            return None;
        }
        let at = (c as u32).checked_sub(BOX_FIRST).map(|i| i as usize).filter(|i| *i < BOX_COUNT);
        let chosen = match at.and_then(|i| table[i].map(|t| (i, t))) {
            Some((i, table)) => Some(carried.filter(|f| self.faces[*f].1[i]).unwrap_or(table)),
            None => None,
        };
        // Kana and kanji (drawn in `missing`, the cell's typeface being a Latin one) pass their typeface on; a character in the cell's typeface ends it.
        *carried = chosen.or_else(|| (c as u32 >= 0x2e80 && !c.is_whitespace()).then_some(self.missing).flatten());
        chosen
    }

    #[cfg(any(test, feature = "scenarios"))]
    pub(crate) fn face_family(&self, index: usize) -> &str {
        self.faces[index].0.family.as_ref()
    }
}

type BoxFallbacksCache<'a> = std::collections::HashMap<(Option<&'a str>, bool, bool), Arc<BoxFallbacks>>;

/// The font of each of a sheet's styles (and the default one last), with the typefaces of the parts of its rich text.
pub(crate) fn sheet_fonts(sheet: &Sheet, res: &Resources) -> Vec<CellFont> {
    let mut boxes_cache: BoxFallbacksCache<'_> = std::collections::HashMap::new();
    let mut names: Vec<String> = Vec::new();
    for cell in sheet.cells.iter() {
        for run in cell.runs.iter().flat_map(|r| r.iter()) {
            if let Some(name) = &run.font
                && !names.contains(name)
            {
                names.push(name.clone());
            }
        }
    }
    let runs: Arc<Vec<(String, Font, Advances)>> = Arc::new(
        names.into_iter().map(|name| {
            let cell = cell_font(&CellStyle { font: Some(name.clone()), ..CellStyle::default() }, res);
            (name, cell.font, cell.advances)
        }).collect(),
    );
    let mut ruby_names: Vec<String> = Vec::new();
    for detail in sheet.phonetic_info.cells.values() {
        if let Some(name) = &detail.font
            && !ruby_names.contains(name)
        {
            ruby_names.push(name.clone());
        }
    }
    let ruby: Arc<Vec<(String, CellFont)>> = Arc::new(ruby_names.into_iter().map(|name| (name.clone(), cell_font(&CellStyle { font: Some(name), ..CellStyle::default() }, res))).collect());
    let mut fonts: Vec<CellFont> = sheet.styles.iter().map(|s| cell_font_cached(s, res, Some(&mut boxes_cache))).collect();
    fonts.push(cell_font(&CellStyle::default(), res));
    for f in &mut fonts {
        f.runs = runs.clone();
        f.ruby = ruby.clone();
    }
    fonts
}

/// How wide a cell's text is drawn, in points (for fitting a column to its
/// content, as Excel's double-click on a column's line does): the glyphs'
/// advances, Latin letters and digits smaller in a substitute as
/// `text_items` draws them.
pub fn text_width_pt(text: &str, style: &CellStyle, res: &Resources, ts: &TextSystem) -> f32 {
    GlyphWidths::new(style, res, ts).width(text)
}

pub fn printed_shaped_width(ts: &WindowTextSystem, text: &str, font: &Font, size: f32, px_per_point: f32, printed: bool, kern: Option<crate::render::font_metrics::YuFace>, advances: Option<&'static crate::render::fallback_widths::AdvanceTable>) -> f32 {
    let run = TextRun { len: text.len(), font: font.clone(), color: black(), background_color: None, underline: None, strikethrough: None };
    let mut line = ts.shape_line(SharedString::from(text.to_owned()), px(size * px_per_point), &crate::render::shape_view::arabic_ligature_runs(text, &[run]), None);
    whole_point_advances(&mut line, px_per_point, 1.0, printed, false, kern.map(|face| (text, face)), advances.map(|a| (text, a)), Some((ts, font)));
    f32::from(line.width) / px_per_point
}

/// Printed text's horizontal coverage, using the same line layout, font shaping,
/// advance rounding and alignment as painting. Coordinates are sheet-local EMU.
/// Empty values and explicit formatting are accounted for separately by export.
pub fn printed_text_regions(sheet: &Arc<Sheet>, res: &Resources) -> Vec<EmuRect> {
    let key = layout_key(sheet, 1.0 / EMU_PER_POINT as f32, res);
    PRINT_REGIONS.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.retain(|(_, sheet, _)| sheet.strong_count() > 0);
        if let Some(at) = cache.iter().position(|(cached, _, _)| *cached == key) {
            let entry = cache.remove(at);
            let regions = entry.2.clone();
            cache.push(entry);
            return regions;
        }
        let regions = measure_printed_text_regions(sheet, res);
        if cache.len() >= CACHED_LAYOUTS { cache.remove(0); }
        // Weak keeps the allocation identity reserved without forcing a full
        // Sheet clone on edit. Arc::make_mut dissociates it on mutation.
        cache.push((key, Arc::downgrade(sheet), regions.clone()));
        regions
    })
}

fn measure_printed_text_regions(sheet: &Sheet, res: &Resources) -> Vec<EmuRect> {
    let scale = 1.0 / EMU_PER_POINT as f32;
    let fonts = sheet_fonts(sheet, res);
    let context = LayoutContext { print: true, print_scale: 1.0, breaks: Default::default(), fonts, sheets: res.sheets.clone(), images: Default::default(), column_style_to: Default::default() };
    let mut regions = Vec::new();
    // Only one band is laid out at a time: print extent discovery must not
    // retain another full-sheet set of fills, borders and text alongside paint.
    let mut first = 0;
    while first < sheet.cells.len() {
        let from = sheet.cells[first].row;
        let to = from.saturating_add(PART_ROWS);
        let next = sheet.cells.partition_point(|cell| cell.row < to);
        let laid = layout(sheet, scale, &context, None, Part::Rows(from, to));
        let text_system = WindowTextSystem::new(Arc::clone(res.text_system()));
        let measure = |text: &str, font: &Font, advances: Advances, size: f32| {
            printed_shaped_width(&text_system, text, font, size, 1.0, *sheet.printed, kern_of(sheet, text, font).map(|(_, face)| face), advances)
        };
        for cell in &laid.cells {
            let mut items = Vec::new();
            text_items(cell, 1.0, &measure, &mut items);
            for item in items {
                // Horizontal run-on is enabled only at rotation zero in text_items;
                // the cell/merge establishes the extent of other text modes.
                // A column of a stacked text (rotation 255) that passes the cell's sides is printed whole, so the columns it reaches are in the extent too (its clip holds it, `text_items`).
                // So is a turned text, as far as its own box reaches (Excel 365's PDFs of `498-rotated-short-row/slanted-lines.xlsx`: not the side padding its clip has).
                // In a right to left sheet a turned text adds no column (the PDFs of the same workbook's sheet rtl and `slanted-lines-2.xlsx`'s rtl2: 30 and 45 degree texts past
                // the last column are cut at its edge).
                if item.reach.is_some() && sheet.right_to_left {
                    continue;
                }
                if item.rotation != 0 {
                    // A turned text's box counts up to the next cell with a value (the 1 degree text of `slanted-lines.xlsx`, sheet angles, adds no page; alone in its row,
                    // as measured on 13 sheets of one cell, 1 to 45 degrees, it does).
                    let (left, right) = item.reach.map_or((item.left, item.right), |(l, r)| (l.max(cell.spans[1].0), r.min(cell.spans[1].1)));
                    if right > left && item.clip.3 > 0.0 && (left < item.cell.0 || right > item.cell.1) {
                        let emu = |v: f32| (v as f64 * EMU_PER_POINT as f64).round() as i64;
                        regions.push(EmuRect::new(emu(left), emu(item.clip.1), emu(right) - emu(left), emu(item.clip.3)));
                    }
                    continue;
                }
                let width: f32 = item.pieces.iter().map(|piece| {
                    piece.advance.unwrap_or_else(|| {
                        let font = piece.run.as_ref().map(|r| &r.font).unwrap_or(if piece.plain { &item.plain } else { &item.font });
                        measure(&piece.text, font, piece.run.as_ref().map_or(item.advances, |r| r.advances), piece.size)
                    })
                }).sum();
                let count = item.pieces.len();
                let trailing = item.pieces.last().is_some_and(|p| p.advance.is_none() && p.text.ends_with(' '));
                let (x, gap) = compute_text_x(item.align, item.left, item.right, width, count, trailing, item.rotation, item.printed, 1.0);
                let left = x.max(item.clip.0);
                let right = (x + width + gap * count.saturating_sub(1) as f32).min(item.clip.0 + item.clip.2);
                if right > left && item.clip.3 > 0.0 && (left < item.cell.0 || right > item.cell.1) {
                    let emu = |v: f32| (v as f64 * EMU_PER_POINT as f64).round() as i64;
                    regions.push(EmuRect::new(emu(left), emu(item.clip.1), emu(right) - emu(left), emu(item.clip.3)));
                }
            }
        }
        first = next;
    }
    regions
}

/// The widths of the glyphs of a format's font, found once each: the width of many texts in one format (a column of a million cells) without resolving the font and asking for each glyph again every time.
pub(crate) struct GlyphWidths<'a> {
    ts: &'a TextSystem,
    id: FontId,
    size: f32,
    latin_scale: f32,
    advances: HashMap<char, f32>,
    /// `fixed_pitch_cells` at the screen's em (96 DPI): the glyphs laid out in a fixed-pitch Japanese typeface's half-width cells, as `whole_point_advances` draws them.
    fixed: Option<FixedPitchCells>,
}

impl<'a> GlyphWidths<'a> {
    pub(crate) fn new(style: &CellStyle, res: &Resources, ts: &'a TextSystem) -> Self {
        let cell = cell_font(style, res);
        let size = style.font_size as f32 / 100.0;
        let fixed = fixed_pitch_cells(ts, &cell.font, (size * 96.0 / 72.0).round() as u32);
        Self { ts, id: ts.resolve_font(&cell.font), size, latin_scale: cell.latin_scale, advances: HashMap::new(), fixed }
    }

    /// `text_width_pt`: the glyphs' advances added up. A glyph of a fixed-pitch Japanese typeface (ＭＳ ゴシック's, or a Calibri cell's kana drawn in it) is one or two of its
    /// half-width cells of the screen (`fixed_pitch_cells`, GitHub issue #407 T14: Calibri 11's kana 16 pixels, 12 pt, not 11), as the cell is drawn.
    pub(crate) fn width(&mut self, text: &str) -> f32 {
        let Self { ts, id, size, latin_scale, advances, fixed } = self;
        text.chars()
            .map(|c| {
                *advances.entry(c).or_insert_with(|| {
                    let k = if c.is_ascii() { *latin_scale } else { 1.0 };
                    let own = ts.advance(*id, px(*size * k), c).map(|a| f32::from(a.width)).unwrap_or(if c.is_ascii() { *size * 0.5 } else { *size });
                    match fixed.and_then(|f| f.half_for(ts, *size, c)) {
                        Some(half) => (own / (*size / 2.0)).round() * half as f32 * 0.75,
                        None => own,
                    }
                })
            })
            .sum()
    }
}

#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
fn shape_scenario_line(window: &Window, text: &str, font: &Font, size: f32) -> ShapedLine {
    let run = TextRun { len: text.len(), font: font.clone(), color: black(), background_color: None, underline: None, strikethrough: None };
    window.text_system().shape_line(SharedString::from(text.to_string()), px(size), &[run], None)
}

/// The text each cell shows, laid out as `text_items` lays it out (lines
/// joined by `\n`, `#`s and all), as (row, column, text): for the scenarios.
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
pub fn shown_texts(sheet: &Sheet, res: &Resources, window: &Window) -> Vec<(u32, u32, String)> {
    let scale = 1.0 / EMU_PER_POINT as f32;
    let fonts = sheet_fonts(sheet, res);
    let images = sheet.web_images.iter().filter(|((r, c), _)| sheet.cell(*r, *c).is_some_and(|x| x.formula.is_some())).map(|(k, v)| (*k, v.source.clone())).collect();
    let context = LayoutContext { print: res.print, print_scale: res.print_scale.get(), breaks: Default::default(), fonts, sheets: res.sheets.clone(), images, column_style_to: Default::default() };
    let laid = layout(sheet, scale, &context, None, Part::All);
    let measure = |text: &str, font: &Font, advances: Advances, size: f32| -> f32 {
        let mut line = shape_scenario_line(window, text, font, size);
        whole_point_advances(&mut line, 1.0, res.print_scale.get() as f32, *sheet.printed, false, kern_of(sheet, text, font), advances.map(|a| (text, a)), Some((window.text_system(), font)));
        f32::from(line.width)
    };
    let (xs, ys) = (sheet.column_offsets(), sheet.row_offsets());
    let index = |edges: &[i64], at: f32| {
        edges
            .partition_point(|&e| {
                let v = e as f32 * scale;
                (if res.print { v } else { v.round() }) <= at + 0.01
            })
            .saturating_sub(1) as u32
    };
    laid.cells
        .iter()
        .map(|cell| {
            let mut items = Vec::new();
            text_items(cell, 1.0, &measure, &mut items);
            let text = items.iter().map(|t| t.pieces.iter().map(|p| p.text.as_str()).collect::<String>()).collect::<Vec<_>>().join("\n");
            (index(&ys, cell.rect.1), index(&xs, cell.rect.0), text)
        })
        .collect()
}

#[cfg(any(test, all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios")))]
fn strip_vertical_features(features: &FontFeatures) -> FontFeatures {
    let kept: Vec<(String, u32)> = features
        .tag_value_list()
        .iter()
        .filter(|(tag, _)| !matches!(tag.as_str(), "vert" | "vrt2" | TURNED_FEATURE))
        .cloned()
        .collect();
    FontFeatures(std::sync::Arc::new(kept))
}

fn strip_proportional_features(features: &FontFeatures) -> FontFeatures {
    if features.0.is_empty() {
        return features.clone();
    }
    let kept: Vec<(String, u32)> = features
        .0
        .iter()
        .filter(|(tag, _)| !matches!(tag.as_str(), "palt" | "pwid"))
        .cloned()
        .collect();
    FontFeatures(std::sync::Arc::new(kept))
}

/// Shaped glyph record returned by [`shaped_cell_glyphs`] for K0237 scenario tests.
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
pub struct ShapedCellGlyph {
    pub row: u32,
    pub col: u32,
    pub ch: char,
    pub font_id: FontId,
    pub glyph_id: GlyphId,
    pub stacked_rotate: bool,
    /// The piece's font with only vertical/rotation features (`vert`, `vrt2`, `ibtn`) stripped,
    /// preserving horizontal OpenType features (`pwid`, `palt`) for reference shaping via the OS text system.
    pub plain_font: Font,
    pub font_size: f32,
}

/// Shaped glyphs of every cell of `sheet`:
/// mirrors the exact shaping path of `sheet_element` (including `use_vertical_glyphs`) for scenario tests (K0237).
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
pub fn shaped_cell_glyphs(sheet: &Sheet, res: &Resources, window: &Window) -> Vec<ShapedCellGlyph> {
    let scale = 1.0 / EMU_PER_POINT as f32;
    let fonts = sheet_fonts(sheet, res);
    let images = sheet.web_images.iter().filter(|((r, c), _)| sheet.cell(*r, *c).is_some_and(|x| x.formula.is_some())).map(|(k, v)| (*k, v.source.clone())).collect();
    let context = LayoutContext { print: res.print, print_scale: res.print_scale.get(), breaks: Default::default(), fonts, sheets: res.sheets.clone(), images, column_style_to: Default::default() };
    let laid = layout(sheet, scale, &context, None, Part::All);
    let shape_piece = |text: &str, font: &Font, advances: Advances, size: f32| -> ShapedLine {
        let mut line = shape_scenario_line(window, text, font, size);
        if font.features.tag_value_list().iter().any(|(tag, value)| tag == "vert" && *value == 1) {
            crate::render::vertical_text::use_vertical_glyphs(window.text_system(), &mut line);
        }
        whole_point_advances(&mut line, 1.0, res.print_scale.get() as f32, *sheet.printed, false, kern_of(sheet, text, font), advances.map(|a| (text, a)), Some((window.text_system(), font)));
        line
    };
    let measure = |text: &str, font: &Font, advances: Advances, size: f32| -> f32 {
        f32::from(shape_piece(text, font, advances, size).width)
    };
    let (xs, ys) = (sheet.column_offsets(), sheet.row_offsets());
    let index = |edges: &[i64], at: f32| {
        edges
            .partition_point(|&e| {
                let v = e as f32 * scale;
                (if res.print { v } else { v.round() }) <= at + 0.01
            })
            .saturating_sub(1) as u32
    };
    let mut out = Vec::new();
    for cell in &laid.cells {
        let row = index(&ys, cell.rect.1);
        let col = index(&xs, cell.rect.0);
        let mut items = Vec::new();
        text_items(cell, 1.0, &measure, &mut items);
        for item in &items {
            for piece in &item.pieces {
                if piece.advance.is_some() || piece.text.is_empty() {
                    continue;
                }
                let font = match &piece.run {
                    Some(r) => &r.font,
                    None if piece.plain => &item.plain,
                    None => &item.font,
                };
                let piece_advances = piece.run.as_ref().map_or(item.advances, |r| r.advances);
                let line = shape_piece(&piece.text, font, piece_advances, piece.size);
                // Keep horizontal OpenType features (e.g. `pwid`/`palt` on macOS substitute fonts)
                // and strip only vertical/rotation tags so reference shaping matches the actual cell font.
                let plain_font = Font { features: strip_vertical_features(&font.features), ..font.clone() };
                for r in &line.runs {
                    for g in &r.glyphs {
                        if let Some(c) = piece.text.get(g.index..).and_then(|s| s.chars().next()) {
                            out.push(ShapedCellGlyph {
                                row,
                                col,
                                ch: c,
                                font_id: r.font_id,
                                glyph_id: g.id,
                                stacked_rotate: item.stacked_rotate,
                                plain_font: plain_font.clone(),
                                font_size: piece.size,
                            });
                        }
                    }
                }
            }
        }
    }
    out
}

/// How many lines the drawing breaks each cell's text of rows `first`..=`last` into, as (row, column) -> lines: the cells are laid
/// out by `layout` and their text by `text_items` (the same break the screen paints, its `wrap` with the shaped, whole-pixel advances
/// and the column's room), with all the height there is. Fitting a row to its text (行の高さの自動調整) takes its lines from here and
/// has no breaking of its own. Measured at one pixel to the point, as `shown_texts` is.
pub(crate) fn drawn_line_counts(sheet: &Sheet, res: &Resources, first: u32, last: u32) -> HashMap<(u32, u32), usize> {
    // The cells whose text is laid out for their lines: a test counts them (opening a file lays out the first screens, not every cell).
    let scale = 1.0 / EMU_PER_POINT as f32;
    let fonts = sheet_fonts(sheet, res);
    let context = LayoutContext { print: res.print, print_scale: res.print_scale.get(), breaks: Default::default(), fonts, sheets: res.sheets.clone(), images: Default::default(), column_style_to: Default::default() };
    let laid = layout(sheet, scale, &context, None, Part::Rows(first, last.saturating_add(1)));
    let text_system = WindowTextSystem::new(Arc::clone(res.text_system()));
    let measure = |text: &str, font: &Font, advances: Advances, size: f32| printed_shaped_width(&text_system, text, font, size, 1.0, *sheet.printed, kern_of(sheet, text, font).map(|(_, face)| face), advances);
    let mut counts = HashMap::new();
    for (cell, id) in laid.cells.iter().zip(&laid.cell_ids) {
        // Room for every line: the cell's own height would cut the ones that do not fit.
        let mut tall = CellText { text: cell.text.clone(), runs: cell.runs.clone(), phonetic: cell.phonetic.clone(), style: cell.style.clone(), font: cell.font.clone(), ..*cell };
        tall.rect.3 += 1.0e6;
        let mut items = Vec::new();
        text_items(&tall, 1.0, &measure, &mut items);
        counts.insert(*id, items.len());
        LAID_OUT_FOR_LINES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    counts
}

/// How many cells `drawn_line_counts` has laid out the text of (a counter for the tests).
pub(crate) static LAID_OUT_FOR_LINES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The typeface Excel for Windows draws and measures the characters a cell's typeface has no glyph for (`font_digit::excel_missing_glyph_typeface`: ＭＳ ゴシック for a sans serif, ＭＳ 明朝
/// otherwise); the one place the spreadsheet chooses it (the drawing here, the fitting of the rows in `row_fit`). `None` where it is not known (no GDI, a typeface this PC lacks, a Japanese one).
pub(crate) fn missing_glyph_typeface(font: Option<&str>) -> Option<&'static str> {
    font.map(str::trim).filter(|f| !f.is_empty()).and_then(ibis_formats::font_digit::excel_missing_glyph_typeface)
}

fn cell_font(style: &CellStyle, res: &Resources) -> CellFont {
    cell_font_cached(style, res, None)
}

fn cell_font_cached<'a>(style: &'a CellStyle, res: &Resources, boxes_cache: Option<&mut BoxFallbacksCache<'a>>) -> CellFont {
    let mut font = res.font(&TextStyle {
        font_size: style.font_size,
        bold: style.bold,
        italic: style.italic,
        font: style.font.clone(),
        ..TextStyle::default()
    });
    let own_family = font.family.clone();
    // The characters the typeface has no glyph for (kana and kanji in a Latin typeface) are drawn in the typeface Excel for Windows takes for them, ＭＳ ゴシック or ＭＳ 明朝 by the
    // typeface's family (`missing_glyph_typeface`), not in the system's fallback.
    // A typeface the PC lacks: ＭＳ ゴシック, whatever the Normal style's typeface (`Resources::sheet_stand_in`; #400 R3: Microsoft 365 for Windows' PDFs of
    // test/fixtures/issue400-ea-fallback X1 to X3, the Normal style ＭＳ 明朝 or Calibri), not the system's fallback.
    let missing = style.font.as_deref().map(str::trim).filter(|n| !n.is_empty() && !res.has_typeface(n)).map(|n| res.sheet_stand_in(n));
    let mut whole_run = None;
    if let Some(fallback) = missing_glyph_typeface(style.font.as_deref()).or(missing).filter(|_| ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows) {
        let stand_in = res.font(&TextStyle { font: Some(fallback.into()), font_size: style.font_size, bold: style.bold, italic: style.italic, ..TextStyle::default() });
        if let Some(lacks) = res.lacks_an_ideograph(&stand_in)
            && let Some(family) = res.whole_run_family()
        {
            whole_run = Some((lacks, family));
        }
        let mut fallbacks = vec![fallback.to_string()];
        // On macOS, which has not the typeface, the one it is drawn with here after it (`res.font`: Hiragino Sans for ＭＳ ゴシック): the text system found no face for the
        // name and took its own for the glyphs (Hiragino Mincho for a Calibri cell's kana), and `fixed_pitch_cells` none that has them, so the kana were not laid out in
        // ＭＳ ゴシック's half-width cells and a Calibri cell of 72 kana counted 16 to a line of the screen where Excel counts 14 (GitHub issue #305 T25, #407 T14).
        // (`font_metrics::lacking_typefaces_take_windows_values`: macOS.)
        if crate::render::font_metrics::lacking_typefaces_take_windows_values() {
            let drawn = res.font(&TextStyle { font: Some(fallback.into()), font_size: style.font_size, ..TextStyle::default() }).family.to_string();
            if drawn != fallback {
                fallbacks.push(drawn);
            }
        }
        font.fallbacks = Some(gpui_kit::FontFallbacks::from_fonts(fallbacks));
    }
    // Stacked vertical cells (rotation == 255) never narrow full-width characters with
    // proportional metrics (`palt`/`pwid` added by `res.font` for uninstalled proportional
    // Japanese faces such as Meiryo UI / MS P Gothic on macOS).
    if style.rotation == 255 {
        font.features = strip_proportional_features(&font.features);
    }
    let plain = font.clone();
    let latin_scale = res.substitute_scale(style.font.as_deref(), &font);
    // A proportional Japanese typeface (MS P Gothic, Meiryo UI) narrows its
    // kana and punctuation; its substitute does so with proportional widths
    // (`palt`).
    if style.rotation != 255 && (proportional_japanese(style.font.as_deref()) && latin_scale < 1.0 || style.font.as_deref().is_some_and(|n| n.starts_with("Meiryo UI"))) {
        let mut features: Vec<(String, u32)> = font.features.0.iter().cloned().collect();
        features.push(("palt".into(), 1));
        font.features = FontFeatures(std::sync::Arc::new(features));
    }
    let (ascent, descent) = style
        .font
        .as_deref()
        .filter(|name| !res.has_typeface_itself(name) && name.trim().starts_with("BIZ UD"))
        .map(|_| (0.8799, 0.1201))
        .unwrap_or_else(|| res.metrics(&font));
    let rise = ruby_rise(style.font.as_deref(), res).unwrap_or(ascent);
    let leading = external_leading(style.font.as_deref(), res).unwrap_or(0.0);
    let metrics = style.font.as_deref().and_then(|name| res.win_row_metrics(name.trim()));
    let win_ascent = metrics.as_ref().map_or(0.0, |m| (m.win_ascent / m.units_per_em) as f32);
    let glyph_top = metrics.as_ref().and_then(|m| m.head_y_max.map(|top| (top / m.units_per_em) as f32)).unwrap_or(0.0);
    let advances = style.font.as_deref().filter(|name| !res.has_typeface_itself(name)).and_then(|name| res.fallback_advance_table(name, style.bold, style.italic));
    let whole_run = whole_run.map(|(lacks, family): (Arc<dyn Fn(&str) -> bool + Send + Sync>, SharedString)| {
        let with = |f: &Font| Font { fallbacks: Some(gpui_kit::FontFallbacks::from_fonts(vec![family.to_string()])), ..f.clone() };
        (lacks, with(&font), with(&plain))
    });
    let boxes = match boxes_cache {
        Some(cache) => cache
            .entry((style.font.as_deref(), style.bold, style.italic))
            .or_insert_with(|| Arc::new(BoxFallbacks::new(style, own_family.as_ref(), res)))
            .clone(),
        None => Arc::new(BoxFallbacks::new(style, own_family.as_ref(), res)),
    };
    CellFont { font, advances, plain, latin_scale, ascent, descent, rise, leading, win_ascent, glyph_top, runs: Arc::default(), ruby: Arc::default(), whole_run, boxes }
}

/// How far above the text's baseline Excel for Windows prints its furigana, in ems of the text's font: the font's `usWinAscent` plus
/// half its external leading (`hhea` ascender − descender + lineGap − `usWinAscent` − `usWinDescent`, never negative), from the
/// font file. It depends on the text's font alone, not on the furigana's size (Microsoft Excel 365, PDF of 游ゴシック 11 pt with
/// the reading at 6 to 18 pt: 12.60 pt at 11.04 pt, 22.80 pt at 20.04 pt: 0.12 pt within the formula; ＭＳ 明朝 11 pt: 9.72 pt
/// against 9.48 pt, 0.24 pt off, unexplained: `tasks/doc/m121-xlsx-phonetic.md`).
fn ruby_rise(font: Option<&str>, res: &Resources) -> Option<f32> {
    let m = res.win_row_metrics(font?.trim())?;
    Some(m.win_ascent as f32 / m.units_per_em as f32 + external_leading(font, res)? / 2.0)
}

/// A font's external leading in ems: `hhea` ascender − descender + lineGap − `usWinAscent` − `usWinDescent`, never negative (0 for ＭＳ 明朝 and Meiryo,
/// 0.315 for 游ゴシック). Excel for Windows gives a turned line this much more room on the side of the text's end: 游ゴシック's text turned 90 degrees or
/// more sits 3.2 pt (10.56 pt: 0.31 em) further left against the right of its cell than ＭＳ 明朝's and Meiryo's do, at 9, 10.5 and 14 pt
/// (the 999 patterns of `tasks/doc/requests/2026-11-14-189-rest-many-patterns-result.md`).
fn external_leading(font: Option<&str>, res: &Resources) -> Option<f32> {
    Some(res.win_row_metrics(font?.trim())?.external_leading())
}

/// GDI's ascent of a font turned by an angle (`right_angle`: by 90 degrees), in printer pixels at Excel's printer resolution (600 dpi), or `None` where the font cannot be measured. A font
/// with an escapement is not hinted, and GDI gives it the ascent `ceil(X ppem + ppem / 64 - 1/32)` pixels, X being in ems the top of the font's glyphs (`head`'s yMax), and at right
/// angles its `usWinAscent` (`CreateFont` with escapements of 5, 45 and 90 degrees, `GetTextMetrics` and the ink of "H" on a bitmap: Arial, Calibri, Meiryo, Yu Gothic, Times New
/// Roman and ＭＳ 明朝 at 20 to 320 ppem, 1824 ascents and descents, 4 of them a pixel off on a tie at 1/32; `tasks/doc/reports/2026-12-08-189-turned-gdi-ascent.md`).
fn turned_ascent_px(font: &CellFont, size_pt: f32, right_angle: bool) -> Option<f32> {
    let top = if right_angle { font.win_ascent } else { font.glyph_top };
    (top > 0.0).then(|| {
        let ppem = (f64::from(size_pt) * 600.0 / 72.0).round();
        (f64::from(top) * ppem + ppem / 64.0 - 1.0 / 32.0).ceil() as f32
    })
}

/// Lay out a cell's text into lines, measuring with `measure` (text, font,
/// size in pixels → width).
/// The marks of a group's sparklines on this sheet (data on another sheet
/// is not drawn yet): lines, columns or win/loss bars inside the cell,
/// with the markers and the axis the group asks for (MS-XLSX 2.6.89). Excel
/// for Mac prints each sparkline as a bitmap of the cell; the insets and
/// the marker size are read from those, the column and win/loss bars'
/// widths are not measured yet.
fn sparkline_marks(
    sheet: &Sheet,
    group: &ibis_doc_model::SparklineGroup,
    x: &dyn Fn(u32) -> f32,
    y: &dyn Fn(u32) -> f32,
    drawn: &dyn Fn(u32) -> bool,
    p: f32,
    sheets: &HashMap<String, Arc<Sheet>>,
    out: &mut Layout,
) {
    use ibis_doc_model::{CellValue, Rgb, SparklineAxis, SparklineEmpty, SparklineKind};
    let target_sheet = |s: Option<&str>| -> &Sheet {
        match s {
            None => sheet,
            Some(name) => {
                sheets
                    .get(name)
                    .or_else(|| sheets.get(&name.to_lowercase()))
                    .map(|arc| &**arc)
                    .unwrap_or(sheet)
            }
        }
    };
    let values = |sp: &ibis_doc_model::Sparkline| -> Vec<Option<f64>> {
        let src_sheet = target_sheet(sp.sheet.as_deref());
        let d = &sp.data;
        let cells: Vec<(u32, u32)> = if d.first_row == d.last_row {
            (d.first_column..=d.last_column).map(|c| (d.first_row, c)).collect()
        } else {
            (d.first_row..=d.last_row).flat_map(|r| (d.first_column..=d.last_column).map(move |c| (r, c))).collect()
        };
        let cells: Vec<(u32, u32)> = if group.display_hidden {
            cells
        } else {
            cells.into_iter().filter(|&(r, c)| !src_sheet.is_row_hidden(r) && !src_sheet.is_col_hidden(c)).collect()
        };
        let mut v: Vec<Option<f64>> = cells
            .into_iter()
            .map(|(r, c)| match src_sheet.cell(r, c).map(|c| &c.value) {
                Some(CellValue::Number(n)) => Some(*n),
                _ => None,
            })
            .map(|v| if v.is_none() && group.empty == SparklineEmpty::Zero { Some(0.0) } else { v })
            .collect();
        if group.right_to_left {
            v.reverse();
        }
        v
    };
    let ours: Vec<&ibis_doc_model::Sparkline> = group.sparklines.iter().collect();
    let all: Vec<Vec<Option<f64>>> = ours.iter().map(|s| values(s)).collect();
    let group_range = all.iter().flatten().flatten().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    let custom = |a: &SparklineAxis| match a {
        SparklineAxis::Custom(v) => v.trim().parse::<f64>().ok(),
        _ => None,
    };
    let date_values: Option<Vec<f64>> = if group.date_axis {
        group.date_range.as_ref().and_then(|spec| {
            let (sh_name, area) = match spec.rsplit_once('!') {
                Some((sh, a)) => (Some(ibis_calc::formula::unquote_sheet(sh)), a),
                None => (None, spec.as_str()),
            };
            let date_sheet = target_sheet(sh_name.as_deref());
            let range = super::dedupe_edit::parse_range(&area.replace('$', ""))?;
            let cells: Vec<(u32, u32)> = if range.first_row == range.last_row {
                (range.first_column..=range.last_column).map(|c| (range.first_row, c)).collect()
            } else {
                (range.first_row..=range.last_row).flat_map(|r| (range.first_column..=range.last_column).map(move |c| (r, c))).collect()
            };
            let cells: Vec<(u32, u32)> = if group.display_hidden {
                cells
            } else {
                cells.into_iter().filter(|&(r, c)| !date_sheet.is_row_hidden(r) && !date_sheet.is_col_hidden(c)).collect()
            };
            let mut dates: Vec<f64> = cells
                .into_iter()
                .enumerate()
                .map(|(idx, (r, c))| match date_sheet.cell(r, c).map(|cell| &cell.value) {
                    Some(CellValue::Number(n)) => *n,
                    _ => idx as f64,
                })
                .collect();
            if group.right_to_left {
                dates.reverse();
            }
            Some(dates)
        })
    } else {
        None
    };

    let date_t = |i: usize, n: usize| -> f32 {
        if let Some(ref dates) = date_values {
            if let Some(&d) = dates.get(i) {
                let min_d = dates.iter().copied().fold(f64::MAX, f64::min);
                let max_d = dates.iter().copied().fold(f64::MIN, f64::max);
                if max_d > min_d {
                    return ((d - min_d) / (max_d - min_d)) as f32;
                } else {
                    return 0.5;
                }
            }
        }
        if n <= 1 { 0.5 } else { i as f32 / (n - 1) as f32 }
    };

    for (sp, vals) in ours.iter().zip(&all) {
        if !drawn(sp.row) {
            continue;
        }
        let numbers: Vec<f64> = vals.iter().flatten().copied().collect();
        if numbers.is_empty() {
            continue;
        }
        let own = numbers.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        let mut lo = custom(&group.min_axis).unwrap_or(if group.min_axis == SparklineAxis::Group { group_range.0 } else { own.0 });
        let mut hi = custom(&group.max_axis).unwrap_or(if group.max_axis == SparklineAxis::Group { group_range.1 } else { own.1 });
        if group.kind == SparklineKind::Column {
            // Columns grow from zero when the data allow it.
            lo = lo.min(0.0);
            hi = hi.max(0.0);
        }
        if hi <= lo {
            let mid = lo;
            lo = mid - 1.0;
            hi = mid + 1.0;
        }
        // The insets read from Excel's 53 x 31 bitmaps of a 34.45 x 20.15 pt
        // cell: the first point 4.2 pt from the left, the last 4.9 pt from the
        // right, the highest and lowest about 2.5 pt from the edges.
        let (left, right) = (x(sp.column), x(sp.column + 1));
        let (x0, x1) = (left + 4.2 * p, right - 4.9 * p);
        let (y0, y1) = (y(sp.row) + 2.5 * p, y(sp.row + 1) - 2.5 * p);
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        // Without a series colour Excel draws a line black and no columns
        // or win/loss bars.
        let series = match (group.series, group.kind) {
            (Some(c), _) => c,
            (None, SparklineKind::Line) => Rgb(0),
            (None, _) => continue,
        };
        let n = vals.len().max(1);
        let to_y = |v: f64| y1 - ((v - lo) / (hi - lo)) as f32 * (y1 - y0);
        let (hi_v, lo_v) = (own.1, own.0);
        let first = vals.iter().position(|v| v.is_some());
        let last = vals.iter().rposition(|v| v.is_some());
        let special = |i: usize, v: f64| -> Option<Rgb> {
            // A point that is several of these takes the first colour.
            [
                (group.high && v == hi_v, group.high_color),
                (group.low && v == lo_v, group.low_color),
                (group.first && Some(i) == first, group.first_color),
                (group.last && Some(i) == last, group.last_color),
                (group.negative_points && v < 0.0, group.negative),
            ]
            .into_iter()
            .find_map(|(on, c)| if on { c } else { None })
        };
        let quad = |out: &mut Layout, l: f32, t: f32, r: f32, b: f32, c: Rgb| {
            if r > l && b > t {
                out.fills.push(Quad { rect: (l, t, r - l, b - t), color: hsla(opaque(c)) });
            }
        };
        match group.kind {
            SparklineKind::Line => {
                let at = |i: usize| x0 + (x1 - x0) * date_t(i, n);
                let width = (group.line_weight as f32 / 100.0 * p).max(thinnest_line());
                let color = hsla(opaque(series));
                let mut prev: Option<(f32, f32)> = None;
                for (i, v) in vals.iter().enumerate() {
                    match v {
                        Some(v) => {
                            let pt = (at(i), to_y(*v));
                            if let Some(q) = prev {
                                out.diagonals.push((q, pt, width, color));
                            }
                            prev = Some(pt);
                        }
                        None if group.empty == SparklineEmpty::Span => {}
                        None => prev = None,
                    }
                }
                // Markers: squares of 2 px in Excel's bitmaps (1.3 pt).
                let m = 1.3 * p / 2.0;
                for (i, v) in vals.iter().enumerate() {
                    let Some(v) = v else { continue };
                    let c = special(i, *v).or(if group.markers { group.markers_color } else { None });
                    if let Some(c) = c {
                        let (cx, cy) = (at(i), to_y(*v));
                        quad(out, cx - m, cy - m, cx + m, cy + m, c);
                    }
                }
            }
            SparklineKind::Column | SparklineKind::WinLoss => {
                let slot = (x1 - x0) / n as f32;
                let bar = slot * 0.75;
                let column = group.kind == SparklineKind::Column;
                let base = if column { to_y(0.0_f64.clamp(lo, hi)) } else { (y0 + y1) / 2.0 };
                let span = |v: f64| -> (f32, f32) {
                    if column {
                        let t = to_y(v);
                        (t.min(base), t.max(base))
                    } else if v > 0.0 {
                        (y0, base)
                    } else if v < 0.0 {
                        (base, y1)
                    } else {
                        (base, base)
                    }
                };
                for (i, v) in vals.iter().enumerate() {
                    let Some(v) = v else { continue };
                    let l = if date_values.is_some() {
                        x0 + (x1 - x0) * date_t(i, n) - bar / 2.0
                    } else {
                        x0 + slot * i as f32 + (slot - bar) / 2.0
                    };
                    let (t, b) = span(*v);
                    let c = special(i, *v).unwrap_or(series);
                    quad(out, l, t, l + bar, b.max(t + p * 0.5), c);
                }
                if let Some(axis) = group.axis.filter(|_| group.display_x_axis && base > y0 && base < y1) {
                    out.diagonals.push(((left + 1.3 * p, base), (right - 1.3 * p, base), thinnest_line().max(0.75 * p), hsla(opaque(axis))));
                }
            }
        }
        // The axis at zero, across the cell but 2 px (1.3 pt) either end.
        if let Some(axis) = group.axis.filter(|_| group.kind == SparklineKind::Line && group.display_x_axis && lo < 0.0 && hi > 0.0) {
            let z = to_y(0.0);
            out.diagonals.push(((left + 1.3 * p, z), (right - 1.3 * p, z), thinnest_line().max(0.75 * p), hsla(opaque(axis))));
        }
    }
}

/// Whether a typeface is one of the MS fonts (MS Gothic, MS P Mincho, …),
/// which Excel sets on other line measures (its PDF of xlsx-XBASE).
fn ms_font(name: Option<&str>) -> bool {
    name.is_some_and(|n| n.starts_with("ＭＳ") || n.starts_with("MS ")) // i18n-ok（フォント名の判定（表示名ではなく、フォント名の接頭辞））
}

/// The points from a cell's bottom to the baseline of a bottom-aligned
/// single line, as Excel prints it. Fitted to its PDFs; the cause is not
/// confirmed:
/// - A cell whose alignment names `vertical="bottom"` (xlsx-XBASE, XSUP,
///   XMIX): `round(0.4707 · size)` (5 pt at 11 pt, 7 at 14, 9 at 20, 13 at
///   28), a subscript `ceil(0.57 · size)`, 3 more for an accounting
///   underline; in an MS font 5 pt, a subscript `max(5, round(0.33 ·
///   size))`, 1 more for an accounting underline.
/// - A cell left at the default (xlsx-XFNT): 5 pt at every size, 4 more for
///   an accounting underline (1 in an MS font), 1 more for a single or
///   double underline.
/// `None` for text that does not take part (not bottom-aligned, or
/// wrapped, turned or stacked).
fn bottom_gap(cell: &CellText) -> Option<f32> {
    let style = &cell.style;
    if style.vertical != CellVerticalAlign::Bottom || style.wrap || style.rotation != 0 || style.shrink || cell.text.contains('\n') {
        return None;
    }
    if matches!(style.align, CellAlign::Justify | CellAlign::Distributed | CellAlign::Fill) {
        return None;
    }
    let ms = ms_font(style.font.as_deref());
    let size = style.font_size as f32 / 100.0;
    let accounting = matches!(style.underline, CellUnderline::SingleAccounting | CellUnderline::DoubleAccounting);
    let sub = style.vert_align == VerticalPosition::Subscript;
    let gap = if style.vertical_set {
        let base = match (ms, sub) {
            (false, false) => (0.4707 * size + 0.5).floor(),
            (false, true) => (0.57 * size - 1e-3).ceil(),
            (true, false) => 5.0,
            (true, true) => (0.33 * size + 0.5).floor().max(5.0),
        };
        base + if accounting { if ms { 1.0 } else { 3.0 } } else { 0.0 }
    } else {
        5.0 + if accounting {
            if ms { 1.0 } else { 4.0 }
        } else if !ms && matches!(style.underline, CellUnderline::Single | CellUnderline::Double) {
            1.0
        } else {
            0.0
        }
    };
    Some(gap)
}

/// Bottom-aligned single lines of a row share one baseline, the highest
/// any of them asks for: an 11 pt line beside a 28 pt one rises to its
/// baseline (Excel's PDF of xlsx-XBASE).
fn row_gaps(cells: &mut [CellText]) {
    let mut most: HashMap<i64, f32> = HashMap::new();
    let key = |c: &CellText| (c.rect.3 * 64.0).round() as i64;
    for c in cells.iter() {
        if let Some(g) = bottom_gap(c) {
            let e = most.entry(key(c)).or_insert(g);
            *e = e.max(g);
        }
    }
    for c in cells.iter_mut() {
        if bottom_gap(c).is_some() {
            c.row_gap = most.get(&key(c)).copied();
        }
    }
}

/// The room under the last baseline of a printed cell aligned to the bottom (`font_digit::printed_line_parts`), in printer pixels; `None` for another cell or without GDI.
fn printed_bottom_below(style: &CellStyle, print_scale: Option<f64>) -> Option<i32> {
    if style.vertical != CellVerticalAlign::Bottom || style.rotation != 0 || style.shrink || style.vert_align != VerticalPosition::Baseline || style.font_size <= 0 {
        return None;
    }
    let font = style.font.as_deref()?;
    ibis_formats::font_digit::printed_line_parts(font, f64::from(style.font_size) / 100.0, style.bold, print_scale).map(|(_, _, below, _)| below)
}

/// Printed cells aligned to the bottom share their row's last baseline, the highest any of them asks for (Excel for Windows, GitHub issue #305): Excel 365's PDFs of a row of 120 pt with a
/// Calibri 11 pt cell (28 printer pixels under its baseline alone) beside a 游明朝 11 pt one (42) put both 42 over the bottom, whether either has 1 or 3 lines, wrapped or not, and also where the
/// 游明朝 cell is empty; a 游明朝 cell aligned to the top, the middle or spread leaves the Calibri one at 28, and the Calibri one spread, centred or at the top is not moved by a 游明朝 one at the bottom.
fn printed_row_belows(sheet: &Sheet, cells: &mut [CellText], ids: &[(u32, u32)]) {
    if !cells.iter().any(|c| c.printed) {
        return;
    }
    let mut most: HashMap<u32, i32> = HashMap::new();
    for (c, &(row, _)) in cells.iter().zip(ids) {
        if let Some(b) = printed_bottom_below(&c.style, *sheet.printed_scale_s) {
            let e = most.entry(row).or_insert(b);
            *e = (*e).max(b);
        }
    }
    if most.is_empty() {
        return;
    }
    // The cells no one wrote stand on the row's baseline too where their format (`cellXfs[0]`, in the Normal font) is at the bottom and the row has no style of its own, as on the
    // screen (`row_fit`, GitHub issue #189; K0177: Excel 365's PDF of a workbook whose Normal style is aligned to the bottom, `room1.xlsx`: every 9 pt cell 26 printer pixels over
    // its row's bottom, the Normal font's screen room of 4 pixels times S 6.6).
    let unwritten = sheet.unwritten_on_the_printed_baseline.as_ref().and_then(|s| printed_bottom_below(s, *sheet.printed_scale_s));
    if let Some(b) = unwritten {
        for (row, e) in most.iter_mut() {
            if !sheet.row_fonts.contains_key(row) {
                *e = (*e).max(b);
            }
        }
    }
    // Empty cells with a style of their own in those rows.
    for row in most.keys().copied().collect::<Vec<_>>() {
        let first = sheet.cells.partition_point(|c| c.row < row);
        for c in sheet.cells[first..].iter().take_while(|c| c.row == row).filter(|c| c.text.is_empty()) {
            if let Some(b) = sheet.styles.get(c.style as usize).and_then(|s| printed_bottom_below(s, *sheet.printed_scale_s)) {
                let e = most.entry(row).or_insert(b);
                *e = (*e).max(b);
            }
        }
    }
    for (c, &(row, _)) in cells.iter_mut().zip(ids) {
        if c.printed && printed_bottom_below(&c.style, *sheet.printed_scale_s).is_some() {
            c.row_below = most.get(&row).copied();
            // A cell that shows its furigana keeps at least its printed line's own part under the last baseline (`printed_line_parts`' fourth), where the screen's room is less;
            // the row's other cells keep the screen's (GitHub issue #189: Excel 365's PDF of test/editing/xlsx-furigana-alignments.xlsx' kind of grid under the Normal ＭＳ 明朝 9,
            // メイリオ, 游ゴシック and ＭＳ 明朝 at 10 to 24 pt, the reading in 5 to 11 pt of four typefaces, rows of 28.5 to 76.5 pt: the text with its reading 1 to 4 printer pixels
            // higher than the one beside it without (メイリオ 14 and 16, 游ゴシック 16, ＭＳ 明朝 12 and 18 pt) exactly where its own part is over the screen's room, 21 of 21).
            // A cell that wraps its text keeps it too, on one line or more (K0177: Excel 365's PDFs of Segoe UI, Verdana, Tahoma, Yu Gothic UI, Calibri and Arial 9 pt and Segoe UI
            // 11 pt aligned to the bottom of rows of 80 and 120 pt, "Ag", "692-01" and "692-01 あいう": wrapped, 25, 16, 15, 25, 20, 20 and 33 printer pixels under the last baseline, the
            // larger of the line's own part (25, 16, 15, 25, 20, 16, 31) and the screen's room (20, 13, 13, 20, 20, 20, 33); not wrapped, the screen's room, 84 of 84 to the pixel;
            // test/fixtures/xlsx-k-305side/vc.xlsx' Segoe UI and Yu Gothic UI 9 pt were 0.46 pt low).
            if (c.phonetic.is_some() || c.style.wrap)
                && let Some(own) = c.style.font.as_deref().and_then(|f| ibis_formats::font_digit::printed_line_parts(f, f64::from(c.style.font_size) / 100.0, c.style.bold, None))
            {
                // (The line's own part is the printer's: it does not depend on the screen pixel's worth S.)
                c.row_below = c.row_below.map(|b| b.max(own.3));
            }
        }
    }
}

/// A cell's check box: a square the font's size wide (Excel's, measured in its PDFs of probes with the check box format at 6, 12 and
/// 18 pt: the box is the font size wide, its corners a sixth of that round, its line a tenth, the tick a polyline of
/// 0.1 em with round ends and joins), standing on `baseline_at` (the bottom of the text's line). Ticked, the box is filled with the font's
/// colour and the tick is in `tick`; not ticked, it is an outline.
fn paint_checkbox(window: &mut Window, baseline_at: Point<Pixels>, size: f32, on: bool, color: Hsla, tick: Hsla) {
    use crate::render::shape_view::{polygon, polygon_styled};
    use ibis_doc_model::{LineCap, LineJoin};
    let (x0, y0) = (f32::from(baseline_at.x), f32::from(baseline_at.y) - size);
    let rounded = |inset: f32, radius: f32| -> Vec<Point<Pixels>> {
        let (l, t, r, b) = (x0 + inset, y0 + inset, x0 + size - inset, y0 + size - inset);
        let radius = radius.max(0.0);
        let mut points = Vec::new();
        for (cx, cy, start) in [(r - radius, t + radius, -std::f32::consts::FRAC_PI_2), (r - radius, b - radius, 0.0), (l + radius, b - radius, std::f32::consts::FRAC_PI_2), (l + radius, t + radius, std::f32::consts::PI)] {
            for i in 0..=12 {
                let a = start + std::f32::consts::FRAC_PI_2 * i as f32 / 12.0;
                points.push(point(px(cx + radius * a.cos()), px(cy + radius * a.sin())));
            }
        }
        points
    };
    let corner = size / 6.0;
    if on {
        if let Some(path) = polygon(&rounded(0.0, corner), None, true) {
            window.paint_path(path, color);
        }
        let tick_points: Vec<Point<Pixels>> = [(0.207, 0.49), (0.39, 0.69), (0.8, 0.273)].iter().map(|&(u, v)| point(px(x0 + u * size), px(y0 + v * size))).collect();
        if let Some(path) = polygon_styled(&tick_points, Some(px(size * 0.1)), false, LineCap::Round, LineJoin::Round) {
            window.paint_path(path, tick);
        }
    } else {
        let line = size * 0.1;
        if let Some(path) = polygon(&rounded(line / 2.0, corner - line / 2.0), Some(px(line)), true) {
            window.paint_path(path, color);
        }
    }
}

/// The em and the pitch of a stacked text printed by Excel for Windows at `scale` (1 is 100 %), in points of the unscaled page: the em is `round(pt * scale * 600 / 72)` pixels of the printer,
/// the pitch the printer's standard row of the font at that em (`font_digit::standard_row_px_bold`), both then divided by the scale. `None` without GDI.
fn scaled_stacked_metrics(font: &str, pt: f32, scale: f32, bold: bool) -> Option<(f32, f32)> {
    let ppem = (f64::from(pt) * f64::from(scale) * 600.0 / 72.0).round().max(1.0);
    let row = ibis_formats::font_digit::standard_row_px_bold(font, ppem * 72.0 / 600.0, 600.0, bold)?;
    Some(((ppem * 72.0 / 600.0 / f64::from(scale)) as f32, (f64::from(row) * 72.0 / 600.0 / f64::from(scale)) as f32))
}

/// The em of a font of `pt` points that Excel for Windows prints at `scale` (1 is 100 %), in points of the unscaled page: a whole number of the printer's pixels (600 dpi) at the scale, divided by it.
fn scaled_em(pt: f32, scale: f32) -> f32 {
    let ppem = (f64::from(pt) * f64::from(scale) * 600.0 / 72.0 + 1e-6).round().max(1.0);
    (ppem * 72.0 / 600.0 / f64::from(scale)) as f32
}

ibis_tls::thread_local! {
    /// The window's device pixels to a pixel of the layout while the screen's cells are measured (`DeviceScale::set`); 1 elsewhere.
    static DEVICE_SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

/// The device scale of the window whose cells `text_items` measures, for as long as it is kept.
struct DeviceScale(f32);

impl DeviceScale {
    fn set(scale: f32) -> Self {
        DeviceScale(DEVICE_SCALE.with(|d| d.replace(if scale > 0.0 { scale } else { 1.0 })))
    }
}

impl Drop for DeviceScale {
    fn drop(&mut self) {
        DEVICE_SCALE.with(|d| d.set(self.0));
    }
}

/// The pitch of the lines of a cell's text on the screen, in pixels of the layout: the standard row of its font at 100 % (at `device` pixels to a pixel of the
/// layout) times the zoom, a whole number of device pixels (see `text_items_in`). `None` for a typeface that cannot be measured.
fn screen_line_pitch(style: &CellStyle, px_per_point: f32, device: f32) -> Option<f32> {
    let font = style.font.as_deref().filter(|_| style.font_size > 0)?;
    let row = ibis_formats::font_digit::standard_row_px_bold(font, f64::from(style.font_size) / 100.0 * f64::from(device), 96.0, style.bold)?;
    Some(screen_row_px_at(row, px_per_point, device))
}

/// `row` pixels of 100 % (at `device` pixels to a pixel of the layout) at the zoom, a whole number of device pixels, in pixels of the layout.
fn screen_row_px_at(row: u32, px_per_point: f32, device: f32) -> f32 {
    (row as f32 * px_per_point * 0.75 + 0.5 + 1e-4).floor() / device
}

fn text_items(cell: &CellText, px_per_point: f32, measure: &dyn Fn(&str, &Font, Advances, f32) -> f32, out: &mut Vec<TextItem>) {
    text_items_in(cell, px_per_point, false, measure, out);
}

fn text_items_in(cell: &CellText, px_per_point: f32, screen: bool, measure: &dyn Fn(&str, &Font, Advances, f32) -> f32, out: &mut Vec<TextItem>) {
    let (text, kind, style) = (cell.text.as_str(), cell.kind, &cell.style);
    let (left, top, right, bottom) = cell.rect;
    // A stacked text (rotation 255) never applies `vert`/`vrt2` to the whole cell: `vrt2` turns half-width Latin letters
    // and digits sideways in Meiryo / Yu Gothic / BIZ UDGothic (K0237). Only characters selected by
    // `vertical_text::stacked_orientation` (`VerticalGlyph`) take `vertical_text::font`, while half-width brackets and
    // `ｰ` (`Rotated90`) rotate 90 degrees clockwise, and all other characters stand upright in the cell's horizontal font.
    // (The East Asian text of a cell whose stand-in lacks one of its ideographs is drawn whole in Microsoft JhengHei: `CellFont::whole_run`.)
    let (font, plain_font) = match &cell.font.whole_run {
        Some((lacks, whole, whole_plain)) if lacks(text) => (whole.clone(), whole_plain.clone()),
        _ => (cell.font.font.clone(), cell.font.plain.clone()),
    };
    // Excel for Windows prints a font at whole pixels of the printer at the scale it prints at: a stacked text's em is `round(pt * scale * 600 / 72)` pixels and its pitch the printer's standard
    // row of the font at that em (K0145, #325: Excel 365's PDFs of 4 typefaces x 3 sizes at a scale of 0.5018: the em 33 px for Meiryo UI 8 pt where 8 pt x 0.5018 is 33.45, the pitch 52 px
    // = `printed_row` of the metrics at 33 px, where the row of the unscaled 8 pt, 97 px, scaled gives 48.7).
    let stacked_scaled = (style.rotation == 255).then_some(cell.scaled).flatten().and_then(|(scale, pt)| style.font.as_deref().and_then(|font| scaled_stacked_metrics(font, pt, scale, style.bold)));
    // A horizontal text is the same: Excel for Windows prints its font at `round(pt * scale * 600 / 72)` pixels of the printer (its PDFs of 6 to 12 pt at 40, 55 and 100 %: 6 pt at 55 % is
    // 28 px = 3.36 pt, where 6 pt x 0.55 is 27.5 px; all 54 sizes agree). `scaled_em` is that em in points of the unscaled page.
    let horizontal_scaled = (style.rotation != 255).then_some(cell.scaled).flatten().map(|(scale, pt)| scaled_em(pt, scale));
    let base = stacked_scaled.map(|(em, _)| em).or(horizontal_scaled).unwrap_or(style.font_size as f32 / 100.0) * px_per_point;
    // A substitute for a typeface that is not installed is drawn smaller
    // where its Latin letters and digits are wider (MS P Gothic's digit is
    // 0.54 em as Excel prints it, Hiragino's 0.66); its Japanese is drawn
    // at the cell's size (both full-width).
    let latin_scale = cell.font.latin_scale;
    // Pieces: text, size, whether drawn without proportional widths, and a
    // fixed advance for a character drawn as room only (a proportional MS
    // font's ideographic space, narrower than its substitute's).
    let proportional = proportional_japanese(style.font.as_deref()) && latin_scale < 1.0;
    let segments = |text: &str, k: f32| -> Vec<Piece> {
        // A check box is as wide as the font's size, and draws nothing as text.
        if cell.checkbox.is_some() {
            return vec![Piece { text: String::new(), size: base * k, plain: false, advance: Some(base * k), run: None, place: 0, turned: false }];
        }
        let mut out: Vec<Piece> = Vec::new();
        let mut place = 0;
        // A box drawing character the typeface lacks is a piece in the typeface Excel draws it in (`BoxFallbacks`), one paint for each typeface.
        let mut carried = None;
        let mut box_paints: Vec<Option<Rc<RunPaint>>> = vec![None; cell.font.boxes.faces.len()];
        for c in text.chars() {
            if c == '\t' {
                continue;
            }
            let size = base * k * if c.is_ascii() { latin_scale } else { 1.0 };
            if let Some(face) = cell.font.boxes.face_for(c, &mut carried) {
                let paint = box_paints[face]
                    .get_or_insert_with(|| Rc::new(RunPaint { font: cell.font.boxes.faces[face].0.clone(), advances: None, color: None, strike: style.strike, underline: CellUnderline::None }))
                    .clone();
                match out.last_mut() {
                    Some(p) if p.advance.is_none() && p.size == size && p.run.as_ref().is_some_and(|r| Rc::ptr_eq(r, &paint)) => p.text.push(c),
                    _ => out.push(Piece { text: c.to_string(), size, plain: false, advance: None, run: Some(paint), place, turned: false }),
                }
                place += c.len_utf8();
                continue;
            }
            let advance = proportional.then(|| fixed_advance(c)).flatten().map(|em| em * base * k);
            if let Some(a) = advance {
                match out.last_mut() {
                    Some(p) if p.advance.is_some() => p.advance = Some(p.advance.unwrap_or(0.0) + a),
                    _ => out.push(Piece { text: String::new(), size, plain: false, advance: Some(a), run: None, place, turned: false }),
                }
                continue;
            }
            let plain = style.bold && keeps_width(c);
            match out.last_mut() {
                Some(p) if p.advance.is_none() && p.run.is_none() && p.size == size && p.plain == plain => p.text.push(c),
                _ => out.push(Piece { text: c.to_string(), size, plain, advance: None, run: None, place, turned: false }),
            }
            place += c.len_utf8();
        }
        out
    };
    // Lazily created vertical-glyph fonts for stacked-cell characters with `StackedOrientation::VerticalGlyph` only.
    let mut stacked_vert_fonts: Option<(Font, Font)> = None;
    let stacked_char_style = |ch_text: &str, vert_cache: &mut Option<(Font, Font)>| -> (Font, Font, bool) {
        let orient = ch_text.chars().next().map_or(
            crate::render::vertical_text::StackedOrientation::Upright,
            crate::render::vertical_text::stacked_orientation,
        );
        match orient {
            crate::render::vertical_text::StackedOrientation::VerticalGlyph => {
                let (vf, vp) = vert_cache.get_or_insert_with(|| (
                    crate::render::vertical_text::font(&cell.font.font),
                    crate::render::vertical_text::font(&cell.font.plain),
                ));
                (vf.clone(), vp.clone(), false)
            }
            crate::render::vertical_text::StackedOrientation::Rotated90 => (font.clone(), plain_font.clone(), true),
            crate::render::vertical_text::StackedOrientation::Upright => (font.clone(), plain_font.clone(), false),
        }
    };
    let font_of = |plain: bool| if plain { &plain_font } else { &font };
    let width = |text: &str, k: f32| -> f32 { segments(text, k).iter().map(|p| p.advance.unwrap_or_else(|| measure(&p.text, font_of(p.plain), cell.font.advances, p.size))).sum() };
    let (ascent, descent) = (cell.font.ascent, cell.font.descent);
    let pad = CELL_PADDING_PT * px_per_point;
    // 9 pt a level: measured on Excel for Mac's PDF of xlsx-XALN, whose
    // workbook's standard font is Calibri 11 pt (shown in 游ゴシック), levels
    // 1, 2 and 5 all 9 pt apart. Whether Excel scales it with the standard
    // (Normal style) font is not checked: no reference with another one.
    let indent = style.indent as f32 * 9.0 * px_per_point;
    let text_from_right = starts_right_to_left(text);
    let align = match style.align {
        CellAlign::General => match kind {
            // A number in a text (@) cell shows as text, on the left, as Excel does.
            CellKind::Number if style.number_format == "@" => CellAlign::Left,
            CellKind::Number => CellAlign::Right,
            CellKind::Boolean | CellKind::Error => CellAlign::Center,
            // Text that starts right to left (Hebrew, Arabic) goes to the
            // right, whatever its readingOrder (Excel for Mac's PDF of
            // xlsx-XALN, readingOrder 0, 1 and 2 alike).
            _ if text_from_right => CellAlign::Right,
            _ => CellAlign::Left,
        },
        // Excel centres a number it is asked to distribute.
        CellAlign::Distributed if kind == CellKind::Number => CellAlign::Center,
        other => other,
    };
    // Repeated (fill) text sits at the bottom when asked to justify or
    // distribute vertically, as Excel prints it.
    let vertical = match style.vertical {
        CellVerticalAlign::Justify | CellVerticalAlign::Distributed if align == CellAlign::Fill => CellVerticalAlign::Bottom,
        other => other,
    };
    // Justified and distributed text wraps whether or not the cell says so,
    // across and down (Excel for Mac's PDF of xlsx-XALN, long text with
    // wrapText="0").
    // (A number or a logical value is not wrapped by the cell's wrap setting: it shows as `#` if it does not fit.)
    let wrap_text = align != CellAlign::Fill
        && ((style.wrap && !matches!(kind, CellKind::Number | CellKind::Boolean))
            || matches!(align, CellAlign::Justify | CellAlign::Distributed)
            || matches!(vertical, CellVerticalAlign::Justify | CellVerticalAlign::Distributed));
    // Printed by Excel for Windows, the text has the column of `printed_text_column_pt` less the 21 of the printer's pixels (1/600 inch) it
    // starts in by: its PDFs of `colw-sweep.xlsx` (Calibri 11, columns 85 to 95 characters wide by halves, 游ゴシック 10.5 pt text at 10.56 pt)
    // fit the characters of 88 pixels each that this holds, at all 21 widths, and no more (GitHub issue #68).
    let padding = if cell.printed { printed_text_room_padding_pt(style.font.as_deref(), style.font_size) } else { 2.0 * ROOM_PADDING_PT };
    // Printed at a scale, Excel lays the column's width out in the printer's pixels at that scale (the column's width in pixels times the scale) and the text's padding is worked out from the digit of the font
    // it prints at, the font at whole pixels of the printer at the scale (`scaled_em`), not from the digit of the unscaled font times the scale: `2 * ceil(digit / 4) + 6` of that digit. Excel 365's PDFs of a
    // column of 10 kana (游ゴシック 11) at widths 17.625 to 19.125 and 13 scales 100 to 40 %: all 52 cells break at the room that holds 9 or 10 kana of the scaled em; the padding of the unscaled digit
    // times the scale was wrong at 65 and 50 %, the column of the scaled digit at 85, 75, 50 and 40 % (issue #305).
    let screen_windows = screen && !cell.printed && matches!(ibis_formats::EXCEL_METRICS, ibis_formats::ExcelMetrics::Windows);
    let padding_units = match (cell.printed, cell.scaled, style.font.as_deref()) {
        (true, Some((scale, pt)), Some(font)) => {
            let em_px = (f64::from(pt) * f64::from(scale) * 600.0 / 72.0 + 1e-6).round().max(1.0);
            match ibis_formats::font_digit::max_digit_px(font, em_px * 72.0 / 600.0, 600.0) {
                Some(digit) => ((2.0 * (f64::from(digit) / 4.0).ceil() + 6.0) * 72.0 / 600.0) as f32,
                None => padding * px_per_point,
            }
        }
        // On the screen of Excel for Windows the same rule at the zoom, in screen pixels: ECMA-376 padding (`column_padding_px`)
        // of the cell's own font's widest digit at the zoomed em, and the column width in whole screen pixels at the zoom (K0179 E4).
        (false, _, Some(font)) if screen_windows => match ibis_formats::font_digit::max_digit_px(font, f64::from(style.font_size) / 100.0 * f64::from(px_per_point) * 0.75, 96.0) {
            Some(digit) => ibis_formats::font_digit::column_padding_px(f64::from(digit)) as f32,
            None => padding * px_per_point,
        },
        _ => padding * px_per_point,
    };
    // The column's width at the scale is a whole number of the printer's pixels: its width times the scale, rounded (a column that is 807.5 pixels wide at 85 % is 808 and holds the 10 kana of 78 pixels
    // and 28 of padding that 807 does not: `kern-new.xlsx` column K).
    let whole_column = |units: f32| match (cell.printed, cell.scaled) {
        (true, Some(_)) => (((units / (72.0 / 600.0)) + 0.5 + 1e-3).floor()) * (72.0 / 600.0),
        (false, _) if screen_windows => (units + 0.5 + 1e-3).floor(),
        _ => units,
    };
    let room = (whole_column(right - left + cell.text_extra) - padding_units - if align == CellAlign::Distributed { 2.0 * indent } else { indent }).max(0.0);

    let is_vertical = style.rotation == 255;
    // Each line, and whether it ends its paragraph (justified text is
    // spread on the other lines only).
    let (mut lines, ends): (Vec<String>, Vec<bool>) = if is_vertical {
        // (A line break in a stacked text is not a character to draw: a piece with a newline cannot be shaped.)
        text.chars().filter(|c| !matches!(c, '\n' | '\r')).map(|c| (c.to_string(), true)).unzip()
    } else if wrap_text {
        wrap(text, room, |t| width(t, 1.0)).into_iter().unzip()
    } else {
        text.lines().map(|l| (l.to_string(), true)).unzip()
    };
    if lines.is_empty() {
        return;
    }
    // Lines broken in the text show one under another, wrapped or not (issue #17); a turned text keeps its first line.
    if !wrap_text && !is_vertical && (1..=180).contains(&style.rotation) {
        lines.truncate(1);
    }
    let mut k = if matches!(style.vert_align, VerticalPosition::Superscript | VerticalPosition::Subscript) { 0.65 } else { 1.0 };
    let mut widths: Vec<f32> = if is_vertical {
        lines
            .iter()
            .map(|l| {
                let (cf, cp, _) = stacked_char_style(l, &mut stacked_vert_fonts);
                segments(l, k)
                    .iter()
                    .map(|p| p.advance.unwrap_or_else(|| measure(&p.text, if p.plain { &cp } else { &cf }, cell.font.advances, p.size)))
                    .sum()
            })
            .collect()
    } else {
        lines.iter().map(|l| width(l, k)).collect()
    };
    if style.shrink && !wrap_text && !is_vertical {
        let widest = widths.iter().cloned().fold(0.0, f32::max);
        if widest > room && widest > 0.0 {
            k = room / widest;
            widths.iter_mut().for_each(|w| *w *= k);
        }
    }
    // General shows fewer digits (rounded) in a narrow cell, as Excel does.
    if let Some(v) = cell.general
        && !wrap_text
        && widths[0] > room + 0.01
    {
        for w in (1..11).rev() {
            let t = ibis_calc::numfmt::general(v, w);
            let tw = width(&t, k);
            if tw <= room + 0.01 {
                lines[0] = t;
                widths[0] = tw;
                break;
            }
        }
    }
    // The fill of a number format (`_ * #,##0_ `) is the room left over, so it
    // never makes the number not fit: the long run of spaces the model holds
    // (counted by the column's characters, not by this font's) is cut down to
    // what the cell has room for.
    if kind == CellKind::Number && !wrap_text && widths[0] > room + 0.01 {
        let bytes = lines[0].as_bytes();
        let mut best: Option<(usize, usize)> = None;
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b' ' {
                let start = i;
                while i < bytes.len() && bytes[i] == b' ' {
                    i += 1;
                }
                if i - start >= 4 && best.is_none_or(|(a, b)| b - a < i - start) {
                    best = Some((start, i));
                }
            } else {
                i += 1;
            }
        }
        if let Some((start, end)) = best {
            let without = format!("{}{}", &lines[0][..start], &lines[0][end..]);
            let without_width = width(&without, k);
            if without_width <= room + 0.01 {
                let space = width(" ", k).max(0.1);
                let count = (((room - without_width) / space).floor().max(0.0) as usize).min(end - start);
                lines[0] = format!("{}{}{}", &lines[0][..start], " ".repeat(count), &lines[0][end..]);
                widths[0] = width(&lines[0], k);
            }
        }
    }
    // A number that does not fit shows as `#` across the cell, as does one
    // its format cannot show (the model's text is then `#`s).
    let unshowable = kind == CellKind::Number && !lines[0].is_empty() && lines[0].chars().all(|c| c == '#');
    if (kind == CellKind::Number && !wrap_text && (widths[0] > room + 0.01 || unshowable)) || (kind == CellKind::Boolean && !wrap_text && cell.checkbox.is_none() && widths[0] > room + 0.01) {
        let hash = width("#", k).max(0.1);
        let count = (room / hash).floor().max(0.0) as usize;
        lines[0] = "#".repeat(count);
        widths[0] = hash * count as f32;
    }

    // ECMA-376 §18.18.40: fill on a number is not repeated and displays left-aligned.
    if align == CellAlign::Fill && kind != CellKind::Number {
        // Repeat complete entries; a partial entry is clipped rather than overflowing.
        for (text, measured) in lines.iter_mut().zip(&mut widths) {
            if *measured > 0.0 && measured.is_finite() && room.is_finite() {
                let copies = (room / *measured).floor().max(1.0) as usize;
                // Bound allocation for zero-width glyph sequences mixed with visible text.
                let copies = copies.min((1_048_576 / text.len().max(1)).max(1));
                *text = text.repeat(copies);
                *measured *= copies as f32;
            }
        }
    }

    let orig_text_size = base * if text.is_ascii() { latin_scale } else { 1.0 };
    let text_size = orig_text_size * k;
    let orig_line = (ascent + descent) * orig_text_size;
    let line = (ascent + descent) * text_size;
    let japanese = text.chars().any(|c| !c.is_ascii());
    // The lines of wrapped text and of a stacked text are a standard row of the font apart (GitHub issues #189 and #305: Excel for Windows' PDF pitch of 23 typefaces at 11 pt equals
    // the printer's standard row of the font in pixels of 600 dpi, and the screen's pitch the screen's row; `ibis_formats::font_digit::standard_row_px`, GDI's text metrics, or where GDI
    // is not there the same rule from the typeface's tables: GitHub issue #364 T25, the path without GDI follows Excel for Windows); for a typeface neither has, the table of `line_pitch`.
    // On the screen the row is the font's at the device's resolution (GitHub issue #305, T11: Excel at a display scale of 200 % pitches 11 pt lines by GDI's metrics at 192 DPI, 游明朝 46
    // device pixels = 17.25 pt where 96 DPI's 24 pixels are 18 pt; BIZ UDゴシック 12.37, Calibri 14.25, Meiryo UI 15.00, 游ゴシック 17.62, as `standard_row_px` at the em of 192 DPI gives),
    // then scaled by the zoom (Excel's zoom scales the row of 100 %: its table of 8 typefaces at 75 to 200 % is that row times the zoom, not the row of the zoomed em).
    let device = if cell.printed { 1.0 } else { DEVICE_SCALE.with(|d| d.get()) };
    // The screen's row at the zoom, in pixels of the layout: Excel scales the row of 100 % (`row` device pixels at 96 DPI times the device scale, 4/3 of a pixel to the point) by its zoom
    // and rounds it to whole device pixels, a half up (its window's pitch of 8 typefaces at 11 pt at 75, 90, 125, 150 and 200 %: all 47, e.g. Meiryo UI 21 px at 125 % 26, ＭＳ Ｐゴシック
    // 18 px at 125 % 23, Arial 19 px at 150 % 29). This program's zoom draws a point as `px_per_point` pixels, Excel's 100 % as 4/3: Excel's zoom is `px_per_point * 3/4`.
    // (`screen_row_px_at`, `screen_line_pitch`)
    let screen_row = |row: u32| screen_row_px_at(row, px_per_point, device);
    let (dpi, pixel_pt) = if cell.printed { (600.0, 72.0 / 600.0) } else { (96.0, 0.75 / device) };
    let standard_pitch = if cell.printed {
        style.font.as_deref().filter(|_| style.font_size > 0).and_then(|font| ibis_formats::font_digit::standard_row_px_bold(font, f64::from(style.font_size) / 100.0, dpi, style.bold)).map(|px| px as f32 * pixel_pt * px_per_point)
    } else {
        screen_line_pitch(style, px_per_point, device)
    };
    let mut pitch = match standard_pitch {
        _ if stacked_scaled.is_some() => stacked_scaled.map_or(0.0, |(_, pt)| pt) * px_per_point * k,
        Some(pitch) => pitch * k,
        None => line_pitch(style.font.as_deref(), japanese && !is_vertical).map_or(line, |p| p * base * k),
    };
    let unspread_pitch = pitch;
    if matches!(vertical, CellVerticalAlign::Justify | CellVerticalAlign::Distributed) && lines.len() > 1 && !is_vertical {
        pitch = pitch.max((bottom - top - pad - line) / (lines.len() - 1) as f32);
    }
    let rich = cell.runs.as_ref().filter(|_| !is_vertical && style.rotation == 0 && !matches!(align, CellAlign::Distributed | CellAlign::Fill | CellAlign::Justify));
    let mut line_places: Option<Vec<(usize, usize)>> = rich.filter(|r| (wrap_text || lines.len() > 1) && r.iter().map(|x| x.text.as_str()).collect::<String>() == cell.text).and_then(|_| {
        let chars: Vec<char> = cell.text.chars().collect();
        let mut cursor = 0;
        lines
            .iter()
            .map(|l| {
                let l: Vec<char> = l.chars().collect();
                let at = (cursor..=chars.len().saturating_sub(l.len())).find(|&p| chars[p..p + l.len()] == l[..])?;
                cursor = at + l.len();
                Some((at, l.len()))
            })
            .collect()
    });
    let mut line_ratios: Vec<f32> = match (rich, &line_places) {
        (Some(runs), Some(places)) => places
            .iter()
            .map(|&(start, len)| {
                let r = runs_between(runs.as_slice(), start, start + len)
                    .iter()
                    .filter(|r| !r.text.is_empty())
                    .map(|r| r.size.unwrap_or(style.font_size) as f32 / style.font_size.max(1) as f32)
                    .fold(0.0f32, f32::max);
                if r > 0.0 { r } else { 1.0 }
            })
            .collect(),
        _ => vec![1.0; lines.len()],
    };
    let mut line_offsets = Vec::with_capacity(lines.len());
    let mut acc_y = 0.0f32;
    for (idx, &r_i) in line_ratios.iter().enumerate() {
        line_offsets.push(acc_y);
        if idx + 1 < line_ratios.len() {
            acc_y += pitch * r_i;
        }
    }
    // Where Excel prints the text box against the cell's padding (points,
    // measured against Excel for Mac's PDF at Calibri 11).
    let (v_shift_top, v_shift_center, v_shift_bottom) = (
        TEXT_SHIFT_TOP_PT * px_per_point,
        TEXT_SHIFT_CENTER_PT * px_per_point,
        TEXT_SHIFT_BOTTOM_PT * px_per_point,
    );
    let acc_shift = if matches!(style.underline, CellUnderline::SingleAccounting | CellUnderline::DoubleAccounting) {
        3.5 * px_per_point
    } else {
        0.0
    };
    // Ruby occupies its own font-metric line above the base text. Place both
    // lines as one block, rather than painting the ruby inside the base line.
    // The reading is drawn in the font `phoneticPr/@fontId` of the cell's string names (typeface and size). Its baseline is `rise`
    // (a font's `usWinAscent` and half its external leading, of the text's font alone) above the text's. `ruby_height` is how far
    // the reading reaches above the text's line.
    let ruby_font: Option<CellFont> = cell.phonetic.as_ref().and_then(|p| p.font.as_deref()).and_then(|name| cell.font.ruby.iter().find(|(n, _)| n == name).map(|(_, f)| f.clone()));
    let ruby_size_of = |p: &CellPhonetic| p.size_pt.map_or(base * 0.5, |pt| pt * px_per_point);
    let ruby_height = if let Some(p) = cell.phonetic.as_ref().filter(|p| !p.parts.is_empty()) && !is_vertical && style.rotation == 0 {
        let ruby_ascent = ruby_font.as_ref().map_or(ascent, |f| f.ascent);
        (cell.font.rise * base + ruby_ascent * ruby_size_of(p) - ascent * base).max(0.0)
    } else { 0. };
    let min_top = top + pad * 0.5 + v_shift_top + ruby_height;
    // Wrapped lines that begin under the cell are dropped (and the rest placed); lines broken in an unwrapped text are all placed and the
    // cell cuts them, as Excel shows 春⏎夏 in a row too low for two, centred: the bottom of 春 and the top of 夏 (#458 T20 W2, Excel 365).
    if wrap_text && !is_vertical && lines.len() > 1 {
        let mut max_lines = 1;
        while max_lines < lines.len() {
            let line_top = min_top + line_offsets[max_lines];
            if line_top >= bottom {
                break;
            }
            max_lines += 1;
        }
        lines.truncate(max_lines);
        line_ratios.truncate(max_lines);
        line_offsets.truncate(max_lines);
        if let Some(p) = &mut line_places {
            p.truncate(max_lines);
        }
    }
    let last_ratio = line_ratios.last().copied().unwrap_or(1.0);
    let last_offset = line_offsets.last().copied().unwrap_or(0.0);
    let block = last_offset + line * last_ratio;
    let first_top = match vertical {
        CellVerticalAlign::Top | CellVerticalAlign::Justify => min_top,
        CellVerticalAlign::Distributed if lines.len() > 1 && !is_vertical => min_top,
        CellVerticalAlign::Center | CellVerticalAlign::Distributed => {
            top + (bottom - top - block + ruby_height) / 2.0 + v_shift_center
        }
        CellVerticalAlign::Bottom => {
            let base_block = if style.shrink { last_offset + orig_line * last_ratio } else { block };
            let t = bottom - pad * 0.5 - base_block - v_shift_bottom - acc_shift;
            if is_vertical { t - 1.0 * px_per_point } else { t }
        }
    };
    // A printed cell of one font on Excel for Windows (GitHub issue #305, T20): the lines are placed by the font's GDI metrics on the printer (`printed_line_parts`), from the
    // cell's edges and the grid line's half (4 printer pixels) on each side: aligned to the top the first baseline is the line's `above` under the top, aligned to the bottom the last is
    // `below` over the bottom, centred the block of the lines (`line` high for the last) is in the middle, and spread (justified, distributed) the lines go from the first of the top to the
    // last of the bottom, no closer than the pitch.
    // A cell whose furigana shows (GitHub issue #189, Excel 365's PDFs of ＭＳ 明朝, ＭＳ Ｐゴシック, メイリオ and 游ゴシック at 9, 11 and 16 pt with the reading at 5, 6 and 9 pt): aligned
    // to the bottom its text is where it is without the reading (0.00 pt in 10 of 12, −0.48 and −0.24 pt at 16 pt); aligned to the top it is the reading's room
    // (`printed_phonetic_line_px`) lower, and aligned to the middle the room and the line are centred together; the reading's baseline is the text's `above` over the text's (all 12 to
    // the pixel). Spread, the reading is not placed here.
    let ruby_room: Option<f32> = if ruby_height == 0.0 || vertical == CellVerticalAlign::Bottom {
        Some(0.0)
    } else if matches!(vertical, CellVerticalAlign::Top | CellVerticalAlign::Center) {
        cell.phonetic.as_ref().and_then(|p| {
            let face = p.font.as_deref().or(style.font.as_deref())?;
            let pt = p.size_pt.unwrap_or(style.font_size as f32 / 200.0);
            ibis_formats::font_digit::printed_phonetic_line_px(face, f64::from(pt)).map(|px| px as f32)
        })
    } else {
        None
    };
    let printed_parts = (cell.printed && cell.scaled.is_none() && !is_vertical && style.rotation == 0 && style.vert_align == VerticalPosition::Baseline && ruby_room.is_some() && !style.shrink && acc_shift == 0.0 && stacked_scaled.is_none() && line_ratios.iter().all(|r| *r == 1.0))
        .then(|| style.font.as_deref().filter(|_| style.font_size > 0).and_then(|f| ibis_formats::font_digit::printed_line_parts(f, f64::from(style.font_size) / 100.0, style.bold, None)))
        .flatten();
    // The reading's baseline over the text's, where the printer's placement is used (`None`: the font's `rise`).
    let mut printed_rise: Option<f32> = None;
    let first_top = match printed_parts {
        Some((above, line_px, below, own_below)) => {
            let u = 72.0 / 600.0 * px_per_point * k;
            let half_grid = (ibis_formats::font_digit::GRID_LINE_PX / 2) as f32;
            let n = lines.len();
            let room = ruby_room.unwrap_or(0.0);
            if ruby_height != 0.0 {
                printed_rise = Some(above as f32 * u);
            }
            let top_baseline = top + (half_grid + room + above as f32) * u;
            let bottom_baseline = bottom - (half_grid + cell.row_below.unwrap_or(below) as f32) * u;
            let spread = matches!(vertical, CellVerticalAlign::Justify | CellVerticalAlign::Distributed) && n > 1;
            if spread {
                let last = bottom - (half_grid + own_below as f32) * u;
                let step = unspread_pitch.max((last - top_baseline) / (n - 1) as f32);
                for (i, o) in line_offsets.iter_mut().enumerate() {
                    *o = i as f32 * step;
                }
            }
            let span = line_offsets.last().copied().unwrap_or(0.0);
            let baseline = match vertical {
                _ if spread => top_baseline,
                CellVerticalAlign::Top | CellVerticalAlign::Justify => top_baseline,
                CellVerticalAlign::Bottom => bottom_baseline - span,
                CellVerticalAlign::Center | CellVerticalAlign::Distributed => top + (bottom - top - span - (line_px as f32 + room) * u) / 2.0 + (room + above as f32) * u,
            };
            baseline - ascent * text_size
        }
        None => first_top,
    };
    // Text wider than its cell runs on over empty cells (never when wrapped,
    // or for numbers, which show `#` instead).
    let widest = widths.iter().cloned().fold(0.0, f32::max);
    let overflows = !wrap_text && !is_vertical && style.rotation == 0 && align != CellAlign::Fill && kind != CellKind::Number && widest > room;
    let (clip_left, clip_right) = if overflows {
        cell.spans[match align {
            CellAlign::Right => 0,
            CellAlign::Center | CellAlign::CenterAcross => 1,
            _ => 2,
        }]
    } else {
        (left, right)
    };
    let color = hsla(opaque(style.color));

    if style.rotation >= 1 && style.rotation <= 180 {
        let total_width = widths[0];
        let size_pt = text_size / px_per_point;
        let printer_px_pt = 72.0 / 600.0;
        // Excel for Windows lays a turned line out in a box whose thickness is the printer's standard row (`standard_row_px` at 600 dpi) and whose line height is
        // GDI's `tmAscent + tmDescent` (`printed_row_metrics_px`, from GDI or the typeface's tables). Where a typeface has neither (synthetic test fonts), compute the
        // same `standard_row_px_from_metrics` from the cached em metrics.
        let (a, d, extra) = if let Some((a_px, d_px, row_px)) = style
            .font
            .as_deref()
            .filter(|_| size_pt > 0.0)
            .and_then(|name| ibis_formats::font_digit::printed_row_metrics_px(name, f64::from(size_pt), style.bold))
        {
            let a_pt = a_px as f32 * printer_px_pt;
            let d_pt = d_px as f32 * printer_px_pt;
            let extra_pt = (row_px - a_px - d_px).max(0) as f32 * printer_px_pt;
            (a_pt * px_per_point, d_pt * px_per_point, extra_pt * px_per_point)
        } else {
            let ppem = (f64::from(size_pt) * 600.0 / 72.0).round() as i32;
            let a_px = (f64::from(ascent) * f64::from(ppem)).round() as i32;
            let d_px = (f64::from(descent) * f64::from(ppem)).round() as i32;
            let el_px = (f64::from(cell.font.leading) * f64::from(ppem)).round() as i32;
            let row_px = ibis_formats::font_digit::standard_row_px_from_metrics(a_px, d_px, el_px, ppem, false, true);
            let a = ascent * text_size;
            let d = descent * text_size;
            let extra = (row_px as f32 * printer_px_pt * px_per_point - (a + d)).max(0.0);
            (a, d, extra)
        };
        let w = total_width;

        let angle_degrees = if style.rotation <= 90 {
            -(style.rotation as f32)
        } else {
            (style.rotation - 90) as f32
        };
        let angle = angle_degrees.to_radians();
        let (sin, cos) = angle.sin_cos();

        // The box's left and right for a line of `length` from the same start, by its corners.
        let extent_x = |length: f32| {
            let xs = [a * sin, length * cos + a * sin, length * cos - d * sin, -d * sin];
            (xs.iter().copied().fold(f32::INFINITY, f32::min), xs.iter().copied().fold(f32::NEG_INFINITY, f32::max))
        };

        // The turned box is thicker than `tmAscent + tmDescent` by `extra = standard_row_px - (tmAscent + tmDescent)` on the side away from the text's top
        // (`min_by` by `cos(turn)` and `max_bx` by `sin(turn)`, where `turn` is the angle in 1..=90, counted from 90 for 91..=180; GitHub issue #189, Excel 365's
        // PDFs of Arial, Calibri, Meiryo, ＭＳ 明朝 and 游ゴシック across 15 to 180 degrees).
        let turn = (if style.rotation <= 90 { style.rotation } else { style.rotation - 90 } as f32).to_radians();
        // The box's top and bottom for a line of `length` from the same start: the corners' heights, the top raised by `extra`.
        let extent_y = |length: f32| {
            let ys = [-a * cos, length * sin - a * cos, length * sin + d * cos, d * cos];
            (ys.iter().copied().fold(f32::INFINITY, f32::min) - extra * turn.cos(), ys.iter().copied().fold(f32::NEG_INFINITY, f32::max))
        };
        let (min_bx, mut max_bx) = extent_x(w);
        let (min_by, max_by) = extent_y(w);
        max_bx += extra * turn.sin();
        // The cell's side padding is the same digit-based padding as a 0-degree printed cell (`printed_text_start_pt` / `printed_text_room_padding_pt`):
        // `ceil(digit / 4) + GRID_LINE_PX` printer pixels from the left grid line (`pl`), and `ceil(digit / 4) - 2` from the right (`pr`, so `pl + pr = 2 * ceil(digit / 4) + 6`;
        // GitHub issue #189, Excel 365 EMF E_EMF2(a) of 6 typefaces x 3 sizes at 90 and 180 degrees, 18 of 18 to the pixel).
        let digit_px = style
            .font
            .as_deref()
            .filter(|_| size_pt > 0.0)
            .and_then(|name| ibis_formats::font_digit::max_digit_px(name, f64::from(size_pt), 600.0))
            .unwrap_or_else(|| (f64::from(size_pt) * 600.0 / 72.0 * 0.5).round().max(1.0) as u32);
        let dig_pad_px = (f64::from(digit_px) / 4.0).ceil() as f32;
        let grid_px = ibis_formats::font_digit::GRID_LINE_PX as f32;
        let pl = (dig_pad_px + grid_px) * printer_px_pt;
        let pr = (dig_pad_px - 2.0) * printer_px_pt;
        let pad_left = pl * px_per_point;
        let pad_right = pr * px_per_point;

        // Along a line turned 90 degrees (Excel for Windows): its box is `pl` from the grid line at the top and `pl` less 1.8 pt from the one at the bottom, the grid lines being
        // 0.48 pt above the printed lines' centres, where this cell's edges are.
        let win_turned_90 = ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows;
        let (room_top, room_bottom) = if win_turned_90 {
            // Excel's printer EMF (GitHub issue #189, 42 cells of Arial and ＭＳ 明朝 at 11, 20 and 36 pt, 5 to 90 degrees): the room from the cell's clip to the turned line's box is
            // the pad `pl` less the grid line's 8 printer pixels, by the sine of the angle, and the grid line.
            let grid_pt = grid_px * printer_px_pt;
            let lost = (pl - grid_pt) * (1.0 - turn.sin().abs());
            ((pl - WIN_GRID_ABOVE_LINE_CENTRE_PT - lost) * px_per_point, (pl - ROTATED_90_BOTTOM_LESS_PT + WIN_GRID_ABOVE_LINE_CENTRE_PT - lost) * px_per_point)
        } else {
            (pad * 0.5 + v_shift_top, pad * 0.5 + v_shift_bottom + acc_shift)
        };
        // A turned line longer than the room between the paddings is aligned by the part of it that fits: the most characters from its start whose length,
        // projected on the cell's height (`length * |sin|`), is no more than the room; the rest runs on past the cell's edge, where the clip cuts it. Upward
        // (1 to 90 degrees) that moves a top-aligned or centred line up by the characters left out, downward (91 to 180) a bottom-aligned or centred one down,
        // and a line aligned at its start does not move (GitHub #498: Excel 365's PDFs of 游ゴシック 14 and 20 pt, ＭＳ 明朝 and Arial 20 pt, of 3 and 4 characters,
        // at 30, 45, 60, 75, 120 and 150 degrees, in rows of 30 to 90 pt: each step of the top-aligned line is one character's advance along the line, and
        // happens at the row where one more character's length no longer fits; `test/fixtures/office-truth/498-rotated-short-row`).
        // In a row whose height was made for the text (`row_fits`) all of it counts.
        let room_along = (bottom - top - room_top - room_bottom).max(0.0);
        let fitting = |text: &str, whole: f32| if !cell.row_fits && whole * sin.abs() > room_along {
            text.char_indices()
                .map(|(at, _)| at)
                .skip(1)
                .chain(std::iter::once(text.len()))
                .map(|end| width(&text[..end], k))
                .take_while(|w| w * sin.abs() <= room_along)
                .last()
                .unwrap_or(0.0)
        } else {
            whole
        };
        let fitted = fitting(&lines[0], total_width);
        let middle_by = (min_by + max_by) / 2.0;
        let (min_by, max_by) = if fitted < total_width { extent_y(fitted) } else { (min_by, max_by) };
        let baseline_y0 = match vertical {
            CellVerticalAlign::Top | CellVerticalAlign::Justify => top + room_top - min_by,
            CellVerticalAlign::Center | CellVerticalAlign::Distributed => {
                (top + bottom - (min_by + max_by)) / 2.0 + if win_turned_90 { (room_top - room_bottom) / 2.0 } else { v_shift_center }
            }
            CellVerticalAlign::Bottom => bottom - room_bottom - max_by,
        };

        // The room across a turned line is counted from the grid line, which is `WIN_GRID_ABOVE_LINE_CENTRE_PT` before the centre of the printed cell line at the left and right edges as it
        // is above it at the top and bottom (Excel 365's PDFs of ＭＳ 明朝 and Meiryo at 10.5 and 14 pt turned 15 to 180 degrees, 96 cells: the text sat 0.45 pt further right than Excel's at
        // every angle and alignment, `tasks/doc/requests/2026-12-02-189-rotated-x-result.md`). Printed cells only: the screen's lines are pixels of 96 dpi.
        let grid_x = if win_turned_90 && cell.printed { -WIN_GRID_ABOVE_LINE_CENTRE_PT * px_per_point } else { 0.0 };
        let (grid_left, grid_right) = (left + grid_x, right + grid_x);
        // Excel draws a turned cell that has a line on an edge as a parallelogram: its bottom edge stays and its top edge moves over by `height * cot(turn)`, the way the
        // text leans, so its sides run along the text. The text is aligned across in that parallelogram: its band takes `thickness / sin(turn)` of the width at any
        // height, and stands over by its middle's height above the room at the bottom times `cot(turn)`; aligned higher in the cell it moves along itself. A cell without
        // a line, filled or not, is not slanted (GitHub #498: Excel 365's PDFs of 游ゴシック and ＭＳ 明朝 20 pt, 15 to 75 degrees up and 30 and 60 down, three
        // alignments each way, rows of 54 to 130 pt, and of each border alone, a fill alone and a neighbour's border; `test/fixtures/office-truth/498-rotated-short-row`).
        let slanted = cell.lined && style.rotation % 90 != 0;
        let box_x = (min_bx, max_bx);
        let (min_bx, max_bx) = if slanted {
            let half = (a + d + extra) / (2.0 * sin.abs());
            let height = bottom - room_bottom - (baseline_y0 + middle_by);
            let middle = (min_bx + max_bx) / 2.0 + height * cos / sin;
            (middle - half, middle + half)
        } else if fitted < total_width {
            // Aligned across by the part that fits too: the same PDF's 45 degree texts of 8 characters in rows of 30 pt, and those of 10 at 60, 75, 105 and 120 degrees.
            let (from, to) = extent_x(fitted);
            (from, to + extra * turn.sin())
        } else {
            (min_bx, max_bx)
        };
        let baseline_x0 = match style.align {
            CellAlign::Center | CellAlign::CenterAcross | CellAlign::Distributed => (grid_left + pad_left + grid_right - pad_right - (min_bx + max_bx)) / 2.0,
            CellAlign::Right => {
                grid_right - pad_right - indent - max_bx
            }
            CellAlign::General => {
                // "Standard" is "right" from 90 to 135 degrees and "left" under 60 and at 180, with the same position as the one it is called
                // (Excel for Windows, 972 cells: the origin's x differs by 0.12 pt at most from the aligned one's).
                if kind == CellKind::Number || (style.rotation >= 90 && style.rotation < 180) {
                    grid_right - pad_right - indent - max_bx
                } else {
                    grid_left + pad_left + indent - min_bx
                }
            }
            CellAlign::Fill => {
                grid_left + pad_left - min_bx
            }
            _ => {
                grid_left + pad_left + indent - min_bx
            }
        };
        // The columns a turned text adds to the print (`measure_printed_text_regions`), as its alignment lets a text run on: a text aligned right adds none on its right (nor a
        // General one turned downward, which is), a General number adds what one aligned left would with all its digits (not those shown in the column), and only the part of the line that fits its row counts. Turned a right angle,
        // it adds none. That of a slanted cell is where it is drawn. (Excel 365's pages of 759 sheets of one text, `test/fixtures/office-truth/498-rotated-short-row/turned-pages.tsv`: 15 angles,
        // 5 alignments, 11 and 36 pt, 1, 3 and 8 characters, rows of 60 and 150 pt, with lines, fills and neighbours. The padding on its right counts: a 36 pt M at 5 degrees, 33 pt wide in a column of 40, adds one.)
        let reach = if slanted {
            (baseline_x0 + box_x.0, baseline_x0 + box_x.1)
        } else {
            let runs_right = match style.align {
                CellAlign::Right => false,
                CellAlign::General => style.rotation < 90,
                _ => true,
            } && style.rotation % 90 != 0;
            let to = match style.align {
                CellAlign::General if kind == CellKind::Number => {
                    let (from, to) = extent_x(fitting(&cell.text, width(&cell.text, k)));
                    grid_left + pad_left + indent + to + extra * turn.sin() - from
                }
                CellAlign::General => grid_left + pad_left + indent + max_bx - min_bx,
                _ => baseline_x0 + max_bx,
            } + pad_right;
            (baseline_x0 + min_bx, if runs_right { to } else { to.min(right) })
        };

        // Excel for Windows lays a turned line's box out with the unturned font's metrics and draws it from the box's top (`TA_TOP` reference point `(baseline_x0 + a * sin, baseline_y0 - a * cos)`),
        // where GDI puts the baseline the turned font's ascent below (`turned_ascent_px`), not the unturned one's. In Excel's PDF output (600 dpi, GitHub issue #189, verified across all 1,008 cells
        // of angles/faces/yu and A8 G2/G4), the horizontal component from `TA_TOP` to the baseline is truncated toward zero in integer printer pixels: `(-ta_px * sin).trunc()`
        // (`+floor(ta_px * |sin|)` for 1..=89 deg, `-floor(ta_px * sin)` for 91..=179 deg, exact at 90/180 deg).
        let (baseline_x0, baseline_y0) = if win_turned_90 {
            match turned_ascent_px(&cell.font, size_pt, style.rotation % 90 == 0) {
                Some(ta_px) => {
                    let unit = printer_px_pt * px_per_point;
                    let dx = if cell.printed { (-ta_px * sin).trunc() * unit } else { -ta_px * unit * sin };
                    let dy = ta_px * unit * cos;
                    (baseline_x0 + a * sin + dx, baseline_y0 - a * cos + dy)
                }
                None => (baseline_x0, baseline_y0),
            }
        } else {
            (baseline_x0, baseline_y0)
        };
        // A turned text passes the sides of its column, over whatever is beside it: Excel cuts it at the row and at its own box with the side padding only
        // (its PDF of `498-rotated-short-row/slanted-lines.xlsx`, sheet unlined: 30, 45, 90, 135 and 180 degrees between filled cells).
        let clip = (baseline_x0 + box_x.0 - pad_left, top, box_x.1 - box_x.0 + pad_left + pad_right, bottom - top);
        let pieces = pieces_as_seen(segments(&lines[0], k), false);
        out.push(TextItem {
            advances: cell.font.advances,
            pieces,
            // Measured upright (`total_width`, which places the line), drawn turned (`turned_font`): Excel for Windows aligns a turned line by its extent in the cell's font and
            // draws it in the font turned, whose advances GDI does not hint and projects onto integer printer pixels (`oblique_step_px`).
            font: turned_font(&font, style.rotation),
            plain: turned_font(&plain_font, style.rotation),
            color,
            align,
            left: baseline_x0,
            right: baseline_x0 + total_width,
            baseline: baseline_y0,
            underline: style.underline,
            strike: style.strike,
            clip,
            cell: (left, right),
            reach: Some(reach),
            font_size: base,
            rotation: style.rotation,
            stacked_rotate: false,
            printed: cell.printed,
            checkbox: None,
        });
        return;
    }

    let align = if is_vertical && style.align == CellAlign::General { CellAlign::Center } else { align };
    if is_vertical && wrap_text && lines.len() > 1 {
        // Excel for Windows' print: a column holds `floor((height - em) / pitch)` characters (a merged cell of 8 to 15 rows of 12.75 pt printed at 0.66, Meiryo UI 8 pt: 7, 8, 9, 10, 11, 12, 13
        // characters; 游ゴシック 11 pt in 11 and 12 rows: 7: 14 cells in all), where the first count here added one more; and the columns of a cell are a pitch apart (8.04 pt where the em is
        // 5.28: Excel 365's PDFs, `scripts/corpus/k325_merged_cases.py`); else as before.
        let max_per_col = if cell.printed {
            // A single cell holds `floor(height / pitch)` (Excel 365's PDFs, a custom row of 40 to 150 pt printed at 100, 80, 66, 50 and 40 percent, Meiryo UI 10 pt, MS Gothic and 游ゴシック 11 pt:
            // the count follows the printed height over the pitch at each of them), a merged cell the `(height - em) / pitch` above.
            // (Top aligned, the stack's 2 pixels may run past the bottom; centred and bottom aligned they need the room: `printed_stacked_capacity`.)
            let block_extra = if matches!(vertical, CellVerticalAlign::Top | CellVerticalAlign::Justify) { 0.0 } else { 2.0 * pixel_pt * px_per_point * k };
            printed_stacked_capacity(bottom - top, base * k, pitch, cell.merged, block_extra)
        } else {
            (((bottom - top - base * k) / pitch.max(1.0)).floor().max(0.0) as usize + 1).max(1)
        };
        // A line break of the text starts a new column (the next to the left, as vertical writing goes), as Excel for Windows lays it out (the user's organisation chart: "コンシューマープロダクト部" and
        // "部長 井亦" are two columns of one cell); a column longer than the cell holds is wrapped into columns as before.
        let segment_lengths: Vec<usize> = text.split('\n').map(|part| part.chars().filter(|c| *c != '\r').count()).filter(|n| *n > 0).collect();
        if lines.len() > max_per_col || segment_lengths.len() > 1 {
            let mut cols: Vec<&[String]> = Vec::new();
            let mut from = 0;
            for length in &segment_lengths {
                let end = (from + length).min(lines.len());
                cols.extend(stacked_chunks(&lines[from..end], max_per_col));
                from = end;
            }
            // A cell too low for one character (centred or bottom aligned, printed): Excel leaves the first column empty and does not draw its character; the rest take a column each
            // (Excel 365's PDFs of 6 characters in rows of 9 to 99 pt, `printed_stacked_capacity`: the first column's place is kept, the second character in the second column's place).
            let dropped = usize::from(max_per_col == 0 && !cols.is_empty());
            if dropped == 1 {
                cols[0] = &cols[0][..0];
            }
            let num_cols = cols.len();
            // The characters of a rich text have their own sizes (the user's chart: a name of 7 pt next to one of 8 pt): a column is as big as its biggest character, and each column has its own
            // pitch (the standard row of the font at its em) and, between two columns, the mean of their steps (Excel 365's PDFs of columns of 7 and 8 pt, `k325_merged_cases.py --rich`: columns
            // of one size are a step apart, 39 px at 7 pt, 46 px at 8 pt; a 7 beside an 8 are 45.5 px between their centres, an 8 beside a 7 42.5: `tasks/doc/handoff-pptx.md`).
            let char_pt: Vec<f32> = match cell.runs.as_ref().filter(|r| r.iter().map(|x| x.text.as_str()).collect::<String>() == cell.text) {
                Some(runs) => runs.iter().flat_map(|r| r.text.chars().filter(|c| !matches!(c, '\n' | '\r')).map(|_| r.size.unwrap_or(style.font_size) as f32 / 100.0).collect::<Vec<_>>()).collect(),
                None => Vec::new(),
            };
            let style_pt = style.font_size as f32 / 100.0;
            let mut from = dropped;
            let columns: Vec<(&[String], f32, f32, f32)> = cols
                .iter()
                .map(|col| {
                    let pt = char_pt.get(from..from + col.len()).map_or(style_pt, |s| s.iter().copied().fold(0.0f32, f32::max)).max(1.0);
                    from += col.len();
                    // (the em and the pitch of the column, in pixels, and its step)
                    let (em, row) = if (pt - style_pt).abs() < 1e-3 {
                        (base * k, pitch)
                    } else if let (Some((scale, _)), Some(font)) = (cell.scaled, style.font.as_deref()) {
                        match scaled_stacked_metrics(font, pt, scale, style.bold) {
                            Some((em, row)) => (em * px_per_point * k, row * px_per_point * k),
                            None => (base * k * pt / style_pt, pitch * pt / style_pt),
                        }
                    } else {
                        let own = style.font.as_deref().and_then(|font| ibis_formats::font_digit::standard_row_px_bold(font, f64::from(pt) * f64::from(device), dpi, style.bold));
                        (pt * px_per_point * k, own.map_or(pitch * pt / style_pt, |px| if cell.printed { px as f32 * pixel_pt * px_per_point * k } else { screen_row(px) * k }))
                    };
                    let step = if cell.printed { row } else { (em * 1.2).min(((right - left - pad) / num_cols as f32).max(em * 0.5)) };
                    (*col, em, row, step)
                })
                .collect();
            let mut offsets = vec![0.0f32; num_cols]; // limit-ok: one entry for a column of this cell, and a column holds at least one character of the cell text already in memory (never more entries than characters)
            for i in 1..num_cols {
                offsets[i] = offsets[i - 1] + (columns[i - 1].3 + columns[i].3) / 2.0;
            }
            let total = offsets.last().copied().unwrap_or(0.0);
            for (col_idx, &(col, em, row, _)) in columns.iter().enumerate() {
                let r = if base * k > 0.0 { em / (base * k) } else { 1.0 };
                let (line, text_size) = (line * r, text_size * r);
                let col_block = (col.len().saturating_sub(1)) as f32 * row + line;
                let col_first_top = match vertical {
                    CellVerticalAlign::Top | CellVerticalAlign::Justify => min_top,
                    CellVerticalAlign::Center | CellVerticalAlign::Distributed => {
                        top + (bottom - top - col_block) / 2.0 + v_shift_center
                    }
                    CellVerticalAlign::Bottom => {
                        bottom - pad * 0.5 - col_block - v_shift_bottom - acc_shift - 1.0 * px_per_point
                    }
                };
                // Each column is a box as wide as its row with the character centred in it, the boxes set in from the cell's side by the printed text's start on either side
                // (`stacked_side_pads`; H13).
                let (pad_l, pad_r) = stacked_side_pads(cell.printed, style.font.as_deref(), style.font_size, px_per_point);
                let half_box = |c: &(&[String], f32, f32, f32)| if cell.printed { c.2.max(c.1) * 0.5 } else { c.1 * 0.5 };
                let col_center_x = match align {
                    CellAlign::Right => right - pad_r - indent - half_box(&columns[0]) - offsets[col_idx],
                    CellAlign::Left => left + pad_l + indent + half_box(&columns[num_cols - 1]) + (total - offsets[col_idx]),
                    _ => (left + right + total) / 2.0 - offsets[col_idx],
                };
                let (l, rt) = (col_center_x - em, col_center_x + em);
                // Printed (unscaled), each column is placed as a single stacked column is (`stacked_first_baseline` below: the printer's row parts of the column's font and size): every column
                // on its own, a shorter one at the same bottom (top, middle) as a longer one (H13 follow-up: Excel 365's PDFs of columns of 1 to 3 characters, top, centred and bottom, ＭＳ ゴシック,
                // メイリオ and 游ゴシック at 11 and 20 pt, `tasks/doc/requests/2026-12-05-h13-stacked-column-position.md`).
                // (A column of the cell's own size takes the size as the single column does; a rich text's column of another size, its own.)
                let col_pt = if (em - base * k).abs() < 1e-3 { style.font_size as f32 / 100.0 } else { em / (px_per_point * k).max(1e-6) };
                let printed_first = (cell.printed && k == 1.0)
                    .then(|| style.font.as_deref().and_then(|font| ibis_formats::font_digit::standard_row_parts(font, f64::from(col_pt))))
                    .flatten()
                    .map(|(_, above, below)| {
                        let (above, below) = (above as f32 * 72.0 / 600.0 * px_per_point, below as f32 * 72.0 / 600.0 * px_per_point);
                        let spans = col.len().saturating_sub(1) as f32 * row;
                        match vertical {
                            CellVerticalAlign::Top | CellVerticalAlign::Justify => top + above,
                            CellVerticalAlign::Bottom => bottom - below - spans,
                            CellVerticalAlign::Center | CellVerticalAlign::Distributed => top + (bottom - top - (spans + above + below)) / 2.0 + above,
                        }
                    });
                for (j, ch_text) in col.iter().enumerate() {
                    let mut baseline = match printed_first {
                        Some(first) => first + j as f32 * row,
                        None => col_first_top + j as f32 * row + (line - (ascent + descent) * text_size) / 2.0 + ascent * text_size,
                    };
                    if style.vert_align == VerticalPosition::Superscript {
                        baseline -= em * 0.58;
                    } else if style.vert_align == VerticalPosition::Subscript {
                        baseline += em * 0.18;
                    }
                    let (ch_font, ch_plain, stacked_rotate) = stacked_char_style(ch_text, &mut stacked_vert_fonts);
                    out.push(TextItem {
            advances: cell.font.advances,
                        pieces: segments(ch_text, k * r),
                        font: ch_font,
                        plain: ch_plain,
                        color,
                        align: CellAlign::Center,
                        left: l,
                        right: rt,
                        baseline,
                        underline: style.underline,
                        strike: style.strike,
                        clip: {
                            // Excel's print draws every column of a stacked text, also where the columns pass the cell's sides (a narrow cell of a long text; the user's organisation chart): the clip
                            // of a printed column takes in the column itself (Excel 365's PDFs of a 45 pt high, 14 wide cell: the last column is drawn whole).
                            let (cl, cr) = if cell.printed { (clip_left.min(col_center_x - em * 0.5), clip_right.max(col_center_x + em * 0.5)) } else { (clip_left, clip_right) };
                            (cl, top, cr - cl, bottom - top)
                        },
                        cell: (left, right),
                        reach: None,
                        font_size: em / k.max(1e-6),
                        rotation: style.rotation,
                        stacked_rotate,
                        printed: cell.printed,
                        checkbox: None,
                    });
                }
            }
            return;
        }
    }
    // Where a printed stack of characters (255 degrees) puts its first baseline (GitHub issue #189, Excel 365's PDFs, 4 fonts, 1 to 6 characters, top, centred and bottom aligned): `above` under the
    // cell's top, `below` over its bottom for the last, or centred as the block of `(n - 1)` pitches and the two (`standard_row_parts_from_metrics`).
    let stacked_first_baseline = if is_vertical && cell.printed && k == 1.0 {
        style.font.as_deref().filter(|_| style.font_size > 0).and_then(|font| ibis_formats::font_digit::standard_row_parts(font, f64::from(style.font_size) / 100.0)).map(|(_, above, below)| {
            let (above, below) = (above as f32 * 72.0 / 600.0 * px_per_point, below as f32 * 72.0 / 600.0 * px_per_point);
            let spans = (lines.len().max(1) - 1) as f32 * pitch;
            match vertical {
                CellVerticalAlign::Top | CellVerticalAlign::Justify => top + above,
                CellVerticalAlign::Bottom => bottom - below - spans,
                CellVerticalAlign::Center | CellVerticalAlign::Distributed => top + (bottom - top - (spans + above + below)) / 2.0 + above,
            }
        })
    } else {
        None
    };
    let line_count = lines.len();
    for (i, text) in lines.into_iter().enumerate() {
        // Justified text is spread as distributed text is, but on the
        // lines that do not end a paragraph (Excel's PDF of xlsx-XALN).
        let align = match align {
            CellAlign::Justify if !ends.get(i).copied().unwrap_or(true) => CellAlign::Distributed,
            // (Its last line is where General puts the text: at the right when the text starts right to left, in Excel 365's PDF too.)
            CellAlign::Justify if text_from_right => CellAlign::Right,
            CellAlign::Justify => CellAlign::Left,
            a => a,
        };
        let r_i = line_ratios.get(i).copied().unwrap_or(1.0);
        let y_off = line_offsets.get(i).copied().unwrap_or(i as f32 * pitch);
        let mut baseline = if style.shrink && vertical == CellVerticalAlign::Bottom {
            first_top + y_off + ascent * orig_text_size * r_i
        } else {
            first_top + y_off + (line - (ascent + descent) * text_size) * r_i / 2.0 + ascent * text_size * r_i
        };
        if let Some(first) = stacked_first_baseline {
            baseline = first + y_off;
        }
        if style.vert_align == VerticalPosition::Superscript {
            baseline -= base * 0.58;
        } else if style.vert_align == VerticalPosition::Subscript {
            baseline += base * 0.18;
        }
        // Excel prints a line's baseline on a whole point from the sheet's
        // top, the next one down (its PDFs of xlsx-XALN: top, centred and
        // bottom lines in 48 pt rows at 13, 28 and 43 pt where these are
        // 12.73, 27.75 and 42.78).
        // (A cell placed by the printer's metrics, `printed_parts`, is where they put it.)
        if printed_parts.is_none() && !is_vertical && (line_count == 1 || ibis_formats::EXCEL_METRICS != ibis_formats::ExcelMetrics::Windows || matches!(vertical, CellVerticalAlign::Justify | CellVerticalAlign::Distributed)) {
            baseline = (baseline / px_per_point - 1e-3).ceil() * px_per_point;
        }
        // (Fitted to Excel's PDFs of xlsx-XBASE and XFNT; the cause not
        // confirmed.) A single line on Excel's measures (its PDF of xlsx-XBASE): bottom-
        // aligned on the row's shared baseline, a superscript 4 pt above
        // it (5 in an MS font) and a subscript 3 pt below (2); centred with
        // its baseline 3.5 pt (at 11 pt) below the middle, on the next whole
        // point; top-aligned in an MS font at its size below the top.
        if printed_parts.is_none() && !is_vertical && style.rotation == 0 && line_count == 1 {
            let size = style.font_size as f32 / 100.0;
            let ms = ms_font(style.font.as_deref());
            if let (CellVerticalAlign::Bottom, Some(gap)) = (vertical, cell.row_gap) {
                // A superscript above the row's baseline: `floor(0.43 · size)`
                // (half the size in an MS font or a cell left at the default:
                // 7 pt at 14, XFNT-00023); a subscript below it: in a cell
                // naming its alignment, `ceil(0.3 · size)` above the cell's
                // bottom (in an MS font `floor(0.18 · size + 0.45)` below the
                // baseline), else 2 pt below the baseline (XSUP, XFNT).
                let row_pt = (bottom - top) / px_per_point;
                let gap = if row_pt - gap < size + 2.0 {
                    let desc = if ms { 0.1406 } else { cell.font.descent };
                    desc * size + 0.4
                } else {
                    gap
                };
                let set = style.vertical_set;
                let shift = match style.vert_align {
                    VerticalPosition::Superscript if ms || !set => -(0.5 * size + 1e-3).floor(),
                    VerticalPosition::Superscript => -(0.43 * size + 1e-3).floor(),
                    VerticalPosition::Subscript if set && !ms => gap - (0.3 * size - 1e-3).ceil(),
                    VerticalPosition::Subscript if set => (0.18 * size + 0.45).floor(),
                    VerticalPosition::Subscript => 2.0,
                    _ => 0.0,
                };
                baseline = bottom - (gap - shift) * px_per_point;
            } else if vertical == CellVerticalAlign::Center && style.vert_align == VerticalPosition::Baseline {
                let offset = (size * 0.5 - CELL_PADDING_PT).max(size * 0.25);
                baseline = (((top + bottom) / 2.0 / px_per_point) + offset - 1e-3).ceil() * px_per_point;
            } else if vertical == CellVerticalAlign::Top && ms && style.vert_align == VerticalPosition::Baseline {
                baseline = (top / px_per_point + size - 1e-3).ceil() * px_per_point;
            }
        }
        let pieces: Vec<Piece> = if align == CellAlign::Distributed {
            // One piece a word with the spaces after it, and one a wide
            // (Japanese) character: Excel spreads the room between them
            // (room keeps its own piece).
            segments(&text, k)
                .into_iter()
                .flat_map(|p| {
                    if p.advance.is_some() {
                        return vec![p];
                    }
                    let wide = |c: char| c as u32 >= 0x2E80;
                    let mut units: Vec<String> = Vec::new();
                    let mut prev: Option<char> = None;
                    for c in p.text.chars() {
                        let starts = c != ' ' && prev.is_none_or(|q| q == ' ' || wide(q) || wide(c));
                        match units.last_mut() {
                            Some(u) if !starts => u.push(c),
                            _ => units.push(c.to_string()),
                        }
                        prev = Some(c);
                    }
                    let mut place = p.place;
                    units
                        .into_iter()
                        .map(|text| {
                            let unit = Piece { place, text, ..p.clone() };
                            place += unit.text.len();
                            unit
                        })
                        .collect()
                })
                .collect()
        } else if let Some(runs) = rich
            .filter(|r| (!wrap_text && line_count == 1 && r.iter().map(|x| x.text.as_str()).collect::<String>() == text) || line_places.is_some())
            .map(|r| match line_places.as_ref().and_then(|p| p.get(i)) {
                Some(&(start, len)) => std::borrow::Cow::Owned(runs_between(r.as_slice(), start, start + len)),
                None => std::borrow::Cow::Borrowed(r.as_slice()),
            })
        {
            // Parts in their own fonts: bold, italic, size, colour, strike and underline.
            // (Excel puts the parts one after another from the left, whatever their direction, and orders the text within each: its PDFs of 7 texts x 3 directions, wrapped and not.)
            let mut out: Vec<Piece> = Vec::new();
            let mut place = 0;
            // A cluster across runs (a base and the selector or mark in a run of its own) is in the first character's run (K0121 R7).
            let mut run_texts: Vec<String> = runs.iter().map(|r| r.text.clone()).collect();
            crate::render::rich_text::move_cluster_tails(&mut run_texts);
            for (run, run_text) in runs.iter().zip(&run_texts) {
                let (bold, italic) = (run.bold.unwrap_or(style.bold), run.italic.unwrap_or(style.italic));
                // The part's own typeface (`<rFont>`), or the cell's.
                let found = run.font.as_ref().and_then(|name| cell.font.runs.iter().find(|(n, _, _)| n == name));
                let mut f = found.map_or_else(|| font.clone(), |(_, f, _)| f.clone());
                let advances = found.map_or(cell.font.advances, |(_, _, a)| *a);
                f.weight = if bold { FontWeight::BOLD } else { FontWeight::NORMAL };
                f.style = if italic { FontStyle::Italic } else { FontStyle::Normal };
                let paint = Rc::new(RunPaint { font: f, advances, color: run.color.map(|c| hsla(opaque(c))), strike: run.strike.unwrap_or(style.strike), underline: run.underline.unwrap_or(style.underline) });
                let ratio = run.size.map_or(1.0, |s| s as f32 / style.font_size.max(1) as f32);
                let cut = segments(run_text, k * ratio);
                let length: usize = cut.iter().map(|p| p.text.len()).sum();
                for mut p in pieces_as_seen(cut, false) {
                    p.plain = false;
                    // A box drawing character's typeface (`BoxFallbacks`) is for the cell's typeface, which lacks it: a part in its own typeface draws it in that one.
                    p.run = Some(match p.run.take().filter(|_| found.is_none()) {
                        Some(boxed) => {
                            let mut f = boxed.font.clone();
                            (f.weight, f.style) = (paint.font.weight, paint.font.style);
                            Rc::new(RunPaint { font: f, advances: None, color: paint.color, strike: paint.strike, underline: paint.underline })
                        }
                        None => paint.clone(),
                    });
                    p.place += place;
                    out.push(p);
                }
                place += length;
            }
            out
        } else {
            pieces_as_seen(segments(&text, k), !wrap_text && line_count == 1 && runs_right_to_left(&text, style))
        };
        let pieces_rich = pieces.iter().any(|p| p.run.is_some());
        let (pad_left, pad_right) = if align == CellAlign::Fill {
            (CELL_PADDING_PT * px_per_point, CELL_PADDING_PT * px_per_point)
        } else {
            // Printed by Excel for Windows, the text starts the 21 printer's pixels in (`PRINTED_TEXT_PADDING_PT`).
            let (pad_l, pad_r) = if is_vertical {
                stacked_side_pads(cell.printed, style.font.as_deref(), style.font_size, px_per_point)
            } else {
                (if cell.printed { printed_text_start_pt(style.font.as_deref(), style.font_size) } else { TEXT_PAD_LEFT_PT } * px_per_point, TEXT_PAD_RIGHT_PT * px_per_point)
            };
            // A printed stacked column is a box as wide as its row (the pitch) with the character centred in it (H13: `stacked_side_pads`).
            let inset = if is_vertical && cell.printed { ((pitch - text_size) / 2.0).max(0.0) } else { 0.0 };
            (pad_l + inset, pad_r + inset)
        };
        let num_pad = if kind == CellKind::Number { TEXT_PAD_NUM_LEFT_PT * px_per_point } else { 0.0 };
        let (l, r) = match align {
            CellAlign::Right => (right - pad_right - indent, right - pad_right - indent),
            // Centred text is centred on the cell itself (compute_text_x).
            CellAlign::Center | CellAlign::CenterAcross => (left, right),
            CellAlign::Left if kind == CellKind::Number => (left + pad_left + num_pad + indent, right - pad_right),
            // Distributed text is indented at both ends (XALN-00254…).
            CellAlign::Distributed => (left + pad_left + indent, right - pad_right - indent),
            _ => (left + pad_left + indent, right - pad_right),
        };
        let (item_font, item_plain, stacked_rotate) = if is_vertical {
            stacked_char_style(&text, &mut stacked_vert_fonts)
        } else {
            (font.clone(), plain_font.clone(), false)
        };
        out.push(TextItem {
            advances: cell.font.advances,
            pieces,
            font: item_font,
            plain: item_plain,
            color,
            align,
            left: l,
            right: r,
            baseline,
            underline: if rich.is_some() && pieces_rich { CellUnderline::None } else { style.underline },
            // (A box drawing character's piece in its own typeface, `BoxFallbacks`, is struck as a piece and underlined with the line: only rich text's pieces take both.)
            strike: style.strike && !(rich.is_some() && pieces_rich),
            clip: (clip_left, top, clip_right - clip_left, bottom - top),
            cell: (left, right),
            reach: None,
            font_size: base,
            rotation: style.rotation,
            stacked_rotate,
            printed: cell.printed,
            // The tick is the cell's fill (white on a cell without one), as Excel draws it.
            checkbox: cell.checkbox.map(|on| (on, style.fill.map_or(hsla(opaque(ibis_doc_model::Rgb(0xFFFFFF))), |c| hsla(opaque(c))), descent * base)),
        });
    }
    if let Some(ruby) = cell.phonetic.as_ref().filter(|p| !p.parts.is_empty()) && !is_vertical && style.rotation == 0 {
        let ruby_size = ruby_size_of(ruby);
        let ruby_scale = ruby_size / base;
        let main = out.last();
        let ruby_baseline = main.map_or(first_top + ascent * base, |m| m.baseline) - printed_rise.unwrap_or(cell.font.rise * base);
        let (pad_left, pad_right) = (TEXT_PAD_LEFT_PT * px_per_point, TEXT_PAD_RIGHT_PT * px_per_point);
        let (mut l, r) = (left + pad_left, right - pad_right);
        if let Some(main) = main {
            let main_width = main.pieces.iter().map(|p| p.advance.unwrap_or_else(|| measure(&p.text, font_of(p.plain), p.run.as_ref().map_or(cell.font.advances, |r| r.advances), p.size))).sum::<f32>();
            l = match main.align { CellAlign::Center => (main.left + main.right - main_width) / 2., CellAlign::Right => main.right - main_width, _ => main.left };
        }
        // Excel's PDF draws each part from the left of the character it stands over (`sb`), whatever `phoneticPr/@alignment` says,
        // with no space added between its characters, and does not move parts that overlap.
        let (ruby_font_face, ruby_plain) = ruby_font.as_ref().map_or_else(|| (font.clone(), plain_font.clone()), |f| (f.font.clone(), f.plain.clone()));
        for (part, start) in &ruby.parts {
            let prefix: String = text.chars().take(*start).collect();
            out.push(TextItem {
            advances: cell.font.advances,
                pieces: pieces_as_seen(segments(part, ruby_scale), false),
                font: ruby_font_face.clone(),
                plain: ruby_plain.clone(),
                color,
                align: CellAlign::Left,
                left: l + width(&prefix, 1.0),
                right: r,
                baseline: ruby_baseline,
                underline: CellUnderline::None,
                strike: false,
                clip: (clip_left, top, clip_right - clip_left, bottom - top),
                cell: (left, right),
                reach: None,
                font_size: ruby_size,
                rotation: 0,
                stacked_rotate: false,
                printed: cell.printed,
                checkbox: None,
            });
        }
    }
}

/// The furigana a cell shows, with how the sheet draws it.
#[derive(Clone, Debug)]
pub(crate) struct CellPhonetic {
    /// Each part of the reading (`rPh`) and the character of the text it stands over (`sb`).
    pub(crate) parts: Vec<(String, usize)>,
    /// The typeface of the font the string's `phoneticPr/@fontId` names (`None`: the cell's).
    pub(crate) font: Option<String>,
    /// Its size in points (`None`: not known).
    pub(crate) size_pt: Option<f32>,
}

impl CellPhonetic {
    /// The reading of `cell` as the file lays it out (`Sheet::phonetic_info`), or, for a reading set in the app, as one part from the
    /// first character in the size of the sheet's `phoneticPr` font.
    pub(crate) fn of(sheet: &Sheet, cell: &ibis_doc_model::SheetCell) -> Option<Self> {
        let text = cell.phonetic.as_deref().filter(|t| !t.is_empty())?;
        if let Some(d) = sheet.phonetic_info.cells.get(&(cell.row, cell.column))
            && d.parts.iter().map(|p| p.text.as_str()).collect::<String>() == text
        {
            return Some(Self { parts: d.parts.iter().map(|p| (p.text.clone(), p.start)).collect(), font: d.font.clone(), size_pt: d.size.map(|h| h as f32 / 100.0) });
        }
        Some(Self { parts: vec![(text.to_string(), 0)], font: None, size_pt: sheet.phonetic_pr.and_then(|p| p.font_size).map(|h| h as f32 / 100.0) })
    }
}

/// A piece of the text being typed, shaped, `x` pixels from the cell's left.
pub struct EditPiece {
    /// None for room of a fixed width.
    pub shaped: Option<ShapedLine>,
    pub(crate) x: f32,
    pub(crate) width: f32,
    /// Where it starts in the text (bytes) and its length: the characters it shows and the tabs after them (a tab is
    /// kept in the text but drawn as nothing, `text_items`).
    pub(crate) start: usize,
    pub(crate) len: usize,
    /// Where, from `start`, the tabs it holds are: the shaped line has no room for them.
    pub(crate) tabs: Vec<usize>,
    /// Its characters are drawn in the reverse order (the signs of a right to left line).
    pub(crate) turned: bool,
}

impl EditPiece {
    /// The place in the shaped line of byte `b` of the text (the tabs are not in it).
    fn shown(&self, b: usize) -> usize {
        let rel = b - self.start;
        rel - self.tabs.iter().filter(|&&t| t < rel).count()
    }

    /// The place in the shaped line of a turned piece where byte `b` of the text is: as far from its end as the byte is from the start.
    fn turned_to(&self, b: usize) -> usize {
        self.shown(self.start + self.len) - self.shown(b)
    }
}

/// A line of the text being typed: where its glyphs are, in pixels from the cell's top-left.
pub struct EditLine {
    pub pieces: Vec<EditPiece>,
    pub baseline: f32,
    pub ascent: f32,
    pub(crate) descent: f32,
    /// The bytes of the text it covers.
    pub(crate) start: usize,
    pub(crate) end: usize,
    /// Where an empty line's caret goes.
    pub(crate) x0: f32,
}

impl EditLine {
    /// Whether some of its text goes from right to left.
    pub(crate) fn has_right_to_left(&self) -> bool {
        self.pieces.iter().any(|p| p.turned || p.shaped.as_ref().is_some_and(|s| !s.bidi.is_empty()))
    }

    /// The x (from the cell's left) where the caret before byte `b` of the text is seen.
    pub fn x_at(&self, b: usize) -> f32 {
        let b = b.clamp(self.start, self.end);
        // The piece the character at `b` is in, else the one that ends there.
        let at = self.pieces.iter().find(|p| (p.start..p.start + p.len).contains(&b)).or_else(|| self.pieces.iter().find(|p| p.start + p.len == b));
        if let Some(p) = at {
            return p.x
                + p.shaped.as_ref().map_or(if b > p.start { p.width } else { 0.0 }, |s| {
                    f32::from(if p.turned { s.x_for_index(p.turned_to(b)) } else { s.caret_x_for_index(p.shown(b)) })
                });
        }
        self.pieces.last().map_or(self.x0, |p| p.x + p.width)
    }

    /// Where the bytes `a..b` of the text are seen: the left and right edges (from the cell's left) of each stretch of them (a range of text of both directions can be seen in several).
    pub fn spans(&self, a: usize, b: usize) -> Vec<(f32, f32)> {
        let mut spans: Vec<(f32, f32)> = Vec::new();
        for p in &self.pieces {
            let (from, to) = (a.max(p.start), b.min(p.start + p.len));
            if from >= to {
                continue;
            }
            let seen = match &p.shaped {
                Some(s) if p.turned => vec![(p.x + f32::from(s.x_for_index(p.turned_to(to))), p.x + f32::from(s.x_for_index(p.turned_to(from))))],
                Some(s) => s.visual_spans(p.shown(from)..p.shown(to)).into_iter().map(|(l, r)| (p.x + f32::from(l), p.x + f32::from(r))).collect(),
                None => vec![(p.x, p.x + p.width)],
            };
            for (left, right) in seen {
                match spans.last_mut() {
                    Some(last) if (last.1 - left).abs() < 0.01 => last.1 = right,
                    _ => spans.push((left, right)),
                }
            }
        }
        spans
    }
}

/// The text being typed into a cell, laid out by the rules of a cell not being edited (`text_items`),
/// so that it does not move when editing starts. The box it needs: `width` and `height` in pixels.
pub struct EditLayout {
    pub lines: Vec<EditLine>,
    pub width: f32,
    pub height: f32,
}

impl std::fmt::Debug for EditLayout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "EditLayout({} lines)", self.lines.len())
    }
}

impl EditLayout {
    /// The line the byte `b` of the text is in.
    pub(crate) fn line_of(&self, b: usize) -> usize {
        self.lines.iter().position(|l| b <= l.end).unwrap_or(self.lines.len().saturating_sub(1))
    }
}

/// The fill the cell at (`row`, `column`) is drawn with: the conditional formats' (a rule's fill, a colour scale) over its own style's.
pub(crate) fn drawn_fill(sheet: &Arc<Sheet>, default_style: Option<&CellStyle>, row: u32, column: u32) -> Option<ibis_doc_model::Rgb> {
    match super::conditional::applied(sheet).as_ref() {
        Some((drawn, _)) => cell_or_default_style(drawn, default_style, row, column).fill,
        None => cell_or_default_style(sheet, default_style, row, column).fill,
    }
}

/// Style of the cell at (`row`, `column`), falling back to the workbook's
/// default style (vertically centred in a new workbook or CSV) when the cell
/// has not been created yet.
pub(crate) fn cell_or_default_style(sheet: &Sheet, default_style: Option<&CellStyle>, row: u32, column: u32) -> CellStyle {
    sheet
        .cell(row, column)
        .map(|c| sheet.styles[c.style as usize].clone())
        .or_else(|| default_style.cloned())
        .unwrap_or_else(|| CellStyle {
            vertical: CellVerticalAlign::Center,
            vertical_set: true,
            ..Default::default()
        })
}

/// `text` typed into the cell at (`row`, `column`) whose box is `cell` (width, height) pixels, `px_per_point`
/// pixels to a point, laid out as `text_items` lays out that cell's shown text.
pub(crate) fn edit_layout(ts: &WindowTextSystem, sheet: &Sheet, default_style: Option<&CellStyle>, res: &Resources, row: u32, column: u32, text: &str, runs: Option<Arc<Vec<ibis_doc_model::CellRun>>>, origin: (f32, f32), cell: (f32, f32), px_per_point: f32, max_width: f32) -> EditLayout {
    // The lines are where the sheet draws them: at the window's device pixels, as the sheet's own text is (a wrapped text moved by half a pixel a line
    // when its cell was edited on a window of 200 %).
    let device = ibis_office_base::picture_cache::display_scale();
    let _device = DeviceScale::set(device);
    let own = sheet.cell(row, column);
    let mut style = cell_or_default_style(sheet, default_style, row, column);
    // What is typed is text, whatever the cell held: laid out as a number or a logical value it would not wrap, and show as
    // `#` across the cell when it does not fit (GitHub issue #105: a long formula edited again). It keeps the place the
    // value had (a number at the right, a logical value in the middle) while the cell's alignment is General.
    let kind = CellKind::Text;
    if style.align == CellAlign::General {
        match own.map_or(CellKind::Text, |c| c.kind) {
            CellKind::Number if style.number_format != "@" => style.align = CellAlign::Right,
            CellKind::Boolean | CellKind::Error => style.align = CellAlign::Center,
            _ => {}
        }
    }
    let original_wrap = style.wrap;
    let multi = text.contains('\n');
    style.wrap = style.wrap || multi;
    style.rotation = 0;
    style.shrink = false;
    style.vert_align = VerticalPosition::Baseline;
    style.align = match style.align {
        CellAlign::Fill | CellAlign::Justify | CellAlign::Distributed => CellAlign::Left,
        CellAlign::CenterAcross => CellAlign::Center,
        a => a,
    };
    if matches!(style.vertical, CellVerticalAlign::Justify | CellVerticalAlign::Distributed) {
        style.vertical = CellVerticalAlign::Top;
    }
    let mut font = cell_font(&style, res);
    font.runs = Arc::new(
        runs.iter().flat_map(|r| r.iter()).filter_map(|r| r.font.clone()).map(|name| {
            let f = cell_font(&CellStyle { font: Some(name.clone()), ..CellStyle::default() }, res);
            (name, f.font, f.advances)
        }).collect(),
    );
    let measure = |t: &str, f: &Font, advances: Advances, size: f32| -> f32 {
        let run = TextRun { len: t.len(), font: f.clone(), color: black(), background_color: None, underline: None, strikethrough: None };
        let mut line = ts.shape_line(SharedString::from(t.to_string()), px(size), &crate::render::shape_view::arabic_ligature_runs(t, &[run]), None);
        whole_point_advances(&mut line, px_per_point, 1.0, false, true, None, advances.map(|a| (t, a)), Some((ts, f)));
        f32::from(line.width)
    };
    // Bottom-aligned single lines share their row's baseline, the highest any of them asks for.
    let gap_of = |s: &CellStyle, t: &str| -> Option<f32> {
        let probe = CellText { text: t.to_string(), kind: CellKind::Text, general: None, style: s.clone(), font: font.clone(), rect: (0.0, 0.0, 0.0, 0.0), spans: [(0.0, 0.0); 3], row_gap: None, row_below: None, runs: None, phonetic: None, checkbox: None, printed: false, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false };
        bottom_gap(&probe)
    };
    let mut row_gap = gap_of(&style, text);
    if row_gap.is_some() {
        let first = sheet.cells.partition_point(|c| c.row < row);
        for c in sheet.cells[first..].iter().take_while(|c| c.row == row) {
            if c.column != column && !c.text.is_empty() {
                if let Some(g) = gap_of(&sheet.styles[c.style as usize], &c.text) {
                    row_gap = Some(row_gap.map_or(g, |m| m.max(g)));
                }
            }
        }
    }
    let make = |right: f32, bottom: f32| CellText {
        text: text.to_string(),
        kind,
        general: None,
        style: style.clone(),
        font: font.clone(),
        rect: (origin.0, origin.1, origin.0 + right, origin.1 + bottom),
        spans: [(origin.0, origin.0 + right); 3],
        row_gap,
        row_below: None,
        runs: runs.clone(),
        phonetic: None, checkbox: None,
        printed: false,
        text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
    };
    let total = |t: &TextItem| -> f32 { t.pieces.iter().map(|p| p.advance.unwrap_or_else(|| measure(&p.text, if p.plain { &t.plain } else { &t.font }, p.run.as_ref().map_or(t.advances, |r| r.advances), p.size))).sum() };
    // The widest line, to give a box that does not wrap the room it needs.
    let mut right = cell.0;
    if !original_wrap {
        let mut probe = Vec::new();
        text_items_in(&make(1.0e6, 1.0e6), px_per_point, true, &measure, &mut probe);
        let widest = probe.iter().map(&total).fold(0.0, f32::max);
        let indent = style.indent as f32 * 9.0 * px_per_point;
        right = right.max(widest + (TEXT_PAD_LEFT_PT + TEXT_PAD_RIGHT_PT) * px_per_point + indent + 2.0 * px_per_point);
    }
    let capped=right>max_width;
    right=right.min(max_width.max(1.));
    let make=|r,b|{let mut cell=make(r,b);if capped{cell.style.wrap=true;cell.style.align=CellAlign::Left;}cell};
    // The room the lines need: all of them laid out (text_items drops those below the box), the box then as high as they are.
    let biggest = |t: &TextItem| t.pieces.iter().map(|p| p.size).fold(t.font_size, f32::max);
    let mut items = Vec::new();
    text_items_in(&make(right, 1.0e6), px_per_point, true, &measure, &mut items);
    let mut bottom = cell.1;
    if let (Some(first), Some(last)) = (items.first(), items.last()) {
        let block = last.baseline - first.baseline + font.ascent * biggest(first) + font.descent * biggest(last);
        bottom = bottom.max(block + 4.0 * px_per_point);
    }
    items.clear();
    text_items_in(&make(right, bottom), px_per_point, true, &measure, &mut items);
    let mut lines = Vec::new();
    let mut cursor = 0usize;
    let ascent = font.ascent;
    // The text a line is drawn from, without the tabs; the colours of the cell references are found in it.
    let plain = text.replace('\t', "");
    for t in &items {
        // (The pieces are in the order they are seen in: `written` is that of the text.)
        let mut written: Vec<usize> = (0..t.pieces.len()).collect();
        written.sort_by_key(|&i| t.pieces[i].place);
        let line_text: String = written.iter().map(|&i| &t.pieces[i]).map(|p| if p.turned { std::borrow::Cow::Owned(crate::render::rich_text::mirror_brackets(&p.text)) } else { std::borrow::Cow::Borrowed(p.text.as_str()) }).collect();
        // The line's place in the text: after the previous line, over a line break. The line holds the text without its
        // tabs (`text_items` draws a tab as nothing), so the text is read along with it, the tabs passed over.
        let (start, end) = locate_line(text, cursor, &line_text);
        // limit-ok: one for each piece of a line already laid out
        let mut spans = vec![(0, 0, Vec::new()); t.pieces.len()];
        for (&i, span) in written.iter().zip(piece_spans(text, start, end, written.iter().map(|&i| t.pieces[i].text.len()))) {
            spans[i] = span;
        }
        let shaped: Vec<(Option<ShapedLine>, f32)> = t.pieces
            .iter()
            .zip(&spans)
            .map(|(p, (piece_start, _, _))| {let piece_start=*piece_start-text[..*piece_start].matches('\t').count();match p.advance {
                Some(a) => (None, a),
                None => {
                    let f = match &p.run {
                        Some(r) => r.font.clone(),
                        None if p.plain => t.plain.clone(),
                        None => t.font.clone(),
                    };
                    let color = p.run.as_ref().and_then(|r| r.color).unwrap_or(t.color);
                    let run = TextRun {
                        len: p.text.len(),
                        font: f,
                        color,
                        background_color: None,
                        // A part in its own underline (a note's text is edited in the same layout), else the cell's.
                        underline: p.run.as_ref().map_or(t.underline, |r| r.underline).enabled().then(|| UnderlineStyle { thickness: px((p.size / 14.0).max(0.5)), color: Some(color), wavy: false }),
                        strikethrough: p.run.as_ref().map_or(t.strike, |r| r.strike).then(|| StrikethroughStyle { thickness: px((p.size / 14.0).max(0.5)), color: Some(color) }),
                    };
                    let runs=super::formula_reference::color_runs(&plain,piece_start,p.text.len(),run);
                    let mut line = ts.shape_line(SharedString::from(p.text.clone()), px(p.size), &crate::render::shape_view::arabic_ligature_runs(&p.text, &runs), None);
                    whole_point_advances(&mut line, px_per_point, 1.0, false, true, None, Some(&p.text).zip(p.run.as_ref().map_or(t.advances, |r| r.advances)).map(|(text, a)| (text.as_str(), a)), runs.first().map(|r| (&***ts, &r.font)));
                    let w = f32::from(line.width);
                    (Some(line), w)
                }
            }})
            .collect();
        let sum: f32 = shaped.iter().map(|(_, w)| *w).sum();
        let trailing = t.pieces.last().is_some_and(|p| p.advance.is_none() && p.text.ends_with(' '));
        let (mut x, _) = compute_text_x(t.align, t.left, t.right, sum, shaped.len(), trailing, 0, false, px_per_point);
        x -= origin.0;
        let x0 = x;
        let mut pieces = Vec::new();
        for (((line, w), (piece_start, len, tabs)), piece) in shaped.into_iter().zip(spans).zip(&t.pieces) {
            pieces.push(EditPiece { shaped: line, x, width: w, start: piece_start, len, tabs, turned: piece.turned });
            x += w;
        }
        let big = biggest(t);
        let a = ascent * big;
        lines.push(EditLine { pieces, baseline: t.baseline - origin.1, ascent: a, descent: font.descent * big, start, end, x0 });
        cursor = if text[end..].starts_with("\r\n") { end + 2 } else if text[end..].starts_with('\n') { end + 1 } else { end };
    }
    if lines.is_empty() {
        // Nothing typed: the caret waits where text would start.
        let probe = CellText { text: "x".into(), ..make(right, bottom) };
        let mut one = Vec::new();
        text_items_in(&probe, px_per_point, true, &measure, &mut one);
        if let Some(t) = one.first() {
            let (x0, _) = compute_text_x(t.align, t.left, t.right, 0.0, 1, false, 0, false, px_per_point);
            lines.push(EditLine { pieces: Vec::new(), baseline: t.baseline - origin.1, ascent: ascent * t.font_size, descent: font.descent * t.font_size, start: 0, end: 0, x0: x0 - origin.0 });
        }
    }
    // Text ending in a line break: the caret waits on an empty line after it.
    if text.ends_with('\n') {
        if let Some(last) = lines.last() {
            let pitch = screen_line_pitch(&style, px_per_point, device)
                .unwrap_or_else(|| line_pitch(style.font.as_deref(), text.chars().any(|c| !c.is_ascii())).unwrap_or(1.2) * style.font_size as f32 / 100.0 * px_per_point);
            let (a, d, x0) = (last.ascent, last.descent, lines[0].x0);
            let baseline = last.baseline + pitch;
            lines.push(EditLine { pieces: Vec::new(), baseline, ascent: a, descent: d, start: text.len(), end: text.len(), x0 });
            bottom = bottom.max(baseline + d + CELL_PADDING_PT * px_per_point);
        }
    }
    EditLayout { lines, width: right, height: bottom }
}

/// Where the line drawn as `line` (the text without its tabs) is in `text`, as bytes from `cursor` on: the tabs between its
/// characters, and those before and after them up to the line break, belong to it. Always at character boundaries.
/// A line that is not found in the text (a character that was drawn as room only) takes what is left up to the line break.
fn locate_line(text: &str, cursor: usize, line: &str) -> (usize, usize) {
    let cursor = cursor.min(text.len());
    let matched = |from: usize| -> Option<usize> {
        let mut at = from;
        for (i, c) in line.chars().enumerate() {
            if i > 0 {
                while text[at..].starts_with('\t') {
                    at += 1;
                }
            }
            if !text[at..].starts_with(c) {
                return None;
            }
            at += c.len_utf8();
        }
        Some(at)
    };
    let found = text[cursor..].char_indices().map(|(i, _)| cursor + i).chain(std::iter::once(text.len())).find_map(|from| matched(from).map(|end| (from, end)));
    let (mut start, mut end) = found.unwrap_or_else(|| (cursor, cursor + text[cursor..].find(['\n', '\r']).unwrap_or(text.len() - cursor)));
    while start > cursor && text[..start].ends_with('\t') {
        start -= 1;
    }
    while text[end..].starts_with('\t') {
        end += 1;
    }
    (start, end)
}

/// The place in `text` of each piece of a line that is at `start..end`, which are `lengths` long without the tabs:
/// (start, length, where the tabs are from the start). The tabs belong to the piece before them (those at the front, to the
/// first), so the pieces meet and cover the line.
fn piece_spans(text: &str, start: usize, end: usize, lengths: impl Iterator<Item = usize>) -> Vec<(usize, usize, Vec<usize>)> {
    let lengths: Vec<usize> = lengths.collect();
    let mut at = start;
    let mut out = Vec::new();
    for (i, n) in lengths.iter().enumerate() {
        let from = at;
        let mut tabs = Vec::new();
        let mut taken = 0;
        while at < end {
            let Some(c) = text[at..].chars().next() else { break };
            if c == '\t' {
                tabs.push(at - from);
                at += 1;
            } else if taken < *n {
                taken += c.len_utf8();
                at += c.len_utf8();
            } else {
                break;
            }
        }
        if i + 1 == lengths.len() {
            // Nothing is left over: what the pieces did not take (a fallback) goes to the last.
            at = end;
        }
        out.push((from, at - from, tabs));
    }
    out
}

/// The parts of `runs` between the characters `from` and `to` of their text.
pub(crate) fn runs_between(runs: &[ibis_doc_model::CellRun], from: usize, to: usize) -> Vec<ibis_doc_model::CellRun> {
    let mut out = Vec::new();
    let mut at = 0;
    for run in runs {
        let n = run.text.chars().count();
        let (a, b) = (from.max(at), to.min(at + n));
        if a < b {
            out.push(ibis_doc_model::CellRun { text: run.text.chars().skip(a - at).take(b - a).collect(), ..run.clone() });
        }
        at += n;
    }
    out
}

/// Whether the first letter with a direction in `text` is a right-to-left
/// one (Hebrew, Arabic, Syriac, Thaana, N'Ko and their presentation forms).
///
/// A sign before it (`(`, `!`) makes it left to right text; digits and spaces do not (Excel 365's PDF of `(שלום) abc`, `!שלום` and `12 שלום`).
fn starts_right_to_left(text: &str) -> bool {
    text.chars().find(|c| !c.is_numeric() && !c.is_whitespace()).is_some_and(ibis_doc_model::is_right_to_left_script)
}

/// Whether the one line of a cell that is neither wrapped nor of parts in their own fonts is laid out from right to left (its base direction, UAX #9): as its 文字の方向 says, and by its first
/// character when that is by the text. Excel 365's PDFs of 6 texts x 3 directions x 3 alignments: by the first character only a letter makes it right to left (`12 שלום` is left to right); a
/// wrapped line and a line of several fonts is always left to right.
fn runs_right_to_left(text: &str, style: &CellStyle) -> bool {
    match style.reading_order {
        ibis_doc_model::ReadingOrder::LeftToRight => false,
        ibis_doc_model::ReadingOrder::RightToLeft => true,
        ibis_doc_model::ReadingOrder::Context => text.chars().next().is_some_and(ibis_doc_model::is_right_to_left_script),
    }
}

/// Horizontal position and intra-piece gap for a line of text, between
/// `left` and `right` as `text_items` sets them for the alignment.
///
/// Centred text is centred on the cell itself, its start put on the whole
/// point at or left of the exact place (Excel's PDF, XALN: "Ab 字" 27 pt
/// wide in a cell from 7 to 89 pt starts at 34, a number 51 pt wide in one
/// from 407 to 489 at 422). Vertical text (rotation 255) is a point left
/// and on a whole pixel (measured on XALN-00311/00312).
fn compute_text_x(align: CellAlign, left: f32, right: f32, total: f32, count: usize, trailing: bool, rotation: u8, printed: bool, px_per_point: f32) -> (f32, f32) {
    match align {
        CellAlign::Right => (right - total, 0.0),
        // Excel for Windows' PDF (Excel 365, 7 typefaces x 4 widths): a stacked text is centred in the room from the cell's left padding `pl` to its
        // right one `pl - 0.96 pt` (the same two paddings as a horizontal text's), so its middle is 0.48 pt right of the cell's.
        CellAlign::Center | CellAlign::CenterAcross if rotation == 255 && printed => ((left + right - total) / 2.0 + STACKED_CENTRE_SHIFT_PT * px_per_point, 0.0),
        CellAlign::Center | CellAlign::CenterAcross if rotation == 255 => (((left + right - total) / 2.0 - 1.0 * px_per_point).round(), 0.0),
        CellAlign::Center | CellAlign::CenterAcross => ((((left + right - total) / 2.0) / px_per_point + 1e-3).floor() * px_per_point, 0.0),
        // Spread: the room shared between the pieces, and after a line's
        // closing space (its trailing space shows as room at the end).
        CellAlign::Distributed if count > 1 => (left, ((right - left - total) / (count - 1 + trailing as usize) as f32).max(0.0)),
        CellAlign::Distributed => ((left + right - total) / 2.0, 0.0),
        CellAlign::Fill => (left, 0.0),
        _ => (left + TEXT_LEFT_OFFSET_PX, 0.0),
    }
}

/// Characters `palt` narrows more than bold MS P Gothic does: drawn at
/// their full width when bold (the middle dot, which Excel sets with room
/// around it in bold; in regular weight it is as narrow as `palt` makes it,
/// as the PDF of a user's private workbook shows).
fn keeps_width(c: char) -> bool {
    matches!(c, '・' | '･')
}

/// The width, in ems, of a character of MS P Gothic (and its kin) that is
/// not close to its substitute's (measured on Excel's PDF output: 小＋８
/// ideographic spaces＋計, and 消・費・税 with three between, at 10.5 pt).
fn fixed_advance(c: char) -> Option<f32> {
    match c {
        '\u{3000}' => Some(0.654),
        _ => None,
    }
}

/// MS P Gothic, MS P Mincho and the like, whose kana and punctuation are
/// narrower than full-width.
fn proportional_japanese(typeface: Option<&str>) -> bool {
    typeface.is_some_and(|n| n.starts_with("ＭＳ Ｐ") || n.starts_with("MS P")) // i18n-ok（フォント名の判定（表示名ではなく、フォント名の接頭辞））
}

/// How far apart Excel sets the lines of wrapped text, in ems of the
/// cell's size, for typefaces measured on Excel for Mac's PDF output (MS P
/// Gothic 9 pt: 13 pt; Meiryo UI 8 pt: 11 pt); `None` for the font's own
/// height.
pub(crate) fn line_pitch(typeface: Option<&str>, japanese: bool) -> Option<f32> {
    let name = typeface?;
    if name.starts_with("ＭＳ") || name.starts_with("MS ") { // i18n-ok（フォント名の判定（表示名ではなく、フォント名の接頭辞））
        Some(if ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows { 13.5 / 11.0 } else { 13.0 / 9.0 })
    } else if name.starts_with("Meiryo") || name.starts_with("メイリオ") { // i18n-ok（フォント名の判定（表示名ではなく、フォント名の接頭辞））
        Some(11.0 / 8.0)
    } else if name.starts_with("Calibri") || name.starts_with("Carlito") {
        if japanese {
            Some(18.0 / 11.0)
        } else {
            Some(15.66 / 11.0)
        }
    } else if name.starts_with("游ゴシック") || name.starts_with("Yu Gothic") || name.starts_with("YuGothic") { // i18n-ok（フォント名の判定（表示名ではなく、フォント名の接頭辞））
        Some(18.0 / 11.0)
    } else {
        None
    }
}

/// How many characters a printed stacked column holds: `floor((height - extra) / pitch)` in a single cell, `floor((height - em) / pitch)` in a merged one, and at least one (Excel 365's PDFs at
/// 100, 80, 66, 50 and 40 percent, 3 typefaces, single and merged cells; `scripts/corpus/k325_stacked_cases.py --heights --merge`).
///
/// `extra` is the 2 printer pixels by which a stack of `n` characters is higher than `n` pitches (`(n - 1) row + above + below = n row + 2`, `standard_row_parts_from_metrics`), for a centred or
/// bottom aligned cell, and 0 for a top aligned one (H13 follow-up: Excel 365's PDFs of 6 characters in single cells of 9 to 99 pt by 0.75 pt, ＭＳ ゴシック, メイリオ and 游ゴシック at 11 and 20 pt:
/// bottom and centred, `n` characters from the printed height `n row + 2` (ＭＳ ゴシック 11: 102 pixels hold none, 107 one; メイリオ 11, row 152: 153 none, 158 one, 300 one, 306 two; ＭＳ ゴシック 20,
/// row 177: 532 two, 538 three), top from `n row` (204 pixels two)). A single cell lower than that holds 0, which the caller draws as Excel does (the first column empty); a top aligned one 1.
fn printed_stacked_capacity(height: f32, em: f32, pitch: f32, merged: bool, extra: f32) -> usize {
    if merged {
        return ((height - em) / pitch.max(1.0)).floor().max(1.0) as usize;
    }
    // (A thousandth for the rounding of a height that is a whole number of pitches: 204 pixels hold two of 102.)
    let held = ((height - extra) / pitch.max(1.0) + 1e-3).floor().max(0.0) as usize;
    if extra > 0.0 { held } else { held.max(1) }
}

/// The columns of a stacked text: `max` characters each, except that a column ends earlier where Excel's kinsoku does not let the next one start (a long vowel mark ー or a small kana ュ
/// does not start a column, an opening bracket does not end one: Excel 365's PDF of a 19-character cell of Meiryo UI 8 pt, 100 pt high, 8, 7 and 4 characters, where the break after 8 would
/// have left ー at the head of the next; `scripts/corpus/k325_stacked_cases.py`), going back over as many characters as there are. Latin letters and digits break as before.
fn stacked_chunks(lines: &[String], max: usize) -> Vec<&[String]> {
    use crate::render::line_break::{Kinsoku, LatinBreaks, may_break};
    let max = max.max(1);
    let allowed = |k: usize| -> bool {
        let (Some(a), Some(b)) = (lines[k - 1].chars().next_back(), lines[k].chars().next()) else { return true };
        a.is_ascii_alphanumeric() || b.is_ascii_alphanumeric() || may_break(a, b, Some(Kinsoku::EXCEL), LatinBreaks { ambiguous_wide: true, ..LatinBreaks::default() })
    };
    let mut out = Vec::new();
    let mut from = 0;
    while from < lines.len() {
        let mut end = (from + max).min(lines.len());
        if end < lines.len() {
            if let Some(k) = (from + 1..=end).rev().find(|&k| allowed(k)) {
                end = k;
            }
        }
        out.push(&lines[from..end]);
        from = end;
    }
    out
}

/// Break `text` into lines no wider than `room` (by `width`), as Excel
/// wraps: where `line_break::may_break` allows with Excel's kinsoku (between
/// two characters of Japanese, but not before a closing mark nor after an
/// opening one, going back over as many of them as there are; in Latin text
/// after a space, a hyphen or a dash, not inside a word, a number or a path,
/// but next to a character of East Asian Width "A" (— ² é) as next to a kanji:
/// Excel for Windows' PDFs of `kinsoku-*-probe.xlsx`, GitHub issue #68), else
/// before the character that does not fit. A line broken at a space keeps the
/// space at its end: Excel aligns it with the space's width (in its PDF of
/// XALN, "The quick " right-aligned starts 3 pt left of "The quick", centred
/// 1 pt left). Spaces past the edge stay on the line.
fn wrap(text: &str, room: f32, width: impl Fn(&str) -> f32) -> Vec<(String, bool)> {
    use crate::render::line_break::{Kinsoku, LatinBreaks, may_break};
    let mut out = Vec::new();
    for paragraph in text.lines() {
        let mut line: Vec<char> = Vec::new();
        for c in paragraph.chars() {
            line.push(c);
            let s: String = line.iter().collect();
            // Spaces past the edge stay on the line, but not the ideographic space: it wraps as a kanji does (Excel's PDF of corpus 082:
            // a cell's leading 「　　」 stays alone on its first line). The 1e-3 tolerance absorbs `f32` sum rounding when the discrete pixel advances equal `room` exactly (K0179 T10: w23.75 Arial 20 pt, 1061 printer px).
            if line.len() == 1 || (c.is_whitespace() && c != '\u{3000}') || width(&s) <= room + 1e-3 {
                continue;
            }
            // `c` does not fit: where does the line end?
            // The line ends where the characters allow, not at an ASCII space it holds: in Excel for Mac and for Windows (screen and PDF)
            // "か updateFields のとき、開いたときに目次を作|り直す" keeps the Japanese after the space on the line, and a line breaks
            // between "１ ダミー甲" characters, not at the space (checked with autofit row heights and PDFs of cells that would take one
            // line more if the last space ended the line, and `ascii-space-wrap.xlsx`'s PDFs).
            let at = (1..line.len()).rev().find(|&k| may_break(line[k - 1], line[k], Some(Kinsoku::EXCEL), LatinBreaks { ambiguous_wide: true, ..LatinBreaks::default() })).unwrap_or(line.len() - 1);
            let rest: Vec<char> = line.split_off(at);
            let done: String = line.iter().collect();
            out.push((done, false));
            line = rest.into_iter().skip_while(|&x| x == ' ').collect();
        }
        out.push((line.into_iter().collect(), true));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Advances, Bands, CellText, CellFont, text_items, fill_sources, wrap};
    use ibis_doc_model::{CellAlign, CellKind, CellStyle};
    use gpui_kit::font;

    /// Excel kerns a 游ゴシック text with a symbol of Arrows to Dingbats or a Japanese character in it, and no text of Latin, Greek, Cyrillic, punctuation alone (`kerns_the_text`,
    /// Excel 365's PDFs of `kernexp*.xlsx`: "Yu Gothic UI" of GitHub issue #305's fonts-pitch is not kerned).
    #[test]
    fn excel_kerns_a_text_with_a_japanese_character_or_symbol_in_it() {
        let kerned = |t: &str| t.chars().any(super::kerns_the_text);
        for t in ["AV①AV", "AV→AV", "AV∀AV", "AV─AV", "AV■AV", "AV★AV", "AV✂AV", "AV\u{3000}AV", "Yuして", "AV漢AV", "AV豈AV", "AV︰AV", "AVＡAV", "AVｱAV"] {
            assert!(kerned(t), "{t}");
        }
        for t in ["AVAVAV", "Yu Gothic UI", "AVéAV", "AV—AV", "AV×AV", "AV€AV", "AVАAV", "AVΑAV", "AV°AV", "AV“AV”", "AV‥AV", "AV…AV", "AV‰AV", "AV℃AV", "AV№AV", "AVⅠAV", "AV가AV", "AV㐀AV", "AVꀀAV", "AV⤀AV"] {
            assert!(!kerned(t), "{t}");
        }
    }

    /// The lines of `text` wrapped in `room` characters (each one wide).
    fn wrapped(text: &str, room: usize) -> Vec<String> {
        wrap(text, room as f32, |t| t.chars().count() as f32).into_iter().map(|(l, _)| l).collect()
    }

    /// Issue 68, X1: Excel does not end a line with an opening bracket or `＄ ￥ $ ¥ £ #`.
    #[test]
    fn wrap_keeps_line_end_characters_off_the_line_end() {
        assert_eq!(wrapped("あいうえお「かき", 6), vec!["あいうえお", "「かき"]);
        assert_eq!(wrapped("あいうえお＄かき", 6), vec!["あいうえお", "＄かき"]);
        assert_eq!(wrapped("あいうえお$かき", 6), vec!["あいうえお", "$かき"]);
    }

    /// Issue 68, X2: ゎ ヮ ヵ ヶ ゝ ゞ ヽ ヾ ゛ ゜ ％ ℃ ° ′ ″ % and the half-width ｡ ｣ ､ ･ ﾞ ｯ ｰ do not start a line.
    #[test]
    fn wrap_keeps_more_characters_off_the_line_start() {
        for c in "ゎヮヵヶゝゞヽヾ゛゜％℃°′″%｡｣､･ﾞｯｰ".chars() {
            assert_eq!(wrapped(&format!("あいうえお{c}かき"), 5), vec!["あいうえ".to_string(), format!("お{c}かき")], "{c}");
        }
    }

    /// Issue 68, X3: characters that may not start a line take the ones before them, as many as follow each other (`」。`).
    #[test]
    fn wrap_takes_a_run_of_closing_marks_down_together() {
        assert_eq!(wrapped("あいうえお」。かき", 5), vec!["あいうえ", "お」。かき"]);
        assert_eq!(wrapped("あいうえお」」かき", 5), vec!["あいうえ", "お」」かき"]);
        // The mark that overflows follows another one: both go down with the character before them (not only the one that overflows).
        assert_eq!(wrapped("あいうえ」。かき", 5), vec!["あいう", "え」。かき"]);
        assert_eq!(wrapped("あいうえ」」」かき", 5), vec!["あいう", "え」」」か", "き"]);
    }

    /// A line is not ended at an ASCII space it holds: Excel for Mac and for Windows keep the Japanese after "updateFields " on the line
    /// (screen row heights by autofit and PDFs, 2026-11-04). Widths as Excel for Windows' screen sets them: a full-width character 15 px,
    /// a Latin one 7 px; the room is 478 px, where the 42nd character ends the line.
    #[core::prelude::v1::test]
    fn wrap_does_not_end_a_line_at_an_ascii_space_it_holds() {
        let text = "目次が更新要（dirty）か updateFields のとき、開いたときに目次を作り直すようにした。Word で同じ挙動を確認。"; // i18n-ok: Excel's own wrapped cell text
        let width = |t: &str| t.chars().map(|c| if c.is_ascii() { 7.0 } else { 15.0 }).sum::<f32>();
        let lines: Vec<String> = wrap(text, 478.0, width).into_iter().map(|(l, _)| l).collect();
        assert_eq!(lines, vec!["目次が更新要（dirty）か updateFields のとき、開いたときに目次を作", "り直すようにした。Word で同じ挙動を確認。"]); // i18n-ok: Excel's own wrapped cell text
        // A line that starts with a space keeps it (no empty first line), and the text goes on to the character that does not fit.
        assert_eq!(wrapped(" あいうえおかきくけこ", 6), vec![" あいうえお", "かきくけこ"]); // i18n-ok: wrap test text
        assert_eq!(wrapped("あ いうえおかきくけこ", 6), vec!["あ いうえお", "かきくけこ"]); // i18n-ok: wrap test text
    }

    /// Issue 68, X4: a Latin word, a number or a URL moves down whole; a line ends only after a space, a hyphen or a dash.
    #[test]
    fn wrap_does_not_cut_latin_words_numbers_and_urls() {
        assert_eq!(wrapped("あいうえおwell-knownかき", 8), vec!["あいうえお", "well-", "knownかき"]);
        assert_eq!(wrapped("あいうえお1,234,567.89かき", 14), vec!["あいうえお", "1,234,567.89かき"]);
        assert_eq!(wrapped("あいうえお3.14%かき", 8).first().map(String::as_str), Some("あいうえお"));
        assert_eq!(wrapped("あいうabc—defかき", 7), vec!["あいうabc—", "defかき"]);
    }

    /// K0179 T10: when discrete printer-pixel advances sum to the exact `room` (1061 × 0.12 pt = 127.32 pt, w23.75 Arial 20 pt),
    /// `f32` addition rounds up by ~1.5e-5 pt; `wrap` absorbs that ULP noise so the text stays on one line instead of wrapping early.
    #[test]
    fn wrap_keeps_exact_fit_despite_f32_sum_rounding() {
        let px_pt = 72.0_f32 / 600.0_f32;
        let room = 1115.0_f32 * px_pt - 54.0_f32 * px_pt; // 1061 printer px
        let width = |s: &str| -> f32 {
            s.chars().map(|c| match c {
                ' ' => 46.0_f32 * px_pt,
                '0'..='9' => 93.0_f32 * px_pt,
                _ => 168.0_f32 * px_pt,
            }).sum()
        };
        // 5*93 + 2*46 + 3*168 = 1061 printer px exactly, though f32 sum exceeds `room` by ~1.5e-5 pt.
        assert!(width("915 01 あいう") > room);
        let lines: Vec<String> = wrap("915 01 あいう", room, width).into_iter().map(|(s, _)| s).collect();
        assert_eq!(lines, vec!["915 01 あいう"]);
        // One extra printer pixel (1062 > 1061) still wraps.
        let lines_over: Vec<String> = wrap("915 01 あいう", room - px_pt, width).into_iter().map(|(s, _)| s).collect();
        assert_eq!(lines_over, vec!["915 01 あい", "う"]);
    }

    /// A stacked (rotation 255) text with a line break: the break is not a character to shape (`shape_line` panics on a
    /// newline in debug), so no piece holds one and the letters stack on.
    #[test]
    fn stacked_text_with_a_line_break_shapes_no_newline() {
        let cell = CellText { runs: None, phonetic: None, checkbox: None, printed: false, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
            text: "ab\ncd".into(), kind: CellKind::Text, general: None,
            style: CellStyle { rotation: 255, wrap: true, font_size: 1000, ..Default::default() },
            font: CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.8, descent: 0.2, rise: 0.8, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
            rect: (0., 0., 100., 200.), spans: [(0., 100.); 3], row_gap: None, row_below: None,
        };
        let measure = |t: &str, _: &gpui_kit::Font, _: Advances, _: f32| {
            assert!(!t.contains('\n') && !t.contains('\r'), "a newline is measured: {t:?}");
            t.chars().count() as f32 * 5.
        };
        let mut out = Vec::new();
        text_items(&cell, 1., &measure, &mut out);
        assert_eq!(out.len(), 4);
    }

    /// K0145 H13 (`tasks/doc/test-design/xlsx-vertical-row-height.md`, `tasks/doc/requests/2026-12-05-h13-stacked-column-position.md`): printed by Excel for Windows, a stacked (255) text's
    /// column is a box as wide as the font's row with the character centred, set in from the cell's side by the printed text's start. Excel 365's PDFs at 20 pt: the character is
    /// (row - em) / 2 printer pixels further in than a horizontal line's start, ＭＳ ゴシック 5 (row 177, em 167), メイリオ 50.5 (row 268), left and right aligned, one column and three.
    /// GDI's metrics: where there is no GDI the test has nothing to compare.
    #[test]
    fn h13_a_printed_stacked_column_is_a_row_wide_box_with_the_character_centred() {
        for (face, row_excel, inset_px) in [("MS Gothic", 177, 5.0f32), ("Meiryo", 268, 50.5)] {
            let Some(row) = ibis_formats::font_digit::standard_row_px(face, 20.0, 600.0) else { return };
            assert_eq!(row, row_excel, "{face}: the printer's row (the columns' pitch in Excel's PDF)");
            let start = super::printed_text_start_pt(Some(face), 2000);
            let px = 72.0 / 600.0;
            for (align, text) in [(CellAlign::Left, "\u{7e26}"), (CellAlign::Right, "\u{7e26}"), (CellAlign::Left, "\u{7e26}\n\u{66f8}\n\u{5b57}"), (CellAlign::Right, "\u{7e26}\n\u{66f8}\n\u{5b57}")] {
                let cell = CellText { runs: None, phonetic: None, checkbox: None, printed: true, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
                    text: text.into(), kind: CellKind::Text, general: None,
                    style: CellStyle { rotation: 255, wrap: true, font_size: 2000, align, font: Some(face.into()), ..Default::default() },
                    font: CellFont { advances: None, font: font(face), plain: font(face), latin_scale: 1., ascent: 0.88, descent: 0.12, rise: 0.88, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
                    rect: (0., 0., 300., 200.), spans: [(0., 300.); 3], row_gap: None, row_below: None,
                };
                let measure = |t: &str, _: &gpui_kit::Font, _: Advances, size: f32| t.chars().count() as f32 * size;
                let mut out = Vec::new();
                text_items(&cell, 1., &measure, &mut out);
                // The character's box (an em wide) of the column nearest the aligned side.
                let em = 20.0;
                let (glyph_left, glyph_right) = out
                    .iter()
                    .map(|t| match t.align {
                        CellAlign::Center => ((t.left + t.right) / 2.0 - em / 2.0, (t.left + t.right) / 2.0 + em / 2.0),
                        CellAlign::Right => (t.right - em, t.right),
                        _ => (t.left, t.left + em),
                    })
                    .fold((f32::MAX, f32::MIN), |(l, r), (a, b)| (l.min(a), r.max(b)));
                let want = start + inset_px * px;
                let got = if align == CellAlign::Left { glyph_left } else { 300.0 - glyph_right };
                assert!((got - want).abs() < 0.5 * px + 0.02, "{face} {align:?} {text:?}: {got} pt in from the side, Excel {want} (start {start} + {inset_px} px)");
            }
        }
    }

    /// K0145 H13 follow-up: printed by Excel for Windows, every column of a stacked text with line breaks is placed as a single stacked column is (the printer's row parts `above` and
    /// `below` of `standard_row_parts`): at the bottom, each column's last character on the same baseline, `below` over the cell's bottom, whatever its length; at the top, each column's first
    /// `above` under the top (Excel 365's PDFs of columns of 1 to 3 characters, MS Gothic, Meiryo and Yu Gothic at 11 and 20 pt, top, centred and bottom, rows of 90 and 150 pt: within
    /// 0.3 pt, where the columns were 2.2 pt high before; `tasks/doc/requests/2026-12-05-h13-stacked-column-position.md`).
    #[test]
    fn h13_the_columns_of_a_printed_stacked_text_are_each_placed_as_a_single_column() {
        use ibis_doc_model::CellVerticalAlign;
        for face in ["MS Gothic", "Meiryo"] {
            let Some((_, above, below)) = ibis_formats::font_digit::standard_row_parts(face, 20.0) else { return };
            let Some(row) = ibis_formats::font_digit::standard_row_px(face, 20.0, 600.0) else { return };
            let (above, below, row) = (above as f32 * 0.12, below as f32 * 0.12, row as f32 * 0.12);
            for vertical in [CellVerticalAlign::Bottom, CellVerticalAlign::Top] {
                let cell = CellText { runs: None, phonetic: None, checkbox: None, printed: true, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
                    text: "\u{7e26}\u{66f8}\u{5b57}\n\u{66f8}\n\u{5b57}\u{7e26}".into(), kind: CellKind::Text, general: None,
                    style: CellStyle { rotation: 255, wrap: true, font_size: 2000, align: CellAlign::Right, vertical, font: Some(face.into()), ..Default::default() },
                    font: CellFont { advances: None, font: font(face), plain: font(face), latin_scale: 1., ascent: 0.88, descent: 0.12, rise: 0.88, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
                    rect: (0., 0., 300., 150.), spans: [(0., 300.); 3], row_gap: None, row_below: None,
                };
                let measure = |t: &str, _: &gpui_kit::Font, _: Advances, size: f32| t.chars().count() as f32 * size;
                let mut out = Vec::new();
                text_items(&cell, 1., &measure, &mut out);
                assert_eq!(out.len(), 6, "{face}: six characters");
                // The columns by their middles; each with its baselines from the top.
                let mut columns: Vec<(f32, Vec<f32>)> = Vec::new();
                for t in &out {
                    let x = (t.left + t.right) / 2.0;
                    match columns.iter_mut().find(|(c, _)| (*c - x).abs() < 0.5) {
                        Some((_, b)) => b.push(t.baseline),
                        None => columns.push((x, vec![t.baseline])),
                    }
                }
                assert_eq!(columns.len(), 3, "{face}: three columns");
                for (_, b) in &mut columns {
                    b.sort_by(f32::total_cmp);
                    for w in b.windows(2) {
                        assert!((w[1] - w[0] - row).abs() < 0.01, "{face}: a column's characters are a row apart ({b:?})");
                    }
                    match vertical {
                        CellVerticalAlign::Bottom => assert!((150.0 - below - b[b.len() - 1]).abs() < 0.01, "{face}: each column's last baseline is `below` over the bottom ({b:?})"),
                        _ => assert!((b[0] - above).abs() < 0.01, "{face}: each column's first baseline is `above` under the top ({b:?})"),
                    }
                }
            }
        }
    }

    /// K0145 / #325: the characters of a rich stacked text have their own sizes (the user's chart: 7 pt over 8 pt names; Excel 365's PDFs of `k325_merged_cases.py --rich '7:..|8:..'`:
    /// a column of 7 pt characters is drawn at 7 pt and one of 8 pt at 8 pt, a column is as big as its biggest character).
    #[test]
    fn the_columns_of_a_rich_stacked_text_have_the_sizes_of_their_characters() {
        let run = |text: &str, size: u32| ibis_doc_model::CellRun { text: text.into(), font: None, size: Some(size), bold: None, italic: None, underline: None, strike: None, color: None };
        let cell = CellText { runs: Some(std::sync::Arc::new(vec![run("abc", 700), run("\ndef", 800)])), phonetic: None, checkbox: None, printed: false, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
            text: "abc\ndef".into(), kind: CellKind::Text, general: None,
            style: CellStyle { rotation: 255, wrap: true, font_size: 800, ..Default::default() },
            font: CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.8, descent: 0.2, rise: 0.8, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
            rect: (0., 0., 100., 200.), spans: [(0., 100.); 3], row_gap: None, row_below: None,
        };
        let measure = |t: &str, _: &gpui_kit::Font, _: Advances, size: f32| t.chars().count() as f32 * size * 0.5;
        let mut out = Vec::new();
        text_items(&cell, 1., &measure, &mut out);
        assert_eq!(out.len(), 6);
        let sizes: Vec<f32> = out.iter().map(|t| t.pieces[0].size).collect();
        assert!(sizes[..3].iter().all(|s| (*s - 7.0).abs() < 1e-3) && sizes[3..].iter().all(|s| (*s - 8.0).abs() < 1e-3), "the first column is 7 pt and the second 8 pt: {sizes:?}");
    }

    /// K0145 / #325: a printed stacked text in a cell too narrow for its columns is drawn whole (Excel 365's PDF draws the columns that pass the cell's sides): the clip of each column holds it.
    #[test]
    fn a_printed_stacked_text_in_a_narrow_cell_is_clipped_to_none_of_its_columns() {
        let cell = CellText { runs: None, phonetic: None, checkbox: None, printed: true, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
            text: "あいうえおかきくけこさしすせそたちつてと".into(), kind: CellKind::Text, general: None,
            style: CellStyle { rotation: 255, wrap: true, font_size: 800, ..Default::default() },
            font: CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.8, descent: 0.2, rise: 0.8, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
            rect: (0., 0., 14., 45.), spans: [(0., 14.); 3], row_gap: None, row_below: None,
        };
        let measure = |t: &str, _: &gpui_kit::Font, _: Advances, size: f32| t.chars().count() as f32 * size;
        let mut out = Vec::new();
        text_items(&cell, 1., &measure, &mut out);
        assert!(out.len() == 20);
        let (lo, hi) = out.iter().fold((f32::MAX, f32::MIN), |(l, h), t| (l.min(t.left), h.max(t.right)));
        assert!(lo < 0.0 || hi > 14.0, "the columns pass the cell's sides: {lo}..{hi}");
        for t in &out {
            let mid = (t.left + t.right) / 2.0;
            assert!(t.clip.0 <= mid - 0.1 && mid + 0.1 <= t.clip.0 + t.clip.2, "the clip {:?} holds the column at {mid}", t.clip);
        }
    }

    /// GitHub issue #189 (7): a centred turned text of 1 to 89 degrees has its whole line box (the font's standard row thickness, the text's width long, turned) centred across the
    /// cell, not only the baseline's projection.
    #[test]
    fn a_centred_turned_text_has_its_line_box_centred_across_the_cell() {
        let (a, d, w) = (0.9849 * 11.0, 0.3022 * 11.0, 44.0);
        let ppem = (11.0_f64 * 600.0 / 72.0).round() as i32;
        let row_px = ibis_formats::font_digit::standard_row_px_from_metrics(
            (0.9849 * f64::from(ppem)).round() as i32,
            (0.3022 * f64::from(ppem)).round() as i32,
            0,
            ppem,
            false,
            true,
        );
        let extra = row_px as f32 * 72.0 / 600.0 - (a + d);
        for rotation in [30u8, 45, 60, 89] {
            let cell = CellText { runs: None, phonetic: None, checkbox: None, printed: false, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
                text: "回転文字".into(), kind: CellKind::Text, general: None,
                style: CellStyle { align: CellAlign::Center, vertical: ibis_doc_model::CellVerticalAlign::Center, rotation, font_size: 1100, ..Default::default() },
                font: CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.9849, descent: 0.3022, rise: 0.9849, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
                rect: (0., 0., 84.6, 80.), spans: [(0., 84.6); 3], row_gap: None, row_below: None,
            };
            let measure = |t: &str, _: &gpui_kit::Font, _: Advances, size: f32| t.chars().count() as f32 * size;
            let mut out = Vec::new();
            text_items(&cell, 1., &measure, &mut out);
            assert_eq!(out.len(), 1);
            let item = &out[0];
            let (sin, cos) = (-(rotation as f32)).to_radians().sin_cos();
            let xs = [a * sin, w * cos + a * sin, w * cos - d * sin, -d * sin].map(|u| item.left + u);
            let (lo, hi) = xs.iter().fold((f32::MAX, f32::MIN), |(l, h), &x| (l.min(x), h.max(x)));
            // Left pad minus right pad is 10 printer pixels (1.20 pt: `(ceil(d/4)+8) - (ceil(d/4)-2)`), and the box's extra thickness (`standard_row_px - (a + d)`) extends `max_bx` by `extra * sin(rotation)`.
            let want = 84.6 / 2.0 + (1.20 - extra * (rotation as f32).to_radians().sin()) / 2.0;
            assert!(((lo + hi) / 2.0 - want).abs() < 0.01, "rotation {rotation}: the line box spans {lo}..{hi} in a cell 84.6 wide");
        }
    }

    /// K0145 H15 and GitHub #498: a turned line longer than its cell is high keeps its alignment, by the part of it from its start that fits (Excel 365's PDF of
    /// `scripts/corpus/gen_k0145_short_rows.py`, 12 characters of 14 pt at 90 and 180 degrees in a row of 30 pt: the first character's end is 10 pt from the bottom
    /// aligned at the top, 4.4 pt apart for each alignment). Aligned where it starts it does not move; the others stand off it by the part's room, the centred one half way.
    #[test]
    fn a_turned_line_longer_than_its_cell_keeps_its_alignment_by_the_part_that_fits() {
        let baseline = |rotation: u8, vertical: ibis_doc_model::CellVerticalAlign, chars: usize| {
            let cell = CellText { runs: None, phonetic: None, checkbox: None, printed: false, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
                text: "縦".repeat(chars), kind: CellKind::Text, general: None,
                style: CellStyle { align: CellAlign::Center, vertical, rotation, font_size: 1400, ..Default::default() },
                font: CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.9849, descent: 0.3022, rise: 0.9849, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
                rect: (0., 0., 40., 30.), spans: [(0., 40.); 3], row_gap: None, row_below: None,
            };
            let measure = |t: &str, _: &gpui_kit::Font, _: Advances, size: f32| t.chars().count() as f32 * size;
            let mut out = Vec::new();
            text_items(&cell, 1., &measure, &mut out);
            out[0].baseline
        };
        use ibis_doc_model::CellVerticalAlign::{Bottom, Center, Top};
        for rotation in [90u8, 180] {
            let (top, center, bottom) = (baseline(rotation, Top, 12), baseline(rotation, Center, 12), baseline(rotation, Bottom, 12));
            assert!(top < bottom, "rotation {rotation}: 12 characters in 30 pt, top {top}, bottom {bottom}");
            assert!((center - (top + bottom) / 2.0).abs() < 0.01, "rotation {rotation}: centred {center} half way between {top} and {bottom}");
            // The line aligned where it starts is where the part that fits puts it, whatever the length: 12 characters stand as 2 do.
            let start = if rotation == 90 { Bottom } else { Top };
            assert_eq!(baseline(rotation, start, 12), baseline(rotation, start, 2), "rotation {rotation}: aligned at its start");
        }
    }

    /// GitHub #498 beside K0145: in a row the file and the person left to be fitted, a turned text a little longer than the row (the row and the drawing measure a text apart: a
    /// typeface drawn for another) is placed by its whole length, as Excel's are there (its fitted row holds the text), and the part that fits places it only in a row fixed by hand. Laid
    /// out from the sheet, as the screen and the PDF are: 20 kana of 11 pt, centred, in a row 5 pt shorter than `text_items` needs.
    #[test]
    fn a_turned_text_in_a_row_fitted_to_it_is_placed_by_its_whole_length() {
        use super::{LayoutContext, Part, layout};
        use ibis_doc_model::{CellValue, CellVerticalAlign, EMU_PER_POINT, Sheet, SheetCell};
        // The middle of the text's length below the row's middle, in points.
        let off_middle = |rotation: u8, chars: usize, height: f64, fixed: bool, printed_from_limit: bool| {
            let text = "あ".repeat(chars);
            let mut sheet = Sheet::default();
            sheet.styles = vec![CellStyle { rotation, vertical: CellVerticalAlign::Center, font_size: 1100, ..Default::default() }];
            sheet.columns = vec![40 * EMU_PER_POINT];
            sheet.rows = vec![(height * EMU_PER_POINT as f64) as i64];
            if fixed {
                sheet.custom_rows.insert(0);
            }
            if printed_from_limit {
                sheet.printed_rows_at_limit.insert(0);
            }
            sheet.put_cell(0, 0, Some(SheetCell { runs: None, phonetic: None, row: 0, column: 0, value: CellValue::Text(text.clone().into()), text: text.clone(), kind: CellKind::Text, formula: None, style: 0 }));
            let fonts = vec![CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.8, descent: 0.2, rise: 0.8, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() }];
            let context = LayoutContext { print: false, print_scale: 1.0, breaks: Default::default(), fonts, sheets: Default::default(), images: Default::default(), column_style_to: Default::default() };
            let laid = layout(&sheet, 1.0 / EMU_PER_POINT as f32, &context, None, Part::All);
            let measure = |t: &str, _: &gpui_kit::Font, _: Advances, size: f32| t.chars().count() as f32 * size;
            let mut out = Vec::new();
            text_items(&laid.cells[0], 1., &measure, &mut out);
            let length = chars as f32 * 11.0;
            let up = if rotation == 90 { -1.0 } else { 1.0 };
            out[0].baseline + up * length / 2.0 - height as f32 / 2.0
        };
        for rotation in [90u8, 180] {
            let (fitted, fixed) = (off_middle(rotation, 20, 215.0, false, false), off_middle(rotation, 20, 215.0, true, false));
            // The room at the two ends of the cell is not the same: under a point apart.
            assert!(fitted.abs() < 1.0, "rotation {rotation}: the text's middle is {fitted} pt off the middle of the row fitted to it");
            assert!((fixed - fitted).abs() > 2.0, "rotation {rotation}: in a row fixed by hand the part that fits is centred: {fixed}, {fitted}");
            // 50 kana do not fit the highest row there is (409.5 pt, where Excel's fitted row stops): the part that fits places them there, fixed or not.
            let most = f64::from(crate::headers::MAX_ROW_HEIGHT_PT);
            // The same where the printed layout made that row the printer's (a little lower).
            for (height, printed) in [(most, false), (most - 0.06, true)] {
                let (stopped, fixed) = (off_middle(rotation, 50, height, false, printed), off_middle(rotation, 50, height, true, printed));
                assert_eq!(stopped, fixed, "rotation {rotation}: a fitted row stopped at {height} pt");
                assert!(stopped.abs() > 2.0, "rotation {rotation}: the part that fits is centred: {stopped}");
            }
        }
    }

    /// GitHub issue #189: "standard" alignment of a turned text is the position of "right" from 90 to 135 degrees (Excel for Windows, 972 cells),
    /// and Excel's box for a turned line is `standard_row_px` thick (extending `max_bx` by `extra * sin(turn)`), so external leading moves right-aligned text left by `leading_pt * sin(turn)`
    /// and centred text by half of that.
    #[test]
    fn a_turned_texts_standard_alignment_is_right_from_90_degrees_and_the_box_margin_moves_it_left() {
        let at = |rotation: u8, align: CellAlign, leading: f32| {
            let cell = CellText { runs: None, phonetic: None, checkbox: None, printed: false, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
                text: "回転文字".into(), kind: CellKind::Text, general: None,
                style: CellStyle { align, vertical: ibis_doc_model::CellVerticalAlign::Center, rotation, font_size: 1050, ..Default::default() },
                font: CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.9849, descent: 0.3022, rise: 0.9849, leading, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
                rect: (0., 0., 84.6, 80.), spans: [(0., 84.6); 3], row_gap: None, row_below: None,
            };
            let measure = |t: &str, _: &gpui_kit::Font, _: Advances, size: f32| t.chars().count() as f32 * size;
            let mut out = Vec::new();
            text_items(&cell, 1., &measure, &mut out);
            out[0].left
        };
        // 10.5 pt is 88 px of 600 dpi: tmExternalLeading = round(0.315 * 88) = 28 px = 3.36 pt added to standard_row_px.
        let leading_pt = 28.0 * 72.0 / 600.0;
        for rotation in [90u8, 120, 135] {
            assert_eq!(at(rotation, CellAlign::General, 0.315), at(rotation, CellAlign::Right, 0.315), "rotation {rotation}");
            let turn = f32::from(rotation - 90).max(0.0);
            let sin = if rotation == 90 { 1.0 } else { turn.to_radians().sin() };
            let right = at(rotation, CellAlign::Right, 0.0) - at(rotation, CellAlign::Right, 0.315);
            assert!((right - leading_pt * sin).abs() < 1e-3, "rotation {rotation}: right moves {right}");
            let centre = at(rotation, CellAlign::Center, 0.0) - at(rotation, CellAlign::Center, 0.315);
            assert!((centre - leading_pt * sin / 2.0).abs() < 1e-3, "rotation {rotation}: centre moves {centre}");
        }
        // At 90 degrees, with no leading: left pad minus right pad is 1.20 pt and extra is standard_row_px - (a + d).
        let row0_px = ibis_formats::font_digit::standard_row_px_from_metrics(87, 27, 0, 88, false, true);
        let extra0 = row0_px as f32 * 72.0 / 600.0 - (0.9849 + 0.3022) * 10.5;
        let centre_at_90 = at(90, CellAlign::Center, 0.0) - (84.6 + (0.9849 - 0.3022) * 10.5) / 2.0;
        assert!((centre_at_90 - (1.20 - extra0) / 2.0).abs() < 1e-3, "centred at 90 degrees: {centre_at_90}");
        for rotation in [30u8, 60] {
            assert_eq!(at(rotation, CellAlign::General, 0.0), at(rotation, CellAlign::Left, 0.0), "rotation {rotation}: standard is left");
        }
        assert_eq!(at(180, CellAlign::General, 0.0), at(180, CellAlign::Left, 0.0), "standard at 180 degrees is left");
    }

    /// GitHub issue #189 (A7): oblique turned advances follow `turned_lpdx_px` (116 px unchanged, >= 117 px shortened by 1 px at non-multiples of 45 deg,
    /// multiples of 45 deg unchanged: 2026-12-11 user decision `d-189-lpdx`) followed by GDI's integer-pixel origin placement
    /// (`oblique_step_px`: `hypot(floor(lpDx * cosf), floor(lpDx * sinf))`), matching Excel 365's standalone EMF `lpDx` and PDF `Tc` across all measured
    /// E_EMF1 points (including unseen 12/13/15/16/18 pt and GDI sweep 108..300 px), plus E_EMF2(a)'s `ceil(digit_px / 4)` across 6 typefaces x 3 sizes.
    #[test]
    fn issue189_turned_advance_matches_excel_emf_mechanism() {
        // E_EMF1 standalone measurements (tasks/doc/reports/2026-12-11-189-emf.md) + Excel 365 PDF `Tc` (600 dpi printer pixels, 0.2 px quantum):
        // (label, ppem_px, expected_lpdx_px, rotation, excel_pdf_tc_px)
        let cases: &[(&str, f32, f32, u8, f32)] = &[
            // ＭＳ 明朝 8 pt (ppem 67, lpDx 67)
            ("MS Mincho 8pt 15", 67.0, 67.0, 15, -0.8),
            ("MS Mincho 8pt 30", 67.0, 67.0, 30, -0.4),
            ("MS Mincho 8pt 45", 67.0, 67.0, 45, -0.6),
            ("MS Mincho 8pt 60", 67.0, 67.0, 60, -0.4),
            ("MS Mincho 8pt 75", 67.0, 67.0, 75, -0.8),
            // ＭＳ 明朝 10.5 pt (ppem 88, lpDx 88) — note 30 (-0.2) vs 60 (-0.8) f32 asymmetry!
            ("MS Mincho 10.5pt 15", 88.0, 88.0, 15, -0.2),
            ("MS Mincho 10.5pt 30", 88.0, 88.0, 30, -0.2),
            ("MS Mincho 10.5pt 45", 88.0, 88.0, 45, -0.4),
            ("MS Mincho 10.5pt 60", 88.0, 88.0, 60, -0.8),
            ("MS Mincho 10.5pt 75", 88.0, 88.0, 75, -0.2),
            // 游ゴシック 11 pt (ppem 92, lpDx 92) — 30 (-0.6) vs 60 (-1.2)
            ("Yu Gothic 11pt 15", 92.0, 92.0, 15, -1.2),
            ("Yu Gothic 11pt 30", 92.0, 92.0, 30, -0.6),
            ("Yu Gothic 11pt 45", 92.0, 92.0, 45, -0.2),
            ("Yu Gothic 11pt 60", 92.0, 92.0, 60, -1.2),
            ("Yu Gothic 11pt 75", 92.0, 92.0, 75, -1.2),
            // 14 pt (ppem 117): lpDx 116 at non-45, 117 at 45
            ("14pt 15 (lpDx 116)", 117.0, 116.0, 15, -1.2),
            ("14pt 30 (lpDx 116)", 117.0, 116.0, 30, -1.4),
            ("14pt 45 (lpDx 117)", 117.0, 117.0, 45, -1.2),
            ("14pt 60 (lpDx 116)", 117.0, 116.0, 60, -2.0),
            ("14pt 75 (lpDx 116)", 117.0, 116.0, 75, -1.2),
            // 20 pt (ppem 167): lpDx 166 at non-45, 167 at 45 (standalone / faces / yu / fresh-8)
            ("20pt 15 (lpDx 166)", 167.0, 166.0, 15, -1.6),
            ("20pt 30 (lpDx 166)", 167.0, 166.0, 30, -1.8),
            ("20pt 45 (lpDx 167)", 167.0, 167.0, 45, -0.2),
            ("20pt 60 (lpDx 166)", 167.0, 166.0, 60, -2.2),
            ("20pt 75 (lpDx 166)", 167.0, 166.0, 75, -1.6),
        ];
        for &(label, ppem, want_lpdx, rot, excel_tc_px) in cases {
            let lpdx = super::turned_lpdx_px(ppem, rot);
            assert_eq!(lpdx, want_lpdx, "{label}: turned_lpdx_px({ppem}, {rot})");
            let step = super::oblique_step_px(lpdx, rot);
            // Excel's PDF writes `Tc` in 0.2 printer-pixel steps: `floor((step - ppem) * 5) / 5`.
            let tc_px = ((step - ppem) * 5.0).floor() / 5.0;
            assert!((tc_px - excel_tc_px).abs() < 1e-4, "{label}: got tc={tc_px:.2} px (step={step:.4}), excel={excel_tc_px:.2} px");
            // Same in 91..=179 (rot + 90):
            let lpdx_down = super::turned_lpdx_px(ppem, rot + 90);
            assert_eq!(lpdx_down, want_lpdx, "{label} (+90): turned_lpdx_px");
            let step_down = super::oblique_step_px(lpdx_down, rot + 90);
            assert!((step_down - step).abs() < 1e-6, "{label} (+90): {step_down} vs {step}");
        }
        // E_EMF1 follow-up unseen sizes (12, 13, 15, 16, 18 pt at 15 and 45 deg, fresh Excel per cell) and GDI sweep boundary (108..=116 unchanged, 117..=300 shortened by 1).
        for &(ppem, non45_lpdx) in &[
            (100.0f32, 100.0f32), (108.0, 108.0), (109.0, 109.0), (115.0, 115.0), (116.0, 116.0),
            (117.0, 116.0), (120.0, 119.0), (125.0, 124.0), (133.0, 132.0), (150.0, 149.0),
            (167.0, 166.0), (200.0, 199.0), (250.0, 249.0), (300.0, 299.0),
        ] {
            for rot in [15u8, 30, 60, 75, 105, 120, 150, 165] {
                assert_eq!(super::turned_lpdx_px(ppem, rot), non45_lpdx, "boundary ppem={ppem} rot={rot}");
            }
            // All multiples of 45 degrees (0 = 0 deg, 45 = +45 deg, 90 = +90 deg, 135 = -45 deg, 180 = -90 deg) keep `own_px` unchanged.
            for rot in [0u8, 45, 90, 135, 180] {
                assert_eq!(super::turned_lpdx_px(ppem, rot), ppem, "multiple-of-45 ppem={ppem} rot={rot}");
            }
        }
        // Right angles (90 and 180) keep the advance unchanged through both `turned_lpdx_px` and `oblique_step_px`.
        for rot in [90u8, 180] {
            for ppem in [67.0f32, 88.0, 92.0, 116.0, 117.0, 167.0, 250.0] {
                assert_eq!(super::oblique_step_px(super::turned_lpdx_px(ppem, rot), rot), ppem, "rot {rot} ppem {ppem}");
            }
        }
        // f32 asymmetry check: 30 degrees and 60 degrees differ for even lpDx (sinf(30) == 0.5, cosf(60) < 0.5).
        assert!(super::oblique_step_px(92.0, 30) > super::oblique_step_px(92.0, 60) + 0.4);
        // E_EMF2(a): 90/180 degree side padding without the 8 px grid line equals `ceil(digit_px / 4)` for all 18 measured points.
        let emf2a: &[(&str, u32, u32)] = &[
            ("Arial 11", 51, 13), ("Arial 14", 65, 17), ("Arial 20", 93, 24),
            ("Calibri 11", 47, 12), ("Calibri 14", 59, 15), ("Calibri 20", 85, 22),
            ("Meiryo 11", 57, 15), ("Meiryo 14", 73, 19), ("Meiryo 20", 104, 26),
            ("Yu Gothic 11", 51, 13), ("Yu Gothic 14", 65, 17), ("Yu Gothic 20", 93, 24),
            ("Yu Mincho 11", 49, 13), ("Yu Mincho 14", 62, 16), ("Yu Mincho 20", 89, 23),
            ("MS Mincho 11", 46, 12), ("MS Mincho 14", 59, 15), ("MS Mincho 20", 84, 21),
        ];
        for &(label, digit_px, want_pad_px) in emf2a {
            let got = (f64::from(digit_px) / 4.0).ceil() as u32;
            assert_eq!(got, want_pad_px, "E_EMF2(a) {label}");
        }
        // A8-3 (tasks/doc/test-design/issue-189-stage2.md): G1 Excel 365 PDF `Tc` measurements
        // (`test/fixtures/office-truth/189-turned-a8/excel-a8.pdf` & `excel-a8-g1-45.pdf`, 0.12 pt = 1 printer px)
        // across 113..=119 px via page scaling (14 pt x 97/98/100/101/102% and 14.5 pt x 96% = 116 px).
        let a8_g1: &[(&str, f32, u8, f32, f32)] = &[
            ("G1 14pt 97% 30deg (113px)", 113.0, 30, 113.0, -1.0),
            ("G1 14pt 98% 30deg (114px)", 114.0, 30, 114.0, -0.8),
            ("G1 14.5pt 96% 30deg (116px)", 116.0, 30, 116.0, -0.4),
            ("G1 14pt 100% 30deg (117px)", 117.0, 30, 116.0, -1.4),
            ("G1 14pt 101% 30deg (118px)", 118.0, 30, 117.0, -1.6),
            ("G1 14pt 102% 30deg (119px)", 119.0, 30, 118.0, -1.2),
            ("G1 14pt 100% 45deg (117px)", 117.0, 45, 117.0, -1.2),
            ("G1 14pt 101% 45deg (118px)", 118.0, 45, 118.0, -0.8),
            ("G1 14pt 102% 45deg (119px)", 119.0, 45, 119.0, -0.4),
        ];
        for &(label, ppem, rot, want_lpdx, excel_tc_px) in a8_g1 {
            let lpdx = super::turned_lpdx_px(ppem, rot);
            assert_eq!(lpdx, want_lpdx, "A8-3 {label}: turned_lpdx_px");
            let step = super::oblique_step_px(lpdx, rot);
            let tc_px = ((step - ppem) * 5.0).floor() / 5.0;
            assert!((tc_px - excel_tc_px).abs() < 1e-4, "A8-3 {label}: tc={tc_px:.2} vs excel={excel_tc_px:.2}");
        }
        // Printed TA_TOP -> baseline horizontal component is truncated toward zero in 600 dpi printer pixels:
        // positive for 1..=89 deg (sin < 0), negative for 91..=179 deg (sin > 0), and exact at 90/180 deg.
        let left_for = |printed: bool, rotation: u8, glyph_top: f32| {
            let cell = CellText {
                runs: None, phonetic: None, checkbox: None, printed, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
                text: "かきくけ".into(), kind: CellKind::Text, general: None,
                style: CellStyle { align: CellAlign::Right, vertical: ibis_doc_model::CellVerticalAlign::Bottom, rotation, font_size: 1050, ..Default::default() },
                font: CellFont {
                    advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1.,
                    ascent: 0.859375, descent: 0.140625, rise: 0.859375, leading: 0.0,
                    win_ascent: glyph_top, glyph_top,
                    runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default(),
                },
                rect: (0., 0., 120., 100.), spans: [(0., 120.); 3], row_gap: None, row_below: None,
            };
            let measure = |t: &str, _: &gpui_kit::Font, _: Advances, size: f32| t.chars().count() as f32 * size;
            let mut out = Vec::new();
            text_items(&cell, 1., &measure, &mut out);
            out[0].left
        };
        let unit = 72.0f32 / 600.0;
        let a = 0.859375f32 * 10.5;
        let ppem = (10.5f64 * 600.0 / 72.0).round();
        let ta_px = (0.859375f64 * ppem + ppem / 64.0 - 1.0 / 32.0).ceil() as f32;
        for rotation in [15u8, 45, 75, 90, 105, 135, 165, 180] {
            let deg = if rotation <= 90 { -(rotation as f32) } else { (rotation - 90) as f32 };
            let sin = deg.to_radians().sin();
            let got_print = left_for(true, rotation, 0.859375) - left_for(true, rotation, 0.0);
            let want_print = a * sin + (-ta_px * sin).trunc() * unit;
            assert!((got_print - want_print).abs() < 1e-4, "printed rot={rotation}: got={got_print} want={want_print}");
            let got_screen = left_for(false, rotation, 0.859375) - left_for(false, rotation, 0.0);
            let want_screen = a * sin - ta_px * unit * sin;
            assert!((got_screen - want_screen).abs() < 1e-4, "screen rot={rotation}: got={got_screen} want={want_screen}");
        }
    }

    /// GitHub issue #189: a printed turned text sits `WIN_GRID_ABOVE_LINE_CENTRE_PT` further left than the screen's, at every angle and alignment, because its room across the cell is counted from the
    /// grid line, the left edge of the printed line's pixels (Excel 365 for Windows' PDFs: ＭＳ 明朝 and Meiryo turned 15 to 180 degrees were 0.45 pt too far right). Only Windows' Excel has that line.
    #[cfg(windows)]
    #[test]
    fn a_printed_turned_text_is_counted_from_the_grid_line_at_every_angle_and_alignment() {
        let at = |printed: bool, rotation: u8, align: CellAlign| {
            let cell = CellText { runs: None, phonetic: None, checkbox: None, printed, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
                text: "かきくけ".into(), kind: CellKind::Text, general: None,
                style: CellStyle { align, vertical: ibis_doc_model::CellVerticalAlign::Center, rotation, font_size: 1050, ..Default::default() },
                font: CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.859, descent: 0.141, rise: 0.859, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
                rect: (0., 0., 84.6, 80.), spans: [(0., 84.6); 3], row_gap: None, row_below: None,
            };
            let measure = |t: &str, _: &gpui_kit::Font, _: Advances, size: f32| t.chars().count() as f32 * size;
            let mut out = Vec::new();
            text_items(&cell, 1., &measure, &mut out);
            out[0].left
        };
        for rotation in [15u8, 45, 90, 135, 180] {
            for align in [CellAlign::General, CellAlign::Left, CellAlign::Center, CellAlign::Right] {
                let moved = at(true, rotation, align) - at(false, rotation, align);
                assert!((moved + super::WIN_GRID_ABOVE_LINE_CENTRE_PT).abs() < 1e-3, "rotation {rotation} {align:?}: the printed text moves {moved}");
            }
        }
    }

    /// GitHub issue #305: wrapped lines are a standard row of the typeface apart, not a table's per-typeface multiple of the size (Microsoft Excel 365 for Windows, 11 pt: the
    /// screen's pitch in pixels of 96 dpi measured on the window, the PDF's in pixels of 600 dpi: 游ゴシック 25 / 154, Meiryo 25 / 152, Arial 19 / 114, Calibri 20 / 121,
    /// ＭＳ ゴシック 18 / 102, Georgia 19 / 113, Tahoma 19 / 119). Only where GDI measures the typeface (Windows). Laid out at Excel's 100 % (4/3 of a pixel to the point): at
    /// other zooms the screen's row is that row times the zoom rounded to whole pixels (`issue305_screen`, T9 to T13).
    #[cfg(windows)]
    #[test]
    fn wrapped_lines_are_a_standard_row_of_the_typeface_apart() {
        let cases = [("游ゴシック", 25.0, 154.0), ("Meiryo", 25.0, 152.0), ("Arial", 19.0, 114.0), ("Calibri", 20.0, 121.0), ("ＭＳ ゴシック", 18.0, 102.0), ("Georgia", 19.0, 113.0), ("Tahoma", 19.0, 119.0)]; // i18n-ok (typeface names)
        for (name, screen, printer) in cases {
            for (printed, want) in [(false, screen), (true, printer * 72.0 / 600.0 * 4.0 / 3.0)] {
                let cell = CellText { runs: None, phonetic: None, checkbox: None, printed, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
                    text: "abc
def
ghi".into(), kind: CellKind::Text, general: None,
                    style: CellStyle { wrap: true, font: Some(name.into()), font_size: 1100, ..Default::default() },
                    font: CellFont { advances: None, font: font(name), plain: font(name), latin_scale: 1., ascent: 0.9, descent: 0.3, rise: 0.9, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
                    rect: (0., 0., 100., 200.), spans: [(0., 100.); 3], row_gap: None, row_below: None,
                };
                let measure = |t: &str, _: &gpui_kit::Font, _: Advances, size: f32| t.chars().count() as f32 * size * 0.5;
                let mut out = Vec::new();
                text_items(&cell, 4.0 / 3.0, &measure, &mut out);
                assert_eq!(out.len(), 3, "{name}");
                let pitch = out[1].baseline - out[0].baseline;
                assert!((pitch - want).abs() < 0.01, "{name} printed {printed}: the lines are {pitch} px apart, Excel's {want}");
            }
        }
    }

    /// The same at 14 pt (Microsoft Excel 365's PDF, the pitch in pixels of 600 dpi: 游ゴシック 192, Meiryo 190, Arial 143, Calibri 150, ＭＳ ゴシック 127, UD デジタル 教科書体 N 143, Georgia 141, Tahoma 149).
    #[cfg(windows)]
    #[test]
    fn wrapped_lines_are_a_standard_row_of_the_typeface_apart_at_14_pt() {
        let cases = [("游ゴシック", 192.0), ("Meiryo", 190.0), ("Arial", 143.0), ("Calibri", 150.0), ("ＭＳ ゴシック", 127.0), ("UD デジタル 教科書体 NP", 143.0), ("Georgia", 141.0), ("Tahoma", 149.0)]; // i18n-ok (typeface names)
        for (name, printer) in cases {
            let cell = CellText { runs: None, phonetic: None, checkbox: None, printed: true, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
                text: "abc
def
ghi".into(), kind: CellKind::Text, general: None,
                style: CellStyle { wrap: true, font: Some(name.into()), font_size: 1400, ..Default::default() },
                font: CellFont { advances: None, font: font(name), plain: font(name), latin_scale: 1., ascent: 0.9, descent: 0.3, rise: 0.9, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
                rect: (0., 0., 100., 200.), spans: [(0., 100.); 3], row_gap: None, row_below: None,
            };
            let measure = |t: &str, _: &gpui_kit::Font, _: Advances, size: f32| t.chars().count() as f32 * size * 0.5;
            let mut out = Vec::new();
            text_items(&cell, 1., &measure, &mut out);
            let pitch = out[1].baseline - out[0].baseline;
            assert!((pitch - printer * 72.0 / 600.0).abs() < 0.01, "{name}: the lines are {pitch} pt apart, Excel's {}", printer * 72.0 / 600.0);
        }
    }

    /// GitHub issue #305 (A9): the wrapped text of a printed cell stops `2 * ceil(digit / 4) + 6` pixels of the printer short of the column's width, `digit` the widest digit of its font at its size
    /// (Microsoft Excel 365's PDFs of 游ゴシック 9, 10, 10.5, 11, 12 and 14 pt kana in columns of 10 to 30 characters: 28 to 29, 26 to 30, 31 to 33, 31 to 34, 33 to 34, 40 to 41 pixels). A column
    /// of `a9.xlsx` (游ゴシック 11, 18.625 wide in the file: 950 pixels) takes 9 kana of 92 pixels, not 10 (which the 21 pixels it was given took).
    #[cfg(windows)]
    #[test]
    fn issue305_a9_printed_wrap_room_follows_the_digit_of_the_font() {
        for (pt, want) in [(9.0, 28.0), (10.0, 30.0), (10.5, 32.0), (11.0, 32.0), (12.0, 34.0), (14.0, 40.0)] {
            let got = super::printed_text_room_padding_pt(Some("游ゴシック"), (pt * 100.0f64) as u32) * 600.0 / 72.0; // i18n-ok (typeface name)
            assert!((got - want).abs() < 0.01, "{pt} pt: {got} pixels, Excel's {want}");
        }
        let kana = |chars: usize| "あ".repeat(chars); // i18n-ok (test data)
        let cell = CellText { runs: None, phonetic: None, checkbox: None, printed: true, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
            text: kana(14), kind: CellKind::Text, general: None,
            style: CellStyle { wrap: true, font: Some("游ゴシック".into()), font_size: 1104, ..Default::default() }, // i18n-ok (typeface name)
            font: CellFont { advances: None, font: font("游ゴシック"), plain: font("游ゴシック"), latin_scale: 1., ascent: 0.9, descent: 0.3, rise: 0.9, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() }, // i18n-ok (typeface name)
            rect: (0., 0., 950.0 * 72.0 / 600.0, 200.), spans: [(0., 100.); 3], row_gap: None, row_below: None,
        };
        let measure = |t: &str, _: &gpui_kit::Font, _: Advances, size: f32| t.chars().count() as f32 * size;
        let mut out = Vec::new();
        text_items(&cell, 1., &measure, &mut out);
        assert_eq!(out[0].pieces.iter().map(|p| p.text.chars().count()).sum::<usize>(), 9, "the first line of 950 pixels less 32 holds 9 kana of 92 pixels");
    }

    /// GitHub issue #75: text set to "distributed" (均等割り付け) is laid out as one piece a character and spread over the
    /// cell's width (it was set as centred text, close together).
    #[test]
    fn distributed_text_spreads_over_the_cells_width() {
        let cell = CellText { runs: None, phonetic: None, checkbox: None, printed: false, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
            text: "家族手当制度がある".into(), kind: CellKind::Text, general: None,
            style: CellStyle { align: CellAlign::Distributed, font_size: 1000, ..Default::default() },
            font: CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.8, descent: 0.2, rise: 0.8, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
            rect: (0., 0., 200., 20.), spans: [(0., 200.); 3], row_gap: None, row_below: None,
        };
        let measure = |t: &str, _: &gpui_kit::Font, _: Advances, _: f32| t.chars().count() as f32 * 10.;
        let mut out = Vec::new();
        text_items(&cell, 1., &measure, &mut out);
        assert_eq!(out.len(), 1);
        let item = &out[0];
        assert_eq!(item.align, CellAlign::Distributed);
        assert_eq!(item.pieces.len(), 9, "one piece a character");
        let total: f32 = item.pieces.iter().map(|p| measure(&p.text, &item.font, None, p.size)).sum();
        let (x, gap) = super::compute_text_x(item.align, item.left, item.right, total, item.pieces.len(), false, 0, false, 1.);
        // Nine characters of 10 in a cell of 200 (less its padding): the room between them is shared.
        assert!(gap > 1.0, "the characters are not spread (gap {gap})");
        let end = x + total + gap * 8.0;
        assert!((end - item.right).abs() < 0.01, "the last character ends at the cell's right padding: {end} vs {}", item.right);
    }

    #[test]
    fn vertical_justify_places_single_line_at_top_and_spreads_multiple_lines() {
        use ibis_doc_model::CellVerticalAlign;
        let make = |text: &str| CellText { runs: None, phonetic: None, checkbox: None, printed: false, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
            text: text.into(), kind: CellKind::Text, general: None,
            style: CellStyle { vertical: CellVerticalAlign::Justify, wrap: true, font_size: 1000, ..Default::default() },
            font: CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.8, descent: 0.2, rise: 0.8, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
            rect: (0., 0., 100., 60.), spans: [(0., 100.); 3], row_gap: None, row_below: None,
        };
        let measure = |t: &str, _: &gpui_kit::Font, _: Advances, _: f32| t.chars().count() as f32 * 5.;
        // The first line's top: half the padding and the top shift; its
        // baseline the ascent (8) below. Three lines spread over the rest.
        // (On the next whole point, as Excel prints a baseline.)
        let first = (super::CELL_PADDING_PT * 0.5 + super::TEXT_SHIFT_TOP_PT + 8. - 1e-3_f32).ceil();
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        let mut out = Vec::new(); text_items(&make("A"), 1., &measure, &mut out);
        assert!(near(out[0].baseline, first), "{}", out[0].baseline);
        let mut out = Vec::new(); text_items(&make("A\nB\nC"), 1., &measure, &mut out);
        assert_eq!(out.len(), 3); assert!(near(out[0].baseline, first));
        assert!(near(out[1].baseline, first + 24.)); assert!(near(out[2].baseline, first + 48.));
    }

    #[test]
    fn vertical_distributed_places_single_line_at_center_and_spreads_multiple_lines() {
        use ibis_doc_model::CellVerticalAlign;
        let make = |text: &str| CellText { runs: None, phonetic: None, checkbox: None, printed: false, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
            text: text.into(), kind: CellKind::Text, general: None,
            style: CellStyle { vertical: CellVerticalAlign::Distributed, wrap: true, font_size: 1000, ..Default::default() },
            font: CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.8, descent: 0.2, rise: 0.8, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
            rect: (0., 0., 100., 60.), spans: [(0., 100.); 3], row_gap: None, row_below: None,
        };
        let measure = |t: &str, _: &gpui_kit::Font, _: Advances, _: f32| t.chars().count() as f32 * 5.;
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        let mut out = Vec::new(); text_items(&make("A"), 1., &measure, &mut out);
        assert!(near(out[0].baseline, 33.), "{}", out[0].baseline);
        // (On the next whole point, as Excel prints a baseline.)
        let first = (super::CELL_PADDING_PT * 0.5 + super::TEXT_SHIFT_TOP_PT + 8. - 1e-3_f32).ceil();
        let mut out = Vec::new(); text_items(&make("A\nB\nC"), 1., &measure, &mut out);
        assert_eq!(out.len(), 3); assert!(near(out[0].baseline, first));
        assert!(near(out[1].baseline, first + 24.)); assert!(near(out[2].baseline, first + 48.));
    }

    /// #458 T20 W2 (Excel 365): an unwrapped text with a line break in a row too low for two lines, centred, keeps both lines (the cell cuts
    /// them): the block of the two is in the middle, the first line partly over the top. Wrapped, the second line, under the bottom, is dropped.
    #[test]
    fn unwrapped_lines_in_a_low_row_are_all_placed_and_centred() {
        use ibis_doc_model::CellVerticalAlign;
        let make = |wrap: bool| CellText { runs: None, phonetic: None, checkbox: None, printed: false, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
            text: "A\nB".into(), kind: CellKind::Text, general: None,
            style: CellStyle { vertical: CellVerticalAlign::Center, wrap, font_size: 1000, ..Default::default() },
            font: CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.8, descent: 0.2, rise: 0.8, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
            rect: (0., 0., 100., 10.), spans: [(0., 100.); 3], row_gap: None, row_below: None,
        };
        let measure = |t: &str, _: &gpui_kit::Font, _: Advances, _: f32| t.chars().count() as f32 * 5.;
        let mut out = Vec::new(); text_items(&make(false), 1., &measure, &mut out);
        assert_eq!(out.len(), 2, "both lines");
        let middle = (out[0].baseline + out[1].baseline) / 2.0 - 8.0 + 10.0 / 2.0;
        assert!((middle - 5.0).abs() < 1.0, "the block of the two lines is in the middle of the cell: {} {}", out[0].baseline, out[1].baseline);
        let mut out = Vec::new(); text_items(&make(true), 1., &measure, &mut out);
        assert_eq!(out.len(), 1, "wrapped, the line under the bottom is dropped");
    }

    #[test]
    fn fill_continues_only_through_adjacent_empty_fill_cells() {
        use ibis_doc_model::{Sheet, SheetCell, CellValue, CellRange};
        let mut sheet = Sheet::default();
        sheet.styles = vec![CellStyle::default(), CellStyle { align: CellAlign::Fill, ..Default::default() }];
        for column in 0..7 {
            let text = if column == 0 { "AB" } else { "" };
            sheet.put_cell(0, column, Some(SheetCell { runs: None, phonetic: None, row: 0, column, value: if text.is_empty() { CellValue::Empty } else { CellValue::Text(text.into()) }, text: text.into(), kind: if text.is_empty() { CellKind::Empty } else { CellKind::Text }, formula: None, style: 1 }));
        }
        assert_eq!(fill_sources(&sheet, &sheet.cells).len(), 6);
        sheet.cells[3].style = 0;
        let sources = fill_sources(&sheet, &sheet.cells); assert_eq!(sources.len(), 2); assert!(!sources.contains_key(&(0, 4)));
        sheet.cells[3].style = 1; sheet.cells[2].formula = Some("IF(TRUE,\"\",1)".into());
        assert_eq!(fill_sources(&sheet, &sheet.cells).len(), 1);
        sheet.cells[2].formula = None;
        sheet.merges.push(CellRange { first_row: 0, last_row: 0, first_column: 1, last_column: 2 });
        assert!(fill_sources(&sheet, &sheet.cells).is_empty());
    }

    /// #249: the empty cells of a column that has a style of its own (`<col style>`) show it where no one wrote a cell, up to the last column asked for, and the sheet's own cells are not
    /// replaced.
    #[test]
    fn the_empty_cells_of_a_styled_column_show_its_style() {
        use super::{column_style_cells, LayoutContext, Part};
        use ibis_doc_model::{CellValue, Sheet, SheetCell};
        let mut sheet = Sheet::default();
        sheet.styles = vec![CellStyle::default(), CellStyle::default()];
        sheet.put_cell(0, 0, Some(SheetCell { runs: None, phonetic: None, row: 0, column: 0, value: CellValue::Empty, text: String::new(), kind: CellKind::Empty, formula: None, style: 0 }));
        sheet.put_cell(0, 2, Some(SheetCell { runs: None, phonetic: None, row: 0, column: 2, value: CellValue::Empty, text: String::new(), kind: CellKind::Empty, formula: None, style: 0 }));
        *sheet.column_styles = vec![(2, 16_383, 1)];
        let context = |to: u32| LayoutContext { print: true, print_scale: 1.0, breaks: Default::default(), fonts: Vec::new(), sheets: Default::default(), images: Default::default(), column_style_to: std::cell::Cell::new(to) };
        assert!(column_style_cells(&sheet, Part::All, &context(0), &sheet.cells).is_none(), "nothing asked for");
        let all = column_style_cells(&sheet, Part::All, &context(4), &sheet.cells).expect("cells added");
        // Row 0: the cell the sheet has at C keeps style 0; D and E are added with style 1; row 0 only (the sheet has one row).
        assert_eq!(all.iter().map(|c| (c.row, c.column, c.style)).collect::<Vec<_>>(), vec![(0, 0, 0), (0, 2, 0), (0, 3, 1), (0, 4, 1)]);
        assert_eq!(sheet.cells.len(), 2, "the sheet's own cells are not touched");
    }

    #[test]
    fn wrapped_text_keeps_its_parts_on_each_line() {
        use ibis_doc_model::CellRun;
        let run = |t: &str, bold: bool| CellRun { text: t.into(), font: None, size: None, bold: Some(bold), italic: None, underline: None, strike: None, color: None };
        let runs = vec![run("AAAA BBBB ", true), run("CCCC DDDD", false)];
        let cell = CellText { runs: Some(std::sync::Arc::new(runs.clone())), phonetic: None, checkbox: None, printed: false, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
            text: "AAAA BBBB CCCC DDDD".into(), kind: CellKind::Text, general: None,
            style: CellStyle { wrap: true, font_size: 1000, ..Default::default() },
            font: CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.8, descent: 0.2, rise: 0.8, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
            rect: (0., 0., 60., 100.), spans: [(0., 100.); 3], row_gap: None, row_below: None,
        };
        let measure = |t: &str, _: &gpui_kit::Font, _: Advances, _: f32| t.chars().count() as f32 * 5.;
        let mut out = Vec::new(); text_items(&cell, 1., &measure, &mut out);
        assert!(out.len() >= 2, "wrapped onto lines");
        let text_of = |i: usize| out[i].pieces.iter().map(|p| p.text.as_str()).collect::<String>();
        assert!(out.iter().all(|t| t.pieces.iter().all(|p| p.run.is_some())), "every piece is in a part's font");
        assert!(text_of(0).starts_with("AAAA"));
        let bold = |i: usize| out[i].pieces.iter().map(|p| p.run.as_ref().unwrap().font.weight == gpui_kit::FontWeight::BOLD).collect::<Vec<_>>();
        assert!(bold(0).iter().all(|&b| b), "the first line is in the bold part");
        assert!(bold(out.len() - 1).iter().all(|&b| !b), "the last line is in the plain part");
        assert_eq!(super::runs_between(&runs, 5, 12).iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["BBBB ", "CC"]);
    }

    #[test]
    fn fill_repeats_complete_entries_and_clips_long_entries() {
        let make = |text: &str| CellText { runs: None, phonetic: None, checkbox: None, printed: false, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
            text: text.into(), kind: CellKind::Text, general: None,
            style: CellStyle { align: CellAlign::Fill, font_size: 1000, ..Default::default() },
            font: CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.8, descent: 0.2, rise: 0.8, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
            rect: (0., 0., 34., 20.), spans: [(0., 100.); 3], row_gap: None, row_below: None,
        };
        let measure = |t: &str, _: &gpui_kit::Font, _: Advances, _: f32| t.chars().count() as f32 * 5.;
        let mut out = Vec::new(); text_items(&make("AB"), 1., &measure, &mut out);
        assert_eq!(out[0].pieces.iter().map(|p| p.text.as_str()).collect::<String>(), "ABABAB");
        assert_eq!(out[0].clip.2, 34.);
        let mut out = Vec::new(); text_items(&make("ABCDEFGHIJ"), 1., &measure, &mut out);
        assert_eq!(out[0].pieces.iter().map(|p| p.text.as_str()).collect::<String>(), "ABCDEFGHIJ");
        assert_eq!(out[0].clip.2, 34., "fill cannot flow into an adjacent cell");
        let mut wrapped = make("ABCDEFGHIJ"); wrapped.style.wrap = true;
        let mut out = Vec::new(); text_items(&wrapped, 1., &measure, &mut out);
        assert_eq!(out.len(), 1, "fill ignores wrapping, as Office renders the entry on one line");
    }

    #[test]
    fn bands_find_each_item_once() {
        let h = Bands::HEIGHT;
        // A short item in the first band, a tall one over three, one in the third.
        let bands = Bands::new([(0.0, 10.0, 5.0, 5.0), (0.0, 0.0, 5.0, h * 2.5), (0.0, h * 2.2, 5.0, 5.0)].into_iter());
        assert_eq!(bands.find(0.0, h * 3.0), vec![0, 1, 2]);
        assert_eq!(bands.find(h * 2.0, h * 2.9), vec![1, 2]);
        assert_eq!(bands.find(h * 1.1, h * 1.2), vec![1]);
        assert!(bands.find(h * 9.0, h * 10.0).is_empty());
    }

    #[test]
    fn draw_contiguous_borders_merges_identical_adjacent_borders() {
        use super::{draw_contiguous_borders, Quad};
        use ibis_doc_model::{Border, BorderLine, Rgb};

        let border = Border { line: BorderLine::Thin, color: Rgb(0x000000) };
        let coords = [0.0, 50.0, 100.0, 150.0];
        let mut quads: Vec<Quad> = Vec::new();

        // Columns 0, 1, 2 all have the same border.
        draw_contiguous_borders(
            0,
            2,
            |c| coords[c as usize],
            |_| Some(border),
            true,
            false,
            10.0,
            1.0,
            &mut quads,
        );

        // Should produce exactly one merged quad from 0.0 to 150.0.
        assert_eq!(quads.len(), 1);
        let q = &quads[0];
        assert_eq!(q.rect.1, 10.0 - 1.0); // a 1 pt line ends on the grid line: [at - 1, at]
        assert!((q.rect.0 - 0.0).abs() < 1e-3);
        assert!((q.rect.2 - 150.0).abs() < 1e-3);
    }

    #[test]
    fn draw_contiguous_borders_splits_differing_borders_and_handles_gaps() {
        use super::{draw_contiguous_borders, Quad};
        use ibis_doc_model::{Border, BorderLine, Rgb};

        let b1 = Border { line: BorderLine::Thin, color: Rgb(0x111111) };
        let b2 = Border { line: BorderLine::Double, color: Rgb(0x222222) };
        let coords = [0.0, 50.0, 100.0, 150.0, 200.0];
        let mut quads: Vec<Quad> = Vec::new();

        // Col 0: b1, Col 1: None (gap), Col 2: b2, Col 3: b2
        draw_contiguous_borders(
            0,
            3,
            |c| coords[c as usize],
            |c| [Some(b1), None, Some(b2), Some(b2)][c as usize],
            true,
            false,
            20.0,
            1.0,
            &mut quads,
        );

        // Col 0 produces 1 quad (b1).
        // Col 1 produces 0 quads.
        // Col 2..=3 produces 2 quads (b2 is Double).
        assert_eq!(quads.len(), 3);
        assert!((quads[0].rect.0 - 0.0).abs() < 1e-3);
        assert!((quads[0].rect.2 - 50.0).abs() < 1e-3);
        assert_eq!(quads[1].rect.0, 100.0);
        assert_eq!(quads[1].rect.2, 100.0);
        assert_eq!(quads[2].rect.0, 100.0);
        assert_eq!(quads[2].rect.2, 100.0);
    }

    #[test]
    fn push_segmented_line_skips_cutouts_and_merges_overlaps() {
        use super::{push_segmented_line, Quad};
        use gpui_kit::hsla;

        let color = hsla(0.0, 0.0, 0.0, 1.0);

        // Test 1: No cutouts
        let mut quads: Vec<Quad> = Vec::new();
        push_segmented_line(true, 10.0, 1.0, 100.0, vec![], color, &mut quads);
        assert_eq!(quads.len(), 1);
        assert_eq!(quads[0].rect, (0.0, 10.0, 100.0, 1.0));

        // Test 2: Two cutouts (20..40, 60..80) along total_len = 100.0
        let mut quads: Vec<Quad> = Vec::new();
        push_segmented_line(false, 5.0, 1.0, 100.0, vec![(20.0, 40.0), (60.0, 80.0)], color, &mut quads);
        assert_eq!(quads.len(), 3);
        assert_eq!(quads[0].rect, (5.0, 0.0, 1.0, 20.0));
        assert_eq!(quads[1].rect, (5.0, 40.0, 1.0, 20.0));
        assert_eq!(quads[2].rect, (5.0, 80.0, 1.0, 20.0));

        // Test 3: Overlapping cutouts (10..40, 30..60)
        let mut quads: Vec<Quad> = Vec::new();
        push_segmented_line(true, 15.0, 1.0, 100.0, vec![(10.0, 40.0), (30.0, 60.0)], color, &mut quads);
        assert_eq!(quads.len(), 2);
        assert_eq!(quads[0].rect, (0.0, 15.0, 10.0, 1.0));
        assert_eq!(quads[1].rect, (60.0, 15.0, 40.0, 1.0));
    }

    #[test]
    fn centred_text_sits_on_the_cells_middle_at_a_whole_point() {
        use super::{compute_text_x, TEXT_LEFT_OFFSET_PX, TEXT_PAD_LEFT_PT, TEXT_PAD_NUM_LEFT_PT, TEXT_PAD_RIGHT_PT};
        let make = |text: &str, kind: CellKind, align: CellAlign| CellText { runs: None, phonetic: None, checkbox: None, printed: false, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
            text: text.into(), kind, general: None,
            style: CellStyle { align, font_size: 1000, ..Default::default() },
            font: CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.8, descent: 0.2, rise: 0.8, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
            rect: (10., 0., 110., 20.), spans: [(10., 110.); 3], row_gap: None, row_below: None,
        };
        let measure = |t: &str, _: &gpui_kit::Font, _: Advances, _: f32| t.chars().count() as f32 * 5.;
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        let x_of = |c: CellText| {
            let mut out = Vec::new();
            text_items(&c, 1., &measure, &mut out);
            compute_text_x(out[0].align, out[0].left, out[0].right, 30., 1, false, out[0].rotation, false, 1.).0
        };
        let start = 10. + TEXT_PAD_LEFT_PT + TEXT_LEFT_OFFSET_PX;
        let end = 110. - TEXT_PAD_RIGHT_PT;
        assert!(near(x_of(make("ABCDEF", CellKind::Text, CellAlign::Left)), start));
        assert!(near(x_of(make("ABCDEF", CellKind::Text, CellAlign::Right)) + 30., end));
        // Centred, text and numbers alike: on the cell's middle, on a whole point.
        assert!(near(x_of(make("ABCDEF", CellKind::Text, CellAlign::Center)), 45.));
        assert!(near(x_of(make("ABCDEF", CellKind::Text, CellAlign::CenterAcross)), 45.));
        let num_start = start + TEXT_PAD_NUM_LEFT_PT;
        assert!(near(x_of(make("123456", CellKind::Number, CellAlign::Left)), num_start));
        assert!(near(x_of(make("123456", CellKind::Number, CellAlign::Center)), 45.));
        assert!(near(compute_text_x(CellAlign::Center, 10., 111., 30., 1, false, 0, false, 1.).0, 45.));
    }

    /// GitHub #189: Excel 365's PDF puts the middle of a stacked (255 degrees) text on the cell's middle (12 fonts and sizes, within 0.11 pt),
    /// not on a whole pixel one point left of it.
    /// GitHub #189: Excel 365's PDFs put the start of a printed text `ceil(digit / 4 + 4)` pixels of 600 dpi from the grid line, the digit being the cell's own font's (12 fonts and sizes).
    /// K0145 / #325: Excel 365's PDF of stacked texts printed at a scale of 0.5018 (fit to a page): the em is a whole number of the printer's pixels (Meiryo UI 8 pt: 33 px = 3.96 pt, where
    /// 8 x 0.5018 is 33.45 px) and the pitch the printer's standard row of the font at that em (Meiryo UI 8 pt 52 px = 6.24 pt, 11 pt 70 px = 8.40 pt, 游ゴシック 11 pt 80 px = 9.60 pt,
    /// ＭＳ ゴシック 11 pt 56 px = 6.72 pt: 96 cells of 4 typefaces and 3 sizes, `scripts/corpus/k325_stacked_cases.py`); at a scale of 1 it is the row of the font as before.
    #[cfg(windows)]
    #[test]
    fn a_stacked_text_printed_at_a_scale_is_sized_and_spaced_in_whole_printer_pixels() {
        let scale = 0.5018_f32;
        for (font, pt, em, pitch) in [("Meiryo UI", 8.0, 3.96, 6.24), ("Meiryo UI", 11.0, 5.52, 8.40), ("Yu Gothic", 11.0, 5.52, 9.60), ("MS Gothic", 11.0, 5.52, 6.72)] {
            let Some((got_em, got_pitch)) = super::scaled_stacked_metrics(font, pt, scale, false) else { return };
            assert!((got_em * scale - em).abs() < 0.005, "{font} {pt}: the em is {} pt on the page, Excel's {em}", got_em * scale);
            assert!((got_pitch * scale - pitch).abs() < 0.005, "{font} {pt}: the pitch is {} pt on the page, Excel's {pitch}", got_pitch * scale);
        }
        // At 100 % it is the printer's row of the font at its size, the em the size rounded to a pixel.
        let (em, pitch) = super::scaled_stacked_metrics("Meiryo UI", 8.0, 1.0, false).unwrap();
        assert!((em - 8.04).abs() < 0.005 && (pitch - 97.0 * 0.12).abs() < 0.005, "{em} {pitch}");
    }

    /// K0145 / #325: a horizontal text printed at a scale is a whole number of the printer's pixels too. Excel 365's PDFs of 6 to 12 pt cells printed at 40 % and 55 % (A4 landscape,
    /// `scripts/corpus/k0145_horizontal.sh`; the em in points of the page, 3 fonts agree): 6 pt at 55 % is 28 px = 3.36 pt, where 6 x 0.55 is 27.5 px.
    #[test]
    fn a_horizontal_text_printed_at_a_scale_is_sized_in_whole_printer_pixels() {
        for (scale, cases) in [(0.4_f32, [(6.0_f32, 2.40_f32), (8.0, 3.24), (9.0, 3.60), (10.0, 3.96), (11.0, 4.44), (12.0, 4.80)]), (0.55, [(6.0, 3.36), (8.0, 4.44), (9.0, 4.92), (10.0, 5.52), (11.0, 6.00), (12.0, 6.60)])] {
            for (pt, em) in cases {
                let got = super::scaled_em(pt, scale) * scale;
                assert!((got - em).abs() < 0.005, "{pt} pt at {scale}: {got} pt on the page, Excel's {em}");
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn printed_text_starts_from_the_digit_of_its_font() {
        for (font, pt, pixels) in [("Arial", 8.0, 14.0), ("Arial", 10.0, 16.0), ("Calibri", 11.0, 16.0), ("Calibri", 14.0, 19.0), ("Calibri", 20.0, 26.0), ("ＭＳ 明朝", 10.5, 15.0), ("ＭＳ 明朝", 14.0, 19.0), ("ＭＳ Ｐゴシック", 11.0, 16.0), ("游ゴシック", 11.0, 17.0), ("メイリオ", 11.0, 19.0)] {
            let size = ((pt as f64 * 600.0 / 72.0).round() * 12.0) as u32;
            let start = super::printed_text_start_pt(Some(font), size);
            assert!((start - pixels * 0.12).abs() < 1e-4, "{font} {pt}: {start} pt, Excel {pixels} px");
        }
    }

    /// K0145 / #325: how many characters a printed stacked column holds, and where its columns break. Excel 365's PDFs (`k325_stacked_cases.py --sizes "Meiryo UI:8" --lengths 19 --scale 100`,
    /// the pitch 11.64 pt = 97 px of 600 dpi): a cell 45 pt high holds 3 (a column breaks before ュ and ー: 2, 3, 3, 3, 3, 3, 2), 100 pt 8 (8, 7, 4: ー does not start the third), 110 pt 9 (9, 9, 1).
    #[test]
    fn a_printed_stacked_column_holds_what_its_height_holds_and_breaks_by_kinsoku() {
        let pitch = 97.0 * 0.12;
        for (height, single, merged) in [(45.0, 3, 3), (65.0, 5, 4), (100.0, 8, 7), (110.0, 9, 8)] {
            assert_eq!(super::printed_stacked_capacity(height, 8.04, pitch, false, 0.0), single, "{height} pt");
            assert_eq!(super::printed_stacked_capacity(height, 8.04, pitch, false, 0.24), single, "{height} pt");
            assert_eq!(super::printed_stacked_capacity(height, 8.04, pitch, true, 0.0), merged, "{height} pt merged");
        }
        // H13 follow-up: a stack is 2 printer pixels higher than its pitches, which a centred or bottom aligned cell must hold and a top aligned one need not (Excel 365's PDFs, printed
        // heights in pixels of 600 dpi: ＭＳ ゴシック 11, row 102; メイリオ 11, row 152; ＭＳ ゴシック 20, row 177).
        for (row, height, top, bottom) in [(102, 102, 1, 0), (102, 107, 1, 1), (102, 204, 2, 1), (102, 209, 2, 2), (152, 153, 1, 0), (152, 158, 1, 1), (152, 300, 1, 1), (152, 306, 2, 2), (177, 532, 3, 2), (177, 538, 3, 3)] {
            let px = |n: i32| n as f32 * 0.12;
            assert_eq!(super::printed_stacked_capacity(px(height), 0.0, px(row), false, 0.0), top, "{row} in {height}, top");
            assert_eq!(super::printed_stacked_capacity(px(height), 0.0, px(row), false, px(2)), bottom, "{row} in {height}, bottom");
        }
        let lines: Vec<String> = "コンシューマープロダクト部門サポート課".chars().map(String::from).collect();
        let counts = |max: usize| super::stacked_chunks(&lines, max).iter().map(|c| c.len()).collect::<Vec<_>>();
        assert_eq!(counts(3), vec![2, 3, 3, 3, 3, 3, 2]);
        assert_eq!(counts(8), vec![8, 7, 4]);
        assert_eq!(counts(9), vec![9, 9, 1]);
        // Nothing to go back over: the column is as long as the cell holds.
        let long: Vec<String> = "ーーーーー".chars().map(String::from).collect();
        assert_eq!(super::stacked_chunks(&long, 2).iter().map(|c| c.len()).collect::<Vec<_>>(), vec![2, 2, 1]);
    }

    #[test]
    fn a_stacked_text_printed_is_centred_in_its_cell() {
        let x = |printed: bool| super::compute_text_x(CellAlign::Center, 10., 111., 10.56, 1, false, 255, printed, 1.).0;
        assert!((x(true) + 10.56 / 2.0 - 60.5).abs() < 1e-3);
        assert_eq!(x(false), ((10f32 + 111. - 10.56) / 2.0 - 1.0).round());
    }

    #[test]
    fn broken_lines_show_unwrapped_as_far_as_the_cell_goes() {
        use ibis_doc_model::CellVerticalAlign;
        // Issue #17: a cell of a text file, its lines broken but not wrapped, shows them one under another.
        let make = |vert: CellVerticalAlign, height: f32| CellText { runs: None, phonetic: None, checkbox: None, printed: false, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
            text: "Line 1\nLine 2\nLine 3\nLine 4".into(),
            kind: CellKind::Text,
            general: None,
            style: CellStyle { vertical: vert, font_size: 1000, ..Default::default() },
            font: CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.8, descent: 0.2, rise: 0.8, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
            rect: (0., 0., 100., height),
            spans: [(0., 100.); 3], row_gap: None, row_below: None,
        };
        let measure = |_: &str, _: &gpui_kit::Font, _: Advances, _: f32| 10.;
        let count = |c: CellText| {
            let mut out = Vec::new();
            text_items(&c, 1., &measure, &mut out);
            out.len()
        };
        assert_eq!(count(make(CellVerticalAlign::Top, 100.)), 4);
        assert_eq!(count(make(CellVerticalAlign::Center, 100.)), 4);
        // A row too low for all of them: all are placed and the cell cuts them (the clip is the cell), as Excel shows the lines of a
        // broken text in a low row (#458 T20 W2).
        let mut out = Vec::new();
        text_items(&make(CellVerticalAlign::Top, 25.), 1., &measure, &mut out);
        assert_eq!(out.len(), 4);
        assert!(out.iter().all(|t| t.clip.1 == 0. && t.clip.3 == 25.), "cut at the cell");
    }

    #[test]
    fn vertical_overflow_places_center_and_bottom_without_clamping_to_top() {
        use ibis_doc_model::CellVerticalAlign;
        let make = |vert: CellVerticalAlign| CellText { runs: None, phonetic: None, checkbox: None, printed: false, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
            text: "Line 1\nLine 2\nLine 3".into(),
            kind: CellKind::Text,
            general: None,
            style: CellStyle {
                vertical: vert,
                font_size: 1000,
                wrap: true,
                ..Default::default()
            },
            font: CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.8, descent: 0.2, rise: 0.8, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
            // Cell height = 15.0, where each line height is 10.0, so 3 lines overflow the cell.
            rect: (0., 0., 100., 15.),
            spans: [(0., 100.); 3], row_gap: None, row_below: None,
        };
        let measure = |_: &str, _: &gpui_kit::Font, _: Advances, _: f32| 10.;
        let baseline_of = |c: CellText| {
            let mut out = Vec::new();
            text_items(&c, 1., &measure, &mut out);
            out[0].baseline
        };

        let top_baseline = baseline_of(make(CellVerticalAlign::Top));
        let center_baseline = baseline_of(make(CellVerticalAlign::Center));
        let bottom_baseline = baseline_of(make(CellVerticalAlign::Bottom));

        // When content overflows vertically, Center sits higher than Top,
        // and Bottom sits even higher than Center, rather than clamping to Top.
        assert!(center_baseline < top_baseline, "center ({center_baseline}) should be higher than top ({top_baseline})");
        assert!(bottom_baseline < center_baseline, "bottom ({bottom_baseline}) should be higher than center ({center_baseline})");
    }

    #[test]
    fn shrink_to_fit_bottom_align_maintains_original_font_size_baseline() {
        use ibis_doc_model::CellVerticalAlign;
        let make = |shrink: bool, text_len: usize| CellText { runs: None, phonetic: None, checkbox: None, printed: false, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
            text: "A".repeat(text_len),
            kind: CellKind::Text,
            general: None,
            style: CellStyle {
                vertical: CellVerticalAlign::Bottom,
                font_size: 1000,
                shrink,
                ..Default::default()
            },
            font: CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.8, descent: 0.2, rise: 0.8, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
            rect: (0., 0., 50., 30.),
            spans: [(0., 50.); 3], row_gap: None, row_below: None,
        };
        let measure = |t: &str, _: &gpui_kit::Font, _: Advances, _: f32| t.chars().count() as f32 * 10.;
        let baseline_of = |c: CellText| {
            let mut out = Vec::new();
            text_items(&c, 1., &measure, &mut out);
            out[0].baseline
        };

        let normal_baseline = baseline_of(make(false, 1));
        let shrink_baseline = baseline_of(make(true, 10));

        let diff = (normal_baseline - shrink_baseline).abs();
        assert!(
            diff < 1e-4,
            "shrunk text baseline ({shrink_baseline}) should match normal font size baseline ({normal_baseline}), diff: {diff}"
        );
    }

    /// The reading is drawn in the size of the font the string's `phoneticPr/@fontId` names, each part from the left of the character it
    /// stands over (`sb`), with no space between its characters and without moving parts that overlap, and its baseline a distance
    /// above the text's that depends on the text's font alone (Microsoft Excel 365's PDF: `tasks/doc/m121-xlsx-phonetic.md`).
    #[test]
    fn ruby_phonetic_parts_start_at_their_character_and_rise_by_the_texts_font() {
        let items = |parts: Vec<(&str, usize)>, size_pt: f32| {
            let cell = CellText {
                runs: None,
                phonetic: Some(crate::sheet_view::CellPhonetic { parts: parts.into_iter().map(|(t, s)| (t.to_string(), s)).collect(), font: None, size_pt: Some(size_pt) }),
                checkbox: None,
                printed: false,
                text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
                text: "東京都庁".into(),
                kind: CellKind::Text,
                general: None,
                style: CellStyle { font_size: 1100, align: CellAlign::Left, ..Default::default() },
                font: CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.8, descent: 0.2, rise: 0.9, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
                rect: (0., 0., 200., 60.),
                spans: [(0., 200.); 3],
                row_gap: None, row_below: None,
            };
            let measure = |t: &str, _: &gpui_kit::Font, _: Advances, size: f32| t.chars().count() as f32 * size;
            let mut out = Vec::new();
            text_items(&cell, 1., &measure, &mut out);
            out
        };
        let two = items(vec![("トウキョウ", 0), ("トチョウ", 2)], 9.);
        // The text and one item for each part, in 9 pt.
        assert_eq!(two.len(), 3);
        assert_eq!((two[1].font_size, two[2].font_size), (9.0, 9.0));
        // The first from the first character, the second from the third: two characters of 11 pt on, though the first reading is 45 pt
        // long (they overlap).
        assert_eq!(two[1].left, two[0].left);
        assert!((two[2].left - (two[0].left + 22.)).abs() < 0.01, "{} vs {}", two[2].left, two[0].left);
        // The baseline is `rise` (0.9 em of the text's 11 pt) above the text's, whatever the reading's size.
        for size in [6., 9., 18.] {
            let one = items(vec![("トウキョウトチョウ", 0)], size);
            assert!((one[0].baseline - one[1].baseline - 0.9 * 11.).abs() < 0.001, "{size}: {} {}", one[0].baseline, one[1].baseline);
        }
    }

    #[test]
    fn ruby_phonetic_rendered_when_present() {
        use ibis_doc_model::CellVerticalAlign;
        let mut cell = CellText {
            runs: None,
            phonetic: Some(crate::sheet_view::CellPhonetic { parts: vec![("トウキョウ".to_string(), 0)], font: None, size_pt: None }),
            checkbox: None,
            printed: false,
            text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
            text: "東京".into(),
            kind: CellKind::Text,
            general: None,
            style: CellStyle { font_size: 1200, ..Default::default() },
            font: CellFont { advances: None, font: font("Arial"), plain: font("Arial"), latin_scale: 1., ascent: 0.8, descent: 0.2, rise: 0.8, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0, runs: std::sync::Arc::default(), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::default() },
            rect: (0., 0., 100., 40.),
            spans: [(0., 100.); 3],
            row_gap: None, row_below: None,
        };
        let measure = |t: &str, _: &gpui_kit::Font, _: Advances, _: f32| t.chars().count() as f32 * 6.;
        let mut out = Vec::new();
        text_items(&cell, 1., &measure, &mut out);
        // Main text + ruby phonetic item
        assert_eq!(out.len(), 2);
        let main = &out[0];
        let ruby = &out[1];
        assert_eq!(main.pieces[0].text, "東京");
        assert_eq!(ruby.pieces[0].text, "トウキョウ");
        // Ruby font size is half of main text size
        assert_eq!(ruby.font_size, 6.0);
        // Ruby baseline is above main text baseline
        assert!(ruby.baseline < main.baseline, "ruby baseline ({}) should be above main text baseline ({})", ruby.baseline, main.baseline);
        // Horizontal alignment must keep the reading at the base text's left,
        // and vertical centring must preserve the same typographic separation.
        let mut gaps = Vec::new();
        for horizontal in [CellAlign::Left, CellAlign::Center, CellAlign::Right] {
            for vertical in [CellVerticalAlign::Top, CellVerticalAlign::Center, CellVerticalAlign::Bottom] {
                let candidate = &mut cell;
                candidate.style.align = horizontal;
                candidate.style.vertical = vertical;
                candidate.style.vertical_set = true;
                let mut items = Vec::new();
                text_items(candidate, 1., &measure, &mut items);
                let (base, reading) = (&items[0], &items[1]);
                let text_width = measure("東京", &candidate.font.font, None, base.font_size);
                let expected = match horizontal {
                    CellAlign::Center => (base.left + base.right - text_width) / 2.,
                    CellAlign::Right => base.right - text_width,
                    _ => base.left,
                };
                assert!((reading.left - expected).abs() < 0.001);
                gaps.push(base.baseline - reading.baseline);
            }
        }
        assert!(gaps.iter().all(|gap| (gap - gaps[0]).abs() < 0.001));
    }

    /// GitHub #22: Excel 365 fills a dotted border with a tile 0.96 pt across, half of it grey: dots of 0.48 pt a
    /// step of 0.96 pt apart, from the paper's corner (its PDF's pattern), whatever the print scale.
    #[test]
    fn a_dotted_border_is_dots_of_half_the_tile_step_from_the_papers_corner() {
        use super::dotted_pattern;
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        // At 100 %, a pixel a point: dots of 0.48, gaps of 0.48, and a line that starts on the origin starts a dot.
        let (pattern, phase) = dotted_pattern(1.0, 0.0, 0.0, 1.0);
        assert!(pattern.len() == 2 && near(pattern[0], 0.48) && near(pattern[1], 0.48), "{pattern:?}");
        assert!(near(phase, 0.0));
        // A line that starts 1.2 pt in starts 0.24 into the tile (1.2 - 0.96), which is half a dot in.
        assert!(near(dotted_pattern(1.0, 0.0, 1.2, 1.0).1, 0.24));
        // The sheet's origin 10 pt from the paper's corner moves the start by as much: 10 + 1.2 = 11.2 = 11 x 0.96 + 0.64.
        assert!(near(dotted_pattern(1.0, 10.0, 1.2, 1.0).1, 0.64), "{}", dotted_pattern(1.0, 10.0, 1.2, 1.0).1);
        // Printed at 50 %, the tile stays 0.96 pt on the paper: a sheet point is half a paper point, at 2 px a sheet
        // point a paper point is 4 px, and a dot 0.48 of them.
        let (half, _) = dotted_pattern(0.5, 0.0, 0.0, 2.0);
        assert!(near(half[0], 1.92) && near(half[1], 1.92), "{half:?}");
        // At 200 % on the paper (a sheet point two paper points), half the pixels per paper point.
        let (double, _) = dotted_pattern(2.0, 0.0, 0.0, 2.0);
        assert!(near(double[0], 0.48) && near(double[1], 0.48), "{double:?}");
    }

    /// What `border_quads` draws of a border along a row or a column: the rectangles (the screen) and the dashed lines
    /// (printed) it makes.
    fn border_marks(line: ibis_doc_model::BorderLine, horizontal: bool, printed: bool, scale: f32, length: f32) -> (usize, Vec<super::DashedLine>) {
        use super::{BORDER_DASHES, PRINT_GRID, border_quads};
        BORDER_DASHES.with(|d| d.borrow_mut().clear());
        PRINT_GRID.with(|g| g.set(printed.then_some((1.0, 0.0, 0.0))));
        let mut quads = Vec::new();
        let border = ibis_doc_model::Border { line, color: ibis_doc_model::Rgb(0x808080) };
        border_quads(&border, horizontal, false, 100.0 * scale, 10.0 * scale, (10.0 + length) * scale, scale, &mut quads);
        PRINT_GRID.with(|g| g.set(None));
        (quads.len(), BORDER_DASHES.with(|d| std::mem::take(&mut *d.borrow_mut())))
    }

    /// GitHub #22: a printed dashed or dotted border (any style, along a row or a column, at any size) is one dashed
    /// line, not a rectangle for each dash; on the screen each dash is a rectangle.
    #[test]
    fn a_printed_dashed_border_is_one_dashed_line_and_a_screen_one_is_rectangles() {
        use ibis_doc_model::BorderLine::*;
        for line in [Dashed, Dotted, DashDot, DashDotDot, MediumDashed, MediumDashDot, MediumDashDotDot] {
            for horizontal in [true, false] {
                for scale in [1.0f32, 2.0] {
                    let what = format!("{line:?} horizontal {horizontal} at {scale}");
                    let (quads, lines) = border_marks(line, horizontal, true, scale, 100.0);
                    assert_eq!(quads, 0, "printed {what}: no rectangles");
                    assert_eq!(lines.len(), 1, "printed {what}: one dashed line");
                    let l = &lines[0];
                    assert!(l.width >= 0.9 * scale, "printed {what}: {} wide", l.width);
                    assert!(l.pattern.len() >= 2 && l.pattern.len() % 2 == 0 && l.pattern.iter().all(|v| *v > 0.0), "{what}: {:?}", l.pattern);
                    assert_eq!(l.points.len(), 2, "{what}");
                    // The line runs along the border, 100 sheet points of it, from its start.
                    let (a, b) = (l.points[0], l.points[1]);
                    let (along, across) = if horizontal { (b.0 - a.0, b.1 - a.1) } else { (b.1 - a.1, b.0 - a.0) };
                    // (A column's line starts a point above, as its solid line does.)
                    assert!(across.abs() < 1e-4 && (along - 100.0 * scale).abs() < 1.5 * scale, "{what}: {:?}", l.points);
                    let (quads, lines) = border_marks(line, horizontal, false, scale, 100.0);
                    assert!(quads > 5 && lines.is_empty(), "screen {what}: {quads} rectangles, {} lines", lines.len());
                }
            }
        }
    }

    /// A printed hair border (Excel for Windows' PDF) is a solid line of 0.14 pt on the grid line's centre, whatever the zoom: the quad is 0.14 paper points thick (a sheet point is
    /// `scale` paper points; the pixels here are those of a sheet point, 1 each) and reaches 0.07 pt past each end of its range (the stroke's square caps); thin follows the zoom.
    #[test]
    fn a_printed_hair_border_is_a_solid_line_of_014_pt_at_any_zoom() {
        use ibis_doc_model::BorderLine::{Hair, Thin};
        use super::{PRINT_GRID, border_quads};
        for scale in [1.0f32, 0.75, 0.5] {
            for horizontal in [true, false] {
                let draw = |line| {
                    PRINT_GRID.with(|g| g.set(Some((scale, 0.0, 0.0))));
                    let mut quads = Vec::new();
                    let border = ibis_doc_model::Border { line, color: ibis_doc_model::Rgb(0) };
                    // A sheet point is 10 pixels (a 10 times larger picture) so that the thin part is not under a floor.
                    border_quads(&border, horizontal, false, 1000.0, 100.0, 600.0, 10.0, &mut quads);
                    PRINT_GRID.with(|g| g.set(None));
                    quads
                };
                let what = format!("scale {scale} horizontal {horizontal}");
                let quads = draw(Hair);
                assert_eq!(quads.len(), 1, "{what}: one solid line");
                let (x, y, w, h) = quads[0].rect;
                let (across, across_at, along, along_at) = if horizontal { (h, y, w, x) } else { (w, x, h, y) };
                // 0.14 paper points are 0.14 / scale sheet points, 10 pixels each.
                let want = 0.14 / scale * 10.0;
                assert!((across - want).abs() < 1e-3, "{what}: {across} thick, want {want}");
                assert!((across_at + across / 2.0 - 1000.0).abs() < 1e-3, "{what}: centred on the grid line, at {across_at}");
                // Along a row the range is 100 to 600; along a column it starts a unit (10 pixels) earlier on Excel for Mac (Excel for
                // Windows: the caller sets the ends, `win_corner_end`).
                let back = if ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows { 0.0 } else { 10.0 };
                let (len, start) = if horizontal { (500.0 + want, 100.0 - want / 2.0) } else { (500.0 + back + want, 100.0 - back - want / 2.0) };
                assert!((along - len).abs() < 1e-2 && (along_at - start).abs() < 1e-2, "{what}: along {along_at} {along}, want {start} {len}");
                let thin = draw(Thin);
                let thin_across = if horizontal { thin[0].rect.3 } else { thin[0].rect.2 };
                // Excel for Windows: round(8 s) printer pixels of 0.12 pt (`border_quads`).
                let thin_want = if ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows { (8.0 * scale + 0.5).floor().max(1.0) * 0.12 / scale * 10.0 } else { Thin.width() * 10.0 };
                assert!((thin_across - thin_want).abs() < 1e-2, "{what}: thin follows the zoom in sheet points, {thin_across}");
            }
        }
    }

    /// The lengths of a dashed border's dashes and gaps are its pattern's (`dash_pattern`, in sheet points): 3 and 1 for
    /// `dashed`, 9 and 3 for `mediumDashed`, 9 3 3 3 for a dash-dot, at any size.
    #[test]
    fn the_dashes_of_a_dashed_border_are_its_patterns() {
        use ibis_doc_model::BorderLine::*;
        for (line, pattern) in [(Dashed, vec![3.0f32, 1.0]), (MediumDashed, vec![9.0, 3.0]), (DashDot, vec![9.0, 3.0, 3.0, 3.0]), (MediumDashDotDot, vec![9.0, 3.0, 3.0, 3.0, 3.0, 3.0])] {
            for scale in [1.0f32, 2.0] {
                let (_, lines) = border_marks(line, true, true, scale, 120.0);
                let want: Vec<f32> = pattern.iter().map(|l| l * scale).collect();
                assert_eq!(lines[0].pattern, want, "{line:?} at {scale}");
            }
        }
    }

    /// A printed dotted border is the Excel tile's dots whatever its length, along a row and down a column, at 100 %
    /// and 200 %: dots and gaps of 0.48 paper points, starting where the tile does on the paper.
    #[test]
    fn a_printed_dotted_border_is_the_excel_tile_at_any_size() {
        use ibis_doc_model::BorderLine::Dotted;
        for scale in [1.0f32, 2.0] {
            for horizontal in [true, false] {
                let (_, lines) = border_marks(Dotted, horizontal, true, scale, 100.0);
                let l = &lines[0];
                // The grid scale is 1 here: a sheet point is a paper point, and `scale` pixels.
                assert!(l.pattern.iter().all(|v| (v - 0.48 * scale).abs() < 1e-3 * scale), "scale {scale} horizontal {horizontal}: {:?}", l.pattern);
                assert!(l.phase >= 0.0 && l.phase < 0.96 * scale, "the phase is in the tile: {}", l.phase);
                // The line starts 10 sheet points along (a column starts a point earlier on Excel for Mac: 9), which is 0.4 (0.36) into a tile.
                let want = if horizontal || ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows { 0.4 } else { 0.36 };
                assert!((l.phase - want * scale).abs() < 1e-3 * scale, "scale {scale} horizontal {horizontal}: phase {}", l.phase);
            }
        }
    }

    /// #157: Across arbitrary zoom levels (100%, 130%, 150%, 175%, 200%, 400%) and display scale factors
    /// (1.0x, 2.0x Retina), `snap_fill_bounds` of a filled cell `[left - 1, right] x [top - 1, bottom]` and
    /// `on_pixels_bounds` of a thin solid border `[at - 1, at]` share the exact same device-pixel boundary
    /// without any 1px gap or overlap.
    #[test]
    fn fill_border_and_grid_snap_to_identical_device_pixels_across_zooms() {
        use super::{PRINT_GRID, border_quads, on_pixels_bounds, snap_fill_bounds};
        use gpui_kit::{Bounds, point, px, size};
        use ibis_doc_model::{Border, BorderLine, Rgb};

        PRINT_GRID.with(|g| g.set(None));
        let thin = Border {
            line: BorderLine::Thin,
            color: Rgb(0x000000),
        };
        let to_bounds = |(x, y, w, h): (f32, f32, f32, f32)| Bounds::new(point(px(x), px(y)), size(px(w), px(h)));

        for scale_factor in [1.0f32, 2.0] {
            for zoom in [1.0f32, 1.3, 1.5, 1.75, 2.0, 4.0] {
                let px_per_point = zoom * (96.0 / 72.0);
                // Simulate cumulative cell boundaries in screen pixels (as `layout_part` computes `x(col)` / `y(row)`).
                let mut edges = Vec::new();
                let mut acc = 36.0f32;
                for col in 0..8 {
                    edges.push((acc * px_per_point).round());
                    acc += 54.0 + (col as f32) * 3.7;
                }
                for w in edges.windows(2) {
                    let (left, right) = (w[0], w[1]);
                    let (top, bottom) = (w[0], w[1]);
                    // Filled cell quad before `snap_fill_bounds`: `(left - 1.0, top - 1.0, right - left + 1.0, bottom - top + 1.0)`.
                    let fill_b = snap_fill_bounds(
                        to_bounds((left - 1.0, top - 1.0, right - left + 1.0, bottom - top + 1.0)),
                        scale_factor,
                    );
                    let fill_left_dev = (f32::from(fill_b.origin.x) * scale_factor).round() as i32;
                    let fill_right_dev = (f32::from(fill_b.origin.x + fill_b.size.width) * scale_factor).round() as i32;
                    let fill_top_dev = (f32::from(fill_b.origin.y) * scale_factor).round() as i32;
                    let fill_bottom_dev = (f32::from(fill_b.origin.y + fill_b.size.height) * scale_factor).round() as i32;

                    // Thin horizontal border on the top edge `top` and bottom edge `bottom` (screen uses border_unit = 1.0).
                    let mut top_quads = Vec::new();
                    border_quads(&thin, true, false, top, left - 1.0, right, 1.0, &mut top_quads);
                    assert_eq!(top_quads.len(), 1);
                    let top_b = on_pixels_bounds(to_bounds(top_quads[0].rect), true, scale_factor);
                    let b_top_0 = (f32::from(top_b.origin.y) * scale_factor).round() as i32;
                    let b_top_1 = (f32::from(top_b.origin.y + top_b.size.height) * scale_factor).round() as i32;
                    let b_left_0 = (f32::from(top_b.origin.x) * scale_factor).round() as i32;
                    let b_right_1 = (f32::from(top_b.origin.x + top_b.size.width) * scale_factor).round() as i32;

                    assert_eq!(b_top_0, fill_top_dev, "top border start must match fill top at zoom={zoom}, sf={scale_factor}");
                    assert_eq!(b_top_1 - b_top_0, scale_factor as i32, "thin border must be 1 logical px thick at zoom={zoom}, sf={scale_factor}");
                    assert_eq!(b_left_0, fill_left_dev, "top border left must match fill left at zoom={zoom}, sf={scale_factor}");
                    assert_eq!(b_right_1, fill_right_dev, "top border right must match fill right at zoom={zoom}, sf={scale_factor}");

                    let mut bottom_quads = Vec::new();
                    border_quads(&thin, true, false, bottom, left - 1.0, right, 1.0, &mut bottom_quads);
                    let bottom_b = on_pixels_bounds(to_bounds(bottom_quads[0].rect), true, scale_factor);
                    let bb_1 = (f32::from(bottom_b.origin.y + bottom_b.size.height) * scale_factor).round() as i32;
                    assert_eq!(bb_1, fill_bottom_dev, "bottom border outer edge must match fill bottom at zoom={zoom}, sf={scale_factor}");
                }
            }
        }
    }
}

impl Layout {
    /// This layout turned over a vertical line in a window `width` wide, as a sheet that runs right to left is drawn (`ibis_office_base::text_direction`: the columns' x only):
    /// every rectangle, line and point on the other side, a text's cell and the room it may run on to on the other side (the left one now the right one). The glyphs are not turned: the text is laid out from these cells as usual.
    fn mirrored(&self, width: f32) -> Layout {
        use ibis_office_base::text_direction::Direction;
        let dir = Direction::RightToLeft;
        let rect = |(l, t, w, h): (f32, f32, f32, f32)| (dir.span_left(l, w, width), t, w, h);
        let point = |(x, y): (f32, f32)| (dir.x(x, width), y);
        let quad = |q: &Quad| Quad { rect: rect(q.rect), color: q.color };
        let span = |(l, r): (f32, f32)| (dir.span_left(l, r - l, width), dir.span_left(l, r - l, width) + (r - l));
        Layout {
            fills: self.fills.iter().map(quad).collect(),
            slanted_fills: self.slanted_fills.iter().map(|(points, c)| (points.iter().copied().map(point).collect(), *c)).collect(),
            gradients: self.gradients.iter().map(|(r, f)| (rect(*r), f.clone())).collect(),
            grid: self.grid.iter().map(quad).collect(),
            cells: self
                .cells
                .iter()
                .map(|c| {
                    let (l, t, r, b) = c.rect;
                    let left = dir.span_left(l, r - l, width);
                    // The alignment stays what it is on the screen: Excel's General puts a Japanese text at the left, a number and a text that starts right to left at the right,
                    // in a right to left sheet as in a left to right one (measured: the PDF of Excel 365 for a sheet with rightToLeft="1", 北町店 at the left of its column A).
                    // A turned text leans the other way (Excel 365's PDF of `498-rotated-short-row/slanted-lines-2.xlsx`, sheet rtl2: 45 is drawn as 135 is in a left to right
                    // sheet, and 135 as 45; 90 and 180 as they are).
                    // General is the side it is without the mirroring (left, or right for a number and from 90 to 179 degrees), and the sides are exchanged at 90 and 180 (sheet
                    // rtlgen of `slanted-lines-3.xlsx`).
                    let mut style = c.style.clone();
                    if (1..=180).contains(&style.rotation) {
                        if style.align == CellAlign::General {
                            style.align = if c.kind == CellKind::Number || (90..180).contains(&style.rotation) { CellAlign::Right } else { CellAlign::Left };
                        }
                        if style.rotation % 90 == 0 {
                            style.align = match style.align {
                                CellAlign::Left => CellAlign::Right,
                                CellAlign::Right => CellAlign::Left,
                                other => other,
                            };
                        }
                    }
                    style.rotation = match style.rotation {
                        r @ 1..=89 => r + 90,
                        r @ 91..=179 => r - 90,
                        r => r,
                    };
                    CellText {
                        text: c.text.clone(), kind: c.kind, general: c.general, style, font: c.font.clone(), rect: (left, t, left + (r - l), b),
                        // Run on to the left, both ways, to the right: the left and the right are exchanged.
                        spans: [span(c.spans[2]), span(c.spans[1]), span(c.spans[0])],
                        row_gap: c.row_gap, row_below: c.row_below, runs: c.runs.clone(), phonetic: c.phonetic.clone(), checkbox: c.checkbox, printed: c.printed, text_extra: c.text_extra, scaled: c.scaled, merged: c.merged, lined: c.lined, row_fits: c.row_fits,
                    }
                })
                .collect(),
            cell_ids: self.cell_ids.clone(),
            cell_bands: Default::default(),
            items: Default::default(),
            measured: Default::default(),
            borders: self.borders.iter().map(quad).collect(),
            border_rows: self.border_rows.clone(),
            vertical_borders: self.vertical_borders.iter().map(quad).collect(),
            diagonals: self.diagonals.iter().map(|&(a, b, w, c)| (point(a), point(b), w, c)).collect(),
            diagonal_shapes: self.diagonal_shapes.iter().map(|(points, w, c)| (points.iter().copied().map(point).collect(), *w, *c)).collect(),
            dashed_lines: self.dashed_lines.iter().map(|d| DashedLine { points: d.points.iter().copied().map(point).collect(), width: d.width, color: d.color, pattern: d.pattern.clone(), phase: d.phase }).collect(),
            comments: self.comments.iter().map(|&(a, b, c, color)| (point(a), point(b), point(c), color)).collect(),
            bands: self.bands.clone(),
        }
    }
}

/// K0129 T50: a right to left sheet is laid out as a left to right one and turned over in the window's width: the fills, the grid lines, the borders and the corner marks of comments
/// are on the other side, as far from the window's right as they were from its left, and keep their size.
#[cfg(test)]
mod k0129_rtl_sheet_mirrors_the_layout {
    use super::{Bands, Hsla, Layout, Quad};

    #[core::prelude::v1::test]
    fn a_right_to_left_sheets_layout_is_turned_over_the_window_width() {
        let black = Hsla::default();
        let layout = Layout {
            fills: vec![Quad { rect: (10.0, 0.0, 20.0, 5.0), color: black }],
            slanted_fills: Vec::new(),
            gradients: Vec::new(),
            grid: vec![Quad { rect: (30.0, 0.0, 1.0, 50.0), color: black }],
            cells: Vec::new(),
            cell_ids: Vec::new(),
            cell_bands: Default::default(),
            items: Default::default(),
            measured: Default::default(),
            borders: vec![Quad { rect: (0.0, 5.0, 100.0, 1.0), color: black }],
            border_rows: vec![(0.0, 50.0)],
            vertical_borders: Vec::new(),
            diagonals: vec![((10.0, 0.0), (30.0, 5.0), 1.0, black)],
            diagonal_shapes: Vec::new(),
            dashed_lines: Vec::new(),
            comments: vec![((30.0, 0.0), (24.0, 0.0), (30.0, 6.0), black)],
            bands: [Bands::default(), Bands::default(), Bands::default(), Bands::default()],
        };
        let turned = layout.mirrored(100.0);
        assert_eq!(turned.fills[0].rect, (70.0, 0.0, 20.0, 5.0), "a fill from 10 to 30 is from 70 to 90");
        assert_eq!(turned.grid[0].rect, (69.0, 0.0, 1.0, 50.0), "the line at 30 (1 wide) is the one ending at 70");
        assert_eq!(turned.borders[0].rect, (0.0, 5.0, 100.0, 1.0), "a line across the whole width stays");
        assert_eq!(turned.diagonals[0].0, (90.0, 0.0));
        assert_eq!(turned.comments[0].0, (70.0, 0.0), "the corner mark of a comment is at the cell's other corner");
        assert_eq!(layout.mirrored(100.0).mirrored(100.0).fills[0].rect, layout.fills[0].rect, "turned over twice is as it was");
    }

    #[core::prelude::v1::test]
    fn k0237_feature_filters_preserve_pwid_for_horizontal_and_strip_for_stacked() {
        let features = super::FontFeatures(std::sync::Arc::new(vec![
            ("palt".into(), 1),
            ("pwid".into(), 1),
            ("vert".into(), 1),
            ("vrt2".into(), 1),
            (super::TURNED_FEATURE.into(), 90),
            ("kern".into(), 1),
        ]));
        let horiz = super::strip_vertical_features(&features);
        assert_eq!(
            horiz.tag_value_list(),
            &[("palt".to_string(), 1), ("pwid".to_string(), 1), ("kern".to_string(), 1)],
            "strip_vertical_features must preserve palt/pwid/kern while stripping vert/vrt2/ibtn"
        );
        let stacked = super::strip_proportional_features(&features);
        assert_eq!(
            stacked.tag_value_list(),
            &[
                ("vert".to_string(), 1),
                ("vrt2".to_string(), 1),
                (super::TURNED_FEATURE.to_string(), 90),
                ("kern".to_string(), 1),
            ],
            "strip_proportional_features must remove palt/pwid for rotation==255 stacked cells"
        );
    }
}

/// K0279 U3 (the spreadsheet): the typeface of a box drawing character the cell's typeface lacks, as Excel 365 drew them in Segoe UI and Candara cells
/// (`BoxFallbacks`): the table's typeface for one set apart, the one before it carried where that has it, kana passing theirs on, and the cell's own ending it.
#[cfg(test)]
mod k0279_box_fallbacks {
    use super::{BOX_COUNT, BOX_FIRST, BoxFallbacks};

    /// The faces of a Segoe UI cell: 0 Arial (the table's for ─), 1 ＭＳ ゴシック (the table's for ┌ and the kana's). Arial has ─ and ┌, ＭＳ ゴシック every one.
    fn segoe_ui() -> BoxFallbacks {
        let at = |c: char| c as usize - BOX_FIRST as usize;
        let mut table = [None; BOX_COUNT];
        table[at('─')] = Some(0);
        table[at('┌')] = Some(1);
        let mut arial = [false; BOX_COUNT];
        arial[at('─')] = true;
        arial[at('┌')] = true;
        BoxFallbacks {
            table: Some(std::sync::Arc::new(table)),
            faces: vec![
                (gpui_kit::font("Arial"), std::sync::Arc::new(arial)),
                (gpui_kit::font("MS Gothic"), std::sync::Arc::new([true; BOX_COUNT])),
            ],
            missing: Some(1),
        }
    }

    fn faces(text: &str) -> Vec<Option<usize>> {
        let b = segoe_ui();
        let mut carried = None;
        text.chars().map(|c| b.face_for(c, &mut carried)).collect()
    }

    #[core::prelude::v1::test]
    fn box_drawing_characters_take_excel_s_typefaces() {
        // x─x: ─ in Arial; x┌x: ┌ in ＭＳ ゴシック.
        assert_eq!(faces("x─x"), [None, Some(0), None]);
        assert_eq!(faces("x┌x"), [None, Some(1), None]);
        // x─┌x all Arial (Arial has ┌); x┌─x all ＭＳ ゴシック.
        assert_eq!(faces("x─┌x"), [None, Some(0), Some(0), None]);
        assert_eq!(faces("x┌─x"), [None, Some(1), Some(1), None]);
        // あ─そ: the kana's ＭＳ ゴシック carried to ─.
        assert_eq!(faces("あ─そ"), [None, Some(1), None]);
        // A character of the cell's own typeface ends the carrying: in ┌x─, ─ after the Latin letter is the table's again.
        assert_eq!(faces("┌x─"), [Some(1), None, Some(0)]);
        // Nothing for a cell without the table (a serif typeface, no GDI).
        let mut carried = None;
        assert_eq!(BoxFallbacks::default().face_for('─', &mut carried), None);
    }

    /// In rich text, a part in the cell's typeface takes the box drawing character's typeface, and a part in a typeface of its own (`<rFont>`) keeps that one.
    #[core::prelude::v1::test]
    fn a_rich_part_in_its_own_typeface_keeps_it_for_box_drawing_characters() {
        use super::{Advances, CellFont, CellKind, CellStyle, CellText, text_items};
        let run = |text: &str, font: Option<&str>| ibis_doc_model::CellRun { text: text.into(), font: font.map(Into::into), size: None, bold: None, italic: None, underline: None, strike: None, color: None };
        let font = gpui_kit::font;
        let cell = CellText { runs: Some(std::sync::Arc::new(vec![run("a─", None), run("b─", Some("Yu Gothic"))])), phonetic: None, checkbox: None, printed: false, text_extra: 0.0, scaled: None, merged: false, lined: false, row_fits: false,
            text: "a─b─".into(), kind: CellKind::Text, general: None,
            style: CellStyle { font: Some("Segoe UI".into()), font_size: 1100, ..Default::default() },
            font: CellFont { advances: None, font: font("Segoe UI"), plain: font("Segoe UI"), latin_scale: 1., ascent: 0.8, descent: 0.2, rise: 0.8, leading: 0.0, win_ascent: 0.0, glyph_top: 0.0,
                runs: std::sync::Arc::new(vec![("Yu Gothic".into(), font("Yu Gothic"), None)]), ruby: std::sync::Arc::default(), whole_run: Default::default(), boxes: std::sync::Arc::new(segoe_ui()) },
            rect: (0., 0., 200., 30.), spans: [(0., 200.); 3], row_gap: None, row_below: None,
        };
        let measure = |t: &str, _: &gpui_kit::Font, _: Advances, size: f32| t.chars().count() as f32 * size * 0.5;
        let mut out = Vec::new();
        text_items(&cell, 1., &measure, &mut out);
        let drawn: Vec<(String, String)> = out.iter().flat_map(|t| t.pieces.iter()).map(|p| (p.text.clone(), p.run.as_ref().map_or(String::new(), |r| r.font.family.to_string()))).collect();
        let family = |s: &str| drawn.iter().filter(|(t, _)| t.contains('─')).nth(if s == "first" { 0 } else { 1 }).map(|(_, f)| f.clone());
        assert_eq!(family("first").as_deref(), Some("Arial"), "{drawn:?}");
        assert_eq!(family("second").as_deref(), Some("Yu Gothic"), "{drawn:?}");
    }
}
