// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0229 (`tasks/doc/test-design/k0229-panels-close-only-by-x.md`):
//! Every sidebar panel closes only via its top-right × (`PANEL_CLOSE_ID`), never shows a Cancel button,
//! keeps open on Apply/OK and on Escape (returning focus to the document), and preserves dialog / child-dialog behavior.
use ibis_formats::Kind;

use super::{Scenario, button_probe as buttons};
use crate::docx::ext::*;
use crate::shell::chrome::{MenuEntry, MenuId, PANEL_CLOSE_ID, PanelPlace};
use crate::shell::sidebars::{self, SidebarSlot};
use crate::xlsx::ext::*;
use crate::xlsx::scenarios::SheetSteps;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0229_p01_inventory_all_sidebars", p01_inventory_all_sidebars),
        ("shell::k0229_p02_p04_every_panel_closes_by_x_and_has_no_cancel", p02_p04_every_panel_closes_by_x_and_has_no_cancel),
        ("shell::k0229_p05_p06_apply_keeps_panel_open_and_single_undo", p05_p06_apply_keeps_panel_open_and_single_undo),
        ("shell::k0229_p07_p08_click_selection_and_switch_panels", p07_p08_click_selection_and_switch_panels),
        ("shell::k0229_p09_escape_returns_focus_without_closing", p09_escape_returns_focus_without_closing),
        ("shell::k0229_p10_dialogs_and_child_dialogs_keep_parent_panel", p10_dialogs_and_child_dialogs_keep_parent_panel),
        ("shell::k0229_p15_narrow_phone_width_panel", p15_narrow_phone_width_panel),
        ("shell::k0229_p16_left_and_bottom_panes_close_only_by_x", p16_left_and_bottom_panes_close_only_by_x),
    ]
}

const FILES: [(Kind, &str, &str); 3] = [
    (Kind::Document, "docx", "test/editing/docx-report.docx"),
    (Kind::Workbook, "xlsx", "test/editing/xlsx-sales.xlsx"),
    (Kind::Presentation, "pptx", "test/editing/pptx-plan.pptx"),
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
            if let MenuEntry::Submenu(sub) = entry
                && sub.id == "menu.window.sidebar"
            {
                flat(&sub.items, &mut out);
            }
        }
        out
    })
}

fn run_sidebar_item(s: &mut Scenario, id: &str) {
    let handler = sidebar_items(s)
        .into_iter()
        .find(|i| i.id == id)
        .and_then(|i| i.handler)
        .unwrap_or_else(|| panic!("sidebar item {id} not found or has no handler"));
    s.update(|e, w, cx| handler(e, w, cx));
    s.settle();
}

fn close_id_for(id: &str) -> &'static str {
    match id {
        "sidebar.navigation" => PanelPlace::Navigation.probe_id(),
        "sidebar.thumbnails" => PanelPlace::SlideList.probe_id(),
        "sidebar.notes" => PanelPlace::Notes.probe_id(),
        _ => PANEL_CLOSE_ID,
    }
}

fn is_cancel_label(label: &str) -> bool {
    let trimmed = label.trim();
    // Strip trailing Windows/Linux access-key suffix like "(C)" before comparing.
    let base = trimmed
        .strip_suffix(')')
        .and_then(|s| s.rsplit_once('(').filter(|(_, k)| k.len() == 1 && k.chars().all(|c| c.is_ascii_alphanumeric())).map(|(b, _)| b.trim_end()))
        .unwrap_or(trimmed);
    let current = crate::shell::i18n::text("_shell.cancel");
    base == current.as_ref() || base == "Cancel" || base == "キャンセル"
}

fn assert_no_cancel_button(context: &str) {
    let labels = buttons::labels();
    let bad: Vec<_> = labels.iter().filter(|(_, lbl)| is_cancel_label(lbl)).collect();
    assert!(bad.is_empty(), "{context}: panel must not display a Cancel button, found {bad:?} (all={labels:?})");
}

