// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
#![recursion_limit = "256"]
#![cfg_attr(not(feature = "scenarios"), allow(dead_code))]
//! ibisOffice presentation editor front end.
//!
//! The same code runs as a native window (`src/main.rs`) and in the browser as
//! wasm (`run`, exported through wasm-bindgen).


// The editor window and what all formats share (shell/), drawing the
// model (render/), and each format's own editing and views: presentations
// (pptx/), workbooks (xlsx/) and documents (docx/). A format's code stays in
// its directory; see shell/format.rs for how the shell hands over to it.
pub(crate) use ibis_office_base::clock;
// The document screen is its own crate (tasks/doc/crate-split-plan.md, 15); the app and the tests name it `crate::docx`.
pub(crate) use ibis_office_docx as docx;
// (Only the scenarios name it.)
#[cfg(feature = "scenarios")]
pub(crate) use ibis_office_shell::jtd_preview;
#[cfg(any(target_os = "linux", target_os = "android", target_family = "wasm", test))]
mod ui_fonts;
#[cfg(windows)]
mod open_with;
#[cfg(any(windows, target_os = "linux"))]
mod single_instance;
#[cfg(not(any(target_family = "wasm", target_os = "android", target_os = "ios")))]
mod live_link;
// The windows as the catalog's tools reach them (the AIアシスタント's tools; the browser's too, K0110).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod live_windows;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod ai_backend;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
mod host_commands;
// The presentation screen is its own crate (tasks/doc/crate-split-plan.md, 14); the app and its tests name it `crate::pptx`.
pub(crate) use ibis_office_pptx as pptx;
#[cfg(any(headless_export, quicklook_export))]
mod quicklook_one_page;
mod render;
mod register_hooks;
pub use register_hooks::register_hooks;
// `ibisOffice -h`, `--help`, `-V` and `--version`: answered before anything of a window is made (GitHub: a sandbox aborted the start of the application).
#[cfg(not(any(target_family = "wasm", target_os = "android", target_os = "ios")))]
mod cli_help;
mod format_drivers;
// The shell is its own crate (tasks/doc/crate-split-plan.md, 12); the formats and the tests name it `crate::shell`.
pub(crate) use ibis_office_shell as shell;
pub(crate) use shell::actions::*;
pub(crate) use shell::app::*;
// Read by the desktop start (`run_native`), the command-line export and the scenarios.
#[cfg(any(headless_export, all(not(target_family = "wasm"), not(target_os = "android"), not(target_os = "ios"))))]
pub(crate) use shell::read_file::*;
// Only `run_native` marks the stages of the start.
#[cfg(all(not(target_family = "wasm"), not(target_os = "android"), not(target_os = "ios")))]
pub(crate) use shell::timing;
// What the shell took down from here (tasks/doc/crate-split-plan.md, 12.1), under the names the formats use.
pub(crate) use shell::linux_desktop;
// The formats are crates with their own aliases: only the app's checks name it.
#[cfg(any(test, feature = "scenarios"))]
pub(crate) use shell::native_shape_clipboard;
#[cfg(all(headless_export, any(test, feature = "scenarios")))]
pub(crate) use shell::pdf_picture;
// The workbook screen is its own crate (tasks/doc/crate-split-plan.md, 16); the app and the tests name it `crate::xlsx`.
pub(crate) use ibis_office_xlsx as xlsx;
#[cfg(quicklook_export)]
mod ios_host_stubs;
#[cfg(any(headless_export, target_family = "wasm", quicklook_export, in_app_export))]
mod export;
#[cfg(headless_export)]
mod html_export;
#[cfg(any(headless_export, target_family = "wasm", quicklook_export, in_app_export))]
mod export_print;
#[cfg(any(headless_export, target_family = "wasm", quicklook_export, in_app_export))]
mod export_text;
#[cfg(any(headless_export, target_family = "wasm", quicklook_export, in_app_export))]
mod pdf_ua;
#[cfg(any(headless_export, target_family = "wasm", quicklook_export, in_app_export))]
mod pdf_vector;
#[cfg(any(target_family = "wasm", in_app_export))]
mod web_pdf;
#[cfg(target_family = "wasm")]
mod web_pdf_fonts;
#[cfg(headless_export)]
mod ui_snapshot;
mod bench_slideshow;

pub use shell::editor::BaseEditor;

#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/shell/native_quit.rs"]
mod native_quit_scenarios;

#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/offscreen_3d.rs"]
mod offscreen_3d_scenarios;

#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/picture_turn.rs"]
mod picture_turn_scenarios;

#[cfg(all(test, any(target_os = "macos", windows, all(target_os = "linux", feature = "export"))))]
#[path = "tests/offscreen_readback.rs"]
mod offscreen_readback_tests;

#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
mod scenario_list;
/// The scenario program's allocator (it counts the big allocations, k0068_font_memory): declared by `tests/scenarios.rs`, not here.
#[cfg(all(any(target_os = "macos", target_os = "linux"), feature = "scenarios"))]
#[doc(hidden)]
pub use scenario_list::k0068_font_memory::BigAllocations as ScenarioAllocator;

#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
mod pptx_scenarios;

// The text rectangle check of a slide (`crate::export`, the app's): a `#[test]` on Windows, a scenario elsewhere, so it is declared here and
// not under `pptx_scenarios` (which only Mac and Linux build).
#[cfg(all(headless_export, any(all(test, windows), all(any(target_os = "macos", target_os = "linux"), feature = "scenarios"))))]
#[path = "tests/pptx/text_rect.rs"]
mod pptx_text_rect;

// The document's layout checks that export a page (`crate::export`, the app's): they stay in the app (tasks/doc/crate-split-plan.md, 15.2).
#[cfg(any(all(test, windows), all(any(target_os = "macos", target_os = "linux"), feature = "scenarios")))]
#[path = "tests/docx/layout_tests.rs"]
pub(crate) mod docx_layout_tests;
#[cfg(any(all(test, windows), all(any(target_os = "macos", target_os = "linux"), feature = "scenarios")))]
#[path = "tests/docx/layout_tests_grid.rs"]
pub(crate) mod docx_layout_tests_grid;
#[cfg(all(test, windows))]
#[path = "tests/docx/layout_tests_vertical_footnote.rs"]
mod docx_layout_tests_vertical_footnote;
#[cfg(all(test, windows))]
#[path = "tests/docx/layout_tests_space_advance.rs"]
mod docx_layout_tests_space_advance;
#[cfg(any(test, feature = "scenarios"))]
#[path = "tests/test_support.rs"]
pub(crate) mod test_support;
#[cfg(all(test, windows))]
#[path = "tests/docx/layout_tests_hansi_fallback.rs"]
mod docx_layout_tests_hansi_fallback;
#[cfg(all(test, windows))]
#[path = "tests/docx/issue66_emoji_line_height.rs"]
mod docx_issue66_emoji_line_height;
#[cfg(all(test, windows))]
#[path = "tests/docx/pdf_blank_characters.rs"]
mod docx_pdf_blank_characters;
#[cfg(all(test, windows))]
#[path = "tests/docx/layout_tests_mirror_foot.rs"]
mod docx_layout_tests_mirror_foot;
#[cfg(all(test, windows))]
#[path = "tests/docx/layout_tests_smartart_wrap.rs"]
mod docx_layout_tests_smartart_wrap;
#[cfg(all(test, windows))]
#[path = "tests/docx/issue400_comments_print.rs"]
mod docx_issue400_comments_print;
#[cfg(all(test, windows))]
#[path = "tests/docx/issue400_paragraph_borders.rs"]
mod docx_issue400_paragraph_borders;
#[cfg(all(test, windows))]
#[path = "tests/docx/issue400_tables.rs"]
mod docx_issue400_tables;
#[cfg(all(test, windows))]
#[path = "tests/docx/issue400_regress.rs"]
mod docx_issue400_regress;
#[cfg(all(test, windows))]
#[path = "tests/docx/issue400_strict_g5_g6.rs"]
mod docx_issue400_strict_g5_g6;
#[cfg(all(test, windows))]
#[path = "tests/docx/issue400_g4_floating.rs"]
mod docx_issue400_g4_floating;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/k0192_bombs.rs"]
mod docx_k0192_bombs;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/k0192_aptos_widths.rs"]
mod docx_k0192_aptos_widths;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/k0192_linkstyles.rs"]
mod docx_k0192_linkstyles;
#[cfg(any(all(test, headless_export), all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios")))]
#[cfg_attr(not(test), allow(dead_code))]
#[path = "tests/docx/k0192_export_markup.rs"]
pub(crate) mod docx_k0192_export_markup;
#[cfg(any(all(test, headless_export, not(target_os = "macos")), all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios")))]
#[path = "tests/docx/k0242_map_chart.rs"]
pub(crate) mod docx_k0242_map_chart;
#[cfg(all(test, windows))]
#[path = "tests/docx/k0192_tracked_changes_phase_a.rs"]
mod docx_k0192_tracked_changes_phase_a;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/k0192_phase_d.rs"]
mod docx_k0192_phase_d;
#[cfg(any(all(test, headless_export), all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios")))]
#[path = "tests/docx/issue436_pdf_markup_mode.rs"]
pub(crate) mod docx_issue436_pdf_markup_mode;
#[cfg(all(test, windows))]
#[path = "tests/docx/k0192_phase_f_comments.rs"]
mod docx_k0192_phase_f_comments;
#[cfg(all(test, windows))]
#[path = "tests/docx/k0192_phase_f2_brackets.rs"]
mod docx_k0192_phase_f2_brackets;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/k0192_phase_h1_lane1.rs"]
mod docx_k0192_phase_h1_lane1;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/k0192_phase_h1_lane2.rs"]
mod docx_k0192_phase_h1_lane2;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/k0192_phase_h2.rs"]
mod docx_k0192_phase_h2;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/k0278_terms_pdf.rs"]
mod docx_k0278_terms_pdf;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/k0192_phase_h3.rs"]
mod docx_k0192_phase_h3;
#[cfg(any(all(test, headless_export, not(target_os = "macos")), all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios")))]
#[path = "tests/docx/k0192_phase_h4.rs"]
pub(crate) mod docx_k0192_phase_h4;
#[cfg(any(all(test, headless_export, not(target_os = "macos")), all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios")))]
#[path = "tests/pptx/issue249_chart_outer_manual_layout.rs"]
pub(crate) mod pptx_issue249_chart_outer_manual_layout;
#[cfg(all(test, headless_export))]
#[path = "tests/pptx/odp_render_label_place.rs"]
mod pptx_odp_render_label_place;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/chart_host_bands.rs"]
mod docx_chart_host_bands;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/k0192_phase_h5.rs"]
mod docx_k0192_phase_h5;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/k0192_phase_h6.rs"]
mod docx_k0192_phase_h6;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/k0192_phase_h7.rs"]
mod docx_k0192_phase_h7;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/k0192_phase_h8.rs"]
mod docx_k0192_phase_h8;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/k0192_table_spacing.rs"]
mod docx_k0192_table_spacing;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/k0192_header_band.rs"]
mod docx_k0192_header_band;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/k0192_pages_0814.rs"]
mod docx_k0192_pages_0814;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/issue400_no_doc_defaults.rs"]
mod docx_issue400_no_doc_defaults;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/issue400_pct_fixed.rs"]
mod docx_issue400_pct_fixed;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/k0192_box_overlap.rs"]
mod docx_k0192_box_overlap;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/k0192_percent_columns.rs"]
mod docx_k0192_percent_columns;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/emoji_cluster_width.rs"]
mod docx_emoji_cluster_width;
#[cfg(all(test, headless_export))]
#[path = "tests/docx/issue326_genko_gap.rs"]
mod docx_issue326_genko_gap;
#[cfg(any(all(test, headless_export), all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios")))]
#[path = "tests/docx/k0261_web_layout.rs"]
pub(crate) mod docx_k0261_web_layout;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
#[path = "tests/docx/markdown_line_spacing.rs"]
pub(crate) mod docx_markdown_line_spacing;
#[cfg(test)]
#[path = "tests/docx/probe.rs"]
mod docx_probe;
// The workbook's checks that export a page or draw headless (`crate::export`, the app's): they stay in the app (tasks/doc/crate-split-plan.md, 16.2).
#[cfg(all(target_os = "macos", feature = "scenarios"))]
#[path = "tests/xlsx/corpus_report.rs"]
pub(crate) mod xlsx_corpus_report;
#[cfg(all(target_os = "macos", feature = "scenarios"))]
#[path = "tests/xlsx/issue208_axis_format.rs"]
pub(crate) mod xlsx_issue208_axis_format;
#[cfg(all(target_os = "macos", feature = "scenarios"))]
#[path = "tests/xlsx/scenario_issue189.rs"]
pub(crate) mod xlsx_issue189;
#[cfg(all(test, target_os = "windows", feature = "export"))]
#[path = "tests/xlsx/print_bounds.rs"]
mod xlsx_print_bounds;
#[cfg(all(test, target_os = "windows", feature = "export"))]
#[path = "tests/xlsx/k0129_rtl_pdf.rs"]
mod xlsx_k0129_rtl_pdf;
#[cfg(all(test, feature = "export", not(target_os = "macos")))] // #372 T18: Windows and Linux (on macOS the export makes the Mac platform, which must be on the main thread, and libtest runs a test on its own thread)
#[path = "tests/xlsx/issue372_export.rs"]
mod xlsx_issue372_export;
#[cfg(all(test, feature = "export", not(target_os = "macos")))]
#[path = "tests/xlsx/issue372_pixels.rs"]
mod issue372_pixels;
#[cfg(all(test, target_os = "windows", feature = "export"))]
#[path = "tests/xlsx/issue189_print.rs"]
mod xlsx_issue189_print;
#[cfg(all(test, target_os = "windows", feature = "export"))]
#[path = "tests/xlsx/issue429_hidden_borders.rs"]
mod xlsx_issue429_hidden_borders;
#[cfg(all(test, target_os = "windows", feature = "export"))]
#[path = "tests/xlsx/issue189_drawings.rs"]
mod xlsx_issue189_drawings;
#[cfg(all(test, target_os = "windows", feature = "export"))]
#[path = "tests/xlsx/issue189_turned.rs"]
mod xlsx_issue189_turned;
#[cfg(all(test, target_os = "windows", feature = "export"))]
#[path = "tests/xlsx/issue189_rows.rs"]
mod xlsx_issue189_rows;
#[cfg(all(test, target_os = "windows", feature = "export"))]
#[path = "tests/xlsx/issue498_short_rows.rs"]
mod xlsx_issue498_short_rows;
#[cfg(all(test, feature = "export", not(target_os = "macos")))] // #499: Windows and Linux (the export makes the Mac platform on macOS, which must be on the main thread)
#[path = "tests/shell/issue499_xml_forms.rs"]
mod issue499_xml_forms;
#[cfg(all(test, target_os = "windows", feature = "export"))]
#[path = "tests/pptx/k0129_rtl_paragraph_pdf.rs"]
mod pptx_k0129_rtl_paragraph_pdf;
#[cfg(all(test, target_os = "windows", feature = "export"))]
#[path = "tests/pptx/k0129_rtl_table_pdf.rs"]
mod pptx_k0129_rtl_table_pdf;

#[cfg(test)]
#[path = "tests/shell/menu_context_table.rs"]
mod menu_context_table;
#[cfg(all(test, headless_export))]
#[path = "tests/shell/pdf_font_descriptor.rs"]
mod pdf_font_descriptor;

/// The iOS system fonts the app adds to its text system by their file (mapped, not read): the system's fonts are not found on iOS by the font database, so a
/// character none of them (nor the bundled UI font) has is drawn as a box. Apple Symbols is there for the arrows and signs the others lack: the document's
/// editing marks (↵ U+21B5, the paragraph's end and the line break) are in none of the others (Hiragino Sans, PingFang and SF have →, ↓ and ¶ but not ↵), where a
/// Mac's font database finds Apple Symbols, Menlo or STIX by itself.
pub const IOS_SYSTEM_FONTS: [&std::ffi::CStr; 6] = [
    c"HiraginoSans-W3",
    c"HiraginoSans-W6",
    c"PingFangSC-Regular",
    c".AppleSystemUIFont",
    // The colour emoji (sbix) (K0066).
    c"AppleColorEmoji",
    // The arrows and signs of the editing marks.
    c"AppleSymbols",
];

/// The Android system fonts the app reads (the files of `/system/fonts`) and adds to its text system: the font database holds only what the app adds, so a character none of
/// them (nor the bundled UI font) has is drawn as a box. The one that has the editing marks' ↵ (U+21B5; also ↓ and →) is NotoSansSymbols-Regular-Subsetted.ttf: it is in the
/// `/system/fonts` of Android 11 (an OPPO CPH2099) and of Android 17 (API 37), checked on both with their cmaps; the CJK fonts, Roboto and Plex have none of them (¶ and · are in
/// the CJK font and in Plex).
pub const ANDROID_SYSTEM_FONTS: [&str; 6] = [
    "/system/fonts/NotoSansCJK-Regular.ttc",
    "/system/fonts/NotoSerifCJK-Regular.ttc",
    "/system/fonts/Roboto-Regular.ttf",
    "/system/fonts/Roboto-Bold.ttf",
    "/system/fonts/DroidSansMono.ttf",
    // The editing marks' arrows (↵ ↓ →): in Android 11 and in Android 17.
    "/system/fonts/NotoSansSymbols-Regular-Subsetted.ttf",
];

/// Run the scenario tests (`tests/scenarios.rs`; see `shell/scenario.rs`).
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
pub fn run_scenarios(filter: &[String]) -> i32 {
    register_hooks();
    shell::scenario::run(filter, scenario_list::all, scenario_list::ignored)
}
use shell::editor;
use pptx::slideshow;
use xlsx::sheet_ui;

use gpui_kit::*;


/// The carry of the keys an older version kept in the Windows Credential Manager (`read`, `forget`: the vault's two calls). A scenario or test build (`test_build`) never calls them: the vault holds the
/// user's own keys, and a test must neither read nor delete them (K0146 Z7).
#[cfg_attr(not(windows), allow(dead_code))]
fn adopt_old_vault_keys(test_build: bool, read: &dyn Fn(&str) -> Option<String>, forget: &dyn Fn(&str)) -> usize {
    if test_build {
        return 0;
    }
    shell::ai::connection::adopt_keys_from_old_vault(read, forget)
}

#[cfg(test)]
mod old_vault_guard_tests {
    use super::adopt_old_vault_keys;
    use std::cell::Cell;

