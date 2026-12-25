// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! ツール > 設定… (⌘,): the app's settings, a modal dialog inside the window the user is in (the common dialog: the panel of
//! `SidebarPanel::modal_named("settings_dialog")`, not a window of its own), master–detail as the system's settings are: the
//! categories on the left, the selected one's settings on the right, with the splitter between them dragged by the pointer (the
//! left pane's width is kept in the app's settings file: `settings.nav-width`). 一般 > 言語 chooses the UI's language (the
//! system's, English or Japanese); every window shows it at once. The クイック アクセス ツール バー's commands are a reorderable
//! table (rows dragged, a trash button per row) with an add button that opens the common searchable menu, centred in the dialog.
use std::sync::atomic::{AtomicUsize, Ordering};

use gpui_kit::component::scroll::ScrollbarMode;
use gpui_kit::component::theme::Theme;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::chrome::{
    BORDER, FontDropdown, MenuEntry, MenuItem, SELECTED_ROW_BG, SidebarPanel, TEXT, action_button, dropdown_row, panel_note, section_heading,
};
use crate::chrome::control_row;
use crate::chrome::binding::{Binding, settings_checkbox, settings_choice, settings_number};
#[cfg(not(target_family = "wasm"))]
use crate::chrome::binding::settings_radios_row;
use crate::editor::BaseEditor;
use crate::i18n::{self, Language, LanguageSetting, text};
use crate::palette::rgb;

/// The categories on the left (the ids of their names).
pub(crate) const CATEGORIES: [&str; 10] = [
    "settings.general", "settings.save", "settings.trust", "settings.qat", "settings.cmyk", "settings.ai", "settings.associations", "settings.document", "settings.spreadsheet",
    "settings.presentation",
];
/// The categories from this one on are the formats' (the others are the whole app's): the list leaves a gap before them.
const FIRST_FORMAT_CATEGORY: usize = 7;
/// 拡張子の関連付け (K0106): the Explorer's thumbnails and previews; for Windows only (the others do not list it).
pub const CATEGORY_ASSOCIATIONS: usize = 6;

/// Whether the category is listed on this OS.
pub fn category_listed(index: usize) -> bool {
    match index {
        CATEGORY_ASSOCIATIONS => crate::settings_associations::available(),
        // The first Android edition has no AIアシスタント (K0301).
        CATEGORY_AI => crate::mobile_os::has_online_features(),
        _ => true,
    }
}
/// The index of 保存 in [`CATEGORIES`] (#417 T36).
pub const CATEGORY_SAVE: usize = 1;
/// The index of クイック アクセス ツール バー in [`CATEGORIES`].
pub const CATEGORY_QAT: usize = 3;
/// The index of CMYK のプロファイル in [`CATEGORIES`].
pub const CATEGORY_CMYK: usize = 4;
/// The index of スプレッドシート in [`CATEGORIES`].
/// The index of AI in [`CATEGORIES`] (設定 > AI: the AI接続情報, #229).
pub const CATEGORY_AI: usize = 5;
pub const CATEGORY_SPREADSHEET: usize = 8;
/// The index of ドキュメント and of プレゼンテーション.
pub const CATEGORY_DOCUMENT: usize = 7;
pub(crate) const CATEGORY_PRESENTATION: usize = 9;

/// The key of the left pane's width (px) in the app's settings file; an absent or unreadable value is [`NAV_WIDTH_DEFAULT`].
pub(crate) const NAV_WIDTH_KEY: &str = "settings.nav-width";
pub(crate) const NAV_WIDTH_DEFAULT: f32 = 180.;
pub(crate) const NAV_WIDTH_MIN: f32 = 120.;
pub(crate) const NAV_WIDTH_MAX: f32 = 320.;
/// The dialog's size when it opens (it can be moved and resized as the common dialogs are).
/// 780 (was 720): with `NAV_WIDTH_DEFAULT` (180), the Japanese file-associations table fits its three column headings and the longest format name/extensions on one line (K0238).
pub const DIALOG_WIDTH: f32 = 780.;
/// Below this width the left navigation switches to top tabs (K0061, K0238 T6).
pub(crate) const NARROW_WIDTH: f32 = 720.;
// 520 (it was 480): the list of the pages on the left fits at this height (K0147; at 480 the last pages were cut by 30 px).
pub(crate) const DIALOG_HEIGHT: f32 = 520.;

/// The left pane's width kept in the settings file, within its limits.
pub(crate) fn nav_width() -> f32 {
    crate::settings::get(NAV_WIDTH_KEY).and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).map_or(NAV_WIDTH_DEFAULT, |v| v.clamp(NAV_WIDTH_MIN, NAV_WIDTH_MAX))
}

/// Keep the left pane's width (whole pixels) in the settings file.
pub(crate) fn set_nav_width(width: f32) {
    crate::settings::set(NAV_WIDTH_KEY, &format!("{}", width.clamp(NAV_WIDTH_MIN, NAV_WIDTH_MAX).round() as i32));
}

/// The keys of the list of the pages that the window also binds (page down and page up are the slides' next and previous, home and end the line's): in this context they are the list's own, and the list's row is brought into view.
pub(crate) const NAV_KEY_CONTEXT: &str = "SettingsNav";

actions!(settings_nav, [SettingsNavPageDown, SettingsNavPageUp, SettingsNavHome, SettingsNavEnd]);

/// The keys of the list of the pages (called with the dialog's own, `dialog::init`).
pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("pagedown", SettingsNavPageDown, Some(NAV_KEY_CONTEXT)),
        KeyBinding::new("pageup", SettingsNavPageUp, Some(NAV_KEY_CONTEXT)),
        KeyBinding::new("home", SettingsNavHome, Some(NAV_KEY_CONTEXT)),
        KeyBinding::new("end", SettingsNavEnd, Some(NAV_KEY_CONTEXT)),
    ]);
}

/// What the dialog keeps while it is open (the editor's `settings`).
pub struct SettingsDialog {
    /// The category shown (0: 一般).
    pub(crate) category: usize,
    /// The left pane's width: read from the settings file when the dialog opens, written when the splitter is let go.
    pub(crate) nav_width: f32,
    /// The splitter being dragged: where the pointer was (x) and the width then.
    pub(crate) nav_drag: Option<(f32, f32)>,
    /// ツールバーのカスタマイズ while it is open (it is drawn instead of the settings).
    pub(crate) customize: Option<crate::toolbar_customize::ToolbarCustomize>,
    /// The CMYK profiles found in the OS's places (scanned when the category is first shown), and what the last choice said.
    pub cmyk_found: Option<Vec<crate::cmyk_profile::ProfileInfo>>,
    pub(crate) cmyk_message: Option<SharedString>,
    /// The dialog AI接続情報編集 while it is open (it is drawn instead of the settings).
    pub(crate) ai_edit: Option<crate::ai::settings_page::AiEdit>,
    /// The AI接続情報 table: the focus its keys work under, and the row they are on.
    pub(crate) ai_focus: FocusHandle,
    pub(crate) ai_row: Option<usize>,
    /// The scrolling of the left pane (the list of the pages) and of the right pane (the page), and the focus the left pane's keys (up and down) work under. Both panes show a scroll bar for as long as their content is cut.
    pub(crate) nav_scroll: ScrollHandle,
    pub(crate) detail_scroll: ScrollHandle,
    pub(crate) nav_focus: FocusHandle,
    /// Category row position to scroll into view once the left pane has laid out its items (K0161).
    pub(crate) nav_reveal: Option<usize>,
}

/// The default category shown when the process has not opened Settings yet (0: 一般, K0161 D2).
pub const DEFAULT_CATEGORY: usize = 0;

/// The category last shown in this process (K0161: in-memory only, never written to the settings file).
static LAST_CATEGORY: AtomicUsize = AtomicUsize::new(DEFAULT_CATEGORY);

/// Normalize a remembered category to one listed on this OS, falling back to [`DEFAULT_CATEGORY`] (K0161 R5).
fn resolve_listed_category(index: usize) -> usize {
    if index < CATEGORIES.len() && category_listed(index) {
        index
    } else {
        DEFAULT_CATEGORY
    }
}

/// The category that a general Settings entry opens at (K0161).
pub fn last_category() -> usize {
    resolve_listed_category(LAST_CATEGORY.load(Ordering::Relaxed))
}

/// Record `index` as the last shown category for this process.
fn remember_category(index: usize) {
    let clamped = if index < CATEGORIES.len() { index } else { DEFAULT_CATEGORY };
    LAST_CATEGORY.store(clamped, Ordering::Relaxed);
}

/// Reset the remembered Settings category to [`DEFAULT_CATEGORY`] (for scenarios and tests, K0161 T10).
#[cfg(any(test, feature = "scenarios"))]
pub fn reset_last_category_for_test() {
    LAST_CATEGORY.store(DEFAULT_CATEGORY, Ordering::Relaxed);
}

/// ツール > 設定… (and the app menu's 設定…): open the dialog in the editor window the user is in (the active one, else any editor
/// window; with none open, a start window is opened for it), at the last category shown in this process (K0161). Deferred: the
/// action comes while the window with the keys is being updated, when its editor cannot be updated.
pub fn open(cx: &mut App) {
    open_at(last_category(), cx)
}

/// As [`open`], with the category `category` shown.
pub(crate) fn open_at(category: usize, cx: &mut App) {
    cx.defer(move |cx| {
        let mut found = editor_window(cx);
        if found.is_none() {
            crate::app::open_editor(None, None, cx);
            found = editor_window(cx);
        }
        if let Some((handle, editor)) = found {
            let _ = handle.update(cx, |_, window, cx| {
                editor.update(cx, |editor, cx| open_in_editor(editor, category, window, cx));
                window.activate_window();
            });
        }
    });
}

