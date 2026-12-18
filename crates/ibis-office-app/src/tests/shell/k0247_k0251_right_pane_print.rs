// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0247 / K0251 test design (`tasks/doc/test-design/K0247-K0251.md`):
//! - K0247: Print dialog (and other modal dialogs) always open in front of any open right pane (AI assistant, format panels, mail merge) and restore the prior right pane on close.
//! - K0251: Later-opened panel always wins the right pane (no exceptions, including mail merge); AI assistant moves behind with its conversation intact and returns when the front panel closes by × or when AI is opened again.
//! - Every row of `SidebarDef` across DOCX / XLSX / PPTX is covered automatically.
use gpui_kit::{Focusable, px};
use ibis_formats::Kind;
use ibis_office_shell::actions::{Print, StartNewPresentation};
use ibis_office_shell::ai::chat::ChatMsg;
use ibis_office_shell::ai::connection::{self, Connection, Service, Status};

use super::{Scenario, button_probe as buttons};
use crate::docx::ext::*;
use crate::shell::chrome::{LAST_SIDEBAR_TITLE, MenuEntry, MenuId, PANEL_CLOSE_ID};
use crate::shell::shape_format_pane::SHAPE_FORMAT_ITEM;
use crate::shell::sidebars::{self, SidebarSlot};
use crate::xlsx::ext::*;
use crate::xlsx::scenarios::SheetSteps;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0247_t01_print_dialog_opens_in_all_right_pane_states", t01_print_dialog_opens_in_all_right_pane_states),
        ("shell::k0247_t02_format_dialogs_open_over_ai_and_restore_pane", t02_format_dialogs_open_over_ai_and_restore_pane),
        ("shell::k0251_t03_docx_shape_right_click_switches_from_ai_and_returns", t03_docx_shape_right_click_switches_from_ai_and_returns),
        ("shell::k0251_t04_sidebar_def_all_rows_override_ai_and_restore", t04_sidebar_def_all_rows_override_ai_and_restore),
        ("shell::k0251_t05_later_panel_wins_across_all_entry_points", t05_later_panel_wins_across_all_entry_points),
        ("shell::k0251_t06_mail_merge_has_no_special_exception", t06_mail_merge_has_no_special_exception),
        ("shell::k0247_k0251_t07_untouched_state_preserved_across_switches", t07_untouched_state_preserved_across_switches),
        ("shell::k0247_k0251_t08_edge_cases_single_duplicate_child_and_narrow", t08_edge_cases_single_duplicate_child_and_narrow),
        ("shell::k0247_t12_print_works_when_focus_leaves_editor_in_right_pane", t12_print_works_when_focus_leaves_editor_in_right_pane),
        ("shell::k0247_k0251_t13_ai_title_actions_do_not_leak_to_modal_dialog", t13_ai_title_actions_do_not_leak_to_modal_dialog),
    ]
}

const FILES: [(Kind, &str, &str, &str); 3] = [
    (Kind::Document, "docx", "test/editing/docx-report.docx", "doc_print_panel"),
    (Kind::Workbook, "xlsx", "test/editing/xlsx-sales.xlsx", "xlsx_print_panel"),
    (Kind::Presentation, "pptx", "test/editing/pptx-plan.pptx", "print_panel"),
];

fn ai_title() -> String {
    crate::shell::i18n::text("sidebar.ai-assistant").to_string()
}

fn current_sidebar_title() -> String {
    LAST_SIDEBAR_TITLE.with(|t| t.borrow().clone())
}

fn install_fake_ai_connection() {
    connection::replace_vault_for_scenarios();
    connection::save(&Connection {
        id: "k0251-conn".into(),
        name: "k0251-conn".into(),
        service: Service::Compat,
        base_url: "http://127.0.0.1:9/v1".into(),
        env: None,
        status: Status::Untested,
        region: String::new(),
        api_format: Default::default(),
        reasoning: String::new(),
    });
    connection::select("k0251-conn");
}

fn open_ai_with_conversation(s: &mut Scenario) -> Vec<String> {
    install_fake_ai_connection();
    s.update(|e, w, cx| {
        if !e.ai_panel_is_open() {
            e.toggle_ai_panel(w, cx);
        }
        if e.ai_chat.messages.is_empty() {
            e.ai_chat.messages.push(ChatMsg::user("テスト質問 1".to_string()));
            e.ai_chat.messages.push(ChatMsg::assistant("テスト回答 1".to_string()));
        }
        cx.notify();
    });
    s.settle();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert!(s.with(|e, _| e.right_pane.shown && !e.dialog.active), "AI assistant right pane is shown");
    assert_eq!(current_sidebar_title(), ai_title(), "right pane title is AI assistant");
    s.with(|e, _| e.ai_chat.messages.iter().map(|m| m.text.clone()).collect())
}

fn assert_ai_shown_with_messages(s: &mut Scenario, expected: &[String], context: &str) {
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert!(s.with(|e, _| e.right_pane.shown && !e.dialog.active), "{context}: AI right pane must be visible without modal dialog");
    assert_eq!(current_sidebar_title(), ai_title(), "{context}: right pane must show AI assistant");
    let msgs: Vec<String> = s.with(|e, _| e.ai_chat.messages.iter().map(|m| m.text.clone()).collect());
    assert_eq!(msgs, expected, "{context}: AI conversation history must be preserved");
}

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
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

