// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The transparency of a fill, an outline and a picture (GitHub issue #365): ONE place that turns the percentage a pane shows (0 opaque ... 100 clear, as PowerPoint's 「透明度」) into the
//! model's alpha (`Color::alpha`, an `Alpha` in 100 000ths as OOXML keeps it; a picture's `BlipEffects::opacity`, 100 000ths too) and back, and puts it in a colour, a fill or an outline. A whole
//! percent is a whole thousand (50 % is 50 000, as Office writes it). The document, spreadsheet and
//! presentation screens' panes, the MCP tools and the commands all go through these functions (`tests/transparency_rule.rs` of the app looks for a second one).

use crate::{Alpha, BlipEffects, Color, Fill, GradientStop, ShapeKind, Stroke};

/// The alpha of a transparency in whole percent: `(100 - percent) * 1000` 100 000ths, the percent rounded. `None` for a number that is not finite; a value outside 0 to 100 is taken as
/// the nearest end.
pub fn alpha_of_percent(percent: f64) -> Option<Alpha> {
    percent.is_finite().then(|| Alpha::from_ooxml((100 - percent.clamp(0.0, 100.0).round() as i64) * 1000))
}

/// The transparency in percent (0 to 100) of an alpha, rounded.
pub fn percent_of_alpha(alpha: Alpha) -> u8 {
    ((100_000 - alpha.ooxml()) as f64 / 1000.0).round() as u8
}

/// The transparency typed in a field (`"50"`, `"50%"`, `" 12.5 "`, `"５０"`) as an alpha; `None` for text that is no number.
pub fn alpha_of_text(text: &str) -> Option<Alpha> {
    alpha_of_percent(percent_of_text(text)?)
}

/// The percentage typed in a field (`"50"`, `"50%"`, `"５０"`, `"５０％"`), or `None` for text that is no number (the field is left as it is).
pub fn percent_of_text(text: &str) -> Option<f64> {
    let normalized: String = text
        .trim()
        .chars()
        .map(|c| match c {
            '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32).unwrap_or(c),
            '．' => '.',
            '－' | '−' => '-',
            '＋' => '+',
            '％' => '%',
            _ => c,
        })
        .collect();
    normalized.trim().trim_end_matches('%').trim().parse::<f64>().ok().filter(|p| p.is_finite())
}

/// What a field shows for an alpha: the whole percent (`"50"`).
pub fn text_of_alpha(alpha: Alpha) -> String {
    percent_of_alpha(alpha).to_string()
}

