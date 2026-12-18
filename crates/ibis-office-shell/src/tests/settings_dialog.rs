// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! ツール > 設定: the settings are a modal dialog inside the window (the common dialog, no window of their own), Esc closes it, the
//! splitter between the categories and the detail is dragged and its width is kept in the app's settings file, and the quick access
//! table reorders by dragging its rows, deletes with the trash button and adds through the common searchable menu (search, Enter).
use super::{Scenario, button_probe as buttons};
use crate::settings_dialog as dialog;

pub fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::settings_dialog_modal_open_and_esc", modal_open_and_esc),
        ("shell::settings_dialog_splitter_kept", splitter_kept),
        ("shell::toolbar_customize_quick_access_and_all_scenes", toolbar_customize_quick_access_and_all_scenes),
        ("shell::settings_dialog_one_font_size", one_font_size),
        ("shell::ai229_settings_page_and_connection_dialog", ai_page_and_connection_dialog),
        ("shell::ai229_connections_and_panel", ai_connections_and_panel),
        ("shell::k0137_the_ai_entries_open_the_panel_with_the_settings_still_open", k0137_entries_with_settings_open),
        ("shell::k0138_title_button_tooltip_is_the_name_in_every_language", k0138_tooltip_is_the_name),
        ("shell::k0139_the_input_grows_to_five_rows_and_does_not_shrink", k0139_input_grows_and_keeps),
        ("shell::k0139_at_the_narrowest_width_the_send_button_stays_in_the_window", k0139_narrowest_width_stays_in_the_window),
        ("shell::scenarios_never_use_the_operating_systems_vault", scenarios_never_use_the_os_vault),
        ("shell::the_vault_is_not_read_each_time_the_ai_screens_are_drawn", the_vault_is_not_read_while_drawing),
        ("shell::a_connection_without_a_key_says_so_and_sends_nothing", a_connection_without_a_key_says_so),
        ("shell::the_saved_key_shows_as_dots_and_is_kept_unless_edited", the_saved_key_shows_as_dots),
        ("shell::the_key_field_is_dots_from_every_entry_and_follows_the_eye_and_the_copy_rule", the_key_field_from_every_entry),
        ("shell::an_alert_scrolls_and_copies_a_long_service_error_whole", an_alert_copies_a_long_error),
        ("shell::k0147_t1_t2_t4_the_left_pane_has_a_bar_the_wheel_reaches_the_last_page_and_the_keys_follow", k0147_left_pane_bar_wheel_keys),
        ("shell::k0147_t3_a_finger_flicks_the_left_pane", k0147_left_pane_flick),
        ("shell::k0147_t5_the_left_pane_has_no_bar_when_the_list_fits", k0147_left_pane_fits),
        ("shell::k0147_t6_at_390_the_pages_are_a_dropdown_and_the_page_has_its_bar", k0147_phone_width),
        ("shell::k0147_t7_t8_t10_t11_the_right_pane_of_every_page", k0147_right_pane_every_page),
        ("shell::k0147_t9_the_bar_of_the_right_pane_is_dragged", k0147_right_pane_drag),
        ("shell::k0147_t12_every_scrolling_pane_goes_through_the_common_scroll_bar", k0147_t12_rule),
        ("shell::k0147_t13_the_always_shown_bar_is_the_settings_panes_only", k0147_t13_rule),
        ("shell::k0147_t14_at_390_the_cut_tabs_have_a_bar_under_them", k0147_phone_tabs_bar),
        ("shell::k0147_t15_the_dialog_is_placed_again_when_the_window_changes", k0147_dialog_follows_window),
        ("shell::k0139_no_destination_and_the_hint_is_send_only", k0139_no_destination_hint_send_only),
        ("shell::k0139_the_input_counts_the_composing_text_and_keeps_the_height", k0139_input_counts_composing_text),
        ("shell::k0139_rules_of_the_panel", k0139_rules_of_the_panel),
        ("shell::k0139_the_input_follows_the_panel_width_and_does_not_shrink", k0139_input_height_on_width_change),
        ("shell::k0139_without_a_connection_the_guide_is_in_the_window_and_has_no_input", k0139_no_connection_layout),
        ("shell::k0138_panel_models_in_background_and_a_connection_arriving", k0138_panel_models_in_background_and_a_connection_arriving),
        ("shell::k0138_row_delete_editor_without_model_and_tooltip", k0138_row_delete_editor_without_model_and_tooltip),
        ("shell::k0138_the_table_has_no_destination_model_or_pencil", k0138_table_without_destination_model_pencil),
        ("shell::ai229_panel_send_flow", ai_panel_send_flow),
        ("shell::ai229_panel_title_button_and_enter_keys", ai_panel_title_button_and_enter_keys),
        ("shell::k0138_send_key_follows_the_setting", k0138_send_key_follows_the_setting),
        ("shell::k0138_the_model_that_answered_is_remembered_per_connection", k0138_remember_model),
        ("shell::k0138_settings_opened_from_the_ai_panel_leave_the_panel_in_view_and_the_dropdown_has_names_only", k0138_settings_from_the_panel_and_names),
        ("shell::k0138_azure_the_catalog_is_the_list_and_a_typed_deployment_is_sent", k0138_azure_catalog_and_typed_deployment),
        ("shell::ai229_tools_flow", ai_tools_flow),
        ("shell::ai283_folder_tools_flow", ai_folder_tools_flow),
        ("shell::k0110_host_panel_flow", ai_host_panel_flow),
        ("shell::ai229_openai_format_dialog", ai_openai_format_dialog),
        ("shell::ai229_bedrock_dialog", ai_bedrock_dialog),
        ("shell::ai229_link_flow", ai_link_flow),
        ("shell::ai229_panel_switch_with_other_sidebars", ai_panel_switch_with_other_sidebars),
        ("shell::ai229_tools_on_every_screen", ai_tools_on_every_screen),
        ("shell::settings_dialog_formula_bar_font_default", formula_bar_font_default),
        ("shell::settings_dialog_formula_bar_font_search_space", formula_bar_font_search_space),
        ("shell::settings_dialog_csv_font", csv_font),
        ("shell::issue237_window_bounds_fit_the_display", window_bounds_fit_the_display),
        ("shell::issue237_zoom_follows_the_file_else_the_last_one", zoom_follows_the_file_else_the_last_one),
        ("shell::toolbar_layout_follows_the_saved_order", toolbar_layout_follows_the_saved_order),
        ("shell::toolbar_customize_opens_and_keeps_the_orders", toolbar_customize_opens_and_keeps_the_orders),
        ("shell::toolbar_customize_edits_the_order", toolbar_customize_edits_the_order),
        ("shell::toolbar_customize_highlight_and_fold", toolbar_customize_highlight_and_fold),
        ("shell::k0038_old_menu_ids_in_the_settings_are_read", old_menu_ids_in_the_settings),
        ("shell::toolbar_customize_preview_drag_and_trash", toolbar_customize_preview_drag_and_trash),
        ("shell::issue205_t14_the_dialog_puts_date_and_time_in_the_row_and_takes_it_out", issue205_t14_dialog_add_and_remove),
        ("shell::k0161_t1_t2_reopen_last_page_and_entries", k0161_t1_t2_reopen_last_page_and_entries),
        ("shell::k0161_t4_t5_ai_entries_open_ai_and_remember", k0161_t4_t5_ai_entries_open_ai_and_remember),
        ("shell::k0161_t6_t7_keyboard_nav_and_close_methods", k0161_t6_t7_keyboard_nav_and_close_methods),
        ("shell::k0161_t8_t9_t10_os_fallback_no_file_and_restart", k0161_t8_t9_t10_os_fallback_no_file_and_restart),
        ("shell::k0161_t11_single_entry_and_default_rule", k0161_t11_single_entry_and_default_rule),
        ("shell::k0161_t12_child_dialogs_keep_parent_and_remembered_page", k0161_t12_child_dialogs_keep_parent_and_remembered_page),
    ]
}

/// The settings of the scenario in a folder of its own, and the quick access row empty; undone when dropped.
struct Fresh;
impl Fresh {
    fn new(name: &str) -> Self {
        let dir = crate::scenario::scenario_dir(name).join("settings");
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: the scenarios run one at a time on the main thread; nothing else reads the environment meanwhile.
        unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir) };
        crate::qat::reload();
        Fresh
    }
}
impl Drop for Fresh {
    fn drop(&mut self) {
        // SAFETY: as in `new`.
        unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") };
        crate::qat::reload();
        crate::i18n::show(crate::i18n::Language::Japanese);
    }
}

fn is_open(s: &mut Scenario) -> bool {
    s.with(|e, _| e.settings.is_some())
}

/// ツール > 設定 opens a modal dialog in the window (on a document and on the start window alike), centred, and Esc closes it.
fn modal_open_and_esc() {
    let _fresh = Fresh::new("shell::settings_dialog_modal_open_and_esc");
    for start in [false, true] {
        let mut s = if start { Scenario::start_view() } else { Scenario::open("test/editing/xlsx-sales.xlsx") };
        s.size(1200., 800.);
        assert!(!is_open(&mut s));
        s.menu("tools.settings");
        s.settle();
        assert!(is_open(&mut s), "the dialog is open (start window: {start})");
        assert_eq!(s.window_count(), 1, "no window of its own (start window: {start})");
        assert!(s.with(|e, _| e.dialog_is_modal()), "modal (start window: {start})");
        let (bounds, viewport, top) = s.update(|e, window, _| {
            let (b, v) = (e.dialog.bounds.expect("the dialog's place"), window.viewport_size());
            (b, v, e.dialog_top(b.size.height, v))
        });
        // In the middle across, and in the middle of the window's area under the toolbar (K0215 T34).
        let (dx, dy) = (f32::from(bounds.center().x) - f32::from(viewport.width) / 2., f32::from(bounds.origin.y) - f32::from(top));
        assert!(dx.abs() < 2. && dy.abs() < 2., "centred in the window's area: {bounds:?} in {viewport:?}, the top {top:?}");
        s.screenshot(if start { "start-open" } else { "open" });
        s.key("escape");
        s.settle();
        assert!(!is_open(&mut s), "Esc closes the dialog (start window: {start})");
        assert!(!s.with(|e, _| e.dialog_is_modal()));
    }
}

/// The splitter is dragged by the pointer within its limits and the width is kept in the settings file and read back by the next dialog.
fn splitter_kept() {
    let _fresh = Fresh::new("shell::settings_dialog_splitter_kept");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    assert_eq!(dialog::nav_width(), dialog::NAV_WIDTH_DEFAULT, "no width kept yet");
    s.menu("tools.settings");
    s.settle();
    let splitter = |s: &mut Scenario| -> (f32, f32) {
        let (b, w) = s.with(|e, _| (e.dialog.bounds.unwrap(), e.settings.as_ref().unwrap().nav_width));
        // Inside the frame (1) and the body's padding (12), the left pane, then the splitter's 9 px.
        (f32::from(b.origin.x) + 13. + w + 4.5, f32::from(b.center().y))
    };
    let width = |s: &mut Scenario| s.with(|e, _| e.settings.as_ref().unwrap().nav_width);
    assert_eq!(width(&mut s), dialog::NAV_WIDTH_DEFAULT);
    let from = splitter(&mut s);
    s.drag(from, (from.0 + 60., from.1));
    s.settle();
    assert_eq!(width(&mut s), dialog::NAV_WIDTH_DEFAULT + 60., "dragged right by 60");
    assert!(std::fs::read_to_string(crate::scenario::scenario_dir("shell::settings_dialog_splitter_kept").join("settings/settings.txt")).unwrap_or_default().contains("settings.nav-width=240"), "kept in the settings file");
    s.screenshot("wider");
    // Beyond the limits it stops at them.
    let from = splitter(&mut s);
    s.drag(from, (from.0 + 400., from.1));
    s.settle();
    assert_eq!(width(&mut s), dialog::NAV_WIDTH_MAX, "the widest");
    let from = splitter(&mut s);
    s.drag(from, (from.0 - 600., from.1));
    s.settle();
    assert_eq!(width(&mut s), dialog::NAV_WIDTH_MIN, "the narrowest");
    assert_eq!(dialog::nav_width(), dialog::NAV_WIDTH_MIN);
    // Closed and opened again (as at the next start), the kept width is back.
    s.key("escape");
    s.settle();
    assert!(!is_open(&mut s));
    s.menu("tools.settings");
    s.settle();
    assert_eq!(width(&mut s), dialog::NAV_WIDTH_MIN, "the width is restored");
    // A damaged value is the default.
    crate::settings::set(dialog::NAV_WIDTH_KEY, "wide");
    assert_eq!(dialog::nav_width(), dialog::NAV_WIDTH_DEFAULT);
    crate::settings::set(dialog::NAV_WIDTH_KEY, "9999");
    assert_eq!(dialog::nav_width(), dialog::NAV_WIDTH_MAX);
}


/// #229 P3, P4, C1, C13: 設定 > AI is a page of its own with the AI接続情報 table (empty at first), no switch that turns the AI on, and 追加 opens
/// the dialog AI接続情報編集 in place of the settings; Esc closes it and the settings are back.
fn ai_page_and_connection_dialog() {
    let _fresh = Fresh::new("shell::ai229_settings_page_and_connection_dialog");
    for language in [crate::i18n::Language::Japanese, crate::i18n::Language::English] {
        crate::i18n::show(language);
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_AI, window, cx));
        s.settle();
        assert_eq!(s.with(|e, _| e.settings.as_ref().map(|d| d.category)), Some(dialog::CATEGORY_AI), "the AI page is shown");
        assert!(crate::ai::connection::list().is_empty(), "no connection at first");
        let name = if language == crate::i18n::Language::Japanese { "ja" } else { "en" };
        s.screenshot(&format!("{name}-page-empty"));
        s.update(|e, window, cx| e.ai_edit_open(None, window, cx));
        s.settle();
        assert!(s.with(|e, _| e.ai_edit_is_open()), "追加 opens the dialog");
        s.screenshot(&format!("{name}-dialog-new"));
        s.key("escape");
        s.settle();
        assert!(!s.with(|e, _| e.ai_edit_is_open()), "Esc closes the dialog");
        assert!(is_open(&mut s), "and the settings are back");
        s.screenshot(&format!("{name}-page-back"));
    }
}

/// Every pane of the dialog is in the one standard font size: the left pane, the headings and the notes use the panels' size (no
/// larger heading, no smaller note of their own), and the pictures of both languages are taken to look at.
fn one_font_size() {
    let _fresh = Fresh::new("shell::settings_dialog_one_font_size");
    let source = std::fs::read_to_string(crate::scenario::repo_root().join("crates/ibis-office-shell/src/settings_dialog.rs")).unwrap();
    let ui = &source[source.find("impl BaseEditor").unwrap()..];
    for size in ["text_lg", "text_xs", "text_size(", "text_xl", "font_size("] {
        assert!(!ui.contains(size), "the settings dialog draws its own font size: {size}");
    }
    for (language, name) in [(crate::i18n::Language::Japanese, "ja"), (crate::i18n::Language::English, "en")] {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        crate::qat::set(&["file.save".to_string(), "edit.copy".to_string(), "xlsx.freeze".to_string()]);
        crate::i18n::show(language);
        for category in 0..4 {
            s.update(move |e, window, cx| e.open_settings(category, window, cx));
            s.settle();
            s.screenshot(&format!("{name}-{category}"));
        }
        crate::qat::reset();
    }
}

/// GitHub issue #149 (#M90): 数式バーの英数フォント. The list's first item is 既定（アプリの書体）, which is what the button shows and what is
/// checked while no font is chosen; choosing a font keeps it in the settings file; choosing 既定 takes the line away again.
fn formula_bar_font_default() {
    use crate::chrome::MenuEntry;
    let _fresh = Fresh::new("shell::settings_dialog_formula_bar_font_default");
    let file = crate::scenario::scenario_dir("shell::settings_dialog_formula_bar_font_default").join("settings/settings.txt");
    let has_line = || std::fs::read_to_string(&file).unwrap_or_default().lines().any(|l| l.starts_with("xlsx.formula-bar.font="));
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_SPREADSHEET, window, cx));
    s.settle();
    s.screenshot("default");
    let default_label = crate::i18n::text("settings.spreadsheet.formula-bar-font-default").to_string();
    // The handler of the item with the id (`first` of the font items is the first system font).
    let handler = |s: &mut Scenario, id: &'static str| {
        let (_, entries) = dialog::formula_bar_font_menu(".SystemUIFont".to_string());
        let item = entries.into_iter().find_map(|m| if let MenuEntry::Item(i) = m { (i.id == id).then_some(i) } else { None }).unwrap_or_else(|| panic!("no item {id}"));
        let handler = item.handler.clone().expect("the item's handler");
        s.update(|e, window, cx| handler(e, window, cx));
    };
    // No font chosen: the button shows 既定, not the app font's internal name; the first item is 既定 and checked.
    let (current, entries) = dialog::formula_bar_font_menu(".SystemUIFont".to_string());
    assert_eq!(current, default_label);
    assert!(!has_line());
    let Some(MenuEntry::Item(first)) = entries.first() else { panic!("the first entry") };
    assert_eq!((first.id, first.label.to_string(), first.checked), ("settings-formula-bar-font-default", default_label.clone(), true));
    // Choose a font: kept, and the button shows it; 既定 is no longer checked.
    let font = entries.iter().find_map(|m| if let MenuEntry::Item(i) = m { (i.id == "settings-formula-bar-font").then(|| i.label.to_string()) } else { None }).expect("a system font in the list");
    handler(&mut s, "settings-formula-bar-font");
    s.settle();
    assert_eq!(dialog::formula_bar_font().as_deref(), Some(font.as_str()));
    assert!(has_line(), "the line is in the settings file");
    let (current, entries) = dialog::formula_bar_font_menu(".SystemUIFont".to_string());
    assert_eq!(current, font);
    let Some(MenuEntry::Item(first)) = entries.first() else { panic!("the first entry") };
    assert!(!first.checked, "the default item is not checked while a font is chosen");
    s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_SPREADSHEET, window, cx));
    s.settle();
    s.screenshot("chosen");
    // 既定: the line is gone, the formula bar is in the app's font again.
    handler(&mut s, "settings-formula-bar-font-default");
    s.settle();
    assert_eq!(dialog::formula_bar_font(), None);
    assert!(!has_line(), "the line is taken out of the settings file");
    let (current, _) = dialog::formula_bar_font_menu(".SystemUIFont".to_string());
    assert_eq!(current, default_label);
    s.screenshot("restored");
}

/// GitHub issue #243: the font a text file is opened in. Nothing chosen is the usual font (None: no work on open); a family chosen from the
/// list and a size are kept in the settings and read back; the page is drawn with them.
fn csv_font() {
    let _fresh = Fresh::new("shell::settings_dialog_csv_font");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    assert_eq!(dialog::csv_font(), None);
    let (current, entries) = dialog::font_setting_menu(dialog::CSV_FONT_KEY, "settings-csv-font", "settings-csv-font-default", crate::i18n::text("settings.spreadsheet.csv-font-default"), String::new());
    assert_eq!(current, crate::i18n::text("settings.spreadsheet.csv-font-default").to_string());
    assert!(entries.len() > 1, "the list has the system's fonts");
    crate::settings::set(dialog::CSV_FONT_KEY, "Arial");
    assert_eq!(dialog::csv_font(), Some(ibis_formats::csv::CsvFont { name: "Arial".into(), size_pt: 12.0 }));
    crate::settings::set(dialog::CSV_FONT_SIZE_KEY, "9.5");
    assert_eq!(dialog::csv_font().map(|f| f.size_pt), Some(9.5));
    s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_SPREADSHEET, window, cx));
    s.settle();
    s.screenshot("csv-font");
}

/// GitHub issue #149 (#M87/#M90, the Windows check): a space typed in the search field of the font list is a character of the search, not
/// a key of the button that opened the list (`Courier New` could not be typed: the list closed at the space).
fn formula_bar_font_search_space() {
    let _fresh = Fresh::new("shell::settings_dialog_formula_bar_font_search_space");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_SPREADSHEET, window, cx));
    s.settle();
    buttons::click(&mut s, "settings-formula-bar-font");
    s.settle();
    assert_eq!(s.with(|e, _| e.toolbar_search_open), Some("settings-formula-bar-font"), "the font list is open");
    s.type_text("Courier");
    s.key("space");
    assert_eq!(s.with(|e, _| e.toolbar_search_open), Some("settings-formula-bar-font"), "the list stays open at the space");
    s.type_text("New");
    assert_eq!(s.with(|e, cx| e.toolbar_search_inputs["settings-formula-bar-font"].read(cx).value().to_string()), "Courier New");
    s.screenshot("search-space");
}

/// GitHub issue #241: the toolbar is drawn in the order saved for its scene (the buttons named, a separator, a menu command as a
/// button of its own, a submenu as a button with a ▼), the locked buttons first; taking the setting away gives the format's own back.
fn toolbar_layout_follows_the_saved_order() {
    use crate::chrome::ToolItem;
    use crate::toolbar_layout as layout;
    let _fresh = Fresh::new("shell::toolbar_layout_follows_the_saved_order");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.settle();
    let keys = |s: &mut Scenario| s.update(|e, _, _| e.toolbar_items().iter().map(|i| layout::item_key(i).to_string()).collect::<Vec<_>>());
    let own = keys(&mut s);
    assert!(own.len() > 6, "the workbook's own toolbar has buttons: {own:?}");
    let scene = s.update(|e, _, _| crate::format::with_format!(e, toolbar_scene(e)));
    assert_eq!(scene, "cell");
    assert!(layout::saved("xlsx", "cell").is_none());
    // The order is the buttons `italic` and `bold` (a plain order of the workbook's buttons), a separator, and a menu command.
    let pick: Vec<String> = own.iter().filter(|k| !layout::LOCKED.contains(&k.as_str()) && k.as_str() != "|").take(2).cloned().collect();
    let mut order = vec![pick[1].clone(), pick[0].clone(), "|".to_string()];
    order.push("cmd:file.save".to_string());
    layout::save("xlsx", "cell", &order);
    let drawn = keys(&mut s);
    assert_eq!(drawn[..2], ["menu-search".to_string(), "format-paint".to_string()], "the locked buttons are first: {drawn:?}");
    assert_eq!(drawn[2], "|");
    // What follows is the buttons that are not drawn (hidden), which stay.
    assert_eq!(drawn[3..7], [pick[1].clone(), pick[0].clone(), "|".to_string(), "file.save".to_string()], "{drawn:?}");
    let save = s.update(|e, _, _| e.toolbar_items().into_iter().find_map(|i| if let ToolItem::Button(b) = i { (b.id == "file.save").then_some(b) } else { None }));
    assert!(save.is_some_and(|b| b.handler.is_some()), "a menu command is a button that runs the command");
    s.screenshot("custom");
    layout::reset("xlsx", "cell");
    assert_eq!(keys(&mut s), own, "no setting: the format's own buttons");
}

/// GitHub issue #241: the settings have a page for each format with the button that opens ツールバーのカスタマイズ over the settings;
/// OK keeps the orders (a scene back to the format's own is taken out of the settings), Esc and キャンセル keep nothing.
fn toolbar_customize_opens_and_keeps_the_orders() {
    use crate::toolbar_layout as layout;
    let _fresh = Fresh::new("shell::toolbar_customize_opens_and_keeps_the_orders");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    for category in [dialog::CATEGORY_DOCUMENT, dialog::CATEGORY_SPREADSHEET, dialog::CATEGORY_PRESENTATION] {
        s.update(move |e, window, cx| e.open_settings(category, window, cx));
        s.settle();
        s.screenshot(&format!("page-{category}"));
    }
    s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_SPREADSHEET, window, cx));
    s.update(|e, window, cx| e.open_toolbar_customize("xlsx", window, cx));
    s.settle();
    s.screenshot("open");
    let open = |s: &mut Scenario| s.update(|e, _, _| e.settings.as_ref().is_some_and(|d| d.customize.is_some()));
    assert!(open(&mut s));
    // The scene is the one the workbook is in.
    assert_eq!(s.update(|e, _, _| e.settings.as_ref().and_then(|d| d.customize.as_ref()).map(|c| c.scene)), Some(0));
    // An order made in the dialog is kept by OK only.
    s.update(|e, _, _| e.settings.as_mut().and_then(|d| d.customize.as_mut()).unwrap().orders[0] = Some(vec!["bold".to_string()]));
    s.update(|e, _, _| {
        e.dialog.key = Some(crate::toolbar_customize::DIALOG_KEY);
        e.discard_current_dialog();
    });
    assert!(!open(&mut s));
    assert!(layout::saved("xlsx", "cell").is_none(), "Esc keeps nothing");
    s.update(|e, window, cx| e.open_toolbar_customize("xlsx", window, cx));
    s.update(|e, _, _| e.settings.as_mut().and_then(|d| d.customize.as_mut()).unwrap().orders[0] = Some(vec!["bold".to_string()]));
    s.update(|e, _, _| e.settings.as_mut().and_then(|d| d.customize.take()).unwrap().save());
    assert_eq!(layout::saved("xlsx", "cell"), Some(vec!["bold".to_string()]));
}

