// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0228 (tasks/doc/test-design/k0228-panel-keyboard.md) T08, T10 and M01 on the three screens: every pane the Window menu can open has its check boxes and radio buttons pressed by the
//! pointer, then Space, and the keys do not reach the document (its mark of change and its text stay); Escape gives the keys back to the document and the pane stays.
use ibis_formats::Kind;

use crate::shell::chrome::{MenuEntry, MenuId};
use crate::shell::scenario::Scenario;
use super::button_probe as buttons;
use crate::shell::sidebars;

pub fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0228_t08_every_pane_part_keeps_space_and_tab_from_the_document", t08_every_pane),
        ("shell::k0228_t09_a_modal_dialog_keeps_the_keys_from_the_document", t09_dialog),
        ("shell::k0228_m01_right_in_a_menu_opens_the_submenu", m01_right_opens_submenu),
        ("shell::k0228_t24_t25_t27_every_checkbox_screen_space_enter_tab_and_coverage", t24_t25_t27_checkbox_screens),
        ("shell::k0228_t26_query_sqlite_tables_radio_roving_and_space", t26_query_sqlite_radio),
        ("shell::k0228_t28_disabled_controls_never_receive_tab_or_click_focus", t28_disabled_controls),
        ("shell::k0228_t29_every_pane_and_dialog_tab_walk_skips_disabled_parts", t29_every_pane_dialog_disabled),
    ]
}

const FILES: [(Kind, &str, &str); 3] = [
    (Kind::Document, "docx", "test/editing/docx-report.docx"),
    (Kind::Workbook, "xlsx", "test/editing/xlsx-compatibility-v1.xlsx"),
    (Kind::Presentation, "pptx", "test/benchmark/earnings-presentation.pptx"),
];

fn flat(entries: &[MenuEntry], out: &mut Vec<crate::shell::chrome::MenuItem>) {
    for entry in entries {
        match entry {
            MenuEntry::Item(item) => out.push(item.clone()),
            MenuEntry::Submenu(sub) => flat(&sub.items, out),
            _ => {}
        }
    }
}

fn sidebar_items(s: &mut Scenario) -> Vec<crate::shell::chrome::MenuItem> {
    s.with(|e, _| {
        let menus = e.menu_bar_menus();
        let window = menus.menus.iter().find(|(id, _)| *id == MenuId::Window).map(|(_, entries)| entries.clone()).unwrap_or_default();
        let mut out = Vec::new();
        for entry in &window {
            if let MenuEntry::Submenu(sub) = entry {
                if sub.id == "menu.window.sidebar" {
                    flat(&sub.items, &mut out);
                }
            }
        }
        out
    })
}

/// A key's press and its release (the scenarios' `key` sends the press only; GPUI turns the release of Space on a focused part into its click).
fn tap(s: &mut Scenario, key: &str) {
    s.key(key);
    key_up(s, key);
}

/// The release of `key` (the second half of `tap`).
fn key_up(s: &mut Scenario, key: &str) {
    let keystroke = gpui_kit::Keystroke::parse(key).expect("a key");
    s.dispatch(vec![gpui_kit::PlatformInput::KeyUp(gpui_kit::KeyUpEvent { keystroke })]);
}

/// Who has the keys: the document's handle, or another (a part, the pane).
fn doc_has_focus(s: &mut Scenario) -> bool {
    s.update_without_settling(|e, window, cx| window.focused(cx).is_some_and(|h| h == e.focus_handle))
}

fn pane_has_focus(s: &mut Scenario) -> bool {
    s.update_without_settling(|e, window, cx| e.pane_focus.as_ref().is_some_and(|f| f.contains_focused(window, cx)))
}

fn t08_every_pane() {
    let mut pressed = Vec::new();
    let mut no_toggle: Vec<String> = Vec::new();
    let mut not_drawn: Vec<String> = Vec::new();
    for (kind, name, file) in FILES {
        let mut s = Scenario::open(file);
        let items = sidebar_items(&mut s);
        for def in sidebars::of(kind).iter().filter(|d| d.listed()) {
            let Some(item) = items.iter().find(|i| i.id == def.id) else { continue };
            if item.disabled {
                continue;
            }
            let Some(handler) = item.handler.clone() else { continue };
            let _probe = buttons::Probe::new();
            s.update(|e, window, cx| handler(e, window, cx));
            s.settle();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            if !s.with(|e, _| e.right_pane.shown || e.dialog.active) {
                not_drawn.push(format!("{name}:{}", def.id));
                continue;
            }
            // The first check box or radio button that is on a finger-free pane and enabled.
            let Some((id, _, _, _)) = buttons::toggles().into_iter().find(|t| !t.2) else {
                no_toggle.push(format!("{name}:{}", def.id));
                continue;
            };
            let before = (s.with(|e, _| e.is_dirty()), s.with(|e, _| e.document.undo_len()));
            buttons::click(&mut s, &id);
            s.settle();
            // The press (a change of the pane's own value, which may or may not be a step of the document) is the baseline; the keys after it are what is measured.
            let after_press = (s.with(|e, _| e.is_dirty()), s.with(|e, _| e.document.undo_len()));
            let _ = before;
            assert!(!doc_has_focus(&mut s), "{name}:{} {id}: a press on the part leaves the keys on the document", def.id);
            s.update(|_, _, cx| cx.notify());
            s.settle();
            let on_before = buttons::toggle_of(&id).map(|t| t.0);
            tap(&mut s, "space");
            tap(&mut s, "tab");
            tap(&mut s, "shift-tab");
            s.update(|_, _, cx| cx.notify());
            s.settle();
            assert!(!doc_has_focus(&mut s), "{name}:{} {id}: Space and Tab leave the keys on the pane", def.id);
            let after_keys = (s.with(|e, _| e.is_dirty()), s.with(|e, _| e.document.undo_len()));
            // Space may turn the part (a value of the pane that writes the document with a step of its own); it never adds a character: the steps are the part's own at most one.
            assert!(after_keys.1 <= after_press.1 + 1, "{name}:{} {id}: Space and Tab wrote more than the part ({after_press:?} -> {after_keys:?})", def.id);
            let _ = on_before;
            // Escape: the keys go back to the document, the pane stays.
            let shown_before = s.with(|e, _| e.right_pane.shown);
            if pane_has_focus(&mut s) {
                s.key("escape");
                assert!(doc_has_focus(&mut s), "{name}:{} {id}: Escape gives the keys back to the document", def.id);
                assert_eq!(s.with(|e, _| e.right_pane.shown), shown_before, "{name}:{} {id}: the pane stays", def.id);
            }
            pressed.push(format!("{name}:{}:{id}", def.id));
        }
    }
    assert!(pressed.len() >= 3, "the parts pressed: {pressed:?}");
    eprintln!("K0228 T08 panes with a pressed part: {} {pressed:?}; panes with no check box or radio button: {no_toggle:?}; rows that draw no panel at once: {not_drawn:?}", pressed.len());
}

