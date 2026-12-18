// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! WordArt vertical writing (`wordArtVert`, `wordArtVertRtl`) of a shape's text: every character upright in a cell of its own, stacked down a
//! column, the columns from left to right (right to left for `wordArtVertRtl`), a paragraph starting a column, and a column wrapping at the
//! frame's height when the text wraps (`wrap="none"` does not). Painted glyph by glyph, so the shape's turn (`xfrm@rot`) carries it, and
//! 四角 (`textPlain`) can stretch it over the frame (GitHub issue #325).
//!
//! PowerPoint's PDFs (test/editing/wa325 and a probe of the five vertical writings, turned 0 and 90 degrees, with and without 四角): a text
//! bent to a warp is not stood up as a column: its block is turned a quarter turn the other way (counter-clockwise), every glyph with it, so
//! the stack reads left to right and the first column is the top row (`wordArtVertRtl`) or the last (`wordArtVert`); the ink's box is then
//! stretched over the frame.

use gpui_kit::*;
use ibis_doc_model::{TextAlign, VerticalAnchor};

use crate::rich_text::{TextTurn, Turn};

/// The side of the square cell of a character in WordArt vertical writing (`wordArtVert`), in ems: 7/6 of the height of a line of the font the character is drawn in.
///
/// Where the 7/6 comes from was looked for and not found. PowerPoint 16.0.20527's PDFs of `wordArtVertRtl` text in ten typefaces (Arial, Times New Roman, Calibri, Segoe UI, Verdana, MS Gothic,
/// BIZ UD Gothic, Meiryo, Yu Gothic, Yu Mincho) at 20 and 40 pt (`tasks/benchmark/325-vertical-wordart-step-probe-powerpoint-20261202.tsv`, made by `scripts/corpus/k325_wordart_vertical_probe.py`; the earlier 9 typefaces at 14 to 60 pt are in
/// `tasks/benchmark/325-vertical-wordart-pitch-powerpoint-20261130.tsv`) put one character below the other by 7/6 of the line height (the Windows ascent and descent, `usWinAscent + usWinDescent`:
/// 1.0 for MS Gothic and Mincho and BIZ UD, 1.5 Meiryo, 1.1172 Arial, 1.2207 Calibri, 1.2153 Verdana, 1.3301 Segoe UI), 1.1629 to 1.1663 against 1.1667 in every typeface but Yu Gothic and Yu Mincho, and
/// the column is about as wide as the cell is high (1.302 em for Arial, 1.4228 for Calibri; MS Gothic's 1.182 against 1.1645 is the one difference, 0.3 to 0.7 pt, not explained; the second column of the probes in Meiryo and Yu at 40 pt wrapped, its step is not a measure). Yu Gothic and Yu Mincho set `USE_TYPO_METRICS`: their line is the typographic ascent, descent and line gap
/// (1802 + 246 + 1024 of 2048 = 1.5), 1.755 to 1.765 em measured against the 1.75 of 7/6 of it (0.3 to 0.8 % more, not explained). A horizontal line of PowerPoint is 1.2 of the same line height.
/// DirectWrite (WPF's `GlyphTypeface` on this PC: `Height` is the Windows ascent and descent, `AdvanceHeights` 1 em for the Japanese typefaces) and GDI (`TEXTMETRIC`) have no 7/6 of their own,
/// so it stays a constant of PowerPoint's, an exception to the rule against coefficients with the measure above as its evidence.
/// A character the font has no glyph for is drawn in MS Gothic (PowerPoint's PDFs: an East Asian character of an Arial run is in MS-Gothic).
#[cfg(test)] // `stacked_cell_em` is what the drawing calls; the tests check the pitch alone.
pub(crate) fn stacked_pitch_em(font: Option<&str>, c: char, line_em: impl FnOnce() -> f32) -> f32 {
    stacked_cell_em(font, c, || {
        let line = line_em();
        (line, 0.0)
    })
    .0
}

