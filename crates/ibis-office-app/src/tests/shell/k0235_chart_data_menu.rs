// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0235: graph right-click "データの編集…" (single row in PPTX; added to DOCX opening the same modal dialog;
//! uneditable charts disabled consistently in both screens; legacy quick chart-data id removed and migrated).
//! Design: `tasks/doc/test-design/K0235.md` (T1-T12).

use ibis_doc_model::{Block, FlowDocument, FlowPos, FlowRunKind, FloatingAnchor, Shape, ShapeKind};
use ibis_office_docx::scenarios::DocSteps;

use crate::shell::chrome::{MenuEntry, MenuId, MenuItem};
use crate::shell::scenario::{Scenario, find_item, repo_root};

const OLD_ID: &str = concat!("pptx.chart.data-", "quick");
const NEW_ID: &str = "pptx.chart.data";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0235_t1_pptx_single_edit_data_menu", t1_pptx_single_edit_data_menu),
        ("shell::k0235_t2_docx_inline_and_floating_chart_context_menu", t2_docx_inline_and_floating_chart_context_menu),
        ("shell::k0235_t3_t4_same_dialog_and_edit_undo_roundtrip", t3_t4_same_dialog_and_edit_undo_roundtrip),
        ("shell::k0235_t5_no_data_quick_and_settings_migration", t5_no_data_quick_and_settings_migration),
        ("shell::k0235_t6_uneditable_charts_disabled_both_screens", t6_uneditable_charts_disabled_both_screens),
        ("shell::k0235_t7_non_chart_and_multi_select_no_edit_data", t7_non_chart_and_multi_select_no_edit_data),
        ("shell::k0235_t8_t10_unselected_right_click_and_long_press", t8_t10_unselected_right_click_and_long_press),
        ("shell::k0235_t9_web_open_keeps_source_for_chart_data", t9_web_open_keeps_source_for_chart_data),
        ("shell::k0235_t12_xlsx_chart_unchanged", t12_xlsx_chart_unchanged),
    ]
}

fn flat_items(entries: &[MenuEntry], out: &mut Vec<MenuItem>) {
    for entry in entries {
        match entry {
            MenuEntry::Item(i) => out.push(i.clone()),
            MenuEntry::Submenu(s) => flat_items(&s.items, out),
            _ => {}
        }
    }
}

fn entry_ids(entries: &[MenuEntry]) -> Vec<&'static str> {
    entries
        .iter()
        .filter_map(|e| match e {
            MenuEntry::Item(i) => Some(i.id),
            MenuEntry::Submenu(s) => Some(s.id),
            _ => None,
        })
        .collect()
}

fn count_id(entries: &[MenuEntry], id: &str) -> usize {
    let mut items = Vec::new();
    flat_items(entries, &mut items);
    items.iter().filter(|i| i.id == id).count()
}

fn first_doc_chart(flow: &FlowDocument) -> Option<(FlowPos, Shape)> {
    fn walk(blocks: &[Block]) -> Option<(FlowPos, Shape)> {
        for block in blocks {
            match block {
                Block::Paragraph(p) => {
                    let mut off = 0;
                    for r in &p.runs {
                        if let FlowRunKind::Shape(sh) = &r.kind && matches!(sh.kind, ShapeKind::Chart(_)) {
                            return Some((FlowPos::new(p.id, off), (**sh).clone()));
                        }
                        off += r.len();
                    }
                }
                Block::Table(t) => {
                    for row in &t.rows {
                        for cell in &row.cells {
                            if let Some(found) = walk(&cell.blocks) {
                                return Some(found);
                            }
                        }
                    }
                }
            }
        }
        None
    }
    walk(&flow.body)
}

fn first_doc_paragraph_with_text(flow: &FlowDocument) -> u32 {
    flow.body
        .iter()
        .find_map(|b| match b {
            Block::Paragraph(p) if !p.runs.is_empty() => Some(p.id),
            _ => None,
        })
        .expect("a paragraph")
}

fn doc_chart_window_center(s: &mut Scenario, at: FlowPos) -> (f32, f32) {
    use crate::docx::ext::*;
    s.with(|e, _| {
        let (page, (x, y, w, h), _) = e.floating_text_box_frame_of(at).expect("chart frame laid out");
        let (origin, k) = e.page_origin(page).expect("page origin");
        (f32::from(origin.x) + (x + w * 0.5) * k, f32::from(origin.y) + (y + h * 0.5) * k)
    })
}

fn pptx_grid_snapshot(s: &mut Scenario) -> (bool, Option<&'static str>, Vec<(u32, u32, String)>, usize) {
    s.with(|e, cx| {
        let dialog_active = e.dialog.active;
        let dialog_key = e.dialog.key;
        let open = e.chart_data_window().expect("chart data window");
        let view = open.view.read(cx);
        let sheet = view.current_sheet().expect("grid sheet").1;
        let mut cells = Vec::new();
        for r in 0..8 {
            for c in 0..6 {
                if let Some(cell) = sheet.cell(r, c) {
                    let text = if !cell.text.is_empty() {
                        cell.text.clone()
                    } else {
                        match &cell.value {
                            ibis_doc_model::CellValue::Number(n) => format!("{n}"),
                            ibis_doc_model::CellValue::Text(t) => t.clone(),
                            _ => String::new(),
                        }
                    };
                    if !text.is_empty() {
                        cells.push((r, c, text));
                    }
                }
            }
        }
        let ranges = view.chart_ranges.as_ref().map_or(0, Vec::len);
        (dialog_active, dialog_key, cells, ranges)
    })
}