fn close_right_pane_by_x(s: &mut Scenario, context: &str) {
    let _probe = buttons::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert!(buttons::bounds(PANEL_CLOSE_ID).is_some(), "{context}: close button × must be drawn");
    buttons::click(s, PANEL_CLOSE_ID);
    s.settle();
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

/// T01 (K0247 R1, R2): Print dialog opens across all 3 screens in every right-pane state (none, AI, resident panel, mail merge, after × close) via both menu (`file.print`) and shortcut (`secondary-p`), and restores prior right pane on Esc.
fn t01_print_dialog_opens_in_all_right_pane_states() {
    for (kind, name, file, expected_key) in FILES {
        for entry in ["menu", "key"] {
            // (a) No right pane open.
            {
                let mut s = Scenario::open(file);
                s.size(1200., 800.);
                if entry == "menu" { s.menu("file.print"); } else { s.key("secondary-p"); }
                s.settle();
                assert!(
                    s.with(|e, _| e.dialog.active && e.dialog.key == Some(expected_key)),
                    "T01 {name} ({entry}) empty: print dialog must open, got active={} key={:?}",
                    s.with(|e, _| e.dialog.active),
                    s.with(|e, _| e.dialog.key)
                );
                s.key("escape");
                s.settle();
                assert!(s.with(|e, _| !e.dialog.active && !e.right_pane.shown), "T01 {name} ({entry}) empty: Esc closes print dialog leaving right pane closed");
            }
            // (b) AI assistant open with conversation.
            {
                let mut s = Scenario::open(file);
                s.size(1200., 800.);
                let msgs = open_ai_with_conversation(&mut s);
                if entry == "menu" { s.menu("file.print"); } else { s.key("secondary-p"); }
                s.settle();
                assert!(
                    s.with(|e, _| e.dialog.active && e.dialog.key == Some(expected_key)),
                    "T01 {name} ({entry}) over AI: print dialog ({expected_key}) must open, got active={} key={:?} title={:?}",
                    s.with(|e, _| e.dialog.active),
                    s.with(|e, _| e.dialog.key),
                    current_sidebar_title()
                );
                s.key("escape");
                s.settle();
                assert_ai_shown_with_messages(&mut s, &msgs, &format!("T01 {name} ({entry}) restore AI after print"));
            }
            // (c) Format resident panel open (find panel on all 3 screens).
            {
                let mut s = Scenario::open(file);
                s.size(1200., 800.);
                if kind == Kind::Workbook {
                    s.click_cell("A1");
                }
                s.key("secondary-f");
                s.settle();
                let before_title = current_sidebar_title();
                assert!(s.with(|e, _| e.right_pane.shown && !e.dialog.active), "T01 {name}: find panel open");
                s.key("escape");
                s.key("escape");
                s.settle();
                if entry == "menu" { s.menu("file.print"); } else { s.key("secondary-p"); }
                s.settle();
                assert!(
                    s.with(|e, _| e.dialog.active && e.dialog.key == Some(expected_key)),
                    "T01 {name} ({entry}) over find pane: print dialog ({expected_key}) must open, got active={} key={:?} title={:?}",
                    s.with(|e, _| e.dialog.active),
                    s.with(|e, _| e.dialog.key),
                    current_sidebar_title()
                );
                s.key("escape");
                s.settle();
                assert!(s.with(|e, _| !e.dialog.active && e.right_pane.shown), "T01 {name} ({entry}) over find pane: print dialog closes and right pane returns");
                assert_eq!(current_sidebar_title(), before_title, "T01 {name} ({entry}): prior find pane title restored");
            }
            // (d) Mail merge panel open (DOCX only).
            if kind == Kind::Document {
                let mut s = Scenario::open(file);
                s.size(1200., 800.);
                s.menu("docx.mail-merge");
                s.settle();
                let merge_title = current_sidebar_title();
                assert!(s.with(|e, _| e.right_pane.shown && !e.dialog.active), "T01 docx: mail merge open");
                if entry == "menu" { s.menu("file.print"); } else { s.key("secondary-p"); }
                s.settle();
                assert!(
                    s.with(|e, _| e.dialog.active && e.dialog.key == Some(expected_key)),
                    "T01 docx ({entry}) over mail merge: print dialog must open, got active={} key={:?}",
                    s.with(|e, _| e.dialog.active),
                    s.with(|e, _| e.dialog.key)
                );
                s.key("escape");
                s.settle();
                assert!(s.with(|e, _| !e.dialog.active && e.right_pane.shown), "T01 docx ({entry}): mail merge returns after print dialog closes");
                assert_eq!(current_sidebar_title(), merge_title, "T01 docx ({entry}): mail merge title preserved");
            }
            // (e) After closing a right pane by ×.
            {
                let mut s = Scenario::open(file);
                s.size(1200., 800.);
                let _ = open_ai_with_conversation(&mut s);
                close_right_pane_by_x(&mut s, &format!("T01 {name} ({entry}) close AI"));
                assert!(s.with(|e, _| !e.right_pane.shown), "T01 {name} ({entry}): right pane closed after ×");
                if entry == "menu" { s.menu("file.print"); } else { s.key("secondary-p"); }
                s.settle();
                assert!(
                    s.with(|e, _| e.dialog.active && e.dialog.key == Some(expected_key)),
                    "T01 {name} ({entry}) after × close: print dialog must open"
                );
                s.key("escape");
                s.settle();
                assert!(s.with(|e, _| !e.dialog.active && !e.right_pane.shown), "T01 {name} ({entry}) after × close: returns to closed right pane");
            }
        }
    }
}

/// T02 (K0247 R2, K0251 R4): Format modal dialogs other than Print also open over AI assistant and restore AI with its conversation on Esc.
fn t02_format_dialogs_open_over_ai_and_restore_pane() {
    // DOCX: Font, Paragraph, Cross-Reference dialogs over AI.
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        let msgs = open_ai_with_conversation(&mut s);
        for (label, open, expected_key) in [
            ("font", Box::new(|s: &mut Scenario| s.update(|e, w, cx| e.open_font_edit(w, cx))) as Box<dyn Fn(&mut Scenario)>, "font_panel"),
            ("paragraph", Box::new(|s: &mut Scenario| s.update(|e, w, cx| e.open_paragraph_edit(None, w, cx))), "paragraph_panel"),
            ("cross-ref", Box::new(|s: &mut Scenario| s.menu("docx.cross-reference.dialog")), "cross_reference_panel"),
        ] {
            open(&mut s);
            s.settle();
            assert!(
                s.with(|e, _| e.dialog.active && e.dialog.key == Some(expected_key)),
                "T02 docx {label}: dialog {expected_key} must open over AI, got active={} key={:?}",
                s.with(|e, _| e.dialog.active),
                s.with(|e, _| e.dialog.key)
            );
            s.key("escape");
            s.settle();
            assert_ai_shown_with_messages(&mut s, &msgs, &format!("T02 docx {label}: restore AI"));
        }
    }
    // XLSX: Go To and Page Setup dialogs over AI.
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        s.click_cell("A1");
        let msgs = open_ai_with_conversation(&mut s);
        for (label, cmd, expected_key) in [("goto", "edit.go-to", "goto_dialog"), ("page-setup", "file.page-setup", "page_setup_panel")] {
            s.menu(cmd);
            s.settle();
            assert!(
                s.with(|e, _| e.dialog.active && e.dialog.key == Some(expected_key)),
                "T02 xlsx {label}: dialog {expected_key} must open over AI, got active={} key={:?}",
                s.with(|e, _| e.dialog.active),
                s.with(|e, _| e.dialog.key)
            );
            s.key("escape");
            s.settle();
            assert_ai_shown_with_messages(&mut s, &msgs, &format!("T02 xlsx {label}: restore AI"));
        }
    }
    // PPTX: Presentation Properties dialog over AI.
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 800.);
        let msgs = open_ai_with_conversation(&mut s);
        s.menu("file.info");
        s.settle();
        assert!(
            s.with(|e, _| e.dialog.active && e.dialog.key == Some("presentation_properties_panel")),
            "T02 pptx properties: dialog must open over AI, got active={} key={:?}",
            s.with(|e, _| e.dialog.active),
            s.with(|e, _| e.dialog.key)
        );
        s.key("escape");
        s.settle();
        assert_ai_shown_with_messages(&mut s, &msgs, "T02 pptx properties: restore AI");
    }
}

