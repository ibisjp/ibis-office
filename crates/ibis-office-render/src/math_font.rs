// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What a formula's typesetting takes from the maths font: the constants of its OpenType MATH table (ECMA-376 leaves the
//! numbers to the font; the OpenType specification says what each one means), and the shapes of its glyphs (their ink,
//! their advance, the italic correction, the variants a sign grows through).
//!
//! The font is the one that draws the formula: Cambria Math when it is there (the test fonts of `IBIS_EXTRA_FONT_DIRS`, or
//! Windows), else STIX Two Math, which macOS has. A font that cannot be read gives the numbers of STIX Two Math (below).

use std::sync::{Mutex, OnceLock};

use ttf_parser::{Face, GlyphId};

/// The font's constants, in em (of its size), and the face they were read from.
pub(crate) struct MathMetrics {
    face: Option<Face<'static>>,
    pub script: f32,
    pub axis: f32,
    pub rule: f32,
    pub(crate) num_up: f32,
    pub(crate) den_down: f32,
    pub(crate) frac_gap: f32,
    pub(crate) sup_up: f32,
    pub(crate) sup_up_cramped: f32,
    pub(crate) sub_down: f32,
    pub(crate) sub_top_max: f32,
    pub(crate) sup_bottom_min: f32,
    pub(crate) sup_drop: f32,
    pub(crate) sub_drop: f32,
    pub(crate) sub_sup_gap: f32,
    pub(crate) script_space: f32,
    pub(crate) rad_gap: f32,
    pub(crate) rad_rule: f32,
    pub(crate) upper_rise: f32,
    pub(crate) lower_drop: f32,
    pub(crate) upper_gap: f32,
    pub(crate) lower_gap: f32,
    pub leading: f32,
    pub ascent: f32,
    pub descent: f32,
    pub(crate) display_operator_min: f32,
    pub(crate) accent_base_height: f32,
    pub(crate) delimited_min: f32,
    /// The gap from the ink top of the base to an overbar, the bar's thickness and the space above it (`OverbarVerticalGap`,
    /// `OverbarRuleThickness`, `OverbarExtraAscender`); the same under the base for an underbar (#398: Word's `m:bar`).
    pub(crate) overbar_gap: f32,
    pub(crate) overbar_rule: f32,
    pub(crate) overbar_extra: f32,
    pub(crate) underbar_gap: f32,
    pub(crate) underbar_rule: f32,
    pub(crate) underbar_extra: f32,
    /// The family name of the face the numbers are read from (`name` 1), which draws its glyphs by number (an accent's variants).
    family: Option<String>,
}

/// An accent grown to cover its base (#398): the glyphs of the font's horizontal variant, or of its assembly, with where each
/// one's origin is (em from the first one's), their ink and where the accent is attached (em, from the first glyph's origin).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AccentGlyphs {
    pub parts: Vec<(u16, f32)>,
    pub x0: f32,
    pub x1: f32,
    pub below: f32,
    pub above: f32,
    pub attach: f32,
}

/// The numbers of STIX Two Math (OFL-1.1, https://github.com/stipub/stixfonts): its OpenType MATH table, in em. For when no
/// maths font can be read.
const DEFAULT: MathMetrics = MathMetrics {
    face: None,
    script: 0.70,
    axis: 0.258,
    rule: 0.068,
    num_up: 0.64,
    den_down: 0.64,
    frac_gap: 0.15,
    sup_up: 0.36,
    sup_up_cramped: 0.252,
    sub_down: 0.21,
    sub_top_max: 0.368,
    sup_bottom_min: 0.12,
    sup_drop: 0.23,
    sub_drop: 0.16,
    sub_sup_gap: 0.15,
    script_space: 0.04,
    rad_gap: 0.085,
    rad_rule: 0.068,
    upper_rise: 0.30,
    lower_drop: 0.67,
    upper_gap: 0.135,
    lower_gap: 0.135,
    leading: 0.15,
    ascent: 0.762,
    descent: 0.238,
    display_operator_min: 1.8,
    accent_base_height: 0.48,
    delimited_min: 1.325,
    // What the OpenType specification suggests for these from the default rule thickness (3 of it for the gap, 1 for the
    // bar and the space beyond it).
    overbar_gap: 3.0 * 0.068,
    overbar_rule: 0.068,
    overbar_extra: 0.068,
    underbar_gap: 3.0 * 0.068,
    underbar_rule: 0.068,
    underbar_extra: 0.068,
    family: None,
};