/// T1 (RK1, §6): PPTX chart right-click and Format menu show exactly one `pptx.chart.data` item and zero `-quick`.
fn t1_pptx_single_edit_data_menu() {
    use crate::pptx::ext::*;
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    let (page, shape_idx) = s
        .with(|e, _| {
            e.presentation().slides.iter().enumerate().find_map(|(i, sl)| {
                sl.shapes.iter().position(|sh| matches!(sh.kind, ShapeKind::Chart(_))).map(|j| (i, j))
            })
        })
        .expect("a slide with a chart");
    s.page(page + 1);
    s.click_shape(shape_idx);

    let entries = s.with(|e, _| e.shape_context_menu_entries());
    assert_eq!(count_id(&entries, NEW_ID), 1, "exactly one pptx.chart.data in right-click menu");
    assert_eq!(count_id(&entries, OLD_ID), 0, "no legacy quick id in right-click menu");
    let item = find_item(&entries, NEW_ID).expect("pptx.chart.data present");
    assert!(item.enabled(), "pptx.chart.data enabled on normal chart");
    assert_eq!(item.label.as_ref(), crate::shell::i18n::text(NEW_ID).as_ref());

    // Neighboring chart items remain in order.
    let ids = entry_ids(&entries);
    let pos_data = ids.iter().position(|&id| id == NEW_ID).expect("data pos");
    let pos_type = ids.iter().position(|&id| id == "pptx.chrome.change-chart-type").expect("type pos");
    assert!(pos_data < pos_type, "pptx.chart.data stays right before change-chart-type: {ids:?}");

    // Format menu and entire menu bar also have exactly one pptx.chart.data and zero -quick.
    let menus = s.with(|e, _| e.menu_bar_menus());
    let format_entries = menus.menus.iter().find(|(id, _)| *id == MenuId::Format).map(|(_, e)| e.as_slice()).unwrap_or(&[]);
    assert_eq!(count_id(format_entries, OLD_ID), 0, "no -quick in Format menu");
    let all_entries: Vec<MenuEntry> = menus.menus.iter().flat_map(|(_, e)| e.iter().cloned()).collect();
    assert_eq!(count_id(&all_entries, OLD_ID), 0, "no -quick anywhere in menu bar");
    assert_eq!(s.menu_state(NEW_ID).map(|(en, _)| en), Some(true), "pptx.chart.data enabled in menu bar");
    assert_eq!(s.menu_state(OLD_ID), None, "old id absent from menu bar");
}

/// T2 (RK2, §6, §7): DOCX inline chart, floating chart, and chart in table cell all show `pptx.chart.data`
/// in right-click menu and open the modal dialog; non-chart menu items remain unchanged.
fn t2_docx_inline_and_floating_chart_context_menu() {
    use crate::docx::ext::*;
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let para = first_doc_paragraph_with_text(&s.document());

    // Baseline body popup entries on plain text.
    s.click_text(FlowPos::new(para, 0));
    let baseline_ids = entry_ids(&s.with(|e, _| e.doc_popup_entries()));
    assert!(!baseline_ids.contains(&NEW_ID), "plain text has no pptx.chart.data");

    // 1. Inline chart.
    s.menu("pptx.insert-chart.column");
    let (at, chart_shape) = first_doc_chart(&s.document()).expect("inserted inline chart");
    let inline_entries = s.with(|e, _| e.doc_popup_entries());
    assert_eq!(count_id(&inline_entries, NEW_ID), 1, "inline chart popup has pptx.chart.data");
    assert_eq!(count_id(&inline_entries, OLD_ID), 0, "inline chart popup has no -quick");
    let item = find_item(&inline_entries, NEW_ID).expect("item").clone();
    assert!(item.enabled(), "inline chart item enabled");
    // Only pptx.chart.data was added in front of the body popup entries.
    let inline_ids = entry_ids(&inline_entries);
    assert_eq!(inline_ids[0], NEW_ID);
    assert_eq!(&inline_ids[1..], baseline_ids.as_slice(), "all other popup items unchanged");

    // Clicking the popup handler opens the modal dialog.
    let handler = item.handler.clone().expect("handler");
    s.update(move |e, w, cx| handler(e, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.dialog.active && e.dialog.key == Some("doc_chart_panel")), "modal dialog opened for inline chart");
    s.key("escape");
    assert!(s.with(|e, _| !e.dialog.active && e.chart_data_window().is_none()), "Esc closes modal dialog");

    // 2. Floating chart (convert the chart's anchor to floating and select it by right-click).
    let mut floating_shape = chart_shape.clone();
    floating_shape.floating = Some(FloatingAnchor {
        offset_x: 914_400,
        offset_y: 914_400,
        relative_h: "page".into(),
        relative_v: "page".into(),
        wrap: "none".into(),
        ..FloatingAnchor::default()
    });
    s.update(|e, _, cx| {
        if let Some(flow) = e.document.presentation_mut().flow.as_mut() {
            let mut doc = (**flow).clone();
            if let Some(p) = doc.body.iter_mut().find_map(|b| match b {
                Block::Paragraph(p) if p.id == at.para => Some(p),
                _ => None,
            }) {
                let mut off = 0;
                for r in &mut p.runs {
                    if off == at.offset && let FlowRunKind::Shape(sh) = &mut r.kind {
                        **sh = floating_shape.clone();
                        break;
                    }
                    off += r.len();
                }
            }
            *flow = std::sync::Arc::new(doc);
        }
        cx.notify();
    });
    s.settle();
    // Unselect (clear both shape selection and range selection), then right-click the floating chart directly.
    s.update(|e, _, cx| {
        e.shape_edit.selection.clear();
        e.set_caret(FlowPos::new(para, 1), false, cx);
        cx.notify();
    });
    s.settle();
    assert_eq!(count_id(&s.with(|e, _| e.doc_popup_entries()), NEW_ID), 0);
    let pt = doc_chart_window_center(&mut s, at);
    s.right_click(pt);
    assert_eq!(s.with(|e, _| e.shape_edit.selection.clone()), vec![at.as_shape_id()], "right-click selects floating chart");
    let float_entries = s.with(|e, _| e.doc_popup_entries());
    assert_eq!(count_id(&float_entries, NEW_ID), 1, "floating chart popup has pptx.chart.data");
    let f_item = find_item(&float_entries, NEW_ID).expect("floating item").clone();
    assert!(f_item.enabled(), "floating chart item enabled");
    s.key("escape");
    let f_handler = f_item.handler.clone().expect("handler");
    s.update(move |e, w, cx| f_handler(e, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.dialog.active && e.dialog.key == Some("doc_chart_panel")), "modal dialog opened for floating chart");
    s.key("escape");

    // 3. Inline chart inside a table cell (§7 edge case).
    drop(s);
    let mut s = Scenario::open("test/editing/docx-report.docx");
    let table_para = s.with(|e, _| {
        e.flow().unwrap().body.iter().find_map(|b| match b {
            Block::Table(t) => t.rows.first()?.cells.first()?.blocks.iter().find_map(|cb| match cb {
                Block::Paragraph(p) => Some(p.id),
                _ => None,
            }),
            _ => None,
        })
    });
    if let Some(tp) = table_para {
        s.click_text(FlowPos::new(tp, 0));
        s.menu("pptx.insert-chart.column");
        let cell_entries = s.with(|e, _| e.doc_popup_entries());
        assert_eq!(count_id(&cell_entries, NEW_ID), 1, "chart inside table cell shows pptx.chart.data");
        assert!(find_item(&cell_entries, NEW_ID).unwrap().enabled());
    }
}

