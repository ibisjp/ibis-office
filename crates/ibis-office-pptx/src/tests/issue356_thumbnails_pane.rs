// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #356: the slide list (the thumbnails) has a button of its own in the title row, left of the notes pane's, that hides and shows it;
//! widening the list by its divider never makes it go (the divider stops where the rule of K0083 still keeps it); a list the user hid stays hidden,
//! and one the user showed in a window too narrow for it stays until the window is wide enough. Test design:
//! `tasks/doc/test-design/issue-356-thumbnails-toggle.md` (T1 to T32).
use gpui_kit::*;
use crate::ext::*;
use crate::shell::chrome::MenuEntry;
use crate::shell::format::FormatEditor as _;
use crate::shell::narrow_layout::{slide_list_fits, slide_list_widest};
use crate::shell::scenario::{button_probe as buttons, find_item, Scenario};

const FILE: &str = "test/benchmark/earnings-presentation.pptx";
const DIVIDER: f32 = crate::notes::PANE_DIVIDER_WIDTH;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("pptx::issue356_the_thumbnails_button_is_left_of_the_notes_button", button_left_of_notes),
        ("pptx::issue356_the_button_is_pressed_while_the_list_is_shown", pressed_while_shown),
        ("pptx::issue356_the_pressed_look_follows_what_is_on_screen", pressed_look_follows),
        ("pptx::issue356_the_tooltip_says_what_a_click_does", tooltip_says_what_a_click_does),
        ("pptx::issue356_the_tooltips_are_in_every_language", tooltips_in_every_language),
        ("pptx::issue356_the_button_hides_and_shows_the_list", hides_and_shows),
        ("pptx::issue356_the_button_brings_back_a_list_the_narrow_window_took", brings_back_in_narrow_window),
        ("pptx::issue356_widening_the_list_by_its_divider_never_hides_it", widening_never_hides),
        ("pptx::issue356_the_reporters_drag_keeps_the_list", reporters_drag),
        ("pptx::issue356_a_finger_widening_the_list_keeps_it", finger_widening),
        ("pptx::issue356_narrowing_the_list_by_its_divider", narrowing_stops),
        ("pptx::issue356_esc_during_the_drag_keeps_the_width_and_the_list", esc_during_drag),
        ("pptx::issue356_a_list_the_user_hid_stays_hidden_when_the_window_widens", hidden_stays_hidden),
        ("pptx::issue356_a_list_the_user_showed_in_a_narrow_window", shown_in_narrow_window),
        ("pptx::issue356_the_view_and_window_menus_toggle_the_list", view_and_window_menus),
        ("pptx::issue356_the_context_menus_have_the_command", context_menus),
        ("pptx::issue356_every_entrance_shows_the_same_state", every_entrance_same_state),
        ("pptx::issue356_the_quick_access_toolbar_can_have_it", quick_access),
        ("pptx::issue356_the_button_is_made_by_the_shared_title_buttons", made_by_shared_title_buttons),
        ("pptx::issue356_showing_the_list_is_not_an_edit", not_an_edit),
        ("pptx::issue356_hiding_the_focused_list_gives_the_keys_back", hiding_focused_list),
        ("pptx::issue356_the_button_hides_the_outline_tab_too", outline_tab),
        ("pptx::issue356_views_without_the_list", views_without_the_list),
        ("pptx::issue356_the_hidden_list_is_saved_in_view_props", saved_in_view_props),
        ("pptx::issue356_light_and_dark_screenshots", light_and_dark),
        ("pptx::issue356_the_button_stays_where_the_list_goes", button_stays_where_the_list_goes),
        ("pptx::issue356_the_left_pane_buttons_are_alike", left_pane_buttons_alike),
    ]
}

fn open(width: f32) -> Scenario {
    let mut s = Scenario::open(FILE);
    s.size(width, 900.);
    s.settle();
    s
}

fn shown(s: &mut Scenario) -> bool {
    s.with(|e, _| e.slide_list_shown())
}

fn width(s: &mut Scenario) -> f32 {
    s.with(|e, _| e.pane_width_now())
}