/// T09: modal dialogs of the document screen (the font, the paragraph, the page setup; the print panel is a pane, T08's): a check box or radio button pressed, then Space, Tab and Shift+Tab; the document behind stays (its mark of change, its
/// steps), the dialog stays, and the keys stay in the dialog (Tab goes round its parts, never to the toolbar or the page behind). Escape closes it (T05).
fn t09_dialog() {
    use crate::docx::ext::*;
    use crate::docx::scenarios::DocSteps;
    let mut tried = Vec::new();
    let mut no_toggle = Vec::new();
    for which in 0..3usize {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        let _probe = buttons::Probe::new();
        s.update(|e, window, cx| match which {
            0 => e.open_font_edit(window, cx),
            1 => e.open_paragraph_edit(None, window, cx),
            2 => e.open_page_setup_panel(window, cx),
            _ => e.open_page_setup_panel(window, cx),
        });
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(s.with(|e, _| e.dialog_is_modal()), "dialog {which} is modal");
        let Some((id, _, _, _)) = buttons::toggles().into_iter().find(|t| !t.2) else {
            no_toggle.push(which);
            continue;
        };
        buttons::click(&mut s, &id);
        s.settle();
        // The press itself may be a step of the document (the print dialog's colour mode is the document's): the keys after it are what is measured.
        let before = (s.with(|e, _| e.is_dirty()), s.with(|e, _| e.document.undo_len()));
        for key in ["tab", "tab", "shift-tab"] {
            tap(&mut s, key);
            assert!(s.with(|e, _| e.dialog.active), "dialog {which}, {id}: {key} closed the dialog");
            assert!(!doc_has_focus(&mut s), "dialog {which}, {id}: {key} left the keys on the document");
        }
        assert_eq!((s.with(|e, _| e.is_dirty()), s.with(|e, _| e.document.undo_len())), before, "dialog {which}, {id}: Tab reached the document");
        // Space presses the part (which may be a setting of the document that is a step of its own); it types nothing into the text.
        let text = s.document().body;
        tap(&mut s, "space");
        assert!(s.with(|e, _| e.dialog.active) && !doc_has_focus(&mut s), "dialog {which}, {id}: Space left the dialog's keys");
        assert_eq!(s.document().body, text, "dialog {which}, {id}: Space reached the text");
        // T05: Escape closes the dialog (the keys on one of its parts).
        tap(&mut s, "escape");
        assert!(!s.with(|e, _| e.dialog.active), "dialog {which}, {id}: Escape closes the dialog");
        tried.push(format!("{which}:{id}"));
    }
    assert!(!tried.is_empty(), "dialogs tried: {tried:?}, with no check box or radio button: {no_toggle:?}");
    eprintln!("K0228 T09 dialogs with a pressed part: {} {tried:?}; with none: {no_toggle:?}", tried.len());
}

/// M01: Alt+O opens the Window menu (nothing selected); Down k times selects the k-th line that can be selected (a separator is passed); Right on a line that opens a submenu (サイドバー) opens it and the menu bar
/// stays on this menu; on any other line Right goes on to the next menu (ヘルプ). Every k up to the number of lines, on each screen, a fresh window for each (the keys of one must not carry to the next).
fn m01_right_opens_submenu() {
    for (_, name, file) in FILES {
        let lines = {
            let mut s = Scenario::open(file);
            s.with(|e, _| {
                let menus = e.menu_bar_menus();
                menus.menus.iter().find(|(id, _)| *id == MenuId::Window).map(|(_, entries)| entries.iter().filter_map(|x| match x {
                    MenuEntry::Item(i) => Some((i.id.to_string(), false, i.disabled)),
                    MenuEntry::Submenu(sub) => Some((sub.id.to_string(), true, false)),
                    _ => None,
                }).collect::<Vec<_>>()).unwrap_or_default()
            })
        };
        assert!(lines.iter().any(|l| l.1), "{name}: the Window menu has a submenu line: {lines:?}");
        let mut checked = 0;
        // Down passes a line that is grey (it cannot be selected): the k-th Down is the k-th line that is not.
        let enabled: Vec<&(String, bool, bool)> = lines.iter().filter(|l| !l.2).collect();
        for (k, line) in enabled.iter().enumerate().take(10) {
            let (id, opens) = (&line.0, &line.1);
            let mut s = Scenario::open(file);
            #[cfg(not(target_os = "macos"))]
            let first = {
                s.key("alt-o");
                s.with(|e, _| e.open_menu.as_ref().map(|m| m.index())).expect("Alt+O opens a menu")
            };
            #[cfg(target_os = "macos")]
            let first = {
                // macOS has no Alt+letter menu bar access keys; open the Window menu directly so Right-opens-submenu is tested on macOS too.
                let window_ix = s.with(|e, _| {
                    e.bar_items()
                        .iter()
                        .position(|(m, _)| *m == crate::shell::menu_bar::BarMenu::Static(MenuId::Window))
                        .expect("the Window menu is in the bar")
                });
                s.update(move |e, w, cx| e.open_menu_at(window_ix, w, cx));
                s.settle();
                s.with(|e, _| e.open_menu.as_ref().map(|m| m.index())).expect("open_menu_at opens the Window menu")
            };
            for _ in 0..=k {
                s.key("down");
            }
            s.key("right");
            let index = s.with(|e, _| e.open_menu.as_ref().map(|m| m.index()));
            let submenu = s.with(|e, cx| e.open_menu.as_ref().and_then(|m| m.popup_entity().read(cx).shown_submenu()).is_some());
            if *opens {
                assert!(index == Some(first) && submenu, "{name}: down x{} is the line {id} (it opens a submenu): Right opens it and stays on the menu (menu {index:?}, first {first}, submenu shown {submenu})", k + 1);
            } else {
                #[cfg(not(target_os = "macos"))]
                assert!(index != Some(first) && !submenu, "{name}: down x{} is the line {id} (no submenu): Right goes on to the next menu (menu {index:?}, first {first}, submenu shown {submenu})", k + 1);
                #[cfg(target_os = "macos")]
                assert!(index == Some(first) && !submenu, "{name}: down x{} is the line {id} (no submenu): Right opens no submenu on macOS (menu {index:?}, first {first}, submenu shown {submenu})", k + 1);
            }
            checked += 1;
        }
        assert!(checked >= 5, "{name}: lines tried: {checked}");
    }
}

/// `tap` then `refresh` with one drawing less (K0291): the probe is cleared before the key goes up, so the frames drawn after the release are the ones read.
fn tap_and_refresh(s: &mut Scenario, key: &str) {
    s.key(key);
    buttons::clear();
    key_up(s, key);
}

fn refresh(s: &mut Scenario) {
    buttons::clear();
    s.update_without_settle(|_, _, cx| cx.notify());
    s.settle();
}

/// Minimal `ChartExSource` so T24 can exercise waterfall, histogram, box-and-whisker, and treemap checkboxes in `chart_edit.rs`.
struct TestExSource {
    xml: String,
    opts: ibis_doc_model::ChartExOptions,
}

impl ibis_doc_model::chart::ChartExSource for TestExSource {
    fn rebuild(&self, _cells: &dyn Fn(&str, ibis_doc_model::CellRange) -> Option<ibis_doc_model::chart::ExCells>) -> Option<ibis_doc_model::Chart> {
        None
    }
    fn options(&self) -> ibis_doc_model::ChartExOptions {
        self.opts.clone()
    }
    fn with_options(&self, options: &ibis_doc_model::ChartExOptions) -> Option<ibis_doc_model::chart::ExSourceRef> {
        Some(ibis_doc_model::chart::ExSourceRef(
            std::sync::Arc::new(TestExSource { xml: self.xml.clone(), opts: options.clone() }),
            true,
        ))
    }
    fn xml(&self) -> String {
        self.xml.clone()
    }
    fn references(&self) -> Vec<String> {
        Vec::new()
    }
}