/// What a field that keeps a value as read shows for an alpha (a gradient stop's transparency, as PowerPoint's 「透明度」 of a
/// stop): the percent to the 100 000th, without trailing zeros (`"30"`, `"62.353"`), so a stop left untouched keeps its alpha.
pub fn exact_text_of_alpha(alpha: Alpha) -> String {
    let text = format!("{:.3}", f64::from(100_000 - alpha.ooxml()) / 1000.0);
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The alpha of the transparency typed in such a field (to the 100 000th: `"30"` is 70 000, `"62.353"` is 37 647); `None` for text that is no
/// number or a number outside 0 to 100 (the field is wrong, not taken as the nearest end).
pub fn alpha_of_exact_text(text: &str) -> Option<Alpha> {
    let percent = percent_of_text(text)?;
    (0.0..=100.0).contains(&percent).then(|| Alpha::from_ooxml(((100.0 - percent) * 1000.0).round() as i64))
}

/// A picture's opacity (`BlipEffects::opacity`, 100 000ths: `None` for opaque) as the transparency in percent, and back.
pub fn percent_of_opacity(opacity: Option<i32>) -> u8 {
    100 - (opacity.unwrap_or(100_000).clamp(0, 100_000) as f64 / 1000.0).round() as u8
}

/// The opacity (`None` for opaque: no `a:alphaModFix`) of a picture with the transparency `percent`.
pub fn opacity_of_percent(percent: f64) -> Option<Option<i32>> {
    percent.is_finite().then(|| {
        let percent = percent.clamp(0.0, 100.0).round() as i32;
        (percent > 0).then_some((100 - percent) * 1000)
    })
}

impl Color {
    /// This colour with the alpha `alpha`. A colour that follows the theme keeps following it (the transparency is one more transform of the reference, after the others), so the
    /// brightness and the other transforms are not lost (`a:schemeClr` with `a:lumMod` ... `a:alpha`).
    pub fn with_alpha(mut self, alpha: Alpha) -> Self {
        let theme = self.theme_ref().copied().and_then(|t| t.with_alpha(alpha));
        self.alpha = alpha;
        self.theme = theme;
        self
    }

    /// This colour as the colour `rgb` with the alpha kept (the colour is chosen, the transparency is not).
    pub fn with_rgb_keeping_alpha(self, rgb: crate::Rgb) -> Self {
        Color { rgb, alpha: self.alpha, theme: None }
    }

    /// The transparency in percent.
    pub fn transparency_percent(&self) -> u8 {
        percent_of_alpha(self.alpha)
    }
}

impl Fill {
    /// The transparency in percent of what this fill shows (a solid colour's, a gradient's first stop, a pattern's foreground, a picture's); `None` for no fill.
    pub fn transparency_percent(&self) -> Option<u8> {
        match self {
            Fill::Solid(color) => Some(color.transparency_percent()),
            Fill::Linear { stops, .. } | Fill::TileLinear { stops, .. } | Fill::Path { stops, .. } => stops.first().map(|s| s.color.transparency_percent()),
            Fill::Pattern { foreground, .. } => Some(foreground.transparency_percent()),
            Fill::Blip(blip) => Some(percent_of_opacity(blip.effects.opacity)),
            Fill::Image(_) | Fill::TileImage { .. } | Fill::None => None,
        }
    }

    /// This fill with the alpha `alpha` in every colour it paints with (each stop of a gradient, both colours of a pattern, a picture's opacity). A fill that has no colour to put it in (no fill, a plain
    /// picture) is returned as it is: see [`Fill::can_be_transparent`].
    pub fn with_alpha(&self, alpha: Alpha) -> Fill {
        let stops = |stops: &[GradientStop]| stops.iter().map(|s| GradientStop { color: s.color.with_alpha(alpha), ..*s }).collect::<Vec<_>>();
        match self {
            Fill::Solid(color) => Fill::Solid(color.with_alpha(alpha)),
            Fill::Linear { angle, scaled, stops: s } => Fill::Linear { angle: *angle, scaled: *scaled, stops: stops(s) },
            Fill::TileLinear { angle, scaled, stops: s, tile, flip } => Fill::TileLinear { angle: *angle, scaled: *scaled, stops: stops(s), tile: *tile, flip: *flip },
            Fill::Path { path, focus, stops: s } => Fill::Path { path: *path, focus: *focus, stops: stops(s) },
            Fill::Pattern { preset, foreground, background } => Fill::Pattern { preset: preset.clone(), foreground: foreground.with_alpha(alpha), background: background.with_alpha(alpha) },
            Fill::Blip(blip) => {
                let mut blip = blip.clone();
                blip.effects = BlipEffects { opacity: (!alpha.is_opaque()).then(|| alpha.ooxml() as i32), ..blip.effects };
                Fill::Blip(blip)
            }
            other => other.clone(),
        }
    }

    /// Whether the fill has a colour or a picture the transparency is put in (what the pane's field is enabled by).
    pub fn can_be_transparent(&self) -> bool {
        self.transparency_percent().is_some()
    }
}

impl Stroke {
    /// The transparency in percent of the outline.
    pub fn transparency_percent(&self) -> u8 {
        self.color.transparency_percent()
    }

    /// This outline with the alpha `alpha`.
    pub fn with_alpha(&self, alpha: Alpha) -> Stroke {
        Stroke { color: self.color.with_alpha(alpha), ..self.clone() }
    }
}

/// What of a shape the transparency is put in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// The fill of a drawn shape.
    Fill,
    /// The outline of a drawn shape, of a line, of a picture's border.
    Line,
    /// The picture itself (its opacity).
    Picture,
}