/// The slide area's left edge in the window.
fn slide_left(s: &mut Scenario) -> f32 {
    s.with(|e, _| f32::from(e.workspace_bounds.expect("the workspace is laid out").left()))
}

/// The title row's button of the list: (on, enabled, icon, tooltip).
fn button(s: &mut Scenario) -> (bool, bool, &'static str, &'static str) {
    s.with(|e, _| {
        let b = crate::Presentation::title_buttons(e).into_iter().find(|b| b.id == "thumbnails-pane").expect("the format has the button");
        (b.on, b.enabled, b.icon, b.tooltip)
    })
}

fn press(s: &mut Scenario) {
    buttons::click(s, "thumbnails-pane");
    buttons::clear();
    s.settle();
}

/// Drag the list's divider by `dx` with the mouse in `steps`, and let go.
fn drag_divider(s: &mut Scenario, dx: f32, steps: u32) {
    let workspace = s.with(|e, _| e.workspace_bounds).expect("the workspace is laid out");
    let from = point(workspace.origin.x - px(DIVIDER / 2.), workspace.origin.y + workspace.size.height / 2.);
    let mut events = vec![
        PlatformInput::MouseMove(MouseMoveEvent { position: from, ..Default::default() }),
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: from, click_count: 1, ..Default::default() }),
    ];
    for i in 1..=steps {
        let at = point(from.x + px(dx * i as f32 / steps as f32), from.y);
        events.push(PlatformInput::MouseMove(MouseMoveEvent { position: at, pressed_button: Some(MouseButton::Left), ..Default::default() }));
    }
    s.dispatch(events);
    s.settle();
    let to = point(from.x + px(dx), from.y);
    s.dispatch(vec![PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: to, click_count: 1, ..Default::default() })]);
    s.settle();
}

fn open_right_pane(s: &mut Scenario) {
    s.update(|e, _, cx| {
        e.sidebar_open = true;
        cx.notify();
    });
    s.settle();
}

fn button_left_of_notes() {
    let _probe = buttons::Probe::new();
    let _s = open(1400.);
    let list = buttons::bounds("thumbnails-pane").expect("T1: the button is drawn");
    let notes = buttons::bounds("notes-pane").expect("the notes pane's button is drawn");
    assert!(list.bottom() <= px(40.), "T1: in the title row: {list:?}");
    assert!(list.right() <= notes.left(), "T1: left of the notes button: {list:?} {notes:?}");
    // Next to it: no other recorded button between them.
    let between: Vec<String> = buttons::all()
        .into_iter()
        .filter(|id| id != "thumbnails-pane" && id != "notes-pane")
        .filter(|id| buttons::bounds(id).is_some_and(|b| b.bottom() <= px(40.) && b.left() >= list.right() && b.right() <= notes.left()))
        .collect();
    assert!(between.is_empty(), "T1: nothing between the two: {between:?}");
}

fn pressed_while_shown() {
    let _probe = buttons::Probe::new();
    let mut s = open(1400.);
    assert!(shown(&mut s));
    let (on, enabled, icon, _) = button(&mut s);
    assert!(on && enabled, "T2: pressed while shown");
    assert_eq!(icon, "dock_to_right", "T2: the icon of D2");
    press(&mut s);
    assert!(!shown(&mut s), "T2: the press hides the list");
    assert!(!button(&mut s).0, "T2: not pressed while hidden");
}

fn pressed_look_follows() {
    let mut s = open(600.);
    assert!(!shown(&mut s), "T3: 600 leaves the list out by the rule");
    assert!(!button(&mut s).0, "T3: the button is not pressed when the list is not on screen");
}

fn tooltip_says_what_a_click_does() {
    let _probe = buttons::Probe::new();
    let mut s = open(1400.);
    assert_eq!(button(&mut s).3, "_shell.hide-thumbnails-pane", "T4: shown: the tip says hide");
    press(&mut s);
    assert_eq!(button(&mut s).3, "_shell.show-thumbnails-pane", "T4: hidden: the tip says show");
    // The words of the tip are part of the button's element id (`title_button_face_text`), and they are the language's words.
    assert!(!crate::shell::i18n::text("_shell.show-thumbnails-pane").is_empty());
}

