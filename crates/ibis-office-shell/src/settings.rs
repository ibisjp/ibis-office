// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The app's settings (ツール > 設定…): the store itself is `ibis_office_base::settings` (a few `key=value` lines in the user's
//! application data directory; in the browser, its localStorage). What is here is the migration at startup, which needs the
//! version of this build (`IBIS_VERSION`, set by this crate's build.rs).

pub use ibis_office_base::settings::get;

/// K0214 (T1 / D30): how multiple files open on desktop (`"tab"` default, or `"window"`).
pub const MULTIPLE_FILES_KEY: &str = "app.window.multiple-files";

/// #424 (reopen): startup window sizing on desktop (`"start-fixed"` default, or `"remember-all"`).
pub const STARTUP_WINDOW_SIZE_KEY: &str = "app.window.startup-size";

/// K0261 (R20 / D9): global Web Layout page width setting (`"standard"`, `"wide"`, `"window"`, or custom pt number).
pub const WEB_LAYOUT_PAGE_WIDTH_KEY: &str = "docx.web-layout.page-width";

/// Standard Web Layout target body width: A4 body equivalent (165 mm ≈ 467.72 pt, K0261 D1).
pub const WEB_LAYOUT_STANDARD_WIDTH_PT: f32 = 165.0 * 72.0 / 25.4;
/// Wide Web Layout target body width (230 mm ≈ 651.97 pt, K0261 D1).
pub const WEB_LAYOUT_WIDE_WIDTH_PT: f32 = 230.0 * 72.0 / 25.4;
/// Minimum Web Layout draggable body width (320 pt ≈ 113 mm, K0261 R18 / D8).
pub const WEB_LAYOUT_MIN_WIDTH_PT: f32 = 320.0;
/// Maximum Web Layout draggable body width (1440 pt = 20 in, K0261 R18 / D8).
pub const WEB_LAYOUT_MAX_WIDTH_PT: f32 = 1440.0;
/// Minimum outer viewport margin on each side of the Web Layout sheet (pixels, K0261 D1).
pub const WEB_LAYOUT_OUTER_PADDING_PX: f32 = 28.0;
/// Inner horizontal padding inside the Web Layout sheet (points, K0261 D1).
pub const WEB_LAYOUT_INNER_PADDING_PT: f32 = 20.0;

/// Global Web Layout page width preference stored under [`WEB_LAYOUT_PAGE_WIDTH_KEY`] (K0261 D1 / D9).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WebLayoutWidth {
    /// Standard A4-equivalent reading width (~165 mm / 467.72 pt).
    Standard,
    /// Wide reading width (~230 mm / 651.97 pt).
    Wide,
    /// Fill the available viewport width minus outer padding.
    Window,
    /// User-dragged custom width in points, clamped to `[WEB_LAYOUT_MIN_WIDTH_PT, WEB_LAYOUT_MAX_WIDTH_PT]`.
    Custom(f32),
}

impl WebLayoutWidth {
    /// Serialize to the global settings string value (`"standard"`, `"wide"`, `"window"`, or rounded pt number).
    pub fn to_setting_value(self) -> String {
        match self {
            Self::Standard => "standard".to_string(),
            Self::Wide => "wide".to_string(),
            Self::Window => "window".to_string(),
            Self::Custom(pt) => {
                let clamped = pt.clamp(WEB_LAYOUT_MIN_WIDTH_PT, WEB_LAYOUT_MAX_WIDTH_PT);
                let tenths = (clamped * 10.0).round();
                if (tenths % 10.0).abs() < 0.001 {
                    format!("{}", (tenths / 10.0) as i32)
                } else {
                    format!("{:.1}", tenths / 10.0)
                }
            }
        }
    }

