// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #424, reopened (design: `tasks/doc/test-design/issue-424.md`; T numbers are the design's): a dropdown 「起動時のウィンドウサイズ」 in the
//! settings window, with 「スタートウィンドウ固定、編集ウィンドウ記憶」 (the default, as now) and 「すべて記憶」 (the start window too opens with the size, place
//! and display kept, as a document window does). Not on iOS, Android and the Web.
//!
//! The tests find the row by its Japanese words and choose by clicking its list, so they do not depend on the names the fix gives the setting, its
//! key or its id: the key is the one line the choice adds to the settings file.
use std::collections::BTreeMap;

use crate::shell::app::{WINDOW_BOUNDS_KEY, WINDOW_DISPLAY_KEY, WINDOW_STATE_KEY};
use crate::shell::i18n::{self, Language};
use crate::shell::scenario::{button_probe as buttons, row_probe, Scenario};
use crate::shell::settings;
use gpui_kit::{point, px, AnyWindowHandle, Bounds, Pixels, WindowBounds};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue424_t01_the_row_is_in_the_settings_once", row_is_in_the_settings_once),
        ("shell::issue424_t02_two_choices_and_the_default", two_choices_and_the_default),
        ("shell::issue424_t03_a_choice_writes_one_setting_and_nothing_else", a_choice_writes_one_setting),
        ("shell::issue424_t04_by_default_the_start_window_is_as_before", default_start_window_is_as_before),
        ("shell::issue424_t05_remember_all_the_start_window_at_the_start", start_window_at_the_start),
        ("shell::issue424_t06_remember_all_the_start_window_from_the_toolbar_button", start_window_from_the_button),
        ("shell::issue424_t07_remember_all_a_start_windows_size_is_kept", start_windows_size_is_kept),
        ("shell::issue424_t08_back_to_the_default_the_start_window_is_as_before", back_to_the_default),
        ("shell::issue424_t09_remember_all_with_nothing_kept_yet", nothing_kept_yet),
        ("shell::issue424_t10_remember_all_with_a_broken_size_or_a_gone_display", broken_size_or_gone_display),
        ("shell::issue424_t11_a_broken_value_of_the_setting_is_the_default", broken_value_is_the_default),
        ("shell::issue424_t12_remember_all_a_start_window_that_becomes_a_document", start_window_becomes_a_document),
        ("shell::issue424_t13_no_item_on_phones_and_the_web", no_item_on_phones_and_the_web),
        ("shell::issue424_t14_twenty_languages", twenty_languages),
        ("shell::issue424_t15_the_keyboard_and_esc", keyboard_and_esc),
    ]
}

// The words the user decided (GitHub #424, 2026-12-20 23:14).
const LABEL: &str = "起動時のウィンドウサイズ"; // i18n-ok: the words the user decided, in a test of them
const FIXED: &str = "スタートウィンドウ固定、編集ウィンドウ記憶"; // i18n-ok: the words the user decided, in a test of them
const ALL: &str = "すべて記憶"; // i18n-ok: the words the user decided, in a test of them

/// A size and place kept by a document window, unlike the start window's own (`START_WINDOW_WIDTH` × `START_WINDOW_HEIGHT`).
const SETTINGS_SIZE: &str = "110,90,1111,777";
/// More than the settings window has pages: an index past the last shows the default page, which `last_category` tells.
const PAGE_TRIES: usize = 16;

const HOST: &str = "test/editing/xlsx-kerned-wrap.xlsx";

/// The settings file's lines when the test began, put back when it ends (the setting the fix adds is not one the harness clears).
struct Restore(BTreeMap<String, String>);
impl Restore {
    fn new() -> Self {
        Self(settings_lines())
    }
}
impl Drop for Restore {
    fn drop(&mut self) {
        let now = settings_lines();
        for key in now.keys() {
            if !self.0.contains_key(key) {
                settings::remove(key);
            }
        }
        for (key, value) in &self.0 {
            if now.get(key) != Some(value) {
                settings::set(key, value);
            }
        }
        i18n::show(Language::Japanese);
    }
}