/// Open the settings dialog synchronously on `editor` at `category` (sole `.open_settings(` call site, K0161 T11).
pub fn open_in_editor(editor: &mut BaseEditor, category: usize, window: &mut Window, cx: &mut Context<BaseEditor>) {
    editor.open_settings(category, window, cx);
}

/// The editor window to show the dialog in: the active window when it is one, else the first.
fn editor_window(cx: &mut App) -> Option<(AnyWindowHandle, Entity<BaseEditor>)> {
    use gpui_kit::component::Root;
    let of = |handle: AnyWindowHandle, cx: &mut App| -> Option<(AnyWindowHandle, Entity<BaseEditor>)> {
        let root = handle.downcast::<Root>()?;
        let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<BaseEditor>().ok()).ok().flatten()?;
        Some((handle, editor))
    };
    if let Some(found) = cx.active_window().and_then(|w| of(w, cx)) {
        return Some(found);
    }
    cx.windows().into_iter().find_map(|w| of(w, cx))
}

/// Choose the UI's language: saved, and every window drawn again in it (the
/// app's own menu bar too).
pub fn choose_language(setting: LanguageSetting, cx: &mut App) {
    i18n::set_setting(setting);
    note_docx_marks_changed();
    crate::app::set_app_menus(cx);
    cx.refresh_windows();
}

/// 地域の設定 was chosen: the setting is written, open workbooks reformat their cached cell
/// display text immediately without marking them dirty (#467 R9), and all windows redraw.
pub fn choose_region(value: &str, cx: &mut App) {
    crate::settings::set(crate::region_setting::KEY, value);
    crate::region_setting::apply();
    cx.defer(|cx| {
        refresh_open_workbooks_for_region(cx);
        cx.refresh_windows();
    });
}

/// Recomputes cached numeric display text and bumps layout generation on every open tab across
/// all windows so cells, status bars, and charts follow a regional setting change immediately (#467).
fn refresh_open_workbooks_for_region(cx: &mut App) {
    for handle in cx.windows() {
        let Some(root) = handle.downcast::<gpui_kit::component::Root>() else { continue };
        let Ok(Some(editor)) = root.update(cx, |root, _, _| root.view().clone().downcast::<BaseEditor>().ok()) else { continue };
        editor.update(cx, |editor, cx| {
            for tab in &mut editor.tabs {
                tab.document.presentation_mut().refresh_sheet_formatted_texts();
                tab.resources.forget_layouts();
            }
            cx.notify();
        });
    }
}

/// 操作（タッチ）was chosen (K0113): the setting `app.input.touch-mode` is written and every open window draws again with the new value (the value is read from the setting
/// each time, so the windows of the process, the start window and the dialogs included, follow at once).
pub fn choose_touch_mode(setting: ibis_office_base::touch_mode::Setting, cx: &mut App) {
    crate::settings::set(ibis_office_base::touch_mode::SETTING_KEY, setting.value());
    cx.refresh_windows();
}

/// The name of a choice of 操作 (自動 shows what the value is now).
fn touch_mode_label(setting: ibis_office_base::touch_mode::Setting, now_touch: bool) -> SharedString {
    use ibis_office_base::touch_mode::Setting;
    match setting {
        Setting::Auto => i18n::format("settings.touch-mode.auto", &[("now", &i18n::text(if now_touch { "settings.touch-mode.now-touch" } else { "settings.touch-mode.now-mouse" }))]).into(),
        Setting::Touch => i18n::text("settings.touch-mode.touch"),
        Setting::Mouse => i18n::text("settings.touch-mode.mouse"),
    }
}

/// The name of a choice of 地域の設定.
fn region_label(value: &str) -> SharedString {
    match value {
        crate::region_setting::SYSTEM => i18n::text("settings.region.system"),
        name => name.to_string().into(), // i18n-ok（地域の名前（ja-JP など）。どの言語でも同じ）
    }
}

/// The choices of the language list: the system's, then the 19 languages by their own names (the order of `languages.tsv`), with the labels shown.
pub fn language_choices() -> Vec<(LanguageSetting, SharedString)> {
    std::iter::once(LanguageSetting::System).chain(Language::ALL.into_iter().map(LanguageSetting::Fixed)).map(|choice| (choice, choice_label(choice))).collect()
}

/// The name of a choice of language, in the UI's language.
fn choice_label(setting: LanguageSetting) -> SharedString {
    match setting {
        LanguageSetting::System => i18n::text("settings.language.system"),
        // A language's own name, as systems list them.
        LanguageSetting::Fixed(language) => ibis_office_base::i18n::own_name(language).into(), // i18n-ok（言語の自称（母語での表記）。English と並べて自称のまま。迷った：母語表記）
    }
}

/// Changes the auto-recovery's config and keeps it.
#[cfg(not(target_family = "wasm"))]
fn autorecover_update(change: impl FnOnce(&mut crate::autorecover::AutoRecoverConfig)) {
    let old = crate::autorecover::load_autorecover_config();
    let mut c = old.clone();
    change(&mut c);
    crate::autorecover::change_autorecover_config(&old, &c);
}

/// The key of 起動時のリンクの確認 (the warning bar of a workbook that links others): off when `0`.
pub const LINKS_WARNING_KEY: &str = "trust.links-warning";

/// Whether a workbook with links to others shows the warning bar when it is opened.
pub fn links_warning_enabled() -> bool {
    crate::settings::get(LINKS_WARNING_KEY).as_deref() != Some("0")
}

/// The key of 数式バーの英数フォント (GitHub issue #149): the family the formula bar's text is drawn in; absent or empty is the app's font.
pub(crate) const FORMULA_BAR_FONT_KEY: &str = "xlsx.formula-bar.font";

/// The family chosen for the formula bar's text, if one is.
pub fn formula_bar_font() -> Option<String> {
    crate::settings::get(FORMULA_BAR_FONT_KEY).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// The font list of 数式バーの英数フォント (the common font dropdown) and the text its button shows. Choosing a font keeps it at once and
/// draws every window again. The first item, 既定（アプリの書体）, takes the setting off (the formula bar is drawn in the app's font, `app_font`),
/// and is what the button shows while no font is chosen (not the app font's internal name) (GitHub issue #149).
pub(crate) fn formula_bar_font_menu(app_font: String) -> (String, Vec<MenuEntry>) {
    font_setting_menu(FORMULA_BAR_FONT_KEY, "settings-formula-bar-font", "settings-formula-bar-font-default", text("settings.spreadsheet.formula-bar-font-default"), app_font)
}

/// The font list of a font setting kept under `key` (see [`formula_bar_font_menu`]); `default_label` is the first item, which takes the
/// setting off, and `app_font` the family that also means "off".
pub(crate) fn font_setting_menu(key: &'static str, id: &'static str, default_id: &'static str, default_label: SharedString, app_font: String) -> (String, Vec<MenuEntry>) {
    let chosen = crate::settings::get(key).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let current = chosen.clone().unwrap_or_else(|| default_label.to_string());
    let default_item: MenuEntry = MenuItem::new(default_id, default_label)
        .checked(chosen.is_none())
        .on(move |_, _, cx| {
            crate::settings::remove(key);
            cx.refresh_windows();
            cx.notify();
        })
        .into();
    let entries = crate::font_list::build_font_menu_entries(id, vec![default_item], chosen.as_deref(), move |name, _, _, cx| {
        if name == app_font {
            crate::settings::remove(key);
        } else {
            crate::settings::set(key, name);
        }
        cx.refresh_windows();
        cx.notify();
    });
    (current, entries)
}

/// The keys of the font a text file (.csv, .tsv, .txt) is shown in when it is opened (GitHub issue #243): the family and the size in points.
/// Absent is the usual (游ゴシック, 12 pt).
pub(crate) const CSV_FONT_KEY: &str = "xlsx.csv.font";
pub(crate) const CSV_FONT_SIZE_KEY: &str = "xlsx.csv.font-size";
/// The usual size of a text file's cells, and the limits of the size that can be chosen.
pub(crate) const CSV_FONT_SIZE_DEFAULT: f32 = 12.;
const CSV_FONT_SIZE_RANGE: (f32, f32) = (1., 409.);

/// The size chosen for a text file's cells (points), within its limits.
pub fn csv_cell_pt() -> f32 {
    crate::settings::get(CSV_FONT_SIZE_KEY).and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).map_or(CSV_FONT_SIZE_DEFAULT, |v| v.clamp(CSV_FONT_SIZE_RANGE.0, CSV_FONT_SIZE_RANGE.1))
}

/// The font a text file is opened in: `None` while neither the family nor the size is chosen (the usual font, no extra work on open). In the UI of
/// another East Asian language than Japanese (Chinese, Korean) the usual font is that language's new workbook's (`LocaleDefaults::xlsx_font`: DengXian,
/// Microsoft JhengHei, Malgun Gothic), not the Japanese 游ゴシック (GitHub #491; the setting's words name it).
pub fn csv_font() -> Option<ibis_formats::csv::CsvFont> {
    let name = crate::settings::get(CSV_FONT_KEY).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let size = crate::settings::get(CSV_FONT_SIZE_KEY).is_some();
    let east_asian = !matches!(ibis_formats::ui_east_asian_script(), "Jpan");
    if name.is_none() && !size && !east_asian {
        return None;
    }
    let usual = || if east_asian { ibis_formats::LocaleDefaults::for_locale(crate::i18n::language().tag()).xlsx_font.to_string() } else { ibis_formats::csv::DEFAULT_FONT.to_string() };
    Some(ibis_formats::csv::CsvFont { name: name.unwrap_or_else(usual), size_pt: csv_cell_pt() })
}

