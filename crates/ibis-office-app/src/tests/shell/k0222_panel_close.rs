// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0222 (`tasks/doc/test-design/K0222-panel-close-button.md`):
//! Unified top-right × button across every host and format (DOCX/XLSX/PPTX/PDF/VSDX),
//! all five entry points for 「線種と網かけ」 (and verification that the mis-guided 「書式 > 枠線と線」
//! does not exist on the menu bar), master-view slide list, `title_actions` + long-title layout,
//! child-dialog / modal blocking, and narrow-window bounds.
use ibis_doc_model::{Block, FlowDocument, FlowPos, FlowTable};
use ibis_formats::Kind;

use super::{Scenario, button_probe as buttons};
use crate::docx::ext::*;
use crate::shell::chrome::{MenuEntry, MenuId, MenuItem, PANEL_CLOSE_ID, PanelPlace, SIDEBAR_WIDTH};
use crate::shell::i18n::{self, Language, LanguageSetting};
use crate::shell::menu_context::ContextMenu;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0222_t05_borders_shading_all_five_entries_and_no_format_submenu", t05_borders_shading_five_entries),
        ("shell::k0222_t06_pdf_and_vsdx_dialogs_and_ai_panel_close_by_x", t06_pdf_and_vsdx_close_by_x),
        ("shell::k0222_t07_master_slide_list_title_actions_and_long_title", t07_master_title_actions_and_long_title),
        ("shell::k0222_t08_child_dialog_disables_parent_x_and_modal_blocks_pane_x", t08_child_dialog_and_modal_blocking),
        ("shell::k0222_t09_narrow_window_and_min_sidebar_width_x_bounds", t09_narrow_window_x_bounds),
    ]
}

struct LangGuard(LanguageSetting);
impl LangGuard {
    fn set(lang: Language) -> Self {
        let prev = i18n::setting();
        i18n::set_setting(LanguageSetting::Fixed(lang));
        Self(prev)
    }
}
impl Drop for LangGuard {
    fn drop(&mut self) {
        i18n::set_setting(self.0);
    }
}

fn flat(entries: &[MenuEntry], out: &mut Vec<MenuItem>) {
    for entry in entries {
        match entry {
            MenuEntry::Item(item) => out.push(item.clone()),
            MenuEntry::Submenu(sub) => flat(&sub.items, out),
            _ => {}
        }
    }
}

fn collect_ids(entries: &[MenuEntry], out: &mut Vec<&'static str>) {
    for entry in entries {
        match entry {
            MenuEntry::Item(item) => out.push(item.id),
            MenuEntry::Submenu(sub) => {
                out.push(sub.id);
                collect_ids(&sub.items, out);
            }
            _ => {}
        }
    }
}

fn first_table(doc: &FlowDocument) -> FlowTable {
    doc.body
        .iter()
        .find_map(|b| if let Block::Table(t) = b { Some(t.clone()) } else { None })
        .expect("a table in k0151-base.docx")
}

fn assert_close_bounds_fit(id: &str, min_x: f32, max_x: f32, max_y: f32, ctx: &str) -> (f32, f32, f32, f32) {
    let b = buttons::bounds(id).unwrap_or_else(|| panic!("{ctx}: missing close button `{id}` (all={:?})", buttons::all()));
    let x = f32::from(b.origin.x);
    let y = f32::from(b.origin.y);
    let w = f32::from(b.size.width);
    let h = f32::from(b.size.height);
    assert!(w > 0. && h > 0., "{ctx}: zero-sized close button {b:?}");
    assert!(x >= min_x - 1. && x + w <= max_x + 1., "{ctx}: close button x={x}..{} outside [{min_x}, {max_x}]", x + w);
    assert!(y >= 0. && y + h <= max_y + 1., "{ctx}: close button y={y}..{} outside [0, {max_y}]", y + h);
    (x, y, w, h)
}