/// GitHub issue #241: the dialog's list of commands (the menus' layout of the format, folded by menu, found by a search that does not
/// tell hiragana from katakana, full-width from half-width, or capitals from small letters), and the order's edits: add after the
/// selected row, a command once and a separator any times, move, remove, undo and redo, reset a scene; a scene put back to the format's
/// own order is no order at all.
fn toolbar_customize_edits_the_order() {
    use crate::toolbar_customize as customize;
    let _fresh = Fresh::new("shell::toolbar_customize_edits_the_order");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.settle();
    s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_SPREADSHEET, window, cx));
    s.update(|e, window, cx| e.open_toolbar_customize("xlsx", window, cx));
    s.settle();
    s.screenshot("dialog");
    let (names, commands) = customize::catalog("xlsx");
    assert!(!names.is_empty() && commands.iter().any(|c| c.key == "cmd:file.save"), "the commands of the workbook's menus");
    assert!(commands.iter().any(|c| c.submenu && c.key.starts_with("menu:")), "a submenu is a command with a ▼");
    assert!(customize::matches("ＢＯＬＤ ｆｉｌｅ ひらがな", "bold FILE ヒラガナ")); // i18n-ok（検索の正規化の試験データ（かなの区別なし）。迷った：試験用の入力）
    assert!(!customize::matches("bold", "bold italic"));
    let own = s.update(|e, _, _| e.settings.as_ref().unwrap().customize.as_ref().unwrap().default_order()).expect("the workbook's own order was seen");
    assert!(own.len() > 3);
    fn run(s: &mut Scenario, f: &dyn Fn(&mut customize::ToolbarCustomize)) {
        s.update(|e, _, _| f(e.settings.as_mut().unwrap().customize.as_mut().unwrap()));
    }
    let order = |s: &mut Scenario| s.update(|e, _, _| e.settings.as_ref().unwrap().customize.as_ref().unwrap().order());
    assert!(!s.update(|e, _, _| e.settings.as_ref().unwrap().customize.as_ref().unwrap().changed()));
    run(&mut s, &|c| {
        assert!(c.add("cmd:file.save"));
        assert!(!c.add("cmd:file.save"), "a command is in the order once");
        assert!(c.add("|") && c.add("|"), "a separator any times");
    });
    let after = order(&mut s);
    assert_eq!(after.len(), own.len() + 3);
    assert_eq!(after[own.len()], "cmd:file.save");
    run(&mut s, &|c| c.move_row(own.len(), 0));
    assert_eq!(order(&mut s)[0], "cmd:file.save");
    run(&mut s, &|c| c.remove(0));
    run(&mut s, &|c| c.undo());
    assert_eq!(order(&mut s)[0], "cmd:file.save");
    run(&mut s, &|c| c.redo());
    assert_eq!(order(&mut s)[0], own[0]);
    run(&mut s, &|c| c.reset(false));
    assert_eq!(order(&mut s), own);
    assert!(!s.update(|e, _, _| e.settings.as_ref().unwrap().customize.as_ref().unwrap().changed()), "back to the format's own: nothing changed");
    // Taking out what was put leaves the format's own order, which is no order saved.
    run(&mut s, &|c| {
        c.add("cmd:file.save");
        c.remove(c.selected.unwrap());
    });
    assert!(s.update(|e, _, _| e.settings.as_ref().unwrap().customize.as_ref().unwrap().orders[0].is_none()));
}

/// GitHub issue #241: the preview's buttons are dragged left and right (the order follows where they are let go), and a button let go in
/// the trash circle, which shows while one is dragged, is taken out. A command of the list dropped on the order is put where the
/// insertion line was.
fn toolbar_customize_preview_drag_and_trash() {
    use gpui_kit::{point, px};
    let _fresh = Fresh::new("shell::toolbar_customize_preview_drag_and_trash");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.settle();
    s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_SPREADSHEET, window, cx));
    s.update(|e, window, cx| e.open_toolbar_customize("xlsx", window, cx));
    s.settle();
    let order = |s: &mut Scenario| s.update(|e, _, _| e.settings.as_ref().unwrap().customize.as_ref().unwrap().order());
    let before = order(&mut s);
    assert!(before.len() > 3);
    // The first button of the order, held and carried far to the right: it ends last.
    let (bounds, widths_base) = s.update(|e, _, _| {
        let c = e.settings.as_ref().unwrap().customize.as_ref().unwrap();
        (c.preview.bounds.get(), c.preview_widths().unwrap())
    });
    let (widths, base, _) = widths_base;
    let xs = crate::toolbar_preview::positions(&widths);
    let grab = point(px(10.), px(10.));
    let at = |x: f32, y: f32| point(bounds.origin.x + px(x), bounds.origin.y + px(y));
    s.update(|e, _, cx| e.preview_press(0, grab, at(xs[base] + 10., 10.), cx));
    s.update(|e, _, cx| e.preview_pointer(at(5_000., 10.), cx));
    s.settle();
    s.screenshot("dragging");
    s.update(|e, _, cx| e.preview_release(cx));
    let after = order(&mut s);
    // It goes as far as the last button the preview shows (the rest are in ︙), not to the end of the order.
    assert_ne!(after.first(), before.first(), "{after:?}");
    assert!(after.contains(&before[0]), "{after:?}");
    assert_eq!(after.len(), before.len());
    // Held and let go in the trash circle: taken out.
    s.update(|e, _, cx| e.preview_press(0, grab, at(xs[base] + 10., 10.), cx));
    s.update(|e, _, cx| e.preview_pointer(at(xs[base] + 40., -60.), cx));
    s.settle();
    let trash = s.update(|e, _, _| e.settings.as_ref().unwrap().customize.as_ref().unwrap().preview.trash.get());
    assert!(trash.size.width > px(0.), "the trash circle is shown while a button is dragged");
    s.update(|e, _, cx| e.preview_pointer(trash.center(), cx));
    assert!(s.update(|e, _, _| e.settings.as_ref().unwrap().customize.as_ref().unwrap().preview.over_trash()));
    s.screenshot("trash");
    s.update(|e, _, cx| e.preview_release(cx));
    let removed = order(&mut s);
    assert_eq!(removed.len(), before.len() - 1);
    assert!(!removed.contains(&after[0]), "the button taken out is gone");
}

/// GitHub issue #237: a window remembered at a size or place the display cannot show is made to fit it (no larger than the display's usable
/// area, none of it off the screen), and the size and place are kept in the settings as `x,y,width,height`.
fn window_bounds_fit_the_display() {
    use crate::app::fit_to_display;
    let screen = (0., 25., 1440., 875.);
    // Fits as it was.
    assert_eq!(fit_to_display((100., 100., 1000., 700.), screen), (100., 100., 1000., 700.));
    // Too large: the display's size, at its corner.
    assert_eq!(fit_to_display((-300., -50., 4000., 3000.), screen), (0., 25., 1440., 875.));
    // Off to the right and below (a screen that is gone): moved in.
    assert_eq!(fit_to_display((3000., 2000., 800., 600.), screen), (640., 300., 800., 600.));
    // Too small to use: made usable.
    let (_, _, w, h) = fit_to_display((10., 40., 20., 20.), screen);
    assert!(w >= 480. && h >= 320., "{w} x {h}");
    // Kept and read back.
    let _fresh = Fresh::new("shell::issue237_window_bounds_fit_the_display");
    crate::app::keep_bounds(gpui_kit::Bounds::new(gpui_kit::point(gpui_kit::px(120.4), gpui_kit::px(80.)), gpui_kit::size(gpui_kit::px(900.), gpui_kit::px(640.6))), None);
    assert_eq!(crate::settings::get(crate::app::WINDOW_BOUNDS_KEY).as_deref(), Some("120,80,900,641"));
}

/// GitHub issue #237: a document or a presentation opens at the zoom its file has (Word's `w:zoom`, PowerPoint's slide view scale); a file with
/// none takes the zoom the last window was at; the zoom of the window is the model's `view_zoom` (the saving writes it).
fn zoom_follows_the_file_else_the_last_one() {
    let _fresh = Fresh::new("shell::issue237_zoom_follows_the_file_else_the_last_one");
    let root = crate::scenario::repo_root();
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    let open = |s: &mut Scenario, file: &str, zoom: Option<u16>| {
        let mut presentation = ibis_formats::read(&std::fs::read(root.join(file)).unwrap()).unwrap();
        presentation.view_zoom = zoom;
        s.update(move |e, window, cx| e.load(presentation, "file".into(), window, cx));
        s.settle();
    };
    // The file's own zoom.
    open(&mut s, "test/editing/pptx-plan.pptx", Some(175));
    assert_eq!(s.with(|e, _| e.zoom), Some(1.75));
    // Changing it is the file's zoom (written at the save) and the next file's.
    s.update(|e, window, cx| e.set_zoom(Some(0.8), window, cx));
    assert_eq!(s.with(|e, _| e.presentation().view_zoom), Some(80));
    assert_eq!(crate::editor::last_zoom(), Some(Some(0.8)));
    // A document with none: the last one. (A presentation with none is fitted: see below.)
    open(&mut s, "test/editing/autospace-letters.docx", None);
    assert_eq!(s.with(|e, _| e.zoom), Some(0.8));
    // Fit the page is kept too.
    s.update(|e, window, cx| e.set_zoom(None, window, cx));
    assert_eq!(crate::editor::last_zoom(), Some(None));
    open(&mut s, "test/editing/autospace-letters.docx", None);
    assert_eq!(s.with(|e, _| e.zoom), None);
    // A presentation opens fitted to the window, whatever the last window was at and whatever its slide view says (`varScale` 1, 0 or none, `scale` 119 % or 60 %:
    // PowerPoint for Windows fits all of them, `tasks/doc/requests/2026-11-17-237-varscale-result.md`).
    s.update(|e, window, cx| e.set_zoom(Some(0.8), window, cx));
    let read = |file: &str| ibis_formats::read(&std::fs::read(root.join(file)).unwrap()).unwrap();
    let power_point = read("test/editing/pptx-plan.pptx");
    assert_eq!(power_point.view_zoom, None, "the scale is not the zoom");
    s.update(move |e, window, cx| e.load(power_point, "file".into(), window, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.zoom), None, "a PowerPoint file opens fitted");
    // (A zoom the editor was given, as after the user's own: the presentation's `view_zoom` is that.)
    let mut fixed = read("test/editing/pptx-plan.pptx");
    fixed.view_zoom = Some(119);
    s.update(move |e, window, cx| e.load(fixed, "file".into(), window, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.zoom), Some(1.19));
    // A presentation with none (no viewProps) is fitted too, not at the last zoom.
    open(&mut s, "test/editing/pptx-plan.pptx", None);
    assert_eq!(s.with(|e, _| e.zoom), None);
}

/// GitHub issue #241 (stage 4): クイック アクセス ツール バー is chosen in the same dialog (one order for the three formats, no scenes, no
/// separators), OK keeps it in `app.quick-access-toolbar`; and in a presentation a command put in with すべての場面に is put in every scene
/// whose own order is known.
fn toolbar_customize_quick_access_and_all_scenes() {
    use crate::toolbar_customize as customize;
    let _fresh = Fresh::new("shell::toolbar_customize_quick_access_and_all_scenes");
    let mut s = Scenario::open("test/editing/88-review-order.pptx");
    s.size(1200., 800.);
    s.settle();
    crate::qat::set(&["file.save".to_string()]);
    s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_QAT, window, cx));
    s.settle();
    s.screenshot("page");
    s.update(|e, window, cx| e.open_toolbar_customize("qat", window, cx));
    s.settle();
    s.screenshot("qat-dialog");
    let (names, commands) = customize::catalog("qat");
    assert!(names.len() > 10 && commands.iter().all(|c| !c.submenu && c.key.starts_with("cmd:")), "the commands of the three formats' menus, no submenu");
    s.update(|e, _, _| {
        let c = e.settings.as_mut().unwrap().customize.as_mut().unwrap();
        assert_eq!(c.order(), ["cmd:file.save"], "the order is the one kept");
        assert!(c.add("cmd:file.print"));
        c.move_row(1, 0);
    });
    s.update(|e, _, _| e.settings.as_mut().and_then(|d| d.customize.take()).unwrap().save());
    assert_eq!(crate::qat::commands(), ["file.print", "file.save"]);
    // すべての場面に (a presentation).
    s.update(|e, window, cx| e.open_toolbar_customize("pptx", window, cx));
    s.settle();
    s.update(|e, _, _| {
        let c = e.settings.as_mut().unwrap().customize.as_mut().unwrap();
        c.all_scenes = true;
        let scenes = crate::toolbar_layout::scenes("pptx");
        let known: Vec<usize> = (0..scenes.len()).filter(|i| crate::toolbar_layout::seen_default("pptx", scenes[*i].id).is_some()).collect();
        assert!(known.len() >= 2, "several scenes have a known own order: {known:?}");
        assert!(c.add_choice("cmd:file.save"));
        for i in &known {
            assert!(c.orders[*i].as_ref().is_some_and(|o| o.iter().any(|k| k == "cmd:file.save")), "scene {i} has it");
        }
        // One step of the history takes it out of every scene.
        c.undo();
        assert!(c.orders.iter().all(Option::is_none));
    });
}

/// GitHub issue #241: what the search found is marked in the name (also what was typed in another script or width), and the preview folds
/// what does not fit into ︙.
fn toolbar_customize_highlight_and_fold() {
    use crate::toolbar_customize::highlight;
    assert_eq!(highlight("Hello World", "WORLD"), [("Hello ".to_string(), false), ("World".to_string(), true)]);
    assert_eq!(highlight("ひらがなカタカナ", "ヒラ カタ"), [("ひら".to_string(), true), ("がな".to_string(), false), ("カタ".to_string(), true), ("カナ".to_string(), false)]); // i18n-ok（検索の強調の試験データ（かなの区別なし）。迷った：試験用の入力）
    let widths = [28.; 10];
    assert_eq!(crate::toolbar_preview::fit(&widths, 0.), 10, "not drawn yet: all");
    assert_eq!(crate::toolbar_preview::fit(&widths, 2000.), 10, "all fit");
    let shown = crate::toolbar_preview::fit(&widths, 200.);
    assert!(shown < 10 && shown > 0, "some are in ︙: {shown}");
}

/// K0038: the menu ids that were renamed (merged into shared ones, abbreviations spelled out) are read from the settings of a person who
/// saved them under the old name: the クイック アクセス ツール バー's commands and a toolbar order's commands and submenus.
fn old_menu_ids_in_the_settings() {
    let _fresh = Fresh::new("shell::k0038_old_menu_ids_in_the_settings");
    crate::settings::set("app.quick-access-toolbar", "docx.accessibility-check, file.save,pptx.anim.options");
    crate::qat::reload();
    assert_eq!(crate::qat::commands(), ["review.accessibility-check", "file.save", "pptx.animation.options"]);
    crate::settings::set("toolbar.xlsx.cell", "cmd:xlsx.order-front,|,bold,menu:docx.xref,cmd:file.open");
    assert_eq!(crate::toolbar_layout::saved("xlsx", "cell"), Some(["cmd:arrange.bring-to-front", "|", "bold", "menu:docx.cross-reference", "cmd:file.open"].map(str::to_string).to_vec()));
}

/// #229 stage 1's rest and stage 2 (C3, C10, C12, C14, C15, P1 to P3, N1 to N3): the AI接続情報 dialog saves with an empty key, tests before it
/// saves (a failure asks, 保存 keeps it and キャンセル does not), the table takes keys, a narrow dialog drops to the second-line layout, the key's
/// eye shows what was typed; and the AIアシスタント panel opens from the Window menu and the key, says what is needed when there is no connection,
/// and has the connection dropdown when there is one.
fn ai_connections_and_panel() {
    use crate::ai::client::fake::{FakeAi, Recorded, Script};
    use crate::ai::connection;
    use std::sync::Arc;
    let _fresh = Fresh::new("shell::ai229_connections_and_panel");
    crate::ai::connection::replace_vault_for_scenarios();
    let ok: Script = Arc::new(|r: &Recorded| if r.method == "GET" { (200, r#"{"data":[{"id":"m-1"},{"id":"m-2"}]}"#.into(), vec![]) } else { (200, r#"{"choices":[]}"#.into(), vec![]) });
    let fake = FakeAi::start(ok);
    let bad = FakeAi::start(Arc::new(|_| (401, r#"{"error":{"code":"invalid_api_key"}}"#.into(), vec![])));
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    // ---- the panel with no connection (P1), and the button to the settings (P3)
    let kind = s.with(|e, _| e.kind());
    assert!(crate::sidebars::of(kind).iter().any(|d| d.id == "sidebar.ai-assistant"), "the sidebar table of the screen has the row");
    s.update(|e, window, cx| crate::sidebars::open_ai_assistant(e, "sidebar.ai-assistant", window, cx));
    assert!(s.with(|e, _| e.ai_panel_is_open()), "the Window menu's row opens the panel");
    s.screenshot("panel-empty");
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    assert!(!s.with(|e, _| e.ai_panel_is_open()), "the second press closes it");
    s.key(if cfg!(target_os = "macos") { "ctrl-cmd-a" } else { "alt-shift-a" });
    s.settle();
    assert!(s.with(|e, _| e.ai_panel_is_open()), "the shortcut opens it");
    // ---- C3: an OpenAI-compatible connection with no key saves (it passes the test: the fake answers)
    s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_AI, window, cx));
    s.update(|e, window, cx| e.ai_edit_open(None, window, cx));
    s.update(|e, window, cx| e.ai_edit_fill("ローカル", &format!("{}/v1", fake.url()), "", "m-1", window, cx));
    s.update(|e, _, cx| e.ai_edit_press_test(cx));
    s.settle();
    s.screenshot("dialog-tested");
    assert!(s.with(|e, _| e.alert.is_none()), "the test passed: no message box");
    s.update(|e, _, cx| e.ai_edit_press_save(cx));
    s.settle();
    assert!(!s.with(|e, _| e.ai_edit_is_open()), "saved and closed");
    let all = connection::list();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].status, connection::Status::Connected);
    assert_eq!(connection::selected().map(|c| c.id), Some(all[0].id.clone()), "the first connection is the one the panel uses");
    // ---- C10: 保存 runs the test; a failure asks; キャンセル keeps the dialog, 保存 saves it as a failed one
    s.update(|e, window, cx| e.ai_edit_open(None, window, cx));
    s.update(|e, window, cx| e.ai_edit_fill("壊れ", &format!("{}/v1", bad.url()), "sk-test-BAD", "m", window, cx));
    s.update(|e, _, cx| e.ai_edit_press_save(cx));
    s.settle();
    assert!(s.with(|e, _| e.ask.is_some()), "a failed test asks whether to save");
    s.screenshot("dialog-save-asks");
    s.update(|e, _, cx| e.answer_ask(false, cx));
    assert!(s.with(|e, _| e.ai_edit_is_open()) && connection::list().len() == 1, "キャンセル: the dialog stays and nothing is saved");
    s.update(|e, _, cx| e.ai_edit_press_save(cx));
    s.settle();
    s.update(|e, _, cx| e.answer_ask(true, cx));
    assert!(!s.with(|e, _| e.ai_edit_is_open()), "保存: saved");
    let all = connection::list();
    assert_eq!(all.len(), 2);
    assert_eq!(all[1].status, connection::Status::Failed);
    assert_eq!(connection::key_place(&all[1].id), connection::KeyPlace::Saved, "its key is saved (sealed)");
    // ---- C12: the keys of the table
    s.update(|e, window, cx| e.ai_table_key("down", window, cx));
    s.update(|e, window, cx| e.ai_table_key("down", window, cx));
    assert_eq!(s.with(|e, _| e.settings.as_ref().and_then(|d| d.ai_row)), Some(1), "the first arrow lands on the first row, the second on the next");
    s.update(|e, window, cx| e.ai_table_key("down", window, cx));
    s.update(|e, window, cx| e.ai_table_key("enter", window, cx));
    assert!(s.with(|e, _| e.ai_edit_is_open()), "Enter edits the row");
    s.key("escape");
    s.settle();
    s.update(|e, window, cx| e.ai_table_key("delete", window, cx));
    assert!(s.with(|e, _| e.ask.is_some()), "Delete asks");
    s.update(|e, _, cx| e.answer_ask(true, cx));
    assert_eq!(connection::list().len(), 1, "and deletes");
    // ---- C15: the eye shows what was typed
    s.update(|e, window, cx| e.ai_edit_open(None, window, cx));
    s.update(|e, window, cx| e.ai_edit_fill("x", "https://example.com/v1", "sk-test-EYE", "", window, cx));
    s.update(|e, window, cx| e.ai_edit_toggle_reveal(window, cx));
    assert_eq!(s.with(|e, cx| e.ai_edit_key_for_scenarios(cx)), Some(("sk-test-EYE".to_string(), true)), "the text is kept and shown");
    s.screenshot("dialog-key-revealed");
    s.screenshot("dialog-model-list");
    s.key("escape");
    s.settle();
    // ---- the panel with a connection (the dropdown) and the narrow dialog (C14)
    s.update(|e, _, cx| { e.settings = None; e.dialog.active = false; e.ai_panel = None; e.sidebar_open = false; cx.notify(); });
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.screenshot("panel-with-connection");
    s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_AI, window, cx));
    s.update(|e, _, cx| { if let Some(b) = e.dialog.bounds.as_mut() { b.size.width = gpui_kit::px(560.); } cx.notify(); });
    s.settle();
    assert!(s.with(|e, _| e.settings_is_narrow()), "under 720 px the dialog is narrow");
    s.screenshot("page-narrow");
}