/// 編集記号 (GitHub issue #262): the marks a document window always shows, as Word's オプション > 表示 > 常に画面に表示する編集記号 lists them. Each is
/// kept as `1` or `0` under `docx.marks.<name>`; the third is the default when the key is absent, Word's: タブ・スペース・隠し文字・任意指定のハイフン・任意指定の改行 are off (GitHub issue #262's
/// reopen: Word shows them only with ［編集記号の表示/非表示］ or its setting; only the items a user changed are written, so nothing is migrated). 段落記号・アンカー are on (Word 16.0.20625, Japanese, 2026-12-02: オプション > 表示 > 常に画面に表示する編集記号 of a profile whose marks nobody had set:
/// タブ off, スペース off, 段落記号 on, 隠し文字 on (this PC's registry has `ShowHiddenText`; the reporter and the code say off), 任意指定のハイフン off, アンカー記号 on, 任意指定の改行 off) (`test/fixtures/issue262/expected_default_marks.rs` is the one table the tests check them against).
pub const DOCX_MARKS: [(&str, &str, bool); 7] = [
    ("docx.marks.tabs", "docx.view.marks.tabs", false),
    ("docx.marks.spaces", "docx.view.marks.spaces", false),
    ("docx.marks.paragraph", "docx.view.marks.paragraph", true),
    ("docx.marks.line-breaks", "docx.view.marks.line-breaks", false),
    ("docx.marks.hidden-text", "docx.view.marks.hidden", false),
    ("docx.marks.optional-hyphens", "docx.view.marks.optional-hyphens", false),
    ("docx.marks.anchors", "docx.view.marks.anchors", true),
];

/// Default visibility of a formatting mark `key` (one of [`DOCX_MARKS`]) when no explicit user
/// setting is saved: Japanese Word defaults to paragraph marks and anchors ON (`#262`); non-Japanese
/// Word editions default all 7 always-shown marks to OFF so the toolbar `¶` button hides every `¶` (`#438`).
pub fn docx_mark_default_for(key: &str, language: ibis_office_base::i18n::Language) -> bool {
    if language != ibis_office_base::i18n::Language::Japanese {
        return false;
    }
    DOCX_MARKS.iter().find(|(k, _, _)| *k == key).is_some_and(|(_, _, d)| *d)
}

/// Whether the mark `key` (one of [`DOCX_MARKS`]) is always shown.
pub fn docx_mark_shown(key: &str) -> bool {
    let default = docx_mark_default_for(key, crate::i18n::language());
    match crate::settings::get(key).as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => default,
    }
}

/// How many times the marks' settings were changed here: the document windows read their marks again when it is not the number they
/// last saw (`docx_marks_generation`).
static DOCX_MARKS_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The marks' settings were changed (the dialog does this itself): the document windows read them again.
pub fn note_docx_marks_changed() {
    DOCX_MARKS_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// The number of changes of the marks' settings so far.
pub fn docx_marks_generation() -> u64 {
    DOCX_MARKS_GENERATION.load(std::sync::atomic::Ordering::Relaxed)
}

/// Default dark-page mode for document windows (`docx.view.dark-page`, GitHub issue #471).
pub const DOCX_DARK_PAGE_KEY: &str = "docx.view.dark-page";

/// How newly opened and existing document windows decide their screen-only dark-page state (`#471`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DocxDarkPageMode {
    /// Always open documents on white paper unless toggled manually per document.
    #[default]
    Off,
    /// Follow the application/OS appearance (dark paper in dark mode, white paper in light mode).
    FollowAppearance,
    /// Always open documents on dark paper regardless of application/OS appearance.
    Always,
}

impl DocxDarkPageMode {
    /// Canonical kebab-case value persisted under [`DOCX_DARK_PAGE_KEY`].
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::FollowAppearance => "follow-appearance",
            Self::Always => "always",
        }
    }

    /// Parses a stored setting value, safely falling back to [`Self::Off`] on absent or unknown values.
    pub fn from_str_or_default(value: &str) -> Self {
        match value {
            "follow-appearance" => Self::FollowAppearance,
            "always" => Self::Always,
            _ => Self::Off,
        }
    }
}

/// Configured document dark-page mode (`#471`). Reading when unset never writes to `settings.txt`.
pub fn docx_dark_page_mode() -> DocxDarkPageMode {
    crate::settings::get(DOCX_DARK_PAGE_KEY)
        .as_deref()
        .map(DocxDarkPageMode::from_str_or_default)
        .unwrap_or_default()
}

/// Whether a document window should show a dark page under the current setting and appearance (`#471`).
pub fn docx_dark_page_effective(is_dark_appearance: bool) -> bool {
    match docx_dark_page_mode() {
        DocxDarkPageMode::Off => false,
        DocxDarkPageMode::FollowAppearance => is_dark_appearance,
        DocxDarkPageMode::Always => true,
    }
}

static DOCX_DARK_PAGE_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Persists `mode` under [`DOCX_DARK_PAGE_KEY`] and notifies all open document windows to re-sync (`#471`).
pub fn set_docx_dark_page_mode(mode: DocxDarkPageMode) {
    crate::settings::set(DOCX_DARK_PAGE_KEY, mode.as_str());
    DOCX_DARK_PAGE_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// Number of explicit changes to [`DOCX_DARK_PAGE_KEY`] in Settings so far (`#471`).
pub fn docx_dark_page_generation() -> u64 {
    DOCX_DARK_PAGE_GENERATION.load(std::sync::atomic::Ordering::Relaxed)
}

fn docx_dark_page_label(mode: DocxDarkPageMode) -> SharedString {
    match mode {
        DocxDarkPageMode::Off => text("settings.document.dark-page.off"),
        DocxDarkPageMode::FollowAppearance => text("settings.document.dark-page.follow-appearance"),
        DocxDarkPageMode::Always => text("settings.document.dark-page.always"),
    }
}

/// The key of 限られたグリッド表示 (GitHub issue #273): on when `1`; off by default. On, a sheet shows its used range and a margin, and the grid grows as the selection nears its edge.
pub const LIMITED_GRID_KEY: &str = "xlsx.grid.limited";
/// Whether opening a CSV or TSV reads each field as Excel would (a date, a number, a formula; K0149): `1` for yes, anything else (the default) keeps every field as the text it is in the file.
pub const CSV_EXCEL_COMPAT_KEY: &str = "xlsx.csv.excel-compat";

/// The keys of the spreadsheet page, as values of the settings window (K0148 item 17): what is kept and what is read stay as they were.
pub(crate) static CSV_FONT_SIZE: crate::chrome::binding::SettingKey<f32> = crate::chrome::binding::SettingKey::new(CSV_FONT_SIZE_KEY, || CSV_FONT_SIZE_DEFAULT).valid(|v| v.is_finite()).normalized(|v| v.clamp(CSV_FONT_SIZE_RANGE.0, CSV_FONT_SIZE_RANGE.1));
pub(crate) static CSV_EXCEL_COMPAT: crate::chrome::binding::SettingKey<bool> = crate::chrome::binding::SettingKey::new(CSV_EXCEL_COMPAT_KEY, || false);
pub(crate) static SHEET_LIST_SEARCH_MIN: crate::chrome::binding::SettingKey<usize> = crate::chrome::binding::SettingKey::new(SHEET_LIST_SEARCH_MIN_KEY, || SHEET_LIST_SEARCH_MIN_DEFAULT)
    .normalized(|n| n.clamp(SHEET_LIST_SEARCH_MIN_RANGE.0 as usize, SHEET_LIST_SEARCH_MIN_RANGE.1 as usize));
pub(crate) static SNAP_TO_GRID: crate::chrome::binding::SettingKey<bool> = crate::chrome::binding::SettingKey::new(SNAP_TO_GRID_KEY, || false);
pub(crate) static LIMITED_GRID: crate::chrome::binding::SettingKey<bool> = crate::chrome::binding::SettingKey::new(LIMITED_GRID_KEY, || false).after_store(note_limited_grid_changed);
pub(crate) static GRID_DEFAULT_COLUMNS_SETTING: crate::chrome::binding::SettingKey<u32> =
    crate::chrome::binding::SettingKey::new(GRID_DEFAULT_COLUMNS_KEY, || GRID_DEFAULT_COLUMNS).normalized(|n| n.clamp(1, ibis_doc_model::grid_size::MAX_GRID_COLUMNS));
pub(crate) static GRID_DEFAULT_ROWS_SETTING: crate::chrome::binding::SettingKey<u32> =
    crate::chrome::binding::SettingKey::new(GRID_DEFAULT_ROWS_KEY, || GRID_DEFAULT_ROWS).normalized(|n| n.clamp(1, ibis_doc_model::grid_size::MAX_GRID_ROWS));

/// The setting `CSV_EXCEL_COMPAT_KEY` (off unless the user turned it on).
pub fn csv_excel_compat() -> bool {
    crate::settings::get(CSV_EXCEL_COMPAT_KEY).as_deref() == Some("1")
}
/// The resolution (dots per inch) of the pictures the export writes (PNG, the pictures of a PDF): a page's picture is its size in inches times this (#358).
pub const EXPORT_DPI_KEY: &str = "app.export.resolution";
/// The resolution of the export when the settings have none (the user's choice, 2026-12-02).
pub const DEFAULT_EXPORT_DPI: u32 = 400;
/// The most the resolution's field takes: PowerPoint has no upper dots per inch (only the pixels of the picture are limited, 100 million), and at this the smallest slide
/// (1 x 1 inch) is already 100 million pixels, so more is only scaled down again (measured 2026-12-02, `tasks/doc/reports/2026-12-02-358-powerpoint-export-rules.md`).
pub const EXPORT_DPI_MAX: u32 = 10_000;

/// The resolution of the export's pictures (dots per inch).
pub fn export_dpi() -> u32 {
    crate::settings::get(EXPORT_DPI_KEY).and_then(|v| v.trim().parse::<u32>().ok()).filter(|d| *d > 0).map(|d| d.min(EXPORT_DPI_MAX)).unwrap_or(DEFAULT_EXPORT_DPI)
}

/// The PDF standard used by File → Export → PDF (#417 D11 / T36).
pub const EXPORT_PDF_STANDARD_KEY: &str = "app.export.pdf-standard";

/// Returns the saved PDF export standard from [`ibis_formats::document_types::PDF_STANDARDS`], defaulting to `"pdf"`.
pub fn export_pdf_standard() -> &'static str {
    let saved = crate::settings::get(EXPORT_PDF_STANDARD_KEY);
    let raw = saved.as_deref().map(str::trim).unwrap_or("pdf");
    ibis_formats::document_types::PDF_STANDARDS
        .iter()
        .copied()
        .find(|&s| s == raw)
        .unwrap_or("pdf")
}

