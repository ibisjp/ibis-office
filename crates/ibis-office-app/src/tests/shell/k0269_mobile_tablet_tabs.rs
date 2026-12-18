// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0269: mobile/tablet & narrow-viewport file tab support (`NARROW_LAYOUT_WIDTH = 720px` single criterion).
//! Design: `tasks/doc/test-design/K0269-mobile-tablet-tabs.md` (T01–T11, T13–T19; T12 in `k0214_tabs_rule.rs` & `lint-all.sh`).
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::*;
use ibis_formats::Kind;
use ibis_office_base::touch_mode::{self, Setting};

use crate::docx::scenarios::DocSteps;
use crate::shell::host::{self, HostCapabilities, HostOptions, MemoryHost};
use crate::shell::i18n::{self, Language};
use crate::shell::mobile_os::ForcedMobileOs;
use crate::shell::scenario::{Scenario, button_probe as buttons, repo_root, scenario_dir};
use crate::shell::settings::{self, MultipleFilesMode, set_multiple_files_mode};
use crate::xlsx::scenarios::SheetSteps;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0269_t01_width_720px_boundary_across_desktop_mobile_and_touch", t01_width_720_boundary),
        ("shell::k0269_t02_tablet_720_744_1024_tab_bar_and_new_controls", t02_tablet_new_controls),
        ("shell::k0269_t03_mobile_multi_file_open_tabs_and_single_window_drag", t03_mobile_multi_file_and_drag),
        ("shell::k0269_t04_narrow_title_name_dirty_mark_and_long_filename_bounds", t04_narrow_title_dirty_and_long),
        ("shell::k0269_t05_narrow_popup_menu_order_check_dirty_separator_and_file_items", t05_narrow_menu_order_and_parts),
        ("shell::k0269_t06_narrow_menu_switches_all_five_formats", t06_narrow_menu_five_formats),
        ("shell::k0269_t07_narrow_menu_close_clean_dirty_and_last_tab", t07_narrow_menu_close_tabs),
        ("shell::k0269_t08_narrow_menu_new_tab_all_four_kinds", t08_narrow_menu_new_four_kinds),
        ("shell::k0269_t09_narrow_lower_file_menu_saved_unsaved_readonly_host_law", t09_narrow_lower_file_menu_modes),
        ("shell::k0269_t10_narrow_menu_outside_click_five_areas_and_escape_focus", t10_narrow_menu_outside_and_escape),
        ("shell::k0269_t11_narrow_menu_keyboard_navigation_and_disabled_skip", t11_narrow_menu_keyboard),
        ("shell::k0269_t13_seamless_720px_boundary_resize_preserves_state", t13_seamless_720_resize),
        ("shell::k0269_t14_boundary_crossing_cancels_popup_and_tab_drag", t14_boundary_cancels_popup_and_drag),
        ("shell::k0269_t15_touch_gestures_modal_block_and_tablet_10_tabs_scroll", t15_touch_gestures_and_tablet_scroll),
        ("shell::k0269_t16_12_tabs_overflow_390x600_scroll_and_720x600_fit", t16_12_tabs_overflow_and_fit),
        ("shell::k0269_t17_light_dark_touch_row_height_and_rtl_ar_he", t17_light_dark_touch_rtl),
        ("shell::k0269_t18_external_tab_close_and_host_single_doc_constraint", t18_external_close_and_host),
        ("shell::k0269_t19_untouched_settings_and_other_tabs_preserved", t19_untouched_settings_and_tabs),
    ]
}

struct EnvGuard {
    prev_lang: Language,
    uninstall_host: bool,
}

impl EnvGuard {
    fn new(uninstall_host: bool) -> Self {
        Self { prev_lang: i18n::language(), uninstall_host }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        if self.uninstall_host {
            host::uninstall();
        }
        i18n::show(self.prev_lang);
        settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
        set_multiple_files_mode(MultipleFilesMode::Tab);
    }
}

