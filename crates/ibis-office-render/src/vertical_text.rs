// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Unicode UAX #50 orientation; OpenType's vertical glyphs belong to the font.
use gpui_kit::{Font, FontFeatures};
pub fn upright(c: char) -> bool {
    if word_turns(c) {
        return false;
    }
    match orientation(c) {
        unicode_vo::Orientation::Rotated => word_keeps_upright(c),
        _ => true,
    }
}

/// Whether PowerPoint stands `c` in a column of vertical text (`vert="eaVert"`): Word's orientation (`upright`, UAX #50 with Word's few differences)
/// except where PowerPoint turns a character UAX #50 sets upright, which are whole ranges of the Unicode blocks, not single characters.
/// Microsoft PowerPoint for Windows (365), the XPS of a frame of `vert="eaVert"` in ＭＳ 明朝 18 pt with each character between two あ (issue #188,
/// `tasks/doc/requests/2026-11-14-188-word-result.md` 1): PowerPoint lays down the Latin-1 Supplement (§ ° × U+00A0..00FF), the Letterlike
/// Symbols and Number Forms (℃ Ⅰ U+2100..218F), the Miscellaneous Technical block (⌘ ⏰ ⌒ U+2300..23FF), the Mathematical Alphanumeric Symbols
/// (𝒜), the Mahjong, Domino and Playing Cards blocks (🂡 U+1F000..1F0FF) and the private use areas (U+E000..F8FF and planes 15 and 16),
/// and stands what UAX #50 and Word's table stand elsewhere (Hangul, the supplementary kanji, 😀, ☆ ♪ ① ❶ ➀ ✓ ■ and the brackets 〖〗 〘〙 〚〛 in
/// all five typefaces measured). The arrows, the box drawing characters, the Greek letters and the mathematical operators are turned by
/// UAX #50 already. Not found as a rule: ✂ U+2702 is turned and ✓ ❶ ➀ stand in the same Dingbats block; the block stays UAX #50's.
pub fn powerpoint_upright(c: char) -> bool {
    // ☞ (U+261E, UAX #50 R) stands in PowerPoint's vertical text in 20 of the 21 typefaces of the reporter's n5 file (GitHub issue #188). ‚ ‛ „ (R) stand
    // in 14 of the 21 only: the typeface decides, not asked here.
    if c == '\u{261E}' {
        return true;
    }
    if !upright(c) {
        return false;
    }
    // PowerPoint turns these though UAX #50 stands them, in every one of the 21 typefaces of the reporter's n5 file (GitHub issue #188; Windows
    // PowerPoint, `vert="eaVert"`): the Hangzhou numerals 〡..〩 and 〸 〹 〺, 〾 〿, the parenthesized and circled Hangul-and-ideograph numbers
    // ㉠..㉿ (U+3260..327F). Of the characters of the same file that differ in only some of the typefaces (Ⓐ..Ⓩ 7 of 21, ㉈..㉏ 15, ⓪ ⓫.. ▷ ◁ 2) the
    // typeface decides, which this table does not ask.
    if matches!(c as u32, 0x3021..=0x3029 | 0x3038..=0x303A | 0x303E | 0x303F | 0x3260..=0x327F) {
        return false;
    }
    !matches!(c as u32, 0x00A0..=0x00FF | 0x2100..=0x218F | 0x2300..=0x23FF | 0x1D400..=0x1D7FF | 0x1F000..=0x1F0FF | 0xE000..=0xF8FF | 0xF0000..=0x10FFFF)
}

/// Whether the base-less combining marks at the start of a vertical line (paragraph start, after a line break, after a tab) share one em cell of the column, the
/// character `next` that follows them being what Word looks at. Word's PDFs of `m138-nobase-probe*.docx` (#M138, ＭＳ 明朝 10.5 pt, 1 to 4 marks of U+0300..033B):
/// before ❶ ① ○ ★ ■ ※ ✓ the whole run of marks is ONE 1 em cell whatever its length, the marks across the column on the cell's top; before 亜 あ ア ㈱ 「 ０ Ａ
/// (full width) and before a, 1, α, ― (turned) each mark takes its own half em (n marks, n/2 em), as they do anywhere else in a line (after a character, horizontally).
/// What the first group has that the second lacks: they are upright (UAX #50 U or Tu, Word's orientation: `upright`) and not full width (East Asian Width A or N,
/// not W or F). Word looks to cluster the marks with such a symbol as one unit set in the half-width way (the symbol's own half-width form is the unit), while a full width
/// character is a unit of its own (the marks stand beside it), and a turned character is laid along the column, where the marks too are laid along it. After a
/// character (亜, the same ❶) the marks are a run of their own again: the rule is for a line's start only. This is one reading that fits all 18 symbols and
/// letters measured; a symbol the probes did not have is by this rule, not measured.
pub fn baseless_marks_share_a_cell(next: char) -> bool {
    use unicode_width::UnicodeWidthChar;
    upright(next) && next.width() == Some(1)
}

