// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0129 T37-T41: what the UI's text does in its box, found from what the windows painted (no change to the drawing code).
//!
//! The windows record their paint commands (`Window::record_paints`): each glyph with its origin and the content mask (the clip) it was
//! painted in. The glyphs of a line are put together into a run, whose ink (the glyphs' own extents) is compared with the clip: a run that
//! reaches past the clip is cut (`cut`), one wholly outside it is not shown (`hidden`), and two runs of one window whose ink crosses
//! overlap (`overlap`). A run ending in an ellipsis is listed as `ellipsis`. The text of a run is found again from its glyphs, by laying out
//! the characters of the language's tables and matching glyph ids, so that a finding names the words.
//!
//! What is not counted as a fault, and where each allowance comes from (the probe reads what was painted, so it has to tell a fault from how a script is drawn):
//! * **A hair of ink** (`cut` needs more than a tenth of an em, and at least a pixel, past the clip; a quarter of an em for the scripts that stack marks over their letters): a glyph's ink is not its advance. A conjunct, a matra or a tall letter of the Indic scripts reaches
//!   past the advance of the last character of a line (the glyph's box in the font file against its advance width); the clip is cut at the advance.
//! * **Pieces of one line that touch by less than an em** (not `overlap`): the glyphs of a line are put together into runs where the x goes on or steps back by a mark; a script that draws a vowel sign
//!   or a tone mark beside its base (Thai, the Indic scripts), the header line of Devanagari (which joins the words) and a font change in a line make several runs of one line, and their ink touches.
//!   A text that runs into another one is deeper in it than that.
//! * **A single narrow glyph** (a mark drawn over the letter before it) is not a text of its own.
//! * **Figures alone** (a ruler's marks, a scale, a count) and **a line cut at the top or the bottom** (the clip of a half shown button or line of a scrolled view is the part of it that shows) are
//!   `scrolled`: a view shows a part of its content at its edge. In a narrow touch window (`bars_scroll`) the bars scroll sideways and show the end of their last item at the window's edge likewise.
//!   So does the strip of tabs of a narrow settings window (K0148 item 11: the tabs that do not fit scroll sideways): a label that its edge cuts is the part of the tab that shows.
use std::collections::HashMap;

use gpui_kit::*;

use super::Scenario;

/// One painted text run decoded from the windows' recorded paint commands (for cell/tooltip checks such as #456).
#[derive(Clone, Debug)]
pub struct PaintedRun {
    pub window: usize,
    pub text: String,
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
    pub font_size: f32,
    pub clip: Bounds<Pixels>,
    /// Wholly outside its clip rect.
    pub hidden: bool,
    /// Covered completely by an opaque quad painted after this run.
    pub covered: bool,
}

/// One thing found on a screen.
#[derive(Clone, Debug)]
pub struct Finding {
    /// `cut`, `hidden`, `overlap`, `ellipsis` or `scrolled` (a part of a scrolled view's edge or of figures: not a fault).
    pub kind: &'static str,
    /// The words (for an overlap, both, joined by ` | `).
    pub text: String,
    /// How far past the clip (or into the other run), in logical pixels (0 for `hidden` and `ellipsis`).
    pub px: f32,
    /// Where (the left and top of the run's ink in the window).
    pub at: (f32, f32),
    /// Which window of the application (0: the first).
    pub window: usize,
    /// The family of the font the first glyph of the run was drawn with (a fallback font for a script the main font lacks).
    pub font: String,
}

#[derive(Clone)]
struct Run {
    window: usize,
    glyphs: Vec<(FontId, GlyphId)>,
    font_size: f32,
    left: f32,
    right: f32,
    /// The glyphs' body: from the x-height to the baseline.
    top: f32,
    bottom: f32,
    clip: Bounds<Pixels>,
    /// The places in the paint record of its first and last glyph.
    first: usize,
    last: usize,
}

