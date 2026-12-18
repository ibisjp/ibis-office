// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #454 (`tasks/doc/test-design/issue-454-number-field-decimal-separator.md`): the number fields of the screens show the decimal separator of the
//! region setting and take both `,` and `.`. T09 to T11, T14, T15 and T17 to T20; T12 and T16 are in the crate of the documents, T13 in the one of the
//! workbooks (their panels' fields), T01 to T07 beside the parts, T08 in `tests/issue454_rule.rs`.

use super::Scenario;
use crate::docx::ext::*;
use crate::docx::scenarios::DocSteps;
use crate::pptx::ext::*;
use crate::shell::chrome::{MenuEntry, ToolItem};
use crate::shell::scenario::button_probe as probe;
use crate::shell::text_field_registry::painted_fields;
use crate::xlsx::ext::*;
use crate::xlsx::scenarios::SheetSteps;
use gpui_kit::Entity;
use gpui_kit::component::input::InputState;
use ibis_calc::input::DateOrder;
use ibis_calc::region::{Region, with_region};
use ibis_doc_model::{FlowPos, ShapeKind};
use ibis_formats::Kind;
use ibis_office_base::i18n::{self, Language, LanguageSetting};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue454_docx_toolbar_font_size_comma_and_dot", t09_docx_font_size),
        ("shell::issue454_xlsx_and_pptx_toolbar_font_size_comma", t10_xlsx_pptx_font_size),
        ("shell::issue454_zoom_field_all_five_screens_comma_and_dot", t11_zoom),
        ("shell::issue454_pptx_dialogs_and_panels_comma_region", t14_pptx_panels),
        ("shell::issue454_settings_region_switch_updates_ui_numbers_live", t15_region_switch),
        ("shell::issue454_save_reload_and_undo_redo_across_docx_xlsx_pptx", t17_save_reload_undo),
        ("shell::issue454_invalid_boundary_and_tab_blur_commit", t18_invalid_and_boundaries),
        ("shell::issue454_a_comma_is_no_decimal_separator_where_the_point_is", comma_where_the_point_is_the_separator),
        ("shell::issue454_untouched_settings_remain_unchanged", t19_untouched),
        ("shell::issue454_edge_cases_empty_mixed_dech_plpl", t20_edge_cases),
        ("shell::issue454_every_number_of_the_menus_has_the_regions_separator", t27_menus),
    ]
}

/// Run by hand where the environment names the region (`tasks/doc/requests/issue-454-os-region-check.md`).
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("shell::issue454_t24_system_region_from_the_environment", t24_system_region_from_the_environment)]
}

/// T24: with the setting left at "system" and `LC_NUMERIC=de_DE.UTF-8` in the environment (Linux; `LC_ALL` unset), the region is read as the app does when it
/// starts (`region_setting::apply`) and the toolbar's size field shows `,`. The locale need not be generated: an unknown one is read from the variable's name.
fn t24_system_region_from_the_environment() {
    let numeric = std::env::var("LC_NUMERIC").unwrap_or_default();
    assert!(
        numeric.starts_with("de_") && std::env::var("LC_ALL").map_or(true, |v| v.is_empty()),
        "T24 runs with LC_NUMERIC=de_DE.UTF-8 and no LC_ALL (LC_NUMERIC={numeric:?})"
    );
    let _settings = Settings::new();
    crate::shell::region_setting::apply();
    let (mut s, input) = report();
    s.update(|e, w, cx| e.set_toolbar_font_size(10.5, w, cx));
    s.settle();
    assert_eq!(value(&mut s, &input), "10,5", "10.5 pt as it is shown");
    type_over(&mut s, &input, "12.5", "enter");
    assert_eq!(doc_size(&mut s), Some(1250), "12.5 typed with the point");
    assert_eq!(value(&mut s, &input), "12,5", "12.5 as it is shown");
}

/// A region of the table, or pl-PL as the system's own settings make it (the table has no Polish).
fn region(name: &str) -> Region {
    Region::named(name).unwrap_or_else(|| Region::from_settings("pl-PL", ',', '\u{a0}', "3;0", ';', DateOrder::Dmy, '.', "zl"))
}