/// Saves the PDF export standard under `app.export.pdf-standard` (only canonical values accepted).
pub fn set_export_pdf_standard(value: &str) {
    let canonical = ibis_formats::document_types::PDF_STANDARDS
        .iter()
        .copied()
        .find(|&s| s == value.trim())
        .unwrap_or("pdf");
    crate::settings::set(EXPORT_PDF_STANDARD_KEY, canonical);
}

fn pdf_standard_label(standard: &str) -> SharedString {
    let key = match standard {
        "pdf-ua-1" => "settings.save.pdf-standard.pdf-ua-1",
        "pdfa-2a" => "settings.save.pdf-standard.pdfa-2a",
        "pdfa-2b" => "settings.save.pdf-standard.pdfa-2b",
        "pdfa-3b" => "settings.save.pdf-standard.pdfa-3b",
        _ => "settings.save.pdf-standard.pdf",
    };
    text(key)
}

fn pdf_standard_choices() -> Vec<(String, SharedString)> {
    ibis_formats::document_types::PDF_STANDARDS
        .iter()
        .map(|&s| (s.to_string(), pdf_standard_label(s)))
        .collect()
}

/// The key of "snap to grid" for shapes (#327): the arrow keys, and later the pointer, move a selected shape to the next line of the grid of the screen (the slide's, the document's, the sheet's cell borders) as Word, Excel
/// and PowerPoint do when it is on. One setting for the three screens; off by default, as in the three.
pub const SNAP_TO_GRID_KEY: &str = "app.shapes.snap-to-grid";

pub fn snap_to_grid() -> bool {
    crate::settings::get(SNAP_TO_GRID_KEY).as_deref() == Some("1")
}

pub fn set_snap_to_grid(on: bool, cx: &mut App) {
    crate::settings::set(SNAP_TO_GRID_KEY, if on { "1" } else { "0" });
    cx.refresh_windows();
}

/// The row of the setting, the same in the pages of the three screens.
fn snap_to_grid_row(cx: &mut Context<BaseEditor>) -> impl IntoElement {
    settings_checkbox("settings-snap-to-grid", text("settings.shapes.snap-to-grid"), Binding::setting(&SNAP_TO_GRID), cx)
}

/// What the setting was when last read: 0 not read, 1 off, 2 on (the sheets ask on every frame, so the file is read once until the dialog changes it).
static LIMITED_GRID_CACHE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Whether the sheets show the limited grid.
pub fn limited_grid() -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    match LIMITED_GRID_CACHE.load(Relaxed) {
        0 => {
            let on = crate::settings::get(LIMITED_GRID_KEY).as_deref() == Some("1");
            LIMITED_GRID_CACHE.store(if on { 2 } else { 1 }, Relaxed);
            on
        }
        v => v == 2,
    }
}

/// Turn the limited grid on or off (kept, and shown at once).
pub fn set_limited_grid(on: bool, cx: &mut App) {
    crate::settings::set(LIMITED_GRID_KEY, if on { "1" } else { "0" });
    note_limited_grid_changed();
    cx.refresh_windows();
}

/// The keys of the size of a new sheet's limited grid (#273): columns 1 to 100 (5 by default), rows 1 to 1000 (10 by default).
pub const GRID_DEFAULT_COLUMNS_KEY: &str = "xlsx.grid.default-columns";
pub const GRID_DEFAULT_ROWS_KEY: &str = "xlsx.grid.default-rows";
pub const GRID_DEFAULT_COLUMNS: u32 = 5;
pub const GRID_DEFAULT_ROWS: u32 = 10;

/// The columns and rows a new sheet's limited grid has: the settings, each kept within its range (a value that is not a number, or is out of it, is the nearest in it; a missing one
/// is the default).
pub fn grid_default() -> (u32, u32) {
    let read = |key: &str, default: u32, max: u32| crate::settings::get(key).and_then(|v| v.trim().parse::<i64>().ok()).map_or(default, |n| n.clamp(1, i64::from(max)) as u32);
    (read(GRID_DEFAULT_COLUMNS_KEY, GRID_DEFAULT_COLUMNS, ibis_doc_model::grid_size::MAX_GRID_COLUMNS), read(GRID_DEFAULT_ROWS_KEY, GRID_DEFAULT_ROWS, ibis_doc_model::grid_size::MAX_GRID_ROWS))
}

/// The setting was changed outside `set_limited_grid`: read it again.
pub fn note_limited_grid_changed() {
    LIMITED_GRID_CACHE.store(0, std::sync::atomic::Ordering::Relaxed);
}

/// The key of the number of sheets from which a workbook's sheet list has its search field (GitHub issue #262). Absent is
/// [`SHEET_LIST_SEARCH_MIN_DEFAULT`] (a list of more than 20 sheets).
pub const SHEET_LIST_SEARCH_MIN_KEY: &str = "xlsx.sheet-list.search-min";
pub const SHEET_LIST_SEARCH_MIN_DEFAULT: usize = 21;
const SHEET_LIST_SEARCH_MIN_RANGE: (f32, f32) = (1., 1000.);

/// The number of sheets from which the sheet list has a search field.
pub fn sheet_list_search_min() -> usize {
    crate::settings::get(SHEET_LIST_SEARCH_MIN_KEY)
        .and_then(|v| v.trim().parse::<usize>().ok())
        .map_or(SHEET_LIST_SEARCH_MIN_DEFAULT, |n| n.clamp(SHEET_LIST_SEARCH_MIN_RANGE.0 as usize, SHEET_LIST_SEARCH_MIN_RANGE.1 as usize))
}

/// Whether a dropdown list `id` of `count` rows has its search field: more than 20 rows, except the sheet list (the number is a setting).
pub fn list_has_search(id: &str, count: usize) -> bool {
    if id == "sheet-list" { count >= sheet_list_search_min() } else { count > 20 }
}

/// The key of スクロール バーを常に表示: on when `1` (on by default; an explicitly saved 0 still means hover).
pub const SCROLLBARS_ALWAYS_KEY: &str = "view.scrollbars-always";

/// Whether the scrollbars of the windows are always shown.
pub fn scrollbars_always() -> bool {
    crate::settings::get(SCROLLBARS_ALWAYS_KEY).as_deref() != Some("0")
}

/// The scrollbars' mode of every window as the setting says (at start, and when it is changed).
pub fn apply_scrollbar_mode(cx: &mut App) {
    apply_scrollbar_mode_only(cx);
    cx.refresh_windows();
}

/// As `apply_scrollbar_mode`, without redrawing (the theme's change redraws).
pub(crate) fn apply_scrollbar_mode_only(cx: &mut App) {
    // Hidden until the view scrolls or the pointer is over one (not the system's setting, which may show them always), unless asked to stay.
    Theme::set_scrollbar_mode(if scrollbars_always() { ScrollbarMode::Always } else { ScrollbarMode::Hover }, cx);
}



impl BaseEditor {
    /// Show the settings dialog (modal) with the category `category` selected.
    pub fn open_settings(&mut self, category: usize, window: &mut Window, cx: &mut Context<Self>) {
        crate::render::shape_view::ensure_system_font_names(cx);
        let category = if category < CATEGORIES.len() && (category != CATEGORY_AI || category_listed(CATEGORY_AI)) { category } else { DEFAULT_CATEGORY };
        remember_category(category);
        let nav_scroll = ScrollHandle::new();
        let nav_reveal = (0..CATEGORIES.len()).filter(|i| category_listed(*i)).position(|i| i == category).filter(|&p| p > 0);
        if nav_reveal.is_some() {
            let editor = cx.weak_entity();
            window.on_next_frame(move |_, cx| {
                let _ = editor.update(cx, |_, cx| cx.notify());
            });
        }
        self.settings = Some(SettingsDialog { category, nav_width: nav_width(), nav_drag: None, customize: None, cmyk_found: None, cmyk_message: None, ai_edit: None, ai_focus: cx.focus_handle().tab_stop(true), ai_row: None, nav_scroll, detail_scroll: ScrollHandle::new(), nav_focus: cx.focus_handle().tab_stop(true), nav_reveal });
        self.sidebar_open = true;
        self.dialog.bounds = None;
        self.dialog.drag = None;
        self.toolbar_search_open = None;
        self.toolbar_search_submenu = None;
        cx.notify();
    }

