// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
#![recursion_limit = "256"]
#![cfg_attr(not(feature = "scenarios"), allow(dead_code))]
//! The editor window and what every format shares: the window's state and
//! layout (editor.rs), the chrome as the UI mock has it (chrome.rs: the
//! title row, menu bar, toolbar and sidebar, with what they hold registered
//! by the formats; chrome_defaults.rs), the status bar (status_bar.rs),
//! the bundled icons (icons.rs), the start view
//! and recent files, the workspace that shows a page of shapes
//! (workspace.rs), saving (save.rs), and the hand-over to each format's
//! editor (format.rs).

// The crates below the shell, under the names the shell's code uses (as in ibis-office-app).
pub(crate) use ibis_office_base::clock;
pub(crate) use ibis_office_render as render;

/// The version the app shows (version.txt, given by build.rs for the platform built for).
pub const VERSION: &str = env!("IBIS_VERSION");

pub use ibis_office_base::app_data;
pub use ibis_office_base::kept_file;
pub mod kept_file_notice;
#[cfg(not(target_family = "wasm"))]
pub mod lifecycle;
pub mod actions;
pub mod external;
pub mod external_resources;
pub mod vba_trust;
pub mod app_hooks;
#[cfg(headless_export)]
pub mod headless;
#[cfg(target_family = "wasm")]
pub mod web;
pub mod web_pdf;
#[cfg(target_family = "wasm")]
pub mod html_raster;
pub mod app;
pub mod find_fields;
pub mod window_cascade;
pub mod fixed_layout;
#[cfg(not(target_family = "wasm"))]
pub mod read_file;
pub mod jtd_preview;
pub mod foreign;
#[cfg(not(target_family = "wasm"))]
pub mod timing;
pub mod frame_bench;
pub mod frame_stats;
pub mod linux_desktop;
pub mod dib_picture;
pub mod native_shape_clipboard;
pub mod spelling;
pub mod grammar;
#[cfg(headless_export)]
pub(crate) mod svg_pdf;
#[cfg(headless_export)]
pub(crate) mod svg_emf;
#[cfg(headless_export)]
pub mod pdf_picture;
pub mod caret;
pub mod gesture;
pub mod document_memory;
pub mod tab_document;
#[cfg(not(target_family = "wasm"))]
mod document_compare;
pub mod selection_handles;
pub mod shape_click;
pub mod group_box;
pub mod border_drag;
pub mod autocorrect;
pub mod autorecover;
pub mod editor;
pub mod embed;
pub mod host;
pub mod momentum_settings;
pub mod host_editor;
pub mod host_file_dialog;
pub mod local_save;
pub mod file_actions;
pub mod file_watch;
pub(crate) mod view_state;
pub(crate) mod message_box;
pub(crate) mod extension_consent;
pub mod ai;
pub mod cmyk;
pub mod cmyk_profile;
pub mod print_common;
pub mod access_key;
pub mod comments;
pub mod front;
#[cfg(not(target_family = "wasm"))]
pub mod open_guard;
mod open_in_turns;
pub mod open_filters;
pub mod chrome;
pub mod links;
pub mod markdown_view;
pub mod markdown_split;
pub mod busy_mark;
pub mod scroll_glide;
pub mod dialog;
pub mod count_question;
pub mod color_palette;
pub mod color_editor;
pub(crate) mod color_picker_dialog;
pub(crate) mod theme_colors;
pub mod math_editor;
pub mod ink_panel;
pub mod ink;
pub mod chart_panel;
pub mod chart_data;
pub mod compress;
pub mod theme_panel;
pub mod shape_editing;
pub mod shape_nudge;
pub mod shape_items;
pub mod text_edit;
pub mod text_keys;
pub mod emacs_keys;
pub mod shape_state;
pub mod insert_band;
pub mod cursor_place;
pub mod drag_cursor;
pub mod smartart;
pub mod interaction;
pub mod shape_gesture;
pub mod text_chains;
pub(crate) mod crop_panel;
pub(crate) mod frame_panel;
pub mod find;
pub mod spelling_panel;
pub mod header_footer;
pub(crate) mod selection_pane;
pub(crate) mod thesaurus_panel;
pub mod size_panel;
pub(crate) mod insets_panel;
pub mod effect_editor;
pub mod shape_format_pane;
pub(crate) mod glow_panel;
pub(crate) mod shadow_panel;
pub mod gradient_panel;
pub mod paragraph_panel;
pub mod paste_placement;
pub(crate) mod shape_clipboard;
pub(crate) mod alt_text_panel;
pub mod pointer_mode;
pub mod back_button;
pub mod backup_save;
pub mod backup_copy;
pub mod xls_note;
pub mod legacy_password;
pub mod sheet_metrics;
pub mod cell_area_clip;
pub mod edit_mode;
pub mod arrange_kind;
pub(crate) mod arrange_windows;
pub mod split_axis;
pub mod chart_insert;
pub mod thesaurus;
pub mod word_count;
pub mod chrome_defaults;
pub mod infobar;
pub mod format;
pub mod font_list;
pub mod font_setup;
pub mod resource_list;
pub mod font_setup_dialog;
pub mod fonts_late;
pub mod replace_fonts;
pub mod rename_file;
pub mod crop_units;
pub mod crop_mode;
pub(crate) mod font_preview;
pub use ibis_office_base::i18n;
pub mod settings;
pub mod assoc_model;
pub mod settings_associations;
pub mod region_setting;
#[cfg(not(target_family = "wasm"))]
pub mod linux_associations;
pub mod settings_dialog;
pub mod qat;
pub mod qat_icons;
pub mod toolbar_layout;
pub mod menu_id_migration;
pub mod toolbar_defaults;
pub mod toolbar_customize;
pub mod toolbar_preview;
#[cfg(not(target_family = "wasm"))]
pub mod update;
pub mod about;
pub(crate) mod modify_password;
pub mod read_only_recommended;
#[cfg(not(target_family = "wasm"))]
pub mod password_window;
pub mod icons;
pub mod palette;
pub mod menu_bar;
pub mod menu_context;
// The table of the open windows' documents: the desktop's Window menu reads it; the AIアシスタント's tools reach a window's document through it (the browser's too, K0110).
pub mod open_documents;
// The Dock icon's menu lists the open windows (K0210).
#[cfg(not(target_family = "wasm"))]
pub mod dock_menu;
pub mod live_access;
pub mod assistant_access;
#[cfg(not(target_family = "wasm"))]
pub mod xml_preview;
#[cfg(not(target_family = "wasm"))]
pub mod folder_access;
#[cfg(not(target_family = "wasm"))]
pub(crate) mod window_switcher;
pub mod commands;
pub mod menu_layout;
/// The menu layout's tables, made by `build.rs` from `menu-layout/*.tsv` (K0283): the one place that says where a menu line is.
/// Edit the TSV; there is no Rust to edit (`scripts/lint-menu-layout.py` fails on a table written by hand).
mod menu_layout_data {
    use super::chrome::MenuId;
    use super::menu_context::ContextMenu;
    use super::menu_layout::{BarSlot, ContextSpec, DynamicKind, LayoutItem, MenuSpec};