/// The scenario's settings in a folder of their own; the legacy reading again at the end.
struct Settings(std::path::PathBuf);
impl Settings {
    fn new() -> Self {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/scenario/issue454/settings");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: scenarios run one after another.
        unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir) };
        Self(dir)
    }
}
impl Drop for Settings {
    fn drop(&mut self) {
        ibis_calc::region::set_current(Region::legacy());
        // SAFETY: as above.
        unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") };
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The UI's language for a while.
struct Speaks(LanguageSetting);
impl Speaks {
    fn new(language: Language) -> Self {
        let before = i18n::setting();
        i18n::set_setting(LanguageSetting::Fixed(language));
        Self(before)
    }
}
impl Drop for Speaks {
    fn drop(&mut self) {
        i18n::set_setting(self.0);
    }
}

fn value(s: &mut Scenario, input: &Entity<InputState>) -> String {
    let input = input.clone();
    s.with(move |_, cx| input.read(cx).value().to_string())
}

/// `text` typed over what `input` has, then `key`.
fn type_over(s: &mut Scenario, input: &Entity<InputState>, text: &str, key: &str) {
    let field = input.clone();
    s.update(move |_, w, cx| {
        field.update(cx, |i, cx| {
            i.focus(w, cx);
            i.select_all(w, cx);
        })
    });
    s.settle();
    if text.is_empty() {
        s.key("backspace");
    } else {
        s.type_text(text);
    }
    if !key.is_empty() {
        s.key(key);
    }
    s.settle();
    s.settle();
}

/// The fields on the screen and their texts.
fn shown(s: &mut Scenario) -> Vec<(Entity<InputState>, String)> {
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let fields = s.update(|_, w, cx| painted_fields(w, cx));
    fields.into_iter().map(|f| (f.clone(), value(s, &f))).collect()
}

/// Whether `text` is a number with a fraction written with `separator`.
fn fraction(text: &str, separator: char) -> bool {
    text.split_once(separator).is_some_and(|(a, b)| a.ends_with(|c: char| c.is_ascii_digit()) && b.starts_with(|c: char| c.is_ascii_digit()))
}

/// No field on the screen has a number with `.`; the texts.
fn only_commas(s: &mut Scenario, what: &str) -> Vec<String> {
    let texts: Vec<String> = shown(s).into_iter().map(|(_, t)| t).collect();
    assert!(!texts.is_empty(), "{what}: no field is on the screen");
    let wrong: Vec<&String> = texts.iter().filter(|t| fraction(t, '.')).collect();
    assert!(wrong.is_empty(), "{what}: {wrong:?} in {texts:?}");
    texts
}

/// The field on the screen that shows `text`.
fn field_showing(s: &mut Scenario, text: &str, what: &str) -> Entity<InputState> {
    let fields = shown(s);
    let texts: Vec<String> = fields.iter().map(|(_, t)| t.clone()).collect();
    fields.into_iter().find(|(_, t)| t == text).unwrap_or_else(|| panic!("{what}: no field shows {text:?}: {texts:?}")).0
}

fn press(s: &mut Scenario, id: &str) {
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let b = probe::bounds(id).unwrap_or_else(|| panic!("{id} is not on the screen"));
    s.click((f32::from(b.center().x), f32::from(b.center().y)));
    s.settle();
}

fn undo_len(s: &mut Scenario) -> usize {
    s.with(|e, _| e.document.undo_len())
}

fn undo(s: &mut Scenario) {
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    s.settle();
}

fn redo(s: &mut Scenario) {
    s.update(|e, w, cx| e.redo(&crate::Redo, w, cx));
    s.settle();
}

/// The report with the first character of its first paragraph selected, and the toolbar's size field.
fn report() -> (Scenario, Entity<InputState>) {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1300., 900.);
    s.simulate_window_active(true);
    select_first_character(&mut s);
    let input = s.with(|e, _| e.font_size_edit.input.clone());
    (s, input)
}

fn select_first_character(s: &mut Scenario) {
    let p = s.paragraph(0).0;
    s.click_text(FlowPos::new(p, 1));
    s.key("shift-right");
    s.settle();
}

fn doc_size(s: &mut Scenario) -> Option<u32> {
    s.with(|e, _| e.current_format().and_then(|(f, _)| f.size))
}

fn t09_docx_font_size() {
    let _settings = Settings::new();
    for (name, language, d) in [("de-DE", Language::English, ','), ("pl-PL", Language::Polish, ','), ("en-US", Language::Polish, '.'), ("de-CH", Language::German, '.')] {
        with_region(region(name), || {
            let _speaks = Speaks::new(language);
            let (mut s, input) = report();
            s.update(|e, w, cx| e.set_toolbar_font_size(10.5, w, cx));
            s.settle();
            assert_eq!(value(&mut s, &input), format!("10{d}5"), "{name}: 10.5 pt as it is shown");
            for (typed, size, text) in [("12,5", 1250, format!("12{d}5")), ("14.5", 1450, format!("14{d}5")), ("16", 1600, "16".to_owned()), ("10,5", 1050, format!("10{d}5"))] {
                // (With the point `12,5` is no number: `comma_where_the_point_is_the_separator`.)
                let typed = if d == '.' { &typed.replace(',', ".") } else { typed };
                type_over(&mut s, &input, typed, "enter");
                assert_eq!(doc_size(&mut s), Some(size), "{name}: {typed}");
                assert_eq!(value(&mut s, &input), text, "{name}: {typed} as it is shown");
            }
        });
    }
}

/// A new text box of a presentation with its text selected.
fn slide_text() -> Scenario {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1300., 900.);
    s.simulate_window_active(true);
    s.menu("insert.text-box");
    s.place_armed_here();
    s.settle();
    s.type_text("SizeTest");
    s.key("cmd-a");
    s.settle();
    s
}

fn t10_xlsx_pptx_font_size() {
    for name in ["de-DE", "pl-PL"] {
        with_region(region(name), || {
            let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
            s.size(1300., 900.);
            s.simulate_window_active(true);
            s.click_cell("B4");
            let input = s.with(|e, _| e.font_size_edit.input.clone());
            for (typed, size, text) in [("10,5", 1050, "10,5"), ("13,5", 1350, "13,5"), ("11.5", 1150, "11,5")] {
                type_over(&mut s, &input, typed, "enter");
                assert_eq!(s.with(|e, _| e.current_style().font_size), size, "{name} xlsx: {typed}");
                assert_eq!(value(&mut s, &input), text, "{name} xlsx: {typed}");
            }
            drop(input);
            drop(s);
            let mut s = slide_text();
            let input = s.with(|e, _| e.font_size_edit.input.clone());
            for (typed, size, text) in [("10,5", 1050, "10,5"), ("13,5", 1350, "13,5"), ("11.5", 1150, "11,5")] {
                type_over(&mut s, &input, typed, "enter");
                assert_eq!(s.with(|e, _| e.selected_text_style().map(|t| t.font_size)), Some(size), "{name} pptx: {typed}");
                assert_eq!(value(&mut s, &input), text, "{name} pptx: {typed}");
            }
        });
    }
}