/// P01: enumerate every SIDEBARS entry across DOCX, XLSX, PPTX, open each available panel, and print its button inventory.
fn p01_inventory_all_sidebars() {
    let mut rows = Vec::new();
    for (kind, name, file) in FILES {
        let mut s = Scenario::open(file);
        s.size(1200., 800.);
        if kind == Kind::Document {
            s.click((300., 220.));
        } else if kind == Kind::Workbook {
            s.click_cell("A1");
        }
        let items = sidebar_items(&mut s);
        for def in sidebars::of(kind) {
            let item = items.iter().find(|i| i.id == def.id);
            let Some(handler) = item.filter(|i| !i.disabled).and_then(|i| i.handler.clone()) else {
                rows.push(format!("{name}\t{}\t{:?}\t(needs-selection/task)\t[]", def.id, def.kind));
                continue;
            };
            let _probe = buttons::Probe::new();
            s.update(|e, w, cx| handler(e, w, cx));
            s.settle();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            let labels = buttons::labels();
            let is_dialog = s.with(|e, _| e.dialog.active);
            rows.push(format!("{name}\t{}\t{:?}\tdialog={is_dialog}\tbuttons={labels:?}", def.id, def.kind));
            // Exit mode-switching views before closing the pane so subsequent rows inspect normal view.
            if def.id == "sidebar.notes-format" && buttons::bounds("pptx-notes-format-close").is_some() {
                buttons::click(&mut s, "pptx-notes-format-close");
                s.settle();
            } else {
                let cid = close_id_for(def.id);
                if buttons::bounds(cid).is_some() {
                    buttons::click(&mut s, cid);
                    s.settle();
                }
            }
        }
        drop(s);
    }
    let expected_total: usize = [Kind::Document, Kind::Workbook, Kind::Presentation].iter().map(|k| sidebars::of(*k).len()).sum();
    assert_eq!(rows.len(), expected_total, "P01: every SIDEBARS row must be accounted for");
    eprintln!("K0229 P01 inventory ({} rows):\n{}", rows.len(), rows.join("\n"));
}

/// P02 + P04 + P14: open every SIDEBARS panel across DOCX/XLSX/PPTX; verify zero Cancel buttons (P04) and closing by × (P02).
fn p02_p04_every_panel_closes_by_x_and_has_no_cancel() {
    let mut verified = Vec::new();
    for (kind, name, file) in FILES {
        let mut s = Scenario::open(file);
        s.size(1200., 800.);
        if kind == Kind::Document {
            s.click((300., 220.));
        } else if kind == Kind::Workbook {
            s.click_cell("A1");
        }
        let items = sidebar_items(&mut s);
        for def in sidebars::of(kind).iter().filter(|d| d.listed()) {
            let Some(item) = items.iter().find(|i| i.id == def.id) else { continue };
            if item.disabled {
                continue;
            }
            let Some(handler) = item.handler.clone() else { continue };
            let _probe = buttons::Probe::new();
            s.update(|e, w, cx| handler(e, w, cx));
            s.settle();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            let cid = close_id_for(def.id);
            if buttons::bounds(cid).is_none() {
                let shown = s.with(|e, _| e.right_pane.shown || e.dialog.active);
                assert!(!shown, "P02: {name}:{} opened without × ({:?})", def.id, buttons::all());
                continue;
            }
            let is_dialog = s.with(|e, _| e.dialog.active);
            if !is_dialog {
                assert_no_cancel_button(&format!("P04 {name}:{}", def.id));
            }
            buttons::click(&mut s, cid);
            s.settle();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            match def.slot {
                SidebarSlot::Right => {
                    assert!(s.with(|e, _| !e.sidebar_open || !e.right_pane.shown), "P02: {name}:{} did not close on ×", def.id);
                }
                SidebarSlot::Left => {
                    if def.id == "sidebar.navigation" {
                        assert!(s.with(|e, _| !e.outline_open), "P02: docx navigation did not close on ×");
                    } else if def.id == "sidebar.thumbnails" {
                        assert!(buttons::bounds(cid).is_none(), "P02: pptx slide list did not close on ×");
                    }
                }
                SidebarSlot::Bottom => {
                    assert!(buttons::bounds(cid).is_none(), "P02: pptx notes pane did not close on ×");
                }
            }
            verified.push(format!("{name}:{}", def.id));
        }
        drop(s);
    }
    // Also explicitly verify selection-dependent right pane (XLSX shape frame).
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        let _probe = buttons::Probe::new();
        s.update(|e, _, cx| {
            let _ = e.insert_sheet_shape("rect", cx);
        });
        s.settle();
        run_sidebar_item(&mut s, "sidebar.frame");
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(s.with(|e, _| e.sidebar_open && !e.dialog.active), "xlsx frame pane open");
        assert_no_cancel_button("P04 xlsx:sidebar.frame");
        buttons::click(&mut s, PANEL_CLOSE_ID);
        s.settle();
        assert!(s.with(|e, _| !e.sidebar_open), "P02 xlsx:sidebar.frame closes by ×");
        verified.push("xlsx:sidebar.frame".to_string());
        drop(s);
    }
    assert!(verified.len() >= 20, "P02/P04: verified too few panels: {verified:?}");
}