thread_local! {
    static DECODED: std::cell::RefCell<HashMap<(FontId, GlyphId), String>> = std::cell::RefCell::new(HashMap::new());
    static DONE_FONTS: std::cell::RefCell<std::collections::HashSet<(FontId, u64)>> = std::cell::RefCell::new(std::collections::HashSet::new());
    static DONE_PIECES: std::cell::RefCell<std::collections::HashSet<(FontId, String)>> = std::cell::RefCell::new(std::collections::HashSet::new());
    /// The pieces shaped in a UI font for the fonts the app has no name for, by the font they were shaped in (its family, weight and style): the UI
    /// font is the scenario's (another family in another UI language), so what an earlier scenario shaped in its own says nothing of this one's.
    static DONE_UI_PIECES: std::cell::RefCell<std::collections::HashSet<(String, String)>> = std::cell::RefCell::new(std::collections::HashSet::new());
    static GLYPH_INK_CACHE: std::cell::RefCell<HashMap<(FontId, GlyphId, u32), Option<(f32, f32)>>> = std::cell::RefCell::new(HashMap::new());
    static X_HEIGHT_CACHE: std::cell::RefCell<HashMap<(FontId, u32), f32>> = std::cell::RefCell::new(HashMap::new());
    /// The fonts whose character map was read for the candidates (`decode_fonts`).
    static DONE_CMAP: std::cell::RefCell<std::collections::HashSet<(FontId, u64)>> = std::cell::RefCell::new(std::collections::HashSet::new());
    /// The platform text system the caches above are of: a font's number is that text system's.
    static CACHED_FOR: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Where the sheet's column headings were drawn in the frame read last (`record_column_headings`).
    static COLUMN_HEADINGS: std::cell::Cell<Option<Bounds<Pixels>>> = const { std::cell::Cell::new(None) };
}

/// The sheet drew its column headings here (the strip above the cells, without the row headings' room).
pub fn record_column_headings(bounds: Bounds<Pixels>) {
    COLUMN_HEADINGS.with(|c| c.set(Some(bounds)));
}

/// Whether `text`, painted from `left` to `right` in `clip`, is a column's letters that the side edge of the sheet cuts (`strip`: where the column headings are): the one kind of cut text of the strip that is
/// no fault. Letters their own column is too narrow for end before the edge, and other words are not a column's letters: those are cut texts as anywhere.
pub fn is_last_column_heading(text: &str, (left, right): (f32, f32), clip: Bounds<Pixels>, strip: Bounds<Pixels>) -> bool {
    let f = |b: Bounds<Pixels>| (f32::from(b.left()), f32::from(b.right()), f32::from(b.top()), f32::from(b.bottom()));
    let ((cl, cr, ct, cb), (sl, sr, st, sb)) = (f(clip), f(strip));
    let right_edge = right > cr && left >= cl - 0.5 && (cr - sr).abs() < 0.5;
    let left_edge = left < cl && right <= cr + 0.5 && (cl - sl).abs() < 0.5;
    (right_edge || left_edge) && ct >= st - 0.5 && cb <= sb + 0.5 && (1..=3).contains(&text.len()) && text.chars().all(|c| c.is_ascii_uppercase())
}

/// Forget what was learnt of another platform text system's fonts (an earlier scenario's app): the numbers of the fonts are its own.
fn caches_for(text_system: &std::sync::Arc<dyn gpui_kit::PlatformTextSystem>) {
    let at = std::sync::Arc::as_ptr(text_system) as *const () as usize;
    if CACHED_FOR.with(|c| c.replace(at)) != at {
        DECODED.with(|c| c.borrow_mut().clear());
        DONE_FONTS.with(|c| c.borrow_mut().clear());
        DONE_PIECES.with(|c| c.borrow_mut().clear());
        DONE_UI_PIECES.with(|c| c.borrow_mut().clear());
        GLYPH_INK_CACHE.with(|c| c.borrow_mut().clear());
        X_HEIGHT_CACHE.with(|c| c.borrow_mut().clear());
        DONE_CMAP.with(|c| c.borrow_mut().clear());
    }
}

fn hash_bounds(b: &Bounds<Pixels>, h: &mut impl std::hash::Hasher) {
    use std::hash::Hash;
    [f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height)].map(f32::to_bits).hash(h);
}

fn hash_hsla(c: &Hsla, h: &mut impl std::hash::Hasher) {
    use std::hash::Hash;
    [c.h, c.s, c.l, c.a].map(f32::to_bits).hash(h);
}