/// UAX #50 orientation with Word's one difference in the Tr set: ； (U+FF1B) is Tu there. Word's PDF of GitHub issue 120's test.docx (游明朝 of Windows,
/// whose GSUB `vert` has ： but no ；, ？ or ！) draws ； upright with its horizontal glyph in its own cell, under ： (which takes its `vert` glyph),
/// where UAX #50 Tr turned it. Of the 27 Tr characters of the 455 of that document ； is the only one without a vertical glyph in the font, so the
/// only one this rule changes.
fn orientation(c: char) -> unicode_vo::Orientation {
    match c {
        '\u{FF1B}' => unicode_vo::Orientation::TransformedOrUpright,
        _ => unicode_vo::char_orientation(c),
    }
}

/// Whether Word turns `c` in vertical text though UAX #50 sets it upright. Word's PDF of `uniq.docx` (GitHub issue 54: the 455 different characters of
/// gakusyosi's test.docx, one to a line between two あ, in 游明朝 with the East Asian hint; Microsoft 365 16.0.20527) turns ± × ÷ ∞ ∴ ∵, the six
/// characters where UAX #50 revision 17 (Unicode 15) says upright and the Word of the PDF has the older, rotated, orientation; every other
/// character measured, 453 of the 455, agrees with UAX #50 plus `word_keeps_upright`.
fn word_turns(c: char) -> bool {
    matches!(c, '\u{00B1}' | '\u{00D7}' | '\u{00F7}' | '\u{221E}' | '\u{2234}' | '\u{2235}') || word_turns_symbol(c)
}

/// More characters UAX #50 sets upright and Word turns (the same older orientation as ± × ÷): ¼ ½ ¾ (U+00BC..00BE), ⅓ ⅔ ⅕ (U+2153..2155) and
/// the Miscellaneous Technical characters ⎾ ⎿ (U+23BE, U+23BF) and ⏀ .. ⏌ (U+23C0..23CC). Word's PDF of `fullwidth-symbols-all.docx` (#M125, GitHub issue
/// 54's F4, ＭＳ 明朝 and 游明朝 in vertical text; Microsoft 365) lays each of the 22 down, in both typefaces; the half-width ones of them take the half
/// of an em along the column as the turned Latin letters do (their advance in the font, which the layout takes for a character that is not upright).
/// ™ (U+2122) is laid down too (Windows Word's PDF of 5 typefaces, GitHub issue #188). © and ® (U+00A9, U+00AE) are laid down too, the half-width ones of ＭＳ 明朝 (Word's PDF of the marked copy, #M136: turned, 5.28 pt of the 10.56 pt text each; the
/// first reading took them for upright). The other characters of those blocks the document has (§ 〓, ⌅ ⌘, ♩ ◁ ‼ ...) stay upright in Word, as UAX #50 has them. Characters of the same
/// blocks the document does not have (⅐ ⅛ ⏍ ...) are not measured, and stay as UAX #50.
fn word_turns_symbol(c: char) -> bool {
    matches!(c as u32, 0x00A9 | 0x00AE | 0x00BC..=0x00BE | 0x2122 | 0x2150..=0x2155 | 0x215B..=0x215E | 0x23BE..=0x23CD)
}

