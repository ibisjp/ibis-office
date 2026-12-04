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

    /// As `ui_text_findings`; with `bars_scroll` (a narrow window on a touch device: its bars scroll sideways, K0061) a line that is cut by the window's own right or left edge is the part of a scrolled bar
    /// that shows at its end, `scrolled`, not a cut.
    pub fn ui_text_findings_in(&mut self, candidates: &str, bars_scroll: bool) -> Vec<Finding> {
        let handles = self.cx.update(|app| app.windows());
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
                    use std::hash::{Hash, Hasher};
                    let mut hasher = std::collections::hash_map::DefaultHasher::new();
                    for record in records {
                        format!("{record:?}").hash(&mut hasher);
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
                    // A new line when it jumps back or down, changes the size, the font or the clip, or leaves a gap of more than three ems.
                    let ink = if emoji { Some((px(0.), font_size)) } else { text_system.glyph_ink_extent(font_id, glyph_id, font_size) };
                    // (A mark that is drawn over the letter before it - a Thai vowel sign, an Arabic or Hebrew point, a Devanagari matra - steps back, and is narrow.)
                    let narrow = ink.is_some_and(|(l, r)| f32::from(r) - f32::from(l) < size * 0.6);
                    let continues = last.is_some_and(|(lx, ly, ls, lf)| (ly - y).abs() < 0.5 && (x >= lx - 0.01 || (narrow && x >= lx - size)) && x - lx < size * 3. && (ls - size).abs() < 0.01 && (lf == font_id || narrow))
                        && current.as_ref().is_some_and(|r| r.clip == clip);
                    if !continues {
                        flush(&mut current, &mut out);
                    }
                    last = Some((x, y, size, font_id));
                    let x_height = f32::from(text_system.x_height(font_id, font_size));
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
                        r.left = r.left.min(x + f32::from(l));
                        r.right = r.right.max(x + f32::from(rr));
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
        let text_of = |r: &Run| -> String { DECODED.with(|d| { let d = d.borrow(); r.glyphs.iter().map(|g| d.get(g).map(|s| s.as_str()).unwrap_or("\u{fffd}")).collect() }) };
        let text_system = self.cx.update(|app| app.text_system().clone());
        let family_of = |r: &Run| -> String { r.glyphs.first().and_then(|g| text_system.get_font_for_id(g.0)).map(|f| f.family.to_string()).unwrap_or_default() };
        let mut out = Vec::new();
        for r in &runs {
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
                let at_window_edge = (bars_scroll && (cr >= window_width - 1.0 || cl <= 1.0)) || in_tab_strip;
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
                out.push(Finding { kind: "ellipsis", text, px: 0., at: (r.left, r.top), window: r.window, font: family_of(r) });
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
        // The ligatures of the Latin fonts are one glyph for several characters.
        let mut pieces: Vec<String> = chars.iter().map(|c| c.to_string()).collect();
        pieces.extend(["ff", "fi", "fl", "ffi", "ffl", "ft", "fj", "tt", "Th"].map(String::from));
        let window = self.window;
        let text_system = self.cx.update(|app| app.text_system().clone());
        self.cx.update_window(window.into(), |_, w, _| {
            let wts = w.text_system().clone();
            for font_id in todo {
                let Some(font) = text_system.get_font_for_id(font_id) else { continue };
                for s in &pieces {
                    let run = TextRun { len: s.len(), font: font.clone(), color: Hsla::default(), background_color: None, underline: None, strikethrough: None };
                    let layout = wts.layout_line(s, px(16.), &[run], None);
                    // Only a piece that is one glyph says which it is.
                    let glyphs: Vec<_> = layout.runs.iter().flat_map(|r| r.glyphs.iter().map(move |g| (r.font_id, g.id))).collect();
                    if glyphs.len() == 1 {
                        DECODED.with(|d| { d.borrow_mut().entry(glyphs[0]).or_insert_with(|| s.clone()); });
                    }
                }
                DONE_FONTS.with(|d| { d.borrow_mut().insert((font_id, key)); });
            }
        }).ok();
    }
}