/// T3 & T4 (RK3, §6): PPTX and DOCX open the identical modal dialog (same cells, ranges, Esc close, no dirty when unchanged),
/// and 1-cell edit -> close -> 1-step Undo -> Redo -> save/reopen works in both screens.
fn t3_t4_same_dialog_and_edit_undo_roundtrip() {
    use crate::docx::ext::*;
    // --- PPTX side ---
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.page(1);
    s.menu("pptx.new-slide");
    s.menu("pptx.insert-chart.column");
    s.key("escape");
    let clean_pptx = s.save_as("k0235-t3-base.pptx");
    drop(s);

    let mut s = Scenario::open(clean_pptx.to_str().unwrap());
    let (p_page, p_idx) = s
        .with(|e, _| {
            e.presentation().slides.iter().enumerate().rev().find_map(|(i, sl)| {
                sl.shapes.iter().position(|sh| matches!(sh.kind, ShapeKind::Chart(_))).map(|j| (i, j))
            })
        })
        .expect("saved pptx chart");
    s.page(p_page + 1);
    s.click_shape(p_idx);
    assert!(!s.with(|e, _| e.is_dirty()), "clean before opening dialog");
    s.menu(NEW_ID);
    s.settle();
    let (p_active, p_key, p_cells, p_ranges) = pptx_grid_snapshot(&mut s);
    assert!(p_active && p_key == Some("chart_panel"), "pptx opens modal chart_panel");
    assert!(!p_cells.is_empty(), "pptx grid has cells");
    assert!(p_ranges > 0, "pptx grid has range frames");
    // Close without editing: dirty stays false.
    s.key("escape");
    assert!(s.with(|e, _| !e.dialog.active && e.chart_data_window().is_none() && !e.is_dirty()), "pptx close without edit keeps dirty=false");

    // Reopen, edit 1 cell, close, undo 1 step, redo, save & reopen.
    s.menu(NEW_ID);
    s.settle();
    let pptx_val = |s: &mut Scenario| -> Option<f64> {
        s.with(|e, _| e.selected_chart().and_then(|(_, _, c)| c.groups[0].series[0].values[0].map(|n| n.0)))
    };
    let orig_p = pptx_val(&mut s);
    s.chart_grid_set(0, Some(0), "99.5");
    assert_eq!(pptx_val(&mut s), Some(99.5));
    s.key("escape");
    s.key("cmd-z");
    assert_eq!(pptx_val(&mut s), orig_p, "pptx 1-step undo restores original value");
    s.key("cmd-shift-z");
    assert_eq!(pptx_val(&mut s), Some(99.5), "pptx redo restores edited value");
    let p_path = s.save_as("k0235-t4.pptx");
    let p_reopened = crate::read_file(&p_path).unwrap().presentation;
    let p_saved_val = p_reopened.slides.iter().flat_map(|sl| &sl.shapes).rev().find_map(|sh| match &sh.kind {
        ShapeKind::Chart(c) => c.groups.first()?.series.first()?.values.first().copied().flatten().map(|n| n.0),
        _ => None,
    });
    assert_eq!(p_saved_val, Some(99.5), "pptx save/reopen keeps edited value");
    drop(s);

    // --- DOCX side ---
    let mut s = Scenario::open("test/editing/docx-report.docx");
    let para = first_doc_paragraph_with_text(&s.document());
    s.click_text(FlowPos::new(para, 0));
    s.menu("pptx.insert-chart.column");
    let clean_docx = s.save_as("k0235-t3-base.docx");
    drop(s);

    let mut s = Scenario::open(clean_docx.to_str().unwrap());
    let (d_at, _) = first_doc_chart(&s.document()).expect("saved docx chart");
    s.click_text(d_at);
    s.key("shift-right");
    assert!(!s.with(|e, _| e.is_dirty()), "docx clean before opening dialog");
    // Open via right-click popup item handler.
    let item = find_item(&s.with(|e, _| e.doc_popup_entries()), NEW_ID).expect("docx popup item").clone();
    let handler = item.handler.clone().expect("handler");
    s.update(move |e, w, cx| handler(e, w, cx));
    s.settle();
    let (d_active, d_key, d_cells, d_ranges) = pptx_grid_snapshot(&mut s);
    assert!(d_active && d_key == Some("doc_chart_panel"), "docx opens modal doc_chart_panel");
    assert_eq!(d_cells, p_cells, "docx and pptx show identical workbook cells for the same chart kind");
    assert_eq!(d_ranges, p_ranges, "docx and pptx show identical series range frames");
    // Close without editing: dirty stays false.
    s.key("escape");
    assert!(s.with(|e, _| !e.dialog.active && e.chart_data_window().is_none() && !e.is_dirty()), "docx close without edit keeps dirty=false");

    // Reopen, edit 1 cell, close, undo 1 step, redo, save & reopen.
    s.menu(NEW_ID);
    s.settle();
    let docx_val = |s: &mut Scenario| -> Option<f64> {
        first_doc_chart(&s.document()).and_then(|(_, sh)| match sh.kind {
            ShapeKind::Chart(c) => c.groups[0].series[0].values[0].map(|n| n.0),
            _ => None,
        })
    };
    let orig_d = docx_val(&mut s);
    s.chart_grid_set(0, Some(0), "88.5");
    assert_eq!(docx_val(&mut s), Some(88.5));
    s.key("escape");
    s.key("cmd-z");
    assert_eq!(docx_val(&mut s), orig_d, "docx 1-step undo restores original value");
    s.key("cmd-shift-z");
    assert_eq!(docx_val(&mut s), Some(88.5), "docx redo restores edited value");
    let d_path = s.save_as("k0235-t4.docx");
    let d_reopened = crate::read_file(&d_path).unwrap().presentation;
    let d_saved_val = first_doc_chart(d_reopened.flow.as_ref().unwrap()).and_then(|(_, sh)| match sh.kind {
        ShapeKind::Chart(c) => c.groups[0].series[0].values[0].map(|n| n.0),
        _ => None,
    });
    assert_eq!(d_saved_val, Some(88.5), "docx save/reopen keeps edited value");
}

