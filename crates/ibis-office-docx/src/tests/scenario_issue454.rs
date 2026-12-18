// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #454 (`tasks/doc/test-design/issue-454-number-field-decimal-separator.md`), the document screen: T12 (its dialogs and panes) and T16 (the number
//! box of a form, and what is said about a number that cannot be used) in a region with the decimal comma.
use crate::ext::*;
use crate::scenarios::DocSteps as _;
use crate::shell::scenario::{Scenario, button_probe as probe};
use crate::shell::text_field_registry::painted_fields;
use gpui_kit::Entity;
use gpui_kit::component::input::InputState;
use ibis_calc::input::DateOrder;
use ibis_calc::region::{Region, with_region};
use ibis_doc_model::{FlowPos, LineHeight};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue454_docx_dialogs_and_panels_comma_region", dialogs_and_panes),
        ("shell::issue454_form_fill_and_range_error_messages_match_region", form_and_messages),
    ]
}

fn german() -> Region {
    Region::named("de-DE").unwrap()
}

fn value(s: &mut Scenario, input: &Entity<InputState>) -> String {
    let input = input.clone();
    s.with(move |_, cx| input.read(cx).value().to_string())
}

fn type_over(s: &mut Scenario, input: &Entity<InputState>, text: &str, key: &str) {
    let field = input.clone();
    s.update(move |_, w, cx| {
        field.update(cx, |i, cx| {
            i.focus(w, cx);
            i.select_all(w, cx);
        })
    });
    s.settle();
    s.type_text(text);
    if !key.is_empty() {
        s.key(key);
    }
    s.settle();
    s.settle();
}

fn fraction(text: &str, separator: char) -> bool {
    text.split_once(separator).is_some_and(|(a, b)| a.ends_with(|c: char| c.is_ascii_digit()) && b.starts_with(|c: char| c.is_ascii_digit()))
}

/// No field on the screen has a number with `.`; the texts.
fn only_commas(s: &mut Scenario, what: &str) -> Vec<String> {
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let fields = s.update(|_, w, cx| painted_fields(w, cx));
    let texts: Vec<String> = fields.iter().map(|f| value(s, f)).collect();
    assert!(!texts.is_empty(), "{what}: no field is on the screen");
    let wrong: Vec<&String> = texts.iter().filter(|t| fraction(t, '.')).collect();
    assert!(wrong.is_empty(), "{what}: {wrong:?} in {texts:?}");
    texts
}

fn press(s: &mut Scenario, id: &str) {
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let b = probe::bounds(id).unwrap_or_else(|| panic!("{id} is not on the screen"));
    s.click((f32::from(b.center().x), f32::from(b.center().y)));
    s.settle();
}