/// P05 + P06: pressing Apply on a panel keeps the panel open, applies the value, and closing by × + one Undo reverts it.
fn p05_p06_apply_keeps_panel_open_and_single_undo() {
    // 1. DOCX: borders_shading_panel with LiveUpdate OFF -> Apply keeps panel open, applies border, × closes, 1 Undo reverts.
    {
        const KEY: &str = "docx.borders-shading.live-update";
        crate::shell::settings::set(KEY, "0");
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        s.update(|e, _, cx| {
            let p = e
                .flow()
                .unwrap()
                .body
                .iter()
                .find_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(p.id) } else { None })
                .expect("a paragraph");
            e.set_caret(ibis_doc_model::FlowPos::new(p, 0), false, cx);
        });
        s.settle();
        let before_body = s.with(|e, _| e.flow().unwrap().body.clone());
        let _probe = buttons::Probe::new();
        s.menu("docx.show-borders-and-shading");
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(s.with(|e, _| e.sidebar_open && !e.dialog.active), "P05 docx: borders-shading panel open");
        assert_no_cancel_button("P05 docx:borders-shading");
        // Toggle the top border edge button (index 0 = TOP) and click Apply.
        let edge_id = buttons::all()
            .into_iter()
            .find(|id| id.contains("borders-edge") && id.contains('0'))
            .unwrap_or_else(|| panic!("P05 docx: expected borders-edge 0 control in {:?}", buttons::all()));
        buttons::click(&mut s, &edge_id);
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        buttons::click(&mut s, "borders-shading-apply");
        s.settle();
        assert!(s.with(|e, _| e.sidebar_open && e.right_pane.shown), "P05 docx: Apply must keep panel open");
        let after_body = s.with(|e, _| e.flow().unwrap().body.clone());
        assert!(after_body != before_body, "P05 docx: Apply must update document (clicked {edge_id})");
        buttons::click(&mut s, PANEL_CLOSE_ID);
        s.settle();
        assert!(s.with(|e, _| !e.sidebar_open), "P06 docx: × closes panel");
        s.key("secondary-z");
        s.settle();
        let undone_body = s.with(|e, _| e.flow().unwrap().body.clone());
        assert!(undone_body == before_body, "P06 docx: single Undo reverts applied change");
        crate::shell::settings::remove(KEY);
        drop(s);
    }

    // 2. XLSX: custom_format_panel with LiveUpdate OFF -> Apply keeps panel open, applies style, × closes, 1 Undo reverts.
    {
        const KEY: &str = "xlsx.format-pane.live-update";
        crate::shell::settings::set(KEY, "0");
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 1200.);
        s.click_cell("A1");
        let before_style = s.with(|e, _| e.current_sheet().and_then(|(_, sh)| sh.cell(0, 0)).map(|c| c.style));
        let _probe = buttons::Probe::new();
        s.update(|e, w, cx| e.open_custom_format(w, cx));
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert_no_cancel_button("P05 xlsx:cell-format");
        buttons::click(&mut s, "cell-format-bold");
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        buttons::click(&mut s, "cell-format-apply");
        s.settle();
        assert!(s.with(|e, _| e.sidebar_open && e.right_pane.shown), "P05 xlsx: Apply must keep panel open");
        let after_style = s.with(|e, _| e.current_sheet().and_then(|(_, sh)| sh.cell(0, 0)).map(|c| c.style));
        assert_ne!(after_style, before_style, "P05 xlsx: Apply must update cell style");
        buttons::click(&mut s, PANEL_CLOSE_ID);
        s.settle();
        assert!(s.with(|e, _| !e.sidebar_open), "P06 xlsx: × closes panel");
        s.key("secondary-z");
        s.settle();
        let undone_style = s.with(|e, _| e.current_sheet().and_then(|(_, sh)| sh.cell(0, 0)).map(|c| c.style));
        assert_eq!(undone_style, before_style, "P06 xlsx: single Undo reverts applied change");
        crate::shell::settings::remove(KEY);
        drop(s);
    }

    // 3. PPTX: sidebar.format (shape format) -> step width via spinner/input, panel stays open, value reflects, × closes, 1 Undo reverts.
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 800.);
        s.page(1);
        let shape_id = s.with(|e, _| e.slide().shapes.iter().find(|sh| matches!(sh.kind, ibis_doc_model::ShapeKind::Auto(_))).map(|sh| sh.id).expect("a shape"));
        let before_w = s.with(|e, _| e.slide().shape(shape_id).unwrap().frame.width);
        let _probe = buttons::Probe::new();
        s.update(|e, _, cx| {
            e.set_selection(vec![shape_id]);
            e.sidebar_open = true;
            cx.notify();
        });
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert_no_cancel_button("P05 pptx:sidebar.format");
        let spin_up = buttons::all()
            .into_iter()
            .find(|id| id.contains("shape-format-width") && id.contains("up"))
            .or_else(|| buttons::all().into_iter().find(|id| id.contains("spin-up")))
            .unwrap_or_else(|| panic!("P05 pptx: expected width spinner up in {:?}", buttons::all()));
        buttons::click(&mut s, &spin_up);
        s.settle();
        assert!(s.with(|e, _| e.sidebar_open && e.right_pane.shown), "P05 pptx: editing width keeps format panel open");
        let after_w = s.with(|e, _| e.slide().shape(shape_id).unwrap().frame.width);
        assert_ne!(after_w, before_w, "P05 pptx: width updated");
        buttons::click(&mut s, PANEL_CLOSE_ID);
        s.settle();
        assert!(s.with(|e, _| !e.sidebar_open), "P06 pptx: × closes panel");
        s.key("secondary-z");
        s.settle();
        let undone_w = s.with(|e, _| e.slide().shape(shape_id).unwrap().frame.width);
        assert_eq!(undone_w, before_w, "P06 pptx: single Undo reverts width");
        drop(s);
    }
}