/// T03 (K0251 R3, R4): Direct reproduction of user report (15:32): in DOCX with AI assistant open, right-clicking a figure and choosing 図形の書式設定… switches the right pane from AI to the format pane; closing it by × (or reopening AI) restores AI with its conversation intact.
fn t03_docx_shape_right_click_switches_from_ai_and_returns() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 800.);
    s.update(|e, _, cx| e.doc_insert_shape("rect", cx));
    s.settle();
    assert!(s.with(|e, _| e.shape_is_selected()), "T03: inserted shape is selected");

    let msgs = open_ai_with_conversation(&mut s);

    let entries = s.with(|e, _| e.doc_popup_entries());
    let Some(MenuEntry::Item(first)) = entries.first() else {
        panic!("T03: shape context menu must have a first item");
    };
    assert_eq!(first.id, SHAPE_FORMAT_ITEM, "T03: first context menu item is 図形の書式設定…");
    let handler = first.handler.clone().expect("T03: shape format handler");
    s.update(|e, w, cx| handler(e, w, cx));
    s.settle();
    s.update(|_, _, cx| cx.notify());
    s.settle();

    let after_title = current_sidebar_title();
    assert!(s.with(|e, _| e.right_pane.shown && !e.dialog.active), "T03: shape format pane must be shown in right pane");
    assert_ne!(after_title, ai_title(), "T03: right pane must switch away from AI assistant to shape format pane (got {after_title:?})");

    close_right_pane_by_x(&mut s, "T03 close shape format pane");
    assert_ai_shown_with_messages(&mut s, &msgs, "T03 restore AI after closing shape format pane");

    s.update(|e, w, cx| handler(e, w, cx));
    s.settle();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert_ne!(current_sidebar_title(), ai_title(), "T03: shape format pane back in front");
    s.update(|e, w, cx| e.toggle_ai_panel(w, cx));
    s.settle();
    assert_ai_shown_with_messages(&mut s, &msgs, "T03 reopen AI over shape format pane");
}