fn dialogs_and_panes() {
    let _probe = probe::Probe::new();
    with_region(german(), || {
        // Page setup (mm): OK without an edit keeps the page, 12,5 is 12.5 mm.
        {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1300., 900.);
        s.simulate_window_active(true);
        let page = |s: &mut Scenario| s.with(|e, _| e.caret_page().expect("a page"));
        let fields = |s: &mut Scenario| s.with(|e, _| e.doc_state().unwrap().helper.page_setup.as_ref().unwrap().fields.clone());
        let before = page(&mut s);
        s.update(|e, w, cx| e.open_page_setup_panel(w, cx));
        s.settle();
        only_commas(&mut s, "page setup");
        press(&mut s, "page-setup-apply");
        let same = page(&mut s);
        assert_eq!((same.top, same.bottom, same.left, same.right, same.size.width, same.size.height), (before.top, before.bottom, before.left, before.right, before.size.width, before.size.height), "OK without an edit");
        s.update(|e, w, cx| e.open_page_setup_panel(w, cx));
        s.settle();
        let f = fields(&mut s);
        type_over(&mut s, &f[2], "12,5", "tab");
        type_over(&mut s, &f[3], "17.5", "tab");
        press(&mut s, "page-setup-apply");
        let after = page(&mut s);
        assert_eq!((after.left, after.right, after.top, after.bottom), (450_000, 630_000, before.top, before.bottom));
        s.update(|e, w, cx| e.open_page_setup_panel(w, cx));
        s.settle();
        let f = fields(&mut s);
        assert_eq!((value(&mut s, &f[2]), value(&mut s, &f[3])), ("12,5".into(), "17,5".into()));
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();

        // Paragraph: the space before, an indent and a line spacing of 1,25 lines.
        let p = s.paragraph(1).0;
        s.click_text(FlowPos::new(p, 0));
        s.update(|e, w, cx| e.open_paragraph_edit(Some(crate::paragraph_panel::LineRule::Multiple), w, cx));
        s.settle();
        only_commas(&mut s, "paragraph");
        let f = s.with(|e, _| e.doc_state().unwrap().paragraph_edit.as_ref().unwrap().fields.clone());
        type_over(&mut s, &f[0], "10,5", "tab");
        type_over(&mut s, &f[1], "4.5", "tab");
        type_over(&mut s, &f[5], "1,25", "tab");
        press(&mut s, "para-apply");
        let (space, line) = s.with(move |e, _| {
            let p = e.paragraph_of(p).expect("the paragraph");
            ((p.space_before, p.space_after), p.line)
        });
        assert_eq!(space, (133_350, 57_150), "10.5 and 4.5 pt");
        assert!(matches!(line, LineHeight::Auto(300)), "1.25 lines: {line:?}");
        s.update(|e, w, cx| e.open_paragraph_edit(None, w, cx));
        s.settle();
        assert!(only_commas(&mut s, "paragraph").contains(&"10,5".to_owned()) || only_commas(&mut s, "paragraph").contains(&"10,50".to_owned()));
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();

        // A style.
        s.update(|e, w, cx| e.open_style_edit(w, cx));
        s.settle();
        only_commas(&mut s, "style");
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();
        }

        // A picture: its size, its crop and the ▲ of its width.
        {
        let mut s = Scenario::open("test/editing/picture-only-line.docx");
        s.size(1200., 1800.);
        s.simulate_window_active(true);
        let p = s.paragraph(0).0;
        s.update(move |e, w, cx| {
            e.set_caret(FlowPos::new(p, 0), false, cx);
            e.shape_pane_picture_tab = true;
            e.open_doc_shape_format(w, cx);
        });
        s.settle();
        s.update(|e, _, cx| e.toggle_picture_ratio(cx));
        s.settle();
        only_commas(&mut s, "picture");
        let width = |s: &mut Scenario| s.with(|e, _| e.picture_at_caret().unwrap().2.width);
        let field = s.with(|e, _| e.picture_pane_input("width")).unwrap();
        for (typed, emu) in [("150,5", 1_911_350), ("120.5", 1_530_350)] {
            type_over(&mut s, &field, typed, "enter");
            assert_eq!(width(&mut s), emu, "{typed}");
            assert!(fraction(&value(&mut s, &field), ','), "{typed}");
        }
        press(&mut s, "picture-width-up");
        let (stepped, emu) = (value(&mut s, &field), width(&mut s));
        assert!(fraction(&stepped, ',') && emu > 1_530_350, "{stepped}");
        type_over(&mut s, &field, &stepped, "enter");
        assert_eq!(width(&mut s), emu, "the text the step wrote is the number");
        let crop = s.with(|e, _| e.picture_pane_input("crop-top")).unwrap();
        type_over(&mut s, &crop, "12,5", "enter");
        assert!(value(&mut s, &crop).starts_with("12,5"), "{}", value(&mut s, &crop));
        assert!(s.with(|e, _| e.picture_look_at_caret().unwrap().crop.top) > 0);
        }
    });
    text_box();
}