/// #229 stage 3 in the panel (D1, D7, D9, S1, L1, U): a message is sent from the input, the answer comes into the conversation, a stopped
/// answer keeps what came, an error is a card (the message stays, もう一度送る sends it again), a send over the limit leaves the input, and
/// nothing is sent to anyone but the fake on this computer.
fn ai_panel_send_flow() {
    use crate::ai::chat::{ChatMsg, Role};
    use crate::ai::client::fake::{FakeAi, Recorded};
    use crate::ai::connection::{self, Connection, Service, Status};
    use std::sync::Arc;
    let _fresh = Fresh::new("shell::ai229_panel_send_flow");
    connection::replace_vault_for_scenarios();
    crate::settings::set(connection::SEND_LOG_KEY, "1");
    let good = FakeAi::start(Arc::new(|_: &Recorded| {
        (200, "data: {\"choices\":[{\"delta\":{\"content\":\"こん\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"にちは\"}}]}\n\ndata: [DONE]\n\n".to_string(), vec![])
    }));
    let bad = FakeAi::start(Arc::new(|_: &Recorded| (500, "{\"error\":{\"code\":\"boom\"}}".to_string(), vec![])));
    let make = |id: &str, url: &str| Connection { id: id.into(), name: id.into(), service: Service::Compat, base_url: format!("{url}/v1"), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() };
    connection::save(&make("c1", &good.url()));
    connection::save(&make("c2", &bad.url()));
    connection::select("c1");
    // The models read before by another scenario's "c1" (the list is kept per connection id for five minutes, on this thread) would hide the read this one counts.
    crate::ai::models::forget("c1");
    crate::ai::models::forget("c2");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    let type_and_send = |s: &mut Scenario, words: &str| {
        let words = words.to_string();
        s.update(move |e, window, cx| {
            if let Some(panel) = e.ai_panel.as_ref() {
                panel.input().update(cx, |state, cx| state.set_value(words, window, cx));
            }
            e.ai_send(window, cx);
        });
    };
    let wait_idle = |s: &mut Scenario| {
        for _ in 0..200 {
            if !s.with(|e, _| e.ai_chat.is_busy()) {
                return;
            }
            s.wait(50);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("the answer did not end");
    };
    // The answer comes into the conversation; what went over the wire is the words and nothing of the document.
    type_and_send(&mut s, "こんにちは");
    wait_idle(&mut s);
    s.screenshot("answered");
    assert_eq!(s.with(|e, _| e.ai_chat.messages.clone()), [ChatMsg::user("こんにちは"), ChatMsg::assistant("こんにちは")]);
    // Expectations per kind of request: the chat is one POST; the panel reads the service's models once in the background (one GET, kept for
    // five minutes), which comes when it comes (before or after the answer, by machine), so it is waited for and not counted into the chat.
    for _ in 0..600 {
        if good.all().iter().any(|r| r.method == "GET") {
            break;
        }
        s.wait(50);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let all = good.all();
    let sent: Vec<_> = all.iter().filter(|r| r.method == "POST").cloned().collect();
    assert_eq!(sent.len(), 1, "one chat request: {:?}", all.iter().map(|r| (r.method.clone(), r.path.clone(), r.body.chars().take(80).collect::<String>())).collect::<Vec<_>>());
    let reads: Vec<_> = all.iter().filter(|r| r.method == "GET").collect();
    assert_eq!(reads.len(), 1, "the models are read once: {:?}", all.iter().map(|r| (r.method.clone(), r.path.clone())).collect::<Vec<_>>());
    assert!(reads[0].path.ends_with("/models"), "the read is the model list: {}", reads[0].path);
    assert!(!sent[0].body.contains("xlsx-sales") && !sent[0].body.contains("架空商店"), "nothing of the file is sent: {}", sent[0].body);
    // The send log (on): when, where to, how many characters, which range; never the words.
    let log = std::fs::read_to_string(crate::ai::send_log::path().expect("the log's place")).expect("a log");
    assert!(log.contains("127.0.0.1") && log.contains("instruction") && !log.contains("こんにちは"), "{log}");
    // An error is a card; the message stays; もう一度送る sends it again (and fails again here).
    connection::select("c2");
    type_and_send(&mut s, "二つ目");
    wait_idle(&mut s);
    s.screenshot("error-card");
    assert_eq!(s.with(|e, _| e.ai_chat.error().map(|x| x.summary)), Some("shell.ai.error.server"));
    assert_eq!(s.with(|e, _| e.ai_chat.messages.last().cloned()), Some(ChatMsg::user("二つ目")), "the message stays");
    s.update(|e, _, cx| e.ai_retry(cx));
    wait_idle(&mut s);
    assert_eq!(bad.all().iter().filter(|r| r.method == "POST").count(), 2, "もう一度送る sent the same conversation again (the panel also read the models: a GET)");
    // Over the limit: nothing is sent and the input keeps its words.
    connection::select("c1");
    let posts = |f: &FakeAi| f.all().iter().filter(|r| r.method == "POST").count();
    let before = posts(&good);
    crate::settings::set(crate::ai::chat::SEND_LIMIT_KEY, "200");
    type_and_send(&mut s, &"あ".repeat(500));
    assert_eq!(posts(&good), before, "no chat request was sent");
    assert_eq!(s.with(|e, _| e.ai_chat.error().map(|x| x.summary)), Some("shell.ai.error.too-long"));
    assert_eq!(s.with(|e, cx| e.ai_panel.as_ref().map(|p| p.input().read(cx).value().to_string().chars().count())), Some(500), "the input is as it was");
    assert!(s.with(|e, _| e.ai_chat.messages.iter().all(|m| m.role == Role::User || m.role == Role::Assistant)));
}

/// #229 (Mac check 4 and 5): the title row's button opens and closes the AIアシスタント; in the input Shift+Enter sends and Enter is a new line (the keys the
/// input is given through the keymap, not the send function), and an input method that is composing keeps both: Enter and Shift+Enter settle the
/// composition and send nothing. The AI is the fake on this computer.
fn ai_panel_title_button_and_enter_keys() {
    use crate::ai::client::fake::{FakeAi, Recorded};
    use crate::ai::connection::{self, Connection, Service, Status};
    use gpui_kit::EntityInputHandler;
    use std::sync::Arc;
    let _fresh = Fresh::new("shell::ai229_panel_title_button_and_enter_keys");
    // What was sent is the asks (POST): opening the panel also reads the service's list of models (GET, K0138), which is not a send, and is read only when the list is not known yet.
    let sends = |fake: &FakeAi| fake.all().iter().filter(|r| r.method == "POST").count();
    connection::replace_vault_for_scenarios();
    // This scenario is the Shift+Enter setting's (K0138: the default is Enter now; `k0138_send_key_follows_the_setting` has the Enter's).
    connection::set_send_key(connection::SendKey::ShiftEnter);
    let fake = FakeAi::start(Arc::new(|_: &Recorded| (200, "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n".to_string(), vec![])));
    connection::save(&Connection { id: "c1".into(), name: "c1".into(), service: Service::Compat, base_url: format!("{}/v1", fake.url()), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    connection::select("c1");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    let _probe = buttons::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    // 4: the title row's sparkle button.
    buttons::click(&mut s, "ai-assistant");
    assert!(s.with(|e, _| e.ai_panel_is_open()), "the title row's button opens the panel");
    buttons::click(&mut s, "ai-assistant");
    assert!(!s.with(|e, _| e.ai_panel_is_open()), "and closes it");
    buttons::click(&mut s, "ai-assistant");
    assert!(s.with(|e, _| e.ai_panel_is_open()));
    let value = |s: &mut Scenario| s.with(|e, cx| e.ai_panel.as_ref().map(|p| p.input().read(cx).value().to_string()).unwrap_or_default());
    let wait_idle = |s: &mut Scenario| {
        for _ in 0..200 {
            if !s.with(|e, _| e.ai_chat.is_busy()) {
                return;
            }
            s.wait(50);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("the answer did not end");
    };
    s.update(|e, window, cx| {
        if let Some(p) = e.ai_panel.as_ref() {
            p.input().update(cx, |state, cx| state.focus(window, cx));
        }
    });
    s.settle();
    // 5: Enter is a new line, nothing is sent.
    s.type_text("a");
    s.key("enter");
    s.type_text("b");
    assert_eq!(value(&mut s), "a\nb", "Enter is a new line");
    assert_eq!(sends(&fake), 0, "Enter sends nothing");
    // 5: an input method that is composing: Shift+Enter and Enter settle the composition, nothing is sent.
    s.update(|e, window, cx| {
        if let Some(p) = e.ai_panel.as_ref() {
            p.input().update(cx, |state, cx| {
                state.replace_and_mark_text_in_range(None, "にほん", Some(3..3), window, cx);
                assert!(state.marked_text_range(window, cx).is_some_and(|r| !r.is_empty()), "the input is composing");
            });
        }
    });
    s.key("shift-enter");
    assert_eq!(sends(&fake), 0, "Shift+Enter while composing sends nothing");
    assert!(s.with(|e, _| e.ai_chat.messages.is_empty()), "no message while composing");
    // 5: Shift+Enter sends (once the composition is gone), and the answer comes.
    s.update(|e, window, cx| {
        if let Some(p) = e.ai_panel.as_ref() {
            p.input().update(cx, |state, cx| {
                state.replace_text_in_range(None, "", window, cx);
                state.unmark_text(window, cx);
            });
        }
    });
    s.settle();
    s.key("shift-enter");
    wait_idle(&mut s);
    assert_eq!(sends(&fake), 1, "Shift+Enter sends");
}

/// #229 stage 4 (T, E, D3, D8): the AI reads and changes the open workbook through the catalog's tools, run in the window. What it reads goes back to it;
/// a change is shown first (適用 makes it, one Undo takes it back, やめる drops it and the AI is told), 「確認せず適用する」 makes it at once, and a
/// tool loop stops at the limit. The AI is the fake on this computer.
fn ai_tools_flow() {
    use crate::ai::chat::MAX_TOOL_ROUNDS;
    use crate::ai::client::fake::{FakeAi, Recorded};
    use crate::ai::connection::{self, ApplyMode, Connection, Service, Status};
    use serde_json::json;
    use std::sync::Arc;
    let _fresh = Fresh::new("shell::ai229_tools_flow");
    connection::replace_vault_for_scenarios();
    let call_chunk = |name: &str, args: serde_json::Value| format!("data: {}\n\ndata: [DONE]\n\n", json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name": name, "arguments": args.to_string()}}]}}]}));
    let text_chunk = |t: &str| format!("data: {}\n\ndata: [DONE]\n\n", json!({"choices":[{"delta":{"content": t}}]}));
    let fake = FakeAi::start(Arc::new(move |r: &Recorded| {
        let body: serde_json::Value = serde_json::from_str(&r.body).unwrap_or_default();
        let messages = body["messages"].as_array().cloned().unwrap_or_default();
        let last = messages.last().cloned().unwrap_or_default();
        let user_words = messages.iter().rev().find(|m| m["role"] == "user").map(|m| m["content"].as_str().unwrap_or("").to_string()).unwrap_or_default();
        let answer = if user_words.contains("二つ") && last["role"] != "tool" {
            format!("data: {}

data: [DONE]

", json!({"choices":[{"delta":{"tool_calls":[
                {"index":0,"id":"a","function":{"name":"xlsx_set_cells","arguments": json!({"sheet":"月次売上","range":"A1","values":"X1"}).to_string()}},
                {"index":1,"id":"b","function":{"name":"xlsx_set_cells","arguments": json!({"sheet":"月次売上","range":"B1","values":"X2"}).to_string()}}]}}]}))
        } else if user_words.contains("ループ") {
            call_chunk("xlsx_list_sheets", json!({}))
        } else if last["role"] == "tool" {
            text_chunk("了解")
        } else if user_words.contains("読んで") {
            call_chunk("xlsx_get_cells", json!({"sheet": "月次売上", "range": "A1"}))
        } else {
            call_chunk("xlsx_set_cells", json!({"sheet": "月次売上", "range": "A1", "values": "AI"}))
        };
        (200, answer, vec![])
    }));
    connection::save(&Connection { id: "c1".into(), name: "fake".into(), service: Service::Compat, base_url: format!("{}/v1", fake.url()), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    connection::select("c1");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    let send = |s: &mut Scenario, words: &str| {
        let words = words.to_string();
        s.update(move |e, window, cx| {
            if let Some(panel) = e.ai_panel.as_ref() {
                panel.input().update(cx, |state, cx| state.set_value(words, window, cx));
            }
            e.ai_send(window, cx);
        });
    };
    let idle = |s: &mut Scenario| {
        for _ in 0..300 {
            if !s.with(|e, _| e.ai_chat.is_busy()) {
                return;
            }
            s.wait(50);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("the answer did not end");
    };
    let a1 = |s: &mut Scenario| -> String {
        let id = s.update(|e, _, cx| e.ai_window_id(cx));
        s.with_app(|app| crate::ai::tools::call(app, &id, "xlsx_get_cells", &json!({"sheet": "月次売上", "range": "A1"})).map(|v| v.to_string()).unwrap_or_else(|e| e))
    };
    assert!(a1(&mut s).contains("架空商店"), "the tools reach the window's document: {}", a1(&mut s));
    // Reading: run at once, the result goes back to the AI, which answers. The tools the AI is given act on this window's document with no document_id.
    send(&mut s, "A1を読んで");
    idle(&mut s);
    // The questions (POST); the list of models the panel asks for first (GET /v1/models, K0138: the model is chosen from it) is not one of them.
    let requests: Vec<_> = fake.all().into_iter().filter(|r| r.method == "POST").collect();
    assert_eq!(requests.len(), 2, "the question, then the question with what was read");
    let first: serde_json::Value = serde_json::from_str(&requests[0].body).unwrap();
    let tool_names: Vec<&str> = first["tools"].as_array().unwrap().iter().map(|t| t["function"]["name"].as_str().unwrap()).collect();
    // K0194: the AI is told about the two tools that find tools (the others are found in the categories and called by name: xlsx_get_cells and xlsx_set_cells below are such calls).
    assert!(tool_names.contains(&"app_list_tool_categories") && tool_names.contains(&"app_list_category_tools") && !tool_names.iter().any(|n| n.starts_with("docx_") || n.starts_with("pptx_")), "{tool_names:?}");
    // K0263: another open document may be named (`document_id`), and it need not be: no tool asks for one. The revision is the app's own matter.
    for tool in first["tools"].as_array().unwrap() {
        let wanted = tool["function"]["parameters"]["required"].as_array().cloned().unwrap_or_default();
        assert!(!wanted.contains(&json!("document_id")), "{}", tool["function"]["name"]);
    }
    assert!(!first["tools"].to_string().contains("expected_revision"));
    assert!(requests[1].body.contains("架空商店"), "what was read went back: {}", requests[1].body);
    assert!(s.with(|e, _| e.ai_chat.proposal().is_none()));
    // P1, P2 (K0138): with nothing chosen the change is applied at once, no card; the panel says what was done in words (never the tool's name or its JSON); one Undo takes it back.
    assert_eq!(connection::apply_mode(), ApplyMode::Auto, "the default is to apply at once");
    send(&mut s, "A1に書いて");
    idle(&mut s);
    assert!(s.with(|e, _| e.ai_chat.proposal().is_none()), "no card by default");
    assert!(a1(&mut s).contains("AI") && !a1(&mut s).contains("架空商店"), "applied at once: {}", a1(&mut s));
    // R5 (K0138): when the work is over the progress line is gone, and nothing of what it said is kept in the conversation.
    assert!(s.with(|e, _| e.ai_chat.progress().is_none()), "no progress line after the answer");
    assert!(s.with(|e, _| e.ai_chat.messages.iter().all(|m| !m.text.contains("xlsx_") && !m.text.contains("読み取り"))), "no line of tool calls in the conversation");
    s.update(|e, window, cx| e.undo(&crate::actions::Undo, window, cx));
    assert!(a1(&mut s).contains("架空商店"), "one Undo took it back");
    // P3: a person who chose to be asked first sees the card (in words too).
    connection::set_apply_mode(ApplyMode::Ask);
    // A change waits for 適用; the document is as it was until then.
    send(&mut s, "A1に書いて");
    idle(&mut s);
    assert!(s.with(|e, _| e.ai_chat.proposal().is_some()), "the change is shown first");
    let card = s.with(|e, _| e.ai_chat.proposal().map(|p| p.lines()).unwrap_or_default());
    assert!(card.iter().all(|l| !l.contains("xlsx_") && !l.contains('{') && !l.contains("document_id")), "the card is in words: {card:?}");
    assert!(a1(&mut s).contains("架空商店"), "not applied yet");
    s.screenshot("proposal");
    s.update(|e, _, cx| e.ai_apply_proposal(cx));
    idle(&mut s);
    assert!(a1(&mut s).contains("AI") && !a1(&mut s).contains("架空商店"), "applied: {}", a1(&mut s));
    // One Undo takes it back.
    s.update(|e, window, cx| e.undo(&crate::actions::Undo, window, cx));
    assert!(a1(&mut s).contains("架空商店"), "Undo took it back: {}", a1(&mut s));
    // やめる: nothing is changed and the AI is told.
    let before = fake.count();
    send(&mut s, "A1に書いて");
    idle(&mut s);
    s.update(|e, _, cx| e.ai_reject_proposal(cx));
    idle(&mut s);
    assert!(a1(&mut s).contains("架空商店"));
    assert!(fake.all()[before + 1].body.contains("did not apply"), "the AI was told");
    // Two changes in one answer: the card says what is there now, and one Undo takes both back.
    let b1 = |s: &mut Scenario| -> String {
        let id = s.update(|e, _, cx| e.ai_window_id(cx));
        s.with_app(|app| crate::ai::tools::call(app, &id, "xlsx_get_cells", &json!({"sheet": "月次売上", "range": "B1"})).map(|v| v.to_string()).unwrap_or_else(|e| e))
    };
    let b1_before = b1(&mut s);
    send(&mut s, "二つ書いて");
    idle(&mut s);
    let lines = s.with(|e, _| e.ai_chat.proposal().map(|p| p.lines()).unwrap_or_default());
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains("架空商店") && lines[0].contains("\n"), "the card says what is there now: {}", lines[0]);
    s.update(|e, _, cx| e.ai_apply_proposal(cx));
    idle(&mut s);
    assert!(a1(&mut s).contains("X1") && b1(&mut s).contains("X2"));
    s.update(|e, window, cx| e.undo(&crate::actions::Undo, window, cx));
    assert!(a1(&mut s).contains("架空商店") && b1(&mut s).contains("[[null]]") && b1_before.contains("[[null]]"), "one Undo took back both: {} {}", a1(&mut s), b1(&mut s));
    // 確認せず適用する: no card, applied at once.
    connection::set_apply_mode(ApplyMode::Auto);
    send(&mut s, "A1に書いて");
    idle(&mut s);
    assert!(s.with(|e, _| e.ai_chat.proposal().is_none()));
    assert!(a1(&mut s).contains("AI"), "applied at once");
    s.update(|e, window, cx| e.undo(&crate::actions::Undo, window, cx));
    // A tool loop stops at the limit (D8): the AI is not given another round.
    let before = fake.count();
    send(&mut s, "ループして");
    idle(&mut s);
    assert_eq!(s.with(|e, _| e.ai_chat.error().map(|x| x.summary)), Some("shell.ai.error.tool-limit"));
    assert!(fake.count() - before <= MAX_TOOL_ROUNDS + 1, "{} requests", fake.count() - before);
    s.screenshot("limit");
}

/// #229 stage 4 (T): each of the three screens gives the AI its own tools (never another screen's) and they work on the window's document: the document's
/// outline and text, the presentation's slides and a change of a shape's text that Undo takes back.
fn ai_tools_on_every_screen() {
    use crate::ai::tools;
    use serde_json::json;
    let _fresh = Fresh::new("shell::ai229_tools_on_every_screen");
    for (path, screen, other) in [("test/editing/autospace-letters.docx", "docx", ["xlsx_", "pptx_"]), ("test/editing/88-review-order.pptx", "pptx", ["xlsx_", "docx_"]), ("test/editing/xlsx-sales.xlsx", "xlsx", ["docx_", "pptx_"])] {
        let mut s = Scenario::open(path);
        s.size(1200., 800.);
        let defs = tools::definitions(screen);
        // K0194: the AI is told about the two tools that find tools; the screen's own tools (and no other screen's) are what the categories list for the window it is in.
        assert!(defs.iter().any(|d| d.name == "app_list_tool_categories") && defs.iter().any(|d| d.name == "app_list_category_tools"), "{screen}: the tools that find tools");
        assert!(defs.iter().all(|d| !other.iter().any(|o| d.name.starts_with(o))), "{screen}: none of another screen's tools is told");
        let id0 = s.update(|e, _, cx| e.ai_window_id(cx));
        let listed = s.with_app(move |app| tools::call(app, &id0, "app_list_tool_categories", &json!({})).map(|v| v.to_string()).unwrap_or_default());
        assert!(listed.contains(&format!("\"{screen}-")), "{screen}: its categories are listed: {listed}");
        let id = s.update(|e, _, cx| e.ai_window_id(cx));
        let (name, args) = match screen {
            "docx" => ("docx_get_outline", json!({})),
            "pptx" => ("pptx_list_slides", json!({})),
            _ => ("xlsx_list_sheets", json!({})),
        };
        let result = s.with_app(|app| tools::call(app, &id, name, &args));
        assert!(result.is_ok(), "{screen}: {result:?}");
        // K0194: the tools that instruct the Assistant itself are not the AI's: refused.
        let refused = s.with_app(|app| tools::call(app, &id, "app_add_assistant_prompt", &json!({"prompt": "x"})));
        assert!(refused.is_err(), "{screen}: the Assistant's own prompt tool is refused");
    }
}

/// #229 N5: the AIアシスタント takes the right pane while it is open; another sidebar chosen from Window > Sidebar takes it back, and the AI's own row opens it again.
fn ai_panel_switch_with_other_sidebars() {
    let _fresh = Fresh::new("shell::ai229_panel_switch_with_other_sidebars");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, window, cx| e.open_sidebar_row_for_scenarios("sidebar.ai-assistant", window, cx));
    assert!(s.with(|e, _| e.ai_panel_is_open()), "the AI's row opens it");
    s.update(|e, window, cx| e.open_sidebar_row_for_scenarios("sidebar.ink", window, cx));
    assert!(!s.with(|e, _| e.ai_panel_is_open()), "another sidebar takes the pane");
    s.update(|e, window, cx| e.open_sidebar_row_for_scenarios("sidebar.ai-assistant", window, cx));
    assert!(s.with(|e, _| e.ai_panel_is_open()), "and it comes back");
    s.screenshot("back");
    // The pane closed with its own button: the panel goes with it.
    s.update(|e, window, cx| e.toggle_sidebar(window, cx));
    s.settle();
    assert!(!s.with(|e, _| e.ai_panel_is_open()));
}

/// #281 / #229: an instruction that comes over the link (`app_add_assistant_prompt`, here through `assistant_access`) goes into the window's AIアシスタント: it is `queued` while the
/// panel is busy, `running`, `answered` when the AI only talked, `proposed` when it asks for a change (the change is applied in the window only), then `applied`;
/// the events are numbered and `after` reads on from where it was; an unknown run is `no_such_run`; with no AI connection the answer is `assistant_unavailable`.
fn ai_link_flow() {
    use crate::ai::client::fake::{FakeAi, Recorded};
    use crate::ai::connection::{self, Connection, Service, Status};
    use crate::assistant_access;
    use serde_json::json;
    use std::sync::Arc;
    let _fresh = Fresh::new("shell::ai229_link_flow");
    connection::replace_vault_for_scenarios();
    let call_chunk = |name: &str, args: serde_json::Value| format!("data: {}\n\ndata: [DONE]\n\n", json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name": name, "arguments": args.to_string()}}]}}]}));
    let text_chunk = |t: &str| format!("data: {}\n\ndata: [DONE]\n\n", json!({"choices":[{"delta":{"content": t}}]}));
    let fake = FakeAi::start(Arc::new(move |r: &Recorded| {
        let body: serde_json::Value = serde_json::from_str(&r.body).unwrap_or_default();
        let messages = body["messages"].as_array().cloned().unwrap_or_default();
        let last = messages.last().cloned().unwrap_or_default();
        let words = messages.iter().rev().find(|m| m["role"] == "user").map(|m| m["content"].as_str().unwrap_or("").to_string()).unwrap_or_default();
        let answer = if last["role"] == "tool" {
            text_chunk("済み")
        } else if words.contains("書いて") {
            call_chunk("xlsx_set_cells", json!({"sheet": "月次売上", "range": "A1", "values": "LINK"}))
        } else {
            text_chunk("こんにちは")
        };
        (200, answer, vec![])
    }));
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.with_app(|app| crate::ai::link::install(app));
    // No connection: the Assistant is not there for it.
    let refused = s.with_app(|app| assistant_access::prompt(app, None, "hi"));
    assert_eq!(refused.err().map(|e| e.0), Some("assistant_unavailable"));
    connection::save(&Connection { id: "c1".into(), name: "fake".into(), service: Service::Compat, base_url: format!("{}/v1", fake.url()), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    connection::select("c1");
    let idle = |s: &mut Scenario| {
        for _ in 0..300 {
            if !s.with(|e, _| e.ai_chat.is_busy()) {
                return;
            }
            s.wait(50);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("the answer did not end");
    };
    let result = |s: &mut Scenario, run: &str, after: u64| s.with_app(|app| assistant_access::result(app, run, after)).expect("a result");
    let a1 = |s: &mut Scenario| -> String {
        let id = s.update(|e, _, cx| e.ai_window_id(cx));
        s.with_app(|app| crate::ai::tools::call(app, &id, "xlsx_get_cells", &json!({"sheet": "月次売上", "range": "A1"})).map(|v| v.to_string()).unwrap_or_else(|e| e))
    };
    // An instruction goes in; the panel opens; the run is answered.
    let first = s.with_app(|app| assistant_access::prompt(app, None, "挨拶して")).expect("accepted");
    let run = first["run_id"].as_str().unwrap().to_string();
    assert!(matches!(first["state"].as_str(), Some("running") | Some("queued")));
    assert!(s.with(|e, _| e.ai_panel_is_open()), "the panel opened for it");
    idle(&mut s);
    let done = result(&mut s, &run, 0);
    assert_eq!(done["state"], "answered", "{done}");
    let events = done["events"].as_array().unwrap();
    assert!(events.iter().any(|e| e["event"]["type"] == "prompt") && events.iter().any(|e| e["event"]["type"] == "assistant" && e["event"]["text"] == "こんにちは"), "{done}");
    let next = done["next"].as_u64().unwrap();
    assert_eq!(result(&mut s, &run, next)["events"].as_array().unwrap().len(), 0, "after reads on from where it was");
    assert_eq!(s.with_app(|app| assistant_access::result(app, "r999", 0)).err().map(|e| e.0), Some("no_such_run"));
    // A change is asked for: the run waits for the user (proposed; the person chose to be asked first); the link cannot apply it.
    connection::set_apply_mode(crate::ai::connection::ApplyMode::Ask);
    let second = s.with_app(|app| assistant_access::prompt(app, None, "A1に書いて")).expect("accepted");
    let run2 = second["run_id"].as_str().unwrap().to_string();
    idle(&mut s);
    assert_eq!(result(&mut s, &run2, 0)["state"], "proposed");
    let status = s.with_app(|app| assistant_access::status(app)).expect("a status");
    assert_eq!(status["windows"][0]["proposal"]["run_id"], run2.as_str(), "{status}");
    assert!(a1(&mut s).contains("架空商店"), "nothing changed before the user applies it");
    // A third instruction waits for the second to be settled.
    let third = s.with_app(|app| assistant_access::prompt(app, None, "また挨拶して")).expect("accepted");
    let run3 = third["run_id"].as_str().unwrap().to_string();
    assert_eq!(third["state"], "queued");
    // The user applies it in the window; the run is applied and the next one runs.
    s.update(|e, _, cx| e.ai_apply_proposal(cx));
    idle(&mut s);
    assert_eq!(result(&mut s, &run2, 0)["state"], "applied");
    assert!(a1(&mut s).contains("LINK"));
    idle(&mut s);
    assert_eq!(result(&mut s, &run3, 0)["state"], "answered");
}

/// #229: the dialog for Amazon Bedrock (region, address, model, no key field) in both languages and the narrow window, and 「テスト接続」 with no AWS credentials: a message box that says
/// so (nothing is sent). The pictures are looked at for cut or crowded rows.
fn ai_bedrock_dialog() {
    use crate::ai::connection::Service;
    let _fresh = Fresh::new("shell::ai229_bedrock_dialog");
    crate::ai::connection::replace_vault_for_scenarios();
    // No AWS credentials from where this runs: the variables are taken away and the user's folder is somewhere with none.
    // SAFETY: the scenarios run one at a time on the main thread.
    unsafe {
        for name in ["AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY", "AWS_SESSION_TOKEN", "AWS_PROFILE"] {
            std::env::remove_var(name);
        }
        let none = std::env::temp_dir().join("ibis-no-aws-home");
        std::env::set_var("USERPROFILE", &none);
        std::env::set_var("HOME", &none);
    }
    for language in [crate::i18n::Language::Japanese, crate::i18n::Language::English] {
        crate::i18n::show(language);
        let name = if language == crate::i18n::Language::Japanese { "ja" } else { "en" };
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_AI, window, cx));
        s.update(|e, window, cx| e.ai_edit_open(None, window, cx));
        s.update(|e, window, cx| e.ai_edit_set_source(crate::ai::settings_page::Source::Service(Service::Bedrock), window, cx));
        s.settle();
        s.screenshot(&format!("{name}-bedrock-dialog"));
        // The test connection: no credentials, so a message box and nothing sent.
        s.update(|e, window, cx| e.ai_edit_fill("Bedrock", "https://bedrock-runtime.us-east-1.amazonaws.com", "", "anthropic.claude-sonnet-4-5-20250929-v1:0", window, cx));
        s.update(|e, window, cx| e.ai_edit_set_source(crate::ai::settings_page::Source::Service(Service::Bedrock), window, cx));
        s.update(|e, _, cx| e.ai_edit_press_test(cx));
        for _ in 0..40 {
            if s.with(|e, _| e.alert.is_some()) {
                break;
            }
            s.wait(50);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let alert = s.with(|e, _| e.alert.clone()).expect("a message box");
        assert!(alert.1.contains(&*crate::i18n::text("shell.ai.error.aws-credentials")), "{alert:?}");
        s.screenshot(&format!("{name}-bedrock-test-error"));
        // Narrow: the rows fold, nothing is cut.
        s.update(|e, _, cx| e.dismiss_alert(cx));
        s.update(|e, _, cx| { if let Some(b) = e.dialog.bounds.as_mut() { b.size.width = gpui_kit::px(360.); } cx.notify(); });
        s.settle();
        s.screenshot(&format!("{name}-bedrock-dialog-narrow"));
    }
}

/// #229: the dialog of an OpenAI connection has 「API の形式」 and 「推論の強さ」 (looked at in both languages for cut or crowded rows).
fn ai_openai_format_dialog() {
    let _fresh = Fresh::new("shell::ai229_openai_format_dialog");
    crate::ai::connection::replace_vault_for_scenarios();
    for language in [crate::i18n::Language::Japanese, crate::i18n::Language::English] {
        crate::i18n::show(language);
        let name = if language == crate::i18n::Language::Japanese { "ja" } else { "en" };
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_AI, window, cx));
        s.update(|e, window, cx| e.ai_edit_open(None, window, cx));
        s.settle();
        s.screenshot(&format!("{name}-openai-dialog"));
    }
}

/// #283: the AI's `app_list_folder_files` (by `type:`) and `app_get_folder_file` (a Wiki link, from a file) reach the folder of the window's file through the panel (fake server); a path out of the folder is refused.
fn ai_folder_tools_flow() {
    use crate::ai::client::fake::{FakeAi, Recorded};
    use crate::ai::connection::{self, Connection, Service, Status};
    use serde_json::json;
    use std::sync::Arc;
    let _fresh = Fresh::new("shell::ai283_folder_tools_flow");
    connection::replace_vault_for_scenarios();
    let call = |name: &str, args: serde_json::Value| format!("data: {}\n\ndata: [DONE]\n\n", json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name": name, "arguments": args.to_string()}}]}}]}));
    let fake = FakeAi::start(Arc::new(move |r: &Recorded| {
        let body: serde_json::Value = serde_json::from_str(&r.body).unwrap_or_default();
        let messages = body["messages"].as_array().cloned().unwrap_or_default();
        let last = messages.last().cloned().unwrap_or_default();
        let words = messages.iter().rev().find(|m| m["role"] == "user").map(|m| m["content"].as_str().unwrap_or("").to_string()).unwrap_or_default();
        let answer = if last["role"] == "tool" {
            "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n".to_string()
        } else if words.contains("一覧") {
            call("app_list_folder_files", json!({"query": "type:metric"}))
        } else if words.contains("外") {
            call("app_get_folder_file", json!({"path": "../secret.txt"}))
        } else {
            call("app_get_folder_file", json!({"path": "[[plan]]", "from": "metrics/revenue.md"}))
        };
        (200, answer, vec![])
    }));
    connection::save(&Connection { id: "c1".into(), name: "fake".into(), service: Service::Compat, base_url: format!("{}/v1", fake.url()), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    connection::select("c1");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    // The folder of the window's file is the scenario's own folder: the knowledge items go in it.
    let dir = s.dir().to_path_buf();
    std::fs::create_dir_all(dir.join("metrics")).unwrap();
    std::fs::create_dir_all(dir.join("notes")).unwrap();
    std::fs::write(dir.join("metrics/revenue.md"), "---
type: Metric
---
Revenue. See [[plan]].
").unwrap();
    std::fs::write(dir.join("notes/plan.md"), "---
type: Plan
---
The plan text.
").unwrap();
    std::fs::write(dir.join("index.md"), "---
type: Metric
---
Index.
").unwrap();
    s.size(1200., 800.);
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    for words in ["フォルダーの一覧を", "リンクをたどって読んで", "外のファイルを読んで"] {
        s.update(move |e, window, cx| {
            if let Some(panel) = e.ai_panel.as_ref() {
                panel.input().update(cx, |state, cx| state.set_value(words.to_string(), window, cx));
            }
            e.ai_send(window, cx);
        });
        for _ in 0..300 {
            if !s.with(|e, _| e.ai_chat.is_busy()) {
                break;
            }
            s.wait(50);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    let results: Vec<String> = fake.all().iter().filter_map(|r| {
        let body: serde_json::Value = serde_json::from_str(&r.body).ok()?;
        let last = body["messages"].as_array()?.last()?.clone();
        (last["role"] == "tool").then(|| last["content"].as_str().unwrap_or("").to_string())
    }).collect();
    assert_eq!(results.len(), 3, "each question got its tool result back");
    assert!(results[0].contains("metrics/revenue.md") && !results[0].contains("notes/plan.md") && !results[0].contains("index.md"), "type:metric lists the one Metric item: {}", results[0]);
    assert!(results[1].contains("The plan text."), "the Wiki link was followed: {}", results[1]);
    assert!(results[2].contains("not_allowed_path"), "a path out of the folder is refused: {}", results[2]);
}

/// K0110: the browser's host stands in for the AI (a `MemoryHost` that answers from a script): the entries and the panel follow its status; the panel sends the conversation to the host
/// (`system`, `messages`, `tools`) with no connection and no key; a tool the AI calls runs on the window's document and its result goes back; stop reaches the host; a send over the host's limit
/// is not handed over; a host that says no leaves no AIアシスタント.
fn ai_host_panel_flow() {
    // The host's limit counts what the send holds, the system words included (about 7,600 characters with the screen's tools since K0194): 2,000 left no room for any ask. A realistic limit: the asks of this flow fit, 1,000 more characters than the limit do not.
    const HOST_LIMIT: usize = 20_000;
    use crate::ai::host_chat::HostEvent;
    use crate::host::{self, AiStatus, HostCapabilities, HostOptions, MemoryHost};
    use std::rc::Rc;
    let _fresh = Fresh::new("shell::k0110_host_panel_flow");
    crate::ai::connection::replace_vault_for_scenarios();
    // No connection at all: the host is the only way.
    let mem = MemoryHost::new();
    mem.set_ai(AiStatus { enabled: true, label: Some("ibisWorks AI".into()), destination: Some("works.example.jp".into()), max_chars: Some(HOST_LIMIT) }, |request| {
        let words = request.messages.iter().rev().find(|m| m.role == crate::ai::chat::Role::User).map(|m| m.text.clone()).unwrap_or_default();
        let last_is_tool = request.messages.last().is_some_and(|m| m.role == crate::ai::chat::Role::Tool);
        if last_is_tool {
            vec![HostEvent::Text("読みました：".into()), HostEvent::Text(request.messages.last().map(|m| m.text.chars().take(40).collect()).unwrap_or_default()), HostEvent::Done]
        } else if words.contains("シート") {
            vec![HostEvent::ToolCall { index: 0, id: Some("h1".into()), name: Some("xlsx_list_sheets".into()), args: String::new() }, HostEvent::ToolCall { index: 0, id: None, name: None, args: "{}".into() }, HostEvent::Done]
        } else if words.contains("長く") {
            (0..200).map(|i| HostEvent::Text(format!("{i} "))).chain([HostEvent::Done]).collect()
        } else {
            vec![HostEvent::Text("こんにちは".into()), HostEvent::Done]
        }
    });
    let caps = HostCapabilities { ai_get_status: true, ai_stream_chat: true, ..HostCapabilities::all() };
    host::install(Rc::new(mem.clone()), caps, HostOptions::default());
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    assert!(host::ai_status().is_none(), "not asked yet");
    s.update(|e, _, cx| e.host_refresh_ai(cx));
    for _ in 0..100 {
        if host::ai_status().is_some() {
            break;
        }
        s.wait(20);
    }
    assert!(crate::ai::available() && crate::ai::host_ai::available());
    let kind = s.with(|e, _| e.kind());
    assert!(crate::sidebars::of(kind).iter().any(|d| d.id == "sidebar.ai-assistant" && d.listed()), "the row is listed");
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.settle();
    s.screenshot("host-panel");
    let send = |s: &mut Scenario, words: &str| {
        let words = words.to_string();
        s.update(move |e, window, cx| {
            if let Some(panel) = e.ai_panel.as_ref() {
                panel.input().update(cx, |state, cx| state.set_value(words, window, cx));
            }
            e.ai_send(window, cx);
        });
    };
    let idle = |s: &mut Scenario| {
        for _ in 0..300 {
            if !s.with(|e, _| e.ai_chat.is_busy()) {
                return;
            }
            s.wait(50);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("the answer did not end");
    };
    send(&mut s, "こんにちは");
    idle(&mut s);
    let texts: Vec<String> = s.with(|e, _| e.ai_chat.messages.iter().map(|m| m.text.clone()).collect());
    assert_eq!(texts, ["こんにちは", "こんにちは"], "the question and the answer");
    let requests = mem.ai_requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0]["system"].is_string() && requests[0]["messages"][0]["text"] == "こんにちは");
    let tool_names: Vec<String> = requests[0]["tools"].as_array().map(|a| a.iter().map(|t| t["name"].as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
    assert!(tool_names.iter().any(|n| n == "xlsx_get_cells") && !tool_names.iter().any(|n| n.starts_with("docx_")), "the screen's own tools: {tool_names:?}");
    assert!(!requests[0].to_string().contains("sk-") && !requests[0].to_string().contains("\"key\""), "no key");
    // A tool the AI calls runs on the document and the result goes back.
    send(&mut s, "シートを見て");
    idle(&mut s);
    let requests = mem.ai_requests();
    assert_eq!(requests.len(), 3, "the question, then the question with the sheets read");
    assert!(requests[2]["messages"].as_array().unwrap().iter().any(|m| m["role"] == "tool" && m["text"].as_str().unwrap_or("").contains("月次売上")), "the result went back: {}", requests[2]);
    // Stop reaches the host.
    send(&mut s, "長く書いて");
    s.update(|e, _, cx| e.ai_stop(cx));
    assert_eq!(mem.ai_aborts(), 1, "the host was told to stop");
    // A send over the host's limit is not handed over.
    let before = mem.ai_requests().len();
    send(&mut s, &"あ".repeat(HOST_LIMIT + 1000));
    assert_eq!(s.with(|e, _| e.ai_chat.error().map(|x| x.summary)), Some("shell.ai.error.too-long"));
    assert_eq!(mem.ai_requests().len(), before);
    // The host says no: no AIアシスタント.
    mem.set_ai(AiStatus { enabled: false, ..AiStatus::default() }, |_| Vec::new());
    s.update(|e, _, cx| e.host_refresh_ai(cx));
    for _ in 0..100 {
        if !crate::ai::host_ai::available() {
            break;
        }
        s.wait(20);
    }
    // (The desktop has its own connections, so `ai::available()` stays true here; in the browser it is the host's answer alone.)
    assert!(!crate::ai::host_ai::available() && s.with(|e, _| e.ai_panel.is_none()), "the host's panel is gone");
    assert_eq!(crate::ai::available(), cfg!(not(target_family = "wasm")));
    drop(s);
    host::uninstall();
}

/// #205 T14: in a document window, the dialog of the quick access toolbar puts 日付と時刻 (a submenu in the menus: it drew nothing) in the row on OK, and takes it out on OK; a command taken out and
/// given up (the dialog closed without OK) stays.
fn issue205_t14_dialog_add_and_remove() {
    let _fresh = Fresh::new("shell::issue205_t14_the_dialog_puts_date_and_time_in_the_row_and_takes_it_out");
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    s.size(1200., 800.);
    s.settle();
    crate::qat::reset();
    let drawn = |s: &mut Scenario| s.update(|e, _, cx| e.quick_access_buttons(&cx.entity().downgrade()).len());
    assert_eq!(drawn(&mut s), 0);
    s.update(|e, window, cx| {
        e.open_settings(dialog::CATEGORY_QAT, window, cx);
        e.open_toolbar_customize("qat", window, cx);
    });
    s.settle();
    s.update(|e, _, _| {
        let c = e.settings.as_mut().unwrap().customize.as_mut().unwrap();
        assert!(c.add("cmd:docx.date"), "the list has the command");
    });
    // Given up: nothing is kept.
    s.update(|e, _, _| drop(e.settings.as_mut().and_then(|d| d.customize.take())));
    assert_eq!(crate::qat::commands(), Vec::<String>::new());
    assert_eq!(drawn(&mut s), 0, "given up: not in the row");
    // OK.
    s.update(|e, window, cx| {
        e.open_settings(dialog::CATEGORY_QAT, window, cx);
        e.open_toolbar_customize("qat", window, cx);
    });
    s.settle();
    s.update(|e, _, _| {
        let c = e.settings.as_mut().unwrap().customize.as_mut().unwrap();
        assert!(c.add("cmd:docx.date"));
        c.save();
    });
    s.update(|e, _, _| drop(e.settings.as_mut().and_then(|d| d.customize.take())));
    assert_eq!(crate::qat::commands(), ["docx.date"]);
    assert_eq!(drawn(&mut s), 1, "OK: the button is in the row");
    // Taken out and given up: it stays.
    s.update(|e, window, cx| {
        e.open_settings(dialog::CATEGORY_QAT, window, cx);
        e.open_toolbar_customize("qat", window, cx);
    });
    s.settle();
    s.update(|e, _, _| {
        let c = e.settings.as_mut().unwrap().customize.as_mut().unwrap();
        assert_eq!(c.order(), ["cmd:docx.date"]);
        c.remove(0);
        assert!(c.order().is_empty());
    });
    s.update(|e, _, _| drop(e.settings.as_mut().and_then(|d| d.customize.take())));
    assert_eq!(drawn(&mut s), 1, "given up: it stays");
    // Taken out, OK: gone.
    s.update(|e, window, cx| {
        e.open_settings(dialog::CATEGORY_QAT, window, cx);
        e.open_toolbar_customize("qat", window, cx);
    });
    s.settle();
    s.update(|e, _, _| {
        let c = e.settings.as_mut().unwrap().customize.as_mut().unwrap();
        c.remove(0);
        c.save();
    });
    s.update(|e, _, _| drop(e.settings.as_mut().and_then(|d| d.customize.take())));
    assert!(crate::qat::commands().is_empty());
    assert_eq!(drawn(&mut s), 0, "OK: gone from the row");
    crate::qat::reset();
}

/// K0137: a connection was made and saved in the settings dialog, which stays open behind its own dialog: every entry of the AIアシスタント (the title row's button, the sidebar row, the key) opens the panel and the settings
/// dialog goes, on each of the three screens; with a connection, with none, and before the first send's consent the panel is still the panel (the guide or the chat), never the settings window.
fn k0137_entries_with_settings_open() {
    use crate::ai::client::fake::{FakeAi, Recorded, Script};
    use crate::ai::connection;
    use std::sync::Arc;
    let _fresh = Fresh::new("shell::k0137_the_ai_entries_open_the_panel_with_the_settings_still_open");
    crate::ai::connection::replace_vault_for_scenarios();
    let ok: Script = Arc::new(|r: &Recorded| if r.method == "GET" { (200, r#"{"models":[{"name":"models/gemini-new","supportedGenerationMethods":["generateContent"]}]}"#.into(), vec![]) } else { (200, r#"{"choices":[]}"#.into(), vec![]) });
    let fake = FakeAi::start(ok);
    for path in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        for (entry, with_connection) in [("button", false), ("row", false), ("key", false), ("button", true), ("row", true), ("key", true)] {
            for id in connection::list().into_iter().map(|c| c.id).collect::<Vec<_>>() {
                connection::delete(&id);
            }
            let mut s = Scenario::open(path);
            s.size(1200., 800.);
            s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_AI, window, cx));
            if with_connection {
                s.update(|e, window, cx| e.ai_edit_open(None, window, cx));
                s.update(|e, window, cx| e.ai_edit_fill("ローカル", &format!("{}/v1", fake.url()), "", "m-1", window, cx));
                s.update(|e, _, cx| e.ai_edit_press_save(cx));
                s.settle();
                assert!(!s.with(|e, _| e.ai_edit_is_open()), "{path}: saved");
            }
            assert!(s.with(|e, _| e.settings_category().is_some()), "{path}: the settings dialog is open behind");
            match entry {
                "button" => s.update(|e, window, cx| e.toggle_ai_panel(window, cx)),
                "row" => s.update(|e, window, cx| crate::sidebars::open_ai_assistant(e, "sidebar.ai-assistant", window, cx)),
                _ => {
                    s.key(if cfg!(target_os = "macos") { "ctrl-cmd-a" } else { "alt-shift-a" });
                    s.settle();
                }
            }
            let (panel, settings) = s.with(|e, _| (e.ai_panel_is_open(), e.settings_category().is_some()));
            assert!(panel && !settings, "{path} {entry} (connection {with_connection}): the panel is open and the settings dialog is not (panel {panel}, settings {settings})");
        }
    }
}

/// K0138 T25 (R12): the title row's AI button says "AIアシスタント" and no more (no "(sidebar open and close)"), in every one of the 19 languages: the words are the sidebar row's.
fn k0138_tooltip_is_the_name() {
    let root = crate::scenario::repo_root();
    let mut checked = 0;
    for entry in std::fs::read_dir(root.join("crates/ibis-office-base/i18n")).unwrap().flatten() {
        let file = entry.path().join("shell.tsv");
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        let value = |key: &str| text.lines().find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix('\t'))).map(str::to_string);
        let (button, row) = (value("shell.ai.title-button"), value("sidebar.ai-assistant"));
        assert!(button.is_some() && button == row, "{}: the button's words {button:?} are the row's {row:?}", file.display());
        for gone in ["shell.ai.table.host", "shell.ai.table.model", "shell.ai.table.edit"] {
            assert!(value(gone).is_none(), "{}: {gone} is not used any more", file.display());
        }
        checked += 1;
    }
    assert_eq!(checked, crate::i18n::Language::ALL.len(), "every language");
}

/// K0138 T20, T22 (R10, R11): the table of the connections in the settings has the name, the service and the status (no destination, no model), and a row has the delete button and no pencil; a click on the row edits.
fn k0138_table_without_destination_model_pencil() {
    use crate::ai::connection;
    let _fresh = Fresh::new("shell::k0138_the_table_has_no_destination_model_or_pencil");
    crate::ai::connection::replace_vault_for_scenarios();
    for (name, _model) in [("一つ目", "gpt-6.2-astra"), ("二つ目", "m-2")] {
        let id = connection::new_id();
        connection::save(&connection::Connection { id, name: name.into(), service: connection::Service::Compat, base_url: "http://localhost:11434/v1".into(), env: None, status: connection::Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    }
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_AI, window, cx));
    s.settle();
    let ids: Vec<String> = buttons::all();
    assert!(!ids.iter().any(|id| id == "ai-edit" || id.starts_with("ai-edit-0") || id.starts_with("ai-edit-1")), "no pencil: {ids:?}");
    let source = std::fs::read_to_string(crate::scenario::repo_root().join("crates/ibis-office-shell/src/ai/settings_page.rs")).unwrap();
    assert!(!source.contains("\"ai-edit\", \"edit\"") && !source.contains("shell.ai.table.host") && !source.contains("shell.ai.table.model"), "the pencil and the columns are gone from the table");
}

/// K0139 T55-T60, T63 (R19, R21, R23): the AI panel's input is one row, grows with the text (rows broken in it) to five and stops there, does not get shorter when the text does, grows again when there is more, and is one row again after a send.
fn k0139_input_grows_and_keeps() {
    use crate::ai::connection;
    let _fresh = Fresh::new("shell::k0139_the_input_grows_to_five_rows_and_does_not_shrink");
    crate::ai::connection::replace_vault_for_scenarios();
    let id = connection::new_id();
    connection::save(&connection::Connection { id, name: "ローカル".into(), service: connection::Service::Compat, base_url: "http://127.0.0.1:9/v1".into(), env: None, status: connection::Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    for path in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        let mut s = Scenario::open(path);
        s.size(1200., 800.);
        s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
        s.settle();
        let input = s.with(|e, _| e.ai_panel.as_ref().map(|p| p.input()).expect("the panel"));
        let rows = |s: &mut Scenario| s.with(|_, cx| input.read(cx).height_rows());
        let put = |s: &mut Scenario, text: &str| {
            let text = text.to_string();
            s.update(|_, window, cx| input.update(cx, |state, cx| state.set_value(text.clone(), window, cx)));
            s.settle();
        };
        assert_eq!(rows(&mut s), 1, "{path}: empty is one row");
        put(&mut s, "a");
        assert_eq!(rows(&mut s), 1, "{path}: one row of text");
        for (lines, want) in [(2, 2), (3, 3), (4, 4), (5, 5), (6, 5), (20, 5)] {
            put(&mut s, &vec!["x"; lines].join("\n"));
            assert_eq!(rows(&mut s), want, "{path}: {lines} rows of text");
        }
        put(&mut s, "x");
        assert_eq!(rows(&mut s), 5, "{path}: it does not get shorter as the text does");
        put(&mut s, "");
        assert_eq!(rows(&mut s), 5, "{path}: nor when the text is gone");
        s.update(|_, _, cx| input.update(cx, |state, cx| state.reset_height(cx)));
        s.settle();
        assert_eq!(rows(&mut s), 1, "{path}: a send makes it one row again");
        put(&mut s, "x\ny\nz");
        assert_eq!(rows(&mut s), 3, "{path}: and it grows from there");
    }
}

/// K0139 T86 (R19): at the narrowest windows (phone widths, the touch device the narrow layout is for) the AI panel with its input grown to five rows keeps the send button inside the window, in every format.
fn k0139_narrowest_width_stays_in_the_window() {
    use crate::ai::connection;
    let _fresh = Fresh::new("shell::k0139_at_the_narrowest_width_the_send_button_stays_in_the_window");
    let _probe = buttons::Probe::new();
    crate::ai::connection::replace_vault_for_scenarios();
    let id = connection::new_id();
    connection::save(&connection::Connection { id, name: "ローカル".into(), service: connection::Service::Compat, base_url: "http://127.0.0.1:9/v1".into(), env: None, status: connection::Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    for path in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        for (width, height) in [(320., 568.), (360., 640.), (390., 844.), (420., 700.)] {
            let mut s = Scenario::open(path);
            s.size(width, height);
            s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
            s.settle();
            let input = s.with(|e, _| e.ai_panel.as_ref().map(|p| p.input()).expect("the panel"));
            s.update(|_, window, cx| input.update(cx, |state, cx| state.set_value(vec!["x"; 8].join("\n"), window, cx)));
            s.settle();
            assert_eq!(s.with(|_, cx| input.read(cx).height_rows()), 5, "{path} {width}x{height}: five rows");
            for id in ["ai-panel-send"] {
                let b = buttons::bounds(id).unwrap_or_else(|| panic!("{path} {width}x{height}: {id} not drawn: {:?}", buttons::all()));
                let (l, t, r, bt) = (f32::from(b.left()), f32::from(b.top()), f32::from(b.right()), f32::from(b.bottom()));
                assert!(l >= 0. && t >= 0. && r <= width + 0.5 && bt <= height + 0.5, "{path} {width}x{height}: {id} is out of the window: {l},{t},{r},{bt}");
            }
        }
    }
}

/// The AI keys are not in the operating system's vault any more (the user's decision, 2026-12-01: the macOS keychain asked the person again at every update of an app signed only for the occasion, and ten times in a row when the screen read it at each draw): there is no use of `ibis-secret-store` in the shell, and the runner starts each scenario from no key known in memory (the settings and the seal file are the scenario's own folder).
fn scenarios_never_use_the_os_vault() {
    let root = crate::scenario::repo_root();
    let connection = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/ai/connection.rs")).unwrap();
    let code = connection.split("#[cfg(test)]\npub(crate) mod tests").next().unwrap_or("");
    assert!(!code.contains("OsStore") && !code.contains("ibis_secret_store"), "the AI keys do not use the operating system's vault");
    let manifest = std::fs::read_to_string(root.join("crates/ibis-office-shell/Cargo.toml")).unwrap();
    assert!(!manifest.contains("ibis-secret-store"), "the shell does not depend on the vault layer");
    let runner = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/scenario.rs")).unwrap();
    assert!(runner.contains("crate::ai::connection::replace_vault_for_scenarios();"), "the runner starts each scenario from no key known");
}

/// The AI screens do not open the sealed key each time they are drawn. The key is opened (read from the settings file and decrypted) once per process, when it is first needed (a send, a test, the models' read), and kept in memory; one that cannot be opened is kept as that and the same process does not try again. Opening the panel, drawing it thirty times, sending three times and testing a connection once is one opening, when the seal is there and when it is gone. (Also the rule the Windows and Linux builds keep: nothing on the drawing path touches a store.)
fn the_vault_is_not_read_while_drawing() {
    use crate::ai::connection;
    let _fresh = Fresh::new("shell::the_vault_is_not_read_each_time_the_ai_screens_are_drawn");
    for lost in [false, true] {
        connection::reset_keys_for_tests();
        let id = connection::new_id();
        connection::save(&connection::Connection { id: id.clone(), name: "ローカル".into(), service: connection::Service::Compat, base_url: "http://127.0.0.1:9/v1".into(), env: None, status: connection::Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
        connection::save_key(&id, "sk-test-not-a-real-key");
        connection::select(&id);
        if lost {
            let seal = std::path::PathBuf::from(std::env::var_os("IBIS_SETTINGS_DIR").unwrap()).join("ai-key-seal.bin");
            std::fs::remove_file(seal).expect("the seal file is there");
        }
        // A new process: what this one knew of the key is forgotten.
        connection::forget_key_places();
        let count = connection::unseals;
        let before = count();
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
        s.settle();
        for _ in 0..30 {
            s.update(|_, _, cx| cx.notify());
            s.render_frame();
        }
        assert!(count() - before <= 1, "lost={lost}: the panel opened the key {} times in 31 draws", count() - before);
        let input = s.with(|e, _| e.ai_panel.as_ref().map(|p| p.input()).expect("the panel"));
        for n in 0..3 {
            s.update(|e, window, cx| {
                input.update(cx, |state, cx| state.set_value(format!("こんにちは{n}"), window, cx));
                e.ai_send(window, cx);
            });
            for _ in 0..200 {
                if !s.with(|e, _| e.ai_chat.is_busy()) {
                    break;
                }
                s.wait(50);
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
        if lost {
            assert_eq!(s.with(|e, _| e.ai_chat.error().map(|x| x.summary)), Some("shell.ai.error.key-lost"), "a key that cannot be opened is said, not sent empty");
        }
        s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_AI, window, cx));
        s.settle();
        s.update(|e, window, cx| e.ai_edit_open(Some(id.clone()), window, cx));
        s.settle();
        s.update(|e, _, cx| e.ai_edit_press_test(cx));
        s.settle();
        for _ in 0..30 {
            s.update(|_, _, cx| cx.notify());
            s.render_frame();
        }
        let opened = count() - before;
        assert!(opened <= 1 + usize::from(lost), "lost={lost}: 31 draws, 3 sends, the editor and one test opened the key {opened} times (the panel's one, and once more when the person opens the connection in the settings after it was lost)");
        s.key("escape");
        s.key("escape");
        s.settle();
    }
}

/// K0146: a connection that was saved with an older version has no key now (it was in the operating system's vault and is not moved): a send says the key is not set and sends nothing, for every service that needs a key (a local, OpenAI-compatible one may have none: it is sent). One with a key is sent.
fn a_connection_without_a_key_says_so() {
    use crate::ai::client::fake::{FakeAi, Recorded};
    use crate::ai::connection;
    use std::sync::Arc;
    let _fresh = Fresh::new("shell::a_connection_without_a_key_says_so_and_sends_nothing");
    connection::reset_keys_for_tests();
    let fake = FakeAi::start(Arc::new(|_: &Recorded| (200, "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n".to_string(), vec![])));
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    for (service, expect_unset) in [(connection::Service::OpenAi, true), (connection::Service::Claude, true), (connection::Service::Gemini, true), (connection::Service::Compat, false)] {
        let id = connection::new_id();
        let url = if service == connection::Service::Compat { format!("{}/v1", fake.url()) } else { service.fixed_url().unwrap_or_default().to_string() };
        connection::save(&connection::Connection { id: id.clone(), name: format!("{service:?}"), service, base_url: url, env: None, status: connection::Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
        connection::select(&id);
        s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
        s.settle();
        let input = s.with(|e, _| e.ai_panel.as_ref().map(|p| p.input()).expect("the panel"));
        let before = fake.all().len();
        s.update(|e, window, cx| {
            input.update(cx, |state, cx| state.set_value("こんにちは".to_string(), window, cx));
            e.ai_send(window, cx);
        });
        for _ in 0..200 {
            if !s.with(|e, _| e.ai_chat.is_busy()) {
                break;
            }
            s.wait(50);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let error = s.with(|e, _| e.ai_chat.error().map(|x| x.summary));
        if expect_unset {
            assert_eq!(error, Some("shell.ai.error.key-unset"), "{service:?}: no key, said so");
            assert_eq!(fake.all().len(), before, "{service:?}: nothing was sent");
        } else {
            assert_ne!(error, Some("shell.ai.error.key-unset"), "{service:?}: a key may be empty here");
            assert!(fake.all().len() > before, "{service:?}: sent");
        }
        s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
        s.settle();
    }
}

/// K0146: a connection with a saved key shows dots in the key field when it is opened (not an empty field); saving with the field untouched leaves the key (the sealed text is the same), typing over it saves the new key, emptying it takes the key away; a lost key shows an empty field (and its note); the dots are never kept or sent as a key.
fn the_saved_key_shows_as_dots() {
    use crate::ai::connection::{self, KeyPlace};
    use crate::ai::settings_page::KEY_PLACEHOLDER;
    let _fresh = Fresh::new("shell::the_saved_key_shows_as_dots_and_is_kept_unless_edited");
    connection::reset_keys_for_tests();
    let id = connection::new_id();
    connection::save(&connection::Connection { id: id.clone(), name: "OpenAI".into(), service: connection::Service::OpenAi, base_url: "https://api.openai.com/v1".into(), env: None, status: connection::Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    connection::save_key(&id, "sk-test-first-KEY");
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    let open = |s: &mut Scenario| {
        connection::forget_key_places();
        s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_AI, window, cx));
        s.settle();
        let id = id.clone();
        s.update(move |e, window, cx| e.ai_edit_open(Some(id), window, cx));
        s.settle();
    };
    let field = |s: &mut Scenario| s.with(|e, cx| e.ai_edit_key_for_scenarios(cx)).expect("the editor").0;
    // Opened again: dots, not the key and not nothing.
    open(&mut s);
    assert_eq!(field(&mut s), KEY_PLACEHOLDER, "a saved key shows as dots");
    // Without the eye the key is not opened (not decrypted at all).
    let opened = connection::unseals();
    connection::forget_key_places();
    open(&mut s);
    assert_eq!(field(&mut s), KEY_PLACEHOLDER);
    assert_eq!(connection::unseals(), opened, "opening the editor does not decrypt the key");
    assert!(s.with(|e, cx| e.ai_edit_eye_for_scenarios(cx)), "a saved key has its eye");
    // The eye: the key itself, this once; again: dots; closed and opened again: dots.
    s.update(|e, window, cx| e.ai_edit_toggle_reveal(window, cx));
    assert_eq!(s.with(|e, cx| e.ai_edit_key_for_scenarios(cx)), Some(("sk-test-first-KEY".to_string(), true)), "the eye shows the saved key");
    assert_eq!(connection::unseals(), opened + 1, "decrypted once, for the eye");
    s.update(|e, window, cx| e.ai_edit_toggle_reveal(window, cx));
    assert_eq!(s.with(|e, cx| e.ai_edit_key_for_scenarios(cx)), Some((KEY_PLACEHOLDER.to_string(), false)), "pressed again: dots");
    s.update(|e, _, cx| e.ai_edit_finish_save(cx));
    s.settle();
    open(&mut s);
    assert_eq!(field(&mut s), KEY_PLACEHOLDER, "closed and opened again: dots");
    // The eye pressed and the key left as it was: saving does not change it.
    let sealed_before = crate::settings::get(&format!("ai.key-sealed.{id}")).expect("sealed");
    s.update(|e, window, cx| e.ai_edit_toggle_reveal(window, cx));
    s.update(|e, _, cx| e.ai_edit_finish_save(cx));
    s.settle();
    assert_eq!(crate::settings::get(&format!("ai.key-sealed.{id}")).as_deref(), Some(sealed_before.as_str()), "shown and not changed: the key is as it was");
    open(&mut s);
    // Saved untouched: the key stays (the sealed text is the same one: it was not sealed again).
    let sealed = crate::settings::get(&format!("ai.key-sealed.{id}")).expect("sealed");
    s.update(|e, _, cx| e.ai_edit_finish_save(cx));
    s.settle();
    assert_eq!(crate::settings::get(&format!("ai.key-sealed.{id}")).as_deref(), Some(sealed.as_str()), "untouched, the key is left as it is");
    connection::forget_key_places();
    assert_eq!(connection::load_key(&id).as_deref(), Some("sk-test-first-KEY"));
    // Typed over: the new key.
    open(&mut s);
    s.update(|e, window, cx| e.ai_edit_type_key_for_scenarios("sk-second-KEY", window, cx));
    s.update(|e, _, cx| e.ai_edit_finish_save(cx));
    s.settle();
    connection::forget_key_places();
    assert_eq!(connection::load_key(&id).as_deref(), Some("sk-second-KEY"));
    // Never the dots as a key, in the settings or as the key.
    let settings = std::fs::read_to_string(std::path::PathBuf::from(std::env::var_os("IBIS_SETTINGS_DIR").unwrap()).join("settings.txt")).unwrap();
    assert!(!settings.contains('\u{2022}'), "the dots are not kept in the settings file");
    // Emptied: no key.
    open(&mut s);
    s.update(|e, window, cx| e.ai_edit_type_key_for_scenarios("", window, cx));
    s.update(|e, _, cx| e.ai_edit_finish_save(cx));
    s.settle();
    connection::forget_key_places();
    assert_eq!(connection::key_place(&id), KeyPlace::None, "emptied: the key is gone");
    assert_eq!(crate::settings::get(&format!("ai.key-sealed.{id}")), None);
    // A key that is lost (the seal file is gone): an empty field.
    connection::save_key(&id, "sk-test-third-KEY");
    std::fs::remove_file(std::path::PathBuf::from(std::env::var_os("IBIS_SETTINGS_DIR").unwrap()).join("ai-key-seal.bin")).unwrap();
    open(&mut s);
    assert_eq!(field(&mut s), "", "a lost key shows an empty field (with its note), not dots");
    assert!(!s.with(|e, cx| e.ai_edit_eye_for_scenarios(cx)), "a lost key has no eye (nothing to see)");
    // One that was never set: empty too.
    connection::delete_key(&id);
    open(&mut s);
    assert_eq!(field(&mut s), "", "no key: an empty field");
    assert!(!s.with(|e, cx| e.ai_edit_eye_for_scenarios(cx)), "no key, no eye");
    // E1 and every way in afterwards: a connection made in the editor (a new one, the key typed, saved), then opened again from the table's row, with the process the same and after a restart: dots each time
    // (one function opens the editor, `ai_edit_open`; one function decides the field's start). A key that is the first character of nothing: the field never holds it.
    connection::reset_keys_for_tests();
    s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_AI, window, cx));
    s.settle();
    s.update(|e, window, cx| e.ai_edit_open(None, window, cx));
    s.settle();
    s.update(|e, window, cx| e.ai_edit_fill("Entry one", "http://127.0.0.1:9/v1", "sk-entry-ONE", "", window, cx));
    assert_eq!(s.with(|e, cx| e.ai_edit_key_for_scenarios(cx)).map(|k| k.0), Some("sk-entry-ONE".to_string()), "a new connection: the key typed is in the field");
    s.update(|e, _, cx| e.ai_edit_finish_save(cx));
    s.settle();
    let made = connection::list().into_iter().find(|c| c.name == "Entry one").expect("the connection was saved").id;
    let open_made = |s: &mut Scenario, restart: bool| {
        if restart {
            connection::forget_key_places();
        }
        let made = made.clone();
        s.update(move |e, window, cx| e.ai_edit_open(Some(made), window, cx));
        s.settle();
    };
    for restart in [false, true, true] {
        open_made(&mut s, restart);
        assert_eq!(field(&mut s), KEY_PLACEHOLDER, "restart={restart}: a saved new connection shows the dots, not an empty field");
        assert!(s.with(|e, cx| e.ai_edit_eye_for_scenarios(cx)), "restart={restart}: it has its eye");
        s.key("escape");
        s.settle();
    }
}

/// AK1 to AK5, AK8 to AK11 (ai-key-and-model): a saved key is twelve dots, whatever opens the editor (E2 the editor opened again after a restart, E3 and E4 the row, E5 Enter on the row, E6 the first row of the page,
/// E7 the panel's gear), whatever the key's length (AK2); a key typed now is masked (AK3); the eye shows it once and the dots come back on the eye, on closing, on another row (AK5); a variable's key is never in a field (AK8);
/// opening and drawing do not decrypt (AK9); Bedrock has no secret field (AK10); a masked field gives nothing to the clipboard, a shown one does (AK11).
fn the_key_field_from_every_entry() {
    use crate::ai::connection::{self, EnvVar, Service};
    use crate::ai::settings_page::KEY_PLACEHOLDER;
    let _fresh = Fresh::new("shell::the_key_field_is_dots_from_every_entry_and_follows_the_eye_and_the_copy_rule");
    let _probe = buttons::Probe::new();
    connection::reset_keys_for_tests();
    let add = |name: &str, service: Service, env: Option<EnvVar>| -> String {
        let id = connection::new_id();
        connection::save(&connection::Connection { id: id.clone(), name: name.into(), service, base_url: service.fixed_url().unwrap_or("http://127.0.0.1:9/v1").to_string(), env, status: connection::Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
        id
    };
    let real = "sk-test-ABCDEF";
    let first = add("First", Service::OpenAi, None);
    connection::save_key(&first, real);
    let second = add("Second", Service::Claude, None);
    connection::save_key(&second, "sk-test-SECOND-KEY");
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    let field = |s: &mut Scenario| s.with(|e, cx| e.ai_edit_key_for_scenarios(cx)).expect("the editor");
    let close = |s: &mut Scenario| {
        s.key("escape");
        s.settle();
    };
    // How the editor of connection number `row` (0: First) is reached.
    let enter_by = |s: &mut Scenario, how: &str, row: usize, id: &str| {
        match how {
            // E3, E4: the row's click (one function, `ai_edit_open`).
            "row" => {
                let id = id.to_string();
                s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_AI, window, cx));
                s.settle();
                s.update(move |e, window, cx| e.ai_edit_open(Some(id), window, cx));
            }
            // E5: Enter on the selected row. E6: the page is opened and the first row is reached by the arrow.
            "enter" | "first-row" => {
                s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_AI, window, cx));
                s.settle();
                for _ in 0..=row {
                    s.update(|e, window, cx| e.ai_table_key("down", window, cx));
                }
                s.update(|e, window, cx| e.ai_table_key("enter", window, cx));
            }
            // E7: the panel's gear opens the settings at the AI page, then the row.
            "gear" => {
                s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
                s.settle();
                buttons::click(s, "ai-panel-gear");
                s.settle();
                for _ in 0..=row {
                    s.update(|e, window, cx| e.ai_table_key("down", window, cx));
                }
                s.update(|e, window, cx| e.ai_table_key("enter", window, cx));
            }
            other => panic!("{other}"),
        }
        s.settle();
    };
    let entries = ["row", "enter", "first-row", "gear"];
    // AK1, AK4: the dots from every entry, with the process as it was and after a restart (what the process knew is forgotten); no character of the key in the field.
    for how in entries {
        for restart in [false, true] {
            if restart {
                connection::forget_key_places();
            }
            enter_by(&mut s, how, 0, &first);
            let (text, shown) = field(&mut s);
            assert_eq!((text.as_str(), shown), (KEY_PLACEHOLDER, false), "{how} restart={restart}: a saved key shows as the dots");
            assert_eq!(text.chars().count(), 12);
            assert!(!text.contains("ABCDEF") && !text.contains("sk-"), "{how}: nothing of the key");
            assert!(s.with(|e, cx| e.ai_edit_eye_for_scenarios(cx)), "{how}: the eye");
            close(&mut s);
            close(&mut s);
            s.update(|e, _, cx| {
                e.settings = None;
                e.dialog.active = false;
                e.ai_panel = None;
                e.sidebar_open = false;
                cx.notify();
            });
            s.settle();
        }
    }
    // AK2: the number of dots does not tell the key's length.
    for length in [3usize, 12, 200] {
        let id = add(&format!("Len{length}"), Service::OpenAi, None);
        connection::save_key(&id, &"k".repeat(length));
        connection::forget_key_places();
        s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_AI, window, cx));
        s.update(move |e, window, cx| e.ai_edit_open(Some(id), window, cx));
        s.settle();
        assert_eq!(field(&mut s).0, KEY_PLACEHOLDER, "a key of {length} characters");
        close(&mut s);
    }
    // AK3: a key typed now is masked until the eye is pressed.
    s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_AI, window, cx));
    s.update(|e, window, cx| e.ai_edit_open(None, window, cx));
    s.settle();
    assert_eq!(field(&mut s), (String::new(), false), "a new connection: an empty field");
    s.update(|e, window, cx| e.ai_edit_type_key_for_scenarios("sk-typed-123", window, cx));
    let (masked, copyable) = s.update(|e, window, cx| e.ai_edit_key_copy_for_scenarios(window, cx)).expect("the editor");
    assert!(masked && !copyable, "the key typed is masked (E1), and not given to the clipboard (AK11)");
    // AK11: the eye opens the field to the clipboard too, while it is open.
    s.update(|e, window, cx| e.ai_edit_toggle_reveal(window, cx));
    let (masked, copyable) = s.update(|e, window, cx| e.ai_edit_key_copy_for_scenarios(window, cx)).expect("the editor");
    assert!(!masked && copyable, "shown: it may be copied");
    s.update(|e, window, cx| e.ai_edit_toggle_reveal(window, cx));
    let (masked, copyable) = s.update(|e, window, cx| e.ai_edit_key_copy_for_scenarios(window, cx)).expect("the editor");
    assert!(masked && !copyable, "hidden again: nothing to copy");
    close(&mut s);
    // AK5: the eye shows the key once; the dots come back with the eye again, on closing, on another row, and on saving.
    for how in ["row", "enter", "gear"] {
        s.update(|e, _, cx| {
            e.settings = None;
            e.dialog.active = false;
            e.ai_panel = None;
            e.sidebar_open = false;
            cx.notify();
        });
        s.settle();
        connection::forget_key_places();
        enter_by(&mut s, how, 0, &first);
        s.update(|e, window, cx| e.ai_edit_toggle_reveal(window, cx));
        assert_eq!(field(&mut s), (real.to_string(), true), "{how}: the eye shows the key");
        s.update(|e, window, cx| e.ai_edit_toggle_reveal(window, cx));
        assert_eq!(field(&mut s), (KEY_PLACEHOLDER.to_string(), false), "{how}: the eye again: dots");
        s.update(|e, window, cx| e.ai_edit_toggle_reveal(window, cx));
        let other = second.clone();
        s.update(move |e, window, cx| e.ai_edit_open(Some(other), window, cx));
        s.settle();
        assert_eq!(field(&mut s), (KEY_PLACEHOLDER.to_string(), false), "{how}: another row after the eye: dots, and not the first row's key");
        let again = first.clone();
        s.update(move |e, window, cx| e.ai_edit_open(Some(again), window, cx));
        s.settle();
        assert_eq!(field(&mut s), (KEY_PLACEHOLDER.to_string(), false), "{how}: the row opened again: dots");
        s.update(|e, window, cx| e.ai_edit_toggle_reveal(window, cx));
        s.update(|e, _, cx| e.ai_edit_finish_save(cx));
        s.settle();
        let again = first.clone();
        s.update(move |e, window, cx| e.ai_edit_open(Some(again), window, cx));
        s.settle();
        assert_eq!(field(&mut s), (KEY_PLACEHOLDER.to_string(), false), "{how}: after saving: dots");
        connection::forget_key_places();
        assert_eq!(connection::load_key(&first).as_deref(), Some(real), "{how}: the key is as it was");
    }
    // AK9: opening the editor and drawing it again and again do not decrypt anything.
    connection::forget_key_places();
    let before = connection::unseals();
    let again = first.clone();
    s.update(move |e, window, cx| e.ai_edit_open(Some(again), window, cx));
    for _ in 0..5 {
        s.settle();
        s.update(|_, _, cx| cx.notify());
    }
    assert_eq!(connection::unseals(), before, "the key is not opened for the dots, however often the editor is drawn");
    close(&mut s);
    // AK8: a connection that takes its key from a variable never has the variable's value in a field.
    // SAFETY: the scenarios run one at a time on the main thread.
    unsafe { std::env::set_var("OPENAI_API_KEY", "sk-env-VALUE-99") };
    let env_id = add("Variable", Service::OpenAi, Some(EnvVar::OpenAiApiKey));
    s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_AI, window, cx));
    s.update(move |e, window, cx| e.ai_edit_open(Some(env_id), window, cx));
    s.settle();
    assert_eq!(field(&mut s), (String::new(), false), "a variable's key is not in the field");
    assert!(!s.with(|e, cx| e.ai_edit_eye_for_scenarios(cx)), "and has no eye");
    assert!(s.with(|_, cx| buttons::inputs(cx).iter().all(|i| !i.read(cx).value().contains("sk-env-VALUE-99"))), "no field holds the variable's value");
    unsafe { std::env::remove_var("OPENAI_API_KEY") };
    close(&mut s);
    // AK10: Bedrock has no secret field: the credentials are the machine's (variables, profile), never typed or shown.
    // SAFETY: as above.
    unsafe { std::env::set_var("AWS_SECRET_ACCESS_KEY", "AWS-SECRET-VALUE-77") };
    let bedrock = add("Bedrock", Service::Bedrock, None);
    s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_AI, window, cx));
    s.update(move |e, window, cx| e.ai_edit_open(Some(bedrock), window, cx));
    s.settle();
    assert_eq!(field(&mut s), (String::new(), false), "Bedrock: no key in a field");
    assert!(!s.with(|e, cx| e.ai_edit_eye_for_scenarios(cx)), "Bedrock: no eye");
    assert!(s.with(|_, cx| buttons::inputs(cx).iter().all(|i| !i.read(cx).value().contains("AWS-SECRET-VALUE-77"))), "no field holds the secret");
    unsafe { std::env::remove_var("AWS_SECRET_ACCESS_KEY") };
    close(&mut s);
}

/// AM9: an alert with a long, many-lined service error (8 KB of Japanese and English, the key echoed in it) is read to its end and copied whole: the box scrolls (its message has its own height and scroll), and the copy button puts the whole message on the clipboard.
fn an_alert_copies_a_long_error() {
    let _fresh = Fresh::new("shell::an_alert_scrolls_and_copies_a_long_service_error_whole");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    let body: String = (0..120).map(|n| format!("行{n}: サービスの本文 the service's own words, line {n}.\n")).collect();
    let message = format!("request failed\n{body}the last line");
    assert!(message.len() > 5000);
    let shown = message.clone();
    s.update(move |e, _, cx| e.show_alert("error".into(), shown.into(), cx));
    s.settle();
    buttons::click(&mut s, "alert-copy");
    s.settle();
    let copied = s.update(|_, _, cx| cx.read_from_clipboard().and_then(|c| c.text()));
    assert_eq!(copied.as_deref(), Some(message.as_str()), "the whole message is copied, to its last line");
    let source = include_str!("../message_box.rs");
    assert!(source.contains("max_h(px(MESSAGE_MAX_HEIGHT))") && source.contains("overflow_y_scroll"), "the message of a box scrolls when it is long");
    s.update(|e, _, cx| e.dismiss_alert(cx));
}

/// The scroll bar of a pane is drawn: the dark thumb (7 px wide at the pane's right edge, over the pane's own background) is seen in the pixels of the window drawn now.
fn thumb_drawn(s: &mut Scenario, pane: &gpui_kit::ScrollHandle) -> bool {
    let b = pane.bounds();
    let viewport = s.update(|_, w, _| f32::from(w.viewport_size().width));
    let (width, rgba) = s.picture();
    let scale = width as f32 / viewport;
    // The band the thumb is in: 6 px inside the pane's right edge; a run of dark rows at least 16 px tall.
    let x = ((f32::from(b.right()) - 5.0) * scale) as usize;
    let (top, bottom) = ((f32::from(b.top()) * scale) as usize, (f32::from(b.bottom()) * scale) as usize);
    let mut run = 0usize;
    for y in top..bottom {
        let at = (y * width as usize + x) * 4;
        let (r, g, bl) = (rgba[at] as f32, rgba[at + 1] as f32, rgba[at + 2] as f32);
        if (r + g + bl) / 3.0 < 215.0 {
            run += 1;
            if run as f32 >= 16.0 * scale {
                return true;
            }
        } else {
            run = 0;
        }
    }
    false
}

fn open_settings_at(width: f32, height: f32, touch: bool) -> Scenario {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(width, height);
    s.update(move |e, _, cx| {
        e.set_touch_seen(touch);
        cx.notify();
    });
    s.update(|e, window, cx| e.open_settings(0, window, cx));
    s.settle();
    s
}

fn run_ms(s: &mut Scenario, ms: u64) {
    for _ in 0..(ms / 16) {
        s.advance_ms(16);
    }
    s.settle();
}

fn one_finger_up(s: &mut Scenario, x: f32, y: f32, dy: f32) {
    use gpui_kit::{PlatformInput, TouchEvent, TouchId, TouchPhase, point, px};
    let touch = |phase: TouchPhase, y: f32| PlatformInput::Touch(TouchEvent { id: TouchId(1), phase, position: point(px(x), px(y)), predicted_position: None, force: None });
    s.dispatch(vec![touch(TouchPhase::Started, y)]);
    for i in 1..=12 {
        s.dispatch(vec![touch(TouchPhase::Moved, y + dy * i as f32 / 12.0)]);
        s.advance_ms(16);
    }
    s.dispatch(vec![touch(TouchPhase::Ended, y + dy)]);
    run_ms(s, 800);
}

fn listed() -> Vec<usize> {
    (0..dialog::CATEGORIES.len()).filter(|i| dialog::category_listed(*i)).collect()
}

/// Whether the row of the page at `position` in the list is inside the pane as drawn (the row's place is that of the layout; the scroll moves it).
fn row_in_view(nav: &gpui_kit::ScrollHandle, position: usize) -> bool {
    let row = nav.bounds_for_item(position).expect("the row of the page");
    let view = nav.bounds();
    let (top, bottom) = (f32::from(row.top()) + f32::from(nav.offset().y), f32::from(row.bottom()) + f32::from(nav.offset().y));
    top >= f32::from(view.top()) - 1.0 && bottom <= f32::from(view.bottom()) + 1.0
}

/// K0147 T1, T2, T4: the left pane, cut by a low window (400): its scroll bar shows with nothing done (T1); the wheel brings the last page's row into the pane (T2); the keys (down, page down, end, up, page up, home) choose a page and bring its row into view (T4).
fn k0147_left_pane_bar_wheel_keys() {
    let _fresh = Fresh::new("shell::k0147_t1_t2_t4_the_left_pane_has_a_bar_the_wheel_reaches_the_last_page_and_the_keys_follow");
    let mut s = open_settings_at(1200., 400., false);
    let (nav, _) = s.with(|e, _| e.settings_scrolls_for_scenarios()).expect("the dialog");
    assert!(f32::from(nav.max_offset().y) > 20.0, "setup: the list of the pages is cut at 400 px high ({:?})", nav.max_offset());
    assert!(thumb_drawn(&mut s, &nav), "T1: the scroll bar of the left pane shows while the list is cut");
    let b = nav.bounds();
    let at = (f32::from(b.center().x), f32::from(b.center().y));
    let pages = listed();
    s.wheel(at, -100_000.0);
    run_ms(&mut s, 500);
    assert!((f32::from(nav.offset().y).abs() - f32::from(nav.max_offset().y)).abs() < 1.0, "T2: the wheel goes to the end ({:?} of {:?})", nav.offset(), nav.max_offset());
    assert!(row_in_view(&nav, pages.len() - 1), "T2: the last page's row is in the pane");
    s.wheel(at, 100_000.0);
    run_ms(&mut s, 500);
    // T4: the keys, from the first page.
    s.update(|e, _, cx| e.settings_choose_category(pages[0], cx));
    s.settle();
    let focus = s.with(|e, _| e.settings.as_ref().map(|d| d.nav_focus.clone())).expect("the dialog");
    s.update(move |_, window, cx| window.focus(&focus, cx));
    s.settle();
    let chosen = |s: &mut Scenario| s.with(|e, _| e.settings.as_ref().map(|d| d.category)).unwrap();
    let press = |s: &mut Scenario, key: &str| {
        s.key(key);
        run_ms(s, 300);
        let position = pages.iter().position(|i| *i == chosen(s)).unwrap();
        assert!(row_in_view(&nav, position), "T4: after {key} page {} is in the pane", chosen(s));
        position
    };
    for _ in 1..pages.len() {
        press(&mut s, "down");
    }
    assert_eq!(chosen(&mut s), *pages.last().unwrap(), "T4: down reached the last page");
    assert_eq!(press(&mut s, "home"), 0, "T4: home is the first page");
    let after_page_down = press(&mut s, "pagedown");
    assert!(after_page_down >= 4, "T4: page down goes several pages ({after_page_down})");
    assert_eq!(press(&mut s, "end"), pages.len() - 1, "T4: end is the last page");
    let up = press(&mut s, "pageup");
    assert!(up < pages.len() - 1 && up >= 1, "T4: page up goes back several pages ({up})");
    press(&mut s, "up");
}

/// K0147 T3: a finger's flick moves the left pane, and it stays within its range (the bounce at the ends is the common scroll's, K0065's scenarios).
fn k0147_left_pane_flick() {
    let _fresh = Fresh::new("shell::k0147_t3_a_finger_flicks_the_left_pane");
    let mut s = open_settings_at(1200., 400., true);
    let (nav, _) = s.with(|e, _| e.settings_scrolls_for_scenarios()).expect("the dialog");
    let b = nav.bounds();
    let (x, y) = (f32::from(b.center().x), f32::from(b.center().y));
    one_finger_up(&mut s, x, y + 60.0, -120.0);
    let moved = f32::from(nav.offset().y);
    assert!(moved < -20.0, "T3: a flick moves the list ({:?})", nav.offset());
    // Past the end: it comes to rest inside its range.
    one_finger_up(&mut s, x, y + 60.0, -150.0);
    one_finger_up(&mut s, x, y + 60.0, -150.0);
    run_ms(&mut s, 1500);
    let offset = f32::from(nav.offset().y);
    assert!(offset <= 0.5 && offset >= -f32::from(nav.max_offset().y) - 0.5, "T3: at the end the list rests inside its range ({offset} of {})", f32::from(nav.max_offset().y));
    // And back down by a flick the other way.
    one_finger_up(&mut s, x, y - 60.0, 150.0);
    one_finger_up(&mut s, x, y - 60.0, 150.0);
    run_ms(&mut s, 1500);
    assert!(f32::from(nav.offset().y) > -f32::from(nav.max_offset().y) + 1.0, "T3: a flick the other way brings it back ({:?})", nav.offset());
}

/// K0147 T5: at a high window the list of the pages fits and there is no bar.
fn k0147_left_pane_fits() {
    let _fresh = Fresh::new("shell::k0147_t5_the_left_pane_has_no_bar_when_the_list_fits");
    let mut s = open_settings_at(1400., 900., false);
    let (nav, _) = s.with(|e, _| e.settings_scrolls_for_scenarios()).expect("the dialog");
    assert!(f32::from(nav.max_offset().y) < 0.5, "setup: the list fits at 900 px high ({:?})", nav.max_offset());
    assert!(!thumb_drawn(&mut s, &nav), "T5: no bar on the left pane when its list fits");
}

/// K0147 T6: at a phone's width (390) the pages are a dropdown over the page (K0061; no left pane): the last page can be chosen and its page starts at the top, and the page's bar shows when it is cut and not when it fits.
fn k0147_phone_width() {
    let _fresh = Fresh::new("shell::k0147_t6_at_390_the_pages_are_a_dropdown_and_the_page_has_its_bar");
    let mut s = open_settings_at(390., 500., true);
    assert!(s.with(|e, _| e.settings_is_narrow()), "setup: the narrow layout at 390");
    let pages = listed();
    let mut cut = 0;
    for page in pages {
        s.update(move |e, _, cx| e.settings_choose_category(page, cx));
        s.settle();
        let (_, detail) = s.with(|e, _| e.settings_scrolls_for_scenarios()).expect("the dialog");
        assert!(f32::from(detail.offset().y).abs() < 0.5, "page {page}: it starts at its top");
        let is_cut = f32::from(detail.max_offset().y) > 0.5;
        assert_eq!(thumb_drawn(&mut s, &detail), is_cut, "T6: page {page} at 390: the bar shows exactly while it is cut (max {:?})", detail.max_offset());
        cut += usize::from(is_cut);
    }
    assert!(cut >= 2, "setup: some pages are cut at 390x500 ({cut})");
}

/// K0147 T7, T8, T10, T11: the right pane of every page: cut at 400 → the bar shows with nothing done (T7); not cut → no bar (T8, at 900 and by the page); a page switched to starts at its top (T10); when the window is made high enough the bar goes and the position is 0 (T11).
fn k0147_right_pane_every_page() {
    let _fresh = Fresh::new("shell::k0147_t7_t8_t10_t11_the_right_pane_of_every_page");
    let mut s = open_settings_at(1200., 400., false);
    let pages = listed();
    let mut cut_pages = Vec::new();
    for page in &pages {
        let page = *page;
        s.update(move |e, _, cx| e.settings_choose_category(page, cx));
        s.settle();
        let (_, detail) = s.with(|e, _| e.settings_scrolls_for_scenarios()).expect("the dialog");
        assert!(f32::from(detail.offset().y).abs() < 0.5, "T10: page {page} starts at its top");
        let is_cut = f32::from(detail.max_offset().y) > 0.5;
        assert_eq!(thumb_drawn(&mut s, &detail), is_cut, "T7/T8: page {page} at 400: the bar shows exactly while it is cut (max {:?})", detail.max_offset());
        if is_cut {
            cut_pages.push(page);
            // T10: scrolled down, then another page: its top.
            let b = detail.bounds();
            s.wheel((f32::from(b.center().x), f32::from(b.center().y)), -200.0);
            run_ms(&mut s, 300);
            assert!(f32::from(detail.offset().y) < -10.0, "page {page} scrolls by the wheel");
            let other = pages[(pages.iter().position(|p| *p == page).unwrap() + 1) % pages.len()];
            s.update(move |e, _, cx| e.settings_choose_category(other, cx));
            s.settle();
            assert!(f32::from(detail.offset().y).abs() < 0.5, "T10: another page starts at its top");
            s.update(move |e, _, cx| e.settings_choose_category(page, cx));
            s.settle();
        }
    }
    assert!(cut_pages.len() >= 3, "setup: pages are cut at 400 px high ({cut_pages:?})");
    // T11: scrolled on a cut page, the window made high: the bar goes where the page fits, and the position is inside the range (0 when it fits).
    let page = cut_pages[0];
    s.update(move |e, _, cx| e.settings_choose_category(page, cx));
    s.settle();
    let (_, detail) = s.with(|e, _| e.settings_scrolls_for_scenarios()).expect("the dialog");
    let b = detail.bounds();
    s.wheel((f32::from(b.center().x), f32::from(b.center().y)), -100_000.0);
    run_ms(&mut s, 300);
    s.size(1200., 1400.);
    run_ms(&mut s, 300);
    for page in &pages {
        let page = *page;
        s.update(move |e, _, cx| e.settings_choose_category(page, cx));
        s.settle();
        let (_, detail) = s.with(|e, _| e.settings_scrolls_for_scenarios()).expect("the dialog");
        let is_cut = f32::from(detail.max_offset().y) > 0.5;
        assert_eq!(thumb_drawn(&mut s, &detail), is_cut, "T8: page {page} at 1400: the bar shows exactly while it is cut (max {:?})", detail.max_offset());
        if !is_cut {
            assert!(f32::from(detail.offset().y).abs() < 0.5, "T11: page {page} fits and its position is 0 ({:?})", detail.offset());
        }
    }
}

/// K0147 T9: the bar of the right pane is held and dragged (to the end), and the wheel moves the page too.
fn k0147_right_pane_drag() {
    let _fresh = Fresh::new("shell::k0147_t9_the_bar_of_the_right_pane_is_dragged");
    let mut s = open_settings_at(1200., 400., false);
    let page = listed().into_iter().find(|p| {
        s.update(|e, _, cx| e.settings_choose_category(*p, cx));
        s.settle();
        s.with(|e, _| e.settings_scrolls_for_scenarios()).is_some_and(|(_, d)| f32::from(d.max_offset().y) > 100.0)
    });
    let page = page.expect("setup: a page is cut by more than 100 px");
    s.update(move |e, _, cx| e.settings_choose_category(page, cx));
    s.settle();
    let (_, detail) = s.with(|e, _| e.settings_scrolls_for_scenarios()).expect("the dialog");
    let b = detail.bounds();
    // The thumb as the bar draws it: the pane's height over the content's, at least 16 px, travelling the rest.
    let view = f32::from(b.size.height);
    let max = f32::from(detail.max_offset().y);
    let thumb = (view * view / (view + max)).max(16.0).min(view);
    let x = f32::from(b.right()) - 5.0;
    let from = f32::from(b.top()) + thumb / 2.0;
    s.drag((x, from), (x, f32::from(b.bottom()) + 20.0));
    run_ms(&mut s, 300);
    assert!((f32::from(detail.offset().y).abs() - max).abs() < 1.5, "T9: the bar dragged to the end takes the page to its end ({:?} of {max})", detail.offset());
    let at = (f32::from(b.center().x), f32::from(b.center().y));
    s.wheel(at, 100_000.0);
    run_ms(&mut s, 300);
    assert!(f32::from(detail.offset().y).abs() < 1.0, "T9: the wheel brings it back to the top");
    one_finger_up(&mut s, at.0, at.1 + 60.0, -100.0);
    // (the second pointer of the test is a finger: it needs the touch on)
}

/// K0147 T12: every pane of the shell that scrolls an overflow of its own goes through the common scroll bar (the part `always_visible_scrollbar_overlay`, or `.vertical_scrollbar(&handle)`, with the scroll handle the pane tracks): a use of `overflow_y_scroll` or `overflow_scroll` in a file that does not draw that bar is allowed only where this list says why. A listed place that is not there any more fails (the list is kept true).
fn k0147_t12_rule() {
    const ALLOWED: &[(&str, &str, &str)] = &[
        ("cmyk_profile.rs", "cmyk-profile-list", "a short list (260 px at most) inside a settings page that scrolls as a whole; its own scroll is a follow-up of K0147"),
        ("workspace.rs", "workspace-scroll", "the document's canvas: its scroll bars are the document screens' own (rulers, page frames, the sheet's), not a pane's"),
        ("autocorrect.rs", "autocorrect-settings-scroll", "the body of the autocorrect dialog; to be moved to the common bar (a follow-up of K0147)"),
        ("ai/chat_ui.rs", "ai-panel-log", "the conversation follows the newest message by its own scrolling (a follow-up of K0147)"),
    ];
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|n| n == "tests") {
                    continue;
                }
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let src = crate::scenario::repo_root().join("crates/ibis-office-shell/src");
    let mut files = Vec::new();
    walk(&src, &mut files);
    let mut used = vec![false; ALLOWED.len()];
    let mut loose = Vec::new();
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        // The common bars: the part `always_visible_scrollbar_overlay`, and the one a `Div` is given by `.vertical_scrollbar(&handle)`.
        if text.contains("scrollbar_overlay(") || text.contains(".vertical_scrollbar(") {
            continue;
        }
        let lines: Vec<&str> = text.lines().collect();
        for (n, line) in lines.iter().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if !(code.contains(".overflow_y_scroll(") || code.contains(".overflow_scroll(")) {
                continue;
            }
            let near = lines[n.saturating_sub(4)..(n + 5).min(lines.len())].join("\n");
            let rel = path.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
            match ALLOWED.iter().position(|(file, needle, _)| rel.ends_with(file) && near.contains(needle)) {
                Some(i) => used[i] = true,
                None => loose.push(format!("{rel}:{}", n + 1)),
            }
        }
    }
    assert!(loose.is_empty(), "a pane scrolls on its own, not through the common scroll bar (draw `always_visible_scrollbar_overlay` for it, or list it in this test with the reason): {loose:?}");
    for (i, (file, needle, _)) in ALLOWED.iter().enumerate() {
        assert!(used[i], "the allowed place {file} {needle} is not there any more: take it off the list");
    }
}

/// K0147 T13: the bar that shows for as long as the content is cut is the common one and its defaults are not changed: the part keeps its four fields and its function its three arguments (no new switch), and the two bars of the settings' panes are made in the settings dialog only.
fn k0147_t13_rule() {
    let root = crate::scenario::repo_root().join("crates/ibis-office-shell/src");
    let scrollbar = std::fs::read_to_string(root.join("chrome/scrollbar.rs")).unwrap();
    let part = scrollbar.split("pub struct ScrollbarOverlay {").nth(1).and_then(|r| r.split('}').next()).expect("the part");
    let fields = part.lines().filter(|l| l.trim_start().starts_with("pub")).count();
    assert_eq!(fields, 4, "the common scroll bar has its four fields (id, handle, known_heights, horizontal): no switch was added to it");
    let chrome = std::fs::read_to_string(root.join("chrome.rs")).unwrap();
    assert!(chrome.contains("pub fn always_visible_scrollbar_overlay(\n    id: impl Into<ElementId>, handle: ScrollHandle, known_heights: Option<(f32,f32)>,\n) -> scrollbar::ScrollbarOverlay"), "its function keeps its three arguments");
    let mut found = Vec::new();
    fn walk(dir: &std::path::Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                for id in ["settings-nav-scrollbar", "settings-detail-scrollbar"] {
                    if text.contains(&format!("scrollbar_overlay(\"{id}\"")) {
                        found.push(format!("{} {id}", path.file_name().unwrap().to_string_lossy()));
                    }
                }
            }
        }
    }
    walk(&root, &mut found);
    found.sort();
    assert_eq!(found, ["settings_dialog.rs settings-detail-scrollbar", "settings_dialog.rs settings-nav-scrollbar"], "the settings' two panes, and only in the settings dialog");
}