/// The lines of the settings file the scenarios use (`key=value`).
fn settings_lines() -> BTreeMap<String, String> {
    let Some(dir) = ibis_office_base::settings::directory() else { return BTreeMap::new() };
    let text = std::fs::read_to_string(dir.join("settings.txt")).unwrap_or_default();
    text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect()
}

/// The keys whose lines differ between `a` and `b` (added, taken away or changed).
fn changed(a: &BTreeMap<String, String>, b: &BTreeMap<String, String>) -> Vec<String> {
    let mut keys: Vec<String> = a.keys().chain(b.keys()).filter(|k| a.get(*k) != b.get(*k)).cloned().collect();
    keys.sort();
    keys.dedup();
    keys
}

fn host() -> Scenario {
    i18n::show(Language::Japanese);
    let mut s = Scenario::open(HOST);
    s.size(1200., 900.);
    s
}

fn windows_now(s: &mut Scenario) -> Vec<AnyWindowHandle> {
    s.with_app(|cx| cx.windows())
}

fn the_new_one(s: &mut Scenario, before: &[AnyWindowHandle]) -> AnyWindowHandle {
    s.settle();
    windows_now(s).into_iter().find(|w| !before.contains(w)).expect("a new window")
}

fn plain(window: WindowBounds) -> Bounds<Pixels> {
    match window {
        WindowBounds::Windowed(b) | WindowBounds::Maximized(b) | WindowBounds::Fullscreen(b) => b,
    }
}

fn bounds_of(s: &mut Scenario, window: AnyWindowHandle) -> (f32, f32, f32, f32) {
    let b = s.with_app(|cx| window.update(cx, |_, w, _| plain(w.inner_window_bounds())).expect("the window exists"));
    (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height))
}

fn size_of(s: &mut Scenario, window: AnyWindowHandle) -> (f32, f32) {
    let (_, _, w, h) = bounds_of(s, window);
    (w, h)
}

fn work_area(s: &mut Scenario) -> (f32, f32, f32, f32) {
    let b = s.with_app(|cx| cx.primary_display().map(|d| d.visible_bounds())).expect("a display");
    (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height))
}

/// The start window's own size today (K0190): `START_WINDOW_WIDTH` × `START_WINDOW_HEIGHT`, as far as the work area holds.
fn start_size(s: &mut Scenario) -> (f32, f32) {
    let (_, _, w, h) = work_area(s);
    (crate::shell::start_view::START_WINDOW_WIDTH.min(w), crate::shell::start_view::START_WINDOW_HEIGHT.min(h))
}

/// A start window as the app opens one when it starts with no file.
fn new_start_window(s: &mut Scenario) -> AnyWindowHandle {
    let before = windows_now(s);
    s.with_app(|cx| crate::shell::app::open_start_window_with(cx, |_, _, _| {}));
    the_new_one(s, &before)
}

/// A start window from the toolbar's button at its left end in the document window `s` shows (its command `file.start-window`, which the file
/// menu's line 「スタートウィンドウ」 runs too).
fn start_window_from_button(s: &mut Scenario) -> AnyWindowHandle {
    let before = windows_now(s);
    s.menu("file.start-window");
    the_new_one(s, &before)
}

/// The bounds a document window opened from a file now gets (the size, place and display kept: `open_file_window_with`), the window then closed.
fn document_window_bounds(s: &mut Scenario) -> (f32, f32, f32, f32) {
    let before = windows_now(s);
    s.with_app(|cx| crate::shell::app::open_file_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx)));
    let made = the_new_one(s, &before);
    let b = bounds_of(s, made);
    s.close_window(made);
    b
}

fn close(s: &mut Scenario, window: AnyWindowHandle) {
    s.close_window(window);
}