/// How a large operator (∑, ∫, ∬, ∭, ∮, ∯, ⨁, ...) is drawn in display style from the font's OpenType MATH
/// `VertGlyphConstruction`: its display variant glyph id, advance width, italic correction, and ink extents above/below
/// the baseline (all in em of the formula's font size).
#[derive(Clone, Copy, Debug)]
pub(crate) struct BigOperator {
    pub variant_glyph: u16,
    pub variant_advance: f32,
    pub variant_italic_correction: f32,
    pub variant_below: f32,
    pub variant_above: f32,
}

/// Font files offered by the test fonts (`IBIS_EXTRA_FONT_DIRS`), before the metrics are first asked for.
static OFFERED: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());
static METRICS: OnceLock<MathMetrics> = OnceLock::new();

/// A font file given to the text system: kept when it is a maths font, to take the numbers from (ahead of the system's).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn offer_font(data: &[u8]) {
    if METRICS.get().is_none() && has_math_table(data) {
        OFFERED.lock().unwrap_or_else(|e| e.into_inner()).push(data.to_vec());
    }
}

#[cfg(not(target_family = "wasm"))]
fn has_math_table(data: &[u8]) -> bool {
    (0..ttf_parser::fonts_in_collection(data).unwrap_or(1)).any(|i| Face::parse(data, i).is_ok_and(|f| f.tables().math.is_some()))
}

/// The maths font's numbers (read once).
pub fn metrics() -> &'static MathMetrics {
    METRICS.get_or_init(|| {
        #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
        let mut candidates: Vec<Vec<u8>> = std::mem::take(&mut *OFFERED.lock().unwrap_or_else(|e| e.into_inner()));
        #[cfg(target_os = "macos")]
        candidates.extend(std::fs::read("/System/Library/Fonts/Supplemental/STIXTwoMath.otf").ok());
        #[cfg(windows)]
        candidates.extend(std::fs::read("C:\\Windows\\Fonts\\cambria.ttc").ok());
        // Linux: the maths fonts its distributions package (fonts-stix,
        // fonts-dejavu-extra, fonts-lmodern), where they put them.
        #[cfg(target_os = "linux")]
        for path in [
            "/usr/share/fonts/opentype/stix/STIXTwoMath-Regular.otf",
            "/usr/share/fonts/truetype/dejavu/DejaVuMathTeXGyre.ttf",
            "/usr/share/texmf/fonts/opentype/public/lm-math/latinmodern-math.otf",
        ] {
            candidates.extend(std::fs::read(path).ok());
        }
        for data in candidates {
            let data: &'static [u8] = Box::leak(data.into_boxed_slice());
            for index in 0..ttf_parser::fonts_in_collection(data).unwrap_or(1) {
                if let Ok(face) = Face::parse(data, index)
                    && let Some(read) = MathMetrics::read(face)
                {
                    return read;
                }
            }
        }
        DEFAULT
    })
}