/// T04 (K0251 R3, R4, R5): Automatically iterates EVERY right-pane row of `SidebarDef` across DOCX, XLSX, PPTX: opening each row while AI assistant is open must switch the right pane away from AI, and closing it by × must bring AI back with its conversation intact.
fn t04_sidebar_def_all_rows_override_ai_and_restore() {
    let mut checked = Vec::new();
    let mut skipped_disabled = Vec::new();
    let mut failures = Vec::new();

    for (kind, name, file, _) in FILES {
        let mut s = Scenario::open(file);
        s.size(1200., 800.);
        if kind == Kind::Document {
            s.click((300., 220.));
        } else if kind == Kind::Workbook {
            s.click_cell("A1");
        }
        let defs: Vec<_> = sidebars::of(kind)
            .iter()
            .filter(|d| d.listed() && d.slot == SidebarSlot::Right && d.id != "sidebar.ai-assistant")
            .collect();
        assert!(!defs.is_empty(), "T04 {name}: must have right-pane SidebarDef entries");

        for def in defs {
            let msgs = open_ai_with_conversation(&mut s);
            let items = sidebar_items(&mut s);
            let Some(item) = items.into_iter().find(|i| i.id == def.id) else {
                failures.push(format!("{name}:{}: missing from Window > Sidebar submenu", def.id));
                continue;
            };
            if item.disabled {
                skipped_disabled.push(format!("{name}:{}", def.id));
                continue;
            }
            let Some(handler) = item.handler else {
                failures.push(format!("{name}:{}: enabled item has no handler", def.id));
                continue;
            };
            let _probe = buttons::Probe::new();
            s.update(|e, w, cx| handler(e, w, cx));
            s.settle();
            s.update(|_, _, cx| cx.notify());
            s.settle();

            let shown_title = current_sidebar_title();
            let is_dialog = s.with(|e, _| e.dialog.active);
            let pane_shown = s.with(|e, _| e.right_pane.shown);
            if !is_dialog && (!pane_shown || shown_title == ai_title()) {
                failures.push(format!(
                    "{name}:{}: opening panel over AI did not replace AI in right pane (shown={pane_shown}, title={shown_title:?})",
                    def.id
                ));
                continue;
            }

            // Modal dialogs close via Escape; modeless dialogs (e.g. Watch Window) and resident panes close via their × button (matching k0229_p02).
            if is_dialog && s.with(|e, _| e.dialog_is_modal()) {
                s.key("escape");
                s.settle();
            } else if def.id == "sidebar.notes-format" && buttons::bounds("pptx-notes-format-close").is_some() {
                buttons::click(&mut s, "pptx-notes-format-close");
                s.settle();
            } else if buttons::bounds(PANEL_CLOSE_ID).is_some() {
                buttons::click(&mut s, PANEL_CLOSE_ID);
                s.settle();
            } else {
                failures.push(format!("{name}:{}: opened panel has no × close button", def.id));
                continue;
            }

            s.update(|_, _, cx| cx.notify());
            s.settle();
            let back_title = current_sidebar_title();
            let back_shown = s.with(|e, _| e.right_pane.shown && !e.dialog.active);
            let back_msgs: Vec<String> = s.with(|e, _| e.ai_chat.messages.iter().map(|m| m.text.clone()).collect());
            if !back_shown || back_title != ai_title() || back_msgs != msgs {
                failures.push(format!(
                    "{name}:{}: closing panel did not restore AI assistant (shown={back_shown}, title={back_title:?}, msgs={back_msgs:?})",
                    def.id
                ));
                continue;
            }
            checked.push(format!("{name}:{}", def.id));
        }
    }

    eprintln!("T04 SidebarDef checked ({}): {checked:?}; disabled-without-selection ({}): {skipped_disabled:?}", checked.len(), skipped_disabled.len());
    assert!(failures.is_empty(), "T04 SidebarDef failures ({}):\n{}", failures.len(), failures.join("\n"));
    assert!(checked.len() >= 25, "T04: expected at least 25 enabled right-pane SidebarDef rows across 3 screens, got {}", checked.len());
}

/// T05 (K0251 R3, R4): Later-opened panel always wins across menus, shortcuts, right-click, and title-bar/sidebar toggles on all 3 screens.
fn t05_later_panel_wins_across_all_entry_points() {
    // DOCX
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        let msgs = open_ai_with_conversation(&mut s);
        s.key("secondary-f");
        s.settle();
        let find_title = current_sidebar_title();
        assert_ne!(find_title, ai_title(), "T05 docx: Find opened by shortcut overrides AI");

        run_sidebar_item(&mut s, "sidebar.comments");
        let comments_title = current_sidebar_title();
        assert_ne!(comments_title, find_title, "T05 docx: Comments opened by menu overrides Find");
        assert_ne!(comments_title, ai_title(), "T05 docx: Comments is not AI");

        s.update(|e, w, cx| e.toggle_ai_panel(w, cx));
        s.settle();
        assert_ai_shown_with_messages(&mut s, &msgs, "T05 docx: AI reopened over Comments");
    }
    // XLSX
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        s.click_cell("A1");
        let msgs = open_ai_with_conversation(&mut s);

        s.key("secondary-f");
        s.settle();
        let find_title = current_sidebar_title();
        assert_ne!(find_title, ai_title(), "T05 xlsx: Find overrides AI");

        run_sidebar_item(&mut s, "sidebar.names");
        let names_title = current_sidebar_title();
        assert_ne!(names_title, find_title, "T05 xlsx: Names overrides Find");

        s.menu("format.options");
        s.settle();
        let fmt_title = current_sidebar_title();
        assert_ne!(fmt_title, names_title, "T05 xlsx: Cell Format overrides Names");

        s.update(|e, w, cx| e.toggle_ai_panel(w, cx));
        s.settle();
        assert_ai_shown_with_messages(&mut s, &msgs, "T05 xlsx: AI reopened over Cell Format");
    }
    // PPTX
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 800.);
        let msgs = open_ai_with_conversation(&mut s);

        s.key("secondary-f");
        s.settle();
        let find_title = current_sidebar_title();
        assert_ne!(find_title, ai_title(), "T05 pptx: Find overrides AI");

        run_sidebar_item(&mut s, "sidebar.selection");
        let sel_title = current_sidebar_title();
        assert_ne!(sel_title, find_title, "T05 pptx: Selection pane overrides Find");

        s.menu("format.options");
        s.settle();
        let fmt_title = current_sidebar_title();
        assert_ne!(fmt_title, sel_title, "T05 pptx: Format pane overrides Selection pane");

        s.update(|e, w, cx| e.toggle_ai_panel(w, cx));
        s.settle();
        assert_ai_shown_with_messages(&mut s, &msgs, "T05 pptx: AI reopened over Format pane");
    }
}