/// P07 + P08: clicking document or changing selection does not close a resident panel; opening another panel replaces it and its × closes it.
fn p07_p08_click_selection_and_switch_panels() {
    // DOCX
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        s.key("secondary-f");
        s.settle();
        assert!(s.with(|e, _| e.sidebar_open && e.right_pane.shown), "P07 docx: find open");
        let title_first = crate::shell::chrome::LAST_SIDEBAR_TITLE.with(|t| t.borrow().clone());
        s.click((300., 220.));
        s.settle();
        assert!(s.with(|e, _| e.sidebar_open && e.right_pane.shown), "P07 docx: clicking document keeps panel open");
        let _probe = buttons::Probe::new();
        run_sidebar_item(&mut s, "sidebar.comments");
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let title_second = crate::shell::chrome::LAST_SIDEBAR_TITLE.with(|t| t.borrow().clone());
        assert!(s.with(|e, _| e.sidebar_open && e.right_pane.shown), "P08 docx: switched to comments panel");
        assert_ne!(title_first, title_second, "P08 docx: panel title changed on switch");
        buttons::click(&mut s, PANEL_CLOSE_ID);
        s.settle();
        assert!(s.with(|e, _| !e.sidebar_open), "P08 docx: second panel's × closes right pane");
        drop(s);
    }
    // XLSX
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        s.click_cell("A1");
        s.key("secondary-f");
        s.settle();
        assert!(s.with(|e, _| e.sidebar_open && e.right_pane.shown), "P07 xlsx: find open");
        let title_first = crate::shell::chrome::LAST_SIDEBAR_TITLE.with(|t| t.borrow().clone());
        s.click_cell("B3");
        s.settle();
        assert!(s.with(|e, _| e.sidebar_open && e.right_pane.shown), "P07 xlsx: selecting another cell keeps panel open");
        let _probe = buttons::Probe::new();
        run_sidebar_item(&mut s, "sidebar.names");
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let title_second = crate::shell::chrome::LAST_SIDEBAR_TITLE.with(|t| t.borrow().clone());
        assert!(s.with(|e, _| e.sidebar_open && e.right_pane.shown), "P08 xlsx: switched to names panel");
        assert_ne!(title_first, title_second, "P08 xlsx: panel title changed on switch");
        buttons::click(&mut s, PANEL_CLOSE_ID);
        s.settle();
        assert!(s.with(|e, _| !e.sidebar_open), "P08 xlsx: second panel's × closes right pane");
        drop(s);
    }
    // PPTX
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 800.);
        s.page(1);
        s.key("secondary-f");
        s.settle();
        assert!(s.with(|e, _| e.sidebar_open && e.shape_edit.find.is_some()), "P07 pptx: find open");
        let title_first = crate::shell::chrome::LAST_SIDEBAR_TITLE.with(|t| t.borrow().clone());
        let shape_id = s.with(|e, _| e.slide().shapes.first().map(|sh| sh.id).expect("a shape"));
        s.update(|e, _, cx| {
            e.set_selection(vec![shape_id]);
            cx.notify();
        });
        s.settle();
        assert!(s.with(|e, _| e.sidebar_open && e.right_pane.shown), "P07 pptx: selecting shape keeps find panel open");
        let _probe = buttons::Probe::new();
        s.update(|e, _, cx| {
            e.shape_edit.find = None;
            e.toggle_selection_pane(cx);
        });
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let title_second = crate::shell::chrome::LAST_SIDEBAR_TITLE.with(|t| t.borrow().clone());
        assert!(s.with(|e, _| e.sidebar_open && e.shape_edit.selection_pane.is_some()), "P08 pptx: switched to selection pane");
        assert_ne!(title_first, title_second, "P08 pptx: panel title changed on switch");
        buttons::click(&mut s, PANEL_CLOSE_ID);
        s.settle();
        assert!(s.with(|e, _| !e.sidebar_open), "P08 pptx: second panel's × closes right pane");
        drop(s);
    }
}