/// T5 (RK4, RK5): legacy quick chart-data id is gone from product code, all 19 locales, and menu_layout_data.rs;
/// saved QAT and toolbar layouts containing the old id transparently migrate to `pptx.chart.data`.
fn t5_no_data_quick_and_settings_migration() {
    let root = repo_root();
    // 1. Source scan across crates/ for any remaining legacy quick id outside migration table and negative assertions.
    let needle = concat!("data-", "quick");
    let mut hits = Vec::new();
    fn walk_dir(dir: &std::path::Path, root: &std::path::Path, needle: &str, hits: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk_dir(&path, root, needle, hits);
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else { continue };
            if !matches!(ext, "rs" | "tsv") {
                continue;
            }
            let rel = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
            if rel == "crates/ibis-office-shell/src/menu_id_migration.rs" {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            for (idx, line) in text.lines().enumerate() {
                if line.contains(needle) {
                    // Negative test assertions (`is_none()`) in scenarios are allowed.
                    if rel.contains("/tests/") && line.contains("is_none()") {
                        continue;
                    }
                    hits.push(format!("{rel}:{}: {}", idx + 1, line.trim()));
                }
            }
        }
    }
    walk_dir(&root.join("crates"), &root, needle, &mut hits);
    assert!(hits.is_empty(), "unexpected {needle} left in crates/:\n{}", hits.join("\n"));

    // 2. All 19 locales have `pptx.chart.data` and no legacy quick id.
    let i18n_dir = root.join("crates/ibis-office-base/i18n");
    let mut locale_count = 0;
    for entry in std::fs::read_dir(&i18n_dir).expect("i18n dir").flatten() {
        let tsv = entry.path().join("pptx.tsv");
        if !tsv.is_file() {
            continue;
        }
        locale_count += 1;
        let text = std::fs::read_to_string(&tsv).expect("read tsv");
        let new_rows = text.lines().filter(|l| l.starts_with(&format!("{NEW_ID}\t"))).count();
        let old_rows = text.lines().filter(|l| l.starts_with(&format!("{OLD_ID}\t"))).count();
        assert_eq!(new_rows, 1, "{}: must have exactly 1 {NEW_ID} row", tsv.display());
        assert_eq!(old_rows, 0, "{}: must have 0 {OLD_ID} rows", tsv.display());
    }
    assert_eq!(locale_count, crate::shell::i18n::Language::ALL.len(), "expected all UI locales");

    // 3. The menu layout (`menu-layout/*.tsv`, K0283) has `pptx.chart.data` and no legacy quick id.
    let layout_src: String = ["doc", "sheet", "slide", "pdf", "vsdx", "contexts"]
        .iter()
        .map(|s| std::fs::read_to_string(root.join(format!("crates/ibis-office-shell/menu-layout/{s}.tsv"))).expect("menu-layout tsv"))
        .collect();
    assert!(!layout_src.contains(OLD_ID), "menu-layout/*.tsv must not reference {OLD_ID}");
    assert!(layout_src.contains(NEW_ID), "menu-layout/*.tsv must reference {NEW_ID}");

    // 4. Settings migration: QAT and toolbar_layout read old id as new id without losing position.
    let prev_qat = crate::shell::settings::get("app.quick-access-toolbar");
    let tb_key = crate::shell::toolbar_layout::setting_key("pptx", "shape");
    let prev_tb = crate::shell::settings::get(&tb_key);

    crate::shell::settings::set("app.quick-access-toolbar", &format!("file.save,{OLD_ID},edit.copy"));
    assert_eq!(
        crate::shell::qat::commands(),
        vec!["file.save".to_string(), NEW_ID.to_string(), "edit.copy".to_string()],
        "QAT migrates old id in place"
    );

    crate::shell::settings::set(&tb_key, &format!("menu-search,cmd:{OLD_ID},|"));
    assert_eq!(
        crate::shell::toolbar_layout::saved("pptx", "shape"),
        Some(vec!["menu-search".to_string(), format!("cmd:{NEW_ID}"), "|".to_string()]),
        "toolbar_layout migrates old cmd id in place"
    );

    // Restore settings so other tests are unaffected.
    match prev_qat {
        Some(v) => crate::shell::settings::set("app.quick-access-toolbar", &v),
        None => crate::shell::settings::remove("app.quick-access-toolbar"),
    }
    match prev_tb {
        Some(v) => crate::shell::settings::set(&tb_key, &v),
        None => crate::shell::settings::remove(&tb_key),
    }
}