fn t11_zoom() {
    // The Visio samples are not in the repository (`scripts/test-data/fetch-vsdx-samples.sh`): a drawing is made by the app instead.
    let screens: [(&str, fn() -> Scenario); 5] = [
        ("docx", || Scenario::open("test/editing/docx-report.docx")),
        ("xlsx", || Scenario::open("test/editing/xlsx-sales.xlsx")),
        ("pptx", || Scenario::open("test/editing/pptx-plan.pptx")),
        ("pdf", || Scenario::open("test/editing/pptx-math-omml-office.pdf")),
        ("vsdx", || Scenario::new_document(Kind::Diagram)),
    ];
    for (screen, open) in screens {
        with_region(region("de-DE"), || {
            let mut s = open();
            s.size(1200., 900.);
            s.simulate_window_active(true);
            let zoom = |s: &mut Scenario| s.with(|e, _| (e.current_zoom() * 1000.).round());
            let dialog = s.with(|e, _| e.zoom_dialog_input.clone());
            for (typed, now) in [("125,5", 1255.), ("87.5%", 875.), ("125,5%", 1255.), ("\u{ff16}\u{ff10}\u{ff0c}\u{ff15}", 605.)] {
                s.update(|e, w, cx| e.open_zoom_dialog(w, cx));
                s.settle();
                type_over(&mut s, &dialog, typed, "enter");
                assert_eq!(zoom(&mut s), now, "{screen}: {typed} in the dialog");
            }
            // What is no number leaves the zoom.
            s.update(|e, w, cx| e.open_zoom_dialog(w, cx));
            s.settle();
            type_over(&mut s, &dialog, "10,,5", "enter");
            assert_eq!(zoom(&mut s), 605., "{screen}");
            // The field in the list of zooms of the status bar.
            for (typed, now) in [("110,5", 1105.), ("90.5%", 905.)] {
                s.update(|e, w, cx| e.set_zoom_menu_open(true, w, cx));
                s.settle();
                let input = s.with(|e, _| e.zoom_input.clone());
                type_over(&mut s, &input, typed, "enter");
                assert_eq!(zoom(&mut s), now, "{screen}: {typed} in the status bar");
            }
        });
    }
}

/// `count` shapes of 1 200 000 EMU high, the first 2 400 000 wide and each next one 100 000 wider, with the format pane open on the first.
fn shape_screen(kind: Kind, count: usize) -> (Scenario, Vec<ibis_doc_model::ShapeId>) {
    use ibis_doc_model::{AutoShape, Color, Command, EmuRect, Fill, Rgb, Shape, Stroke};
    let mut s = Scenario::start_view();
    s.size(1200., 1400.);
    let ids = s.update(move |e, w, cx| {
        w.activate_window();
        e.new_file(kind, w, cx);
        e.zoom = Some(1.);
        let mut ids = Vec::new();
        for n in 0..count {
            let frame = EmuRect::new(1_000_000 + n as i64 * 3_000_000, 3_000_000, 2_400_000 + n as i64 * 100_000, 1_200_000);
            let mut shape = Shape::text_box(e.document.ids().new_shape_id(), frame, "Text");
            let ShapeKind::TextBox(body) = shape.kind.clone() else { unreachable!() };
            let mut auto = AutoShape::text_box(Fill::Solid(Color::opaque(Rgb(0xFF0000))), body);
            auto.stroke = Some(Stroke::solid(Color::opaque(Rgb(0x00B050)), 12_700));
            auto.shadow = Some(ibis_doc_model::Shadow::simple(Color { rgb: Rgb(0), alpha: ibis_doc_model::Alpha::from_u8(204), theme: None }, 50_800, 38_100, 2_700_000));
            shape.kind = ShapeKind::Auto(auto);
            ids.push(shape.id);
            let index = e.slide().shapes.len();
            e.run(vec![Command::InsertShape { slide: e.current_slide, shapes: vec![(index, shape)] }], cx);
        }
        e.set_selection(vec![ids[0]]);
        e.sidebar_open = true;
        cx.notify();
        ids
    });
    s.settle();
    (s, ids)
}

