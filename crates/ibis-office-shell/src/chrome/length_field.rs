// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A length in a dialog (the margins of a page, #406): a [`NumberField`] in the ruler's unit (`BaseEditor::ruler_unit`). The one place that says how
//! many decimals a length shows in each unit, how far ▲▼ step it, and how a typed number becomes EMU; the document's value is not rewritten when the
//! field still shows it (a margin of 0.7 in shown as 1.78 cm stays 0.7 in: "表示の丸め", docs/rule/implimentationRule.md).
use super::*;
use crate::editor::RulerUnit;

/// The decimals a length shows in `unit`: cm and inches 2 (Excel's Japanese page setup shows cm to 2 places), mm, points and picas 1.
pub fn length_decimals(unit: RulerUnit) -> u8 {
    match unit {
        RulerUnit::Centimeters | RulerUnit::Inches => 2,
        RulerUnit::Millimeters | RulerUnit::Points | RulerUnit::Picas => 1,
    }
}

/// The number a length of `emu` shows in `unit` (no unit mark): rounded to [`length_decimals`], without the trailing zeros.
pub fn length_text(emu: i64, unit: RulerUnit) -> String {
    let places = usize::from(length_decimals(unit));
    let scale = 10f64.powi(i32::from(length_decimals(unit)));
    let text = format!("{:.*}", places, (emu as f64 / f64::from(unit.emu_per_unit()) * scale).round() / scale);
    number_text(if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text })
}

/// The spinner of a length in `unit`: a step of one in the last decimal shown (0.01 cm is too fine to step by, so: 0.1 cm, 1 mm, 0.1 in, 1 pt,
/// 0.1 pi), up to 6 digits (`1584.5` pt).
pub fn length_spec(unit: RulerUnit) -> SpinnerSpec {
    let step = match unit {
        RulerUnit::Centimeters | RulerUnit::Inches | RulerUnit::Picas => 0.1,
        RulerUnit::Millimeters | RulerUnit::Points => 1.0,
    };
    let mut spec = SpinnerSpec::new(step, 6);
    spec.decimals = Some(length_decimals(unit));
    spec
}

/// A length field in the editor's ruler unit: `current` reads the document's length (EMU), shown with the unit's mark in the field; `changed` gets
/// the EMU of a number typed or stepped, only when it is not the number the field shows for the document's length (Enter or leaving the field
/// without an edit writes nothing). A negative number is passed on (the caller's check says why it is refused), not clamped. The unit and the
/// length are read from the editor when the number is taken (the field's subscription outlives a drawing).
pub fn length_field(
    id: impl Into<SharedString>,
    editor: &BaseEditor,
    current: fn(&BaseEditor) -> i64,
    cx: &Context<BaseEditor>,
    changed: impl Fn(&mut BaseEditor, i64, &mut Window, &mut Context<BaseEditor>) + 'static,
) -> NumberField {
    let unit = editor.ruler_unit;
    let emu = current(editor);
    // Rounded in f64 before it is an f32 (1.905 cm as an f32 is 1.9049999 and would show 1.9).
    let scale = 10f64.powi(i32::from(length_decimals(unit)));
    let value = ((emu as f64 / f64::from(unit.emu_per_unit()) * scale).round() / scale) as f32;
    number_field(id, value, length_spec(unit), cx, move |e, v, w, cx| {
        let unit = e.ruler_unit;
        let scale = 10f64.powi(i32::from(length_decimals(unit)));
        let typed = ((f64::from(v) * scale).round() / scale * f64::from(unit.emu_per_unit())).round() as i64;
        // The number as the field would show it: when that is what it shows for the document's length, nothing was changed.
        if length_text(typed, unit) != length_text(current(e), unit) {
            changed(e, typed, w, cx);
        }
    })
    .unit(unit.abbreviation())
}

#[cfg(test)]
mod tests {
    use super::{length_text, RulerUnit};
    use crate::chrome::TypedNumber as _;
    use ibis_calc::region::{with_region, Region};

    /// T04 (#454): a length shows the region's separator in all the units, the text of a length means the length, and 2,5 is 2.5 of the unit.
    #[test]
    fn issue454_length_text_and_commit_follow_region() {
        let units = [
            (RulerUnit::Centimeters, "1.78"),
            (RulerUnit::Millimeters, "17.8"),
            (RulerUnit::Inches, "0.7"),
            (RulerUnit::Points, "50.4"),
            (RulerUnit::Picas, "4.2"),
        ];
        for (region, comma) in [("de-DE", true), ("en-US", false)] {
            with_region(Region::named(region).unwrap(), || {
                for (unit, text) in units {
                    // 0.7 in
                    let shown = if comma { text.replace('.', ",") } else { text.to_owned() };
                    assert_eq!(length_text(640_080, unit), shown, "{region} {unit:?}");
                    for typed in if comma { &["2,5", "2.5"][..] } else { &["2.5"] } {
                        let emu = (f64::from(typed.parse_typed::<f32>().unwrap()) * f64::from(unit.emu_per_unit())).round() as i64;
                        assert_eq!(emu, (2.5 * f64::from(unit.emu_per_unit())).round() as i64, "{region} {unit:?} {typed}");
                        assert_eq!(length_text(emu, unit), if comma { "2,5" } else { "2.5" });
                    }
                    // The number the field shows, read back, shows the same: `length_field` writes nothing then (0.7 in stays 0.7 in).
                    let back = (f64::from(shown.parse_typed::<f32>().unwrap()) * f64::from(unit.emu_per_unit())).round() as i64;
                    assert_eq!(length_text(back, unit), shown, "{region} {unit:?}");
                }
            });
        }
    }
}