const LANGUAGES: [&str; 19] = ["ar", "de", "en", "es", "fr", "he", "hi", "id", "it", "ja", "ko", "nl", "pt", "ru", "th", "tr", "vi", "zh-Hans", "zh-Hant"];

fn tsv(lang: &str, file: &str) -> std::collections::HashMap<String, String> {
    let path = crate::shell::scenario::repo_root().join(format!("crates/ibis-office-base/i18n/{lang}/{file}"));
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn tooltips_in_every_language() {
    let ids = [("shell.tsv", "_shell.show-thumbnails-pane"), ("shell.tsv", "_shell.hide-thumbnails-pane"), ("shell.tsv", "_shell.show-navigation-pane"), ("shell.tsv", "_shell.hide-navigation-pane"), ("pptx.tsv", "pptx.thumbnails-pane")];
    let en: Vec<String> = ids.iter().map(|(f, id)| tsv("en", f).get(*id).cloned().unwrap_or_default()).collect();
    for lang in LANGUAGES {
        for ((file, id), en) in ids.iter().zip(&en) {
            let text = tsv(lang, file).get(*id).cloned().unwrap_or_else(|| panic!("T5: {lang}/{file} has no {id}"));
            assert!(!text.trim().is_empty(), "T5: {lang} {id} is empty");
            if lang != "en" {
                assert_ne!(&text, en, "T5: {lang} {id} is the English words");
            }
        }
    }
}

fn hides_and_shows() {
    let _probe = buttons::Probe::new();
    for new in [false, true] {
        let mut s = if new {
            let mut s = Scenario::new_document(ibis_formats::Kind::Presentation);
            s.size(1400., 900.);
            s.settle();
            s
        } else {
            open(1400.)
        };
        let (w, left) = (width(&mut s), slide_left(&mut s));
        assert!(shown(&mut s) && left >= w, "the list is left of the slide ({left} {w})");
        press(&mut s);
        assert!(!shown(&mut s), "T6: hidden");
        assert!(slide_left(&mut s) < w / 2., "T6: the slide's area moves to the window's left");
        press(&mut s);
        assert!(shown(&mut s), "T6: shown again");
        assert_eq!(width(&mut s), w, "T6: with the same width");
        assert_eq!(slide_left(&mut s), left);
    }
}

fn brings_back_in_narrow_window() {
    let _probe = buttons::Probe::new();
    for window in [600., 380.] {
        let mut s = open(window);
        assert!(!shown(&mut s), "{window}: the rule leaves the list out");
        if buttons::bounds("thumbnails-pane").is_some() {
            press(&mut s);
        } else {
            // 380: the title row has no room for its buttons (T30); the View menu's line shows it.
            s.menu("pptx.thumbnails-pane");
            s.settle();
        }
        assert!(shown(&mut s), "T7: {window}: the button brings it back");
        let body = s.with(|e, _| e.body_width);
        let w = width(&mut s);
        assert_eq!(w, slide_list_widest(body, DIVIDER).clamp(120., 216.), "T7: {window}: as wide as the rule lets it be (D3)");
        assert!(w >= 120.);
        assert!(slide_left(&mut s) >= w, "T7: {window}: the list is drawn left of the slide");
    }
}

fn widening_never_hides() {
    for window in [1000., 1200., 1400., 1600.] {
        for right in [false, true] {
            for (dx, steps) in [(800f32, 1u32), (600., 30)] {
                let mut s = open(window);
                if right {
                    open_right_pane(&mut s);
                }
                assert!(shown(&mut s), "{window} {right}: shown at first");
                let workspace = s.with(|e, _| e.workspace_bounds).unwrap();
                let from = point(workspace.origin.x - px(DIVIDER / 2.), workspace.origin.y + workspace.size.height / 2.);
                s.dispatch(vec![
                    PlatformInput::MouseMove(MouseMoveEvent { position: from, ..Default::default() }),
                    PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: from, click_count: 1, ..Default::default() }),
                ]);
                // Not past the slide's area (a move over the right pane or out of the window does not reach the divider).
                let dx = dx.min(f32::from(workspace.right() - from.x) - 8.);
                for i in 1..=steps {
                    let at = point(from.x + px(dx * i as f32 / steps as f32), from.y);
                    s.dispatch(vec![PlatformInput::MouseMove(MouseMoveEvent { position: at, pressed_button: Some(MouseButton::Left), ..Default::default() })]);
                    s.settle();
                    assert!(shown(&mut s), "T8: {window} right pane {right}: shown at each step ({i})");
                }
                s.dispatch(vec![PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: point(from.x + px(dx), from.y), click_count: 1, ..Default::default() })]);
                s.settle();
                let (body, w) = (s.with(|e, _| e.body_width), width(&mut s));
                let most = slide_list_widest(body, DIVIDER).clamp(120., 480.);
                assert_eq!(w, most, "T8: {window} right pane {right}: stops at D8's bound");
                assert!(slide_list_fits(body, w, DIVIDER) && shown(&mut s), "T8: {window} right {right}: still shown");
            }
        }
    }
}