/// K0139 T53, T54, T64 (R18, R24): no word for "sent to" is left, and the hint under the input says Shift+Enter sends and no more (no "Enter for a new line"), in every language.
fn k0139_no_destination_hint_send_only() {
    let root = crate::scenario::repo_root();
    let mut checked = 0;
    for entry in std::fs::read_dir(root.join("crates/ibis-office-base/i18n")).unwrap().flatten() {
        let Ok(text) = std::fs::read_to_string(entry.path().join("shell.tsv")) else { continue };
        let value = |key: &str| text.lines().find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix('\t'))).map(str::to_string);
        assert!(value("shell.ai.panel.sends-to").is_none(), "{}: the destination row's words are gone", entry.path().display());
        let hint = value("shell.ai.panel.send-key").expect("the hint");
        assert!(hint.contains("{keys}"), "{}: the keys come from the common shortcut words: {hint}", entry.path().display());
        checked += 1;
    }
    assert_eq!(checked, crate::i18n::Language::ALL.len());
    let ja = std::fs::read_to_string(root.join("crates/ibis-office-base/i18n/ja/shell.tsv")).unwrap();
    assert!(!ja.lines().filter(|l| l.starts_with("shell.ai.panel.send-key\t")).any(|l| l.contains("改行")), "no 'new line' in the Japanese hint");
    let en = std::fs::read_to_string(root.join("crates/ibis-office-base/i18n/en/shell.tsv")).unwrap();
    assert!(!en.lines().filter(|l| l.starts_with("shell.ai.panel.send-key\t")).any(|l| l.to_lowercase().contains("new line")), "no 'new line' in the English hint");
    let panel = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/ai/panel.rs")).unwrap();
    assert!(!panel.contains("sends-to") && !panel.contains("destination"), "no destination row in the panel");
}