/// T05 (S4, S5): all five entry points for 「線種と網かけ」 (inside and outside a table) open the panel with
/// `PANEL_CLOSE_ID`, close cleanly on × click without altering the document, and `MenuId::Format` has no 「枠線と線」.
fn t05_borders_shading_five_entries() {
    const CMD: &str = "docx.show-borders-and-shading";
    let mut s = Scenario::open("test/fixtures/office-truth/k0151/k0151-base.docx");
    s.size(1200., 800.);
    let before_body = s.with(|e, _| e.flow().unwrap().body.clone());

    // Confirm the mis-guided menu path 「書式 > 枠線と線」 (`format.borders`) is not in `MenuId::Format` on the menu bar.
    {
        let format_ids: Vec<&'static str> = s.with(|e, _| {
            let menus = e.menu_bar_menus();
            let format = menus.menus.iter().find(|(id, _)| *id == MenuId::Format).map(|(_, es)| es.as_slice()).unwrap_or(&[]);
            let mut ids = Vec::new();
            collect_ids(format, &mut ids);
            ids
        });
        assert!(!format_ids.contains(&"format.borders"), "T05: MenuId::Format must not contain format.borders: {format_ids:?}");
        assert!(!format_ids.contains(&CMD), "T05: MenuId::Format must not contain {CMD}: {format_ids:?}");
    }

    let verify_open_and_close = |s: &mut Scenario, label: &str| {
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(s.with(|e, _| e.sidebar_open && e.right_pane.shown && !e.dialog.active), "T05 ({label}): panel open");
        assert_close_bounds_fit(PANEL_CLOSE_ID, 1200. - SIDEBAR_WIDTH - 40., 1200., 800., label);
        buttons::click(s, PANEL_CLOSE_ID);
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(s.with(|e, _| !e.sidebar_open), "T05 ({label}): × closed panel");
    };

    // Place caret inside table 1 cell (1, 1).
    let cell_p = {
        let doc = s.with(|e, _| e.flow().unwrap().clone());
        match first_table(&doc).rows[1].cells[1].blocks.first() {
            Some(Block::Paragraph(p)) => p.id,
            _ => panic!("paragraph in cell"),
        }
    };
    s.update(|e, _, cx| e.set_caret(FlowPos::new(cell_p, 0), false, cx));
    s.settle();

    // Entry 1 (in table): メニューバー > ウィンドウ > サイドバー > 線種と網かけ
    {
        let _probe = buttons::Probe::new();
        let handler = s.with(|e, _| {
            let menus = e.menu_bar_menus();
            let win = menus.menus.iter().find(|(id, _)| *id == MenuId::Window).map(|(_, es)| es.clone()).unwrap_or_default();
            let mut items = Vec::new();
            for entry in &win {
                if let MenuEntry::Submenu(sub) = entry && sub.id == "menu.window.sidebar" {
                    flat(&sub.items, &mut items);
                }
            }
            items.into_iter().find(|i| i.id == "sidebar.borders-shading" && !i.disabled).and_then(|i| i.handler)
        }).expect("T05 entry 1: sidebar.borders-shading handler");
        s.update(|e, w, cx| handler(e, w, cx));
        verify_open_and_close(&mut s, "in-table/1-window-sidebar");
    }

    // Entry 2 (in table): 表の右クリックメニュー先頭 > 線種と網かけ…
    {
        let _probe = buttons::Probe::new();
        let handler = s.with(|e, _| {
            let popup = e.doc_body_popup_entries();
            popup.into_iter().find_map(|entry| if let MenuEntry::Item(i) = entry { Some(i) } else { None })
                .filter(|i| i.id == CMD && !i.disabled)
                .and_then(|i| i.handler)
        }).expect("T05 entry 2: table right-click first item is docx.show-borders-and-shading");
        s.update(|e, w, cx| handler(e, w, cx));
        verify_open_and_close(&mut s, "in-table/2-table-context-menu");
    }

    // Entry 3 (in table): メニューバー > 表のデザイン先頭 > 線種と網かけ…
    {
        let _probe = buttons::Probe::new();
        let handler = s.with(|e, _| {
            let bar = e.menu_bar_all();
            let design = bar.contexts.iter().find(|(c, _)| *c == ContextMenu::TableDesign).map(|(_, es)| es.clone()).unwrap_or_default();
            design.into_iter().find_map(|entry| if let MenuEntry::Item(i) = entry { Some(i) } else { None })
                .filter(|i| i.id == CMD && !i.disabled)
                .and_then(|i| i.handler)
        }).expect("T05 entry 3: TableDesign first item is docx.show-borders-and-shading");
        s.update(|e, w, cx| handler(e, w, cx));
        verify_open_and_close(&mut s, "in-table/3-table-design-menu");
    }

    // Entry 4a (in table): 表罫線メニュー（ツールバー表罫線ドロップダウン末尾 / `docx.table` に展開される `cell_borders::menu`）> 線種と網かけ…
    {
        let _probe = buttons::Probe::new();
        let handler = s.with(|e, _| {
            let (_, reg) = e.menu_bar_menus_and_registry();
            let Some(MenuEntry::Submenu(sub)) = reg.entry("docx.table") else {
                panic!("T05 entry 4a: docx.table submenu missing in registry");
            };
            let mut items = Vec::new();
            flat(&sub.items, &mut items);
            items.into_iter().find(|i| i.id == CMD && !i.disabled).and_then(|i| i.handler)
        }).expect("T05 entry 4a: cell borders dropdown handler");
        s.update(|e, w, cx| handler(e, w, cx));
        verify_open_and_close(&mut s, "in-table/4a-cell-borders-dropdown");
    }

    // Entry 5 (in table): コマンド検索（ヘルプ > 検索）で「線種と網かけ」
    {
        let _probe = buttons::Probe::new();
        let handler = s.with(|e, _| {
            let index = e.command_search_items();
            let query = i18n::text(CMD);
            let hits = crate::shell::chrome::filter_menu_items(&index, &query);
            hits.into_iter().find(|i| i.id == CMD && !i.disabled).and_then(|i| i.handler)
        }).expect("T05 entry 5: command search finds docx.show-borders-and-shading");
        s.update(|e, w, cx| handler(e, w, cx));
        verify_open_and_close(&mut s, "in-table/5-command-search");
    }

    // Move caret outside the table to the first top-level paragraph.
    let outside_p = s.with(|e, _| {
        e.flow().unwrap().body.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }).expect("body paragraph")
    });
    s.update(|e, _, cx| e.set_caret(FlowPos::new(outside_p, 0), false, cx));
    s.settle();

    // Outside table Entry 1: ウィンドウ > サイドバー > 線種と網かけ
    {
        let _probe = buttons::Probe::new();
        let handler = s.with(|e, _| {
            let menus = e.menu_bar_menus();
            let win = menus.menus.iter().find(|(id, _)| *id == MenuId::Window).map(|(_, es)| es.clone()).unwrap_or_default();
            let mut items = Vec::new();
            for entry in &win {
                if let MenuEntry::Submenu(sub) = entry && sub.id == "menu.window.sidebar" {
                    flat(&sub.items, &mut items);
                }
            }
            items.into_iter().find(|i| i.id == "sidebar.borders-shading" && !i.disabled).and_then(|i| i.handler)
        }).expect("T05 outside entry 1: sidebar.borders-shading enabled outside table");
        s.update(|e, w, cx| handler(e, w, cx));
        verify_open_and_close(&mut s, "outside-table/1-window-sidebar");
    }

    // Outside table Entry 4b: ツールバー段落罫線ドロップダウン末尾（registry `format.borders` の末尾項目）
    {
        let _probe = buttons::Probe::new();
        let handler = s.with(|e, _| {
            let (_, reg) = e.menu_bar_menus_and_registry();
            let Some(MenuEntry::Submenu(sub)) = reg.entry("format.borders") else {
                panic!("T05 outside entry 4b: format.borders toolbar dropdown missing in registry");
            };
            let last = sub.items.iter().rev().find_map(|entry| if let MenuEntry::Item(i) = entry { Some(i.clone()) } else { None })
                .expect("T05 outside entry 4b: last item in paragraph borders dropdown");
            assert_eq!(last.id, CMD, "T05 outside entry 4b: last item must be {CMD}");
            assert!(!last.disabled, "T05 outside entry 4b: must be enabled outside table");
            last.handler
        }).expect("T05 outside entry 4b: handler");
        s.update(|e, w, cx| handler(e, w, cx));
        verify_open_and_close(&mut s, "outside-table/4b-paragraph-borders-dropdown");
    }

    // Outside table Entry 5: コマンド検索
    {
        let _probe = buttons::Probe::new();
        s.menu(CMD);
        verify_open_and_close(&mut s, "outside-table/5-command-search");
    }

    // Document body must remain completely intact after opening and closing via ×.
    let after_body = s.with(|e, _| e.flow().unwrap().body.clone());
    assert_eq!(before_body, after_body, "T05: opening and closing borders-shading by × must not mutate the document");
}