fn reporters_drag() {
    let _probe = buttons::Probe::new();
    let mut s = open(1470.);
    open_right_pane(&mut s);
    drag_divider(&mut s, 1470. / 2., 20);
    assert!(shown(&mut s), "T9: the list stays");
    s.screenshot("issue356-reporters-drag");
    // The divider is there and takes the list back.
    let before = width(&mut s);
    drag_divider(&mut s, -100., 5);
    assert!(width(&mut s) < before, "T9: the divider is held again and narrows the list");
}

fn finger_widening() {
    let mut s = open(1400.);
    let workspace = s.with(|e, _| e.workspace_bounds).unwrap();
    let from = point(workspace.origin.x - px(DIVIDER / 2.), workspace.origin.y + workspace.size.height / 2.);
    s.finger_drag_at(from, 900., 0., 400);
    s.settle();
    assert!(shown(&mut s), "T10: a finger's drag to the right keeps the list");
}

fn narrowing_stops() {
    let mut s = open(1400.);
    drag_divider(&mut s, -400., 10);
    assert_eq!(width(&mut s), 120., "T11: stops at 120 (D7)");
    assert!(shown(&mut s) && button(&mut s).0);
}

fn esc_during_drag() {
    let mut s = open(1400.);
    let before = width(&mut s);
    s.update(|e, window, cx| e.list_focus.focus(window, cx));
    s.settle();
    let workspace = s.with(|e, _| e.workspace_bounds).unwrap();
    let from = point(workspace.origin.x - px(DIVIDER / 2.), workspace.origin.y + workspace.size.height / 2.);
    s.dispatch(vec![
        PlatformInput::MouseMove(MouseMoveEvent { position: from, ..Default::default() }),
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: from, click_count: 1, ..Default::default() }),
        PlatformInput::MouseMove(MouseMoveEvent { position: point(from.x + px(700.), from.y), pressed_button: Some(MouseButton::Left), ..Default::default() }),
    ]);
    s.key("escape");
    s.dispatch(vec![PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: from, click_count: 1, ..Default::default() })]);
    s.settle();
    assert_eq!(width(&mut s), before, "T12: the width before the drag");
    assert!(shown(&mut s), "T12: still shown");
}

fn hidden_stays_hidden() {
    let _probe = buttons::Probe::new();
    let mut s = open(1400.);
    press(&mut s);
    for w in [600., 1800., 1400.] {
        s.size(w, 900.);
        s.settle();
        assert!(!shown(&mut s), "T14: {w}: the list the user hid stays hidden");
    }
    press(&mut s);
    assert!(shown(&mut s), "T14: the button shows it");
}

fn shown_in_narrow_window() {
    let _probe = buttons::Probe::new();
    let mut s = open(600.);
    press(&mut s);
    assert!(shown(&mut s));
    s.size(620., 900.);
    s.settle();
    assert!(shown(&mut s), "T15: 620: still shown");
    s.size(1400., 900.);
    s.settle();
    assert!(shown(&mut s));
    s.size(600., 900.);
    s.settle();
    assert!(!shown(&mut s), "T15: back at 600 after the wide window: the rule again (D3)");
}