fn resize_like_a_person(s: &mut Scenario, window: AnyWindowHandle, width: f32, height: f32) {
    s.with_app(|cx| {
        window
            .update(cx, |_, w, cx| {
                w.resize(gpui_kit::size(px(width), px(height)));
                w.bounds_changed(cx);
            })
            .ok()
    });
    s.settle();
}

fn inside(b: (f32, f32, f32, f32), area: (f32, f32, f32, f32)) -> bool {
    let (x, y, w, h) = b;
    let (ax, ay, aw, ah) = area;
    w > 0. && h > 0. && x >= ax - 0.5 && y >= ay - 0.5 && x + w <= ax + aw + 0.5 && y + h <= ay + ah + 0.5
}

// --- The settings window ---

/// The rows of the page shown, as they were drawn.
fn rows_now(s: &mut Scenario) -> Vec<row_probe::RowRecord> {
    row_probe::start();
    for _ in 0..2 {
        s.update(|_, _, cx| cx.notify());
        s.settle();
    }
    let rows = row_probe::rows();
    row_probe::stop();
    rows.into_iter().filter(|r| r.row.is_some() && r.control.is_some()).collect()
}

fn open_page(s: &mut Scenario, page: usize) -> usize {
    s.update(move |e, w, cx| e.open_settings(page, w, cx));
    s.settle();
    crate::shell::settings_dialog::last_category()
}

fn close_settings(s: &mut Scenario) {
    s.key("escape");
    s.settle();
    if s.with(|e, _| e.settings.is_some()) {
        s.key("escape");
        s.settle();
    }
}

/// Every place (page, row) of the settings window whose row has the label `label`.
fn rows_labelled(s: &mut Scenario, label: &str) -> Vec<(usize, row_probe::RowRecord)> {
    let mut seen = Vec::new();
    let mut found = Vec::new();
    for page in 0..PAGE_TRIES {
        let shown = open_page(s, page);
        if seen.contains(&shown) {
            continue;
        }
        seen.push(shown);
        for row in rows_now(s) {
            if row.label == label {
                found.push((shown, row));
            }
        }
    }
    close_settings(s);
    found
}

/// The page of the row 「起動時のウィンドウサイズ」 (there is exactly one).
fn page_of_the_row(s: &mut Scenario) -> usize {
    let found = rows_labelled(s, LABEL);
    assert_eq!(found.len(), 1, "one row {LABEL:?} in the settings window: {:?}", found.iter().map(|(p, r)| (p, r.site.clone())).collect::<Vec<_>>());
    found[0].0
}

/// Opens the settings window at the row's page, scrolled so that its dropdown can be clicked, and gives the row.
fn show_the_row(s: &mut Scenario, page: usize) -> row_probe::RowRecord {
    open_page(s, page);
    let find = |s: &mut Scenario| rows_now(s).into_iter().find(|r| r.label == LABEL).unwrap_or_else(|| panic!("the row {LABEL:?} on page {page}"));
    let row = find(s);
    let top = row.control.expect("its dropdown").origin.y;
    s.update(move |e, _, cx| {
        if let Some((_, detail)) = e.settings_scrolls_for_scenarios() {
            let view = detail.bounds();
            let now = detail.offset().y;
            let want = now - (top - view.origin.y - px(24.));
            let max = detail.max_offset().y;
            detail.set_offset(point(px(0.), want.min(px(0.)).max(-max)));
        }
        cx.notify();
    });
    s.settle();
    find(s)
}

/// The probe ids of the items of the dropdown's list now open, in their order.
fn list_items() -> Vec<String> {
    let mut items: Vec<(usize, String)> = buttons::all()
        .into_iter()
        .filter(|id| id.contains("searchable-item-"))
        .filter_map(|id| {
            let n = id.rsplit(", ").next()?.trim_end_matches(')').trim().parse::<usize>().ok()?;
            Some((n, id))
        })
        .collect();
    items.sort();
    items.dedup_by(|a, b| a.0 == b.0);
    items.into_iter().map(|(_, id)| id).collect()
}