    /// Parse from the global settings value, safely falling back to [`Self::Standard`] on empty/invalid/non-positive values
    /// and clamping extreme positive numbers to `[WEB_LAYOUT_MIN_WIDTH_PT, WEB_LAYOUT_MAX_WIDTH_PT]` (K0261 R22 / T12).
    pub fn parse(value: Option<&str>) -> Self {
        let Some(raw) = value.map(str::trim).filter(|s| !s.is_empty()) else {
            return Self::Standard;
        };
        if raw.eq_ignore_ascii_case("standard") {
            Self::Standard
        } else if raw.eq_ignore_ascii_case("wide") {
            Self::Wide
        } else if raw.eq_ignore_ascii_case("window") {
            Self::Window
        } else if let Ok(v) = raw.parse::<f32>() {
            if v.is_finite() && v > 0.0 {
                Self::Custom(v.clamp(WEB_LAYOUT_MIN_WIDTH_PT, WEB_LAYOUT_MAX_WIDTH_PT))
            } else {
                Self::Standard
            }
        } else {
            Self::Standard
        }
    }

    /// Compute the effective body width in points for a viewport whose usable body width is `viewport_avail_pt`,
    /// without mutating the stored preference (K0261 R5 / R6 / R21 / T05 / T13).
    pub fn effective_text_width_pt(self, viewport_avail_pt: f32) -> f32 {
        let avail = viewport_avail_pt.max(80.0);
        match self {
            Self::Standard => WEB_LAYOUT_STANDARD_WIDTH_PT.min(avail),
            Self::Wide => WEB_LAYOUT_WIDE_WIDTH_PT.min(avail),
            Self::Window => avail,
            Self::Custom(pt) => pt.clamp(WEB_LAYOUT_MIN_WIDTH_PT, WEB_LAYOUT_MAX_WIDTH_PT).min(avail),
        }
    }

    /// Compute the new body width in points during a symmetric edge drag (K0261 R17 / R18 / D7 / D8 / T11):
    /// dragging the right edge by `+dx_px` widens both sides symmetrically by `+2 * dx_px / px_per_pt`;
    /// dragging the left edge by `-dx_px` widens symmetrically by `+2 * (-dx_px) / px_per_pt`.
    pub fn drag_width_pt(start_width_pt: f32, dx_px: f32, is_right_edge: bool, px_per_pt: f32, viewport_avail_pt: f32) -> f32 {
        let k = px_per_pt.max(0.1);
        let signed_dx = if is_right_edge { dx_px } else { -dx_px };
        let delta_pt = 2.0 * signed_dx / k;
        let max_pt = viewport_avail_pt.min(WEB_LAYOUT_MAX_WIDTH_PT).max(WEB_LAYOUT_MIN_WIDTH_PT);
        (start_width_pt + delta_pt).clamp(WEB_LAYOUT_MIN_WIDTH_PT, max_pt)
    }
}

/// Current global Web Layout width setting (default: [`WebLayoutWidth::Standard`], K0261 R20).
pub fn web_layout_width() -> WebLayoutWidth {
    WebLayoutWidth::parse(get(WEB_LAYOUT_PAGE_WIDTH_KEY).as_deref())
}

/// Persist the global Web Layout width setting (K0261 R20).
pub fn set_web_layout_width(width: WebLayoutWidth) {
    set(WEB_LAYOUT_PAGE_WIDTH_KEY, &width.to_setting_value());
}

/// RAII guard for temporarily overriding `docx.web-layout.page-width` in tests/scenarios and restoring on drop (K0261 T25 / T26).
#[cfg(any(test, feature = "scenarios"))]
pub struct WebLayoutWidthGuard(Option<String>);

#[cfg(any(test, feature = "scenarios"))]
impl WebLayoutWidthGuard {
    pub fn new(width: Option<WebLayoutWidth>) -> Self {
        let previous = get(WEB_LAYOUT_PAGE_WIDTH_KEY);
        match width {
            Some(w) => set_web_layout_width(w),
            None => remove(WEB_LAYOUT_PAGE_WIDTH_KEY),
        }
        Self(previous)
    }

    pub fn standard() -> Self {
        Self::new(Some(WebLayoutWidth::Standard))
    }
}

