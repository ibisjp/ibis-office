// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #406: shared input focus-leave commit contract matrix (T01–T15; T16–T17 in `scripts/lint-shared-parts.py`; T18 existing suites).
//! Design: `tasks/doc/test-design/issue-406-tab-blur-commit.md`.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use gpui_kit::component::input::InputState;
use gpui_kit::component::slider::{SliderEvent, SliderState};
use gpui_kit::component::v_flex;
use gpui_kit::*;

use crate::docx::ext::*;
use crate::docx::scenarios::DocSteps;
use crate::pptx::ext::*;
use crate::shell::chrome::synced_field::{Commit, FieldSpec, SyncedFields};
use crate::shell::chrome::{
    self, FORCED_SIDEBAR, SidebarPanel, SpinnerSpec, number_field, number_stepper, slider, text_field,
};
use crate::shell::dialog::DialogMode;
use crate::shell::editor::BaseEditor;
use crate::shell::scenario::{Scenario, button_probe as probe};
use crate::shell::text_field_registry;
use crate::xlsx::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::shared_number_field_commits_on_every_blur_path", t01_number_field_blur_matrix),
        ("shell::shared_number_field_clamp_invalid_unedited_and_undo", t02_number_field_bounds_invalid_undo),
        ("shell::shared_length_field_tab_commit_fullwidth_and_rounding", t03_length_field_fullwidth_rounding),
        ("shell::shared_synced_fields_commits_on_tab_and_preserves_undo_rule", t04_synced_fields_matrix),
        ("shell::shared_font_size_control_dialog_commits_toolbar_discards_on_outside_press", t05_font_size_dialog_vs_toolbar),
        ("shell::shared_value_slider_commits_on_tab_and_cancels_on_escape", t06_value_slider_matrix),
        ("shell::shared_number_stepper_tab_blur_contract", t07_number_stepper_contract),
        ("shell::shared_input_ime_composition_tab_and_blur_contract", t08_ime_composition_contract),
        ("shell::shared_fields_survive_direct_focus_transfer_before_blur", t09_direct_focus_transfer_layer2),
        ("shell::docx_picture_panel_tab_commits_without_revert", t10_docx_picture_panel_b1_b2),
        ("shell::ink_color_and_pptx_notes_tab_preserve_edits", t11_ink_color_and_pptx_notes_b3_b4),
        ("shell::xlsx_name_box_keeps_enter_only_jump_contract", t12_xlsx_name_box_b5),
        ("shell::issue406_xlsx_page_setup_six_margins_tab_and_shift_tab", t13_xlsx_six_margins_tab_and_shift_tab),
        ("shell::issue406_xlsx_margin_tab_undo_count_and_validation_error", t14_xlsx_margin_undo_and_validation),
        ("shell::issue406_docx_and_xlsx_margin_tab_behavior_aligned", t15_docx_and_xlsx_margin_aligned),
    ]
}

// ---------------------------------------------------------------------------
// Shared harness for standalone widget panels mounted via FORCED_SIDEBAR.

type BoundsMap = Rc<RefCell<BTreeMap<String, Bounds<Pixels>>>>;

#[derive(Default)]
struct Harness {
    bounds: BoundsMap,
    val_a: f32,
    val_b: f32,
    calls_a: usize,
    calls_b: usize,
    int_a: i32,
    int_b: i32,
    synced: Option<SyncedFields>,
    synced_inputs: Vec<Entity<InputState>>,
    synced_subs: Vec<Subscription>,
    slider_state: Option<Entity<SliderState>>,
    slider_subs: Vec<Subscription>,
    aux_input: Option<Entity<InputState>>,
    single_field_only: bool,
    number_min: f32,
    number_max: f32,
}

thread_local! {
    static HARNESS: RefCell<Harness> = RefCell::new(Harness::default());
}

struct Reset;
impl Drop for Reset {
    fn drop(&mut self) {
        FORCED_SIDEBAR.with(|slot| slot.set(None));
        HARNESS.with(|h| *h.borrow_mut() = Harness::default());
    }
}

fn recorded(key: &str, child: impl IntoElement) -> AnyElement {
    let map = HARNESS.with(|h| h.borrow().bounds.clone());
    let key = key.to_string();
    div()
        .relative()
        .w_full()
        .child(child)
        .child(
            canvas(
                |_, _, _| (),
                move |b, _, _, _| {
                    map.borrow_mut().insert(key.clone(), b);
                },
            )
            .absolute()
            .inset_0(),
        )
        .into_any_element()
}

fn rec(key: &str) -> Bounds<Pixels> {
    HARNESS.with(|h| {
        h.borrow()
            .bounds
            .borrow()
            .get(key)
            .copied()
            .unwrap_or_else(|| panic!("missing recorded bounds for {key}"))
    })
}

fn centre(b: Bounds<Pixels>) -> (f32, f32) {
    (f32::from(b.origin.x + b.size.width / 2.0), f32::from(b.origin.y + b.size.height / 2.0))
}

fn mount_panel(
    s: &mut Scenario,
    panel: fn(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>) -> Option<SidebarPanel>,
    key: &'static str,
) {
    FORCED_SIDEBAR.with(|slot| slot.set(Some((panel, key, DialogMode::Modal))));
    s.update(|e, _, cx| {
        e.sidebar_open = true;
        cx.notify();
    });
    s.settle();
    s.settle();
}

fn focus_and_replace(s: &mut Scenario, input: &Entity<InputState>, text: &str) {
    let input = input.clone();
    s.update(|_, w, cx| {
        input.update(cx, |i, cx| {
            i.focus(w, cx);
            i.select_all(w, cx);
        });
    });
    s.settle();
    if text.is_empty() {
        s.key("backspace");
    } else {
        s.type_text(text);
    }
    s.settle();
}

fn focus_nf(s: &mut Scenario, id: &str) -> Entity<InputState> {
    let input = chrome::number_field::input_of(id).unwrap_or_else(|| panic!("NumberField {id} not mounted"));
    s.update(|_, w, cx| {
        input.update(cx, |i, cx| {
            i.focus(w, cx);
            i.select_all(w, cx);
        });
    });
    s.settle();
    input
}

fn replace_nf(s: &mut Scenario, id: &str, text: &str) {
    let input = focus_nf(s, id);
    if text.is_empty() {
        s.key("backspace");
    } else {
        s.type_text(text);
    }
    s.settle();
    let _ = input;
}

fn nf_text(s: &mut Scenario, id: &str) -> String {
    let input = chrome::number_field::input_of(id).unwrap_or_else(|| panic!("NumberField {id} not mounted"));
    s.with(|_, cx| input.read(cx).value().to_string())
}

// ---------------------------------------------------------------------------
// T01: NumberField blur matrix (6 paths + rapid round-trip + single-field wrap)

fn number_fields_panel(_: &mut BaseEditor, _: &mut Window, cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
    let (val_a, val_b, min, max, single) = HARNESS.with(|h| {
        let h = h.borrow();
        (h.val_a, h.val_b, h.number_min, h.number_max, h.single_field_only)
    });
    let spec = SpinnerSpec::new(1.0, 6).range(min, max);
    let field_a = number_field("t01-nf-a", val_a, spec, cx, |_, v, _, cx| {
        HARNESS.with(|h| {
            let mut h = h.borrow_mut();
            h.val_a = v;
            h.calls_a += 1;
        });
        cx.notify();
    });
    let mut body = v_flex()
        .gap_3()
        .p(px(12.))
        .child(recorded("outside-spot", div().h(px(28.)).w_full().child("Outside label")))
        .child(recorded("box-a", field_a));
    if !single {
        let field_b = number_field("t01-nf-b", val_b, spec, cx, |_, v, _, cx| {
            HARNESS.with(|h| {
                let mut h = h.borrow_mut();
                h.val_b = v;
                h.calls_b += 1;
            });
            cx.notify();
        });
        body = body.child(recorded("box-b", field_b));
    }
    Some(SidebarPanel { title: "T01 NumberField".into(), body: body.into_any_element() })
}