/// Opens the row's list by a click on its dropdown, and gives its items.
fn open_list(s: &mut Scenario, page: usize) -> Vec<String> {
    let row = show_the_row(s, page);
    buttons::clear();
    let c = row.control.expect("its dropdown").center();
    s.click((f32::from(c.x), f32::from(c.y)));
    s.settle();
    list_items()
}

/// Chooses the item `index` (0: 「スタートウィンドウ固定、編集ウィンドウ記憶」, 1: 「すべて記憶」) in the settings window, and closes the window.
fn choose(s: &mut Scenario, page: usize, index: usize) {
    let items = open_list(s, page);
    assert_eq!(items.len(), 2, "two choices: {items:?}");
    buttons::click(s, &items[index]);
    s.settle();
    close_settings(s);
}

/// The words the row's dropdown shows now (the choice that is the setting's).
fn shown_choice(s: &mut Scenario, page: usize) -> Option<&'static str> {
    // (A line laid out before is not asked of the text system again: the record starts before the dialog opens.)
    crate::shell::scenario::forget_drawn_texts();
    show_the_row(s, page);
    let drawn = crate::shell::scenario::drawn_texts();
    close_settings(s);
    match (drawn.iter().any(|t| t == FIXED), drawn.iter().any(|t| t == ALL)) {
        (true, false) => Some(FIXED),
        (false, true) => Some(ALL),
        _ => None,
    }
}

/// 「すべて記憶」 chosen in the settings window: gives the key of the setting it wrote and the row's page.
fn choose_all(s: &mut Scenario) -> (String, usize) {
    let page = page_of_the_row(s);
    let before = settings_lines();
    choose(s, page, 1);
    let keys = changed(&before, &settings_lines());
    assert_eq!(keys.len(), 1, "the choice writes one setting: {keys:?}");
    (keys[0].clone(), page)
}

// --- The tests ---

/// T01 (R1, R9): the row 「起動時のウィンドウサイズ」 is in the settings window once, a dropdown in a row of the common parts (`*_row`).
fn row_is_in_the_settings_once() {
    let _restore = Restore::new();
    let _probe = buttons::Probe::new();
    let mut s = host();
    let found = rows_labelled(&mut s, LABEL);
    assert_eq!(found.len(), 1, "one row {LABEL:?}: {:?}", found.iter().map(|(p, r)| (p, r.site.clone())).collect::<Vec<_>>());
    let (page, row) = &found[0];
    assert_eq!(row.kind, row_probe::RowKind::Control, "a row of the common parts (a label and a control)");
    // A dropdown: a click opens a list (the common `dropdown_list`).
    let items = open_list(&mut s, *page);
    assert!(!items.is_empty(), "a click on the row's control opens a list");
    close_settings(&mut s);
}

/// T02 (R2): the list has two items, 「スタートウィンドウ固定、編集ウィンドウ記憶」 then 「すべて記憶」; with nothing set, the first is the one shown.
fn two_choices_and_the_default() {
    let _restore = Restore::new();
    let _probe = buttons::Probe::new();
    let mut s = host();
    let page = page_of_the_row(&mut s);
    assert_eq!(shown_choice(&mut s, page), Some(FIXED), "the default is shown");
    crate::shell::scenario::forget_drawn_texts();
    let items = open_list(&mut s, page);
    assert_eq!(items.len(), 2, "{items:?}");
    let drawn = crate::shell::scenario::drawn_texts();
    assert!(drawn.iter().any(|t| t == FIXED) && drawn.iter().any(|t| t == ALL), "the two choices' words: {drawn:?}");
    // The order: the first item is the default, the second 「すべて記憶」.
    buttons::click(&mut s, &items[1]);
    s.settle();
    close_settings(&mut s);
    assert_eq!(shown_choice(&mut s, page), Some(ALL), "the second item is 「すべて記憶」");
    choose(&mut s, page, 0);
    assert_eq!(shown_choice(&mut s, page), Some(FIXED), "the first item is the default");
}

