// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0289 (`tasks/doc/test-design/K0289-tab-shrink.md`): the document tabs of the title row shrink, as Chrome's do, down to the width of
//! the icon before the strip scrolls (the user, 2026-12-19: with about 12 new documents open and the window made narrower, the tabs stopped at
//! their least width; Chrome's go down to one icon).
//!
//! The widths are measured from the tabs' painted bounds (`tab_bounds_snapshot`, the tab box with its padding) and the strip's
//! (`tab_bar_bounds_snapshot`). The icon is 14 px and the tab's padding 8 px on each side (`tab_bar.rs`): a tab of the icon alone is 30 px; the close
//! button is 18 px, so a selected tab that keeps it is at least 34 px.
use gpui_kit::{Bounds, Pixels, point, px};
use ibis_formats::Kind;
use ibis_office_base::touch_mode::{self, Setting};

use crate::shell::i18n::{Language, LanguageSetting};
use crate::shell::scenario::{Scenario, button_probe as buttons};
use crate::shell::settings::{MultipleFilesMode, set_multiple_files_mode};
use crate::xlsx::scenarios::SheetSteps;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0289_t01_two_tabs_in_a_wide_window_keep_their_whole_width", t01_two_tabs_keep_their_width),
        ("shell::k0289_t08_a_tab_can_be_dragged_past_another_in_a_narrow_strip", t08_drag_in_a_narrow_strip),
        ("shell::k0289_t12_below_720_the_file_name_menu_stands_for_the_tabs", t12_below_720_no_tab_strip),
        ("shell::k0289_t02_twelve_tabs_shrink_evenly_and_all_show_from_1400_to_720", t02_twelve_tabs_shrink_evenly),
        ("shell::k0289_t03_thirty_tabs_at_720_are_icons_and_the_selected_keeps_its_close_button", t03_thirty_tabs_at_720),
        ("shell::k0289_t04_the_selected_tab_shows_wherever_it_is", t04_selected_tab_shows),
        ("shell::k0289_t05_narrow_tabs_hide_the_name_and_the_close_button_but_the_selected", t05_what_a_narrow_tab_shows),
        ("shell::k0289_t06_widened_again_the_tabs_grow_back", t06_widened_again),
        ("shell::k0289_t07_the_shrink_is_the_same_in_touch_mode_and_in_hebrew", t07_touch_and_rtl),
        ("shell::k0289_t09_a_tab_closed_in_a_narrow_strip_gives_its_room_to_the_others", t09_close_gives_room),
        ("shell::k0289_t10_an_icon_tab_moves_to_another_window_and_escape_cancels", t10_icon_tab_to_another_window),
        ("shell::k0289_t11_an_icon_tab_shows_that_it_is_unsaved", t11_unsaved_icon_tab),
        ("shell::k0289_t13_a_pdf_tab_shrinks_as_the_others", t13_pdf_tab_shrinks),
    ]
}

/// None waits now (K0289 is in).
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// The icon (14) and the padding (8 + 8): a tab of the icon alone.
const ICON_TAB: f32 = 30.0;
/// The close button (18) and the padding: the selected tab keeps it (Chrome).
const CLOSE_TAB: f32 = 34.0;
/// What a tab is at most (`TAB_MAX_WIDTH`).
const MAX_TAB: f32 = 200.0;
/// The kinds of the tabs the tests open, in turn (the four kinds a new tab can be: the PDF screen opens files only).
const KINDS: [Kind; 4] = [Kind::Workbook, Kind::Presentation, Kind::Document, Kind::Diagram];

fn w(b: &Bounds<Pixels>) -> f32 {
    f32::from(b.size.width)
}

/// A document window of `count` tabs (a document, then the kinds in turn), `width` wide, the tab `selected` chosen.
fn window_of(count: usize, width: f32, selected: usize) -> Scenario {
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(width, 700.);
    s.update(|e, win, cx| {
        for i in 1..count {
            e.new_tab_of_kind(KINDS[(i - 1) % KINDS.len()], win, cx);
        }
        e.select_tab(selected, win, cx);
    });
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), count);
    s
}