/// T06 (S2, S4): PDF and VSDX dialogs (settings, VSDX page setup) and AI assistant right pane draw `PANEL_CLOSE_ID` and close on click.
fn t06_pdf_and_vsdx_close_by_x() {
    // 1. PDF: settings dialog and AI assistant right pane.
    {
        let mut s = Scenario::open("test/editing/docx-smartart-word-align.pdf");
        s.size(1200., 800.);
        let _probe = buttons::Probe::new();
        s.menu("tools.settings");
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(s.with(|e, _| e.dialog.active), "T06 pdf: settings dialog open");
        assert_close_bounds_fit(PANEL_CLOSE_ID, 0., 1200., 800., "T06 pdf/settings");
        buttons::click(&mut s, PANEL_CLOSE_ID);
        s.settle();
        assert!(s.with(|e, _| !e.dialog.active), "T06 pdf: settings dialog closed by ×");

        s.update(|e, w, cx| e.toggle_ai_panel(w, cx));
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(s.with(|e, _| e.ai_panel_is_open() && e.sidebar_open), "T06 pdf: AI assistant right pane open");
        assert_close_bounds_fit(PANEL_CLOSE_ID, 1200. - SIDEBAR_WIDTH - 40., 1200., 800., "T06 pdf/ai");
        buttons::click(&mut s, PANEL_CLOSE_ID);
        s.settle();
        assert!(s.with(|e, _| !e.ai_panel_is_open() && !e.sidebar_open), "T06 pdf: AI assistant closed by ×");
        drop(s);
    }

    // 2. VSDX: page setup dialog, settings dialog, and AI assistant right pane.
    {
        let mut s = Scenario::start_view();
        s.size(1200., 800.);
        s.update(|e, w, cx| e.new_file(Kind::Diagram, w, cx));
        s.settle();
        let _probe = buttons::Probe::new();

        s.update(|e, _, cx| ibis_office_vsdx::editor::open_page_setup(e, cx));
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(s.with(|e, _| e.dialog_is_modal()), "T06 vsdx: page-setup dialog open");
        assert_close_bounds_fit(PANEL_CLOSE_ID, 0., 1200., 800., "T06 vsdx/page-setup");
        buttons::click(&mut s, PANEL_CLOSE_ID);
        s.settle();
        assert!(s.with(|e, _| !e.dialog_is_modal()), "T06 vsdx: page-setup dialog closed by ×");

        s.update(|e, w, cx| e.open_settings(0, w, cx));
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(s.with(|e, _| e.dialog.active), "T06 vsdx: settings dialog open");
        assert_close_bounds_fit(PANEL_CLOSE_ID, 0., 1200., 800., "T06 vsdx/settings");
        buttons::click(&mut s, PANEL_CLOSE_ID);
        s.settle();
        assert!(s.with(|e, _| !e.dialog.active), "T06 vsdx: settings dialog closed by ×");

        s.update(|e, w, cx| e.toggle_ai_panel(w, cx));
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(s.with(|e, _| e.ai_panel_is_open() && e.sidebar_open), "T06 vsdx: AI assistant right pane open");
        assert_close_bounds_fit(PANEL_CLOSE_ID, 1200. - SIDEBAR_WIDTH - 40., 1200., 800., "T06 vsdx/ai");
        buttons::click(&mut s, PANEL_CLOSE_ID);
        s.settle();
        assert!(s.with(|e, _| !e.ai_panel_is_open() && !e.sidebar_open), "T06 vsdx: AI assistant closed by ×");
        drop(s);
    }
}