    /// The dialog's panel while it is open (the common dialog draws its title, close button, 閉じる and Esc).
    pub(crate) fn settings_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        if let Some(s) = self.settings.as_mut() && let Some(pos) = s.nav_reveal && s.nav_scroll.bounds_for_item(pos).is_some() {
            s.nav_scroll.scroll_to_item(pos);
            s.nav_reveal = None;
            cx.notify();
        }
        if self.settings.as_ref().is_some_and(|s| s.category == CATEGORY_CMYK) {
            self.scan_for_settings(cx);
        }
        let state = self.settings.as_ref()?;
        let category = state.category.min(CATEGORIES.len() - 1);
        let nav_width = state.nav_width;
        let editor = cx.weak_entity();
        let (nav_scroll, detail_scroll, nav_focus) = (state.nav_scroll.clone(), state.detail_scroll.clone(), state.nav_focus.clone());
        let rows = CATEGORIES.iter().enumerate().filter(|(i, _)| category_listed(*i)).map(|(i, key)| {
            let selected = i == category;
            let focus = nav_focus.clone();
            div()
                .id(("settings-category", i))
                .when(i == FIRST_FORMAT_CATEGORY, |d| d.mt(px(10.)))
                .px(px(8.))
                .py(px(5.))
                .rounded(px(4.))
                .cursor_pointer()
                .when(selected, |d| d.bg(rgb(SELECTED_ROW_BG)))
                .when(!selected, |d| d.hover(|s| s.bg(crate::palette::shade(0.0, 0.05))))
                .child(text(key))
                .on_click(cx.listener(move |e, _, window, cx| {
                    window.focus(&focus, cx);
                    e.settings_choose_category(i, cx);
                }))
        });
        // The list scrolls (a scroll bar for as long as it is cut, the wheel, a finger's flick) and its keys (up, down) move the choice and bring it into view.
        let nav = div()
            .relative()
            .w(px(nav_width))
            .flex_none()
            .h_full()
            .child(
                v_flex()
                    .id("settings-nav-scroll")
                    .size_full()
                    .gap(px(2.))
                    .overflow_y_scroll()
                    .track_scroll(&nav_scroll)
                    .track_focus(&nav_focus)
                    .key_context(NAV_KEY_CONTEXT)
                    .capture_key_down(cx.listener(|e, event: &KeyDownEvent, _, cx| {
                        let step = match event.keystroke.key.as_str() {
                            "down" => 1,
                            "up" => -1,
                            _ => return,
                        };
                        e.settings_step_category(step, cx);
                        cx.stop_propagation();
                    }))
                    .on_action(cx.listener(|e, _: &SettingsNavPageDown, _, cx| e.settings_step_category(5, cx)))
                    .on_action(cx.listener(|e, _: &SettingsNavPageUp, _, cx| e.settings_step_category(-5, cx)))
                    .on_action(cx.listener(|e, _: &SettingsNavHome, _, cx| e.settings_step_category(isize::MIN / 2, cx)))
                    .on_action(cx.listener(|e, _: &SettingsNavEnd, _, cx| e.settings_step_category(isize::MAX / 2, cx)))
                    .children(rows),
            )
            .child(crate::chrome::always_visible_scrollbar_overlay("settings-nav-scrollbar", nav_scroll, None));
        let detail = match category {
            0 => self.settings_scrolled(self.settings_general(&editor, cx)),
            1 => self.settings_scrolled(self.settings_saving(cx)),
            2 => self.settings_scrolled(self.settings_trust(cx)),
            CATEGORY_DOCUMENT => self.settings_scrolled(self.settings_toolbar_page(CATEGORY_DOCUMENT, "docx", cx)),
            CATEGORY_PRESENTATION => self.settings_scrolled(self.settings_toolbar_page(CATEGORY_PRESENTATION, "pptx", cx)),
            CATEGORY_SPREADSHEET => self.settings_scrolled(self.settings_spreadsheet(cx)),
            CATEGORY_AI => self.settings_scrolled(self.settings_ai(cx)),
            CATEGORY_ASSOCIATIONS => self.settings_scrolled(self.settings_associations(cx)),
            CATEGORY_CMYK => {
                let (found, message) = self.settings.as_ref().map(|s| (s.cmyk_found.clone().unwrap_or_default(), s.cmyk_message.clone())).unwrap_or_default();
                self.settings_scrolled(self.cmyk_profile_controls(&found, message, cx))
            }
            _ => self.settings_scrolled(self.settings_qat_page(cx)),
        };
        let detail_pane = v_flex().flex_1().min_w_0().h_full().relative().child(detail).child(crate::chrome::always_visible_scrollbar_overlay("settings-detail-scrollbar", detail_scroll, None));
        // Narrow (the dialog under 720 px): the categories are tabs over the page, not a list beside it (K0061; K0148 item 11: tabs that scroll sideways, each at most a third of the width).
        let inner = if self.settings_is_narrow() {
            let listed: Vec<usize> = (0..CATEGORIES.len()).filter(|i| category_listed(*i)).collect();
            let selected = listed.iter().position(|i| *i == category).unwrap_or(0);
            let pages = listed.clone();
            let tabs = crate::chrome::tab_control_scrolling(listed.iter().map(|i| text(CATEGORIES[*i])), selected, "settings-tab", 1.0 / 3.0, move |e: &mut BaseEditor, index, cx| e.settings_choose_category(pages[index], cx), cx);
            v_flex().size_full().gap_2().child(tabs).child(detail_pane)
        } else {
            h_flex().size_full().items_stretch().child(nav).child(settings_splitter(&editor, self.splitter_mark(), cx)).child(detail_pane)
        };
        let body = div().relative().size_full().text_sm().text_color(rgb(TEXT)).child(inner);
        Some(SidebarPanel { title: text("settings.title"), body: body.into_any_element() })
    }

    /// Choose the page `index` (from the list, its keys or the narrow layout's dropdown): the page starts at its top and the list brings the page's row into view.
    pub fn settings_choose_category(&mut self, index: usize, cx: &mut Context<Self>) {
        let index = if index < CATEGORIES.len() { index } else { DEFAULT_CATEGORY };
        remember_category(index);
        if let Some(s) = self.settings.as_mut() {
            s.category = index;
            s.nav_reveal = None;
            s.detail_scroll.set_offset(point(px(0.), px(0.)));
            if let Some(position) = (0..CATEGORIES.len()).filter(|i| category_listed(*i)).position(|i| i == index) {
                s.nav_scroll.scroll_to_item(position);
            }
        }
        cx.notify();
    }

    /// The key down or up in the list of the pages: the next page shown on this OS.
    pub(crate) fn settings_step_category(&mut self, step: isize, cx: &mut Context<Self>) {
        let Some(current) = self.settings.as_ref().map(|s| s.category) else { return };
        let listed: Vec<usize> = (0..CATEGORIES.len()).filter(|i| category_listed(*i)).collect();
        let position = listed.iter().position(|i| *i == current).unwrap_or(0) as isize;
        let next = position.saturating_add(step).clamp(0, listed.len() as isize - 1) as usize;
        self.settings_choose_category(listed[next], cx);
    }

    /// For the scenarios: the scroll of the left and of the right pane.
    #[cfg(any(test, feature = "scenarios"))]
    pub fn settings_scrolls_for_scenarios(&self) -> Option<(ScrollHandle, ScrollHandle)> {
        let s = self.settings.as_ref()?;
        Some((s.nav_scroll.clone(), s.detail_scroll.clone()))
    }

    /// The dialog is narrower than the narrow-layout threshold (`NARROW_WIDTH`, 720 px): the layout of the narrow window.
    pub(crate) fn settings_is_narrow(&self) -> bool {
        self.dialog.bounds.is_some_and(|b| f32::from(b.size.width) < NARROW_WIDTH - 0.5)
    }

    /// Measured width of the detail pane (0 before the first paint), used by multi-column tables that fold secondary columns when the nav pane is widened (K0238 RN10).
    pub(crate) fn settings_detail_width(&self) -> Option<f32> {
        let w = self.settings.as_ref().map(|s| f32::from(s.detail_scroll.bounds().size.width)).unwrap_or(0.);
        (w > 1.).then_some(w)
    }

    /// A category's controls, scrolling inside the detail pane when they do not fit.
    fn settings_scrolled(&self, body: Div) -> AnyElement {
        // (The room at the right is the scroll bar's: a control at the right of a row is not under it. A little room at both sides: the ink of a conjunct, a vowel sign, a tall letter reaches past the advance of the first and the last character of a line, and the scrolled area would cut it.)
        let scroll = self.settings.as_ref().map(|s| s.detail_scroll.clone()).unwrap_or_default();
        div().id("settings-detail-scroll").flex_1().min_h_0().overflow_y_scroll().track_scroll(&scroll).child(crate::text_field_registry::scroll_scope(scroll.clone(), div().pl(px(6.)).pr(px(ibis_office_base::touch_mode::control_size(10.) + 4.)).child(body))).into_any_element()
    }

    /// 一般: the language, the scroll bars, the update check.
    fn settings_general(&self, editor: &WeakEntity<BaseEditor>, cx: &mut Context<Self>) -> Div {
        let language = settings_choice("settings-language", text("settings.language"), choice_label(i18n::setting()), language_choices(), Binding::saved_by(|_| i18n::setting(), choose_language), editor, cx);
        let region_now = crate::region_setting::chosen();
        let region_choices = crate::region_setting::choices().into_iter().map(|value| (value.clone(), region_label(&value))).collect();
        let region = settings_choice("settings-region", text("settings.region"), region_label(&region_now), region_choices, Binding::saved_by(|_| crate::region_setting::chosen(), |value, cx| choose_region(&value, cx)), editor, cx);
        // 操作（K0113）: automatic, touch or mouse; automatic shows what the value is now.
        let touch_now = ibis_office_base::touch_mode::now();
        let touch_setting = ibis_office_base::touch_mode::setting();
        let touch_choices = [ibis_office_base::touch_mode::Setting::Auto, ibis_office_base::touch_mode::Setting::Touch, ibis_office_base::touch_mode::Setting::Mouse].into_iter().map(|choice| (choice, touch_mode_label(choice, touch_now))).collect();
        let touch_mode = settings_choice("settings-touch-mode", text("settings.touch-mode"), touch_mode_label(touch_setting, touch_now), touch_choices, Binding::saved_by(|_| ibis_office_base::touch_mode::setting(), choose_touch_mode), editor, cx);
        let body = v_flex()
            .gap_2()
            .child(language)
            .child(panel_note(text("settings.language.note")))
            .child(region)
            .child(panel_note(text("settings.region.note")))
            .child(touch_mode)
            .child(panel_note(text("settings.touch-mode.note")))
            .child(settings_checkbox("settings-scrollbars-always", text("settings.view.scrollbars-always"), Binding::saved_by(|_| scrollbars_always(), |on, cx| {
                crate::settings::set(SCROLLBARS_ALWAYS_KEY, if on { "1" } else { "0" });
                apply_scrollbar_mode(cx);
            }), cx));
        // K0214 (T1 / D30): desktop-only radio row for opening multiple files in tabs or separate windows.
        #[cfg(not(target_family = "wasm"))]
        let body = body.when(!crate::mobile_os::is_mobile_os(), |d| {
            d.child(settings_radios_row(
                text("settings.multiple-files"),
                vec![
                    ("settings-multiple-files-tab", crate::settings::MultipleFilesMode::Tab, text("settings.multiple-files.tab")),
                    ("settings-multiple-files-window", crate::settings::MultipleFilesMode::Window, text("settings.multiple-files.window")),
                ],
                Binding::saved_by(|_| crate::settings::multiple_files_mode(), |mode, _| crate::settings::set_multiple_files_mode(mode)),
                cx,
            ))
            .child(panel_note(text("settings.multiple-files.note")))
        });
        // #424 (reopen): desktop-only dropdown for startup window size (hidden on iOS, Android, and Web).
        let body = body.when(!crate::mobile_os::is_single_window(), |d| {
            let startup_now = crate::settings::startup_window_size();
            let startup_choices = vec![
                (crate::settings::StartupWindowSize::StartFixed, text("settings.startup-window-size.start-fixed")),
                (crate::settings::StartupWindowSize::RememberAll, text("settings.startup-window-size.remember-all")),
            ];
            let startup_shown = match startup_now {
                crate::settings::StartupWindowSize::StartFixed => text("settings.startup-window-size.start-fixed"),
                crate::settings::StartupWindowSize::RememberAll => text("settings.startup-window-size.remember-all"),
            };
            d.child(settings_choice(
                "settings-startup-window-size",
                text("settings.startup-window-size"),
                startup_shown,
                startup_choices,
                Binding::saved_by(|_| crate::settings::startup_window_size(), |mode, _| crate::settings::set_startup_window_size(mode)),
                editor,
                cx,
            ))
        });
        // 起動時に更新を確かめる (no update in the browser, nor on iOS and Android: `update::check_inner`).
        #[cfg(not(target_family = "wasm"))]
        let body = body.when(!crate::mobile_os::is_mobile_os(), |d| {
            d.child(settings_checkbox("settings-check-updates", text("fix.update.setting"), Binding::saved_by(|_| crate::update::check_enabled(), |on, _| crate::update::set_check_enabled(on)), cx))
            .child(panel_note(text("fix.update.setting.note")))
        });
        // The scroll feel's numbers at the end of the General page: only in a build with the feature `momentum-tuning` (K0153 item 4).
        #[cfg(feature = "momentum-tuning")]
        let body = body.child(self.settings_momentum(cx));
        body
    }

    /// The numbers of the coasting and the bounce, for the user to tune on a phone (`momentum_settings`); in a build with the feature `momentum-tuning` only (K0153 item 4).
    #[cfg(feature = "momentum-tuning")]
    fn settings_momentum(&self, cx: &mut Context<Self>) -> Div {
        let mut section = v_flex().gap_2().mt_2().child(section_heading(text("settings.momentum"))).child(panel_note(text("settings.momentum.note")));
        for (index, p) in crate::momentum_settings::momentum_params().into_iter().enumerate() {
            section = section.child(control_row(
                text(p.label),
                settings_number(
                    SharedString::from(format!("settings-momentum-{}", p.name)),
                    crate::chrome::SpinnerSpec::new(p.step, 7).range(p.min, p.max).decimals(p.decimals as u8),
                    Binding::saved_by(move |_| crate::momentum_settings::value(index), move |v, _| crate::momentum_settings::set(index, v)),
                    cx,
                )
                .every_edit(),
            ));
        }
        section.child(div().child(action_button("settings-momentum-reset").label(text("settings.momentum.reset")).on_click(cx.listener(|_, _, _, cx| {
            crate::momentum_settings::reset();
            cx.notify();
        }))))
    }

    /// スプレッドシート: the formula bar's font.
    fn settings_spreadsheet(&self, cx: &mut Context<Self>) -> Div {
        let (current, entries) = formula_bar_font_menu(cx.theme().font_family.to_string());
        let (csv_current, csv_entries) = font_setting_menu(CSV_FONT_KEY, "settings-csv-font", "settings-csv-font-default", text("settings.spreadsheet.csv-font-default"), String::new());
        v_flex()
            .gap_2()
            .child(dropdown_row(text("settings.spreadsheet.formula-bar-font"), FontDropdown::new("settings-formula-bar-font", &current, entries, 0, &cx.weak_entity()).fill_width()))
            .child(panel_note(text("settings.spreadsheet.formula-bar-font-note")))
            .child(section_heading(text("settings.spreadsheet.csv")))
            .child(dropdown_row(text("settings.spreadsheet.csv-font"), FontDropdown::new("settings-csv-font", &csv_current, csv_entries, 0, &cx.weak_entity()).fill_width()))
            .child(control_row(
                text("settings.spreadsheet.csv-font-size"),
                settings_number("settings-csv-font-size", crate::chrome::SpinnerSpec::new(1., 5).range(CSV_FONT_SIZE_RANGE.0, CSV_FONT_SIZE_RANGE.1).decimals(1), Binding::setting(&CSV_FONT_SIZE), cx).unit(text("settings.spreadsheet.csv-font-size-unit")),
            ))
            .child(panel_note(text("settings.spreadsheet.csv-note")))
            .child(settings_checkbox("settings-csv-excel-compat", text("settings.spreadsheet.csv-excel-compat"), Binding::setting(&CSV_EXCEL_COMPAT), cx))
            .child(panel_note(text("settings.spreadsheet.csv-excel-compat-note")))
            .child(section_heading(text("settings.spreadsheet.sheet-list")))
            .child(control_row(
                text("settings.spreadsheet.sheet-list-search-min"),
                settings_number("settings-sheet-list-search-min", crate::chrome::SpinnerSpec::new(1., 5).range(SHEET_LIST_SEARCH_MIN_RANGE.0, SHEET_LIST_SEARCH_MIN_RANGE.1).decimals(0), Binding::setting(&SHEET_LIST_SEARCH_MIN), cx).unit(text("settings.spreadsheet.sheet-list-search-min-unit")),
            ))
            .child(panel_note(text("settings.spreadsheet.sheet-list-note")))
            .child(snap_to_grid_row(cx))
            .child(section_heading(text("settings.spreadsheet.grid")))
            .child(settings_checkbox("settings-limited-grid", text("settings.spreadsheet.limited-grid"), Binding::setting(&LIMITED_GRID), cx))
            .child(panel_note(text("settings.spreadsheet.limited-grid-note")))
            .child(control_row(
                text("settings.spreadsheet.grid-default-columns"),
                settings_number("settings-grid-default-columns", crate::chrome::SpinnerSpec::new(1., 5).range(1., ibis_doc_model::grid_size::MAX_GRID_COLUMNS as f32).decimals(0), Binding::setting(&GRID_DEFAULT_COLUMNS_SETTING), cx).disabled(!limited_grid()).unit(text("settings.spreadsheet.grid-default-columns-unit")),
            ))
            .child(control_row(
                text("settings.spreadsheet.grid-default-rows"),
                settings_number("settings-grid-default-rows", crate::chrome::SpinnerSpec::new(1., 7).range(1., ibis_doc_model::grid_size::MAX_GRID_ROWS as f32).decimals(0), Binding::setting(&GRID_DEFAULT_ROWS_SETTING), cx).disabled(!limited_grid()).unit(text("settings.spreadsheet.grid-default-rows-unit")),
            ))
            .child(self.settings_toolbar_section("xlsx", cx))
    }

    /// ドキュメント and プレゼンテーション: the format's settings.
    fn settings_toolbar_page(&self, _category: usize, ext: &'static str, cx: &mut Context<Self>) -> Div {
        let page = v_flex().gap_2();
        let page = if ext == ibis_formats::document_types::EXT_DOCX { page.child(self.settings_dark_page_section(cx)) } else { page };
        let page = if ext == ibis_formats::document_types::EXT_DOCX { page.child(self.settings_marks_section(cx)) } else { page };
        let page = page.child(snap_to_grid_row(cx));
        // 表示定義フォルダー (#293, moved from 一般 to ドキュメント in K0174 D2-A: after 編集記号/グリッド, before ツールバー).
        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
        let page = if ext == ibis_formats::document_types::EXT_DOCX { page.child(self.settings_xml_views_section(cx)) } else { page };
        page.child(self.settings_toolbar_section(ext, cx))
    }

    /// ダークモード（ページ） of the document's page (#471): default dark-page behaviour for opened/new documents.
    fn settings_dark_page_section(&self, cx: &mut Context<Self>) -> Div {
        let mode = docx_dark_page_mode();
        let choices = vec![
            (DocxDarkPageMode::Off, docx_dark_page_label(DocxDarkPageMode::Off)),
            (DocxDarkPageMode::FollowAppearance, docx_dark_page_label(DocxDarkPageMode::FollowAppearance)),
            (DocxDarkPageMode::Always, docx_dark_page_label(DocxDarkPageMode::Always)),
        ];
        v_flex()
            .gap_2()
            .child(settings_choice(
                "settings-docx-dark-page",
                text("docx.view.dark-page"),
                docx_dark_page_label(mode),
                choices,
                Binding::saved_by(
                    |_| docx_dark_page_mode(),
                    |mode, cx| {
                        set_docx_dark_page_mode(mode);
                        cx.refresh_windows();
                    },
                ),
                &cx.weak_entity(),
                cx,
            ))
            .child(panel_note(text("settings.document.dark-page-note")))
    }

    /// 表示定義フォルダー of the document's page (#293, K0174): opens the shared XML view definitions folder.
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    fn settings_xml_views_section(&self, cx: &mut Context<Self>) -> Div {
        v_flex()
            .gap_2()
            .mt_2()
            .child(section_heading(text("settings.xml-views")))
            .child(panel_note(text("settings.xml-views.note")))
            .child(div().child(action_button("settings-xml-views-open").label(text("settings.xml-views.open")).on_click(cx.listener(|editor, _, _, cx| {
                if let Err(error) = crate::xml_preview::open_shared_directory(cx) {
                    editor.set_status(i18n::format("settings.xml-views.failure", &[("error", &error)]), cx);
                }
            }))))
    }

    /// 編集記号 of the document's page: which marks are always shown (Word's オプション > 表示), kept for every document window.
    fn settings_marks_section(&self, cx: &mut Context<Self>) -> Div {
        let section = v_flex().gap_2().child(section_heading(text("settings.document.marks"))).child(panel_note(text("settings.document.marks-note")));
        DOCX_MARKS.iter().enumerate().fold(section, |section, (i, (key, label, _))| {
            let key: &'static str = key;
            section.child(settings_checkbox(
                SharedString::from(format!("settings-marks-{i}")),
                text(label),
                Binding::saved_by(
                    move |_| docx_mark_shown(key),
                    move |on, _| {
                        crate::settings::set(key, if on { "1" } else { "0" });
                        note_docx_marks_changed();
                    },
                ),
                cx,
            ))
        })
    }

    /// The toolbar's section of a format's page: the button that opens ツールバーのカスタマイズ, and whether the toolbar is the
    /// format's own or customized.
    fn settings_toolbar_section(&self, ext: &'static str, cx: &mut Context<Self>) -> Div {
        let state = if crate::toolbar_customize::is_customized(ext) { text("settings.toolbar.customized") } else { text("settings.toolbar.default") };
        v_flex()
            .gap_2()
            .mt_2()
            .child(section_heading(text("settings.toolbar")))
            .child(panel_note(text("settings.toolbar.note")))
            .child(
                // (The state goes under the button when the two do not fit side by side.)
                h_flex()
                    .flex_wrap()
                    .gap_x_3()
                    .gap_y_1()
                    .items_center()
                    .child(action_button(SharedString::from(format!("settings-toolbar-customize-{ext}"))).label(text("settings.toolbar.customize")).on_click(cx.listener(move |e, _, window, cx| e.open_toolbar_customize(ext, window, cx))))
                    .child(panel_note(state)),
            )
    }

    /// 保存: AutoRecover, and the backup copy of a workbook saved over.
    fn settings_saving(&self, cx: &mut Context<Self>) -> Div {
        #[cfg(not(target_family = "wasm"))]
        {
            use crate::autorecover::load_autorecover_config;
            return v_flex()
                .gap_2()
                .child(settings_checkbox("settings-autorecover", text("settings.save.autorecover"), Binding::saved_by(|_| load_autorecover_config().enabled, |on, _| autorecover_update(|c| c.enabled = on)), cx))
                .child(control_row(
                    text("settings.save.interval"),
                    settings_number(
                        "settings-interval",
                        crate::chrome::SpinnerSpec::new(1., 3).range(1., 120.).decimals(0),
                        Binding::saved_by(|_| load_autorecover_config().interval_minutes, |minutes: u32, _| autorecover_update(|c| c.interval_minutes = minutes.clamp(1, 120))),
                        cx,
                    )
                    .unit(text("settings.save.minutes")),
                ))
                .child(settings_checkbox("settings-keep-unsaved", text("settings.save.keep-unsaved"), Binding::saved_by(|_| load_autorecover_config().keep_last_unsaved, |on, _| autorecover_update(|c| c.keep_last_unsaved = on)), cx))
                .child(settings_checkbox(
                    "settings-backup",
                    text("settings.save.backup"),
                    Binding::saved_by(
                        |_| crate::backup_save::load_backup_save_config().always_create_backup,
                        |on, _| {
                            let old = crate::backup_save::load_backup_save_config();
                            let mut c = old.clone();
                            c.always_create_backup = on;
                            // (What cannot be written waits, and the information bar says so.)
                            let _ = crate::backup_save::change_backup_save_config(&old, &c);
                        },
                    ),
                    cx,
                ))
                .child(control_row(
                    text("settings.save.export-resolution"),
                    settings_number(
                        "settings-export-resolution",
                        crate::chrome::SpinnerSpec::new(1., 3).range(1., EXPORT_DPI_MAX as f32).decimals(0),
                        Binding::saved_by(|_| export_dpi(), |dpi: u32, _| crate::settings::set(EXPORT_DPI_KEY, &dpi.max(1).to_string())),
                        cx,
                    )
                    .every_edit()
                    .unit(text("settings.save.dpi")),
                ))
                .child(panel_note(text("settings.save.export-resolution-note")))
                .child(settings_choice(
                    "settings-export-pdf-standard",
                    text("settings.save.pdf-standard"),
                    pdf_standard_label(export_pdf_standard()),
                    pdf_standard_choices(),
                    Binding::saved_by(|_| export_pdf_standard().to_string(), |v, _| set_export_pdf_standard(&v)),
                    &cx.weak_entity(),
                    cx,
                ))
                .child(panel_note(text("settings.save.pdf-standard-note")))
                .child(panel_note(text("settings.save.note")));
        }
        #[cfg(target_family = "wasm")]
        {
            v_flex()
                .gap_2()
                .child(settings_choice(
                    "settings-export-pdf-standard",
                    text("settings.save.pdf-standard"),
                    pdf_standard_label(export_pdf_standard()),
                    pdf_standard_choices(),
                    Binding::saved_by(|_| export_pdf_standard().to_string(), |v, _| set_export_pdf_standard(&v)),
                    &cx.weak_entity(),
                    cx,
                ))
                .child(panel_note(text("settings.save.pdf-standard-note")))
                .child(panel_note(text("settings.save.web")))
        }
    }

    /// セキュリティ センター.
    fn settings_trust(&self, cx: &mut Context<Self>) -> Div {
        // The books whose macros were enabled are recorded, and nothing reads the record yet (whether such a book opens with its macros enabled is the user's decision, #252): clearing it
        // would change nothing, so it is not shown.
        const RECORD_IS_READ: bool = false;
        let trusted = if RECORD_IS_READ { crate::vba_trust::trusted_count() } else { 0 };
        v_flex()
            .gap_2()
            .child(settings_checkbox("settings-links-warning", text("settings.trust.links-warning"), Binding::saved_by(|_| links_warning_enabled(), |on, _| crate::settings::set(LINKS_WARNING_KEY, if on { "1" } else { "0" })), cx))
            .child(panel_note(text("settings.trust.links-note")))
            .child(div().mt_2().child(section_heading(text("settings.trust.macros"))))
            .child(panel_note(macros_note()))
            .children(RECORD_IS_READ.then(|| control_row(
                text("settings.trust.vba-trusted"),
                action_button("settings-vba-clear-trust")
                    .label(text("settings.trust.vba-clear-all"))
                    .disabled(trusted == 0)
                    .on_click(cx.listener(|e, _, _, cx| {
                        crate::vba_trust::forget_all();
                        e.show_toast(text("settings.trust.vba-cleared"), cx);
                        cx.notify();
                    })),
            )))
    }

    /// クイック アクセス ツール バー: the commands of the title row, chosen in ツールバーのカスタマイズ (one order for every format).
    fn settings_qat_page(&self, cx: &mut Context<Self>) -> Div {
        let state = if crate::qat::commands().is_empty() { text("settings.toolbar.default") } else { text("settings.toolbar.customized") };
        v_flex()
            .gap_2()
            .child(panel_note(text("settings.qat.note")))
            .child(
                // (The state goes under the button when the two do not fit side by side.)
                h_flex()
                    .flex_wrap()
                    .gap_x_3()
                    .gap_y_1()
                    .items_center()
                    .child(action_button("settings-qat-customize").label(text("settings.qat.customize")).on_click(cx.listener(|e, _, window, cx| e.open_toolbar_customize("qat", window, cx))))
                    .child(panel_note(state)),
            )
    }
}