struct Strip {
    tabs: Vec<Bounds<Pixels>>,
    strip: Bounds<Pixels>,
    selected: usize,
    /// The strip scrolls (its tabs overflow it).
    overflows: bool,
}

fn strip(s: &mut Scenario) -> Strip {
    s.settle();
    let (tabs, strip, selected, overflows) =
        s.with(|e, _| (e.tab_bounds_snapshot(), e.tab_bar_bounds_snapshot(), e.active_tab_index(), e.tab_strip_overflows()));
    Strip { tabs, strip, selected, overflows }
}

impl Strip {
    /// The tabs surely fit as icons: each icon tab and the gap of 2 px between tabs, and besides them the bar's other parts (its padding of
    /// 6 px on each side, the `+` and `▼` and the drag room at their right: 12 + 45 + 16 px with a mouse, 12 + 2 + 36 + 1 + 36 + 16 by touch), all
    /// within `OTHER_PARTS`.
    fn icons_surely_fit(&self) -> bool {
        const OTHER_PARTS: f32 = 140.0;
        self.tabs.len() as f32 * (ICON_TAB + 2.0) + CLOSE_TAB - ICON_TAB + OTHER_PARTS <= f32::from(self.strip.size.width)
    }
    /// R1, R2, R3, R6: the strip scrolls only when the tabs do not fit as icons (`icons_surely_fit`, or the strip overflows with every tab but the
    /// selected one an icon); while it does not, all show and the others are one width (within 1 px). The selected tab shows either way.
    /// (The bar's width counts the `+`, the `▼` and the drag room at the right of the tabs as well: whether the tabs fit as icons is told by the
    /// strip's overflow, and `icons_surely_fit` keeps that from being an overflow the tabs did not need.)
    fn check_shrunk(&self, at: &str) {
        assert!(self.shows(self.selected), "{at}: the selected tab is out of sight: {}", self.describe());
        let others = self.others();
        let (lo, hi) = others.iter().fold((f32::MAX, 0f32), |(lo, hi), &x| (lo.min(x), hi.max(x)));
        assert!(!(self.overflows && self.icons_surely_fit()), "{at}: the strip scrolls though the tabs fit as icons: {}", self.describe());
        if !self.overflows {
            assert!(self.all_show(), "{at}: a tab is scrolled out of sight while the tabs fit as icons: {}", self.describe());
            assert!(others.is_empty() || hi - lo <= 1.0, "{at}: the tabs are not one width: {}", self.describe());
        } else {
            assert!(hi <= ICON_TAB + 4.0, "{at}: the tabs do not fit, the others must be icons: {}", self.describe());
        }
    }
    /// Every tab is inside the strip (nothing is scrolled out of sight).
    fn all_show(&self) -> bool {
        let (l, r) = (f32::from(self.strip.left()) - 1.0, f32::from(self.strip.right()) + 1.0);
        self.tabs.iter().all(|b| f32::from(b.left()) >= l && f32::from(b.right()) <= r)
    }
    fn shows(&self, i: usize) -> bool {
        let b = self.tabs[i];
        f32::from(b.left()) >= f32::from(self.strip.left()) - 1.0 && f32::from(b.right()) <= f32::from(self.strip.right()) + 1.0
    }
    fn others(&self) -> Vec<f32> {
        self.tabs.iter().enumerate().filter(|(i, _)| *i != self.selected).map(|(_, b)| w(b)).collect()
    }
    fn describe(&self) -> String {
        format!("strip {:.1}..{:.1}, overflows {}, selected {}, widths {:?}, selected at {:.1}..{:.1}", f32::from(self.strip.left()), f32::from(self.strip.right()), self.overflows, self.selected,
            self.tabs.iter().map(|b| (w(b) * 10.).round() / 10.).collect::<Vec<_>>(), f32::from(self.tabs[self.selected].left()), f32::from(self.tabs[self.selected].right()))
    }
}