/// P09: Escape inside panel inputs returns focus to the document without closing the panel across all 3 screens.
fn p09_escape_returns_focus_without_closing() {
    // DOCX: find panel (1st Esc clears query, 2nd Esc returns focus to document, panel stays open).
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        s.key("secondary-f");
        s.type_text("abc");
        s.key("escape");
        s.key("escape");
        s.settle();
        assert!(s.with(|e, _| e.sidebar_open && e.right_pane.shown), "P09 docx: find panel stays open after Escape");
        assert!(s.update(|e, w, _| e.focus_handle.is_focused(w)), "P09 docx: focus returns to document");
        drop(s);
    }
    // XLSX: find panel (Esc returns focus to sheet, panel stays open).
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        s.click_cell("A1");
        s.key("secondary-f");
        s.type_text("abc");
        s.key("escape");
        s.settle();
        assert!(s.with(|e, _| e.sidebar_open && e.right_pane.shown), "P09 xlsx: find panel stays open after Escape");
        assert!(s.update(|e, w, _| e.focus_handle.is_focused(w)), "P09 xlsx: focus returns to sheet");
        drop(s);
    }
    // PPTX: find panel (Esc returns focus to slide, panel stays open).
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 800.);
        s.page(1);
        s.key("secondary-f");
        s.type_text("abc");
        s.key("escape");
        s.settle();
        assert!(s.with(|e, _| e.sidebar_open && e.right_pane.shown), "P09 pptx: find panel stays open after Escape");
        assert!(s.update(|e, w, _| e.focus_handle.is_focused(w)), "P09 pptx: focus returns to slide");
        drop(s);
    }
}