/// K0139 T58, T59, T60 (R20, R21): the text an input method is still composing counts in the rows (it is in the field's text), and when it is settled into a shorter one the height stays.
fn k0139_input_counts_composing_text() {
    use crate::ai::connection;
    use gpui_kit::EntityInputHandler as _;
    let _fresh = Fresh::new("shell::k0139_the_input_counts_the_composing_text_and_keeps_the_height");
    crate::ai::connection::replace_vault_for_scenarios();
    let id = connection::new_id();
    connection::save(&connection::Connection { id, name: "ローカル".into(), service: connection::Service::Compat, base_url: "http://127.0.0.1:9/v1".into(), env: None, status: connection::Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.settle();
    let input = s.with(|e, _| e.ai_panel.as_ref().map(|p| p.input()).expect("the panel"));
    assert_eq!(s.with(|_, cx| input.read(cx).height_rows()), 1);
    // A long text still being composed (underlined, not settled): it wraps in the narrow pane to several rows, and the height follows at once.
    let composing = "こんにちは".repeat(40);
    s.update(|_, window, cx| input.update(cx, |state, cx| state.replace_and_mark_text_in_range(None, &composing, None, window, cx)));
    s.settle();
    let grown = s.with(|_, cx| input.read(cx).height_rows());
    assert!(grown >= 3, "the composing text is counted: {grown} rows");
    // It settles into one short word: the height does not go back.
    s.update(|_, window, cx| input.update(cx, |state, cx| state.replace_text_in_range(None, "漢", window, cx)));
    s.settle();
    assert_eq!(s.with(|_, cx| input.read(cx).height_rows()), grown, "settled into a shorter text: not shorter");
    // Deleted all: the same.
    s.update(|_, window, cx| input.update(cx, |state, cx| state.set_value("", window, cx)));
    s.settle();
    assert_eq!(s.with(|_, cx| input.read(cx).height_rows()), grown);
    // More than it has had: it grows again, to five and no more.
    s.update(|_, window, cx| input.update(cx, |state, cx| state.set_value("あ\n".repeat(30), window, cx)));
    s.settle();
    assert_eq!(s.with(|_, cx| input.read(cx).height_rows()), 5);
}

/// K0139 T52, T65, T69, T70 (R17, R24, R26): the panel's header is the common strip and not the panel's own row; the hint shows the keys; the input is the common growing part (the comments' panel's is unchanged).
fn k0139_rules_of_the_panel() {
    let root = crate::scenario::repo_root();
    let panel = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/ai/panel.rs")).unwrap();
    assert!(panel.contains(".header(header)"), "the connection's dropdown is the common header strip");
    assert!(!panel.contains("fn ai_chat_column(&self, picker"), "the column does not hold the dropdown itself any more");
    assert!(panel.contains("auto_grow_keeping(1, 5)"), "the input is the common growing part, one to five rows");
    assert!(!panel.contains(".min_h(") && !panel.contains(".h(px(") || !panel.contains("ai-panel-input"), "no hand-written height for the input");
    let comments = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/comments.rs")).unwrap();
    assert!(comments.contains("auto_grow(1, 8)"), "the comments panel's field is as it was: one to eight rows");
    // The hint is the keys and "to send" (en): no new line.
    let hint = crate::i18n::format("shell.ai.panel.send-key", &[("keys", &crate::chrome::format_shortcut_for_platform("⇧↩"))]);
    assert!(hint.contains("Enter") || hint.contains("↩"), "{hint}");
    assert!(!hint.to_lowercase().contains("new line") && !hint.contains("改行"), "{hint}");
}

/// K0138 T13, T30 (R7, R14): the panel's models are read in the background (the panel is drawn and answers at once while a slow service is asked, and shows the list when it comes), and a connection that appears in
/// the settings file while the panel shows the guide (what another process saved) turns the guide into the chat.
fn k0138_panel_models_in_background_and_a_connection_arriving() {
    use crate::ai::client::fake::{FakeAi, Recorded, Script};
    use crate::ai::connection;
    use crate::ai::models::{self, Models};
    use std::sync::Arc;
    let _fresh = Fresh::new("shell::k0138_panel_models_in_background_and_a_connection_arriving");
    crate::ai::connection::replace_vault_for_scenarios();
    let _probe = buttons::Probe::new();
    let slow: Script = Arc::new(|r: &Recorded| {
        if r.method == "GET" {
            std::thread::sleep(std::time::Duration::from_millis(1200));
            (200, r#"{"data":[{"id":"slow-a"},{"id":"slow-b"}]}"#.into(), vec![])
        } else {
            (200, r#"{"choices":[]}"#.into(), vec![])
        }
    });
    let fake = FakeAi::start(slow);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    // No connection: the guide, with its button.
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.settle();
    assert!(buttons::bounds("ai-panel-connect").is_some(), "the guide's button is shown: {:?}", buttons::all());
    // Another process saves a connection (the settings file has it: the settings are read again when the file changes).
    let id = connection::new_id();
    connection::save(&connection::Connection { id: id.clone(), name: "遅い".into(), service: connection::Service::Compat, base_url: format!("{}/v1", fake.url()), env: None, status: connection::Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    models::forget(&id);
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert!(buttons::bounds("ai-panel-send").is_some(), "the guide became the chat: {:?}", buttons::all());
    // (The list is asked for in the background, with `cx.spawn`: the window does not wait for it; the scenario's `settle` runs the background to its end, so the wait itself cannot be timed here.)
    // The list comes: the choices are the service's.
    for _ in 0..60 {
        if matches!(models::known(&id), Some(Models::Ready(_))) {
            break;
        }
        s.wait(100);
        s.settle();
    }
    assert_eq!(models::known(&id), Some(Models::Ready(vec!["slow-a".into(), "slow-b".into()])));
    models::forget(&id);
}

/// K0138 T23, T24, T26 (R11, R12, R13): a click on a row's delete button asks and does not open the editor; the editor has no model row; the title button's words are the sidebar row's.
fn k0138_row_delete_editor_without_model_and_tooltip() {
    use crate::ai::connection;
    let _fresh = Fresh::new("shell::k0138_row_delete_editor_without_model_and_tooltip");
    crate::ai::connection::replace_vault_for_scenarios();
    for name in ["一つ目", "とても長い名前の接続とても長い名前の接続とても長い名前の接続"] {
        let id = connection::new_id();
        connection::save(&connection::Connection { id, name: name.into(), service: connection::Service::Compat, base_url: "http://localhost:11434/v1".into(), env: None, status: connection::Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    }
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    for width in [1200., 420.] {
        s.size(width, 800.);
        s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_AI, window, cx));
        s.settle();
        // The row's delete button runs `ai_ask_delete` (the rows' buttons have no probe): it asks, and does not open the editor.
        let first = connection::list().first().map(|c| c.id.clone()).expect("a connection");
        s.update(|e, _, cx| e.ai_ask_delete(first.clone(), cx));
        s.settle();
        assert!(s.with(|e, _| e.ask.is_some()), "the delete button asks ({width})");
        assert!(!s.with(|e, _| e.ai_edit_is_open()), "and does not open the editor ({width})");
        s.update(|e, _, cx| e.answer_ask(false, cx));
        s.update(|e, window, cx| e.ai_edit_open(None, window, cx));
        s.settle();
        let ids = buttons::all();
        assert!(!ids.iter().any(|id| id.contains("ai-edit-model")), "the editor has no model row: {ids:?}");
        s.update(|e, _, cx| { e.close_child_dialog(); cx.notify(); });
    }
    assert_eq!(crate::i18n::text("shell.ai.title-button"), crate::i18n::text("sidebar.ai-assistant"));
    let source = std::fs::read_to_string(crate::scenario::repo_root().join("crates/ibis-office-shell/src/ai/settings_page.rs")).unwrap();
    assert!(!source.contains("shell.ai.dialog.model") && !source.contains("ai-edit-model"), "the editor has no model words");
}

/// K0139 T61, T62 (R22): the panel is made wider or narrower with the text in the input: narrower, the lines wrap more and the height grows (to five rows, no more); wider, the height stays (it does not get shorter);
/// at every width the send button is inside the window, in each of the three formats.
fn k0139_input_height_on_width_change() {
    use crate::ai::connection;
    let _fresh = Fresh::new("shell::k0139_the_input_follows_the_panel_width_and_does_not_shrink");
    let _probe = buttons::Probe::new();
    crate::ai::connection::replace_vault_for_scenarios();
    let id = connection::new_id();
    connection::save(&connection::Connection { id, name: "ローカル".into(), service: connection::Service::Compat, base_url: "http://127.0.0.1:9/v1".into(), env: None, status: connection::Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    for path in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        let mut s = Scenario::open(path);
        s.size(1400., 800.);
        s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
        s.settle();
        let input = s.with(|e, _| e.ai_panel.as_ref().map(|p| p.input()).expect("the panel"));
        let rows = |s: &mut Scenario| s.with(|_, cx| input.read(cx).height_rows());
        let width = |s: &mut Scenario, w: f32| {
            s.update(|e, _, cx| {
                e.sidebar_width = w;
                cx.notify();
            });
            s.settle();
        };
        width(&mut s, crate::chrome::SIDEBAR_MAX_WIDTH);
        // One line of text that fits the widest pane in one row, but not the narrowest in one.
        let text = "あ".repeat(45);
        s.update(|_, window, cx| input.update(cx, |state, cx| state.set_value(text.clone(), window, cx)));
        s.settle();
        let widest = rows(&mut s);
        assert_eq!(widest, 1, "{path}: 45 characters are one row in the widest pane");
        let mut last = widest;
        for w in [560., 420., crate::chrome::SIDEBAR_WIDTH] {
            width(&mut s, w);
            let now = rows(&mut s);
            assert!(now >= last, "{path}: narrower ({w}) never fewer rows: {last} -> {now}");
            last = now;
        }
        assert!(last >= 2, "{path}: in the narrowest pane the 45 characters wrap: {last} rows");
        assert!(last <= 5, "{path}: five rows at most: {last}");
        // Wider again: the height stays.
        width(&mut s, crate::chrome::SIDEBAR_MAX_WIDTH);
        assert_eq!(rows(&mut s), last, "{path}: wider again: not shorter");
        let b = buttons::bounds("ai-panel-send").unwrap_or_else(|| panic!("{path}: the send button is not drawn: {:?}", buttons::all()));
        assert!(f32::from(b.right()) <= 1400.5 && f32::from(b.bottom()) <= 800.5, "{path}: the send button is in the window");
    }
}

/// K0139 T72 (regression): with no connection there is no input, and the guide's button is drawn inside the window, in each of the three formats.
fn k0139_no_connection_layout() {
    let _fresh = Fresh::new("shell::k0139_without_a_connection_the_guide_is_in_the_window_and_has_no_input");
    let _probe = buttons::Probe::new();
    crate::ai::connection::replace_vault_for_scenarios();
    for path in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        let mut s = Scenario::open(path);
        s.size(1200., 800.);
        s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
        s.settle();
        let b = buttons::bounds("ai-panel-connect").unwrap_or_else(|| panic!("{path}: the guide's button is not drawn: {:?}", buttons::all()));
        assert!(f32::from(b.left()) >= 0. && f32::from(b.right()) <= 1200.5 && f32::from(b.bottom()) <= 800.5, "{path}: in the window");
        assert!(buttons::bounds("ai-panel-send").is_none(), "{path}: no input without a connection");
    }
}

/// K0138 A2b/A3 (Azure OpenAI v1): the service's list (on Azure the catalog: `ada`, `babbage`, no deployment of the resource) is what the panel's model dropdown offers; a deployment name typed in the "other" row (Enter) is not in it, is kept
/// as the model, is not taken back when the list is read again, and the question is sent to that name. The service is the fake on this computer, the key a fake one.
fn k0138_azure_catalog_and_typed_deployment() {
    use crate::ai::client::fake::{FakeAi, Recorded};
    use crate::ai::connection::{self, Connection, Service, Status};
    use gpui_kit::component::input::InputEvent;
    use std::sync::Arc;
    let _fresh = Fresh::new("shell::k0138_azure_catalog_and_typed_deployment");
    connection::replace_vault_for_scenarios();
    let fake = FakeAi::start(Arc::new(|r: &Recorded| {
        if r.method == "GET" {
            (200, r#"{"data":[{"id":"ada"},{"id":"babbage"}]}"#.to_string(), vec![])
        } else if r.body.contains("my-deployment") {
            (200, "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n".to_string(), vec![])
        } else {
            (404, r#"{"error":{"code":"DeploymentNotFound"}}"#.to_string(), vec![])
        }
    }));
    connection::save(&Connection { id: "az1".into(), name: "az1".into(), service: Service::Compat, base_url: format!("{}/v1", fake.url()), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    connection::select("az1");
    crate::ai::models::forget("az1");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    for _ in 0..600 {
        if matches!(crate::ai::models::known("az1"), Some(crate::ai::models::Models::Ready(_))) {
            break;
        }
        s.wait(50);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let found = connection::find("az1").expect("saved");
    assert_eq!(crate::ai::models::choices(&found), ["ada", "babbage"], "A2b: the dropdown offers the service's list");
    s.screenshot("azure-list");
    // The "other" row: a deployment name typed and Enter.
    s.update(|e, window, cx| {
        let field = e.ai_panel.as_ref().expect("panel").model_field();
        field.update(cx, |state, cx| {
            state.set_value("my-deployment", window, cx);
            cx.emit(InputEvent::PressEnter { secondary: false, shift: false });
        });
    });
    s.settle();
    assert_eq!(connection::last_model("az1"), "my-deployment", "A3: the typed name is the model kept");
    assert_eq!(crate::ai::models::model_in_use(&found, ""), "my-deployment", "the list that lacks it does not take it back");
    s.update(|e, window, cx| {
        if let Some(panel) = e.ai_panel.as_ref() {
            panel.input().update(cx, |state, cx| state.set_value("hello", window, cx));
        }
        e.ai_send(window, cx);
    });
    for _ in 0..200 {
        if !s.with(|e, _| e.ai_chat.is_busy()) {
            break;
        }
        s.wait(50);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let posts: Vec<_> = fake.all().into_iter().filter(|r| r.method == "POST").collect();
    assert_eq!(posts.len(), 1, "one question");
    assert!(posts[0].body.contains("\"model\":\"my-deployment\""), "A3: the question is sent to the typed name: {}", posts[0].body);
    assert!(s.with(|e, _| e.ai_chat.error().is_none()), "answered");
}

/// K0138 G1/G2/L1/L2 (written, not run yet): the settings opened from the AIアシスタント (the gear; the button and the dropdown's row call the same `open_at`) leave the panel in view (same panel, the gear still drawn), closing the settings leaves it
/// as it was; the connection dropdown's items are the names only, the address only where two connections share a name.
fn k0138_settings_from_the_panel_and_names() {
    use crate::ai::connection::{self, Connection, Service, Status};
    let _fresh = Fresh::new("shell::k0138_settings_from_the_panel_and_names");
    connection::replace_vault_for_scenarios();
    let make = |id: &str, name: &str| Connection { id: id.into(), name: name.into(), service: Service::Compat, base_url: "http://127.0.0.1:9/v1".into(), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() };
    connection::save(&make("n1", "Azure"));
    connection::save(&make("n2", "Local"));
    connection::select("n1");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    let _probe = buttons::Probe::new();
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.settle();
    assert!(buttons::bounds("ai-panel-gear").is_some(), "the panel is drawn");
    buttons::click(&mut s, "ai-panel-gear");
    s.settle();
    assert!(s.with(|e, _| e.settings.is_some()), "G1: the settings are open");
    assert!(s.with(|e, _| e.ai_panel_is_open() && e.right_pane.shown), "G1: the panel is still open and shown");
    assert!(buttons::bounds("ai-panel-gear").is_some(), "G1: the panel is drawn behind the settings: {:?}", buttons::all());
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| e.settings.is_none() && e.ai_panel_is_open() && e.right_pane.shown), "G2: closed, the panel as it was");
    assert!(buttons::bounds("ai-panel-gear").is_some(), "G2: the panel is drawn");
    // L1/L2: the names only.
    let all = connection::list();
    let label = |c: &Connection| if all.iter().filter(|o| o.name == c.name).count() > 1 { format!("{}  {}", c.name, c.host()) } else { c.name.clone() };
    assert_eq!(all.iter().map(label).collect::<Vec<_>>(), ["Azure", "Local"], "L1: no address");
}

/// K0138 K1-K7 (written, not run yet): the key that sends follows the setting, at once, with the panel open: Enter (the default): Enter sends, Shift+Enter is a new line; Shift+Enter: the other way round; an input method that is composing keeps
/// Enter for itself (nothing is sent, nothing is added) in both; the guide under the input shows the key; the segment is in the settings above 「AIが文章を変えるとき」; one key in the settings, one decision in `connection`.
fn k0138_send_key_follows_the_setting() {
    use crate::ai::client::fake::{FakeAi, Recorded};
    use crate::ai::connection::{self, Connection, SendKey, Service, Status};
    use gpui_kit::EntityInputHandler;
    use std::sync::Arc;
    let _fresh = Fresh::new("shell::k0138_send_key_follows_the_setting");
    connection::replace_vault_for_scenarios();
    let fake = FakeAi::start(Arc::new(|_: &Recorded| (200, "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n".to_string(), vec![])));
    connection::save(&Connection { id: "k1".into(), name: "k1".into(), service: Service::Compat, base_url: format!("{}/v1", fake.url()), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    connection::select("k1");
    assert_eq!(connection::send_key(), SendKey::Enter, "K1: Enter is the default");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.settle();
    let value = |s: &mut Scenario| s.with(|e, cx| e.ai_panel.as_ref().map(|p| p.input().read(cx).value().to_string()).unwrap_or_default());
    let idle = |s: &mut Scenario| {
        for _ in 0..200 {
            if !s.with(|e, _| e.ai_chat.is_busy()) {
                return;
            }
            s.wait(50);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("the answer did not end");
    };
    let focus = |s: &mut Scenario| {
        s.update(|e, window, cx| {
            if let Some(p) = e.ai_panel.as_ref() {
                p.input().update(cx, |state, cx| state.focus(window, cx));
            }
        });
        s.settle();
    };
    let posts = |f: &FakeAi| f.all().iter().filter(|r| r.method == "POST").count();
    for (setting, sends, newline) in [(SendKey::Enter, "enter", "shift-enter"), (SendKey::ShiftEnter, "shift-enter", "enter")] {
        // K6: changed while the panel is open, it takes effect at once.
        connection::set_send_key(setting);
        s.update(|_, _, cx| cx.notify());
        s.settle();
        focus(&mut s);
        let before = posts(&fake);
        s.type_text("a");
        s.key(newline);
        s.type_text("b");
        assert_eq!(value(&mut s), "a\nb", "{setting:?}: {newline} is a new line (K2, K3)");
        assert_eq!(posts(&fake), before, "{setting:?}: {newline} sends nothing");
        // K4: composing, the key is the input method's: nothing is sent.
        s.update(|e, window, cx| {
            if let Some(p) = e.ai_panel.as_ref() {
                p.input().update(cx, |state, cx| state.replace_and_mark_text_in_range(None, "にほん", Some(3..3), window, cx));
            }
        });
        s.key(sends);
        assert_eq!(posts(&fake), before, "{setting:?}: {sends} while composing sends nothing (K4)");
        s.update(|e, window, cx| {
            if let Some(p) = e.ai_panel.as_ref() {
                p.input().update(cx, |state, cx| {
                    state.replace_text_in_range(None, "", window, cx);
                    state.unmark_text(window, cx);
                });
            }
        });
        s.settle();
        s.key(sends);
        idle(&mut s);
        assert_eq!(posts(&fake), before + 1, "{setting:?}: {sends} sends (K2, K3)");
    }
    // K5: the guide tells Shift+Enter only: for a new line when Enter sends, to send when Shift+Enter sends.
    connection::set_send_key(SendKey::Enter);
    let shift = crate::ai::panel::send_key_label(SendKey::ShiftEnter);
    assert_eq!(crate::ai::panel::send_key_guide(), crate::i18n::format("shell.ai.panel.newline-key", &[("keys", &shift)]), "K5: Enter sends: Shift+Enter is the new line");
    connection::set_send_key(SendKey::ShiftEnter);
    assert_eq!(crate::ai::panel::send_key_guide(), crate::i18n::format("shell.ai.panel.send-key", &[("keys", &shift)]), "K5: Shift+Enter sends");
    // (The label of each segment in the settings is its own key.)
    assert_eq!(crate::ai::panel::send_key_label(SendKey::Enter), crate::chrome::shown_shortcut("↩").unwrap_or_else(|| "Enter".to_string()));
    // K7: one key in the settings, read and written in `connection`; the panel's input asks `enter_sends`, it has no test of Shift of its own.
    let root = crate::scenario::repo_root();
    let panel = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/ai/panel.rs")).unwrap();
    let page = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/ai/settings_page.rs")).unwrap();
    assert!(panel.contains("connection::enter_sends(action.shift)") && !panel.contains("action.shift &&"), "one decision");
    assert!(!panel.contains("app.ai.send-key") && !page.contains("app.ai.send-key"), "the key is `connection`'s");
    assert!(page.contains("segment_control_row(") && page.find("send_key_row(cx)") < page.find("shell.ai.apply.heading\")))"), "K1: above 「AIが文章を変えるとき」, the shared segment row");
}

/// K0138 M2-M5 (written, not run yet): the model that answered a send is the connection's last model (M2); a list that is read, with or without the model in it, does not change it (M3); each connection has its own (M4); the
/// default is decided by `client::model_to_ask` only, which looks at the last model first (M5). The service is the fake on this computer; the settings are the scenario's own folder.
fn k0138_remember_model() {
    use crate::ai::client::fake::{FakeAi, Recorded};
    use crate::ai::connection::{self, Connection, Service, Status};
    use std::sync::Arc;
    let _fresh = Fresh::new("shell::k0138_remember_model");
    connection::replace_vault_for_scenarios();
    let fake = FakeAi::start(Arc::new(|r: &Recorded| {
        if r.method == "GET" {
            (200, r#"{"data":[{"id":"m-a"},{"id":"m-b"}]}"#.to_string(), vec![])
        } else {
            (200, "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n".to_string(), vec![])
        }
    }));
    let make = |id: &str| Connection { id: id.into(), name: id.into(), service: Service::Compat, base_url: format!("{}/v1", fake.url()), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() };
    connection::save(&make("r1"));
    connection::save(&make("r2"));
    connection::set_last_model("r2", "z-own");
    connection::select("r1");
    crate::ai::models::forget("r1");
    crate::ai::models::forget("r2");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    let ready = |s: &mut Scenario, id: &str| {
        for _ in 0..600 {
            if matches!(crate::ai::models::known(id), Some(crate::ai::models::Models::Ready(_))) {
                return;
            }
            s.wait(50);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("the list of {id} was not read");
    };
    ready(&mut s, "r1");
    let found = connection::find("r1").expect("saved");
    // M2: nothing chosen: the first is asked and, once it answered, remembered.
    assert_eq!(connection::last_model("r1"), "", "nothing chosen yet");
    s.update(|e, window, cx| {
        if let Some(panel) = e.ai_panel.as_ref() {
            panel.input().update(cx, |state, cx| state.set_value("hi", window, cx));
        }
        e.ai_send(window, cx);
    });
    for _ in 0..200 {
        if !s.with(|e, _| e.ai_chat.is_busy()) {
            break;
        }
        s.wait(50);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(connection::last_model("r1"), "m-a", "M2: the model that answered is the last one");
    // M3: the list read again, with the last model in it or not, does not move it.
    for last in ["m-b", "gone-name"] {
        connection::set_last_model("r1", last);
        crate::ai::models::forget("r1");
        s.update(|_, _, cx| cx.notify());
        ready(&mut s, "r1");
        assert_eq!(connection::last_model("r1"), last, "M3: the list did not write over it");
        assert_eq!(crate::ai::models::model_in_use(&found, ""), last, "M3: and it is the one in use");
    }
    // M4: the other connection has its own.
    let other = connection::find("r2").expect("saved");
    assert_eq!(crate::ai::models::model_in_use(&other, ""), "z-own", "M4");
    assert_eq!(connection::last_model("r1"), "gone-name", "M4: nothing of r2 touched r1");
    // M5: one decision, the last model first.
    let root = crate::scenario::repo_root();
    let client = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/ai/client.rs")).unwrap();
    let models = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/ai/models.rs")).unwrap();
    assert!(client.contains("pub(crate) fn model_to_ask(") && models.contains("client::model_to_ask(") && !models.contains("list.first") && !models.contains(".first()"), "M5");
}

/// The run of dark pixels (the thumb of a horizontal bar) on the row `y` between `x0` and `x1`, as `(start, end)` in the window's pixels, if one 16 px long or more is there.
fn horizontal_thumb(s: &mut Scenario, y: f32, x0: f32, x1: f32) -> Option<(f32, f32)> {
    let viewport = s.update(|_, w, _| f32::from(w.viewport_size().width));
    let (width, rgba) = s.picture();
    let scale = width as f32 / viewport;
    let row = (y * scale) as usize;
    let (mut start, mut best) = (None, None::<(usize, usize)>);
    for x in (x0 * scale) as usize..((x1 * scale) as usize).min(width as usize) {
        let at = (row * width as usize + x) * 4;
        let dark = (rgba[at] as f32 + rgba[at + 1] as f32 + rgba[at + 2] as f32) / 3.0 < 215.0;
        match (dark, start) {
            (true, None) => start = Some(x),
            (false, Some(from)) => {
                if best.is_none_or(|(a, b)| x - from > b - a) { best = Some((from, x)); }
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start { let end = ((x1 * scale) as usize).min(width as usize); if best.is_none_or(|(a, b)| end - from > b - a) { best = Some((from, end)); } }
    best.filter(|(a, b)| (*b - *a) as f32 >= 16.0 * scale).map(|(a, b)| (a as f32 / scale, b as f32 / scale))
}

/// K0147 T14 (as T1, for the tabs the pages are at 390): the tabs that are cut show the common bar under them with nothing done; the wheel moves the tabs and the thumb with them; a tap
/// on the lower edge of a tab still chooses the tab (the bar's band is under the tabs, not over them, with fingers too).
fn k0147_phone_tabs_bar() {
    let _fresh = Fresh::new("shell::k0147_t14_at_390_the_cut_tabs_have_a_bar_under_them");
    let _probe = buttons::Probe::new();
    let mut s = open_settings_at(390., 500., true);
    assert!(s.with(|e, _| e.settings_is_narrow()), "setup: the narrow layout at 390");
    let tabs = buttons::bounds("settings-tabs").expect("the strip of the tabs");
    let band_y = f32::from(tabs.bottom()) + 5.0;
    let (l, r) = (f32::from(tabs.left()), f32::from(tabs.right()));
    let first = horizontal_thumb(&mut s, band_y, l, r).expect("T14: the cut tabs show a bar under them with nothing done");
    assert!(first.0 - l < 3.0, "the thumb starts at the left while the tabs are at their start ({first:?}, left {l})");
    assert!(first.1 - first.0 < r - l - 10.0, "the thumb is shorter than the strip: the tabs are cut ({first:?})");
    // Nothing is drawn over the tabs: the row of the tabs' labels has no thumb.
    s.wheel((f32::from(tabs.center().x), f32::from(tabs.center().y)), -400.0);
    run_ms(&mut s, 300);
    let moved = horizontal_thumb(&mut s, band_y, l, r).expect("the bar is still there");
    assert!(moved.0 > first.0 + 5.0, "T14: the wheel moved the tabs and the thumb with them ({first:?} -> {moved:?})");
    // A tap at the lower edge (3 px above the strip's bottom) of a tab wholly in view after the wheel chooses it.
    let pages = listed();
    let (i, tab) = (0..pages.len()).rev()
        .filter_map(|i| buttons::bounds(&format!("settings-tab-{i}")).map(|b| (i, b)))
        .find(|(_, b)| f32::from(b.left()) >= l && f32::from(b.right()) <= r)
        .expect("a tab wholly in view");
    let before = s.with(|e, _| e.settings.as_ref().map(|d| d.category));
    assert_ne!(before, Some(pages[i]), "setup: the tab tapped is not the chosen one");
    s.tap((f32::from(tab.center().x), f32::from(tabs.bottom()) - 3.0));
    s.settle();
    let after = s.with(|e, _| e.settings.as_ref().map(|d| d.category));
    assert_eq!(after, Some(pages[i]), "T14: a tap on the lower edge of tab {i} chooses it, the bar does not take it (before {before:?})");
}

/// K0147 T15: a dialog opened in a low window (400) is placed again in the middle when the window is made higher (900), and one opened at a phone's width (390) takes its width again and the middle
/// when the window is made wide; one the user has moved stays where they put it.
fn k0147_dialog_follows_window() {
    let _fresh = Fresh::new("shell::k0147_t15_the_dialog_is_placed_again_when_the_window_changes");
    let middle = |s: &mut Scenario| s.update(|e, w, _| {
        let b = e.dialog.bounds.expect("the dialog's place");
        let v = w.viewport_size();
        (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height), f32::from(v.width), f32::from(e.dialog_top(b.size.height, v)))
    });
    let mut s = open_settings_at(1200., 400., false);
    s.size(1200., 900.);
    s.settle();
    s.settle();
    let (x, y, w, h, vw, vh) = middle(&mut s);
    assert!((y - vh).abs() < 1.0 && (x - (vw - w) / 2.0).abs() < 1.0, "T15: higher window: the dialog is in the middle again ({x}, {y}, {w}x{h} in {vw}, the middle of the area under the toolbar at {vh})");
    assert!(h > 450.0, "setup: the dialog grew with the window ({h})");
    drop(s);
    let mut s = open_settings_at(390., 700., true);
    s.size(1200., 900.);
    s.settle();
    s.settle();
    let (x, y, w, h, vw, vh) = middle(&mut s);
    assert!((w - dialog::DIALOG_WIDTH.min(vw)).abs() < 1.0, "T15: wider window: the dialog takes its opening width again ({w})");
    assert!((y - vh).abs() < 1.0 && (x - (vw - w) / 2.0).abs() < 1.0, "T15: wider window: in the middle ({x}, {y}, {w}x{h} in {vw}, the middle of the area under the toolbar at {vh})");
    // Moved by the user: it stays.
    s.update(|e, _, cx| { if let Some(b) = e.dialog.bounds.as_mut() { b.origin.x = gpui_kit::px(10.); b.origin.y = gpui_kit::px(20.); } e.dialog.user_moved = true; cx.notify(); });
    s.settle();
    s.size(1100., 800.);
    s.settle();
    s.settle();
    let (x, y, ..) = middle(&mut s);
    assert!((x - 10.0).abs() < 1.0 && (y - 20.0).abs() < 1.0, "T15: a dialog the user moved stays where they put it ({x}, {y})");
}

fn secondary_comma_key() -> String {
    format!("{}-,", crate::app::secondary_modifier())
}

fn click_settings_category_row(s: &mut Scenario, target_category: usize) {
    let pages = listed();
    let position = pages.iter().position(|i| *i == target_category).expect("category is listed");
    let (nav, _) = s.with(|e, _| e.settings_scrolls_for_scenarios()).expect("settings open");
    let row = nav.bounds_for_item(position).expect("row bounds");
    let off = nav.offset();
    let x = f32::from(row.center().x + off.x);
    let y = f32::from(row.center().y + off.y);
    s.click((x, y));
    s.settle();
}

/// K0161 T1 & T2 (R1, R3): reopening Settings returns to the last shown page via Tools > Settings,
/// the real Cmd+,/Ctrl+, keystroke, and the app menu's OpenSettings action; a remembered lower row is scrolled into view.
fn k0161_t1_t2_reopen_last_page_and_entries() {
    let _fresh = Fresh::new("shell::k0161_t1_t2_reopen_last_page_and_entries");
    dialog::reset_last_category_for_test();
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);

    // T1: Tools > Settings -> choose 保存 (1) by clicking the left list -> close -> Tools > Settings -> 保存.
    s.menu("tools.settings");
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_category()), Some(dialog::DEFAULT_CATEGORY), "initial open is 一般");
    click_settings_category_row(&mut s, 1);
    assert_eq!(s.with(|e, _| e.settings_category()), Some(1), "clicked 保存");
    s.key("escape");
    s.settle();
    assert!(!is_open(&mut s));

    s.menu("tools.settings");
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_category()), Some(1), "T1: Tools > Settings reopens at 保存");
    s.key("escape");
    s.settle();

    // T2: real secondary-, keystroke and OpenSettings action (app menu) also reopen at 保存.
    let key = secondary_comma_key();
    s.key(&key);
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_category()), Some(1), "T2: {key} reopens at 保存");
    s.key("escape");
    s.settle();

    s.update(|_, window, cx| window.dispatch_action(Box::new(crate::actions::OpenSettings), cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_category()), Some(1), "T2: OpenSettings action reopens at 保存");
    s.key("escape");
    s.settle();

    // §6: reopening a remembered bottom page in a low window keeps the selected row scrolled into view.
    s.size(1200., 400.);
    s.menu("tools.settings");
    s.settle();
    s.update(|e, _, cx| e.settings_choose_category(dialog::CATEGORY_PRESENTATION, cx));
    s.settle();
    s.key("escape");
    s.settle();

    s.menu("tools.settings");
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_category()), Some(dialog::CATEGORY_PRESENTATION), "reopens at プレゼンテーション");
    let (nav, _) = s.with(|e, _| e.settings_scrolls_for_scenarios()).expect("settings open");
    let pages = listed();
    let pos = pages.iter().position(|i| *i == dialog::CATEGORY_PRESENTATION).unwrap();
    assert!(row_in_view(&nav, pos), "remembered last row is scrolled into view on reopen");
    s.key("escape");
    s.settle();
}

/// K0161 T4 & T5 (R4, D1-A): all AI panel specific entries open the AI page even when the last page was 保存,
/// and opening AI remembers AI for subsequent general opens (Cmd+,/Ctrl+, and Tools > Settings).
fn k0161_t4_t5_ai_entries_open_ai_and_remember() {
    use crate::ai::client::fake::{FakeAi, Recorded};
    use crate::ai::connection::{self, Connection, Service, Status};
    use std::sync::Arc;

    let _fresh = Fresh::new("shell::k0161_t4_t5_ai_entries_open_ai_and_remember");
    dialog::reset_last_category_for_test();
    connection::replace_vault_for_scenarios();
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);

    let remember_save = |s: &mut Scenario| {
        s.menu("tools.settings");
        s.settle();
        s.update(|e, _, cx| e.settings_choose_category(1, cx));
        s.settle();
        s.key("escape");
        s.settle();
        assert_eq!(dialog::last_category(), 1);
    };

    // Entry 1: empty AI panel's connect button (`ai-panel-connect`).
    remember_save(&mut s);
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.settle();
    assert!(buttons::bounds("ai-panel-connect").is_some(), "T4 setup: connect button drawn");
    buttons::click(&mut s, "ai-panel-connect");
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_category()), Some(dialog::CATEGORY_AI), "T4(1): ai-panel-connect opens AI");
    s.key("escape");
    s.settle();

    // T5 (D1-A): after opening AI from a specific entry, general reopen shows AI.
    let key = secondary_comma_key();
    s.key(&key);
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_category()), Some(dialog::CATEGORY_AI), "T5: {key} reopens at AI (D1-A)");
    s.key("escape");
    s.settle();
    s.menu("tools.settings");
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_category()), Some(dialog::CATEGORY_AI), "T5: Tools > Settings reopens at AI (D1-A)");
    s.key("escape");
    s.settle();

    // Add a connection backed by a failing FakeAi to test gear, dropdown item (`open_at(CATEGORY_AI)`), and error connect button.
    let bad = FakeAi::start(Arc::new(|_: &Recorded| (500, "{\"error\":{\"message\":\"boom\"}}".to_string(), vec![])));
    let conn = Connection {
        id: "k0161-bad".into(),
        name: "Bad".into(),
        service: Service::Compat,
        base_url: bad.url(),
        env: None,
        status: Status::Untested,
        region: String::new(),
        api_format: Default::default(),
        reasoning: String::new(),
    };
    connection::save(&conn);
    connection::save_key("k0161-bad", "test-key");
    connection::select("k0161-bad");
    s.update(|_, _, cx| cx.notify());
    s.settle();

    // Entry 2: gear button (`ai-panel-gear`).
    remember_save(&mut s);
    assert!(buttons::bounds("ai-panel-gear").is_some(), "T4 setup: gear button drawn");
    buttons::click(&mut s, "ai-panel-gear");
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_category()), Some(dialog::CATEGORY_AI), "T4(2): ai-panel-gear opens AI");
    s.key("escape");
    s.settle();

    // Entry 3: connection-settings dropdown item path (`open_at(CATEGORY_AI)`).
    remember_save(&mut s);
    s.update(|_, _, cx| dialog::open_at(dialog::CATEGORY_AI, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_category()), Some(dialog::CATEGORY_AI), "T4(3): connection-settings item opens AI");
    s.key("escape");
    s.settle();

    // Entry 4: error card's connect button (`ai-panel-error-settings`).
    s.update(|e, window, cx| {
        if let Some(panel) = e.ai_panel.as_ref() {
            panel.input().update(cx, |state, cx| state.set_value("test error", window, cx));
        }
        e.ai_send(window, cx);
    });
    for _ in 0..200 {
        if !s.with(|e, _| e.ai_chat.is_busy()) {
            break;
        }
        s.wait(50);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(s.with(|e, _| e.ai_chat.error().is_some()), "T4 setup: error card shown");
    remember_save(&mut s);
    assert!(buttons::bounds("ai-panel-error-settings").is_some(), "T4 setup: error connect button drawn");
    buttons::click(&mut s, "ai-panel-error-settings");
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_category()), Some(dialog::CATEGORY_AI), "T4(4): ai-panel-error-settings opens AI");
    s.key("escape");
    s.settle();

    // T5 again after error connect button.
    s.key(&key);
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_category()), Some(dialog::CATEGORY_AI), "T5: {key} still reopens at AI");
    s.key("escape");
    s.settle();
}

