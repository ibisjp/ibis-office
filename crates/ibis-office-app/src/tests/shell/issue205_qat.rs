// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #205 (reopened): a command put in the quick access toolbar must show, whatever command it is. The test design `tasks/doc/test-design/issue-205-reopen.md` (T1, T2, T3, T8, T10, T13, T15):
//! the list the dialog shows is enumerated at run time (nothing is written by hand: a menu that grows is tested at once), and every command of it is put in the row, one by one, in a window
//! of its format; a button must be drawn for it, with the command's own icon or the ring, and a command that is a submenu in the menus is a button that opens it. The commands that the open
//! format does not have are not in the list (Office's quick access toolbar is the application's own).
use crate::shell::scenario::Scenario;
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue205_t1_t2_every_listed_command_shows_in_the_row_in_each_format", every_listed_command_shows),
        ("shell::issue205_t10_t13_every_command_is_kept_and_can_be_taken_out", kept_and_taken_out),
        ("shell::issue205_t15_every_toolbar_command_is_a_button", every_toolbar_command_is_a_button),
        ("shell::issue205_t6_a_disabled_command_stays_in_the_row", disabled_stays),
        ("shell::issue205_t11_t18_the_row_after_a_reopen_and_what_is_counted_is_what_is_drawn", reopen_and_count),
        ("shell::issue205_t9_a_command_of_another_format_in_the_setting_is_left_out", other_format_in_setting),
        ("shell::issue205_t16_the_name_the_list_shows_is_the_tooltip_of_the_button", list_and_row_agree),
        ("shell::issue205_t17_the_ring_is_seen_in_light_and_dark_at_100_and_200_percent", ring_is_seen),
        ("shell::issue205_t21_every_listed_command_has_an_icon_but_those_with_a_reason", every_command_has_an_icon),
        ("shell::issue205_t5_a_submenu_button_opens_the_menus_own_list_and_an_item_runs", submenu_button_opens_the_list),
        ("shell::issue205_t8_t12_the_list_has_only_the_formats_own_commands_and_an_old_id_shows", own_commands_and_old_id),
    ]
}

const KINDS: [(Kind, &str); 3] = [(Kind::Document, "docx"), (Kind::Workbook, "xlsx"), (Kind::Presentation, "pptx")];

/// The ids of the commands the dialog lists in this window (the row's list: `command:<id>` keys).
fn listed(s: &mut Scenario) -> Vec<String> {
    s.update(|e, _, _| e.quick_access_candidates())
}

fn buttons(s: &mut Scenario) -> usize {
    s.update(|e, _, cx| e.quick_access_buttons(&cx.entity().downgrade()).len())
}

/// T1, T2, T8: in a window of each format, every command of the list is put in the row alone and a button is drawn for it.
fn every_listed_command_shows() {
    for (kind, ext) in KINDS {
        let mut s = Scenario::new_document(kind);
        s.settle();
        crate::shell::qat::reset();
        let ids = listed(&mut s);
        assert!(ids.len() > 100, "{ext}: the list is the format's menus ({})", ids.len());
        let mut missing = Vec::new();
        for id in &ids {
            crate::shell::qat::set(&[id.clone()]);
            if buttons(&mut s) != 1 {
                missing.push(id.clone());
            }
        }
        crate::shell::qat::reset();
        assert!(missing.is_empty(), "{ext}: {} of {} listed commands show nothing in the row: {}", missing.len(), ids.len(), missing.join(", "));
    }
}

/// T10, T13: what is put in is kept (the setting has it; read again it is there) and what is taken out is gone, for every command of a format.
fn kept_and_taken_out() {
    let mut s = Scenario::new_document(Kind::Document);
    s.settle();
    crate::shell::qat::reset();
    let ids = listed(&mut s);
    let mut lost = Vec::new();
    for id in &ids {
        crate::shell::qat::add(id);
        crate::shell::qat::reload();
        if crate::shell::qat::commands() != [id.clone()] {
            lost.push(format!("{id} (kept)"));
        }
        crate::shell::qat::remove(id);
        crate::shell::qat::reload();
        if !crate::shell::qat::commands().is_empty() {
            lost.push(format!("{id} (taken out)"));
        }
    }
    assert!(lost.is_empty(), "{} commands are not kept or not taken out: {}", lost.len(), lost.join(", "));
}