fn t14_pptx_panels() {
    let _probe = probe::Probe::new();
    with_region(region("de-DE"), || {
        // The format pane: each field with a comma, and with the point of the number pad.
        let (mut s, ids) = shape_screen(Kind::Presentation, 1);
        let id = ids[0];
        let shape = move |s: &mut Scenario| s.with(move |e, _| e.slide().shape(id).unwrap().clone());
        only_commas(&mut s, "the format pane");
        let cases = [
            (0, "12,5", "12,5"),
            (1, "8.5", "8,5"),
            (2, "45,5", "45,5"),
            (3, "3,25", "3,25"),
            (4, "4.5", "4,5"),
            (8, "2,5", "2,5"),
            (9, "10,5", "10,5"),
            (10, "50,5", "50,5"),
            (11, "30.5", "30,5"),
        ];
        for (field, typed, text) in cases {
            let input = s.with(move |e, _| e.sidebar_field(field)).unwrap_or_else(|| panic!("the field {field}"));
            let before = shape(&mut s);
            type_over(&mut s, &input, typed, "enter");
            assert_ne!(shape(&mut s), before, "{field}: {typed}");
            assert_eq!(value(&mut s, &input), text, "{field}: {typed}");
        }
        let frame = shape(&mut s).frame;
        assert_eq!((frame.width, frame.height), (4_500_000, 3_060_000), "12.5 x 8.5 cm");
        press(&mut s, "pptx-shape-format-width-up");
        let width = s.with(|e, _| e.sidebar_field(0)).unwrap();
        let stepped = value(&mut s, &width);
        assert!(fraction(&stepped, ','), "the step writes the comma: {stepped}");
        let frame = shape(&mut s).frame;
        type_over(&mut s, &width, &stepped, "enter");
        assert_eq!(shape(&mut s).frame, frame, "the text the step wrote is the number");
        // The effects (a shadow's blur).
        press(&mut s, "pptx-shape-format-tabs-1");
        s.update(|e, _, cx| {
            e.open_sidebar_effect_tab(1, 1);
            cx.notify();
        });
        s.settle();
        only_commas(&mut s, "the effects");
        press(&mut s, "shape-shadow-blur-up");
        only_commas(&mut s, "the effects after a step");

        // The margins in the shape, with the dialog's OK.
        s.update(|e, w, cx| e.open_text_insets_panel(w, cx));
        s.settle();
        let texts = only_commas(&mut s, "the margins");
        let first = texts.iter().find(|t| fraction(t, ',')).unwrap_or_else(|| panic!("a margin with a fraction: {texts:?}")).clone();
        let input = field_showing(&mut s, &first, "the margins");
        type_over(&mut s, &input, "1,25", "");
        press(&mut s, "pptx-insets-apply");
        s.update(|e, w, cx| e.open_text_insets_panel(w, cx));
        s.settle();
        assert!(only_commas(&mut s, "the margins").contains(&"1,25".to_owned()));
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();

        // The spacing of the grid: not touched it stays, 1,25 is 1.25 cm.
        s.update(|e, w, cx| e.open_grid_guides_panel(w, cx));
        s.settle();
        let before = s.with(|e, _| e.grid_spacing());
        let text = format!("{:.2}", before.width as f64 / 360_000.).trim_end_matches('0').trim_end_matches('.').replace('.', ",");
        field_showing(&mut s, &text, "the grid");
        press(&mut s, "pptx-grid-apply");
        assert_eq!(s.with(|e, _| e.grid_spacing()), before, "OK without an edit");
        s.update(|e, w, cx| e.open_grid_guides_panel(w, cx));
        s.settle();
        let input = field_showing(&mut s, &text, "the grid");
        type_over(&mut s, &input, "1,25", "");
        press(&mut s, "pptx-grid-apply");
        assert_eq!(s.with(|e, _| e.grid_spacing().width), 450_000);

        // The time of a transition: 1,5 s is not 1 s.
        s.update(|e, w, cx| e.open_timing_panel(w, cx));
        s.settle();
        only_commas(&mut s, "the timing");
        s.key("cmd-a");
        s.type_text("1,5");
        press(&mut s, "pptx-timing-apply");
        assert_eq!(s.with(|e, _| e.slide().transition.as_ref().map(|t| t.duration)), Some(1500));
        s.update(|e, w, cx| e.open_timing_panel(w, cx));
        s.settle();
        assert!(only_commas(&mut s, "the timing").contains(&"1,500".to_owned()));
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();

        // The time and the delay of an animation.
        s.update(move |e, _, cx| {
            e.set_selection(vec![id]);
            cx.notify();
        });
        s.settle();
        s.toolbar_menu("motion", "pptx.animation.in.fly-bottom");
        s.update(|e, _, cx| e.open_animation_options_panel(0, cx));
        s.settle();
        let field = |id: &str| crate::shell::chrome::number_field::input_of(id).unwrap_or_else(|| panic!("{id}"));
        let duration = field("anim-opt-duration");
        type_over(&mut s, &duration, "1,5", "tab");
        assert_eq!(value(&mut s, &duration), "1,5");
        press(&mut s, "anim-opt-duration-up");
        assert_eq!(value(&mut s, &duration), "2");
        type_over(&mut s, &duration, "2.5", "tab");
        assert_eq!(value(&mut s, &duration), "2,5");
        let delay = field("anim-opt-delay");
        type_over(&mut s, &delay, "0,5", "tab");
        press(&mut s, "pptx-anim-opt-apply");
        assert_eq!(s.with(|e, _| e.slide().animations.first().map(|a| (a.duration, a.delay))), Some((2500, 500)));
    });
    // The size of a cell of a table.
    with_region(region("de-DE"), || {
        let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
        s.size(1300., 900.);
        let table = |k: &ShapeKind| matches!(k, ShapeKind::Table(t) if !t.has_merges() && t.rows.len() >= 3 && t.columns.len() >= 3);
        let (page, shape) = s.with(|e, _| {
            let slides = &e.presentation().slides;
            slides.iter().enumerate().find_map(|(i, sl)| sl.shapes.iter().position(|sh| table(&sh.kind)).map(|j| (i, j))).expect("a table")
        });
        s.page(page + 1);
        let cell = crate::pptx::scenarios::cell_middle(&mut s, shape, 1, 1);
        s.double_click(cell);
        let before = s.with(move |e, _| e.slide().shapes[shape].clone());
        s.update(|e, w, cx| e.open_cell_size_panel(w, cx));
        s.settle();
        let texts = only_commas(&mut s, "the size of a cell");
        assert!(texts.iter().any(|t| fraction(t, ',')), "{texts:?}");
        s.update(|e, w, cx| e.apply_cell_size_panel(w, cx));
        s.settle();
        assert_eq!(s.with(move |e, _| e.slide().shapes[shape].clone()).frame, before.frame, "OK without an edit");
        s.double_click(cell);
        s.update(|e, w, cx| e.open_cell_size_panel(w, cx));
        s.settle();
        // The height has the focus.
        s.key("cmd-a");
        s.type_text("3,5");
        s.update(|e, w, cx| e.apply_cell_size_panel(w, cx));
        s.settle();
        let row = s.with(move |e, _| match &e.slide().shapes[shape].kind {
            ShapeKind::Table(t) => t.rows[1].height,
            _ => unreachable!(),
        });
        assert_eq!(row, 1_260_000);
    });
}

