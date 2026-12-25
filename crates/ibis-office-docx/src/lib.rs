// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
#![recursion_limit = "256"]
#![cfg_attr(not(feature = "scenarios"), allow(dead_code))]
//! Documents (Word): laying the text out into pages, the pages and the
//! ruler, and the document's editing — the document担当's directory.
//!
//! See `shell/format.rs` for how the shell hands over to a format.

// The crates below, under the names this crate's code uses (as in ibis-office-app and ibis-office-shell): the shell is a crate of
// its own (tasks/doc/crate-split-plan.md, 12), and what it took down from the app's root is under the same names here.
pub(crate) use ibis_office_base::clock;
pub(crate) use clock::debug_timing;
pub(crate) use ibis_office_render as render;
pub(crate) use ibis_office_shell as shell;
pub(crate) use shell::actions::*;
#[cfg(feature = "scenarios")]
pub(crate) use shell::app::*;
#[cfg(all(not(target_family = "wasm"), feature = "scenarios"))]
pub(crate) use shell::read_file::*;
pub(crate) use shell::{grammar, native_shape_clipboard, spelling};

pub(crate) mod doc_ui;
pub(crate) mod touch_handles;
/// The extension traits of this folder's `impl BaseEditor` blocks, written by `scripts/gen-editor-ext.py`.
pub mod ext;
pub use prefs::marks_visible_for_tests;
/// The document's own lines of the menus and its button of the toolbar's left part.
pub(crate) mod menu_items;
/// The screen's rows of the sidebar table.
pub(crate) mod sidebars;
pub(crate) mod editing;
pub(crate) mod shape_selection;
pub(crate) mod history_selection;
pub(crate) mod group_selection;
pub(crate) mod text_format;
pub(crate) mod text_effect_shape;
pub(crate) mod block_tree;
pub(crate) mod clipboard;
pub(crate) mod kinsoku_panel;
pub(crate) mod spelling_panel;
pub(crate) mod chart_insert;
pub mod find;
pub(crate) mod wildcard;
pub mod comments;
pub(crate) mod link_panel;
pub(crate) mod picture_crop;
pub(crate) mod view_mode;
pub(crate) mod replace_fonts;
pub(crate) mod view_state;
pub(crate) mod prefs;
pub(crate) mod index_fields;
pub(crate) mod toa_fields;
pub(crate) mod bibliography;
pub mod merge_panel;
pub(crate) mod outline_ops;
pub use crate::shell::backup_copy as backup;
pub(crate) mod control_panel;
pub(crate) mod form_fill_panel;
pub(crate) mod draw_table;
pub(crate) mod table_border;
pub(crate) mod ruby_panel;
pub mod ruby_pairs;
pub mod ruby_reading;
pub(crate) mod fit_text_panel;
pub(crate) mod tate_chu_yoko_panel;
pub(crate) mod text_box_panel;
pub(crate) mod text_box_effects;
pub(crate) mod style_panel;
pub(crate) mod paragraph_panel;
pub(crate) mod tab_panel;
pub(crate) mod color_panel;
pub(crate) mod font_panel;
pub(crate) mod paragraph_decorations;
mod caret_backdrop;
mod layout_turns;
pub(crate) mod picture_panel;
pub(crate) mod table_size_panel;
pub(crate) mod borders_shading;
pub(crate) mod table_formula_panel;
pub mod help_panels;
pub mod page_setup;
pub mod list_formats;
pub(crate) mod list_style_panel;
mod style_new;
pub(crate) mod cell_borders;
pub(crate) mod cell_structure;
pub(crate) mod table_convert;
pub mod art_border;
pub mod flow_layout;
pub(crate) mod input;
pub mod page_view;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenarios.rs"]
pub mod scenarios;
#[cfg(all(target_os = "macos", feature = "scenarios"))]
#[path = "tests/corpus_report.rs"]
pub(crate) mod corpus_report;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/typeset68.rs"]
pub(crate) mod typeset68;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/fallback_carry.rs"]
pub(crate) mod fallback_carry;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/crop_mode.rs"]
pub(crate) mod crop_mode;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/issue402_ole.rs"]
pub(crate) mod issue402_ole;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/issue403_mathtype.rs"]
pub(crate) mod issue403_mathtype;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/tate_chu_yoko_layout_tests.rs"]
pub(crate) mod tate_chu_yoko_layout_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/vertical_underline_tests.rs"]
pub(crate) mod vertical_underline_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/shy_hang_tests.rs"]
pub(crate) mod shy_hang_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/kinsoku_across_space_tests.rs"]
pub(crate) mod kinsoku_across_space_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/math_color_tests.rs"]
pub(crate) mod math_color_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/autospace_letters_tests.rs"]
pub(crate) mod autospace_letters_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/autospace_wide_tests.rs"]
pub(crate) mod autospace_wide_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/ms_fixed_advance_tests.rs"]
pub(crate) mod ms_fixed_advance_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/issue178_tests.rs"]
pub(crate) mod issue178_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue180.rs"]
pub(crate) mod issue180_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue188.rs"]
pub(crate) mod issue188_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue188_rest.rs"]
pub(crate) mod issue188_rest_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue191.rs"]
pub(crate) mod issue191_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue228.rs"]
pub(crate) mod issue228_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_k0426_notes.rs"]
pub(crate) mod k0426_notes_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue234.rs"]
pub(crate) mod issue234_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue262.rs"]
pub(crate) mod issue262_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue438.rs"]
pub(crate) mod issue438_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue331.rs"]
pub(crate) mod issue331_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue270.rs"]
pub(crate) mod issue270_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue454.rs"]
pub(crate) mod issue454_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue271.rs"]
pub(crate) mod issue271_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_k0063.rs"]
pub(crate) mod k0063_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_k0215.rs"]
pub(crate) mod k0215_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue329.rs"]
pub(crate) mod issue329_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue328.rs"]
pub(crate) mod issue328_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue383.rs"]
pub(crate) mod issue383_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue387.rs"]
pub(crate) mod issue387_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue434.rs"]
pub(crate) mod issue434_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue385.rs"]
pub(crate) mod issue385_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue388.rs"]
pub(crate) mod issue388_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue327.rs"]
pub(crate) mod issue327_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue366.rs"]
pub(crate) mod issue366_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue326.rs"]
pub(crate) mod issue326_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_k0261.rs"]
pub(crate) mod k0261_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_k0278.rs"]
pub(crate) mod k0278_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_k0453.rs"]
pub(crate) mod k0453_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_eml_header.rs"]
pub(crate) mod eml_header_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_k0099_highlight.rs"]
pub(crate) mod k0099_highlight_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_k0075_dark_shading.rs"]
pub(crate) mod k0075_dark_shading_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_k0086.rs"]
pub(crate) mod k0086_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue287.rs"]
pub(crate) mod issue287_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue299.rs"]
pub(crate) mod issue299_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_grid_multiple.rs"]
pub(crate) mod grid_multiple_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue296.rs"]
pub(crate) mod issue296_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue192.rs"]
pub(crate) mod issue192_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue193.rs"]
pub(crate) mod issue193_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue196.rs"]
pub(crate) mod issue196_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_squeeze_share.rs"]
pub(crate) mod squeeze_share_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue54_punct.rs"]
pub(crate) mod issue54_punct_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue200.rs"]
pub(crate) mod issue200_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue290r.rs"]
pub(crate) mod issue290r_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue389.rs"]
pub(crate) mod issue389_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue330.rs"]
pub(crate) mod issue330_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue355.rs"]
pub(crate) mod issue355_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_k0151.rs"]
pub(crate) mod k0151_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_k0503.rs"]
pub(crate) mod k0503_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_k0333.rs"]
pub(crate) mod k0333_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_k0408.rs"]
pub(crate) mod k0408_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_k0434.rs"]
pub(crate) mod k0434_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_k0116.rs"]
pub(crate) mod k0116_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0455_box_alignment.rs"]
pub(crate) mod k0455_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0458_box_direction.rs"]
pub(crate) mod k0458_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0462_box_paragraphs.rs"]
pub(crate) mod k0462_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_k0148_panels.rs"]
pub(crate) mod k0148_panels_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue204.rs"]
pub(crate) mod issue204_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue192_script.rs"]
pub(crate) mod issue192_script_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue54_pitch.rs"]
pub(crate) mod issue54_pitch_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue54_mark_room.rs"]
pub(crate) mod issue54_mark_room_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue54_meiryo.rs"]
pub(crate) mod issue54_meiryo_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue297.rs"]
pub(crate) mod issue297_hangul_em_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue450.rs"]
pub(crate) mod issue450_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue468.rs"]
pub(crate) mod issue468_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/issue179_tests.rs"]
pub(crate) mod issue179_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/issue223_tests.rs"]
pub(crate) mod issue223_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/issue309_tests.rs"]
pub(crate) mod issue309_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/issue381_tests.rs"]
pub(crate) mod issue381_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/issue380_tests.rs"]
pub(crate) mod issue380_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0279_ruby_pieces_tests.rs"]
pub(crate) mod k0279_ruby_pieces_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0279_fallback_width_tests.rs"]
pub(crate) mod k0279_fallback_width_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0211_tests.rs"]
pub(crate) mod k0211_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0218_tests.rs"]
pub(crate) mod k0218_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_k0224.rs"]
pub(crate) mod k0224_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_k0223.rs"]
pub(crate) mod k0223_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_k0228.rs"]
pub(crate) mod k0228_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0275_line_height.rs"]
pub(crate) mod k0275_line_height_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0290_tall_line.rs"]
pub(crate) mod k0290_tall_line_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0290_grid_page_end.rs"]
pub(crate) mod k0290_grid_page_end_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0290_line_wrap.rs"]
pub(crate) mod k0290_line_wrap_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0290_table_look.rs"]
pub(crate) mod k0290_table_look_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0290_row_pitch.rs"]
pub(crate) mod k0290_row_pitch_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0192_phase_c.rs"]
pub(crate) mod k0192_phase_c_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/issue381_page_box_tests.rs"]
pub(crate) mod issue381_page_box_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0121_layout_tests.rs"]
pub(crate) mod k0121_layout_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue179_180_rest.rs"]
pub(crate) mod issue179_180_rest_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue157_fonts.rs"]
pub(crate) mod issue157_fonts_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/scenario_issue179_multiple.rs"]
pub(crate) mod issue179_multiple_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/deleted_marks_tests.rs"]
pub(crate) mod deleted_marks_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/issue393_tests.rs"]
pub(crate) mod issue393_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0285_style_names_tests.rs"]
pub(crate) mod k0285_style_names_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/issue396_tests.rs"]
pub(crate) mod issue396_tests;
#[cfg(test)]
#[path = "tests/issue400_symbol_line_tests.rs"]
pub(crate) mod issue400_symbol_line_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/issue396_word_tests.rs"]
pub(crate) mod issue396_word_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/issue402_word_tests.rs"]
pub(crate) mod issue402_word_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/issue402_text_box_tests.rs"]
pub(crate) mod issue402_text_box_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/history_caret_tests.rs"]
pub(crate) mod history_caret_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/ivs_tests.rs"]
pub(crate) mod ivs_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/justify_squeeze_tests.rs"]
pub(crate) mod justify_squeeze_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/issue164_random_lines_tests.rs"]
pub(crate) mod issue164_random_lines_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0192_header_anchored_and_tables.rs"]
pub(crate) mod k0192_header_anchored_and_tables;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0192_phase_e_tests.rs"]
pub(crate) mod k0192_phase_e_tests;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/k0192_phase_g_tests.rs"]
pub(crate) mod k0192_phase_g_tests;
pub(crate) mod toolbar;
pub use toolbar::editing_tools_enabled;
mod view_menu;
pub(crate) mod ruler_panel;
pub(crate) mod accessibility;
pub(crate) mod goto;
pub(crate) mod compress_panel;
pub(crate) mod document_values;
pub(crate) mod shape_picture_tools;
pub(crate) mod math_panel;
pub(crate) mod quick_parts;
pub(crate) mod insert_objects;
pub(crate) mod inspect_panel;
pub(crate) mod fhir_export;
pub(crate) mod compatibility_panel;
pub(crate) mod print_panel;
pub(crate) mod source_manager;
pub(crate) mod thesaurus;
pub(crate) mod immersive_reader;
pub(crate) mod mini_toolbar;
pub(crate) mod screentip;
pub(crate) mod drag_select;
pub(crate) mod repair;
pub(crate) mod template;
pub(crate) mod ink;
pub(crate) mod convert_panel;

use std::ops::Range;
use std::sync::Arc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use crate::shell::palette::rgb;
use ibis_doc_model::{FlowDocument, FlowPos, InsertFormat, Presentation, SlideId};

use crate::shell::chrome::{Menus, ToolItem};
use crate::shell::editor::{BaseEditor, WorkspaceContent, zoom_scale};
use crate::shell::format::{FormatEditor, FormatState, impl_format_state};

pub use editing::key_bindings;
use crate::ext::*;

/// The formatting captured by the format painter brush.
#[derive(Clone, Debug)]
pub(crate) struct FormatBrush {
    pub(crate) run: ibis_doc_model::RunFormat,
    pub(crate) para: Option<ibis_doc_model::ParaFormat>,
    pub(crate) persistent: bool,
}