/// T07 (S2, S7 edge): PPTX master-view slide list (no tab row branch), AI assistant (`title_actions`),
/// and long German panel title all keep × inside bounds without overlap and close on click.
fn t07_master_title_actions_and_long_title() {
    // 1. PPTX master view slide list (no tab row branch).
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 800.);
        let _probe = buttons::Probe::new();
        s.menu("pptx.master-view");
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let cid = PanelPlace::SlideList.probe_id();
        assert_close_bounds_fit(cid, 0., 400., 800., "T07 pptx/master-slide-list");
        buttons::click(&mut s, cid);
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(buttons::bounds(cid).is_none(), "T07 pptx: master-view slide list closed by ×");
        drop(s);
    }

    // 2. AI assistant (`title_actions` with `ai-panel-new-session`) + long German title in DOCX.
    {
        let _lang = LangGuard::set(Language::German);
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        let _probe = buttons::Probe::new();

        // AI assistant: verify `ai-panel-new-session` sits strictly to the left of `PANEL_CLOSE_ID` (no overlap).
        s.update(|e, w, cx| e.toggle_ai_panel(w, cx));
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let (close_left, _, _, _) = assert_close_bounds_fit(PANEL_CLOSE_ID, 1200. - SIDEBAR_WIDTH - 40., 1200., 800., "T07 de/ai");
        if let Some(new_b) = buttons::bounds("ai-panel-new-session") {
            let new_right = f32::from(new_b.origin.x) + f32::from(new_b.size.width);
            assert!(new_right <= close_left + 0.5, "T07 de/ai: title_actions ({new_b:?}) overlaps × (left={close_left})");
        }
        buttons::click(&mut s, PANEL_CLOSE_ID);
        s.settle();
        assert!(s.with(|e, _| !e.sidebar_open), "T07 de/ai: closed by ×");

        // Long German title panel ("Rahmen und Schattierung" / borders-shading) keeps × inside right pane.
        s.menu("docx.show-borders-and-shading");
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert_close_bounds_fit(PANEL_CLOSE_ID, 1200. - SIDEBAR_WIDTH - 40., 1200., 800., "T07 de/borders-shading");
        buttons::click(&mut s, PANEL_CLOSE_ID);
        s.settle();
        assert!(s.with(|e, _| !e.sidebar_open), "T07 de/borders-shading: closed by ×");
        drop(s);
    }
}