/// `stacked_pitch_em` and the ascent and descent (ems) of the font the character is drawn in: where the line of the font stands in the cell (`element`). `metrics` gives the font's ascent and descent.
pub(crate) fn stacked_cell_em(font: Option<&str>, c: char, metrics: impl FnOnce() -> (f32, f32)) -> (f32, f32, f32) {
    const POWERPOINT_STACKED: f32 = 7.0 / 6.0;
    let name = font.map(str::trim).unwrap_or("");
    let yu = ["游ゴシック", "游明朝", "Yu Gothic", "Yu Mincho", "YuGothic", "YuMincho"].iter().any(|p| name.starts_with(p)) && !name.contains("UI"); // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
    let japanese = ["ＭＳ", "MS ", "游", "Yu ", "メイリオ", "Meiryo", "BIZ UD", "UD デジタル", "HG", "HGP", "Noto Sans JP", "Noto Serif JP", "Hiragino", "ヒラギノ", "IPA"].iter().any(|p| name.starts_with(p)); // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
    let has = name.is_empty() || crate::font_metrics::office_has_glyph(name, c).unwrap_or(japanese);
    if !has && crate::rich_text::is_cjk(c) {
        // MS Gothic: usWinAscent 220 and usWinDescent 36 of 256.
        return (POWERPOINT_STACKED, 220.0 / 256.0, 36.0 / 256.0);
    }
    let (ascent, descent) = metrics();
    let line = if yu { (1802.0 + 246.0 + 1024.0) / 2048.0 } else { ascent + descent };
    (POWERPOINT_STACKED * line, ascent, descent)
}

/// Whether `font` has a vertical form of `c` that `vert` / `vrt2` selects (ー 「」 （） 、。 … ～ ＝ in ＭＳ ゴシック and メイリオ; ・ 〜 — ぁゃッっ and the kana and kanji have none): the glyph the shaper
/// gives with the vertical features differs from the one without. PowerPoint draws such a character in a cell of one em (the others 7/6 of the line) with the line at the top of it: its PDFs of ＭＳ ゴシック and
/// メイリオ at 20 pt (the step 20.0 pt from the character before and 23.4 / 25.0 after in ＭＳ ゴシック / メイリオ against the 23.3 / 35.0 of the others: the origin at the cell's top + the ascent).
pub(crate) fn has_vertical_form(text_system: &TextSystem, font: &Font, c: char) -> bool {
    crate::rich_text::is_cjk(c) && crate::vertical_text::vertical_glyph_id(text_system, text_system.resolve_font(font), c).is_some()
}

/// Whether PowerPoint lays `c` on its side in WordArt vertical writing, a quarter turn clockwise, where the typeface has no vertical form of it (`has_vertical_form`): the ASCII brackets
/// `( ) < > [ ] { }` and the ellipsis `…`. The rest of Latin (letters, digits, the other ASCII punctuation, quotes, `« »`, `§ ¶ © × ÷ ° ±`, dashes, `•`) stands upright in a cell of its own.
/// Measured on PowerPoint 16.0.20527's PDFs (`tasks/benchmark/325-vertical-wordart-origins-powerpoint-20261203.tsv`: every ASCII punctuation mark and 21 of the general ones between two `A`
/// in Arial 14 pt, and `( )` in Calibri and MS Gothic at 20 pt): the PDF's text line of these runs down the page (`dir` (0, 1)), the others across it. Where the rule comes from (the vertical
/// orientation of the characters in PowerPoint's own table, or the mirrored ones) is not known, so it is the measured set and not widened to other characters.
pub(crate) fn stands_sideways(c: char) -> bool {
    matches!(c, '(' | ')' | '<' | '>' | '[' | ']' | '{' | '}' | '\u{2026}')
}

/// Where the glyph of a character stands in the frame (its origin, on the baseline): `spot` is the top left of the cell and `width` the glyph's advance. Across the column the glyph is centred in it. Along it, a
/// character with a vertical form has the line of its font at the top of its cell of one em (origin = top + ascent), the others at the bottom of theirs (origin = bottom - descent); a sideways one runs down from
/// the top of its cell with the line of the font centred across the column (ascent to the right, descent to the left). PowerPoint's PDFs of 10 typefaces and the sideways characters: `tests::origins`.
pub(crate) fn glyph_origin(cell: &Cell, spot: (f32, f32), width: f32) -> (f32, f32) {
    origin_in_cell((cell.w, cell.h, cell.ascent, cell.descent), (cell.vertical_form, cell.sideways), spot, width)
}