/// T06 (K0251 R6): No special exception for Mail Merge (`merge_panel`): opening another panel pushes Mail Merge behind without discarding it, closing the other panel restores Mail Merge, and opening Mail Merge over AI pushes AI behind.
fn t06_mail_merge_has_no_special_exception() {
    // (a) Mail Merge -> Find -> close Find by × -> Mail Merge returns.
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        s.menu("docx.mail-merge");
        s.settle();
        let merge_title = current_sidebar_title();
        assert!(s.with(|e, _| e.right_pane.shown && !e.dialog.active), "T06a: mail merge open");

        s.key("secondary-f");
        s.settle();
        let find_title = current_sidebar_title();
        assert_ne!(find_title, merge_title, "T06a: Find opens in front of mail merge");

        close_right_pane_by_x(&mut s, "T06a close Find over mail merge");
        assert!(s.with(|e, _| e.right_pane.shown && !e.dialog.active), "T06a: closing Find must restore mail merge instead of closing right pane");
        assert_eq!(current_sidebar_title(), merge_title, "T06a: mail merge title restored after Find closes");
    }
    // (b) AI (with conversation) -> Mail Merge -> close Mail Merge by × -> AI returns with conversation.
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        let msgs = open_ai_with_conversation(&mut s);

        s.menu("docx.mail-merge");
        s.settle();
        let merge_title = current_sidebar_title();
        assert_ne!(merge_title, ai_title(), "T06b: mail merge opened later overrides AI");

        close_right_pane_by_x(&mut s, "T06b close mail merge over AI");
        assert_ai_shown_with_messages(&mut s, &msgs, "T06b: closing mail merge restores AI with conversation");
    }
    // (c) Mail Merge -> Cross-Reference modal dialog -> Esc -> Mail Merge returns (#204 compatibility under unified rule).
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        s.menu("docx.mail-merge");
        s.settle();
        let merge_title = current_sidebar_title();

        s.menu("docx.cross-reference.dialog");
        s.settle();
        assert_eq!(s.with(|e, _| e.dialog.key), Some("cross_reference_panel"), "T06c: cross-reference dialog opens over mail merge");
        s.key("escape");
        s.settle();
        assert!(s.with(|e, _| !e.dialog.active && e.right_pane.shown), "T06c: closing cross-reference dialog returns to mail merge");
        assert_eq!(current_sidebar_title(), merge_title, "T06c: mail merge restored after modal dialog closes");
    }
}

/// T07 (K0247/K0251 R8 — mandatory untouched-state check): Switching right panes and opening/closing Print dialog preserves AI conversation, find input drafts across all 3 screens, document clean state (`!is_dirty()`), and undo count (`0`).
fn t07_untouched_state_preserved_across_switches() {
    for (kind, name, file, expected_print_key) in FILES {
        let mut s = Scenario::open(file);
        s.size(1200., 800.);
        if kind == Kind::Workbook {
            s.click_cell("A1");
        }
        assert!(!s.with(|e, _| e.is_dirty()), "T07 {name}: starts clean");
        assert_eq!(s.with(|e, _| e.document.undo_len()), 0, "T07 {name}: starts with 0 undo steps");

        let _ = open_ai_with_conversation(&mut s);
        s.update(|e, _, cx| {
            e.ai_chat.messages.push(ChatMsg::user("追加質問 2".to_string()));
            e.ai_chat.messages.push(ChatMsg::assistant("追加回答 2".to_string()));
            cx.notify();
        });
        s.settle();
        let expected_msgs: Vec<String> = s.with(|e, _| e.ai_chat.messages.iter().map(|m| m.text.clone()).collect());
        assert_eq!(expected_msgs.len(), 4);

        s.key("secondary-f");
        s.type_text("テスト検索");
        s.settle();
        let read_find_query = |s: &mut Scenario| -> String {
            s.update(|e, _, cx| {
                let q = match kind {
                    Kind::Document => e.doc_state().and_then(|d| d.find.as_ref()).map(|f| f.query.clone()),
                    Kind::Workbook => e.sheet_state().and_then(|st| st.find.as_ref()).map(|f| f.query.clone()),
                    Kind::Presentation => e.shape_edit.find.as_ref().map(|f| f.query.clone()),
                    _ => None,
                };
                q.map(|input| input.read(cx).value().to_string()).unwrap_or_default()
            })
        };
        assert_eq!(read_find_query(&mut s), "テスト検索", "T07 {name}: find draft typed");

        s.menu("file.print");
        s.settle();
        assert_eq!(s.with(|e, _| e.dialog.key), Some(expected_print_key), "T07 {name}: print dialog opens over Find");
        s.key("escape");
        s.settle();
        assert_eq!(read_find_query(&mut s), "テスト検索", "T07 {name}: find draft preserved after print dialog");

        s.update(|e, w, cx| e.toggle_ai_panel(w, cx));
        s.settle();
        assert_ai_shown_with_messages(&mut s, &expected_msgs, &format!("T07 {name}: AI reopened with 4 messages"));
        close_right_pane_by_x(&mut s, &format!("T07 {name} close AI"));
        assert_eq!(read_find_query(&mut s), "テスト検索", "T07 {name}: find draft preserved after returning from AI");

        assert!(!s.with(|e, _| e.is_dirty()), "T07 {name}: document remains clean");
        assert_eq!(s.with(|e, _| e.document.undo_len()), 0, "T07 {name}: undo count remains 0");
    }
}