fn hash_paint_record(record: &PaintRecord, h: &mut impl std::hash::Hasher) {
    use std::hash::Hash;
    std::mem::discriminant(record).hash(h);
    match record {
        PaintRecord::Quad { bounds, clip, background, border_color, border_widths, corner_radii, border_style } => {
            hash_bounds(bounds, h);
            hash_bounds(clip, h);
            background.as_solid().map(|c| [c.h, c.s, c.l, c.a].map(f32::to_bits)).hash(h);
            hash_hsla(border_color, h);
            [f32::from(border_widths.top), f32::from(border_widths.right), f32::from(border_widths.bottom), f32::from(border_widths.left)].map(f32::to_bits).hash(h);
            [f32::from(corner_radii.top_left), f32::from(corner_radii.top_right), f32::from(corner_radii.bottom_right), f32::from(corner_radii.bottom_left)].map(f32::to_bits).hash(h);
            std::mem::discriminant(border_style).hash(h);
        }
        PaintRecord::Path { outline, triangles, color, clip } => {
            outline.is_some().hash(h);
            triangles.len().hash(h);
            color.as_solid().map(|c| [c.h, c.s, c.l, c.a].map(f32::to_bits)).hash(h);
            hash_bounds(clip, h);
        }
        PaintRecord::Glyph { origin, font_id, glyph_id, font_size, color, transformation, emoji, clip, turned_clip } => {
            [f32::from(origin.x), f32::from(origin.y), f32::from(*font_size)].map(f32::to_bits).hash(h);
            font_id.0.hash(h);
            glyph_id.0.hash(h);
            hash_hsla(color, h);
            transformation.is_some().hash(h);
            emoji.hash(h);
            hash_bounds(clip, h);
            turned_clip.is_some().hash(h);
        }
        PaintRecord::Image { bounds, clip, crop, rotation, flip_h, flip_v, elliptical, frame_index, grayscale, opacity, image, .. } => {
            hash_bounds(bounds, h);
            hash_bounds(clip, h);
            hash_bounds(crop, h);
            [rotation.to_bits(), opacity.to_bits()].hash(h);
            (flip_h, flip_v, elliptical, frame_index, grayscale, image.id).hash(h);
        }
        PaintRecord::Line { bounds, color, wavy, clip } => {
            hash_bounds(bounds, h);
            hash_hsla(color, h);
            wavy.hash(h);
            hash_bounds(clip, h);
        }
        PaintRecord::Shadow { bounds, color, blur_radius, inset, element, clip, .. } => {
            hash_bounds(bounds, h);
            hash_hsla(color, h);
            f32::from(*blur_radius).to_bits().hash(h);
            inset.hash(h);
            hash_bounds(element, h);
            hash_bounds(clip, h);
        }
    }
}

fn flush(run: &mut Option<Run>, out: &mut Vec<Run>) {
    if let Some(r) = run.take() {
        out.push(r);
    }
}

impl Scenario {
    /// What the windows now show, as findings (see the module). `candidates`: the characters the screen's words may be made of (the language's tables).
    pub fn ui_text_findings(&mut self, candidates: &str) -> Vec<Finding> {
        self.ui_text_findings_in(candidates, false)
    }

    /// Returns all decoded non-empty text runs currently painted in the windows, along with their bounds, clips, and visibility.
    pub fn ui_painted_runs(&mut self, candidates: &str) -> Vec<PaintedRun> {
        let (runs, quads, _) = self.capture_runs(candidates);
        let text_of = |r: &Run| -> String { DECODED.with(|d| { let d = d.borrow(); r.glyphs.iter().map(|g| d.get(g).map(|s| s.as_str()).unwrap_or("\u{fffd}")).collect() }) };
        let mut out = Vec::with_capacity(runs.len());
        for r in &runs {
            let text = text_of(r);
            if text.trim().is_empty() {
                continue;
            }
            let clip = r.clip;
            let (cl, cr, ct, cb) = (f32::from(clip.left()), f32::from(clip.right()), f32::from(clip.top()), f32::from(clip.bottom()));
            let hidden = r.right <= cl || r.left >= cr || r.bottom <= ct || r.top >= cb;
            let covered = if hidden {
                false
            } else {
                let (vx0, vx1) = (r.left.max(cl), r.right.min(cr));
                let (vy0, vy1) = (r.top.max(ct), r.bottom.min(cb));
                quads.iter().any(|(w, place, q)| {
                    *w == r.window
                        && *place > r.last
                        && f32::from(q.left()) <= vx0
                        && f32::from(q.right()) >= vx1
                        && f32::from(q.top()) <= vy0
                        && f32::from(q.bottom()) >= vy1
                })
            };
            out.push(PaintedRun {
                window: r.window,
                text,
                left: r.left,
                right: r.right,
                top: r.top,
                bottom: r.bottom,
                font_size: r.font_size,
                clip,
                hidden,
                covered,
            });
        }
        out
    }

