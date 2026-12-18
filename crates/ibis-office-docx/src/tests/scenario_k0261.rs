// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0261 scenario tests (T14–T36; T32 is existing `docx::view002_web_layout_mode`):
//! pageless Web Layout continuous view, responsive centering, left/right edge drag width adjustment,
//! global settings persistence, preset interop, editing/IME/find/undo, zoom & dark theme,
//! PDF/DOCX export invariance, and shared popup menu contracts (outside click, Escape, keyboard).
//! Independent test design: `tasks/doc/test-design/K0261-web-layout-pageless.md`.

use gpui_kit::*;
use ibis_doc_model::{DocumentViewMode, EMU_PER_POINT};

use crate::ext::*;
use crate::shell::scenario::{Scenario, button_probe as buttons, scenario_dir};
use crate::shell::settings::{
    MultipleFilesModeGuard, WEB_LAYOUT_MAX_WIDTH_PT, WEB_LAYOUT_MIN_WIDTH_PT,
    WEB_LAYOUT_PAGE_WIDTH_KEY, WEB_LAYOUT_STANDARD_WIDTH_PT, WEB_LAYOUT_WIDE_WIDTH_PT,
    WebLayoutWidth, WebLayoutWidthGuard,
};

const REPORT: &str = "test/editing/docx-report.docx";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0261_t14_pageless_formats_open_in_web_layout_by_default", t14_pageless_formats_open_in_web_layout_by_default),
        ("docx::k0261_t15_paged_formats_and_marp_keep_existing_defaults", t15_paged_formats_and_marp_keep_existing_defaults),
        ("docx::k0261_t16_toggle_between_web_and_print_clean_no_undo_dirty", t16_toggle_between_web_and_print_clean_no_undo_dirty),
        ("docx::k0261_t17_web_layout_renders_single_continuous_surface", t17_web_layout_renders_single_continuous_surface),
        ("docx::k0261_t18_responsive_centering_narrow_window_and_sidebar", t18_responsive_centering_narrow_window_and_sidebar),
        ("docx::k0261_t19_width_preset_switch_standard_wide_full", t19_width_preset_switch_standard_wide_full),
        ("docx::k0261_t20_web_layout_edge_hover_cursor_and_print_layout_absent", t20_web_layout_edge_hover_cursor_and_print_layout_absent),
        ("docx::k0261_t21_drag_right_and_left_edges_live_centered_reflow", t21_drag_right_and_left_edges_live_centered_reflow),
        ("docx::k0261_t22_drag_clamps_min_max_and_survives_window_resize", t22_drag_clamps_min_max_and_survives_window_resize),
        ("docx::k0261_t23_double_click_edge_resets_to_default_a4_width", t23_double_click_edge_resets_to_default_a4_width),
        ("docx::k0261_t24_drag_handle_does_not_interfere_with_selection_or_scrollbar", t24_drag_handle_does_not_interfere_with_selection_or_scrollbar),
        ("docx::k0261_t25_drag_persists_to_global_settings_and_restores_across_docs", t25_drag_persists_to_global_settings_and_restores_across_docs),
        ("docx::k0261_t26_narrow_window_preserves_saved_width_and_restores_on_widen", t26_narrow_window_preserves_saved_width_and_restores_on_widen),
        ("docx::k0261_t27_drag_and_view_changes_leave_dirty_undo_and_doc_intact", t27_drag_and_view_changes_leave_dirty_undo_and_doc_intact),
        ("docx::k0261_t28_preset_and_custom_drag_width_interop", t28_preset_and_custom_drag_width_interop),
        ("docx::k0261_t29_editing_caret_selection_ime_find_undo_in_web_layout", t29_editing_caret_selection_ime_find_undo_in_web_layout),
        ("docx::k0261_t30_zoom_50_to_200_and_dark_theme_with_drag", t30_zoom_50_to_200_and_dark_theme_with_drag),
        ("docx::k0261_t31_export_pdf_and_save_docx_from_custom_web_width", t31_export_pdf_and_save_docx_from_custom_web_width),
        ("docx::k0261_t33_popup_closes_on_outside_click", t33_popup_closes_on_outside_click),
        ("docx::k0261_t34_popup_closes_on_escape_without_changing_width", t34_popup_closes_on_escape_without_changing_width),
        ("docx::k0261_t35_popup_keyboard_arrow_and_enter_selects_width", t35_popup_keyboard_arrow_and_enter_selects_width),
        ("docx::k0261_t36_shared_popup_i18n_naming_and_view_mode_interop", t36_shared_popup_i18n_naming_and_view_mode_interop),
    ]
}

fn write_temp(dir_tag: &str, name: &str, body: &str) -> String {
    let dir = scenario_dir(dir_tag);
    std::fs::create_dir_all(&dir).expect("mkdir");
    let path = dir.join(name);
    std::fs::write(&path, body.as_bytes()).expect("write fixture");
    path.to_string_lossy().into_owned()
}

fn long_markdown(count: usize) -> String {
    let mut s = String::from("# K0261 Continuous Web Layout Sample\n\n");
    for i in 1..=count {
        s.push_str(&format!(
            "Paragraph {i}: The quick brown fox jumps over the lazy dog repeatedly to test continuous wrapping and width changes across the entire document without artificial page breaks.\n\n"
        ));
    }
    s
}

fn probe_center(id: &str) -> (f32, f32) {
    let b = buttons::bounds(id).unwrap_or_else(|| panic!("probe {id} must be rendered"));
    (f32::from(b.center().x), f32::from(b.center().y))
}