impl MathMetrics {
    fn read(face: Face<'static>) -> Option<Self> {
        let math = face.tables().math?;
        let c = math.constants?;
        let upm = f32::from(face.units_per_em());
        let em = |v: i16| f32::from(v) / upm;
        Some(Self {
            script: f32::from(c.script_percent_scale_down()) / 100.0,
            axis: em(c.axis_height().value),
            rule: em(c.fraction_rule_thickness().value),
            num_up: em(c.fraction_numerator_display_style_shift_up().value),
            den_down: em(c.fraction_denominator_display_style_shift_down().value),
            frac_gap: em(c.fraction_num_display_style_gap_min().value),
            sup_up: em(c.superscript_shift_up().value),
            sup_up_cramped: em(c.superscript_shift_up_cramped().value),
            sub_down: em(c.subscript_shift_down().value),
            sub_top_max: em(c.subscript_top_max().value),
            sup_bottom_min: em(c.superscript_bottom_min().value),
            sup_drop: em(c.superscript_baseline_drop_max().value),
            sub_drop: em(c.subscript_baseline_drop_min().value),
            sub_sup_gap: em(c.sub_superscript_gap_min().value),
            script_space: em(c.space_after_script().value),
            rad_gap: em(c.radical_vertical_gap().value),
            rad_rule: em(c.radical_rule_thickness().value),
            upper_rise: em(c.upper_limit_baseline_rise_min().value),
            lower_drop: em(c.lower_limit_baseline_drop_min().value),
            upper_gap: em(c.upper_limit_gap_min().value),
            lower_gap: em(c.lower_limit_gap_min().value),
            leading: em(c.math_leading().value),
            ascent: f32::from(face.ascender()) / upm,
            descent: -f32::from(face.descender()) / upm,
            display_operator_min: f32::from(c.display_operator_min_height()) / upm,
            accent_base_height: em(c.accent_base_height().value),
            delimited_min: f32::from(c.delimited_sub_formula_min_height()) / upm,
            overbar_gap: em(c.overbar_vertical_gap().value),
            overbar_rule: em(c.overbar_rule_thickness().value),
            overbar_extra: em(c.overbar_extra_ascender().value),
            underbar_gap: em(c.underbar_vertical_gap().value),
            underbar_rule: em(c.underbar_rule_thickness().value),
            underbar_extra: em(c.underbar_extra_descender().value),
            family: face.names().into_iter().filter(|n| n.name_id == ttf_parser::name_id::FAMILY && n.is_unicode()).find_map(|n| n.to_string()),
            face: Some(face),
        })
    }

    fn glyph(&self, c: char) -> Option<(&Face<'static>, GlyphId)> {
        let face = self.face.as_ref()?;
        Some((face, face.glyph_index(c)?))
    }

    /// How far the ink of `c` reaches below and above the baseline (em), when the font has the glyph.
    pub fn ink(&self, c: char) -> Option<(f32, f32)> {
        let (face, g) = self.glyph(c)?;
        let r = face.glyph_bounding_box(g)?;
        let upm = f32::from(face.units_per_em());
        Some((-f32::from(r.y_min) / upm, f32::from(r.y_max) / upm))
    }

    /// How far the ink of `c` reaches left and right of its origin (em), when the font has the glyph.
    pub(crate) fn ink_x(&self, c: char) -> Option<(f32, f32)> {
        let (face, g) = self.glyph(c)?;
        let r = face.glyph_bounding_box(g)?;
        let upm = f32::from(face.units_per_em());
        Some((f32::from(r.x_min) / upm, f32::from(r.x_max) / upm))
    }

    /// The advance of `c` (em), when the font has the glyph.
    pub fn advance(&self, c: char) -> Option<f32> {
        let (face, g) = self.glyph(c)?;
        Some(f32::from(face.glyph_hor_advance(g)?) / f32::from(face.units_per_em()))
    }

    /// How far the slant of `c` leans over what follows it (em; the MATH table's italic correction).
    pub(crate) fn italic_correction(&self, c: char) -> f32 {
        let Some((face, g)) = self.glyph(c) else { return 0.0 };
        let upm = f32::from(face.units_per_em());
        face.tables()
            .math
            .and_then(|m| m.glyph_info)
            .and_then(|i| i.italic_corrections)
            .and_then(|v| v.get(g))
            .map_or(0.0, |v| f32::from(v.value) / upm)
    }

    /// Where an accent is attached over the glyph `c` (em from its origin): the MATH table's `TopAccentAttachment` of it, else the middle of its ink (#398: a slanted letter's accent
    /// stands over its top, to the right of the middle of its advance). `None`: the font has no such glyph.
    pub(crate) fn top_accent_x(&self, c: char) -> Option<f32> {
        let (face, g) = self.glyph(c)?;
        let upm = f32::from(face.units_per_em());
        let table = face.tables().math.and_then(|m| m.glyph_info).and_then(|i| i.top_accent_attachments).and_then(|v| v.get(g)).map(|v| f32::from(v.value) / upm);
        table.or_else(|| {
            let r = face.glyph_bounding_box(g)?;
            Some((f32::from(r.x_min) + f32::from(r.x_max)) / 2.0 / upm)
        })
    }