/// T08 (K0247/K0251 R9 — mandatory edge cases): Single panel closes completely; reopening the same panel twice does not duplicate the stack; child dialog over Print dialog over AI returns step-by-step via Esc; narrow window (480x620) works cleanly.
fn t08_edge_cases_single_duplicate_child_and_narrow() {
    // (a) Single panel open -> × closes right pane completely.
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        s.key("secondary-f");
        s.settle();
        assert!(s.with(|e, _| e.right_pane.shown));
        close_right_pane_by_x(&mut s, "T08a close single panel");
        assert!(s.with(|e, _| !e.right_pane.shown && !e.sidebar_open), "T08a: single panel closed completely by ×");
    }
    // (b) Opening the same panel twice in a row does not create duplicate stack entries.
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        let msgs = open_ai_with_conversation(&mut s);
        s.menu("edit.find-replace");
        s.settle();
        let find_title = current_sidebar_title();
        assert_ne!(find_title, ai_title(), "T08b: Find opened once over AI");
        s.menu("edit.find-replace");
        s.settle();
        assert_eq!(current_sidebar_title(), find_title, "T08b: opening Find a second time keeps Find in front");
        close_right_pane_by_x(&mut s, "T08b single × after duplicate open");
        assert_ai_shown_with_messages(&mut s, &msgs, "T08b: one × returns directly to AI (no duplicate Find)");
    }
    // (c) Child dialog opened from Print dialog while AI assistant is open (DOCX: Print -> CMYK profile chooser -> Esc -> Print -> Esc -> AI).
    {
        let mut s = Scenario::open("test/benchmark/securities-registration-statement.docx");
        s.size(1200., 800.);
        let msgs = open_ai_with_conversation(&mut s);
        s.menu("file.print");
        s.settle();
        assert!(s.with(|e, _| e.dialog.active && e.dialog.key == Some("doc_print_panel")), "T08c: print dialog opens over AI");

        s.update(|e, w, cx| e.open_cmyk_profile_chooser(w, cx));
        s.settle();
        assert!(s.with(|e, _| e.dialog_is_child()), "T08c: CMYK profile chooser is child of print dialog");

        s.key("escape");
        s.settle();
        assert!(s.with(|e, _| !e.dialog_is_child() && e.dialog.active && e.dialog.key == Some("doc_print_panel")), "T08c: first Esc closes child only, returning to print dialog");

        s.key("escape");
        s.settle();
        assert_ai_shown_with_messages(&mut s, &msgs, "T08c: second Esc closes print dialog and restores AI assistant");
    }
    // (d) Narrow window (480x620, K0061): AI -> Find -> Print -> Esc -> Find -> × -> AI.
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(480., 620.);
        let msgs = open_ai_with_conversation(&mut s);
        s.menu("edit.find-replace");
        s.settle();
        let find_title = current_sidebar_title();
        assert_ne!(find_title, ai_title(), "T08d narrow: Find overrides AI");
        s.menu("file.print");
        s.settle();
        assert_eq!(s.with(|e, _| e.dialog.key), Some("doc_print_panel"), "T08d narrow: print dialog opens over Find");
        s.key("escape");
        s.settle();
        assert_eq!(current_sidebar_title(), find_title, "T08d narrow: Find returns after print Esc");
        close_right_pane_by_x(&mut s, "T08d narrow close Find");
        assert_ai_shown_with_messages(&mut s, &msgs, "T08d narrow: AI returns with conversation");
    }
}