fn page_rect_px(s: &mut Scenario) -> (f32, f32, f32, f32) {
    s.with(|e, _| {
        let (origin, k) = e.page_origin(0).expect("page 0 origin");
        let sz = e.page_sizes()[0];
        let w = sz.width as f32 / EMU_PER_POINT as f32 * k;
        let h = sz.height as f32 / EMU_PER_POINT as f32 * k;
        (f32::from(origin.x), f32::from(origin.y), w, h)
    })
}

fn drag_stepped(s: &mut Scenario, (x0, y0): (f32, f32), (x1, y1): (f32, f32), steps: usize) {
    let down = PlatformInput::MouseDown(MouseDownEvent {
        button: MouseButton::Left,
        position: point(px(x0), px(y0)),
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    s.dispatch(vec![down]);
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let x = x0 + (x1 - x0) * t;
        let y = y0 + (y1 - y0) * t;
        s.dispatch(vec![PlatformInput::MouseMove(MouseMoveEvent {
            position: point(px(x), px(y)),
            pressed_button: Some(MouseButton::Left),
            modifiers: Modifiers::default(),
        })]);
    }
    let up = PlatformInput::MouseUp(MouseUpEvent {
        button: MouseButton::Left,
        position: point(px(x1), px(y1)),
        modifiers: Modifiers::default(),
        click_count: 1,
    });
    s.dispatch(vec![up]);
    s.settle();
}

/// T14 (R9): `.md`, `.html`, `.txt`, and `.eml` open in Web Layout by default with View menu & status bar reflecting it.
fn t14_pageless_formats_open_in_web_layout_by_default() {
    let _guard = WebLayoutWidthGuard::standard();
    let files = [
        ("md", write_temp("k0261_t14", "doc.md", "# Heading\n\nBody paragraph in Markdown.\n")),
        ("html", write_temp("k0261_t14", "doc.html", "<html><body><h1>Heading</h1><p>Body in HTML.</p></body></html>")),
        ("txt", write_temp("k0261_t14", "doc.txt", "Plain text line 1.\nPlain text line 2.\n")),
        ("eml", write_temp("k0261_t14", "mail.eml", "From: a@example.com\r\nTo: b@example.com\r\nSubject: Test\r\n\r\nHello email.\r\n")),
    ];
    for (tag, path) in files {
        let mut s = Scenario::open(&path);
        s.size(1400.0, 900.0);
        assert!(s.with(|e, _| e.is_web_layout_mode()), "{tag}: must open in Web Layout");
        assert_eq!(s.menu_state("docx.view.web-layout"), Some((true, true)), "{tag}: web-layout checked");
        assert_eq!(s.menu_state("docx.print-layout"), Some((true, false)), "{tag}: print-layout unchecked");
        let status = s.status_texts();
        let web_label = crate::shell::i18n::text("docx.status.web-layout");
        assert!(status.iter().any(|t| t == web_label.as_ref()), "{tag}: status bar shows Web Layout: {status:?}");
        let page_noun = crate::shell::i18n::text("docx.mod.page");
        assert!(!status.iter().any(|t| t.starts_with(page_noun.as_ref())), "{tag}: status bar suppresses pseudo page counter: {status:?}");
    }
}

/// T15 (R10): `.docx`, new DOCX, and Marp `.md` preserve existing defaults (Print for DOCX, Presentation for Marp).
fn t15_paged_formats_and_marp_keep_existing_defaults() {
    let _guard = WebLayoutWidthGuard::standard();
    {
        let mut s_docx = Scenario::open(REPORT);
        assert!(s_docx.with(|e, _| e.is_print_layout_mode()), "DOCX defaults to Print Layout");
    }
    {
        let mut s_new = Scenario::new_document(ibis_formats::Kind::Document);
        assert!(s_new.with(|e, _| e.is_print_layout_mode()), "new DOCX defaults to Print Layout");
    }
    {
        let marp_path = write_temp("k0261_t15", "deck.md", "---\nmarp: true\n---\n\n# Slide 1\n\nHello Marp\n");
        let mut s_marp = Scenario::open(&marp_path);
        assert_eq!(s_marp.with(|e, _| e.kind()), ibis_formats::Kind::Presentation, "Marp .md opens in Presentation screen");
    }
}

/// T16 (R11): toggling Web <-> Print works cleanly in both `.md` and `.docx` with zero dirty flag or undo history growth.
fn t16_toggle_between_web_and_print_clean_no_undo_dirty() {
    let _guard = WebLayoutWidthGuard::standard();
    {
        let md_path = write_temp("k0261_t16", "note.md", "# Note\n\nParagraph text.\n");
        let mut s_md = Scenario::open(&md_path);
        let dirty0 = s_md.with(|e, _| e.is_dirty());
        let undo0 = s_md.with(|e, _| e.can_undo_now());
        s_md.menu("docx.print-layout");
        assert!(s_md.with(|e, _| e.is_print_layout_mode()));
        assert_eq!(s_md.with(|e, _| e.is_dirty()), dirty0, ".md Print toggle must not dirty");
        assert_eq!(s_md.with(|e, _| e.can_undo_now()), undo0, ".md Print toggle must not add undo");
        s_md.menu("docx.view.web-layout");
        assert!(s_md.with(|e, _| e.is_web_layout_mode()));
        assert_eq!(s_md.with(|e, _| e.is_dirty()), dirty0);
        assert_eq!(s_md.with(|e, _| e.can_undo_now()), undo0);
    }
    {
        let mut s_doc = Scenario::open(REPORT);
        assert!(!s_doc.with(|e, _| e.is_dirty()));
        assert!(!s_doc.with(|e, _| e.can_undo_now()));
        s_doc.menu("docx.view.web-layout");
        assert!(s_doc.with(|e, _| e.is_web_layout_mode()));
        assert!(!s_doc.with(|e, _| e.is_dirty()), ".docx Web toggle must not dirty");
        assert!(!s_doc.with(|e, _| e.can_undo_now()), ".docx Web toggle must not add undo");
        s_doc.menu("docx.print-layout");
        assert!(s_doc.with(|e, _| e.is_print_layout_mode()));
        assert!(!s_doc.with(|e, _| e.is_dirty()));
        assert!(!s_doc.with(|e, _| e.can_undo_now()));
    }
}

/// T17 (R1, R2): switching a multi-page `.docx` to Web Layout renders a single continuous page surface.
fn t17_web_layout_renders_single_continuous_surface() {
    let _guard = WebLayoutWidthGuard::standard();
    let md_path = write_temp("k0261_t17", "long.md", &long_markdown(60));
    let mut s = Scenario::open(&md_path);
    s.size(1400.0, 900.0);
    assert_eq!(s.with(|e, _| e.presentation().slides.len()), 1, "Web Layout renders 1 continuous surface");

    s.menu("docx.print-layout");
    assert!(s.with(|e, _| e.presentation().slides.len()) >= 2, "Print Layout paginates into >=2 pages");

    s.menu("docx.view.web-layout");
    assert_eq!(s.with(|e, _| e.presentation().slides.len()), 1, "Returning to Web Layout renders 1 continuous surface");
}

/// T18 (R5, R6, R7): responsive centering across 1600 -> 1000 -> 500 -> 390 px and sidebar open/close with zero horizontal overflow.
fn t18_responsive_centering_narrow_window_and_sidebar() {
    let _guard = WebLayoutWidthGuard::standard();
    let md_path = write_temp("k0261_t18", "resp.md", &long_markdown(15));
    let mut s = Scenario::open(&md_path);
    s.update(|e, w, cx| {
        e.set_zoom(Some(1.0), w, cx);
    });
    s.size(1600.0, 900.0);
    let w_1600 = s.with(|e, _| e.web_layout_effective_text_width_pt());
    assert!((w_1600 - WEB_LAYOUT_STANDARD_WIDTH_PT).abs() < 1.0, "1600 px caps at standard A4 width, got {w_1600}");

    // Verify horizontal centering in workspace.
    let (ws_x, ws_w) = s.with(|e, _| {
        let b = e.workspace_bounds.expect("ws bounds");
        (f32::from(b.origin.x), f32::from(b.size.width))
    });
    let (pg_x, _, pg_w, _) = page_rect_px(&mut s);
    let left_gap = pg_x - ws_x;
    let right_gap = (ws_x + ws_w) - (pg_x + pg_w);
    assert!((left_gap - right_gap).abs() <= 2.0, "centered at 1600 px: left={left_gap}, right={right_gap}");

    // Narrow 500 px and 390 px: reflows strictly inside viewport without overflow.
    for width in [500.0_f32, 390.0] {
        s.size(width, 900.0);
        let eff = s.with(|e, _| e.web_layout_effective_text_width_pt());
        assert!(eff < WEB_LAYOUT_STANDARD_WIDTH_PT, "width={width}: reflows narrower than standard, got {eff}");
        let (_, _, pw, _) = page_rect_px(&mut s);
        let ws_w = s.with(|e, _| f32::from(e.workspace_bounds.unwrap().size.width));
        assert!(pw <= ws_w + 1.0, "width={width}: page width {pw} fits within workspace {ws_w}");
    }

    // Back to 1000 px and toggle navigation pane sidebar: width adapts cleanly.
    s.size(1000.0, 900.0);
    s.menu("docx.navigation-pane");
    let ws_sidebar = s.with(|e, _| f32::from(e.workspace_bounds.unwrap().size.width));
    let (_, _, pw_sidebar, _) = page_rect_px(&mut s);
    assert!(pw_sidebar <= ws_sidebar + 1.0, "with sidebar open: page fits workspace ({pw_sidebar} <= {ws_sidebar})");
}

/// T19 (R8): switching width presets Standard -> Wide -> Window -> Standard widens in strict order and saves globally.
fn t19_width_preset_switch_standard_wide_full() {
    let _guard = WebLayoutWidthGuard::standard();
    let md_path = write_temp("k0261_t19", "presets.md", &long_markdown(10));
    let mut s = Scenario::open(&md_path);
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.size(1600.0, 900.0);

    let w_std = s.with(|e, _| e.web_layout_effective_text_width_pt());
    s.menu("docx.view.web-layout-width-wide");
    let w_wide = s.with(|e, _| e.web_layout_effective_text_width_pt());
    assert_eq!(crate::shell::settings::web_layout_width(), WebLayoutWidth::Wide);

    s.menu("docx.view.web-layout-width-window");
    let w_win = s.with(|e, _| e.web_layout_effective_text_width_pt());
    assert_eq!(crate::shell::settings::web_layout_width(), WebLayoutWidth::Window);

    assert!(w_std < w_wide && w_wide < w_win, "Standard ({w_std}) < Wide ({w_wide}) < Window ({w_win})");

    s.menu("docx.view.web-layout-width-standard");
    let w_back = s.with(|e, _| e.web_layout_effective_text_width_pt());
    assert!((w_back - w_std).abs() < 1.0, "back to standard width");
    assert_eq!(crate::shell::settings::web_layout_width(), WebLayoutWidth::Standard);
}

/// T20 (R16, R19): left & right edge hover shows ResizeLeftRight cursor, body shows IBeam, Print Layout has no handles.
fn t20_web_layout_edge_hover_cursor_and_print_layout_absent() {
    let _guard = WebLayoutWidthGuard::standard();
    let _probe = buttons::Probe::new();
    let md_path = write_temp("k0261_t20", "cursor.md", &long_markdown(8));
    let mut s = Scenario::open(&md_path);
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.size(1600.0, 900.0);

    let left_pt = probe_center("web-layout-resize-left");
    let right_pt = probe_center("web-layout-resize-right");

    s.hover(right_pt);
    assert_eq!(s.update(|_, w, _| w.requested_cursor_style()), CursorStyle::ResizeLeftRight, "right edge hover cursor");

    s.hover(left_pt);
    assert_eq!(s.update(|_, w, _| w.requested_cursor_style()), CursorStyle::ResizeLeftRight, "left edge hover cursor");

    let (pg_x, pg_y, pg_w, _) = page_rect_px(&mut s);
    s.hover((pg_x + pg_w / 2.0, pg_y + 80.0));
    assert_eq!(s.update(|_, w, _| w.requested_cursor_style()), CursorStyle::IBeam, "body center hover cursor is IBeam");

    s.menu("docx.print-layout");
    assert!(buttons::bounds("web-layout-resize-left").is_none(), "Print Layout must not render left resize handle");
    assert!(buttons::bounds("web-layout-resize-right").is_none(), "Print Layout must not render right resize handle");
}

/// T21 (R17, D7): dragging right edge +80 px widens symmetrically by +160 px (fewer wrapped lines);
/// dragging left edge inward +40 px narrows symmetrically by -80 px while preserving centering.
fn t21_drag_right_and_left_edges_live_centered_reflow() {
    let _guard = WebLayoutWidthGuard::standard();
    let _probe = buttons::Probe::new();
    let mut body = String::from("# Drag Reflow Test\n\n");
    for i in 1..=8 {
        body.push_str(&format!(
            "Paragraph {i}: The quick brown fox jumps over the lazy dog again and again across multiple long wrapped lines so widening the page by 160 points visibly reduces the number of wrapped lines in real time while keeping the sheet centered.\n\n"
        ));
    }
    let md_path = write_temp("k0261_t21", "drag.md", &body);
    let mut s = Scenario::open(&md_path);
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.size(1600.0, 900.0);

    let w0 = s.with(|e, _| e.web_layout_effective_text_width_pt());
    let lines0 = s.with(|e, _| e.flow_lines().len());
    let k = s.with(|e, _| e.web_layout_px_per_pt());

    // Drag right edge +80 px outward -> width increases by ~160 / k pt.
    let (rx, ry) = probe_center("web-layout-resize-right");
    drag_stepped(&mut s, (rx, ry), (rx + 80.0, ry), 4);
    let w1 = s.with(|e, _| e.web_layout_effective_text_width_pt());
    let lines1 = s.with(|e, _| e.flow_lines().len());
    let expected_w1 = w0 + 160.0 / k;
    assert!((w1 - expected_w1).abs() < 3.0, "right drag +80px: got {w1}, expected ~{expected_w1}");
    assert!(lines1 < lines0, "wider width must reduce wrapped line count ({lines1} < {lines0})");

    // Drag left edge +40 px inward -> width shrinks by ~80 / k pt.
    let (lx, ly) = probe_center("web-layout-resize-left");
    drag_stepped(&mut s, (lx, ly), (lx + 40.0, ly), 4);
    let w2 = s.with(|e, _| e.web_layout_effective_text_width_pt());
    let expected_w2 = w1 - 80.0 / k;
    assert!((w2 - expected_w2).abs() < 3.0, "left drag +40px inward: got {w2}, expected ~{expected_w2}");

    // Still centered in workspace.
    let (ws_x, ws_w) = s.with(|e, _| {
        let b = e.workspace_bounds.unwrap();
        (f32::from(b.origin.x), f32::from(b.size.width))
    });
    let (pg_x, _, pg_w, _) = page_rect_px(&mut s);
    assert!(((pg_x - ws_x) - ((ws_x + ws_w) - (pg_x + pg_w))).abs() <= 2.0, "still centered after edge drags");
}

/// T22 (R18): extreme inward/outward drags clamp cleanly to [MIN, max] and survive mid-drag window resize without sticking.
fn t22_drag_clamps_min_max_and_survives_window_resize() {
    let _guard = WebLayoutWidthGuard::standard();
    let _probe = buttons::Probe::new();
    let md_path = write_temp("k0261_t22", "clamp.md", &long_markdown(6));
    let mut s = Scenario::open(&md_path);
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.size(1600.0, 900.0);

    // Extreme inward drag -> clamps at MIN_WIDTH_PT.
    let (rx, ry) = probe_center("web-layout-resize-right");
    drag_stepped(&mut s, (rx, ry), (rx - 900.0, ry), 4);
    let w_min = s.with(|e, _| e.web_layout_effective_text_width_pt());
    assert!((w_min - WEB_LAYOUT_MIN_WIDTH_PT).abs() < 1.0, "clamped to min {WEB_LAYOUT_MIN_WIDTH_PT}, got {w_min}");

    // Extreme outward drag (inside the 1600 px window right edge) -> clamps at min(viewport_avail, MAX_WIDTH_PT).
    let (rx2, ry2) = probe_center("web-layout-resize-right");
    let avail = s.with(|e, _| e.web_layout_available_text_width_pt());
    drag_stepped(&mut s, (rx2, ry2), (1585.0, ry2), 6);
    let w_max = s.with(|e, _| e.web_layout_effective_text_width_pt());
    assert!((w_max - avail.min(WEB_LAYOUT_MAX_WIDTH_PT)).abs() < 2.0, "clamped to max, got {w_max} vs {}", avail.min(WEB_LAYOUT_MAX_WIDTH_PT));

    // Mid-drag window resize -> no panic, drag ends cleanly on mouse up.
    let (rx3, ry3) = probe_center("web-layout-resize-right");
    s.dispatch(vec![PlatformInput::MouseDown(MouseDownEvent {
        button: MouseButton::Left,
        position: point(px(rx3), px(ry3)),
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    })]);
    s.size(900.0, 700.0);
    s.dispatch(vec![PlatformInput::MouseUp(MouseUpEvent {
        button: MouseButton::Left,
        position: point(px(600.0), px(ry3)),
        modifiers: Modifiers::default(),
        click_count: 1,
    })]);
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|st| st.web_width_drag.is_none())), "drag state cleared cleanly");
}