fn t01_number_field_blur_matrix() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let _reset = Reset;
    s.size(1100., 800.);
    s.simulate_window_active(true);
    HARNESS.with(|h| {
        let mut h = h.borrow_mut();
        h.val_a = 10.0;
        h.val_b = 20.0;
        h.number_min = 0.0;
        h.number_max = 200.0;
    });
    mount_panel(&mut s, number_fields_panel, "t01_nf_matrix");

    let id_a = chrome::number_field::input_of("t01-nf-a").unwrap().entity_id();
    let id_b = chrome::number_field::input_of("t01-nf-b").unwrap().entity_id();

    // 1. Enter
    replace_nf(&mut s, "t01-nf-a", "11");
    s.key("enter");
    s.settle();
    HARNESS.with(|h| {
        assert_eq!(h.borrow().val_a, 11.0, "T01 Enter commits val_a");
        assert_eq!(h.borrow().calls_a, 1, "T01 Enter invokes callback exactly once");
    });
    assert_eq!(nf_text(&mut s, "t01-nf-a"), "11");

    // 2. Tab
    replace_nf(&mut s, "t01-nf-a", "12");
    s.key("tab");
    s.settle();
    assert_eq!(s.update(|_, w, cx| text_field_registry::focused_field(w, cx)), Some(id_b), "T01 Tab moves focus to field B");
    HARNESS.with(|h| {
        assert_eq!(h.borrow().val_a, 12.0, "T01 Tab commits val_a without revert");
        assert_eq!(h.borrow().calls_a, 2, "T01 Tab invokes callback exactly once");
    });
    assert_eq!(nf_text(&mut s, "t01-nf-a"), "12");

    // 3. Shift+Tab (from field B back to field A)
    replace_nf(&mut s, "t01-nf-b", "23");
    s.key("shift-tab");
    s.settle();
    assert_eq!(s.update(|_, w, cx| text_field_registry::focused_field(w, cx)), Some(id_a), "T01 Shift+Tab moves focus to field A");
    HARNESS.with(|h| {
        assert_eq!(h.borrow().val_b, 23.0, "T01 Shift+Tab commits val_b");
        assert_eq!(h.borrow().calls_b, 1, "T01 Shift+Tab invokes callback exactly once");
    });
    assert_eq!(nf_text(&mut s, "t01-nf-b"), "23");

    // 4. Outside click
    replace_nf(&mut s, "t01-nf-a", "14");
    s.click(centre(rec("outside-spot")));
    s.settle();
    assert!(s.update(|_, w, cx| text_field_registry::focused_field(w, cx)).is_none(), "T01 outside click blurs field A");
    HARNESS.with(|h| {
        assert_eq!(h.borrow().val_a, 14.0, "T01 outside click commits val_a");
        assert_eq!(h.borrow().calls_a, 3, "T01 outside click invokes callback exactly once");
    });
    assert_eq!(nf_text(&mut s, "t01-nf-a"), "14");

    // 5. Click other field (B)
    replace_nf(&mut s, "t01-nf-a", "15");
    let b_pt = {
        let b = chrome::number_field::input_of("t01-nf-b").unwrap();
        s.with(|_, cx| centre(b.read(cx).input_bounds()))
    };
    s.click(b_pt);
    s.settle();
    assert_eq!(s.update(|_, w, cx| text_field_registry::focused_field(w, cx)), Some(id_b), "T01 clicking B moves focus to B");
    HARNESS.with(|h| {
        assert_eq!(h.borrow().val_a, 15.0, "T01 clicking B commits val_a");
        assert_eq!(h.borrow().calls_a, 4, "T01 clicking B invokes callback exactly once");
    });
    assert_eq!(nf_text(&mut s, "t01-nf-a"), "15");

    // 6. Programmatic window.focus_next(cx)
    replace_nf(&mut s, "t01-nf-a", "16");
    s.update(|_, w, cx| w.focus_next(cx));
    s.settle();
    s.settle();
    HARNESS.with(|h| {
        assert_eq!(h.borrow().val_a, 16.0, "T01 window.focus_next commits val_a");
        assert_eq!(h.borrow().calls_a, 5, "T01 window.focus_next invokes callback exactly once");
    });
    assert_eq!(nf_text(&mut s, "t01-nf-a"), "16");

    // Edge case §4: rapid A -> Tab -> B -> Shift+Tab -> A re-edit -> Tab
    replace_nf(&mut s, "t01-nf-a", "17");
    s.key("tab");
    s.type_text("28");
    s.key("shift-tab");
    s.type_text("19");
    s.key("tab");
    s.settle();
    HARNESS.with(|h| {
        assert_eq!(h.borrow().val_a, 19.0, "T01 rapid round-trip commits final A");
        assert_eq!(h.borrow().val_b, 28.0, "T01 rapid round-trip commits B");
        assert_eq!(h.borrow().calls_a, 7, "T01 rapid round-trip: exactly +2 calls for A (17, 19)");
        assert_eq!(h.borrow().calls_b, 2, "T01 rapid round-trip: exactly +1 call for B (28)");
    });

    // Edge case §4: single-field wrap (`before == after`) does not clear or double-commit;
    // leaving to a non-input control (the modal's × close button) commits once.
    HARNESS.with(|h| {
        let mut h = h.borrow_mut();
        h.single_field_only = true;
        h.val_a = 30.0;
        h.calls_a = 0;
    });
    s.update(|_, _, cx| cx.notify());
    s.settle();
    replace_nf(&mut s, "t01-nf-a", "42");
    let committed_same = s.update(|_, w, cx| text_field_registry::commit_if_focus_left(Some(id_a), w, cx));
    assert!(!committed_same, "T01 before == after does not commit");
    assert_eq!(nf_text(&mut s, "t01-nf-a"), "42", "T01 before == after keeps typed draft without resetting");
    HARNESS.with(|h| assert_eq!(h.borrow().calls_a, 0, "T01 before == after emits 0 commits"));
    s.key("tab");
    s.settle();
    assert_eq!(nf_text(&mut s, "t01-nf-a"), "42", "T01 Tab to non-input control keeps 42");
    HARNESS.with(|h| {
        assert_eq!(h.borrow().val_a, 42.0, "T01 Tab to non-input control commits 42");
        assert_eq!(h.borrow().calls_a, 1, "T01 Tab to non-input control commits once");
    });
}

// ---------------------------------------------------------------------------
// T02: NumberField clamp, invalid revert, unedited 0-calls, external undo while focused

fn t02_number_field_bounds_invalid_undo() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let _reset = Reset;
    s.size(1100., 800.);
    s.simulate_window_active(true);
    HARNESS.with(|h| {
        let mut h = h.borrow_mut();
        h.val_a = 25.0;
        h.val_b = 10.0;
        h.number_min = 1.0;
        h.number_max = 100.0;
    });
    mount_panel(&mut s, number_fields_panel, "t02_nf_bounds");

    // (1) Out-of-range -> Tab clamps + formats display
    replace_nf(&mut s, "t01-nf-a", "500");
    s.key("tab");
    s.settle();
    HARNESS.with(|h| {
        assert_eq!(h.borrow().val_a, 100.0, "T02 max clamp");
        assert_eq!(h.borrow().calls_a, 1, "T02 max clamp 1 callback");
    });
    assert_eq!(nf_text(&mut s, "t01-nf-a"), "100");

    replace_nf(&mut s, "t01-nf-a", "-5");
    s.key("tab");
    s.settle();
    HARNESS.with(|h| {
        assert_eq!(h.borrow().val_a, 1.0, "T02 min clamp");
        assert_eq!(h.borrow().calls_a, 2, "T02 min clamp 1 callback");
    });
    assert_eq!(nf_text(&mut s, "t01-nf-a"), "1");

    // (2) Invalid "abc" and empty "" -> Tab keeps doc value and reverts display (0 callbacks)
    replace_nf(&mut s, "t01-nf-a", "abc");
    s.key("tab");
    s.settle();
    HARNESS.with(|h| {
        assert_eq!(h.borrow().val_a, 1.0, "T02 invalid abc keeps doc value");
        assert_eq!(h.borrow().calls_a, 2, "T02 invalid abc emits 0 callbacks");
    });
    assert_eq!(nf_text(&mut s, "t01-nf-a"), "1", "T02 invalid abc reverts display");

    replace_nf(&mut s, "t01-nf-a", "");
    s.key("tab");
    s.settle();
    HARNESS.with(|h| {
        assert_eq!(h.borrow().val_a, 1.0, "T02 empty keeps doc value");
        assert_eq!(h.borrow().calls_a, 2, "T02 empty emits 0 callbacks");
    });
    assert_eq!(nf_text(&mut s, "t01-nf-a"), "1", "T02 empty reverts display");

    // (3) Unedited Tab -> 0 callbacks
    focus_nf(&mut s, "t01-nf-a");
    s.key("tab");
    s.settle();
    HARNESS.with(|h| assert_eq!(h.borrow().calls_a, 2, "T02 unedited Tab emits 0 callbacks"));

    // (4) External Undo/Redo value change while focused updates field display
    replace_nf(&mut s, "t01-nf-a", "77");
    HARNESS.with(|h| h.borrow_mut().val_a = 42.0);
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert_eq!(nf_text(&mut s, "t01-nf-a"), "42", "T02 external doc change while focused overrides draft");
}

// ---------------------------------------------------------------------------
// T03: LengthField Tab/Shift+Tab, full-width digits, 0.7 in display rounding preservation