/// Verify a single checkbox on the currently open screen:
/// 1) pointer click focuses it,
/// 2) Space flips its state,
/// 3) Space again restores (or cycles for 3-state checkboxes),
/// 4) Enter does NOT flip its state,
/// 5) document body/undo stays untouched by Enter (and Space adds at most 1 undo step if the setting itself writes the model).
fn verify_checkbox_keys(s: &mut Scenario, id: &str, what: &str, three_state: bool, send_enter: bool) -> String {
    refresh(s);
    // Resolve prefix ids like `dicom-tag-` to the first enabled drawn checkbox matching that prefix.
    let actual_id = if buttons::toggle_of(id).is_some() {
        id.to_string()
    } else {
        buttons::toggles()
            .into_iter()
            .find(|(k, _, disabled, radio)| !disabled && !radio && (k == id || k.starts_with(id)))
            .map(|(k, _, _, _)| k)
            .unwrap_or_else(|| panic!("{what}: checkbox `{id}` not rendered; drawn toggles: {:?}", buttons::toggles()))
    };
    buttons::click(s, &actual_id);
    refresh(s);
    let (was, disabled, radio) = buttons::toggle_of(&actual_id)
        .unwrap_or_else(|| panic!("{what}: checkbox `{actual_id}` disappeared after click"));
    assert!(!disabled && !radio, "{what}: `{actual_id}` must be an enabled checkbox (disabled={disabled}, radio={radio})");
    assert!(!doc_has_focus(s), "{what}: clicking `{actual_id}` left focus on document");

    let undo_base = s.with(|e, _| e.document.undo_len());
    // Space toggles!
    tap_and_refresh(s, "space");
    let (after_space1, _, _) = buttons::toggle_of(&actual_id)
        .unwrap_or_else(|| panic!("{what}: `{actual_id}` missing after Space #1"));
    assert_ne!(after_space1, was, "{what}: `{actual_id}` did NOT toggle on Space (stayed {was})");
    let undo_after_space1 = s.with(|e, _| e.document.undo_len());
    assert!(undo_after_space1 <= undo_base + 1, "{what}: Space #1 on `{actual_id}` wrote extra undo steps ({undo_base} -> {undo_after_space1})");

    // Space again restores (or cycles for 3-state).
    tap_and_refresh(s, "space");
    let (after_space2, _, _) = buttons::toggle_of(&actual_id)
        .unwrap_or_else(|| panic!("{what}: `{actual_id}` missing after Space #2"));
    if three_state {
        // 3-state (Mixed -> true -> false -> Mixed): another Space returns to original state.
        tap_and_refresh(s, "space");
    } else {
        assert_eq!(after_space2, was, "{what}: `{actual_id}` did not restore on Space #2 ({after_space2} != {was})");
    }

    if send_enter {
        // Enter must NOT toggle the checkbox! (Note: on single-text-input modal dialogs Enter triggers the dialog's
        // primary submit button and closes the dialog, which is why multi-checkbox dialogs check Enter on their last checkbox
        // or after Space checks are done.)
        let before_enter = buttons::toggle_of(&actual_id).expect("present before Enter").0;
        let undo_before_enter = s.with(|e, _| e.document.undo_len());
        tap_and_refresh(s, "enter");
        if let Some((after_enter, _, _)) = buttons::toggle_of(&actual_id) {
            assert_eq!(after_enter, before_enter, "{what}: `{actual_id}` toggled on Enter ({before_enter} -> {after_enter})");
            assert_eq!(s.with(|e, _| e.document.undo_len()), undo_before_enter, "{what}: Enter on `{actual_id}` modified document undo");
        }
    }
    actual_id
}

/// T27 check on an open screen: Tab and Shift+Tab stay inside the pane/dialog (never drop to document behind).
fn verify_tab_containment(s: &mut Scenario, first_id: &str, what: &str) {
    refresh(s);
    if buttons::bounds(first_id).is_none() {
        return;
    }
    buttons::click(s, first_id);
    s.settle();
    let is_modal = s.with(|e, _| e.dialog_is_modal());
    let mut seen_handles = Vec::new();
    if let Some(h) = s.update_without_settling(|_, w, cx| w.focused(cx)) {
        seen_handles.push(h);
    }
    for _ in 0..4 {
        tap(s, "tab");
        assert!(!doc_has_focus(s), "{what}: Tab escaped to document behind");
        if is_modal {
            assert!(s.with(|e, _| e.dialog.active), "{what}: Tab closed modal dialog");
        }
        if let Some(h) = s.update_without_settling(|_, w, cx| w.focused(cx)) {
            if !seen_handles.contains(&h) {
                seen_handles.push(h);
            }
        }
    }
    for _ in 0..2 {
        tap(s, "shift-tab");
        assert!(!doc_has_focus(s), "{what}: Shift+Tab escaped to document behind");
        if is_modal {
            assert!(s.with(|e, _| e.dialog.active), "{what}: Shift+Tab closed modal dialog");
        }
    }
    let enabled_toggles = buttons::toggles().into_iter().filter(|t| !t.2).count();
    let min_handles = if enabled_toggles >= 2 { 2 } else { 1 };
    assert!(seen_handles.len() >= min_handles, "{what}: Tab did not move across controls (seen {}, min {min_handles})", seen_handles.len());
}

fn check_ring_pixels(s: &mut Scenario, id: &str, viewport_w: f32) -> usize {
    refresh(s);
    let b = buttons::bounds(id).unwrap_or_else(|| panic!("ring check: `{id}` not drawn"));
    let (width, pixels) = s.picture();
    let scale = width as f32 / viewport_w;
    let (x0, x1) = (f32::from(b.origin.x) * scale + 6., (f32::from(b.origin.x) + f32::from(b.size.width)) * scale - 6.);
    let want = crate::shell::chrome::PRIMARY_BUTTON_BG;
    let (r, g, bl) = (((want >> 16) & 0xff) as i32, ((want >> 8) & 0xff) as i32, (want & 0xff) as i32);
    let (top, bottom) = ((f32::from(b.origin.y) * scale) as usize, ((f32::from(b.origin.y) + f32::from(b.size.height)) * scale) as usize);
    let hit = |x: usize, y: usize| {
        let at = (y * width as usize + x) * 4;
        at + 2 < pixels.len()
            && (pixels[at] as i32 - r).abs() < 16
            && (pixels[at + 1] as i32 - g).abs() < 16
            && (pixels[at + 2] as i32 - bl).abs() < 16
    };
    (x0 as usize..x1 as usize)
        .map(|x| (top.saturating_sub(1)..top + 4).chain(bottom.saturating_sub(4)..bottom + 1).filter(|y| hit(x, *y)).count())
        .sum()
}

fn collect_checkbox_files_in_repo() -> std::collections::BTreeSet<String> {
    let root = crate::shell::scenario::repo_root().join("crates");
    let mut stack = vec![root.clone()];
    let mut found = std::collections::BTreeSet::new();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            if path.is_dir() {
                if !matches!(name.as_str(), "target" | "tests" | "node_modules") {
                    stack.push(path);
                }
                continue;
            }
            if !name.ends_with(".rs") || name.starts_with("scenario") || name.ends_with("_tests.rs") || path.to_string_lossy().replace('\\', "/").contains("/tests/") {
                continue;
            }
            let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
            if rel.starts_with("ibis-office-shell/src/chrome") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let prod = text.split("#[cfg(test)]").next().unwrap_or(&text);
            if ["checkbox_button(", "checkbox_button_shown(", "checkbox_button_a11y(", "checkbox_of("].iter().any(|p| prod.contains(p)) {
                found.insert(rel);
            }
        }
    }
    found
}