/// T03 (R3, R10): a choice writes one line of the settings file, named by the naming rule (`app.<area>.<name>`, kebab-case), and changes no other
/// setting (the kept size, display and state, the other settings); choosing the default again changes that line only; the dialog opened again
/// shows the choice.
fn a_choice_writes_one_setting() {
    let _restore = Restore::new();
    let _probe = buttons::Probe::new();
    let mut s = host();
    settings::set(WINDOW_BOUNDS_KEY, SETTINGS_SIZE);
    settings::set(WINDOW_DISPLAY_KEY, "disp-424");
    settings::set(WINDOW_STATE_KEY, "normal");
    settings::set("app.language", "ja");
    let start = settings_lines();
    let (key, page) = choose_all(&mut s);
    let parts: Vec<&str> = key.split('.').collect();
    assert!(
        parts.len() == 3 && parts[0] == "app" && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')),
        "the setting's key follows docs/rule/commandNamingRule.md D (app.<area>.<name>, kebab-case): {key}"
    );
    assert!(![WINDOW_BOUNDS_KEY, WINDOW_DISPLAY_KEY, WINDOW_STATE_KEY].contains(&key.as_str()), "a setting of its own, not the kept size: {key}");
    let all_value = settings::get(&key);
    assert!(all_value.as_deref().is_some_and(|v| !v.is_empty()), "「すべて記憶」 is written: {all_value:?}");
    assert_eq!(settings::get(WINDOW_BOUNDS_KEY).as_deref(), Some(SETTINGS_SIZE));
    assert_eq!(settings::get(WINDOW_DISPLAY_KEY).as_deref(), Some("disp-424"));
    assert_eq!(settings::get(WINDOW_STATE_KEY).as_deref(), Some("normal"));
    assert_eq!(shown_choice(&mut s, page), Some(ALL), "the dialog opened again shows 「すべて記憶」");
    // The same choice again changes nothing.
    let now = settings_lines();
    choose(&mut s, page, 1);
    assert_eq!(changed(&now, &settings_lines()), Vec::<String>::new(), "choosing the shown item again");
    // Back to the default: that line only.
    choose(&mut s, page, 0);
    let back = changed(&start, &settings_lines());
    assert!(back.is_empty() || back == vec![key.clone()], "the default chosen again changes the one line only: {back:?}");
    assert_ne!(settings::get(&key), all_value, "the default is not stored as 「すべて記憶」");
    assert_eq!(shown_choice(&mut s, page), Some(FIXED));
}

/// T04 (R4, unchanged): with the default (nothing set), the start window is as before (K0190, K0191): the start view's width, at the start and from
/// the toolbar's button, whatever size the document windows keep; a start window's size changed is not kept.
fn default_start_window_is_as_before() {
    let _restore = Restore::new();
    let mut s = host();
    settings::set(WINDOW_BOUNDS_KEY, SETTINGS_SIZE);
    let want = start_size(&mut s);
    let started = new_start_window(&mut s);
    assert_eq!(size_of(&mut s, started), want, "the app's start with no file");
    resize_like_a_person(&mut s, started, 900., 600.);
    crate::shell::app::flush_pending_bounds();
    assert_eq!(settings::get(WINDOW_BOUNDS_KEY).as_deref(), Some(SETTINGS_SIZE), "a start window's size is not kept");
    close(&mut s, started);
    let from_button = start_window_from_button(&mut s);
    assert_eq!(size_of(&mut s, from_button), want, "the toolbar's button");
    close(&mut s, from_button);
    // The document windows keep their size.
    let (_, _, w, h) = document_window_bounds(&mut s);
    assert_eq!((w, h), (1111., 777.), "a document window");
}