fn t03_length_field_fullwidth_rounding() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1500., 1300.);
    s.menu("file.page-setup");
    s.settle();
    s.settle();

    let margins = |s: &mut Scenario| s.with(|e, _| e.current_print().unwrap().margins);
    let undo_len = |s: &mut Scenario| s.with(|e, _| e.document.undo_len());

    // (1) Half-width "2.5" + Tab -> 900_000 EMU; full-width " ３．５ " + Shift+Tab -> 1_260_000 EMU
    replace_nf(&mut s, "page-setup-margin-top", "2.5");
    s.key("tab");
    s.settle();
    assert_eq!(margins(&mut s)[2], 900_000, "T03 half-width 2.5 cm + Tab commits 900_000 EMU");
    assert_eq!(nf_text(&mut s, "page-setup-margin-top"), "2.5");

    replace_nf(&mut s, "page-setup-margin-bottom", " ３．５ ");
    s.key("shift-tab");
    s.settle();
    assert_eq!(margins(&mut s)[3], 1_260_000, "T03 full-width ３．５ + Shift+Tab commits 1_260_000 EMU");
    assert_eq!(nf_text(&mut s, "page-setup-margin-bottom"), "3.5", "T03 full-width normalized to half-width display");

    // (2) Set top margin to 0.7 in = 640_080 EMU (shows as "1.78" cm), re-open dialog, pass with unedited Tab -> unchanged & 0 Undo
    s.update(|e, _, cx| {
        let mut m = e.current_print().unwrap().margins;
        m[2] = 640_080;
        e.set_print(move |p| p.margins = m, None, cx);
        e.open_page_setup(cx);
    });
    s.settle();
    s.settle();
    assert_eq!(nf_text(&mut s, "page-setup-margin-top"), "1.78", "T03 0.7 in displays as 1.78 cm");
    let u0 = undo_len(&mut s);
    focus_nf(&mut s, "page-setup-margin-top");
    s.key("tab");
    s.settle();
    assert_eq!(margins(&mut s)[2], 640_080, "T03 unedited Tab preserves exact 0.7 in (640_080 EMU)");
    assert_eq!(undo_len(&mut s), u0, "T03 unedited Tab adds 0 undo steps");

    // (3) Clear and re-type "1.78" + Tab -> still matches rounded display, so exact EMU preserved & 0 Undo
    replace_nf(&mut s, "page-setup-margin-top", "1.78");
    s.key("tab");
    s.settle();
    assert_eq!(margins(&mut s)[2], 640_080, "T03 retyping rounded display 1.78 preserves exact 640_080 EMU");
    assert_eq!(undo_len(&mut s), u0, "T03 retyping rounded display adds 0 undo steps");
}

// ---------------------------------------------------------------------------
// T04: SyncedFields (Commit::Enter & Commit::Typing + Undo/Redo while focused + unedited Tab)

fn synced_read_a(_: &BaseEditor) -> i32 {
    HARNESS.with(|h| h.borrow().int_a)
}
fn synced_write_a(_: &mut BaseEditor, v: i32, cx: &mut Context<BaseEditor>) {
    HARNESS.with(|h| {
        let mut h = h.borrow_mut();
        h.int_a = v;
        h.calls_a += 1;
    });
    cx.notify();
}
fn synced_read_b(_: &BaseEditor) -> i32 {
    HARNESS.with(|h| h.borrow().int_b)
}
fn synced_write_b(_: &mut BaseEditor, v: i32, cx: &mut Context<BaseEditor>) {
    HARNESS.with(|h| {
        let mut h = h.borrow_mut();
        h.int_b = v;
        h.calls_b += 1;
    });
    cx.notify();
}
fn show_i32(v: &i32) -> String {
    v.to_string()
}
fn parse_i32(s: &str) -> Option<i32> {
    chrome::half_width_number(s).trim().parse::<i32>().ok()
}

fn synced_fields_panel(e: &mut BaseEditor, w: &mut Window, cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
    let needs_init = HARNESS.with(|h| h.borrow().synced.is_none());
    if needs_init {
        let sf = SyncedFields::new();
        let mut subs = Vec::new();
        let a = sf.add(
            FieldSpec { id: "t04-enter", placeholder: "", commit: Commit::Enter, read: synced_read_a, show: show_i32, parse: parse_i32, write: synced_write_a },
            e,
            &mut subs,
            w,
            cx,
        );
        let b = sf.add(
            FieldSpec { id: "t04-typing", placeholder: "", commit: Commit::Typing, read: synced_read_b, show: show_i32, parse: parse_i32, write: synced_write_b },
            e,
            &mut subs,
            w,
            cx,
        );
        HARNESS.with(|h| {
            let mut h = h.borrow_mut();
            h.synced = Some(sf);
            h.synced_inputs = vec![a, b];
            h.synced_subs = subs;
        });
    }
    let (sf, inputs) = HARNESS.with(|h| {
        let h = h.borrow();
        (h.synced.clone().unwrap(), h.synced_inputs.clone())
    });
    sf.sync(e, w, cx);
    let body = v_flex()
        .gap_3()
        .p(px(12.))
        .child(recorded("outside-spot", div().h(px(28.)).w_full().child("Outside")))
        .child(recorded("sf-a", text_field(&inputs[0])))
        .child(recorded("sf-b", text_field(&inputs[1])));
    Some(SidebarPanel { title: "T04 SyncedFields".into(), body: body.into_any_element() })
}

fn t04_synced_fields_matrix() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let _reset = Reset;
    s.size(1100., 800.);
    s.simulate_window_active(true);
    HARNESS.with(|h| {
        let mut h = h.borrow_mut();
        h.int_a = 10;
        h.int_b = 20;
    });
    mount_panel(&mut s, synced_fields_panel, "t04_synced");

    let (a, b) = HARNESS.with(|h| (h.borrow().synced_inputs[0].clone(), h.borrow().synced_inputs[1].clone()));

    // (1) Commit::Enter: Tab, Shift+Tab, outside click, click other field
    focus_and_replace(&mut s, &a, "42");
    s.key("tab");
    s.settle();
    HARNESS.with(|h| {
        assert_eq!(h.borrow().int_a, 42, "T04 Commit::Enter + Tab commits");
        assert_eq!(h.borrow().calls_a, 1, "T04 Commit::Enter + Tab: 1 write");
    });
    assert_eq!(s.with(|_, cx| a.read(cx).value().to_string()), "42");

    focus_and_replace(&mut s, &a, "55");
    s.key("shift-tab");
    s.settle();
    HARNESS.with(|h| {
        assert_eq!(h.borrow().int_a, 55, "T04 Commit::Enter + Shift+Tab commits");
        assert_eq!(h.borrow().calls_a, 2, "T04 Commit::Enter + Shift+Tab: 1 write");
    });

    focus_and_replace(&mut s, &a, "66");
    s.click(centre(rec("outside-spot")));
    s.settle();
    HARNESS.with(|h| {
        assert_eq!(h.borrow().int_a, 66, "T04 Commit::Enter + outside click commits");
        assert_eq!(h.borrow().calls_a, 3, "T04 Commit::Enter + outside click: 1 write");
    });

    focus_and_replace(&mut s, &a, "77");
    let b_pt = s.with(|_, cx| centre(b.read(cx).input_bounds()));
    s.click(b_pt);
    s.settle();
    HARNESS.with(|h| {
        assert_eq!(h.borrow().int_a, 77, "T04 Commit::Enter + click other field commits");
        assert_eq!(h.borrow().calls_a, 4, "T04 Commit::Enter + click other field: 1 write");
    });

    // (2) Commit::Typing: invalid draft "abc" + Tab reverts safely to previous valid value
    focus_and_replace(&mut s, &b, "abc");
    s.key("tab");
    s.settle();
    HARNESS.with(|h| assert_eq!(h.borrow().int_b, 20, "T04 Commit::Typing invalid draft keeps doc value"));
    assert_eq!(s.with(|_, cx| b.read(cx).value().to_string()), "20", "T04 Commit::Typing invalid draft reverts on Tab");

    // (3) External Undo/Redo while focused updates field to document value
    focus_and_replace(&mut s, &a, "999");
    HARNESS.with(|h| h.borrow_mut().int_a = 123);
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert_eq!(s.with(|_, cx| a.read(cx).value().to_string()), "123", "T04 external doc change while focused wins over draft");

    // (4) Unedited Tab adds 0 writes on both fields
    let (ca0, cb0) = HARNESS.with(|h| (h.borrow().calls_a, h.borrow().calls_b));
    s.update(|_, w, cx| a.update(cx, |i, cx| i.focus(w, cx)));
    s.settle();
    s.key("tab");
    s.settle();
    s.key("tab");
    s.settle();
    HARNESS.with(|h| {
        assert_eq!(h.borrow().calls_a, ca0, "T04 unedited Tab on A adds 0 writes");
        assert_eq!(h.borrow().calls_b, cb0, "T04 unedited Tab on B adds 0 writes");
    });
}