/// Whether Word keeps `c` upright in vertical text though UAX #50 turns it (same PDF): the quotation marks ‘ ’ “ ” (U+2018, U+2019, U+201C,
/// U+201D), ⇒ ⇔ (U+21D2, U+21D4), Å (U+212B) and ⁄ ⁋ ⁕ ⁜ (U+2044, U+204B, U+2055, U+205C; GitHub issue #188's n5 file: Word stands all four in the 21 typefaces
/// it was tried in, where UAX #50 turns them), which take the East Asian font of a run with the East Asian hint, and the fullwidth forms
/// (＋ is upright already; － ＜ ＝ ＞ are the ones UAX #50 turns). The other East Asian Ambiguous characters UAX #50 turns (Greek and Cyrillic
/// letters, the mathematical operators, the arrows → ← ↑ ↓, the box-drawing characters ─ ┌ ╂ ...) are turned by Word too: 192 of the 199
/// measured; an earlier rule that kept all East Asian Ambiguous characters upright was wrong for them.
fn word_keeps_upright(c: char) -> bool {
    use unicode_width::UnicodeWidthChar;
    matches!(c, '\u{2018}' | '\u{2019}' | '\u{201C}' | '\u{201D}' | '\u{21D2}' | '\u{21D4}' | '\u{212B}' | '\u{2044}' | '\u{204B}' | '\u{2055}' | '\u{205C}') || c.width() == Some(2)
}

/// Whether the font's vertical glyph (`vert`/`vrt2`) is used for `c`: UAX #50 Tu and Tr only (U, such as §, keeps its glyph). A character UAX #50 turns that
/// stays upright only because it took the East Asian font keeps its horizontal glyph: Word's PDF
/// draws the plain ‘ ’ “ ” ⇒ ⇔ in all four typefaces, where Hiragino and Yu fonts have vertical
/// forms (small marks, ⇓ ⇕) for them.
pub fn vertical_glyph(c: char) -> bool {
    matches!(
        orientation(c),
        unicode_vo::Orientation::TransformedOrUpright | unicode_vo::Orientation::TransformedOrRotated
    ) || {
        // A full-width character UAX #50 turns that Word keeps upright (the fullwidth forms, ＝ U+FF1D) is drawn with the font's vertical glyph too:
        // Word's PDF of GitHub issue 54's test-gakusyosi.docx (游明朝) draws ＝ as the turned form (‖), where ibisOffice drew the horizontal one.
        use unicode_width::UnicodeWidthChar;
        matches!(orientation(c), unicode_vo::Orientation::Rotated) && c.width() == Some(2) && !word_turns(c)
    }
}

/// How far left of the column's centre (the centre of an upright あ, in ems of the size) Word puts the baseline of a letter turned in vertical text: half of the
/// face's box, `(ascent - descent) / 2`, as the face's box is centred on the column. Windows Word's PDFs of 13 typefaces x 6 sizes x 6 letters (Tm of the
/// letters against the あ; `tasks/doc/requests/2026-11-16-188-latin-column-position-result.md`): the Windows ascent and descent (`usWinAscent`, `usWinDescent`)
/// fit within 0.12 pt for the nine Japanese faces, Arial, Calibri and Segoe UI within 0.25 pt; ＭＳ 明朝 0.3594 em, メイリオ 0.3101, Arial 0.3467. 游明朝 and
/// 游ゴシック are the exceptions: their typographic ascent and descent (1802 and 246 of 2048) fit (0.3799 em), their Windows ones (2038/598, 2017/619) do not.
/// `None` where the face's metrics are not known, which keeps the old place.
pub fn turned_baseline_from_centre(family: &str) -> Option<f32> {
    let n = family.trim();
    if !n.contains("UI") && ["游明朝", "游ゴシック", "Yu Mincho", "Yu Gothic", "YuMincho", "YuGothic"].iter().any(|p| n.starts_with(p)) {
        return Some((1802.0 - 246.0) / (2.0 * 2048.0));
    }
    crate::font_metrics::office_metrics(n).map(|(a, d)| (a - d) / 2.0)
}

/// How a character is oriented in a spreadsheet's stacked vertical cell (`textRotation=255`, K0237).
/// Measured on Microsoft Excel 365 for Windows across 10 typefaces (`tasks/doc/test-design/K0237-excel-values.md`):
/// - `VerticalGlyph`: characters with vertical forms (`vertical_glyph`: ー「」（）、。… etc.), shaped with `vert`/`vrt2`;
/// - `Rotated90`: half-width brackets and half-width prolonged sound mark (`( ) < > [ ] { } ｢ ｣ ｰ`), rotated 90 degrees clockwise
///   in every typeface (including Arial and Calibri, which have no GSUB `vert`/`vrt2`);
/// - `Upright`: all other characters (ASCII letters/digits/symbols `- / _ \ . , ; : ! ? @ # $ % & * + =` etc., full-width Latin/digits,
///   half-width katakana, kana/kanji), drawn upright with their horizontal glyph (never `vrt2`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StackedOrientation {
    Upright,
    VerticalGlyph,
    Rotated90,
}