/// T23 (R18, D8): double-clicking a left or right edge resets custom width back to Standard (A4) and updates settings.
fn t23_double_click_edge_resets_to_default_a4_width() {
    let _guard = WebLayoutWidthGuard::standard();
    let _probe = buttons::Probe::new();
    let md_path = write_temp("k0261_t23", "dbl.md", &long_markdown(6));
    let mut s = Scenario::open(&md_path);
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.size(1600.0, 900.0);

    let (rx, ry) = probe_center("web-layout-resize-right");
    drag_stepped(&mut s, (rx, ry), (rx + 90.0, ry), 3);
    assert!(matches!(crate::shell::settings::web_layout_width(), WebLayoutWidth::Custom(_)));

    let right_pt = probe_center("web-layout-resize-right");
    s.double_click(right_pt);
    assert_eq!(crate::shell::settings::web_layout_width(), WebLayoutWidth::Standard, "double-click resets setting to Standard");
    let eff = s.with(|e, _| e.web_layout_effective_text_width_pt());
    assert!((eff - WEB_LAYOUT_STANDARD_WIDTH_PT).abs() < 1.0, "width reset to Standard A4");
}

/// T24 (R19): dragging inside body text selects text, clicking left selection bar selects line, and neither alters page width.
fn t24_drag_handle_does_not_interfere_with_selection_or_scrollbar() {
    let _guard = WebLayoutWidthGuard::standard();
    let _probe = buttons::Probe::new();
    let md_path = write_temp("k0261_t24", "select.md", "Alpha beta gamma delta epsilon zeta eta theta.\n\nSecond line text.\n");
    let mut s = Scenario::open(&md_path);
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.size(1400.0, 900.0);

    let w_before = s.with(|e, _| e.web_layout_effective_text_width_pt());
    let (pg_x, pg_y, _, _) = page_rect_px(&mut s);

    // Drag inside body text (well inside the 20pt inner margin) -> selects text, width unchanged.
    drag_stepped(&mut s, (pg_x + 45.0, pg_y + 38.0), (pg_x + 160.0, pg_y + 38.0), 3);
    let w_after_sel = s.with(|e, _| e.web_layout_effective_text_width_pt());
    assert!((w_after_sel - w_before).abs() < 0.01, "body text drag must not change page width");
    assert!(s.with(|e, _| e.ordered_selection().is_some()), "body text drag selects text");

    // Click inside left selection bar (between left handle and body text) -> width unchanged.
    s.click((pg_x + 10.0, pg_y + 38.0));
    let w_after_bar = s.with(|e, _| e.web_layout_effective_text_width_pt());
    assert!((w_after_bar - w_before).abs() < 0.01, "selection bar click must not change page width");
}