// ---------------------------------------------------------------------------
// T05: FontSizeControl (in_dialog: true commits on blur vs TOOLBAR_FONT_SIZE discards on blur)

fn t05_font_size_dialog_vs_toolbar() {
    let _probe = probe::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1300., 900.);
    s.simulate_window_active(true);
    let para = s.paragraph(0).0;
    s.click_text(ibis_doc_model::FlowPos::new(para, 1));
    s.key("shift-right");
    s.settle();

    // Part 1: Ruby dialog (`in_dialog: true`)
    s.update(|e, w, cx| e.open_ruby(w, cx));
    s.settle();
    s.settle();
    let ruby_size_input = s.with(|e, _| e.doc_state().unwrap().ruby.as_ref().unwrap().size.input.clone());
    let ruby_size_pt = |s: &mut Scenario| s.with(|e, _| e.doc_state().unwrap().ruby.as_ref().unwrap().size_pt);

    // Tab commits
    focus_and_replace(&mut s, &ruby_size_input, "8");
    s.key("tab");
    s.settle();
    assert_eq!(ruby_size_pt(&mut s), 8.0, "T05 Ruby FontSizeControl Tab commits 8 pt");
    assert_eq!(s.with(|_, cx| ruby_size_input.read(cx).value().to_string()), "8");

    // Shift+Tab commits
    focus_and_replace(&mut s, &ruby_size_input, "9");
    s.key("shift-tab");
    s.settle();
    assert_eq!(ruby_size_pt(&mut s), 9.0, "T05 Ruby FontSizeControl Shift+Tab commits 9 pt");
    assert_eq!(s.with(|_, cx| ruby_size_input.read(cx).value().to_string()), "9");

    // Outside click commits (click neutral area inside the modal dialog)
    focus_and_replace(&mut s, &ruby_size_input, "10");
    let dialog_click = s.with(|e, _| {
        let b = e.dialog.bounds.expect("ruby dialog bounds");
        (f32::from(b.origin.x + px(16.)), f32::from(b.origin.y + px(16.)))
    });
    s.click(dialog_click);
    s.settle();
    assert_eq!(ruby_size_pt(&mut s), 10.0, "T05 Ruby FontSizeControl outside click commits 10 pt");
    assert_eq!(s.with(|_, cx| ruby_size_input.read(cx).value().to_string()), "10");

    // Invalid "xyz" + Tab keeps 10 pt and reverts display
    focus_and_replace(&mut s, &ruby_size_input, "xyz");
    s.key("tab");
    s.settle();
    assert_eq!(ruby_size_pt(&mut s), 10.0, "T05 Ruby FontSizeControl invalid xyz keeps 10 pt");
    assert_eq!(s.with(|_, cx| ruby_size_input.read(cx).value().to_string()), "10", "T05 Ruby invalid xyz reverts display");

    // Enter commits (in a modal dialog Enter commits the field and may also trigger OK)
    let ruby_text_input = s.with(|e, _| e.doc_state().unwrap().ruby.as_ref().unwrap().text.clone());
    focus_and_replace(&mut s, &ruby_text_input, "ruby");
    focus_and_replace(&mut s, &ruby_size_input, "11");
    s.key("enter");
    s.settle();
    let still_open = s.with(|e, _| e.doc_state().unwrap().ruby.as_ref().map(|r| r.size_pt));
    if let Some(pt) = still_open {
        assert_eq!(pt, 11.0, "T05 Ruby FontSizeControl Enter commits 11 pt");
        s.update(|e, w, cx| e.close_dialog(w, cx));
        s.settle();
    } else {
        let applied_pt = s.with(|e, _| {
            e.flow().and_then(|f| {
                f.body.iter().find_map(|b| match b {
                    ibis_doc_model::Block::Paragraph(p) if p.id == para => p.runs.iter().find_map(|r| match &r.kind {
                        ibis_doc_model::FlowRunKind::Ruby { size, .. } => Some(*size),
                        _ => None,
                    }),
                    _ => None,
                })
            })
        });
        assert_eq!(applied_pt, Some(1100), "T05 Ruby FontSizeControl Enter committed 11 pt before OK applied");
    }

    // Part 2: TOOLBAR_FONT_SIZE (`in_dialog: false`)
    s.click_text(ibis_doc_model::FlowPos::new(para, 1));
    s.key("shift-right");
    s.settle();
    let tb_input = s.with(|e, _| e.font_size_edit.input.clone());
    // Enter commits
    focus_and_replace(&mut s, &tb_input, "18");
    s.key("enter");
    s.settle();
    s.settle();
    assert_eq!(s.with(|_, cx| tb_input.read(cx).value().to_string()), "18", "T05 toolbar Enter commits 18 pt");

    // Tab and Shift+Tab commit as Enter does (tasks/doc/reports/2026-10-28-common-ui.md: "Enter・Tabで確定"; the first form of this test had taken the loss of it in #406 for the rule).
    for (typed, key) in [("24", "tab"), ("26", "shift-tab"), ("18", "tab")] {
        focus_and_replace(&mut s, &tb_input, typed);
        let steps = s.with(|e, _| e.document.undo_len());
        s.key(key);
        s.settle();
        s.settle();
        assert_eq!(s.with(|_, cx| tb_input.read(cx).value().to_string()), typed, "T05 toolbar {key} commits {typed}");
        assert_eq!(s.with(|e, _| e.document.undo_len()), steps + 1, "T05 toolbar {key} commits {typed} once");
    }

    // While the input method composes, Tab is the input method's: nothing is committed.
    let steps = s.with(|e, _| e.document.undo_len());
    s.update(|_, w, cx| {
        tb_input.update(cx, |i, cx| {
            i.focus(w, cx);
            i.set_value(String::new(), w, cx);
            i.replace_and_mark_text_in_range(None, "３", Some(0..0), w, cx);
        });
    });
    s.settle();
    s.key("tab");
    s.settle();
    assert_eq!(s.with(|e, _| e.document.undo_len()), steps, "T05 toolbar: Tab while composing commits nothing");
    s.update(|_, w, cx| tb_input.update(cx, |i, cx| i.unmark_text(w, cx)));

    // Outside click (back after the 18 pt character in the document) discards typed text and reverts to 18
    focus_and_replace(&mut s, &tb_input, "30");
    s.click_text(ibis_doc_model::FlowPos::new(para, 2));
    s.settle();
    s.settle();
    assert_eq!(s.with(|_, cx| tb_input.read(cx).value().to_string()), "18", "T05 toolbar outside click discards 30 and reverts to 18");
    drop((ruby_size_input, ruby_text_input, tb_input));
    drop(s);

    // The same field on the other two screens.
    for file in ["test/editing/ibis-src.xlsx", "test/editing/pptx-plan.pptx"] {
        let mut s = Scenario::open(file);
        s.size(1300., 900.);
        s.simulate_window_active(true);
        if file.ends_with(".pptx") {
            s.page(3);
            s.click_shape(1);
        }
        s.settle();
        let input = s.with(|e, _| e.font_size_edit.input.clone());
        for (typed, key) in [("24", "tab"), ("26", "shift-tab")] {
            focus_and_replace(&mut s, &input, typed);
            let steps = s.with(|e, _| e.document.undo_len());
            s.key(key);
            s.settle();
            s.settle();
            assert_eq!(s.with(|_, cx| input.read(cx).value().to_string()), typed, "T05 {file}: {key} commits {typed}");
            assert_eq!(s.with(|e, _| e.document.undo_len()), steps + 1, "T05 {file}: {key} commits {typed} once");
        }
    }
}

// ---------------------------------------------------------------------------
// T06: ValueSlider numeric edit field matrix

fn value_slider_panel(_: &mut BaseEditor, w: &mut Window, cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
    let (state, aux) = HARNESS.with(|h| {
        let mut h = h.borrow_mut();
        if h.slider_state.is_none() {
            let st = cx.new(|_| SliderState::new().min(0.0).max(100.0).step(5.0).default_value(20.0));
            let sub = cx.subscribe(&st, |_, _, event: &SliderEvent, cx| {
                let SliderEvent::Change(val) = event else { return };
                HARNESS.with(|h| {
                    let mut h = h.borrow_mut();
                    h.val_a = val.end();
                    h.calls_a += 1;
                });
                cx.notify();
            });
            h.slider_state = Some(st);
            h.slider_subs = vec![sub];
            h.aux_input = Some(cx.new(|cx| InputState::new(w, cx)));
        }
        (h.slider_state.clone().unwrap(), h.aux_input.clone().unwrap())
    });
    let body = v_flex()
        .gap_3()
        .p(px(12.))
        .child(recorded("outside-spot", div().h(px(28.)).w_full().child("Outside")))
        .child(slider("t06-slider", &state).value(cx).unit("%"))
        .child(recorded("aux-field", text_field(&aux)));
    Some(SidebarPanel { title: "T06 ValueSlider".into(), body: body.into_any_element() })
}