/// The pane of a text box: its geometry, its line and the effects (the shadow's and the glow's fields), and its margins.
fn text_box() {
    use ibis_doc_model::{AutoShape, Color, EmuRect, Fill, FlowCommand, FlowRunKind, Rgb, Shape, ShapeKind, Stroke};
    with_region(german(), || {
        let mut s = Scenario::start_view();
        s.size(1200., 1400.);
        s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Document, w, cx));
        let at = FlowPos::new(s.paragraph(0).0, 0);
        s.update(move |e, _, cx| {
            let mut shape = Shape::text_box(e.document.ids().new_shape_id(), EmuRect::new(0, 0, 2_000_000, 1_000_000), "Text");
            let ShapeKind::TextBox(body) = shape.kind.clone() else { unreachable!() };
            let mut auto = AutoShape::text_box(Fill::Solid(Color::opaque(Rgb(0xFF0000))), body);
            auto.stroke = Some(Stroke::solid(Color::opaque(Rgb(0x00B050)), 12_700));
            auto.shadow = Some(ibis_doc_model::Shadow::simple(Color { rgb: Rgb(0), alpha: ibis_doc_model::Alpha::from_u8(204), theme: None }, 50_800, 38_100, 2_700_000));
            auto.glow = Some((Color { rgb: Rgb(0x4472C4), alpha: ibis_doc_model::Alpha::from_u8(153), theme: None }, 64_008));
            shape.kind = ShapeKind::Auto(auto);
            shape.floating = Some(ibis_doc_model::FloatingAnchor {
                offset_x: 1_000_000,
                offset_y: 2_000_000,
                relative_h: "page".into(),
                relative_v: "page".into(),
                wrap: "none".into(),
                allow_overlap: true,
                ..Default::default()
            });
            e.run_flow(vec![FlowCommand::InsertField { at, kind: FlowRunKind::Shape(Box::new(shape)) }], cx);
        });
        s.settle();
        let (x, y) = s.with(move |e, _| {
            let (page, (x, y, w, h), _) = e.floating_text_box_frame_of(at).expect("the text box");
            let (o, k) = e.page_origin(page).unwrap();
            (f32::from(o.x) + (x + w / 2.) * k, f32::from(o.y) + (y + h / 2.) * k)
        });
        s.click((x, y));
        s.key("escape");
        s.update(|e, w, cx| {
            w.activate_window();
            e.open_doc_shape_format(w, cx);
        });
        s.settle();
        only_commas(&mut s, "the pane of a text box");
        let info = |s: &mut Scenario| s.with(move |e, _| e.text_box_near(at).unwrap());
        for (name, typed) in [("width", "180,5"), ("height", "90.5"), ("rotation", "45,5"), ("line-width", "2,5"), ("font-size", "10,5"), ("fill-transparency", "50,5"), ("line-transparency", "30.5")] {
            let input = s.with(move |e, _| e.text_box_pane_input(name)).unwrap_or_else(|| panic!("{name}"));
            let before = info(&mut s);
            type_over(&mut s, &input, typed, "enter");
            assert_ne!(info(&mut s), before, "{name}: {typed}");
            assert_eq!(value(&mut s, &input), typed.replace('.', ","), "{name}: {typed}");
        }
        for (key, typed, section) in [("shadow-blur", "12,5", 1), ("shadow-transparency", "50.5", 1), ("glow-size", "15,5", 2)] {
            s.update(move |e, _, cx| {
                e.open_text_box_effect_tab(1, section);
                cx.notify();
            });
            s.settle();
            only_commas(&mut s, key);
            let name = format!("effect:{key}");
            let input = s.with(move |e, _| e.text_box_pane_input(&name)).unwrap_or_else(|| panic!("{key}"));
            let before = info(&mut s);
            type_over(&mut s, &input, typed, "enter");
            assert_ne!(info(&mut s), before, "{key}: {typed}");
            assert_eq!(value(&mut s, &input), typed.replace('.', ","), "{key}: {typed}");
        }
    });
}

const DEFINITION: &str = r##"{
  "fields": {
    "nextSchool": {"type": "number", "format": "0.0"}
  }
}"##;

fn form_texts(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| {
        ibis_doc_model::flow_command::all_paragraphs(e.flow().expect("a document"))
            .into_iter()
            .flat_map(|p| p.runs.iter())
            .filter_map(|r| match &r.kind {
                ibis_doc_model::FlowRunKind::PlainText { text, .. } if r.control.as_ref().is_some_and(|c| c.tag == "ibis.form.nextSchool") => Some(text.clone()),
                _ => None,
            })
            .collect()
    })
}