/// The tabs in Word's Navigation Pane (見出し・ページ・結果).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum NavigationTab {
    #[default]
    Headings,
    Pages,
    Results,
}

/// What only an open document has.
#[derive(Default)]
pub struct State {
    /// 入力オートコレクト is off (it is on by default).
    pub(crate) autocorrect_off: bool,
    /// Whether `resources.dark_page` has been synced with `docx.view.dark-page` (#471).
    pub(crate) dark_page_synced: bool,
    /// Last `settings_dialog::docx_dark_page_generation()` applied to this document (#471).
    pub(crate) dark_page_generation: u64,
    /// Last `palette::is_dark()` observed by this document (#471).
    pub(crate) dark_page_appearance_dark: bool,
    /// Per-document temporary override set via `View > Dark Mode (Page)` (#471).
    pub(crate) dark_page_override: Option<bool>,
    /// 罫線を引いて表を作成: the mode is on, and the box being drawn.
    pub draw_table_mode: bool,
    /// 校閲 > 比較の設定.
    pub(crate) compare_options: ibis_doc_model::compare::CompareOptions,
    pub(crate) draw_box: Option<draw_table::DrawBox>,
    /// A table's column or row border being dragged (#355), and the one the pointer is over (for the cursor).
    pub(crate) border_drag: Option<table_border::TableBorderDrag>,
    pub(crate) border_hover: Option<crate::shell::border_drag::BorderAxis>,
    /// Active edge drag resizing the continuous Web Layout page width (K0261 R16–R21).
    pub(crate) web_width_drag: Option<view_mode::WebWidthDrag>,
    /// The cells of the laid-out pages, for the borders (`flow_cells`): the pagination they come from (by its address) and the cells; the window's own, so no thread_local.
    pub(crate) flow_cells_cache: std::cell::RefCell<Option<table_border::CellsCache>>,
    /// オートコレクトのオプション's panel, while it is the one shown.
    pub autocorrect: Option<crate::shell::autocorrect::AutoCorrectPanel>,
    /// The characters of the text, for the status bar.
    pub characters: usize,
    /// A page to scroll to once the workspace is laid out.
    pub(crate) pending_page: Option<usize>,
    /// The caret, and the other end of the selection when there is one.
    pub caret: Option<FlowPos>,
    pub anchor: Option<FlowPos>,
    /// The other ranges of a selection made of several (⌘-click or ⌘-drag adds one;
    /// the caret and anchor are the last), each in document order (start, end).
    pub(crate) extra_selections: Vec<(FlowPos, FlowPos)>,
    /// Where the caret was in the body before the header or footer was entered (ヘッダーとフッターを閉じる goes back there).
    pub(crate) hf_return: Option<FlowPos>,
    /// Where ↑ / ↓ aim sideways (points), kept over a run of them.
    pub(crate) goal_x: Option<f32>,
    /// Formatting chosen with no selection, for the text typed next.
    pub pending: Option<InsertFormat>,
    /// Supported resolved character/paragraph properties captured by the brush.
    pub(crate) format_brush: Option<FormatBrush>,
    /// Text the input method is composing, shown at the caret.
    pub marked: Option<String>,
    /// How the input method underlines each clause of `marked` (UTF-16 units of it; empty when the platform does not say).
    pub marked_clauses: Vec<ImeClause>,
    /// The document the pages were last laid out from.
    pub(crate) laid_out: Option<Arc<FlowDocument>>,
    /// What was selected before and after each step of the history (Undo and Redo bring it back).
    pub(crate) history: history_selection::HistorySelections,
    /// The document the selected shapes were named in (`shape_selection.rs`): when the document is another one, the names are looked up again (K0141).
    pub(crate) shapes_named_on: Option<Arc<FlowDocument>>,
    /// A drag selecting text is in progress.
    pub(crate) dragging: bool,
    /// K0224: the drag has gone past the end mark of the caret's cell (or out of the table's last column); valid while the selection is the one it was made for.
    pub(crate) cell_end: Option<editing::CellEnd>,
    /// 検索と置換's panel, once opened (and while it is the one shown).
    pub find: Option<find::FindState>,
    /// The link panel, while it is the one shown.
    pub link: Option<link_panel::LinkState>,
    /// スタイルの変更's panel, while it is the one shown.
    pub(crate) style_edit: Option<style_panel::StyleEditState>,
    pub(crate) cell_border_edge: Option<usize>,
    pub(crate) paragraph_border_edge: Option<usize>,
    pub font_edit: Option<font_panel::FontEditState>,
    pub color_edit: Option<color_panel::ColorEditState>,
    pub paragraph_edit: Option<paragraph_panel::ParagraphEditState>,
    pub tab_edit: Option<tab_panel::TabEditState>,
    pub(crate) picture_edit: Option<picture_panel::PictureEditState>,
    pub compress_panel: Option<crate::shell::compress::CompressPanel>,
    pub(crate) table_size: Option<table_size_panel::TableSizeState>,
    /// 線種と網かけ's panel (K0151), while it is the one shown.
    pub(crate) borders_shading: Option<borders_shading::BordersShadingState>,
    pub(crate) table_formula: Option<table_formula_panel::TableFormulaState>,
    /// The comments' panel, while it is the one shown.
    pub(crate) comments: Option<comments::CommentState>,
    /// ルビ's panel, once opened.
    pub ruby: Option<ruby_panel::RubyState>,
    pub fit_text_edit: Option<fit_text_panel::FitTextState>,
    pub(crate) tate_edit: Option<tate_chu_yoko_panel::TateChuYokoState>,
    /// コンテンツ コントロールのプロパティ's panel, while it is the one shown.
    pub(crate) control: Option<control_panel::ControlState>,
    /// 入力フォーム (#270): the pane that fills the form fields of the document.
    pub(crate) form_fill: Option<form_fill_panel::FormFillState>,
    /// テキスト ボックスの文字's panel, while it is the one shown.
    pub text_box: Option<text_box_panel::TextBoxState>,
    /// 差し込み印刷's panel and its data (宛先一覧).
    pub merge: Option<merge_panel::MergeState>,
    /// A floating text box whose text is being edited in place.
    pub box_edit: Option<text_box_panel::BoxEdit>,
    /// A floating text box being dragged.
    pub shape_drag: Option<text_box_panel::BoxDrag>,
    /// What the press on a floating shape does if the mouse goes up without moving (`shape_click::decide_shape_click`, asked at the press,
    /// before the press selects: GitHub issue #366): the shape, the answer and the page's point pressed (points).
    pub(crate) shape_click: Option<(ibis_doc_model::FlowPos, crate::shell::shape_click::ClickAnswer, (f32, f32))>,
    /// A selected shape pressed with the copy key (page, point): let go without moving, it is taken off the selection; dragged, it is copied (#478).
    pub(crate) unselect_on_click: Option<(usize, f32, f32)>,
    /// 数式 (Math) panel, while it is the one shown.
    pub docx_math: Option<math_panel::DocxMathState>,
    /// クイックパーツ (Quick Parts) panel, while it is the one shown.
    pub(crate) quick_parts: Option<quick_parts::QuickPartsState>,
    /// ドキュメントの検査 (Document Inspector) panel, while it is the one shown.
    pub(crate) inspect_panel: Option<inspect_panel::DocInspectState>,
    /// 互換性チェック (Compatibility Checker) panel, while it is the one shown.
    pub(crate) compatibility_panel: Option<compatibility_panel::DocCompatibilityState>,
    /// 印刷の設定 (Print Settings: DOCX-SEC-013, 015, 016)
    pub(crate) print_settings: print_panel::DocxPrintSettings,
    pub print_panel: Option<print_panel::DocxPrintPanelState>,
    /// 資料文献の管理 (Source Manager: DOCX-REF-016)
    pub(crate) source_manager: Option<source_manager::SourceManagerState>,
    /// 類義語辞典 (Thesaurus: DOCX-REVIEW-019)
    pub(crate) thesaurus: Option<thesaurus::ThesaurusState>,
    /// イマーシブ リーダー (Immersive Reader: DOCX-ACCESS-010)
    pub(crate) immersive_reader: Option<immersive_reader::ImmersiveReaderState>,
    /// ミニ ツールバー (Mini Toolbar: DOCX-OPTIONS-001)
    pub(crate) mini_toolbar: Option<mini_toolbar::MiniToolbarState>,
    /// 画面のヒントのスタイル (ScreenTip Style: DOCX-OPTIONS-002)
    pub(crate) screentip: Option<screentip::ScreenTipState>,
    /// ドラッグ編集と選択方法 (DOCX-OPTIONS-005)
    pub(crate) drag_select: Option<drag_select::DragSelectOptionsState>,
    /// 破損文書の開いて修復 (DOCX-FILE-020)
    pub(crate) repair: Option<repair::RepairDocumentPanel>,
    /// テンプレートの添付とスタイルの更新 (DOCX-STYLE-017, DOCX-FILE-009)
    pub template_panel: Option<template::TemplateAttachPanel>,
    /// The fix担当's panels (ページ設定).
    pub helper: help_panels::HelpPanels,
    /// Selection Pane (オブジェクトの選択と表示).
    pub(crate) selection_pane: bool,
    pub(crate) selection_reorder: crate::shell::chrome::data_table::ListState,
    /// Accessibility Checker (アクセシビリティ チェック).
    pub(crate) accessibility_panel: bool,
    pub(crate) accessibility_selected: Option<usize>,
    /// Cached scan result keyed by `(FlowDocument Arc ptr, UI Language)` so render frames never re-scan (Rule 08).
    pub(crate) accessibility_cache: Option<(
        std::sync::Arc<ibis_doc_model::FlowDocument>,
        crate::shell::i18n::Language,
        Vec<accessibility::AccessibilityIssue>,
        bool,
    )>,
    /// Word's Navigation Pane active tab (見出し / ページ / 結果).
    pub(crate) navigation_tab: NavigationTab,
    /// Word's Navigation Pane search query.
    pub(crate) nav_query: String,
    /// 上書き入力モード (Word's Overtype mode).
    pub(crate) overtype: bool,
    /// 新しいリスト スタイルの定義 (DOCX-LIST-011)
    pub(crate) list_style: Option<list_style_panel::ListStyleState>,
    /// 文書テーマ・テーマ色・テーマフォントのカスタマイズ (DOCX-STYLE-012, DOCX-STYLE-013)
    pub theme_panel: Option<crate::shell::theme_panel::ThemePanel>,
    /// 折返し点の編集モード (DOCX-FLOAT-006)
    pub(crate) editing_wrap_points: bool,
    /// マスター文書（サブ文書管理）サイドバーパネル (DOCX-TOC-016)
    pub(crate) master_doc_panel: Option<editing::MasterDocPanelState>,
    /// 手描き注釈・インク描画・インク エディター (DOCX-IMAGE-019, DOCX-INK-001〜007, DOCX-INK-010)
    pub docx_ink: Option<ink::DocxInkState>,
    /// スクリーンリーダーの操作・ランドマーク移動 (DOCX-ACCESS-007)
    pub(crate) screen_reader: Option<accessibility::DocxScreenReaderState>,
    /// 読み上げ (DOCX-ACCESS-009)
    pub(crate) read_aloud: Option<accessibility::DocxReadAloudState>,
    /// ウィンドウの分割比率 (DOCX-VIEW-019). None = 分割なし, Some(ratio) = 上下分割 (例: 0.5).
    pub(crate) split: Option<f32>,
    /// 分割時の上部ペインの独立スクロールハンドル (DOCX-VIEW-019).
    pub(crate) split_scroll: ScrollHandle,
    /// 分割境界バーのドラッグ中フラグ (DOCX-VIEW-019).
    pub(crate) split_dragging: bool,
    /// 分割時に直近でアクティブになったペイン (DOCX-VIEW-019: true = 上部, false = 下部).
    pub(crate) split_active: bool,
    /// 閲覧モード (DOCX-VIEW-005).
    pub(crate) read_mode: bool,
    /// フォーカス表示モード (DOCX-VIEW-006).
    pub(crate) focus_mode: bool,
    /// ページの左右移動モード (DOCX-VIEW-008). false = 縦方向スクロール (既定), true = 左右ページ移動 (Side to Side).
    pub(crate) page_movement_side_to_side: bool,
}

/// A document's editor: its pages are laid out from the text and shown
/// stacked in one scrolling column under a ruler, like Word's print layout.
pub struct Document;

mod dialog_hooks;
mod event_hooks;
mod infobar_hooks;
/// What a touch gesture on the page can change in this state (`shell::format::GestureView`, #209). Every field is named in
/// `gesture_snapshot`: one added later does not compile until it is decided whether a touch can change it (name it and keep it
/// below) or not (`field: _`). A drag or edit that cannot be copied is kept as "there was none" (`*_was_none`): a cancelled touch
/// ends it.
pub struct GestureSnapshot {
    caret: Option<FlowPos>,
    anchor: Option<FlowPos>,
    extra_selections: Vec<(FlowPos, FlowPos)>,
    hf_return: Option<FlowPos>,
    goal_x: Option<f32>,
    pending: Option<InsertFormat>,
    dragging: bool,
    draw_box: Option<draw_table::DrawBox>,
    border_drag: Option<table_border::TableBorderDrag>,
    shape_drag: Option<text_box_panel::BoxDrag>,
    split_dragging: bool,
    web_width_drag: Option<view_mode::WebWidthDrag>,
    box_edit_was_none: bool,
}