/// T15: the toolbar's customization (#241) uses the same commands: each of the list is a button of the format's own toolbar.
fn every_toolbar_command_is_a_button() {
    for (kind, ext) in KINDS {
        let mut s = Scenario::new_document(kind);
        s.settle();
        let ids = listed(&mut s);
        let missing: Vec<String> = s.with(|e, _| ids.iter().filter(|id| !e.toolbar_command_is_a_button(id)).cloned().collect());
        assert!(missing.is_empty(), "{ext}: {} commands of the list are no button: {}", missing.len(), missing.join(", "));
    }
}

/// T8, T12: a window's list has the commands of its own format only (Office's quick access toolbar is the application's own), and a command saved under an id the menus renamed
/// (`docx.xref`, now `docx.cross-reference`) shows.
fn own_commands_and_old_id() {
    for (kind, ext, others) in [(Kind::Document, "docx", ["xlsx.freeze", "pptx.new-slide"]), (Kind::Workbook, "xlsx", ["docx.date", "pptx.new-slide"]), (Kind::Presentation, "pptx", ["docx.date", "xlsx.freeze"])] {
        let mut s = Scenario::new_document(kind);
        s.settle();
        let ids = listed(&mut s);
        for other in others {
            assert!(!ids.iter().any(|id| id == other), "{ext}: the list has no {other}, a command of another format");
        }
    }
    let mut s = Scenario::new_document(Kind::Document);
    s.settle();
    crate::shell::settings::set("app.quick-access-toolbar", "docx.xref");
    crate::shell::qat::reload();
    assert_eq!(buttons(&mut s), 1, "an old id in the setting shows its command");
    crate::shell::qat::reset();
}

/// T6: a command the menus show greyed (nothing selected) is still a button of the row (greyed), not gone: every disabled command of the list, in each format, is drawn.
fn disabled_stays() {
    for (kind, ext) in KINDS {
        let mut s = Scenario::new_document(kind);
        s.settle();
        crate::shell::qat::reset();
        let menus = s.with(|e, _| e.menus());
        let disabled: Vec<String> = listed(&mut s)
            .into_iter()
            .filter(|id| matches!(menus.find_entry(id), Some(crate::shell::chrome::MenuEntry::Item(item)) if item.disabled))
            .collect();
        eprintln!("ISSUE205-T6 {ext}: {} disabled commands in the list", disabled.len());
        assert!(!disabled.is_empty(), "{ext}: a fresh document has commands that are greyed (selection needed), so the test sees some");
        let mut gone = Vec::new();
        for id in &disabled {
            crate::shell::qat::set(&[id.clone()]);
            if buttons(&mut s) != 1 {
                gone.push(id.clone());
            }
        }
        crate::shell::qat::reset();
        assert!(gone.is_empty(), "{ext}: {} disabled commands vanish from the row: {}", gone.len(), gone.join(", "));
    }
}

/// T11, T18: what is saved shows in a window opened afterwards, in the same order, and the number the toolbar makes room for (`quick_access_count`, which sizes the title row) is the number of
/// buttons drawn, also when the setting has a command that the window's menus do not have (it takes no room and draws nothing).
fn reopen_and_count() {
    let chosen = ["docx.date", "xlsx.freeze", "edit.go-to", "docx.cross-reference"].map(String::from);
    let mut s = Scenario::new_document(Kind::Document);
    s.settle();
    crate::shell::qat::reset();
    crate::shell::qat::set(&chosen);
    assert_eq!(buttons(&mut s), 3, "the command of another format draws nothing, the other three are buttons");
    let first = crate::shell::qat::commands();
    drop(s);
    crate::shell::qat::reload();
    let mut again = Scenario::new_document(Kind::Document);
    again.settle();
    assert_eq!(crate::shell::qat::commands(), first, "the same commands in the same order after the reopen");
    assert_eq!(buttons(&mut again), 3, "the buttons are there after the reopen");
    let counted = again.with(|e, _| e.quick_access_row_count());
    assert_eq!(counted, 3, "the room made for the row is the number drawn");
    crate::shell::qat::reset();
}

/// T9: the setting is one for the three screens (a command put in from another window); a window of another format draws what it has and leaves the rest out, without failing.
fn other_format_in_setting() {
    let mut s = Scenario::new_document(Kind::Workbook);
    s.settle();
    crate::shell::qat::reset();
    crate::shell::qat::set(&["docx.date".to_string(), "xlsx.freeze".to_string(), "pptx.layout".to_string()]);
    assert_eq!(buttons(&mut s), 1, "only the workbook's own command is drawn");
    crate::shell::qat::reset();
}