fn view_and_window_menus() {
    let mut s = open(1400.);
    assert_eq!(s.menu_state("pptx.thumbnails-pane"), Some((true, true)), "T16: enabled and checked");
    s.menu("pptx.thumbnails-pane");
    s.settle();
    assert!(!shown(&mut s), "T16: the menu hides it");
    assert_eq!(s.menu_state("pptx.thumbnails-pane"), Some((true, false)), "T16: unchecked");
    // The menu bar has it once, as Window ▸ Sidebars' row (a command that only opens a pane is in no other menu of the bar: `shell::sidebars_in_menu_for_every_screen`,
    // as the notes pane's `pptx.notes`).
    let in_bar = s.with(|e, _| {
        let bar = e.menu_bar_all();
        bar.statics.menus.iter().any(|(_, items)| find_item(items, "pptx.thumbnails-pane").is_some())
    });
    assert!(!in_bar, "T16: the bar's line is the sidebar row");
    // Window ▸ Sidebars ▸ the slide list's row.
    let row = s.with(|e, _| bar_item(e, "sidebar.thumbnails").map(|i| (i.enabled(), i.checked)));
    assert_eq!(row, Some((true, false)), "T16: the sidebar row is enabled and follows the list");
    let handler = s.with(|e, _| bar_item(e, "sidebar.thumbnails").and_then(|i| i.handler.clone())).unwrap();
    s.update(|e, w, cx| handler(e, w, cx));
    s.settle();
    assert!(shown(&mut s), "T16: the sidebar row shows it");
}

/// The menu bar's line `id` (Window ▸ Sidebars has the sidebars' rows).
fn bar_item(e: &crate::shell::editor::BaseEditor, id: &str) -> Option<crate::shell::chrome::MenuItem> {
    e.menu_bar_all().statics.menus.iter().find_map(|(_, items)| find_item(items, id).cloned())
}

fn item_of(entries: &[MenuEntry], id: &str) -> Option<(bool, bool)> {
    find_item(entries, id).map(|i| (i.enabled(), i.checked))
}

fn context_menus() {
    let mut s = open(1400.);
    for (name, entries) in [("slide", s.with(|e, _| e.shape_context_menu_entries())), ("thumbnails", s.with(|e, _| e.slide_context_menu_entries()))] {
        assert_eq!(item_of(&entries, "pptx.thumbnails-pane"), Some((true, true)), "T17: the {name} menu has the line, checked");
        let handler = find_item(&entries, "pptx.thumbnails-pane").and_then(|i| i.handler.clone()).unwrap();
        s.update(|e, w, cx| handler(e, w, cx));
        s.settle();
        assert!(!shown(&mut s), "T17: {name}: hidden");
        s.update(|e, _, cx| e.toggle_slide_list(cx));
        s.settle();
        assert!(shown(&mut s));
    }
}

/// What the entrances show: the button, the View menu's check, the sidebar row's check, the slide's right-click line.
fn entrances(s: &mut Scenario) -> [bool; 4] {
    let menu = s.menu_state("pptx.thumbnails-pane").unwrap().1;
    s.with(|e, _| {
        let b = crate::Presentation::title_buttons(e).into_iter().find(|b| b.id == "thumbnails-pane").unwrap().on;
        let row = bar_item(e, "sidebar.thumbnails").unwrap().checked;
        let context = find_item(&e.shape_context_menu_entries(), "pptx.thumbnails-pane").unwrap().checked;
        [b, menu, row, context]
    })
}

fn every_entrance_same_state() {
    let _probe = buttons::Probe::new();
    let mut s = open(1400.);
    for entrance in 0..5 {
        let before = shown(&mut s);
        match entrance {
            0 => press(&mut s),
            1 | 4 => s.menu("pptx.thumbnails-pane"), // 4: the command search runs the same menu entry
            2 => {
                let handler = s.with(|e, _| bar_item(e, "sidebar.thumbnails").and_then(|i| i.handler.clone())).unwrap();
                s.update(|e, w, cx| handler(e, w, cx));
            }
            _ => {
                let handler = s.with(|e, _| find_item(&e.shape_context_menu_entries(), "pptx.thumbnails-pane").and_then(|i| i.handler.clone())).unwrap();
                s.update(|e, w, cx| handler(e, w, cx));
            }
        }
        s.settle();
        let now = shown(&mut s);
        assert_ne!(now, before, "T18: entrance {entrance} toggles");
        assert_eq!(entrances(&mut s), [now; 4], "T18: after entrance {entrance} every entrance shows the same");
    }
}