    /// By how much the glyph of the bracket `c` is scaled to be the font's variant that is the first at least `height` (em of
    /// the size) high: the variant's ink height over the glyph's.
    pub(crate) fn delimiter_scale(&self, c: char, height: f32) -> Option<f32> {
        let (face, g) = self.glyph(c)?;
        let upm = f32::from(face.units_per_em());
        let base = face.glyph_bounding_box(g)?;
        let base_h = f32::from(base.y_max - base.y_min) / upm;
        let construction = face.tables().math?.variants?.vertical_constructions.get(g)?;
        let variant = construction.variants.into_iter().find(|v| f32::from(v.advance_measurement) >= height * upm).or_else(|| construction.variants.into_iter().last())?;
        let r = face.glyph_bounding_box(variant.variant_glyph)?;
        Some(f32::from(r.y_max - r.y_min) / upm / base_h)
    }

    /// How the large operator `c` is drawn in display style from the font's OpenType MATH `VertGlyphConstruction`
    /// (the first variant at least 1.5 times `display_operator_min` high), with its advance, italic correction, and ink bounds.
    pub(crate) fn big_operator(&self, c: char) -> Option<BigOperator> {
        let (face, g) = self.glyph(c)?;
        let upm = f32::from(face.units_per_em());
        let construction = face.tables().math?.variants?.vertical_constructions.get(g)?;
        // PowerPoint takes the variant at least 1.5 times the font's display-operator height (measured on its formulas).
        let min = self.display_operator_min * upm * 1.5;
        let variant = construction.variants.into_iter().find(|v| f32::from(v.advance_measurement) >= min).or_else(|| construction.variants.into_iter().last())?;
        let vg = variant.variant_glyph;
        let r = face.glyph_bounding_box(vg)?;
        let variant_advance = face.glyph_hor_advance(vg).map_or(f32::from(r.x_max) / upm, |a| f32::from(a) / upm);
        let variant_italic_correction = face
            .tables()
            .math
            .and_then(|m| m.glyph_info)
            .and_then(|i| i.italic_corrections)
            .and_then(|ic| ic.get(vg))
            .map_or(0.0, |v| f32::from(v.value) / upm);
        Some(BigOperator {
            variant_glyph: vg.0,
            variant_advance,
            variant_italic_correction,
            variant_below: -f32::from(r.y_min) / upm,
            variant_above: f32::from(r.y_max) / upm,
        })
    }

    /// The ink of the glyph numbered `glyph` (em): left and right of its origin, below and above its baseline.
    #[cfg(test)]
    pub(crate) fn glyph_ink(&self, glyph: u16) -> Option<(f32, f32, f32, f32)> {
        let face = self.face.as_ref()?;
        let r = face.glyph_bounding_box(GlyphId(glyph))?;
        let upm = f32::from(face.units_per_em());
        Some((f32::from(r.x_min) / upm, f32::from(r.x_max) / upm, -f32::from(r.y_min) / upm, f32::from(r.y_max) / upm))
    }

    /// The family of the face, to draw its glyphs by number with; `None`: no face was read (the accents are drawn as characters).
    pub(crate) fn family(&self) -> Option<&str> {
        self.family.as_deref()
    }

    /// The number of glyphs of the face (a face drawn by another name is not this one when the numbers differ).
    pub(crate) fn glyph_count(&self) -> Option<u16> {
        self.face.as_ref().map(|f| f.number_of_glyphs())
    }