fn t06_value_slider_matrix() {
    let _probe = probe::Probe::new();
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let _reset = Reset;
    s.size(1100., 800.);
    mount_panel(&mut s, value_slider_panel, "t06_slider");

    let aux = HARNESS.with(|h| h.borrow().aux_input.clone().unwrap());
    let slider_val = |s: &mut Scenario| {
        let st = HARNESS.with(|h| h.borrow().slider_state.clone().unwrap());
        s.with(|_, cx| st.read(cx).value().end())
    };
    let open_slider_edit = |s: &mut Scenario| {
        let b = probe::bounds("t06-slider-value").expect("t06-slider-value probe");
        s.click(centre(b));
        s.settle();
    };

    // Enter
    open_slider_edit(&mut s);
    s.type_text("35");
    s.key("enter");
    s.settle();
    assert_eq!(slider_val(&mut s), 35.0, "T06 Enter sets 35");
    HARNESS.with(|h| assert_eq!(h.borrow().calls_a, 1, "T06 Enter: 1 Change"));

    // Tab
    open_slider_edit(&mut s);
    s.type_text("40");
    s.key("tab");
    s.settle();
    assert_eq!(slider_val(&mut s), 40.0, "T06 Tab sets 40");
    HARNESS.with(|h| assert_eq!(h.borrow().calls_a, 2, "T06 Tab: 1 Change"));

    // Shift+Tab
    open_slider_edit(&mut s);
    s.type_text("45");
    s.key("shift-tab");
    s.settle();
    assert_eq!(slider_val(&mut s), 45.0, "T06 Shift+Tab sets 45");
    HARNESS.with(|h| assert_eq!(h.borrow().calls_a, 3, "T06 Shift+Tab: 1 Change"));

    // Outside click
    open_slider_edit(&mut s);
    s.type_text("50");
    s.click(centre(rec("outside-spot")));
    s.settle();
    assert_eq!(slider_val(&mut s), 50.0, "T06 outside click sets 50");
    HARNESS.with(|h| assert_eq!(h.borrow().calls_a, 4, "T06 outside click: 1 Change"));

    // Click other field
    open_slider_edit(&mut s);
    s.type_text("55");
    let aux_pt = s.with(|_, cx| centre(aux.read(cx).input_bounds()));
    s.click(aux_pt);
    s.settle();
    assert_eq!(slider_val(&mut s), 55.0, "T06 click other field sets 55");
    HARNESS.with(|h| assert_eq!(h.borrow().calls_a, 5, "T06 click other field: 1 Change"));

    // Escape cancels
    open_slider_edit(&mut s);
    s.type_text("80");
    s.key("escape");
    s.settle();
    assert_eq!(slider_val(&mut s), 55.0, "T06 Escape cancels edit");
    HARNESS.with(|h| assert_eq!(h.borrow().calls_a, 5, "T06 Escape: 0 Change"));

    // Unedited Tab -> 0 Change
    open_slider_edit(&mut s);
    s.key("tab");
    s.settle();
    assert_eq!(slider_val(&mut s), 55.0, "T06 unedited Tab keeps 55");
    HARNESS.with(|h| assert_eq!(h.borrow().calls_a, 5, "T06 unedited Tab: 0 Change"));

    // Out-of-range + step rounding on Tab
    open_slider_edit(&mut s);
    s.type_text("123");
    s.key("tab");
    s.settle();
    assert_eq!(slider_val(&mut s), 100.0, "T06 out-of-range clamped to 100");
    HARNESS.with(|h| assert_eq!(h.borrow().calls_a, 6, "T06 clamp: 1 Change"));

    open_slider_edit(&mut s);
    s.type_text("27");
    s.key("tab");
    s.settle();
    assert_eq!(slider_val(&mut s), 25.0, "T06 27 step-rounded to 25 (step 5)");
    HARNESS.with(|h| assert_eq!(h.borrow().calls_a, 7, "T06 step-round: 1 Change"));
}

// ---------------------------------------------------------------------------
// T07: NumberStepper (non-bound mode)

fn number_stepper_panel(_: &mut BaseEditor, w: &mut Window, cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
    let (val, aux) = HARNESS.with(|h| {
        let mut h = h.borrow_mut();
        if h.aux_input.is_none() {
            h.aux_input = Some(cx.new(|cx| InputState::new(w, cx)));
        }
        (h.val_a, h.aux_input.clone().unwrap())
    });
    let stepper = number_stepper("t07-stepper", val, cx, |_, v, _, cx| {
        HARNESS.with(|h| {
            let mut h = h.borrow_mut();
            h.val_a = v;
            h.calls_a += 1;
        });
        cx.notify();
    })
    .range(0.0, 50.0)
    .step(0.5);
    let body = v_flex()
        .gap_3()
        .p(px(12.))
        .child(recorded("outside-spot", div().h(px(28.)).w_full().child("Outside")))
        .child(recorded("stepper-box", stepper))
        .child(recorded("aux-field", text_field(&aux)));
    Some(SidebarPanel { title: "T07 NumberStepper".into(), body: body.into_any_element() })
}

fn t07_number_stepper_contract() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let _reset = Reset;
    s.size(1100., 800.);
    s.simulate_window_active(true);
    HARNESS.with(|h| h.borrow_mut().val_a = 10.0);
    mount_panel(&mut s, number_stepper_panel, "t07_stepper");

    let stepper_bounds = rec("stepper-box");
    let stepper_input = s
        .update(|_, w, cx| text_field_registry::painted_fields(w, cx))
        .into_iter()
        .find(|f| {
            let b = s.with(|_, cx| f.read(cx).input_bounds());
            stepper_bounds.contains(&b.center())
        })
        .expect("NumberStepper input registered and painted inside stepper-box");

    // Enter
    focus_and_replace(&mut s, &stepper_input, "12.5");
    s.key("enter");
    s.settle();
    HARNESS.with(|h| {
        assert_eq!(h.borrow().val_a, 12.5, "T07 Enter commits 12.5");
        assert_eq!(h.borrow().calls_a, 1, "T07 Enter: 1 callback");
    });

    // Tab (with full-width digits)
    focus_and_replace(&mut s, &stepper_input, "１５．５");
    s.key("tab");
    s.settle();
    HARNESS.with(|h| {
        assert_eq!(h.borrow().val_a, 15.5, "T07 Tab commits 15.5");
        assert_eq!(h.borrow().calls_a, 2, "T07 Tab: 1 callback");
    });
    assert_eq!(s.with(|_, cx| stepper_input.read(cx).value().to_string()), "15.5");

    // Shift+Tab
    focus_and_replace(&mut s, &stepper_input, "20");
    s.key("shift-tab");
    s.settle();
    HARNESS.with(|h| {
        assert_eq!(h.borrow().val_a, 20.0, "T07 Shift+Tab commits 20.0");
        assert_eq!(h.borrow().calls_a, 3, "T07 Shift+Tab: 1 callback");
    });
    assert_eq!(s.with(|_, cx| stepper_input.read(cx).value().to_string()), "20.0");

    // Outside click
    focus_and_replace(&mut s, &stepper_input, "25.5");
    s.click(centre(rec("outside-spot")));
    s.settle();
    HARNESS.with(|h| {
        assert_eq!(h.borrow().val_a, 25.5, "T07 outside click commits 25.5");
        assert_eq!(h.borrow().calls_a, 4, "T07 outside click: 1 callback");
    });

    // Invalid "abc" + Tab reverts display & 0 callbacks
    focus_and_replace(&mut s, &stepper_input, "abc");
    s.key("tab");
    s.settle();
    HARNESS.with(|h| {
        assert_eq!(h.borrow().val_a, 25.5, "T07 invalid abc keeps 25.5");
        assert_eq!(h.borrow().calls_a, 4, "T07 invalid abc: 0 callbacks");
    });
    assert_eq!(s.with(|_, cx| stepper_input.read(cx).value().to_string()), "25.5", "T07 invalid abc reverts display");

    // Unedited Tab -> 0 callbacks
    s.update(|_, w, cx| stepper_input.update(cx, |i, cx| i.focus(w, cx)));
    s.settle();
    s.key("tab");
    s.settle();
    HARNESS.with(|h| assert_eq!(h.borrow().calls_a, 4, "T07 unedited Tab: 0 callbacks"));
}

// ---------------------------------------------------------------------------
// T08: IME composition + Tab (K0169 R5) + post-commit Tab + outside click during composition