fn quick_access() {
    let mut s = open(1400.);
    // The list is made of the menu bar's lines, where a pane's command is the Sidebars' row only: the slide list is offered as the notes pane is (both or neither).
    let candidates = s.with(|e, _| e.quick_access_candidates());
    let (list, notes) = (candidates.iter().any(|c| c == "pptx.thumbnails-pane"), candidates.iter().any(|c| c == "pptx.notes"));
    eprintln!("#356 T19: quick access list: the slide list {list}, the notes pane {notes}");
    assert_eq!(list, notes, "T19: the two panes are offered alike");
    assert!(s.with(|e, _| e.toolbar_command_is_a_button("pptx.thumbnails-pane")) == s.with(|e, _| e.toolbar_command_is_a_button("pptx.notes")), "T19: alike as buttons");
}

fn made_by_shared_title_buttons() {
    let def = crate::shell::sidebars::of(ibis_formats::Kind::Presentation).iter().find(|d| d.id == "sidebar.thumbnails").expect("the row");
    assert_eq!(def.cmd, Some("pptx.thumbnails-pane"), "T20");
    assert_eq!(def.toolbar, Some("thumbnails-pane"), "T20");
    let mut s = open(1400.);
    let ids: Vec<&str> = s.with(|e, _| crate::Presentation::title_buttons(e).iter().map(|b| b.id).collect());
    assert_eq!(ids, ["thumbnails-pane", "notes-pane"], "T20: both from the one TitleButton list");
}

fn not_an_edit() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::new_document(ibis_formats::Kind::Presentation);
    s.size(1400., 900.);
    s.settle();
    s.update(|e, _, cx| {
        let id = e.document.ids().new_shape_id();
        let frame = ibis_doc_model::EmuRect::new(500_000, 500_000, 800_000, 600_000);
        e.insert_shape(ibis_doc_model::Shape::new(id, frame, ibis_doc_model::ShapeKind::Auto(ibis_doc_model::AutoShape::new(ibis_doc_model::Geometry::Rect, ibis_doc_model::Fill::Solid(ibis_doc_model::Color::BLACK), None))), cx);
    });
    s.settle();
    let undo = s.with(|e, _| e.document.undo_len());
    let shapes = s.with(|e, _| e.slide().shapes.len());
    press(&mut s);
    assert_eq!(s.with(|e, _| e.document.undo_len()), undo, "T22: the press is not an undo step");
    s.key(if cfg!(target_os = "macos") { "cmd-z" } else { "ctrl-z" });
    s.settle();
    assert_eq!(s.with(|e, _| e.slide().shapes.len()), shapes - 1, "T22: undo takes the shape back");
    assert!(!shown(&mut s), "T22: the list stays hidden");
    s.key(if cfg!(target_os = "macos") { "cmd-shift-z" } else { "ctrl-y" });
    s.settle();
    assert_eq!(s.with(|e, _| e.slide().shapes.len()), shapes, "T22: redo");
    assert!(!shown(&mut s), "T22: still hidden");
}

fn hiding_focused_list() {
    let _probe = buttons::Probe::new();
    let mut s = open(1400.);
    s.update(|e, window, cx| e.list_focus.focus(window, cx));
    s.settle();
    press(&mut s);
    assert!(!s.update(|e, window, _| e.list_focus.is_focused(window)), "T23: the focus leaves the hidden list");
    let slide = s.with(|e, _| e.current_slide);
    s.key("pagedown");
    s.settle();
    assert_ne!(s.with(|e, _| e.current_slide), slide, "T23: PageDown moves to the next slide");
}