fn t15_region_switch() {
    use ibis_office_shell::settings_dialog::{CATEGORY_AI, choose_region};
    let _settings = Settings::new();
    let (mut s, input) = report();
    s.update(|_, _, cx| choose_region("en-US", cx));
    s.update(|e, w, cx| e.set_toolbar_font_size(10.5, w, cx));
    s.settle();
    for (name, text) in [("en-US", "10.5"), ("de-DE", "10,5"), ("ja-JP", "10.5"), ("fr-FR", "10,5")] {
        s.update(move |_, _, cx| choose_region(name, cx));
        s.settle();
        assert_eq!(value(&mut s, &input), text, "the toolbar after {name} was chosen");
    }
    drop(input);
    drop(s);
    // A pane that stays open follows too.
    let (mut s, _) = shape_screen(Kind::Presentation, 1);
    let width = s.with(|e, _| e.sidebar_field(0)).unwrap();
    type_over(&mut s, &width, "3,5", "enter");
    for (name, text) in [("de-DE", "3,5"), ("en-US", "3.5"), ("de-DE", "3,5"), ("ja-JP", "3.5")] {
        // (The settings are open when a region is chosen: the pane's field does not have the focus.)
        s.update(move |e, w, cx| {
            e.focus_handle.focus(w, cx);
            choose_region(name, cx);
        });
        s.settle();
        s.settle();
        assert_eq!(value(&mut s, &width), text, "the pane after {name} was chosen");
    }
    // A setting that is written at each key (`every_edit`).
    s.update(|_, _, cx| choose_region("de-DE", cx));
    s.update(|e, w, cx| e.open_settings(CATEGORY_AI, w, cx));
    s.settle();
    let limit = crate::shell::chrome::number_field::input_of("settings-ai-tool-limit").expect("the tool limit of the AI page");
    type_over(&mut s, &limit, "12,0", "");
    assert_eq!(ibis_office_shell::ai::chat::tool_limit(), 12, "12,0 is 12, not 120");
    type_over(&mut s, &limit, "7", "tab");
    assert_eq!(ibis_office_shell::ai::chat::tool_limit(), 7);
    // `12,5` is no number in en-US: its first characters were taken, the limit before them comes back.
    s.update(|_, _, cx| choose_region("en-US", cx));
    s.settle();
    for key in ["enter", "tab"] {
        type_over(&mut s, &limit, "12,5", key);
        assert_eq!((ibis_office_shell::ai::chat::tool_limit(), value(&mut s, &limit).as_str()), (7, "7"), "{key}");
    }
}

fn row_height(s: &mut Scenario, row: usize) -> i64 {
    s.with(move |e, _| e.current_sheet().expect("a sheet").1.rows[row])
}

/// The height of the row of the active cell typed in its dialog.
fn type_row_height(s: &mut Scenario, text: &str) {
    s.update(|e, w, cx| e.open_row_height_panel(w, cx));
    s.settle();
    s.key("cmd-a");
    s.type_text(text);
    s.key("enter");
    s.settle();
}

