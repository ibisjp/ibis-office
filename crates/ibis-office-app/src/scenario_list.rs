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
#[path = "tests/shell/k0215_rows_everywhere.rs"]
mod k0215_rows_everywhere;
#[path = "tests/shell/k0145_same_heights.rs"]
mod k0145_same_heights;
#[path = "tests/shell/k0237_stacked_latin.rs"]
mod k0237_stacked_latin;
#[path = "tests/shell/host.rs"]
mod host_scenarios;
#[path = "tests/shell/font_setup.rs"]
mod font_setup_scenarios;
#[path = "tests/shell/issue257_mj_setup.rs"]
mod issue257_mj_setup;
#[path = "tests/shell/issue257_about_licenses.rs"]
mod issue257_about_licenses;
#[path = "tests/shell/shared_equation_editor.rs"]
mod shared_equation_editor;
#[path = "tests/shell/hyperlinks.rs"]
mod hyperlink_scenarios;
#[path = "tests/shell/sidebars.rs"]
mod sidebars_scenarios;
#[path = "tests/shell/k0228_panel_keys.rs"]
mod k0228_panel_keys;
#[path = "tests/shell/k0235_chart_data_menu.rs"]
mod k0235_chart_data_menu;
#[path = "tests/shell/k0160_youtube26.rs"]
mod k0160_youtube26;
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
#[path = "tests/shell/k0187_windows.rs"]
mod k0187_windows;
#[path = "tests/shell/issues59_62.rs"]
mod issues59_62;
#[path = "tests/shell/k0170_recent_files.rs"]
mod k0170_recent_files;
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
#[path = "tests/shell/copy_picture_fonts.rs"]
mod copy_picture_fonts;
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
#[path = "tests/shell/android_first_release.rs"]
mod android_first_release;
#[path = "tests/shell/autorecover_names.rs"]
mod autorecover_names;
#[path = "tests/shell/issue405_redaction_ui.rs"]
mod issue405_redaction_ui;
#[path = "tests/shell/issue434_locale_defaults.rs"]
mod issue434_locale_defaults;
#[path = "tests/shell/issue437_polish_l10n.rs"]
mod issue437_polish_l10n;
#[path = "tests/shell/issue235_viewer.rs"]
mod issue235_viewer;
#[path = "tests/shell/k0200_save_progress.rs"]
mod k0200_save_progress;
#[path = "tests/shell/issue292_drawing_window.rs"]
mod issue292_drawing_window;
#[path = "tests/shell/issue292_stencil_preview.rs"]
mod issue292_stencil_preview;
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
#[path = "tests/shell/realistic_input.rs"]
mod realistic_input;
#[path = "tests/shell/k0140_box_composing.rs"]
mod k0140_box_composing;
#[path = "tests/shell/k0140_docx_shape.rs"]
mod k0140_docx_shape;
#[path = "tests/shell/mobile_touch_batch2.rs"]
mod mobile_touch_batch2;
#[path = "tests/shell/mobile_touch_batch3.rs"]
mod mobile_touch_batch3;
#[path = "tests/shell/k0239_focus.rs"]
mod k0239_focus;
#[path = "tests/shell/k0169_tab_fields.rs"]
mod k0169_tab_fields;
#[path = "tests/shell/issue406_tab_blur_commit.rs"]
mod issue406_tab_blur_commit;
#[path = "tests/shell/k0264_icon_button_toast.rs"]
mod k0264_icon_button_toast;
#[path = "tests/shell/k0267_tab_file_name_menu.rs"]
mod k0267_tab_file_name_menu;
#[path = "tests/shell/k0269_mobile_tablet_tabs.rs"]
mod k0269_mobile_tablet_tabs;
#[path = "tests/shell/k0229_panel_close.rs"]
mod k0229_panel_close;
#[path = "tests/shell/k0222_panel_close.rs"]
mod k0222_panel_close;
#[path = "tests/shell/k0247_k0251_right_pane_print.rs"]
mod k0247_k0251_right_pane_print;
#[path = "tests/shell/k0245_k0246_print_dialogs.rs"]
mod k0245_k0246_print_dialogs;
#[cfg(feature = "momentum-tuning")]
#[path = "tests/shell/momentum_params_reach.rs"]
mod momentum_params_reach;
#[path = "tests/shell/k0156_scroll_physics.rs"]
mod k0156_scroll_physics;
#[path = "tests/shell/mac_hbounce.rs"]
mod mac_hbounce;
#[path = "tests/shell/k0152_pressed_colour.rs"]
mod k0152_pressed_colour;
#[path = "tests/shell/k0230_image_drop.rs"]
mod k0230_image_drop;
#[path = "tests/shell/k0303_photo_orientation.rs"]
mod k0303_photo_orientation;
#[path = "tests/shell/k0304_drawn_once.rs"]
mod k0304_drawn_once;
#[path = "tests/shell/k0242_map_chart.rs"]
mod k0242_map_chart;
#[path = "tests/shell/issue252_vba_phase1.rs"]
mod issue252_vba_phase1;
#[path = "tests/shell/issue252_vba_phase2.rs"]
mod issue252_vba_phase2;
#[path = "tests/shell/issue252_vba_phase3.rs"]
mod issue252_vba_phase3;
#[path = "tests/shell/issue252_macro_ranges.rs"]
mod issue252_macro_ranges;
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
#[path = "tests/shell/kept_file_band.rs"]
mod kept_file_band;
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
#[path = "tests/shell/k0294_menu_words.rs"]
mod k0294_menu_words;
#[path = "tests/shell/k0282_markdown_split.rs"]
mod k0282_markdown_split;
#[path = "tests/shell/k0286_style_menu.rs"]
mod k0286_style_menu;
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
#[path = "tests/shell/issue466_alt_tab_menu_bar.rs"]
mod issue466_alt_tab_menu_bar;
#[path = "tests/shell/issue234_backspace_pages.rs"]
mod issue234_backspace_pages;
#[path = "tests/shell/issue245_caret_contrast.rs"]
mod issue245_caret_contrast;
#[path = "tests/shell/issue473_auto_text_colour.rs"]
mod issue473_auto_text_colour;
#[path = "tests/shell/issue480_paste_table_as_picture.rs"]
mod issue480_paste_table_as_picture;
#[path = "tests/shell/issue295_word_count.rs"]
mod issue295_word_count;
#[path = "tests/shell/k0074_overlap_submenu.rs"]
mod k0074_overlap_submenu;
#[path = "tests/shell/k0073_long_press.rs"]
mod k0073_long_press;
#[path = "tests/shell/issue387_formats.rs"]
mod issue387_formats;
#[path = "tests/shell/k0116_text_handles.rs"]
mod k0116_text_handles;
#[path = "tests/shell/k0089_formula_bar_bottom.rs"]
mod k0089_formula_bar_bottom;
#[path = "tests/shell/k0081_narrow_title_icon.rs"]
mod k0081_narrow_title_icon;
#[path = "tests/shell/k0128_back_arrow_mobile_only.rs"]
mod k0128_back_arrow_mobile_only;
#[path = "tests/shell/k0133_back_and_splash.rs"]
mod k0133_back_and_splash;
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
#[path = "tests/shell/find_replace_key.rs"]
mod find_replace_key;
#[path = "tests/shell/issue458_find_newline_other_screens.rs"]
mod issue458_find_newline_other_screens;
#[path = "tests/shell/issue353_cascade.rs"]
mod issue353_cascade;
#[path = "tests/shell/issue352_password.rs"]
mod issue352_password;
#[path = "tests/shell/k0401_secret_fields.rs"]
mod k0401_secret_fields;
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
#[path = "tests/shell/k0168_ime_complete.rs"]
mod k0168_ime_complete;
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
#[path = "tests/shell/k0167_unturnable.rs"]
mod k0167_unturnable;
#[path = "tests/shell/k0142_gestures.rs"]
mod k0142_gestures;
#[path = "tests/shell/issue478_line_adjust.rs"]
mod issue478_line_adjust;
#[path = "tests/shell/issue479_aspect_lock.rs"]
mod issue479_aspect_lock;
#[path = "tests/docx/issue485_indent_units.rs"]
mod issue485_indent_units;
#[path = "tests/shell/k0142_cursor_places.rs"]
mod k0142_cursor_places;
#[path = "tests/shell/k0116_box_entry_rule.rs"]
mod k0116_box_entry_rule;
#[path = "tests/shell/k_kbd_close.rs"]
mod k_kbd_close;
#[path = "tests/shell/k0162_dialog_close_keyboard.rs"]
mod k0162_dialog_close_keyboard;
#[path = "tests/shell/k0166_touch_reorder.rs"]
mod k0166_touch_reorder;
#[path = "tests/shell/k_live_undo.rs"]
mod k_live_undo;
#[path = "tests/xlsx/issue372_pixels.rs"]
mod issue372_pixels;
#[path = "tests/xlsx/issue372_entries.rs"]
mod issue372_entries;
#[path = "tests/xlsx/issue429_entries.rs"]
mod issue429_entries;
#[path = "tests/xlsx/k0179_t12_outputs.rs"]
mod k0179_t12_outputs;
#[path = "tests/shell/k0435_replaced_typeface.rs"]
mod k0435_replaced_typeface;
#[path = "tests/shell/k0375_phone_sideways.rs"]
mod k0375_phone_sideways;
#[path = "tests/shell/k0376_caret_after_redo.rs"]
mod k0376_caret_after_redo;
#[path = "tests/shell/k0377_android_small_faults.rs"]
mod k0377_android_small_faults;
#[path = "tests/shell/k0456_drawn_shape_paste.rs"]
mod k0456_drawn_shape_paste;
#[path = "tests/shell/k0457_cut_picture_paste.rs"]
mod k0457_cut_picture_paste;
#[path = "tests/shell/k0426_answers_while_opening.rs"]
mod k0426_answers_while_opening;
#[path = "tests/shell/k0426_composing_while_read_again.rs"]
mod k0426_composing_while_read_again;
#[path = "tests/shell/k0411_deleted_objects_on_the_screen.rs"]
mod k0411_deleted_objects_on_the_screen;
#[path = "tests/shell/issue502_picture_fill_on_screen.rs"]
mod issue502_picture_fill_on_screen;
#[path = "tests/shell/k0435_replaced_fonts_are_drawn.rs"]
mod k0435_replaced_fonts_are_drawn;
#[path = "tests/shell/issue350_undo.rs"]
mod issue350_undo_scenarios;
#[path = "tests/shell/k_typing_room.rs"]
mod k_typing_room;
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
#[path = "tests/shell/issue435_d4_shown_shortcut.rs"]
mod issue435_d4_shown_shortcut;
#[path = "tests/shell/k0078_menu_scroll_finger.rs"]
mod k0078_menu_scroll_finger;
#[path = "tests/shell/k0084_splitter_touch.rs"]
mod k0084_splitter_touch;
#[path = "tests/shell/k0131_swipe_bars.rs"]
mod k0131_swipe_bars;
#[path = "tests/shell/issue382_trackpad.rs"]
mod issue382_trackpad;
#[path = "tests/shell/k0113_platform_table.rs"]
mod k0113_platform_table;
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
#[path = "tests/shell/k0180_numeric_undo.rs"]
mod k0180_numeric_undo;
#[path = "tests/shell/issue367_paste_screens.rs"]
mod issue367_paste_screens;
#[path = "tests/shell/k0252_picture_copy_paste.rs"]
mod k0252_picture_copy_paste;
#[path = "tests/shell/k0252_picture_copy_paste_touch.rs"]
mod k0252_picture_copy_paste_touch;
#[path = "tests/shell/k0132_shapes.rs"]
mod k0132_shapes;
#[path = "tests/shell/issue366_shape_click.rs"]
mod issue366_shape_click;
#[path = "tests/shell/k0129_cs_style.rs"]
mod k0129_cs_style;
#[path = "tests/shell/k0129_glyph_order.rs"]
mod k0129_glyph_order;
#[path = "tests/shell/k0129_rtl_caret.rs"]
mod k0129_rtl_caret;
#[path = "tests/shell/renamed_runner.rs"]
mod renamed_runner;
#[path = "tests/shell/pii_check.rs"]
mod pii_check;
#[path = "tests/shell/dicom_dialog.rs"]
mod dicom_dialog;
#[path = "tests/shell/k0216_dicom.rs"]
mod k0216_dicom;
#[path = "tests/shell/issue246_rest.rs"]
mod issue246_rest;
#[path = "tests/shell/issue418_load_notices.rs"]
mod issue418_load_notices;
#[path = "tests/xlsx/issue418_lazy_rows.rs"]
mod issue418_lazy_rows;
#[path = "tests/xlsx/issue418_staged_window.rs"]
mod issue418_staged_window;
#[path = "tests/shell/issue374_zip.rs"]
mod issue374_zip;
#[path = "tests/shell/k0106_associations.rs"]
mod k0106_associations;
#[path = "tests/shell/k0238_settings_assoc_fit.rs"]
mod k0238_settings_assoc_fit;
#[path = "tests/shell/pdf_cache_bench.rs"]
mod pdf_cache_bench;
#[path = "tests/shell/pdf_cache_redraw.rs"]
mod pdf_cache_redraw;
#[path = "tests/shell/picture_left_the_atlas.rs"]
mod picture_left_the_atlas;
#[path = "tests/shell/office_picture_redraw.rs"]
mod office_picture_redraw;
#[path = "tests/shell/issue384_picture_redraw.rs"]
mod issue384_picture_redraw;
#[path = "tests/shell/pptx_page_flicker.rs"]
mod pptx_page_flicker;
#[path = "tests/shell/k0254_svg_slide_flicker.rs"]
mod k0254_svg_slide_flicker;
#[path = "tests/shell/issue310_find_focus.rs"]
mod issue310_find_focus;
#[path = "tests/shell/issue392_typing.rs"]
mod issue392_typing;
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
#[path = "tests/shell/issue460_read_only_recommended.rs"]
mod issue460_read_only_recommended;
#[path = "tests/shell/issue459_desktop_bars_on_top.rs"]
mod issue459_desktop_bars_on_top;
#[path = "tests/shell/pdf_quartz_line_width.rs"]
mod pdf_quartz_line_width;
#[path = "tests/shell/k0323_sheet_scroll.rs"]
mod k0323_sheet_scroll;
#[path = "tests/shell/k0401_sheet_scroll.rs"]
mod k0401_sheet_scroll;
#[path = "tests/shell/office_image_bench.rs"]
mod office_image_bench;
#[path = "tests/shell/registry_guard.rs"]
mod registry_guard;
#[path = "tests/shell/linux_files_guard.rs"]
mod linux_files_guard;
#[path = "tests/shell/k0068_font_memory.rs"]
pub(crate) mod k0068_font_memory;
#[path = "tests/shell/k0273_metrics.rs"]
mod k0273_metrics;
#[path = "tests/shell/k0119_pdf.rs"]
mod k0119_pdf;
#[path = "tests/shell/k0119_screens.rs"]
mod k0119_screens;
#[path = "tests/shell/k0324_index_after_reading.rs"]
mod k0324_index_after_reading;
#[path = "tests/shell/k0301_android_first_edition.rs"]
mod k0301_android_first_edition;
#[path = "tests/shell/k0293_xml_view.rs"]
mod k0293_xml_view;
#[path = "tests/shell/k0039_region.rs"]
mod k0039_region;
#[path = "tests/shell/issue454_decimal_separator.rs"]
mod issue454_decimal_separator;
#[path = "tests/shell/issue454_number_region.rs"]
mod issue454_number_region;
#[path = "tests/shell/k0111_linux_associations.rs"]
mod k0111_linux_associations;
#[path = "tests/shell/k0189_open_list.rs"]
mod k0189_open_list;
#[path = "tests/shell/k0283_folder_access.rs"]
mod k0283_folder_access;
#[path = "tests/shell/k0194_ai_tools.rs"]
mod k0194_ai_tools;
#[path = "tests/shell/k0158_ai_tools.rs"]
mod k0158_ai_tools;
#[path = "tests/shell/issue390_pptx_layout.rs"]
mod issue390_pptx_layout;
#[path = "tests/shell/k0202_vsdx_menus.rs"]
mod k0202_vsdx_menus;
#[path = "tests/shell/k0204_k0205_vsdx.rs"]
mod k0204_k0205_vsdx;
#[path = "tests/shell/k0230_vsdx_picture.rs"]
mod k0230_vsdx_picture;
#[path = "tests/shell/k0274_visio_pictures.rs"]
mod k0274_visio_pictures;
#[path = "tests/shell/k0214_stage0_tab_document.rs"]
mod k0214_stage0_tab_document;
#[path = "tests/shell/k0214_stage1_tabs.rs"]
mod k0214_stage1_tabs;
#[path = "tests/shell/k0214_stage2b_drag.rs"]
mod k0214_stage2b_drag;
#[path = "tests/shell/k0256_tab_bar_popup_menu.rs"]
mod k0256_tab_bar_popup_menu;
#[path = "tests/shell/k0257_unified_tab_drag.rs"]
mod k0257_unified_tab_drag;
#[path = "tests/shell/issue417_a11y_panel.rs"]
mod issue417_a11y_panel;
#[path = "tests/shell/k0325_scrollbar_under.rs"]
mod k0325_scrollbar_under;
#[path = "tests/shell/k0258_ctrl_tab_window_list.rs"]
mod k0258_ctrl_tab_window_list;
#[path = "tests/shell/k0262_gemini_roundtrip.rs"]
mod k0262_gemini_roundtrip;
#[path = "tests/shell/k0263_ai_tool_declarations.rs"]
mod k0263_ai_tool_declarations;
#[path = "tests/shell/save_as_markdown.rs"]
mod save_as_markdown;
#[path = "tests/shell/save_format_by_name.rs"]
mod save_format_by_name;
#[path = "tests/shell/k0173_foreign_name_save.rs"]
mod k0173_foreign_name_save;
#[path = "tests/shell/k0260_eml_ui.rs"]
mod k0260_eml_ui;
#[path = "tests/pptx/k0265_master_bg_alpha.rs"]
mod k0265_master_bg_alpha;
#[path = "tests/pptx/issue453_prompts.rs"]
mod issue453_prompts;
#[path = "tests/pptx/issue481_view_only_guides_prompts.rs"]
mod issue481_view_only_guides_prompts;
#[path = "tests/shell/issue450_cmyk_inserted.rs"]
mod issue450_cmyk_inserted;
#[path = "tests/shell/issue447_448_452_menus.rs"]
mod issue447_448_452_menus;
#[path = "tests/shell/issue377_wpd.rs"]
mod issue377_wpd;
#[path = "tests/shell/k0289_tab_shrink.rs"]
mod k0289_tab_shrink;
#[path = "tests/shell/k0293_open_in_ichitaro.rs"]
mod k0293_open_in_ichitaro;
#[path = "tests/shell/k0283_menu_layout.rs"]
mod k0283_menu_layout;
#[path = "tests/shell/k0283_menu_dispatch.rs"]
mod k0283_menu_dispatch;
#[path = "tests/shell/k0221_compress.rs"]
mod k0221_compress;
#[path = "tests/shell/k0221_action_bar.rs"]
mod k0221_action_bar;
#[path = "tests/shell/key_overlap_rule.rs"]
mod key_overlap_rule;
#[path = "tests/shell/save_failed.rs"]
mod save_failed;
#[path = "tests/shell/k0068_fixed_layout_pdf.rs"]
mod k0068_fixed_layout_pdf;
#[path = "tests/shell/k0276_export_keeps_pages.rs"]
mod k0276_export_keeps_pages;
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
#[path = "tests/shell/k0208_emacs_keys.rs"]
mod k0208_emacs_keys;
#[path = "tests/shell/k0210_dock_windows.rs"]
mod k0210_dock_windows;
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
#[path = "tests/shell/native_oasys.rs"]
mod native_oasys_scenarios;
#[path = "tests/shell/file_watch.rs"]
mod file_watch_scenarios;
#[path = "tests/shell/k0234_filter_reload.rs"]
mod k0234_filter_reload;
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
#[path = "tests/shell/issue385_bullets.rs"]
mod issue385_bullets;
#[path = "tests/shell/issue66_emoji_pitch.rs"]
mod issue66_emoji_pitch;
#[path = "tests/shell/k0188_markdown.rs"]
mod k0188_markdown;
#[path = "tests/shell/issue421_extended_markdown.rs"]
mod issue421_extended_markdown;
#[path = "tests/shell/issue286_callouts.rs"]
mod issue286_callouts;
#[path = "tests/shell/issue404_marp_open.rs"]
mod issue404_marp_open;
#[path = "tests/shell/k0284_marp_save_loss.rs"]
mod k0284_marp_save_loss;
#[path = "tests/shell/issue397_math_on_screen.rs"]
mod issue397_math_on_screen;
#[path = "tests/shell/k0129_overflow.rs"]
mod k0129_overflow;
#[path = "tests/shell/issue455_altgr.rs"]
mod issue455_altgr;
#[path = "tests/shell/issue456_table_cells.rs"]
mod issue456_table_cells;
#[path = "tests/shell/issue431_zoom_base.rs"]
mod issue431_zoom_base;
#[path = "tests/shell/issue471_dark_page_setting.rs"]
mod issue471_dark_page_setting;
#[path = "tests/shell/issue470_zoom_anchor.rs"]
mod issue470_zoom_anchor;
#[path = "tests/shell/k0297_superscript_key.rs"]
mod k0297_superscript_key;
#[path = "tests/shell/k0298_big_pictures.rs"]
mod k0298_big_pictures;
#[path = "tests/vba_dll.rs"]
pub(crate) mod vba_dll;
#[path = "tests/shell/issue252_vba_text_open_local.rs"]
mod issue252_vba_text_open_local;
#[path = "tests/shell/issue493_clipboard_alpha.rs"]
mod issue493_clipboard_alpha;
#[path = "tests/shell/issue491_theme_fonts_language.rs"]
mod issue491_theme_fonts_language;
#[path = "tests/shell/issue477_region_currency.rs"]
mod issue477_region_currency;
#[path = "tests/shell/issue119_ods_editing_speed.rs"]
mod issue119_ods_editing_speed;
#[path = "tests/shell/issue464_hidden_lines.rs"]
mod issue464_hidden_lines;
#[path = "tests/shell/issue465_pinch_master_picture.rs"]
mod issue465_pinch_master_picture;
#[path = "tests/shell/issue489_callout_text.rs"]
mod issue489_callout_text;
#[path = "tests/shell/issue490_fullscreen_title_inset.rs"]
mod issue490_fullscreen_title_inset;
#[path = "tests/shell/issue461_rtl_visual_perf.rs"]
mod issue461_rtl_visual_perf;
#[path = "tests/shell/issue461_rest.rs"]
mod issue461_rest;
#[path = "tests/shell/issue400_ea_fallback.rs"]
mod issue400_ea_fallback;
#[cfg(windows)]
#[path = "tests/shell/issue443_shell_new.rs"]
mod issue443_shell_new;
#[path = "tests/shell/issue445_front.rs"]
mod issue445_front;
#[path = "tests/shell/k0190_k0191_window_size.rs"]
mod k0190_k0191_window_size;
#[path = "tests/shell/k0233_window_state.rs"]
mod k0233_window_state;
#[path = "tests/shell/issue424_start_window_size.rs"]
mod issue424_start_window_size;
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
    all.extend(native_oasys_scenarios::all());
    all.extend(crate::offscreen_3d_scenarios::all());
    all.extend(crate::picture_turn_scenarios::all());
    all.extend(k0073_long_press::all());
    all.extend(issue387_formats::all());
    all.extend(dialog_scenarios::all());
    all.extend(k0145_same_heights::all());
    all.extend(k0237_stacked_latin::all());
    all.push(("shell::submenu_viewport_fit",crate::shell::scenario::menu_viewport::run));
    all.extend(hyperlink_scenarios::all());
    all.extend(dialog_apply::all());
    all.extend(k0215_rows_everywhere::all());
    all.extend(font_setup_scenarios::all());
    all.extend(issue257_mj_setup::all());
    all.extend(issue257_about_licenses::all());
    all.extend(ui_refinements::all());
    all.extend(issue229_law_save::all());
    all.extend(layout_refinements::all());
    all.extend(ui_followup::all());
    all.extend(issues_33_plus::all());
    all.extend(k0187_windows::all());
    all.extend(issues59_62::all());
    all.extend(k0170_recent_files::all());
    all.extend(issue138_ime_target::all());
    all.extend(issue202_ime_cell_move::all());
    all.extend(issue121_ime::all());
    all.extend(k0054_open_replace::all());
    all.extend(issue182_reconvert::all());
    all.extend(issue201_close_inactive::all());
    all.extend(host_scenarios::all());
    all.extend(copy_picture_fonts::all());
    all.extend(plane16_font::all());
    all.extend(ui_script_fonts::all());
    all.extend(issue143_140::all());
    all.extend(access_key_scenarios::all());
    all.extend(issue235_pdf::all());
    all.extend(android_first_release::all());
    all.extend(autorecover_names::all());
    all.extend(issue405_redaction_ui::all());
    all.extend(issue434_locale_defaults::all());
    all.extend(issue437_polish_l10n::all());
    all.extend(issue235_viewer::all());
    all.extend(k0200_save_progress::all());
    all.extend(issue292_drawing_window::all());
    all.extend(issue292_stencil_preview::all());
    all.extend(issue245_caret::all());
    all.extend(k0074_overlap_submenu::all());
    all.extend(issue245_caret_contrast::all());
    all.extend(issue473_auto_text_colour::all());
    all.extend(issue480_paste_table_as_picture::all());
    all.extend(ui_20261028::all());
    all.extend(ui_20261029_align::all());
    all.extend(editing_20261028::all());
    all.extend(k0027_k0029_shape_pane::all());
    all.extend(issue365_transparency::all());
    all.extend(k0180_numeric_undo::all());
    all.extend(issue367_paste_screens::all());
    all.extend(k0247_k0251_right_pane_print::all());
    all.extend(k0252_picture_copy_paste::all());
    all.extend(k0252_picture_copy_paste_touch::all());
    all.extend(k0245_k0246_print_dialogs::all());
    all.extend(k0132_shapes::all());
    all.extend(issue366_shape_click::all());
    all.extend(k0129_rtl_caret::all());
    all.extend(k0129_glyph_order::all());
    all.extend(k0129_cs_style::all());
    all.extend(renamed_runner::all());
    all.extend(pii_check::all());
    all.extend(dicom_dialog::all());
    // #246 the rest (tasks/doc/test-design/issue-246-rest.md): FHIR export, the receipt master, the medical data check, the DICOM profile.
    all.extend(issue246_rest::all());
    all.extend(k0216_dicom::all());
    all.extend(issue418_load_notices::all());
    all.extend(issue418_lazy_rows::all());
    all.extend(issue418_staged_window::all());
    all.extend(issue374_zip::all());
    all.extend(k0106_associations::all());
    all.extend(k0238_settings_assoc_fit::all());
    all.extend(pdf_cache_bench::all());
    all.extend(pdf_cache_redraw::all());
    all.extend(office_picture_redraw::all());
    all.extend(picture_left_the_atlas::all());
    all.extend(issue384_picture_redraw::all());
    all.extend(pptx_page_flicker::all());
    all.extend(k0254_svg_slide_flicker::all());
    all.extend(issue310_find_focus::all());
    all.extend(issue392_typing::all());
    all.extend(k0148_binding::all());
    all.extend(k0148_settings_window::all());
    all.extend(k0152_pressed_colour::all());
    all.extend(k0230_image_drop::all());
    all.extend(k0303_photo_orientation::all());
    all.extend(k0304_drawn_once::all());
    all.extend(k0153_batch4::all());
    all.extend(k0150_keep_running::all());
    all.extend(k0149_csv_setting::all());
    all.extend(delete_all_format::all());
    all.extend(start_window_bars::all());
    all.extend(grey_frames::all());
    all.extend(xlsx_picture_clip::all());
    all.extend(narrow_touch_device::all());
    all.extend(issue460_read_only_recommended::all());
    all.extend(issue459_desktop_bars_on_top::all());
    all.extend(pdf_quartz_line_width::all());
    all.extend(k0323_sheet_scroll::all());
    all.extend(k0401_sheet_scroll::all());
    all.extend(office_image_bench::all());
    all.extend(k0068_font_memory::all());
    all.extend(k0273_metrics::all());
    all.extend(k0119_pdf::all());
    all.extend(k0119_screens::all());
    all.extend(k0293_xml_view::all());
    all.extend(k0301_android_first_edition::all());
    all.extend(k0039_region::all());
    all.extend(issue454_decimal_separator::all());
    all.extend(issue454_number_region::all());
    all.extend(k0111_linux_associations::all());
    all.extend(k0283_folder_access::all());
    all.extend(k0194_ai_tools::all());
    all.extend(k0158_ai_tools::all());
    all.extend(issue390_pptx_layout::all());
    all.extend(k0202_vsdx_menus::all());
    all.extend(k0204_k0205_vsdx::all());
    all.extend(k0230_vsdx_picture::all());
    all.extend(k0214_stage0_tab_document::all());
    all.extend(k0214_stage1_tabs::all());
    all.extend(k0214_stage2b_drag::all());
    all.extend(k0256_tab_bar_popup_menu::all());
    all.extend(k0257_unified_tab_drag::all());
    all.extend(issue417_a11y_panel::all());
    all.extend(k0325_scrollbar_under::all());
    all.extend(k0258_ctrl_tab_window_list::all());
    all.extend(k0262_gemini_roundtrip::all());
    all.extend(k0263_ai_tool_declarations::all());
    all.extend(crate::shell::scenario::k0194_ai_reach_scenarios::all());
    all.extend(crate::shell::scenario::k0195_web_search_scenarios::all());
    all.extend(crate::shell::scenario::k0196_ai_new_document_scenarios::all());
    all.extend(crate::shell::scenario::k0206_send_limit_scenarios::all());
    all.extend(crate::shell::scenario::k0248_tool_limit_scenarios::all());
    all.extend(crate::shell::scenario::k0212_host_folder_scenarios::all());
    all.extend(crate::shell::scenario::k0207_ai_panel_look_scenarios::all());
    all.extend(crate::shell::scenario::k0249_ai_panel_hide_and_plus_scenarios::all());
    all.extend(save_as_markdown::all());
    all.extend(save_format_by_name::all());
    all.extend(k0173_foreign_name_save::all());
    all.extend(k0260_eml_ui::all());
    all.extend(k0265_master_bg_alpha::all());
    all.extend(issue453_prompts::all());
    all.extend(issue481_view_only_guides_prompts::all());
    all.extend(issue450_cmyk_inserted::all());
    all.extend(issue447_448_452_menus::all());
    all.extend(issue377_wpd::all());
    all.extend(k0289_tab_shrink::all());
    all.extend(k0293_open_in_ichitaro::all());
    all.extend(k0283_menu_layout::all());
    all.extend(k0283_menu_dispatch::all());
    all.extend(k0221_compress::all());
    all.extend(k0221_action_bar::all());
    all.extend(key_overlap_rule::all());
    all.extend(save_failed::all());
    all.extend(k0068_fixed_layout_pdf::all());
    all.extend(k0276_export_keeps_pages::all());
    all.extend(k0102_safe_area_colours::all());
    all.extend(k0114_linux_write::all());
    all.extend(k0130_local_save::all());
    all.extend(f002_export_destination::all());
    all.extend(k0111_default_app::all());
    all.extend(k0208_emacs_keys::all());
    all.extend(k0210_dock_windows::all());
    all.extend(followup_20261028::all());
    all.extend(issues64_65::all());
    all.extend(issues83::all());
    all.extend(settings_dropdown_mouse::all());
    all.extend(issue108_paste::all());
    all.extend(issue105_editor::all());
    all.extend(find_shortcuts::all());
    all.extend(file_watch_scenarios::all());
    all.extend(k0234_filter_reload::all());
    all.extend(title_file_menu::all());
    all.extend(comments_common::all());
    all.push(("shell::dropdown_item_attributes",dropdown::run));
    all.push(("shell::toolbar_style_common_dropdown",dropdown::toolbar_style));
    all.extend(xlsx_ink_followup::all());
    all.extend(message_box_primary::all());
    all.extend(crate::shell::scenario::popup_guard_scenarios::all());
    all.extend(crate::shell::scenario::settings_dialog_scenarios::all());
    all.extend(crate::shell::scenario::k0193_ai_select_scenarios::all());
    all.extend(crate::shell::scenario::toolbar_overflow_scenarios::all());
    all.extend(crate::shell::scenario::start_menu_scenarios::all());
    all.extend(toolbar_scenes_scenarios::all());
    all.extend(k0039_workbook_scenarios::all());
    all.extend(crate::shell::scenario::segment_control_ui::all());
    all.extend(crate::shell::scenario::k0215_fit_dropdown::all());
    all.extend(common_parts::all());
    all.extend(crate::shell::scenario::input_components_rendering::all());
    all.extend(merge_workflow_scenarios::all());
    all.extend(scenario_i18n::all());
    all.extend(k0129_languages::all());
    all.extend(issue385_bullets::all());
    all.extend(issue66_emoji_pitch::all());
    all.extend(k0188_markdown::all());
    all.extend(issue421_extended_markdown::all());
    all.extend(issue286_callouts::all());
    all.extend(issue404_marp_open::all());
    all.extend(k0284_marp_save_loss::all());
    all.extend(issue397_math_on_screen::all());
    all.extend(k0129_overflow::all());
    all.extend(issue455_altgr::all());
    all.extend(issue456_table_cells::all());
    all.extend(issue431_zoom_base::all());
    all.extend(issue471_dark_page_setting::all());
    all.extend(issue470_zoom_anchor::all());
    all.extend(k0297_superscript_key::all());
    all.extend(k0298_big_pictures::all());
    all.extend(issue252_vba_text_open_local::all());
    all.extend(issue493_clipboard_alpha::all());
    all.extend(issue491_theme_fonts_language::all());
    all.extend(issue477_region_currency::all());
    all.extend(issue119_ods_editing_speed::all());
    all.extend(issue464_hidden_lines::all());
    all.extend(issue465_pinch_master_picture::all());
    all.extend(issue489_callout_text::all());
    all.extend(issue490_fullscreen_title_inset::all());
    all.extend(issue461_rtl_visual_perf::all());
    all.extend(issue461_rest::all());
    all.extend(issue400_ea_fallback::all());
    #[cfg(windows)]
    all.extend(issue443_shell_new::all());
    all.extend(issue445_front::all());
    all.extend(k0190_k0191_window_size::all());
    all.extend(k0233_window_state::all());
    all.extend(issue424_start_window_size::all());
    all.extend(scenario_fix::all());
    all.extend(scenario_open_save::all());
    all.extend(issue232_signature::all());
    all.extend(xlsx_no_styles_save::all());
    all.extend(crate::shell::scenario_menus::all());
    all.extend(crate::shell::k0414_picture_let_go_of_while_drawn::all());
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
    all.extend(realistic_input::all());
    all.extend(k0140_box_composing::all());
    all.extend(k0140_docx_shape::all());
    all.extend(mobile_touch_batch2::all());
    all.extend(mobile_touch_batch3::all());
    all.extend(k0239_focus::all());
    all.extend(k0169_tab_fields::all());
    all.extend(issue406_tab_blur_commit::all());
    all.extend(k0264_icon_button_toast::all());
    all.extend(k0267_tab_file_name_menu::all());
    all.extend(k0269_mobile_tablet_tabs::all());
    all.extend(k0229_panel_close::all());
    all.extend(k0222_panel_close::all());
    #[cfg(feature = "momentum-tuning")]
    all.extend(momentum_params_reach::all());
    all.extend(k0156_scroll_physics::all());
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    all.extend(linux_window_memory::all());
    all.extend(narrow_page_fit::all());
    all.extend(pdf_page_fit::all());
    all.extend(mobile_touch_batch::all());
    all.extend(issue205_qat::all());
    all.extend(kept_file_band::all());
    all.extend(limits_nested_tables::all());
    all.extend(issue104_preview::all());
    all.extend(k0113_hit::all());
    all.extend(k0067_back_to_start_scenarios::all());
    all.extend(k0089_formula_bar_bottom::all());
    all.extend(k0081_narrow_title_icon::all());
    all.extend(k0128_back_arrow_mobile_only::all());
    all.extend(k0133_back_and_splash::all());
    all.extend(k0323_positioned_save::all());
    all.extend(k0080_narrow_statusbar::all());
    all.extend(k0087_mobile_menus::all());
    all.extend(k0125_update_log::all());
    all.extend(k0134_child_dialogs::all());
    all.extend(k0134_controls_press::all());
    all.extend(issue347_password::all());
    all.extend(k0401_secret_fields::all());
    all.extend(issue352_password::all());
    all.extend(issue353_cascade::all());
    all.extend(issue310_find_escape::all());
    all.extend(find_replace_key::all());
    all.extend(issue458_find_newline_other_screens::all());
    all.extend(kbd_hide_commits_ime::all());
    all.extend(k0140_ime_commit_on_focus::all());
    all.extend(k0140_double_commit::all());
    all.extend(k0140_late_commit::all());
    all.extend(k0168_ime_complete::all());
    all.extend(k0138_markdown::all());
    all.extend(k0138_ai_panel::all());
    all.extend(issue331_attr::all());
    all.extend(issue331_view::all());
    all.extend(k0141_selection_rule::all());
    all.extend(k0142_rule::all());
    all.extend(k0167_unturnable::all());
    all.extend(k0142_gestures::all());
    all.extend(issue478_line_adjust::all());
    all.extend(issue479_aspect_lock::all());
    all.extend(issue485_indent_units::all());
    all.extend(k0142_cursor_places::all());
    all.extend(k0116_box_entry_rule::all());
    all.extend(k0116_text_handles::all());
    all.extend(k_kbd_close::all());
    all.extend(k0162_dialog_close_keyboard::all());
    all.extend(k0166_touch_reorder::all());
    all.extend(k_live_undo::all());
    all.extend(issue372_entries::all());
    all.extend(issue429_entries::all());
    all.extend(k0179_t12_outputs::all());
    all.extend(k0375_phone_sideways::all());
    all.extend(k0435_replaced_typeface::all());
    all.extend(k0435_replaced_fonts_are_drawn::all());
    all.extend(k0376_caret_after_redo::all());
    all.extend(k0377_android_small_faults::all());
    all.extend(k0411_deleted_objects_on_the_screen::all());
    all.extend(k0456_drawn_shape_paste::all());
    all.extend(k0457_cut_picture_paste::all());
    all.extend(issue350_undo_scenarios::all());
    all.extend(k_typing_room::all());
    all.extend(k_keyboard_scroll::all());
    all.extend(k_android_enter::all());
    all.extend(k_formula_bar_kbd::all());
    all.extend(k0088_title_name_tap::all());
    all.extend(k0076_mobile_menu::all());
    all.extend(issue435_d4_shown_shortcut::all());
    all.extend(k0078_menu_scroll_finger::all());
    all.extend(k0084_splitter_touch::all());
    all.extend(k0131_swipe_bars::all());
    all.extend(issue382_trackpad::all());
    all.extend(k0113_platform_table::all());
    all.extend(k0189_open_list::all());
    all.extend(k0064_keyboard_toolbar_scenarios::all());
    all.extend(k0065_touch_scroll::all());
    all.extend(mac_hbounce::all());
    all.extend(ios_edit_marks::all());
    all.extend(k0066_emoji::all());
    all.extend(touch_gesture_scenarios::all());
    all.extend(k0034_rest_scenarios::all());
    all.extend(menu_every_item_scenarios::all());
    all.extend(menu_contexts_scenarios::all());
    all.extend(sidebars_scenarios::all());
    all.extend(k0228_panel_keys::all());
    all.extend(k0235_chart_data_menu::all());
    all.extend(k0160_youtube26::all());
    all.extend(k0242_map_chart::all());
    all.extend(issue252_vba_phase1::all());
    all.extend(issue252_vba_phase2::all());
    all.extend(issue252_vba_phase3::all());
    all.extend(issue252_macro_ranges::all());
    all.extend(crate::docx_k0242_map_chart::scenarios());
    all.extend(crate::docx_k0192_phase_h4::scenarios());
    all.extend(crate::pptx_issue249_chart_outer_manual_layout::scenarios());
    all.extend(issue295_word_count::all());
    all.extend(issue234_backspace_pages::all());
    all.extend(crate::shell::scenario::title_buttons_scenarios::all());
    all.extend(bar_keys_scenarios::all());
    all.extend(access_key_menus_scenarios::all());
    all.extend(k0294_menu_words::all());
    all.extend(k0282_markdown_split::all());
    all.extend(k0286_style_menu::all());
    all.extend(k0070_access_keys::all());
    all.extend(issue466_alt_tab_menu_bar::all());
    all.extend(menu_dump_scenarios::all());
    #[cfg(not(target_family = "wasm"))]
    all.extend(window_menu_scenarios::all());
    all.extend(crate::pptx_scenarios::all());
    for (_, driver) in crate::shell::format::drivers() {
        all.extend(driver.scenarios());
    }
    // The document's layout checks that export a page stay in the app (tasks/doc/crate-split-plan.md, 15.2).
    all.extend(shared_equation_editor::all());
    all.extend(crate::docx_issue436_pdf_markup_mode::scenarios::all());
    all.extend(crate::docx_k0192_export_markup::scenarios::all());
    all.extend(crate::docx_k0261_web_layout::scenarios());
    all.extend(crate::docx_markdown_line_spacing::scenarios());
    #[cfg(not(windows))]
    all.extend(crate::docx_layout_tests::all());
    #[cfg(not(windows))]
    all.extend(crate::docx_layout_tests_grid::all());
    #[cfg(target_os = "macos")]
    all.extend(crate::xlsx_corpus_report::all());
    #[cfg(target_os = "macos")]
    all.extend(crate::xlsx_issue189::all());
    #[cfg(target_os = "macos")]
    all.extend(crate::xlsx_issue208_axis_format::all());
    #[cfg(all(any(target_os = "macos", target_os = "linux"), feature = "scenarios"))]
    {
        all.extend(crate::export_print::export_print_tests::all());
    }
    all.extend(k0426_answers_while_opening::all());
    all.extend(k0426_composing_while_read_again::all());
    all.extend(registry_guard::last());
    all.extend(linux_files_guard::last());
    all
}