/// T16: the button's tooltip is the name the list shows (the menu item's own label, as the row draws it): every listed command has a name, and it is words, not the id (3 docx commands had
/// tooltips of raw ids: `docx.text.tate-chu-yoko`, `docx.text.fit-text`, `window.open-in-office`, because the tooltip looked the id up in the tables where it is not).
fn list_and_row_agree() {
    for (kind, ext) in KINDS {
        let mut s = Scenario::new_document(kind);
        s.settle();
        let menus = s.with(|e, _| e.menus());
        let mut bad = Vec::new();
        let mut checked = 0;
        for id in listed(&mut s) {
            let label = match menus.find_entry(&id) {
                Some(crate::shell::chrome::MenuEntry::Item(item)) => item.label.to_string(),
                Some(crate::shell::chrome::MenuEntry::Submenu(sub)) => sub.label.to_string(),
                _ => continue,
            };
            checked += 1;
            if label.trim().is_empty() || label == id || (label.contains('.') && !label.contains(' ') && label.chars().all(|c| c.is_ascii())) {
                bad.push(format!("{id}: \"{label}\""));
            }
        }
        eprintln!("ISSUE205-T16 {ext}: {checked} names checked, {} are no words", bad.len());
        assert!(bad.is_empty(), "{ext}: {} commands have no name in words: {}", bad.len(), bad.join("; "));
    }
}

fn luminance(p: [u8; 3]) -> f64 {
    let c = |v: u8| {
        let v = v as f64 / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * c(p[0]) + 0.7152 * c(p[1]) + 0.0722 * c(p[2])
}

fn ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// T17: a command with no icon is the ring, and the ring is seen (WCAG 1.4.11, 3:1 against what is behind the button) in the light and the dark look, at 100 % and 200 % of the document's zoom (the
/// row is the application's: its size is the application's own, and does not follow the document).
fn ring_is_seen() {
    use crate::shell::scenario::button_probe as buttons;
    let mut s = Scenario::new_document(Kind::Document);
    s.size(1200., 800.);
    s.settle();
    crate::shell::qat::reset();
    // A command of the list that has no icon in the menus and can be pressed (a greyed one is greyed on purpose).
    let menus = s.with(|e, _| e.menus());
    let id = listed(&mut s)
        .into_iter()
        .find(|id| matches!(menus.find_entry(id), Some(crate::shell::chrome::MenuEntry::Item(item)) if item.icon.is_none_or(str::is_empty) && !item.disabled && item.handler.is_some()))
        .expect("the format has a command without an icon");
    crate::shell::qat::set(&[id.clone()]);
    let _probe = buttons::Probe::new();
    for dark in [false, true] {
        let look = if dark { gpui_kit::WindowAppearance::Dark } else { gpui_kit::WindowAppearance::Light };
        s.with_app(|app| crate::shell::palette::follow(look, None, app));
        for zoom in [1.0f32, 2.0] {
            s.update(|e, w, cx| e.set_zoom(Some(zoom), w, cx));
            s.update(|_, _, cx| cx.notify());
            s.settle();
            let button = buttons::all().into_iter().find(|b| b.contains(id.as_str())).unwrap_or_else(|| panic!("{id}: the button is drawn"));
            let b = buttons::bounds(&button).expect("the button has bounds");
            let width = s.update(|_, w, _| f32::from(w.viewport_size().width));
            let (w, img) = s.picture();
            let scale = w as f32 / width;
            let at = |x: f32, y: f32| {
                let i = (((y * scale) as u32 * w + (x * scale) as u32) * 4) as usize;
                [img[i], img[i + 1], img[i + 2]]
            };
            let (x0, y0, x1, y1) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.origin.x + b.size.width), f32::from(b.origin.y + b.size.height));
            // What is behind: the commonest colour of the button's box.
            let mut counts = std::collections::HashMap::new();
            let mut best = 0.0f64;
            let mut y = y0;
            while y < y1 {
                let mut x = x0;
                while x < x1 {
                    *counts.entry(at(x, y)).or_insert(0usize) += 1;
                    x += 0.5;
                }
                y += 0.5;
            }
            let back = counts.iter().max_by_key(|(_, n)| **n).map(|(c, _)| *c).unwrap();
            for (c, _) in counts.iter() {
                best = best.max(ratio(*c, back));
            }
            assert!(best >= 3.0, "{id} ({}, zoom {zoom}): the ring is seen: best contrast {best:.2} (back {back:?})", if dark { "dark" } else { "light" });
        }
    }
    s.with_app(|app| crate::shell::palette::follow(gpui_kit::WindowAppearance::Light, None, app));
    crate::shell::qat::reset();
}