/// T01 (no change where there is room): two tabs in a 1400 px window show whole, each at most 200 px and wide enough for its name and its
/// close button (their widths are their own, as now).
fn t01_two_tabs_keep_their_width() {
    let mut s = window_of(2, 1400., 0);
    let st = strip(&mut s);
    for b in &st.tabs {
        assert!(w(b) <= MAX_TAB + 2.0 && w(b) >= 80.0, "T01: {}", st.describe());
    }
    assert!(st.all_show(), "T01: {}", st.describe());
}

/// T02 (R1, R2, R3): twelve tabs, the window from 1400 px down to 720 px by 40 px (the strip is 892 px wide at 1400 and 212 at 720 on the main of
/// 2026-12-19): at every width, `check_shrunk`, and no tab is wider than at the width before (it shrinks, never jumps).
fn t02_twelve_tabs_shrink_evenly() {
    let mut s = window_of(12, 1400., 0);
    shrink_from_1400_to_720(&mut s, "T02");
}

/// T02's steps on the window `s` (1400 px wide when called).
fn shrink_from_1400_to_720(s: &mut Scenario, name: &str) {
    let mut before: Option<f32> = None;
    let mut width = 1400.;
    while width >= 720. {
        s.size(width, 700.);
        let st = strip(s);
        st.check_shrunk(&format!("{name} at {width}"));
        let hi = st.others().iter().copied().fold(0f32, f32::max);
        assert!(hi >= ICON_TAB - 1.0 && hi <= MAX_TAB + 1.0, "{name} at {width}: {}", st.describe());
        if let Some(b) = before {
            assert!(hi <= b + 0.5, "{name} at {width}: a tab grew while the window narrowed ({b} -> {hi})");
        }
        before = Some(hi);
        width -= 40.;
    }
}

/// T03 (R3, R4, R6): thirty tabs at 720 px do not fit even as icons: the others are icons (30 px, within 4), the selected one keeps its close
/// button (34 px or more), and only then does the strip scroll; the selected tab shows.
fn t03_thirty_tabs_at_720() {
    for selected in [0, 14, 29] {
        let mut s = window_of(30, 720., selected);
        let st = strip(&mut s);
        for x in st.others() {
            assert!((ICON_TAB - 1.0..=ICON_TAB + 4.0).contains(&x), "T03 selected {selected}: a tab is not an icon: {}", st.describe());
        }
        assert!(w(&st.tabs[selected]) >= CLOSE_TAB - 0.5, "T03 selected {selected}: the selected tab lost its close button's room: {}", st.describe());
        assert!(st.shows(selected), "T03 selected {selected}: the selected tab is out of sight: {}", st.describe());
    }
}

/// T04 (R1, R6, pairwise): the nine rows of the orthogonal array L9 over the count of tabs (2, 12, 30), the window's width (1400, 900, 720), the
/// selected tab (first, middle, last) and the input (mouse, touch): the selected tab shows whole; when the tabs fit as icons, all show, one
/// width; when they do not, the others are icons.
fn t04_selected_tab_shows() {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
        }
    }
    let _reset = Reset;
    const L9: [(usize, f32, usize, bool); 9] = [
        (2, 1400., 0, false), (2, 900., 1, true), (2, 720., 2, false),
        (12, 1400., 1, false), (12, 900., 2, false), (12, 720., 0, true),
        (30, 1400., 2, true), (30, 900., 0, false), (30, 720., 1, false),
    ];
    for (count, width, place, touch) in L9 {
        let selected = [0, count / 2, count - 1][place];
        crate::shell::settings::set(touch_mode::SETTING_KEY, if touch { Setting::Touch.value() } else { Setting::Auto.value() });
        let mut s = window_of(count, width, selected);
        let st = strip(&mut s);
        let at = format!("T04 {count} tabs at {width}, selected {selected}, touch {touch}");
        st.check_shrunk(&at);
        drop(s);
    }
}