pub fn stacked_orientation(c: char) -> StackedOrientation {
    if vertical_glyph(c) || matches!(c, '\u{2015}' | '\u{2025}' | '\u{2026}') {
        StackedOrientation::VerticalGlyph
    } else if matches!(c, '(' | ')' | '<' | '>' | '[' | ']' | '{' | '}' | '\u{FF62}' | '\u{FF63}' | '\u{FF70}') {
        StackedOrientation::Rotated90
    } else {
        StackedOrientation::Upright
    }
}

pub fn font(base: &Font) -> Font {
    let mut font = base.clone();
    let mut features = base.features.tag_value_list().to_vec();
    features.retain(|(tag, _)| tag != "vert" && tag != "vrt2");
    features.extend([("vert".into(), 1), ("vrt2".into(), 1)]);
    font.features = FontFeatures(std::sync::Arc::new(features));
    font
}

/// CoreText's horizontal shaping can ignore vertical-only substitutions even
/// when vert is enabled. Select the font's GSUB vertical glyph explicitly; the
/// same glyph ID is used by the screen and by PDF paint records.
fn glyph_pair(
    ts: &gpui_kit::TextSystem,
    font_id: gpui_kit::FontId,
    c: char,
) -> Option<(gpui_kit::GlyphId, gpui_kit::GlyphId)> {
    use std::{collections::HashMap, rc::Rc, sync::Arc};
    type FontData = Rc<(Arc<Vec<u8>>, harfrust::ShaperData)>;
    ibis_tls::thread_local! {
        static FONTS:std::cell::RefCell<HashMap<(usize,u32),FontData>>=std::cell::RefCell::new(HashMap::new());
        static GLYPHS:std::cell::RefCell<HashMap<(usize,u32,char),Option<(gpui_kit::GlyphId,gpui_kit::GlyphId)>>>=std::cell::RefCell::new(HashMap::new());
    }
    let (data, index) = ts.font_data(font_id)?;
    let key = (Arc::as_ptr(&data) as usize, index, c);
    if let Some(found) = GLYPHS.with(|cache| cache.borrow().get(&key).copied()) {
        return found;
    }
    let font = harfrust::FontRef::from_index(&data, index).ok()?;
    let cached = FONTS.with(|cache| {
        cache
            .borrow_mut()
            .entry((key.0, key.1))
            .or_insert_with(|| Rc::new((data.clone(), harfrust::ShaperData::new(&font))))
            .clone()
    });
    // Keep the data alive in FONTS: pointer keys cannot be reused by another
    // text system, including a headless clipboard-image renderer.
    let shaper = cached.1.shaper(&font).build();
    let mut buffer = harfrust::UnicodeBuffer::new();
    buffer.push_str(&c.to_string());
    buffer.set_direction(harfrust::Direction::TopToBottom);
    buffer.set_script(harfrust::script::HAN);
    buffer.guess_segment_properties();
    let features = [
        harfrust::Feature::new(harfrust::Tag::new(b"vert"), 1, ..),
        harfrust::Feature::new(harfrust::Tag::new(b"vrt2"), 1, ..),
    ];
    let shaped = shaper.shape(buffer, &features);
    let found = shaped
        .glyph_infos()
        .first()
        .filter(|g| g.glyph_id != 0)
        .map(|g| gpui_kit::GlyphId(g.glyph_id));
    let mut regular = harfrust::UnicodeBuffer::new();
    regular.push_str(&c.to_string());
    regular.set_direction(harfrust::Direction::LeftToRight);
    regular.set_script(harfrust::script::HAN);
    regular.guess_segment_properties();
    let regular = shaper
        .shape(regular, &[])
        .glyph_infos()
        .first()
        .filter(|g| g.glyph_id != 0)
        .map(|g| gpui_kit::GlyphId(g.glyph_id));
    let found = found.zip(regular);
    GLYPHS.with(|cache| cache.borrow_mut().insert(key, found));
    found
}