/// T08 (S6 untouched behavior): modal dialog over right pane blocks `close_right_pane` and closes only the modal on ×;
/// child dialog over parent dialog disables parent × (`close: None`) so only the front child closes on ×.
fn t08_child_dialog_and_modal_blocking() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    let _probe = buttons::Probe::new();

    // 1. Right pane + modal child color picker: modal blocks `close_right_pane`, × closes only the modal child.
    s.menu("docx.show-borders-and-shading");
    s.settle();
    let pick: crate::shell::color_palette::PickColor = std::rc::Rc::new(|_, _, _, _| {});
    s.update(move |e, w, cx| e.open_color_picker_dialog(ibis_doc_model::Rgb(0x336699), pick, w, cx));
    s.settle();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert!(s.with(|e, _| e.dialog.active && e.dialog_is_modal() && e.sidebar_open), "T08: child modal over right pane");

    // Calling close_right_pane while modal is up must be ignored.
    s.update(|e, w, cx| e.close_right_pane(w, cx));
    s.settle();
    assert!(s.with(|e, _| e.sidebar_open && e.dialog.active), "T08: modal blocks closing right pane behind it");

    // Clicking front modal dialog's × closes only the child dialog; parent right pane stays open.
    buttons::click(&mut s, PANEL_CLOSE_ID);
    s.settle();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert!(s.with(|e, _| !e.dialog.active && e.sidebar_open && e.right_pane.shown), "T08: × closed only child dialog; right pane remains open");

    // Now × closes the right pane itself.
    buttons::click(&mut s, PANEL_CLOSE_ID);
    s.settle();
    assert!(s.with(|e, _| !e.sidebar_open), "T08: right pane closes by × once modal is gone");

    // 2. Parent modal dialog (file.page-setup) + child modal dialog (color picker): front × closes child only, leaving parent active.
    s.menu("file.page-setup");
    s.settle();
    assert!(s.with(|e, _| e.dialog.active), "T08: parent page-setup dialog open");
    let pick2: crate::shell::color_palette::PickColor = std::rc::Rc::new(|_, _, _, _| {});
    s.update(move |e, w, cx| e.open_color_picker_dialog(ibis_doc_model::Rgb(0x224466), pick2, w, cx));
    s.settle();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert!(s.with(|e, _| e.dialog.active && e.dialog.parent.is_some()), "T08: child dialog stacked over parent dialog");

    // Clicking front × closes only the child dialog; parent dialog returns as active.
    buttons::click(&mut s, PANEL_CLOSE_ID);
    s.settle();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert!(s.with(|e, _| e.dialog.active && e.dialog.parent.is_none()), "T08: front × closed child only, parent dialog stays open");

    // Clicking parent × now closes the parent dialog.
    buttons::click(&mut s, PANEL_CLOSE_ID);
    s.settle();
    assert!(s.with(|e, _| !e.dialog.active), "T08: parent dialog closes by ×");
}