/// P10: modal dialogs keep closing by OK/Cancel/Escape; closing a child dialog opened from a panel keeps the parent panel open.
fn p10_dialogs_and_child_dialogs_keep_parent_panel() {
    // 1. DOCX standalone dialog (page setup) closes on Escape, and child dialog (color picker over borders_shading) keeps parent open.
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        s.click((300., 220.));
        s.menu("file.page-setup");
        s.settle();
        assert!(s.with(|e, _| e.dialog.active), "P10 docx: page setup dialog is open");
        s.key("escape");
        s.settle();
        assert!(s.with(|e, _| !e.dialog.active && !e.sidebar_open), "P10 docx: Escape closes standalone dialog");

        // Parent panel + child dialog (color picker)
        s.menu("docx.show-borders-and-shading");
        s.settle();
        let pick: crate::shell::color_palette::PickColor = std::rc::Rc::new(|_, _, _, _| {});
        s.update(move |e, w, cx| e.open_color_picker_dialog(ibis_doc_model::Rgb(0x336699), pick, w, cx));
        s.settle();
        assert!(s.with(|e, _| e.dialog.active && e.sidebar_open), "P10 docx: child color picker over borders_shading");
        s.key("escape");
        s.settle();
        assert!(s.with(|e, _| !e.dialog.active && e.sidebar_open && e.right_pane.shown), "P10 docx: closing child dialog keeps parent panel open");
        drop(s);
    }

    // 2. XLSX: names_panel (parent right pane) -> names_dialog (child modal dialog) -> Escape closes only child dialog.
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        s.click_cell("A1");
        run_sidebar_item(&mut s, "sidebar.names");
        assert!(s.with(|e, _| e.sidebar_open && !e.dialog.active), "P10 xlsx: names panel is open");
        s.update(|e, w, cx| e.names_open_dialog(None, w, cx));
        s.settle();
        assert!(s.with(|e, _| e.dialog.active && e.sidebar_open), "P10 xlsx: child name dialog is open");
        s.key("escape");
        s.settle();
        assert!(s.with(|e, _| !e.dialog.active && e.sidebar_open && e.right_pane.shown), "P10 xlsx: closing child dialog keeps names panel open");
        drop(s);
    }

    // 3. PPTX: slide size modal dialog closes on Escape and keeps Cancel button.
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 800.);
        let _probe = buttons::Probe::new();
        s.menu("file.page-setup");
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(s.with(|e, _| e.dialog.active), "P10 pptx: slide size dialog is open");
        let cancel_id = buttons::labels()
            .into_iter()
            .find(|(_, l)| is_cancel_label(l))
            .map(|(id, _)| id)
            .expect("P10 pptx: dialog keeps Cancel button");
        buttons::click(&mut s, &cancel_id);
        s.settle();
        assert!(s.with(|e, _| !e.dialog.active && !e.sidebar_open), "P10 pptx: Cancel closes standalone dialog");
        // Re-open and close with OK (primary button) and Escape as well.
        s.menu("file.page-setup");
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(s.with(|e, _| e.dialog.active), "P10 pptx: slide size dialog reopened");
        buttons::click(&mut s, "pptx-size-apply");
        s.settle();
        assert!(s.with(|e, _| !e.dialog.active && !e.sidebar_open), "P10 pptx: OK closes standalone dialog");
        s.menu("file.page-setup");
        s.settle();
        s.key("escape");
        s.settle();
        assert!(s.with(|e, _| !e.dialog.active && !e.sidebar_open), "P10 pptx: Escape closes standalone dialog");
        drop(s);
    }
}