/// T05 (R4, R5): in a strip of icons, a tab other than the selected one shows neither its name nor its close button; the selected one shows its
/// close button. In a wide strip every tab shows its name and its close button. Needs the name and the close button of each tab observed by the
/// scenarios (`doc-tab-name-<i>`, `doc-tab-close-<i>`, as `doc-tab-<i>` is).
fn t05_what_a_narrow_tab_shows() {
    let _probe = buttons::Probe::new();
    let mut s = window_of(30, 720., 3);
    s.settle();
    for i in [0, 1, 29] {
        assert!(buttons::bounds(&format!("doc-tab-close-{i}")).is_none_or(|b| w(&b) < 1.0), "T05: the close button of tab {i} shows in a strip of icons");
        assert!(buttons::bounds(&format!("doc-tab-name-{i}")).is_none_or(|b| w(&b) < 1.0), "T05: the name of tab {i} shows in a strip of icons");
    }
    assert!(buttons::bounds("doc-tab-close-3").is_some_and(|b| w(&b) >= 17.0), "T05: the selected tab's close button is not there");
    drop(s);
    let mut s = window_of(4, 1400., 0);
    s.settle();
    for i in 0..4 {
        assert!(buttons::bounds(&format!("doc-tab-close-{i}")).is_some_and(|b| w(&b) >= 17.0), "T05: tab {i}'s close button in a wide strip");
        assert!(buttons::bounds(&format!("doc-tab-name-{i}")).is_some_and(|b| w(&b) > 20.0), "T05: tab {i}'s name in a wide strip");
    }
}

/// T06 (R7): made narrow and wide again, the tabs are as they were before (the widths of 1400 px come back; nothing is left scrolled).
fn t06_widened_again() {
    let mut s = window_of(12, 1400., 5);
    let first = strip(&mut s).tabs.iter().map(w).collect::<Vec<_>>();
    s.size(720., 700.);
    strip(&mut s);
    s.size(1400., 700.);
    let st = strip(&mut s);
    let again = st.tabs.iter().map(w).collect::<Vec<_>>();
    for (a, b) in first.iter().zip(&again) {
        assert!((a - b).abs() <= 1.0, "T06: {first:?} -> {again:?}");
    }
    assert!(st.all_show(), "T06: {}", st.describe());
}

/// T07 (R8): the same shrink in touch mode (a taller title row) and with the interface in Hebrew (right to left): twelve tabs at 720 px,
/// `check_shrunk`.
fn t07_touch_and_rtl() {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
        }
    }
    let _reset = Reset;
    for case in ["touch", "hebrew"] {
        let mut s = window_of(12, 720., 0);
        if case == "touch" {
            crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Touch.value());
        } else {
            s.update(|_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(Language::Hebrew), cx));
        }
        let st = strip(&mut s);
        if case == "hebrew" {
            s.update(|_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(Language::Japanese), cx));
        }
        st.check_shrunk(&format!("T07 {case}"));
        drop(s);
    }
}

/// T08 (R9, no change of K0257): twelve tabs at 720 px: tab 0 dragged past half of tab 1 takes its place (the drag's widths are the painted ones).
fn t08_drag_in_a_narrow_strip() {
    let mut s = window_of(12, 720., 0);
    let st = strip(&mut s);
    let (b0, b1) = (st.tabs[0], st.tabs[1]);
    let ids = s.with(|e, _| (e.tab(0).unwrap().document_id, e.tab(1).unwrap().document_id));
    let c0 = point(b0.origin.x + px(w(&b0) * 0.5), b0.origin.y + px(f32::from(b0.size.height) * 0.5));
    let to = point(b1.origin.x + px(w(&b1) * 0.75), c0.y);
    s.update(|e, win, cx| {
        e.begin_tab_drag_at(0, c0, win);
        e.update_tab_drag_at(to, win.bounds().origin + to, win, cx);
        e.finish_tab_drag_now(win, cx);
    });
    s.settle();
    let after = s.with(|e, _| (e.tab(0).unwrap().document_id, e.tab(1).unwrap().document_id));
    assert_eq!(after, (ids.1, ids.0), "T08: the tabs did not change places ({})", st.describe());
}