    fn capture_runs(&mut self, candidates: &str) -> (Vec<Run>, Vec<(usize, usize, Bounds<Pixels>)>, Vec<Size<Pixels>>) {
        self.cx.update(|app| caches_for(app.text_system().platform_text_system()));
        let handles = self.cx.update(|app| app.windows());
        COLUMN_HEADINGS.with(|c| c.set(None));
        // What the windows paint is read when it has stopped changing: a frame that is drawn again is the same frame (fonts, pictures and layouts the first frames asked for have come; the text of a
        // script that a fallback font draws is shaped with the font that is there, not with one that is still being found). At most ten frames are waited for.
        let mut recorded: Vec<Vec<PaintRecord>> = Vec::new();
        let mut last_signature: Option<Vec<u64>> = None;
        for _ in 0..10 {
            for h in &handles {
                self.cx.update_window(*h, |_, window, _| {
                    window.record_paints();
                    window.refresh();
                }).ok();
            }
            self.cx.run_until_parked();
            recorded = handles.iter().map(|h| self.cx.update_window(*h, |_, window, _| window.take_recorded_paints().unwrap_or_default()).unwrap_or_default()).collect();
            let signature: Vec<u64> = recorded
                .iter()
                .map(|records| {
                    use std::hash::Hasher;
                    let mut hasher = std::collections::hash_map::DefaultHasher::new();
                    for record in records {
                        hash_paint_record(record, &mut hasher);
                    }
                    hasher.finish()
                })
                .collect();
            if last_signature.as_ref() == Some(&signature) {
                break;
            }
            last_signature = Some(signature);
        }
        let mut runs: Vec<Run> = Vec::new();
        let mut quads: Vec<(usize, usize, Bounds<Pixels>)> = Vec::new();
        let sizes: Vec<Size<Pixels>> = handles.iter().map(|h| self.cx.update_window(*h, |_, window, _| window.viewport_size()).unwrap_or_default()).collect();
        for (index, h) in handles.iter().enumerate() {
            let records = self.cx.update_window(*h, |_, window, cx| {
                let _ = &window;
                let records = recorded[index].clone();
                let text_system = cx.text_system().clone();
                let mut current: Option<Run> = None;
                let mut out: Vec<Run> = Vec::new();
                let mut quads: Vec<(usize, Bounds<Pixels>)> = Vec::new();
                let mut last: Option<(f32, f32, f32, FontId)> = None;
                for (place, record) in records.into_iter().enumerate() {
                    // What is painted solid between two texts hides the first: it is not text spilling over text.
                    if let PaintRecord::Quad { bounds, clip, background, .. } = &record {
                        if background.as_solid().is_some_and(|c| c.a >= 0.99) {
                            quads.push((place, bounds.intersect(clip)));
                        }
                        continue;
                    }
                    let PaintRecord::Glyph { origin, font_id, glyph_id, font_size, clip, emoji, transformation, .. } = record else { continue };
                    if transformation.is_some() {
                        continue;
                    }
                    let (x, y, size) = (f32::from(origin.x), f32::from(origin.y), f32::from(font_size));
                    let size_bits = size.to_bits();
                    // A new line when it jumps back or down, changes the size, the font or the clip, or leaves a gap of more than three ems.
                    let ink = if emoji {
                        Some((0.0f32, size))
                    } else {
                        GLYPH_INK_CACHE.with(|c| {
                            *c.borrow_mut().entry((font_id, glyph_id, size_bits)).or_insert_with(|| {
                                text_system
                                    .glyph_ink_extent(font_id, glyph_id, font_size)
                                    .map(|(l, r)| (f32::from(l), f32::from(r)))
                                    .or_else(|| {
                                        // On Windows DirectWrite, `glyph_ink_extent` rasterizes at ~1000 px
                                        // (`scale_factor = 1000 / size`), which exceeds DirectWrite's bitmap
                                        // limit for large (>= ~30 px) bold CJK glyphs. Measure at 16 px (512 px
                                        // raster) and scale linearly; real whitespace glyphs still return None.
                                        (size > 16.0).then(|| {
                                            text_system
                                                .glyph_ink_extent(font_id, glyph_id, px(16.0))
                                                .map(|(l, r)| {
                                                    let scale = size / 16.0;
                                                    (f32::from(l) * scale, f32::from(r) * scale)
                                                })
                                        })?
                                    })
                            })
                        })
                    };
                    // (A mark that is drawn over the letter before it - a Thai vowel sign, an Arabic or Hebrew point, a Devanagari matra - steps back, and is narrow.)
                    let narrow = ink.is_some_and(|(l, r)| r - l < size * 0.6);
                    let continues = last.is_some_and(|(lx, ly, ls, lf)| (ly - y).abs() < 0.5 && (x >= lx - 0.01 || (narrow && x >= lx - size)) && x - lx < size * 3. && (ls - size).abs() < 0.01 && (lf == font_id || narrow))
                        && current.as_ref().is_some_and(|r| r.clip == clip);
                    if !continues {
                        flush(&mut current, &mut out);
                    }
                    last = Some((x, y, size, font_id));
                    let x_height = X_HEIGHT_CACHE.with(|c| {
                        *c.borrow_mut().entry((font_id, size_bits)).or_insert_with(|| f32::from(text_system.x_height(font_id, font_size)))
                    });
                    let r = current.get_or_insert_with(|| Run {
                        window: index,
                        glyphs: Vec::new(),
                        font_size: size,
                        left: f32::MAX,
                        right: f32::MIN,
                        top: y - x_height,
                        bottom: y,
                        clip,
                        first: place,
                        last: place,
                    });
                    r.last = place;
                    r.glyphs.push((font_id, glyph_id));
                    if let Some((l, rr)) = ink {
                        r.left = r.left.min(x + l);
                        r.right = r.right.max(x + rr);
                    }
                }
                flush(&mut current, &mut out);
                (out, quads)
            });
            if let Ok((found, q)) = records {
                runs.extend(found.into_iter().filter(|r| r.left < r.right));
                quads.extend(q.into_iter().map(|(place, b)| (index, place, b)));
            }
        }
        // The words of the runs.
        let fonts: Vec<FontId> = {
            let mut f: Vec<FontId> = runs.iter().flat_map(|r| r.glyphs.iter().map(|g| g.0)).collect();
            f.sort_by_key(|f| f.0);
            f.dedup();
            f
        };
        self.decode_fonts(&fonts, candidates);
        (runs, quads, sizes)
    }