/// T6 (RK6, Q1 decision): chartEx, zero-series chart, and broken embedded workbook disable `pptx.chart.data`
/// identically in PPTX and DOCX without crashing.
fn t6_uneditable_charts_disabled_both_screens() {
    use crate::docx::ext::*;
    use crate::pptx::ext::*;

    // --- PPTX: 1. chartEx (waterfall) ---
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.page(2);
    s.menu("pptx.insert-chart.waterfall");
    let p_ex_entries = s.with(|e, _| e.shape_context_menu_entries());
    let p_ex_item = find_item(&p_ex_entries, NEW_ID).expect("pptx chartEx has pptx.chart.data");
    assert!(!p_ex_item.enabled(), "pptx chartEx disables pptx.chart.data in right-click");
    assert_eq!(s.menu_state(NEW_ID).map(|(en, _)| en), Some(false), "pptx chartEx disables pptx.chart.data in Format menu");

    // --- PPTX: 2. zero-series chart ---
    s.menu("pptx.new-slide");
    s.menu("pptx.insert-chart.column");
    s.key("escape");
    s.update(|e, _, cx| {
        let slide = e.current_slide;
        let id = e.selected_ids()[0];
        if let Some(sh) = e.document.presentation_mut().slide_mut(slide).and_then(|sl| sl.shapes.iter_mut().find(|s| s.id == id))
            && let ShapeKind::Chart(c) = &mut sh.kind
        {
            c.groups.clear();
        }
        cx.notify();
    });
    let p_empty_entries = s.with(|e, _| e.shape_context_menu_entries());
    assert!(!find_item(&p_empty_entries, NEW_ID).expect("pptx empty chart item").enabled(), "pptx zero-series disables pptx.chart.data");
    assert_eq!(s.menu_state(NEW_ID).map(|(en, _)| en), Some(false), "pptx zero-series disables Format menu item");

    // --- PPTX: 3. broken embedded workbook (fresh scenario so step 2's cleared groups are not saved) ---
    drop(s);
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.page(1);
    s.menu("pptx.new-slide");
    s.menu("pptx.insert-chart.column");
    s.key("escape");
    let clean_pptx = s.save_as("k0235-t6-clean.pptx");
    drop(s);

    let broken_pptx = clean_pptx.with_file_name("k0235-t6-broken.pptx");
    {
        let mut pkg = ibis_formats::ibis_ooxml::Package::open(std::fs::read(&clean_pptx).unwrap()).unwrap();
        let books: Vec<String> = pkg.names().filter(|n| n.starts_with("ppt/embeddings/") && n.ends_with(".xlsx")).map(str::to_string).collect();
        assert!(!books.is_empty(), "pptx has embedded workbook");
        for b in books {
            // Corrupted ZIP header bytes (tests zip error path; DOCX below tests plain non-ZIP garbage).
            pkg.set_bytes(&b, b"PK\x03\x04corrupted-zip-payload".to_vec());
        }
        std::fs::write(&broken_pptx, pkg.save(Default::default()).unwrap()).unwrap();
    }
    let mut s = Scenario::open(broken_pptx.to_str().unwrap());
    let (b_page, b_idx) = s
        .with(|e, _| {
            e.presentation().slides.iter().enumerate().rev().find_map(|(i, sl)| {
                sl.shapes.iter().position(|sh| matches!(sh.kind, ShapeKind::Chart(ref c) if c.ex.is_none() && !c.groups.is_empty())).map(|j| (i, j))
            })
        })
        .expect("broken chart slide");
    s.page(b_page + 1);
    s.click_shape(b_idx);
    let p_broken_entries = s.with(|e, _| e.shape_context_menu_entries());
    assert!(!find_item(&p_broken_entries, NEW_ID).expect("pptx broken item").enabled(), "pptx broken workbook disables pptx.chart.data");
    assert_eq!(s.menu_state(NEW_ID).map(|(en, _)| en), Some(false), "pptx broken workbook disables Format menu item");
    drop(s);

    // --- DOCX: 1. chartEx, 2. zero-series, 3. broken embedded workbook ---
    let mut s = Scenario::open("test/editing/docx-report.docx");
    let para = first_doc_paragraph_with_text(&s.document());
    s.click_text(FlowPos::new(para, 0));
    s.menu("pptx.insert-chart.column");
    let clean_docx = s.save_as("k0235-t6-clean.docx");

    // 1. chartEx in DOCX (mark chart.ex = Some(...))
    let (at, _) = first_doc_chart(&s.document()).expect("docx chart");
    s.update(|e, _, cx| {
        if let Some(flow) = e.document.presentation_mut().flow.as_mut() {
            let mut doc = (**flow).clone();
            if let Some(p) = doc.body.iter_mut().find_map(|b| match b {
                Block::Paragraph(p) if p.id == at.para => Some(p),
                _ => None,
            }) {
                let mut off = 0;
                for r in &mut p.runs {
                    if off == at.offset && let FlowRunKind::Shape(sh) = &mut r.kind && let ShapeKind::Chart(c) = &mut sh.kind {
                        c.ex = Some(ibis_doc_model::ChartEx::Synthesized { links: Vec::new() });
                        break;
                    }
                    off += r.len();
                }
            }
            *flow = std::sync::Arc::new(doc);
        }
        cx.notify();
    });
    let d_ex_entries = s.with(|e, _| e.doc_popup_entries());
    assert!(!find_item(&d_ex_entries, NEW_ID).expect("docx chartEx item").enabled(), "docx chartEx disables pptx.chart.data");
    assert_eq!(s.menu_state(NEW_ID).map(|(en, _)| en), Some(false), "docx chartEx disables Format menu item");

    // 2. zero-series in DOCX
    s.update(|e, _, cx| {
        if let Some(flow) = e.document.presentation_mut().flow.as_mut() {
            let mut doc = (**flow).clone();
            if let Some(p) = doc.body.iter_mut().find_map(|b| match b {
                Block::Paragraph(p) if p.id == at.para => Some(p),
                _ => None,
            }) {
                let mut off = 0;
                for r in &mut p.runs {
                    if off == at.offset && let FlowRunKind::Shape(sh) = &mut r.kind && let ShapeKind::Chart(c) = &mut sh.kind {
                        c.ex = None;
                        c.groups.clear();
                        break;
                    }
                    off += r.len();
                }
            }
            *flow = std::sync::Arc::new(doc);
        }
        cx.notify();
    });
    let d_empty_entries = s.with(|e, _| e.doc_popup_entries());
    assert!(!find_item(&d_empty_entries, NEW_ID).expect("docx zero-series item").enabled(), "docx zero-series disables pptx.chart.data");
    assert_eq!(s.menu_state(NEW_ID).map(|(en, _)| en), Some(false), "docx zero-series disables Format menu item");
    drop(s);

    // 3. broken embedded workbook in DOCX
    let broken_docx = clean_docx.with_file_name("k0235-t6-broken.docx");
    {
        let mut pkg = ibis_formats::ibis_ooxml::Package::open(std::fs::read(&clean_docx).unwrap()).unwrap();
        let books: Vec<String> = pkg.names().filter(|n| n.starts_with("word/embeddings/") && n.ends_with(".xlsx")).map(str::to_string).collect();
        assert!(!books.is_empty(), "docx has embedded workbook");
        for b in books {
            pkg.set_bytes(&b, b"NOT-A-VALID-XLSX-ZIP".to_vec());
        }
        std::fs::write(&broken_docx, pkg.save(Default::default()).unwrap()).unwrap();
    }
    let mut s = Scenario::open(broken_docx.to_str().unwrap());
    let (b_at, _) = first_doc_chart(&s.document()).expect("docx broken chart");
    s.click_text(b_at);
    s.key("shift-right");
    let d_broken_entries = s.with(|e, _| e.doc_popup_entries());
    assert!(!find_item(&d_broken_entries, NEW_ID).expect("docx broken item").enabled(), "docx broken workbook disables pptx.chart.data");
    assert_eq!(s.menu_state(NEW_ID).map(|(en, _)| en), Some(false), "docx broken workbook disables Format menu item");
}

