// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #406: the six margins of the sheet in the page setup dialog (top, bottom, left, right, header, footer) in the ruler's unit,
//! and Excel's 余白 presets with their six values (tasks/doc/test-design/issue-406-xlsx-margins.md).

use crate::ext::*;
use crate::shell::editor::RulerUnit;
use crate::shell::i18n::{self, Language};
use crate::shell::scenario::Scenario;

const BOOK: &str = "test/editing/xlsx-sales.xlsx";

/// Excel's presets (left, right, top, bottom, header, footer; EMU, 914 400 an inch).
const NORMAL: [i64; 6] = [640_080, 640_080, 685_800, 685_800, 274_320, 274_320];
const WIDE: [i64; 6] = [914_400, 914_400, 914_400, 914_400, 457_200, 457_200];
const NARROW: [i64; 6] = [228_600, 228_600, 685_800, 685_800, 274_320, 274_320];

fn six(s: &mut Scenario) -> [i64; 6] {
    s.with(|e, _| crate::print::margins_of(&e.current_print().unwrap()))
}

fn undo_len(s: &mut Scenario) -> usize {
    s.with(|e, _| e.document.undo_len())
}

fn field(s: &mut Scenario, side: &str) -> String {
    let input = crate::shell::chrome::number_field::input_of(&format!("page-setup-margin-{side}")).unwrap_or_else(|| panic!("the {side} field is drawn"));
    s.update(|_, _, cx| input.read(cx).value().to_string())
}

/// Types `text` into a margin field (all selected first) and presses Enter.
fn type_margin(s: &mut Scenario, side: &str, text: &str) {
    let input = crate::shell::chrome::number_field::input_of(&format!("page-setup-margin-{side}")).unwrap_or_else(|| panic!("the {side} field is drawn"));
    s.update(|_, w, cx| {
        input.update(cx, |i, cx| {
            i.focus(w, cx);
            i.select_all(w, cx);
        })
    });
    s.settle();
    s.type_text(text);
    s.key("enter");
    s.settle();
}

fn open_dialog(s: &mut Scenario, unit: RulerUnit) {
    s.update(|e, _, cx| e.set_ruler_unit(unit, cx));
    s.menu("file.page-setup");
    s.settle();
    s.settle();
}

/// P1: every way in to a preset (the 余白 menu, the dialog's segments, the print dialog's list) puts all six of Excel's values; P4: a preset is
/// checked only when all six match.
pub(crate) fn presets_set_all_six_margins() {
    let mut s = Scenario::open(BOOK);
    for (id, want) in [("xlsx.margins-wide", WIDE), ("xlsx.margins-narrow", NARROW), ("xlsx.margins-normal", NORMAL)] {
        s.menu(id);
        assert_eq!(six(&mut s), want, "the menu's {id}");
    }
    for (i, want) in [(2, WIDE), (1, NARROW), (0, NORMAL)] {
        s.update(|e, _, cx| e.set_print(|p| p.header_margin = 1, None, cx));
        s.update(|e, _, cx| e.set_margin_preset(i, cx));
        assert_eq!(six(&mut s), want, "preset {i}");
    }
    // P4: Normal with the header 0.5 in is no preset.
    let presets = |s: &mut Scenario| s.with(|e, _| crate::print::MARGINS.iter().map(|p| p.is_in(&e.current_print().unwrap())).collect::<Vec<_>>());
    assert_eq!(presets(&mut s), [true, false, false], "Normal is Normal");
    s.update(|e, _, cx| e.set_print(|p| p.header_margin = 457_200, None, cx));
    assert_eq!(presets(&mut s), [false, false, false], "the header differs: no preset is checked");
}