    /// K0146 Z7: in a test build the old vault is neither read nor emptied (counting fakes: 0 calls). Runs on every system (the function is plain); on Windows `init` calls it with the real vault.
    #[test]
    fn z7_init_does_not_read_the_real_vault_in_a_test_build() {
        let (reads, forgets) = (Cell::new(0), Cell::new(0));
        let carried = adopt_old_vault_keys(true, &|_| { reads.set(reads.get() + 1); Some("sk-test-old".into()) }, &|_| forgets.set(forgets.get() + 1));
        assert_eq!((carried, reads.get(), forgets.get()), (0, 0, 0));
        // The build this test runs in is a test build (so `init` passes `true`).
        assert!(ibis_office_base::app_data::is_test_build());
    }
}

/// Register components, theme and key bindings. Call once, before opening a window.
pub fn init(cx: &mut App) {
    register_hooks();
    shell::settings::migrate_on_startup();
    // A key an older version kept in the Windows Credential Manager is carried to the sealed place once, and the old copy goes (GitHub K0146: a connection made then showed an empty key field).
    #[cfg(windows)]
    {
        use ibis_secret_store::{OsStore, SecretStore as _};
        adopt_old_vault_keys(ibis_office_base::app_data::is_test_build(), &|account| OsStore::new().get(account).ok().flatten(), &|account| {
            let _ = OsStore::new().delete(account);
        });
    }
    #[cfg(not(any(target_family = "wasm", target_os = "android", target_os = "ios")))]
    shell::ai::link::install(cx);
    #[cfg(not(target_family = "wasm"))]
    shell::read_file::register_query_workbook_loader();
    // The window knows the system's fonts; the words (ibis-office-base) ask it for their English names.
    ibis_office_base::i18n::set_english_font_name(shell::font_list::english_name);
    // The names of a typeface in each language, from its font file (GitHub issue #387: 新宋体 and NSimSun are one typeface).
    #[cfg(not(target_family = "wasm"))]
    ibis_office_base::i18n::set_typeface_name(render::shape_view::typeface_name_in);
    gpui_kit::init(cx);
    shell::chrome::dropdown_list::follow_ui_font(cx);
    shell::kept_file_notice::start(cx);
    shell::dialog::init(cx);
    // Questions drawn as ibisOffice's dialogs where the system has none (Linux).
    linux_desktop::install_prompts(cx);
    // The metafile pictures put their text by the metrics of the fonts.
    render::metafile_fonts::install(cx);
    // The chrome follows the system's appearance (light or dark); what is in the document (the pages, the cells,
    // the slides) stays as it is, white paper as in Office. Scrollbars stay hidden until the view scrolls or the
    // pointer is over one (not the system's setting, which may show them always), unless the setting
    // スクロール バーを常に表示 is on.
    shell::palette::follow(cx.window_appearance(), None, cx);
    shell::palette::apply_theme(None, cx);

    let context = Some(editor::CONTEXT);
    let secondary = |key: &str| format!("{}-{key}", secondary_modifier());
    cx.bind_keys([
        KeyBinding::new(&secondary("z"), Undo, context),
        KeyBinding::new(&secondary("y"), Redo, context),
        KeyBinding::new(&secondary("shift-z"), Redo, context),
        KeyBinding::new("delete", DeleteSelection, context),
        KeyBinding::new("backspace", DeleteSelection, context),
        KeyBinding::new("escape", CancelTool, context),
        // 表示の拡大・縮小（メニューの表示どおり。⌘= は ⌘+ のシフトなし）.
        KeyBinding::new(&secondary("+"), ViewZoomIn, context),
        KeyBinding::new(&secondary("="), ViewZoomIn, context),
        KeyBinding::new(&secondary("-"), ViewZoomOut, context),
        KeyBinding::new(&secondary("0"), ViewZoomActual, context),
        KeyBinding::new(&secondary("alt-0"), ViewZoomFit, context),
        KeyBinding::new("ctrl-alt-1", ToggleSlideGridView, context),
        KeyBinding::new("ctrl-alt-2", ToggleOutlineView, context),
        KeyBinding::new("ctrl-alt-3", ToggleNotesPageView, context),
        KeyBinding::new(&secondary("shift-n"), NewEditorWindow, context),
        KeyBinding::new(&secondary("alt-shift-c"), CopyAnimation, context),
        KeyBinding::new(&secondary("alt-shift-v"), PasteAnimation, context),
        KeyBinding::new("pagedown", NextSlide, context),
        KeyBinding::new("pageup", PreviousSlide, context),
        KeyBinding::new("down", NextSlide, Some(editor::WORKSPACE_CONTEXT)),
        KeyBinding::new("up", PreviousSlide, Some(editor::WORKSPACE_CONTEXT)),
        KeyBinding::new("down", NextSlide, Some(editor::LIST_CONTEXT)),
        KeyBinding::new("up", PreviousSlide, Some(editor::LIST_CONTEXT)),
        KeyBinding::new("up", SelectCellUp, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("down", SelectCellDown, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("left", SelectCellLeft, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("right", SelectCellRight, Some(editor::SHEET_CONTEXT)),
        // As in Excel: Control+PageDown / PageUp (and ⌥→ / ⌥← on a Mac)
        // change sheets; PageDown / PageUp alone scroll a screen.
        KeyBinding::new("ctrl-pagedown", NextSheet, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("ctrl-pageup", PreviousSheet, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("alt-right", NextSheet, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("alt-left", PreviousSheet, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("shift-up", ExtendCellsUp, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("shift-down", ExtendCellsDown, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("shift-left", ExtendCellsLeft, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("shift-right", ExtendCellsRight, Some(editor::SHEET_CONTEXT)),
        // As in Excel: Enter moves down and Tab right, with Shift back (Enter and Tab are the workbook's `CellEnter` and `CellTab`, which move when no cell is being edited).
        KeyBinding::new("shift-enter", SelectCellUp, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("shift-tab", SelectCellLeft, Some(editor::SHEET_CONTEXT)),
        // As in Excel: ジャンプ with Control+G or F5 (on a Mac too); to the
        // edge of the data region with Control+arrow (⌘+arrow on a Mac),
        // column A with Home, A1 with Control+Home and the last cell in use
        // with Control+End (Fn+← / Fn+→ on a Mac keyboard give Home / End);
        // Shift stretches the range instead.
        KeyBinding::new("ctrl-g", sheet_ui::GoTo, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("f5", sheet_ui::GoTo, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new(&secondary("up"), sheet_ui::JumpCellUp, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new(&secondary("down"), sheet_ui::JumpCellDown, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new(&secondary("left"), sheet_ui::JumpCellLeft, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new(&secondary("right"), sheet_ui::JumpCellRight, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new(&secondary("shift-up"), sheet_ui::ExtendJumpUp, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new(&secondary("shift-down"), sheet_ui::ExtendJumpDown, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new(&secondary("shift-left"), sheet_ui::ExtendJumpLeft, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new(&secondary("shift-right"), sheet_ui::ExtendJumpRight, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("home", sheet_ui::SelectRowStart, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("end", sheet_ui::SelectRowEnd, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("shift-end", sheet_ui::ExtendRowEnd, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("shift-home", sheet_ui::ExtendRowStart, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("ctrl-home", sheet_ui::SelectFirstCell, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("ctrl-shift-home", sheet_ui::ExtendFirstCell, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("ctrl-end", sheet_ui::SelectLastCell, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("ctrl-shift-end", sheet_ui::ExtendLastCell, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("shift-pagedown", sheet_ui::ExtendPageDown, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("shift-pageup", sheet_ui::ExtendPageUp, Some(editor::SHEET_CONTEXT)),
        // Calculation: F9 recalculates all sheets, Shift+F9 the active sheet.
        KeyBinding::new("f9", sheet_ui::CalculateNow, Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("shift-f9", sheet_ui::CalculateSheet, Some(editor::SHEET_CONTEXT)),
        // A document scrolls, as in Word; PageUp / PageDown (above) go by pages.
        KeyBinding::new("up", ScrollLineUp, Some(editor::DOCUMENT_CONTEXT)),
        KeyBinding::new("down", ScrollLineDown, Some(editor::DOCUMENT_CONTEXT)),
        KeyBinding::new("home", ScrollToStart, Some(editor::DOCUMENT_CONTEXT)),
        KeyBinding::new("end", ScrollToEnd, Some(editor::DOCUMENT_CONTEXT)),
        KeyBinding::new(&secondary("home"), ScrollToStart, Some(editor::DOCUMENT_CONTEXT)),
        KeyBinding::new(&secondary("end"), ScrollToEnd, Some(editor::DOCUMENT_CONTEXT)),
        KeyBinding::new(&secondary("up"), ScrollToStart, Some(editor::DOCUMENT_CONTEXT)),
        KeyBinding::new(&secondary("down"), ScrollToEnd, Some(editor::DOCUMENT_CONTEXT)),
        // A space typed in a text field inside a popover (the search field of a font list) is a character of the field. The popover binds
        // Space to Confirm in its own context (a trigger's activation key); the deeper context of the field takes the key off it.
        KeyBinding::new("space", gpui::NoAction, Some("Input")),
        // The slide show, as in PowerPoint (Esc ends it, as `CancelTool`).
        KeyBinding::new("right", NextSlide, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("down", NextSlide, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("space", NextSlide, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("enter", NextSlide, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("left", PreviousSlide, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("up", PreviousSlide, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("backspace", PreviousSlide, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("n", NextSlide, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("p", PreviousSlide, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("pagedown", NextSlide, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("pageup", PreviousSlide, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("home", FirstSlide, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("end", LastSlide, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("b", BlackScreen, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new(".", BlackScreen, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("w", WhiteScreen, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new(",", WhiteScreen, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("ctrl-l", LaserPointer, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("cmd-l", LaserPointer, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("ctrl-p", PenPointer, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("cmd-p", PenPointer, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("ctrl-i", HighlighterPointer, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("cmd-i", HighlighterPointer, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("ctrl-a", ArrowPointer, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("cmd-a", ArrowPointer, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("ctrl-e", EraserPointer, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("cmd-e", EraserPointer, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("e", ClearSlideInks, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("ctrl-s", ToggleSlideshowGrid, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("cmd-s", ToggleSlideshowGrid, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("g", ToggleSlideshowGrid, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("+", ZoomInSlideshow, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("=", ZoomInSlideshow, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("ctrl-+", ZoomInSlideshow, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("cmd-+", ZoomInSlideshow, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("ctrl-=", ZoomInSlideshow, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("cmd-=", ZoomInSlideshow, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("-", ZoomOutSlideshow, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("ctrl--", ZoomOutSlideshow, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("cmd--", ZoomOutSlideshow, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("0", ResetSlideshowZoom, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("ctrl-0", ResetSlideshowZoom, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("cmd-0", ResetSlideshowZoom, Some(slideshow::SLIDESHOW_CONTEXT)),
        // Slides, as in PowerPoint: Home and End go to the first and last.
        KeyBinding::new("tab", pptx::slide_view::NextTableCell, Some(pptx::slide_view::CONTEXT)),
        KeyBinding::new("shift-tab", pptx::slide_view::PreviousTableCell, Some(pptx::slide_view::CONTEXT)),
        // フォント サイズ（PowerPoint: ⌘⇧> で大きく、⌘⇧< で小さく、⌘] で大きく、⌘[ で小さく）.
        KeyBinding::new(&secondary("shift->"), pptx::slide_view::IncreaseFontSize, Some(pptx::slide_view::CONTEXT)),
        KeyBinding::new(&secondary("shift-."), pptx::slide_view::IncreaseFontSize, Some(pptx::slide_view::CONTEXT)),
        KeyBinding::new(&secondary("shift-<"), pptx::slide_view::DecreaseFontSize, Some(pptx::slide_view::CONTEXT)),
        KeyBinding::new(&secondary("shift-,"), pptx::slide_view::DecreaseFontSize, Some(pptx::slide_view::CONTEXT)),
        KeyBinding::new(&secondary("]"), pptx::slide_view::IncreaseFontSize, Some(pptx::slide_view::CONTEXT)),
        KeyBinding::new(&secondary("["), pptx::slide_view::DecreaseFontSize, Some(pptx::slide_view::CONTEXT)),
        // 配置（PowerPoint: ⌘L 左・⌘E 中央・⌘R 右・⌘J 両端）、書式のコピー・貼り付け（⌥⌘C・⌥⌘V）.
        KeyBinding::new(&secondary("l"), pptx::slide_view::AlignTextLeft, Some(pptx::slide_view::CONTEXT)),
        KeyBinding::new(&secondary("e"), pptx::slide_view::AlignTextCenter, Some(pptx::slide_view::CONTEXT)),
        KeyBinding::new(&secondary("r"), pptx::slide_view::AlignTextRight, Some(pptx::slide_view::CONTEXT)),
        KeyBinding::new(&secondary("j"), pptx::slide_view::AlignTextJustify, Some(pptx::slide_view::CONTEXT)),
        KeyBinding::new("alt-cmd-c", pptx::slide_view::CopyTextFormat, Some(pptx::slide_view::CONTEXT)),
        KeyBinding::new("alt-cmd-v", pptx::slide_view::PasteTextFormat, Some(pptx::slide_view::CONTEXT)),
        // Windows: cmd is the Windows key, so the same two as Ctrl (as the docx screen binds alt-ctrl-c / alt-ctrl-v).
        KeyBinding::new("alt-ctrl-c", pptx::slide_view::CopyTextFormat, Some(pptx::slide_view::CONTEXT)),
        KeyBinding::new("alt-ctrl-v", pptx::slide_view::PasteTextFormat, Some(pptx::slide_view::CONTEXT)),
        // PowerPoint for Windows' own keys for 書式のコピー / 貼り付け (Ctrl+Shift+C / Ctrl+Shift+V); a Mac has ⌥⌘C / ⌥⌘V only.
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("ctrl-shift-c", pptx::slide_view::CopyTextFormat, Some(pptx::slide_view::CONTEXT)),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("ctrl-shift-v", pptx::slide_view::PasteTextFormat, Some(pptx::slide_view::CONTEXT)),
        KeyBinding::new("home", FirstSlide, Some(editor::WORKSPACE_CONTEXT)),
        KeyBinding::new("end", LastSlide, Some(editor::WORKSPACE_CONTEXT)),
        KeyBinding::new("home", FirstSlide, Some(editor::LIST_CONTEXT)),
        KeyBinding::new("end", LastSlide, Some(editor::LIST_CONTEXT)),
        // Starting the slide show: PowerPoint for Mac's Command-Shift-Return
        // (from the beginning) and Command-Return (from the slide shown);
        // F5 and Shift-F5 elsewhere, as PowerPoint for Windows.
        KeyBinding::new(if is_mac() { "cmd-shift-enter" } else { "f5" }, StartSlideshowFromBeginning, context),
        KeyBinding::new(if is_mac() { "alt-cmd-enter" } else { "alt-f5" }, StartPresenterView, context),
        // 挿入 > コメント: PowerPoint and Word for Mac's Option-Command-M
        // (Ctrl+Alt+M on Windows).
        KeyBinding::new(if is_mac() { "alt-cmd-m" } else { "ctrl-alt-m" }, InsertComment, context),
        // 挿入 > リンク: ⌘K (Ctrl+K), as PowerPoint.
        KeyBinding::new(&secondary("k"), InsertHyperlink, context),
        KeyBinding::new(if is_mac() { "cmd-enter" } else { "shift-f5" }, StartSlideshow, context),
        KeyBinding::new(&secondary("o"), Open, None),
        KeyBinding::new(&secondary("n"), NewDocument, None),
        KeyBinding::new(&secondary("s"), Save, None),
        KeyBinding::new(&secondary("shift-s"), SaveAs, None),
        KeyBinding::new(&secondary("p"), Print, None),
        KeyBinding::new("ctrl-shift-f", ToggleMenus, context),
        // As in Office: Command-W (Control-W elsewhere) closes the file.
        KeyBinding::new(&secondary("w"), CloseFile, None),
        // The start window's own keys (a window with no file open has `start_menu::START_CONTEXT`):
        // bound to `StartKeyNew*` (not the NSMenu `StartNew*` actions) so macOS NSMenu gives `⌘P` exclusively to `Print` (K0247 R11).
        KeyBinding::new(&secondary("d"), shell::actions::StartKeyNewDocument, Some(shell::start_menu::START_CONTEXT)),
        KeyBinding::new(&secondary("e"), shell::actions::StartKeyNewWorkbook, Some(shell::start_menu::START_CONTEXT)),
        KeyBinding::new(&secondary("p"), shell::actions::StartKeyNewPresentation, Some(shell::start_menu::START_CONTEXT)),
        // Android's Back (the key `gpui-android` sends for it; no keyboard has such a key): in every context.
        KeyBinding::new("androidback", AndroidBack, None),
        KeyBinding::new(&secondary("q"), Quit, None),
        KeyBinding::new(&secondary(","), OpenSettings, None),
    ]);
    // The receiver of Android's Back: the app's (the key's focus path may reach no element).
    shell::back_button::init(cx);
    // Windows and Linux: Ctrl is the secondary key, so the show's Ctrl keys (pen, laser, grid ...) have a binding with no context beside them (Ctrl+P
    // Print, Ctrl+S Save ...), and a binding with no context is as deep as any: the later one wins. Bound again here, after the global ones,
    // the show's keys win in the show (as PowerPoint for Windows: Ctrl+P is the pen). Macs bind the show's Control keys apart from Command.
    #[cfg(any(windows, target_os = "linux"))]
    cx.bind_keys([
        KeyBinding::new("ctrl-l", LaserPointer, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("ctrl-p", PenPointer, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("ctrl-i", HighlighterPointer, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("ctrl-a", ArrowPointer, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("ctrl-e", EraserPointer, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("ctrl-s", ToggleSlideshowGrid, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("ctrl-+", ZoomInSlideshow, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("ctrl-=", ZoomInSlideshow, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("ctrl--", ZoomOutSlideshow, Some(slideshow::SLIDESHOW_CONTEXT)),
        KeyBinding::new("ctrl-0", ResetSlideshowZoom, Some(slideshow::SLIDESHOW_CONTEXT)),
    ]);
    // ウィンドウ > しまう and ibisOffice > ibisOffice を隠す: the keys of a Mac's apps.
    if is_mac() {
        // ⌘M is a document's own key (PowerPoint's new slide, `pptx.new-slide`): Minimize has it in the start window only (`start_menu::START_CONTEXT`).
        cx.bind_keys([KeyBinding::new("cmd-m", MinimizeWindow, Some(shell::start_menu::START_CONTEXT)), KeyBinding::new("cmd-h", HideApp, None)]);
    }
    cx.on_action(|_: &MinimizeWindow, cx| {
        if let Some(window) = cx.active_window() {
            let _ = window.update(cx, |_, window, _| window.minimize_window());
        }
    });
    cx.on_action(|_: &HideApp, cx| cx.hide());
    #[cfg(not(target_family = "wasm"))]
    cx.on_action(|_: &CheckForUpdates, cx| shell::update::check_now(cx));
    #[cfg(not(target_family = "wasm"))]
    cx.on_action(|_: &ShowUpdateLog, cx| shell::update::reveal_log(cx));
    if is_mac(){cx.bind_keys([
        KeyBinding::new("ctrl-shift-up",sheet_ui::ExtendJumpUp,Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("ctrl-shift-down",sheet_ui::ExtendJumpDown,Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("ctrl-shift-left",sheet_ui::ExtendJumpLeft,Some(editor::SHEET_CONTEXT)),
        KeyBinding::new("ctrl-shift-right",sheet_ui::ExtendJumpRight,Some(editor::SHEET_CONTEXT)),
    ]);}
    // Switching between the open windows (menu bar redesign, stage 4): Ctrl+Tab lists them, Ctrl+F6 and Ctrl+Shift+F6 step
    // through them (Windows and Linux; Office's own keys). On a Mac the system's Window menu has the ⌘` and ⌘⇧` keys. The
    // browser has one document and no windows to switch.
    #[cfg(not(target_family = "wasm"))]
    {
        cx.bind_keys([
            KeyBinding::new("ctrl-tab", WindowList, context),
            KeyBinding::new("ctrl-shift-tab", WindowListBack, context),
        ]);
        if !is_mac() {
            cx.bind_keys([KeyBinding::new("ctrl-f6", NextWindow, context), KeyBinding::new("ctrl-shift-f6", PreviousWindow, context)]);
        }
    }
    // A document's text keys (the document担当's, in `docx/editing.rs`).
    cx.bind_keys(docx::key_bindings());
    cx.bind_keys(xlsx::key_bindings());
    cx.on_action(|_: &Quit, cx| quit_asking_to_save(cx));
    // The Dock's Quit bypasses the app menu's Quit action. macOS asks before stopping its
    // event loop; other platform layers currently call on_quit only after their loop has ended.
    #[cfg(any(target_os = "macos", feature = "scenarios"))]
    cx.on_quit_requested(native_quit_allowed).detach();
    cx.on_action(|_: &OpenSettings, cx| crate::shell::settings_dialog::open(cx));
    cx.on_action(|_: &OpenAbout, cx| crate::shell::about::open(cx));
    cx.on_action(|_: &OpenStartWindow, cx| crate::shell::app::show_start_window(cx));
    // File > New with no window open (a window handles it itself otherwise): the start window.
    cx.on_action(|_: &NewDocument, cx| crate::open_editor(None, None, cx));
    // A Mac's app with no window left (K0150): the menu bar still opens a new file or an old one, and the Dock's icon brings a window back.
    #[cfg(target_os = "macos")]
    {
        use shell::actions::{Open, OpenRecent, StartNewDocument, StartNewDrawing, StartNewPresentation, StartNewWorkbook};
        cx.on_action(|_: &StartNewDocument, cx| shell::app::new_file_window(ibis_formats::Kind::Document, cx));
        cx.on_action(|_: &StartNewWorkbook, cx| shell::app::new_file_window(ibis_formats::Kind::Workbook, cx));
        cx.on_action(|_: &StartNewPresentation, cx| shell::app::new_file_window(ibis_formats::Kind::Presentation, cx));
        cx.on_action(|_: &StartNewDrawing, cx| shell::app::new_file_window(ibis_formats::Kind::Diagram, cx));
        cx.on_action(|_: &Open, cx| shell::app::open_file_dialog(cx));
        cx.on_action(|action: &OpenRecent, cx| shell::app::open_path_in_app(action.path.clone(), cx));
        // The Dock icon's menu lists the open windows (K0210).
        shell::dock_menu::install(cx);
    }
    set_app_menus(cx);
}



/// Command line:
///
/// ```text
/// ibisOffice [--slide <number>] [<file.pptx|file.xlsx|file.docx>]
/// ibisOffice --export png|pdf|pdf-image [--out-dir <dir>] [--width <px>] [--range 1,3-5] [--include-layout] <file.pptx|file.xlsx|file.docx>
/// ibisOffice --export ui [--out-dir <dir>] [--steps start,pagedown,end] [<file.pptx|file.xlsx|file.docx>]
/// ibisOffice [--timing] [--quit-after-first-frame] [<file>]
/// ```
///
/// `--timing` prints to stderr, as `ibisOffice timing: <stage> <ms>`, the
/// milliseconds since the process started (as the system recorded it) at
/// each stage: `main`, `app` (the application running), `window` (the
/// window made, with an empty document of the file's kind), `first-frame`
/// (the window drawn once), `second-frame`, `read` (the file read, on
/// another thread), `parsed`, `loaded` (the document in the window, laid
/// out), `document-frame` (the document drawn), `document-second-frame`,
/// `slide-pictures` (the pictures of the slide shown decoded) and
/// `all-pictures` (every picture decoded, the slide list drawn).
/// `--quit-after-first-frame` quits after `document-second-frame`, or
/// `second-frame` without a file (pictures decode in the background and
/// may still be missing then), for timing starts one after another.
///
/// `--export ui` draws the whole editor window headless after each step
/// (see `ui_snapshot.rs`), for checking the window without a screen.
#[derive(Default)]
#[cfg_attr(target_family = "wasm", allow(dead_code))]
struct Args {
    path: Option<std::path::PathBuf>,
    slide: Option<usize>,
    export: Option<String>,
    /// `--check pdf-ua <file>`: headless inspection without a window (#417 D10).
    check: Option<String>,
    out_dir: Option<std::path::PathBuf>,
    /// `--export row-heights <file> [out.tsv]`: the second file name.
    out_file: Option<std::path::PathBuf>,
    /// `--export sbom-review`: `--old-sbom`, `--new-sbom`, `--old-scan`, `--new-scan` (CycloneDX and OSV-Scanner JSON).
    sbom_review_inputs: [Option<std::path::PathBuf>; 4],
    /// `--export cbom-plan` / `cbom-check`: external YAML profile (`--profile <file.yaml>`).
    cbom_profile: Option<std::path::PathBuf>,
    /// `--export tls-cbom`: optional host attribute CSV (`--hosts <hosts.csv>`).
    cbom_hosts: Option<std::path::PathBuf>,
    /// `--export cbom-plan`: optional previous plan workbook (`--previous <prev.xlsx>`).
    cbom_previous: Option<std::path::PathBuf>,
    /// `--text-layout reading|physical` (`Some(true)` for physical): how a PDF, XPS or OFD page's text is written;
    /// physical keeps the characters at their columns, in a text block.
    text_layout_physical: Option<bool>,
    width: Option<u32>,
    dpi: Option<u32>,
    slides: Option<String>,
    layout: bool,
    /// 印刷オプション: 背景の色とイメージを印刷する (DOCX-OPTIONS-010).
    print_backgrounds: bool,
    /// 印刷オプション: 隠し文字を印刷する (DOCX-OPTIONS-010).
    print_hidden_text: bool,
    /// 印刷オプション: 変更履歴とコメントを印刷する (DOCX-SEC-014): `--print-markup` on, `--no-print-markup` off, the last one given wins;
    /// `None` when neither is given (`export_options`: off for the CLI's PDF, K0192 #400; on for anything else).
    print_markup: Option<bool>,
    /// 校閲の表示モード (`--markup-mode all|simple|none|original`, #436).
    markup_mode: Option<ibis_office_render::markup_view::MarkupDisplayMode>,
    /// 校閲者の絞り込み (`--markup-reviewer <name>` / `--markup-no-reviewers`, #436). `None` は全員表示。
    markup_reviewers: Option<std::collections::BTreeSet<String>>,
    /// 印刷の設定 (PPTX-RECORD-017): `gray` or `bw`.
    print_color: Option<String>,
    /// 配布資料: slides to a page (PPTX-RECORD-016).
    handout: Option<u8>,
    /// スライドに枠を付けて印刷 (PPTX-RECORD-018).
    print_frame: bool,
    /// 用紙 (#225): `--print-paper <name>` puts the pages on a paper, `--no-print-fit-paper` at 100 % instead of scaled to it.
    print_paper: Option<String>,
    no_print_fit_paper: bool,
    /// 配布資料: a landscape page, and what it carries (header, date, footer, page numbers).
    handout_landscape: bool,
    notes_pages: bool,
    outline_pages: bool,
    handout_header: Option<String>,
    handout_date: Option<String>,
    handout_footer: Option<String>,
    handout_number: bool,
    no_handout_date: bool,
    no_handout_number: bool,
    handout_order_vertical: bool,
    steps: Option<String>,
    /// `--timing`: print when each stage of starting was reached.
    timing: bool,
    /// `--quit-after-first-frame`: quit once the window has been drawn.
    quit_after_first_frame: bool,
    /// `--bench-slideshow <slides>` (GitHub issue #324, test design B02): play the slide show in the window and write how long its frames took when the transition into each of
    /// the slides (numbers, separated by commas) played, to `--bench-out <file>`; `--bench-frames <n>` frames of each (60), `--bench-hz <refresh rate>` (60).
    bench_slideshow: Option<String>,
    bench_out: Option<std::path::PathBuf>,
    bench_frames: Option<usize>,
    bench_hz: Option<f64>,
    /// `--export docx` (#404 stage 2-D): include presenter notes in the exported handout.
    include_notes: bool,
    /// `--export docx` (#404 stage 2-D): embed rendered slide thumbnails in the exported handout.
    include_thumbnails: bool,
    /// `--export docx` (#404 stage 2-D): omit slide bullet/text summaries from the exported handout.
    no_slide_summary: bool,
    /// `--read-only`: open document in read-only viewing mode.
    read_only: bool,
    /// `--background`: the windows open behind, and the app takes no keyboard focus (`shell::front`).
    background: bool,
    /// `--no-font-prompt`: suppress the automatic one-time font setup dialog at startup (K0220).
    no_font_prompt: bool,
}

/// A file read for a command-line export: one that asks for a password says so in words (the command line takes no password, which would stay in the process list and the shell history: GitHub issues #347, #352), not as the marker the windows ask by.
#[cfg(not(target_family = "wasm"))]
fn read_file_for_export(path: &std::path::Path) -> Result<shell::read_file::Loaded, String> {
    shell::read_file::read_file(path).map_err(|e| {
        if e == shell::read_file::NEEDS_PASSWORD || e == shell::read_file::WRONG_PASSWORD {
            format!("{}: the file is protected with a password; open it in ibisOffice and give the password there (the command line takes none)", path.display())
        } else {
            e
        }
    })
}

/// What a PDF's password has to allow for an export (GitHub issue #352): the text, Markdown and Web page copy its contents out, the pages as a PDF or pictures print them.
#[cfg(not(target_family = "wasm"))]
#[derive(Clone, Copy)]
enum PdfRight {
    Copy,
}

/// The file `raw` of a command-line export, in the clear when it is a PDF with an owner password only (no password is needed to open it), and refused when what the password allows does
/// not include the `right` the export takes.
#[cfg(not(target_family = "wasm"))]
fn pdf_in_the_clear(path: &std::path::Path, raw: Vec<u8>, right: PdfRight) -> Result<Vec<u8>, String> {
    if !raw.starts_with(b"%PDF-") {
        return Ok(raw);
    }
    let mut container = match ibis_office_pdf::ibis_pdf::PdfContainer::from_bytes(raw.clone()) {
        Ok(container) => container,
        Err(e) => {
            return Err(match e.kind() {
                ibis_office_pdf::ibis_pdf::ErrorKind::NeedsPassword | ibis_office_pdf::ibis_pdf::ErrorKind::WrongPassword => {
                    format!("{}: the file is protected with a password; open it in ibisOffice and give the password there (the command line takes none)", path.display())
                }
                ibis_office_pdf::ibis_pdf::ErrorKind::Other => raw_error(path, &e),
            });
        }
    };
    if !container.is_encrypted() {
        return Ok(raw);
    }
    let rights = container.permissions();
    let allowed = match right {
        PdfRight::Copy => rights.copy,
    };
    if !allowed {
        let what = match right {
            PdfRight::Copy => "copying",
        };
        return Err(format!("{}: this PDF does not allow {what} (open it in ibisOffice with the owner password)", path.display()));
    }
    container.save(ibis_office_pdf::ibis_pdf::SaveMode::FullRewrite).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(not(target_family = "wasm"))]
fn raw_error(path: &std::path::Path, e: &ibis_office_pdf::ibis_pdf::Error) -> String {
    format!("{}: {e}", path.display())
}

#[cfg(not(target_family = "wasm"))]
fn parse_args() -> Result<Args, String> {
    parse_args_from(std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()))
}

/// The arguments `--export` takes, from a list of them (the browser version's PDF is made with the arguments the print settings give
/// the desktop's `--export` run: `BaseEditor::write_pdf_with`).
fn parse_args_from(arguments: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut args = Args::default();
    let mut iter = arguments.into_iter();
    // After `--` every argument is a file name (one that begins with `-` is written there).
    let mut files_only = false;
    while let Some(arg) = iter.next() {
        let mut value = || iter.next().ok_or_else(|| format!("{arg} needs a value"));
        if files_only {
            args.path = Some(arg.into());
            continue;
        }
        match arg.as_str() {
            "--" => files_only = true,
            // The Finder of old macOS passed `-psn_<number>` to a program it started: not an option and not a file.
            _ if arg.starts_with("-psn_") => {}
            "--read-only" => args.read_only = true,
            "--background" => args.background = true,
            "--no-font-prompt" => args.no_font_prompt = true,
            "--slide" => args.slide = Some(value()?.parse().map_err(|_| "--slide needs a slide number".to_string())?),
            "--export" => args.export = Some(value()?),
            "--check" => args.check = Some(value()?),
            "--text-layout" => {
                args.text_layout_physical = match value()?.as_str() {
                    "reading" => Some(false),
                    "physical" => Some(true),
                    other => return Err(format!("--text-layout takes reading or physical: {other}")),
                }
            }
            "--out-dir" => args.out_dir = Some(value()?.into()),
            "--out-file" => args.out_file = Some(value()?.into()),
            "--old-sbom" => args.sbom_review_inputs[0] = Some(value()?.into()),
            "--new-sbom" => args.sbom_review_inputs[1] = Some(value()?.into()),
            "--old-scan" => args.sbom_review_inputs[2] = Some(value()?.into()),
            "--new-scan" => args.sbom_review_inputs[3] = Some(value()?.into()),
            "--profile" => args.cbom_profile = Some(value()?.into()),
            "--hosts" => args.cbom_hosts = Some(value()?.into()),
            "--previous" => args.cbom_previous = Some(value()?.into()),
            "--dpi" => args.dpi = Some(value()?.parse().ok().filter(|d: &u32| *d > 0).ok_or_else(|| "--dpi needs a resolution in dots per inch".to_string())?),
            "--width" => args.width = Some(value()?.parse().map_err(|_| "--width needs a width in pixels".to_string())?),
            "--range" => args.slides = Some(value()?),
            // K0038: the old names still work, with a warning (`--slides` is pages for a document, and a singular `--slide` opens at one slide).
            "--slides" => {
                eprintln!("warning: --slides is the old name of --range");
                args.slides = Some(value()?)
            }
            "--include-layout" => args.layout = true,
            "--layout" => {
                eprintln!("warning: --layout is the old name of --include-layout");
                args.layout = true
            }
            "--include-notes" => args.include_notes = true,
            "--include-thumbnails" => args.include_thumbnails = true,
            "--no-slide-summary" => args.no_slide_summary = true,
            "--print-backgrounds" => args.print_backgrounds = true,
            "--print-hidden-text" => args.print_hidden_text = true,
            "--print-markup" => args.print_markup = Some(true),
            "--no-print-markup" => args.print_markup = Some(false),
            "--markup-mode" => {
                args.markup_mode = Some(match value()?.as_str() {
                    "all" => ibis_office_render::markup_view::MarkupDisplayMode::All,
                    "simple" => ibis_office_render::markup_view::MarkupDisplayMode::Simple,
                    "none" => ibis_office_render::markup_view::MarkupDisplayMode::None,
                    "original" => ibis_office_render::markup_view::MarkupDisplayMode::Original,
                    other => return Err(format!("--markup-mode takes all, simple, none or original: {other}")),
                });
            }
            "--markup-reviewer" => {
                let reviewer = value()?;
                args.markup_reviewers.get_or_insert_with(std::collections::BTreeSet::new).insert(reviewer);
            }
            "--markup-no-reviewers" => {
                args.markup_reviewers.get_or_insert_with(std::collections::BTreeSet::new);
            }
            "--print-color" => args.print_color = Some(value()?),
            "--handout" => args.handout = Some(value()?.parse().ok().filter(|n| matches!(n, 1 | 2 | 3 | 4 | 6 | 8 | 9 | 16)).ok_or_else(|| "--handout needs one of 1, 2, 3, 4, 6, 8, 9 or 16".to_string())?),
            "--print-frame" => args.print_frame = true,
            "--print-paper" => args.print_paper = Some(value()?),
            "--no-print-fit-paper" => args.no_print_fit_paper = true,
            "--handout-landscape" => args.handout_landscape = true,
            "--notes-pages" => args.notes_pages = true,
            "--outline-pages" => args.outline_pages = true,
            "--handout-header" => args.handout_header = Some(value()?),
            "--handout-date" => args.handout_date = Some(value()?),
            "--handout-footer" => args.handout_footer = Some(value()?),
            "--handout-number" => args.handout_number = true,
            "--no-handout-date" => args.no_handout_date = true,
            "--no-handout-number" => args.no_handout_number = true,
            "--handout-order" => {
                args.handout_order_vertical = match value()?.as_str() {
                    "horizontal" => false,
                    "vertical" => true,
                    other => return Err(format!("--handout-order takes horizontal or vertical: {other}")),
                }
            }
            "--steps" => args.steps = Some(value()?),
            "--timing" => args.timing = true,
            "--quit-after-first-frame" => args.quit_after_first_frame = true,
            "--bench-slideshow" => args.bench_slideshow = Some(value()?),
            "--bench-out" => args.bench_out = Some(value()?.into()),
            "--bench-frames" => args.bench_frames = Some(value()?.parse().map_err(|_| "--bench-frames needs a number".to_string())?),
            "--bench-hz" => args.bench_hz = Some(value()?.parse().map_err(|_| "--bench-hz needs a number".to_string())?),
            // An argument that begins with `-` and is not one above is not a file name: a mistyped option is said, not opened as a file (`-h` once was, and the window's start aborted).
            other if other.starts_with('-') && other != "-" => return Err(format!("unknown option: {other} (ibisOffice --help)")),
            _ if args.path.is_some() && args.export.as_deref() == Some("row-heights") => args.out_file = Some(arg.into()),
            _ => args.path = Some(arg.into()),
        }
    }
    if args.text_layout_physical.is_some() && !args.export.as_deref().is_some_and(ibis_formats::document_types::is_markdown_or_text_export) {
        return Err("--text-layout requires --export md or --export txt".into());
    }
    if args.export.as_deref() == Some("sbom-review") {
        if args.path.is_some() || args.sbom_review_inputs.iter().any(Option::is_none) {
            return Err("--export sbom-review requires --old-sbom, --new-sbom, --old-scan and --new-scan".into());
        }
    } else if args.sbom_review_inputs.iter().any(Option::is_some) {
        return Err("SBOM review inputs require --export sbom-review".into());
    }
    if args.export.as_deref() == Some("sbom-table") && (args.path.is_none() || !args.out_file.as_deref().is_some_and(is_xlsx_path)) {
        return Err("--export sbom-table requires one JSON input and --out-file <report.xlsx>".into());
    }
    if args.export.as_deref() == Some("tls-cbom") && args.path.is_none() {
        return Err("--export tls-cbom requires one TLS scan input (sslyze JSON, testssl.sh JSON, or sslscan XML)".into());
    }
    if args.export.as_deref() == Some("cbom-plan")
        && (args.path.is_none() || args.cbom_profile.is_none() || !args.out_file.as_deref().is_some_and(is_xlsx_path))
    {
        return Err("--export cbom-plan requires one CBOM JSON input, --profile <ledger.yaml>, and --out-file <plan.xlsx>".into());
    }
    if args.export.as_deref() == Some("cbom-check") && (args.path.is_none() || args.cbom_profile.is_none()) {
        return Err("--export cbom-check requires one CBOM JSON input and --profile <compliance.yaml>".into());
    }
    if args.cbom_hosts.is_some() && args.export.as_deref() != Some("tls-cbom") {
        return Err("--hosts requires --export tls-cbom".into());
    }
    if args.cbom_previous.is_some() && args.export.as_deref() != Some("cbom-plan") {
        return Err("--previous requires --export cbom-plan".into());
    }
    if args.cbom_profile.is_some() && !matches!(args.export.as_deref(), Some("cbom-plan" | "cbom-check")) {
        return Err("--profile requires --export cbom-plan or --export cbom-check".into());
    }
    if (args.include_notes || args.include_thumbnails || args.no_slide_summary) && args.export.as_deref() != Some("docx") {
        return Err("--include-notes, --include-thumbnails, and --no-slide-summary require --export docx".into());
    }
    if let Some(target) = args.check.as_deref() {
        if args.export.is_some() {
            return Err("--check cannot be combined with --export".into());
        }
        if target != CHECK_TARGETS {
            return Err(unknown_check_target_error(target));
        }
        if args.path.is_none() {
            return Err("--check pdf-ua requires a PDF file path".into());
        }
    }
    Ok(args)
}

fn is_xlsx_path(path: &std::path::Path) -> bool {
    ibis_formats::document_types::path_has_ext(path, ibis_formats::document_types::EXT_XLSX)
}

/// One JSON input of the SBOM review, at most 32 MiB: its name and its bytes.
#[cfg(not(target_family = "wasm"))]
fn read_sbom_input(path: &std::path::Path) -> Result<(std::borrow::Cow<'_, str>, Vec<u8>), String> {
    use std::io::Read;
    const MAX_INPUT_BYTES: u64 = 32 * 1024 * 1024;
    let read = || -> std::io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        std::fs::File::open(path)?.take(MAX_INPUT_BYTES + 1).read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    let bytes = read().map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() as u64 > MAX_INPUT_BYTES {
        return Err(format!("{} exceeds the 32 MiB input limit", path.display()));
    }
    let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
    Ok((name, bytes))
}

/// The report goes to the file named by `--out-file` (never over an existing file) or to the standard output.
#[cfg(not(target_family = "wasm"))]
fn write_sbom_export(out: Option<&std::path::Path>, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    if let Some(out) = out {
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(out).map_err(|e| format!("{}: {e}", out.display()))?;
        file.write_all(bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    } else {
        std::io::stdout().lock().write_all(bytes).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// What a handout, notes page or outline carries besides the slides. PowerPoint puts today's date and the page number on them unless
/// the handout master's `p:hf` turns them off (the header and footer need a text, which only the arguments give); `--no-handout-date`
/// and `--no-handout-number` turn them off.
#[cfg(any(headless_export, target_family = "wasm", quicklook_export, in_app_export))]
fn handout_marks(args: &Args, data: &[u8]) -> export_print::HandoutMarks {
    let flags = ibis_formats::handout_master::header_footer_flags(data).ok();
    let (date_on, number_on) = flags.map_or((true, true), |f| (f.date, f.number));
    let date = args.handout_date.clone().or_else(|| (date_on && !args.no_handout_date).then(shell::header_footer::today));
    let number = args.handout_number || (number_on && !args.no_handout_number);
    export_print::HandoutMarks { header: args.handout_header.clone(), date: date.filter(|_| !args.no_handout_date), footer: args.handout_footer.clone(), number, layout: ibis_formats::handout_master::layout(data).ok(), notes: ibis_formats::handout_master::notes_frames(data).ok(), vertical_order: args.handout_order_vertical, slide_numbers: Vec::new(), slide_size_pt: None, on_paper: None }
}

/// Whether `--export <name>` makes a PDF: `pdf`, the picture PDF and the PDF/A and PDF/UA forms.
#[cfg(any(headless_export, target_family = "wasm", quicklook_export, in_app_export))]
fn is_pdf_export(name: &str) -> bool {
    name == "pdf" || name == "pdf-image" || pdf_vector::PdfAPart::of_format(name).is_some()
}

/// The options of an export from the arguments `--export` takes (`file` the file's bytes, for the notes' formatting and the handout master).
#[cfg(any(headless_export, target_family = "wasm", quicklook_export, in_app_export))]
fn export_options(args: &Args, format: export::Format, out_dir: std::path::PathBuf, name: String, file_name: Option<String>, data: &[u8]) -> Result<export::Options, String> {
    let slides = args.slides.as_deref().map(export::parse_slides).transpose()?.unwrap_or_default();
    Ok(export::Options {
        format,
        out_dir,
        name,
        // A picture (PNG, the pictures of a PDF) is as wide as the page at the resolution (`--dpi`, or the settings'), unless `--width` says; the vector PDF's own width stays (#358).
        width: args.width.unwrap_or(if matches!(format, export::Format::Pdf) { 1920 } else { 0 }),
        dpi: args.dpi.unwrap_or(0),
        slides,
        layout: args.layout,
        file_name,
        print_backgrounds: args.print_backgrounds,
        print_hidden_text: args.print_hidden_text,
        // The CLI's `--export pdf` (and its other PDFs) leaves the comments and the marks of the changes out unless `--print-markup` asks for them (the user's
        // answer d-400-export-comments A, as Word's `ExportAsFixedFormat` with no markup); the other exports, and a run with no `--export` (Quick Look), print them
        // as before. The window's PDF export and print say which they want (`Document::export_args` passes one of the two options).
        print_markup: args.print_markup.unwrap_or_else(|| !args.export.as_deref().is_some_and(is_pdf_export)),
        markup_view: ibis_office_render::markup_view::MarkupView {
            mode: args.markup_mode.unwrap_or(ibis_office_render::markup_view::MarkupDisplayMode::All),
            show_hidden_text: false,
            shown_reviewers: args.markup_reviewers.clone().map(std::sync::Arc::new),
            balloon_mode: Default::default(),
        },
        color: match args.print_color.as_deref() {
            None | Some("color") => export_print::PrintColor::Color,
            Some("gray") => export_print::PrintColor::Gray,
            Some("bw") => export_print::PrintColor::BlackWhite,
            Some(other) => return Err(format!("--print-color takes color, gray or bw: {other}")),
        },
        handout: args.handout,
        frame: args.print_frame,
        handout_landscape: args.handout_landscape,
        paper: args.print_paper.as_deref().map(export_print::Paper::parse).transpose()?,
        fit_paper: !args.no_print_fit_paper,
        notes_pages: args.notes_pages,
        outline_pages: args.outline_pages,
        notes_source: args.notes_pages.then(|| data.to_vec()),
        pdfa: None, handout_marks: handout_marks(args, data),
    })
}

/// The targets `--check` takes (the usage, parser, and error share this one list; #417 D10).
pub(crate) const CHECK_TARGETS: &str = "pdf-ua";

/// Error message for an unknown `--check` target, built from [`CHECK_TARGETS`] alone.
pub(crate) fn unknown_check_target_error(other: &str) -> String {
    format!("--check takes {CHECK_TARGETS}: {other}")
}

/// Inspect PDF bytes via the single shared `ibis_pdf::inspect_pdf_ua` engine and canonical JSON formatter (#417 D10 / T28).
///
/// Returns `(report_json, exit_code)` where `exit_code == 0` when all 8 PDF/UA checks pass and `1` otherwise.
pub fn check_pdf_ua_bytes(bytes: &[u8]) -> Result<(serde_json::Value, i32), String> {
    let report = ibis_office_pdf::ibis_pdf::inspect_pdf_ua(bytes).map_err(|e| e.to_string())?;
    let json = ibis_doc_service::tools_accessibility::pdf_ua_report_json(&report);
    let exit_code = if report.all_passed() { 0 } else { 1 };
    Ok((json, exit_code))
}

/// `--check TARGET FILE`: headless inspection without opening a window (#417 D10 / T28–T29).
#[cfg(not(target_family = "wasm"))]
fn run_check(args: &Args, target: &str) -> Result<i32, String> {
    if target != CHECK_TARGETS {
        return Err(unknown_check_target_error(target));
    }
    let path = args.path.as_deref().ok_or_else(|| "--check pdf-ua requires a PDF file path".to_string())?;
    const MAX_CHECK_PDF_BYTES: u64 = 512 * 1024 * 1024;
    let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if meta.len() > MAX_CHECK_PDF_BYTES {
        return Err(format!("{}: exceeds the 512 MiB inspection limit", path.display()));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (json, exit_code) = check_pdf_ua_bytes(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?;
    if let Some(out) = &args.out_file {
        if out.exists() {
            return Err(format!("{}: file already exists", out.display()));
        }
        std::fs::write(out, format!("{text}\n")).map_err(|e| format!("{}: {e}", out.display()))?;
    } else {
        println!("{text}");
    }
    Ok(exit_code)
}

/// `--export`: write the slides of the file and quit, without a window.
#[cfg(not(target_family = "wasm"))]
fn run_export(args: &Args, format: &str) -> Result<(), String> {
    // Started by a window to make the file of its export (K0200 T5): how far the pages and the file have got is written for it.
    ibis_formats::progress::report_to_parent();
    // The reader follows the language the UI shows (the names made in documents, the Normal style of the Word ibisOffice stands for: `ibis_formats::english_names`),
    // which is set when the language is first asked: ask it before the file is read, as a window has (#400: widow control in a document with no Normal style).
    let _ = shell::i18n::language();
    // The command line's export draws without a window, in a process of its own (the thumbnail and the preview of Explorer start it): DirectWrite's system fonts are not
    // checked for changes, which was 60 to 90 ms of each run (K0114). The windows of the app, which set up fonts while they run (K0115), keep the check (the fork's
    // `IBIS_DWRITE_FONT_UPDATE_CHECK`).
    #[cfg(windows)]
    if std::env::var_os("IBIS_DWRITE_FONT_UPDATE_CHECK").is_none() {
        // SAFETY: the export's first step, on the main thread, before the text system (and its threads) is made.
        unsafe { std::env::set_var("IBIS_DWRITE_FONT_UPDATE_CHECK", "0") };
    }
    if format == "sbom-table" {
        let path = args.path.as_deref().ok_or("SBOM table requires one JSON input")?;
        let (name, bytes) = read_sbom_input(path)?;
        let report = ibis_formats::sbom_review::table_xlsx((name.as_ref(), &bytes))?;
        return write_sbom_export(args.out_file.as_deref(), &report);
    }
    if format == "tls-cbom" {
        let path = args.path.as_deref().ok_or("TLS CBOM export requires one scan input")?;
        let (name, bytes) = read_sbom_input(path)?;
        let out = args.out_file.as_deref();
        if out.is_some_and(is_xlsx_path) {
            let hosts = match args.cbom_hosts.as_deref() {
                Some(hp) => {
                    let (hn, hb) = read_sbom_input(hp)?;
                    Some((hn.into_owned(), hb))
                }
                None => None,
            };
            let hosts_ref = hosts.as_ref().map(|(n, b)| (n.as_str(), b.as_slice()));
            let (xlsx, _) = ibis_formats::sbom_review::cbom::tls_scan_to_summary_xlsx(&[(name.as_ref(), &bytes)], hosts_ref)?;
            return write_sbom_export(out, &xlsx);
        }
        let json_bytes = ibis_formats::sbom_review::cbom::tls_scan_to_cdx16_json((name.as_ref(), &bytes))?;
        return write_sbom_export(out, &json_bytes);
    }
    if format == "cbom-plan" {
        let path = args.path.as_deref().ok_or("CBOM plan requires one CBOM JSON input")?;
        let profile_path = args.cbom_profile.as_deref().ok_or("CBOM plan requires --profile <ledger.yaml>")?;
        let (cbom_name, cbom_bytes) = read_sbom_input(path)?;
        let (prof_name, prof_bytes) = read_sbom_input(profile_path)?;
        let prev = match args.cbom_previous.as_deref() {
            Some(pp) => {
                let (pn, pb) = read_sbom_input(pp)?;
                Some((pn.into_owned(), pb))
            }
            None => None,
        };
        let prev_ref = prev.as_ref().map(|(n, b)| (n.as_str(), b.as_slice()));
        let plan = ibis_formats::sbom_review::cbom::export_cbom_plan_xlsx(
            (cbom_name.as_ref(), &cbom_bytes),
            (prof_name.as_ref(), &prof_bytes),
            prev_ref,
        )?;
        return write_sbom_export(args.out_file.as_deref(), &plan.xlsx);
    }
    if format == "cbom-check" {
        let path = args.path.as_deref().ok_or("CBOM check requires one CBOM JSON input")?;
        let profile_path = args.cbom_profile.as_deref().ok_or("CBOM check requires --profile <compliance.yaml>")?;
        let (cbom_name, cbom_bytes) = read_sbom_input(path)?;
        let (prof_name, prof_bytes) = read_sbom_input(profile_path)?;
        let report = ibis_formats::sbom_review::cbom::check_cbom(
            (cbom_name.as_ref(), &cbom_bytes),
            (prof_name.as_ref(), &prof_bytes),
        )?;
        let out = args.out_file.as_deref();
        if let Some(out_path) = out {
            let bytes = if is_xlsx_path(out_path) {
                ibis_formats::sbom_review::cbom::check_cbom_xlsx(&report)?
            } else {
                serde_json::to_vec_pretty(&report).map_err(|e| format!("failed to serialize compliance report: {e}"))?
            };
            write_sbom_export(Some(out_path), &bytes)?;
        } else {
            let json_bytes = serde_json::to_vec_pretty(&report).map_err(|e| format!("failed to serialize compliance report: {e}"))?;
            write_sbom_export(None, &json_bytes)?;
        }
        if !report.passed {
            return Err(format!("CBOM compliance check failed with {} violation(s)", report.violation_count));
        }
        return Ok(());
    }
    if format == "sbom-review" {
        let inputs = args.sbom_review_inputs.iter().flatten().map(|path| read_sbom_input(path)).collect::<Result<Vec<_>, _>>()?;
        let [old_bom, new_bom, old_scan, new_scan] = inputs.as_slice() else {
            return Err("SBOM review requires four JSON inputs".into());
        };
        let inputs = [old_bom, new_bom, old_scan, new_scan].map(|(name, bytes)| (name.as_ref(), bytes.as_slice()));
        let out = args.out_file.as_deref();
        let report = if out.is_some_and(is_xlsx_path) {
            ibis_formats::sbom_review::review_xlsx(inputs)?
        } else {
            ibis_formats::sbom_review::markdown(inputs)?.into_bytes()
        };
        return write_sbom_export(out, &report);
    }
    if matches!(format, "txt" | "text") {
        // The characters of a PDF, XPS or OFD as lines, each page ended by a form feed: no escape, no drawing.
        let path = args.path.as_deref().ok_or("name the PDF, XPS or OFD document to export")?;
        let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let data = pdf_in_the_clear(path, data, PdfRight::Copy)?;
        let layout = if args.text_layout_physical == Some(true) {
            ibis_office_pdf::TextLayout::Physical
        } else {
            ibis_office_pdf::TextLayout::Reading
        };
        let text = ibis_office_pdf::text::export(&data, layout)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .ok_or_else(|| format!("{}: --export txt reads PDF, XPS and OFD documents (use --export md for others)", path.display()))?;
        let out_dir = args.out_dir.clone().unwrap_or_else(|| ".".into());
        std::fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "document".into());
        let out_path = out_dir.join(format!("{stem}.txt"));
        std::fs::write(&out_path, text.as_bytes()).map_err(|e| format!("{}: {e}", out_path.display()))?;
        return Ok(());
    }
    if ibis_formats::document_types::is_markdown(format) || matches!(format, "lawxml" | "lawtext") {
        let path = args.path.as_deref().ok_or("name the document to export")?;
        let out_dir = args.out_dir.clone().unwrap_or_else(|| ".".into());
        std::fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "document".into());
        let raw_data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let raw_data = pdf_in_the_clear(path, raw_data, PdfRight::Copy)?;
        // A PDF, XPS or OFD file is written as Markdown with its page graphics as SVG.
        if ibis_formats::document_types::is_markdown(format)
            && let Some(markdown) = ibis_office_pdf::markdown::export_with(
                &raw_data,
                ibis_office_pdf::markdown::ExportOptions {
                    layout: if args.text_layout_physical == Some(true) {
                        ibis_office_pdf::TextLayout::Physical
                    } else {
                        ibis_office_pdf::TextLayout::Reading
                    },
                },
            )
            .map_err(|e| format!("{}: {e}", path.display()))?
        {
            let out_path = out_dir.join(format!("{stem}.md"));
            std::fs::write(&out_path, markdown).map_err(|e| format!("{}: {e}", out_path.display()))?;
            return Ok(());
        }
        if args.text_layout_physical.is_some() {
            return Err("--text-layout requires a PDF, XPS or OFD document".into());
        }
        // A Law XML or Lawtext file goes through Markdown, as it does when opened.
        let law_md = ibis_formats::lawtext::path_input_to_markdown(path, &raw_data).map_err(|e| format!("{}: {e}", path.display()))?;
        let is_law_md = law_md.is_some();
        let is_text_md = is_law_md || path.extension().and_then(|e| e.to_str()).is_some_and(ibis_formats::document_types::is_markdown);
        let data = law_md.map(String::into_bytes).unwrap_or(raw_data);
        let presentation = if is_text_md {
            // K0271 D5: Lawtext-generated Markdown does not resolve local relative images (`base_dir = None`).
            let base_dir = if is_law_md { None } else { path.parent() };
            ibis_formats::markdown::open_markdown_file(data, base_dir).map_err(|e| format!("{}: {e}", path.display()))?.presentation
        } else {
            ibis_odf::read_for_locale(&data, crate::shell::i18n::language().code()).map_err(|e| format!("{}: {e}", path.display()))?
        };
        let ext = match format {
            "lawxml" => ibis_formats::document_types::EXT_XML,
            "lawtext" => ibis_formats::document_types::EXT_LAWTEXT,
            _ => ibis_formats::document_types::EXT_MD,
        };
        let name = format!("{stem}.{ext}");
        let mut facts = ibis_formats::save_format::SaveFacts::of(&presentation, path.file_name().and_then(|n| n.to_str()));
        // The word names the format: a document is written as a law file when it is asked for by --export lawxml or lawtext.
        facts.law |= matches!(format, "lawxml" | "lawtext");
        // What saving it under that name writes (the one choice of every save): a document as Markdown or a law file, a Marp deck as its Markdown (GitHub #404).
        let request = ibis_doc_service::save_bytes::SaveRequest { model: &presentation, source: None, name: &name, facts, sheet: 0, copy: false };
        let content = ibis_doc_service::save_bytes::command_line_text(&request).map_err(|e| format!("{}: {e}", path.display()))?;
        let out_path = out_dir.join(&name);
        std::fs::write(&out_path, &content).map_err(|e| format!("{}: {e}", out_path.display()))?;
        return Ok(());
    }
    #[cfg(headless_export)]
    {
        let format_name = format;
        let format = match format {
            "row-heights" => {
                let path = args.path.as_deref().ok_or("name the .xlsx or .xls file")?;
                // Read as the PDF export reads it, so the rows are the ones its pages are laid out from.
                let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
                let presentation = ibis_odf::read_for_locale(&data, crate::shell::i18n::language().code()).map_err(|e| format!("{}: {e}", path.display()))?;
                return export::row_heights(presentation, args.out_file.as_deref());
            }
            "ui" => {
                // Without a file, the start view.
                let out_dir = args.out_dir.clone().unwrap_or_else(|| ".".into());
                std::fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
                let document = match args.path.as_deref() {
                    Some(path) => Some(read_document(path).ok_or_else(|| format!("cannot open {}", path.display()))?),
                    None => None,
                };
                let stem = args
                    .path
                    .as_deref()
                    .and_then(|path| path.file_stem())
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "start".into());
                return ui_snapshot::run(document, &out_dir, &stem, args.steps.as_deref().unwrap_or("start"));
            }
            "html" => {
                // Web page: the document as one HTML page, its charts and SmartArt as pictures (`html_export`).
                let path = args.path.as_deref().ok_or("name the .pptx, .xlsx or .docx file to export")?;
                let out_dir = args.out_dir.clone().unwrap_or_else(|| ".".into());
                std::fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
                let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "page".into());
                // Read as the window reads it (a .csv, .tsv or .tab text table opens as a sheet too).
                let presentation = read_file_for_export(path)?.presentation;
                if presentation.pdf_protection.as_ref().is_some_and(|p| !p.copy) {
                    return Err(format!("{}: this PDF does not allow copying (open it in ibisOffice with the owner password)", path.display()));
                }
                let sheet = args.slides.as_deref().map(export::parse_slides).transpose()?.and_then(|v| v.first().copied());
                let english = shell::i18n::language() != shell::i18n::Language::Japanese;
                let written = html_export::export_html(&presentation, &out_dir, &name, english, sheet)?;
                println!("{}", written.display());
                return Ok(());
            }
            "pptx" => {
                // A presentation as a .pptx (GitHub #404: a Marp deck, its boxes fitted as its window fits them).
                let path = args.path.as_deref().ok_or("name the presentation (.pptx, .odp, a Marp .md) to export")?;
                let out_dir = args.out_dir.clone().unwrap_or_else(|| ".".into());
                std::fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
                let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "slides".into());
                let loaded = read_file_for_export(path)?;
                let bytes = export::pptx(loaded.presentation, &loaded.source).map_err(|e| format!("{}: {e}", path.display()))?;
                let out_path = args.out_file.clone().unwrap_or_else(|| out_dir.join(format!("{stem}.pptx")));
                std::fs::write(&out_path, bytes).map_err(|e| format!("{}: {e}", out_path.display()))?;
                println!("{}", out_path.display());
                return Ok(());
            }
            "docx" => {
                // A presentation (Marp deck with/without :::handout, or .pptx/.odp) as a handout .docx (#404 stage 2-D),
                // or a flow document (plain .md, .docx, .odt, .rtf, .txt) saved as .docx.
                let path = args.path.as_deref().ok_or("name the presentation or document to export as .docx")?;
                let out_dir = args.out_dir.clone().unwrap_or_else(|| ".".into());
                std::fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
                let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "handout".into());
                let loaded = read_file_for_export(path)?;
                let out_path = args.out_file.clone().unwrap_or_else(|| out_dir.join(format!("{stem}.docx")));
                let bytes = if loaded.presentation.flow.is_some() {
                    loaded
                        .source
                        .save(&loaded.presentation, ibis_formats::SaveOptions::default())
                        .map_err(|e| format!("{}: {e}", path.display()))?
                } else if loaded.presentation.workbook.is_some() {
                    return Err(format!("{}: --export docx is for presentations and documents, not spreadsheets", path.display()));
                } else {
                    let slides = args
                        .slides
                        .as_deref()
                        .map(export::parse_slides)
                        .transpose()?
                        .filter(|v| !v.is_empty());
                    let mut thumbnails = Vec::new();
                    if args.include_thumbnails {
                        let thumb_dir = out_dir.join(format!(".ibis-handout-thumbs-{}", std::process::id()));
                        let _ = std::fs::remove_dir_all(&thumb_dir);
                        std::fs::create_dir_all(&thumb_dir).map_err(|e| format!("{}: {e}", thumb_dir.display()))?;
                        let thumb_res = (|| -> Result<Vec<(usize, Vec<u8>)>, String> {
                            let file_name = path.file_name().map(|s| s.to_string_lossy().into_owned());
                            let mut png_opts = export_options(args, export::Format::Png, thumb_dir.clone(), "slide".into(), file_name, &[])?;
                            png_opts.width = args.width.unwrap_or(640);
                            export::export(loaded.presentation.clone(), &png_opts)?;
                            let mut pngs: Vec<_> = std::fs::read_dir(&thumb_dir)
                                .map_err(|e| e.to_string())?
                                .filter_map(|e| e.ok())
                                .map(|e| e.path())
                                .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("png"))
                                .collect();
                            pngs.sort();
                            let total = loaded.presentation.slides.len();
                            let mut numbers: Vec<usize> = match &slides {
                                Some(list) => {
                                    let mut valid: Vec<usize> = list.iter().copied().filter(|&n| n >= 1 && n <= total).collect();
                                    valid.sort_unstable();
                                    valid.dedup();
                                    valid
                                }
                                None => (1..=total).collect(),
                            };
                            numbers.truncate(pngs.len().min(ibis_formats::marp::handout::MAX_HANDOUT_SLIDES));
                            let mut out = Vec::new();
                            for (n, png_path) in numbers.into_iter().zip(pngs) {
                                let data = std::fs::read(&png_path).map_err(|e| format!("{}: {e}", png_path.display()))?;
                                out.push((n, data));
                            }
                            Ok(out)
                        })();
                        let _ = std::fs::remove_dir_all(&thumb_dir);
                        thumbnails = thumb_res?;
                    }
                    let result = ibis_formats::marp::handout::export_handout_docx(
                        &loaded.presentation,
                        &ibis_formats::marp::handout::HandoutOptions {
                            base_dir: path.parent(),
                            include_slide_summary: !args.no_slide_summary,
                            include_notes: args.include_notes,
                            thumbnails,
                            slides,
                        },
                    )
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                    result.docx_bytes
                };
                std::fs::write(&out_path, bytes).map_err(|e| format!("{}: {e}", out_path.display()))?;
                println!("{}", out_path.display());
                return Ok(());
            }
            "png" => export::Format::Png,
            "pdf" => export::Format::Pdf,
            // A PDF/A is the vector PDF with the profile's conditions (#378).
            name if pdf_vector::PdfAPart::of_format(name).is_some() => export::Format::Pdf,
            "pdf-image" => export::Format::PdfImage,
            other => return Err(cli_help::unknown_export_format_error(other)),
        };
        let path = args.path.as_deref().ok_or("name the .pptx, .xlsx or .docx file to export")?;
        let out_dir = args.out_dir.clone().unwrap_or_else(|| ".".into());
        std::fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "slides".into());
        let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        // What a PDF/A-3b carries as its source: the file as it was given.
        let source = data.clone();
        // Read as the window reads it when the file is opened (a text table .csv/.tsv/.tab, Markdown, a legacy binary file, a fixed layout file...),
        // not as an OOXML/ODF package only: `ibis_odf::read` alone refused a .csv or .tsv ("not a ZIP file").
        let presentation = read_file_for_export(path)?.presentation;
        if presentation.pdf_protection.as_ref().is_some_and(|p| !p.print) {
            return Err(format!("{}: this PDF does not allow printing (open it in ibisOffice with the owner password)", path.display()));
        }
        // A PDF opened with its password is exported from the file in the clear.
        let data = presentation.pdf_bytes.as_ref().filter(|_| presentation.pdf_protection.is_some()).map_or(data, |bytes| bytes.to_vec());
        let file_name = path.file_name().map(|s| s.to_string_lossy().into_owned());
        let mut options = export_options(args, format, out_dir, name, file_name.clone(), &data)?;
        if let Some(part) = pdf_vector::PdfAPart::of_format(format_name) {
            let source = (part == pdf_vector::PdfAPart::A3b).then(|| (file_name.unwrap_or_else(|| "document".into()), source));
            options.pdfa = Some(pdf_vector::PdfA { part, source });
        }
        export::export(presentation, &options)
    }
    #[cfg(not(headless_export))]
    {
        let _ = (args, format);
        Err("this executable cannot export (build it on macOS or Windows with --features export)".into())
    }
}


/// Quick Look (K0068, K0069, ql-all-pages): the file `name` (whose bytes are `input`, as far as the extension read them) as a PDF at `out`: its first `max_pages` pages, or
/// every page for 0 (the preview; the thumbnail asks for 1). The same path as `--export pdf` (`--range 1-N` with a cap): the file is read as the window reads it and drawn by the headless export. `read_downloaded_fonts` false (always,
/// in an extension) points the app's data folder at an empty one, so the fonts the setup downloaded (26 MB each) are not read; the render crate is not touched.
#[cfg(all(headless_export, target_os = "macos"))]
pub fn quicklook_prepare() {
    export::prepare_shared_text_system();
}

/// Where there is nothing to prepare (the platform is not made by the drawing, or the drawing runs where it is asked).
#[cfg(not(all(headless_export, target_os = "macos")))]
pub fn quicklook_prepare() {}

#[cfg(any(headless_export, quicklook_export))]
pub fn quicklook_pdf(name: &str, input: &[u8], out: &std::path::Path, max_pages: u32, read_downloaded_fonts: bool) -> Result<(), String> {
    quicklook_pdf_of(name, input, false, out, max_pages, read_downloaded_fonts)
}

/// `quicklook_pdf` of a file whose end was not read (`cut`: Quick Look reads a text file up to its limit; K0276: a table says so under its last line).
#[cfg(any(headless_export, quicklook_export))]
pub fn quicklook_pdf_of(name: &str, input: &[u8], cut: bool, out: &std::path::Path, max_pages: u32, read_downloaded_fonts: bool) -> Result<(), String> {
    // One drawing at a time: the caches of the drawing belong to the thread and the export, and Quick Look may call the extension from several queues.
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // The shell asks the app for its hooks when a file is read (the app's own start does this before anything).
    register_hooks();
    let work = out.with_extension("work");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let result = (|| {
        if !read_downloaded_fonts {
            let empty = work.join("no-user-data");
            std::fs::create_dir_all(&empty).map_err(|e| e.to_string())?;
            // Read by `app_data::base` each time it is asked: set before the text system looks for the fonts.
            unsafe { std::env::set_var("IBIS_DATA_DIR", &empty) };
        }
        // A name is a name: only its last part is kept.
        let file_name = std::path::Path::new(name).file_name().ok_or("no file name")?.to_owned();
        let path = work.join(&file_name);
        // K0276: a table is read as far as the preview shows it (the heading and 1000 lines; 50 for the thumbnail), which is what makes a file of a million lines quick.
        let table = quicklook_one_page::is_table(name);
        let thumbnail = max_pages == 1;
        let (input, more) = if table {
            let lines = 1 + if thumbnail { quicklook_one_page::THUMBNAIL_LINES } else { quicklook_one_page::PREVIEW_LINES };
            let (head, more) = quicklook_one_page::head_of_table(input, lines);
            let head = if cut && !more { quicklook_one_page::whole_lines(head) } else { head };
            (head, more || cut)
        } else {
            (std::borrow::Cow::Borrowed(input), false)
        };
        let input: &[u8] = &input;
        std::fs::write(&path, input).map_err(|e| format!("{}: {e}", path.display()))?;
        let args = Args::default();
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "document".into());
        ibis_ooxml::memory_guard::begin_request();
        ibis_ooxml::memory_guard::trace("request begins");
        let mut presentation = read_file_for_export(&path)?.presentation;
        ibis_ooxml::memory_guard::trace("file read");
        if table {
            // The thumbnail is the top of the table: no notice under it. The preview's says how many lines it shows (K-ql-md-width: those that fit one page at their own size).
            fn notice(lines: usize) -> String {
                shell::i18n::plural("quicklook.table-preview-head", Some(lines as u64), &[])
            }
            quicklook_one_page::set_notice((!thumbnail).then_some(notice as fn(usize) -> String));
            quicklook_one_page::one_page(&mut presentation, more);
        }
        let markdown = quicklook_one_page::is_markdown(name);
        if markdown {
            quicklook_one_page::one_tall_document(&mut presentation);
        }
        // Where the host bounds the memory (an extension on iOS) and the document has taken all of it: a card says so, the drawing would take the process down.
        if ibis_ooxml::memory_guard::low() {
            return Err(ibis_ooxml::memory_guard::LOW_MEMORY.into());
        }
        let options = export_options(&args, export::Format::Pdf, work.clone(), stem.clone(), Some(file_name.to_string_lossy().into_owned()), input)?;
        // The first `max_pages` pages (a file of fewer is drawn whole): the cap is made here, once, for the slides and for the printed pages of the sheets.
        export::set_slide_cap(max_pages as usize);
        export::set_sheet_page_cap(max_pages as usize);
        export::set_document_last_page_fitted(markdown);
        export::set_sheet_paper_fit(table.then_some(quicklook_one_page::fit_slide as export::SheetPaperFit));
        // Where the memory is bounded, the layout is cut when what is left is what the drawing of what it has made needs (and the request is refused when the pages asked for are not made by then).
        ibis_ooxml::memory_guard::begin_layout(max_pages as usize);
        let exported = export::export(presentation, &options);
        ibis_ooxml::memory_guard::end_layout();
        ibis_ooxml::memory_guard::trace("exported");
        export::set_slide_cap(0);
        export::set_sheet_page_cap(0);
        export::set_document_last_page_fitted(false);
        export::set_sheet_paper_fit(None);
        quicklook_one_page::set_notice(None);
        // The extension's process lives on for the next request, under a memory limit: what the layout kept of this document (its pagination, each laid-out block) goes now.
        // Measured on the iOS simulator (a 160-page docx): 189 MB stayed in the process after the drawing, and the next file drew on top of it.
        crate::docx::flow_layout::clear_layout_caches();
        // The lines it shaped go too: they are keyed by this drawing's text system, which the next request does not have (K0276: a Markdown file on one tall page left
        // about 10 MB more after each drawing).
        crate::docx::page_view::clear_cluster_shapes();
        ibis_office_render::rich_text::clear_line_shapes();
        exported?;
        std::fs::rename(work.join(format!("{stem}.pdf")), out).map_err(|e| format!("{}: {e}", out.display()))
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// The file at `path`, read and parsed, with its name.
#[cfg(headless_export)]
fn read_document(path: &std::path::Path) -> Option<(ibis_doc_model::Presentation, SharedString)> {
    let name: SharedString = path.file_name()?.to_string_lossy().into_owned().into();
    let loaded = read_file(path).map_err(|e| log::error!("{}: {e}", path.display())).ok()?;
    Some((loaded.presentation, name))
}

/// The local path of a `file://` URL.
#[cfg(not(target_family = "wasm"))]
// limit-ok: sized by data already in memory (the presentation's own lengths), not by a number read from a file
fn url_path(url: &str) -> Option<std::path::PathBuf> {
    let rest = url.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    // Percent-decoding.
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?, 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    Some(std::path::PathBuf::from(String::from_utf8(out).ok()?))
}



/// Native entry point; see [`Args`] for the command line.
#[cfg(all(not(target_family = "wasm"), not(target_os = "android"), not(target_os = "ios")))]
pub fn run_native() {
    use ibis_office_base::end;
    ibis_office_shell::frame_stats::start_from_environment();
    // `ibisOffice --mcp ...`: the MCP server (GitHub issue #159), headless: no window, no hooks of the windows. (On Windows the GUI program has no standard
    // input and output: `ibisOffice-mcp.exe` is the same server.)
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if std::env::args().nth(1).as_deref() == Some("--mcp") {
        ibis_calc::eval::convert::set_clock(clock::calc_clock);
        end::now(ibis_mcp::run_from_args(std::env::args().skip(2), std::env::current_exe().ok()));
    }
    // `ibisOffice -h`, `--help`, `-V`, `--version`: the usage or the version on the standard output, no application and no window (`NSApplication` aborts in a sandbox that has no window server).
    if let Some(code) = cli_help::answer(std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned())) {
        end::now(code);
    }
    register_hooks();
    // TODAY, NOW and a date typed without its year read the local time.
    ibis_calc::eval::convert::set_clock(clock::calc_clock);
    // How text is read as a number or a date: the setting 地域の設定 (the computer's own by default).
    shell::region_setting::apply();
    let args = match parse_args() {
        Ok(args) => args,
        Err(err) => {
            eprintln!("ibisOffice: {err}");
            end::now(2);
        }
    };
    // The export and the check end with `end::after`: the caches of what was drawn (hundreds of thousands of shaped lines for a large workbook) are not freed one by one, and the graphics
    // driver's own end is not waited for, a panic included (K0371).
    if let Some(format) = &args.export {
        end::after(|| match run_export(&args, format) {
            Ok(_) => 0,
            Err(err) => {
                eprintln!("ibisOffice: {err}");
                1
            }
        });
    }
    if let Some(target) = &args.check {
        end::after(|| match run_check(&args, target) {
            Ok(code) => code,
            Err(err) => {
                eprintln!("ibisOffice: {err}");
                2
            }
        });
    }
    // One ibisOffice to a user (GitHub issue #239): where one is running, a second start (the app's icon, a file association, the command line) hands its
    // file, or a new window, to it and ends. macOS does that itself (Launch Services). Not for a run that is measured or read only, nor with
    // `IBIS_NO_SINGLE_INSTANCE` set (the tests and the scenario runs that start the program).
    #[cfg(any(windows, target_os = "linux"))]
    let single = !args.quit_after_first_frame
        && !args.timing
        && args.bench_slideshow.is_none()
        && !args.read_only
        && args.slide.is_none()
        && std::env::var_os("IBIS_NO_SINGLE_INSTANCE").is_none();
    #[cfg(any(windows, target_os = "linux"))]
    if single && single_instance::hand_over(&single_instance::requests_for(args.path.as_deref(), args.background)) {
        end::now(0);
    }
    // Interactive GUI maintenance threads run only after headless CLI (`--export`, `--check`) and single-instance
    // hand-over early exits so short-lived / Low-IL ShellExt exports never contend on AppData migration or cleanup (K0268).
    // The temporary databases of SQL queries that a crash left (`ibis-datasets-*` over a day old) are removed, off the start's way (GitHub issue #263).
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    let _ = std::thread::Builder::new().name("clean-temporary-databases".into()).spawn(|| {
        ibis_doc_model::query::clean_temporary_databases();
    });
    // The fonts, AutoRecover and the AI send log that the versions before kept in the roaming folder move to the local one (K0126), and the temporary and update folders are cleaned 30 seconds
    // after the start, when they have grown: both off the start's way, in threads of their own (the fonts stay in use from the old folder until they have moved).
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    {
        let _ = std::thread::Builder::new().name("migrate-legacy-data".into()).spawn(|| {
            ibis_office_base::data_migration::migrate_legacy();
        });
        ibis_office_base::cache_cleanup::start();
    }
    let live_link_wanted = !args.quit_after_first_frame
        && !args.timing
        && args.bench_slideshow.is_none()
        && !args.read_only
        && args.slide.is_none()
        && !cli_help::is_help_or_version(std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()));
    // Explorer's "Open with" list gets ibisOffice for csv and tsv (Windows).
    #[cfg(windows)]
    open_with::register(live_link_wanted);
    timing::enable(args.timing);
    timing::mark("main");
    // `--background`: this start and the files handed to it open behind (shell/front.rs).
    shell::front::set_background(args.background);
    // The file named is read and parsed while the application starts.
    let early_read = args.path.clone().map(|path| {
        let (sender, receiver) = std::sync::mpsc::channel();
        let read_path = path.clone();
        std::thread::spawn(move || sender.send(read_file_staged(&read_path)).ok());
        (path, receiver)
    });
    let slide = args.slide;
    let background = args.background;
    let no_font_prompt = args.no_font_prompt;
    let bench = args.bench_slideshow.clone().map(|slides| (slides, args.bench_out.clone(), args.bench_frames.unwrap_or(60), args.bench_hz.unwrap_or(60.0)));
    let quit_after_first_frame = args.quit_after_first_frame;
    // An ordinary start with a window registers the file associations by itself (a distributed build only: `settings_associations::auto_registration_allowed`).
    #[cfg(windows)]
    let auto_register = live_link_wanted;
    timing::quit_after_document(quit_after_first_frame);
    // Files macOS hands over (a double-click in Finder, `open -a`): opened in
    // the window, or in a new one; queued until the app is running.
    let opener: std::rc::Rc<std::cell::RefCell<(Option<AsyncApp>, Vec<std::path::PathBuf>)>> = Default::default();
    let handed = opener.clone();
    let application = gpui_kit::application().with_assets(crate::shell::icons::Assets::new(""));
    // The Dock's icon pressed with no window to show (K0150): a window comes back (`shell::app::reopen`).
    #[cfg(target_os = "macos")]
    application.on_reopen(shell::app::reopen);
    application.on_open_urls(move |urls| {
        let paths: Vec<std::path::PathBuf> = urls.iter().filter_map(|u| url_path(u)).collect();
        let mut state = handed.borrow_mut();
        match state.0.clone() {
            Some(cx) => {
                drop(state);
                cx.update(|cx| paths.into_iter().for_each(|p| open_path_from_launch(p, cx)));
            }
            None => state.1.extend(paths),
        }
    });
    application
        .run(move |cx| {
            {
                let mut state = opener.borrow_mut();
                state.0 = Some(cx.to_async());
            }
            let pending: Vec<std::path::PathBuf> = std::mem::take(&mut opener.borrow_mut().1);
            init(cx);
            // The letters of hi, th, ar and he (K0129 Q3): a Linux that has no font for them (a minimal install) draws boxes.
            #[cfg(target_os = "linux")]
            let _ = cx.text_system().add_fonts(ui_fonts::script_fonts());
            // The windows' documents are reachable by `ibisOffice --mcp --running-app` (GitHub issue #159), not in a run that is measured or read only.
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if live_link_wanted {
                live_link::start(cx);
            }
            // This process answers the second starts of the user (see above); each request is handed to the app on its own thread's behalf.
            #[cfg(any(windows, target_os = "linux"))]
            if single {
                let (sender, mut receiver) = futures::channel::mpsc::unbounded::<Vec<single_instance::Request>>();
                let sender = std::sync::Mutex::new(sender);
                match single_instance::serve(move |requests| {
                    if let Ok(sender) = sender.lock() {
                        sender.unbounded_send(requests).ok();
                    }
                }) {
                    Ok(()) => {
                        cx.spawn(async move |cx| {
                            use futures::StreamExt;
                            while let Some(requests) = receiver.next().await {
                                cx.update(|cx| {
                                    // A second start says whether it is `--background` (each batch: the one that comes without the flag brings the app forward).
                                    shell::front::set_background(requests.contains(&single_instance::Request::Background));
                                    // What each request opens comes to the front by itself, its window named (`front::bring_to_front`, #445).
                                    for request in requests {
                                        match request {
                                            single_instance::Request::Background => {}
                                            single_instance::Request::Open(path) => open_path_from_launch(path, cx),
                                            single_instance::Request::NewWindow => open_editor(None, None, cx),
                                        }
                                    }
                                });
                            }
                        })
                        .detach();
                        cx.on_app_quit(|_| async { single_instance::stop() }).detach();
                    }
                    Err(err) => log::warn!("cannot answer second starts: {err}"),
                }
            }
            // The files that are open are watched for changes by other apps (shell/file_watch.rs).
            shell::file_watch::start(cx);
            // The app ends with its last window, but on a Mac (K0150: it stays, as macOS's document apps do; `last_window_closed_ends_the_app`).
            cx.on_window_closed(|cx, _| quit_if_last_window_closed(cx)).detach();
            timing::mark("app");
            // A file handed over at launch stands in for one named on the
            // command line. The window opens at once, with an empty
            // document of the file's kind until the file is read.
            let (first, rest) = match (early_read, pending.split_first()) {
                (Some(read), _) => (Some(read), pending.clone()),
                (None, Some((first, rest))) => {
                    let (sender, receiver) = std::sync::mpsc::channel();
                    let read_path = first.clone();
                    std::thread::spawn(move || sender.send(read_file_staged(&read_path)).ok());
                    (Some((first.clone(), receiver)), rest.to_vec())
                }
                (None, None) => (None, Vec::new()),
            };
            let opens_file = first.is_some();
            let read_only = args.read_only;
            match first {
                Some((path, receiver)) => open_window_with(cx, move |editor, window, cx| {
                    editor.read_only = read_only;
                    let read = move || receiver.recv().unwrap_or_else(|_| Err(crate::shell::i18n::text("shell.read-stopped").to_string()));
                    editor.open_read(path, read, slide, window, cx);
                    if let Some((slides, out, frames, hz)) = bench.clone() {
                        bench_slideshow::start(slides, out, frames, hz, window, cx);
                    }
                }),
                None => open_start_window_with(cx, move |editor, _, _| editor.read_only = read_only),
            }
            rest.into_iter().for_each(|p| open_path_from_launch(p, cx));
            timing::mark("window");
            // Look for a newer version in the background (not in the timing runs).
            if !quit_after_first_frame {
                crate::shell::update::start(cx);
                // The fonts that can be downloaded, asked about at the first start of a version (セットアップ).
                // Suppressed automatically for `--no-font-prompt`, `--slide`, and `--background` (K0220).
                crate::shell::font_setup_dialog::start_with_options(
                    crate::shell::font_setup_dialog::StartupPromptOptions {
                        no_font_prompt,
                        has_slide: slide.is_some(),
                        background,
                        quit_after_first_frame,
                    },
                    cx,
                );
                // The file associations of the table (設定 > 拡張子の関連付け), made in the background (K0114).
                #[cfg(windows)]
                crate::shell::settings_associations::start_sync(auto_register);
                // Offer to put the AppImage in the desktop's list of apps (Linux).
                linux_desktop::start(cx);
            }
            // The frame after the one scheduled now: the window drawn once.
            if let Some(window) = cx.windows().first().copied() {
                window
                    .update(cx, move |_, window, _| {
                        window.on_next_frame(move |window, _| {
                            timing::mark("first-frame");
                            window.on_next_frame(move |_, cx| {
                                timing::mark("second-frame");
                                // With a file, after it is drawn (`timing::document_loaded`).
                                if quit_after_first_frame && !opens_file {
                                    cx.quit();
                                }
                            });
                            window.refresh();
                        });
                        window.refresh();
                    })
                    .ok();
            }
        });
}

#[cfg(target_family = "wasm")]
mod web {
    use std::borrow::Cow;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Arc;

    use gpui_kit::component::theme::Theme;
    use gpui_kit::web::{CanvasFontFallback, WebBackendPreference, WebPlatform};
    use gpui_kit::*;
    use wasm_bindgen::prelude::*;

    ibis_tls::thread_local! {
        static APPLICATION: RefCell<Option<ApplicationHandle>> = const { RefCell::new(None) };
    }

    /// UI font bundled with the app. The browser has no system fonts GPUI can
    /// load, and GPUI's `.SystemUIFont` alias resolves to IBM Plex Sans on web.
    const UI_FONT: &[u8] = include_bytes!("../fonts/IBMPlexSans-Regular.ttf");

    /// Runs `f` with the app (what the host's calls act on). Nothing happens before the editor started.
    fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
        APPLICATION.with(|app| app.borrow().as_ref().map(|handle| handle.update(f)))
    }

    /// The page's way to fetch the table of a language the program does not hold (the browser's holds English's and Japanese's only): called with the code when a language
    /// is shown, it fetches `i18n/<code>.tsv` and gives it back by `provide_language_table` (K0129).
    #[wasm_bindgen]
    pub fn set_language_loader(loader: js_sys::Function) {
        ibis_office_base::i18n::set_table_loader(loader);
    }

    /// The code of the language shown now (the setting, else the browser's preferred languages): what the page fetches before the editor starts.
    #[wasm_bindgen]
    pub fn language_code() -> String {
        crate::shell::i18n::language().code().to_string()
    }

    /// The table of a language, fetched by the page; the windows are drawn again if it is the language shown. `false` for a code that is none of the 19, a language the program
    /// holds or a table given before.
    #[wasm_bindgen]
    pub fn provide_language_table(code: String, text: String) -> bool {
        let Some(language) = crate::shell::i18n::Language::from_code(&code) else { return false };
        let took = ibis_office_base::i18n::provide_table(language, text);
        if took && crate::shell::i18n::language() == language {
            with_app(|cx| cx.refresh_windows());
        }
        took
    }

    /// Whether the editor window exists, so the host's calls (`host_load` and the others) act on it. `run` returns before that: the app
    /// starts when the GPU is ready. The page waits for this before it tells the host `ready`.
    #[wasm_bindgen]
    pub fn host_editor_ready() -> bool {
        with_app(|cx| crate::shell::host_editor::with_editor(cx, |_, _, _| ()).is_some()).unwrap_or(false)
    }

    /// The host gives a document (`IbisOfficeHandle.load`): shown as the page's document, tied to the host's file when `bound`.
    #[wasm_bindgen]
    pub fn host_load(name: String, bytes: Vec<u8>, version: String, folder_id: Option<String>, read_only: bool, read_only_message: Option<String>, bound: bool) -> Result<(), JsValue> {
        let result = with_app(|cx| crate::shell::host_editor::with_editor(cx, |editor, window, cx| editor.host_load(name, bytes, version, folder_id, read_only, read_only_message, bound, window, cx)));
        match result.flatten() {
            Some(Ok(())) => Ok(()),
            Some(Err(error)) => Err(JsValue::from_str(&error)),
            None => Err(JsValue::from_str("the editor is not running")),
        }
    }

    /// The host switches read-only on or off (`IbisOfficeHandle.setReadOnly`).
    #[wasm_bindgen]
    pub fn host_set_read_only(read_only: bool, message: Option<String>) {
        with_app(|cx| crate::shell::host_editor::with_editor(cx, |editor, window, cx| editor.host_set_read_only(read_only, message, window, cx)));
    }

    /// A notice of the host for the information bar (`IbisOfficeHandle.notify`; no `level` clears them).
    #[wasm_bindgen]
    pub fn host_notify(level: Option<String>, message: Option<String>, id: Option<String>) {
        use crate::shell::host_editor::{HostNotice, HostNoticeLevel};
        let notice = match (level.as_deref(), message) {
            (Some(level), Some(message)) => Some(HostNotice {
                level: match level {
                    "error" => HostNoticeLevel::Error,
                    "warn" => HostNoticeLevel::Warn,
                    _ => HostNoticeLevel::Info,
                },
                message,
                id,
            }),
            _ => None,
        };
        with_app(|cx| crate::shell::host_editor::with_editor(cx, |editor, _, cx| editor.host_notify(notice, cx)));
    }

    /// The document as a save would write it (`IbisOfficeHandle.snapshot`; K0213 D10: returns the primary `load()` document).
    #[wasm_bindgen]
    pub fn host_snapshot() -> Result<Vec<u8>, JsValue> {
        match with_app(|cx| crate::shell::host_editor::with_editor(cx, |editor, window, cx| editor.host_primary_bytes(window, cx))).flatten() {
            Some(Ok(bytes)) => Ok(bytes),
            Some(Err(error)) => Err(JsValue::from_str(&error)),
            None => Err(JsValue::from_str("the editor is not running")),
        }
    }

    /// For the browser tests only (`web-test`; #331 in a browser without a way to read pixels, as Safari): whether the document window shows any editing mark now (false when it is not a document).
    #[cfg(feature = "web-test")]
    #[wasm_bindgen]
    pub fn test_marks_visible() -> bool {
        with_app(|cx| crate::shell::host_editor::with_editor(cx, |editor, _, _| ibis_office_docx::marks_visible_for_tests(editor))).flatten().unwrap_or(false)
    }

    /// For the browser tests only (`web-test`): the text the status bar shows now ("" when there is none; K0130).
    #[cfg(feature = "web-test")]
    #[wasm_bindgen]
    pub fn test_status_text() -> String {
        with_app(|cx| crate::shell::host_editor::with_editor(cx, |editor, _, _| editor.status.as_ref().map(|s| s.to_string()).unwrap_or_default())).flatten().unwrap_or_default()
    }

    /// For the browser tests only (`web-test`; K0149): the value of A1 of the sheet the window shows, as `t:` and the text, `n:` and the number, or "" (no sheet, or an empty A1).
    #[cfg(feature = "web-test")]
    #[wasm_bindgen]
    pub fn test_first_cell() -> String {
        with_app(|cx| {
            crate::shell::host_editor::with_editor(cx, |editor, _, _| {
                editor.presentation().slides.iter().flat_map(|slide| slide.shapes.iter()).find_map(|shape| match &shape.kind {
                    ibis_doc_model::ShapeKind::Sheet(sheet) => sheet.cells.iter().find(|c| c.row == 0 && c.column == 0).map(|c| match &c.value {
                        ibis_doc_model::CellValue::Text(t) => format!("t:{t}"),
                        ibis_doc_model::CellValue::Number(n) => format!("n:{n}"),
                        other => format!("o:{other:?}"),
                    }),
                    _ => None,
                })
            })
        })
        .flatten()
        .flatten()
        .unwrap_or_default()
    }

    /// For the browser tests only (`web-test`; K0148 B3-01-09): the parts the window draws with their sizes, as JSON `[[id, left, top, width, height], ...]` in window pixels. The first call turns
    /// the recording on and asks the window to draw again, so it gives `[]`; the next call (after a frame) has the parts.
    #[cfg(feature = "web-test")]
    #[wasm_bindgen]
    pub fn test_control_heights() -> String {
        crate::shell::scenario::button_probe::enable();
        with_app(|cx| crate::shell::host_editor::with_editor(cx, |_, _, cx| cx.notify()));
        let parts: Vec<String> = crate::shell::scenario::button_probe::drawn().into_iter().map(|(id, l, t, w, h)| format!("[{},{l},{t},{w},{h}]", serde_json::to_string(&id).unwrap_or_default())).collect();
        format!("[{}]", parts.join(","))
    }

    /// For the browser tests only (`web-test`; K0149): puts a setting (as the settings window does; a host's editor keeps the settings in memory).
    #[cfg(feature = "web-test")]
    #[wasm_bindgen]
    pub fn test_set_setting(key: String, value: String) {
        crate::shell::settings::set(&key, &value);
        // The quick access toolbar keeps the commands it read (`qat::commands`): read again, as the scenarios do after they change the settings (#205 T19).
        with_app(|cx| crate::shell::host_editor::with_editor(cx, |_, _, cx| cx.notify()));
    }

    /// For the browser tests only (the `web-test` feature; `scripts/build-web.sh --test-hooks`): runs the menu command `id` (a menu item's id, as `docs/rule/commandNamingRule.md`
    /// names them) as a click on it would. `false` when the document's menus have no such enabled command. A distributed build has no such function.
    #[cfg(feature = "web-test")]
    #[wasm_bindgen]
    pub fn test_run_command(id: String) -> bool {
        with_app(|cx| {
            crate::shell::host_editor::with_editor(cx, |editor, window, cx| {
                let handler = match editor.menus().find_entry(&id) {
                    Some(crate::shell::chrome::MenuEntry::Item(item)) if !item.disabled => item.handler.clone(),
                    _ => None,
                };
                match handler {
                    Some(handler) => {
                        handler(editor, window, cx);
                        true
                    }
                    None => false,
                }
            })
        })
        .flatten()
        .unwrap_or(false)
    }

    /// For the browser tests only (`web-test`; #323 X102): the graphics memory the application holds now, as JSON (`atlas`, `dedicated`, `offscreen`, `mesh`, `backBuffer`, `picture`, `total` in bytes, and
    /// `maxTexture` in pixels along a side, 0 before the device is made). A distributed build has no such function.
    #[cfg(feature = "web-test")]
    #[wasm_bindgen]
    pub fn test_gpu_memory() -> String {
        use gpui_kit::gpu_memory::{Kind, bytes_of, max_texture_size, total};
        format!(
            "{{\"atlas\":{},\"dedicated\":{},\"offscreen\":{},\"mesh\":{},\"backBuffer\":{},\"picture\":{},\"total\":{},\"maxTexture\":{}}}",
            bytes_of(Kind::Atlas),
            bytes_of(Kind::Dedicated),
            bytes_of(Kind::Offscreen),
            bytes_of(Kind::Mesh),
            bytes_of(Kind::BackBuffer),
            bytes_of(Kind::Picture),
            total(),
            max_texture_size().unwrap_or(0)
        )
    }

    /// For the browser tests only (`web-test`; #401 H1 H2): the wasm's linear memory in bytes, the parts of the sheets' layouts kept, the lines kept shaped and the GPU objects
    /// the renderer made and destroyed by label, and the heap's bytes held now and at most since the last call and its largest allocation since then, as JSON (`wasm`, `heapLive`, `heapPeak`, `heapBiggest`, `sheetParts`,
    /// `shapedTexts`, `gpuObjects`). A distributed build has no such function.
    #[cfg(feature = "web-test")]
    #[wasm_bindgen]
    pub fn test_kept_memory() -> String {
        use wasm_bindgen::JsCast;
        let wasm = wasm_bindgen::memory().dyn_into::<js_sys::WebAssembly::Memory>().map(|m| m.buffer().unchecked_into::<js_sys::ArrayBuffer>().byte_length()).unwrap_or(0);
        let (parts, shaped) = crate::xlsx::sheet_view::kept_counts();
        // The GPU objects the renderer made and destroyed, by label: {"label":[made, made bytes, destroyed, destroyed bytes]}.
        let objects = gpui_kit::gpu_memory::objects().iter().map(|(l, c)| format!("\"{l}\":[{},{},{},{}]", c.made, c.made_bytes, c.destroyed, c.destroyed_bytes)).collect::<Vec<_>>().join(",");
        use std::sync::atomic::Ordering::Relaxed;
        let (live, peak, biggest) = (heap_count::LIVE.load(Relaxed), heap_count::PEAK.swap(0, Relaxed), heap_count::BIGGEST.swap(0, Relaxed));
        let big_stack = heap_count::BIG_STACK.with(|s| s.borrow_mut().take()).unwrap_or_default();
        format!("{{\"wasm\":{wasm},\"heapLive\":{live},\"heapPeak\":{peak},\"heapBiggest\":{biggest},\"bigStack\":{:?},\"sheetParts\":{parts},\"shapedTexts\":{shaped},\"gpuObjects\":{{{objects}}}}}", big_stack)
    }

    /// For the browser tests only (#401): the bytes the program holds now (`LIVE`) and the most since the last `test_kept_memory` (`PEAK`), which the wasm
    /// memory's size cannot tell (it never shrinks: a peak and a leak look the same there).
    #[cfg(feature = "web-test")]
    mod heap_count {
        use std::alloc::{GlobalAlloc, Layout, System};
        use std::sync::atomic::{AtomicUsize, Ordering};
        pub static LIVE: AtomicUsize = AtomicUsize::new(0);
        pub static PEAK: AtomicUsize = AtomicUsize::new(0);
        /// The largest single allocation since the last `test_kept_memory`.
        pub static BIGGEST: AtomicUsize = AtomicUsize::new(0);
        ibis_tls::thread_local! {
            /// The JavaScript stack of the last allocation of `BIG` bytes or more (where a peak comes from).
            pub static BIG_STACK: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
            static IN_HOOK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        }
        const BIG: usize = 4 << 20;
        fn note_big(size: usize) {
            if size < BIG || IN_HOOK.with(|h| h.replace(true)) {
                return;
            }
            let stack = js_sys::Reflect::get(&js_sys::Error::new(""), &"stack".into()).ok().and_then(|v| v.as_string()).unwrap_or_default();
            BIG_STACK.with(|s| *s.borrow_mut() = Some(format!("{size} bytes at {stack}")));
            IN_HOOK.with(|h| h.set(false));
        }
        struct Counting;
        unsafe impl GlobalAlloc for Counting {
            unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
                let p = unsafe { System.alloc(layout) };
                if !p.is_null() {
                    let now = LIVE.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
                    PEAK.fetch_max(now, Ordering::Relaxed);
                    BIGGEST.fetch_max(layout.size(), Ordering::Relaxed);
                    note_big(layout.size());
                }
                p
            }
            unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
                unsafe { System.dealloc(ptr, layout) };
                LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
            }
            unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
                let p = unsafe { System.realloc(ptr, layout, new_size) };
                if !p.is_null() {
                    LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
                    let now = LIVE.fetch_add(new_size, Ordering::Relaxed) + new_size;
                    PEAK.fetch_max(now, Ordering::Relaxed);
                    BIGGEST.fetch_max(new_size, Ordering::Relaxed);
                    note_big(new_size);
                }
                p
            }
        }
        #[global_allocator]
        static COUNTING: Counting = Counting;
    }

    /// For the browser tests only (`web-test`; GitHub #350 T36): a catalog tool on the documents of the windows, as `ibisOffice --mcp --running-app` and the AIアシスタント
    /// call it (`args` is JSON; a window's `document_id` is `w` and a number, from `app_list_window_documents`). The result as JSON, or `{"error": ...}`. A distributed
    /// build has no such function.
    #[cfg(feature = "web-test")]
    #[wasm_bindgen]
    pub fn test_call_tool(name: String, args: String) -> String {
        ibis_tls::thread_local! {
            static HOST: std::cell::RefCell<Option<ibis_doc_service::LiveHost>> = const { std::cell::RefCell::new(None) };
        }
        let args: serde_json::Value = serde_json::from_str(&args).unwrap_or_else(|_| serde_json::json!({}));
        with_app(|cx| {
            HOST.with(|host| {
                let mut host = host.borrow_mut();
                let host = host.get_or_insert_with(|| ibis_doc_service::LiveHost::new(env!("CARGO_PKG_VERSION"), None));
                let policy = ibis_doc_service::LivePolicy { allow_dirs: Vec::new(), read_only: false, limits: ibis_doc_service::Limits::default() };
                match host.call(&mut crate::live_windows::AppWindows(cx), policy, &name, &args) {
                    Ok(result) => result.to_string(),
                    Err(error) => serde_json::json!({ "error": error.to_string() }).to_string(),
                }
            })
        })
        .unwrap_or_else(|| serde_json::json!({ "error": "no app" }).to_string())
    }

    /// For the browser tests only (`web-test`; #323 T50): puts the pictures' limit of graphics memory at `bytes` (0 leaves it) and the making smaller of the pictures that do not fit
    /// (`downscale`: `off`, `cpu`, anything else leaves it), and answers the limit there was before, in bytes. The windows draw again after it. A distributed build has no such function.
    #[cfg(feature = "web-test")]
    #[wasm_bindgen]
    pub fn test_picture_limit(bytes: f64, downscale: String) -> f64 {
        use ibis_office_base::picture_cache::{Downscale, limit, set_downscale, set_limit};
        let before = limit();
        if bytes > 0.0 {
            set_limit(bytes as usize);
        }
        match downscale.as_str() {
            "off" => set_downscale(Downscale::Off),
            "cpu" => set_downscale(Downscale::Cpu),
            _ => {}
        }
        with_app(|cx| cx.refresh_windows());
        before as f64
    }

    /// For the browser tests only (`web-test`): drives the AIアシスタント's panel (`op`: `open`, `send` with `arg`, `stop`, `apply`, `reject`, `state`) and answers the panel's state as JSON.
    #[cfg(feature = "web-test")]
    #[wasm_bindgen]
    pub fn test_ai(op: String, arg: String) -> String {
        with_app(|cx| crate::shell::host_editor::with_editor(cx, |editor, window, cx| editor.ai_test_op(&op, &arg, window, cx))).flatten().unwrap_or_default()
    }

    /// For the browser tests only (`web-test`; K0214 Q21 / Q39 / D30): inspects and drives in-page document tabs
    /// (`op`: `state`, `new_tab` with `document|workbook|presentation|diagram`, `select`, `close`,
    /// `open_settings`, `close_settings`) without altering production `?host`/`?new=` behavior (`N13`).
    #[cfg(feature = "web-test")]
    #[wasm_bindgen]
    pub fn test_tabs(op: String, arg: String) -> String {
        fn kind_str(kind: ibis_formats::Kind) -> &'static str {
            match kind {
                ibis_formats::Kind::Document => "document",
                ibis_formats::Kind::Workbook => "workbook",
                ibis_formats::Kind::Presentation => "presentation",
                ibis_formats::Kind::Diagram => "diagram",
                ibis_formats::Kind::Pdf => ibis_formats::Kind::Pdf.own_extension(),
            }
        }
        fn rect_json(b: gpui_kit::Bounds<gpui_kit::Pixels>) -> serde_json::Value {
            serde_json::json!([
                f32::from(b.origin.x),
                f32::from(b.origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height),
            ])
        }
        with_app(|cx| {
            crate::shell::host_editor::with_editor(cx, |editor, window, cx| {
                match op.as_str() {
                    "new_tab" => {
                        let kind = match arg.as_str() {
                            "workbook" => ibis_formats::Kind::Workbook,
                            "presentation" => ibis_formats::Kind::Presentation,
                            "diagram" => ibis_formats::Kind::Diagram,
                            _ => ibis_formats::Kind::Document,
                        };
                        editor.new_tab_of_kind(kind, window, cx);
                    }
                    "select" => {
                        if let Ok(idx) = arg.parse::<usize>() {
                            editor.select_tab(idx, window, cx);
                        }
                    }
                    "close" => {
                        if let Ok(idx) = arg.parse::<usize>() {
                            editor.close_tab(idx, window, cx);
                        }
                    }
                    "open_settings" => {
                        let page = arg.parse::<usize>().unwrap_or(0);
                        crate::shell::settings_dialog::open_in_editor(editor, page, window, cx);
                    }
                    "close_settings" => {
                        editor.close_dialog(window, cx);
                    }
                    "save" => {
                        let _ = editor.host_save(crate::shell::host::SaveTrigger::User, window, cx, &mut None);
                    }
                    "auto_save_tick" => {
                        let offset_ms = arg.parse::<u64>().unwrap_or(60_000);
                        let now = ibis_office_base::clock::unix_millis().saturating_add(offset_ms);
                        editor.host_auto_save_tick(now, window, cx);
                    }
                    "confirm_cancel" => {
                        editor.save_confirm_dialog_open = false;
                        editor.host.after_confirm = None;
                        cx.notify();
                    }
                    "confirm_discard" => {
                        editor.finish_close_after_confirm(window, cx);
                    }
                    "dismiss_alert" => {
                        editor.alert = None;
                        cx.notify();
                    }
                    "undo" => {
                        editor.undo(&crate::shell::actions::Undo, window, cx);
                    }
                    "window_menu_select" => {
                        if let Some(doc_id) = arg.strip_prefix('w').and_then(|s| s.parse::<u64>().ok())
                            && let Some(idx) = editor.tab_index_by_document_id(doc_id)
                        {
                            editor.select_tab(idx, window, cx);
                        }
                    }
                    _ => {}
                }
                let tab_bounds = editor.tab_bounds_snapshot();
                let tabs: Vec<serde_json::Value> = editor
                    .tabs()
                    .iter()
                    .enumerate()
                    .map(|(i, t)| {
                        let bounds = tab_bounds.get(i).copied().unwrap_or_default();
                        serde_json::json!({
                            "id": t.document_id_string(),
                            "kind": kind_str(t.format.kind()),
                            "name": t.display_label().to_string(),
                            "dirty": editor.tab_is_dirty_at(i),
                            "hostFileId": t.host.binding.as_ref().and_then(|b| b.file_id.clone()),
                            "hostVersion": t.host.binding.as_ref().map(|b| b.version.clone()),
                            "bounds": rect_json(bounds),
                        })
                    })
                    .collect();
                serde_json::json!({
                    "tabCount": editor.tab_count(),
                    "activeTab": editor.active_tab_index(),
                    "kind": kind_str(editor.kind()),
                    "menuCount": editor.menus().menus.len(),
                    "toolbarCount": editor.toolbar_items().len(),
                    "tabBarBounds": rect_json(editor.tab_bar_bounds_snapshot()),
                    "titleFileNameBounds": rect_json(editor.title_file_name_bounds.get().unwrap_or_default()),
                    "narrowTitle": editor.last_narrow_title.unwrap_or(false),
                    "tabs": tabs,
                    "dragging": editor.tab_drag_destination().is_some(),
                    "settingsOpen": editor.settings_category().is_some(),
                    "settingsCategory": editor.settings_category(),
                    "saveConfirmOpen": editor.save_confirm_dialog_open,
                    "alertMessage": editor.alert.as_ref().map(|(_, m)| m.to_string()),
                    // The question open now (`ask`, `ask_with_three`: K0284 T34 reads its words and buttons), null when none is.
                    "ask": editor.ask.as_ref().map(|a| serde_json::json!({
                        "title": a.title.to_string(),
                        "message": a.message.to_string(),
                        "first": a.labels.as_ref().map(|(first, _)| first.to_string()),
                        "cancel": a.labels.as_ref().map(|(_, cancel)| cancel.to_string()),
                        "alt": a.alt.as_ref().map(|(alt, _)| alt.to_string()),
                    })),
                })
                .to_string()
            })
        })
        .flatten()
        .unwrap_or_default()
    }

    /// The file name of `host_snapshot`.
    #[wasm_bindgen]
    pub fn host_snapshot_name() -> String {
        with_app(|cx| crate::shell::host_editor::with_editor(cx, |editor, _, _| editor.host_primary_name())).flatten().unwrap_or_default()
    }

    /// K0295: list the 10 tool categories with their Web-available tool counts as JSON.
    #[wasm_bindgen]
    pub fn host_list_command_categories() -> String {
        crate::host_commands::list_command_categories_json()
    }

    /// K0295: list Web-available tools (optionally filtered by category id) as JSON.
    #[wasm_bindgen]
    pub fn host_list_commands(category: Option<String>) -> String {
        crate::host_commands::list_commands_json(category.as_deref())
    }

    /// K0295: run one catalog tool by name with JSON arguments; returns `HostToolResult` JSON.
    #[wasm_bindgen]
    pub fn host_run_command(name: String, args_json: String) -> String {
        with_app(|cx| crate::host_commands::run_command_json(cx, &name, &args_json))
            .unwrap_or_else(|| serde_json::json!({ "ok": false, "error": { "code": "internal", "message": "the editor is not running" } }).to_string())
    }

    /// K0295: create a new blank `docx`, `xlsx`, or `pptx` document.
    #[wasm_bindgen]
    pub fn host_new_document(kind: String, name: Option<String>) -> Result<(), JsValue> {
        match with_app(|cx| crate::host_commands::new_document(cx, &kind, name)) {
            Some(Ok(())) => Ok(()),
            Some(Err(e)) => Err(JsValue::from_str(&e)),
            None => Err(JsValue::from_str("the editor is not running")),
        }
    }

    /// K0295: open `.csv`, `.tsv`, `.xlsx`, `.xlsm`, `.docx`, `.pptx`, or `.pdf` from raw bytes.
    #[wasm_bindgen]
    pub fn host_open_bytes(name: String, bytes: Vec<u8>) -> Result<(), JsValue> {
        match with_app(|cx| crate::host_commands::open_bytes(cx, name, bytes)) {
            Some(Ok(())) => Ok(()),
            Some(Err(e)) => Err(JsValue::from_str(&e)),
            None => Err(JsValue::from_str("the editor is not running")),
        }
    }

    /// K0295: set values / formulas on a worksheet range; returns `HostToolResult` JSON.
    #[wasm_bindgen]
    pub fn host_set_range(sheet: String, range: String, values_json: String) -> String {
        with_app(|cx| crate::host_commands::set_range_json(cx, &sheet, &range, &values_json))
            .unwrap_or_else(|| serde_json::json!({ "ok": false, "error": { "code": "internal", "message": "the editor is not running" } }).to_string())
    }

    /// K0295: read computed values (or formatted display strings) of a worksheet range as TSV.
    #[wasm_bindgen]
    pub fn host_get_range_tsv(sheet: String, range: String, format: Option<String>) -> Result<String, JsValue> {
        match with_app(|cx| crate::host_commands::get_range_tsv(cx, &sheet, &range, format.as_deref())) {
            Some(Ok(tsv)) => Ok(tsv),
            Some(Err(e)) => Err(JsValue::from_str(&e)),
            None => Err(JsValue::from_str("the editor is not running")),
        }
    }

    /// K0295: read computed values (or formatted display strings) of a worksheet range as a JSON 2D array.
    #[wasm_bindgen]
    pub fn host_get_range(sheet: String, range: String, format: Option<String>) -> Result<String, JsValue> {
        match with_app(|cx| crate::host_commands::get_range_json(cx, &sheet, &range, format.as_deref())) {
            Some(Ok(json)) => Ok(json),
            Some(Err(e)) => Err(JsValue::from_str(&e)),
            None => Err(JsValue::from_str("the editor is not running")),
        }
    }

    /// K0295: insert a chart in `xlsx`, `pptx`, or `docx`; returns `HostToolResult` JSON.
    #[wasm_bindgen]
    pub fn host_insert_chart(args_json: String) -> String {
        with_app(|cx| crate::host_commands::insert_chart_json(cx, &args_json))
            .unwrap_or_else(|| serde_json::json!({ "ok": false, "error": { "code": "internal", "message": "the editor is not running" } }).to_string())
    }

    /// K0295: add a slide to the active presentation; returns `HostToolResult` JSON.
    #[wasm_bindgen]
    pub fn host_add_slide(args_json: String) -> String {
        with_app(|cx| crate::host_commands::add_slide_json(cx, &args_json))
            .unwrap_or_else(|| serde_json::json!({ "ok": false, "error": { "code": "internal", "message": "the editor is not running" } }).to_string())
    }

    /// K0295: insert a picture with EXIF orientation applied; returns `HostToolResult` JSON.
    #[wasm_bindgen]
    pub fn host_insert_picture(bytes: Vec<u8>, args_json: String) -> String {
        with_app(|cx| crate::host_commands::insert_picture_json(cx, bytes, &args_json))
            .unwrap_or_else(|| serde_json::json!({ "ok": false, "error": { "code": "internal", "message": "the editor is not running" } }).to_string())
    }

    /// K0295: export the active document as `docx`, `xlsx`, `pptx` (macro-free), or `pdf`.
    #[wasm_bindgen]
    pub async fn host_export_bytes(kind: String) -> Result<JsValue, JsValue> {
        let (name, bytes) = if kind == "pdf" {
            let prepared = match with_app(crate::host_commands::prepare_pdf_export) {
                Some(Ok(p)) => p,
                Some(Err(e)) => return Err(JsValue::from_str(&e)),
                None => return Err(JsValue::from_str("the editor is not running")),
            };
            let (job, source_name, out_name, extra) = prepared;
            let made = crate::web_pdf::make(job, source_name, extra)
                .await
                .map_err(|e| JsValue::from_str(&e))?;
            (out_name, made.bytes)
        } else {
            match with_app(|cx| crate::host_commands::export_native_bytes(cx, &kind)) {
                Some(Ok(pair)) => pair,
                Some(Err(e)) => return Err(JsValue::from_str(&e)),
                None => return Err(JsValue::from_str("the editor is not running")),
            }
        };
        let obj = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&obj, &JsValue::from_str("name"), &JsValue::from_str(&name));
        let arr = js_sys::Uint8Array::from(bytes.as_slice());
        let _ = js_sys::Reflect::set(&obj, &JsValue::from_str("bytes"), &arr);
        Ok(obj.into())
    }

    /// Start the editor in the page. Icons are fetched from
    /// `<asset_base>/assets/icons/*.svg`. Pass an absolute URL such as
    /// `location.origin`: the icon loader fetches with reqwest, which rejects
    /// relative URLs, so `None` (an empty base) loads no icons.
    ///
    /// `file` is a .pptx, .xlsx or .docx to open, named `file_name`; without it (or if it
    /// cannot be read) the editor shows the start view.
    #[wasm_bindgen]
    pub async fn run(asset_base: Option<String>, file_name: Option<String>, file: Option<Vec<u8>>) -> Result<(), JsValue> {
        // The digit the columns count in is read with the file (GitHub issue #364): the table of the typefaces Office ships first.
        ibis_office_render::font_metrics::install_missing_face_metrics();
        // Every initial document (`?open=<url>` or playground bytes) goes through `open_web_bytes` after the first frame so
        // `Source` is preserved (chart data editing K0235, saving, staged workbooks #418, foreign formats, #321 open-failed).
        let initial_file = file.map(|data| (file_name.unwrap_or_default(), data));
        crate::register_hooks();
        // How text is read as a number or a date, and how numbers are shown: the setting 地域の設定, as the desktop's `main` does (#454 T25).
        crate::shell::region_setting::apply();
        gpui_kit::platform::web_init();

        // Single-threaded: needs no SharedArrayBuffer, so no COOP/COEP headers.
        // Japanese text (and emoji) the bundled font lacks is drawn by the
        // browser's Canvas 2D with the viewer's local fonts, so no multi-MB
        // CJK font has to ship in the wasm.
        // Firefox draws with WebGL2 (GitHub issue #401, the user's decision d-401-firefox-webgpu): its WebGPU keeps every frame's canvas texture in the
        // graphics memory (Firefox 161 on Windows: 30 GB in 2 minutes of a page that only clears the canvas, none given back), and a sheet scrolled froze it.
        // This is the one place that chooses it: when Firefox's bug is fixed, `Auto` here again. Firefox's bug: (the Bugzilla URL, once it is filed).
        let user_agent = js_sys::Reflect::get(&js_sys::global(), &"navigator".into())
            .and_then(|navigator| js_sys::Reflect::get(&navigator, &"userAgent".into()))
            .ok()
            .and_then(|ua| ua.as_string());
        let firefox = user_agent.is_some_and(|ua| ua.contains("Firefox/"));
        let platform = Rc::new(WebPlatform::new_with_backend_and_font_fallback(
            false,
            if firefox { WebBackendPreference::WebGl } else { WebBackendPreference::Auto },
            CanvasFontFallback::EmojiAndCjk,
        ));
        // Dates typed without a year take this year, and TODAY and NOW the
        // time now: the calculator cannot read the clock in the browser, so the
        // editor gives it the browser's (`clock::calc_clock`, in the browser's
        // time zone; see `BaseEditor::new`).
        ibis_calc::eval::convert::set_clock(crate::clock::calc_clock);
        crate::export::set_web_text_system(platform.text_system());
        let http_client = Arc::new(platform.fetch_http_client());
        // The art page borders' pictures are fetched from the same place.
        crate::docx::art_border::set_web_source(asset_base.clone().unwrap_or_default(), http_client.clone());
        crate::render::web_image::set_http_client(http_client.clone());
        let app = Application::with_platform(platform)
            .with_http_client(http_client)
            .with_assets(crate::shell::icons::Assets::new(
                asset_base.unwrap_or_default(),
            ));

        // Deliver browser drag-and-drop File bytes + coordinates through the single editor drop entrypoint (K0230 R10 / #404 A9).
        gpui_kit::web::set_file_drop_handler(|files, position| {
            with_app(|cx| {
                crate::shell::host_editor::with_editor(cx, |editor, window, cx| {
                    editor.handle_web_drop(files, position, window, cx);
                });
            });
        });

        let handle = app.run_embedded(|cx| {
            cx.text_system()
                .add_fonts(vec![Cow::Borrowed(UI_FONT)])
                .expect("failed to load the UI font");
            ibis_formats::mathtype_preview::register_fallback_font(UI_FONT.to_vec());
            // The letters of hi, th, ar and he (K0129 Q3): the browser has no fonts of its own.
            let _ = cx.text_system().add_fonts(crate::ui_fonts::script_fonts());
            super::init(cx);
            Theme::global_mut(cx).font_family = "IBM Plex Sans".into();
            // The blocks of the fonts the page's manifest lists (GitHub issue #157, stage 2): the fonts are known before a document opens, the base block of each comes behind.
            crate::shell::web::load_subset_blocks(cx, Vec::new(), true);
            let blank = initial_file.is_none().then(crate::shell::web::new_kind_of_address).flatten();
            if let Some((name, data)) = initial_file {
                super::open_window_with(cx, move |editor, window, cx| editor.open_web_bytes(name, data, true, window, cx));
            } else {
                super::open_editor(None, None, cx);
            }
            if let Some(kind) = blank {
                crate::shell::app::new_file_in_page(kind, cx);
            }
            // The fonts that can be downloaded, asked about at the first start of a version (セットアップ).
            crate::shell::font_setup_dialog::start(cx);
            // The fonts downloaded with セットアップ (kept in the browser's IndexedDB) are read behind the first drawing, not before it (#157).
            crate::shell::web::load_downloaded_fonts_in_background(cx);
            // The full edition of the variant dictionary kept there too (GitHub issue #257).
            crate::shell::web::load_downloaded_dictionary(cx);
        });
        APPLICATION.with(|app| *app.borrow_mut() = Some(handle));
        Ok(())
    }
}

/// The phone's word that the app goes to the background reaches the documents (`shell::lifecycle`). (Only that phase is passed on: iOS says it is inactive from inside the app's own calls.)
#[cfg(any(target_os = "android", target_os = "ios"))]
fn follow_lifecycle(platform: &dyn gpui_kit::gpui::Platform, cx: &mut App) {
    let app = cx.to_async();
    platform.on_app_lifecycle(Box::new(move |phase| {
        if phase == gpui_kit::gpui::AppLifecyclePhase::Background {
            app.update(|cx| crate::shell::lifecycle::on_phase(phase, cx));
        }
    }));
}

#[cfg(all(target_os = "android", feature = "tls-probe"))]
mod tls_probe;

#[cfg(target_os = "android")]
mod android_entry {
    const UI_FONT: &[u8] = include_bytes!("../fonts/IBMPlexSans-Regular.ttf");

    #[unsafe(no_mangle)]
    pub extern "Rust" fn android_main(android_app: gpui_android::android_activity::AndroidApp) {
        gpui_android::init_logging();
        #[cfg(feature = "tls-probe")]
        crate::tls_probe::start();
        // The safe area and the keyboard's height from one set of insets (`shell::safe_area`; the activity asks for them with `nativeSafeArea`).
        gpui_android::set_safe_area_fn(crate::shell::safe_area::compute);
        super::register_hooks();
        ibis_calc::eval::convert::set_clock(super::clock::calc_clock);
        // How text is read as a number or a date, and how numbers are shown: the setting 地域の設定 (the system's own by default), as the desktop's `main` does (#454 T26).
        crate::shell::region_setting::apply();

        let platform = std::rc::Rc::new(gpui_android::AndroidPlatform::new(android_app));
        let app = super::Application::with_platform(platform.clone())
            .with_assets(crate::shell::icons::Assets::new(""));
        let mut fonts: Vec<std::borrow::Cow<'static, [u8]>> =
            vec![std::borrow::Cow::Borrowed(UI_FONT)];
        fonts.extend(crate::ui_fonts::script_fonts());
        for path in crate::ANDROID_SYSTEM_FONTS {
            if let Ok(bytes) = std::fs::read(path) {
                log::info!("Loaded Android system font: {path} ({} bytes)", bytes.len());
                fonts.push(std::borrow::Cow::Owned(bytes));
            }
        }
        if let Err(err) = app.text_system().add_fonts(fonts) {
            log::error!("Failed to register fonts on Android: {err}");
        }
        crate::export::set_app_text_system(gpui_kit::Platform::text_system(platform.as_ref()));
        let names = app.text_system().all_font_names();
        let ui_font = ["Noto Sans CJK JP", "Noto Sans JP", "IBM Plex Sans"]
            .into_iter()
            .find(|name| names.iter().any(|n| n == name))
            .unwrap_or("IBM Plex Sans")
            .to_string();
        log::info!("Android UI font selected: {ui_font} (total {} families)", names.len());

        let opener: std::rc::Rc<
            std::cell::RefCell<(Option<super::AsyncApp>, Vec<std::path::PathBuf>)>,
        > = Default::default();
        let handed = opener.clone();
        app.on_open_urls(move |urls| {
            let paths: Vec<std::path::PathBuf> =
                urls.iter().filter_map(|u| super::url_path(u)).collect();
            let mut state = handed.borrow_mut();
            match state.0.clone() {
                Some(cx) => {
                    drop(state);
                    cx.update(|cx| {
                        paths
                            .into_iter()
                            .for_each(|p| super::open_path_from_launch(p, cx))
                    });
                }
                None => state.1.extend(paths),
            }
        });
        app.run(move |cx| {
            opener.borrow_mut().0 = Some(cx.to_async());
            super::follow_lifecycle(&*platform, cx);
            let system = cx.to_async();
            platform.on_system_settings_changed(Box::new(move || system.update(crate::shell::lifecycle::on_system_settings_changed)));
            let pending: Vec<std::path::PathBuf> = std::mem::take(&mut opener.borrow_mut().1);
            super::init(cx);
            #[cfg(feature = "tls-probe")]
            crate::tls_probe::follow_commands(cx);
            super::shell::file_watch::start(cx);
            gpui_kit::component::Theme::global_mut(cx).font_family = ui_font.into();
            if let Some((first, rest)) = pending.split_first() {
                super::open_path_from_launch(first.clone(), cx);
                for p in rest {
                    super::open_path_from_launch(p.clone(), cx);
                }
            } else {
                super::open_editor(None, None, cx);
            }
            crate::shell::lifecycle::on_launch(cx);
        });
    }
}

#[cfg(target_os = "ios")]
mod ios_entry {
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::rc::Rc;

    const UI_FONT: &[u8] = include_bytes!("../fonts/IBMPlexSans-Regular.ttf");

    ibis_tls::thread_local! {
        static PLATFORM: RefCell<Option<Rc<gpui_ios::IosPlatform>>> = const { RefCell::new(None) };
        static APP_HANDLE: RefCell<Option<gpui_kit::gpui::ApplicationHandle>> = const { RefCell::new(None) };
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn ibis_ios_start(
        ui_view: *mut c_void,
        logical_width: f32,
        logical_height: f32,
        scale_factor: f32,
    ) {
        if PLATFORM.with(|p| p.borrow().is_some()) {
            return;
        }
        let Some(view) = gpui_ios::make_non_null_view(ui_view) else {
            return;
        };
        super::register_hooks();
        ibis_calc::eval::convert::set_clock(super::clock::calc_clock);
        // How text is read as a number or a date, and how numbers are shown: the setting 地域の設定 (the system's own by default), as the desktop's `main` does (#454 T26).
        crate::shell::region_setting::apply();

        let platform = Rc::new(gpui_ios::IosPlatform::new(
            view,
            logical_width,
            logical_height,
            scale_factor,
        ));
        PLATFORM.with(|p| *p.borrow_mut() = Some(Rc::clone(&platform)));

        let app = super::Application::with_platform(platform.clone())
            .with_assets(crate::shell::icons::Assets::new(""));
        let _ = app.text_system().add_fonts(vec![std::borrow::Cow::Borrowed(UI_FONT)]);
        unsafe extern "C" {
            fn ibis_ios_find_font_path(name: *const std::ffi::c_char) -> *mut std::ffi::c_char;
            fn ibis_ios_free_c_string(ptr: *mut std::ffi::c_char);
        }
        // The system's fonts are mapped, not read (K0066): they are 41 MB (Hiragino, W3 and W6 are two faces of one file), 61 MB (PingFang), 8 MB (SF) and 139 MB (Apple Color Emoji), 144 MB in memory before. A file holding several faces is added once: `add_font_file` registers all its faces.
        let mut added: Vec<String> = Vec::new();
        for font_name in crate::IOS_SYSTEM_FONTS {
            let ptr = unsafe { ibis_ios_find_font_path(font_name.as_ptr()) };
            if !ptr.is_null() {
                let path = unsafe { std::ffi::CStr::from_ptr(ptr) }
                    .to_string_lossy()
                    .into_owned();
                unsafe { ibis_ios_free_c_string(ptr) };
                if added.contains(&path) {
                    continue;
                }
                PLATFORM.with(|p| {
                    if let Some(platform) = p.borrow().as_ref() {
                        let _ = platform.add_font_file(std::path::Path::new(&path));
                    }
                });
                added.push(path);
            }
        }
        let names = app.text_system().all_font_names();
        let ui_font = [
            "Hiragino Sans",
            "Hiragino Kaku Gothic ProN",
            "PingFang SC",
            "IBM Plex Sans",
        ]
        .into_iter()
        .find(|name| names.iter().any(|n| n == name))
        .unwrap_or("IBM Plex Sans")
        .to_string();

        let opener: Rc<RefCell<(Option<super::AsyncApp>, Vec<std::path::PathBuf>)>> =
            Default::default();
        let handed = opener.clone();
        app.on_open_urls(move |urls| {
            let paths: Vec<std::path::PathBuf> =
                urls.iter().filter_map(|u| super::url_path(u)).collect();
            let mut state = handed.borrow_mut();
            match state.0.clone() {
                Some(cx) => {
                    drop(state);
                    cx.update(|cx| {
                        paths
                            .into_iter()
                            .for_each(|p| super::open_path_from_launch(p, cx))
                    });
                }
                None => state.1.extend(paths),
            }
        });

        let handle = app.run_embedded(move |cx| {
            opener.borrow_mut().0 = Some(cx.to_async());
            super::follow_lifecycle(&*platform, cx);
            let pending: Vec<std::path::PathBuf> = std::mem::take(&mut opener.borrow_mut().1);
            super::init(cx);
            super::shell::file_watch::start(cx);
            gpui_kit::component::Theme::global_mut(cx).font_family = ui_font.into();
            if let Some((first, rest)) = pending.split_first() {
                super::open_path_from_launch(first.clone(), cx);
                for p in rest {
                    super::open_path_from_launch(p.clone(), cx);
                }
            } else {
                super::open_editor(None, None, cx);
            }
            crate::shell::lifecycle::on_launch(cx);
        });
        APP_HANDLE.with(|slot| *slot.borrow_mut() = Some(handle));
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn ibis_ios_tick() {
        PLATFORM.with(|p| {
            if let Some(platform) = p.borrow().as_ref() {
                platform.tick();
            }
        });
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn ibis_ios_resize(logical_width: f32, logical_height: f32, scale_factor: f32) {
        PLATFORM.with(|p| {
            if let Some(platform) = p.borrow().as_ref() {
                platform.resize(logical_width, logical_height, scale_factor);
            }
        });
    }

    /// One touch of the screen (`apps/ios/main.m`): `id` tells the fingers apart, `phase` 0 began, 1 moved, 2 ended, 3 cancelled (K0065).
    #[unsafe(no_mangle)]
    pub extern "C" fn ibis_ios_touch(id: u64, phase: u8, x: f32, y: f32) {
        PLATFORM.with(|p| {
            if let Some(platform) = p.borrow().as_ref() {
                platform.touch(id, phase, x, y);
            }
        });
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn ibis_ios_pinch(x: f32, y: f32, delta: f32, phase: u8) {
        PLATFORM.with(|p| {
            if let Some(platform) = p.borrow().as_ref() {
                platform.pinch(x, y, delta, phase);
            }
        });
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn ibis_ios_lifecycle(phase: u8) {
        let phase = match phase {
            0 => gpui_kit::gpui::AppLifecyclePhase::Active,
            1 => gpui_kit::gpui::AppLifecyclePhase::Inactive,
            2 => gpui_kit::gpui::AppLifecyclePhase::Background,
            _ => gpui_kit::gpui::AppLifecyclePhase::Foreground,
        };
        PLATFORM.with(|p| {
            if let Some(platform) = p.borrow().as_ref() {
                platform.lifecycle(phase);
            }
        });
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn ibis_ios_memory_warning() {
        // The pictures of the fixed layout viewer (the one cache of the graphics memory) shed what is not in use at its next frame.
        ibis_office_pdf::cache::warn_memory();
        PLATFORM.with(|p| {
            if let Some(platform) = p.borrow().as_ref() {
                platform.memory_warning();
            }
        });
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod read_guard_tests {
    /// C1 (review 0.8.5): a reader that panics closes that file with an error; the process, and the next read, go on.
    #[test]
    fn a_panicking_reader_becomes_an_open_error() {
        crate::register_hooks();
        let path = std::path::Path::new("panics.xlsx");
        let failed: Result<u8, String> = super::catch_read_panic(path, || panic!("a reader's mistake"));
        assert_eq!(failed.unwrap_err(), crate::shell::i18n::text("file.read-crashed").to_string());
        assert_eq!(super::catch_read_panic(path, || Ok::<u8, String>(7)), Ok(7));
    }
}#[cfg(test)]
#[path = "tests/docx/k0129_fallback_letters_pdf.rs"]
mod docx_k0129_fallback_letters_pdf;
#[cfg(test)]
#[path = "tests/docx/k0129_marks.rs"]
mod docx_k0129_marks;