fn form_and_messages() {
    let polish = || Region::from_settings("pl-PL", ',', '\u{a0}', "3;0", ';', DateOrder::Dmy, '.', "zl");
    for (region, comma) in [(german(), true), (polish(), true), (Region::named("en-US").unwrap(), false)] {
        let name = region.name.clone();
        with_region(region, || {
            let mut s = Scenario::open("test/fixtures/docx-form/elementary-school-template.docx");
            s.menu("docx.show-form-fill");
            s.update(|e, _, cx| {
                cx.notify();
                let _ = e.form_items();
            });
            s.update(|e, _, cx| {
                e.form_fill_load_definition_text(DEFINITION, cx).expect("the definition is read");
            });
            s.update(|e, _, cx| {
                cx.notify();
                let _ = e.form_items();
            });
            let places = form_texts(&mut s).len();
            assert!(places > 0);
            // `12,5` is 12.5 where the comma is the decimal separator (with the point it is no number: below), and the text of the document is the one `12.5` gives.
            let mut written = Vec::new();
            for typed in if comma { ["12.5", "12,5"] } else { ["12.5", "12.50"] } {
                s.update(|e, _, cx| e.form_fill_write_number("nextSchool", "1", cx));
                s.update(|e, _, cx| e.form_fill_write_number("nextSchool", typed, cx));
                assert!(s.with(|e, _| e.form_fill_problems().is_empty()), "{name}: {typed} is a number");
                written.push(form_texts(&mut s));
            }
            assert_eq!(written[0], written[1], "{name}");
            assert!(written[0].iter().all(|t| t.contains("12") && t.ends_with('5') && t.len() == 4), "{name}: {written:?}");
            for typed in ["12,,5", "12,5.1", "abc", if comma { "1.2.5" } else { "12,5" }] {
                s.update(|e, _, cx| e.form_fill_write_number("nextSchool", typed, cx));
                let problems = s.with(|e, _| e.form_fill_problems());
                assert_eq!(problems.len(), 1, "{name}: {typed}");
                assert_eq!(form_texts(&mut s), written[0], "{name}: {typed} leaves the document");
            }
            drop(s);

            // The range of a picture's size is told with the region's separator.
            let mut s = Scenario::open("test/editing/picture-only-line.docx");
            s.size(1200., 1800.);
            s.simulate_window_active(true);
            let p = s.paragraph(0).0;
            s.update(move |e, w, cx| {
                e.set_caret(FlowPos::new(p, 0), false, cx);
                e.open_picture_edit(w, cx);
            });
            s.settle();
            let field = s.with(|e, _| e.picture_pane_input("width")).unwrap();
            type_over(&mut s, &field, "99999", "enter");
            let error = s.with(|e, _| e.doc_state().unwrap().picture_edit.as_ref().unwrap().error.clone()).expect("a width of 99999 pt is refused");
            assert!(fraction(&error, if comma { ',' } else { '.' }), "{name}: {error}");
            assert!(!fraction(&error, if comma { '.' } else { ',' }), "{name}: {error}");
        });
    }
    // No language says that the comma may not be typed (the words of the number box of a form).
    use ibis_office_base::i18n::{Language, lookup_in};
    let commas = ["comma", "komma", "coma", "virgul", "virgol", "v\u{ed}rgul", "virg\u{fc}l", "\u{9017}\u{53f7}", "\u{9017}\u{865f}", "\u{c27c}\u{d45c}", "\u{30ab}\u{30f3}\u{30de}", "\u{437}\u{430}\u{43f}\u{44f}\u{442}", "przecin", "ph\u{1ea9}y", "\u{5e4}\u{5e1}\u{5d9}\u{5e7}", "\u{915}\u{949}\u{92e}\u{93e}", "\u{e08}\u{e38}\u{e25}\u{e20}\u{e32}\u{e04}"];
    for language in Language::ALL {
        let words = lookup_in(language, "docx.form-fill.not-number").unwrap_or_else(|| panic!("{language:?}")).to_lowercase();
        let wrong: Vec<_> = commas.iter().filter(|c| words.contains(**c)).collect();
        assert!(wrong.is_empty(), "{language:?}: {words}: {wrong:?}");
    }
}