/// T7 (RK7): non-chart objects (shape, paragraph, table, text box, picture) and multi-selection (chart + shape)
/// do not show `pptx.chart.data` in the right-click menu.
fn t7_non_chart_and_multi_select_no_edit_data() {
    use crate::docx::ext::*;
    use crate::pptx::ext::*;

    // --- PPTX ---
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    // Find a slide with a chart and at least one non-chart shape.
    let (page, chart_idx, other_idx) = s
        .with(|e, _| {
            e.presentation().slides.iter().enumerate().find_map(|(i, sl)| {
                let c = sl.shapes.iter().position(|sh| matches!(sh.kind, ShapeKind::Chart(_)))?;
                let o = sl.shapes.iter().position(|sh| !matches!(sh.kind, ShapeKind::Chart(_)))?;
                Some((i, c, o))
            })
        })
        .expect("slide with chart and non-chart");
    s.page(page + 1);
    // Non-chart shape alone.
    s.click_shape(other_idx);
    assert_eq!(count_id(&s.with(|e, _| e.shape_context_menu_entries()), NEW_ID), 0, "pptx non-chart has no pptx.chart.data");

    // Multi-selection: chart + non-chart shape.
    let (chart_id, other_id) = s.with(|e, _| (e.slide().shapes[chart_idx].id, e.slide().shapes[other_idx].id));
    s.update(move |e, _, cx| {
        e.set_selection(vec![chart_id, other_id]);
        cx.notify();
    });
    assert_eq!(count_id(&s.with(|e, _| e.shape_context_menu_entries()), NEW_ID), 0, "pptx chart+shape multi-selection hides pptx.chart.data");

    // Picture and table on other slides if present.
    for kind_name in ["picture", "table"] {
        let found = s.with(|e, _| {
            e.presentation().slides.iter().enumerate().find_map(|(i, sl)| {
                sl.shapes.iter().position(|sh| match kind_name {
                    "picture" => matches!(sh.kind, ShapeKind::Picture(_)),
                    _ => matches!(sh.kind, ShapeKind::Table(_)),
                }).map(|j| (i, j))
            })
        });
        if let Some((p, idx)) = found {
            s.page(p + 1);
            s.click_shape(idx);
            assert_eq!(count_id(&s.with(|e, _| e.shape_context_menu_entries()), NEW_ID), 0, "pptx {kind_name} has no pptx.chart.data");
        }
    }
    drop(s);

    // --- DOCX ---
    let mut s = Scenario::open("test/editing/docx-report.docx");
    let para = first_doc_paragraph_with_text(&s.document());
    // Paragraph text.
    s.click_text(FlowPos::new(para, 0));
    assert_eq!(count_id(&s.with(|e, _| e.doc_popup_entries()), NEW_ID), 0, "docx paragraph has no pptx.chart.data");

    // Table cell.
    if let Some(tp) = s.with(|e, _| {
        e.flow().unwrap().body.iter().find_map(|b| match b {
            Block::Table(t) => t.rows.first()?.cells.first()?.blocks.iter().find_map(|cb| match cb {
                Block::Paragraph(p) => Some(p.id),
                _ => None,
            }),
            _ => None,
        })
    }) {
        s.click_text(FlowPos::new(tp, 0));
        assert_eq!(count_id(&s.with(|e, _| e.doc_popup_entries()), NEW_ID), 0, "docx table cell has no pptx.chart.data");
    }

    // Insert a chart in `para` and a text box in another paragraph, test shape alone and chart + shape multi-selection.
    s.click_text(FlowPos::new(para, 0));
    s.menu("pptx.insert-chart.column");
    let (chart_at, _) = first_doc_chart(&s.document()).expect("docx chart");
    let other_para = s
        .document()
        .body
        .iter()
        .find_map(|b| match b {
            Block::Paragraph(p) if p.id != chart_at.para => Some(p.id),
            _ => None,
        })
        .expect("a second paragraph");
    let shape_id = s.with(|e, _| ibis_doc_model::ShapeId(e.flow().unwrap().new_shape_id()));
    let box_shape = Shape {
        id: shape_id,
        frame: ibis_doc_model::EmuRect::new(0, 0, 914_400, 457_200),
        rotation: 0,
        flip_h: false,
        flip_v: false,
        floating: Some(FloatingAnchor {
            offset_x: 914_400,
            offset_y: 4_572_000,
            relative_h: "page".into(),
            relative_v: "page".into(),
            wrap: "none".into(),
            ..FloatingAnchor::default()
        }),
        kind: ShapeKind::TextBox(ibis_doc_model::TextBody::default()),
    };
    let shape_at = FlowPos::new(other_para, 0);
    s.update(move |e, _, cx| {
        if let Some(flow) = e.document.presentation_mut().flow.as_mut() {
            let mut doc = (**flow).clone();
            if let Some(p) = doc.body.iter_mut().find_map(|b| match b {
                Block::Paragraph(p) if p.id == other_para => Some(p),
                _ => None,
            }) {
                p.runs.insert(0, ibis_doc_model::FlowRun {
                    kind: FlowRunKind::Shape(Box::new(box_shape.clone())),
                    style: Default::default(),
                    format: Default::default(),
                    char_style: None,
                    link: None,
                    revision: None,
                    show_field_code: false,
                    field_locked: false,
                    control: None,
                });
            }
            *flow = std::sync::Arc::new(doc);
        }
        cx.notify();
    });
    assert_ne!(chart_at, shape_at, "distinct FlowPos");
    // Shape alone.
    s.update(move |e, _, cx| {
        e.shape_edit.selection = vec![shape_at.as_shape_id()];
        cx.notify();
    });
    assert_eq!(count_id(&s.with(|e, _| e.doc_popup_entries()), NEW_ID), 0, "docx text box has no pptx.chart.data");
    // Multi-selection: chart + shape.
    s.update(move |e, _, cx| {
        e.shape_edit.selection = vec![chart_at.as_shape_id(), shape_at.as_shape_id()];
        cx.notify();
    });
    assert_eq!(count_id(&s.with(|e, _| e.doc_popup_entries()), NEW_ID), 0, "docx chart+shape multi-selection has no pptx.chart.data");
}