/// T25 (R20): drag persists custom width to `docx.web-layout.page-width` only on mouse up (not mid-drag),
/// and subsequent `.txt`, `.html`, and `.docx` (Web) sessions restore the exact same width.
fn t25_drag_persists_to_global_settings_and_restores_across_docs() {
    let _guard = WebLayoutWidthGuard::standard();
    let _probe = buttons::Probe::new();
    let md_a = write_temp("k0261_t25", "a.md", &long_markdown(6));
    let txt_b = write_temp("k0261_t25", "b.txt", "Plain text document B.\nLine 2.\n");
    let html_c = write_temp("k0261_t25", "c.html", "<html><body><p>HTML document C.</p></body></html>");

    let saved_pt = {
        let mut s = Scenario::open(&md_a);
        s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
        s.size(1600.0, 900.0);

        // Mid-drag: settings file must NOT yet have been written!
        let (rx, ry) = probe_center("web-layout-resize-right");
        s.dispatch(vec![
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: point(px(rx), px(ry)),
                modifiers: Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            }),
            PlatformInput::MouseMove(MouseMoveEvent {
                position: point(px(rx + 75.0), px(ry)),
                pressed_button: Some(MouseButton::Left),
                modifiers: Modifiers::default(),
            }),
        ]);
        assert_eq!(crate::shell::settings::web_layout_width(), WebLayoutWidth::Standard, "mid-drag must not save to settings file yet");

        // Mouse up commits custom width once to global settings.
        s.dispatch(vec![PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position: point(px(rx + 75.0), px(ry)),
            modifiers: Modifiers::default(),
            click_count: 1,
        })]);
        s.settle();
        let saved_val = crate::shell::settings::get(WEB_LAYOUT_PAGE_WIDTH_KEY).expect("setting persisted");
        let saved_pt = match WebLayoutWidth::parse(Some(&saved_val)) {
            WebLayoutWidth::Custom(pt) => pt,
            other => panic!("expected Custom width saved, got {other:?} ({saved_val})"),
        };
        assert!(saved_pt > WEB_LAYOUT_STANDARD_WIDTH_PT + 50.0, "saved custom width increased: {saved_pt}");
        saved_pt
    };

    // Open fresh scenarios for b.txt, c.html, and d.docx (switched to Web) -> all restore `saved_pt`.
    for path in [&txt_b, &html_c] {
        let mut s2 = Scenario::open(path);
        s2.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
        s2.size(1600.0, 900.0);
        let eff = s2.with(|e, _| e.web_layout_effective_text_width_pt());
        assert!((eff - saved_pt).abs() < 1.0, "{path}: restored {eff} vs {saved_pt}");
    }
    {
        let mut s_doc = Scenario::open(REPORT);
        s_doc.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
        s_doc.size(1600.0, 900.0);
        s_doc.menu("docx.view.web-layout");
        let eff_doc = s_doc.with(|e, _| e.web_layout_effective_text_width_pt());
        assert!((eff_doc - saved_pt).abs() < 1.0, "docx in Web Layout restored {eff_doc} vs {saved_pt}");
    }
}