/// T12 (K0247 R1, R11 — Bug A regression): Across DOCX, XLSX, PPTX, right after opening "図形の書式設定…",
/// while a right-pane input is focused, and when the window is unfocused (blurred outside `BaseEditor`),
/// both the `Print` action (macOS `NSMenu`「ファイル > 印刷…」path) and `secondary-p` (`⌘P`/`Ctrl+P`)
/// must open the print dialog (never hijacked by `StartNewPresentation`), and `Esc` must return to the
/// shape format pane. Meanwhile the Start window keeps `secondary-p` / `StartNewPresentation` working.
fn t12_print_works_when_focus_leaves_editor_in_right_pane() {
    let assert_print_cycle = |s: &mut Scenario, expected_kind: Kind, expected_print_key: &str, expected_pane_title: &str, label: &str| {
        for entry in ["action", "key"] {
            let win_available = s.update(|_, w, cx| w.is_action_available(&Print, cx));
            let app_available = s.with_app(|cx| cx.is_action_available(&Print));
            assert!(win_available && app_available, "T12 {label} ({entry}): Print action must be available (window={win_available}, app/NSMenu={app_available})");

            if entry == "action" {
                s.with_app(|cx| cx.dispatch_action(&Print));
            } else {
                s.key("secondary-p");
            }
            s.settle();

            assert!(
                s.with(|e, _| e.dialog.active && e.dialog.key == Some(expected_print_key)),
                "T12 {label} ({entry}): print dialog {expected_print_key} must open, got active={} key={:?} kind={:?} windows={}",
                s.with(|e, _| e.dialog.active),
                s.with(|e, _| e.dialog.key),
                s.with(|e, _| e.kind()),
                s.window_count(),
            );
            assert_eq!(s.window_count(), 1, "T12 {label} ({entry}): must not open a new presentation window");
            assert_eq!(s.with(|e, _| e.kind()), expected_kind, "T12 {label} ({entry}): document kind must remain unchanged");

            s.key("escape");
            s.settle();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            assert!(
                s.with(|e, _| !e.dialog.active && e.right_pane.shown),
                "T12 {label} ({entry}): Esc closes print dialog and returns to right pane"
            );
            assert_eq!(
                current_sidebar_title(),
                expected_pane_title,
                "T12 {label} ({entry}): Esc restores shape format right pane"
            );
        }
    };

    // Helper: focus a right-pane input field (if present), blur the window, and focus an unmounted handle, then check Print.
    let check_all_focus_states = |s: &mut Scenario, kind: Kind, name: &str, print_key: &str, pane_title: &str| {
        // (1) Immediately after opening shape format pane (without clicking back to body).
        assert_print_cycle(s, kind, print_key, pane_title, &format!("{name} immediate-after-shape-format"));

        // (2) Focus moved into a right-pane text input.
        let right_input = s.update(|_, _, cx| buttons::inputs(cx).into_iter().next());
        if let Some(input) = right_input {
            s.update(|_, w, cx| input.read(cx).focus_handle(cx).focus(w, cx));
            s.settle();
            assert_print_cycle(s, kind, print_key, pane_title, &format!("{name} right-pane-input-focused"));
        }

        // (3) Window explicitly blurred (focus leaves BaseEditor / unfocused state).
        s.update(|_, w, cx| w.blur(cx));
        s.settle();
        assert_print_cycle(s, kind, print_key, pane_title, &format!("{name} window-blurred"));

        // (4) Orphaned/unmounted FocusHandle (simulates a panel focusing a handle that is never rendered).
        let orphan = s.update(|_, _, cx| cx.focus_handle());
        s.update(|_, w, cx| orphan.focus(w, cx));
        s.settle();
        assert_print_cycle(s, kind, print_key, pane_title, &format!("{name} orphan-unmounted-focus"));
    };

    // DOCX: insert shape -> open "図形の書式設定…" via context menu entry (direct reproduction of Bug A).
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 800.);
        s.update(|_, w, _| w.activate_window());
        s.update(|e, _, cx| e.doc_insert_shape("rect", cx));
        s.settle();
        let entries = s.with(|e, _| e.doc_popup_entries());
        let Some(MenuEntry::Item(first)) = entries.first() else {
            panic!("T12 docx: shape context menu must have a first item");
        };
        assert_eq!(first.id, SHAPE_FORMAT_ITEM);
        let handler = first.handler.clone().expect("T12 docx: shape format handler");
        s.update(|e, w, cx| handler(e, w, cx));
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let pane_title = current_sidebar_title();
        assert!(s.with(|e, _| e.right_pane.shown && !e.dialog.active) && !pane_title.is_empty(), "T12 docx: shape format pane open");

        // Verify StartNewPresentation has no keybinding competing with Print on NSMenu (macOS ⌘P collision).
        let sec_p = gpui_kit::Keystroke::parse(if cfg!(target_os = "macos") { "cmd-p" } else { "ctrl-p" }).unwrap();
        let bound_to_start_pres = s.with_app(|cx| {
            cx.all_bindings_for_input(&[sec_p]).iter().any(|b| b.action().type_id() == std::any::TypeId::of::<StartNewPresentation>())
        });
        assert!(
            !bound_to_start_pres,
            "T12: StartNewPresentation (which is in macOS NSMenu above Print) must not hold a keybinding that hijacks ⌘P"
        );

        check_all_focus_states(&mut s, Kind::Document, "docx", "doc_print_panel", &pane_title);
    }

    // XLSX: insert shape -> select it -> open "図形の書式設定…".
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 800.);
        s.update(|_, w, _| w.activate_window());
        s.click_cell("A1");
        s.update(|e, _, cx| {
            e.insert_sheet_shape("rect", cx);
        });
        s.settle();
        assert!(s.with(|e, _| e.selected_sheet_shape().is_some()), "T12 xlsx: inserted shape selected");
        s.update(|e, w, cx| e.open_sheet_frame_panel(w, cx));
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let pane_title = current_sidebar_title();
        assert!(s.with(|e, _| e.right_pane.shown && !e.dialog.active) && !pane_title.is_empty(), "T12 xlsx: shape format pane open");
        check_all_focus_states(&mut s, Kind::Workbook, "xlsx", "xlsx_print_panel", &pane_title);
    }

    // PPTX: select shape on slide -> open "図形の書式設定…".
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 800.);
        s.update(|_, w, _| w.activate_window());
        s.click_shape(0);
        s.settle();
        s.menu("format.options");
        s.settle();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let pane_title = current_sidebar_title();
        assert!(s.with(|e, _| e.right_pane.shown && !e.dialog.active) && !pane_title.is_empty(), "T12 pptx: shape format pane open");
        check_all_focus_states(&mut s, Kind::Presentation, "pptx", "print_panel", &pane_title);
    }

    // Untouched state: Start window still creates a new presentation via secondary-p and StartNewPresentation action.
    {
        let mut s = Scenario::start_view();
        s.size(1200., 800.);
        s.update(|_, w, _| w.activate_window());
        s.key("secondary-p");
        s.settle();
        assert!(
            s.with(|e, _| e.has_document && e.kind() == Kind::Presentation),
            "T12 start view: secondary-p must still create a new presentation"
        );
    }
    {
        let mut s = Scenario::start_view();
        s.size(1200., 800.);
        s.update(|_, w, _| w.activate_window());
        s.with_app(|cx| cx.dispatch_action(&StartNewPresentation));
        s.settle();
        assert!(
            s.with(|e, _| e.has_document && e.kind() == Kind::Presentation),
            "T12 start view: StartNewPresentation action (NSMenu) must still create a new presentation"
        );
    }
}