fn t08_ime_composition_contract() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let _reset = Reset;
    s.size(1100., 800.);
    s.simulate_window_active(true);
    HARNESS.with(|h| {
        let mut h = h.borrow_mut();
        h.val_a = 10.0;
        h.val_b = 20.0;
        h.number_min = 0.0;
        h.number_max = 200.0;
    });
    mount_panel(&mut s, number_fields_panel, "t08_ime");

    let input_a = chrome::number_field::input_of("t01-nf-a").unwrap();
    let id_a = input_a.entity_id();
    let id_b = chrome::number_field::input_of("t01-nf-b").unwrap().entity_id();

    // (1) Composing: Tab and Shift+Tab must NOT move focus (K0169 R5)
    s.update(|_, w, cx| {
        input_a.update(cx, |i, cx| {
            i.focus(w, cx);
            i.set_value(String::new(), w, cx);
            i.replace_and_mark_text_in_range(None, "２", Some(0..0), w, cx);
        });
    });
    s.settle();
    s.key("tab");
    s.settle();
    assert_eq!(s.update(|_, w, cx| text_field_registry::focused_field(w, cx)), Some(id_a), "T08 composing Tab stays in field A (K0169 R5)");
    s.key("shift-tab");
    s.settle();
    assert_eq!(s.update(|_, w, cx| text_field_registry::focused_field(w, cx)), Some(id_a), "T08 composing Shift+Tab stays in field A");

    // (2) Commit IME composition ("２．５"), then Tab -> commits 2.5 and moves to B
    s.update(|_, w, cx| {
        input_a.update(cx, |i, cx| {
            i.replace_text_in_range(None, "２．５", w, cx);
        });
    });
    s.settle();
    s.key("tab");
    s.settle();
    assert_eq!(s.update(|_, w, cx| text_field_registry::focused_field(w, cx)), Some(id_b), "T08 post-IME Tab moves focus to B");
    HARNESS.with(|h| {
        assert_eq!(h.borrow().val_a, 2.5, "T08 post-IME full-width ２．５ committed as 2.5");
        assert_eq!(h.borrow().calls_a, 1, "T08 post-IME Tab: exactly 1 commit");
    });
    assert_eq!(nf_text(&mut s, "t01-nf-a"), "2.5");

    // (3) Outside click while composing commits IME + commits value ONCE
    s.update(|_, w, cx| {
        input_a.update(cx, |i, cx| {
            i.focus(w, cx);
            i.set_value(String::new(), w, cx);
            i.replace_and_mark_text_in_range(None, "１５", Some(0..0), w, cx);
        });
    });
    s.settle();
    s.click(centre(rec("outside-spot")));
    s.settle();
    HARNESS.with(|h| {
        assert_eq!(h.borrow().val_a, 15.0, "T08 outside click while composing commits IME text １５ as 15");
        assert_eq!(h.borrow().calls_a, 2, "T08 outside click while composing: exactly 1 commit");
    });
    assert_eq!(nf_text(&mut s, "t01-nf-a"), "15");
}

// ---------------------------------------------------------------------------
// T09: Layer 2 defense — direct window.focus_next / focus_handle.focus bypassing advance_tab_focus

fn layer2_panel(e: &mut BaseEditor, w: &mut Window, cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
    let needs_init = HARNESS.with(|h| h.borrow().synced.is_none());
    if needs_init {
        let sf = SyncedFields::new();
        let mut subs = Vec::new();
        let a = sf.add(
            FieldSpec { id: "t09-sf", placeholder: "", commit: Commit::Enter, read: synced_read_a, show: show_i32, parse: parse_i32, write: synced_write_a },
            e,
            &mut subs,
            w,
            cx,
        );
        let aux = cx.new(|cx| InputState::new(w, cx));
        HARNESS.with(|h| {
            let mut h = h.borrow_mut();
            h.synced = Some(sf);
            h.synced_inputs = vec![a];
            h.synced_subs = subs;
            h.aux_input = Some(aux);
        });
    }
    let (val_a, sf, sf_input, aux) = HARNESS.with(|h| {
        let h = h.borrow();
        (h.val_a, h.synced.clone().unwrap(), h.synced_inputs[0].clone(), h.aux_input.clone().unwrap())
    });
    sf.sync(e, w, cx);
    let nf = number_field("t09-nf", val_a, SpinnerSpec::new(1.0, 6).range(0.0, 500.0), cx, |_, v, _, cx| {
        HARNESS.with(|h| {
            let mut h = h.borrow_mut();
            h.val_a = v;
            h.calls_a += 1;
        });
        cx.notify();
    });
    let body = v_flex()
        .gap_3()
        .p(px(12.))
        .child(nf)
        .child(text_field(&sf_input))
        .child(text_field(&aux));
    Some(SidebarPanel { title: "T09 Layer 2".into(), body: body.into_any_element() })
}

fn t09_direct_focus_transfer_layer2() {
    // Part A: NumberField + SyncedFields via raw w.focus_next(cx) and raw other.focus(w, cx)
    {
        let mut s = Scenario::new_document(ibis_formats::Kind::Document);
        let _reset = Reset;
        s.size(1100., 800.);
        s.simulate_window_active(true);
        HARNESS.with(|h| {
            let mut h = h.borrow_mut();
            h.val_a = 10.0;
            h.int_a = 50;
        });
        mount_panel(&mut s, layer2_panel, "t09_layer2");

        let sf_input = HARNESS.with(|h| h.borrow().synced_inputs[0].clone());
        let aux = HARNESS.with(|h| h.borrow().aux_input.clone().unwrap());

        replace_nf(&mut s, "t09-nf", "33");
        s.update(|_, w, cx| w.focus_next(cx));
        s.settle();
        s.settle();
        HARNESS.with(|h| {
            assert_eq!(h.borrow().val_a, 33.0, "T09 NumberField survives direct w.focus_next");
            assert_eq!(h.borrow().calls_a, 1, "T09 NumberField focus_next: 1 commit");
        });
        assert_eq!(nf_text(&mut s, "t09-nf"), "33");

        replace_nf(&mut s, "t09-nf", "44");
        s.update(|_, w, cx| aux.update(cx, |i, cx| i.focus(w, cx)));
        s.settle();
        s.settle();
        HARNESS.with(|h| {
            assert_eq!(h.borrow().val_a, 44.0, "T09 NumberField survives direct other.focus");
            assert_eq!(h.borrow().calls_a, 2, "T09 NumberField other.focus: 1 commit");
        });
        assert_eq!(nf_text(&mut s, "t09-nf"), "44");

        // SyncedFields via direct w.focus_next & other.focus
        let c0 = HARNESS.with(|h| h.borrow().calls_a);
        focus_and_replace(&mut s, &sf_input, "88");
        s.update(|_, w, cx| w.focus_next(cx));
        s.settle();
        s.settle();
        HARNESS.with(|h| {
            assert_eq!(h.borrow().int_a, 88, "T09 SyncedFields survives direct w.focus_next");
            assert_eq!(h.borrow().calls_a, c0 + 1, "T09 SyncedFields focus_next: 1 commit");
        });
        assert_eq!(s.with(|_, cx| sf_input.read(cx).value().to_string()), "88");

        focus_and_replace(&mut s, &sf_input, "99");
        s.update(|_, w, cx| aux.update(cx, |i, cx| i.focus(w, cx)));
        s.settle();
        s.settle();
        HARNESS.with(|h| {
            assert_eq!(h.borrow().int_a, 99, "T09 SyncedFields survives direct other.focus");
            assert_eq!(h.borrow().calls_a, c0 + 2, "T09 SyncedFields other.focus: 1 commit");
        });
        assert_eq!(s.with(|_, cx| sf_input.read(cx).value().to_string()), "99");
    }

    // Part B: FontSizeControl (in_dialog: true) via raw w.focus_next(cx)
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1300., 900.);
        s.simulate_window_active(true);
        let para = s.paragraph(0).0;
        s.click_text(ibis_doc_model::FlowPos::new(para, 1));
        s.key("shift-right");
        s.settle();
        s.update(|e, w, cx| e.open_ruby(w, cx));
        s.settle();
        s.settle();
        let ruby_size = s.with(|e, _| e.doc_state().unwrap().ruby.as_ref().unwrap().size.input.clone());
        focus_and_replace(&mut s, &ruby_size, "13");
        s.update(|_, w, cx| w.focus_next(cx));
        s.settle();
        s.settle();
        assert_eq!(s.with(|e, _| e.doc_state().unwrap().ruby.as_ref().unwrap().size_pt), 13.0, "T09 FontSizeControl(in_dialog) survives direct w.focus_next");
        assert_eq!(s.with(|_, cx| ruby_size.read(cx).value().to_string()), "13");
    }
}

// ---------------------------------------------------------------------------
// T10: B1 & B2 (docx/src/picture_panel.rs) — width, height, crop, multi-select frame width/height