/// The font's vertical glyph (`vert`/`vrt2`) of `c` when it has one other than the horizontal glyph (for 、。「」ー…).
pub(crate) fn vertical_glyph_id(ts: &gpui_kit::TextSystem, font_id: gpui_kit::FontId, c: char) -> Option<gpui_kit::GlyphId> {
    glyph_pair(ts, font_id, c).filter(|(vertical, normal)| vertical != normal).map(|(vertical, _)| vertical)
}

/// A line of text a column of vertical text is made of (a character of a stacked text of a spreadsheet cell, for one), shaped with `font(..)`'s `vert`/`vrt2`: the glyph of each
/// character that UAX #50 turns or keeps upright (`vertical_glyph`: 、。「」ー…) is the font's vertical glyph (`vertical_glyph_id`) where the font has one other than the horizontal glyph. A text
/// system that does not apply `vert` to horizontal shaping (CoreText) gives the same glyphs as DirectWrite does. K0145: the cells of a sheet had the horizontal ー (a bar lying across
/// the column) where the document and presentation screens' vertical text has the vertical one. Whether the line is vertical text is the caller's: it asks only when it is.
pub fn use_vertical_glyphs(ts: &gpui_kit::TextSystem, line: &mut gpui_kit::ShapedLine) {
    let text = line.text.to_string();
    let mut runs = line.runs.clone();
    let mut changed = false;
    for run in &mut runs {
        for glyph in &mut run.glyphs {
            let Some(c) = text.get(glyph.index..).and_then(|t| t.chars().next()) else { continue };
            if stacked_orientation(c) != StackedOrientation::VerticalGlyph {
                continue;
            }
            if let Some(id) = vertical_glyph_id(ts, run.font_id, c) {
                if glyph.id != id {
                    glyph.id = id;
                    changed = true;
                }
            }
        }
    }
    if changed {
        let laid: &mut std::sync::Arc<gpui_kit::LineLayout> = &mut *line;
        *laid = std::sync::Arc::new(gpui_kit::LineLayout { font_size: laid.font_size, width: laid.width, ascent: laid.ascent, descent: laid.descent, runs, len: laid.len, ligatures: laid.ligatures.clone(), bidi: laid.bidi.clone() });
    }
}

/// UAX #50 Tr uses the horizontal glyph rotated when the selected face has
/// no vert/vrt2 substitution. Use the same path for committed and IME text.
pub fn paint_glyph(
    window: &mut gpui_kit::Window,
    origin: gpui_kit::Point<gpui_kit::Pixels>,
    font: gpui_kit::FontId,
    c: char,
    size: f32,
    color: gpui_kit::Hsla,
) -> bool {
    use gpui_kit::{point, px};
    let Some((vertical, normal)) = glyph_pair(window.text_system(), font, c) else {
        return false;
    };
    let rotate = match orientation(c) {
        unicode_vo::Orientation::Rotated | unicode_vo::Orientation::Upright => !upright(c),
        unicode_vo::Orientation::TransformedOrRotated => vertical == normal,
        _ => false,
    };
    if !rotate {
        return window
            .paint_glyph(origin, font, vertical, px(size), color)
            .is_ok();
    }
    let Ok(bounds) = window.text_system().typographic_bounds(font, px(size), c) else {
        return false;
    };
    let center = origin + bounds.origin + point(bounds.size.width / 2., bounds.size.height / 2.);
    paint_glyph_rotated_90_about(window, origin, center, font, normal, size, color)
}

/// Paint `glyph_id` of character `c` rotated 90 degrees clockwise around its visual centre in window (Y-down)
/// coordinates, for stacked spreadsheet cells (`StackedOrientation::Rotated90`: `( ) < > [ ] { } ｢ ｣ ｰ`, K0237).
/// `typographic_bounds` uses Y-up coordinates from the baseline, so the Y-down centre is
/// `origin.y - (bounds.origin.y + bounds.size.height / 2)`.
pub fn paint_stacked_rotated_90_glyph(
    window: &mut gpui_kit::Window,
    origin: gpui_kit::Point<gpui_kit::Pixels>,
    font: gpui_kit::FontId,
    glyph_id: gpui_kit::GlyphId,
    c: char,
    size: f32,
    color: gpui_kit::Hsla,
) -> bool {
    use gpui_kit::{point, px};
    let Ok(bounds) = window.text_system().typographic_bounds(font, px(size), c) else {
        return false;
    };
    let center = point(
        origin.x + bounds.origin.x + bounds.size.width / 2.,
        origin.y - (bounds.origin.y + bounds.size.height / 2.),
    );
    paint_glyph_rotated_90_about(window, origin, center, font, glyph_id, size, color)
}