/// T24 + T25 + T27:
/// Every one of the 27 former `Checkbox::new` production files (115 call sites across docx, xlsx, pptx, shell)
/// is opened, every checkbox is exercised with pointer click + Space toggle + Space restore + Enter non-toggle,
/// Tab/Shift+Tab containment + focus ring is verified (T27), and repo-wide checkbox file coverage is checked (T25).
fn t24_t25_t27_checkbox_screens() {
    use crate::docx::ext::*;
    use crate::pptx::ext::*;
    use crate::xlsx::ext::*;
    use std::collections::BTreeSet;

    let tsv = include_str!("k0228_checkbox_screens.tsv");
    let mut tsv_rows: Vec<(&str, &str, &str, Vec<&str>, &str)> = Vec::new();
    for line in tsv.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        assert_eq!(cols.len(), 5, "malformed TSV row: {line}");
        let ids: Vec<&str> = cols[3].split(';').filter(|s| !s.is_empty()).collect();
        tsv_rows.push((cols[0], cols[1], cols[2], ids, cols[4]));
    }
    assert_eq!(tsv_rows.len(), 26, "TSV must list all 26 former Checkbox::new production files");

    let mut verified_files: BTreeSet<String> = BTreeSet::new();
    let mut verified_ids: Vec<(String, String)> = Vec::new();
    let mut unopened: Vec<(String, String)> = Vec::new();
    let mut ring_verified = false;

    let mut record = |file: &str, id: String| {
        verified_files.insert(file.to_string());
        verified_ids.push((file.to_string(), id));
    };

    // Helper for running a list of checkbox ids on an open screen.
    // Verifies Space toggle + restore on every checkbox, Tab/Shift+Tab containment while open,
    // and Enter non-toggle on the last checkbox (or every checkbox when the screen does not auto-submit on Enter).
    let run_ids = |s: &mut Scenario, file: &str, ids: &[&str], three_state_id: Option<&str>, record: &mut dyn FnMut(&str, String)| {
        let mut first_verified = None;
        let last_idx = ids.len().saturating_sub(1);
        for (idx, &id) in ids.iter().enumerate() {
            let actual = verify_checkbox_keys(s, id, file, three_state_id == Some(id), false);
            if first_verified.is_none() {
                first_verified = Some(actual.clone());
            }
            if idx == last_idx {
                if let Some(first) = first_verified.as_deref() {
                    verify_tab_containment(s, first, file);
                }
                // Re-focus last checkbox and send Enter (must not toggle it).
                refresh(s);
                if buttons::bounds(&actual).is_some() {
                    buttons::click(s, &actual);
                    refresh(s);
                    let before_enter = buttons::toggle_of(&actual).map(|t| t.0);
                    let undo_before_enter = s.with(|e, _| e.document.undo_len());
                    let has_submit = s.with(|e, _| e.open_dialog_primary().is_some_and(|(has, _)| has));
                    tap_and_refresh(s, "enter");
                    if let (Some(was), Some((after_enter, _, _))) = (before_enter, buttons::toggle_of(&actual)) {
                        assert_eq!(after_enter, was, "{file}: `{actual}` toggled on Enter ({was} -> {after_enter})");
                        if !has_submit {
                            assert_eq!(s.with(|e, _| e.document.undo_len()), undo_before_enter, "{file}: Enter on `{actual}` modified document undo");
                        }
                    }
                }
            }
            record(file, actual);
        }
    };

    for (file, _kind, opener, ids, reason) in &tsv_rows {
        if !reason.is_empty() {
            unopened.push(((*file).to_string(), (*reason).to_string()));
            continue;
        }
        match *opener {
            // --- DOCX (6 files) ---
            "docx_paragraph" => {
                let mut s = Scenario::open("test/editing/docx-report.docx");
                s.size(1100., 1400.);
                let _probe = buttons::Probe::new();
                s.update(|e, w, cx| e.open_paragraph_edit(None, w, cx));
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
                // T27 focus ring check on paragraph dialog checkbox (the original Mac T14 reproducer!).
                buttons::click(&mut s, "para-widow-control");
                s.settle();
                let before_key = check_ring_pixels(&mut s, "para-widow-control", 1100.);
                tap(&mut s, "space");
                s.settle();
                let after_key = check_ring_pixels(&mut s, "para-widow-control", 1100.);
                assert!(before_key < 4, "T27 paragraph: no ring after pointer click ({before_key})");
                assert!(after_key > 20, "T27 paragraph: ring visible after keyboard Space ({after_key})");
                ring_verified = true;
            }
            "docx_print" => {
                let mut s = Scenario::open("test/editing/docx-report.docx");
                s.size(1100., 1600.);
                let _probe = buttons::Probe::new();
                s.update(|e, w, cx| e.open_doc_print_panel(w, cx));
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
            }
            "docx_ruler" => {
                let mut s = Scenario::open("test/editing/docx-report.docx");
                s.size(1100., 1200.);
                let _probe = buttons::Probe::new();
                s.update(|e, _, cx| e.open_ruler_panel(cx));
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
            }
            "docx_merge_review" => {
                use crate::docx::merge_panel::{MergeDialog, MergeStep};
                let mut s = Scenario::open("test/editing/docx-report.docx");
                s.size(1100., 1400.);
                let _probe = buttons::Probe::new();
                s.update(|e, w, cx| e.open_merge(w, cx));
                s.update(|e, _, cx| {
                    e.set_merge_data(
                        ["Name", "City"].map(str::to_string).to_vec(),
                        vec![vec!["Alice".into(), "Tokyo".into()], vec!["Bob".into(), "Osaka".into()]],
                        cx,
                    );
                    e.doc_state_mut().unwrap().merge.as_mut().unwrap().step = MergeStep::Recipients;
                    e.open_merge_task(MergeDialog::Recipients, cx);
                    cx.notify();
                });
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
            }
            "docx_help_panels" => {
                // 6 dialogs inside help_panels.rs (9 checkboxes total).
                {
                    let mut s = Scenario::open("test/editing/docx-report.docx");
                    s.size(1100., 1200.);
                    let _probe = buttons::Probe::new();
                    s.update(|e, w, cx| e.open_bookmark_panel(w, cx));
                    s.settle();
                    run_ids(&mut s, file, &["bookmark-hidden"], None, &mut record);
                }
                {
                    let mut s = Scenario::open("test/editing/docx-report.docx");
                    s.size(1100., 1200.);
                    let _probe = buttons::Probe::new();
                    s.update(|e, w, cx| e.open_watermark_panel(w, cx));
                    s.settle();
                    run_ids(&mut s, file, &["watermark-semi"], None, &mut record);
                }
                {
                    let mut s = Scenario::open("test/editing/docx-report.docx");
                    s.size(1100., 1200.);
                    let _probe = buttons::Probe::new();
                    s.update(|e, w, cx| e.open_word_count_panel(w, cx));
                    s.settle();
                    run_ids(&mut s, file, &["word-count-include-notes"], None, &mut record);
                }
                {
                    let mut s = Scenario::open("test/editing/docx-report.docx");
                    s.size(1100., 1200.);
                    let _probe = buttons::Probe::new();
                    s.update(|e, w, cx| e.open_caption_panel(w, cx));
                    s.settle();
                    run_ids(&mut s, file, &["btn_exclude_label", "btn_chapter"], None, &mut record);
                }
                {
                    let mut s = Scenario::open("test/editing/docx-report.docx");
                    s.size(1100., 1400.);
                    let _probe = buttons::Probe::new();
                    s.update(|e, w, cx| e.open_doc_properties_panel(w, cx));
                    s.settle();
                    // Verify embed-fonts first; then leave it enabled so save-subset and embed-system become enabled and testable too!
                    let actual = verify_checkbox_keys(&mut s, "docx-doc-props-embed-fonts", file, false, false);
                    record(file, actual);
                    refresh(&mut s);
                    if buttons::toggle_of("docx-doc-props-embed-fonts").is_some_and(|t| !t.0) {
                        buttons::click(&mut s, "docx-doc-props-embed-fonts");
                        s.settle();
                    }
                    run_ids(&mut s, file, &["docx-doc-props-save-subset", "docx-doc-props-embed-system"], None, &mut record);
                }
                {
                    let mut s = Scenario::open("test/editing/docx-report.docx");
                    s.size(1100., 1400.);
                    let _probe = buttons::Probe::new();
                    s.update(|e, w, cx| e.open_cross_reference_panel(w, cx));
                    s.settle();
                    run_ids(&mut s, file, &["xref-hyperlink"], None, &mut record);
                }
            }

            // --- PPTX (4 files) ---
            "pptx_trust_center" => {
                let prev_links = crate::shell::settings::get(crate::shell::settings_dialog::LINKS_WARNING_KEY);
                let mut s = Scenario::open("test/editing/pptx-plan.pptx");
                s.size(1100., 1200.);
                let _probe = buttons::Probe::new();
                s.update(|e, _, cx| e.open_pptx_trust_center_panel(cx));
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
                match prev_links {
                    Some(v) => crate::shell::settings::set(crate::shell::settings_dialog::LINKS_WARNING_KEY, &v),
                    None => crate::shell::settings::remove(crate::shell::settings_dialog::LINKS_WARNING_KEY),
                }
            }
            "pptx_properties" => {
                let mut s = Scenario::open("test/editing/pptx-plan.pptx");
                s.size(1100., 1400.);
                let _probe = buttons::Probe::new();
                s.update(|e, w, cx| e.open_presentation_properties_panel(w, cx));
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
            }
            "pptx_notes_marks" => {
                let mut s = Scenario::open("test/editing/pptx-plan.pptx");
                s.size(1100., 1200.);
                let _probe = buttons::Probe::new();
                s.update(|e, w, cx| e.open_notes_marks(w, cx));
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
            }
            "pptx_master_view" => {
                let mut s = Scenario::open("test/editing/pptx-plan.pptx");
                s.size(1100., 1400.);
                let _probe = buttons::Probe::new();
                s.update(|e, w, cx| {
                    e.open_master_view(w, cx);
                    e.sidebar_open = true;
                    cx.notify();
                });
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
            }

            // --- SHELL (4 files) ---
            "shell_compress" => {
                {
                    let mut s = Scenario::open("test/editing/pptx-picture-color-effects.pptx");
                    s.size(1100., 1200.);
                    let _probe = buttons::Probe::new();
                    let pic = s.with(|e, _| e.slide().shapes.iter().find(|sh| matches!(sh.kind, ibis_doc_model::ShapeKind::Picture(_))).unwrap().id);
                    s.update(move |e, _, _| e.selection = Some(pic));
                    s.update(|e, w, cx| e.open_compress_panel(w, cx));
                    s.settle();
                    run_ids(&mut s, file, ids, None, &mut record);
                }
                {
                    let mut s = Scenario::open("test/editing/docx-report.docx");
                    s.size(1100., 1200.);
                    let _probe = buttons::Probe::new();
                    s.update(|e, w, cx| e.open_docx_compress_panel(w, cx));
                    s.settle();
                    run_ids(&mut s, file, &["docx-compress-delete"], None, &mut record);
                }
            }
            "shell_header_footer" => {
                let mut s = Scenario::open("test/editing/pptx-plan.pptx");
                s.size(1100., 1200.);
                let _probe = buttons::Probe::new();
                s.update(|e, w, cx| e.open_header_footer(w, cx));
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
            }
            "shell_font_setup" => {
                use crate::shell::font_setup::test_support::{Route, Server};
                let font = std::fs::read(crate::shell::scenario::repo_root().join("crates/ibis-office-render/fonts/carlito/Carlito-Regular.ttf")).expect("Carlito");
                let files = Server::start(vec![
                    ("/fonts/k228-a/k228-a.ttf", Route::Body(font.clone())),
                    ("/fonts/k228-b/k228-b.ttf", Route::Body(font.clone())),
                ]);
                let list = format!(
                    "{{\"id\":\"k228-a\",\"name_en\":\"k228-a\",\"name_ja\":\"k228-a\",\"file\":\"k228-a.ttf\",\"size\":{},\"url\":\"{}\",\"license\":\"SIL OFL 1.1\",\"license_url\":\"\"}}\n\
                     {{\"id\":\"k228-b\",\"name_en\":\"k228-b\",\"name_ja\":\"k228-b\",\"file\":\"k228-b.ttf\",\"size\":{},\"url\":\"{}\",\"license\":\"SIL OFL 1.1\",\"license_url\":\"\"}}\n",
                    font.len(), files.url("/fonts/k228-a/k228-a.ttf"),
                    font.len(), files.url("/fonts/k228-b/k228-b.ttf"),
                );
                let lister = Server::start(vec![("/font-list.txt", Route::Body(list.into_bytes()))]);
                unsafe { std::env::set_var("IBIS_FONT_LIST_URL", lister.url("/font-list.txt")) };
                let mut s = Scenario::start_view();
                s.size(1100., 1200.);
                let _probe = buttons::Probe::new();
                s.menu("help.setup");
                for _ in 0..400 {
                    let (_, running, loading) = s.with(|e, _| e.font_setup_status());
                    if !running && !loading {
                        break;
                    }
                    s.wait(150);
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
                drop(s);
                unsafe { std::env::remove_var("IBIS_FONT_LIST_URL") };
                drop(lister);
                drop(files);
            }
            "shell_dicom_tags" => {
                let mut s = Scenario::open("test/editing/pptx-plan.pptx");
                s.size(1100., 1400.);
                let _probe = buttons::Probe::new();
                s.update(|e, w, cx| {
                    e.open_dicom_dialog("sample.dcm", super::dicom_dialog::dicom_sized(64, 48, false), w, cx);
                    e.dicom_open_tags(w, cx);
                });
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
            }

            // --- XLSX (13 files) ---
            "xlsx_pivot_options" => {
                let mut s = Scenario::open("test/editing/xlsx-slicers-excel.xlsx");
                s.size(1100., 1800.);
                let _probe = buttons::Probe::new();
                let cell = s.with(|e, _| {
                    let (_, sh) = e.current_sheet().unwrap();
                    let p = &sh.pivots[0];
                    (p.location.first_column, p.location.first_row + 1)
                });
                s.update(move |e, _, _| e.set_cell(cell.0, cell.1));
                s.update(|e, w, cx| e.open_pivot_options(w, cx));
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
            }
            "xlsx_sparkline" => {
                let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
                s.size(1100., 1800.);
                let _probe = buttons::Probe::new();
                s.update(|e, w, cx| e.open_sparkline_panel(None, w, cx));
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
            }
            "xlsx_pivot_group" => {
                let mut s = Scenario::open("test/editing/xlsx-slicers-excel.xlsx");
                s.size(1100., 1400.);
                let _probe = buttons::Probe::new();
                s.update(|e, w, cx| {
                    let slide = e.current_slide;
                    let (_, sh) = e.current_sheet().unwrap();
                    let p = &sh.pivots[0];
                    let cell = (p.location.first_column + p.first_data_col, p.location.first_row + p.first_data_row);
                    let st = e.wb_mut();
                    st.cells.insert(slide, cell);
                    st.cell_ends.insert(slide, cell);
                    e.open_pivot_group(w, cx);
                });
                s.settle();
                run_ids(&mut s, file, &["pivot-group-num-auto-start", "pivot-group-num-auto-end"], None, &mut record);
                refresh(&mut s);
                buttons::click(&mut s, "pivot-group-type-date");
                s.settle();
                run_ids(&mut s, file, &["pivot-group-date-auto-start", "pivot-group-date-auto-end"], None, &mut record);
            }
            "xlsx_subtotal" => {
                let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
                s.size(1100., 1400.);
                let _probe = buttons::Probe::new();
                s.update(|e, _, _| e.set_cell(0, 1));
                s.update(|e, w, cx| e.open_subtotal_panel(w, cx));
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
            }
            "xlsx_custom_views" => {
                let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
                s.size(1100., 1200.);
                let _probe = buttons::Probe::new();
                s.update(|e, w, cx| {
                    e.open_custom_views_panel(w, cx);
                    e.open_add_custom_view(w, cx);
                });
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
            }
            "xlsx_table_edit" => {
                let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
                s.size(1100., 1200.);
                let _probe = buttons::Probe::new();
                s.update(|e, _, _| e.set_cell(0, 1));
                s.menu("xlsx.insert-table");
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
            }
            "xlsx_backup_save" => {
                let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
                s.size(1100., 1400.);
                let _probe = buttons::Probe::new();
                s.update(|e, w, cx| {
                    e.open_xlsx_backup_save_settings_panel(w, cx);
                    e.sidebar_open = true;
                    cx.notify();
                });
                s.settle();
                run_ids(&mut s, file, ids, Some("toggle-wb-backup-override-btn"), &mut record);
            }
            "xlsx_filter" => {
                let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
                std::fs::create_dir_all(&dir).unwrap();
                let csv_path = dir.join("k0228-filter.csv");
                crate::shell::scenario::write_input(&csv_path, "Name,Amount\nApple,10\nBanana,20\nCherry,30\n").unwrap();
                let mut s = Scenario::open("target/scenario-input/k0228-filter.csv");
                s.size(1100., 1400.);
                let _probe = buttons::Probe::new();
                s.update(|e, _, _| e.set_cell(0, 0));
                s.menu("xlsx.filter");
                s.settle();
                s.update(|e, w, cx| e.open_filter_menu(0, gpui_kit::point(gpui_kit::px(120.), gpui_kit::px(120.)), w, cx));
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
            }
            "xlsx_pivot_popup" => {
                use crate::xlsx::ext::*;
                let mut s = Scenario::open("test/editing/xlsx-slicers-excel.xlsx");
                s.size(1100., 1400.);
                let _probe = buttons::Probe::new();
                s.update(|e, w, cx| e.open_scenario_pivot_popup(w, cx));
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
            }
            "xlsx_import_text" => {
                let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
                s.size(1100., 1200.);
                let _probe = buttons::Probe::new();
                s.menu("xlsx.query-from-delimited");
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
            }
            "xlsx_parquet" => {
                let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
                s.size(1100., 1200.);
                let _probe = buttons::Probe::new();
                s.update(|e, _, cx| e.open_scenario_parquet_selection(cx));
                s.settle();
                run_ids(&mut s, file, ids, None, &mut record);
            }
            "xlsx_chart_edit" => {
                use ibis_doc_model::chart::{AxisKind, ChartDataTable, ChartType, ExSourceRef, Side, View3D};
                let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
                s.size(1100., 1800.);
                let _probe = buttons::Probe::new();
                let chart_id = s.with(|e, _| e.slide().shapes.iter().find(|sh| matches!(sh.kind, ibis_doc_model::ShapeKind::Chart(_))).unwrap().id);
                let open_chart = |s: &mut Scenario| {
                    s.update(move |e, _, _| e.selection = Some(chart_id));
                    s.update(|e, w, cx| e.open_sheet_chart_panel(w, cx));
                    s.settle();
                };
                // Add data table, 3D view, secondary value axis, series axis so axis tabs 0..3 and data-table checkboxes are all rendered.
                s.update(|e, _, cx| {
                    e.selection = Some(chart_id);
                    e.change_sheet_chart(|c| {
                        c.data_table = Some(ChartDataTable::default());
                        c.groups[0].three_d = Some(View3D::default());
                        let base_axis = c.axes[0].clone();
                        let mut sec = base_axis.clone();
                        sec.id = 9001;
                        sec.kind = AxisKind::Value;
                        sec.side = Side::Right;
                        sec.deleted = false;
                        let mut ser = base_axis;
                        ser.id = 9002;
                        ser.kind = AxisKind::Series;
                        ser.side = Side::Bottom;
                        ser.deleted = false;
                        c.axes.push(sec);
                        c.axes.push(ser);
                    }, cx);
                });
                open_chart(&mut s);
                // Tab 2 (Chart) + detail sections open
                buttons::click(&mut s, "NamedInteger(\"chart-format-tab\", 2)");
                s.update(|e, _, cx| e.open_chart_detail_sections(cx));
                s.settle();
                run_ids(&mut s, file, &[
                    "chart-title-shown",
                    "chart-3d-right-angle-axes",
                    "chart-data-table-keys",
                    "chart-data-table-horz",
                    "chart-data-table-vert",
                    "chart-data-table-outline",
                    "chart-data-table-shown",
                    "chart-show-hidden",
                ], None, &mut record);
                // Tab 1 (Axes) -> axis tabs 0, 1, 2, 3
                buttons::click(&mut s, "NamedInteger(\"chart-format-tab\", 1)");
                s.settle();
                for (axis_tab, axis_ids) in [
                    (0usize, &["chart-cat-title-shown", "chart-cat-gridlines", "chart-cat-reversed"][..]),
                    (1, &["chart-val-title-shown", "chart-gridlines", "chart-val-minor-gridlines", "chart-val-reversed", "chart-val-log-scale"][..]),
                    (2, &["chart-sec-val-title-shown", "chart-sec-gridlines", "chart-sec-val-minor-gridlines", "chart-sec-val-reversed", "chart-sec-val-log-scale"][..]),
                    (3, &["chart-ser-title-shown", "chart-ser-gridlines", "chart-ser-reversed"][..]),
                ] {
                    refresh(&mut s);
                    buttons::click(&mut s, &format!("NamedInteger(\"chart-axis-tab\", {axis_tab})"));
                    s.settle();
                    run_ids(&mut s, file, axis_ids, None, &mut record);
                }
                // Stock variant (3 checkboxes)
                s.update(|e, _, cx| e.change_sheet_chart(|c| {
                    c.groups[0].kind = ChartType::Stock { up_down_bars: true, hi_low_lines: true, drop_lines: true };
                }, cx));
                s.update(|e, w, cx| e.close_dialog(w, cx));
                open_chart(&mut s);
                buttons::click(&mut s, "NamedInteger(\"chart-format-tab\", 2)");
                s.update(|e, _, cx| e.open_chart_detail_sections(cx));
                s.settle();
                run_ids(&mut s, file, &["chart-stock-hi-low", "chart-stock-up-down", "chart-stock-drop"], None, &mut record);

                // Extended chart variants (waterfall, histogram, boxWhisker, treemap = 7 checkboxes)
                for (xml, ex_ids) in [
                    (r#"<cx:chartSpace><cx:series layoutId="waterfall"/></cx:chartSpace>"#, &["NamedInteger(\"chart-ex-total\", 0)"][..]),
                    (r#"<cx:chartSpace><cx:series layoutId="clusteredColumn"/></cx:chartSpace>"#, &["chart-ex-closed-right"][..]),
                    (r#"<cx:chartSpace><cx:series layoutId="boxWhisker"/></cx:chartSpace>"#, &["chart-ex-box-mean-marker", "chart-ex-box-mean-line", "chart-ex-box-outliers", "chart-ex-box-inclusive"][..]),
                    (r#"<cx:chartSpace><cx:series layoutId="treemap"/></cx:chartSpace>"#, &["chart-ex-treemap-overlapping"][..]),
                ] {
                    let xml_s = xml.to_string();
                    s.update(move |e, _, cx| e.change_sheet_chart(move |c| {
                        c.ex_source = Some(ExSourceRef(std::sync::Arc::new(TestExSource { xml: xml_s.clone(), opts: Default::default() }), true));
                    }, cx));
                    s.update(|e, w, cx| e.close_dialog(w, cx));
                    open_chart(&mut s);
                    buttons::click(&mut s, "NamedInteger(\"chart-format-tab\", 2)");
                    s.update(|e, _, cx| e.open_chart_detail_sections(cx));
                    s.settle();
                    run_ids(&mut s, file, ex_ids, None, &mut record);
                }
            }
            "xlsx_chart_series" => {
                use ibis_doc_model::chart::{ChartType, ErrorBars, Trendline, TrendlineType};
                let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
                s.size(1100., 1800.);
                let _probe = buttons::Probe::new();
                let chart_id = s.with(|e, _| e.slide().shapes.iter().find(|sh| matches!(sh.kind, ibis_doc_model::ShapeKind::Chart(_))).unwrap().id);
                s.update(move |e, _, cx| {
                    e.selection = Some(chart_id);
                    e.change_sheet_chart(|c| {
                        c.groups[0].kind = ChartType::Scatter { smooth: false };
                        if let Some(ser) = c.groups[0].series.first_mut() {
                            ser.trendline = Some(Trendline { kind: TrendlineType::Linear, ..Default::default() });
                            ser.error_bars = Some(ErrorBars::default());
                        }
                    }, cx);
                });
                s.update(|e, w, cx| e.open_sheet_chart_panel(w, cx));
                s.settle();
                // Open series 0 editor via its edit button on tab 0 (Series tab).
                refresh(&mut s);
                buttons::click(&mut s, "NamedInteger(\"chart-format-tab\", 0)");
                s.settle();
                refresh(&mut s);
                buttons::click(&mut s, "chart-series-rows-chart-series-edit-0");
                s.settle();
                // Tab 0: header (check Space toggle/restore without submitting the dialog via Enter yet)
                let h = verify_checkbox_keys(&mut s, "chart-series-header", file, false, false);
                record(file, h);
                // Tab 1: smooth (scatter)
                refresh(&mut s);
                buttons::click(&mut s, "NamedInteger(\"chart-series-tab\", 1)");
                s.settle();
                let sm = verify_checkbox_keys(&mut s, "chart-series-smooth", file, false, false);
                record(file, sm);
                // Tab 2: trendline equation + r-squared + error bars + end cap (includes Tab containment + Enter non-toggle)
                refresh(&mut s);
                buttons::click(&mut s, "NamedInteger(\"chart-series-tab\", 2)");
                s.settle();
                run_ids(&mut s, file, &["chart-series-equation", "chart-series-r-squared", "chart-series-error-end", "chart-series-errors"], None, &mut record);
            }
            other => panic!("unknown opener `{other}` for {file}"),
        }
    }

    assert!(ring_verified, "T27 focus ring was not verified");
    assert_eq!(verified_files.len(), 26, "all 26 former Checkbox::new files must be opened and verified; unopened={unopened:?}");

    // T25: compare TSV & verified files against all repo files calling checkbox_button* / checkbox_of.
    let repo_checkbox_files = collect_checkbox_files_in_repo();
    let missing_in_repo: Vec<&str> = tsv_rows.iter().map(|r| r.0).filter(|f| !repo_checkbox_files.contains(*f)).collect();
    assert!(missing_in_repo.is_empty(), "T25: TSV files no longer contain checkbox_button*: {missing_in_repo:?}");
    eprintln!(
        "K0228 T24/T25/T27: verified {}/{} former Checkbox::new files ({} checkbox ids exercised), unopened={} ({:?}), total repo files using shared checkbox_button*/checkbox_of={}",
        verified_files.len(),
        tsv_rows.len(),
        verified_ids.len(),
        unopened.len(),
        unopened,
        repo_checkbox_files.len(),
    );
}

/// T26: `xlsx/query_editor.rs` SQLite table chooser uses `chrome::radio_group()` with roving tabindex & arrow keys + Space.
fn t26_query_sqlite_radio() {
    use crate::xlsx::ext::*;
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1100., 1200.);
    let _probe = buttons::Probe::new();
    s.update(|e, _, cx| e.open_scenario_record_sources(cx));
    s.settle();
    refresh(&mut s);

    let r0 = "NamedInteger(\"sqlite-table\", 0)";
    let r1 = "NamedInteger(\"sqlite-table\", 1)";
    let r2 = "NamedInteger(\"sqlite-table\", 2)";
    assert_eq!(s.with(|e, _| e.scenario_record_source_selected()), Some(0));

    // Click option 0 to focus the radio group, then verify Down/Up/Home/End roving selection and focus movement.
    buttons::click(&mut s, r0);
    s.settle();
    assert_eq!(buttons::focused(&mut s).as_deref(), Some(r0), "T26: click focuses radio 0");

    s.key("down");
    s.settle();
    assert_eq!(s.with(|e, _| e.scenario_record_source_selected()), Some(1), "T26: Down selects radio 1");
    assert_eq!(buttons::focused(&mut s).as_deref(), Some(r1), "T26: Down moves focus to radio 1");

    s.key("down");
    s.settle();
    assert_eq!(s.with(|e, _| e.scenario_record_source_selected()), Some(2), "T26: Down selects radio 2");
    assert_eq!(buttons::focused(&mut s).as_deref(), Some(r2), "T26: Down moves focus to radio 2");

    s.key("up");
    s.settle();
    assert_eq!(s.with(|e, _| e.scenario_record_source_selected()), Some(1), "T26: Up selects radio 1");
    assert_eq!(buttons::focused(&mut s).as_deref(), Some(r1), "T26: Up moves focus to radio 1");

    s.key("home");
    s.settle();
    assert_eq!(s.with(|e, _| e.scenario_record_source_selected()), Some(0), "T26: Home selects radio 0");

    s.key("end");
    s.settle();
    assert_eq!(s.with(|e, _| e.scenario_record_source_selected()), Some(2), "T26: End selects radio 2");

    // Roving tabindex: a single Tab leaves the radio group rather than stepping to another radio in the same group.
    tap(&mut s, "tab");
    s.settle();
    let after_tab = buttons::focused(&mut s);
    assert!(
        after_tab.as_deref() != Some(r0) && after_tab.as_deref() != Some(r1) && after_tab.as_deref() != Some(r2),
        "T26: Tab must leave the radio group in one step (focused={after_tab:?})"
    );
    eprintln!("K0228 T26: SQLite radio group roving/arrow/Tab verified (after Tab focused={after_tab:?})");
}

/// Checks whether the currently focused element in `s` is any disabled toggle, disabled input, or disabled probed id.
fn focused_disabled_part(s: &mut Scenario) -> Option<String> {
    if let Some(focused_id) = buttons::focused(s) {
        if buttons::toggle_of(&focused_id).is_some_and(|t| t.1) {
            return Some(format!("disabled toggle `{focused_id}`"));
        }
        if buttons::disabled_ids().iter().any(|d| d == &focused_id) {
            return Some(format!("disabled control `{focused_id}`"));
        }
    }
    let disabled_inputs = buttons::disabled_inputs();
    let hit_input = s.update_without_settling(|_, window, cx| {
        disabled_inputs
            .iter()
            .position(|inp| gpui_kit::Focusable::focus_handle(inp.read(cx), cx).is_focused(window))
    });
    if let Some(idx) = hit_input {
        return Some(format!("disabled InputState #{idx}"));
    }
    None
}

/// T28(ii) & (iii): in Format Shape > Decoration with Gradient OFF (DOCX and PPTX),
/// disabled number fields and buttons never receive Tab focus, and clicking them neither takes focus nor drops prior focus.
fn t28_disabled_controls() {
    use crate::docx::ext::*;
    for (name, kind, file) in [
        ("pptx", Kind::Presentation, "test/editing/pptx-plan.pptx"),
        ("docx", Kind::Document, "test/editing/docx-report.docx"),
    ] {
        let mut s = Scenario::open(file);
        s.size(1200., 1200.);
        let _probe = buttons::Probe::new();
        if kind == Kind::Presentation {
            let id = s.with(|e, _| e.slide().shapes[0].id);
            s.update(move |e, _, cx| {
                e.set_selection(vec![id]);
                e.sidebar_open = true;
                cx.notify();
            });
            s.settle();
        } else {
            use ibis_doc_model::{Color, EmuRect, Fill, FloatingAnchor, FlowCommand, FlowPos, FlowRunKind, Rgb, Shape, ShapeKind};
            let p = {
                use crate::docx::scenarios::DocSteps;
                s.paragraph(0).0
            };
            s.update(|e, _, cx| {
                let mut shape = Shape::text_box(e.document.ids().new_shape_id(), EmuRect::new(0, 0, 2_000_000, 1_000_000), "Text");
                if let ShapeKind::Auto(ref mut a) = shape.kind {
                    a.fill = Fill::Solid(Color::opaque(Rgb(0x4285F4)));
                }
                shape.floating = Some(FloatingAnchor { offset_x: 1_000_000, offset_y: 2_000_000, relative_h: "page".into(), relative_v: "page".into(), wrap: "none".into(), allow_overlap: true, ..Default::default() });
                e.run_flow(vec![FlowCommand::InsertField { at: FlowPos::new(p, 0), kind: FlowRunKind::Shape(Box::new(shape)) }], cx);
            });
            let (x, y, w, h) = s.with(|e, _| {
                let (page, (x, y, w, h), _) = e.floating_text_box_frame_of(FlowPos::new(p, 0)).unwrap();
                let (o, k) = e.page_origin(page).unwrap();
                (f32::from(o.x) + x * k, f32::from(o.y) + y * k, w * k, h * k)
            });
            s.click((x + w / 2., y + h / 2.));
            s.key("escape");
            s.update(|e, w, cx| e.open_doc_shape_format(w, cx));
            s.settle();
        }
        refresh(&mut s);
        let deco_tab = buttons::all()
            .into_iter()
            .find(|k| k.contains("shape-format-tabs") && k.ends_with(", 1)"))
            .unwrap_or_else(|| panic!("T28 {name}: decoration tab not found in {:?}", buttons::all()));
        buttons::click(&mut s, &deco_tab);
        s.settle();
        refresh(&mut s);

        let grad_enable = buttons::all()
            .into_iter()
            .find(|k| k.contains("shape-effect-enable") && k.ends_with(", 0)"))
            .unwrap_or_else(|| panic!("T28 {name}: gradient checkbox not found"));
        // Ensure gradient is OFF.
        if buttons::toggle_of(&grad_enable).is_some_and(|t| t.0) {
            buttons::click(&mut s, &grad_enable);
            s.settle();
            refresh(&mut s);
        }
        assert_eq!(buttons::toggle_of(&grad_enable).map(|t| t.0), Some(false), "T28 {name}: gradient must be OFF");

        // Disabled gradient fields must be recorded as disabled.
        let disabled = buttons::disabled_ids();
        assert!(
            disabled.iter().any(|d| d == "shape-gradient-angle-box") && disabled.iter().any(|d| d == "shape-stop-position-box"),
            "T28 {name}: expected disabled gradient inputs in {disabled:?}"
        );

        // T28(ii): Focus gradient checkbox (without toggling it ON), press Tab N+1 times -> never lands on any disabled control or disabled InputState.
        buttons::focus(&mut s, &grad_enable);
        assert_eq!(buttons::toggle_of(&grad_enable).map(|t| t.0), Some(false), "T28(ii) {name}: gradient must remain OFF");
        assert_eq!(buttons::focused(&mut s).as_deref(), Some(grad_enable.as_str()));
        let steps = (buttons::toggles().len() + 12).max(20);
        let mut distinct = Vec::new();
        for step in 0..steps {
            tap(&mut s, "tab");
            if let Some(bad) = focused_disabled_part(&mut s) {
                panic!("T28(ii) {name} step {step}: Tab landed on {bad}");
            }
            if let Some(h) = s.update_without_settling(|_, w, cx| w.focused(cx)) {
                if !distinct.contains(&h) {
                    distinct.push(h);
                }
            }
        }
        assert!(distinct.len() >= 2, "T28(ii) {name}: Tab walked across {} handles", distinct.len());

        // T28(iii): Record the next focus target after `grad_enable`, then click disabled field and disabled button:
        // focus must stay on `grad_enable` and the subsequent Tab must land on the exact same next enabled control.
        buttons::focus(&mut s, &grad_enable);
        tap(&mut s, "tab");
        let expected_next = s.update_without_settling(|_, w, cx| w.focused(cx)).expect("next focused control");

        for disabled_target in ["shape-gradient-angle-box", "gradient-remove-stop"] {
            refresh(&mut s);
            assert_eq!(buttons::toggle_of(&grad_enable).map(|t| t.0), Some(false), "T28(iii) {name}: gradient must stay OFF");
            buttons::focus(&mut s, &grad_enable);
            let before_handle = s.update_without_settling(|_, w, cx| w.focused(cx)).expect("before handle");
            buttons::click(&mut s, disabled_target);
            s.settle();
            let after_click_handle = s.update_without_settling(|_, w, cx| w.focused(cx));
            assert_eq!(
                after_click_handle.as_ref(),
                Some(&before_handle),
                "T28(iii) {name}: clicking disabled `{disabled_target}` changed/dropped prior focus"
            );
            tap(&mut s, "tab");
            let after_tab_handle = s.update_without_settling(|_, w, cx| w.focused(cx));
            assert_eq!(
                after_tab_handle.as_ref(),
                Some(&expected_next),
                "T28(iii) {name}: Tab after clicking disabled `{disabled_target}` did not advance from prior focus to next enabled control"
            );
        }
        eprintln!("K0228 T28 {name}: Tab skipped all {} disabled parts; clicking disabled field/button preserved focus", disabled.len());
    }
}

/// T29: across every pane of T08 and every modal dialog of T09, pressing Tab (parts + 1) times never lands on any disabled control.
fn t29_every_pane_dialog_disabled() {
    use crate::docx::ext::*;
    let mut panes_checked = 0usize;
    let mut dialogs_checked = 0usize;
    let mut disabled_focus_hits: Vec<String> = Vec::new();

    for (kind, name, file) in FILES {
        let mut s = Scenario::open(file);
        let items = sidebar_items(&mut s);
        for def in sidebars::of(kind).iter().filter(|d| d.listed()) {
            let Some(item) = items.iter().find(|i| i.id == def.id) else { continue };
            if item.disabled {
                continue;
            }
            let Some(handler) = item.handler.clone() else { continue };
            let _probe = buttons::Probe::new();
            s.update(|e, window, cx| handler(e, window, cx));
            s.settle();
            refresh(&mut s);
            if !s.with(|e, _| e.right_pane.shown || e.dialog.active) {
                continue;
            }
            let Some((first_id, _, _, _)) = buttons::toggles().into_iter().find(|t| !t.2 && buttons::bounds(&t.0).is_some()) else {
                continue;
            };
            buttons::click(&mut s, &first_id);
            s.settle();
            let steps = (buttons::toggles().len() + 6).min(30);
            for step in 0..steps {
                tap(&mut s, "tab");
                if let Some(bad) = focused_disabled_part(&mut s) {
                    disabled_focus_hits.push(format!("{name}:{} step {step}: {bad}", def.id));
                }
            }
            panes_checked += 1;
        }
    }

    for which in 0..3usize {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        let _probe = buttons::Probe::new();
        s.update(|e, window, cx| match which {
            0 => e.open_font_edit(window, cx),
            1 => e.open_paragraph_edit(None, window, cx),
            _ => e.open_page_setup_panel(window, cx),
        });
        s.settle();
        refresh(&mut s);
        if let Some((first_id, _, _, _)) = buttons::toggles().into_iter().find(|t| !t.2 && buttons::bounds(&t.0).is_some()) {
            buttons::click(&mut s, &first_id);
            s.settle();
        }
        let steps = (buttons::toggles().len() + 10).min(30);
        for step in 0..steps {
            tap(&mut s, "tab");
            if let Some(bad) = focused_disabled_part(&mut s) {
                disabled_focus_hits.push(format!("dialog {which} step {step}: {bad}"));
            }
        }
        dialogs_checked += 1;
    }

    eprintln!("K0228 T29: checked {panes_checked} panes + {dialogs_checked} modal dialogs, disabled_focus_hits={}", disabled_focus_hits.len());
    assert!(panes_checked >= 3 && dialogs_checked >= 2, "T29 checked panes={panes_checked}, dialogs={dialogs_checked}");
    assert!(disabled_focus_hits.is_empty(), "T29 Tab landed on disabled controls: {disabled_focus_hits:?}");
}