impl crate::shell::format::GestureView for State {
    type Snapshot = GestureSnapshot;

    fn gesture_snapshot(&self) -> GestureSnapshot {
        let State {
            autocorrect_off: _,
            dark_page_synced: _,
            dark_page_generation: _,
            dark_page_appearance_dark: _,
            dark_page_override: _,
            draw_table_mode: _,
            compare_options: _,
            draw_box,
            border_drag,
            border_hover: _,
            web_width_drag,
            cell_end: _,
            flow_cells_cache: _,
            autocorrect: _,
            characters: _,
            pending_page: _,
            caret,
            anchor,
            extra_selections,
            hf_return,
            goal_x,
            pending,
            format_brush: _,
            marked: _,
            marked_clauses: _,
            laid_out: _,
            history: _,
            shapes_named_on: _,
            dragging,
            find: _,
            link: _,
            style_edit: _,
            cell_border_edge: _,
            paragraph_border_edge: _,
            font_edit: _,
            color_edit: _,
            paragraph_edit: _,
            tab_edit: _,
            picture_edit: _,
            compress_panel: _,
            table_size: _,
            borders_shading: _,
            table_formula: _,
            comments: _,
            ruby: _,
            fit_text_edit: _,
            tate_edit: _,
            control: _,
            text_box: _,
            merge: _,
            box_edit,
            shape_drag,
            shape_click: _,
            unselect_on_click: _,
            docx_math: _,
            quick_parts: _,
            inspect_panel: _,
            compatibility_panel: _,
            print_settings: _,
            print_panel: _,
            source_manager: _,
            thesaurus: _,
            immersive_reader: _,
            mini_toolbar: _,
            screentip: _,
            drag_select: _,
            repair: _,
            template_panel: _,
            helper: _,
            selection_pane: _,
            form_fill: _,
            selection_reorder: _,
            accessibility_panel: _,
            accessibility_selected: _,
            accessibility_cache: _,
            navigation_tab: _,
            nav_query: _,
            overtype: _,
            list_style: _,
            theme_panel: _,
            editing_wrap_points: _,
            master_doc_panel: _,
            docx_ink: _,
            screen_reader: _,
            read_aloud: _,
            split: _,
            split_scroll: _,
            split_dragging,
            split_active: _,
            read_mode: _,
            focus_mode: _,
            page_movement_side_to_side: _,
        } = self;
        GestureSnapshot {
            caret: caret.clone(),
            anchor: anchor.clone(),
            extra_selections: extra_selections.clone(),
            hf_return: hf_return.clone(),
            goal_x: goal_x.clone(),
            pending: pending.clone(),
            dragging: dragging.clone(),
            draw_box: draw_box.clone(),
            border_drag: border_drag.clone(),
            shape_drag: shape_drag.clone(),
            split_dragging: split_dragging.clone(),
            web_width_drag: web_width_drag.clone(),
            box_edit_was_none: box_edit.is_none(),
        }
    }

    fn gesture_restore(&mut self, snapshot: GestureSnapshot) {
        self.caret = snapshot.caret;
        self.anchor = snapshot.anchor;
        self.extra_selections = snapshot.extra_selections;
        self.hf_return = snapshot.hf_return;
        self.goal_x = snapshot.goal_x;
        self.pending = snapshot.pending;
        self.dragging = snapshot.dragging;
        self.draw_box = snapshot.draw_box;
        self.border_drag = snapshot.border_drag;
        self.shape_drag = snapshot.shape_drag;
        self.split_dragging = snapshot.split_dragging;
        self.web_width_drag = snapshot.web_width_drag;
        if snapshot.box_edit_was_none { self.box_edit = None; }
    }
}

impl_format_state!(State, ibis_formats::Kind::Document);

#[ibis_office_macros::editor_ext(Docx)]
impl BaseEditor {
    /// A document's state, when a document is open.
    pub fn doc_state(&self) -> Option<&State> {
        self.format_state::<State>()
    }

    pub fn doc_state_mut(&mut self) -> Option<&mut State> {
        self.format_state_mut::<State>()
    }
}

/// The context menus of a document's modes and of what the caret is in (`FormatInfo::outer_contexts`).
fn outer_contexts(state: &crate::shell::menu_context::ContextState) -> Vec<crate::shell::menu_context::ContextMenu> {
    use crate::shell::menu_context::ContextMenu::*;
    let mut out = Vec::new();
    if state.header_footer {
        out.push(HeaderFooter);
    }
    if state.outline_view {
        out.push(Outline);
    }
    if state.caret_in_table {
        out.extend([TableDesign, TableLayout]);
    }
    if state.in_equation {
        out.push(Equation);
    }
    out
}