fn t10_docx_picture_panel_b1_b2() {
    use ibis_doc_model::{Color, EmuRect, Fill, FlowCommand, FlowPos, FlowRunKind, Rgb, Shape, ShapeKind};

    // Part 1 (B1): single picture width, height, crop on Tab / Shift+Tab
    {
        let mut s = Scenario::open("test/editing/picture-only-line.docx");
        s.size(1200., 900.);
        let p = s.paragraph(0).0;
        s.update(|e, w, cx| {
            e.set_caret(FlowPos::new(p, 0), false, cx);
            e.open_picture_edit(w, cx);
        });
        s.settle();
        s.settle();
        let width_in = s.with(|e, _| e.picture_pane_input("width").expect("picture width input"));
        let height_in = s.with(|e, _| e.picture_pane_input("height").expect("picture height input"));
        let crop_top_in = s.with(|e, _| e.picture_pane_input("crop-top").expect("picture crop-top input"));

        focus_and_replace(&mut s, &width_in, "120");
        s.key("tab");
        s.settle();
        let w_emu = s.with(|e, _| e.picture_at_caret().expect("picture").2.width);
        assert_eq!(w_emu, 120 * 12_700, "T10 B1 picture width committed on Tab");
        assert_eq!(s.with(|_, cx| width_in.read(cx).value().parse::<f64>().ok()), Some(120.0));

        focus_and_replace(&mut s, &height_in, "90");
        s.key("shift-tab");
        s.settle();
        let h_emu = s.with(|e, _| e.picture_at_caret().expect("picture").2.height);
        assert_eq!(h_emu, 90 * 12_700, "T10 B1 picture height committed on Shift+Tab");

        focus_and_replace(&mut s, &crop_top_in, "10");
        s.key("tab");
        s.settle();
        let crop_top = s.with(|e, _| e.picture_look_at_caret().expect("look").crop.top);
        assert!(crop_top > 0, "T10 B1 picture crop-top committed on Tab (got {crop_top})");
    }

    // Part 2 (B2): multi-select picture + shape frame width/height on Tab / Shift+Tab
    {
        let mut s = Scenario::open("test/editing/docx-menu-states.docx");
        s.size(1200., 900.);
        let p = s.paragraph(7).0;
        s.update(|e, _, cx| {
            let mut shape = Shape::text_box(e.document.ids().new_shape_id(), EmuRect::new(0, 0, 1_000_000, 500_000), "");
            if let ShapeKind::TextBox(body) = shape.kind.clone() {
                shape.kind = ShapeKind::Auto(ibis_doc_model::AutoShape::text_box(Fill::Solid(Color::opaque(Rgb(0xFF0000))), body));
            }
            shape.floating = Some(ibis_doc_model::FloatingAnchor {
                offset_x: 500_000,
                offset_y: 500_000,
                relative_h: "page".into(),
                relative_v: "page".into(),
                wrap: "none".into(),
                allow_overlap: true,
                ..Default::default()
            });
            e.run_flow(vec![FlowCommand::InsertField { at: FlowPos::new(p, 0), kind: FlowRunKind::Shape(Box::new(shape)) }], cx);
        });
        s.settle();
        s.update(move |e, _, cx| {
            let (page, (x, y, w, h), _) = e.floating_text_box_frame_of(FlowPos::new(p, 1)).expect("floating picture");
            assert!(e.begin_shape_drag(page, x + w * 0.5, y + h * 0.5, cx));
            e.end_shape_drag(cx);
            let (page, (x, y, w, h), _) = e.floating_text_box_frame_of(FlowPos::new(p, 0)).expect("rectangle");
            assert!(e.shift_click_shape(page, x + w * 0.5, y + h * 0.5, cx));
        });
        s.settle();
        s.menu("pptx.format-shape");
        s.settle();
        s.update(|e, _, cx| {
            e.shape_pane_picture_tab = false;
            cx.notify();
        });
        s.settle();
        s.settle();

        let fw = s.with(|e, _| e.picture_pane_input("frame-width").expect("frame-width"));
        let fh = s.with(|e, _| e.picture_pane_input("frame-height").expect("frame-height"));
        focus_and_replace(&mut s, &fw, "110");
        s.key("tab");
        s.settle();
        let widths = s.with(|e, _| [0, 1].map(|o| e.object_size_at(FlowPos::new(p, o)).map(|z| z.width)));
        assert_eq!(widths, [Some(110 * 12_700), Some(110 * 12_700)], "T10 B2 frame-width committed to both objects on Tab");

        focus_and_replace(&mut s, &fh, "75");
        s.key("shift-tab");
        s.settle();
        let heights = s.with(|e, _| [0, 1].map(|o| e.object_size_at(FlowPos::new(p, o)).map(|z| z.height)));
        assert_eq!(heights, [Some(75 * 12_700), Some(75 * 12_700)], "T10 B2 frame-height committed to both objects on Shift+Tab");
    }
}

// ---------------------------------------------------------------------------
// T11: B3 (shell/src/ink_panel.rs) & B4 (pptx/src/notes.rs)

fn t11_ink_color_and_pptx_notes_b3_b4() {
    // Part 1 (B3): InkColorField hex input
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 900.);
        s.update(|e, _, cx| e.open_docx_ink_panel(cx));
        s.settle();
        s.settle();

        let color_input = s
            .update(|_, w, cx| text_field_registry::painted_fields(w, cx))
            .into_iter()
            .find(|f| {
                let v = s.with(|_, cx| f.read(cx).value().to_string());
                v.len() == 6 && v.chars().all(|c| c.is_ascii_hexdigit())
            })
            .expect("InkColorField painted");

        focus_and_replace(&mut s, &color_input, "FF3366");
        s.key("tab");
        s.settle();
        assert_eq!(
            s.with(|e, _| e.doc_state().unwrap().docx_ink.as_ref().unwrap().color),
            ibis_doc_model::Rgb(0xFF3366),
            "T11 B3 ink hex color committed on Tab"
        );
        assert_eq!(s.with(|_, cx| color_input.read(cx).value().to_string()), "FF3366");

        focus_and_replace(&mut s, &color_input, "ZZZ");
        s.key("tab");
        s.settle();
        assert_eq!(
            s.with(|e, _| e.doc_state().unwrap().docx_ink.as_ref().unwrap().color),
            ibis_doc_model::Rgb(0xFF3366),
            "T11 B3 invalid ink hex keeps previous color"
        );
        assert_eq!(s.with(|_, cx| color_input.read(cx).value().to_string()), "FF3366", "T11 B3 invalid ink hex reverts display on Tab");
    }

    // Part 2 (B4): PPTX speaker notes TextareaState
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 900.);
        s.settle();
        let notes_in = s.with(|e, _| e.notes_input().expect("PPTX notes pane open and field created"));
        s.update(|_, w, cx| {
            notes_in.update(cx, |i, cx| {
                i.set_value(String::new(), w, cx);
                i.focus(w, cx);
            });
        });
        s.settle();
        s.type_text("Speaker note preserved on blur");
        s.update(|_, w, cx| w.focus_next(cx));
        s.settle();
        s.settle();
        let model_notes = s.with(|e, _| e.presentation().slide(e.current_slide).unwrap().notes.clone());
        assert_eq!(model_notes, "Speaker note preserved on blur", "T11 B4 PPTX speaker notes kept in model on focus leave");
        assert_eq!(s.with(|_, cx| notes_in.read(cx).value().to_string()), "Speaker note preserved on blur", "T11 B4 PPTX speaker notes not reverted in textarea");
    }
}

// ---------------------------------------------------------------------------
// T12: B5 (xlsx/src/sheet_ui.rs) Name box keeps Excel Enter-only jump contract

fn t12_xlsx_name_box_b5() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1300., 900.);
    s.settle();
    let name_box = s.with(|e, _| e.wb().jump.name_box.clone());

    // Enter jumps to C5 (column 2, row 4)
    focus_and_replace(&mut s, &name_box, "C5");
    s.key("enter");
    s.settle();
    assert_eq!(s.with(|e, _| e.current_cell()), Some((2, 4)), "T12 B5 Name box Enter jumps to C5");
    assert_eq!(s.with(|_, cx| name_box.read(cx).value().to_string()), "C5");

    // Tab does NOT jump and reverts to C5
    focus_and_replace(&mut s, &name_box, "D10");
    s.key("tab");
    s.settle();
    s.settle();
    assert_eq!(s.with(|e, _| e.current_cell()), Some((2, 4)), "T12 B5 Name box Tab does NOT jump");
    assert_eq!(s.with(|_, cx| name_box.read(cx).value().to_string()), "C5", "T12 B5 Name box Tab reverts to C5");

    // Outside click (back on cell C5) leaves the Name Box without jumping to E12 and reverts to C5
    focus_and_replace(&mut s, &name_box, "E12");
    let c5 = s.with(|e, _| {
        let p = e.cell_center(2, 4).expect("C5 center");
        (f32::from(p.x), f32::from(p.y))
    });
    s.click(c5);
    s.settle();
    s.settle();
    assert_eq!(s.with(|e, _| e.current_cell()), Some((2, 4)), "T12 B5 Name box outside click does NOT jump");
    assert_eq!(s.with(|_, cx| name_box.read(cx).value().to_string()), "C5", "T12 B5 Name box outside click reverts to C5");
}