    /// As `ui_text_findings`; with `bars_scroll` (a narrow window on a touch device: its bars scroll sideways, K0061) a line that is cut by the window's own right or left edge is the part of a scrolled bar
    /// that shows at its end, `scrolled`, not a cut.
    pub fn ui_text_findings_in(&mut self, candidates: &str, bars_scroll: bool) -> Vec<Finding> {
        let (runs, quads, sizes) = self.capture_runs(candidates);
        let text_of = |r: &Run| -> String { DECODED.with(|d| { let d = d.borrow(); r.glyphs.iter().map(|g| d.get(g).map(|s| s.as_str()).unwrap_or("\u{fffd}")).collect() }) };
        let text_system = self.cx.update(|app| app.text_system().clone());
        let family_of = |r: &Run| -> String { r.glyphs.first().and_then(|g| text_system.get_font_for_id(g.0)).map(|f| f.family.to_string()).unwrap_or_default() };
        // The whole of the line that ends with run `i`: a line whose letters come from two fonts (a fallback for some of its characters) is painted as two runs, one glyph after the other.
        let line_of = |i: usize| -> String {
            let mut line = text_of(&runs[i]);
            for j in (0..i).rev() {
                let (before, after) = (&runs[j], &runs[j + 1]);
                let one_line = before.window == after.window && before.last + 1 == after.first && before.font_size == after.font_size && (before.bottom - after.bottom).abs() < 0.5 && before.clip == after.clip && before.left < after.left;
                if !one_line {
                    break;
                }
                line.insert_str(0, &text_of(before));
            }
            line
        };
        let mut out = Vec::new();
        for (i, r) in runs.iter().enumerate() {
            let text = text_of(r);
            if text.trim().is_empty() {
                continue;
            }
            let clip = r.clip;
            let (cl, cr, ct, cb) = (f32::from(clip.left()), f32::from(clip.right()), f32::from(clip.top()), f32::from(clip.bottom()));
            let wholly_out = r.right <= cl || r.left >= cr || r.bottom <= ct || r.top >= cb;
            if wholly_out {
                out.push(Finding { kind: "hidden", text: text.clone(), px: 0., at: (r.left, r.top), window: r.window, font: family_of(r) });
            } else {
                // Covered: a solid shape painted after this run (e.g. a modal dialog over the document or title bar) hides it completely.
                let (vx0, vx1) = (r.left.max(cl), r.right.min(cr));
                let (vy0, vy1) = (r.top.max(ct), r.bottom.min(cb));
                if quads.iter().any(|(w, place, q)| {
                    *w == r.window
                        && *place > r.last
                        && f32::from(q.left()) <= vx0
                        && f32::from(q.right()) >= vx1
                        && f32::from(q.top()) <= vy0
                        && f32::from(q.bottom()) >= vy1
                }) {
                    continue;
                }
                let across = (cl - r.left).max(r.right - cr);
                let down = (ct - r.top).max(r.bottom - cb);
                // A line the clip cuts across its width is words that do not fit: `cut`. A line it cuts at the top or the bottom is what a scrolled view shows at its edge (the clip of a half-shown
                // button is the part of it that shows: a page of 設定, a list): `scrolled`, not a fault. A bar that scrolls sideways shows the end of its last item at the window's edge likewise.
                let viewport = true;
                let window_width = sizes.get(r.window).map_or(f32::MAX, |s| f32::from(s.width));
                // The strip of tabs of the settings window scrolls sideways: what it clips at its left and right is the part of a tab that shows (the strip is probed as `settings-tabs`).
                let in_tab_strip = crate::scenario::button_probe::bounds("settings-tabs").is_some_and(|b| {
                    let (bl, br, bt, bb) = (f32::from(b.left()), f32::from(b.right()), f32::from(b.top()), f32::from(b.bottom()));
                    cl >= bl - 1.0 && cr <= br + 1.0 && ct >= bt - 1.0 && cb <= bb + 1.0
                });
                // The headings of a sheet's columns: the last column shown runs out of the window at the edge of the sheet, and its letters with it, as in Excel (a view of the sheet, not words that do
                // not fit). A heading its own column cuts ends before that edge.
                let last_column = COLUMN_HEADINGS.with(|c| c.get()).is_some_and(|b| is_last_column_heading(&text, (r.left, r.right), clip, b));
                let at_window_edge = last_column || (bars_scroll && (cr >= window_width - 1.0 || cl <= 1.0)) || in_tab_strip;
                // Figures alone (a ruler's marks, a scale, a count) are data the view shows a part of at its edge, not words of the language: `scrolled`. A hair (1 px: the glyph's ink against the box) is no cut.
                let figures = !text.chars().any(|c| c.is_alphabetic()) || at_window_edge;
                // (A tenth of an em, and at least a pixel: the ink of a glyph against the advance of the line's last character, the side bearing of a conjunct.)
                // (A script that stacks vowel and tone marks over its letters - the Indic scripts, Thai, Lao, Myanmar, Khmer - has them reach a quarter of an em past the letter's advance: the marks are
                // placed by the font, not by the advance.)
                let stacks_marks = text.chars().any(|c| matches!(c as u32, 0x0900..=0x0DFF | 0x0E00..=0x0EFF | 0x1000..=0x109F | 0x1780..=0x17FF));
                let hair = (r.font_size * if stacks_marks { 0.25 } else { 0.1 }).max(1.0);
                if across > hair && !figures {
                    out.push(Finding { kind: "cut", text: text.clone(), px: across.max(down), at: (r.left, r.top), window: r.window, font: family_of(r) });
                } else if across > 0.5 && figures {
                    out.push(Finding { kind: "scrolled", text: text.clone(), px: across, at: (r.left, r.top), window: r.window, font: family_of(r) });
                } else if down > 1.0 {
                    out.push(Finding { kind: if viewport || figures { "scrolled" } else { "cut" }, text: text.clone(), px: down, at: (r.left, r.top), window: r.window, font: family_of(r) });
                }
            }
            if !wholly_out && (text.ends_with('…') || text.ends_with("...")) {
                out.push(Finding { kind: "ellipsis", text: line_of(i), px: 0., at: (r.left, r.top), window: r.window, font: family_of(r) });
            }
        }
        // Two runs of one window whose ink crosses, both shown.
        let shown: Vec<&Run> = runs.iter().filter(|r| r.right > f32::from(r.clip.left()) && r.left < f32::from(r.clip.right()) && r.bottom > f32::from(r.clip.top()) && r.top < f32::from(r.clip.bottom())).collect();
        for (i, a) in shown.iter().enumerate() {
            for b in &shown[i + 1..] {
                if a.window != b.window {
                    continue;
                }
                // A lone narrow glyph is a mark drawn over the letter beside it (a vowel sign, a point; its font is another, so it is a run of its own), not a text that spills.
                let mark = |r: &Run| r.glyphs.len() <= 1 && r.right - r.left < r.font_size * 1.0;
                if mark(a) || mark(b) {
                    continue;
                }
                // The part of each that is shown.
                let (al, ar) = (a.left.max(f32::from(a.clip.left())), a.right.min(f32::from(a.clip.right())));
                let (bl, br) = (b.left.max(f32::from(b.clip.left())), b.right.min(f32::from(b.clip.right())));
                let dx = ar.min(br) - al.max(bl);
                let dy = a.bottom.min(b.bottom) - a.top.max(b.top);
                // Two pieces of one line (the same size, the same baseline) that touch by less than an em are neighbouring words or clusters of one text: the ink of an Indic matra, a Thai vowel, the
                // header line of Devanagari reaches past the advance and into the next word. A text that runs into another is deeper in it.
                let one_line = (a.bottom - b.bottom).abs() < 0.5 && (a.font_size - b.font_size).abs() < 0.01;
                if one_line && dx <= a.font_size {
                    continue;
                }
                if dx > 1.0 && dy > 1.0 {
                    // Covered: a solid shape painted after one and before the other hides the crossing place.
                    let (earlier, later) = if a.last < b.first { (a, b) } else { (b, a) };
                    let (x0, x1) = (a.left.max(b.left), a.right.min(b.right));
                    let (y0, y1) = (a.top.max(b.top), a.bottom.min(b.bottom));
                    if earlier.last < later.first
                        && quads.iter().any(|(w, place, q)| *w == a.window && *place > earlier.last && *place < later.first && f32::from(q.left()) <= x0 && f32::from(q.right()) >= x1 && f32::from(q.top()) <= y0 && f32::from(q.bottom()) >= y1)
                    {
                        continue;
                    }
                    let (ta, tb) = (text_of(a), text_of(b));
                    // The same words painted twice at nearly one place (a shadow, a bold made by painting twice) is one text.
                    if ta == tb && (a.left - b.left).abs() < 1.5 && (a.top - b.top).abs() < 1.5 {
                        continue;
                    }
                    out.push(Finding { kind: "overlap", text: format!("{ta} | {tb}"), px: dx, at: (a.left, a.top), window: a.window, font: family_of(a) });
                }
            }
        }
        out
    }