fn t17_save_reload_undo() {
    with_region(region("de-DE"), || {
        // A document: the size of text.
        let (mut s, input) = report();
        let old = doc_size(&mut s);
        type_over(&mut s, &input, "10,5", "enter");
        assert_eq!(doc_size(&mut s), Some(1050));
        undo(&mut s);
        assert_eq!(doc_size(&mut s), old);
        redo(&mut s);
        assert_eq!((doc_size(&mut s), value(&mut s, &input).as_str()), (Some(1050), "10,5"));
        s.save_as("size.docx");
        s.reload_saved();
        select_first_character(&mut s);
        assert_eq!((doc_size(&mut s), value(&mut s, &input).as_str()), (Some(1050), "10,5"), "read again");
        with_region(region("en-US"), || {
            s.update(|_, _, cx| cx.notify());
            s.settle();
            assert_eq!(value(&mut s, &input), "10.5", "the same file in en-US");
        });
        drop(input);
        drop(s);

        // A workbook: the height of a row and a margin.
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1500., 1300.);
        s.click_cell("B4");
        let old = row_height(&mut s, 3);
        type_row_height(&mut s, "22,5");
        assert_eq!(row_height(&mut s, 3), 285_750);
        undo(&mut s);
        assert_eq!(row_height(&mut s, 3), old);
        redo(&mut s);
        assert_eq!(row_height(&mut s, 3), 285_750);
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.menu("file.page-setup");
        s.settle();
        s.settle();
        let left = crate::shell::chrome::number_field::input_of("page-setup-margin-left").expect("the left margin");
        type_over(&mut s, &left, "2,5", "tab");
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();
        s.save_as("row.xlsx");
        s.reload_saved();
        s.click_cell("B4");
        assert_eq!(row_height(&mut s, 3), 285_750, "read again");
        let margin = s.with(|e, _| e.current_print().unwrap().margins[0]);
        assert!((margin - 900_000).abs() <= 1, "2.5 cm read again: {margin}");
        s.update(|e, w, cx| e.open_row_height_panel(w, cx));
        s.settle();
        field_showing(&mut s, "22,5", "the row read again");
        with_region(region("en-US"), || {
            s.update(|e, w, cx| e.open_row_height_panel(w, cx));
            s.settle();
            field_showing(&mut s, "22.5", "the same file in en-US");
        });
        drop(left);
        drop(s);

        // A presentation: the width of a shape.
        let (mut s, ids) = shape_screen(Kind::Presentation, 1);
        let id = ids[0];
        let width = s.with(|e, _| e.sidebar_field(0)).unwrap();
        type_over(&mut s, &width, "3,5", "enter");
        let frame = |s: &mut Scenario, id| s.with(move |e, _| e.slide().shape(id).unwrap().frame.width);
        assert_eq!(frame(&mut s, id), 1_260_000);
        undo(&mut s);
        assert_eq!(frame(&mut s, id), 2_400_000);
        redo(&mut s);
        assert_eq!((frame(&mut s, id), value(&mut s, &width).as_str()), (1_260_000, "3,5"));
        s.save_as("shape.pptx");
        s.reload_saved();
        let id = s.with(|e, _| e.slide().shapes.last().unwrap().id);
        assert_eq!(frame(&mut s, id), 1_260_000, "read again");
        s.update(move |e, _, cx| {
            e.set_selection(vec![id]);
            e.sidebar_open = true;
            cx.notify();
        });
        s.settle();
        let width = s.with(|e, _| e.sidebar_field(0)).unwrap();
        assert_eq!(value(&mut s, &width), "3,5");
        with_region(region("en-US"), || {
            s.update(|_, _, cx| cx.notify());
            s.settle();
            assert_eq!(value(&mut s, &width), "3.5", "the same file in en-US");
        });
    });
}

/// With the point (en-US) a comma is only the separator of groups: `10,5` leaves the value that was there before the typing, also in a field that writes the
/// document at each key, with no step to undo; `1,000` is 1000.
fn comma_where_the_point_is_the_separator() {
    with_region(region("en-US"), || {
        let (mut s, input) = report();
        type_over(&mut s, &input, "12", "enter");
        let steps = undo_len(&mut s);
        for key in ["enter", "tab"] {
            type_over(&mut s, &input, "10,5", key);
            assert_eq!((doc_size(&mut s), undo_len(&mut s), value(&mut s, &input).as_str()), (Some(1200), steps, "12"), "{key}");
        }
        type_over(&mut s, &input, "1,000", "enter");
        assert_eq!((doc_size(&mut s), value(&mut s, &input).as_str()), (Some(100_000), "1000"));
        drop(input);
        drop(s);

        {
            let (mut s, ids) = shape_screen(Kind::Presentation, 1);
            let id = ids[0];
            let shape = move |s: &mut Scenario| s.with(move |e, _| e.slide().shape(id).unwrap().clone());
            for field in [0, 1, 2, 3, 4, 8, 9, 10, 11] {
                let input = s.with(move |e, _| e.sidebar_field(field)).unwrap_or_else(|| panic!("the field {field}"));
                // (A transparency is shown as a whole percent when the field is written again.)
                let first = if field >= 10 { "7" } else { "7.5" };
                type_over(&mut s, &input, first, "enter");
                let (before, steps) = (shape(&mut s), undo_len(&mut s));
                for (typed, key) in [("10,5", "enter"), ("12,5", "tab"), ("7,5", "enter"), ("1.5.2", "tab")] {
                    type_over(&mut s, &input, typed, key);
                    assert_eq!(value(&mut s, &input), first, "{field}: {typed} {key}");
                    assert_eq!(shape(&mut s), before, "{field}: {typed} {key}");
                    assert_eq!(undo_len(&mut s), steps, "{field}: {typed} {key}");
                }
            }
            // The typing that was a number stays, and is one step to undo.
            let width = s.with(|e, _| e.sidebar_field(0)).unwrap();
            let steps = undo_len(&mut s);
            type_over(&mut s, &width, "12.5", "enter");
            assert_eq!((shape(&mut s).frame.width, undo_len(&mut s)), (4_500_000, steps + 1));
            undo(&mut s);
            assert_eq!(value(&mut s, &width), "7.5");
        }
    });
}