impl FormatEditor for Document {
    /// The body (and the text of a shape in it) is a place text is typed into: the Emacs keys are its keys (`emacs_keys.rs`).
    fn text_keys_here(_editor: &BaseEditor, window: &Window, _cx: &App) -> bool {
        window.context_stack().iter().any(|c| c.contains(editing::TEXT_CONTEXT) || c.contains(editing::BOX_CONTEXT))
    }
    fn note_open_failed(path: &std::path::Path) {
        repair::note_open_failed(path);
    }
    fn note_opened(path: &std::path::Path) {
        repair::note_opened(path);
    }
    /// What the document itself cannot be edited by (#331: the editing marks are not shown): marked as final, recommended read-only until 編集を有効にする, 閲覧モード (and the viewing
    /// interaction mode, which takes `--read-only`), a read-only protection. Comments only and forms only can be edited, so they are not here.
    fn edit_blocked_by_file(editor: &BaseEditor) -> bool {
        editor.is_mark_as_final() || editor.is_read_mode() || editor.is_viewing_mode() || editor.is_protection_read_only()
    }
    const INFO: &'static crate::shell::format::FormatInfo = &crate::shell::format::FormatInfo {
        order: 0,
        extension: ibis_formats::document_types::EXT_DOCX,
        new_file_name: || crate::shell::i18n::text("_shell.document-1-docx"),
        untitled_key: "_shell.document-1-docx",
        office: crate::shell::format::OfficeApp {
            name: "Word",
            setting_key: "office_path.word",
            #[cfg(target_os = "macos")]
            bundle: "Microsoft Word.app",
            #[cfg(target_os = "windows")]
            exe: "WINWORD.EXE",
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            open_key: "window.open-in-word",
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            logo_svg: include_bytes!("../logo/open_in_word.svg"),
        },
        new_command: "file.new.document",
        command_menus: {
            use crate::shell::chrome::MenuId as M;
            &[M::File, M::Edit, M::View, M::Insert, M::Format, M::Tools, M::Window, M::Help]
        },
        icon: "description",
        color: 0x2f6fd6,
        context_tones: [
            crate::shell::menu_context::ContextTone { fg: 0x1f56b8, bg: 0x2f6fd6, bg_alpha: 0.12 },
            crate::shell::menu_context::ContextTone { fg: 0x8fb4ff, bg: 0x8fb4ff, bg_alpha: 0.16 },
        ],
        menus: &crate::shell::menu_layout::DOCUMENT_MENUS,
        fold_order: {
            use crate::shell::chrome::MenuId;
            &[MenuId::Mailings, MenuId::References, MenuId::Design, MenuId::Layout, MenuId::Review]
        },
        sidebars: sidebars::SIDEBARS,
        mask: crate::shell::commands::KindMask::DOCX,
        several_windows: Some(crate::shell::format::SeveralWindows { compare_left_right: true, follow_shape_edits: false, number_in_title_bar: false }),
        shapes: crate::shell::format::ShapeRules { in_shell: false, several: false, try_first: true, cmyk: true, break_is_typed: true },
        outer_contexts,
        font_substitutes: false,
        drawing_canvas: true,
        new_badge_color: 0x2f6fd6,
        search_history_key: "menu-search.history.document",
        px_per_inch_at_100: crate::shell::editor::PX_PER_INCH_AT_100,
        #[cfg(not(target_family = "wasm"))]
        save_formats: ibis_formats::document_types::SAVE_FORMATS_DOCUMENT,
    };

    fn box_edit_active(editor: &BaseEditor) -> bool {
        editor.doc_state().is_some_and(|s| s.box_edit.is_some())
    }

    fn box_text_edit(editor: &BaseEditor) -> Option<&crate::shell::text_edit::TextEditing> {
        editor.doc_state().and_then(|s| s.box_edit.as_ref()).map(|b| &b.edit)
    }

    fn box_text_edit_mut(editor: &mut BaseEditor) -> Option<&mut crate::shell::text_edit::TextEditing> {
        editor.doc_state_mut().and_then(|s| s.box_edit.as_mut()).map(|b| &mut b.edit)
    }

    fn box_edit_body(editor: &BaseEditor) -> Option<&ibis_doc_model::TextBody> {
        let at = editor.doc_state().and_then(|s| s.box_edit.as_ref())?.at;
        editor.shape_text_body_at(at)
    }

    fn box_edit_commit(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
        editor.commit_box_edit(window, cx);
    }

    fn box_edit_splice(editor: &mut BaseEditor, start: usize, remove: usize, insert: &str, typing: bool, cx: &mut Context<BaseEditor>) -> Option<bool> {
        editor.docx_box_edit_splice(start, remove, insert, typing, cx)
    }

    fn box_edit_changed(editor: &mut BaseEditor) {
        editor.sync_docx_edited_box_resource();
    }

    fn box_edit_positions(editor: &BaseEditor) -> Option<crate::render::rich_text::TextPositions> {
        editor.doc_state().and_then(|s| s.box_edit.as_ref()).map(|b| b.positions.clone())
    }

    fn box_edit_window_frame(editor: &BaseEditor) -> Option<(Bounds<Pixels>, f32)> {
        editor.docx_box_window_frame()
    }

    fn box_edit_goal_x(editor: &BaseEditor) -> Option<(usize, f32)> {
        editor.doc_state().and_then(|s| s.box_edit.as_ref()).and_then(|b| b.goal_x)
    }

    fn box_edit_set_goal_x(editor: &mut BaseEditor, goal: (usize, f32)) {
        if let Some(b) = editor.doc_state_mut().and_then(|s| s.box_edit.as_mut()) {
            b.goal_x = Some(goal);
        }
    }

    fn new_file_shown(editor: &mut BaseEditor, cx: &mut Context<BaseEditor>) {
        editor.apply_docx_default_design(cx);
    }

    fn theme_panel(editor: &BaseEditor) -> Option<&crate::shell::theme_panel::ThemePanel> {
        editor.doc_state()?.theme_panel.as_ref()
    }

    fn theme_panel_open(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
        editor.open_docx_theme_panel(window, cx)
    }

    fn theme_panel_apply(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
        editor.apply_docx_theme_panel(window, cx)
    }

    fn theme_palette_apply(editor: &mut BaseEditor, id: &str, _window: &mut Window, cx: &mut Context<BaseEditor>) {
        editor.apply_docx_theme_colors(id, cx)
    }

    fn open_print_panel(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) -> bool {
        editor.commit_edit(window, cx);
        editor.open_doc_print_panel(window, cx);
        true
    }

    fn prepare_print_or_export(editor: &mut BaseEditor, cx: &mut Context<BaseEditor>) {
        editor.prepare_print_or_export(cx);
    }

    fn export_args(editor: &BaseEditor) -> Vec<String> {
        // 印刷オプション (DOCX-OPTIONS-010, DOCX-SEC-014) and screen markup view (#436):
        // the exporting run prints as the window's settings and review display mode say.
        let prefs = editor.doc_prefs();
        let mut args = Vec::new();
        if prefs.print_backgrounds {
            args.push("--print-backgrounds".to_string());
        }
        if prefs.print_hidden_text {
            args.push("--print-hidden-text".to_string());
        }
        // Said either way: the CLI's own default (`--export pdf` with neither) leaves the markup out (K0192 #400), the window prints as its setting says.
        args.push(if prefs.print_markup { "--print-markup" } else { "--no-print-markup" }.to_string());
        let view = &editor.resources.markup_view;
        match view.mode {
            flow_layout::MarkupDisplayMode::All => {}
            flow_layout::MarkupDisplayMode::Simple => {
                args.push("--markup-mode".to_string());
                args.push("simple".to_string());
            }
            flow_layout::MarkupDisplayMode::None => {
                args.push("--markup-mode".to_string());
                args.push("none".to_string());
            }
            flow_layout::MarkupDisplayMode::Original => {
                args.push("--markup-mode".to_string());
                args.push("original".to_string());
            }
        }
        if let Some(reviewers) = &view.shown_reviewers {
            if reviewers.is_empty() {
                args.push("--markup-no-reviewers".to_string());
            } else {
                for name in reviewers.iter() {
                    args.push("--markup-reviewer".to_string());
                    args.push(name.clone());
                }
            }
        }
        args
    }

    /// What an .odt does not keep of the document (the writer keeps the text, tables and pictures: `ibis_odf::odt_unkept`), asked about before the file is written.
    #[cfg(not(target_family = "wasm"))]
    fn save_loss(editor: &BaseEditor, path: &std::path::Path) -> Option<String> {
        if !ibis_formats::document_types::path_has_ext(path, ibis_formats::document_types::EXT_ODT) {
            return None;
        }
        let doc = editor.presentation().flow.as_ref()?;
        let names: Vec<String> = ibis_odf::odt_unkept(doc).into_iter().map(|key| crate::shell::i18n::text(&format!("docx.odt-unkept.{key}")).to_string()).collect();
        // Nothing left out: no question before the file is written.
        if names.is_empty() { None } else { Some(names.join(", ")) }
    }

    fn pdf_job(editor: &BaseEditor, printing: bool) -> Result<crate::shell::format::PdfJob, String> {
        let bytes = editor.current_bytes()?;
        if !printing {
            return Ok(crate::shell::format::PdfJob { bytes, slides: None, format: "pdf", args: None });
        }
        let (slides, args) = editor.docx_print_job_args();
        let (format, args) = match args {
            Some(args) => {
                let format = if args.iter().any(|a| a == "pdf-image") { "pdf-image" } else { "pdf" };
                let filtered: Vec<String> = args.into_iter().filter(|a| a != "--export" && a != "pdf-image").collect();
                (format, Some(filtered))
            }
            None => ("pdf", None),
        };
        Ok(crate::shell::format::PdfJob { bytes, slides, format, args })
    }

    fn ruler_panel(editor: &mut BaseEditor, cx: &mut Context<BaseEditor>) -> Option<crate::shell::chrome::SidebarPanel> {
        editor.ruler_panel(cx)
    }

    /// The picture pane stays behind the compression dialog it opened (K0134 P-25).
    fn dialog_background_panel(editor: &mut BaseEditor, child_key: Option<&'static str>, cx: &mut Context<BaseEditor>) -> Option<crate::shell::chrome::SidebarPanel> {
        let retain_picture = child_key == Some("docx_compress_panel") && editor.doc_state().is_some_and(|s| s.picture_edit.is_some());
        if retain_picture { editor.picture_panel(cx) } else { None }
    }

    /// The paragraph dialog stays behind the tabs dialog it opened (K0134 P-11).
    fn dialog_parent_panel(editor: &mut BaseEditor, child_key: Option<&'static str>, cx: &mut Context<BaseEditor>) -> Option<crate::shell::chrome::SidebarPanel> {
        match child_key {
            Some("tab_panel") => editor.paragraph_panel(cx),
            Some("tab_stop_editor") => editor.tab_child_panel(cx),
            Some(crate::shell::autocorrect::ENTRY_DIALOG_KEY) => editor.doc_autocorrect_list_panel(cx),
            _ => None,
        }
    }

    fn sidebar_blocked_by_dialog(editor: &BaseEditor) -> bool {
        editor.dialog.active && editor.dialog.key == Some("docx_compress_panel") && editor.doc_state().is_some_and(|s| s.picture_edit.is_some())
    }

    fn extra_dialogs(editor: &mut BaseEditor, cx: &mut Context<BaseEditor>) -> Vec<crate::shell::format::ExtraDialog> {
        use crate::shell::dialog::DialogMode;
        use crate::shell::format::ExtraDialog;
        let mut dialogs = Vec::new();
        for (panel, key, held) in editor.merge_workflow_dialogs(cx) {
            dialogs.push(ExtraDialog { panel, key, mode: DialogMode::Modal, footer_from_sidebar: false, resets_panel_mode: false, held: Some(held) });
        }
        if let Some(panel) = editor.tab_row_extra_dialog(cx) {
            dialogs.push(ExtraDialog { panel, key: "tab_stop_editor", mode: DialogMode::Modal, footer_from_sidebar: false, resets_panel_mode: false, held: None });
        }
        dialogs
    }

    fn relayout_if_changed(editor: &mut BaseEditor) {
        editor.relayout_if_changed();
    }

    fn view_from_model(editor: &mut BaseEditor) {
        editor.sync_document_view_mode();
    }

    /// Undo and Redo bring back the selection too (`history_selection.rs`).
    fn history_applied(editor: &mut BaseEditor, cx: &mut Context<BaseEditor>) {
        editor.select_after_history(cx);
    }

    /// The other window's edit: the view mode follows and the pages are laid out again.
    fn model_from_peer(editor: &mut BaseEditor) {
        editor.sync_document_view_mode();
        editor.relayout_if_changed();
    }

    /// フォントの置換: the fonts of the document's text runs.
    fn used_fonts(editor: &BaseEditor) -> Vec<String> {
        editor.flow().map(|d| replace_fonts::document_used_fonts(d)).unwrap_or_default()
    }

    fn used_text(editor: &BaseEditor) -> Option<String> {
        editor.flow().map(|d| replace_fonts::document_used_text(d))
    }

    fn replace_fonts(editor: &mut BaseEditor, target: &str, replacement: &str, cx: &mut Context<BaseEditor>) -> usize {
        let Some((commands, count)) = editor.flow().map(|d| replace_fonts::document_replace_commands(d, target, replacement)) else { return 0 };
        if count > 0 {
            editor.run_flow(commands, cx);
        }
        count
    }

    /// The document's own interval of the autorecover snapshots (its save frequency).
    fn autorecover_minutes(editor: &BaseEditor) -> Option<u32> {
        editor.flow().and_then(|f| f.save_frequency)
    }

    fn set_autorecover_minutes(editor: &mut BaseEditor, minutes: u32, cx: &mut Context<BaseEditor>) {
        let freq = Some(minutes);
        // Setting the interval is not an edit: on an unedited document it does not start an undo history
        // (the document stays unmodified, so the timer has nothing to save).
        if editor.document.can_undo() {
            editor.run_flow(vec![ibis_doc_model::FlowCommand::SetSaveFrequency(freq)], cx);
        } else if let Some(flow) = editor.document.ids().flow.as_mut() {
            std::sync::Arc::make_mut(flow).save_frequency = freq;
        }
    }

    /// A window's view over a reload: the caret and the other end of the selection (`view_state.rs`).
    fn view_kept(editor: &BaseEditor) -> Option<Box<dyn std::any::Any>> {
        Some(Box::new(editor.keep_doc_view()))
    }

    fn view_put_back(editor: &mut BaseEditor, kept: &dyn std::any::Any, _: Option<f32>, _: Point<Pixels>, _: &mut Window, cx: &mut Context<BaseEditor>) -> bool {
        if let Some(view) = kept.downcast_ref::<view_state::KeptView>() {
            editor.put_doc_view_back(view, cx);
        }
        false
    }

    fn set_font_size(editor: &mut BaseEditor, pt: f32, _: &mut Window, cx: &mut Context<BaseEditor>) {
        editor.docx_set_font_size(pt, cx);
    }

    fn searchable_menu_entries(editor: &BaseEditor, id: &str) -> Option<Vec<crate::shell::chrome::MenuEntry>> {
        editor.doc_font_menu_entries(id)
    }

    fn crop_fields_synced(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
        editor.sync_picture_crop_fields(window, cx);
    }

    // ⌘B ⌘I ⌘U in a text box: the box's text is the document's runs.
    fn toggle_text_characters(editor: &mut BaseEditor, toggle: crate::shell::text_keys::CharacterToggle, cx: &mut Context<BaseEditor>) -> bool {
        editor.toggle_box_edit_characters(toggle, cx);
        true
    }

    // Escape, after the window's dialogs: drop a drag in progress, or leave header/footer editing
    // when focus is on `window_focus` outside the `DocEditor` key context (e.g. after pressing the
    // title-row close pill and reopening from the menu).
    fn cancel_tool_late(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) -> bool {
        if editor.cancel_pointer_drag(cx) {
            return true;
        }
        if editor.is_header_footer_editing() {
            editor.leave_header_footer_editing(cx);
            editor.focus_surface(window, cx);
            return true;
        }
        false
    }

    fn touch_hits_selection(editor: &BaseEditor, position: Point<Pixels>, reach: f32) -> bool {
        editor.touch_on_selected_shape(position, reach)
    }

    fn drop_pictures(editor: &mut BaseEditor, items: Vec<(String, Vec<u8>)>, position: Point<Pixels>, window: &mut Window, cx: &mut Context<BaseEditor>) -> bool {
        editor.drop_doc_pictures(items, position, window, cx)
    }

    fn touch_grab_selection_handle(editor: &mut BaseEditor, position: Point<Pixels>, reach: f32) -> Option<Point<Pixels>> {
        editor.touch_grab_selection_handle(position, reach)
    }

    fn register_actions(root: Stateful<Div>, cx: &mut Context<BaseEditor>) -> Stateful<Div> {
        root
            .on_action(cx.listener(|this, _: &crate::ScrollLineUp, _, cx| this.scroll_lines(-1.0, cx)))
            .on_action(cx.listener(|this, _: &crate::ScrollLineDown, _, cx| this.scroll_lines(1.0, cx)))
            .on_action(cx.listener(|this, _: &crate::ScrollToStart, _, cx| this.scroll_to_end(false, cx)))
            .on_action(cx.listener(|this, _: &crate::ScrollToEnd, _, cx| this.scroll_to_end(true, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::split_axis::ToggleSplit, _, cx| this.toggle_document_split(cx)))
    }

    fn infobar_kind(editor: &BaseEditor) -> Option<crate::shell::infobar::InfoBarKind> {
        editor.docx_infobar_kind()
    }

    fn infobar_action(editor: &mut BaseEditor, kind: crate::shell::infobar::InfoBarKind, window: &mut Window, cx: &mut Context<BaseEditor>) {
        editor.docx_infobar_action(kind, window, cx);
    }

    fn infobar_title_suffix(editor: &BaseEditor, kind: crate::shell::infobar::InfoBarKind) -> Option<String> {
        (kind == crate::shell::infobar::InfoBarKind::Compatibility).then(|| editor.docx_compatibility_mode_name().to_string())
    }

    fn close_dialog(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) -> bool {
        editor.docx_close_dialog(window, cx)
    }

    fn discard_dialog(editor: &mut BaseEditor, key: &'static str) {
        editor.discard_docx_dialog(key);
    }

    /// The symbols panel opens (`shell/symbols.rs`): the document's own panels give way to it.
    fn panel_opening(editor: &mut BaseEditor, panel: crate::shell::shape_state::ShapePanel) {
        if panel != crate::shell::shape_state::ShapePanel::Symbols {
            return;
        }
        let Some(state) = editor.doc_state_mut() else { return };
        state.find = None;
        state.link = None;
        state.style_edit = None;
        state.font_edit = None;
        state.color_edit = None;
        state.paragraph_edit = None;
        state.picture_edit = None;
        state.table_size = None;
        state.borders_shading = None;
        state.comments = None;
        state.ruby = None;
        state.text_box = None;
        state.merge = None;
    }

    fn autocorrect_dialog_parent_open(editor: &BaseEditor) -> bool {
        editor.doc_state().and_then(|s| s.autocorrect.as_ref()).is_some()
    }

    fn autocorrect_panel_mut(editor: &mut BaseEditor) -> Option<&mut crate::shell::autocorrect::AutoCorrectPanel> {
        editor.doc_state_mut().and_then(|s| s.autocorrect.as_mut())
    }

    /// The chart's data grid is kept with the document's chart panel (`HelpPanels::chart_data`), and goes when it does.
    fn chart_data_window(editor: &BaseEditor) -> Option<&crate::shell::chart_data::DataWindow> {
        editor.doc_state().and_then(|s| s.helper.chart_data.as_ref())
    }

    fn chart_data_slot(editor: &mut BaseEditor) -> Option<&mut Option<crate::shell::chart_data::DataWindow>> {
        editor.doc_state_mut().map(|s| &mut s.helper.chart_data)
    }

    /// A document's chart is in its text: found by its id alone.
    fn read_chart_data(editor: &BaseEditor, source: &ibis_formats::Source, _slide: ibis_doc_model::SlideId, shape: ibis_doc_model::ShapeId) -> Result<ibis_formats::ChartData, ibis_formats::Error> {
        source.doc_chart_data(editor.presentation(), shape)
    }

    fn can_open_chart_data(editor: &BaseEditor, source: &ibis_formats::Source, _slide: ibis_doc_model::SlideId, shape: ibis_doc_model::ShapeId) -> bool {
        source.doc_chart_data_editable(editor.presentation(), shape)
    }

    fn apply_chart_data(editor: &mut BaseEditor, _slide: ibis_doc_model::SlideId, shape: ibis_doc_model::ShapeId, book: &Presentation, data: ibis_formats::ChartData, cx: &mut Context<BaseEditor>) {
        editor.apply_doc_chart_data(shape, book, data, cx)
    }

    fn chart_panel_apply(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
        editor.apply_doc_chart_panel(window, cx)
    }

    /// 常にバックアップ コピーを作成する (a document's, `shell/backup_copy.rs`).
    #[cfg(not(target_family = "wasm"))]
    fn backup_before_write(_editor: &BaseEditor, path: &std::path::Path) {
        if let Ok(Some(copy)) = crate::shell::backup_copy::make_backup(path) {
            log::info!("Created backup copy at: {}", copy.display());
        }
    }

    fn prepare_model(presentation: &mut Presentation, resources: &crate::render::shape_view::Resources, _: &TextSystem, file_name: Option<&str>, reloaded: bool) {
        if reloaded {
            flow_layout::update_fields_on_open(presentation, resources);
        }
        flow_layout::expand_pages(presentation, resources, file_name);
    }

    fn prepare_model_in_turns(
        presentation: &mut Presentation,
        resources: &crate::render::shape_view::Resources,
        _: &TextSystem,
        file_name: Option<&str>,
        progress: &mut ibis_office_shell::format::PrepareProgress,
    ) -> bool {
        progress.of::<layout_turns::Opening>().turn(presentation, resources, file_name, flow_layout::turn_slice())
    }

    const FIND_ESCAPE: ibis_office_shell::format::FindEscape = ibis_office_shell::format::FindEscape::ClearThenDocument;

    fn find_query_input(editor: &BaseEditor) -> Option<Entity<gpui_kit::component::input::InputState>> {
        editor.doc_state().and_then(|d| d.find.as_ref()).map(|f| f.query.clone())
    }

    const PAGE_NOUN: &'static str = "docx.mod.page";
    const FIT_TOOLTIP: &'static str = "docx.mod.zoom-page-width";
    /// The pages are laid out from the text; no text box is put on them.
    const SHAPES: bool = false;

    fn new_prefs() -> Box<dyn std::any::Any> {
        Box::new(prefs::Prefs::default())
    }

    /// A document saved in the outline view opens with the navigation pane.
    /// A document saved with `w:doNotDisplayPageBoundaries` opens with white space hidden (#468).
    fn document_loaded(editor: &mut BaseEditor) {
        if editor.presentation().flow.as_ref().is_some_and(|f| f.view_mode == ibis_doc_model::DocumentViewMode::Outline) {
            editor.outline_open = true;
        }
        let hide_on_open = editor.presentation().flow.as_ref().is_some_and(|f| f.do_not_display_page_boundaries);
        editor.doc_prefs_mut().show_white_space = !hide_on_open;
        editor.sync_hide_white_space();
    }

    fn resources_renewed(editor: &mut BaseEditor) {
        // The window's own display of hidden text goes on with the next document (the ¶ button is the window's).
        let show_hidden = editor.marks_show_hidden();
        editor.resources.markup_view.show_hidden_text = show_hidden;
        if editor.is_document() && editor.is_web_layout_mode() {
            editor.resources.web_layout_width_pt = Some(editor.web_layout_effective_text_width_pt());
        } else {
            editor.resources.web_layout_width_pt = None;
        }
        editor.sync_hide_white_space();
    }

    fn new_state(presentation: &Presentation, _: &mut Window, _: &mut Context<BaseEditor>) -> Box<dyn FormatState> {
        let characters = presentation.flow.as_deref().map_or(0, doc_ui::count_characters);
        // The caret starts at the beginning, as in Word.
        let caret = presentation.flow.as_deref().and_then(|d| {
            d.body.iter().find_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(FlowPos::new(p.id, 0)) } else { None })
        });
        // A document saved in 閲覧モード opens in it.
        let read_mode = presentation.flow.as_ref().is_some_and(|f| f.view_mode == ibis_doc_model::DocumentViewMode::Reading);
        Box::new(State { characters, caret, laid_out: presentation.flow.clone(), read_mode, ..State::default() })
    }

    /// At 141% by default (#154).
    fn initial_zoom(_: &BaseEditor) -> Option<f32> {
        Some(1.41)
    }

    /// A page wider than the window at the zoom the document opens at is fitted to the window's width (see `FormatEditor::narrow_open_zoom`).
    fn narrow_open_zoom(editor: &BaseEditor, view_width: f32) -> Option<f32> {
        // K0261 R6: in Web Layout a narrow window reflows body width rather than shrinking zoom to fit an A4 sheet.
        if editor.is_web_layout_mode() {
            return editor.zoom;
        }
        let zoom = editor.zoom?;
        let widest = editor.page_sizes().iter().map(|p| p.width).max().unwrap_or(0) as f32;
        if widest * zoom_scale(zoom) + 2.0 * doc_ui::SIDE_MARGIN > view_width { None } else { Some(zoom) }
    }

    fn workspace_content(editor: &BaseEditor, workspace: Size<Pixels>) -> WorkspaceContent {
        doc_ui::flow_content(workspace, &editor.display_page_sizes(), editor.zoom.map(zoom_scale), editor.page_gap(), editor.is_page_movement_side_to_side())
    }

    /// Non-pointer zoom anchors on the visible caret (Word 365 W1/WH/WO, `#470`).
    fn zoom_anchor(editor: &BaseEditor, ws: Bounds<Pixels>) -> Option<Point<Pixels>> {
        editor.doc_zoom_anchor(ws)
    }

    /// The page in view keeps its place on both axes as the zoom changes (and when the
    /// pages are fitted to the width).
    fn zoom_scroll_offset(
        editor: &BaseEditor,
        before: &WorkspaceContent,
        after: &WorkspaceContent,
        old: Point<Pixels>,
        ws: Bounds<Pixels>,
        anchor: Point<Pixels>,
    ) -> Option<Point<Pixels>> {
        Some(editor.flow_zoom_offset(before, after, old, ws, anchor))
    }

    /// PageDown / PageUp scroll to the next or previous page.
    fn step_page(editor: &mut BaseEditor, forward: bool, _: &mut Window, cx: &mut Context<BaseEditor>) -> bool {
        editor.step_page(forward, cx);
        true
    }

    /// フォーカス (DOCX-VIEW-006): only the pages are shown.
    fn chrome_hidden(editor: &BaseEditor) -> bool {
        editor.is_focus_mode()
    }

    fn link_under_pointer(editor: &BaseEditor, position: Point<Pixels>) -> bool {
        editor.doc_link_under_pointer(position).is_some()
    }

    fn link_pressed(editor: &mut BaseEditor, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<BaseEditor>) -> bool {
        editor.handle_document_link_pointer(event, window, cx)
    }

    /// トリミング works on the picture at the caret, on its page (`docx/picture_crop.rs`).
    fn crop_target(editor: &BaseEditor) -> Option<(crate::shell::crop_mode::CropTarget, ibis_doc_model::EmuRect, ibis_doc_model::Crop)> {
        editor.flow_crop_target()
    }

    fn crop_keep(editor: &mut BaseEditor, target: &crate::shell::crop_mode::CropTarget, full: ibis_doc_model::EmuRect, crop: ibis_doc_model::Crop, cx: &mut Context<BaseEditor>) {
        editor.keep_flow_crop(target, full, crop, cx);
    }

    fn crop_pointer(editor: &BaseEditor, target: &crate::shell::crop_mode::CropTarget, position: Point<Pixels>) -> Option<(f64, f64)> {
        editor.flow_crop_pointer(target, position)
    }

    /// Pasted shapes go into the text at the caret.
    fn paste_shapes_in_text(editor: &mut BaseEditor, shapes: Vec<ibis_doc_model::Shape>, groups: Vec<ibis_doc_model::ShapeGroup>, cx: &mut Context<BaseEditor>) -> bool {
        editor.paste_shapes_at_caret(shapes, groups, cx)
    }

    /// フォント… and 段落… of the right-click menu of the text: the panels the Home toolbar's font and line-spacing menus reach.
    fn body_popup_lines(editor: &BaseEditor) -> Vec<crate::shell::chrome::MenuEntry> {
        use crate::shell::chrome::MenuItem;
        let genko = editor.genko_fixes_text_size();
        vec![
            MenuItem::tr("docx.context.font").icon("text_format").disabled(genko).on(|e, w, cx| e.open_font_edit(w, cx)).into(),
            MenuItem::tr("docx.context.paragraph").icon("format_line_spacing").disabled(genko).on(|e, w, cx| e.open_paragraph_edit(None, w, cx)).into(),
        ]
    }

    /// The panes of the sidebar table a document opens without a command of its own.
    fn open_sidebar(editor: &mut BaseEditor, id: &'static str, window: &mut Window, cx: &mut Context<BaseEditor>) {
        match id {
            "sidebar.spelling" => editor.open_doc_spelling(window, cx),
            "sidebar.thesaurus" => editor.open_thesaurus_panel(window, cx),
            "sidebar.screen-reader" => editor.open_docx_screen_reader_panel(cx),
            "sidebar.read-aloud" => editor.open_docx_read_aloud(cx),
            "sidebar.ink" => editor.open_docx_ink_panel(cx),
            _ => {}
        }
    }

    /// The context menus' state: the table and the equation the caret is in, the header or footer being edited, the outline
    /// view, and the picture, chart or shape selected.
    fn selection_context(editor: &BaseEditor, state: &mut crate::shell::menu_context::ContextState) {
        state.caret_in_table = editor.table_at_caret().is_some();
        state.in_equation = editor.docx_math_at_caret().is_some();
        state.header_footer = editor.is_header_footer_editing();
        state.outline_view = editor.document_view_mode() == ibis_doc_model::DocumentViewMode::Outline;
        state.objects = editor.selected_document_objects();
    }

    /// Where the user types, for the toolbar over the soft keyboard (K0064): a table's cell, or a paragraph of a list.
    fn soft_keyboard_target(editor: &BaseEditor) -> Option<crate::shell::keyboard_toolbar::Target> {
        use crate::shell::keyboard_toolbar::Target;
        if editor.table_at_caret().is_some() {
            return Some(Target::Table);
        }
        let doc = editor.flow().cloned()?;
        let in_list = editor.ordered_selection().and_then(|(s, _)| ibis_doc_model::flow_command::paragraph(&doc, s.para)).is_some_and(|p| p.list.is_some());
        in_list.then_some(Target::List)
    }

    /// The pages are in one column: scroll to the page.
    fn show_page(editor: &mut BaseEditor, slide: SlideId, _: &mut Window, cx: &mut Context<BaseEditor>) -> bool {
        if let Some(index) = editor.presentation().slide_index(slide) {
            editor.current_slide = slide;
            editor.selection = None;
            editor.scroll_to_page(index, cx);
        }
        true
    }

    /// The title row's 「ヘッダーとフッターを閉じる」 (the shell's red pill, as the slide master's) while the header or footer is
    /// edited: a click puts the caret back in the body.
    fn title_mode_button(editor: &BaseEditor, weak: &WeakEntity<BaseEditor>, _icon_only: bool) -> Option<AnyElement> {
        if !editor.is_header_footer_editing() {
            return None;
        }
        let close: crate::shell::chrome::Handler = std::rc::Rc::new(|this: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>| {
            this.leave_header_footer_editing(cx);
            this.focus_surface(window, cx);
        });
        Some(crate::shell::chrome::close_mode_button("docx-header-footer-close", "docx.header-footer.close", weak, &close))
    }

    /// The page in view is the current one (for the status bar).
    fn before_render(editor: &mut BaseEditor, _: &mut Window, cx: &mut Context<BaseEditor>) {
        // The marks' settings were changed in ツール > 設定… or the UI language changed (#438):
        // this window re-reads its defaults/settings (the hidden text changes the layout).
        let generation = crate::shell::settings_dialog::docx_marks_generation();
        let language = crate::shell::i18n::language();
        if editor.doc_prefs().marks_generation != generation || editor.doc_prefs().marks_language != language {
            let options = prefs::FormattingMarksOptions::default();
            {
                let p = editor.doc_prefs_mut();
                p.marks_generation = generation;
                p.marks_language = language;
                p.formatting_marks_options = options;
            }
        }
        // View-only (`?view=1`, the host's read-only document) begins with its own switches off, and the hidden text follows what is shown now (#331); the settings and the window's own
        // switches (editing) are not touched by it.
        let view_only = editor.is_view_only_window();
        if editor.doc_prefs().view_only_seen != view_only {
            {
                let p = editor.doc_prefs_mut();
                p.view_only_seen = view_only;
                p.view_marks_open = false;
                p.view_marks_options = prefs::FormattingMarksOptions::NONE;
            }
        }
        let show_hidden = editor.marks_show_hidden();
        if editor.resources.markup_view.show_hidden_text != show_hidden {
            editor.resources.markup_view.show_hidden_text = show_hidden;
            editor.relayout_now(cx);
        }
        // Sync per-document dark-page state with `docx.view.dark-page` setting and live OS appearance (#471).
        let dark_page_gen = crate::shell::settings_dialog::docx_dark_page_generation();
        let is_dark_app = crate::shell::palette::is_dark();
        let next_dark_page = if let Some(st) = editor.doc_state_mut() {
            let setting_changed = !st.dark_page_synced || st.dark_page_generation != dark_page_gen;
            let appearance_changed = st.dark_page_appearance_dark != is_dark_app;
            if setting_changed {
                st.dark_page_synced = true;
                st.dark_page_generation = dark_page_gen;
                st.dark_page_appearance_dark = is_dark_app;
                st.dark_page_override = None;
                Some(crate::shell::settings_dialog::docx_dark_page_effective(is_dark_app))
            } else if appearance_changed {
                st.dark_page_appearance_dark = is_dark_app;
                if st.dark_page_override.is_none() {
                    Some(crate::shell::settings_dialog::docx_dark_page_effective(is_dark_app))
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };
        if let Some(desired) = next_dark_page
            && editor.resources.dark_page != desired
        {
            editor.resources.dark_page = desired;
            crate::flow_layout::clear_layout_caches();
        }
        editor.sync_hide_white_space();
        editor.relayout_if_changed();
        let index = editor.visible_page();
        if let Some(slide) = editor.presentation().slides.get(index) {
            editor.current_slide = slide.id;
        }
    }

    /// Word's print layout: the ruler over the pages, and no page list.
    fn render_body(editor: &mut BaseEditor, _: &mut Window, cx: &mut Context<BaseEditor>) -> AnyElement {
        editor.note_history_after();
        let is_immersive = editor.is_immersive_reader_enabled();
        let is_focus = editor.is_focus_mode() || is_immersive;
        let mut pages = div().flex().flex_col().flex_1().min_w_0().min_h_0();
        if is_immersive {
            pages = pages.child(editor.render_immersive_reader_toolbar(cx));
        }
        if let Some(bar) = editor.render_infobar(cx) {
            pages = pages.child(bar);
        }
        if let Some(bar) = editor.render_recovery_banner(cx) {
            pages = pages.child(bar);
        }
        if editor.is_repaired {
            pages = pages.child(editor.render_docx_repair_banner(cx));
        }
        // Over a phone's keyboard the rulers' room is the text's.
        let low = editor.typing_room_is_low();
        let show_v_ruler = !is_focus && !low && !editor.is_web_layout_mode() && editor.doc_prefs().vertical_ruler_open;
        let theme = cx.theme().clone();
        if !is_focus && !low && editor.doc_prefs().ruler_open {
            if show_v_ruler {
                let corner = BaseEditor::render_ruler_corner(theme.border, editor.ruler_unit)
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.cycle_ruler_unit(cx)));
                let h_ruler = editor.render_ruler(theme.border, theme.font_family.clone());
                let ruler_row = div()
                    .flex()
                    .flex_row()
                    .flex_shrink_0()
                    .w_full()
                    .child(corner)
                    .child(div().flex_1().min_w_0().child(h_ruler));
                pages = pages.child(ruler_row);
            } else {
                pages = pages.child(editor.render_ruler(theme.border, theme.font_family.clone()));
            }
        }
        let mut content_row = div().flex().flex_1().min_w_0().min_h_0().relative();
        if show_v_ruler {
            content_row = content_row.flex_row().child(editor.render_vertical_ruler(theme.border, theme.font_family.clone()));
        } else {
            content_row = content_row.flex_col();
        }

        let (imm_bg, imm_max_w, imm_overlay) = if is_immersive {
            (
                editor.immersive_reader_state().map(|s| s.page_color.bg_color()),
                editor.immersive_reader_state().and_then(|s| s.column_width.max_width_px()),
                editor.render_immersive_line_focus_overlay(cx),
            )
        } else {
            (None, None, None)
        };
        if let Some(bg) = imm_bg {
            pages = pages.bg(bg);
        }

        let doc_ws = editor.render_document_workspace(cx);
        if let Some(max_w) = imm_max_w {
            content_row = content_row.items_center().child(div().w_full().max_w(px(max_w)).flex_1().min_h_0().child(doc_ws));
        } else {
            content_row = content_row.child(doc_ws);
        }
        if let Some(overlay) = imm_overlay {
            content_row = content_row.child(overlay);
        }

        let pages = pages.child(content_row);
        // Word's Navigation Pane (ナビゲーション ウィンドウ):
        // left of the pages: Headings (見出し), Pages (ページ), Results (検索結果).
        let outline = (!is_focus && editor.outline_open).then(|| {
            let tab = editor.doc_state().map_or(NavigationTab::Headings, |s| s.navigation_tab);
            let nav_query = editor.doc_state().map(|s| s.nav_query.clone()).unwrap_or_default();

            // 見出し・ページ・結果 are the common tab control (`chrome::tab_control_with_mode`, K0105).
            const NAV_TABS: [(NavigationTab, &str); 3] = [
                (NavigationTab::Headings, "docx.navigation.headings"),
                (NavigationTab::Pages, "docx.navigation.pages"),
                (NavigationTab::Results, "docx.navigation.results"),
            ];
            let tabs = div().px(px(12.)).pb(px(8.)).child(crate::shell::chrome::tab_control_with_mode(
                NAV_TABS.iter().map(|(_, label)| crate::shell::i18n::text(label)),
                NAV_TABS.iter().position(|(t, _)| *t == tab).unwrap_or(0),
                "nav-tabs",
                crate::shell::chrome::TabMode::Equal,
                |this: &mut BaseEditor, i, cx| this.set_navigation_tab(NAV_TABS[i].0, cx),
                cx,
            ));

            let content: AnyElement = match tab {
                NavigationTab::Headings => {
                    let items = editor.outline();
                    if items.is_empty() {
                        div().px(px(16.)).py(px(8.)).text_size(px(12.)).text_color(rgb(0x888888))
                            .child(crate::shell::i18n::text("docx.navigation.no-headings"))
                            .into_any_element()
                    } else {
                        // A heading's paragraph number (第1章, 1.2 ...) comes before its text, as Word's Navigation Pane and Outline view show it (#296).
                        let labels = editor.flow().map(|d| ibis_doc_model::list_labels(d)).unwrap_or_default();
                        let elements: Vec<AnyElement> = items
                            .into_iter()
                            .enumerate()
                            .map(|(i, (level, text, id))| {
                                let text = match labels.get(&id).map(|l| l.trim()).filter(|l| !l.is_empty()) {
                                    Some(label) => format!("{label} {text}"),
                                    None => text,
                                };
                                // ▾ open / ▸ closed, for a heading with something under it.
                                let has_content = editor.heading_has_content(id);
                                let collapsed = editor.heading_collapsed(id);
                                let marker = div()
                                    .id(("outline-fold", i))
                                    .w(px(14.))
                                    .text_size(px(11.));
                                let marker = if has_content {
                                    marker.cursor_pointer().child(if collapsed { "▸" } else { "▾" }).on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        let now = this.heading_collapsed(id);
                                        this.set_heading_collapsed(id, !now, cx);
                                    }))
                                } else {
                                    marker
                                };
                                div()
                                    .id(("outline", i))
                                    .flex()
                                    .flex_row()
                                    .pl(px(6.0 + 14.0 * (level.saturating_sub(1)) as f32))
                                    .pr(px(8.))
                                    .py(px(4.))
                                    .text_size(px(13.))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(rgb(0xe8eaed)))
                                    .child(marker)
                                    .child(SharedString::from(text.clone()))
                                    .on_click(cx.listener(move |this, _, _, cx| this.jump_to(id, cx)))
                                    // The heading dragged onto another goes before it, with what is under it.
                                    .on_drag(outline_ops::DraggedHeading { id, text: text.clone() }, |dragged, _, _, cx| cx.new(|_| outline_ops::DraggedHeadingView(dragged.text.clone())))
                                    .drag_over::<outline_ops::DraggedHeading>(|style, _, _, cx| style.border_t_2().border_color(cx.theme().primary))
                                    .on_drop(cx.listener(move |this, dragged: &outline_ops::DraggedHeading, _, cx| {
                                        if dragged.id != id {
                                            this.move_heading_to(dragged.id, id, cx);
                                        }
                                    }))
                                    .into_any_element()
                            })
                            .collect();
                        // Promote, demote and move the heading under the caret.
                        let op = |id: &'static str, glyph: &'static str, f: fn(&mut BaseEditor, &mut Context<BaseEditor>)| {
                            div().id(id).px(px(8.)).py(px(2.)).rounded_md().cursor_pointer().hover(|s| s.bg(rgb(0xe8eaed))).child(glyph)
                                .on_click(cx.listener(move |this, _, _, cx| f(this, cx)))
                        };
                        let ops = div().flex().flex_row().gap_1().px(px(12.)).pb(px(4.))
                            .child(op("outline-promote", "←", |e, cx| { e.change_heading_level(-1, cx); }))
                            .child(op("outline-demote", "→", |e, cx| { e.change_heading_level(1, cx); }))
                            .child(op("outline-up", "↑", |e, cx| { e.move_heading(true, cx); }))
                            .child(op("outline-down", "↓", |e, cx| { e.move_heading(false, cx); }));
                        div().child(ops).children(elements).into_any_element()
                    }
                }
                NavigationTab::Pages => {
                    let total_pages = editor.page_sizes().len().max(1);
                    let page_cards: Vec<AnyElement> = (0..total_pages)
                        .map(|page_idx| {
                            let label = crate::shell::i18n::format("_docx.page-page", &[("page", &(page_idx + 1))]);
                            div()
                                .id(("nav-page", page_idx))
                                .mx(px(12.))
                                .my(px(4.))
                                .p(px(8.))
                                .rounded_md()
                                .border_1()
                                .border_color(rgb(0xdddddd))
                                .bg(rgb(0xffffff))
                                .hover(|s| s.bg(rgb(0xf5f5f5)).border_color(rgb(0x1a73e8)))
                                .cursor_pointer()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(label)
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.scroll_to_page(page_idx, cx);
                                }))
                                .into_any_element()
                        })
                        .collect();
                    div().children(page_cards).into_any_element()
                }
                NavigationTab::Results => {
                    let flow = editor.flow();
                    let matches = flow.map(|f| find::find_all(&editor.resources.markup_view, f, &nav_query)).unwrap_or_default();
                    let count_text = if nav_query.is_empty() {
                        crate::shell::i18n::text("docx.navigation.search-prompt").to_string()
                    } else {
                        crate::shell::i18n::plural("_docx.count-results", Some(matches.len() as u64), &[("count", &matches.len().to_string())])
                    };

                    let result_cards: Vec<AnyElement> = matches
                        .into_iter()
                        .enumerate()
                        .take(50)
                        .map(|(i, (from, to))| {
                            let snippet = flow.and_then(|f| {
                                for b in &f.body {
                                    if let ibis_doc_model::Block::Paragraph(p) = b {
                                        if p.id == from.para {
                                            let s: String = p.runs.iter().map(|r| match &r.kind {
                                                ibis_doc_model::FlowRunKind::Text(t) => t.as_str(),
                                                ibis_doc_model::FlowRunKind::RichText { text, .. }
                                                | ibis_doc_model::FlowRunKind::PlainText { text, .. }
                                                | ibis_doc_model::FlowRunKind::BuildingBlockGallery { text, .. }
                                                | ibis_doc_model::FlowRunKind::Group { text, .. } => text.as_str(),
                                                ibis_doc_model::FlowRunKind::RepeatingSection { items, selected, .. } => items.get(*selected).map(|s| s.as_str()).unwrap_or(""),
                                                ibis_doc_model::FlowRunKind::FormField(field) => match &field.kind {
                                                    ibis_doc_model::FormFieldKind::CheckBox { checked, .. } => if *checked { "☒" } else { "☐" },
                                                    kind => kind.shown_text(),
                                                },
                                                _ => "",
                                            }).collect();
                                            return Some(s);
                                        }
                                    }
                                }
                                None
                            }).unwrap_or_default();

                            let display_text = if snippet.len() > 60 {
                                format!("{}...", &snippet[..snippet.floor_char_boundary(60)])
                            } else {
                                snippet
                            };

                            div()
                                .id(("nav-match", i))
                                .mx(px(12.))
                                .my(px(3.))
                                .p(px(6.))
                                .rounded_sm()
                                .border_1()
                                .border_color(rgb(0xeeeeee))
                                .hover(|s| s.bg(rgb(0xe8f0fe)).border_color(rgb(0x1a73e8)))
                                .cursor_pointer()
                                .child(div().text_size(px(12.)).child(display_text))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.jump_to_range(from, to, cx);
                                }))
                                .into_any_element()
                        })
                        .collect();

                    div()
                        .child(
                            div()
                                .px(px(12.))
                                .py(px(4.))
                                .text_size(px(12.))
                                .text_color(rgb(0x666666))
                                .child(count_text)
                        )
                        .children(result_cards)
                        .into_any_element()
                }
            };

            div()
                .id("docx-outline")
                .w(px(240.))
                .h_full()
                .flex_shrink_0()
                .overflow_y_scroll()
                .py(px(8.))
                .border_r_1()
                .border_color(rgb(0xe0e0e0))
                .bg(rgb(0xfafafa))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .gap(px(4.))
                        .px(px(12.))
                        .pb(px(6.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(13.))
                                .font_weight(FontWeight::BOLD)
                                .child(crate::shell::i18n::text("docx.navigation.title"))
                        )
                        .child(
                            crate::shell::chrome::panel_close_button(&cx.weak_entity(), crate::shell::chrome::PanelPlace::Navigation, Some(std::rc::Rc::new(|this: &mut BaseEditor, _, cx| {
                                this.outline_open = false;
                                cx.notify();
                            })))
                        )
                )
                .child(tabs)
                .child(content)
        });
        let exit_focus_btn = if is_focus {
            Some(
                div()
                    .id("docx-focus-mode-exit")
                    .absolute()
                    .top(px(16.))
                    .right(px(24.))
                    .px(px(14.))
                    .py(px(6.))
                    .rounded_md()
                    .bg(hsla(0.0, 0.0, 0.1, 0.75))
                    .hover(|h| h.bg(hsla(0.0, 0.0, 0.1, 0.9)))
                    .text_size(px(12.))
                    .text_color(crate::shell::palette::doc(0xffffff))
                    .cursor_pointer()
                    .child(crate::shell::i18n::text("docx.focus.exit"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.set_focus_mode(false, window, cx);
                    })),
            )
        } else {
            None
        };
        div().flex().flex_row().flex_1().min_h_0().relative().children(outline).child(pages).children(exit_focus_btn).into_any_element()
    }

    /// Typing and the input method go to the document while it has a caret.
    fn wants_text_input(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) -> bool {
        editor.doc_accepts_text_input(window, cx)
    }

    fn ime_thick_clause(editor: &BaseEditor) -> Option<Range<usize>> {
        editor.doc_state().and_then(|s| s.marked_clauses.iter().find(|c| c.thick).map(|c| c.range.clone()))
    }

    fn tap_on_text_place(editor: &BaseEditor, point: Point<Pixels>) -> bool {
        editor.doc_tap_on_page(point)
    }

    fn text_for_range(editor: &mut BaseEditor, range: Range<usize>, adjusted: &mut Option<Range<usize>>, window: &mut Window, cx: &mut Context<BaseEditor>) -> Option<String> {
        editor.doc_text_for_range(range, adjusted, window, cx)
    }

    fn selected_text_range(editor: &mut BaseEditor, ignore_disabled_input: bool, window: &mut Window, cx: &mut Context<BaseEditor>) -> Option<UTF16Selection> {
        editor.doc_selected_text_range(ignore_disabled_input, window, cx)
    }

    fn marked_text_range(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) -> Option<Range<usize>> {
        editor.doc_marked_text_range(window, cx)
    }

    fn set_ime_clauses(editor: &mut BaseEditor, clauses: Vec<ImeClause>, window: &mut Window, cx: &mut Context<BaseEditor>) {
        editor.doc_set_ime_clauses(clauses, window, cx)
    }

    fn unmark_text(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) {
        editor.doc_unmark_text(window, cx)
    }

    fn marked_text(editor: &BaseEditor) -> Option<String> {
        editor.doc_state().filter(|s| s.box_edit.is_none()).and_then(|s| s.marked.clone()).filter(|m| !m.is_empty())
    }

    fn replace_text_in_range(editor: &mut BaseEditor, range: Option<Range<usize>>, text: &str, window: &mut Window, cx: &mut Context<BaseEditor>) {
        // A shape that is only selected (white handles) takes no typing, and the letters do not go into the text at the caret either (K0132); a click on its body edits it.
        if !text.is_empty() && editor.shape_is_selected() && editor.doc_state().is_some_and(|s| s.box_edit.is_none()) {
            return;
        }
        editor.doc_replace_text_in_range(range, text, window, cx)
    }

    fn replace_and_mark_text_in_range(editor: &mut BaseEditor, range: Option<Range<usize>>, text: &str, selected: Option<Range<usize>>, window: &mut Window, cx: &mut Context<BaseEditor>) {
        if !text.is_empty() && editor.shape_is_selected() && editor.doc_state().is_some_and(|s| s.box_edit.is_none()) {
            return;
        }
        editor.doc_replace_and_mark_text_in_range(range, text, selected, window, cx)
    }

    fn bounds_for_range(editor: &mut BaseEditor, range: Range<usize>, element: Bounds<Pixels>, window: &mut Window, cx: &mut Context<BaseEditor>) -> Option<Bounds<Pixels>> {
        editor.doc_bounds_for_range(range, element, window, cx)
    }

    /// A character picked in the symbols panel is typed at the caret (over the selection).
    fn insert_symbol(editor: &mut BaseEditor, c: char, _: &mut Window, cx: &mut Context<BaseEditor>) {
        editor.type_text(&c.to_string(), cx);
    }

    /// A picture the screen made (the anonymised medical image) goes in at the caret, as a picture from a file does.
    fn insert_made_picture(editor: &mut BaseEditor, _name: &str, data: Vec<u8>, cx: &mut Context<BaseEditor>) {
        editor.doc_insert_picture(data, ibis_doc_model::MediaFormat::Png, cx);
    }

    fn text_vertical(editor: &mut BaseEditor, _window: &mut Window, _cx: &mut Context<BaseEditor>) -> bool {
        editor.doc_text_vertical()
    }

    fn character_index_for_point(editor: &mut BaseEditor, point: Point<Pixels>, window: &mut Window, cx: &mut Context<BaseEditor>) -> Option<usize> {
        editor.doc_character_index_for_point(point, window, cx)
    }

    #[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
    fn scenarios() -> Vec<(&'static str, fn())> {
        let mut out = scenarios::all();
        out.extend(issue468_tests::all());
        out.extend(k0455_tests::all());
        out.extend(k0458_tests::all());
        out.extend(k0462_tests::all());
        out
    }

    #[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
    fn ignored_scenarios() -> Vec<(&'static str, fn())> {
        let mut out = typeset68::ignored();
        // K0474: the dialog, the libraries, the keys and the marks of the menu still take the body in a box (tasks/doc/test-design/K0462.md).
        out.extend(k0462_tests::ignored());
        out.extend(issue188_rest_tests::ignored());
        out.extend(justify_squeeze_tests::ignored());
        out.extend(issue164_random_lines_tests::ignored());
        out.extend(issue402_word_tests::ignored());
        out.extend(k0116_tests::ignored());
        out.extend(k0192_phase_c_tests::ignored());
        out.extend(k0192_header_anchored_and_tables::ignored());
        out.push(("docx::fallback_carry_count_corpus", fallback_carry::count_corpus));
        out.push(("docx::issue54_page_counts", issue54_mark_room_tests::page_counts));
        #[cfg(target_os = "macos")]
        out.extend(corpus_report::ignored());
        out
    }

    /// Modal and modeless dialogs of the document screen: evaluated ahead of the right pane so open resident panels (AI assistant, Find, Mail Merge...) never shadow dialogs (K0247).
    fn dialog(editor: &mut BaseEditor, _window: &mut Window, cx: &mut Context<BaseEditor>) -> Option<crate::shell::chrome::SidebarPanel> {
        editor.font_panel(cx).map(|panel| panel.modal_named("font_panel")).or_else(|| editor.color_panel(cx).map(|panel| panel.modal_named("color_panel"))).or_else(|| editor.table_size_panel(cx).map(|panel| panel.modal_named("table_size_panel"))).or_else(|| editor.table_formula_panel(cx).map(|panel| panel.modal_named("table_formula_panel"))).or_else(|| editor.docx_compress_panel(cx).map(|panel| panel.modal_named("docx_compress_panel"))).or_else(|| editor.tab_row_child_panel(cx)).or_else(|| editor.tab_child_panel(cx)).or_else(|| editor.paragraph_panel(cx).map(|panel| panel.modal_named("paragraph_panel"))).or_else(|| editor.style_panel(cx).map(|panel| panel.modal_named("style_panel"))).or_else(|| editor.link_panel(cx).map(|panel| panel.modal_named("link_panel"))).or_else(|| editor.tate_chu_yoko_panel(cx).map(|panel| panel.modal_named("tate_chu_yoko_panel"))).or_else(|| editor.ruby_panel(cx).map(|panel| panel.modal_named("ruby_panel").submit_type(crate::shell::dialog::SubmitType::Enter))).or_else(|| editor.fit_text_panel(cx).map(|p| p.modal_named("fit_text_panel"))).or_else(|| editor.doc_page_setup_panel(cx).map(|panel| panel.modal_named("doc_page_setup_panel"))).or_else(|| editor.notes_panel(cx).map(|panel| panel.modal_named("notes_panel"))).or_else(|| editor.bookmark_panel(cx).map(|panel| panel.modal_named("bookmark_panel"))).or_else(|| editor.watermark_panel(cx).map(|panel| panel.modal_named("watermark_panel"))).or_else(|| editor.new_style_panel(cx).map(|panel| panel.modal_named("new_style_panel"))).or_else(|| editor.symbol_panel(cx).map(|panel| panel.modal_named("symbol_panel"))).or_else(|| editor.field_panel(cx).map(|panel| panel.modal_named("field_panel"))).or_else(|| editor.caption_panel(cx).map(|panel| panel.modal_named("caption_panel"))).or_else(|| editor.doc_properties_panel(cx).map(|panel| panel.modal_named("doc_properties_panel"))).or_else(|| editor.cross_reference_panel(cx).map(|panel| panel.modal_named("cross_reference_panel"))).or_else(|| editor.update_toc_panel(cx).map(|panel| panel.modal_named("update_toc_panel"))).or_else(|| editor.user_info_panel(cx).map(|panel| panel.modal_named("user_info_panel"))).or_else(|| editor.kinsoku_panel(cx).map(|panel| panel.modal_named("kinsoku_panel"))).or_else(|| editor.go_to_panel(cx).map(|panel| panel.modeless_named("go_to_panel"))).or_else(|| editor.doc_chart_panel(cx).map(|panel| panel.modal_named("doc_chart_panel"))).or_else(|| editor.control_panel(cx).map(|panel| panel.modal_named("control_panel"))).or_else(|| editor.doc_autocorrect_panel(cx).map(|panel| panel.modal_named(crate::shell::autocorrect::dialog_key(editor.doc_state().and_then(|s| s.autocorrect.as_ref()).is_some_and(|p| p.entry_open), "doc_autocorrect_panel")))).or_else(|| editor.autorecover_settings_panel(cx).map(|panel| panel.modal_named("autorecover_settings_panel"))).or_else(|| editor.recover_unsaved_panel(cx).map(|panel| panel.modal_named("recover_unsaved_panel"))).or_else(|| editor.docx_math_panel(cx).map(|panel| panel.modal_named("docx_math_panel"))).or_else(|| editor.doc_inspect_panel(cx).map(|panel| panel.modal_named("doc_inspect_panel"))).or_else(|| editor.doc_compatibility_panel(cx).map(|panel| panel.modal_named("doc_compatibility_panel"))).or_else(|| editor.doc_print_panel(cx).map(|panel| panel.modal_named("doc_print_panel"))).or_else(|| editor.doc_source_manager_panel(cx).map(|panel| panel.modal_named("doc_source_manager_panel"))).or_else(|| editor.doc_repair_panel(cx).map(|panel| panel.modal_named("doc_repair_panel"))).or_else(|| editor.doc_template_panel(cx).map(|panel| panel.modal_named("doc_template_panel"))).or_else(|| editor.list_style_panel(cx).map(|panel| panel.modal_named("list_style_panel"))).or_else(|| editor.docx_theme_panel(cx).map(|panel| panel.modal_named("docx_theme_panel")))
    }

    /// Resident right-pane panels of the document screen (ordered centrally by `shell/chrome.rs` right-pane stack; no special exception for mail merge, K0251).
    fn sidebar(editor: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>) -> Option<crate::shell::chrome::SidebarPanel> {
        editor.form_fill_sync(window, cx);
        editor.picture_pane_sync(window, cx);
        editor.sync_text_box_panel(window, cx);
        editor.picture_panel(cx).or_else(|| editor.tab_panel(cx)).or_else(|| editor.comments_panel(cx)).or_else(|| editor.find_panel(cx)).or_else(|| editor.text_box_panel(cx)).or_else(|| editor.word_count_panel(cx)).or_else(|| editor.selection_pane_panel(cx)).or_else(|| editor.accessibility_panel(cx)).or_else(|| editor.doc_spelling_panel(cx)).or_else(|| editor.quick_parts_panel(cx)).or_else(|| editor.doc_thesaurus_panel(cx)).or_else(|| editor.master_doc_panel(cx)).or_else(|| editor.docx_ink_panel(cx)).or_else(|| editor.docx_screen_reader_panel(cx)).or_else(|| editor.docx_read_aloud_panel(cx)).or_else(|| editor.form_fill_panel(cx)).or_else(|| editor.borders_shading_panel(cx)).or_else(|| editor.merge_panel(cx))
    }

    fn right_pane_candidates(editor: &BaseEditor) -> Vec<&'static str> {
        let Some(s) = editor.doc_state() else { return Vec::new() };
        let mut out = Vec::new();
        if s.picture_edit.is_some() { out.push("picture_panel"); }
        if s.tab_edit.is_some() && s.paragraph_edit.is_none() { out.push("tab_panel"); }
        if s.comments.is_some() { out.push("comments_panel"); }
        if s.find.is_some() { out.push("find_panel"); }
        if s.text_box.is_some() { out.push("text_box_panel"); }
        if s.helper.word_count.is_some() { out.push("word_count_panel"); }
        if s.selection_pane { out.push("selection_pane_panel"); }
        if s.accessibility_panel { out.push("accessibility_panel"); }
        if s.helper.spelling.is_some() { out.push("doc_spelling_panel"); }
        if s.quick_parts.is_some() { out.push("quick_parts_panel"); }
        if s.thesaurus.is_some() { out.push("doc_thesaurus_panel"); }
        if s.master_doc_panel.is_some() { out.push("master_doc_panel"); }
        if s.docx_ink.is_some() { out.push("docx_ink_panel"); }
        if s.screen_reader.as_ref().is_some_and(|sr| sr.open) { out.push("docx_screen_reader_panel"); }
        if s.read_aloud.as_ref().is_some_and(|ra| ra.open) { out.push("docx_read_aloud_panel"); }
        if s.form_fill.is_some() { out.push("form_fill_panel"); }
        if s.borders_shading.is_some() { out.push("borders_shading_panel"); }
        if s.merge.as_ref().is_some_and(|m| m.visible) { out.push("merge_panel"); }
        out
    }

    fn render_right_pane_panel(editor: &mut BaseEditor, key: &'static str, window: &mut Window, cx: &mut Context<BaseEditor>) -> Option<crate::shell::chrome::SidebarPanel> {
        editor.form_fill_sync(window, cx);
        editor.picture_pane_sync(window, cx);
        editor.sync_text_box_panel(window, cx);
        match key {
            "picture_panel" => editor.picture_panel(cx),
            "tab_panel" => editor.tab_panel(cx),
            "comments_panel" => editor.comments_panel(cx),
            "find_panel" => editor.find_panel(cx),
            "text_box_panel" => editor.text_box_panel(cx),
            "word_count_panel" => editor.word_count_panel(cx),
            "selection_pane_panel" => editor.selection_pane_panel(cx),
            "accessibility_panel" => editor.accessibility_panel(cx),
            "doc_spelling_panel" => editor.doc_spelling_panel(cx),
            "quick_parts_panel" => editor.quick_parts_panel(cx),
            "doc_thesaurus_panel" => editor.doc_thesaurus_panel(cx),
            "master_doc_panel" => editor.master_doc_panel(cx),
            "docx_ink_panel" => editor.docx_ink_panel(cx),
            "docx_screen_reader_panel" => editor.docx_screen_reader_panel(cx),
            "docx_read_aloud_panel" => editor.docx_read_aloud_panel(cx),
            "form_fill_panel" => editor.form_fill_panel(cx),
            "borders_shading_panel" => editor.borders_shading_panel(cx),
            "merge_panel" => editor.merge_panel(cx),
            _ => None,
        }
    }

    fn close_right_pane_panel(editor: &mut BaseEditor, key: &'static str, _window: &mut Window, _cx: &mut Context<BaseEditor>) {
        let Some(s) = editor.doc_state_mut() else { return };
        match key {
            "picture_panel" => s.picture_edit = None,
            "tab_panel" => s.tab_edit = None,
            "comments_panel" => s.comments = None,
            "find_panel" => s.find = None,
            "text_box_panel" => s.text_box = None,
            "word_count_panel" => s.helper.word_count = None,
            "selection_pane_panel" => s.selection_pane = false,
            "accessibility_panel" => s.accessibility_panel = false,
            "doc_spelling_panel" => s.helper.spelling = None,
            "quick_parts_panel" => s.quick_parts = None,
            "doc_thesaurus_panel" => s.thesaurus = None,
            "master_doc_panel" => s.master_doc_panel = None,
            "docx_ink_panel" => s.docx_ink = None,
            "docx_screen_reader_panel" => { if let Some(sr) = s.screen_reader.as_mut() { sr.open = false; } }
            "docx_read_aloud_panel" => { if let Some(ra) = s.read_aloud.as_mut() { ra.open = false; } }
            "form_fill_panel" => s.form_fill = None,
            "borders_shading_panel" => s.borders_shading = None,
            "merge_panel" => { if let Some(m) = s.merge.as_mut() { m.visible = false; } }
            _ => {}
        }
    }

    /// The title bar's コメントを追加: a comment on the selection.
    fn add_comment(_: &BaseEditor) -> Option<crate::shell::chrome::Handler> {
        Some(std::rc::Rc::new(|this: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>| this.add_new_comment(window, cx)))
    }

    /// The title bar's navigation pane button (ナビゲーション ウィンドウ), filled while the pane is open; its tip says what a click does, as the presentation's
    /// slide list's and notes pane's do (#356).
    fn title_buttons(editor: &BaseEditor) -> Vec<crate::shell::format::TitleButton> {
        vec![crate::shell::format::TitleButton {
            id: "outline",
            icon: "dock_to_right",
            on: editor.outline_open,
            enabled: true,
            tooltip: if editor.outline_open { "_shell.hide-navigation-pane" } else { "_shell.show-navigation-pane" },
            handler: std::rc::Rc::new(|this: &mut BaseEditor, _: &mut Window, cx: &mut Context<BaseEditor>| {
                this.outline_open = !this.outline_open;
                cx.notify();
            }),
        }]
    }

    /// The title bar's コメントを表示: the comments' panel shown or hidden.
    fn ink_panel_open(editor: &BaseEditor) -> bool {
        editor.sidebar_open && editor.doc_state().is_some_and(|s| s.docx_ink.is_some())
    }

    fn close_ink_panel(editor: &mut BaseEditor, cx: &mut Context<BaseEditor>) {
        if let Some(s) = editor.doc_state_mut() {
            s.docx_ink = None;
        }
        cx.notify();
    }

    fn show_comments(editor: &BaseEditor) -> Option<(bool, crate::shell::chrome::Handler)> {
        let shown = editor.sidebar_open && editor.doc_state().is_some_and(|s| s.comments.is_some());
        Some((
            shown,
            std::rc::Rc::new(move |this: &mut BaseEditor, window: &mut Window, cx: &mut Context<BaseEditor>| {
                if shown {
                    if let Some(state) = this.doc_state_mut() {
                        state.comments = None;
                    }
                    cx.notify();
                } else {
                    this.open_comments(window, cx);
                }
            }),
        ))
    }

    fn menus(editor: &BaseEditor, menus: &mut Menus) {
        view_menu::connect(editor, menus);
        toolbar::menus(editor, menus);
    }

    fn format_paint(editor: &BaseEditor) -> Option<(bool, crate::shell::chrome::Handler)> {
        let on = editor.doc_state()?.format_brush.is_some();
        Some((on, std::rc::Rc::new(|this, _, cx| this.toggle_doc_format_brush(cx))))
    }

    fn menu_items(editor: &BaseEditor, part: crate::shell::chrome::MenuPart) -> Vec<crate::shell::chrome::MenuEntry> {
        menu_items::menu_items(editor, part)
    }

    fn toolbar_left(_: &BaseEditor) -> Vec<ToolItem> {
        menu_items::toolbar_left()
    }

    fn toolbar_right(editor: &BaseEditor) -> Vec<ToolItem> {
        toolbar::toolbar_right(editor)
    }

    /// The caret in a picture (its format buttons), in a table (its), or in plain text.
    fn toolbar_scene(editor: &BaseEditor) -> &'static str {
        if editor.picture_at_caret().is_some() {
            "image"
        } else if editor.table_at_caret().is_some() {
            "table"
        } else {
            "none"
        }
    }

    fn show_status_page_count(editor: &BaseEditor) -> bool {
        !editor.is_web_layout_mode()
    }

    fn status_items(editor: &BaseEditor) -> Vec<SharedString> {
        let characters = editor.doc_state().map_or(0, |s| s.characters);
        let mode = if editor.is_overtype() {
            crate::shell::i18n::text("docx.status.overtype")
        } else {
            crate::shell::i18n::text("docx.status.insert")
        };
        let mut items = vec![
            crate::shell::i18n::plural("docx.mod.n-characters", Some(characters as u64), &[("n", &crate::shell::ribbon::thousands(characters))]).into(),
            mode,
        ];
        match editor.interaction_mode() {
            ibis_doc_model::DocumentInteractionMode::Reviewing => {
                items.push(crate::shell::i18n::text("docx.status.interaction-reviewing"));
            }
            ibis_doc_model::DocumentInteractionMode::Viewing => {
                items.push(crate::shell::i18n::text("docx.status.interaction-viewing"));
            }
            ibis_doc_model::DocumentInteractionMode::Editing => {}
        }
        match editor.document_view_mode() {
            ibis_doc_model::DocumentViewMode::Reading => items.push(crate::shell::i18n::text("docx.status.read-mode")),
            ibis_doc_model::DocumentViewMode::Web => items.push(crate::shell::i18n::text("docx.status.web-layout")),
            ibis_doc_model::DocumentViewMode::Outline => items.push(crate::shell::i18n::text("docx.status.outline")),
            ibis_doc_model::DocumentViewMode::Draft => items.push(crate::shell::i18n::text("docx.status.draft")),
            ibis_doc_model::DocumentViewMode::Print => {}
        }
        items
    }
}