    /// Learns which character each glyph of `fonts` is, among `candidates` and the ASCII ones.
    fn decode_fonts(&mut self, fonts: &[FontId], candidates: &str) {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        candidates.hash(&mut hasher);
        let key = hasher.finish();
        let todo: Vec<FontId> = DONE_FONTS.with(|d| fonts.iter().copied().filter(|f| !d.borrow().contains(&(*f, key))).collect());
        if todo.is_empty() {
            return;
        }
        let mut chars: Vec<char> = (' '..='~').collect();
        chars.extend(candidates.chars().filter(|c| !c.is_control() && !c.is_ascii()));
        chars.sort();
        chars.dedup();
        // Each font's own character map, read by its number (the platform's): a face the app has no name for (one the system chose for letters the font
        // asked for has not) is read as well as one it named (K0282: the Japanese of the preview after other scenarios, whose fallback face is not the UI
        // font's). What shaping alone gives (the ligatures, the forms a font substitutes) comes from the pieces below.
        let platform = self.cx.update(|app| app.text_system().platform_text_system().clone());
        for &font_id in &todo {
            if DONE_CMAP.with(|d| !d.borrow_mut().insert((font_id, key))) {
                continue;
            }
            for &c in &chars {
                if let Some(glyph) = platform.glyph_for_char(font_id, c) {
                    DECODED.with(|d| { d.borrow_mut().entry((font_id, glyph)).or_insert_with(|| c.to_string()); });
                }
            }
        }
        // The ligatures of the Latin fonts are one glyph for several characters.
        let mut pieces: Vec<String> = chars.iter().map(|c| c.to_string()).collect();
        pieces.extend(["ff", "fi", "fl", "ffi", "ffl", "ft", "fj", "tt", "Th"].map(String::from));
        let window = self.window;
        let text_system = self.cx.update(|app| app.text_system().clone());
        let theme_family = self.cx.update(|app| { use gpui_kit::component::ActiveTheme as _; app.theme().font_family.clone() });
        self.cx.update_window(window.into(), |_, w, _| {
            let wts = w.text_system().clone();
            let unknown = todo.iter().any(|f| text_system.get_font_for_id(*f).is_none());
            for font_id in todo {
                let Some(font) = text_system.get_font_for_id(font_id) else { continue };
                for s in &pieces {
                    let already = DONE_PIECES.with(|p| p.borrow().contains(&(font_id, s.clone())));
                    if already {
                        continue;
                    }
                    let run = TextRun { len: s.len(), font: font.clone(), color: Hsla::default(), background_color: None, underline: None, strikethrough: None };
                    let layout = wts.layout_line(s, px(16.), &[run], None);
                    // Only a piece that is one glyph says which it is.
                    let glyphs: Vec<_> = layout.runs.iter().flat_map(|r| r.glyphs.iter().map(move |g| (r.font_id, g.id))).collect();
                    if glyphs.len() == 1 {
                        DECODED.with(|d| { d.borrow_mut().entry(glyphs[0]).or_insert_with(|| s.clone()); });
                    }
                    DONE_PIECES.with(|p| { p.borrow_mut().insert((font_id, s.clone())); });
                }
                DONE_FONTS.with(|d| { d.borrow_mut().insert((font_id, key)); });
            }
            // A font this app's text system has no name for (a font the system chose for letters the UI font has not, or one an app of an earlier scenario loaded:
            // the numbers are the platform's, one for the process): the letters are shaped in the UI font, in the weights the chrome uses, and each glyph is
            // recorded under the font it came out in (#456: Russian and accented letters came out as U+FFFD after other scenarios).
            if unknown {
                let window_font = w.text_style().font();
                let theme_font = Font { family: theme_family.clone(), ..window_font.clone() };
                // (Each font is remembered by itself, not by its place in this list: a scenario in another UI language has another UI font, whose fallback faces
                // are other faces, and its letters were left undecoded when the place was taken as done: K0282's preview after #491's Chinese UI.)
                for (base, weight) in [&window_font, &theme_font].into_iter().flat_map(|b| [FontWeight::NORMAL, FontWeight::MEDIUM, FontWeight::SEMIBOLD, FontWeight::BOLD].map(|w| (b, w))) {
                    let font = Font { weight, ..base.clone() };
                    let done_as = format!("{:?}|{:?}|{:?}", font.family, font.weight, font.style);
                    for s in &pieces {
                        if DONE_UI_PIECES.with(|p| p.borrow().contains(&(done_as.clone(), s.clone()))) {
                            continue;
                        }
                        let run = TextRun { len: s.len(), font: font.clone(), color: Hsla::default(), background_color: None, underline: None, strikethrough: None };
                        let layout = wts.layout_line(s, px(16.), &[run], None);
                        let glyphs: Vec<_> = layout.runs.iter().flat_map(|r| r.glyphs.iter().map(move |g| (r.font_id, g.id))).collect();
                        if glyphs.len() == 1 {
                            DECODED.with(|d| { d.borrow_mut().entry(glyphs[0]).or_insert_with(|| s.clone()); });
                        }
                        DONE_UI_PIECES.with(|p| { p.borrow_mut().insert((done_as.clone(), s.clone())); });
                    }
                }
            }
        }).ok();
    }
}