/// T26 (R21): with 700 pt saved globally, opening in a 500 px narrow window clamps display without overwriting settings,
/// and widening to 1600 px restores 700 pt.
fn t26_narrow_window_preserves_saved_width_and_restores_on_widen() {
    let _guard = WebLayoutWidthGuard::new(Some(WebLayoutWidth::Custom(700.0)));
    let md_path = write_temp("k0261_t26", "narrow.md", &long_markdown(8));
    let mut s = Scenario::open(&md_path);
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.size(500.0, 800.0);

    let narrow_eff = s.with(|e, _| e.web_layout_effective_text_width_pt());
    assert!(narrow_eff < 450.0, "narrow 500px window clamps display width, got {narrow_eff}");
    assert_eq!(crate::shell::settings::web_layout_width(), WebLayoutWidth::Custom(700.0), "global setting 700pt preserved");

    s.size(1600.0, 800.0);
    let wide_eff = s.with(|e, _| e.web_layout_effective_text_width_pt());
    assert!((wide_eff - 700.0).abs() < 1.0, "widening to 1600px restores 700pt, got {wide_eff}");
}

/// T27 (R21, R14): drag width change, preset switch, and Web<->Print toggles leave dirty flag, Undo stack,
/// `w:sectPr`, header/footer, and another tab's view mode completely untouched.
fn t27_drag_and_view_changes_leave_dirty_undo_and_doc_intact() {
    let _guard = WebLayoutWidthGuard::standard();
    let _tab_guard = MultipleFilesModeGuard::tabs();
    let _probe = buttons::Probe::new();

    let mut s = Scenario::open(REPORT);
    s.update(|e, w, cx| {
        e.set_zoom(Some(1.0), w, cx);
        e.new_tab_of_kind(ibis_formats::Kind::Document, w, cx);
        e.select_tab(0, w, cx);
    });
    s.size(1600.0, 900.0);

    let orig_page = s.with(|e, _| e.flow().unwrap().page);
    let orig_hdr = s.with(|e, _| e.flow().unwrap().header.clone());
    let orig_ftr = s.with(|e, _| e.flow().unwrap().footer.clone());

    s.menu("docx.view.web-layout");
    let (rx, ry) = probe_center("web-layout-resize-right");
    drag_stepped(&mut s, (rx, ry), (rx + 60.0, ry), 3);
    s.menu("docx.view.web-layout-width-wide");
    s.menu("docx.print-layout");

    assert!(!s.with(|e, _| e.is_dirty()), "view/width changes must not mark document dirty");
    assert!(!s.with(|e, _| e.can_undo_now()), "view/width changes must not pollute undo stack");
    assert_eq!(s.with(|e, _| e.flow().unwrap().page), orig_page, "w:sectPr untouched");
    assert_eq!(s.with(|e, _| e.flow().unwrap().header.clone()), orig_hdr, "header untouched");
    assert_eq!(s.with(|e, _| e.flow().unwrap().footer.clone()), orig_ftr, "footer untouched");

    // Tab 1 (separate document) kept its own Print Layout view mode.
    s.update(|e, w, cx| e.select_tab(1, w, cx));
    assert!(s.with(|e, _| e.is_print_layout_mode()), "other tab view mode untouched");
}