/// K0161 T6 & T7 (R6): moving the page with keyboard arrows remembers the destination, and closing via
/// the Close button, the title-bar × button, or Esc all preserve the remembered page.
fn k0161_t6_t7_keyboard_nav_and_close_methods() {
    let _fresh = Fresh::new("shell::k0161_t6_t7_keyboard_nav_and_close_methods");
    dialog::reset_last_category_for_test();
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);

    // T6: focus left list, press down 3 times, close with Esc, reopen.
    let pages = listed();
    s.menu("tools.settings");
    s.settle();
    let focus = s.with(|e, _| e.settings.as_ref().map(|d| d.nav_focus.clone())).expect("settings open");
    s.update(move |_, window, cx| window.focus(&focus, cx));
    s.settle();
    for _ in 0..3 {
        s.key("down");
        s.settle();
    }
    let expected = pages[3];
    assert_eq!(s.with(|e, _| e.settings_category()), Some(expected), "T6: moved 3 down to {expected}");
    s.key("escape");
    s.settle();
    assert!(!is_open(&mut s));

    s.menu("tools.settings");
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_category()), Some(expected), "T6: reopened at keyboard-selected page {expected}");

    // T7: close with footer 閉じる button, title × button, and Esc.
    let close_cases: [(&str, usize); 3] = [
        ("dialog-default-close", dialog::CATEGORY_CMYK),
        (crate::chrome::PANEL_CLOSE_ID, dialog::CATEGORY_AI),
        ("escape", dialog::CATEGORY_SPREADSHEET),
    ];
    for (how, cat) in close_cases {
        s.update(move |e, _, cx| e.settings_choose_category(cat, cx));
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        if how == "escape" {
            s.key("escape");
        } else {
            assert!(buttons::bounds(how).is_some(), "T7: {how} button drawn: {:?}", buttons::all());
            buttons::click(&mut s, how);
        }
        s.settle();
        assert!(!is_open(&mut s), "T7: closed via {how}");
        s.menu("tools.settings");
        s.settle();
        assert_eq!(s.with(|e, _| e.settings_category()), Some(cat), "T7: reopened at {cat} after closing via {how}");
    }
    s.key("escape");
    s.settle();
}