/// `glyph_origin` of a cell of `(w, h, ascent, descent)` that is (`vertical_form`, `sideways`).
fn origin_in_cell((w, h, ascent, descent): (f32, f32, f32, f32), (vertical_form, sideways): (bool, bool), spot: (f32, f32), width: f32) -> (f32, f32) {
    if sideways {
        (spot.0 + w / 2.0 - (ascent - descent) / 2.0, spot.1)
    } else {
        let down = if vertical_form { ascent } else { h - descent };
        (spot.0 + (w - width) / 2.0, spot.1 + down)
    }
}

/// A character's cell: its font and size, and the cell's width and height in window pixels.
#[derive(Clone)]
pub(crate) struct Cell {
    pub c: char,
    pub font: Font,
    pub size: f32,
    pub color: Hsla,
    pub w: f32,
    pub h: f32,
    /// The font has a vertical form of the character (`vert`: ー 「」 （） 、。 … ～ ＝): the cell is one em high and the glyph is drawn in the vertical form.
    pub vertical_form: bool,
    /// The ascent and descent (px) of the font the character is drawn in (`stacked_cell_em`): its line stands at the top of a cell of a vertical form, else at the bottom of the cell.
    pub ascent: f32,
    pub descent: f32,
    /// The paragraph it is in (a paragraph starts a column).
    pub paragraph: usize,
    /// The character is turned a quarter clockwise (`stands_sideways`) and takes its advance of the column (`h`), not a cell of 7/6 of the line.
    pub sideways: bool,
}

/// What the text does in its frame.
#[derive(Clone, Copy)]
pub(crate) struct Flow {
    /// The insets: left, top, right, bottom (window pixels).
    pub insets: (f32, f32, f32, f32),
    pub wrap: bool,
    pub rtl: bool,
    pub anchor: VerticalAnchor,
    pub align: TextAlign,
}

/// A column of the text: the cells in it (in order), where it is across the frame (its left edge and width, window pixels from the frame's left).
#[derive(Clone, Debug)]
pub(crate) struct Column {
    pub cells: Vec<usize>,
    pub left: f32,
    pub width: f32,
}

/// The top left of each cell, and the columns they are stacked in.
// limit-ok: sized by data already in memory (the shape's, chart's or text's own lengths), not by a number read from a file
pub(crate) fn place_in_columns(cells: &[(f32, f32, usize)], size: (f32, f32), flow: Flow) -> (Vec<(f32, f32)>, Vec<Column>) {
    let (il, it, ir, ib) = flow.insets;
    let (left, top, avail_w, avail_h) = (il, it, (size.0 - il - ir).max(0.0), (size.1 - it - ib).max(0.0));
    // The columns: a paragraph starts one, and so does a cell that no longer fits under the last (when the text wraps).
    let mut columns: Vec<Vec<usize>> = Vec::new();
    let (mut current, mut length, mut last_paragraph): (Vec<usize>, f32, Option<usize>) = (Vec::new(), 0.0, None);
    for (i, &(_, h, paragraph)) in cells.iter().enumerate() {
        if last_paragraph.is_some_and(|p| p != paragraph) && !current.is_empty() {
            columns.push(std::mem::take(&mut current));
            length = 0.0;
        }
        last_paragraph = Some(paragraph);
        if flow.wrap && !current.is_empty() && length + h > avail_h + 0.01 {
            columns.push(std::mem::take(&mut current));
            length = 0.0;
        }
        current.push(i);
        length += h;
    }
    if !current.is_empty() {
        columns.push(current);
    }
    let width_of = |c: &Vec<usize>| c.iter().map(|&i| cells[i].0).fold(0.0f32, f32::max);
    let total: f32 = columns.iter().map(width_of).sum();
    // The columns across the frame: the anchor puts them where they start (the left, the right for `wordArtVertRtl`), in the middle, or at the end.
    let block_left = match (flow.anchor, flow.rtl) {
        (VerticalAnchor::Middle, _) => left + (avail_w - total) / 2.0,
        (VerticalAnchor::Top, false) | (VerticalAnchor::Bottom, true) => left,
        (VerticalAnchor::Top, true) | (VerticalAnchor::Bottom, false) => left + avail_w - total,
    };
    let mut out = vec![(0.0, 0.0); cells.len()];
    let mut across = 0.0f32;
    let mut placed_columns = Vec::with_capacity(columns.len());
    for column in &columns {
        let col_w = width_of(column);
        let len: f32 = column.iter().map(|&i| cells[i].1).sum();
        let col_left = if flow.rtl { block_left + total - across - col_w } else { block_left + across };
        across += col_w;
        placed_columns.push(Column { cells: column.clone(), left: col_left, width: col_w });
        // Along the column: the first paragraph's alignment.
        let mut y = match flow.align {
            TextAlign::Left | TextAlign::Justify | TextAlign::Distributed => top,
            TextAlign::Center => top + (avail_h - len) / 2.0,
            TextAlign::Right => top + avail_h - len,
        };
        for &i in column {
            // (A cell narrower than its column stands at the column's start: the left, the right for `wordArtVertRtl`.)
            let x = if flow.rtl { col_left + col_w - cells[i].0 } else { col_left };
            out[i] = (x, y);
            y += cells[i].1;
        }
    }
    (out, placed_columns)
}

