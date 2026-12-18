// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #454: the numbers in the UI's fields are shown and read with the decimal separator of the regional settings (the second, independent design; `issue454_number_region.rs` has T09 to T20 of
//! `tasks/doc/test-design/issue-454-number-field-decimal-separator.md`).
use ibis_calc::input::DateOrder;
use ibis_calc::region::{Region, with_region};
use ibis_doc_model::{Command, EmuRect, Shape};
use ibis_formats::Kind;

use crate::docx::scenarios::DocSteps as _;
use crate::shell::chrome::{SpinnerSpec, TypedNumber as _, half_width_number, same_numeric_text};
use crate::shell::editor::parse_font_size;
use crate::shell::scenario::{Scenario, button_probe as buttons};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue454_t01_the_font_size_box", font_size_box as fn()),
        ("shell::issue454_t02_shown_and_read_back", shown_and_read),
        ("shell::issue454_t03_a_point_stays_a_point", point_as_before),
    ]
}

fn german() -> Region {
    Region::named("de-DE").expect("a region of the table")
}

/// Polish has no line in the table: it comes from the system's settings.
fn polish() -> Region {
    Region::from_settings("pl-PL", ',', '\u{a0}', "3", ';', DateOrder::Dmy, '.', "zł")
}

fn size_shown(s: &mut Scenario) -> String {
    // (The input of the box: a workbook's toolbar does not draw it as a `ToolItem::FontSize`.)
    s.with(|e, cx| e.font_size_edit.input.read(cx).value().to_string())
}

fn type_size(s: &mut Scenario, text: &str) {
    let b = buttons::bounds("font-size-edit").expect("the size box");
    s.click((f32::from(b.center().x), f32::from(b.center().y)));
    s.type_text(text);
    s.key("enter");
}

/// A document with a place to type, in each screen.
fn opened(kind: Kind) -> Scenario {
    if kind == Kind::Document {
        // (The document of `Scenario::new_document` has no paragraph to put the caret in.)
        let mut s = Scenario::start_view();
        s.size(1300., 900.);
        s.update(move |e, w, cx| e.new_file(kind, w, cx));
        s.settle();
        s.simulate_window_active(true);
        let p = s.paragraph(0).0;
        s.click_text(ibis_doc_model::FlowPos::new(p, 0));
        s.settle();
        return s;
    }
    let mut s = Scenario::new_document(kind);
    if kind == Kind::Presentation {
        s.update(|e, _, cx| {
            let (at, id, slide) = (e.slide().shapes.len(), e.document.ids().new_shape_id(), e.current_slide);
            let shape = Shape::text_box(id, EmuRect::new(1_000_000, 1_000_000, 3_000_000, 800_000), "Text");
            e.run(vec![Command::InsertShape { slide, shapes: vec![(at, shape)] }], cx);
            e.set_selection(Vec::new());
        });
        let index = s.with(|e, _| e.slide().shapes.len() - 1);
        s.click_shape(index);
    }
    s
}

/// T01: the size box of the three screens: a size typed with the region's separator is taken and shown with it, one typed with a point too, and Enter with nothing typed changes nothing.
fn font_size_box() {
    let _probe = buttons::Probe::new();
    let mut wrong = Vec::new();
    for kind in [Kind::Document, Kind::Workbook, Kind::Presentation] {
        for (name, region) in [("de", german()), ("pl", polish())] {
            with_region(region, || {
                let mut s = opened(kind);
                for (typed, wanted) in [("24", "24"), ("10,5", "10,5"), ("11.5", "11,5"), ("１２，５", "12,5")] {
                    type_size(&mut s, typed);
                    let shown = size_shown(&mut s);
                    if shown != wanted {
                        wrong.push(format!("{kind:?} {name}: {typed} typed, {shown} shown, wanted {wanted}"));
                    }
                }
                let before = size_shown(&mut s);
                let steps = s.with(|e, _| e.document.undo_len());
                let b = buttons::bounds("font-size-edit").expect("the size box");
                s.click((f32::from(b.center().x), f32::from(b.center().y)));
                s.key("enter");
                if size_shown(&mut s) != before || s.with(|e, _| e.document.undo_len()) != steps {
                    wrong.push(format!("{kind:?} {name}: Enter with nothing typed changed the document"));
                }
            });
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// T02: the common parts every number field goes through: what is shown has the region's separator, and is read back as the same number.
fn shown_and_read() {
    let mut wrong = Vec::new();
    for region in [german(), polish()] {
        with_region(region, || {
            let two = SpinnerSpec { decimals: Some(2), ..SpinnerSpec::new(0.1, 6) };
            for (value, wanted) in [(0.0, "0"), (10.5, "10,5"), (-0.25, "-0,25"), (1584.0, "1584")] {
                let shown = two.format_value(value);
                if shown != wanted {
                    wrong.push(format!("{value} is shown as {shown}, wanted {wanted}"));
                }
            }
            for text in ["10,5", "10.5", "１０，５", "１０．５", " 10,5 "] {
                if parse_font_size(text) != Some(10.5) {
                    wrong.push(format!("{text:?} is read as {:?}", parse_font_size(text)));
                }
                if text.parse_typed::<f32>() != Ok(10.5) {
                    wrong.push(format!("{text:?}: half_width_number gives {:?}", half_width_number(text)));
                }
            }
            // More than one separator is no number (none of the fields shows thousands).
            for text in ["1.234,5", "1,234.5", "1,2,3", ",", "10,5,"] {
                if let Some(read) = parse_font_size(text) {
                    wrong.push(format!("{text:?} is read as {read}"));
                }
            }
            if !same_numeric_text("2,", "2") || !same_numeric_text("2,50", "2,5") || same_numeric_text("2,5", "25") {
                wrong.push("a number being typed is not the one shown".into());
            }
        });
    }
    // With the point, a comma can only be the one between the thousands ("10,5" is no number: point_as_before).
    for name in ["en-US", "ja-JP"] {
        with_region(Region::named(name).expect("a region of the table"), || {
            if parse_font_size("1,000") != Some(1000.0) {
                wrong.push(format!("{name}: \"1,000\" is read as {:?}", parse_font_size("1,000")));
            }
        });
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// T03: with a region whose separator is the point, nothing changes.
fn point_as_before() {
    for name in ["en-US", "ja-JP"] {
        with_region(Region::named(name).expect("a region of the table"), || {
            let two = SpinnerSpec { decimals: Some(2), ..SpinnerSpec::new(0.1, 6) };
            assert_eq!([0.0, 10.5, -0.25, 1584.0].map(|v| two.format_value(v)), ["0", "10.5", "-0.25", "1584"], "{name}");
            assert_eq!(["10.5", "１０．５", "10,5", "x"].map(parse_font_size), [Some(10.5), Some(10.5), None, None], "{name}");
        });
    }
}
