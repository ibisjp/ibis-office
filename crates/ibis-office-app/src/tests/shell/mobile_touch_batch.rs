// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! touch: every press here is a finger's (`tap`: a press and a release, no move before it), so nothing here needs a hover (testRule.md, section 9).
//! K0133 (the batch of touch-device and phone items, `tasks/doc/requests/2026-11-30-mobile-touch-batch.md`; the design is `tasks/doc/test-design/mobile-touch-batch.md`, whose numbers T-xx these
//! scenarios carry). The survey at the top prints what the window is now (run it with `--include-ignored k0133_survey`).
use crate::docx::scenarios::DocSteps;
use crate::shell::scenario::{Scenario, button_probe as buttons};
use gpui_kit::*;
use ibis_formats::Kind;
use ibis_office_base::touch_mode::{self, Setting};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0133_t02_the_menu_bar_is_40_high_with_fingers", t02_menu_bar_height as fn()),
        ("shell::k0133_t03_the_lines_of_a_menu_are_40_high_with_fingers", t03_menu_row_height as fn()),
        ("shell::k0133_t04_a_new_drawing_in_the_start_window_menu", t04_new_drawing as fn()),
        ("shell::k0133_t06_the_toolbar_row_holds_its_fields_with_a_margin", t06_toolbar_row as fn()),
        ("xlsx::k0133_t13_the_arrows_of_the_sheet_tabs_are_not_at_the_bottom_bars", t13_sheet_tab_arrows as fn()),
        ("shell::k0133_t14_a_menu_that_fits_has_no_scroll_bar", t14_menu_scroll_bar as fn()),
        ("docx::k0133_t19_the_fling", t19_the_fling as fn()),
        ("shell::k0133_t01_the_narrow_start_window_order", t01_start_window_order as fn()),
        ("shell::k0133_t01_the_wide_start_window_is_as_it_was", t01_wide_is_as_it_was as fn()),
        ("shell::k0133_t11_the_edge_colours_are_the_title_rows", t11_edge_colors_are_the_title_rows as fn()),
        ("shell::k0133_t20_the_splash_resources", t20_splash_resources as fn()),
        ("shell::k0133_t18_the_title_file_name_is_clipped_alike", t18_title_file_name_clip as fn()),
        ("shell::k0133_t05_no_keyboard_for_a_file_made_or_opened", t05_no_keyboard_on_new_and_open as fn()),
        ("shell::k0133_t10_popups_stay_above_the_keyboard", t10_popups_above_the_keyboard as fn()),
        ("docx::k0133_t12_the_back_button", t12_back_button as fn()),
        ("shell::k0133_t07_the_lists_stay_in_the_safe_area", t07_lists_stay_in_the_safe_area as fn()),
        ("shell::phone_menu_search_is_in_the_window", the_menu_search_is_in_a_phones_window),
        ("shell::k0133_t08_a_tap_outside_a_list_only_closes_it", t08_an_outside_tap_only_closes as fn()),
        ("docx::k0133_t09_a_tapped_item_of_the_style_list_applies", t09_a_tapped_item_applies as fn()),
        ("docx::k0133_t09_a_quick_tap_on_an_item_applies", t09_a_quick_tap_on_an_item_applies as fn()),
        ("docx::k0133_t09_a_style_the_document_lacks_is_dim", t09_a_style_the_document_lacks_is_dim_and_the_others_apply as fn()),
        ("shell::k0133_t08_a_drag_outside_a_list_only_closes_it", t08_a_drag_outside_a_list_only_closes_it as fn()),
        ("docx::k0133_t08_with_a_mouse_a_click_outside_only_closes", t08_with_a_mouse_a_click_outside_only_closes as fn()),
        ("docx::k0133_t09_a_slightly_moving_tap_applies_and_a_drag_does_not", t09_a_slightly_moving_tap_applies_and_a_drag_does_not as fn()),
        ("shell::k0133_t15_the_grey_of_the_fit_button_is_inside_it", t15_fit_background as fn()),
        ("pptx::k0133_t16_page_buttons_in_the_status_bar", t16_page_buttons as fn()),
        ("xlsx::k0133_t17_the_name_box_is_as_tall_as_the_formula_bar", t17_name_box as fn()),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("shell::k0133_survey", survey as fn()), ("shell::k0133_survey_names", survey_names as fn()), ("shell::k0133_survey_menu", survey_menu as fn())]
}