/// Where the paragraphs' characters and columns are (for the caret, a selection, a click and the handles of a touch selection), as the text's own coordinates of a text laid out along x with its lines
/// stacked along y: a column is a line of it, going along the frame's y; the columns follow each other to the left (`wordArtVertRtl`: the text is turned a quarter, the stack is x = -y), or to the
/// right (`wordArtVert`: the text's x and y are swapped). The window's turn of the shape follows (`turn`).
// limit-ok: sized by data already in memory (the shape's, chart's or text's own lengths), not by a number read from a file
fn record(positions: &crate::rich_text::TextPositions, paragraphs: usize, cells: &[Cell], spots: &[(f32, f32)], columns: &[Column], origin: (f32, f32), frame: (f32, f32), flow: Flow, turn: Option<Turn>) {
    use crate::rich_text::{CharPosition, LinePosition, ParagraphPositions};
    let base = if flow.rtl { Turn::about(0.0, 0.0, 90.0) } else { Turn::swapped() };
    let whole = turn.map_or(base, |t| base.then(t));
    let (ox, oy) = origin;
    // The text's coordinates: along the column (x) is the window's y; across (y) is the window's x (or its negative, for the quarter turn).
    let across = |left: f32, width: f32| if flow.rtl { (-(ox + left + width), width) } else { (ox + left, width) };
    let slots = positions.slots(paragraphs);
    let last_edge = columns.iter().map(|c| across(c.left, c.width)).map(|(top, w)| top + w).fold(f32::MIN, f32::max);
    for (n, slot) in slots.iter().enumerate() {
        let mine: Vec<usize> = (0..cells.len()).filter(|&i| cells[i].paragraph == n).collect();
        let mut chars = Vec::with_capacity(mine.len());
        let mut lines: Vec<LinePosition> = Vec::new();
        let mut current: Option<usize> = None;
        for (local, &i) in mine.iter().enumerate() {
            let column = columns.iter().position(|c| c.cells.contains(&i)).unwrap_or(0);
            if current != Some(column) {
                current = Some(column);
                // The first character of a column starts a line.
                let (top, width) = across(columns[column].left, columns[column].width);
                lines.push(LinePosition {
                    start: local,
                    end: local,
                    x: oy + spots[i].1,
                    top,
                    baseline: top + width * 0.85,
                    height: width,
                    column: 0,
                    left: oy + flow.insets.1,
                    right: oy + (frame.1 - flow.insets.3).max(flow.insets.1),
                });
            }
            let line = lines.len() - 1;
            chars.push(CharPosition { x: oy + spots[i].1, advance: cells[i].h, line, rtl: false, ink: None, blank: cells[i].c.is_whitespace() });
            lines[line].end = local + 1;
        }
        if lines.is_empty() {
            // An empty paragraph has a line of its own, after the last column.
            let edge = if last_edge == f32::MIN { if flow.rtl { -(ox + frame.0 - flow.insets.2) } else { ox + flow.insets.0 } } else { last_edge };
            lines.push(LinePosition { start: 0, end: 0, x: oy + flow.insets.1, top: edge, baseline: edge, height: 0.0, column: 0, left: oy + flow.insets.1, right: oy + (frame.1 - flow.insets.3).max(flow.insets.1) });
        }
        let (min_x, max_x) = (lines.iter().map(|l| l.left).fold(f32::MAX, f32::min), lines.iter().map(|l| l.right).fold(f32::MIN, f32::max));
        let (min_y, max_y) = (lines.iter().map(|l| l.top).fold(f32::MAX, f32::min), lines.iter().map(|l| l.top + l.height).fold(f32::MIN, f32::max));
        let skip_ink = slot.borrow().skip_ink;
        *slot.borrow_mut() = ParagraphPositions {
            bounds: Bounds::new(point(px(min_x), px(min_y)), size(px(max_x - min_x), px(max_y - min_y))),
            chars,
            lines,
            turn: Some(whole),
            rtl: false,
            skip_ink,
        };
    }
}