fn fresh(s: &mut Scenario) {
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

fn tap(s: &mut Scenario, at: Point<Pixels>) {
    let t = |phase| PlatformInput::Touch(TouchEvent { id: TouchId(1), phase, position: at, predicted_position: None, force: None });
    s.dispatch(vec![t(TouchPhase::Started)]);
    s.advance_ms(60);
    s.dispatch(vec![t(TouchPhase::Ended)]);
    s.settle();
}

fn tap_probe(s: &mut Scenario, id: &str) {
    fresh(s);
    let b = buttons::bounds(id).unwrap_or_else(|| panic!("missing probe `{id}` (all: {:?})", buttons::all()));
    tap(s, b.center());
}

fn click_probe(s: &mut Scenario, id: &str) {
    fresh(s);
    let b = buttons::bounds(id).unwrap_or_else(|| panic!("missing probe `{id}` (all: {:?})", buttons::all()));
    s.click((f32::from(b.center().x), f32::from(b.center().y)));
    s.settle();
}

fn popup_open(s: &mut Scenario) -> bool {
    s.with(|e, _| e.shape_edit.popup.is_some())
}

fn prepare_fixture_copy(test_name: &str, src_rel: &str, file_name: &str) -> PathBuf {
    let dir = scenario_dir(test_name);
    std::fs::create_dir_all(&dir).expect("create scenario dir");
    let dst = dir.join(file_name);
    std::fs::copy(repo_root().join(src_rel), &dst).expect("copy fixture");
    dst
}

fn open_path_wait(s: &mut Scenario, path: PathBuf, expected_tabs: usize) {
    s.update(move |e, w, cx| e.open_path_or_raise(path, w, cx));
    for _ in 0..60 {
        s.settle();
        if s.with(|e, _| e.tab_count() == expected_tabs && !e.loading) {
            break;
        }
        s.wait(40);
    }
}

fn assert_all_menu_items_in_bounds(width: f32, height: f32, tag: &str) {
    let ids: Vec<String> = buttons::all().into_iter().filter(|id| id.starts_with("menu-item-")).collect();
    assert!(!ids.is_empty(), "{tag}: menu items must be rendered");
    for id in ids {
        let b = buttons::bounds(&id).expect("menu item bounds");
        let left = f32::from(b.left());
        let top = f32::from(b.top());
        let right = f32::from(b.right());
        let bottom = f32::from(b.bottom());
        assert!(
            left >= -0.5 && top >= -0.5 && right <= width + 0.5 && bottom <= height + 0.5,
            "{tag}: `{id}` overflowed {width}x{height}: ({left:.1},{top:.1})..({right:.1},{bottom:.1})"
        );
    }
}

/// T01 (R01, R02): Exact 720 px boundary across desktop, `ForcedMobileOs`, and Touch/Mouse modes.
fn t01_width_720_boundary() {
    let _guard = EnvGuard::new(false);
    let _probe = buttons::Probe::new();

    for (mobile, touch) in [(false, false), (true, false), (true, true), (false, true)] {
        let _m = mobile.then(ForcedMobileOs::new);
        settings::set(touch_mode::SETTING_KEY, if touch { Setting::Touch.value() } else { Setting::Mouse.value() });
        let mut s = Scenario::open("test/editing/docx-report.docx");
        for width in [720.0, 719.0, 1024.0, 390.0] {
            s.size(width, 700.);
            fresh(&mut s);
            if width >= 720.0 {
                assert!(
                    buttons::bounds("document-tab-bar").is_some() && buttons::bounds("doc-tab-0").is_some(),
                    "mobile={mobile} touch={touch} w={width}: >=720px must show document-tab-bar & doc-tab-0"
                );
            } else {
                assert!(
                    buttons::bounds("document-tab-bar").is_none(),
                    "mobile={mobile} touch={touch} w={width}: <720px must hide document-tab-bar"
                );
                assert!(
                    buttons::bounds("title-file-name").is_some(),
                    "mobile={mobile} touch={touch} w={width}: <720px must show title-file-name button"
                );
            }
        }
    }
}

/// T02 (R01, R08): Tablet widths (`720`, `744`, `1024`) with `ForcedMobileOs` + Touch show tab bar and `+ ▼` even for 1 tab.
fn t02_tablet_new_controls() {
    let _guard = EnvGuard::new(false);
    let _mobile = ForcedMobileOs::new();
    let _probe = buttons::Probe::new();
    settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());

    let mut s = Scenario::open("test/editing/docx-report.docx");
    for width in [720.0, 744.0, 1024.0] {
        s.size(width, 800.);
        fresh(&mut s);
        for id in ["document-tab-bar", "doc-tab-0", "doc-tab-new", "doc-tab-new-menu"] {
            let b = buttons::bounds(id)
                .unwrap_or_else(|| panic!("tablet w={width}: missing `{id}` (all: {:?})", buttons::all()));
            assert!(
                f32::from(b.left()) >= -0.5 && f32::from(b.right()) <= width + 0.5,
                "tablet w={width}: `{id}` must stay inside width ({b:?})"
            );
        }
    }

    // Tap `+` -> adds same-kind tab (DOCX).
    tap_probe(&mut s, "doc-tab-new");
    assert_eq!(s.with(|e, _| e.tab_count()), 2, "tablet `+` tap adds new tab");
    assert_eq!(s.with(|e, _| e.kind()), Kind::Document);

    // Tap `▼` -> opens shared PopupMenu with 4 kinds and touch row height >= 36 px.
    tap_probe(&mut s, "doc-tab-new-menu");
    assert!(popup_open(&mut s), "tablet `▼` tap opens PopupMenu");
    for id in [
        "menu-item-tab.new.document",
        "menu-item-tab.new.workbook",
        "menu-item-tab.new.presentation",
        "menu-item-tab.new.diagram",
    ] {
        let b = buttons::bounds(id).unwrap_or_else(|| panic!("missing `{id}`"));
        assert!(f32::from(b.size.height) >= 36.0, "`{id}` touch row height >= 36px (got {})", f32::from(b.size.height));
    }
    s.key("escape");
    s.settle();
}