/// P2: the presets show their six values in the ruler's unit (Excel's list: 「上: 1.91 cm 下: 1.91 cm …」).
pub(crate) fn presets_show_their_values() {
    i18n::show(Language::Japanese);
    let normal = &crate::print::MARGINS[0];
    assert_eq!(normal.menu_text(RulerUnit::Centimeters), "標準 (上: 1.91 cm 下: 1.91 cm 左: 1.78 cm 右: 1.78 cm ヘッダー: 0.76 cm フッター: 0.76 cm)"); // i18n-ok (the Japanese words are what is tested)
    assert_eq!(normal.values_text(RulerUnit::Millimeters), "上: 19.1 mm 下: 19.1 mm 左: 17.8 mm 右: 17.8 mm ヘッダー: 7.6 mm フッター: 7.6 mm"); // i18n-ok
    assert_eq!(crate::print::MARGINS[2].values_text(RulerUnit::Inches), "上: 1 in 下: 1 in 左: 1 in 右: 1 in ヘッダー: 0.5 in フッター: 0.5 in"); // i18n-ok
    i18n::show(Language::English);
    assert_eq!(crate::print::MARGINS[1].values_text(RulerUnit::Centimeters), "Top: 1.91 cm Bottom: 1.91 cm Left: 0.64 cm Right: 0.64 cm Header: 0.76 cm Footer: 0.76 cm");
    i18n::show(Language::Japanese);
}

/// M1, U1, U2, U3: the dialog has the six fields, in the ruler's unit, and a change of the unit converts them (the document stays).
pub(crate) fn fields_in_the_ruler_unit() {
    let mut s = Scenario::open(BOOK);
    s.size(1500., 1300.);
    s.update(|e, _, cx| e.set_margin_preset(0, cx));
    let before = six(&mut s);
    open_dialog(&mut s, RulerUnit::Centimeters);
    for (unit, top, left, header) in [(RulerUnit::Centimeters, "1.91", "1.78", "0.76"), (RulerUnit::Millimeters, "19.1", "17.8", "7.6"), (RulerUnit::Inches, "0.75", "0.7", "0.3"), (RulerUnit::Points, "54", "50.4", "21.6")] {
        // The dialog stays open: the unit changes under it.
        s.update(|e, _, cx| e.set_ruler_unit(unit, cx));
        s.settle();
        assert_eq!((field(&mut s, "top"), field(&mut s, "left"), field(&mut s, "header")), (top.to_string(), left.to_string(), header.to_string()), "{unit:?}");
        assert_eq!(field(&mut s, "bottom"), top);
        assert_eq!(field(&mut s, "right"), left);
        assert_eq!(field(&mut s, "footer"), header);
        assert_eq!(six(&mut s), before, "the unit does not change the document");
    }
}

/// M2, M4, M5, Z1: a typed margin is the sheet's (one step back by Undo); the text the field shows, typed again, writes nothing.
pub(crate) fn typed_margin_is_applied() {
    let mut s = Scenario::open(BOOK);
    s.size(1500., 1300.);
    s.update(|e, _, cx| e.set_margin_preset(0, cx));
    open_dialog(&mut s, RulerUnit::Centimeters);
    let steps = undo_len(&mut s);
    // M5: 1.91 (and 1.910) is the 0.75 in the field shows: nothing is written.
    type_margin(&mut s, "top", "1.910");
    assert_eq!(six(&mut s), NORMAL, "1.910 cm is the 0.75 in shown");
    assert_eq!(undo_len(&mut s), steps, "no step");
    for (side, i, text, emu) in [("top", 2, "2.5", 900_000), ("bottom", 3, "1.2", 432_000), ("left", 0, "3", 1_080_000), ("right", 1, "0.8", 288_000), ("header", 4, "1.1", 396_000), ("footer", 5, "0.9", 324_000)] {
        type_margin(&mut s, side, text);
        assert_eq!(six(&mut s)[i], emu, "{side} {text} cm");
        assert_eq!(field(&mut s, side), text);
    }
    assert_eq!(undo_len(&mut s), steps + 6, "one step a field");
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    s.settle();
    assert_eq!(six(&mut s)[5], 274_320, "Undo gives the footer back");
    assert_eq!(field(&mut s, "footer"), "0.76", "the open field shows it");
    // M4: typed back as shown, a margin the dialog opened with stays exact (1.78 cm is 0.7 in, not 1.78 cm).
    type_margin(&mut s, "left", "1.78");
    assert_eq!(six(&mut s)[0], 640_080, "0.7 in again, not 640 800");
}