#[cfg(any(test, feature = "scenarios"))]
impl Drop for WebLayoutWidthGuard {
    fn drop(&mut self) {
        match self.0.as_deref() {
            Some(prev) => set(WEB_LAYOUT_PAGE_WIDTH_KEY, prev),
            None => remove(WEB_LAYOUT_PAGE_WIDTH_KEY),
        }
    }
}

/// How multiple files open on desktop (`設定 > 一般 > 複数ファイル`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultipleFilesMode {
    /// Open additional files as tabs in the active window (default).
    Tab,
    /// Open additional files in separate windows (classic behavior).
    Window,
}

impl MultipleFilesMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tab => "tab",
            Self::Window => "window",
        }
    }

    pub fn parse(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some("window") => Self::Window,
            _ => Self::Tab,
        }
    }
}

/// Current setting for `設定 > 一般 > 複数ファイル` (default: [`MultipleFilesMode::Tab`]).
pub fn multiple_files_mode() -> MultipleFilesMode {
    MultipleFilesMode::parse(get(MULTIPLE_FILES_KEY).as_deref())
}

/// Persist `設定 > 一般 > 複数ファイル`.
pub fn set_multiple_files_mode(mode: MultipleFilesMode) {
    set(MULTIPLE_FILES_KEY, mode.as_str());
}

/// Whether opening another document on this platform should add a tab in the current window (`K0214` / `K0269` D5).
/// Mobile OS (iOS / Android) always opens additional files as tabs inside its single window;
/// desktop follows `multiple_files_mode()`; Web standalone keeps browser-tab behavior (`K0016` / `N13`).
pub fn open_multiple_files_in_tabs() -> bool {
    if crate::mobile_os::is_mobile_os() {
        return true;
    }
    !crate::mobile_os::is_single_window() && multiple_files_mode() == MultipleFilesMode::Tab
}

/// RAII guard for temporarily switching `app.window.multiple-files` in tests/scenarios and restoring the previous value on drop.
#[cfg(any(test, feature = "scenarios"))]
pub struct MultipleFilesModeGuard(Option<String>);

#[cfg(any(test, feature = "scenarios"))]
impl MultipleFilesModeGuard {
    pub fn new(mode: MultipleFilesMode) -> Self {
        let previous = get(MULTIPLE_FILES_KEY);
        set_multiple_files_mode(mode);
        Self(previous)
    }

    pub fn separate_windows() -> Self {
        Self::new(MultipleFilesMode::Window)
    }

    pub fn tabs() -> Self {
        Self::new(MultipleFilesMode::Tab)
    }
}

#[cfg(any(test, feature = "scenarios"))]
impl Drop for MultipleFilesModeGuard {
    fn drop(&mut self) {
        match self.0.as_deref() {
            Some(prev) => set(MULTIPLE_FILES_KEY, prev),
            None => remove(MULTIPLE_FILES_KEY),
        }
    }
}

/// How the start window is sized on desktop (`設定 > 一般 > 起動時のウィンドウサイズ`, #424).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupWindowSize {
    /// Start window keeps its fixed layout width; editor windows remember bounds (default).
    StartFixed,
    /// Start window and editor windows share the remembered bounds (size, position, display).
    RememberAll,
}

impl StartupWindowSize {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::StartFixed => "start-fixed",
            Self::RememberAll => "remember-all",
        }
    }

    pub fn parse(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some("remember-all") => Self::RememberAll,
            _ => Self::StartFixed,
        }
    }
}

/// Current setting for `設定 > 一般 > 起動時のウィンドウサイズ` (default: [`StartupWindowSize::StartFixed`]).
pub fn startup_window_size() -> StartupWindowSize {
    StartupWindowSize::parse(get(STARTUP_WINDOW_SIZE_KEY).as_deref())
}

/// Persist `設定 > 一般 > 起動時のウィンドウサイズ`.
pub fn set_startup_window_size(mode: StartupWindowSize) {
    set(STARTUP_WINDOW_SIZE_KEY, mode.as_str());
}