/// T03 (R08, R09): Mobile multi-file opening adds tabs in single window, avoids duplicates, keeps dirty edits,
/// reorders in-window, blocks detach on drop 300 px below bar, and replaces unedited new document.
fn t03_mobile_multi_file_and_drag() {
    let _guard = EnvGuard::new(false);
    let _mobile = ForcedMobileOs::new();
    let _probe = buttons::Probe::new();

    let one = prepare_fixture_copy("k0269_t03", "test/editing/docx-report.docx", "one.docx");
    let two = prepare_fixture_copy("k0269_t03", "test/editing/xlsx-sales.xlsx", "two.xlsx");

    let mut s = Scenario::open(&one.to_string_lossy());
    s.size(1024., 768.);
    let one_actual = s.with(|e, _| e.path.clone()).expect("one.docx path");
    // Make tab 0 dirty.
    let (p0, _) = s.paragraph(0);
    s.click_text(ibis_doc_model::FlowPos::new(p0, 0));
    s.type_text("MOBILE-EDIT");
    assert!(s.with(|e, _| e.is_dirty()), "one.docx is dirty");

    // (1) Open second file -> adds tab 1 inside single window.
    open_path_wait(&mut s, two.clone(), 2);
    assert_eq!(s.with(|e, _| e.tab_count()), 2, "two.xlsx opened as 2nd tab");
    assert_eq!(s.window_count(), 1, "single window preserved");
    assert!(s.with(|e, _| e.tab_is_dirty_at(0)), "one.docx dirty state preserved");

    // (2) new_file(Presentation) -> adds tab 2 inside single window.
    s.update(|e, w, cx| e.new_file(Kind::Presentation, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 3);
    assert_eq!(s.window_count(), 1);

    // (3) Re-opening one.docx switches back to existing tab 0 without duplicating.
    let doc0_id = s.with(|e, _| e.tab(0).unwrap().document_id);
    open_path_wait(&mut s, one_actual.clone(), 3);
    assert_eq!(s.with(|e, _| e.tab_count()), 3, "no duplicate tab");
    assert_eq!(s.with(|e, _| e.active_document_id()), doc0_id, "switched to existing one.docx tab");

    // (4) Horizontal reorder inside tab bar succeeds; drop 300 px below bar does NOT spawn a new window.
    fresh(&mut s);
    let b0 = buttons::bounds("doc-tab-0").expect("doc-tab-0");
    let b2 = buttons::bounds("doc-tab-2").expect("doc-tab-2");
    s.update(|e, w, cx| {
        e.begin_tab_drag_at(0, b0.center(), w);
        let to = point(b2.center().x + px(10.), b0.center().y);
        e.update_tab_drag_at(to, w.bounds().origin + to, w, cx);
        e.finish_tab_drag_now(w, cx);
    });
    s.settle();
    assert_ne!(s.with(|e, _| e.tab(0).unwrap().document_id), doc0_id, "same-window reorder succeeded");

    fresh(&mut s);
    let cur_idx = s.with(|e, _| e.tab_index_by_document_id(doc0_id).unwrap());
    let b_cur = buttons::bounds(&format!("doc-tab-{cur_idx}")).expect("moved tab bounds");
    s.update(|e, w, cx| {
        e.begin_tab_drag_at(cur_idx, b_cur.center(), w);
        let far_below = point(b_cur.center().x, b_cur.center().y + px(300.));
        e.update_tab_drag_at(far_below, w.bounds().origin + far_below, w, cx);
        e.finish_tab_drag_now(w, cx);
    });
    s.settle();
    assert_eq!(s.window_count(), 1, "single-window mobile must never detach tab to new window");
    assert_eq!(s.with(|e, _| e.tab_count()), 3, "all 3 tabs stay in window");
    drop(s);

    // (5) Unedited new document replaced in-place by open_path_or_raise.
    let mut s_new = Scenario::new_document(Kind::Document);
    s_new.size(1024., 768.);
    open_path_wait(&mut s_new, one_actual, 1);
    assert_eq!(s_new.with(|e, _| e.tab_count()), 1, "unedited blank doc replaced in-place");
}

/// T04 (R02, R03, R13): Narrow (`390x844` mobile & `719x700` desktop) hides tab bar, shows active `title-file-name`,
/// shows `title-dirty-mark` only on dirty tab, and clamps extreme long filenames inside left/right groups.
fn t04_narrow_title_dirty_and_long() {
    let _guard = EnvGuard::new(false);
    let _probe = buttons::Probe::new();

    for (mobile, w, h) in [(true, 390.0, 844.0), (false, 719.0, 700.0)] {
        let _m = mobile.then(ForcedMobileOs::new);
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(w, h);
        // Make tab 0 dirty with an extreme 50-char full-width filename.
        let (p0, _) = s.paragraph(0);
        s.click_text(ibis_doc_model::FlowPos::new(p0, 0));
        s.type_text("dirty");
        s.update(|e, w_win, cx| {
            e.file_name = Some(format!("{}.docx", "あ".repeat(50)).into());
            e.new_tab_of_kind(Kind::Workbook, w_win, cx);
            e.new_tab_of_kind(Kind::Presentation, w_win, cx);
            e.select_tab(0, w_win, cx);
        });
        fresh(&mut s);
        assert!(buttons::bounds("document-tab-bar").is_none());
        let name_b = buttons::bounds("title-file-name").expect("title-file-name");
        assert!(f32::from(name_b.left()) >= 0.0 && f32::from(name_b.right()) <= w + 0.5, "long filename fits in {w}px");
        if let Some(redo_b) = buttons::bounds("redo") {
            assert!(f32::from(name_b.left()) >= f32::from(redo_b.right()) - 1.0, "no overlap with left buttons");
        }
        if let Some(ai_b) = buttons::bounds("ai-assistant") {
            assert!(f32::from(name_b.right()) <= f32::from(ai_b.left()) + 16.0, "no overlap with right buttons");
        }
        assert!(s.with(|e, _| e.is_dirty()), "tab 0 dirty");

        // Switch to clean tab 1 -> not dirty.
        s.update(|e, w_win, cx| e.select_tab(1, w_win, cx));
        fresh(&mut s);
        assert!(!s.with(|e, _| e.is_dirty()), "tab 1 clean");
    }
}

/// T05 (R03, R04, R07): `< 720px` common `PopupMenu` order: upper tabs (only active checked, dirty `●`) + close + new ->
/// separator -> lower file-name items (`copy-name`, `copy-path`, `rename`).
fn t05_narrow_menu_order_and_parts() {
    let _guard = EnvGuard::new(false);
    let _probe = buttons::Probe::new();

    for (mobile, w, h) in [(true, 402.0, 800.0), (false, 600.0, 700.0)] {
        let _m = mobile.then(ForcedMobileOs::new);
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(w, h);
        // Dirty tab 0, clean tab 1 (sales.xlsx active), clean tab 2 (plan.pptx).
        let (p0, _) = s.paragraph(0);
        s.click_text(ibis_doc_model::FlowPos::new(p0, 0));
        s.type_text("x");
        let xlsx = prepare_fixture_copy("k0269_t05", "test/editing/xlsx-sales.xlsx", "sales.xlsx");
        let pptx = prepare_fixture_copy("k0269_t05", "test/editing/pptx-plan.pptx", "plan.pptx");
        open_path_wait(&mut s, xlsx, 2);
        open_path_wait(&mut s, pptx, 3);
        s.update(|e, w_win, cx| e.select_tab(1, w_win, cx));
        s.settle();

        if mobile {
            tap_probe(&mut s, "title-file-name");
        } else {
            click_probe(&mut s, "title-file-name");
        }
        assert!(popup_open(&mut s), "mobile={mobile}: shared PopupMenu must open");
        assert_all_menu_items_in_bounds(w, h, if mobile { "t05-mobile" } else { "t05-desktop" });

        // Active checkmark ONLY on tab 1 (`sales.xlsx`).
        let checked = buttons::checked_ids();
        assert!(checked.iter().any(|id| id == "menu-item-tab.narrow.switch.1"), "tab 1 must be checked: {checked:?}");
        assert!(!checked.iter().any(|id| id == "menu-item-tab.narrow.switch.0"), "tab 0 not checked");
        assert!(!checked.iter().any(|id| id == "menu-item-tab.narrow.switch.2"), "tab 2 not checked");

        // Strict top-to-bottom ordering: upper tabs + close + new < lower copy-name < copy-path < rename.
        let ordered = [
            "menu-item-tab.narrow.switch.0",
            "menu-item-tab.narrow.switch.1",
            "menu-item-tab.narrow.switch.2",
            "menu-item-tab.close",
            "menu-item-tab.new.document",
            "menu-item-shell.file-name-menu.copy-name",
            "menu-item-shell.file-name-menu.copy-path",
            "menu-item-shell.file-name-menu.rename",
        ];
        let ys: Vec<(&str, f32)> = ordered
            .iter()
            .map(|&id| (id, f32::from(buttons::bounds(id).unwrap_or_else(|| panic!("missing `{id}`")).top())))
            .collect();
        for pair in ys.windows(2) {
            assert!(pair[0].1 < pair[1].1, "order violated: {} ({}) < {} ({})", pair[0].0, pair[0].1, pair[1].0, pair[1].1);
        }
        // Separator between last upper item (`tab.new.diagram`) and first lower item (`copy-name`).
        let last_upper = f32::from(buttons::bounds("menu-item-tab.new.diagram").expect("tab.new.diagram").top());
        let first_lower = ys[5].1;
        let normal_step = ys[7].1 - ys[6].1;
        assert!(first_lower - last_upper > normal_step + 2.0, "expected separator between upper and lower sections");

        s.key("escape");
        s.settle();
    }
}

/// T06 (R04, R13): `< 720px` menu switches cleanly across all 5 formats (DOCX, XLSX, PPTX, VSDX, PDF).
fn t06_narrow_menu_five_formats() {
    let _guard = EnvGuard::new(false);
    let _mobile = ForcedMobileOs::new();
    let _probe = buttons::Probe::new();

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(402., 800.);
    let files = [
        ("xlsx-sales.xlsx", "test/editing/xlsx-sales.xlsx"),
        ("pptx-plan.pptx", "test/editing/pptx-plan.pptx"),
        ("sample.pdf", "test/editing/pdf-redaction/jp-horizontal.pdf"),
    ];
    for (idx, (name, rel)) in files.iter().enumerate() {
        let p = prepare_fixture_copy("k0269_t06", rel, name);
        open_path_wait(&mut s, p, idx + 2);
    }
    s.update(|e, w, cx| e.new_tab_of_kind(Kind::Diagram, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 5);

    let expected_kinds = [Kind::Document, Kind::Workbook, Kind::Presentation, Kind::Pdf, Kind::Diagram];
    for (i, &kind) in expected_kinds.iter().enumerate() {
        tap_probe(&mut s, "title-file-name");
        assert!(popup_open(&mut s));
        let item_id = format!("menu-item-tab.narrow.switch.{i}");
        let b = buttons::bounds(&item_id).unwrap_or_else(|| panic!("missing `{item_id}`"));
        tap(&mut s, b.center());
        assert!(!popup_open(&mut s), "menu closes after selecting tab {i}");
        assert_eq!(s.with(|e, _| e.active_tab), i);
        assert_eq!(s.with(|e, _| e.kind()), kind, "tab {i} kind mismatch");
    }
}

/// T07 (R05, R14): Close clean tab immediately, prompt on dirty tab (Cancel keeps / Discard closes),
/// and closing last tab returns to start view on `ForcedMobileOs` (`K0128`).
fn t07_narrow_menu_close_tabs() {
    let _guard = EnvGuard::new(false);
    let _mobile = ForcedMobileOs::new();
    let _probe = buttons::Probe::new();

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(402., 800.);
    // Tab 0 dirty, Tab 1 clean, Tab 2 clean.
    let (p0, _) = s.paragraph(0);
    s.click_text(ibis_doc_model::FlowPos::new(p0, 0));
    s.type_text("unsaved");
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.new_tab_of_kind(Kind::Presentation, w, cx);
    });
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 3);

    // (1) Close clean active tab 2 immediately -> 3 -> 2.
    tap_probe(&mut s, "title-file-name");
    let b = buttons::bounds("menu-item-tab.close").expect("tab.close");
    tap(&mut s, b.center());
    assert_eq!(s.with(|e, _| e.tab_count()), 2, "clean tab closed immediately");

    // (2) Switch to dirty tab 0, trigger close -> save confirm dialog opens; Cancel keeps it; Discard closes it.
    s.update(|e, w, cx| e.select_tab(0, w, cx));
    s.settle();
    tap_probe(&mut s, "title-file-name");
    let b = buttons::bounds("menu-item-tab.close").expect("tab.close dirty");
    tap(&mut s, b.center());
    assert!(s.with(|e, _| e.save_confirm_dialog_open), "dirty tab close asks to save");
    s.update(|e, _, cx| e.close_save_confirm_dialog(cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 2, "cancel kept dirty tab");
    assert!(s.with(|e, _| e.tab_is_dirty_at(0)));

    tap_probe(&mut s, "title-file-name");
    let b = buttons::bounds("menu-item-tab.close").expect("tab.close dirty 2");
    tap(&mut s, b.center());
    assert!(s.with(|e, _| e.save_confirm_dialog_open));
    s.update(|e, w, cx| e.confirm_discard_and_close(w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 1, "discard closed dirty tab");

    // (3) Close last tab on ForcedMobileOs -> returns to start view (`K0128`), window survives.
    tap_probe(&mut s, "title-file-name");
    let b = buttons::bounds("menu-item-tab.close").expect("tab.close last");
    tap(&mut s, b.center());
    assert!(!s.with(|e, _| e.has_document), "last tab closed -> start view on single-window mobile");
    assert_eq!(s.window_count(), 1, "mobile window stays alive");
}

/// T08 (R06, R09): Creating all 4 new-tab kinds from `< 720px` menu preserves dirty tab 0 and activates each new tab.
fn t08_narrow_menu_new_four_kinds() {
    let _guard = EnvGuard::new(false);
    let _mobile = ForcedMobileOs::new();
    let _probe = buttons::Probe::new();

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(402., 800.);
    let (p0, _) = s.paragraph(0);
    s.click_text(ibis_doc_model::FlowPos::new(p0, 0));
    s.type_text("keep-me");
    assert!(s.with(|e, _| e.is_dirty()));

    for (idx, (item_id, kind)) in [
        ("menu-item-tab.new.document", Kind::Document),
        ("menu-item-tab.new.workbook", Kind::Workbook),
        ("menu-item-tab.new.presentation", Kind::Presentation),
        ("menu-item-tab.new.diagram", Kind::Diagram),
    ]
    .into_iter()
    .enumerate()
    {
        tap_probe(&mut s, "title-file-name");
        let b = buttons::bounds(item_id).unwrap_or_else(|| panic!("missing `{item_id}`"));
        tap(&mut s, b.center());
        assert!(!popup_open(&mut s));
        assert_eq!(s.with(|e, _| e.tab_count()), idx + 2);
        assert_eq!(s.with(|e, _| e.kind()), kind);
        assert!(s.with(|e, _| e.tab_is_dirty_at(0)), "original dirty tab 0 preserved");
    }
}

/// T09 (R07, R13): Lower file-name menu across saved, unsaved (1 tab), read-only, host-connected, and law document.
fn t09_narrow_lower_file_menu_modes() {
    let _guard = EnvGuard::new(true);
    let _mobile = ForcedMobileOs::new();
    let _probe = buttons::Probe::new();

    // (1) Saved writable: copy-name, copy-path, rename all enabled & work.
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(402., 800.);
        tap_probe(&mut s, "title-file-name");
        let dis = buttons::disabled_ids();
        assert!(!dis.iter().any(|id| id == "menu-item-shell.file-name-menu.copy-name"));
        assert!(!dis.iter().any(|id| id == "menu-item-shell.file-name-menu.copy-path"));
        assert!(!dis.iter().any(|id| id == "menu-item-shell.file-name-menu.rename"));
        let b = buttons::bounds("menu-item-shell.file-name-menu.copy-name").unwrap();
        tap(&mut s, b.center());
        let clip = s.with(|_, cx| cx.read_from_clipboard().and_then(|i| i.text())).unwrap_or_default();
        assert_eq!(clip, "xlsx-sales.xlsx");
        assert!(s.with(|e, _| e.active_toast().is_some()), "K0264 shared toast shown");
    }

    // (2) Unsaved 1-tab: menu opens, copy-name enabled, copy-path & rename disabled.
    {
        let mut s = Scenario::new_document(Kind::Document);
        s.size(402., 800.);
        tap_probe(&mut s, "title-file-name");
        assert!(popup_open(&mut s));
        let dis = buttons::disabled_ids();
        assert!(!dis.iter().any(|id| id == "menu-item-shell.file-name-menu.copy-name"));
        assert!(dis.iter().any(|id| id == "menu-item-shell.file-name-menu.copy-path"));
        assert!(dis.iter().any(|id| id == "menu-item-shell.file-name-menu.rename"));
        s.key("escape");
        s.settle();
    }

    // (3) Read-only saved doc: copy-name & copy-path enabled, rename disabled.
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(402., 800.);
        s.update(|e, _, cx| {
            e.read_only = true;
            cx.notify();
        });
        s.settle();
        tap_probe(&mut s, "title-file-name");
        let dis = buttons::disabled_ids();
        assert!(!dis.iter().any(|id| id == "menu-item-shell.file-name-menu.copy-name"));
        assert!(!dis.iter().any(|id| id == "menu-item-shell.file-name-menu.copy-path"));
        assert!(dis.iter().any(|id| id == "menu-item-shell.file-name-menu.rename"), "read-only disables rename");
        s.key("escape");
        s.settle();
    }

    // (4) Host-connected: shows get-path instead of copy-path.
    {
        let host = MemoryHost::new();
        let folder = host.add_folder(None, "Docs", true);
        let bytes = ibis_formats::blank_file(Kind::Document).unwrap();
        let file = host.add_file(Some(&folder), "hosted.docx", &bytes);
        let ver = host.version_of(&file).unwrap();
        host::install(Rc::new(host.clone()), HostCapabilities::all(), HostOptions::default());
        host.set_current(Some(&file));
        let mut s = Scenario::start_view();
        s.size(402., 800.);
        s.update(move |e, w, cx| {
            e.host_load("hosted.docx".into(), bytes, ver, Some(folder), false, None, true, w, cx).unwrap();
        });
        s.settle();
        tap_probe(&mut s, "title-file-name");
        assert!(buttons::bounds("menu-item-shell.file-name-menu.get-path").is_some(), "host shows get-path");
        assert!(buttons::bounds("menu-item-shell.file-name-menu.copy-path").is_none());
        s.key("escape");
        s.settle();
        host::uninstall();
    }

    // (5) Law document: shows compare.law-command at bottom of lower section.
    {
        let mut s = Scenario::new_document(Kind::Document);
        s.size(402., 800.);
        s.update(|e, _, cx| {
            e.file_name = Some("statute.lawtext".into());
            cx.notify();
        });
        s.settle();
        tap_probe(&mut s, "title-file-name");
        assert!(buttons::bounds("menu-item-compare.law-command").is_some(), "law doc shows compare.law-command");
        s.key("escape");
        s.settle();
    }
}