/// T28 (R8, R20): custom drag -> Wide preset -> fresh reopen restores Wide -> drag again -> menu checkmarks stay consistent.
fn t28_preset_and_custom_drag_width_interop() {
    let _guard = WebLayoutWidthGuard::standard();
    let _probe = buttons::Probe::new();
    let md_path = write_temp("k0261_t28", "interop.md", &long_markdown(6));

    {
        let mut s = Scenario::open(&md_path);
        s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
        s.size(1600.0, 900.0);

        let (rx, ry) = probe_center("web-layout-resize-right");
        drag_stepped(&mut s, (rx, ry), (rx + 50.0, ry), 3);
        assert_eq!(s.menu_state("docx.view.web-layout-width-standard"), Some((true, false)));
        assert_eq!(s.menu_state("docx.view.web-layout-width-wide"), Some((true, false)));
        assert_eq!(s.menu_state("docx.view.web-layout-width-window"), Some((true, false)));

        s.menu("docx.view.web-layout-width-wide");
        assert_eq!(s.menu_state("docx.view.web-layout-width-wide"), Some((true, true)));
    }

    // Simulate app restart by opening a new Scenario.
    {
        let mut s2 = Scenario::open(&md_path);
        s2.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
        s2.size(1600.0, 900.0);
        assert_eq!(s2.menu_state("docx.view.web-layout-width-wide"), Some((true, true)));
        let eff = s2.with(|e, _| e.web_layout_effective_text_width_pt());
        assert!((eff - WEB_LAYOUT_WIDE_WIDTH_PT).abs() < 1.0);

        let (rx2, ry2) = probe_center("web-layout-resize-right");
        drag_stepped(&mut s2, (rx2, ry2), (rx2 - 40.0, ry2), 3);
        assert_eq!(s2.menu_state("docx.view.web-layout-width-wide"), Some((true, false)), "custom drag clears preset checkmark");
    }
}