    /// The accent `c` grown to cover `target` (em of the size; OpenType MATH, MathVariants and GlyphAssembly): the widest of the
    /// font's horizontal variants of `c` whose advance is not more than `target` (the glyph itself when none is); past the widest
    /// variant, the font's assembly made exactly `target` long (the extenders repeated the fewest times that reach it, the overlaps
    /// shared out evenly, none less than `MinConnectorOverlap`); an assembly that cannot be that short keeps the widest variant. `None`: the font has no glyph for `c`.
    pub(crate) fn horizontal_accent(&self, c: char, target: f32) -> Option<AccentGlyphs> {
        let (face, g) = self.glyph(c)?;
        let upm = f32::from(face.units_per_em());
        let target = target * upm;
        let variants = face.tables().math.and_then(|m| m.variants);
        let construction = variants.and_then(|v| v.horizontal_constructions.get(g));
        let mut chosen = g;
        let mut widest = 0.0f32;
        if let Some(construction) = &construction {
            for v in construction.variants {
                let advance = f32::from(v.advance_measurement);
                if advance <= target {
                    chosen = v.variant_glyph;
                }
                widest = widest.max(advance);
            }
        }
        let assembly = construction.as_ref().and_then(|c| c.assembly).filter(|_| target > widest).and_then(|a| {
            assemble(&a.parts.into_iter().collect::<Vec<_>>(), f32::from(variants?.min_connector_overlap), target)
        });
        let parts: Vec<(GlyphId, f32)> = assembly.unwrap_or_else(|| vec![(chosen, 0.0)]);
        let (mut x0, mut x1, mut below, mut above) = (f32::MAX, f32::MIN, f32::MIN, f32::MIN);
        for (glyph, at) in &parts {
            if let Some(r) = face.glyph_bounding_box(*glyph) {
                x0 = x0.min(at + f32::from(r.x_min));
                x1 = x1.max(at + f32::from(r.x_max));
                below = below.max(-f32::from(r.y_min));
                above = above.max(f32::from(r.y_max));
            }
        }
        if x0 > x1 {
            return None;
        }
        let attach = if parts.len() == 1 {
            face.tables().math.and_then(|m| m.glyph_info).and_then(|i| i.top_accent_attachments).and_then(|v| v.get(parts[0].0)).map_or((x0 + x1) / 2.0, |v| f32::from(v.value))
        } else {
            (x0 + x1) / 2.0
        };
        Some(AccentGlyphs { parts: parts.iter().map(|(g, at)| (g.0, at / upm)).collect(), x0: x0 / upm, x1: x1 / upm, below: below / upm, above: above / upm, attach: attach / upm })
    }
}


/// The glyphs of an assembly `parts` (font units) made `target` long, with where each one's origin is; `None` when even the
/// fewest repeats of its extenders, overlapped as much as they may be, make it longer than `target`, or when no number of them
/// reaches it.
fn assemble(parts: &[ttf_parser::math::GlyphPart], min_overlap: f32, target: f32) -> Option<Vec<(GlyphId, f32)>> {
    // A loop over the number of repeats (a font's assembly reaches any length in a few).
    for repeats in 0..64usize {
        // limit-ok: at most 64 repeats of the font's parts (the loop's bound)
        let row: Vec<&ttf_parser::math::GlyphPart> = parts.iter().flat_map(|p| std::iter::repeat_n(p, if p.part_flags.extender() { repeats } else { 1 })).collect();
        if row.is_empty() {
            continue;
        }
        let advance: f32 = row.iter().map(|p| f32::from(p.full_advance)).sum();
        let joins: Vec<f32> = row.windows(2).map(|w| f32::from(w[0].end_connector_length.min(w[1].start_connector_length))).collect();
        let longest = advance - min_overlap * joins.len() as f32;
        if longest < target {
            continue;
        }
        let shortest = advance - joins.iter().map(|j| j.max(min_overlap)).sum::<f32>();
        if shortest > target {
            return None;
        }
        // The same overlap at every join, as far as each join allows it.
        let overlap = if joins.is_empty() { 0.0 } else { (advance - target) / joins.len() as f32 };
        let mut at = 0.0;
        let mut out = Vec::with_capacity(row.len());
        for (i, p) in row.iter().enumerate() {
            out.push((p.glyph_id, at));
            at += f32::from(p.full_advance) - joins.get(i).map_or(0.0, |j| overlap.clamp(min_overlap, j.max(min_overlap)));
        }
        return Some(out);
    }
    None
}