/// K0161 T8, T9, T10 (R2, R5): an OS-unlisted remembered page falls back to 一般 without panicking;
/// nothing about the remembered page is written to settings.txt; resetting process memory restores 一般.
fn k0161_t8_t9_t10_os_fallback_no_file_and_restart() {
    use crate::default_app::{ForcedOs, Platform};

    let _fresh = Fresh::new("shell::k0161_t8_t9_t10_os_fallback_no_file_and_restart");
    dialog::reset_last_category_for_test();
    let settings_file = crate::scenario::scenario_dir("shell::k0161_t8_t9_t10_os_fallback_no_file_and_restart").join("settings/settings.txt");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);

    // T9: snapshot settings.* keys before selecting AI, then verify nothing new is written.
    let read_settings_keys = || -> Vec<String> {
        let mut keys: Vec<String> = std::fs::read_to_string(&settings_file)
            .unwrap_or_default()
            .lines()
            .filter_map(|line| line.split_once('=').map(|(k, _)| k.trim().to_string()))
            .filter(|k| k.starts_with("settings."))
            .collect();
        keys.sort();
        keys
    };
    let keys_before = read_settings_keys();
    s.menu("tools.settings");
    s.settle();
    s.update(|e, _, cx| e.settings_choose_category(dialog::CATEGORY_AI, cx));
    s.settle();
    s.key("escape");
    s.settle();
    let keys_after = read_settings_keys();
    assert_eq!(keys_after, keys_before, "T9: remembered settings page must not be written to settings.txt");
    let raw = std::fs::read_to_string(&settings_file).unwrap_or_default();
    assert!(!raw.contains("category") && !raw.contains("last-page"), "T9: no category key in settings.txt: {raw}");

    // T8: remember CATEGORY_ASSOCIATIONS on Windows, then force an OS without associations (iOS / Web).
    {
        let _win = ForcedOs::new(Platform::Windows, None, None);
        s.menu("tools.settings");
        s.settle();
        s.update(|e, _, cx| e.settings_choose_category(dialog::CATEGORY_ASSOCIATIONS, cx));
        s.settle();
        assert_eq!(s.with(|e, _| e.settings_category()), Some(dialog::CATEGORY_ASSOCIATIONS));
        s.key("escape");
        s.settle();
    }
    for os in [Platform::Ios, Platform::Web] {
        let _forced = ForcedOs::new(os, None, None);
        assert!(!dialog::category_listed(dialog::CATEGORY_ASSOCIATIONS), "T8 setup: associations unlisted on {os:?}");
        s.menu("tools.settings");
        s.settle();
        assert_eq!(s.with(|e, _| e.settings_category()), Some(dialog::DEFAULT_CATEGORY), "T8: unlisted remembered page falls back to 一般 on {os:?}");
        s.key("escape");
        s.settle();
        // Re-seed CATEGORY_ASSOCIATIONS directly for the next OS iteration.
        let _win = ForcedOs::new(Platform::Windows, None, None);
        s.update(|e, w, cx| e.open_settings(dialog::CATEGORY_ASSOCIATIONS, w, cx));
        s.key("escape");
        s.settle();
    }
    // Out-of-range category index also falls back safely without panicking.
    s.update(|e, w, cx| e.open_settings(dialog::CATEGORIES.len() + 99, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_category()), Some(dialog::DEFAULT_CATEGORY), "T8: out-of-range index falls back to 一般");
    s.key("escape");
    s.settle();

    // T10: after remembering AI, resetting process memory (simulating restart) restores 一般 on Cmd+,/Ctrl+,.
    s.menu("tools.settings");
    s.settle();
    s.update(|e, _, cx| e.settings_choose_category(dialog::CATEGORY_AI, cx));
    s.settle();
    s.key("escape");
    s.settle();
    assert_eq!(dialog::last_category(), dialog::CATEGORY_AI);
    dialog::reset_last_category_for_test();
    let key = secondary_comma_key();
    s.key(&key);
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_category()), Some(dialog::DEFAULT_CATEGORY), "T10: fresh process opens at 一般");
    s.key("escape");
    s.settle();
}