/// T09 (S7 edge): narrow window widths (480 px and 390 px) at minimum sidebar width keep `PANEL_CLOSE_ID` inside the pane
/// without overlapping `title_actions` for both 「線種と網かけ」 and AI assistant.
fn t09_narrow_window_x_bounds() {
    for width in [480.0_f32, 390.0_f32] {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(width, 720.);
        s.update(|e, _, cx| {
            e.sidebar_width = SIDEBAR_WIDTH;
            cx.notify();
        });
        s.settle();
        let _probe = buttons::Probe::new();

        // 1. 「線種と網かけ」
        s.menu("docx.show-borders-and-shading");
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let pane_left = (width - SIDEBAR_WIDTH).max(0.);
        assert_close_bounds_fit(PANEL_CLOSE_ID, pane_left, width, 720., &format!("T09 w={width}/borders-shading"));
        buttons::click(&mut s, PANEL_CLOSE_ID);
        s.settle();
        assert!(s.with(|e, _| !e.sidebar_open), "T09 w={width}/borders-shading: closed by ×");

        // 2. AI assistant (with `ai-panel-new-session` title action)
        s.update(|e, w, cx| e.toggle_ai_panel(w, cx));
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let (close_left, _, _, _) = assert_close_bounds_fit(PANEL_CLOSE_ID, pane_left, width, 720., &format!("T09 w={width}/ai"));
        if let Some(new_b) = buttons::bounds("ai-panel-new-session") {
            let new_right = f32::from(new_b.origin.x) + f32::from(new_b.size.width);
            assert!(new_right <= close_left + 0.5, "T09 w={width}/ai: title_actions ({new_b:?}) overlaps × (left={close_left})");
        }
        buttons::click(&mut s, PANEL_CLOSE_ID);
        s.settle();
        assert!(s.with(|e, _| !e.sidebar_open), "T09 w={width}/ai: closed by ×");
        drop(s);
    }
}