/// T13 (K0247/K0251 R2, R12 — Bug B regression): While AI assistant is open in the right pane,
/// opening any foreground modal dialog (print dialog across 3 screens, format modal, settings dialog,
/// or 2-level child modal) must NOT leak AI's title-bar action (`ai-panel-new-session`) into the
/// foreground modal's title bar. It must remain on the background AI pane and work after Esc closes the modal.
fn t13_ai_title_actions_do_not_leak_to_modal_dialog() {
    const NEW_SESSION_ID: &str = "ai-panel-new-session";

    let assert_new_session_stays_on_ai_pane = |s: &mut Scenario, context: &str| {
        let _probe = buttons::Probe::new();
        s.update(|_, _, cx| cx.notify());
        s.settle();

        let modal_bounds = s.with(|e, _| e.dialog.bounds).unwrap_or_else(|| panic!("T13 {context}: foreground modal bounds must be recorded"));
        let sidebar_width = s.with(|e, _| e.sidebar_width);
        let btn_bounds = buttons::bounds(NEW_SESSION_ID)
            .unwrap_or_else(|| panic!("T13 {context}: {NEW_SESSION_ID} must remain painted on the background AI right pane"));

        let center = btn_bounds.center();
        let in_modal_title_bar = center.x >= modal_bounds.origin.x
            && center.x <= modal_bounds.origin.x + modal_bounds.size.width
            && center.y >= modal_bounds.origin.y
            && center.y <= modal_bounds.origin.y + px(56.0);
        assert!(
            !in_modal_title_bar,
            "T13 {context}: {NEW_SESSION_ID} leaked into foreground modal title bar! btn={btn_bounds:?} modal={modal_bounds:?}"
        );
        let right_pane_left = px(1200.0 - sidebar_width - 4.0);
        assert!(
            center.x >= right_pane_left,
            "T13 {context}: {NEW_SESSION_ID} must stay inside background AI right pane (x >= {right_pane_left:?}), got btn={btn_bounds:?} modal={modal_bounds:?}"
        );
    };

    for (kind, name, file, expected_print_key) in FILES {
        let mut s = Scenario::open(file);
        s.size(1200., 800.);
        if kind == Kind::Workbook {
            s.click_cell("A1");
        }

        // Edge case: with AI closed, opening print dialog must not paint ai-panel-new-session anywhere.
        {
            let _probe = buttons::Probe::new();
            s.menu("file.print");
            s.settle();
            assert_eq!(s.with(|e, _| e.dialog.key), Some(expected_print_key), "T13 {name} AI-closed: print dialog opens");
            assert!(
                buttons::bounds(NEW_SESSION_ID).is_none(),
                "T13 {name} AI-closed: {NEW_SESSION_ID} must not be drawn when AI assistant is closed"
            );
            s.key("escape");
            s.settle();
        }

        let msgs = open_ai_with_conversation(&mut s);

        // (1) Print dialog over AI.
        s.menu("file.print");
        s.settle();
        assert_eq!(s.with(|e, _| e.dialog.key), Some(expected_print_key), "T13 {name} print: modal opens over AI");
        assert_new_session_stays_on_ai_pane(&mut s, &format!("{name} print dialog"));
        s.key("escape");
        s.settle();
        assert_ai_shown_with_messages(&mut s, &msgs, &format!("T13 {name} after print Esc"));

        // (2) Representative format modal over AI.
        let (fmt_label, expected_fmt_key) = match kind {
            Kind::Document => {
                s.update(|e, w, cx| e.open_font_edit(w, cx));
                ("font", "font_panel")
            }
            Kind::Workbook => {
                s.menu("file.page-setup");
                ("page-setup", "page_setup_panel")
            }
            Kind::Presentation => {
                s.menu("file.info");
                ("properties", "presentation_properties_panel")
            }
            _ => unreachable!(),
        };
        s.settle();
        assert_eq!(s.with(|e, _| e.dialog.key), Some(expected_fmt_key), "T13 {name} {fmt_label}: modal opens over AI");
        assert_new_session_stays_on_ai_pane(&mut s, &format!("{name} {fmt_label} modal"));
        s.key("escape");
        s.settle();
        assert_ai_shown_with_messages(&mut s, &msgs, &format!("T13 {name} after {fmt_label} Esc"));

        // (3) Shell settings dialog over AI.
        s.update(|e, w, cx| e.open_settings(0, w, cx));
        s.settle();
        assert!(s.with(|e, _| e.dialog.active), "T13 {name} settings: modal opens over AI");
        assert_new_session_stays_on_ai_pane(&mut s, &format!("{name} settings dialog"));
        s.key("escape");
        s.settle();
        assert_ai_shown_with_messages(&mut s, &msgs, &format!("T13 {name} after settings Esc"));

        // Document remains clean after all modal open/close cycles.
        assert!(!s.with(|e, _| e.is_dirty()), "T13 {name}: document remains clean");

        // After modals close, ai-panel-new-session is painted on AI title bar and clicking it starts a new session.
        {
            let _probe = buttons::Probe::new();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            assert!(buttons::bounds(NEW_SESSION_ID).is_some(), "T13 {name}: {NEW_SESSION_ID} painted on AI title bar after modal closes");
            buttons::click(&mut s, NEW_SESSION_ID);
            s.settle();
            assert!(s.with(|e, _| e.ai_chat.messages.is_empty()), "T13 {name}: clicking {NEW_SESSION_ID} starts a new session");
        }
    }

    // (4) Two-level child modal over AI (DOCX: AI -> Print -> CMYK profile chooser -> Esc -> Esc -> AI).
    {
        let mut s = Scenario::open("test/benchmark/securities-registration-statement.docx");
        s.size(1200., 800.);
        let msgs = open_ai_with_conversation(&mut s);

        s.menu("file.print");
        s.settle();
        assert_eq!(s.with(|e, _| e.dialog.key), Some("doc_print_panel"));
        assert_new_session_stays_on_ai_pane(&mut s, "docx 2-level parent print");

        s.update(|e, w, cx| e.open_cmyk_profile_chooser(w, cx));
        s.settle();
        assert!(s.with(|e, _| e.dialog_is_child()), "T13 2-level: child modal open");
        assert_new_session_stays_on_ai_pane(&mut s, "docx 2-level child cmyk");

        s.key("escape");
        s.settle();
        assert_eq!(s.with(|e, _| e.dialog.key), Some("doc_print_panel"));
        assert_new_session_stays_on_ai_pane(&mut s, "docx 2-level back to parent print");

        s.key("escape");
        s.settle();
        assert_ai_shown_with_messages(&mut s, &msgs, "T13 2-level: back to AI with conversation intact");
    }
}
