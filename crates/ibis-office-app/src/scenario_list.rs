// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Every scenario (`tests/scenarios.rs` runs them through the shell's driver, `shell/scenario.rs`): the shell's own, the ones
//! here (they open the formats' files or call the formats), and each format's (`FormatEditor::scenarios`). The scenarios'
//! modules below name the driver as their parent (`super::Scenario`, `super::button_probe`, `super::repo_root`).

#![allow(dead_code)] // The driver's API, for the scenarios.

pub(crate) use crate::shell::scenario::*;

#[path = "tests/shell/dialog_apply.rs"]
mod dialog_apply;
#[path = "tests/shell/host.rs"]
mod host_scenarios;
#[path = "tests/shell/font_setup.rs"]
mod font_setup_scenarios;
#[path = "tests/shell/shared_equation_editor.rs"]
mod shared_equation_editor;
#[path = "tests/shell/hyperlinks.rs"]
mod hyperlink_scenarios;
#[path = "tests/shell/sidebars.rs"]
mod sidebars_scenarios;
#[path = "tests/shell/dialog.rs"]
mod dialog_scenarios;
#[path = "tests/shell/merge_workflow.rs"]
mod merge_workflow_scenarios;
#[path = "tests/shell/ui_refinements.rs"]
mod ui_refinements;
#[path = "tests/shell/layout_refinements.rs"]
mod layout_refinements;
#[path = "tests/shell/xlsx_ink_followup.rs"]
mod xlsx_ink_followup;
#[path = "tests/shell/message_box_primary.rs"]
mod message_box_primary;
#[path = "tests/shell/ui_followup.rs"]
mod ui_followup;
#[path = "tests/shell/issues_33_plus.rs"]
mod issues_33_plus;
#[path = "tests/shell/issues59_62.rs"]
mod issues59_62;
#[path = "tests/shell/issue138_ime_target.rs"]
mod issue138_ime_target;
#[path = "tests/shell/issue202_ime_cell_move.rs"]
mod issue202_ime_cell_move;
#[path = "tests/shell/issue121_ime.rs"]
mod issue121_ime;
#[path = "tests/shell/k0054_open_replace.rs"]
mod k0054_open_replace;
#[path = "tests/shell/issue182_reconvert.rs"]
mod issue182_reconvert;
#[path = "tests/shell/issue201_close_inactive.rs"]
mod issue201_close_inactive;
#[path = "tests/shell/plane16_font.rs"]
mod plane16_font;
#[path = "tests/shell/ui_script_fonts.rs"]
mod ui_script_fonts;
#[path = "tests/shell/issue143_140.rs"]
mod issue143_140;
#[path = "tests/shell/access_key.rs"]
mod access_key_scenarios;
#[path = "tests/shell/issue235_pdf.rs"]
mod issue235_pdf;
#[path = "tests/shell/issue235_viewer.rs"]
mod issue235_viewer;
#[path = "tests/shell/issue292_drawing_window.rs"]
mod issue292_drawing_window;
#[path = "tests/shell/issue245_caret.rs"]
mod issue245_caret;
#[path = "tests/shell/menu_layout.rs"]
mod menu_layout_scenarios;
#[path = "tests/shell/menus_20261109.rs"]
mod menus_20261109_scenarios;
#[path = "tests/shell/menus_20261112.rs"]
mod menus_20261112_scenarios;
#[path = "tests/shell/menus_20261114.rs"]
mod menus_20261114_scenarios;
#[path = "tests/shell/k0061_narrow.rs"]
mod k0061_narrow_scenarios;
#[path = "tests/shell/k0113_touch_mode.rs"]
mod k0113_touch_mode;
#[path = "tests/shell/k0113_sizes.rs"]
mod k0113_sizes;
#[path = "tests/shell/issue358_export.rs"]
mod issue358_export_scenarios;
#[path = "tests/shell/k0140_candidate_rect.rs"]
mod k0140_candidate_rect;
#[path = "tests/shell/k0140_docx_shape.rs"]
mod k0140_docx_shape;
#[path = "tests/shell/mobile_touch_batch2.rs"]
mod mobile_touch_batch2;
#[path = "tests/shell/mobile_touch_batch3.rs"]
mod mobile_touch_batch3;
#[cfg(feature = "momentum-tuning")]
#[path = "tests/shell/momentum_params_reach.rs"]
mod momentum_params_reach;
#[path = "tests/shell/k0153_batch4.rs"]
mod k0153_batch4;
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[path = "tests/shell/linux_window_memory.rs"]
mod linux_window_memory;
#[path = "tests/shell/narrow_page_fit.rs"]
mod narrow_page_fit;
#[path = "tests/shell/pdf_page_fit.rs"]
mod pdf_page_fit;
#[path = "tests/shell/mobile_touch_batch.rs"]
mod mobile_touch_batch;
#[path = "tests/shell/issue205_qat.rs"]
mod issue205_qat;
#[path = "tests/shell/limits_nested_tables.rs"]
mod limits_nested_tables;
#[path = "tests/shell/issue104_preview.rs"]
mod issue104_preview;
#[path = "tests/shell/k0113_hit.rs"]
mod k0113_hit;
#[path = "tests/shell/k0067_back_to_start.rs"]
mod k0067_back_to_start_scenarios;
#[path = "tests/shell/k0064_keyboard_toolbar.rs"]
mod k0064_keyboard_toolbar_scenarios;
#[path = "tests/shell/touch_gesture.rs"]
mod touch_gesture_scenarios;
#[path = "tests/shell/k0034_rest.rs"]
mod k0034_rest_scenarios;
#[path = "tests/shell/toolbar_scenes.rs"]
mod toolbar_scenes_scenarios;
#[path = "tests/shell/k0039_workbook.rs"]
mod k0039_workbook_scenarios;
#[path = "tests/shell/menu_every_item.rs"]
mod menu_every_item_scenarios;
#[path = "tests/shell/menu_contexts.rs"]
mod menu_contexts_scenarios;
#[path = "tests/shell/access_key_menus.rs"]
mod access_key_menus_scenarios;
#[path = "tests/shell/bar_keys.rs"]
mod bar_keys_scenarios;
#[path = "tests/shell/ios_edit_marks.rs"]
mod ios_edit_marks;
#[path = "tests/shell/k0066_emoji.rs"]
mod k0066_emoji;
#[path = "tests/shell/issue229_law_save.rs"]
mod issue229_law_save;
#[path = "tests/shell/k0065_touch_scroll.rs"]
mod k0065_touch_scroll;
#[path = "tests/shell/k0070_access_keys.rs"]
mod k0070_access_keys;
#[path = "tests/shell/issue234_backspace_pages.rs"]
mod issue234_backspace_pages;
#[path = "tests/shell/issue245_caret_contrast.rs"]
mod issue245_caret_contrast;
#[path = "tests/shell/issue295_word_count.rs"]
mod issue295_word_count;
#[path = "tests/shell/k0074_overlap_submenu.rs"]
mod k0074_overlap_submenu;
#[path = "tests/shell/k0073_long_press.rs"]
mod k0073_long_press;
#[path = "tests/shell/k0116_text_handles.rs"]
mod k0116_text_handles;
#[path = "tests/shell/k0089_formula_bar_bottom.rs"]
mod k0089_formula_bar_bottom;
#[path = "tests/shell/k0081_narrow_title_icon.rs"]
mod k0081_narrow_title_icon;
#[path = "tests/shell/k0128_back_arrow_mobile_only.rs"]
mod k0128_back_arrow_mobile_only;
#[path = "tests/shell/k0323_positioned_save.rs"]
mod k0323_positioned_save;
#[path = "tests/shell/k0080_narrow_statusbar.rs"]
mod k0080_narrow_statusbar;
#[path = "tests/shell/k0087_mobile_menus.rs"]
mod k0087_mobile_menus;
#[path = "tests/shell/k0125_update_log.rs"]
mod k0125_update_log;
#[path = "tests/shell/k0134_child_dialogs.rs"]
mod k0134_child_dialogs;
#[path = "tests/shell/k0134_controls_press.rs"]
mod k0134_controls_press;
#[path = "tests/shell/issue310_find_escape.rs"]
mod issue310_find_escape;
#[path = "tests/shell/issue353_cascade.rs"]
mod issue353_cascade;
#[path = "tests/shell/issue352_password.rs"]
mod issue352_password;
#[path = "tests/shell/issue347_password.rs"]
mod issue347_password;
#[path = "tests/shell/k0092_kbd_hide_commits_ime.rs"]
mod kbd_hide_commits_ime;
#[path = "tests/shell/k0140_ime_commit_on_focus.rs"]
mod k0140_ime_commit_on_focus;
#[path = "tests/shell/k0140_double_commit.rs"]
mod k0140_double_commit;
#[path = "tests/shell/k0140_late_commit.rs"]
mod k0140_late_commit;
#[path = "tests/shell/k0138_markdown.rs"]
mod k0138_markdown;
#[path = "tests/shell/k0138_ai_panel.rs"]
mod k0138_ai_panel;
#[path = "tests/shell/issue331_attr.rs"]
mod issue331_attr;
#[path = "tests/shell/issue331_view.rs"]
mod issue331_view;
#[path = "tests/shell/k0141_selection_rule.rs"]
mod k0141_selection_rule;
#[path = "tests/shell/k0142_rule.rs"]
mod k0142_rule;
#[path = "tests/shell/k0116_box_entry_rule.rs"]
mod k0116_box_entry_rule;
#[path = "tests/shell/k_kbd_close.rs"]
mod k_kbd_close;
#[path = "tests/shell/k_live_undo.rs"]
mod k_live_undo;
#[path = "tests/shell/k_keyboard_scroll.rs"]
mod k_keyboard_scroll;
#[path = "tests/shell/k_android_enter.rs"]
mod k_android_enter;
#[path = "tests/shell/k_formula_bar_kbd.rs"]
mod k_formula_bar_kbd;
#[path = "tests/shell/k0088_title_name_tap.rs"]
mod k0088_title_name_tap;
#[path = "tests/shell/k0076_mobile_menu.rs"]
mod k0076_mobile_menu;
#[path = "tests/shell/k0078_menu_scroll_finger.rs"]
mod k0078_menu_scroll_finger;
#[path = "tests/shell/k0084_splitter_touch.rs"]
mod k0084_splitter_touch;
#[path = "tests/shell/menu_dump.rs"]
mod menu_dump_scenarios;
#[cfg(not(target_family = "wasm"))]
#[path = "tests/shell/window_menu.rs"]
mod window_menu_scenarios;
#[path = "tests/shell/ui_20261028.rs"]
mod ui_20261028;
#[path = "tests/shell/ui_20261029_align.rs"]
mod ui_20261029_align;
#[path = "tests/shell/editing_20261028.rs"]
mod editing_20261028;
#[path = "tests/shell/k0027_k0029_shape_pane.rs"]
mod k0027_k0029_shape_pane;
#[path = "tests/shell/issue365_transparency.rs"]
mod issue365_transparency;
#[path = "tests/shell/k0132_shapes.rs"]
mod k0132_shapes;
#[path = "tests/shell/k0129_rtl_caret.rs"]
mod k0129_rtl_caret;
#[path = "tests/shell/pii_check.rs"]
mod pii_check;
#[path = "tests/shell/dicom_dialog.rs"]
mod dicom_dialog;
#[path = "tests/shell/k0106_associations.rs"]
mod k0106_associations;
#[path = "tests/shell/pdf_cache_bench.rs"]
mod pdf_cache_bench;
#[path = "tests/shell/pdf_cache_redraw.rs"]
mod pdf_cache_redraw;
#[path = "tests/shell/office_picture_redraw.rs"]
mod office_picture_redraw;
#[path = "tests/shell/issue310_find_focus.rs"]
mod issue310_find_focus;
#[path = "tests/shell/k0148_binding.rs"]
mod k0148_binding;
#[path = "tests/shell/k0148_settings_window.rs"]
mod k0148_settings_window;
#[path = "tests/shell/k0150_keep_running.rs"]
mod k0150_keep_running;
#[path = "tests/shell/k0149_csv_setting.rs"]
mod k0149_csv_setting;
#[path = "tests/shell/delete_all_format.rs"]
mod delete_all_format;
#[path = "tests/shell/start_window_bars.rs"]
mod start_window_bars;
#[path = "tests/shell/grey_frames.rs"]
mod grey_frames;
#[path = "tests/shell/xlsx_picture_clip.rs"]
mod xlsx_picture_clip;
#[path = "tests/shell/narrow_touch_device.rs"]
mod narrow_touch_device;
#[path = "tests/shell/pdf_quartz_line_width.rs"]
mod pdf_quartz_line_width;
#[path = "tests/shell/k0323_sheet_scroll.rs"]
mod k0323_sheet_scroll;
#[path = "tests/shell/office_image_bench.rs"]
mod office_image_bench;
#[path = "tests/shell/registry_guard.rs"]
mod registry_guard;
#[path = "tests/shell/linux_files_guard.rs"]
mod linux_files_guard;
#[path = "tests/shell/k0068_font_memory.rs"]
mod k0068_font_memory;
#[path = "tests/shell/k0119_pdf.rs"]
mod k0119_pdf;
#[path = "tests/shell/k0293_xml_view.rs"]
mod k0293_xml_view;
#[path = "tests/shell/k0039_region.rs"]
mod k0039_region;
#[path = "tests/shell/k0111_linux_associations.rs"]
mod k0111_linux_associations;
#[path = "tests/shell/k0283_folder_access.rs"]
mod k0283_folder_access;
#[path = "tests/shell/save_as_markdown.rs"]
mod save_as_markdown;
#[path = "tests/shell/key_overlap_rule.rs"]
mod key_overlap_rule;
#[path = "tests/shell/save_failed.rs"]
mod save_failed;
#[path = "tests/shell/k0068_fixed_layout_pdf.rs"]
mod k0068_fixed_layout_pdf;
#[path = "tests/shell/k0102_safe_area_colours.rs"]
mod k0102_safe_area_colours;
#[path = "tests/shell/k0114_linux_write.rs"]
mod k0114_linux_write;
#[path = "tests/shell/k0130_local_save.rs"]
mod k0130_local_save;
#[path = "tests/shell/f002_export_destination.rs"]
mod f002_export_destination;
#[path = "tests/shell/k0111_default_app.rs"]
mod k0111_default_app;
#[path = "tests/shell/followup_20261028.rs"]
mod followup_20261028;
#[path = "tests/shell/issues64_65.rs"]
mod issues64_65;
#[path = "tests/shell/issues83.rs"]
mod issues83;
#[path = "tests/shell/settings_dropdown_mouse.rs"]
mod settings_dropdown_mouse;
#[path = "tests/shell/issue108_paste.rs"]
mod issue108_paste;
#[path = "tests/shell/issue105_editor.rs"]
mod issue105_editor;
#[path = "tests/shell/find_shortcuts.rs"]
mod find_shortcuts;
#[path = "tests/shell/native_jtd.rs"]
mod native_jtd_scenarios;
#[path = "tests/shell/file_watch.rs"]
mod file_watch_scenarios;
#[path = "tests/shell/title_file_menu.rs"]
mod title_file_menu;
#[path = "tests/shell/dropdown.rs"]
mod dropdown;
#[path = "tests/shell/panel_catalog.rs"]
mod panel_catalog;
#[path = "tests/shell/common_parts.rs"]
mod common_parts;
#[path = "tests/shell/comments_common.rs"]
mod comments_common;
#[path = "tests/shell/scenario_i18n.rs"]
mod scenario_i18n;
#[path = "tests/shell/k0129_languages.rs"]
mod k0129_languages;
#[path = "tests/shell/k0129_overflow.rs"]
mod k0129_overflow;
#[path = "tests/shell/scenario_fix.rs"]
pub(crate) mod scenario_fix;
#[path = "tests/shell/scenario_open_save.rs"]
mod scenario_open_save;
#[path = "tests/shell/issue232_signature.rs"]
mod issue232_signature;
#[path = "tests/shell/xlsx_no_styles_save.rs"]
mod xlsx_no_styles_save;
#[path = "tests/shell/scenario_menu_search.rs"]
mod scenario_menu_search;