/// Whether start windows share the remembered document window size, position, and display (#424).
/// Always `false` in single-window environments (iOS, Android, Web).
pub fn remember_start_window_size() -> bool {
    !crate::mobile_os::is_single_window() && startup_window_size() == StartupWindowSize::RememberAll
}

fn note_if_cached(key: &str) {
    if key == crate::settings_dialog::LIMITED_GRID_KEY {
        crate::settings_dialog::note_limited_grid_changed();
    }
}

/// Store a user setting, invalidating derived caches (such as `LIMITED_GRID_CACHE` for both desktop and Web `ibisOfficeSetSetting`).
pub fn set(key: &str, value: &str) {
    ibis_office_base::settings::set(key, value);
    note_if_cached(key);
}

/// Update a user setting in place, invalidating derived caches when applicable.
pub fn update(key: &str, f: impl Fn(Option<String>) -> Option<String> + Send + Sync + 'static) {
    ibis_office_base::settings::update(key, f);
    note_if_cached(key);
}

/// Change the list a user setting keeps from `old`, as this window read it, to `new` (what another writer did to it meanwhile stays).
pub fn update_list(key: &str, separator: char, old: &[String], new: &[String]) {
    ibis_office_base::settings::update_list(key, separator, old, new);
    note_if_cached(key);
}

/// Remove a user setting, invalidating derived caches when applicable.
pub fn remove(key: &str) {
    ibis_office_base::settings::remove(key);
    note_if_cached(key);
}

/// Run once at application initialization, before any settings are consumed.
/// Keep the old version until every migration succeeds.
pub fn migrate_on_startup() {
    ibis_office_base::settings::migrate_legacy_keys();
    // The fork's plain-text AI key goes into the vault and out of the file (#229).
    crate::ai::connection::migrate_legacy_key();
    let previous=get("app.last-started-version");
    let current=env!("IBIS_VERSION");
    migrate(previous.as_deref(),current);
    // K0114: the table of 設定 > 拡張子の関連付け starts from the default (once), the hand-made offs of the old page too.
    #[cfg(windows)]
    crate::assoc_model::migrate(&crate::settings_associations::handler_is_ours,current);
    set("app.last-started-version",current);
}
// Four parts: the browser version can be `0.8.10.1` (a fix to a release); the other platforms have three.
fn version_parts(value:&str)->[u64;4]{let mut parts=[0;4];for (out,part) in parts.iter_mut().zip(value.trim_start_matches('v').split('.')){*out=part.split(|c:char|!c.is_ascii_digit()).next().unwrap_or("").parse().unwrap_or(0);}parts}
/// Future version migrations belong here. Compare parsed numeric components,
/// never version strings (0.10 is newer than 0.9).
fn migrate(previous:Option<&str>,current:&str){
    let upgrade=previous.is_none_or(|v|version_parts(v)<version_parts(current));
    // The old version an update moved aside is removed at the first start of the new one (the updater cannot while the old
    // program still runs).
    #[cfg(not(target_family="wasm"))]
    if upgrade{crate::update::remove_leftover_backup();}
    #[cfg(target_family="wasm")]
    let _=upgrade;
    // セットアップ (K0001) asks about the downloadable fonts at the first start and at the first start of a new version: forgetting the
    // version that asked makes the startup check (`font_setup_dialog::start`) read the list again. (It sets the version again once
    // the list was read, so a start with no network asks at the next one.)
    if upgrade{remove(crate::font_setup::CHECKED_KEY);}
    // No other setting migrations yet; explicit user preferences are preserved.
}

#[cfg(test)]
mod tests {
    use super::{get, migrate, set};
    use crate::font_setup::CHECKED_KEY;