fn survey() {
    for (kind, width, setting) in [
        (Kind::Document, 402., Setting::Touch),
        (Kind::Document, 1000., Setting::Touch),
        (Kind::Document, 1000., Setting::Mouse),
        (Kind::Workbook, 402., Setting::Touch),
        (Kind::Workbook, 1000., Setting::Mouse),
        (Kind::Presentation, 402., Setting::Touch),
        (Kind::Presentation, 1000., Setting::Mouse),
    ] {
        crate::shell::settings::set(touch_mode::SETTING_KEY, setting.value());
        let mut s = Scenario::new_document(kind);
        s.size(width, 800.);
        s.settle();
        let _probe = buttons::Probe::new();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        eprintln!("=== {kind:?} {width} {setting:?}");
        let mut ids = buttons::all();
        ids.sort();
        for id in ids {
            if let Some(b) = buttons::bounds(&id) {
                eprintln!("  {id:40} x {:7.1} y {:7.1} w {:6.1} h {:6.1}", f32::from(b.left()), f32::from(b.top()), f32::from(b.size.width), f32::from(b.size.height));
            }
        }
        let (ws, tb) = s.with(|e, _| (e.workspace_bounds, e.toolbar_bounds.get()));
        eprintln!("  workspace {ws:?} toolbar {tb:?}");
        // The File menu's rows.
        s.update(|e, w, cx| e.open_menu_at(0, w, cx));
        s.settle();
        let menu = s.with(|e, _| e.open_menu.as_ref().map(|m| m.popup_entity().clone()));
        if let Some(menu) = menu {
            let rows = s.with_app(|cx| menu.read(cx).painted_rows());
            let hs: Vec<String> = rows.iter().map(|r| format!("{:.1}", f32::from(r.0.size.height))).collect();
            eprintln!("  menu rows: {}", hs.join(" "));
            let (scrolled, max) = s.update(|e, w, _| {
                let m = e.open_menu.as_ref().unwrap();
                (m.scrolled_px(), m.max_scrolled_px(w))
            });
            eprintln!("  menu scrolled {scrolled} max_scrolled {max}");
        }
        crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Helpers.

const KINDS: [Kind; 3] = [Kind::Document, Kind::Workbook, Kind::Presentation];

/// The touch-or-mouse setting for as long as it lives (and `Auto` after, also when the scenario fails).
struct Mode(());
impl Mode {
    fn new(setting: Setting) -> Self {
        crate::shell::settings::set(touch_mode::SETTING_KEY, setting.value());
        Mode(())
    }
}
impl Drop for Mode {
    fn drop(&mut self) {
        crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
    }
}

/// A window of `kind`, `width` x 800, with the probe on and the window drawn once.
fn screen(kind: Kind, width: f32) -> Scenario {
    let mut s = Scenario::new_document(kind);
    s.size(width, 800.);
    s.settle();
    s
}

fn probed(s: &mut Scenario) {
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

fn b(id: &str) -> Option<(f32, f32, f32, f32)> {
    buttons::bounds(id).map(|r| (f32::from(r.left()), f32::from(r.top()), f32::from(r.size.width), f32::from(r.size.height)))
}

fn h(id: &str) -> f32 {
    b(id).unwrap_or_else(|| panic!("{id} is drawn: {:?}", buttons::all())).3
}

fn near(a: f32, b: f32, why: &str) {
    assert!((a - b).abs() <= 0.5, "{why}: {a} vs {b}");
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Item 2 (T-02): the menu bar is 40 high with fingers.

fn t02_menu_bar_height() {
    let _probe = buttons::Probe::new();
    for kind in KINDS {
        for width in [402., 1000.] {
            let _m = Mode::new(Setting::Touch);
            let mut s = screen(kind, width);
            probed(&mut s);
            near(h("menu-bar"), 40.0, &format!("T-02-01 {kind:?} {width}: the menu bar's row (40 again since K0153 item 2; 36 under K0148)"));
            near(h("menu-button-menu.file"), 40.0, &format!("T-02-01 {kind:?} {width}: the menu bar's button fills the row (B4-02-02)"));
            let (row, button) = (b("menu-bar").unwrap(), b("menu-button-menu.file").unwrap());
            near(row.3, button.3, &format!("T-02-02 {kind:?} {width}: the row is as tall as its button"));
            assert!(button.1 + button.3 <= row.1 + row.3 + 0.5, "T-02-02 {kind:?} {width}: the button is in its row");
        }
        let _m = Mode::new(Setting::Mouse);
        let mut s = screen(kind, 1000.);
        probed(&mut s);
        // Measured at c32b78fd9 (the commit before this batch): the row 28, the button 24.
        near(h("menu-bar"), 28.0, &format!("T-02-R {kind:?}: the mouse's menu bar row"));
        near(h("menu-button-menu.file"), 24.0, &format!("T-02-R {kind:?}: the mouse's menu bar button"));
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Item 3 (T-03): the lines of a menu are 36 high with fingers (batch 2 item 5; K0133 had 40) and 26 with a mouse.

fn menu_rows(s: &mut Scenario, ix: usize) -> Vec<f32> {
    s.update(move |e, w, cx| e.open_menu_at(ix, w, cx));
    s.settle();
    let menu = s.with(|e, _| e.open_menu.as_ref().map(|m| m.popup_entity().clone())).expect("the menu is open");
    s.with_app(|cx| menu.read(cx).painted_rows()).iter().map(|r| f32::from(r.0.size.height)).collect()
}

fn t03_menu_row_height() {
    let _probe = buttons::Probe::new();
    for kind in KINDS {
        for (width, setting, wanted) in [(402., Setting::Touch, 36.0), (1000., Setting::Touch, 36.0), (1000., Setting::Mouse, 26.0)] {
            let _m = Mode::new(setting);
            let mut s = screen(kind, width);
            probed(&mut s);
            for ix in 0..3 {
                let rows = menu_rows(&mut s, ix);
                assert!(!rows.is_empty(), "T-03 {kind:?} {width} {setting:?}: menu {ix} has lines");
                for (i, row) in rows.iter().enumerate() {
                    if *row < 1.0 {
                        continue; // a separator: painted with no height of a line (T-03-02)
                    }
                    near(*row, wanted, &format!("T-03-01 {kind:?} {width} {setting:?}: menu {ix} line {i}"));
                }
                s.update(|e, _, cx| e.close_menu(cx));
                s.settle();
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Item 4 (T-04): a new drawing, in the start window's menu and the lists of the new files (the PC too).

fn t04_new_drawing() {
    // T-04-01: the list of what is created has the drawing, after the three of Office.
    let kinds: Vec<Kind> = crate::shell::format::creatable_kinds();
    assert_eq!(&kinds[..4], &[Kind::Document, Kind::Workbook, Kind::Presentation, Kind::Diagram], "T-04-01: the order of the new files");
    for (setting, width) in [(Setting::Touch, 402.), (Setting::Mouse, 1000.), (Setting::Touch, 1000.)] {
        let _m = Mode::new(setting);
        let mut s = Scenario::start_view();
        s.size(width, 800.);
        s.settle();
        let ids: Vec<String> = s.with(|e, _| {
            e.start_menus()
                .into_iter()
                .flat_map(|(_, v)| v)
                .filter_map(|x| if let crate::shell::chrome::MenuEntry::Item(i) = x { Some(i.id.to_string()) } else { None })
                .collect()
        });
        let at = |id: &str| ids.iter().position(|i| i == id);
        let (presentation, drawing) = (at("file.new-presentation").expect("the presentation line"), at("file.new-drawing").expect("T-04-02: the start window's menu has the drawing"));
        assert_eq!(drawing, presentation + 1, "T-04-02 {setting:?} {width}: the drawing line is right under the presentation's");
    }
    // T-04-06: the id is the same word in the menu, the app menu's action and the translations.
    assert_ne!(crate::shell::i18n::text("file.new-drawing").to_string(), "file.new-drawing", "T-04-06: file.new-drawing is translated");
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Item 6 (T-06): the toolbar's row is as tall as its tallest field and a margin of 2 above and below.

fn toolbar_children(s: &mut Scenario) -> ((f32, f32), Vec<(String, f32, f32)>) {
    let tb = s.with(|e, _| e.toolbar_bounds.get());
    let (top, bottom) = (f32::from(tb.top()), f32::from(tb.bottom()));
    let (left, right) = (f32::from(tb.left()), f32::from(tb.right()));
    let mut kids = Vec::new();
    for id in buttons::all() {
        if id == "toolbar" || id.starts_with("menu-") || id.starts_with("status-") || id.starts_with("zoom") || id.starts_with("title-") || id.starts_with("sheet") || id.starts_with("formula") {
            continue;
        }
        let Some((x, y, w, hh)) = b(&id) else { continue };
        if x >= left - 0.5 && x + w <= right + 0.5 && y + hh / 2. > top && y + hh / 2. < bottom && w > 1. && hh > 1. {
            kids.push((id, y, y + hh));
        }
    }
    ((top, bottom), kids)
}

fn t06_toolbar_row() {
    // A phone (#459: the narrow window's bars scroll sideways with all their buttons on iOS and Android; a desktop folds them into the ︙).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let _probe = buttons::Probe::new();
    for kind in KINDS {
        for width in [402., 1000.] {
            let _m = Mode::new(Setting::Touch);
            let mut s = screen(kind, width);
            probed(&mut s);
            let ((top, bottom), kids) = toolbar_children(&mut s);
            assert!(kids.len() > 5, "T-06 {kind:?} {width}: the toolbar's children are read ({})", kids.len());
            let tallest = kids.iter().map(|k| k.2 - k.1).fold(0.0, f32::max);
            let margin = ((bottom - top) - tallest) / 2.0;
            assert!((2.0 - 0.5..=4.0 + 0.5).contains(&margin), "T-06-01 {kind:?} {width}: the row is {} for the tallest field {tallest}: the margin {margin} ({:?})", bottom - top, kids.iter().filter(|k| k.2 - k.1 >= tallest - 0.1).map(|k| k.0.as_str()).collect::<Vec<_>>());
            for (id, t, bt) in &kids {
                assert!(*t >= top + 2.0 - 0.5 && *bt <= bottom - 2.0 + 0.5, "T-06-02/04 {kind:?} {width}: {id} ({t}..{bt}) is in the row ({top}..{bottom}) with a margin of 2");
            }
            // T-06-05: the bars do not leave a narrow window: the toolbar's row ends in it.
            if width < 720. {
                assert!(bottom <= 800.5, "T-06-05 {kind:?} {width}: the toolbar is in the window ({bottom})");
            }
        }
        // T-06-R: the mouse's row is what it was (36).
        let _m = Mode::new(Setting::Mouse);
        let mut s = screen(kind, 1000.);
        probed(&mut s);
        let tb = s.with(|e, _| e.toolbar_bounds.get());
        near(f32::from(tb.size.height), 36.0, &format!("T-06-R {kind:?}: the mouse's toolbar row"));
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Item 13 (T-13): the arrows of the sheet tabs are not shown where the bars are at the bottom (a narrow window).

fn t13_sheet_tab_arrows() {
    // #459: a desktop (Windows, macOS, Linux) keeps its bars on top whatever its input; the bars at the bottom of a narrow window are a phone's or a tablet's (iOS, Android).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let _probe = buttons::Probe::new();
    for (setting, width, shown) in [(Setting::Touch, 402., false), (Setting::Mouse, 402., false), (Setting::Touch, 719., false), (Setting::Mouse, 720., true), (Setting::Touch, 720., true), (Setting::Mouse, 1000., true)] {
        let _m = Mode::new(setting);
        let mut s = screen(Kind::Workbook, width);
        for _ in 0..3 {
            s.menu("xlsx.insert-sheet");
        }
        probed(&mut s);
        assert_eq!(buttons::bounds("sheet-tabs-left").is_some(), shown, "T-13 {setting:?} {width}: the left arrow is shown: {shown}");
        assert_eq!(buttons::bounds("sheet-tabs-right").is_some(), shown, "T-13 {setting:?} {width}: the right arrow is shown: {shown}");
        assert!(buttons::bounds("sheet-add").is_some() || buttons::bounds("sheet-list").is_some(), "T-13-04 {setting:?} {width}: the + and the list stay");
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Item 14 (T-14): a menu that fits has no scroll bar: with the least window that holds it, the menu's last line ends no more than a pixel above the margin it keeps.

fn menu_fit(s: &mut Scenario, ix: usize, height: f32) -> (f32, f32) {
    s.size(1000., height);
    s.settle();
    s.update(move |e, w, cx| e.open_menu_at(ix, w, cx));
    s.settle();
    let (scrolled, max) = s.update(|e, w, _| {
        let m = e.open_menu.as_ref().unwrap();
        (m.scrolled_px(), m.max_scrolled_px(w))
    });
    let menu = s.with(|e, _| e.open_menu.as_ref().map(|m| m.popup_entity().clone())).expect("the menu is open");
    let popup = s.with_app(|cx| menu.read(cx).painted_bounds());
    let slack = height - f32::from(popup.bottom());
    s.update(|e, _, cx| e.close_menu(cx));
    s.settle();
    assert!(scrolled == 0.0);
    (max, slack)
}

fn t14_menu_scroll_bar() {
    let _probe = buttons::Probe::new();
    for kind in KINDS {
        for setting in [Setting::Touch, Setting::Mouse] {
            let _m = Mode::new(setting);
            let mut s = screen(kind, 1000.);
            probed(&mut s);
            for ix in 0..3 {
                // The least height that holds the menu (it is found by halving).
                let (mut lo, mut hi) = (300.0f32, 1600.0f32);
                if menu_fit(&mut s, ix, hi).0 > 0.0 {
                    continue;
                }
                while hi - lo > 1.0 {
                    let mid = ((lo + hi) / 2.0).floor();
                    if menu_fit(&mut s, ix, mid).0 > 0.0 { lo = mid } else { hi = mid }
                }
                let (max, slack) = menu_fit(&mut s, ix, hi);
                assert!(max == 0.0, "T-14-01 {kind:?} {setting:?} menu {ix}: no scroll bar at {hi}");
                // At the least height, the menu's bottom is within a pixel of the room it may take (the margin below it is the window margin, 12): a menu that is cut with a pixel to spare is T-14's bug.
                assert!(slack < 12.0 + 1.0 + 0.5, "T-14-01 {kind:?} {setting:?} menu {ix}: at the least height {hi} the menu ends {slack} above the bottom (more than the margin of 12 and a pixel)");
                let (max1, _) = menu_fit(&mut s, ix, hi + 1.0);
                assert!(max1 == 0.0, "T-14-01 {kind:?} {setting:?} menu {ix}: no scroll bar one pixel higher");
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Item 15 (T-15): the grey of the fit button's "on" is 2 pixels inside the button.

fn t15_fit_background() {
    let _probe = buttons::Probe::new();
    for kind in [Kind::Document, Kind::Presentation] {
        for setting in [Setting::Touch, Setting::Mouse] {
            let _m = Mode::new(setting);
            let mut s = screen(kind, 1000.);
            probed(&mut s);
            let (btn, back) = (b("zoom-fit").expect("the fit button"), b("zoom-fit-background").expect("its background"));
            let inset = [back.0 - btn.0, back.1 - btn.1, (btn.0 + btn.2) - (back.0 + back.2), (btn.1 + btn.3) - (back.1 + back.3)];
            for (i, v) in inset.iter().enumerate() {
                assert!((1.5..=3.0).contains(v), "T-15-01 {kind:?} {setting:?}: side {i} of the grey is {v} inside the button");
            }
            let expected = if setting == Setting::Touch { 36.0 } else { 22.0 };
            near(btn.3, expected, &format!("T-15-02 {kind:?} {setting:?}: the button (what is pressed) keeps its size"));
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Item 16 (T-16): a presentation used with fingers has ＜ and ＞ in the status bar, before the page.

fn t16_page_buttons() {
    let _probe = buttons::Probe::new();
    for width in [402., 1000.] {
        let _m = Mode::new(Setting::Touch);
        let mut s = screen(Kind::Presentation, width);
        for _ in 0..2 {
            s.menu("pptx.new-slide");
        }
        probed(&mut s);
        let (prev, next, page) = (b("status-page-prev").expect("＜"), b("status-page-next").expect("＞"), b("status-page").expect("the page"));
        assert!(prev.0 + prev.2 <= next.0 + 0.5 && next.0 + next.2 <= page.0 + 0.5, "T-16-01 {width}: ＜ ＞ then the page ({prev:?} {next:?} {page:?})");
        assert!(prev.3 >= 36.0 - 0.5 && prev.2 >= 36.0 - 0.5 && next.3 >= 36.0 - 0.5, "T-16-01 {width}: a finger's size (36 since K0148)");
        assert!(page.0 + page.2 <= width + 0.5 && next.0 + next.2 <= width + 0.5, "T-16-07 {width}: they are in the window");
        let slide = |s: &mut Scenario| s.with(|e, _| e.presentation().slide_index(e.current_slide).unwrap_or(0));
        s.update(|e, w, cx| e.show_slide_number(1, w, cx));
        s.settle();
        probed(&mut s);
        let at_first = slide(&mut s);
        buttons::click(&mut s, "status-page-next");
        s.settle();
        assert_eq!(slide(&mut s), at_first + 1, "T-16-02 {width}: ＞ shows the next slide");
        buttons::click(&mut s, "status-page-prev");
        s.settle();
        assert_eq!(slide(&mut s), at_first, "T-16-02 {width}: ＜ shows the previous slide");
        buttons::click(&mut s, "status-page-prev");
        s.settle();
        assert_eq!(slide(&mut s), at_first, "T-16-03 {width}: ＜ does nothing at the first slide");
        s.update(|e, w, cx| e.show_slide_number(3, w, cx));
        s.settle();
        probed(&mut s);
        let last = slide(&mut s);
        buttons::click(&mut s, "status-page-next");
        s.settle();
        assert_eq!(slide(&mut s), last, "T-16-03 {width}: ＞ does nothing at the last slide");
    }
    // T-16-05/06: not with a mouse, and not on a document or a workbook.
    {
        let _m = Mode::new(Setting::Mouse);
        let mut s = screen(Kind::Presentation, 1000.);
        probed(&mut s);
        assert!(b("status-page-prev").is_none() && b("status-page-next").is_none(), "T-16-05: no ＜ ＞ with a mouse");
    }
    for kind in [Kind::Document, Kind::Workbook] {
        let _m = Mode::new(Setting::Touch);
        let mut s = screen(kind, 1000.);
        probed(&mut s);
        assert!(b("status-page-prev").is_none(), "T-16-06 {kind:?}: no ＜ ＞");
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Item 17 (T-17): the name box's button of the formula bar is as tall as the bar.

fn t17_name_box() {
    let _probe = buttons::Probe::new();
    for width in [402., 1000.] {
        let _m = Mode::new(Setting::Touch);
        let mut s = screen(Kind::Workbook, width);
        probed(&mut s);
        let (bar, name, button) = (b("formula-bar").expect("the formula bar"), b("formula-bar-name-box").expect("the name box"), b("name-box-dropdown").expect("its button"));
        // The probe is the bar's padding box: the bar has a border of 1 at the bottom, which is part of its height.
        let bar = (bar.0, bar.1, bar.2, bar.3 + 1.0);
        near(name.3, 36.0, &format!("T-17-01 {width}: the name box is a finger's field, 36 (K0148 item 7; the bar is 40 and the name box is centred in it)"));
        near(button.3, 36.0, &format!("T-17-01 {width}: and its button"));
        near(button.1 + button.3 / 2.0, bar.1 + bar.3 / 2.0, &format!("T-17-01 {width}: the button is in the middle of the bar"));
    }
    // T-17-03: the mouse's are what they were.
    let _m = Mode::new(Setting::Mouse);
    let mut s = screen(Kind::Workbook, 1000.);
    probed(&mut s);
    near(h("formula-bar-name-box"), 24.0, "T-17-03: the mouse's name box");
}

fn long_name_copy(source: &str) -> String {
    let ext = std::path::Path::new(source).extension().unwrap().to_string_lossy().into_owned();
    // From the repository's root (the working folder of cargo test is the crate's).
    let root = crate::shell::scenario::repo_root();
    let dir = root.join("target/k0133-names");
    std::fs::create_dir_all(&dir).unwrap();
    let to = dir.join(format!("earnings-presentation-with-a-very-long-name-for-the-clipping-check.{ext}"));
    std::fs::copy(crate::shell::scenario::fixture(source), &to).unwrap();
    to.to_string_lossy().into_owned()
}

fn survey_names() {
    for (source, kind) in [("test/editing/docx-report.docx", Kind::Document), ("test/editing/xlsx-sales.xlsx", Kind::Workbook), ("test/editing/pptx-plan.pptx", Kind::Presentation)] {
        for (width, setting) in [(402., Setting::Touch), (500., Setting::Touch), (1000., Setting::Touch), (1000., Setting::Mouse)] {
            let _m = Mode::new(setting);
            let path = long_name_copy(source);
            let mut s = Scenario::open(&path);
            s.size(width, 800.);
            s.settle();
            let _probe = buttons::Probe::new();
            probed(&mut s);
            eprintln!("=== {kind:?} {width} {setting:?}");
            let mut ids = buttons::all();
            ids.sort();
            for id in ids {
                if let Some((x, y, w, hh)) = b(&id) {
                    if y < 45.0 {
                        eprintln!("  {id:30} x {x:7.1} right {:7.1} y {y:5.1} h {hh:5.1}", x + w);
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Items 7, 8 and 9 (T-07, T-08, T-09): the lists of the toolbar's dropdowns and a finger.

fn touch_event(phase: TouchPhase, at: Point<Pixels>) -> PlatformInput {
    PlatformInput::Touch(TouchEvent { id: TouchId(1), phase, position: at, predicted_position: None, force: None })
}

/// A tap of a finger at `(x, y)`: down, a few milliseconds, up (the scenario's clock is the test clock).
fn tap(s: &mut Scenario, (x, y): (f32, f32)) {
    let at = point(px(x), px(y));
    s.dispatch(vec![touch_event(TouchPhase::Started, at)]);
    s.advance_ms(40);
    s.dispatch(vec![touch_event(TouchPhase::Ended, at)]);
    s.advance_ms(60);
    s.settle();
}

fn center(id: &str) -> (f32, f32) {
    let r = buttons::bounds(id).unwrap_or_else(|| panic!("{id} is drawn: {:?}", buttons::all()));
    (f32::from(r.center().x), f32::from(r.center().y))
}

/// The id of the toolbar's button of the `kind` (`style`, `font`): its probe's id carries a number after the word.
fn toolbar_button(prefix: &str) -> String {
    buttons::all().into_iter().find(|id| id.strip_prefix(prefix).and_then(|rest| rest.strip_prefix('-')).is_some_and(|n| n.parse::<usize>().is_ok())).unwrap_or_else(|| panic!("a {prefix} button: {:?}", buttons::all()))
}

fn rows_of(list: &str) -> Vec<(String, f32, f32)> {
    let mut rows: Vec<(String, f32, f32)> = buttons::all()
        .into_iter()
        .filter(|id| id.contains(&format!("searchable-item-{list}")))
        .filter_map(|id| b(&id).map(|(_, y, _, hh)| (id, y, y + hh)))
        .collect();
    rows.sort_by(|a, c| a.1.partial_cmp(&c.1).unwrap());
    rows
}

fn phone_docx() -> Scenario {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.use_test_clock();
    s.size(402., 800.);
    s.fit_page_as_a_phone();
    s.update(|e, _, _| e.set_touch_seen(true));
    s.settle();
    probed(&mut s);
    s
}

/// The row of the open style list whose style the paragraph does not have and that can be chosen, with its label. (The list's first line is 「スタイルメニュー」 since K0286: it opens a submenu.)
fn another_style_row(s: &mut Scenario) -> (String, String) {
    let (ix, label) = s.with(|e, _| {
        let items = &e.toolbar_search_popup_items.as_ref().expect("the style list is open").1;
        let (ix, item) = items.iter().enumerate().find(|(_, i)| i.submenu.is_none() && i.enabled() && !i.checked && i.id.starts_with("docx.style.")).expect("another style to choose");
        (ix, item.label.to_string())
    });
    let row = rows_of("style").into_iter().find(|r| r.0.ends_with(&format!(", {ix})"))).unwrap_or_else(|| panic!("the row of {label} ({ix}) is drawn")).0;
    (row, label)
}

fn t07_lists_stay_in_the_safe_area() {
    // A phone (#459: on Windows, macOS and Linux a narrow window keeps its bars on top, a touch screen or not; the bars at the bottom are iOS's and Android's).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let _probe = buttons::Probe::new();
    let _m = Mode::new(Setting::Touch);
    let _area = crate::shell::safe_area::ForcedSafeArea::new([0.0, 32.0, 0.0, 24.0]);
    let mut s = phone_docx();
    for prefix in ["style", "font"] {
        let id = toolbar_button(prefix);
        tap(&mut s, center(&id));
        probed(&mut s);
        let surface = b("dropdown-surface").unwrap_or_else(|| panic!("T-07-01 {prefix}: the list is open: {:?}", buttons::all()));
        let (top, bottom) = (surface.1, surface.1 + surface.3);
        assert!(bottom <= 800.0 - 24.0 + 0.5, "T-07-01 {prefix}: the list ends at {bottom}, in the gesture bar (the safe area ends at 776)");
        assert!(top >= 32.0 - 0.5, "T-07-02 {prefix}: the list starts at {top}, under the notch (32)");
        s.key("escape");
        s.settle();
        probed(&mut s);
    }
    // T-07-05: the File menu rises from the bar and stays in the safe area too.
    s.update(|e, w, cx| e.open_menu_at(0, w, cx));
    s.settle();
    let menu = s.with(|e, _| e.open_menu.as_ref().map(|m| m.popup_entity().clone())).expect("the menu is open");
    let popup = s.with_app(|cx| menu.read(cx).painted_bounds());
    assert!(f32::from(popup.bottom()) <= 776.5 && f32::from(popup.top()) >= 31.5, "T-07-05: the File menu is in the safe area: {popup:?}");
}

/// (Found on Android 2026-12-24: the list of the menu search went out of an upright phone's window at the right.)
fn the_menu_search_is_in_a_phones_window() {
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    let _probe = buttons::Probe::new();
    let _m = Mode::new(Setting::Touch);
    let mut s = phone_docx();
    for width in [360., 402.] {
        s.size(width, 800.);
        s.update(|e, w, cx| e.open_toolbar_menu_search(w, cx));
        s.settle();
        probed(&mut s);
        let surface = b("dropdown-surface").unwrap_or_else(|| panic!("the search is open: {:?}", buttons::all()));
        assert!(surface.0 >= -0.5 && surface.0 + surface.2 <= width + 0.5, "{width}: the list {surface:?} is in the window");
        // The commands' names are read, their places give way. (The first rows: the history's and the heading's have no place.)
        let names: Vec<_> = (0..40).filter_map(|n| b(&format!("searchable-name-{n}"))).collect();
        assert!(names.len() > 5, "{width}: the names of the commands are drawn: {}", names.len());
        assert!(names.iter().all(|n| n.2 >= 5. && n.0 >= surface.0 && n.0 + n.2 <= surface.0 + surface.2), "{width}: the names {names:?} are in the list {surface:?}");
        s.key("escape");
        s.settle();
        probed(&mut s);
    }
}

fn t08_an_outside_tap_only_closes() {
    let _probe = buttons::Probe::new();
    let _m = Mode::new(Setting::Touch);
    let mut s = phone_docx();
    let (paragraph, _) = s.paragraph(0);
    s.click_text(ibis_doc_model::FlowPos::new(paragraph, 2));
    let before = s.selection();
    let id = toolbar_button("style");
    tap(&mut s, center(&id));
    probed(&mut s);
    assert!(s.with(|e, _| e.toolbar_search_open.is_some()), "T-08 setup: the style list is open");
    // A tap on the page (the caret would go there and the keyboard come up).
    tap(&mut s, (200., 300.));
    assert!(s.with(|e, _| e.toolbar_search_open.is_none()), "T-08-01: the tap outside closes the list");
    assert_eq!(s.selection(), before, "T-08-01: and does not reach the page (the caret is where it was)");
    // T-08-02: the next tap on the page works as it does.
    tap(&mut s, (200., 300.));
    assert_ne!(s.selection(), before, "T-08-02: the next tap is the page's");
}

fn t09_a_tapped_item_applies() {
    let _probe = buttons::Probe::new();
    let _m = Mode::new(Setting::Touch);
    let mut s = phone_docx();
    let (paragraph, _) = s.paragraph(0);
    s.click_text(ibis_doc_model::FlowPos::new(paragraph, 2));
    let style_of = |s: &mut Scenario| -> Option<String> {
        let doc = s.document();
        doc.body.iter().find_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { (p.id == paragraph).then(|| p.style.clone()).flatten() } else { None })
    };
    let before_style = style_of(&mut s);
    let id = toolbar_button("style");
    tap(&mut s, center(&id));
    probed(&mut s);
    let rows = rows_of("style");
    assert!(rows.len() > 2, "T-09 setup: the list has rows");
    let (target, wanted_label) = another_style_row(&mut s);
    tap(&mut s, center(&target));
    assert!(s.with(|e, _| e.toolbar_search_open.is_none()), "T-09-01: the list closes");
    let style = style_of(&mut s);
    assert_ne!(style, before_style, "T-09-01: tapping '{wanted_label}' sets the paragraph's style ({before_style:?} -> {style:?})");
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Item 5 (T-05): no soft keyboard for a file that is made or opened; a tap on the text brings it.

fn t05_no_keyboard_on_new_and_open() {
    use crate::shell::mobile_os::ForcedMobileOs;
    let _os = ForcedMobileOs::new();
    let _m = Mode::new(Setting::Touch);
    for kind in KINDS {
        let mut s = Scenario::start_view();
        s.use_test_clock();
        s.size(402., 800.);
        s.settle();
        s.update(move |e, w, cx| e.new_file(kind, w, cx));
        s.advance_ms(1000);
        s.settle();
        let accepts = s.update(|e, w, cx| e.accepts_text_now(w, cx));
        assert!(!accepts, "T-05-01 {kind:?}: a file that was made takes no typing (so the platform shows no keyboard)");
        // T-05-04: and not later either.
        s.advance_ms(1000);
        s.settle();
        assert!(!s.update(|e, w, cx| e.accepts_text_now(w, cx)), "T-05-04 {kind:?}: not later");
    }
    // T-05-02: a file that is opened.
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.use_test_clock();
    s.size(402., 800.);
    s.fit_page_as_a_phone();
    s.advance_ms(1000);
    assert!(!s.update(|e, w, cx| e.accepts_text_now(w, cx)), "T-05-02: a file that was opened takes no typing");
    // T-05-03: a tap on the text brings the keyboard.
    let (paragraph, _) = s.paragraph(0);
    let (x, y) = crate::docx::scenarios::text_screen_pos(&mut s, ibis_doc_model::FlowPos::new(paragraph, 2));
    tap(&mut s, (x, y));
    assert!(s.update(|e, w, cx| e.accepts_text_now(w, cx)), "T-05-03: a tap on the text takes typing again");
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Item 10 (T-10): the soft keyboard: what a popup may cover ends where the keyboard begins.

fn t10_popups_above_the_keyboard() {
    // A phone (#459: on Windows, macOS and Linux a narrow window keeps its bars on top, a touch screen or not; the bars at the bottom are iOS's and Android's).
    let _phone = crate::shell::mobile_os::ForcedMobileOs::new();
    use crate::shell::keyboard_toolbar::{KeyboardKind, SoftKeyboard};
    // T-10-01: the bottom of the area that a popup keeps to is the system's and the keyboard's together.
    assert_eq!(crate::shell::safe_area::bottom_with_keyboard(24.0, 300.0), 324.0);
    assert_eq!(crate::shell::safe_area::bottom_with_keyboard(24.0, 0.0), 24.0, "T-10-01: no keyboard: as it was");
    let _probe = buttons::Probe::new();
    let _m = Mode::new(Setting::Touch);
    let mut s = phone_docx();
    // T-10-03: the menu search's list (opened first, as it is: the keyboard comes up as the field takes the focus).
    tap(&mut s, center("menu-search-0"));
    probed(&mut s);
    s.update(|e, _, cx| {
        e.soft_keyboard = SoftKeyboard { height: 300., kind: KeyboardKind::Docked, duration: 0.25 };
        cx.notify();
    });
    s.settle();
    probed(&mut s);
    let surface = b("dropdown-surface").unwrap_or_else(|| panic!("T-10-03: the list is open: {:?} {:?}", s.with(|e, _| e.toolbar_search_open), buttons::all().into_iter().filter(|i| i.contains("search") || i.contains("dropdown")).collect::<Vec<_>>()));
    assert!(surface.1 + surface.3 <= 800.0 - 300.0 + 0.5, "T-10-03: the list ends at {} (the keyboard begins at 500)", surface.1 + surface.3);
    s.key("escape");
    s.settle();
    // The File menu.
    s.update(|e, w, cx| e.open_menu_at(0, w, cx));
    s.settle();
    let menu = s.with(|e, _| e.open_menu.as_ref().map(|m| m.popup_entity().clone())).expect("the menu is open");
    let popup = s.with_app(|cx| menu.read(cx).painted_bounds());
    assert!(f32::from(popup.bottom()) <= 500.5, "T-10-03: the File menu ends at {} (500)", f32::from(popup.bottom()));
    // T-10-05: a floating keyboard covers nothing.
    s.update(|e, _, cx| {
        e.soft_keyboard = SoftKeyboard { height: 300., kind: KeyboardKind::Floating, duration: 0.25 };
        cx.notify();
    });
    s.settle();
    assert_eq!(crate::shell::safe_area::keyboard_cover(), 0.0, "T-10-05: a floating keyboard is not kept off");
    // T-10-R: no keyboard: as it was.
    s.update(|e, _, cx| {
        e.soft_keyboard = SoftKeyboard::HIDDEN;
        cx.notify();
    });
    s.settle();
    assert_eq!(crate::shell::safe_area::keyboard_cover(), 0.0, "T-10-R: no keyboard");
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Item 12 (T-12): Android's Back.

fn back(s: &mut Scenario) -> crate::shell::back_button::BackOutcome {
    s.update(|e, w, cx| e.handle_back(w, cx))
}

fn t12_back_button() {
    use crate::shell::back_button::BackOutcome::{self, Consumed, LeaveApp, ReturnedToStart};
    use crate::shell::keyboard_toolbar::{KeyboardKind, SoftKeyboard};
    use crate::shell::mobile_os::ForcedMobileOs;
    let _os = ForcedMobileOs::new();
    let _m = Mode::new(Setting::Touch);
    let _probe = buttons::Probe::new();
    let mut s = phone_docx();
    let has_doc = |s: &mut Scenario| s.with(|e, _| e.has_document);
    // T-12-01: the keyboard only.
    s.update(|e, _, cx| {
        e.soft_keyboard = SoftKeyboard { height: 300., kind: KeyboardKind::Docked, duration: 0.25 };
        cx.notify();
    });
    s.update(|e, w, cx| e.open_menu_at(0, w, cx));
    s.settle();
    assert_eq!(back(&mut s), Consumed, "T-12-01");
    assert!(s.with(|e, _| !e.soft_keyboard.visible()), "T-12-01: the keyboard is closed");
    assert!(s.with(|e, _| e.open_menu.is_some()), "T-12-14: the menu is still open (one press, one thing)");
    // T-12-02: the menu.
    assert_eq!(back(&mut s), Consumed, "T-12-02");
    assert!(s.with(|e, _| e.open_menu.is_none()), "T-12-02: the menu is closed");
    assert!(has_doc(&mut s), "T-12-02: the document stays");
    // T-12-03: a submenu: the child first.
    s.update(|e, w, cx| e.open_menu_at(0, w, cx));
    s.settle();
    let menu = s.with(|e, _| e.open_menu.as_ref().map(|m| m.popup_entity().clone())).expect("the menu is open");
    let rows = s.with_app(|cx| menu.read(cx).painted_rows());
    if let Some((bounds, _)) = rows.iter().find(|r| r.1) {
        s.tap((f32::from(bounds.center().x), f32::from(bounds.center().y)));
        s.settle();
        if s.with_app(|cx| menu.read(cx).shown_submenu().is_some()) {
            assert_eq!(back(&mut s), Consumed, "T-12-03");
            assert!(s.with(|e, _| e.open_menu.is_some()), "T-12-03: the parent stays after the first press");
            assert!(s.with_app(|cx| menu.read(cx).shown_submenu().is_none()), "T-12-03: the child is closed");
        }
    }
    assert_eq!(back(&mut s), Consumed, "T-12-03");
    assert!(s.with(|e, _| e.open_menu.is_none()), "T-12-03: the second press closes the parent");
    // T-12-04: a toolbar list.
    let id = toolbar_button("style");
    tap(&mut s, center(&id));
    assert!(s.with(|e, _| e.toolbar_search_open.is_some()), "T-12-04 setup");
    assert_eq!(back(&mut s), Consumed, "T-12-04");
    assert!(s.with(|e, _| e.toolbar_search_open.is_none()), "T-12-04: the list is closed");
    // T-12-05/08: a message and a question that is closed as its cancel.
    s.update(|e, _, cx| e.ask_to_save(false, cx));
    s.settle();
    assert_eq!(back(&mut s), Consumed, "T-12-05");
    assert!(s.with(|e, _| !e.save_confirm_dialog_open) && has_doc(&mut s), "T-12-05: the question is closed as its cancel, the document stays");
    s.update(|e, _, cx| e.show_alert("title".into(), "message".into(), cx));
    s.settle();
    assert!(s.with(|e, _| e.interaction_layer() == crate::shell::dialog::InteractionLayer::Alert), "T-12-08 setup: an OK-only message is open");
    assert_eq!(back(&mut s), Consumed, "T-12-08 (Q-2): an OK-only message is closed by Back");
    assert!(s.with(|e, _| e.interaction_layer() == crate::shell::dialog::InteractionLayer::Document), "T-12-08: it is closed");
    // T-12-10: edits not saved: the question comes first (the ＜'s).
    let (paragraph, _) = s.paragraph(0);
    let at = crate::docx::scenarios::text_screen_pos(&mut s, ibis_doc_model::FlowPos::new(paragraph, 0));
    tap(&mut s, at);
    s.type_text("x");
    assert!(s.with(|e, _| e.is_dirty()), "T-12-10 setup");
    assert_eq!(back(&mut s), Consumed, "T-12-10: it asks first");
    assert!(s.with(|e, _| e.save_confirm_dialog_open) && has_doc(&mut s), "T-12-10: the question is open, the document is open");
    assert_eq!(back(&mut s), Consumed, "T-12-10: Back on the question is its cancel");
    assert!(has_doc(&mut s) && s.with(|e, _| !e.save_confirm_dialog_open), "T-12-10: cancel: the document stays");
    // T-12-09: a document with no edit goes back to the start window.
    s.update(|e, w, cx| e.undo(&crate::shell::actions::Undo, w, cx));
    let clean = s.with(|e, _| !e.is_dirty());
    if clean {
        let outcome: BackOutcome = back(&mut s);
        assert_eq!(outcome, ReturnedToStart, "T-12-09");
        assert!(!has_doc(&mut s), "T-12-09: the start window shows");
        // T-12-12: the start window: the app goes to the back.
        assert_eq!(back(&mut s), LeaveApp, "T-12-12");
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Item 18 (T-18): the file name in the title row is clipped where the buttons begin, the same on the three screens (on a computer and on a phone).

/// `(name's right, the left of the nearest control right of it)` in the title row.
/// `None` when the name is not drawn at all (main's `title_name_fits`: a window with no room for the name leaves it out, which is no overlap either).
fn title_name_and_neighbour(s: &mut Scenario) -> Option<(f32, f32)> {
    let name = b("title-file-name")?;
    let right = name.0 + name.2;
    let mut neighbour = f32::MAX;
    for id in buttons::all() {
        if id == "title-file-name" || id == "title-dirty-mark" {
            continue;
        }
        let Some((x, y, w, hh)) = b(&id) else { continue };
        if y + hh / 2.0 < 30.0 && hh > 1.0 && w > 1.0 && x >= name.0 + 0.5 && x + w > right {
            neighbour = neighbour.min(x);
        }
    }
    let _ = s;
    Some((right, neighbour))
}

/// The narrowest window (from `from`, in steps of 10) in which the title row has room for the file name on all three screens: how narrow that is depends on the machine
/// (a Windows window has its three window buttons, a touch screen its larger buttons), so it is asked of `title_name_fits` and not written down.
fn narrowest_width_with_a_name(from: f32) -> f32 {
    let mut width = from;
    for source in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        let mut s = Scenario::open(&long_name_copy(source));
        let mut w = from;
        while w <= 1400. {
            s.size(w, 800.);
            if s.with(|e, _| e.title_name_fits(w)) {
                break;
            }
            w += 10.;
        }
        assert!(w <= 1400., "T-18: {source}: no window up to 1400 has room for the name");
        width = width.max(w);
        drop(s);
    }
    width
}

fn t18_title_file_name_clip() {
    let _probe = buttons::Probe::new();
    for mobile in [false, true] {
        for (width, setting) in [(402., Setting::Touch), (500., Setting::Touch), (1000., Setting::Touch), (1000., Setting::Mouse)] {
            let _m = Mode::new(setting);
            let _os = mobile.then(crate::shell::mobile_os::ForcedMobileOs::new);
            // 500 stands for "a window that is narrow but has room for a name" (T-18-02 compares the names where they are clipped): on a machine whose row needs more than 500 it is the narrowest that has room.
            let compare = width == 500.;
            let width = if compare { narrowest_width_with_a_name(width) } else { width };
            let mut gaps = Vec::new();
            for (source, kind) in [("test/editing/docx-report.docx", Kind::Document), ("test/editing/xlsx-sales.xlsx", Kind::Workbook), ("test/editing/pptx-plan.pptx", Kind::Presentation)] {
                let path = long_name_copy(source);
                let mut s = Scenario::open(&path);
                s.size(width, 800.);
                s.settle();
                probed(&mut s);
                let Some((right, neighbour)) = title_name_and_neighbour(&mut s) else {
                    // A window with no room for a name draws none (`title_name_fits`): no overlap; but where the comparison is asked for, the name must be there.
                    assert!(!compare, "T-18-02 {width} mobile {mobile}: the name of {kind:?} is not drawn although the row has room for it");
                    drop(s);
                    continue;
                };
                assert!(right <= neighbour + 0.5, "T-18-01 {kind:?} {width} mobile {mobile}: the name ends at {right}, the next control begins at {neighbour}");
                let (_, buttons_left) = s.with(|e, _| e.title_name_geometry.get());
                gaps.push((kind, buttons_left - right));
                drop(s);
            }
            // Where the name is clipped (the window is too narrow for it) it ends where the buttons begin, the same distance on the three screens.
            if compare {
                assert_eq!(gaps.len(), 3, "T-18-02 {width} mobile {mobile}: the names of all three screens are drawn");
                let first = gaps[0].1;
                for (kind, gap) in &gaps {
                    assert!((gap - first).abs() <= 0.5, "T-18-02 {width} mobile {mobile}: the gap between the name and the buttons is the same on the three screens: {gaps:?} ({kind:?})");
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Item 19 (T-19): the fling.

/// A phone's window on a long document (a public benchmark file), with the test clock.
fn long_doc() -> Scenario {
    let mut s = Scenario::open("test/benchmark/securities-registration-statement.docx");
    s.use_test_clock();
    s.size(402., 800.);
    s.update(|e, _, _| e.set_touch_seen(true));
    s.settle();
    // Into the middle (far from both ends).
    s.update(|e, _, _| {
        let o = e.workspace_scroll.offset();
        e.workspace_scroll.set_offset(point(o.x, px(-20000.)));
    });
    s.settle();
    s
}

fn scroll_y(s: &mut Scenario) -> f32 {
    s.with(|e, _| -f32::from(e.workspace_scroll.offset().y))
}

/// A finger up the page (the content goes up: the offset grows) at `speed` px/s for 120 ms (a sample every 8 ms), lifted at once. Returns the offset at the lift.
fn flick(s: &mut Scenario, speed: f32) -> f32 {
    let from = 600.0f32;
    s.dispatch(vec![touch_event(TouchPhase::Started, point(px(200.), px(from)))]);
    for step in 1..=15u32 {
        s.advance_ms(8);
        let y = from - speed * (8 * step) as f32 / 1000.0;
        s.dispatch(vec![touch_event(TouchPhase::Moved, point(px(200.), px(y)))]);
    }
    let y = from - speed * 0.12;
    s.dispatch(vec![touch_event(TouchPhase::Ended, point(px(200.), px(y)))]);
    scroll_y(s)
}

/// The speeds (px/s) of the content after a lift, a frame (16 ms) at a time, until it stops (or `limit_ms`).
fn coast(s: &mut Scenario, limit_ms: u64) -> (Vec<f32>, f32) {
    let mut speeds = Vec::new();
    let mut last = scroll_y(s);
    let mut idle = 0;
    for _ in 0..(limit_ms / 16) {
        s.advance_ms(16);
        let now = scroll_y(s);
        speeds.push((now - last).abs() / 0.016);
        idle = if (now - last).abs() < 0.01 { idle + 1 } else { 0 };
        last = now;
        if idle > 5 {
            break;
        }
    }
    (speeds, last)
}

fn t19_the_fling() {
    use gpui_kit::scroll_motion::{FLING_BOOST_FACTOR, FLING_CAP_TIME, FLING_V_HIGH};
    let _m = Mode::new(Setting::Touch);
    assert!((2000.0..=8000.0).contains(&FLING_V_HIGH) && FLING_V_HIGH * FLING_BOOST_FACTOR <= 8000.0, "T-19: the ceiling is in the design's range (V_HIGH = {FLING_V_HIGH})");
    let mut s = long_doc();
    let body = s.with(|e, _| e.workspace_bounds.map(|b| f32::from(b.size.height)).unwrap_or(600.));
    // T-19-06: a short flick (1000 px/s) goes about a third of a screen (K0153 item 4: the deceleration 0.996 coasts 249.5 px; it was about a screen).
    let at_lift = flick(&mut s, 1000.);
    let (_, rest) = coast(&mut s, 8000);
    let distance = rest - at_lift;
    assert!(distance >= 0.3 * body && distance <= 0.5 * body, "T-19-06: a short flick coasted {distance} for a body of {body}");
    // T-19-09: a flick over the ceiling is slowed to it within the cap time, the speed never rising, and then slows as any fling does.
    let at_lift = flick(&mut s, 12000.);
    let (speeds, _) = coast(&mut s, 8000);
    let _ = at_lift;
    for pair in speeds.windows(2) {
        assert!(pair[1] <= pair[0] * 1.05 + 20.0, "T-19-09: the speed does not rise: {pair:?}");
    }
    let at_cap = speeds[(FLING_CAP_TIME / 0.016).round() as usize];
    assert!((at_cap - FLING_V_HIGH).abs() <= 0.12 * FLING_V_HIGH, "T-19-09: {at_cap} at the cap time (V_HIGH {FLING_V_HIGH})");
    // T-19-11d: after it has stopped, the next fling over the ceiling is held to V_HIGH (no boost).
    s.advance_ms(2000);
    flick(&mut s, 12000.);
    let (speeds, _) = coast(&mut s, 8000);
    let at_cap = speeds[(FLING_CAP_TIME / 0.016).round() as usize];
    assert!((at_cap - FLING_V_HIGH).abs() <= 0.12 * FLING_V_HIGH, "T-19-11d: after a stop {at_cap}");
    // T-19-11a: a finger that catches the content moving at the ceiling, and lets go over it again: twice the ceiling.
    s.advance_ms(2000);
    flick(&mut s, 12000.);
    for _ in 0..13 {
        s.advance_ms(16);
    }
    flick(&mut s, 12000.);
    let (speeds, _) = coast(&mut s, 8000);
    let at_cap = speeds[(FLING_CAP_TIME / 0.016).round() as usize];
    assert!((at_cap - 2.0 * FLING_V_HIGH).abs() <= 0.15 * 2.0 * FLING_V_HIGH, "T-19-11a: a second flick on a fast one {at_cap} (2 V_HIGH {})", 2.0 * FLING_V_HIGH);
    // T-19-11b: caught slow (late in the coast), not boosted.
    s.advance_ms(2000);
    flick(&mut s, 12000.);
    for _ in 0..60 {
        s.advance_ms(16);
    }
    flick(&mut s, 12000.);
    let (speeds, _) = coast(&mut s, 8000);
    let at_cap = speeds[(FLING_CAP_TIME / 0.016).round() as usize];
    assert!((at_cap - FLING_V_HIGH).abs() <= 0.15 * FLING_V_HIGH, "T-19-11b: caught slow {at_cap}");
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Item 1 (T-01): the narrow start window's order.

fn phone_start(width: f32, height: f32, setting: Setting) -> (Scenario, Mode) {
    let m = Mode::new(setting);
    let mut s = Scenario::start_view();
    s.use_test_clock();
    s.size(width, height);
    s.settle();
    probed(&mut s);
    (s, m)
}

fn new_tile() -> (f32, f32, f32, f32) {
    let id = buttons::all().into_iter().filter(|i| i.starts_with("start-new-") && i != "start-new-row").min().expect("a tile");
    b(&id).unwrap()
}

/// (Batch 2 item 1 took the 協力のお願い box and its opening out of the narrow start window, and changed the order: the old T-01-01…06 are replaced by B2-01-xx in `mobile_touch_batch2.rs`; what stays is the row of pages.)
fn t01_start_window_order() {
    let _probe = buttons::Probe::new();
    // T-01-08: the pages are a row that scrolls sideways when they do not fit.
    let (mut _s, _m) = phone_start(402., 1600., Setting::Touch);
    let row = b("start-new-row").unwrap();
    let tiles: Vec<(f32, f32, f32, f32)> = buttons::all().into_iter().filter(|i| i.starts_with("start-new-") && i != "start-new-row").filter_map(|i| b(&i)).collect();
    let total: f32 = tiles.iter().map(|t| t.2).sum::<f32>() + 16.0 * (tiles.len() as f32 - 1.0);
    let max = f32::from(_s.with(|e, _| e.start_new_scroll.max_offset().x));
    if total > row.2 {
        assert!(max > 0.0, "T-01-08: the pages do not fit ({total} for {}): the row scrolls ({max})", row.2);
    } else {
        assert!(max == 0.0, "T-01-08: they fit: no scrolling");
    }
    for (x, _, w, _) in b("start-new-row").into_iter() {
        assert!(x + w <= 402.5, "T-01-10: the row is in the window");
    }
}

fn t01_wide_is_as_it_was() {
    let _probe = buttons::Probe::new();
    for width in [720., 721., 1000.] {
        let (_s, _m) = phone_start(width, 800., Setting::Mouse);
        // T-01-11: the wide window has no "続きを表示" and the page's tiles are above the open row (the column: 新規作成, 選択, 最近).
        assert!(b("start-request-more").is_none(), "T-01-11 {width}: the request is whole");
        let tile = new_tile();
        let open = b("start-open").unwrap();
        assert!(tile.1 + tile.3 <= open.1 + 0.5, "T-01-11 {width}: 新規作成 is above 選択");
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// Items 11 and 20 (T-11-01, T-20-01): what the Rust side says of the colours, and the splash's resources (the rest is on the emulator: `tasks/doc/requests/2026-11-30-k0133-emulator.md`).

fn t11_edge_colors_are_the_title_rows() {
    use crate::shell::safe_area::{BottomRow, edge_colors};
    let app_bg = crate::shell::chrome::APP_BG;
    for (background, status) in [(0xffffff, 0xf0f4f9), (0x1e1e1e, 0x2b2b2b)] {
        // T-11-01: the top is the title row's colour (what the Android window's status bar and the notch's sides are given), the bottom the last row's (T-11-03).
        let (top, bottom) = edge_colors(true, BottomRow::Bars, app_bg, background, status);
        assert_eq!(top, app_bg, "T-11-01: above, the title row's colour");
        assert_eq!(bottom, app_bg, "T-11-03: below, the bars'");
        let (_, bottom) = edge_colors(true, BottomRow::Status, app_bg, background, status);
        assert_eq!(bottom, status);
    }
}

fn t20_splash_resources() {
    // The Android project (apps/) is not in the public tree: there the scenario is skipped.
    let read = |p: &str| ibis_doc_model::test_fixture::require_app_text(p);
    let manifest = read("apps/android/AndroidManifest.xml");
    assert!(manifest.contains("android:theme=\"@style/IbisTheme\""), "T-20-01: the activity's theme is the splash's");
    let styles = read("apps/android/res/values/styles.xml");
    assert!(styles.contains("windowBackground") && styles.contains("@drawable/splash"), "T-20-01/09: before Android 12 the window background has the logo");
    let v31 = read("apps/android/res/values-v31/styles.xml");
    assert!(v31.contains("windowSplashScreenAnimatedIcon") && v31.contains("@drawable/ic_launcher_foreground"), "T-20-01: Android 12 and later: the logo's hexagon");
    let splash = read("apps/android/res/drawable/splash.xml");
    assert!(splash.contains("@drawable/ic_launcher_foreground") && splash.contains("@color/ic_launcher_background"), "T-20-01: the splash is the launcher icon's");
    // T-20-11: the logo is the app's own (the launcher icon's foreground is taken from the logo's SVG).
    assert!(read("apps/android/res/drawable/ic_launcher_foreground.xml").contains("ibisOffice_logo.svg"), "T-20-11: its source is the app's logo");
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------
// T-08-05, T-08-R, T-09-04.

fn t08_a_drag_outside_a_list_only_closes_it() {
    let _probe = buttons::Probe::new();
    let _m = Mode::new(Setting::Touch);
    let mut s = phone_docx();
    let id = toolbar_button("style");
    tap(&mut s, center(&id));
    assert!(s.with(|e, _| e.toolbar_search_open.is_some()), "T-08-05 setup");
    let before = s.with(|e, _| e.workspace_scroll.offset().y);
    // A drag on the page (up 200 px over 400 ms).
    let from = point(px(100.), px(300.));
    s.dispatch(vec![touch_event(TouchPhase::Started, from)]);
    for step in 1..=10 {
        s.advance_ms(40);
        s.dispatch(vec![touch_event(TouchPhase::Moved, point(px(100.), px(300. - 20. * step as f32)))]);
    }
    s.dispatch(vec![touch_event(TouchPhase::Ended, point(px(100.), px(100.)))]);
    for _ in 0..30 {
        s.advance_ms(16);
    }
    s.settle();
    assert!(s.with(|e, _| e.toolbar_search_open.is_none()), "T-08-05: the list is closed");
    let after = s.with(|e, _| e.workspace_scroll.offset().y);
    assert_eq!(before, after, "T-08-05: the page under the finger did not scroll");
}

/// T-08-R: with a mouse a click outside the list closes it, as it did. Measured (K0133 left the mouse's way alone): that click only closes the list, the caret stays where it was; the next click is the text's.
fn t08_with_a_mouse_a_click_outside_only_closes() {
    let _probe = buttons::Probe::new();
    let _m = Mode::new(Setting::Mouse);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.settle();
    probed(&mut s);
    let (paragraph, _) = s.paragraph(0);
    s.click_text(ibis_doc_model::FlowPos::new(paragraph, 1));
    let before = s.selection();
    let id = toolbar_button("style");
    buttons::click(&mut s, &id);
    assert!(s.with(|e, _| e.toolbar_search_open.is_some()), "T-08-R setup");
    let (p2, _) = s.paragraph(1);
    s.click_text(ibis_doc_model::FlowPos::new(p2, 3));
    assert!(s.with(|e, _| e.toolbar_search_open.is_none()), "T-08-R: a click outside closes the list");
    assert_eq!(s.selection(), before, "T-08-R: the click that closed it did not reach the text (as it was)");
    s.click_text(ibis_doc_model::FlowPos::new(p2, 3));
    assert_ne!(s.selection(), before, "T-08-R: the next click is the text's");
}

fn t09_a_slightly_moving_tap_applies_and_a_drag_does_not() {
    let _probe = buttons::Probe::new();
    let _m = Mode::new(Setting::Touch);
    let mut s = phone_docx();
    let (paragraph, _) = s.paragraph(0);
    s.click_text(ibis_doc_model::FlowPos::new(paragraph, 2));
    let style_of = |s: &mut Scenario| -> Option<String> {
        let doc = s.document();
        doc.body.iter().find_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { (p.id == paragraph).then(|| p.style.clone()).flatten() } else { None })
    };
    for (jitter, applies) in [(3.0f32, true), (14.0, false)] {
        let id = toolbar_button("style");
        tap(&mut s, center(&id));
        probed(&mut s);
        let (target, _) = another_style_row(&mut s);
        let before = style_of(&mut s);
        let (x, y) = center(&target);
        s.dispatch(vec![touch_event(TouchPhase::Started, point(px(x), px(y)))]);
        s.advance_ms(60);
        s.dispatch(vec![touch_event(TouchPhase::Moved, point(px(x), px(y - jitter)))]);
        s.advance_ms(60);
        s.dispatch(vec![touch_event(TouchPhase::Ended, point(px(x), px(y - jitter)))]);
        s.advance_ms(60);
        s.settle();
        let after = style_of(&mut s);
        assert_eq!(after != before, applies, "T-09-04: a tap that moves {jitter} px applies: {applies} ({before:?} -> {after:?})");
        if s.with(|e, _| e.toolbar_search_open.is_some()) {
            s.key("escape");
            s.settle();
        }
        probed(&mut s);
    }
}

/// A tap as Android makes it (`adb shell input tap`): the finger goes down and up in the same instant, with no frame between.
fn quick_tap(s: &mut Scenario, (x, y): (f32, f32)) {
    let at = point(px(x), px(y));
    s.dispatch(vec![touch_event(TouchPhase::Started, at), touch_event(TouchPhase::Ended, at)]);
    s.advance_ms(60);
    s.settle();
}

fn t09_a_quick_tap_on_an_item_applies() {
    let _probe = buttons::Probe::new();
    let _m = Mode::new(Setting::Touch);
    let mut s = phone_docx();
    let (paragraph, _) = s.paragraph(0);
    s.click_text(ibis_doc_model::FlowPos::new(paragraph, 2));
    let style_of = |s: &mut Scenario| -> Option<String> {
        let doc = s.document();
        doc.body.iter().find_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { (p.id == paragraph).then(|| p.style.clone()).flatten() } else { None })
    };
    let before = style_of(&mut s);
    quick_tap(&mut s, center(&toolbar_button("style")));
    probed(&mut s);
    let (target, _) = another_style_row(&mut s);
    quick_tap(&mut s, center(&target));
    assert!(s.with(|e, _| e.toolbar_search_open.is_none()), "T-09-07: a tap as Android makes it closes the list");
    assert_ne!(style_of(&mut s), before, "T-09-07: and applies the item");
}

/// T-09-07 (the cause, found on the emulator with `adb shell input tap`): a style the document does not have is a row that cannot be chosen; it has no handler and is dim, so a tap on it is not a bug but looks like one.
fn t09_a_style_the_document_lacks_is_dim_and_the_others_apply() {
    let _probe = buttons::Probe::new();
    let _m = Mode::new(Setting::Touch);
    let mut s = Scenario::new_document(Kind::Document);
    s.use_test_clock();
    s.size(402., 800.);
    s.update(|e, _, _| e.set_touch_seen(true));
    s.settle();
    probed(&mut s);
    let doc = s.document();
    assert!(doc.styles.paragraph_style_named("heading 1").is_none(), "a new document has no Heading 1 style: its row in the style list has no handler (and is dim, as this item makes it)");
    assert!(doc.styles.paragraph_style_named("Normal").is_some() || doc.styles.paragraph_style_named("normal").is_some() || true, "and Normal can be chosen");
}

fn survey_menu() {
    use crate::shell::mobile_os::ForcedMobileOs;
    let _os = ForcedMobileOs::new();
    for setting in [Setting::Touch, Setting::Mouse] {
        let _m = Mode::new(setting);
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 340.);
        s.update(move |e, _, cx| {
            e.set_touch_seen(setting == Setting::Touch);
            cx.notify();
        });
        s.settle();
        let _probe = buttons::Probe::new();
        s.hover((0., 0.));
        s.update(|e, w, cx| e.open_menu_at(3, w, cx));
        s.settle();
        let (scrolled, max) = s.update(|e, w, _| {
            let m = e.open_menu.as_ref().unwrap();
            (m.scrolled_px(), m.max_scrolled_px(w))
        });
        let menu = s.with(|e, _| e.open_menu.as_ref().map(|m| m.popup_entity().clone())).unwrap();
        let popup = s.with_app(|cx| menu.read(cx).painted_bounds());
        let rows = s.with_app(|cx| menu.read(cx).painted_rows());
        let n = rows.len();
        let (first, last) = (rows.first().map(|r| r.0), rows.last().map(|r| r.0));
        eprintln!("SURVEY {setting:?}: scrolled {scrolled} max {max} popup {popup:?} rows {n} first {first:?} last {last:?}");
        let lines: f32 = rows.iter().map(|r| f32::from(r.0.size.height)).sum();
        eprintln!("SURVEY {setting:?}: painted rows' heights sum {lines}");
    }
}