fn outline_tab() {
    let _probe = buttons::Probe::new();
    let mut s = open(1400.);
    s.update(|e, w, cx| e.toggle_outline_view(w, cx));
    s.settle();
    assert!(shown(&mut s) && button(&mut s).1, "T24: the outline's list, the button enabled");
    press(&mut s);
    assert!(!shown(&mut s), "T24: the outline goes");
    press(&mut s);
    assert!(shown(&mut s) && s.with(|e, _| e.is_outline_view()), "T24: back on the outline tab");
}

fn views_without_the_list() {
    let _probe = buttons::Probe::new();
    let mut s = open(1400.);
    s.update(|e, w, cx| e.toggle_grid_view(w, cx));
    s.settle();
    let (on, enabled, ..) = button(&mut s);
    assert!(!on && !enabled, "T25: grid view: grey");
    assert_eq!(s.menu_state("pptx.thumbnails-pane").map(|(e, _)| e), Some(false), "T25: grid: the menu line is grey");
    let before = s.with(|e, _| e.pptx().map(|p| p.list_hidden));
    s.update(|e, _, cx| e.toggle_slide_list(cx));
    assert_eq!(s.with(|e, _| e.pptx().map(|p| p.list_hidden)), before, "T25: nothing changes");
    s.update(|e, w, cx| e.toggle_grid_view(w, cx));
    s.settle();
    // The notes page view shows the list (the code draws it there): the button is enabled (reported as a difference from the design's D5).
    s.update(|e, w, cx| e.toggle_notes_page_view(w, cx));
    s.settle();
    assert!(button(&mut s).1, "T25: notes page view: enabled (it has the list)");
    s.update(|e, w, cx| e.toggle_notes_page_view(w, cx));
    s.settle();
    // The master view: the list can be hidden.
    s.menu("pptx.master-view");
    s.settle();
    assert!(s.with(|e, _| e.is_master_view()));
    assert!(button(&mut s).1 && shown(&mut s), "T25: master view: enabled, shown");
    press(&mut s);
    assert!(!shown(&mut s), "T25: master view: hidden by the button");
}

fn normal_view_of(path: &std::path::Path) -> String {
    let package = ibis_formats::ibis_ooxml::Package::open(std::fs::read(path).unwrap()).unwrap();
    let xml = String::from_utf8(package.read("ppt/viewProps.xml").unwrap()).unwrap();
    let (start, end) = (xml.find("<p:normalViewPr").unwrap(), xml.find("</p:normalViewPr>").unwrap());
    xml[start..end].to_string()
}

/// The file opened as 開く does (the format reads the file's view: `file_opened`), in a 1400-wide window.
fn open_as_a_user(path: &std::path::Path) -> Scenario {
    let mut s = Scenario::start_view();
    s.size(1400., 900.);
    let path = path.to_path_buf();
    s.update(|e, w, cx| e.open_path(path, None, w, cx));
    for _ in 0..200 {
        s.settle();
        if s.with(|e, _| e.has_document) {
            break;
        }
    }
    assert!(s.with(|e, _| e.has_document), "the file opens");
    s.settle();
    s
}

fn saved_in_view_props() {
    let _probe = buttons::Probe::new();
    // Untouched: the file's own normalViewPr.
    let mut s = open(1400.);
    let original = {
        let path = crate::shell::scenario::fixture(FILE);
        normal_view_of(&path)
    };
    let path = s.save_as("issue356-untouched.pptx");
    assert_eq!(normal_view_of(&path), original, "T26: not touched: the file's own");
    // Hidden.
    press(&mut s);
    let path = s.save_as("issue356-hidden.pptx");
    let normal = normal_view_of(&path);
    assert!(normal.contains("vertBarState=\"minimized\""), "T26: hidden is minimized: {normal}");
    drop(s);
    let mut again = open_as_a_user(&path);
    assert!(!shown(&mut again), "T26: opened again: hidden");
    // Widened.
    drop(again);
    let mut s = open(1400.);
    drag_divider(&mut s, 100., 5);
    let (w, body) = (width(&mut s), s.with(|e, _| e.body_width));
    let path = s.save_as("issue356-wide.pptx");
    let normal = normal_view_of(&path);
    let sz = (w / body * 100_000.).round() as u32;
    assert!(normal.contains(&format!("sz=\"{sz}\" autoAdjust=\"0\"")) && !normal.contains("vertBarState"), "T26: the width saved: {normal}");
    drop(s);
    let mut again = open_as_a_user(&path);
    assert!(shown(&mut again));
    assert!((width(&mut again) - w).abs() <= 1., "T26: opened again: the same width ({} {w})", width(&mut again));
}