    /// セットアップ (K0001): the check of the downloadable fonts is asked again at the first start and at an update, not at a start of the
    /// same version (or an older one).
    #[test]
    fn the_font_setup_check_is_forgotten_at_the_first_start_and_at_an_update_only() {
        // A settings file of its own (not the user's, which other processes and tests use meanwhile), under the one lock of the tests.
        let _env = crate::test_env::settings_folder();
        // The first start: no version was recorded.
        set(CHECKED_KEY, "0.0.1");
        migrate(None, "0.8.8");
        assert_eq!(get(CHECKED_KEY), None, "the first start asks");
        // An update.
        set(CHECKED_KEY, "0.8.7");
        migrate(Some("0.8.7"), "0.8.8");
        assert_eq!(get(CHECKED_KEY), None, "an update asks");
        // The same version again, and an older one (a downgrade): the answer stays.
        set(CHECKED_KEY, "0.8.8");
        migrate(Some("0.8.8"), "0.8.8");
        assert_eq!(get(CHECKED_KEY).as_deref(), Some("0.8.8"), "the same version does not ask again");
        migrate(Some("0.8.9"), "0.8.8");
        assert_eq!(get(CHECKED_KEY).as_deref(), Some("0.8.8"));
        // 0.10 is newer than 0.9 (numbers, not text).
        migrate(Some("0.9.0"), "0.10.0");
        assert_eq!(get(CHECKED_KEY), None);
        crate::settings::remove(CHECKED_KEY);
    }

    #[test]
    fn a_fourth_part_makes_a_newer_version() {
        assert!(super::version_parts("0.8.10.1") > super::version_parts("0.8.10"));
        assert!(super::version_parts("0.8.10") > super::version_parts("0.8.9"));
        assert!(super::version_parts("0.8.10.1") < super::version_parts("0.8.11"));
        assert_eq!(super::version_parts("0.8.10"), super::version_parts("0.8.10.0"));
    }

    #[test]
    fn set_update_and_remove_invalidate_limited_grid_cache() {
        let _env = crate::test_env::settings_folder();
        let key = crate::settings_dialog::LIMITED_GRID_KEY;
        set(key, "0");
        assert!(!crate::settings_dialog::limited_grid());
        set(key, "1");
        assert!(crate::settings_dialog::limited_grid());
        super::update(key, |_| Some("0".to_string()));
        assert!(!crate::settings_dialog::limited_grid());
        super::update(key, |_| Some("1".to_string()));
        assert!(crate::settings_dialog::limited_grid());
        super::remove(key);
        assert!(!crate::settings_dialog::limited_grid(), "default is off after remove");
    }

    #[test]
    fn startup_window_size_parse_and_single_window_guard() {
        use super::{StartupWindowSize, remember_start_window_size, set_startup_window_size, startup_window_size};
        assert_eq!(StartupWindowSize::parse(None), StartupWindowSize::StartFixed);
        assert_eq!(StartupWindowSize::parse(Some("start-fixed")), StartupWindowSize::StartFixed);
        assert_eq!(StartupWindowSize::parse(Some("remember-all")), StartupWindowSize::RememberAll);
        assert_eq!(StartupWindowSize::parse(Some(" remember-all ")), StartupWindowSize::RememberAll);
        for broken in ["", "x-unknown", "ALL-REMEMBERED", "REMEMBER-ALL", " ", "\u{3042}"] {
            assert_eq!(StartupWindowSize::parse(Some(broken)), StartupWindowSize::StartFixed, "{broken:?}");
        }
        let _env = crate::test_env::settings_folder();
        assert_eq!(startup_window_size(), StartupWindowSize::StartFixed);
        assert!(!remember_start_window_size());
        set_startup_window_size(StartupWindowSize::RememberAll);
        assert_eq!(startup_window_size(), StartupWindowSize::RememberAll);
        assert!(remember_start_window_size());
        {
            let _web = crate::mobile_os::ForcedSingleWindow::new();
            assert!(!remember_start_window_size());
        }
        {
            let _ios = crate::mobile_os::ForcedMobileOs::new();
            assert!(!remember_start_window_size());
        }
        {
            let _android = crate::mobile_os::ForcedAndroidOs::new();
            assert!(!remember_start_window_size());
        }
        set_startup_window_size(StartupWindowSize::StartFixed);
        assert!(!remember_start_window_size());
    }
}