/// T05 (R5): 「すべて記憶」: the start window the app opens at its start has the size and place the document windows keep, on their display (the
/// same bounds as a document window opened from a file).
fn start_window_at_the_start() {
    let _restore = Restore::new();
    let _probe = buttons::Probe::new();
    let mut s = host();
    choose_all(&mut s);
    settings::set(WINDOW_BOUNDS_KEY, SETTINGS_SIZE);
    let want = document_window_bounds(&mut s);
    assert_eq!((want.2, want.3), (1111., 777.));
    let started = new_start_window(&mut s);
    assert_eq!(bounds_of(&mut s, started), want, "the start window is where a document window is");
    let primary = s.with_app(|cx| cx.primary_display().map(|d| d.id()));
    let on = s.with_app(|cx| started.update(cx, |_, w, cx| w.display(cx).map(|d| d.id())).ok().flatten());
    assert_eq!(on, primary, "on the display kept (the only one here)");
}

/// T06 (R5): 「すべて記憶」: the start window from the toolbar's button (a document window in front) has the kept size, on the same display.
fn start_window_from_the_button() {
    let _restore = Restore::new();
    let _probe = buttons::Probe::new();
    let mut s = host();
    choose_all(&mut s);
    settings::set(WINDOW_BOUNDS_KEY, SETTINGS_SIZE);
    let from_button = start_window_from_button(&mut s);
    assert_eq!(size_of(&mut s, from_button), (1111., 777.), "the kept size");
    assert!(inside(bounds_of(&mut s, from_button), work_area(&mut s)), "on the screen");
}

/// T07 (R6): 「すべて記憶」: a start window's size changed by the person is kept: the next start window and the next document window have it.
fn start_windows_size_is_kept() {
    let _restore = Restore::new();
    let _probe = buttons::Probe::new();
    let _separate = crate::shell::settings::MultipleFilesModeGuard::separate_windows();
    let mut s = host();
    choose_all(&mut s);
    settings::set(WINDOW_BOUNDS_KEY, SETTINGS_SIZE);
    let started = new_start_window(&mut s);
    resize_like_a_person(&mut s, started, 1000., 700.);
    crate::shell::app::flush_pending_bounds();
    let kept = settings::get(WINDOW_BOUNDS_KEY).unwrap_or_default();
    assert!(kept.ends_with(",1000,700"), "the start window's size is kept: {kept}");
    close(&mut s, started);
    let next = new_start_window(&mut s);
    assert_eq!(size_of(&mut s, next), (1000., 700.), "the next start window");
    close(&mut s, next);
    let (_, _, w, h) = document_window_bounds(&mut s);
    assert_eq!((w, h), (1000., 700.), "the next document window");
}

/// T08 (R7): from 「すべて記憶」 back to the default: the start window is the start view's size again; the kept size is not changed by either choice.
fn back_to_the_default() {
    let _restore = Restore::new();
    let _probe = buttons::Probe::new();
    let mut s = host();
    settings::set(WINDOW_BOUNDS_KEY, SETTINGS_SIZE);
    let (_, page) = choose_all(&mut s);
    let all = new_start_window(&mut s);
    assert_eq!(size_of(&mut s, all), (1111., 777.));
    close(&mut s, all);
    choose(&mut s, page, 0);
    assert_eq!(settings::get(WINDOW_BOUNDS_KEY).as_deref(), Some(SETTINGS_SIZE), "the kept size is not changed by the choices");
    let want = start_size(&mut s);
    let fixed = new_start_window(&mut s);
    assert_eq!(size_of(&mut s, fixed), want, "the default again");
}