fn t18_invalid_and_boundaries() {
    with_region(region("de-DE"), || {
        let (mut s, input) = report();
        type_over(&mut s, &input, "10,5", "enter");
        let steps = undo_len(&mut s);
        for typed in ["abc", "10,,5", "10,5.2", "10.5.2", "0", "9999", "1639", "-10,5", "0,01", ",", "NaN"] {
            for key in ["enter", "tab"] {
                type_over(&mut s, &input, typed, key);
                assert_eq!((doc_size(&mut s), undo_len(&mut s)), (Some(1050), steps), "{typed} {key}");
                assert_eq!(value(&mut s, &input), "10,5", "{typed} {key}: the size is shown again");
            }
        }
        // The largest and the smallest, then the full-width characters of an IME with Tab (#406).
        for (typed, key, size) in [("1638", "enter", 163_800), ("1", "enter", 100), ("\u{ff11}\u{ff10}\u{ff0c}\u{ff15}", "tab", 1050), ("11,5", "shift-tab", 1150)] {
            type_over(&mut s, &input, typed, key);
            assert_eq!(doc_size(&mut s), Some(size), "{typed} {key}");
        }
        assert_eq!(value(&mut s, &input), "11,5");
        drop(input);
        drop(s);

        // A length (the common number field): what is no number and what is out of the range leaves the margin; Tab, Shift+Tab and leaving take the number.
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1500., 1300.);
        s.simulate_window_active(true);
        s.menu("file.page-setup");
        s.settle();
        s.settle();
        let top = crate::shell::chrome::number_field::input_of("page-setup-margin-top").expect("the top margin");
        let margin = |s: &mut Scenario| s.with(|e, _| e.current_print().unwrap().margins[2]);
        for (typed, key, emu) in [("2,5", "tab", 900_000), ("3.5", "shift-tab", 1_260_000), ("\u{ff12}\u{ff0c}\u{ff15}", "tab", 900_000)] {
            type_over(&mut s, &top, typed, key);
            assert_eq!(margin(&mut s), emu, "{typed} {key}");
        }
        for typed in ["abc", "2,,5", "2,5.2", ",", "9999"] {
            type_over(&mut s, &top, typed, "tab");
            assert_eq!(margin(&mut s), 900_000, "{typed}");
        }
        // In the middle of typing nothing is written back.
        type_over(&mut s, &top, "3,", "");
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert_eq!(value(&mut s, &top), "3,");
        s.type_text("25");
        s.update(|e, w, cx| e.focus_handle.focus(w, cx));
        s.settle();
        s.settle();
        assert_eq!((margin(&mut s), value(&mut s, &top).as_str()), (1_170_000, "3,25"), "leaving the field takes it");
    });
}

fn t19_untouched() {
    with_region(region("de-DE"), || {
        // One margin of the page.
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1500., 1300.);
        s.update(|e, _, cx| e.set_print(|p| p.margins = [640_080, 640_081, 640_082, 640_083], None, cx));
        s.menu("file.page-setup");
        s.settle();
        s.settle();
        let before = s.with(|e, _| e.current_print().unwrap());
        let left = crate::shell::chrome::number_field::input_of("page-setup-margin-left").expect("the left margin");
        assert_eq!(value(&mut s, &left), "1,78");
        type_over(&mut s, &left, "2,5", "tab");
        s.key("tab");
        s.key("tab");
        s.settle();
        let mut after = s.with(|e, _| e.current_print().unwrap());
        assert_eq!(after.margins, [900_000, 640_081, 640_082, 640_083]);
        after.margins[0] = before.margins[0];
        assert_eq!(format!("{after:?}"), format!("{before:?}"), "nothing else of the page changed");
        drop(left);
        drop(s);

        // The size of text that is bold, red and in a typeface.
        let (mut s, input) = report();
        s.key("cmd-b");
        s.settle();
        let before = s.with(|e, _| e.current_format().unwrap().0);
        type_over(&mut s, &input, "11,5", "enter");
        let mut after = s.with(|e, _| e.current_format().unwrap().0);
        assert_eq!(after.size, Some(1150));
        after.size = before.size;
        assert_eq!(after, before, "nothing else of the text changed");
        drop(input);
        drop(s);

        // The height of a row.
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        s.click_cell("B4");
        let sheet = |s: &mut Scenario| {
            s.with(|e, _| {
                let (_, sheet) = e.current_sheet().unwrap();
                (sheet.rows.clone(), sheet.columns.clone(), format!("{:?}", &sheet.cells[..]))
            })
        };
        let before = sheet(&mut s);
        type_row_height(&mut s, "24,5");
        let after = sheet(&mut s);
        assert_eq!(after.0[3], 311_150);
        assert_eq!(after.1, before.1, "the widths");
        assert!(after.2 == before.2, "the cells and their styles");
        let others = |rows: &[i64]| rows.iter().enumerate().filter(|(i, _)| *i != 3).map(|(_, r)| *r).collect::<Vec<_>>();
        assert_eq!(others(&after.0), others(&before.0), "the other rows");
    });
}