/// P15: narrow phone width (390 px) panel also has no Cancel, ignores Escape for closing, and closes only by ×.
fn p15_narrow_phone_width_panel() {
    for (kind, name, file) in FILES {
        let mut s = Scenario::open(file);
        s.size(390., 800.);
        let _probe = buttons::Probe::new();
        s.key("secondary-f");
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(s.with(|e, _| e.sidebar_open && e.right_pane.shown), "P15 {name}: find panel open at phone width");
        assert_no_cancel_button(&format!("P15 {name}:find"));
        s.key("escape");
        if kind == Kind::Document {
            s.key("escape");
        }
        s.settle();
        assert!(s.with(|e, _| e.sidebar_open && e.right_pane.shown), "P15 {name}: Escape does not close panel at phone width");
        buttons::click(&mut s, PANEL_CLOSE_ID);
        s.settle();
        assert!(s.with(|e, _| !e.sidebar_open), "P15 {name}: × closes panel at phone width");
        drop(s);
    }
}

/// P16: left navigation (DOCX), left slide list (PPTX), and bottom notes pane (PPTX) close only via their × buttons.
fn p16_left_and_bottom_panes_close_only_by_x() {
    // DOCX left navigation pane
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        let _probe = buttons::Probe::new();
        s.update(|e, _, cx| {
            e.outline_open = true;
            cx.notify();
        });
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(s.with(|e, _| e.outline_open), "P16 docx: navigation pane open");
        s.key("escape");
        s.settle();
        assert!(s.with(|e, _| e.outline_open), "P16 docx: Escape does not close navigation pane");
        buttons::click(&mut s, PanelPlace::Navigation.probe_id());
        s.settle();
        assert!(s.with(|e, _| !e.outline_open), "P16 docx: × closes navigation pane");
        drop(s);
    }
    // PPTX left slide list & bottom notes pane
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 800.);
        let _probe = buttons::Probe::new();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        if buttons::bounds(PanelPlace::Notes.probe_id()).is_none() {
            run_sidebar_item(&mut s, "sidebar.notes");
            s.update(|_, _, cx| cx.notify());
            s.settle();
        }
        assert!(buttons::bounds(PanelPlace::SlideList.probe_id()).is_some(), "P16 pptx: slide list × present");
        assert!(buttons::bounds(PanelPlace::Notes.probe_id()).is_some(), "P16 pptx: notes pane × present");
        s.key("escape");
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(buttons::bounds(PanelPlace::SlideList.probe_id()).is_some(), "P16 pptx: Escape does not close slide list");
        assert!(buttons::bounds(PanelPlace::Notes.probe_id()).is_some(), "P16 pptx: Escape does not close notes pane");
        buttons::click(&mut s, PanelPlace::Notes.probe_id());
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(buttons::bounds(PanelPlace::Notes.probe_id()).is_none(), "P16 pptx: × closes notes pane");
        buttons::click(&mut s, PanelPlace::SlideList.probe_id());
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(buttons::bounds(PanelPlace::SlideList.probe_id()).is_none(), "P16 pptx: × closes slide list");
        drop(s);
    }
}