/// T09 (R7): thirty tabs at 1400 px are icons (they do not fit at 32 px each in 892 px); twenty closed, the ten left grow and all show.
fn t09_close_gives_room() {
    let mut s = window_of(30, 1400., 0);
    let before = strip(&mut s).others().iter().copied().fold(0f32, f32::max);
    s.update(|e, win, cx| {
        for _ in 0..20 {
            let last = e.tab_count() - 1;
            e.close_tab(last, win, cx);
        }
    });
    let st = strip(&mut s);
    let after = st.others().iter().copied().fold(0f32, f32::max);
    assert!(st.all_show() && after > before + 10.0, "T09: ten tabs after twenty closed: {} (before {before})", st.describe());
}

/// T12 (no change of K0269): under 720 px the tab strip is not drawn (the file name and its menu stand for it), with twelve tabs too.
fn t12_below_720_no_tab_strip() {
    let _probe = buttons::Probe::new();
    let mut s = window_of(12, 700., 0);
    s.settle();
    assert!(buttons::bounds("doc-tab-1").is_none_or(|b| w(&b) < 1.0), "T12: a tab is drawn under 720 px");
}

/// T10 (R9, K0257 T12's steps with thirty tabs): an icon tab of a window of thirty tabs, dragged out of the strip and onto the tab bar of a
/// second window, is offered to it (Escape cancels and leaves both as they were), and when dropped there moves to it.
fn t10_icon_tab_to_another_window() {
    use gpui_kit::component::Root;
    use crate::shell::chrome::{TabDragDestination, TabDragFinish};
    use crate::shell::editor::BaseEditor;
    let mut s = window_of(30, 900., 0);
    s.update(|_, w, _| w.move_to(point(px(20.), px(40.))));
    s.settle();
    let st = strip(&mut s);
    assert!(w(&st.tabs[2]) <= ICON_TAB + 4.0 && st.shows(2), "T10: tab 2 is not an icon in sight: {}", st.describe());
    let win_a = s.with(|e, _| e.entity_id);
    let moved = s.with(|e, _| e.tab(2).unwrap().document_id);
    s.with_app(|cx| {
        crate::shell::app::open_window_with(cx, |e, w, cx| {
            e.new_file(Kind::Presentation, w, cx);
            w.move_to(point(px(960.), px(40.)));
        });
    });
    refresh(&mut s);
    let (win_b, editor_b) = s
        .with_app(|cx| {
            cx.windows().into_iter().find_map(|h| {
                let editor = h.downcast::<Root>()?.update(cx, |root, _, _| root.view().clone().downcast::<BaseEditor>().ok()).ok().flatten()?;
                (editor.entity_id() != win_a).then_some((h, editor))
            })
        })
        .expect("T10: the second window");
    let target = s.with_app(|cx| {
        win_b
            .update(cx, |_, ow, cx| {
                let b0 = editor_b.read(cx).tab_bounds_snapshot()[0];
                ow.bounds().origin + point(b0.origin.x + px(w(&b0) * 0.8), b0.origin.y + px(12.))
            })
            .unwrap()
    });
    let b2 = st.tabs[2];
    let c2 = point(b2.origin.x + px(w(&b2) * 0.5), b2.origin.y + px(f32::from(b2.size.height) * 0.5));
    s.update(|e, win, cx| {
        e.begin_tab_drag_at(2, c2, win);
        let out = point(c2.x, px(120.));
        e.update_tab_drag_at(out, win.bounds().origin + out, win, cx);
        let local = target - win.bounds().origin;
        e.update_tab_drag_at(local, target, win, cx);
        assert!(matches!(e.tab_drag_destination(), Some(TabDragDestination::OtherWindow { .. })), "T10: the other window is not offered");
    });
    s.key("escape");
    s.settle();
    assert_eq!(s.with(|e, _| e.tab_count()), 30, "T10: Escape left the window of thirty tabs changed");
    assert_eq!(s.with_app(|cx| editor_b.read(cx).tab_count()), 1, "T10: Escape left the other window changed");
    let st = strip(&mut s);
    let b2 = st.tabs[2];
    let c2 = point(b2.origin.x + px(w(&b2) * 0.5), b2.origin.y + px(f32::from(b2.size.height) * 0.5));
    let fin = s.update(|e, win, cx| {
        e.begin_tab_drag_at(2, c2, win);
        let out = point(c2.x, px(120.));
        e.update_tab_drag_at(out, win.bounds().origin + out, win, cx);
        let local = target - win.bounds().origin;
        e.update_tab_drag_at(local, target, win, cx);
        e.finish_tab_drag_now(win, cx)
    });
    refresh(&mut s);
    assert_eq!(fin, TabDragFinish::Transferred, "T10: the icon tab did not move to the other window");
    assert_eq!(s.with(|e, _| e.tab_count()), 29);
    assert!(s.with_app(|cx| editor_b.read(cx).tab_index_by_document_id(moved).is_some()), "T10: the moved tab is not in the other window");
}