fn t20_edge_cases() {
    let _settings = Settings::new();
    // An empty document, in German with a point (de-CH) and in Polish (not in the table).
    for (name, language, text) in [("de-CH", Language::German, "10.5"), ("pl-PL", Language::Polish, "10,5")] {
        with_region(region(name), || {
            let _speaks = Speaks::new(language);
            for kind in [Kind::Document, Kind::Workbook] {
                let mut s = Scenario::start_view();
                s.size(1300., 900.);
                s.update(move |e, w, cx| e.new_file(kind, w, cx));
                s.settle();
                s.simulate_window_active(true);
                if kind == Kind::Document {
                    let p = s.paragraph(0).0;
                    s.click_text(FlowPos::new(p, 0));
                    s.settle();
                }
                let input = s.with(|e, _| e.font_size_edit.input.clone());
                for typed in ["10,5", "10.5"] {
                    type_over(&mut s, &input, "12", "enter");
                    type_over(&mut s, &input, typed, "enter");
                    // With the point `10,5` is no number: the size stays.
                    let text = if text == "10.5" && typed == "10,5" { "12" } else { text };
                    assert_eq!(value(&mut s, &input), text, "{name} {kind:?}: {typed}");
                }
            }
            // Nothing selected on a slide: the field does not break.
            let mut s = Scenario::new_document(Kind::Presentation);
            s.size(1300., 900.);
            s.update(|e, _, cx| {
                e.set_selection(Vec::new());
                cx.notify();
            });
            s.settle();
            let steps = undo_len(&mut s);
            let input = s.with(|e, _| e.font_size_edit.input.clone());
            type_over(&mut s, &input, "10,5", "enter");
            assert_eq!(undo_len(&mut s), steps, "{name}: nothing to change");
        });
    }
    // Two shapes of different widths: the field is empty, stays so without writing, and a number goes to both.
    with_region(region("de-DE"), || {
        let (mut s, ids) = shape_screen(Kind::Presentation, 2);
        s.update(move |e, _, cx| {
            e.set_selection(ids.clone());
            cx.notify();
        });
        s.settle();
        let widths = |s: &mut Scenario| s.with(|e, _| e.slide().shapes.iter().rev().take(2).map(|sh| sh.frame.width).collect::<Vec<_>>());
        assert_eq!(widths(&mut s), [2_500_000, 2_400_000]);
        let open = |s: &mut Scenario| {
            s.update(|e, w, cx| e.open_frame_panel(w, cx));
            s.settle();
            s.with(|e, _| e.shape_edit.frame_panel.as_ref().expect("the size and place").fields[1].clone())
        };
        let apply = |s: &mut Scenario| {
            s.update(|e, w, cx| e.apply_frame_panel(w, cx));
            s.settle();
        };
        let width = open(&mut s);
        assert_eq!(value(&mut s, &width), "", "two widths");
        apply(&mut s);
        assert_eq!(widths(&mut s), [2_500_000, 2_400_000], "an empty field changes nothing");
        drop(width);
        let width = open(&mut s);
        type_over(&mut s, &width, "4,5", "");
        apply(&mut s);
        assert_eq!(widths(&mut s), [1_620_000, 1_620_000]);
        drop(width);
        let width = open(&mut s);
        assert_eq!(value(&mut s, &width), "4,5");
    });
}

/// The words of `entries` and of their submenus, with their ids.
fn menu_words(entries: &[MenuEntry], out: &mut Vec<(String, String)>) {
    for entry in entries {
        match entry {
            MenuEntry::Item(i) => out.push((i.id.to_owned(), i.label.to_string())),
            MenuEntry::Submenu(s) => {
                out.push((s.id.to_owned(), s.label.to_string()));
                menu_words(&s.items, out);
            }
            _ => {}
        }
    }
}

/// T27: every line of every menu (the bar's, the coloured ones, the toolbar's buttons and lists) of the five screens, in a UI language that writes its numbers
/// another way than the region: no number has the other separator, and the widths and spacings the menus are known for are there.
fn t27_menus() {
    let files = ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/benchmark/earnings-presentation.pptx", "test/editing/pdf-redaction/jp-horizontal.pdf", "test/editing/k0230/visio-authored-picture.vsdx"];
    // Headings' numbers, and the number format of a cell as it is in the file.
    let not_amounts = ["docx.heading-numbers", "_shell.number-headings-1-1-1-1-1-1"].map(|key| i18n::lookup_in(Language::English, key).unwrap().to_string());
    for (language, name, wrong, known) in [
        (Language::English, "pl-PL", '.', ["0,5 pt", "2,25 pt", "1,15", "0,75 pt"]),
        (Language::German, "en-US", ',', ["0.5 pt", "2.25 pt", "1.15", "0.75 pt"]),
    ] {
        let _speaks = Speaks::new(language);
        with_region(region(name), || {
            let mut words = Vec::new();
            for file in files {
                let mut s = Scenario::open(file);
                s.size(1300., 900.);
                if file.ends_with("pptx") {
                    let (page, shape) = s.with(|e, _| e.presentation().slides.iter().enumerate().find_map(|(i, slide)| slide.shapes.iter().position(|sh| matches!(&sh.kind, ShapeKind::Auto(a) if a.text.is_some())).map(|j| (i + 1, j)))).unwrap();
                    s.page(page);
                    s.click_shape(shape);
                }
                let mut here = Vec::new();
                s.with(|e, _| {
                    let bar = e.menu_bar_all();
                    for (_, entries) in &bar.statics.menus {
                        menu_words(entries, &mut here);
                    }
                    for (_, entries) in &bar.contexts {
                        menu_words(entries, &mut here);
                    }
                    menu_words(&bar.draw, &mut here);
                    for item in e.toolbar_items() {
                        match item {
                            ToolItem::Button(b) => menu_words(&b.menu.unwrap_or_default(), &mut here),
                            ToolItem::Select { menu, .. } => menu_words(&menu, &mut here),
                            _ => {}
                        }
                    }
                });
                assert!(here.len() > 20, "{file}: the menus have lines");
                let bad: Vec<_> = here.iter().filter(|(_, label)| label.match_indices(wrong).any(|(i, _)| fraction_at(label, i)) && !not_amounts.contains(label)).collect();
                assert!(bad.is_empty(), "{language:?} in {name}, {file}: {bad:?}");
                words.append(&mut here);
            }
            // The lines with an amount: there are many, and those that are known for one are among them.
            let right = if wrong == '.' { ',' } else { '.' };
            let amounts: Vec<&(String, String)> = words.iter().filter(|(_, label)| fraction(label, right)).collect();
            assert!(amounts.len() > 20, "{language:?} in {name}: {amounts:?}");
            for label in known {
                assert!(amounts.iter().any(|(_, l)| l == label), "{language:?} in {name}: no line {label:?}: {amounts:?}");
            }
        });
    }
}

/// Whether the separator at `i` of `text` is inside a number.
fn fraction_at(text: &str, i: usize) -> bool {
    text[..i].ends_with(|c: char| c.is_ascii_digit()) && text[i + 1..].starts_with(|c: char| c.is_ascii_digit())
}