/// The turn a text's `TextTurn` makes about the middle (`cx`, `cy`) of its area.
pub(crate) fn turn_about(cx: f32, cy: f32, t: TextTurn) -> Turn {
    let mut trn = Turn::about(cx, cy, t.text).then(Turn::about(cx + t.frame.0, cy + t.frame.1, t.shape));
    trn.shape_turned = t.shape_turned;
    trn.shear = t.shear;
    trn.shear_cy = cy + t.frame.1;
    trn
}

/// The element that paints the cells. `plain`: the text is bent to 四角 (`textPlain`).
// limit-ok: sized by data already in memory (the shape's, chart's or text's own lengths), not by a number read from a file
pub(crate) fn element(cells: Vec<Cell>, flow: Flow, plain: bool, turn: Option<TextTurn>, positions: Option<(crate::rich_text::TextPositions, usize)>) -> Div {
    div().size_full().child(
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let (ox, oy) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
                let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                let (spots, columns) = place_in_columns(&cells.iter().map(|c| (c.w, c.h, c.paragraph)).collect::<Vec<_>>(), size, flow);
                let mid = bounds.center();
                let turn = turn.map(|t| turn_about(f32::from(mid.x), f32::from(mid.y), t)).filter(|t| t.turns());
                if let Some((positions, paragraphs)) = &positions {
                    record(positions, *paragraphs, &cells, &spots, &columns, (ox, oy), size, flow, turn);
                }
                let to_window = |x: f32, y: f32| turn.map_or((x, y), |t| t.apply(x, y));
                // Each cell's glyph: centred across and down its cell.
                let mut placed: Vec<(usize, ShapedLine, f32, f32)> = Vec::with_capacity(cells.len());
                for (i, cell) in cells.iter().enumerate() {
                    let run = TextRun { len: cell.c.len_utf8(), font: cell.font.clone(), color: cell.color, background_color: None, underline: None, strikethrough: None };
                    let shaped = if cell.vertical_form {
                        let run = TextRun { len: cell.c.len_utf8(), font: crate::vertical_text::font(&cell.font), color: cell.color, background_color: None, underline: None, strikethrough: None };
                        window.text_system().shape_line(cell.c.to_string().into(), px(cell.size), &[run], None)
                    } else {
                        window.text_system().shape_line(cell.c.to_string().into(), px(cell.size), &[run], None)
                    };
                    let (x, y) = glyph_origin(cell, spots[i], f32::from(shaped.width));
                    let (x, y) = (ox + x, oy + y);
                    placed.push((i, shaped, x, y));
                }
                if plain && paint_plain(window, &cells, &placed, (ox, oy, size.0, size.1), &to_window) {
                    return;
                }
                for (i, shaped, x, y) in &placed {
                    let cell = &cells[*i];
                    for run in &shaped.runs {
                        for glyph in &run.glyphs {
                            let (px, py) = (f32::from(glyph.position.x), f32::from(glyph.position.y));
                            let at = if cell.sideways { to_window(x - py, y + px) } else { to_window(x + px, y + py) };
                            let angle = turn.map_or(0.0, |t| t.radians()) + if cell.sideways { std::f32::consts::FRAC_PI_2 } else { 0.0 };
                            crate::rich_text::paint_glyph_at(window, at, angle, run.font_id, glyph.id, cell.size, cell.color, None);
                        }
                    }
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full(),
    )
}

/// The glyphs turned a quarter turn counter-clockwise and stretched, as 四角 does, over the frame `area` (left, top, width, height). `false` if a
/// glyph's outline cannot be read (the text is then painted as it is).
fn paint_plain(window: &mut Window, cells: &[Cell], placed: &[(usize, ShapedLine, f32, f32)], area: (f32, f32, f32, f32), to_window: &dyn Fn(f32, f32) -> (f32, f32)) -> bool {
    let mut contours: Vec<(Vec<(f32, f32)>, Hsla)> = Vec::new();
    for (i, shaped, x, y) in placed {
        let cell = &cells[*i];
        for run in &shaped.runs {
            let Some((data, index)) = window.text_system().font_data(run.font_id) else { return false };
            let variations = window.text_system().font_variations(run.font_id);
            for glyph in &run.glyphs {
                let Some(polygons) = crate::glyph_outline::glyph_polygons(&data, index, glyph.id.0, cell.size, &variations) else { return false };
                let (px, py) = (f32::from(glyph.position.x), f32::from(glyph.position.y));
                // A sideways character is turned a quarter clockwise about its origin first: (a, b) goes to (-b, a), its position along the baseline down.
                let (gx, gy) = if cell.sideways { (x - py, y + px) } else { (x + px, y + py) };
                // Counter-clockwise (the screen's y runs down): (x, y) goes to (y, -x).
                contours.extend(polygons.into_iter().map(|p| {
                    (p.into_iter().map(|(a, b)| { let (a, b) = if cell.sideways { (-b, a) } else { (a, b) }; (gy + b, -(gx + a)) }).collect::<Vec<_>>(), cell.color)
                }));
            }
        }
    }
    let (x0, x1, y0, y1) = contours.iter().flat_map(|(c, _)| c.iter()).fold((f32::MAX, f32::MIN, f32::MAX, f32::MIN), |(a, b, c, d), p| (a.min(p.0), b.max(p.0), c.min(p.1), d.max(p.1)));
    if x1 <= x0 || y1 <= y0 {
        return true;
    }
    let (ax, ay, aw, ah) = area;
    let map = |(x, y): (f32, f32)| -> Point<Pixels> {
        let (wx, wy) = to_window(ax + (x - x0) / (x1 - x0) * aw, ay + (y - y0) / (y1 - y0) * ah);
        point(px(wx), px(wy))
    };
    let mut by_colour: Vec<(Hsla, Vec<(Vec<Point<Pixels>>, bool)>)> = Vec::new();
    for (points, color) in contours {
        let slot = by_colour.iter().position(|(c, _)| *c == color).unwrap_or_else(|| {
            by_colour.push((color, Vec::new()));
            by_colour.len() - 1
        });
        by_colour[slot].1.push((points.into_iter().map(map).collect(), true));
    }
    for (color, subpaths) in by_colour {
        if let Some(path) = crate::shape_view::compound_path(&subpaths, None) {
            window.paint_path(path, color);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{place_in_columns, stacked_cell_em, stacked_pitch_em, stands_sideways, Flow};
    use crate::font_metrics::{office_font_face, office_metrics};
    use ibis_doc_model::{TextAlign, VerticalAnchor};

    const STEPS: &str = include_str!("../../../tasks/benchmark/325-vertical-wordart-step-probe-powerpoint-20261202.tsv");
    const OLD: &str = include_str!("../../../tasks/benchmark/325-vertical-wordart-pitch-powerpoint-20261130.tsv");

    /// PowerPoint's step of one character under the other in WordArt vertical writing, in 10 typefaces at 20 and 40 pt (a probe of this tree) and 9 typefaces at 14 to 60 pt (the earlier
    /// probe): 7/6 of the Windows line height of the font the character is drawn in, within 0.01 em (0.3 % of 7/6 more or less) and within 0.02 em for Yu Gothic and Yu Mincho.
    #[test]
    fn the_step_is_seven_sixths_of_the_line_of_the_drawn_font() {
        let mut checked = 0;
        for line in STEPS.lines().skip(1) {
            let f: Vec<&str> = line.split('\t').collect();
            let (face, win): (&str, f32) = (f[0], f[7].parse().unwrap());
            for (step, drawn, c) in [(f[2], f[3], 'あ'), (f[4], f[5], 'A')] {
                let Ok(step) = step.parse::<f32>() else { continue };
                // The font the character is drawn in: the typeface, or MS Gothic / MS Mincho where it has no glyph of the character.
                let (name, line_em) = if drawn.starts_with("MS-Gothic") { ("MS Gothic", 1.0) } else if drawn.starts_with("MS-Mincho") { ("MS Mincho", 1.0) } else { (face, win) };
                let got = stacked_pitch_em(Some(name), c, || line_em);
                let tol = if face.starts_with("Yu") { 0.02 } else { 0.01 };
                assert!((got - step).abs() < tol, "{face} {c}: measured {step}, got {got}");
                checked += 1;
            }
        }
        for line in OLD.lines().skip(1) {
            let f: Vec<&str> = line.split('\t').collect();
            let (face, kind, drawn, step) = (f[0].replace('_', " "), f[2], f[3], f[5].parse::<f32>().unwrap());
            let upm: f32 = f[6].parse().unwrap();
            let win = (f[7].parse::<f32>().unwrap() + f[8].parse::<f32>().unwrap()) / upm;
            let c = if kind == "cjk" { 'あ' } else { 'A' };
            let name = if drawn.starts_with("MS-Gothic") { "MS Gothic".to_string() } else if drawn.starts_with("MS-Mincho") { "MS Mincho".to_string() } else { face.clone() };
            let line_em = if drawn.starts_with("MS-") { 1.0 } else { win };
            let got = stacked_pitch_em(Some(&name), c, || line_em);
            let tol = if face.starts_with("Yu") { 0.02 } else { 0.01 };
            assert!((got - step).abs() < tol, "{face} {kind}: measured {step}, got {got}");
            checked += 1;
        }
        assert!(checked > 100, "{checked}");
    }

    /// A character the typeface has no glyph for is drawn in MS Gothic, whatever the typeface's line is.
    #[test]
    fn an_east_asian_character_of_a_latin_typeface_takes_ms_gothics_line() {
        assert!((stacked_pitch_em(Some("Arial"), 'あ', || 1.1172) - 7.0 / 6.0).abs() < 1e-6);
        assert!((stacked_pitch_em(Some("Arial"), 'A', || 1.1172) - 7.0 / 6.0 * 1.1172).abs() < 1e-6);
    }

    const ORIGINS: &str = include_str!("../../../tasks/benchmark/325-vertical-wordart-origins-powerpoint-20261203.tsv");

    /// The Windows ascent and descent (ems) of a typeface of the Office table (`office_font_face`), else the PowerPoint values of `office_metrics`.
    fn face_metrics(name: &str) -> Option<(f32, f32)> {
        office_font_face(name, false, false).map(|m| ((m.win_ascent / m.units_per_em) as f32, (m.win_descent / m.units_per_em) as f32)).or_else(|| office_metrics(name))
    }

    /// Where PowerPoint puts each glyph of WordArt vertical writing (`wordArtVert` left to right, `wordArtVertRtl` right to left), relative to the first glyph of the shape, in 513 glyphs of PowerPoint
    /// 16.0.20527's PDFs (`scripts/corpus/k325_wordart_vertical_probe.py origins`): kana, kanji and Latin letters and digits in 10 typefaces at 20 pt, ー 「」 （） in a Latin run (drawn in MS Gothic),
    /// every ASCII punctuation mark and 21 general ones at 14 pt in Arial (the sideways ones, `stands_sideways`, among them). Tolerance: 0.6 pt (the PDF's origins are rounded to 0.1 pt and the table's
    /// advances to 0.0001 em), and what the two things not understood cost: Yu Gothic and Yu Mincho's line is 0.3 to 0.8 % more than their typographic metrics (0.02 em of each cell before the glyph along the
    /// column), and the columns of MS Gothic and BIZ UDGothic are 1.182 em apart in the mixed lines of the 20 pt probe and 1.2 em in the lines of kana only, against 7/6 (0.035 em of each column before it across; neither is explained: not the rounding to pixels, which would not keep 1.182 at 40 pt). Advances of vertical forms (ー 「」 （） 、。) are not in the
    /// table (the glyph is the font's vertical one), so those glyphs are compared along the column only.
    #[test]
    fn origins() {
        let mut cases: Vec<(&str, Vec<Vec<&str>>)> = Vec::new();
        for line in ORIGINS.lines().skip(1) {
            let f: Vec<&str> = line.split('\t').collect();
            if cases.last().is_none_or(|(c, _)| *c != f[0]) {
                cases.push((f[0], Vec::new()));
            }
            cases.last_mut().unwrap().1.push(f);
        }
        let (mut checked, mut worst) = (0, 0.0f32);
        for (case, rows) in &cases {
            let (rtl, face, size): (bool, &str, f32) = (rows[0][1] == "R", rows[0][2], rows[0][3].parse().unwrap());
            let Some(face_line) = face_metrics(face) else { continue };
            let column = stacked_cell_em(Some(face), 'A', || face_line).0 * size;
            let mut cells = Vec::new();
            let mut boxes = Vec::new();
            for r in rows {
                let c = char::from_u32(u32::from_str_radix(r[6], 16).unwrap()).unwrap();
                let c = if c == '\u{a5}' { '\\' } else { c };
                let drawn = r[7];
                let advance: f32 = r[8].parse::<f32>().unwrap() * size;
                // A character of a Latin typeface that is East Asian is drawn in MS Gothic (or MS Mincho): its own line.
                let drawn_line = face_metrics(drawn).unwrap_or(face_line);
                let (pitch, ascent, descent) = stacked_cell_em(Some(face), c, || drawn_line);
                let (ascent, descent) = if drawn != face { (ascent * size, descent * size) } else { (drawn_line.0 * size, drawn_line.1 * size) };
                let vertical_form = "ー「」（）、。".contains(c) && drawn != "Arial";
                let sideways = !vertical_form && stands_sideways(c);
                let h = if vertical_form { size } else if sideways { advance } else { pitch * size };
                cells.push((column, h, r[4].parse::<usize>().unwrap()));
                boxes.push(((column, h, ascent, descent), (vertical_form, sideways), advance));
            }
            let flow = Flow { insets: (0.0, 0.0, 0.0, 0.0), wrap: false, rtl, anchor: VerticalAnchor::Top, align: TextAlign::Left };
            let (spots, _) = place_in_columns(&cells, (10000.0, 10000.0), flow);
            let origin = |i: usize| super::origin_in_cell(boxes[i].0, boxes[i].1, spots[i], boxes[i].2);
            let first = origin(0);
            let (x0, y0): (f32, f32) = (rows[0][9].parse().unwrap(), rows[0][10].parse().unwrap());
            let yu = face.starts_with("Yu");
            for (i, r) in rows.iter().enumerate() {
                let (x, y): (f32, f32) = (r[9].parse::<f32>().unwrap() - x0, r[10].parse::<f32>().unwrap() - y0);
                let (gx, gy) = (origin(i).0 - first.0, origin(i).1 - first.1);
                let before: f32 = rows[..i].iter().filter(|p| p[4] == r[4]).count() as f32;
                let columns: f32 = r[4].parse().unwrap();
                let along = 0.6 + if yu { 0.02 * size * before } else { 0.0 };
                let across = 0.6 + if face.starts_with("MS Gothic") || face.starts_with("BIZ UD") { 0.035 * size * columns } else { 0.0 };
                assert!((gy - y).abs() < along, "{case} {} {}: PowerPoint y {y}, ours {gy}", r[5], r[6]);
                worst = worst.max((gy - y).abs());
                checked += 1;
                if !"ー「」（）、。".contains(char::from_u32(u32::from_str_radix(r[6], 16).unwrap()).unwrap()) {
                    assert!((gx - x).abs() < across, "{case} {} {}: PowerPoint x {x}, ours {gx}", r[5], r[6]);
                    worst = worst.max((gx - x).abs());
                }
            }
        }
        assert!(checked > 300, "{checked} glyphs, worst {worst}");
    }
}