/// T8 & T10 (RK8, RK9): right-clicking or long-pressing an unselected chart selects it and opens the context menu
/// with `pptx.chart.data` in both PPTX and DOCX.
fn t8_t10_unselected_right_click_and_long_press() {
    use crate::docx::ext::*;
    use crate::pptx::ext::*;

    // --- PPTX ---
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    s.size(1200., 800.);
    let (page, shape_idx) = s
        .with(|e, _| {
            e.presentation().slides.iter().enumerate().find_map(|(i, sl)| {
                sl.shapes.iter().position(|sh| matches!(sh.kind, ShapeKind::Chart(_))).map(|j| (i, j))
            })
        })
        .expect("a slide with a chart");
    s.page(page + 1);
    let chart_id = s.with(|e, _| e.slide().shapes[shape_idx].id);
    let pt = s.shape_position(shape_idx);

    // Unselect -> right-click chart -> auto-selected + menu open with pptx.chart.data.
    s.update(|e, _, cx| {
        e.set_selection(Vec::new());
        cx.notify();
    });
    assert!(s.with(|e, _| e.selected_ids().is_empty()));
    s.right_click(pt);
    assert_eq!(s.with(|e, _| e.selected_ids()), vec![chart_id], "pptx right-click selects unselected chart");
    assert!(s.with(|e, _| e.shape_edit.popup.is_some()), "pptx context popup opened");
    let entries = s.with(|e, _| e.shape_context_menu_entries());
    assert_eq!(count_id(&entries, NEW_ID), 1);
    assert_eq!(count_id(&entries, OLD_ID), 0);
    s.key("escape");

    // Unselect -> finger long-press chart -> auto-selected + menu open with pptx.chart.data.
    s.update(|e, _, cx| {
        e.set_selection(Vec::new());
        cx.notify();
    });
    s.finger_long_press(pt, 600);
    assert_eq!(s.with(|e, _| e.selected_ids()), vec![chart_id], "pptx long-press selects unselected chart");
    assert!(s.with(|e, _| e.shape_edit.popup.is_some()), "pptx long-press opens context popup");
    let entries = s.with(|e, _| e.shape_context_menu_entries());
    assert_eq!(count_id(&entries, NEW_ID), 1);
    assert_eq!(count_id(&entries, OLD_ID), 0);
    s.key("escape");
    drop(s);

    // --- DOCX ---
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let para = first_doc_paragraph_with_text(&s.document());
    s.click_text(FlowPos::new(para, 0));
    s.menu("pptx.insert-chart.column");
    let (at, _) = first_doc_chart(&s.document()).expect("inserted docx chart");
    let pt = doc_chart_window_center(&mut s, at);

    // Unselect -> right-click inline chart -> auto-selected + menu open with pptx.chart.data.
    s.click_text(FlowPos::new(para, 1));
    assert_eq!(count_id(&s.with(|e, _| e.doc_popup_entries()), NEW_ID), 0);
    s.right_click(pt);
    assert_eq!(s.with(|e, _| e.shape_edit.selection.clone()), vec![at.as_shape_id()], "docx right-click selects unselected chart");
    assert!(s.with(|e, _| e.link_popup.is_some()), "docx context popup opened");
    let entries = s.with(|e, _| e.doc_popup_entries());
    assert_eq!(count_id(&entries, NEW_ID), 1);
    assert_eq!(count_id(&entries, OLD_ID), 0);
    s.key("escape");

    // Unselect -> finger long-press inline chart -> auto-selected + menu open with pptx.chart.data.
    s.click_text(FlowPos::new(para, 1));
    assert_eq!(count_id(&s.with(|e, _| e.doc_popup_entries()), NEW_ID), 0);
    s.finger_long_press(pt, 600);
    assert_eq!(s.with(|e, _| e.shape_edit.selection.clone()), vec![at.as_shape_id()], "docx long-press selects unselected chart");
    assert!(s.with(|e, _| e.link_popup.is_some()), "docx long-press opens context popup");
    let entries = s.with(|e, _| e.doc_popup_entries());
    assert_eq!(count_id(&entries, NEW_ID), 1);
    assert_eq!(count_id(&entries, OLD_ID), 0);
}