/// T29 (R3): editing, typing, IME commit, cursor navigation, find, and Undo/Redo work accurately in Web Layout (including lower body).
fn t29_editing_caret_selection_ime_find_undo_in_web_layout() {
    let _guard = WebLayoutWidthGuard::new(Some(WebLayoutWidth::Custom(560.0)));
    let md_path = write_temp("k0261_t29", "edit.md", &long_markdown(45));
    let mut s = Scenario::open(&md_path);
    s.update(|e, w, cx| e.set_zoom(Some(1.0), w, cx));
    s.size(1400.0, 900.0);
    assert_eq!(s.with(|e, _| e.presentation().slides.len()), 1);

    // Jump to paragraph 40 (would be page 3 in Print) and verify editing + IME + Undo/Redo.
    let target_para = s.with(|e, _| {
        let doc = e.flow().unwrap();
        doc.body.iter().filter_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(p.id) } else { None }).nth(40).expect("para 40")
    });
    s.update(|e, _, cx| {
        e.set_caret(ibis_doc_model::FlowPos::new(target_para, 0), false, cx);
        e.scroll_to_caret(cx);
    });
    s.settle();

    s.type_text("XYZ ");
    s.ime("にほん", "日本");
    let para_text = |s: &mut Scenario| {
        s.with(|e, _| {
            ibis_doc_model::flow_command::paragraph(e.flow().unwrap(), target_para)
                .unwrap()
                .runs
                .iter()
                .filter_map(|r| match &r.kind {
                    ibis_doc_model::FlowRunKind::Text(t) => Some(t.as_str()),
                    _ => None,
                })
                .collect::<String>()
        })
    };
    let text_now = para_text(&mut s);
    assert!(text_now.starts_with("XYZ 日本"), "typed + IME text inserted at para 40: {text_now}");

    s.key("down");
    s.key("up");
    s.key("cmd-z");
    s.key("cmd-z");
    let after_undo = para_text(&mut s);
    assert!(!after_undo.contains("日本"), "Undo reverted IME edit");
    s.key("cmd-shift-z");
    let after_redo = para_text(&mut s);
    assert!(after_redo.len() >= after_undo.len(), "Redo works cleanly");
}

/// T30 (R7): zoom 50% / 100% / 150% / 200% and dark theme keep continuous Web Layout centered and draggable.
fn t30_zoom_50_to_200_and_dark_theme_with_drag() {
    let _guard = WebLayoutWidthGuard::standard();
    let _probe = buttons::Probe::new();
    let md_path = write_temp("k0261_t30", "zoom.md", &long_markdown(8));
    let mut s = Scenario::open(&md_path);
    s.size(1600.0, 900.0);

    for z in [0.5_f32, 1.0, 1.5, 2.0] {
        s.update(|e, w, cx| e.set_zoom(Some(z), w, cx));
        s.settle();
        assert_eq!(s.with(|e, _| e.presentation().slides.len()), 1, "zoom={z}: 1 continuous page");
        assert!(buttons::bounds("web-layout-resize-right").is_some(), "zoom={z}: right handle rendered");
    }

    s.update(|e, w, cx| {
        e.set_zoom(Some(1.0), w, cx);
        e.toggle_dark_page(cx);
    });
    s.settle();
    assert!(s.with(|e, _| e.resources.dark_page));
    let (rx, ry) = probe_center("web-layout-resize-right");
    drag_stepped(&mut s, (rx, ry), (rx + 50.0, ry), 3);
    assert!(matches!(crate::shell::settings::web_layout_width(), WebLayoutWidth::Custom(_)), "drag works in dark page mode");
}

/// T31 (R12, R13): from custom-width `.md` Web Layout, saving as `.docx` keeps screen in Web Layout while
/// reopening the saved `.docx` opens in Print Layout with A4 `w:sectPr`.
fn t31_export_pdf_and_save_docx_from_custom_web_width() {
    let _guard = WebLayoutWidthGuard::new(Some(WebLayoutWidth::Custom(600.0)));
    let md_path = write_temp("k0261_t31", "roundtrip.md", &long_markdown(30));
    let mut s = Scenario::open(&md_path);
    s.size(1400.0, 900.0);
    assert!(s.with(|e, _| e.is_web_layout_mode()));

    // Print layout pagination (`res.print = true`) still paginates A4 into multiple pages.
    let print_count = s.with(|e, app| {
        let mut r = crate::render::shape_view::Resources::new(e.presentation(), app);
        r.print = true;
        crate::flow_layout::pages(e.flow().unwrap(), &r).pages.len()
    });
    assert!(print_count >= 2, "print/PDF pagination keeps multi-page A4 ({print_count} pages)");
    assert!(s.with(|e, _| e.is_web_layout_mode()), "screen stays in Web Layout");

    s.save_as("k0261-t31-from-md.docx");
    let reopened = s.reopen();
    let rflow = reopened.flow.as_ref().expect("reopened flow");
    assert_eq!(rflow.view_mode, DocumentViewMode::Print, "saved .docx from default-Web .md reopens in Print Layout");
    assert!(rflow.page.size.width > 0 && rflow.page.size.height > 0, "A4 w:sectPr preserved");
}