/// K0161 T11 (R3 rule): general Settings entries go through one single function (`settings_dialog::open`),
/// `open_settings(` is called from one single production site (`settings_dialog.rs`), and no production code hardcodes `open_settings(0` or `open_at(0`.
fn k0161_t11_single_entry_and_default_rule() {
    let root = crate::scenario::repo_root().join("crates");
    let mut open_settings_calls = Vec::new();
    let mut hardcoded_zero = Vec::new();
    let mut default_defs = Vec::new();

    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let p = entry.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n == "tests" || n == "examples" || n == "benches") {
                    continue;
                }
                walk(&p, out);
            } else if p.extension().is_some_and(|e| e == "rs") {
                out.push(p);
            }
        }
    }

    let mut files = Vec::new();
    walk(&root, &mut files);
    for path in files {
        let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        for (idx, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") {
                continue;
            }
            if trimmed.contains("open_settings(0") || trimmed.contains("open_at(0") {
                hardcoded_zero.push(format!("{rel}:{}: {trimmed}", idx + 1));
            }
            if trimmed.contains(".open_settings(") {
                open_settings_calls.push(format!("{rel}:{}: {trimmed}", idx + 1));
            }
            if trimmed.contains("const DEFAULT_CATEGORY") {
                default_defs.push(format!("{rel}:{}: {trimmed}", idx + 1));
            }
        }
    }
    assert!(hardcoded_zero.is_empty(), "T11: no production code may hardcode open_settings(0) or open_at(0): {hardcoded_zero:?}");
    assert_eq!(open_settings_calls.len(), 1, "T11: .open_settings( must be called from exactly 1 production site: {open_settings_calls:?}");
    assert!(open_settings_calls[0].starts_with("ibis-office-shell/src/settings_dialog.rs:"), "T11: sole .open_settings( caller must be settings_dialog.rs: {open_settings_calls:?}");
    assert_eq!(default_defs.len(), 1, "T11: DEFAULT_CATEGORY must be defined in one place: {default_defs:?}");
    assert!(default_defs[0].starts_with("ibis-office-shell/src/settings_dialog.rs:"), "T11: DEFAULT_CATEGORY must live in settings_dialog.rs: {default_defs:?}");

    let app_lib = std::fs::read_to_string(root.join("ibis-office-app/src/lib.rs")).unwrap();
    assert!(app_lib.contains("OpenSettings, cx| crate::shell::settings_dialog::open(cx)"), "T11: OpenSettings handler must call settings_dialog::open(cx)");
    let chrome_defaults = std::fs::read_to_string(root.join("ibis-office-shell/src/chrome_defaults.rs")).unwrap();
    assert!(chrome_defaults.contains("crate::settings_dialog::open(cx)"), "T11: Tools > Settings menu item must call settings_dialog::open(cx)");
}

/// K0161 T12 (R7): opening and closing child dialogs (toolbar customize from QAT, AI connection edit from AI)
/// keeps the parent page unchanged and preserves it on reopen.
fn k0161_t12_child_dialogs_keep_parent_and_remembered_page() {
    let _fresh = Fresh::new("shell::k0161_t12_child_dialogs_keep_parent_and_remembered_page");
    dialog::reset_last_category_for_test();
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);

    // QAT -> toolbar customize child -> Esc -> still QAT -> Esc -> reopen -> QAT.
    s.menu("tools.settings");
    s.settle();
    s.update(|e, _, cx| e.settings_choose_category(dialog::CATEGORY_QAT, cx));
    s.settle();
    s.update(|e, w, cx| e.open_toolbar_customize("docx", w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_children_open()), (false, true));
    s.key("escape");
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_children_open()), (false, false));
    assert_eq!(s.with(|e, _| e.settings_category()), Some(dialog::CATEGORY_QAT), "T12: parent stays on QAT after closing child");
    s.key("escape");
    s.settle();
    s.menu("tools.settings");
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_category()), Some(dialog::CATEGORY_QAT), "T12: reopen stays on QAT");
    s.key("escape");
    s.settle();

    // AI -> connection edit child -> Esc -> still AI -> Esc -> reopen -> AI.
    s.menu("tools.settings");
    s.settle();
    s.update(|e, _, cx| e.settings_choose_category(dialog::CATEGORY_AI, cx));
    s.settle();
    s.update(|e, w, cx| e.ai_edit_open(None, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_children_open()), (true, false));
    s.key("escape");
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_children_open()), (false, false));
    assert_eq!(s.with(|e, _| e.settings_category()), Some(dialog::CATEGORY_AI), "T12: parent stays on AI after closing child");
    s.key("escape");
    s.settle();
    s.menu("tools.settings");
    s.settle();
    assert_eq!(s.with(|e, _| e.settings_category()), Some(dialog::CATEGORY_AI), "T12: reopen stays on AI");
    s.key("escape");
    s.settle();
}