/// The splitter between the categories and the detail: the pointer drags it to change the left pane's width (within
/// [`NAV_WIDTH_MIN`] and [`NAV_WIDTH_MAX`]); letting go keeps the width in the settings file.
fn settings_splitter(editor: &WeakEntity<BaseEditor>, mark: impl IntoElement, cx: &mut Context<BaseEditor>) -> impl IntoElement {
    let tracker = editor.clone();
    let splitter = div()
        .id("settings-splitter")
        .relative()
        .w(px(9.))
        .h_full()
        .flex_none()
        .cursor_col_resize()
        .flex()
        .justify_center()
        .child(div().w(px(1.)).h_full().bg(rgb(BORDER)))
        .on_mouse_down(MouseButton::Left, cx.listener(|e, event: &MouseDownEvent, _, cx| {
            if let Some(s) = e.settings.as_mut() {
                s.nav_drag = Some((f32::from(event.position.x), s.nav_width));
            }
            cx.stop_propagation();
        }))
        // (A finger within reach of it takes hold of it too: K0084.)
        .child(mark)
        .child(
            canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let moving = tracker.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            let _ = moving.update(cx, |e, cx| {
                                if let Some(s) = e.settings.as_mut()
                                    && let Some((x0, w0)) = s.nav_drag
                                {
                                    s.nav_width = (w0 + f32::from(event.position.x) - x0).clamp(NAV_WIDTH_MIN, NAV_WIDTH_MAX);
                                    cx.notify();
                                }
                            });
                        }
                    });
                    let released = tracker.clone();
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            let _ = released.update(cx, |e, cx| {
                                if let Some(s) = e.settings.as_mut()
                                    && s.nav_drag.take().is_some()
                                {
                                    set_nav_width(s.nav_width);
                                    cx.notify();
                                }
                            });
                        }
                    });
                },
            )
            .absolute()
            .size_0(),
        );
    // The scenario tests (K0084) read where it is drawn.
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let splitter = splitter.child(canvas(|_, _, _| (), |bounds, _, _, _| crate::scenario::button_probe::record_bounds("settings-splitter", bounds)).absolute().inset_0());
    splitter
}