fn light_and_dark() {
    let _probe = buttons::Probe::new();
    let mut s = open(1400.);
    let tint = |s: &mut Scenario| -> Vec<u8> {
        let b = buttons::bounds("thumbnails-pane").unwrap();
        let shot = s.screenshot("issue356-probe");
        let image = image::open(&shot).unwrap().to_rgba8();
        let scale = image.width() as f32 / 1400.;
        let (x0, y0) = ((f32::from(b.left()) * scale) as u32, (f32::from(b.top()) * scale) as u32);
        let (w, h) = ((f32::from(b.size.width) * scale) as u32, (f32::from(b.size.height) * scale) as u32);
        let mut dark = Vec::new();
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                let p = image.get_pixel(x.min(image.width() - 1), y.min(image.height() - 1));
                dark.push(p[0] / 2 + p[1] / 2);
            }
        }
        dark
    };
    for (theme, dark) in [("light", false), ("dark", true)] {
        s.update(|_, _, cx| crate::shell::palette::force(dark, cx));
        s.settle();
        if !shown(&mut s) {
            press(&mut s);
        }
        let on = tint(&mut s);
        s.screenshot(&format!("issue356-{theme}-on"));
        press(&mut s);
        let off = tint(&mut s);
        s.screenshot(&format!("issue356-{theme}-off"));
        assert_ne!(on, off, "T29: {theme}: pressed and not pressed look different");
    }
    s.update(|_, _, cx| crate::shell::palette::force(false, cx));
}

fn button_stays_where_the_list_goes() {
    let _probe = buttons::Probe::new();
    let mut s = open(1600.);
    let mut list_went = None;
    let mut button_went = None;
    let mut notes_went = None;
    for w in (300..=1600).rev().step_by(8) {
        s.size(w as f32, 900.);
        s.settle();
        buttons::clear();
        s.settle();
        if list_went.is_none() && !shown(&mut s) {
            list_went = Some(w);
            assert!(buttons::bounds("thumbnails-pane").is_some(), "T30: {w}: the button is drawn where the list goes");
        }
        if button_went.is_none() && buttons::bounds("thumbnails-pane").is_none() {
            button_went = Some(w);
        }
        if notes_went.is_none() && buttons::bounds("notes-pane").is_none() {
            notes_went = Some(w);
        }
    }
    eprintln!("#356 T30: list goes {list_went:?}, its button {button_went:?}, the notes button {notes_went:?}");
    if let (Some(b), Some(n)) = (button_went, notes_went) {
        assert!(b <= n, "T30: the list's button does not go before the notes button ({b} {n})");
    }
}

fn left_pane_buttons_alike() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1400., 900.);
    s.settle();
    let tip = |s: &mut Scenario| s.with(|e, _| crate::shell::format::with_format!(e, title_buttons(e)).into_iter().find(|b| b.id == "outline").map(|b| (b.on, b.tooltip)));
    let (on, t) = tip(&mut s).expect("T32: the document has the navigation button");
    assert_eq!(t, if on { "_shell.hide-navigation-pane" } else { "_shell.show-navigation-pane" }, "T32");
    s.update(|e, _, cx| {
        e.outline_open = !e.outline_open;
        cx.notify();
    });
    s.settle();
    let (on2, t2) = tip(&mut s).unwrap();
    assert_ne!(on, on2);
    assert_ne!(t, t2, "T32: the tip follows the state");
    drop(s);
    let mut w = Scenario::open("test/editing/xlsx-compatibility-v1.xlsx");
    w.settle();
    assert!(w.with(|e, _| crate::shell::format::with_format!(e, title_buttons(e)).is_empty()), "T32: the workbook has no left-pane button");
}