/// T5: a command that is a submenu in the menus (日付と時刻, 相互参照, 印刷の拡大縮小…) is a button that opens the same list as the menu's; pressed, in each format, the list shows the submenu's own items.
/// (Each submenu of the list, in each format: every one of them is pressed.)
fn submenu_button_opens_the_list() {
    use crate::shell::scenario::button_probe as buttons;
    for (kind, ext) in KINDS {
        let mut s = Scenario::new_document(kind);
        s.size(1200., 800.);
        s.settle();
        crate::shell::qat::reset();
        let menus = s.with(|e, _| e.menus());
        let submenus: Vec<(String, String)> = listed(&mut s)
            .into_iter()
            .filter_map(|id| match menus.find_entry(&id) {
                Some(crate::shell::chrome::MenuEntry::Submenu(sub)) if !sub.items.iter().any(|e| matches!(e, crate::shell::chrome::MenuEntry::Item(i) if i.id == id)) => {
                    sub.items.iter().find_map(|e| match e {
                        crate::shell::chrome::MenuEntry::Item(i) if !i.label.is_empty() => Some((id.clone(), i.label.to_string())),
                        _ => None,
                    })
                }
                _ => None,
            })
            .collect();
        assert!(!submenus.is_empty(), "{ext}: the list has commands that are submenus");
        let _probe = buttons::Probe::new();
        let mut failed = Vec::new();
        let mut weak = 0;
        for (id, first_label) in &submenus {
            crate::shell::qat::set(&[id.clone()]);
            s.update(|_, _, cx| cx.notify());
            s.settle();
            // What the window shows without the list, to tell the list's own words from the rest.
            crate::shell::scenario::forget_drawn_texts();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            let baseline = crate::shell::scenario::drawn_texts();
            crate::shell::scenario::forget_drawn_texts();
            let Some(button) = buttons::all().into_iter().find(|b| b.contains(id.as_str())) else {
                failed.push(format!("{id}: no button"));
                continue;
            };
            buttons::click(&mut s, &button);
            s.settle();
            if baseline.iter().any(|t| t.contains(first_label.as_str())) {
                weak += 1;
            }
            if !crate::shell::scenario::drawn_texts().iter().any(|t| t.contains(first_label.as_str())) {
                failed.push(format!("{id}: the list does not show \"{first_label}\""));
            }
            // Close it for the next.
            s.key("escape");
            s.settle();
        }
        crate::shell::qat::reset();
        eprintln!("ISSUE205-T5 {ext}: {} submenu buttons pressed, {weak} had the first item's words on the screen already", submenus.len());
        assert!(weak * 4 <= submenus.len(), "{ext}: the test cannot tell the list from the screen for {weak} of {} submenus", submenus.len());
        assert!(failed.is_empty(), "{ext}: {} of {} submenu buttons do not open their list: {}", failed.len(), submenus.len(), failed.join("; "));
    }
}

/// T21 (the commands that showed a ring): in a window of each format every command of the list has an icon, but those the table `qat_icons::WITHOUT_ICON` names with a reason; every icon of the table is a file of
/// `icons/material/`; ジャンプ has Word's arrow.
fn every_command_has_an_icon() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("ibis-office-shell").join("icons").join("material");
    for name in crate::shell::qat_icons::table_icons() {
        assert!(dir.join(format!("{name}.svg")).exists(), "{name}: not a file of icons/material");
    }
    for (kind, ext) in KINDS {
        let mut s = Scenario::new_document(kind);
        s.settle();
        let gaps: Vec<String> = s.with(|e, _| e.quick_access_without_icon()).into_iter().filter(|id| !crate::shell::qat_icons::WITHOUT_ICON.iter().any(|(k, _)| k == id)).collect();
        assert!(gaps.is_empty(), "{ext}: {} commands of the list show a ring: {}", gaps.len(), gaps.join(" "));
    }
    assert!(crate::shell::qat_icons::WITHOUT_ICON.iter().all(|(_, reason)| !reason.is_empty()), "each exception has its reason");
}