/// T09 (R8, edge): 「すべて記憶」 with no size kept yet (the first run): the start window is the size of a first document window.
fn nothing_kept_yet() {
    let _restore = Restore::new();
    let _probe = buttons::Probe::new();
    let mut s = host();
    choose_all(&mut s);
    settings::remove(WINDOW_BOUNDS_KEY);
    settings::remove(WINDOW_DISPLAY_KEY);
    let want = s.with_app(|cx| crate::shell::app::document_size(cx));
    let started = new_start_window(&mut s);
    assert_eq!(size_of(&mut s, started), want, "a first document window's size");
    assert!(inside(bounds_of(&mut s, started), work_area(&mut s)), "on the screen");
}

/// T10 (R8, edge): 「すべて記憶」 with a kept size that cannot be used (broken, empty, off the screen) or a display that is gone: the start window is
/// where a document window then is, on the screen.
fn broken_size_or_gone_display() {
    let _restore = Restore::new();
    let _probe = buttons::Probe::new();
    let mut s = host();
    choose_all(&mut s);
    let area = work_area(&mut s);
    for (bounds, display) in [
        ("abc", None),
        ("1,2,3", None),
        ("0,0,0,0", None),
        ("-50000,-50000,1000,700", None),
        ("110,90,99999,99999", None),
        (SETTINGS_SIZE, Some("a-display-that-is-gone")),
    ] {
        settings::set(WINDOW_BOUNDS_KEY, bounds);
        match display {
            Some(d) => settings::set(WINDOW_DISPLAY_KEY, d),
            None => settings::remove(WINDOW_DISPLAY_KEY),
        }
        let want = document_window_bounds(&mut s);
        let started = new_start_window(&mut s);
        let got = bounds_of(&mut s, started);
        assert_eq!(got, want, "{bounds} {display:?}: where a document window is");
        assert!(inside(got, area), "{bounds} {display:?}: on the screen: {got:?} in {area:?}");
        close(&mut s, started);
    }
}

/// T11 (edge): a value of the setting that is not one of the two (another version's, typed by a person) is the default; the dialog shows the default.
fn broken_value_is_the_default() {
    let _restore = Restore::new();
    let _probe = buttons::Probe::new();
    let mut s = host();
    let (key, page) = choose_all(&mut s);
    let all_value = settings::get(&key).unwrap_or_default();
    settings::set(WINDOW_BOUNDS_KEY, SETTINGS_SIZE);
    let want = start_size(&mut s);
    for broken in ["", "x-unknown", "ALL-REMEMBERED", " ", "\u{3042}"] {
        if broken == all_value {
            continue;
        }
        settings::set(&key, broken);
        let started = new_start_window(&mut s);
        assert_eq!(size_of(&mut s, started), want, "{broken:?} is the default");
        close(&mut s, started);
        assert_eq!(shown_choice(&mut s, page), Some(FIXED), "{broken:?}: the dialog shows the default");
    }
}

/// T12 (R5): 「すべて記憶」: a start window that a file is opened in stays the same window, at the kept size before and after.
fn start_window_becomes_a_document() {
    let _restore = Restore::new();
    let _probe = buttons::Probe::new();
    let mut s = host();
    choose_all(&mut s);
    settings::set(WINDOW_BOUNDS_KEY, SETTINGS_SIZE);
    let started = new_start_window(&mut s);
    let before = bounds_of(&mut s, started);
    assert_eq!((before.2, before.3), (1111., 777.), "the start window");
    let count = windows_now(&mut s).len();
    let path = crate::shell::scenario::fixture("test/editing/xlsx-wrap-sweep.xlsx");
    s.with_app(|cx| crate::shell::app::open_path_in_app(path, cx));
    s.settle();
    assert_eq!(windows_now(&mut s).len(), count, "no window was added");
    assert_eq!(bounds_of(&mut s, started), before, "the window did not move or change its size");
}