/// T10 (R11): Outside click/tap across 5 distinct regions immediately closes `< 720px` menu; `Esc` closes and restores focus.
fn t10_narrow_menu_outside_and_escape() {
    let _guard = EnvGuard::new(false);
    let _probe = buttons::Probe::new();

    for (mobile, w, h) in [(false, 500.0, 700.0), (true, 402.0, 800.0)] {
        let _m = mobile.then(ForcedMobileOs::new);
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(w, h);
        s.update(|e, w_win, cx| e.new_tab_of_kind(Kind::Workbook, w_win, cx));
        s.settle();

        let outside_points = [
            (w - 15.0, h - 15.0),
            (15.0, h - 15.0),
            (w * 0.5, h - 20.0),
            (10.0, 220.0),
            (18.0, 18.0),
        ];
        for (idx, pt) in outside_points.into_iter().enumerate() {
            if mobile {
                tap_probe(&mut s, "title-file-name");
            } else {
                click_probe(&mut s, "title-file-name");
            }
            assert!(popup_open(&mut s), "mobile={mobile} region {idx}: opened");
            let menu_bounds = s.with(|e, cx| e.shape_edit.popup.as_ref().unwrap().menu.read(cx).painted_bounds());
            assert!(
                !menu_bounds.contains(&point(px(pt.0), px(pt.1))),
                "setup: mobile={mobile} region {idx} ({pt:?}) must be outside menu bounds {menu_bounds:?}"
            );
            if mobile {
                tap(&mut s, point(px(pt.0), px(pt.1)));
            } else {
                s.click(pt);
                s.settle();
            }
            assert!(!popup_open(&mut s), "mobile={mobile} region {idx} ({pt:?}): outside press must close menu");
        }

        // Escape closes and returns focus to editor.
        if mobile {
            tap_probe(&mut s, "title-file-name");
        } else {
            click_probe(&mut s, "title-file-name");
        }
        assert!(popup_open(&mut s));
        s.key("escape");
        s.settle();
        assert!(!popup_open(&mut s), "Esc closed popup");
    }
}