fn paint_glyph_rotated_90_about(
    window: &mut gpui_kit::Window,
    origin: gpui_kit::Point<gpui_kit::Pixels>,
    center: gpui_kit::Point<gpui_kit::Pixels>,
    font: gpui_kit::FontId,
    glyph_id: gpui_kit::GlyphId,
    size: f32,
    color: gpui_kit::Hsla,
) -> bool {
    use gpui_kit::{Radians, ScaledPixels, TransformationMatrix, point, px};
    let scale = window.scale_factor();
    let pivot = point(
        ScaledPixels(f32::from(center.x) * scale),
        ScaledPixels(f32::from(center.y) * scale),
    );
    let transform = TransformationMatrix::unit()
        .translate(pivot)
        .rotate(Radians(std::f32::consts::FRAC_PI_2))
        .translate(point(ScaledPixels(-pivot.x.0), ScaledPixels(-pivot.y.0)));
    window
        .paint_glyph_transformed(origin, font, glyph_id, px(size), color, transform)
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::{StackedOrientation, baseless_marks_share_a_cell, stacked_orientation, turned_baseline_from_centre, upright, vertical_glyph};

    #[test]
    fn stacked_orientation_matches_excel_365_measured_table() {
        for c in "ITPM1AabcXYZ0123456789/-_\\.,;:!?@#$%&*+=ＩＴ１ｱｲあ漢".chars() {
            assert_eq!(stacked_orientation(c), StackedOrientation::Upright, "U+{:04X} ({c})", c as u32);
        }
        for c in "()<>[]{}｢｣ｰ".chars() {
            assert_eq!(stacked_orientation(c), StackedOrientation::Rotated90, "U+{:04X} ({c})", c as u32);
        }
        for c in "ー「」『』（）［］｛｝、。…‥～―＝".chars() {
            assert_eq!(stacked_orientation(c), StackedOrientation::VerticalGlyph, "U+{:04X} ({c})", c as u32);
        }
    }

    /// K0237 T4 (C2): For installed Windows/macOS typefaces, compare GSUB `vert`-only, `vrt2`-only, and `vert+vrt2`
    /// across all BMP characters satisfying `vertical_glyph(c)`, and verify half-width ASCII alphanumerics are never
    /// inside `vertical_glyph(c)`.
    #[test]
    fn t4_vert_and_vrt2_on_installed_fonts() {
        for c in '!'..='~' {
            assert!(!vertical_glyph(c), "ASCII U+{:04X} ({c}) must not be in vertical_glyph", c as u32);
        }
        let candidates: &[(&str, &str, u32)] = &[
            ("Meiryo UI", r"C:\Windows\Fonts\meiryo.ttc", 2),
            ("Meiryo", r"C:\Windows\Fonts\meiryo.ttc", 0),
            ("Yu Gothic", r"C:\Windows\Fonts\YuGothR.ttc", 0),
            ("BIZ UDGothic", r"C:\Windows\Fonts\BIZ-UDGothicR.ttc", 0),
            ("MS Gothic", r"C:\Windows\Fonts\msgothic.ttc", 0),
            ("MS PGothic", r"C:\Windows\Fonts\msgothic.ttc", 1),
            ("Arial", r"C:\Windows\Fonts\arial.ttf", 0),
            ("Calibri", r"C:\Windows\Fonts\calibri.ttf", 0),
            ("Yu Mincho", r"C:\Windows\Fonts\yumin.ttf", 0),
            ("MS Mincho", r"C:\Windows\Fonts\msmincho.ttc", 0),
        ];
        let vchars: Vec<char> = (0x0080u32..=0xFFFF)
            .filter_map(char::from_u32)
            .filter(|&c| vertical_glyph(c))
            .collect();
        let shape_one = |shaper: &harfrust::Shaper<'_>, c: char, tags: &[&[u8; 4]]| -> Option<u32> {
            let mut buf = harfrust::UnicodeBuffer::new();
            buf.push_str(&c.to_string());
            buf.set_direction(if tags.is_empty() { harfrust::Direction::LeftToRight } else { harfrust::Direction::TopToBottom });
            buf.set_script(harfrust::script::HAN);
            buf.guess_segment_properties();
            let feats: Vec<harfrust::Feature> = tags.iter().map(|t| harfrust::Feature::new(harfrust::Tag::new(t), 1, ..)).collect();
            shaper.shape(buf, &feats).glyph_infos().first().filter(|g| g.glyph_id != 0).map(|g| g.glyph_id)
        };
        for &(name, path, index) in candidates {
            let Ok(bytes) = std::fs::read(path) else { continue };
            let Ok(font) = harfrust::FontRef::from_index(&bytes, index) else { continue };
            let data = harfrust::ShaperData::new(&font);
            let shaper = data.shaper(&font).build();
            let (mut total_present, mut vert_eq_both, mut vrt2_only_diff, mut ascii_rotated_by_vrt2) = (0usize, 0usize, 0usize, 0usize);
            for &c in &vchars {
                let Some(reg) = shape_one(&shaper, c, &[]) else { continue };
                let both = shape_one(&shaper, c, &[b"vert", b"vrt2"]).unwrap_or(reg);
                let vert = shape_one(&shaper, c, &[b"vert"]).unwrap_or(reg);
                let vrt2 = shape_one(&shaper, c, &[b"vrt2"]).unwrap_or(reg);
                total_present += 1;
                if vert == both {
                    vert_eq_both += 1;
                } else if vrt2 == both {
                    vrt2_only_diff += 1;
                }
            }
            for c in "ITPM1Aabc".chars() {
                if let (Some(reg), Some(vrt2)) = (shape_one(&shaper, c, &[]), shape_one(&shaper, c, &[b"vrt2"]))
                    && reg != vrt2
                {
                    ascii_rotated_by_vrt2 += 1;
                }
            }
            eprintln!(
                "K0237 T4 {name:14}: vertical_glyph present={total_present}, vert==both={vert_eq_both}, vrt2_only_diff={vrt2_only_diff}, ascii_rotated_by_vrt2={ascii_rotated_by_vrt2}"
            );
            assert!(total_present > 0 || matches!(name, "Arial" | "Calibri"));
        }
    }

    // Windows Word's PDFs of 13 typefaces (issue #188): the baseline of a turned letter against the centre of あ, in ems: (win ascent - win descent) / 2, Yu's typographic.
    #[test]
    fn turned_letter_baseline_is_half_the_faces_box_from_the_columns_centre() {
        for (face, em) in [("ＭＳ 明朝", 0.3594), ("メイリオ", 0.3101), ("Meiryo UI", 0.4250), ("Arial", 0.3467), ("Calibri", 0.3418), ("游明朝", 0.3799), ("游ゴシック", 0.3799), ("BIZ UD明朝", 0.3799)] {
            let got = turned_baseline_from_centre(face).unwrap_or_else(|| panic!("{face}"));
            assert!((got - em).abs() < 0.005, "{face}: {got} against {em}");
        }
        assert!(turned_baseline_from_centre("An unknown face").is_none());
    }

    // Word's PDF of issue 54 (vertical page, four typefaces): these stay upright.
    #[test]
    fn east_asian_ambiguous_symbols_stay_upright_in_vertical_text() {
        for c in "\u{2018}\u{2019}\u{201c}\u{201d}\u{21d2}\u{21d4}\u{212b}\u{ff0d}\u{ff1c}\u{ff1d}\u{ff1e}".chars() {
            assert!(upright(c), "U+{:04X}", c as u32);
        }
    }

    // Word's PDF of issue 54 (uniq.docx): these are turned, the East Asian Ambiguous ones UAX #50 turns and ± × ÷ ∞ ∴ ∵.
    #[test]
    fn word_turns_mathematical_signs_arrows_and_box_drawing() {
        for c in "\u{00b1}\u{00d7}\u{00f7}\u{221e}\u{2234}\u{2235}\u{2208}\u{2200}\u{222b}\u{2192}\u{2190}\u{2191}\u{2500}\u{254b}\u{0391}\u{0430}\u{00b0}".chars() {
            assert!(!upright(c), "U+{:04X}", c as u32);
        }
        for c in "§○■①Ⅰ※℃".chars() {
            assert!(upright(c), "U+{:04X}", c as u32);
        }
    }

    // Word's PDF of fullwidth-symbols-all.docx (#M125, GitHub issue 54's F4): the vulgar fractions of Latin-1 and the Number Forms it has, and the
    // Miscellaneous Technical characters U+23BE..23CC, are laid down in vertical text though UAX #50 has them upright; the symbols beside them stay.
    #[test]
    fn word_turns_fractions_and_the_technical_symbols_it_has() {
        let turned: Vec<char> = [0xA9, 0xAE, 0xBC, 0xBD, 0xBE, 0x2153, 0x2154, 0x2155, 0x23BE, 0x23BF, 0x23C0, 0x23C6, 0x23CC].iter().filter_map(|&u| char::from_u32(u)).collect();
        for c in turned {
            assert!(!upright(c), "U+{:04X}", c as u32);
            assert!(!vertical_glyph(c), "U+{:04X}", c as u32);
        }
        for u in [0xA7u32, 0x3013, 0x2305, 0x2318, 0x2669, 0x25C1, 0x203C, 0x2156, 0x215A] {
            let c = char::from_u32(u).unwrap();
            assert!(upright(c), "U+{:04X}", u);
        }
    }

    // Word's PDFs of m130-vertical-probe.docx (#M130): the rest of the Number Forms fractions it was given and ⏍ are laid down too.
    #[test]
    fn word_turns_the_other_fractions_and_the_technical_symbol_of_the_probe() {
        for u in [0x2150u32, 0x2151, 0x2152, 0x215B, 0x215C, 0x215D, 0x215E, 0x23CD] {
            let c = char::from_u32(u).unwrap();
            assert!(!upright(c), "U+{:04X}", u);
            assert!(!vertical_glyph(c), "U+{:04X}", u);
        }
    }

    #[test]
    fn ambiguous_symbols_keep_their_horizontal_glyph() {
        assert!(!vertical_glyph('\u{21d2}') && !vertical_glyph('\u{2018}'));
        assert!(vertical_glyph('、') && vertical_glyph('（') && !vertical_glyph('§') && !vertical_glyph('○'));
        // ＝ (U+FF1D) is drawn with the font's vertical glyph, as Word does; § and ○ (not full-width forms) keep theirs.
        assert!(vertical_glyph('＝') && vertical_glyph('＜'));
    }

    // Latin letters and digits (narrow in East Asian text too) are still turned.
    #[test]
    fn latin_letters_are_still_turned() {
        for c in "Ab1".chars() {
            assert!(!upright(c));
        }
        assert!(upright('あ'));
    }

    // #M138: the characters after base-less marks that make the marks share one em cell at a vertical line's start are the upright ones that are not full width (EAW A or N);
    // the full width ones and the turned ones (Word's PDFs: a, 1, α, ―) leave each mark its half em.
    #[test]
    fn baseless_marks_share_a_cell_before_upright_symbols_that_are_not_full_width() {
        for u in [0x2776u32, 0x2460, 0x25CB, 0x2605, 0x25A0, 0x203B, 0x2713] {
            assert!(baseless_marks_share_a_cell(char::from_u32(u).unwrap()), "U+{u:04X}");
        }
        for u in [0x4E9Cu32, 0x3042, 0x30A2, 0x3231, 0x300C, 0xFF10, 0xFF21, 0x61, 0x31, 0x3B1, 0x2015] {
            assert!(!baseless_marks_share_a_cell(char::from_u32(u).unwrap()), "U+{u:04X}");
        }
    }

    // Word's PDF of the marked test document (#M136, GitHub issue 54's F4: pages 3 and 4, vertical ＭＳ 明朝): every character the TSV has takes the orientation Word
    // gave it (U upright, R turned), the font-independent half of what the Mac draws. The invisible and image-drawn U+3029..302F, the blanks and the Latin
    // characters (turned in a run of the Latin font, which `upright` does not tell) are not asked.
    #[test]
    fn orientation_of_every_character_of_words_vertical_page() {
        let tsv = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tasks/doc/m54-marked/word-p3-4-all-chars.tsv")).expect("the TSV of Word's characters");
        let mut wrong = Vec::new();
        for line in tsv.lines().skip(1) {
            let f: Vec<&str> = line.split('\t').collect();
            let c = f[3].chars().next().unwrap();
            if f[3].chars().count() != 1 || c.is_whitespace() || c.is_ascii() || f[4] != "MS-Mincho" || (0x3029..=0x302f).contains(&(c as u32)) {
                continue;
            }
            if upright(c) != (f[7] == "U") {
                wrong.push(format!("U+{:04X} word {}", c as u32, f[7]));
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }
}