// ---------------------------------------------------------------------------
// T13: #406 regression — XLSX page setup 6 margins continuous Tab & Shift+Tab

fn t13_xlsx_six_margins_tab_and_shift_tab() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1500., 1300.);
    s.menu("file.page-setup");
    s.settle();
    s.settle();

    // Forward pass: top -> bottom -> left -> right -> header -> footer via Tab
    focus_nf(&mut s, "page-setup-margin-top");
    let forward = [
        ("page-setup-margin-top", "2.1"),
        ("page-setup-margin-bottom", "2.2"),
        ("page-setup-margin-left", "2.3"),
        ("page-setup-margin-right", "2.4"),
        ("page-setup-margin-header", "1.1"),
        ("page-setup-margin-footer", "1.2"),
    ];
    for (_, val) in forward {
        s.type_text(val);
        s.key("tab");
        s.settle();
    }
    // margins order: [left, right, top, bottom, header, footer]
    let cm = |v: f64| (v * 360_000.0).round() as i64;
    let m = s.with(|e, _| {
        let p = e.current_print().unwrap();
        [p.margins[0], p.margins[1], p.margins[2], p.margins[3], p.header_margin, p.footer_margin]
    });
    assert_eq!(
        m,
        [cm(2.3), cm(2.4), cm(2.1), cm(2.2), cm(1.1), cm(1.2)],
        "T13 forward Tab committed all 6 XLSX margins"
    );
    for (id, expected) in forward {
        assert_eq!(nf_text(&mut s, id), expected, "T13 forward display kept for {id}");
    }

    // Reverse pass: footer -> header -> right -> left -> bottom -> top via Shift+Tab
    focus_nf(&mut s, "page-setup-margin-footer");
    let reverse = [
        ("page-setup-margin-footer", "1.4"),
        ("page-setup-margin-header", "1.3"),
        ("page-setup-margin-right", "2.8"),
        ("page-setup-margin-left", "2.7"),
        ("page-setup-margin-bottom", "2.6"),
        ("page-setup-margin-top", "2.5"),
    ];
    for (_, val) in reverse {
        s.type_text(val);
        s.key("shift-tab");
        s.settle();
    }
    let m2 = s.with(|e, _| {
        let p = e.current_print().unwrap();
        [p.margins[0], p.margins[1], p.margins[2], p.margins[3], p.header_margin, p.footer_margin]
    });
    assert_eq!(
        m2,
        [cm(2.7), cm(2.8), cm(2.5), cm(2.6), cm(1.3), cm(1.4)],
        "T13 reverse Shift+Tab committed all 6 XLSX margins"
    );
    for (id, expected) in reverse {
        assert_eq!(nf_text(&mut s, id), expected, "T13 reverse display kept for {id}");
    }
}

// ---------------------------------------------------------------------------
// T14: #406 XLSX margin Tab undo count (exact 2) & validation error (-1, 35)

fn t14_xlsx_margin_undo_and_validation() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1500., 1300.);
    s.menu("file.page-setup");
    s.settle();
    s.settle();

    let orig = s.with(|e, _| e.current_print().unwrap().margins);
    let undo0 = s.with(|e, _| e.document.undo_len());

    // Edit top (1) and left (2); Tab past bottom, right, header, footer unedited
    focus_nf(&mut s, "page-setup-margin-top");
    s.type_text("2.5");
    s.key("tab"); // -> bottom (unedited)
    s.settle();
    s.key("tab"); // -> left
    s.settle();
    s.type_text("2.6");
    s.key("tab"); // -> right (unedited)
    s.settle();
    s.key("tab"); // -> header (unedited)
    s.settle();
    s.key("tab"); // -> footer (unedited)
    s.settle();
    s.key("tab"); // -> next control
    s.settle();

    assert_eq!(s.with(|e, _| e.document.undo_len()), undo0 + 2, "T14 editing 2 of 6 margins adds exactly 2 undo steps");
    // 2x Undo restores original margins
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    s.settle();
    s.update(|e, w, cx| e.undo(&crate::Undo, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.current_print().unwrap().margins), orig, "T14 2x Undo restores exact original margins");

    // Validation error 1: negative "-1" + Tab
    crate::shell::scenario::forget_drawn_texts();
    replace_nf(&mut s, "page-setup-margin-top", "-1");
    s.key("tab");
    s.settle();
    let neg_msg = crate::shell::i18n::text("xlsx.page-setup.margin-negative").to_string();
    assert!(
        crate::shell::scenario::drawn_texts().iter().any(|t| t.contains(&neg_msg)),
        "T14 negative margin on Tab shows margin-negative message"
    );
    assert_eq!(s.with(|e, _| e.current_print().unwrap().margins), orig, "T14 negative margin leaves sheet margins intact");

    // Validation error 2: too-large "35" (> A4 height 29.7 cm) + Tab
    crate::shell::scenario::forget_drawn_texts();
    replace_nf(&mut s, "page-setup-margin-top", "35");
    s.key("tab");
    s.settle();
    let big_msg = crate::shell::i18n::text("fix.help-panels.margins-too-large-paper").to_string();
    assert!(
        crate::shell::scenario::drawn_texts().iter().any(|t| t.contains(&big_msg)),
        "T14 oversized margin on Tab shows margins-too-large-paper message"
    );
    assert_eq!(s.with(|e, _| e.current_print().unwrap().margins), orig, "T14 oversized margin leaves sheet margins intact");
}

// ---------------------------------------------------------------------------
// T15: DOCX & XLSX page setup margin Tab/Shift+Tab behavior aligned

fn t15_docx_and_xlsx_margin_aligned() {
    // DOCX page setup: edit top, bottom, left, right via Tab + Shift+Tab, then OK
    {
        let _probe = probe::Probe::new();
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1300., 900.);
        s.update(|e, w, cx| e.open_page_setup_panel(w, cx));
        s.settle();
        s.settle();
        let fields = s.with(|e, _| e.doc_state().unwrap().helper.page_setup.as_ref().unwrap().fields.clone());
        s.update(|_, w, cx| {
            fields[0].update(cx, |i, cx| {
                i.focus(w, cx);
                i.select_all(w, cx);
            });
        });
        s.settle();
        for val in ["25", "26", "27", "28"] {
            s.type_text(val);
            s.key("tab");
            s.settle();
        }
        // Shift+Tab back to right (fields[3]) and adjust to 29
        s.key("shift-tab");
        s.settle();
        s.type_text("29");
        s.key("tab");
        s.settle();

        let shown: Vec<String> = fields[..4].iter().map(|f| s.with(|_, cx| f.read(cx).value().to_string())).collect();
        assert_eq!(shown, vec!["25", "26", "27", "29"], "T15 DOCX margin fields keep all values across Tab / Shift+Tab");

        let ok_bounds = probe::bounds("page-setup-apply").expect("page-setup-apply button");
        s.click(centre(ok_bounds));
        s.settle();
        let page = s.with(|e, _| e.caret_page().expect("docx page setup"));
        assert_eq!(
            (page.top, page.bottom, page.left, page.right),
            (25 * 36_000, 26 * 36_000, 27 * 36_000, 29 * 36_000),
            "T15 DOCX OK commits exact Tab-edited margins"
        );
    }

    // XLSX page setup: same Tab / Shift+Tab sequence
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1500., 1300.);
        s.menu("file.page-setup");
        s.settle();
        s.settle();
        focus_nf(&mut s, "page-setup-margin-top");
        for val in ["2.5", "2.6", "2.7", "2.8"] {
            s.type_text(val);
            s.key("tab");
            s.settle();
        }
        s.key("shift-tab");
        s.settle();
        s.type_text("2.9");
        s.key("tab");
        s.settle();

        let shown: Vec<String> = ["page-setup-margin-top", "page-setup-margin-bottom", "page-setup-margin-left", "page-setup-margin-right"]
            .iter()
            .map(|id| nf_text(&mut s, id))
            .collect();
        assert_eq!(shown, vec!["2.5", "2.6", "2.7", "2.9"], "T15 XLSX margin fields keep all values across Tab / Shift+Tab aligned with DOCX");
        let cm = |v: f64| (v * 360_000.0).round() as i64;
        let m = s.with(|e, _| e.current_print().unwrap().margins);
        assert_eq!((m[2], m[3], m[0], m[1]), (cm(2.5), cm(2.6), cm(2.7), cm(2.9)), "T15 XLSX sheet margins match DOCX behavior");
    }
}