/// The transparency in percent `target` of the shape has now; `None` when the shape has nothing there (no fill, no outline, not a picture), which the panes show by leaving the row out.
pub fn shape_percent(kind: &ShapeKind, target: Target) -> Option<u8> {
    match (kind, target) {
        (ShapeKind::Auto(auto), Target::Fill) => auto.fill.transparency_percent(),
        (ShapeKind::Auto(auto), Target::Line) => auto.stroke.as_ref().map(Stroke::transparency_percent),
        (ShapeKind::Line(stroke), Target::Line) => Some(stroke.transparency_percent()),
        (ShapeKind::Picture(picture), Target::Picture) => Some(percent_of_opacity(picture.effects.opacity)),
        (ShapeKind::Picture(picture), Target::Line) => picture.stroke.as_ref().map(Stroke::transparency_percent),
        _ => None,
    }
}

/// The shape with the transparency `percent` (0 to 100; out of range is the nearest end) put in `target`; `None` when nothing changes (the shape has nothing there, it is the value it has, `percent` is no number).
/// The one function the document, spreadsheet and presentation screens and the MCP tools go through.
pub fn shape_with_percent(kind: &ShapeKind, target: Target, percent: f64) -> Option<ShapeKind> {
    let alpha = alpha_of_percent(percent)?;
    let next = match (kind, target) {
        (ShapeKind::Auto(auto), Target::Fill) => {
            let fill = auto.fill.with_alpha(alpha);
            ShapeKind::Auto(crate::AutoShape { fill, ..auto.clone() })
        }
        (ShapeKind::Auto(auto), Target::Line) => ShapeKind::Auto(crate::AutoShape { stroke: Some(auto.stroke.as_ref()?.with_alpha(alpha)), ..auto.clone() }),
        (ShapeKind::Line(stroke), Target::Line) => ShapeKind::Line(stroke.with_alpha(alpha)),
        (ShapeKind::Picture(picture), Target::Picture) => {
            let mut picture = picture.clone();
            picture.effects.opacity = opacity_of_percent(percent)?;
            ShapeKind::Picture(picture)
        }
        (ShapeKind::Picture(picture), Target::Line) => {
            let mut picture = picture.clone();
            picture.stroke = Some(picture.stroke.as_ref()?.with_alpha(alpha));
            ShapeKind::Picture(picture)
        }
        _ => return None,
    };
    (next != *kind).then_some(next)
}

/// The commands that put the transparency `percent` in `target` of each of `shapes` on `slide` (a shape that has nothing there, or already has it, makes none): the one list the panes of the
/// three screens and the MCP tools run.
pub fn shape_commands(slide: crate::SlideId, shapes: &[&crate::Shape], target: Target, percent: f64) -> Vec<crate::Command> {
    shapes.iter().filter_map(|shape| Some(crate::Command::SetShapeKind { slide, shape: shape.id, kind: Box::new(shape_with_percent(&shape.kind, target, percent)?) })).collect()
}