/// Every scenario, as (name, function).
pub(crate) fn all() -> Vec<(&'static str, fn())> {
    // K0114 G01: the user's registry is read before the first scenario and after the last.
    let mut all = registry_guard::first();
    all.extend(linux_files_guard::first());
    all.extend(crate::shell::scenario_examples::all());
    all.extend(crate::native_quit_scenarios::all());
    all.extend(native_jtd_scenarios::all());
    all.extend(crate::offscreen_3d_scenarios::all());
    all.extend(crate::picture_turn_scenarios::all());
    all.extend(dialog_scenarios::all());
    all.push(("shell::submenu_viewport_fit",crate::shell::scenario::menu_viewport::run));
    all.extend(hyperlink_scenarios::all());
    all.extend(dialog_apply::all());
    all.extend(font_setup_scenarios::all());
    all.extend(ui_refinements::all());
    all.extend(issue229_law_save::all());
    all.extend(layout_refinements::all());
    all.extend(ui_followup::all());
    all.extend(issues_33_plus::all());
    all.extend(issues59_62::all());
    all.extend(issue138_ime_target::all());
    all.extend(issue202_ime_cell_move::all());
    all.extend(issue121_ime::all());
    all.extend(k0054_open_replace::all());
    all.extend(issue182_reconvert::all());
    all.extend(issue201_close_inactive::all());
    all.extend(host_scenarios::all());
    all.extend(plane16_font::all());
    all.extend(ui_script_fonts::all());
    all.extend(issue143_140::all());
    all.extend(access_key_scenarios::all());
    all.extend(issue235_pdf::all());
    all.extend(issue235_viewer::all());
    all.extend(issue292_drawing_window::all());
    all.extend(issue245_caret::all());
    all.extend(k0074_overlap_submenu::all());
    all.extend(issue245_caret_contrast::all());
    all.extend(ui_20261028::all());
    all.extend(ui_20261029_align::all());
    all.extend(editing_20261028::all());
    all.extend(k0027_k0029_shape_pane::all());
    all.extend(issue365_transparency::all());
    all.extend(k0132_shapes::all());
    all.extend(k0129_rtl_caret::all());
    all.extend(pii_check::all());
    all.extend(dicom_dialog::all());
    all.extend(k0106_associations::all());
    all.extend(pdf_cache_bench::all());
    all.extend(pdf_cache_redraw::all());
    all.extend(office_picture_redraw::all());
    all.extend(issue310_find_focus::all());
    all.extend(k0148_binding::all());
    all.extend(k0148_settings_window::all());
    all.extend(k0153_batch4::all());
    all.extend(k0150_keep_running::all());
    all.extend(k0149_csv_setting::all());
    all.extend(delete_all_format::all());
    all.extend(start_window_bars::all());
    all.extend(grey_frames::all());
    all.extend(xlsx_picture_clip::all());
    all.extend(narrow_touch_device::all());
    all.extend(pdf_quartz_line_width::all());
    all.extend(k0323_sheet_scroll::all());
    all.extend(office_image_bench::all());
    all.extend(k0068_font_memory::all());
    all.extend(k0119_pdf::all());
    all.extend(k0293_xml_view::all());
    all.extend(k0039_region::all());
    all.extend(k0111_linux_associations::all());
    all.extend(k0283_folder_access::all());
    all.extend(save_as_markdown::all());
    all.extend(key_overlap_rule::all());
    all.extend(save_failed::all());
    all.extend(k0068_fixed_layout_pdf::all());
    all.extend(k0102_safe_area_colours::all());
    all.extend(k0114_linux_write::all());
    all.extend(k0130_local_save::all());
    all.extend(f002_export_destination::all());
    all.extend(k0111_default_app::all());
    all.extend(followup_20261028::all());
    all.extend(issues64_65::all());
    all.extend(issues83::all());
    all.extend(settings_dropdown_mouse::all());
    all.extend(issue108_paste::all());
    all.extend(issue105_editor::all());
    all.extend(find_shortcuts::all());
    all.extend(file_watch_scenarios::all());
    all.extend(title_file_menu::all());
    all.extend(comments_common::all());
    all.push(("shell::dropdown_item_attributes",dropdown::run));
    all.push(("shell::toolbar_style_common_dropdown",dropdown::toolbar_style));
    all.extend(xlsx_ink_followup::all());
    all.extend(message_box_primary::all());
    all.extend(crate::shell::scenario::popup_guard_scenarios::all());
    all.extend(crate::shell::scenario::settings_dialog_scenarios::all());
    all.extend(crate::shell::scenario::toolbar_overflow_scenarios::all());
    all.extend(crate::shell::scenario::start_menu_scenarios::all());
    all.extend(toolbar_scenes_scenarios::all());
    all.extend(k0039_workbook_scenarios::all());
    all.extend(crate::shell::scenario::segment_control_ui::all());
    all.extend(common_parts::all());
    all.extend(crate::shell::scenario::input_components_rendering::all());
    all.extend(merge_workflow_scenarios::all());
    all.extend(scenario_i18n::all());
    all.extend(k0129_languages::all());
    all.extend(k0129_overflow::all());
    all.extend(scenario_fix::all());
    all.extend(scenario_open_save::all());
    all.extend(issue232_signature::all());
    all.extend(xlsx_no_styles_save::all());
    all.extend(crate::shell::scenario_menus::all());
    all.extend(scenario_menu_search::all());
    all.extend(menu_layout_scenarios::all());
    all.extend(menus_20261109_scenarios::all());
    all.extend(menus_20261112_scenarios::all());
    all.extend(menus_20261114_scenarios::all());
    all.extend(k0061_narrow_scenarios::all());
    all.extend(k0113_touch_mode::all());
    all.extend(k0113_sizes::all());
    all.extend(issue358_export_scenarios::all());
    all.extend(k0140_candidate_rect::all());
    all.extend(k0140_docx_shape::all());
    all.extend(mobile_touch_batch2::all());
    all.extend(mobile_touch_batch3::all());
    #[cfg(feature = "momentum-tuning")]
    all.extend(momentum_params_reach::all());
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    all.extend(linux_window_memory::all());
    all.extend(narrow_page_fit::all());
    all.extend(pdf_page_fit::all());
    all.extend(mobile_touch_batch::all());
    all.extend(issue205_qat::all());
    all.extend(limits_nested_tables::all());
    all.extend(issue104_preview::all());
    all.extend(k0113_hit::all());
    all.extend(k0067_back_to_start_scenarios::all());
    all.extend(k0089_formula_bar_bottom::all());
    all.extend(k0081_narrow_title_icon::all());
    all.extend(k0128_back_arrow_mobile_only::all());
    all.extend(k0323_positioned_save::all());
    all.extend(k0080_narrow_statusbar::all());
    all.extend(k0087_mobile_menus::all());
    all.extend(k0125_update_log::all());
    all.extend(k0134_child_dialogs::all());
    all.extend(k0134_controls_press::all());
    all.extend(issue347_password::all());
    all.extend(issue352_password::all());
    all.extend(issue353_cascade::all());
    all.extend(issue310_find_escape::all());
    all.extend(kbd_hide_commits_ime::all());
    all.extend(k0140_ime_commit_on_focus::all());
    all.extend(k0140_double_commit::all());
    all.extend(k0140_late_commit::all());
    all.extend(k0138_markdown::all());
    all.extend(k0138_ai_panel::all());
    all.extend(issue331_attr::all());
    all.extend(issue331_view::all());
    all.extend(k0141_selection_rule::all());
    all.extend(k0142_rule::all());
    all.extend(k0116_box_entry_rule::all());
    all.extend(k0116_text_handles::all());
    all.extend(k_kbd_close::all());
    all.extend(k_live_undo::all());
    all.extend(k_keyboard_scroll::all());
    all.extend(k_android_enter::all());
    all.extend(k_formula_bar_kbd::all());
    all.extend(k0088_title_name_tap::all());
    all.extend(k0076_mobile_menu::all());
    all.extend(k0078_menu_scroll_finger::all());
    all.extend(k0084_splitter_touch::all());
    all.extend(k0064_keyboard_toolbar_scenarios::all());
    all.extend(k0065_touch_scroll::all());
    all.extend(ios_edit_marks::all());
    all.extend(k0066_emoji::all());
    all.extend(touch_gesture_scenarios::all());
    all.extend(k0034_rest_scenarios::all());
    all.extend(menu_every_item_scenarios::all());
    all.extend(menu_contexts_scenarios::all());
    all.extend(sidebars_scenarios::all());
    all.extend(issue295_word_count::all());
    all.extend(issue234_backspace_pages::all());
    all.extend(crate::shell::scenario::title_buttons_scenarios::all());
    all.extend(bar_keys_scenarios::all());
    all.extend(access_key_menus_scenarios::all());
    all.extend(k0070_access_keys::all());
    all.extend(menu_dump_scenarios::all());
    #[cfg(not(target_family = "wasm"))]
    all.extend(window_menu_scenarios::all());
    all.extend(crate::pptx_scenarios::all());
    for (_, driver) in crate::shell::format::drivers() {
        all.extend(driver.scenarios());
    }
    // The document's layout checks that export a page stay in the app (tasks/doc/crate-split-plan.md, 15.2).
    all.extend(shared_equation_editor::all());
    #[cfg(not(windows))]
    all.extend(crate::docx_layout_tests::all());
    #[cfg(not(windows))]
    all.extend(crate::docx_layout_tests_grid::all());
    #[cfg(target_os = "macos")]
    all.extend(crate::xlsx_corpus_report::all());
    #[cfg(target_os = "macos")]
    all.extend(crate::xlsx_issue189::all());
    #[cfg(all(any(target_os = "macos", target_os = "linux"), feature = "scenarios"))]
    {
        all.extend(crate::export_print::export_print_tests::all());
    }
    all.extend(registry_guard::last());
    all.extend(linux_files_guard::last());
    all
}