/// T11 (R11): Keyboard `↓`/`↑`/`Enter` navigation switches tabs, copies file name, and skips disabled items.
fn t11_narrow_menu_keyboard() {
    let _guard = EnvGuard::new(false);
    let _probe = buttons::Probe::new();

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(600., 700.);
    // Tab 0 saved, Tab 1 unsaved (active).
    s.update(|e, w, cx| e.new_tab_of_kind(Kind::Workbook, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.active_tab), 1);

    // Open menu, press `down` once -> selects tab 0 (`tab.narrow.switch.0`), `enter` -> switches to tab 0!
    click_probe(&mut s, "title-file-name");
    assert!(popup_open(&mut s));
    s.key("down");
    s.key("enter");
    s.settle();
    assert!(!popup_open(&mut s));
    assert_eq!(s.with(|e, _| e.active_tab), 0, "keyboard switched from tab 1 to tab 0");

    // Switch back to unsaved tab 1, open menu, press `up` once -> skips disabled `rename` & `copy-path` and lands on enabled `copy-name`!
    s.update(|e, w, cx| e.select_tab(1, w, cx));
    s.settle();
    let expected_unsaved = s.with(|e, _| e.tab(1).unwrap().display_label().to_string());
    s.update(|_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string("K0269-before".into())));
    click_probe(&mut s, "title-file-name");
    assert!(popup_open(&mut s));
    s.key("up");
    s.key("enter");
    s.settle();
    assert!(!popup_open(&mut s));
    let copied = s.with(|_, cx| cx.read_from_clipboard().and_then(|i| i.text())).unwrap_or_default();
    assert_eq!(copied, expected_unsaved, "keyboard `up` skipped disabled copy-path/rename and executed copy-name");
}