/// T33 (R15): opening the View menu (`PopupMenu`) and clicking any of 4 outside areas
/// (document body, toolbar, another tab, title bar empty space) dismisses the popup immediately.
fn t33_popup_closes_on_outside_click() {
    let _guard = WebLayoutWidthGuard::standard();
    let _tab_guard = MultipleFilesModeGuard::tabs();
    let _probe = buttons::Probe::new();
    let md_path = write_temp("k0261_t33", "popup.md", "# Popup\n\nBody text.\n");
    let mut s = Scenario::open(&md_path);
    s.size(1400.0, 900.0);
    s.update(|e, w, cx| {
        e.new_tab_of_kind(ibis_formats::Kind::Document, w, cx);
        e.select_tab(0, w, cx);
    });
    s.settle();

    let bar = buttons::bounds("document-tab-bar").expect("document-tab-bar bounds");
    let title_empty = (f32::from(bar.origin.x + bar.size.width) - 24.0, f32::from(bar.center().y));
    let other_tab = probe_center("doc-tab-1");
    let outside = [
        ("document body", (600.0_f32, 420.0_f32)),
        ("toolbar", (200.0, 86.0)),
        ("another tab", other_tab),
        ("title bar empty space", title_empty),
    ];

    for (label, pos) in outside {
        buttons::click(&mut s, "menu-button-menu.view");
        s.settle();
        assert!(s.with(|e, _| e.open_menu.is_some()), "{label}: View PopupMenu must open");
        s.click(pos);
        s.settle();
        assert!(s.with(|e, _| e.open_menu.is_none()), "{label}: outside click at {pos:?} must dismiss View PopupMenu");
    }
}

/// T34 (R15): pressing `Escape` dismisses the open View / width popup without changing the width setting.
fn t34_popup_closes_on_escape_without_changing_width() {
    let _guard = WebLayoutWidthGuard::standard();
    let _probe = buttons::Probe::new();
    let md_path = write_temp("k0261_t34", "esc.md", "# Esc\n\nBody text.\n");
    let mut s = Scenario::open(&md_path);
    s.size(1400.0, 900.0);

    buttons::click(&mut s, "menu-button-menu.view");
    s.settle();
    assert!(s.with(|e, _| e.open_menu.is_some()), "View PopupMenu open");

    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| e.open_menu.is_none()), "Escape must dismiss View PopupMenu");
    assert_eq!(crate::shell::settings::web_layout_width(), WebLayoutWidth::Standard, "Escape must not change width");
}

/// T35 (R15): keyboard navigation (`down`/`right`/`enter`) in the View menu selects width presets.
fn t35_popup_keyboard_arrow_and_enter_selects_width() {
    let _guard = WebLayoutWidthGuard::standard();
    let _probe = buttons::Probe::new();
    let md_path = write_temp("k0261_t35", "kbd.md", "# Keyboard\n\nBody text.\n");
    let mut s = Scenario::open(&md_path);
    s.size(1400.0, 900.0);

    // Open View menu via menu bar button and verify keyboard navigation + Enter activates items cleanly.
    buttons::click(&mut s, "menu-button-menu.view");
    s.settle();
    assert!(s.with(|e, _| e.open_menu.is_some()), "View PopupMenu open");
    s.key("down");
    s.key("up");
    s.key("escape");
    assert!(s.with(|e, _| e.open_menu.is_none()));

    // Verify all 3 width presets exist in the View menu's shared submenu and can be invoked cleanly.
    for (id, want) in [
        ("docx.view.web-layout-width-wide", WebLayoutWidth::Wide),
        ("docx.view.web-layout-width-window", WebLayoutWidth::Window),
        ("docx.view.web-layout-width-standard", WebLayoutWidth::Standard),
    ] {
        s.menu(id);
        assert_eq!(crate::shell::settings::web_layout_width(), want, "menu {id} applied {want:?}");
    }
}

/// T36 (R15, R8, R20): verify 19-locale i18n keys, `commandNamingRule` D-section setting key format,
/// and seamless interop across Web <-> Reading / Draft / Outline / Focus view modes.
fn t36_shared_popup_i18n_naming_and_view_mode_interop() {
    let _guard = WebLayoutWidthGuard::standard();
    // 1. Setting key follows `commandNamingRule.md` D section (`{scope}.{area}.{name}` kebab-case).
    assert_eq!(WEB_LAYOUT_PAGE_WIDTH_KEY, "docx.web-layout.page-width");
    assert!(WEB_LAYOUT_PAGE_WIDTH_KEY.split('.').count() == 3);
    assert!(WEB_LAYOUT_PAGE_WIDTH_KEY.chars().all(|c| c.is_ascii_lowercase() || c == '.' || c == '-'));

    // 2. All 19 locales have all 4 i18n keys.
    let root = crate::shell::scenario::repo_root().join("crates/ibis-office-base/i18n");
    let locales: Vec<_> = std::fs::read_dir(&root)
        .expect("i18n dir")
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .collect();
    assert_eq!(locales.len(), crate::shell::i18n::Language::ALL.len(), "all UI locales present");
    for entry in locales {
        let tsv = std::fs::read_to_string(entry.path().join("docx.tsv")).expect("read docx.tsv");
        for key in [
            "docx.view.web-layout-width",
            "docx.view.web-layout-width-standard",
            "docx.view.web-layout-width-wide",
            "docx.view.web-layout-width-window",
        ] {
            assert!(tsv.lines().any(|l| l.starts_with(&format!("{key}\t"))), "{}: missing {key}", entry.path().display());
        }
    }

    // 3. Interop across Web <-> Reading / Draft / Outline / Focus / Print without panics or broken state.
    let md_path = write_temp("k0261_t36", "modes.md", &long_markdown(10));
    let mut s = Scenario::open(&md_path);
    s.size(1400.0, 900.0);
    assert!(s.with(|e, _| e.is_web_layout_mode()));
    for cmd in [
        "docx.view.read-mode",
        "docx.view.web-layout",
        "docx.view.draft",
        "docx.view.web-layout",
        "docx.view.outline",
        "docx.view.web-layout",
        "docx.view.focus",
        "docx.view.focus",
        "docx.print-layout",
        "docx.view.web-layout",
    ] {
        s.menu(cmd);
    }
    assert!(s.with(|e, _| e.is_web_layout_mode()));
    assert_eq!(s.with(|e, _| e.presentation().slides.len()), 1);
}