/// The lines of the document screen's menus, for another screen that shows the same menus with what it cannot do grey (a PDF that is looked at): the
/// document's own lines of the commands' table at `part`, not connected (a line with no handler is grey).
pub fn viewer_menu_items(editor: &BaseEditor, part: crate::shell::chrome::MenuPart) -> Vec<crate::shell::chrome::MenuEntry> {
    menu_items::menu_items(editor, part)
}

/// The document screen's own buttons of the left part of the toolbar, for the same use.
pub fn viewer_toolbar_left() -> Vec<ToolItem> {
    menu_items::toolbar_left()
}

/// The document screen's right half of the toolbar, for the same use.
pub fn viewer_toolbar_right(editor: &BaseEditor) -> Vec<ToolItem> {
    toolbar::toolbar_right(editor)
}

#[ibis_office_macros::editor_ext(Docx2)]
impl BaseEditor {
    /// Lay the pages out again now (after a change of how they are shown).
    pub(crate) fn relayout_now(&mut self, cx: &mut Context<BaseEditor>) {
        if let Some(state) = self.doc_state_mut() {
            state.laid_out = None;
        }
        self.relayout_if_changed();
        cx.notify();
    }

    /// After an edit (or undo), lay the pages out again and keep the caret
    /// in the document.
    pub(crate) fn relayout_if_changed(&mut self) {
        let Some(flow) = self.presentation().flow.clone() else { return };
        if self.doc_state().is_none_or(|s| s.laid_out.as_ref().is_some_and(|l| Arc::ptr_eq(l, &flow))) {
            return;
        }
        let tab = self.active_tab_mut();
        let resources = &tab.resources;
        let started = crate::debug_timing::start();
        flow_layout::expand_pages(tab.document.ids(), resources, None);
        crate::debug_timing::report("layout", started);
        if self.presentation().slide(self.current_slide).is_none() {
            self.current_slide = self.presentation().slides[0].id;
        }
        let characters = doc_ui::count_characters(&flow);
        let valid = |pos: Option<FlowPos>| {
            let pos = pos?;
            let p = ibis_doc_model::flow_command::paragraph(&flow, pos.para)?;
            Some(FlowPos::new(pos.para, pos.offset.min(p.len())))
        };
        let first = flow.body.iter().find_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(FlowPos::new(p.id, 0)) } else { None });
        let before = self.doc_state().and_then(|s| s.shapes_named_on.clone());
        if let Some(state) = self.doc_state_mut() {
            state.laid_out = Some(flow.clone());
            state.characters = characters;
            state.caret = valid(state.caret).or(first);
            state.anchor = valid(state.anchor);
        }
        // The selected shapes follow their anchors when the text or the shapes before them changed (K0141).
        match before {
            Some(before) if Arc::ptr_eq(&before, &flow) => {}
            Some(before) => self.follow_selected_shapes(&before, &flow),
            None => {
                let kept: Vec<FlowPos> = self.selected_flow_shapes().into_iter().filter_map(|p| valid(Some(p))).collect();
                self.select_flow_shapes(&kept);
            }
        }
        self.normalize_visible_selection();
    }

    /// Word's Navigation Pane: switch active tab (Headings / Pages / Results).
    pub(crate) fn set_navigation_tab(&mut self, tab: NavigationTab, cx: &mut Context<Self>) {
        if let Some(state) = self.doc_state_mut() {
            state.navigation_tab = tab;
        }
        cx.notify();
    }

    /// Word's Navigation Pane: get active tab.
    #[allow(dead_code)]
    pub(crate) fn navigation_tab(&self) -> NavigationTab {
        self.doc_state().map_or(NavigationTab::Headings, |s| s.navigation_tab)
    }

    /// Word's Navigation Pane: set search query.
    #[allow(dead_code)]
    pub(crate) fn set_nav_query(&mut self, query: &str, cx: &mut Context<Self>) {
        if let Some(state) = self.doc_state_mut() {
            state.nav_query = query.to_string();
        }
        cx.notify();
    }

    /// Word's Navigation Pane: get search query.
    #[allow(dead_code)]
    pub(crate) fn nav_query(&self) -> String {
        self.doc_state().map(|s| s.nav_query.clone()).unwrap_or_default()
    }

    /// Jump to a range (selecting from..to) and scroll to it.
    pub(crate) fn jump_to_range(&mut self, from: FlowPos, to: FlowPos, cx: &mut Context<Self>) {
        if let Some(state) = self.doc_state_mut() {
            state.anchor = Some(from);
            state.caret = Some(to);
        }
        self.scroll_to_caret(cx);
        cx.notify();
    }

    /// 新規コメント追加（選択範囲がない場合は情報メッセージボックスを表示）
    pub(crate) fn add_new_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let has_selection = self.doc_state().map_or(false, |s| {
            if let (Some(a), Some(c)) = (s.anchor, s.caret) {
                a != c
            } else {
                false
            }
        });
        if !has_selection {
            // The common message (the same box as every other format's).
            self.show_panel_message(crate::shell::i18n::text("shell.comments.no-selection"), cx);
            return;
        }
        self.open_comments(window, cx);
    }
}