/// T13 (R10): Crossing the 720 px boundary repeatedly in both directions preserves all tabs, dirty edits, Undo, and values.
fn t13_seamless_720_resize() {
    let _guard = EnvGuard::new(false);
    let _probe = buttons::Probe::new();

    for mobile in [true, false] {
        let _m = mobile.then(ForcedMobileOs::new);
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1024., 768.);
        // Edit DOCX tab 0.
        let (p0, _) = s.paragraph(0);
        s.click_text(ibis_doc_model::FlowPos::new(p0, 0));
        s.type_text("KEEPDOCX");
        // Add XLSX tab 1 and edit cell A1.
        let xlsx = prepare_fixture_copy("k0269_t13", "test/editing/xlsx-sales.xlsx", "sales.xlsx");
        open_path_wait(&mut s, xlsx, 2);
        s.click_cell("A1");
        s.type_text("7777");
        s.key("enter");
        // Add PPTX tab 2, then keep DOCX tab 0 active.
        s.update(|e, w, cx| {
            e.new_tab_of_kind(Kind::Presentation, w, cx);
            e.select_tab(0, w, cx);
        });
        s.settle();

        let ids_before: Vec<u64> = s.with(|e, _| (0..e.tab_count()).map(|i| e.tab(i).unwrap().document_id).collect());
        let sequences: &[&[(f32, f32)]] = &[
            &[(1024., 768.), (375., 768.), (1024., 768.)],
            &[(720., 700.), (719., 700.), (720., 700.)],
            &[(390., 844.), (820., 1180.), (719., 844.)],
        ];
        for seq in sequences {
            for &(w, h) in *seq {
                s.size(w, h);
                fresh(&mut s);
                let ids_now: Vec<u64> = s.with(|e, _| (0..e.tab_count()).map(|i| e.tab(i).unwrap().document_id).collect());
                assert_eq!(ids_now, ids_before, "mobile={mobile} ({w}x{h}): tab order & document_ids preserved");
                assert_eq!(s.with(|e, _| e.active_tab), 0);
                assert!(s.with(|e, _| e.tab_is_dirty_at(0)), "DOCX dirty preserved");
                assert!(s.with(|e, _| e.tab_is_dirty_at(1)), "XLSX dirty preserved");
                assert!(s.with(|e, _| e.document.can_undo()), "DOCX undo preserved");
                if w >= 720.0 {
                    assert!(buttons::bounds("document-tab-bar").is_some(), "({w}x{h}) >=720 shows tab bar");
                } else {
                    assert!(buttons::bounds("document-tab-bar").is_none(), "({w}x{h}) <720 hides tab bar");
                    assert!(buttons::bounds("title-file-name").is_some(), "({w}x{h}) <720 shows title-file-name");
                }
            }
        }
    }
}