/// T12: XLSX chart right-click keeps "データの選択" (`xlsx.chart.select-data`) and does NOT show "データの編集…".
fn t12_xlsx_chart_unchanged() {
    use crate::xlsx::ext::*;
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    let idx = s
        .with(|e, _| e.slide().shapes.iter().position(|sh| matches!(sh.kind, ShapeKind::Chart(_))))
        .expect("xlsx chart");
    let at = s.shape_position(idx);
    s.click(at);
    let entries = s.with(|e, _| e.shape_menu());
    assert!(find_item(&entries, "xlsx.chart.select-data").is_some(), "xlsx chart keeps select-data");
    assert_eq!(count_id(&entries, NEW_ID), 0, "xlsx chart does not show pptx.chart.data");
    assert_eq!(count_id(&entries, OLD_ID), 0, "xlsx chart does not show legacy quick id");
}

/// T9 regression (K0235 web `?open=`): `web_entry::run` must route every initial file through `open_web_bytes`
/// (not `ibis_odf::read` without `Source`) so `open_any_staged` -> `apply_opened` preserves `Source` and keeps
/// "データの編集…" enabled for both PPTX and DOCX charts, while still rejecting broken files (#321).
fn t9_web_open_keeps_source_for_chart_data() {
    use crate::docx::ext::*;
    use crate::pptx::ext::*;

    // Source rule: web `pub async fn run` uses `open_web_bytes` and does not bypass `Source` via `ibis_odf::read`.
    let lib_src = std::fs::read_to_string(repo_root().join("crates/ibis-office-app/src/lib.rs")).expect("read lib.rs");
    let run_fn = lib_src
        .split("pub async fn run(asset_base:")
        .nth(1)
        .expect("wasm pub async fn run in lib.rs")
        .split("#[cfg(target_os = \"android\")]")
        .next()
        .unwrap_or_default();
    assert!(run_fn.contains("editor.open_web_bytes("), "web run() must delegate initial files to open_web_bytes");
    assert!(!run_fn.contains("ibis_odf::read("), "web run() must not call ibis_odf::read (drops Source and disables chart editing)");

    // Broken file still fails cleanly in `open_any_staged` (#321 open-failed path).
    let garbage: Vec<u8> = (0..300usize).map(|i| ((i * 37 + 11) & 255) as u8).collect();
    assert!(crate::shell::fixed_layout::open_any_staged("broken.docx", garbage).is_err(), "broken.docx must fail in open_any_staged");

    // PPTX via `open_any_staged` + `apply_opened` (exact core of `open_web_bytes`): Source is kept -> chart edit enabled.
    let pptx_bytes = std::fs::read(repo_root().join("test/editing/pptx-chart-inserted-by-powerpoint.pptx")).expect("read pptx fixture");
    let (opened, rest) = crate::shell::fixed_layout::open_any_staged("pptx-chart-inserted-by-powerpoint.pptx", pptx_bytes).expect("open pptx via web path");
    let mut s = Scenario::start_view();
    s.size(1200., 900.);
    let mut opened = Some(opened);
    let mut rest = rest;
    s.update(move |e, w, cx| {
        e.apply_opened("pptx-chart-inserted-by-powerpoint.pptx".into(), opened.take().unwrap(), rest.take(), w, cx);
    });
    s.settle();
    let chart_id = s
        .with(|e, _| e.slide().shapes.iter().find(|sh| matches!(sh.kind, ShapeKind::Chart(_))).map(|sh| sh.id))
        .expect("pptx chart");
    s.update(move |e, _, cx| {
        e.set_selection(vec![chart_id]);
        cx.notify();
    });
    s.settle();
    let entries = s.with(|e, _| e.shape_context_menu_entries());
    let item = find_item(&entries, NEW_ID).expect("pptx chart edit menu present");
    assert!(!item.disabled, "pptx chart edit menu must be enabled when opened via web bytes path");
    drop(s);

    // DOCX via `open_any_staged` + `apply_opened`: Source is kept -> chart edit enabled.
    let docx_bytes = std::fs::read(repo_root().join("test/editing/docx-chart.docx")).expect("read docx chart fixture");
    let (opened, rest) = crate::shell::fixed_layout::open_any_staged("docx-chart.docx", docx_bytes).expect("open docx via web path");
    let mut s = Scenario::start_view();
    s.size(1200., 900.);
    let mut opened = Some(opened);
    let mut rest = rest;
    s.update(move |e, w, cx| {
        e.apply_opened("docx-chart.docx".into(), opened.take().unwrap(), rest.take(), w, cx);
    });
    s.settle();
    let (at, _) = first_doc_chart(&s.document()).expect("docx chart");
    s.update(move |e, _, cx| {
        e.shape_edit.selection = vec![at.as_shape_id()];
        cx.notify();
    });
    s.settle();
    let entries = s.with(|e, _| e.doc_popup_entries());
    let item = find_item(&entries, NEW_ID).expect("docx chart edit menu present");
    assert!(!item.disabled, "docx chart edit menu must be enabled when opened via web bytes path");
}