/// What becomes of a file's VBA macros: a workbook's run where the runtime can be loaded (the desktop, `xlsx::vba_loader`), when the user asks for it; everywhere else they are only kept.
fn macros_note() -> SharedString {
    if cfg!(any(windows, target_os = "macos", target_os = "linux")) {
        crate::i18n::format("settings.trust.macros-note-desktop", &[("enable", &text("xlsx.infobar.vba.enable"))]).into()
    } else {
        text("settings.trust.macros-note")
    }
}

#[cfg(test)]
mod tests_262 {
    // Not `use super::*`: it brings gpui's own `test` attribute in, which does not expand here.
    use super::{DOCX_MARKS, SHEET_LIST_SEARCH_MIN_KEY, docx_mark_default_for, docx_mark_shown, list_has_search, sheet_list_search_min};
    use crate::chrome::MenuItem;
    use ibis_office_base::i18n::{self, Language};

    struct RestoreLanguage(Language);
    impl Drop for RestoreLanguage {
        fn drop(&mut self) {
            i18n::show(self.0);
        }
    }

    fn with_language(lang: Language) -> RestoreLanguage {
        let prev = i18n::language();
        i18n::show(lang);
        RestoreLanguage(prev)
    }

    /// The two tests set settings in a settings file of their own (not the user's), one at a time.
    fn isolated() -> crate::test_env::Folder {
        crate::test_env::settings_folder()
    }