    include!(concat!(env!("OUT_DIR"), "/menu_layout_data.rs"));
}
pub mod menu_search_history;
pub mod menu_tiles;
pub(crate) mod menu_scrollbar;
pub mod keyboard_toolbar;
pub mod keyboard_scroll;
pub mod mobile_os;
#[cfg(not(target_family = "wasm"))]
pub mod pick_image;
pub mod safe_area;
pub mod text_field_registry;
pub mod keyboard_kind;
pub mod default_app;
pub mod document_release;
pub mod document_values;
pub mod narrow_layout;
pub mod touch_scroll;
mod touch_text_handles;
pub mod touch_handle_art;
pub(crate) mod input;
pub use ibis_office_base::plain_path;
/// The touch size of a control (`touch_mode::control_size`), for the formats that draw their own handles (the vsdx crate may name the shell only: tasks/doc/crate-split-plan.md, 5.1).
pub use ibis_office_base::touch_mode;
pub mod recent_files;
pub mod working_copy;
pub(crate) mod status_bar;
pub mod spell_panel;
pub mod symbols;
pub mod user_name;
pub mod save;
pub mod signature;
pub mod signature_trust;
pub mod pii_check;
pub mod dicom_dialog;
pub mod save_location;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
pub mod scenario;
/// The browser test build has the probe's calls only (`scenario::button_probe`'s path, for the chrome's call sites).
#[cfg(all(target_family = "wasm", feature = "web-test"))]
pub mod scenario {
    pub use crate::web_probe as button_probe;
}
#[cfg(all(target_family = "wasm", feature = "web-test"))]
pub mod web_probe;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
pub(crate) mod scenario_paths;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_examples.rs"]
pub mod scenario_examples;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_menus.rs"]
pub mod scenario_menus;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0414_picture_let_go_of_while_drawn.rs"]
pub mod k0414_picture_let_go_of_while_drawn;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/theme_shapes_probe.rs"]
pub mod theme_shapes_probe;
#[cfg(test)]
#[path = "tests/k0111_default_app.rs"]
mod k0111_default_app_tests;
#[cfg(test)]
pub(crate) mod test_env;
#[cfg(test)]
#[path = "tests/k0195_web_request.rs"]
mod k0195_web_request_tests;
#[cfg(all(test, target_os = "linux"))]
#[path = "tests/issue232_linux_trust.rs"]
mod issue232_linux_trust_tests;
#[cfg(all(test, target_os = "linux"))]
#[path = "tests/issue232_linux_conditions.rs"]
mod issue232_linux_conditions_tests;
#[cfg(all(test, any(windows, target_os = "macos")))]
#[path = "tests/issue232_signer_trust.rs"]
mod issue232_signer_trust_tests;
#[cfg(test)]
#[path = "tests/k0283_menu_layout.rs"]
mod k0283_menu_layout_tests;
#[cfg(test)]
#[path = "tests/k0206_send_limit_words.rs"]
mod k0206_send_limit_words_tests;
#[cfg(test)]
#[path = "tests/k0207_ai_panel_words.rs"]
mod k0207_ai_panel_words_tests;
#[cfg(test)]
#[path = "tests/k0248_tool_limit_words.rs"]
mod k0248_tool_limit_words_tests;
#[cfg(test)]
#[path = "tests/k0249_ai_panel_words.rs"]
mod k0249_ai_panel_words_tests;
#[cfg(test)]
#[path = "tests/k0250_gemini_tool_config.rs"]
mod k0250_gemini_tool_config_tests;
#[cfg(test)]
#[path = "tests/k0262_gemini_thought_signature.rs"]
mod k0262_gemini_thought_signature_tests;
pub mod sidebars;
pub mod draw_menu;
pub(crate) mod bar_keys;
pub mod start_view;
pub mod start_menu;
pub(crate) mod workspace;

/// The old name of the status bar's module, which the formats' code may
/// still use (`ribbon::thousands`).
pub mod ribbon {
    pub use super::status_bar::thousands;
}
#[cfg(test)]
#[path = "tests/k0283_menu_layout_parse.rs"]
mod k0283_menu_layout_parse_tests;