/// The transparency of `target` of a shape as a fraction (0 opaque to 1 clear) for the MCP tools; `None` when it has nothing there.
pub fn shape_fraction(kind: &ShapeKind, target: Target) -> Option<f64> {
    shape_percent(kind, target).map(|p| p as f64 / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Rgb, ThemeMod, ThemeRef, ThemeSlot};

    /// T1: the alpha of a transparency is `(100 - t) * 1000` 100 000ths (Office's `a:alpha val`), and the percentage reads back for 0 to 100; out of range is the nearest end, text that
    /// is no number is nothing; a value another program wrote (67 000) is 33 %.
    #[test]
    fn alpha_and_percent_go_both_ways() {
        for (percent, alpha) in [(0.0, 100_000), (25.0, 75_000), (50.0, 50_000), (75.0, 25_000), (100.0, 0)] {
            assert_eq!(alpha_of_percent(percent), Some(Alpha::from_ooxml(alpha)), "{percent}%");
        }
        assert_eq!(percent_of_alpha(Alpha::from_ooxml(67_000)), 33);
        assert_eq!(percent_of_alpha(Alpha::from_ooxml(66_667)), 33);
        for percent in 0..=100u8 {
            assert_eq!(percent_of_alpha(alpha_of_percent(percent as f64).unwrap()), percent, "{percent}% reads back");
        }
        assert_eq!(alpha_of_percent(-5.0), Some(Alpha::OPAQUE));
        assert_eq!(alpha_of_percent(150.0), Some(Alpha::CLEAR));
        assert_eq!(alpha_of_percent(f64::NAN), None);
        assert_eq!(alpha_of_text(" 50% "), Some(Alpha::from_ooxml(50_000)));
        assert_eq!(alpha_of_text("abc"), None);
        assert_eq!(text_of_alpha(Alpha::from_ooxml(50_000)), "50");
        // The 256 steps of a pixel, and an 8-bit source, both ways.
        assert_eq!((Alpha::from_ooxml(50_000).u8(), Alpha::OPAQUE.u8(), Alpha::CLEAR.u8()), (128, 255, 0));
        assert_eq!((Alpha::from_u8(255), Alpha::from_u8(0)), (Alpha::OPAQUE, Alpha::CLEAR));
        for v in 0..=255u8 {
            assert_eq!(Alpha::from_u8(v).u8(), v);
        }
    }

    /// A picture's opacity is in 100 000ths; opaque has none.
    #[test]
    fn a_pictures_opacity_goes_both_ways() {
        assert_eq!(opacity_of_percent(0.0), Some(None));
        assert_eq!(opacity_of_percent(30.0), Some(Some(70_000)));
        assert_eq!(opacity_of_percent(100.0), Some(Some(0)));
        for percent in 0..=100u8 {
            assert_eq!(percent_of_opacity(opacity_of_percent(percent as f64).unwrap()), percent);
        }
    }

    /// T15: a colour that follows the theme keeps its reference and its transforms when it is made transparent, and has the alpha as one more transform; made opaque again it has none.
    #[test]
    fn a_theme_colour_keeps_its_transforms_with_a_transparency() {
        let theme = ThemeRef::new(ThemeSlot::from_name("accent1").unwrap(), ThemeSlot::from_name("accent1").unwrap(), &[ThemeMod::new("lumMod", 75_000).unwrap()]).unwrap();
        let mut color = Color::opaque(Rgb(0x2F5597));
        color.theme = Some(theme.resolved_to(Rgb(0x2F5597), Alpha::OPAQUE));
        let clear = color.with_alpha(Alpha::from_ooxml(50_000));
        let reference = clear.theme_ref().expect("the colour still follows the theme");
        let names: Vec<&str> = reference.mods().map(|m| m.name()).collect();
        assert_eq!(names, ["lumMod", "alpha"], "the brightness is kept, the transparency is one more transform");
        assert_eq!(clear.alpha, Alpha::from_ooxml(50_000));
        assert_eq!(reference.mods().last().map(|m| m.val), Some(50_000), "a:alpha val is Office's 50000");
        assert_eq!(clear.rgb, color.rgb);
        let back = clear.with_alpha(Alpha::OPAQUE);
        assert_eq!(back.theme_ref().unwrap().mods().map(|m| m.name()).collect::<Vec<_>>(), ["lumMod"]);
        // A colour chosen directly takes the alpha and the RGB it has.
        assert_eq!(Color::opaque(Rgb(0x112233)).with_alpha(Alpha::CLEAR).alpha, Alpha::CLEAR);
    }

    /// T9 (the model): a gradient takes the alpha in every stop, a pattern in both its colours, a fill with nothing to put it in stays as it is.
    #[test]
    fn every_colour_of_a_fill_takes_the_alpha() {
        let stops = vec![GradientStop { position: 0, color: Color::opaque(Rgb(0xFF0000)) }, GradientStop { position: 100_000, color: Color::opaque(Rgb(0x0000FF)) }];
        let fill = Fill::Linear { angle: 0, scaled: false, stops };
        let half = Alpha::from_ooxml(40_000);
        let clear = fill.with_alpha(half);
        assert!(matches!(&clear, Fill::Linear { stops, .. } if stops.iter().all(|s| s.color.alpha == half)));
        assert_eq!(clear.transparency_percent(), Some(60));
        let pattern = Fill::Pattern { preset: "pct5".into(), foreground: Color::BLACK, background: Color::WHITE }.with_alpha(Alpha::CLEAR);
        assert!(matches!(&pattern, Fill::Pattern { foreground, background, .. } if foreground.alpha.is_clear() && background.alpha.is_clear()));
        assert_eq!(Fill::None.with_alpha(Alpha::CLEAR), Fill::None);
        assert!(!Fill::None.can_be_transparent());
    }
}
