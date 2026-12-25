// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0283 T01 (`tasks/doc/test-design/K0283-menu-layout.md`): every table of the menu layout, written out line by line, is the golden
//! `k0283-menu-layout-golden.tsv` made from the tables of 2026-12-19 (`menu_layout_data.rs` as it was, before the move to
//! `menu-layout/*.tsv`). Moving the tables (the design's section 5, steps 1, 2, 3 and 5) must not change one line: the screens' menus,
//! the coloured tabs, the bars of the drawing, the Draw button and the right-click menus, with their ids, nesting, separators and
//! planned lines. Only step 4 (the places the user decides) changes the golden, in the same commit as the TSV, written again with
//! `IBIS_K0283_WRITE_GOLDEN=1`.
use crate::menu_layout::{self, BarSlot, ContextSpec, LayoutItem, MenuSpec, ScreenMenus};

const GOLDEN: &str = "src/tests/k0283-menu-layout-golden.tsv";

fn kind_of(item: &LayoutItem) -> (&'static str, String, String) {
    match item {
        LayoutItem::Cmd(id) => ("cmd", id.to_string(), String::new()),
        LayoutItem::CmdAs { id, label_key } => ("cmd-as", id.to_string(), label_key.to_string()),
        LayoutItem::Sep => ("sep", String::new(), String::new()),
        LayoutItem::Sub { id, label_key, dynamic, .. } => (if *dynamic { "sub-dynamic" } else { "sub" }, id.unwrap_or("").to_string(), label_key.to_string()),
        LayoutItem::Dynamic(kind) => ("dynamic", match kind {
            menu_layout::DynamicKind::OpenWindows => "OpenWindows".to_string(),
            menu_layout::DynamicKind::Sidebars => "Sidebars".to_string(),
        }, String::new()),
        LayoutItem::Planned { key } => ("planned", String::new(), key.to_string()),
        LayoutItem::CmdOrPlanned { id, key } => ("cmd-or-planned", id.to_string(), key.to_string()),
    }
}

/// One line for each item: table, menu, path of the submenus (their words' keys, `/`), the line's number in its menu, kind, id, words' key.
// limit-ok: walks the layout tables of the program's own code (a few levels), not data of a file
fn walk(out: &mut Vec<String>, table: &str, menu: &str, path: &str, items: &[LayoutItem]) {
    for (n, item) in items.iter().enumerate() {
        let (kind, id, key) = kind_of(item);
        out.push(format!("{table}\t{menu}\t{path}\t{n}\t{kind}\t{id}\t{key}"));
        if let LayoutItem::Sub { label_key, items, .. } = item {
            let inner = if path.is_empty() { label_key.to_string() } else { format!("{path}/{label_key}") };
            walk(out, table, menu, &inner, items);
        }
    }
}

fn screen(out: &mut Vec<String>, name: &str, screen: &ScreenMenus) {
    for (n, MenuSpec { id, items }) in screen.menus.iter().enumerate() {
        out.push(format!("{name}\t{id:?}\t\t{n}\tmenu\t\t"));
        walk(out, name, &format!("{id:?}"), "", items);
    }
    for (n, ContextSpec { id, items }) in screen.contexts.iter().enumerate() {
        out.push(format!("{name}\tctx:{id:?}\t\t{n}\tcontext\t\t"));
        walk(out, name, &format!("ctx:{id:?}"), "", items);
    }
    if let Some(bar) = screen.bar {
        slots(out, &format!("{name}.bar"), bar);
    }
}

fn slots(out: &mut Vec<String>, name: &str, bar: &[BarSlot]) {
    for (n, BarSlot { id, extra, before }) in bar.iter().enumerate() {
        out.push(format!("{name}\t{id:?}\t\t{n}\tslot\t{before}\t"));
        walk(out, name, &format!("{id:?}"), "", extra);
    }
}

/// Every table of the layout, in a fixed order.
fn dump() -> Vec<String> {
    let mut out = vec!["table\tmenu\tpath\tn\tkind\tid\tkey".to_string()];
    screen(&mut out, "doc", &menu_layout::DOCUMENT_MENUS);
    screen(&mut out, "sheet", &menu_layout::SHEET_MENUS);
    screen(&mut out, "slide", &menu_layout::SLIDE_MENUS);
    screen(&mut out, "pdf", &menu_layout::PDF_MENUS);
    screen(&mut out, "drawing", &menu_layout::DRAWING_MENUS);
    slots(&mut out, "visio-in-pdf.bar", menu_layout::DRAWING_BAR);
    walk(&mut out, "title:Draw", "Draw", "", menu_layout::DRAW_MENU);
    walk(&mut out, "popup:doc-body", "-", "", menu_layout::DOC_BODY_POPUP);
    walk(&mut out, "popup:doc-body-table-first", "-", "", menu_layout::DOC_BODY_POPUP_TABLE_FIRST);
    walk(&mut out, "popup:doc-body-table", "-", "", menu_layout::DOC_BODY_POPUP_TABLE);
    walk(&mut out, "popup:doc-body-picture", "-", "", menu_layout::DOC_BODY_POPUP_PICTURE);
    walk(&mut out, "popup:ruby-preview-base", "-", "", menu_layout::RUBY_PREVIEW_BASE_POPUP);
    walk(&mut out, "popup:ruby-preview-ruby", "-", "", menu_layout::RUBY_PREVIEW_RUBY_POPUP);
    out
}

/// T01: the layout is, line for line, the golden of 2026-12-19.
#[test]
fn k0283_t01_layout_tables_are_the_golden_line_for_line() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN);
    let now = dump().join("\n") + "\n";
    if std::env::var_os("IBIS_K0283_WRITE_GOLDEN").is_some() {
        std::fs::write(&path, &now).unwrap();
        return;
    }
    let golden = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).replace("\r\n", "\n");
    let (g, n): (Vec<&str>, Vec<&str>) = (golden.lines().collect(), now.lines().collect());
    let mut diffs = Vec::new();
    for i in 0..g.len().max(n.len()) {
        let (a, b) = (g.get(i).copied().unwrap_or("<none>"), n.get(i).copied().unwrap_or("<none>"));
        if a != b {
            diffs.push(format!("line {}:\n  golden: {a}\n  now:    {b}", i + 1));
        }
    }
    assert!(diffs.is_empty(), "{} lines of the menu layout differ from {GOLDEN} ({} golden, {} now); the first:\n{}", diffs.len(), g.len(), n.len(), diffs.iter().take(10).cloned().collect::<Vec<_>>().join("\n"));
}

/// T01 (the golden's own check): it has every screen and every table, so that a table left out of `dump` would be seen.
#[test]
fn k0283_t01b_the_golden_has_every_table() {
    let lines = dump();
    for table in ["doc", "sheet", "slide", "pdf", "drawing", "drawing.bar", "visio-in-pdf.bar", "title:Draw", "popup:doc-body", "popup:doc-body-table-first", "popup:doc-body-table", "popup:doc-body-picture", "popup:ruby-preview-base", "popup:ruby-preview-ruby"] {
        assert!(lines.iter().any(|l| l.split('\t').next() == Some(table)), "no line of {table}");
    }
    for kind in ["cmd", "cmd-as", "sep", "sub", "dynamic", "planned", "cmd-or-planned", "context", "slot"] {
        assert!(lines.iter().any(|l| l.split('\t').nth(4) == Some(kind)), "no line of the kind {kind}");
    }
}