    /// GitHub issue #262: the sheet list has its search box from the number of sheets the setting says (21 when it is not set), and a search by
    /// full-width letters and digits finds the half-width name (and the other way round, and in the other case).
    #[test]
    fn the_sheet_list_search_follows_its_setting_and_ignores_width_and_case() {
        let _one = isolated();
        let key = SHEET_LIST_SEARCH_MIN_KEY;
        crate::settings::remove(key);
        assert_eq!(sheet_list_search_min(), 21);
        assert!(!list_has_search("sheet-list", 20) && list_has_search("sheet-list", 21));
        crate::settings::set(key, "1");
        assert!(list_has_search("sheet-list", 1), "1 shows it always");
        crate::settings::set(key, "5");
        assert!(!list_has_search("sheet-list", 4) && list_has_search("sheet-list", 5));
        crate::settings::set(key, "0");
        assert_eq!(sheet_list_search_min(), 1, "at least 1");
        crate::settings::set(key, "abc");
        assert_eq!(sheet_list_search_min(), 21, "unreadable: the default");
        crate::settings::remove(key);
        // The other lists keep their rule: more than 20 rows.
        assert!(!list_has_search("other", 20) && list_has_search("other", 21));

        let items: Vec<MenuItem> = ["Sheet1", "売上Ａ", "Report 2026", "ＫＥＹ"].iter().enumerate().map(|(i, name)| MenuItem::new(["a", "b", "c", "d"][i], *name)).collect();
        let found = |query: &str| crate::chrome::filter_menu_items(&items, query).iter().map(|i| i.label.to_string()).collect::<Vec<_>>();
        assert_eq!(found("ｓｈｅｅｔ１"), ["Sheet1"], "full-width query, half-width name");
        assert_eq!(found("ＳＨＥＥＴ"), ["Sheet1"], "and upper case");
        assert_eq!(found("売上A"), ["売上Ａ"], "half-width query, full-width name");
        assert_eq!(found("key"), ["ＫＥＹ"]);
        assert_eq!(found("２０２６"), ["Report 2026"]);
        assert_eq!(found("report　2026"), ["Report 2026"], "the ideographic space");
        assert!(found("zzz").is_empty());
    }

    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/fixtures/issue262/expected_default_marks.rs"));

    /// T1 to T21 (GitHub issue #262's reopen): each of the 7 marks with no setting, with `1` and with `0`. The default is the table's, written apart from `DOCX_MARKS`.
    #[test]
    fn the_marks_settings_have_words_defaults_and_each_its_own_key() {
        let _one = isolated();
        let _lang = with_language(Language::Japanese);
        assert_eq!(DOCX_MARKS.len(), EXPECTED_DEFAULT.len());
        for (i, (key, default)) in EXPECTED_DEFAULT.iter().enumerate() {
            assert_eq!(DOCX_MARKS[i].0, *key, "the order of the marks");
            crate::settings::remove(key);
            assert_eq!(docx_mark_shown(key), *default, "{key} with no setting");
            crate::settings::set(key, "1");
            assert!(docx_mark_shown(key), "{key} set to 1");
            crate::settings::set(key, "0");
            assert!(!docx_mark_shown(key), "{key} set to 0");
            // T22: a value that is not 1 or 0 is no setting.
            for odd in ["", "2", "true"] {
                crate::settings::set(key, odd);
                assert_eq!(docx_mark_shown(key), *default, "{key} set to {odd:?}");
            }
            crate::settings::remove(key);
        }
        // T24: a key that is not a mark is not shown.
        assert!(!docx_mark_shown("docx.marks.nothing"));
    }

    /// T40 and T41: nothing is migrated and reading writes nothing: a `1` kept from before stays shown, and asking for the marks puts no key in the settings.
    #[test]
    fn reading_the_marks_writes_nothing_and_an_old_setting_stays() {
        let _one = isolated();
        let _lang = with_language(Language::Japanese);
        for (key, _) in EXPECTED_DEFAULT {
            crate::settings::remove(key);
        }
        for (key, _) in EXPECTED_DEFAULT {
            let _ = docx_mark_shown(key);
            assert_eq!(crate::settings::get(key), None, "{key} was not written by a read");
        }
        crate::settings::set("docx.marks.tabs", "1");
        assert!(docx_mark_shown("docx.marks.tabs"), "a 1 kept from the old default is the user's");
        assert_eq!(crate::settings::get("docx.marks.tabs").as_deref(), Some("1"));
        crate::settings::remove("docx.marks.tabs");
    }

    /// #438 T01 (R1): non-Japanese UI languages (`nl`, `en`) default `docx.marks.paragraph` and `docx.marks.anchors` to `false`.
    #[test]
    fn issue438_t01_non_japanese_default_paragraph_marks_off() {
        let _one = isolated();
        for (key, _) in EXPECTED_DEFAULT_NON_JAPANESE {
            crate::settings::remove(key);
        }
        for lang in [Language::Dutch, Language::English] {
            let _lang = with_language(lang);
            for (key, expected) in EXPECTED_DEFAULT_NON_JAPANESE {
                assert_eq!(docx_mark_shown(key), expected, "{lang:?} unset {key}");
            }
            assert!(!docx_mark_shown("docx.marks.paragraph"), "{lang:?} paragraph marks must default off");
            assert!(!docx_mark_shown("docx.marks.anchors"), "{lang:?} anchors must default off");
        }
    }

    /// #438 T02 (R3): Japanese UI keeps `#262` defaults (`paragraph = true`, `anchors = true`, other 5 = `false`).
    #[test]
    fn issue438_t02_japanese_default_paragraph_marks_kept_on() {
        let _one = isolated();
        let _lang = with_language(Language::Japanese);
        for (key, _) in EXPECTED_DEFAULT {
            crate::settings::remove(key);
        }
        for (key, expected) in EXPECTED_DEFAULT {
            assert_eq!(docx_mark_shown(key), expected, "Japanese unset {key}");
        }
    }

    /// #438 T05 (R1/R2): across all 19 UI languages, only `Japanese` defaults `docx.marks.paragraph` to `true`; the other 18 default to `false`.
    #[test]
    fn issue438_t05_all_languages_default_matrix() {
        let _one = isolated();
        for (key, _) in EXPECTED_DEFAULT {
            crate::settings::remove(key);
        }
        assert_eq!(Language::ALL.len(), 20, "expected all 20 UI languages");
        for lang in Language::ALL {
            let _lang = with_language(lang);
            let want_para = lang == Language::Japanese;
            assert_eq!(docx_mark_default_for("docx.marks.paragraph", lang), want_para, "default_for {lang:?}");
            assert_eq!(docx_mark_shown("docx.marks.paragraph"), want_para, "shown {lang:?}");
            assert_eq!(docx_mark_shown("docx.marks.anchors"), want_para, "anchors {lang:?}");
            for key in ["docx.marks.tabs", "docx.marks.spaces", "docx.marks.line-breaks", "docx.marks.hidden-text", "docx.marks.optional-hyphens"] {
                assert!(!docx_mark_shown(key), "{lang:?} {key} must stay false");
            }
        }
    }

    /// #438 T06 (R4): explicit user settings (`1` in `nl`, `0` in `ja`) override the language default and survive language switches.
    #[test]
    fn issue438_t06_explicit_user_setting_persists_across_reopen() {
        let _one = isolated();
        crate::settings::set("docx.marks.paragraph", "1");
        {
            let _nl = with_language(Language::Dutch);
            assert!(docx_mark_shown("docx.marks.paragraph"), "explicit 1 stays true in nl");
            let _en = with_language(Language::English);
            assert!(docx_mark_shown("docx.marks.paragraph"), "explicit 1 stays true after switching to en");
        }
        crate::settings::set("docx.marks.paragraph", "0");
        {
            let _ja = with_language(Language::Japanese);
            assert!(!docx_mark_shown("docx.marks.paragraph"), "explicit 0 stays false in ja");
            let _nl = with_language(Language::Dutch);
            assert!(!docx_mark_shown("docx.marks.paragraph"), "explicit 0 stays false after switching to nl");
        }
        crate::settings::remove("docx.marks.paragraph");
    }
}