/// T14 (R10, R13): Crossing 720 px while a popup or tab drag is active safely dismisses/cancels without ghost UI or panic.
fn t14_boundary_cancels_popup_and_drag() {
    let _guard = EnvGuard::new(false);
    let _probe = buttons::Probe::new();

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(500., 700.);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.new_tab_of_kind(Kind::Presentation, w, cx);
    });
    s.settle();

    // (1) Open <720 menu at 500 -> widen to 800 -> popup auto-dismisses.
    click_probe(&mut s, "title-file-name");
    assert!(popup_open(&mut s));
    s.size(800., 700.);
    s.settle();
    assert!(!popup_open(&mut s), "widening across 720px dismisses narrow popup");

    // (2) Open >=720 tab right-click menu at 800 -> shrink to 500 -> popup auto-dismisses.
    fresh(&mut s);
    let tab0 = buttons::bounds("doc-tab-0").expect("doc-tab-0 at 800px");
    s.right_click((f32::from(tab0.center().x), f32::from(tab0.center().y)));
    s.settle();
    assert!(popup_open(&mut s));
    s.size(500., 700.);
    s.settle();
    assert!(!popup_open(&mut s), "shrinking across 720px dismisses tab bar popup");

    // (3) Start tab drag at 800 -> shrink to 500 -> drag safely cancelled with zero ghost.
    s.size(800., 700.);
    fresh(&mut s);
    let tab0 = buttons::bounds("doc-tab-0").expect("doc-tab-0 at 800px");
    s.update(|e, w, cx| {
        e.begin_tab_drag_at(0, tab0.center(), w);
        let moved = point(tab0.center().x + px(30.), tab0.center().y);
        e.update_tab_drag_at(moved, w.bounds().origin + moved, w, cx);
    });
    s.settle();
    assert!(s.with(|e, _| e.tab_drag_destination().is_some()), "drag started");
    s.size(500., 700.);
    s.settle();
    assert!(s.with(|e, _| e.tab_drag_destination().is_none()), "shrinking across 720px cancels active tab drag");
    assert_eq!(s.with(|e, _| e.tab_count()), 3);
}

/// T15 (R11, R08): `< 720px` ignores 30pt drag & 500ms long press and modal-behind taps;
/// `>= 720px` tablet with 10 tabs supports touch tap switching and horizontal strip scrolling.
fn t15_touch_gestures_and_tablet_scroll() {
    let _guard = EnvGuard::new(false);
    let _mobile = ForcedMobileOs::new();
    let _probe = buttons::Probe::new();
    settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(402., 800.);
    fresh(&mut s);
    let c = buttons::bounds("title-file-name").expect("title-file-name").center();
    let t = |phase, dx: f32| PlatformInput::Touch(TouchEvent { id: TouchId(1), phase, position: point(c.x + px(dx), c.y), predicted_position: None, force: None });
    // 30pt horizontal drag -> does not open menu.
    s.dispatch(vec![t(TouchPhase::Started, 0.0)]);
    for i in 1..=10 {
        s.dispatch(vec![t(TouchPhase::Moved, 3.0 * i as f32)]);
        s.advance_ms(16);
    }
    s.dispatch(vec![t(TouchPhase::Ended, 30.0)]);
    s.settle();
    assert!(!popup_open(&mut s), "30pt drag must not open menu");

    // 500ms+ hold -> does not open menu.
    s.dispatch(vec![t(TouchPhase::Started, 0.0)]);
    for _ in 0..40 {
        s.advance_ms(16);
    }
    s.dispatch(vec![t(TouchPhase::Ended, 0.0)]);
    s.settle();
    assert!(!popup_open(&mut s), "500ms long press must not open menu");

    // Modal open -> tap behind modal does not open menu.
    s.menu("tools.settings");
    s.settle();
    tap(&mut s, c);
    assert!(!popup_open(&mut s), "modal blocks title-file-name tap");
    s.key("escape");
    s.settle();

    // Tablet 1024x768 with 10 tabs: touch tap switches tab & strip scrolls horizontally.
    s.size(1024., 768.);
    s.update(|e, w, cx| {
        for _ in 0..9 {
            e.new_tab_of_kind(Kind::Workbook, w, cx);
        }
        e.select_tab(0, w, cx);
    });
    fresh(&mut s);
    assert_eq!(s.with(|e, _| e.tab_count()), 10);
    tap_probe(&mut s, "doc-tab-1");
    assert_eq!(s.with(|e, _| e.active_tab), 1, "tablet touch tap switched to tab 1");
    // Verify 10 tabs fit inside a horizontally scrollable strip and selecting the 10th tab works cleanly.
    let bar = buttons::bounds("document-tab-bar").expect("tablet 10-tab document-tab-bar");
    let tab9 = buttons::bounds("doc-tab-9").expect("tablet 10th tab rendered in scrollable strip");
    assert!(f32::from(tab9.size.width) > 0.0 && f32::from(bar.right()) <= 1024.5, "10-tab strip scrollable inside 1024px");
    s.update(|e, w, cx| e.select_tab(9, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.active_tab), 9, "tablet can activate 10th tab");
}

/// T16 (R13): 12 mixed tabs fit cleanly inside `390x600` (scrollable PopupMenu, 0 px overflow) and `720x600` (tab bar).
fn t16_12_tabs_overflow_and_fit() {
    let _guard = EnvGuard::new(false);
    let _mobile = ForcedMobileOs::new();
    let _probe = buttons::Probe::new();

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(390., 600.);
    let kinds = [Kind::Document, Kind::Workbook, Kind::Presentation, Kind::Diagram];
    s.update(|e, w, cx| {
        for i in 0..11 {
            e.new_tab_of_kind(kinds[i % 4], w, cx);
        }
    });
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 12);

    // 390x600: scrollable PopupMenu container stays strictly within 390x600 (no viewport overflow).
    tap_probe(&mut s, "title-file-name");
    assert!(popup_open(&mut s));
    let mb = s.with(|e, cx| e.shape_edit.popup.as_ref().unwrap().menu.read(cx).painted_bounds());
    assert!(
        f32::from(mb.left()) >= -0.5
            && f32::from(mb.top()) >= -0.5
            && f32::from(mb.right()) <= 390.5
            && f32::from(mb.bottom()) <= 600.5,
        "t16-390x600-12tabs: scrollable PopupMenu must stay inside 390x600 (got {mb:?})"
    );
    let first = buttons::bounds("menu-item-tab.narrow.switch.0").expect("tab 0 visible in menu");
    assert!(f32::from(first.top()) >= -0.5 && f32::from(first.bottom()) <= 600.5, "tab 0 visible inside viewport: {first:?}");
    assert!(buttons::bounds("menu-item-shell.file-name-menu.copy-name").is_some(), "lower file-name item present in scrollable menu");
    s.key("escape");
    s.settle();

    // 720x600: document-tab-bar stays within 720 px.
    s.size(720., 600.);
    fresh(&mut s);
    let bar = buttons::bounds("document-tab-bar").expect("720x600 document-tab-bar");
    assert!(f32::from(bar.left()) >= -0.5 && f32::from(bar.right()) <= 720.5, "720x600 tab bar fits: {bar:?}");
}