/// Unfixed bug scenarios (corpus_report), skipped in normal `cargo test` and
/// run with `--ignored` or `--include-ignored`.
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    let mut out: Vec<(&'static str, fn())> = vec![("shell::dump_all_right_panels", panel_catalog::dump_all_right_panels)];
    // K0414: waiting for the fix (tasks/doc/test-design/K0414.md).
    out.extend(issue502_picture_fill_on_screen::ignored());
    // K0274: 実装待ち（tasks/doc/test-design/K0274.md）。
    out.extend(k0274_visio_pictures::ignored());
    // K0324: 実装待ち（tasks/doc/test-design/K0324.md）。
    out.extend(k0324_index_after_reading::ignored());
    // K0301: 実装待ち（tasks/doc/test-design/K0301.md）。
    // K0297: 実装済み（T01〜T04 は all()）。
    // K0298: 実装待ち（tasks/doc/test-design/K0298.md）。
    // K0297: 実装待ち（tasks/doc/test-design/K0297.md）。
    // K0298 T11, tall.docx: `w:t` without `xml:space="preserve"` keeps its leading space here, Word drops it.
    out.extend(k0298_big_pictures::ignored());
    // K0329: a GIF cut in its frame is read for ever by GPUI.
    out.extend(k0304_drawn_once::ignored());
    // #257 rest: waiting for the licences of the downloads in About (tasks/doc/test-design/issue-257-about-licenses.md).
    out.extend(issue257_about_licenses::ignored());
    // #473: 実装待ち（tasks/doc/test-design/issue-473.md）。
    out.extend(issue473_auto_text_colour::ignored());
    // #480: waiting for the implementation (tasks/doc/test-design/issue-480.md).
    out.extend(issue480_paste_table_as_picture::ignored());
    out.extend(k0129_languages::ignored());
    out.extend(issue232_signature::ignored());
    out.extend(issue377_wpd::ignored());
    // K0289: waiting for the tabs to shrink to an icon (tasks/doc/test-design/K0289-tab-shrink.md).
    out.extend(k0289_tab_shrink::ignored());
    // K0283: waiting for the move of the layout to menu-layout/*.tsv (tasks/doc/test-design/K0283-menu-layout.md).
    out.extend(k0283_menu_layout::ignored());
    // K0286: 実装待ち（tasks/doc/test-design/K0286.md）。
    out.extend(k0286_style_menu::ignored());
    // #454 T24: run on Linux with `LC_NUMERIC=de_DE.UTF-8` (tasks/doc/requests/issue-454-os-region-check.md).
    out.extend(issue454_number_region::ignored());
    // K0129: waiting for the implementation (tasks/doc/test-design/K0129-rtl-glyph-order.md).
    out.extend(k0129_glyph_order::ignored());
    out.extend(issue392_typing::ignored());
    out.extend(delete_all_format::ignored());
    out.extend(mobile_touch_batch::ignored());
    out.extend(mobile_touch_batch3::ignored());
    out.extend(pptx_page_flicker::ignored());
    // K0254: 実装待ち（tasks/doc/test-design/K0254.md）。
    // K0254 scenarios moved to all().
    #[cfg(feature = "momentum-tuning")]
    out.extend(momentum_params_reach::ignored());
    out.extend(k0129_overflow::ignored());
    out.extend(issue456_table_cells::ignored());
    // #460: 実装待ち (the C plan, an info bar instead of the question: tasks/doc/test-design/issue-460.md).
    // #431 scenarios moved to all().
    // #481 scenarios moved to all().
    out.extend(issue481_view_only_guides_prompts::ignored());
    #[cfg(windows)]
    out.extend(issue443_shell_new::ignored());
    out.extend(limits_nested_tables::ignored());
    out.extend(ui_followup::ignored());
    out.extend(issue234_backspace_pages::ignored());
    out.extend(issue104_preview::ignored());
    out.extend(menu_every_item_scenarios::ignored());
    out.extend(grey_frames::ignored());
    out.extend(menu_layout_scenarios::ignored());
    out.extend(issue365_transparency::ignored());
    out.extend(k0180_numeric_undo::ignored());
    out.extend(k0119_screens::ignored());
    out.extend(k0119_pdf::ignored());
    out.extend(issue295_word_count::ignored());
    out.extend(crate::shell::scenario::k0193_ai_select_scenarios::ignored());
    // K0194, K0202: 実装待ち (designs tasks/doc/test-design/K0194.md, K0202.md).
    out.extend(k0194_ai_tools::ignored());
    out.extend(k0158_ai_tools::ignored());
    out.extend(crate::shell::scenario::k0194_ai_reach_scenarios::ignored());
    out.extend(k0202_vsdx_menus::ignored());
    out.extend(k0204_k0205_vsdx::ignored());
    out.extend(crate::shell::scenario::k0195_web_search_scenarios::ignored());
    // K0196: 実装待ち (design tasks/doc/test-design/K0196.md).
    out.extend(crate::shell::scenario::k0196_ai_new_document_scenarios::ignored());
    // K0207: 実装待ち (design tasks/doc/test-design/K0207.md).
    out.extend(k0073_long_press::ignored());
    out.extend(k0116_text_handles::ignored());
    out.extend(k0068_fixed_layout_pdf::ignored());
    out.extend(k0276_export_keeps_pages::ignored());
    out.extend(k0089_formula_bar_bottom::ignored());
    out.extend(k0081_narrow_title_icon::ignored());
    out.extend(k0080_narrow_statusbar::ignored());
    out.extend(k0087_mobile_menus::ignored());
    out.extend(k0125_update_log::ignored());
    out.extend(issue347_password::ignored());
    out.extend(issue352_password::ignored());
    out.extend(issue353_cascade::ignored());
    out.extend(issue310_find_escape::ignored());
    out.extend(find_replace_key::ignored());
    out.extend(issue458_find_newline_other_screens::ignored());
    out.extend(k0208_emacs_keys::ignored());
    out.extend(k0210_dock_windows::ignored());
    out.extend(kbd_hide_commits_ime::ignored());
    out.extend(k0140_ime_commit_on_focus::ignored());
    out.extend(issue331_attr::ignored());
    out.extend(issue331_view::ignored());
    out.extend(k0141_selection_rule::ignored());
    out.extend(k0142_rule::ignored());
    out.extend(k0167_unturnable::ignored());
    out.extend(k0142_gestures::ignored());
    // #478: 実装待ち（tasks/doc/test-design/issue-478.md）。
    out.extend(issue478_line_adjust::ignored());
    // #479: 実装待ち（tasks/doc/test-design/issue-479.md）。
    out.extend(issue479_aspect_lock::ignored());
    // #485: 実装待ち（tasks/doc/test-design/issue-485.md）。
    out.extend(issue485_indent_units::ignored());
    out.extend(k0142_cursor_places::ignored());
    out.extend(k0116_box_entry_rule::ignored());
    out.extend(k_kbd_close::ignored());
    out.extend(k_live_undo::ignored());
    out.extend(k_keyboard_scroll::ignored());
    out.extend(k_android_enter::ignored());
    out.extend(k_formula_bar_kbd::ignored());
    out.extend(k0088_title_name_tap::ignored());
    out.extend(k0076_mobile_menu::ignored());
    out.extend(k0084_splitter_touch::ignored());
    out.extend(k0131_swipe_bars::ignored());
    out.extend(k0113_platform_table::ignored());
    // K0249: 実装待ち (design tasks/doc/test-design/K0249.md).
    // K0249 scenarios moved to all().
    out.extend(k0252_picture_copy_paste::ignored());
    out.extend(k0252_picture_copy_paste_touch::ignored());
    // #461 scenarios moved to all().
    // #461 の残り: T01〜T07 は all()。T08（添付の Digital が 8 ページ）は数式（OMML）の行の幅が残り（tasks/doc/test-design/issue-461-rest.md 2 節の外）。
    out.extend(issue461_rest::ignored());
    // #471: 実装済み（T01〜T17 は all()）。
    // #400 東アジアの字の置き換え: 実装済み（T01〜T09 は all()）。
    // #471: 実装待ち（tasks/doc/test-design/issue-471.md）。
    out.extend(issue471_dark_page_setting::ignored());
    // #493 scenarios moved to all().
    // #252 VBA の Range.Text・Open・OpenText・*Local: 実装待ち（tasks/doc/test-design/issue-252-vba-text-open-local.md）。
    out.extend(issue252_vba_text_open_local::ignored());
    // #491: 実装済み（T05b も all()）。
    // #477: 実装済み（T01〜T10 は all()、T11・T12 は実機）。
    out.extend(issue477_region_currency::ignored());
    // #119: 画面なしでは直す前も通る（tasks/doc/test-design/issue-119.md）。遅い .ods が見つかったらここ。
    out.extend(issue119_ods_editing_speed::ignored());
    // #464 scenarios moved to all().
    // #465: 画面なしでは直す前も通る（tasks/doc/test-design/issue-465.md）。実機で落ちる層の試験が足されたらここ。
    out.extend(issue465_pinch_master_picture::ignored());
    out.extend(issue489_callout_text::ignored());
    // #490: 実装待ち (design tasks/doc/test-design/issue-490.md).
    // #470 scenarios moved to all().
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
    out.extend(k0435_replaced_fonts_are_drawn::ignored());
    out
}