/// Unfixed bug scenarios (corpus_report), skipped in normal `cargo test` and
/// run with `--ignored` or `--include-ignored`.
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    let mut out: Vec<(&'static str, fn())> = vec![("shell::dump_all_right_panels", panel_catalog::dump_all_right_panels)];
    out.extend(k0129_languages::ignored());
    out.extend(delete_all_format::ignored());
    out.extend(mobile_touch_batch::ignored());
    out.extend(mobile_touch_batch3::ignored());
    #[cfg(feature = "momentum-tuning")]
    out.extend(momentum_params_reach::ignored());
    out.extend(k0129_overflow::ignored());
    out.extend(limits_nested_tables::ignored());
    out.extend(ui_followup::ignored());
    out.extend(issue234_backspace_pages::ignored());
    out.extend(issue104_preview::ignored());
    out.extend(menu_every_item_scenarios::ignored());
    out.extend(grey_frames::ignored());
    out.extend(issue295_word_count::ignored());
    out.extend(k0073_long_press::ignored());
    out.extend(k0116_text_handles::ignored());
    out.extend(k0068_fixed_layout_pdf::ignored());
    out.extend(k0089_formula_bar_bottom::ignored());
    out.extend(k0081_narrow_title_icon::ignored());
    out.extend(k0080_narrow_statusbar::ignored());
    out.extend(k0087_mobile_menus::ignored());
    out.extend(k0125_update_log::ignored());
    out.extend(issue347_password::ignored());
    out.extend(issue352_password::ignored());
    out.extend(issue353_cascade::ignored());
    out.extend(issue310_find_escape::ignored());
    out.extend(kbd_hide_commits_ime::ignored());
    out.extend(k0140_ime_commit_on_focus::ignored());
    out.extend(issue331_attr::ignored());
    out.extend(issue331_view::ignored());
    out.extend(k0141_selection_rule::ignored());
    out.extend(k0142_rule::ignored());
    out.extend(k0116_box_entry_rule::ignored());
    out.extend(k_kbd_close::ignored());
    out.extend(k_live_undo::ignored());
    out.extend(k_keyboard_scroll::ignored());
    out.extend(k_android_enter::ignored());
    out.extend(k_formula_bar_kbd::ignored());
    out.extend(k0088_title_name_tap::ignored());
    out.extend(k0076_mobile_menu::ignored());
    out.extend(k0078_menu_scroll_finger::ignored());
    out.extend(k0084_splitter_touch::ignored());
    out.extend(crate::pptx_scenarios::ignored());
    for (_, driver) in crate::shell::format::drivers() {
        out.extend(driver.ignored_scenarios());
    }
    #[cfg(not(windows))]
    out.extend(crate::docx_layout_tests::ignored());
    #[cfg(all(any(target_os = "macos", target_os = "linux"), feature = "scenarios"))]
    out.extend(crate::export_print::export_print_tests::ignored());
    #[cfg(not(windows))]
    out.extend(crate::docx_layout_tests_grid::ignored());
    #[cfg(target_os = "macos")]
    out.extend(crate::xlsx_corpus_report::ignored());
    out
}