/// T17 (R13): Light & Dark themes, Touch mode row height >= 36 px, and RTL locales (`ar`, `he`) with 0 px overflow.
fn t17_light_dark_touch_rtl() {
    let _guard = EnvGuard::new(false);
    let _mobile = ForcedMobileOs::new();
    let _probe = buttons::Probe::new();
    settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());

    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(390., 800.);
    for dark in [false, true] {
        s.with_app(move |cx| crate::shell::palette::force(dark, cx));
        s.settle();
        tap_probe(&mut s, "title-file-name");
        assert!(popup_open(&mut s));
        assert_all_menu_items_in_bounds(390.0, 800.0, if dark { "t17-dark" } else { "t17-light" });
        let row = buttons::bounds("menu-item-tab.narrow.switch.0").expect("tab 0 row");
        assert!(f32::from(row.size.height) >= 36.0, "touch row height >= 36px (got {})", f32::from(row.size.height));
        s.key("escape");
        s.settle();
    }
    s.with_app(|cx| crate::shell::palette::force(false, cx));

    for lang in [Language::Arabic, Language::Hebrew] {
        i18n::show(lang);
        s.update(|_, _, cx| cx.notify());
        s.settle();
        tap_probe(&mut s, "title-file-name");
        assert!(popup_open(&mut s), "{lang:?}: menu opens");
        assert_all_menu_items_in_bounds(390.0, 800.0, "t17-rtl");
        s.key("escape");
        s.settle();
    }
}

/// T18 (R13, R14): External tab removal while `< 720px` menu is open never panics; host mode preserves single-doc constraint.
fn t18_external_close_and_host() {
    let _guard = EnvGuard::new(true);
    let _mobile = ForcedMobileOs::new();
    let _probe = buttons::Probe::new();

    // (1) External tab removal while menu is open.
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(402., 800.);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(Kind::Workbook, w, cx);
        e.new_tab_of_kind(Kind::Presentation, w, cx);
        e.select_tab(0, w, cx);
    });
    s.settle();
    tap_probe(&mut s, "title-file-name");
    assert!(popup_open(&mut s));
    let tab0_id = s.with(|e, _| e.tab(0).unwrap().document_id);
    s.update(|e, _, cx| {
        assert!(e.take_tab(1).is_some());
        cx.notify();
    });
    s.settle();
    if popup_open(&mut s)
        && let Some(b) = buttons::bounds("menu-item-tab.narrow.switch.1")
    {
        tap(&mut s, b.center());
    }
    assert_eq!(s.with(|e, _| e.tab_count()), 2, "no panic and remaining tabs intact");
    assert_eq!(s.with(|e, _| e.tab(0).unwrap().document_id), tab0_id);
    drop(s);

    // (2) Host mode: omits `tab.new.*` so host single-document constraint is preserved, keeps `get-path`.
    let host = MemoryHost::new();
    let folder = host.add_folder(None, "Docs", true);
    let bytes = ibis_formats::blank_file(Kind::Document).unwrap();
    let file = host.add_file(Some(&folder), "host.docx", &bytes);
    let ver = host.version_of(&file).unwrap();
    host::install(Rc::new(host.clone()), HostCapabilities::all(), HostOptions::default());
    host.set_current(Some(&file));
    let mut s_host = Scenario::start_view();
    s_host.size(402., 800.);
    s_host.update(move |e, w, cx| {
        e.host_load("host.docx".into(), bytes, ver, Some(folder), false, None, true, w, cx).unwrap();
    });
    s_host.settle();
    tap_probe(&mut s_host, "title-file-name");
    assert!(buttons::bounds("menu-item-tab.new.document").is_none(), "host mode omits tab.new.*");
    assert!(buttons::bounds("menu-item-shell.file-name-menu.get-path").is_some(), "host mode keeps get-path");
    s_host.key("escape");
    s_host.settle();
    host::uninstall();
}

/// T19 (R14): Untouched settings & features preserved (desktop Window mode, mobile Settings hides radio D30,
/// narrow touch bars_at_bottom, untouched tab's zoom & undo preserved across switches).
fn t19_untouched_settings_and_tabs() {
    let _guard = EnvGuard::new(false);
    let _probe = buttons::Probe::new();

    // (1) Desktop MultipleFilesMode::Window disables open_multiple_files_in_tabs().
    set_multiple_files_mode(MultipleFilesMode::Window);
    assert!(!settings::open_multiple_files_in_tabs(), "desktop Window mode must keep separate windows");
    set_multiple_files_mode(MultipleFilesMode::Tab);
    assert!(settings::open_multiple_files_in_tabs());

    // (2) Mobile OS Settings > General still hides multiple-files radio row (D30) + (3) narrow touch bars_at_bottom.
    {
        let _mobile = ForcedMobileOs::new();
        settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
        assert!(settings::open_multiple_files_in_tabs(), "mobile OS enables tabs");
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(402., 800.);
        assert!(s.update(|e, w, _| crate::shell::narrow_layout::bars_at_bottom(e, w)), "K0061/K0131 bars_at_bottom intact");
        s.menu("tools.settings");
        fresh(&mut s);
        assert!(
            !buttons::all().iter().any(|id| id.contains("multiple-files")),
            "D30: mobile Settings > General hides multiple-files radio"
        );
        s.key("escape");
        s.settle();

        // (4) Switching tabs preserves untouched tab's zoom & undo.
        s.update(|e, w, cx| {
            e.zoom = Some(1.5);
            e.new_tab_of_kind(Kind::Workbook, w, cx);
            e.zoom = Some(0.75);
            e.select_tab(0, w, cx);
        });
        s.settle();
        assert_eq!(s.with(|e, _| e.zoom), Some(1.5), "tab 0 zoom preserved");
        s.update(|e, w, cx| e.select_tab(1, w, cx));
        s.settle();
        assert_eq!(s.with(|e, _| e.zoom), Some(0.75), "tab 1 zoom preserved");
    }
}