/// V1, V3, V5: a negative margin and margins larger than the paper are refused with the reason; full-width digits are read.
pub(crate) fn margins_refused_and_full_width() {
    let mut s = Scenario::open(BOOK);
    s.size(1500., 1300.);
    s.update(|e, _, cx| e.set_margin_preset(0, cx));
    open_dialog(&mut s, RulerUnit::Centimeters);
    let message = |s: &mut Scenario| s.with(|e, _| e.wb().margin_message.clone());
    type_margin(&mut s, "top", "-1");
    assert_eq!(six(&mut s), NORMAL, "-1 is refused");
    assert_eq!(message(&mut s).as_deref(), Some(i18n::text("xlsx.page-setup.margin-negative").as_ref()));
    type_margin(&mut s, "left", "20");
    assert_eq!(six(&mut s), NORMAL, "20 cm and 1.78 cm do not fit A4's 21 cm");
    assert_eq!(message(&mut s).as_deref(), Some(i18n::text("fix.help-panels.margins-too-large-paper").as_ref()));
    type_margin(&mut s, "top", "２．５"); // i18n-ok (full-width digits are what is tested)
    assert_eq!(six(&mut s)[2], 900_000, "２．５ is 2.5 cm"); // i18n-ok
    assert_eq!(message(&mut s), None, "a margin taken clears the reason");
    // The same check for MCP's tool and the model (V7).
    let mut print = s.with(|e, _| e.current_print().unwrap());
    print.margins[2] = print.page_size().1;
    assert_eq!(print.margins_problem(), Some(ibis_doc_model::MarginProblem::LargerThanPaper));
}

/// P6, V8: the margins of a sheet are written in one place of the editor (`print::put_margins`): the presets, the fields and the ruler go there.
pub(crate) fn margins_written_in_one_place() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut writers = Vec::new();
    for entry in std::fs::read_dir(&src).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|x| x != "rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for (n, line) in text.lines().enumerate() {
            let l = line.trim();
            if (l.contains(".margins = ") || l.contains(".header_margin = ") || l.contains(".footer_margin = ")) && !l.starts_with("//") {
                writers.push(format!("{}:{}", path.file_name().unwrap().to_string_lossy(), n + 1));
            }
        }
    }
    assert!(writers.iter().all(|w| w.starts_with("print.rs:")), "the margins are written only by print.rs's put_margins: {writers:?}");
    assert_eq!(writers.len(), 3, "put_margins's three lines: {writers:?}");
}