fn refresh(s: &mut Scenario) {
    for w in s.with_app(|cx| cx.windows()) {
        s.update_window(w, |w, _| w.refresh());
    }
    s.settle();
}

/// T11 (R5): a tab shown as its icon marks that it is unsaved with a dot on the icon (Chrome marks the tab), and a saved one has no dot; the
/// selected tab at its least (its close button alone) has the dot on its close button. In a wide strip the mark is the ● after the name, as before.
fn t11_unsaved_icon_tab() {
    let _probe = buttons::Probe::new();
    // Tab 1 is a workbook (`KINDS`): an edit makes it unsaved.
    let mut s = window_of(30, 720., 1);
    s.click_cell("A1");
    s.type_text("K0289");
    s.key("enter");
    assert!(s.with(|e, _| e.is_dirty()), "T11: the workbook is not unsaved");
    s.update(|e, win, cx| e.select_tab(3, win, cx));
    s.settle();
    let st = strip(&mut s);
    assert!(w(&st.tabs[1]) <= ICON_TAB + 4.0, "T11: tab 1 is not an icon: {}", st.describe());
    assert!(buttons::bounds("doc-tab-dirty-dot-1").is_some_and(|b| w(&b) >= 5.0), "T11: the unsaved icon tab has no dot");
    assert!(buttons::bounds("doc-tab-dirty-dot-2").is_none(), "T11: a saved icon tab has a dot");
    // The selected tab at its least (its close button alone) keeps the dot too.
    s.update(|e, win, cx| e.select_tab(1, win, cx));
    let st = strip(&mut s);
    assert!(w(&st.tabs[1]) <= CLOSE_TAB + 0.5, "T11: the selected tab 1 is not at its least: {}", st.describe());
    assert!(buttons::bounds("doc-tab-dirty-dot-1").is_some_and(|b| w(&b) >= 5.0), "T11: the unsaved selected tab at its least has no dot");
}

/// T13 (the formats): a PDF tab (opened from a file) among eleven new tabs of the four kinds shrinks as they do (T02's steps).
fn t13_pdf_tab_shrinks() {
    let mut s = window_of(11, 1400., 0);
    let pdf = std::path::PathBuf::from("test/editing/docx-smartart-word-inline.pdf");
    s.update(move |e, win, cx| {
        e.open_path_in_new_tab(pdf, None, win, cx);
    });
    for _ in 0..80 {
        s.wait(25);
        s.settle();
        if s.with(|e, _| e.has_document && !e.loading) {
            break;
        }
    }
    assert_eq!(s.with(|e, _| (e.tab_count(), e.kind())), (12, Kind::Pdf), "T13: the PDF tab");
    shrink_from_1400_to_720(&mut s, "T13");
}