/// T13 (R11): on iOS, Android and the Web (one window), the settings window has no row 「起動時のウィンドウサイズ」.
fn no_item_on_phones_and_the_web() {
    let _restore = Restore::new();
    let _probe = buttons::Probe::new();
    for platform in ["ios", "android", "web"] {
        let _mobile = (platform == "ios").then(crate::shell::mobile_os::ForcedMobileOs::new);
        let _android = (platform == "android").then(crate::shell::mobile_os::ForcedAndroidOs::new);
        let _web = (platform == "web").then(crate::shell::mobile_os::ForcedSingleWindow::new);
        let mut s = host();
        crate::shell::scenario::forget_drawn_texts();
        let found = rows_labelled(&mut s, LABEL);
        assert!(found.is_empty(), "{platform}: no row {LABEL:?}");
        assert!(!crate::shell::scenario::drawn_texts().iter().any(|t| t.contains(LABEL)), "{platform}: the words are not drawn");
    }
}

/// T14 (R12): the row's label and both choices have words in each of the 20 languages' tables (not English in another language, not Japanese), and the
/// settings window draws the row in each language.
fn twenty_languages() {
    let _restore = Restore::new();
    let _probe = buttons::Probe::new();
    let keys: Vec<String> = [LABEL, FIXED, ALL].iter().map(|w| i18n::key_of_japanese(w).unwrap_or_else(|| panic!("a key whose Japanese is {w:?}"))).collect();
    let untranslated_ok = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-base/i18n/untranslated-ok.tsv")).unwrap_or_default();
    let allowed = |key: &str, code: &str| untranslated_ok.lines().any(|l| {
        let mut f = l.split('\t');
        f.next() == Some(key) && f.next().is_some_and(|c| c == "*" || c == code)
    });
    let mut wrong = Vec::new();
    for lang in Language::ALL {
        for key in &keys {
            let words = i18n::lookup_in(lang, key).unwrap_or("");
            let ja = i18n::lookup_in(Language::Japanese, key).unwrap_or("");
            let en = i18n::lookup_in(Language::English, key).unwrap_or("");
            if words.trim().is_empty() {
                wrong.push(format!("{}: {key} has no words", lang.code()));
            } else if lang != Language::Japanese && words == ja {
                wrong.push(format!("{}: {key} is Japanese", lang.code()));
            } else if lang != Language::English && lang != Language::Japanese && words == en && !allowed(key, lang.code()) {
                wrong.push(format!("{}: {key} is English: {words}", lang.code()));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let mut s = host();
    let page = page_of_the_row(&mut s);
    for lang in Language::ALL {
        i18n::show(lang);
        open_page(&mut s, page);
        let label = i18n::text(&keys[0]).to_string();
        let rows = rows_now(&mut s);
        assert!(rows.iter().any(|r| r.label == label), "{}: the row {label:?} is drawn: {:?}", lang.code(), rows.iter().map(|r| r.label.clone()).collect::<Vec<_>>());
        close_settings(&mut s);
    }
    i18n::show(Language::Japanese);
}

/// T15 (R13): the list is the common dropdown's: Esc closes it with nothing changed; down and Enter choose.
fn keyboard_and_esc() {
    let _restore = Restore::new();
    let _probe = buttons::Probe::new();
    let mut s = host();
    let page = page_of_the_row(&mut s);
    let start = settings_lines();
    let items = open_list(&mut s, page);
    assert_eq!(items.len(), 2);
    buttons::clear();
    s.key("escape");
    s.settle();
    assert!(list_items().is_empty(), "Esc closes the list");
    assert_eq!(changed(&start, &settings_lines()), Vec::<String>::new(), "Esc changes nothing");
    close_settings(&mut s);
    open_list(&mut s, page);
    s.key("down");
    s.key("enter");
    s.settle();
    close_settings(&mut s);
    assert_eq!(changed(&start, &settings_lines()).len(), 1, "down and Enter chose the other item");
    assert_eq!(shown_choice(&mut s, page), Some(ALL));
}