/// K0240 T1, T3, T4, T5, T9 (tasks/doc/test-design/K0240.md):
/// - T1: in cm/mm/in x ja/en/de/ar, the page setup dialog shows no preset-values note lines under the margins row; the three segments appear once each and all six margin fields exist.
/// - T3/T4: the margins menu (`menu_text`) and the print panel keep the six preset values.
/// - T5: the six fields align on the left in top->bottom->left->right->header->footer order right under the margins segment row (no 3-line gap), and out-of-range `margin_message` still appears cleanly below them.
/// - T9: `preset_notes` is absent from `print.rs`, while `values_text` stays used by `menu_text` and the print panel without `#[allow(dead_code)]`.
pub(crate) fn dialog_shows_no_preset_values() {
    use crate::shell::scenario::button_probe as buttons;
    let _probe = buttons::Probe::new();
    // T1: 3 units x 4 languages (ja, en, de, ar).
    for language in [Language::Japanese, Language::English, Language::German, Language::Arabic] {
        i18n::show(language);
        let mut s = Scenario::open(BOOK);
        s.size(1500., 1300.);
        for unit in [RulerUnit::Centimeters, RulerUnit::Millimeters, RulerUnit::Inches] {
            crate::shell::scenario::forget_drawn_texts();
            open_dialog(&mut s, unit);
            let drawn = crate::shell::scenario::drawn_texts();
            for i in [0, 1, 2] {
                let label = i18n::text(crate::print::MARGINS[i].label).to_string();
                let values = crate::print::MARGINS[i].values_text(unit);
                let first = values.split(' ').take(2).collect::<Vec<_>>().join(" ");
                assert!(
                    !drawn.iter().any(|t| t.contains(&first) && t.contains(&label)),
                    "{language:?} {unit:?}: the dialog still has the note line of preset {i}: {drawn:?}"
                );
                // The segment label itself appears (once) in the margins row.
                assert!(
                    drawn.iter().any(|t| t == &label),
                    "{language:?} {unit:?}: the segment label for preset {i} ({label:?}) is missing"
                );
            }
            for id in ["page-setup-margin-top", "page-setup-margin-bottom", "page-setup-margin-left", "page-setup-margin-right", "page-setup-margin-header", "page-setup-margin-footer"] {
                assert!(crate::shell::chrome::number_field::input_of(id).is_some(), "{language:?} {unit:?}: {id} is in the dialog");
            }
            // T3: the margins menu keeps the six values in the ruler unit.
            assert!(crate::print::MARGINS[0].menu_text(unit).contains(&crate::print::MARGINS[0].values_text(unit)));
            s.update(|e, w, cx| e.close_dialog(w, cx));
            s.settle();
        }
    }
    i18n::show(Language::Japanese);

    // T5: alignment, order (top -> bottom -> left -> right -> header -> footer), and no 3-line note gap under the margins row.
    {
        let mut s = Scenario::open(BOOK);
        s.size(1500., 1300.);
        open_dialog(&mut s, RulerUnit::Centimeters);
        let seg_b = buttons::bounds("page-margins-0").expect("margins segment bounds");
        let boxes: Vec<_> = ["top", "bottom", "left", "right", "header", "footer"]
            .iter()
            .map(|side| buttons::bounds(&format!("page-setup-margin-{side}-box")).unwrap_or_else(|| panic!("box bounds for {side}")))
            .collect();
        let left0 = f32::from(boxes[0].origin.x);
        for (idx, b) in boxes.iter().enumerate() {
            assert!((f32::from(b.origin.x) - left0).abs() < 1.0, "K0240 T5: margin field {idx} left edge aligns ({:?} vs {left0})", b.origin.x);
            if idx > 0 {
                assert!(b.origin.y > boxes[idx - 1].origin.y, "K0240 T5: margin field {idx} is below {}", idx - 1);
            }
        }
        let gap = f32::from(boxes[0].origin.y) - f32::from(seg_b.bottom());
        assert!(gap > 0.0 && gap < 36.0, "K0240 T5: top margin field sits directly below the margins segment row with no 3-line preset notes gap (gap={gap:.1}px)");
        // Out-of-range message still renders when an invalid margin is typed.
        type_margin(&mut s, "top", "-1");
        assert!(s.with(|e, _| e.wb().margin_message.is_some()), "K0240 T5/RA6: negative margin message still shown");
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();
    }

    // T4: K0245 replaced the print dialog's margin radio labels with short segment labels (no 6-value text in the print dialog),
    // while the Margins menu (`menu_text`) keeps the six preset values.
    {
        let mut s = Scenario::open(BOOK);
        s.size(1500., 1300.);
        s.update(|e, _, cx| e.set_ruler_unit(RulerUnit::Centimeters, cx));
        crate::shell::scenario::forget_drawn_texts();
        s.menu("file.print");
        s.settle();
        s.settle();
        let drawn = crate::shell::scenario::drawn_texts();
        let expected_values = crate::print::MARGINS[0].values_text(RulerUnit::Centimeters);
        let normal_label = crate::shell::i18n::text(crate::print::MARGINS[0].label);
        assert!(
            drawn.iter().any(|t| t.contains(normal_label.as_ref())),
            "K0240/K0245 T4: print dialog must show margin segment label ({normal_label:?}), got {drawn:?}"
        );
        assert!(
            !drawn.iter().any(|t| t.contains(&expected_values)),
            "K0240/K0245 T4: print dialog must not repeat six preset values ({expected_values:?}), got {drawn:?}"
        );
        assert!(
            crate::print::MARGINS[0].menu_text(RulerUnit::Centimeters).contains(&expected_values),
            "K0240 T4: margins menu must still keep six preset values ({expected_values:?})"
        );
    }

    // T9: rule check on `print.rs` source.
    {
        let print_rs = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/print.rs")).unwrap();
        assert!(!print_rs.contains("preset_notes"), "K0240 T9: preset_notes must not remain in print.rs");
        assert!(print_rs.contains("values_text"), "K0240 T9: values_text must remain for menu_text");
        let lines: Vec<&str> = print_rs.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if line.contains("fn values_text") {
                let prev = if i > 0 { lines[i - 1] } else { "" };
                assert!(!prev.contains("allow(dead_code)"), "K0240 T9: values_text must not need #[allow(dead_code)]");
            }
        }
    }
}
