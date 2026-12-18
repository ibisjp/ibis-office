// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #355 (design: `tasks/doc/test-design/issue-355.md`, the numbers are that document's), the document screen's tables. R12 (T31-T41): a command on the cells (shading, no fill,
//! vertical alignment, text direction, margins, no-wrap, the cell's borders) goes to every cell the selection covers (a row, a column, a rectangle, the whole table), not to the caret's cell only.

use super::scenarios::DocSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, FlowCell, FlowPos, Rgb, TableEdit};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue355_t31_t32_a_chosen_row_or_column_is_shaded_in_every_cell", t31_row_and_column),
        ("docx::issue355_t33_t34_t41_a_rectangle_or_the_table_is_shaded_in_one_undo_step", t33_rectangle_and_table),
        ("docx::issue355_t37_the_caret_alone_shades_its_cell_only", t37_caret_only),
        ("docx::issue355_t38_t40_every_cell_command_goes_to_the_selected_cells", t40_every_command),
        ("docx::issue355_t40_the_cell_commands_are_made_for_the_selected_cells_in_one_place", t40_rule),
        ("docx::issue355_t01_t04_the_cursor_over_a_table_border", t01_t04_cursors),
        ("docx::issue355_w1_the_grip_of_a_border_is_4_px_at_every_zoom", w1_grip_at_zooms),
        ("docx::issue355_t05_t13_a_column_border_is_dragged_in_one_undo_step", t05_t13_column_drag),
        ("docx::issue355_t07_t10_a_row_border_and_the_last_column_border", t07_row_drag_and_last_column),
        ("docx::issue355_t14_escape_and_a_lost_mouse_up_end_the_drag", t14_escape),
        ("docx::issue355_w4_the_ruler_shows_every_width_while_alt_drags_a_column_border", w4_ruler_figures),
        ("docx::issue355_t09_a_merged_cell_has_no_border_inside_it_and_its_outer_borders_move_every_row", t09_merged),
        ("docx::issue355_t15_the_guide_line_shows_while_dragging_and_goes_with_the_drag", t15_guide),
        ("docx::issue355_t16_a_finger_grips_a_border_over_its_wider_target", t16_touch),
        ("docx::issue355_t3b_the_snap_grid_of_each_ruler_unit_is_the_measured_one", t_units),
        ("docx::issue355_t05b_a_border_let_go_where_it_was_pressed_changes_no_width", t05b_release_without_moving),
        ("docx::issue355_t06b_a_table_fitted_again_by_the_layout_follows_the_pointer_one_to_one", t06b_fitted_one_to_one),
        ("docx::issue355_t11b_a_nested_table_follows_the_pointer_one_to_one", t11b_nested_one_to_one),
        ("docx::issue355_t10b_a_grid_before_table_follows_the_pointer_and_snaps", t10b_grid_before_one_to_one_and_snap),
        ("docx::issue355_t10c_the_first_cell_after_skipped_columns_has_its_leading_edge", t10c_first_cell_after_skipped_columns),
        ("docx::issue355_t42_a_ctrl_click_in_another_cell_adds_to_the_selection", t42_ctrl_click_adds_cells),
        ("docx::issue355_t03_the_left_edge_moves_the_first_column_and_the_indent_the_top_edge_is_not_a_border", t03_edges),
        ("docx::issue355_t49_t51_grid_lines_of_merged_and_nested_tables_and_the_guide_over_them", t49_t51),
        ("docx::issue355_t17_a_dragged_width_is_saved_and_read_back", t17_saved),
        ("docx::issue355_t18_a_drag_is_in_points_at_every_zoom", t18_zoom),
        ("docx::issue355_t19_a_read_only_view_gives_no_cursor_and_no_drag", t19_read_only),
        ("docx::issue355_t20_bidi_visual_table_layout_resize_select_shade_and_save", t20_bidi_visual_table),
        ("docx::issue355_t46_t48_the_grid_lines_are_not_in_the_saved_file", t46_not_in_file),
        ("docx::issue355_t11_t12_a_nested_table_has_its_own_borders_and_a_border_stays_in_its_range", t11_t12_nested_and_limits),
        ("docx::issue355_t44_t45_a_table_with_no_borders_has_grid_lines_on_its_bare_sides", t44_t45_bare_sides),
        ("docx::issue355_t47_the_grid_lines_are_switched_in_the_table_layout_menu", t47_switch),
        ("docx::issue355_t52_the_grid_lines_are_painted_on_the_screen_only", t52_screen_only),
        ("docx::issue355_t22_t24_the_table_size_is_reached_from_the_table_layout_menu_and_the_right_click", t22_entries),
    ]
}

const SIDE: usize = 3;

/// A 3 x 3 table in a document, the caret in its first cell.
fn table() -> Scenario {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (_, id, _) = super::scenarios::text_paragraph(&mut s, 0);
    s.click_text(FlowPos::new(id, 0));
    s.update(|e, _, cx| e.insert_table(SIDE, SIDE, cx));
    s.settle();
    s
}

fn cells(s: &mut Scenario) -> Vec<Vec<FlowCell>> {
    let doc = s.document();
    let Some(Block::Table(t)) = doc.body.iter().find(|b| matches!(b, Block::Table(_))) else { panic!("a table") };
    t.rows.iter().map(|r| r.cells.clone()).collect()
}

/// The (row, column) places whose cell passes `on`.
fn places(s: &mut Scenario, on: impl Fn(&FlowCell) -> bool) -> Vec<(usize, usize)> {
    let all = cells(s);
    (0..SIDE).flat_map(|r| (0..SIDE).map(move |c| (r, c))).filter(|&(r, c)| on(&all[r][c])).collect()
}

fn first_paragraph(s: &mut Scenario, row: usize, column: usize) -> u32 {
    let doc = s.document();
    let Some(Block::Table(t)) = doc.body.iter().find(|b| matches!(b, Block::Table(_))) else { panic!("a table") };
    match t.rows[row].cells[column].blocks.first() {
        Some(Block::Paragraph(p)) => p.id,
        _ => panic!("a paragraph"),
    }
}

/// The caret goes to the cell (row, column).
fn caret_in(s: &mut Scenario, row: usize, column: usize) {
    let id = first_paragraph(s, row, column);
    s.update(|e, _, cx| e.set_caret(FlowPos::new(id, 0), false, cx));
    s.settle();
}

/// A selection from the cell (r0, c0) to the cell (r1, c1) (dragged over).
fn select(s: &mut Scenario, (r0, c0): (usize, usize), (r1, c1): (usize, usize)) {
    let (a, b) = (first_paragraph(s, r0, c0), first_paragraph(s, r1, c1));
    s.update(|e, _, cx| {
        e.set_caret(FlowPos::new(a, 0), false, cx);
        e.set_caret(FlowPos::new(b, 0), true, cx);
    });
    s.settle();
}

fn shade(s: &mut Scenario, color: Option<Rgb>) {
    s.update(|e, _, cx| e.edit_table(move |r, c, _| TableEdit::Shading { cells: vec![(r, c)], color }, cx));
    s.settle();
}

/// T42 (#430's twin): a click with Ctrl (Windows, Linux) or ⌘ in another cell keeps what is selected and adds to it; on a column's border it changes nothing of the selection.
fn t42_ctrl_click_adds_cells() {
    for adding in super::scenarios::ADDING {
        let mut s = table();
        select(&mut s, (0, 0), (0, 1));
        let first = s.with(|e, _| e.selection_ranges());
        assert_eq!(first.len(), 1);
        let cell = FlowPos::new(first_paragraph(&mut s, 2, 2), 0);
        let at = super::scenarios::text_screen_pos(&mut s, cell);
        s.dispatch_click_with(at, adding);
        assert!(s.with(|e, _| e.has_extra_selections()), "{adding:?}: the first cells stay selected");
        assert_eq!(s.with(|e, _| e.selection_ranges()), first);
        assert_eq!(s.selection().map(|(_, c)| c), Some(cell), "{adding:?}: the caret is in the cell pressed");
        // A press on the border between two columns.
        if adding.control && !cfg!(target_os = "macos") {
            select(&mut s, (0, 0), (0, 1));
            let before = columns(&mut s);
            let (x, y, w, h) = cell_box(&mut s, 1, 0);
            let border = at_page(&mut s, 0, x + w, y + h / 2.0);
            s.dispatch_click_with(border, adding);
            assert!(!s.with(|e, _| e.has_extra_selections()), "the press on the border adds nothing");
            assert_eq!(s.with(|e, _| e.selection_ranges()), first);
            assert_eq!(columns(&mut s), before);
        }
    }
    // On a link of the document the press goes to its place, and nothing stays selected behind it.
    let body = r#"<w:p><w:bookmarkStart w:id="1" w:name="here"/><w:bookmarkEnd w:id="1"/><w:r><w:t>First words</w:t></w:r></w:p><w:p><w:r><w:t>Second words</w:t></w:r></w:p><w:p><w:hyperlink w:anchor="here"><w:r><w:t>Go there</w:t></w:r></w:hyperlink></w:p>"#;
    for adding in super::scenarios::ADDING {
        let mut s = Scenario::open(&super::issue380_tests::make("issue355-adding-link", body, ""));
        let ids: Vec<u32> = s.document().body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }).collect();
        s.update(|e, _, cx| {
            e.set_caret(FlowPos::new(ids[1], 0), false, cx);
            e.set_caret(FlowPos::new(ids[1], 6), true, cx);
        });
        let at = super::scenarios::text_screen_pos(&mut s, FlowPos::new(ids[2], 3));
        s.dispatch_click_with(at, adding);
        assert_eq!(s.selection().map(|(_, c)| c), Some(FlowPos::new(ids[0], 0)), "{adding:?}: the link is followed");
        assert!(!s.with(|e, _| e.has_extra_selections()), "{adding:?}");
    }
}

const RED: Rgb = Rgb(0xC00000);

fn t31_row_and_column() {
    // A row (選択 > 行).
    let mut s = table();
    caret_in(&mut s, 1, 1);
    s.update(|e, _, cx| e.select_table_row(cx));
    shade(&mut s, Some(RED));
    assert_eq!(places(&mut s, |c| c.shading == Some(RED)), vec![(1, 0), (1, 1), (1, 2)], "T31: the row is shaded in every cell, no other");
    // A column (選択 > 列).
    drop(s);
    let mut s = table();
    caret_in(&mut s, 1, 2);
    s.update(|e, _, cx| e.select_table_column(cx));
    shade(&mut s, Some(RED));
    assert_eq!(places(&mut s, |c| c.shading == Some(RED)), vec![(0, 2), (1, 2), (2, 2)], "T32: the column is shaded in every cell, no other");
}

fn t33_rectangle_and_table() {
    let mut s = table();
    select(&mut s, (0, 1), (1, 2));
    let undo = s.with(|e, _| e.document.undo_len());
    shade(&mut s, Some(RED));
    assert_eq!(places(&mut s, |c| c.shading == Some(RED)), vec![(0, 1), (0, 2), (1, 1), (1, 2)], "T33: a rectangle of cells");
    assert_eq!(s.with(|e, _| e.document.undo_len()), undo + 1, "T41: one undo step");
    s.key("cmd-z");
    assert!(places(&mut s, |c| c.shading == Some(RED)).is_empty(), "T41: one undo takes all of it back");
    s.key("cmd-shift-z");
    assert_eq!(places(&mut s, |c| c.shading == Some(RED)).len(), 4, "T41: and redo puts it back");
    // The whole table.
    drop(s);
    let mut s = table();
    select(&mut s, (0, 0), (SIDE - 1, SIDE - 1));
    shade(&mut s, Some(RED));
    assert_eq!(places(&mut s, |c| c.shading == Some(RED)).len(), SIDE * SIDE, "T34: the whole table");
}

fn t37_caret_only() {
    let mut s = table();
    caret_in(&mut s, 2, 0);
    shade(&mut s, Some(RED));
    assert_eq!(places(&mut s, |c| c.shading == Some(RED)), vec![(2, 0)], "T37: the caret's cell only");
    // Within one cell: the same.
    drop(s);
    let mut s = table();
    select(&mut s, (1, 1), (1, 1));
    shade(&mut s, Some(RED));
    assert_eq!(places(&mut s, |c| c.shading == Some(RED)), vec![(1, 1)], "T37: one cell");
}

/// T38 and T40: no fill, vertical alignment, text direction, margins, no-wrap and the cell's borders, each for a row, a column and a rectangle.
fn t40_every_command() {
    use ibis_doc_model::{CellAnchor, CellDirection};
    type Apply = fn(&mut Scenario);
    type Seen = fn(&FlowCell) -> bool;
    let commands: [(&str, Apply, Seen); 6] = [
        ("no fill", |s| {
            shade(s, Some(RED));
            s.update(|e, _, cx| e.edit_table(|r, c, _| TableEdit::Shading { cells: vec![(r, c)], color: None }, cx));
        }, |c| c.shading.is_none()),
        ("anchor", |s| s.update(|e, _, cx| e.edit_table(|r, c, _| TableEdit::Anchor { cells: vec![(r, c)], anchor: CellAnchor::Bottom }, cx)), |c| c.anchor == CellAnchor::Bottom),
        ("direction", |s| s.update(|e, _, cx| e.edit_table(|r, c, _| TableEdit::Direction { cells: vec![(r, c)], direction: CellDirection::BtLr }, cx)), |c| c.direction == CellDirection::BtLr),
        ("margins", |s| s.update(|e, _, cx| e.edit_table(|r, c, _| TableEdit::Margins { cells: vec![(r, c)], margins: [1000, 2000, 3000, 4000] }, cx)), |c| c.margins == [1000, 2000, 3000, 4000]),
        ("no wrap", |s| s.update(|e, _, cx| e.edit_table(|r, c, _| TableEdit::NoWrap { cells: vec![(r, c)], no_wrap: true }, cx)), |c| c.no_wrap),
        ("border colour", |s| {
            s.update(|e, _, cx| {
                e.choose_cell_border_edge(Some(0), cx);
                e.set_cell_border_color(Rgb(0x112233), cx);
            })
        }, |c| c.own_borders[0].as_ref().and_then(|b| b.as_ref()).is_some_and(|b| b.color == Rgb(0x112233))),
    ];
    for (name, apply, seen) in commands {
        for (what, from, to, want) in [
            ("a row", (1, 0), (1, 2), vec![(1, 0), (1, 1), (1, 2)]),
            ("a column", (0, 1), (2, 1), vec![(0, 1), (1, 1), (2, 1)]),
            ("a rectangle", (0, 0), (1, 1), vec![(0, 0), (0, 1), (1, 0), (1, 1)]),
        ] {
            let mut s = table();
            select(&mut s, from, to);
            let before = places(&mut s, seen);
            apply(&mut s);
            let after = places(&mut s, seen);
            drop(s);
            let changed: Vec<_> = after.iter().copied().filter(|p| !before.contains(p)).collect();
            if name == "no fill" {
                assert!(want.iter().all(|p| after.contains(p)), "T38 {what}: the cells have no fill");
            } else {
                assert_eq!(changed, want, "T40 {name}, {what}: every selected cell and no other");
            }
        }
    }
}

/// T40 (rule, D5): the commands made for the caret's cell (`cells: vec![(r, c)]` in a closure of `edit_table`) are widened to the selection in the one place, `edit_table` (`on_selected_cells`); no
/// code runs a `TableEdit::{Shading, Anchor, Direction, Margins, NoWrap}` of its own around it.
fn t40_rule() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut bad = Vec::new();
    for file in ["toolbar.rs", "editing.rs", "mini_toolbar.rs", "table_size_panel.rs", "cell_borders.rs", "table_convert.rs", "table_formula_panel.rs", "dialog_hooks.rs", "event_hooks.rs"] {
        let Ok(text) = std::fs::read_to_string(root.join(file)) else { continue };
        for (n, line) in text.lines().enumerate() {
            let makes = ["TableEdit::Shading", "TableEdit::Anchor", "TableEdit::Direction", "TableEdit::Margins", "TableEdit::NoWrap"].iter().any(|v| line.contains(v));
            if makes && line.contains("cells:") && !line.contains("edit_table(") && !line.trim_start().starts_with("//") {
                bad.push(format!("{file}:{}", n + 1));
            }
        }
    }
    let editing = std::fs::read_to_string(root.join("editing.rs")).unwrap_or_default();
    assert!(editing.contains("fn on_selected_cells") && editing.contains("self.on_selected_cells(table, edit(row, cell, column))"), "edit_table widens the command to the selected cells");
    assert!(bad.is_empty(), "a cell command with a cell list of its own, outside edit_table: {bad:?}");
}

fn find<'a>(entries: &'a [crate::shell::chrome::MenuEntry], id: &str) -> Option<&'a crate::shell::chrome::MenuItem> {
    use crate::shell::chrome::MenuEntry;
    for e in entries {
        match e {
            MenuEntry::Item(i) if i.id == id => return Some(i),
            MenuEntry::Submenu(sub) => {
                if let Some(found) = find(&sub.items, id) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

/// T22-T24 (R11, D3): 表のサイズ (`docx.table.size`) is in the menu bar's 表のレイアウト menu and in the right-click menu of a table, enabled, and runs the same command as the old 書式 menu's: it opens the panel
/// with the caret's cell's width and height. Outside a table the right-click menu has none.
fn t22_entries() {
    use crate::shell::menu_context::ContextMenu;
    let mut s = table();
    caret_in(&mut s, 1, 1);
    let popup = s.with(|e, _| e.doc_body_popup_entries());
    let item = find(&popup, "docx.table.size").expect("T24: the right-click menu of a table has 表のサイズ");
    assert!(!item.disabled, "T24: and it is enabled");
    let bar = s.with(|e, _| e.menu_bar_all());
    let layout = bar.contexts.iter().find(|(c, _)| *c == ContextMenu::TableLayout).map(|(_, items)| items.clone()).expect("T22/T23: the table layout menu is on the bar in a table");
    let item = find(&layout, "docx.table.size").expect("T23: the table layout menu has 表のサイズ");
    assert!(!item.disabled, "T23: and it is enabled");
    let handler = item.handler.clone().expect("T28: it has a handler");
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.table_size.is_none())), "setup: the panel is closed");
    s.update(|e, w, cx| handler(e, w, cx));
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.table_size.is_some())), "T28: the panel is open");
    drop(s);
    // Outside a table: none in the right-click menu.
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (_, id, _) = super::scenarios::text_paragraph(&mut s, 0);
    s.click_text(FlowPos::new(id, 0));
    let popup = s.with(|e, _| e.doc_body_popup_entries());
    assert!(find(&popup, "docx.table.size").is_none(), "T27: no 表のサイズ outside a table");
}

// ---- R1-R10: a table's column and row borders dragged (T1-T14) ----

/// The window position of page point (`x`, `y`) on page `page`.
fn at_page(s: &mut Scenario, page: usize, x: f32, y: f32) -> (f32, f32) {
    s.with(|e, _| {
        let (origin, k) = e.page_origin_pane(page, false).expect("the page");
        (f32::from(origin.x) + x * k, f32::from(origin.y) + y * k)
    })
}

/// The place (x, y, w, h) in points of the cell at `row`, `col` on page 0.
fn cell_box(s: &mut Scenario, row: u32, col: u32) -> (f32, f32, f32, f32) {
    s.with(|e, _| e.flow_cells().iter().find(|c| c.page == 0 && c.row == row && c.col == col).map(|c| (c.x, c.y, c.w, c.h)).expect("a cell"))
}

fn columns(s: &mut Scenario) -> Vec<i64> {
    let doc = s.document();
    let Some(Block::Table(t)) = doc.body.iter().find(|b| matches!(b, Block::Table(_))) else { panic!("a table") };
    t.columns.clone()
}

fn first_row_height(s: &mut Scenario) -> ibis_doc_model::RowHeight {
    let doc = s.document();
    let Some(Block::Table(t)) = doc.body.iter().find(|b| matches!(b, Block::Table(_))) else { panic!("a table") };
    t.rows[0].height
}

fn cursor(s: &mut Scenario) -> Option<gpui_kit::CursorStyle> {
    s.with(|e, _| e.table_border_cursor())
}

/// T1, T2, T4: the cursor over a column border and a row border, and not over a cell.
fn t01_t04_cursors() {
    use crate::shell::border_drag::BorderAxis;
    let mut s = table();
    let (x, y, w, h) = cell_box(&mut s, 0, 0);
    let on_column = at_page(&mut s, 0, x + w, y + h / 2.0);
    s.hover(on_column);
    assert_eq!(cursor(&mut s), Some(BorderAxis::Column.cursor()), "T1: left-right over a column border");
    let on_row = at_page(&mut s, 0, x + w / 2.0, y + h);
    s.hover(on_row);
    assert_eq!(cursor(&mut s), Some(BorderAxis::Row.cursor()), "T2: up-down over a row border");
    let inside = at_page(&mut s, 0, x + w / 2.0, y + h / 2.0);
    s.hover(inside);
    assert_eq!(cursor(&mut s), None, "T4: the inside of a cell keeps the text cursor");
    let far = at_page(&mut s, 0, x + w + 20.0, y + h / 2.0);
    s.hover(far);
    assert_eq!(cursor(&mut s), None, "T4: away from the border it is back");
}

/// W1 (Word 365, measured at 100, 125, 150, 175, 200 and 300% by `scripts/corpus/k0355_word_border_drag_win.ps1` and `k0355_word_w1_zoom_win.ps1`): the resize cursor is 4 device pixels wide on a
/// column border and on a row border, whatever the zoom (the line and 2 px each side, the edge pixels left out here as the pointer's place is a fraction of one), not so many points: the grip is in pixels.
fn w1_grip_at_zooms() {
    use crate::shell::border_drag::BorderAxis;
    for menu in ["view.zoom-100", "view.zoom-200"] {
        let mut s = table();
        s.menu(menu);
        s.settle();
        let (x, y, w, h) = cell_box(&mut s, 0, 0);
        let k = s.with(|e, _| e.page_origin_pane(0, false).expect("the page").1);
        let (bx, by) = at_page(&mut s, 0, x + w, y + h / 2.0);
        let (rx, ry) = at_page(&mut s, 0, x + w / 2.0, y + h);
        let on = |s: &mut Scenario, at: (f32, f32)| {
            s.hover(at);
            cursor(s)
        };
        for dx in [-4, -3, -1, 0, 1, 3, 4] {
            let want = (dx as f32).abs() <= 1.0;
            assert_eq!(on(&mut s, (bx + dx as f32, by)) == Some(BorderAxis::Column.cursor()), want, "{menu}: column border, {dx} px from the line (k = {k})");
            assert_eq!(on(&mut s, (rx, ry + dx as f32)) == Some(BorderAxis::Row.cursor()), want, "{menu}: row border, {dx} px from the line (k = {k})");
        }
    }
}

/// T5, T13: dragging a column border changes the two columns it lies between (the table as wide as it was); the press is not a
/// selection; one undo step takes it back exactly, redo puts it back.
fn t05_t13_column_drag() {
    let mut s = table();
    let caret = s.with(|e, _| e.doc_state().and_then(|st| st.caret));
    let before = columns(&mut s);
    let (x, y, w, h) = cell_box(&mut s, 0, 0);
    let from = at_page(&mut s, 0, x + w, y + h / 2.0);
    let to = at_page(&mut s, 0, x + w + 30.0, y + h / 2.0);
    let undo = s.with(|e, _| e.document.undo_len());
    s.drag(from, to);
    let after = columns(&mut s);
    let pt = |emu: i64| emu as f32 / 12700.0;
    // Word (cm ruler, measured): without Alt the border goes to the 0.25 cm grid from the table's left edge (the nearest to where the pointer put it: within half a step of 30 pt more); with Alt
    // it is exactly where the pointer is (below).
    let grid = 0.25 * 72.0 / 2.54;
    let left = pt(after[0]);
    // The grid is counted from the text area's left edge, to the border's outer edge (its centre and half its line; `snapped_column_line`).
    let margin = s.with(|e, _| crate::flow_layout::pages(e.flow().expect("a document"), &e.resources).pages[0].text_area[0]);
    let half = cells(&mut s)[0][0].borders[1].as_ref().map_or(0.0, |b| pt(b.width) / 2.0);
    let on_grid = x + left + half - margin;
    assert!(((on_grid / grid).round() * grid - on_grid).abs() < 0.06, "T5/3: the border's outer edge is on the 0.25 cm grid from the margin ({on_grid} pt, half line {half})");
    assert!((left - pt(before[0]) - 30.0).abs() <= grid / 2.0 + 0.02, "T5: the left column is 30 pt wider to within half a step ({} -> {})", pt(before[0]), left);
    assert!((pt(after[1]) - pt(before[1]) + (left - pt(before[0]))).abs() < 0.3, "T5: the next column as much narrower");
    assert_eq!(after.iter().sum::<i64>(), before.iter().sum::<i64>(), "T5: the table is as wide as it was");
    assert_eq!(s.with(|e, _| e.doc_state().and_then(|st| st.caret)), caret, "T5: the press did not move the caret");
    assert_eq!(s.with(|e, _| e.document.undo_len()), undo + 1, "T13: one undo step");
    s.key("cmd-z");
    assert_eq!(columns(&mut s), before, "T13: undone, the columns are as before");
    s.key("cmd-shift-z");
    assert_eq!(columns(&mut s), after, "T13: redone");
    // Alt: no snap, the border is where the pointer is (Word, measured).
    drop(s);
    let mut s = table();
    let before = columns(&mut s);
    let (x, y, w, h) = cell_box(&mut s, 0, 0);
    let (from, to) = (at_page(&mut s, 0, x + w, y + h / 2.0), at_page(&mut s, 0, x + w + 30.0, y + h / 2.0));
    s.drag_with(from, to, gpui_kit::Modifiers { alt: true, ..Default::default() });
    let after = columns(&mut s);
    assert!((pt(after[0]) - pt(before[0]) - 30.0).abs() < 0.3, "T5 Alt: the left column is exactly 30 pt wider ({} -> {})", pt(before[0]), pt(after[0]));
    // Shift: the column alone, the table grows.
    drop(s);
    let mut s = table();
    let before = columns(&mut s);
    let (x, y, w, h) = cell_box(&mut s, 0, 0);
    let (from, to) = (at_page(&mut s, 0, x + w, y + h / 2.0), at_page(&mut s, 0, x + w + 20.0, y + h / 2.0));
    s.drag_with(from, to, gpui_kit::Modifiers { shift: true, ..Default::default() });
    let after = columns(&mut s);
    assert_eq!(after[1], before[1], "T6: with Shift the next column keeps its width");
    assert!(after[0] > before[0], "T6: and the one dragged is wider");
    // Ctrl (Word, measured): the change is shared equally among all the columns after it, the table as wide as it was.
    if !cfg!(target_os = "macos") {
        drop(s);
        let mut s = table();
        let before = columns(&mut s);
        let (x, y, w, h) = cell_box(&mut s, 0, 0);
        let (from, to) = (at_page(&mut s, 0, x + w, y + h / 2.0), at_page(&mut s, 0, x + w + 20.0, y + h / 2.0));
        s.drag_with(from, to, gpui_kit::Modifiers { control: true, ..Default::default() });
        let after = columns(&mut s);
        assert!(after[0] > before[0], "T6: Ctrl: the column dragged is wider");
        assert_eq!(after[1], after[2], "T6: Ctrl: the columns after it share the change equally");
        assert!(after[1] < before[1], "T6: Ctrl: and are narrower");
        assert!((after.iter().sum::<i64>() - before.iter().sum::<i64>()).abs() < 3 * 635, "T6: Ctrl: the table is as wide as it was");
    }
}

/// T7, T10: a row border's drag sets the row's height (at least); the last column's border narrows the table.
fn t07_row_drag_and_last_column() {
    let mut s = table();
    let (x, y, w, h) = cell_box(&mut s, 0, 0);
    let (from, to) = (at_page(&mut s, 0, x + w / 2.0, y + h), at_page(&mut s, 0, x + w / 2.0, y + h + 25.0));
    s.drag(from, to);
    match first_row_height(&mut s) {
        ibis_doc_model::RowHeight::AtLeast(emu) => assert!((emu as f32 / 12700.0 - h - 25.0).abs() < 0.3, "T7: the row is 25 pt taller ({} pt)", emu as f32 / 12700.0),
        other => panic!("T7: at least: {other:?}"),
    }
    drop(s);
    let mut s = table();
    let before = columns(&mut s);
    let (x, y, w, h) = cell_box(&mut s, 0, 2);
    let (from, to) = (at_page(&mut s, 0, x + w, y + h / 2.0), at_page(&mut s, 0, x + w - 10.0, y + h / 2.0));
    s.drag(from, to);
    let after = columns(&mut s);
    assert_eq!(after[0], before[0], "T10: the other columns keep their width");
    assert!(after[2] < before[2], "T10: the last column is narrower, the table with it");
}

/// T11 (Word, measured: W6): a table inside a cell has borders of its own; dragging the inner one changes the inner table's columns only (the outer table's stay). T12: a border is dragged no
/// narrower than the minimum (`MIN_SIZE_PT`, the cell is never 0 wide) and no farther than the room next to it (the first column dragged far left or far right).
fn t11_t12_nested_and_limits() {
    let mut s = table();
    let outer_before = columns(&mut s);
    caret_in(&mut s, 0, 0);
    s.update(|e, _, cx| e.insert_table(2, 2, cx));
    s.settle();
    let nested = |s: &mut Scenario| -> Vec<i64> {
        let doc = s.document();
        let Some(Block::Table(t)) = doc.body.iter().find(|b| matches!(b, Block::Table(_))) else { panic!("a table") };
        t.rows[0].cells[0].blocks.iter().find_map(|b| if let Block::Table(n) = b { Some(n.columns.clone()) } else { None }).expect("the nested table")
    };
    let inner_before = nested(&mut s);
    // The inner table's first cell: its box is the cell at the caret.
    let cells_geometry = s.with(|e, _| e.flow_cells());
    let inner_table = cells_geometry.iter().map(|c| c.table).max().expect("tables");
    let first = cells_geometry.iter().find(|c| c.table == inner_table && c.row == 0 && c.col == 0).expect("the inner first cell").clone();
    let (from, to) = (at_page(&mut s, first.page, first.x + first.w, first.y + first.h / 2.0), at_page(&mut s, first.page, first.x + first.w + 10.0, first.y + first.h / 2.0));
    s.drag_with(from, to, gpui_kit::Modifiers { alt: true, ..Default::default() });
    assert_ne!(nested(&mut s), inner_before, "T11: the inner table's columns changed");
    assert_eq!(columns(&mut s), outer_before, "T11: the outer table's columns did not");
    // T12: far to the left: the first column of the outer table is not narrower than the minimum, and not 0.
    drop(s);
    let mut s = table();
    let (x, y, w, h) = cell_box(&mut s, 0, 0);
    let (from, to) = (at_page(&mut s, 0, x + w, y + h / 2.0), at_page(&mut s, 0, x - 20.0, y + h / 2.0));
    s.drag_with(from, to, gpui_kit::Modifiers { alt: true, ..Default::default() });
    let first = columns(&mut s)[0] as f32 / 12700.0;
    assert!(first >= 2.0 - 0.1 && first < 10.0, "T12: dragged far left the column stops at the minimum ({first} pt)");
    drop(s);
    let mut s = table();
    let before = columns(&mut s);
    let (x, y, w, h) = cell_box(&mut s, 0, 0);
    let (from, to) = (at_page(&mut s, 0, x + w, y + h / 2.0), at_page(&mut s, 0, x + w + 300.0, y + h / 2.0));
    s.drag_with(from, to, gpui_kit::Modifiers { alt: true, ..Default::default() });
    let after = columns(&mut s);
    assert!(after[1] as f32 / 12700.0 >= 2.0 - 0.1, "T12: the next column keeps the minimum ({} pt)", after[1] as f32 / 12700.0);
    assert_eq!(after.iter().sum::<i64>(), before.iter().sum::<i64>(), "T12: the table is as wide as it was");
}

/// T14: Esc during the drag takes it back; the mouse up after changes nothing.
fn t14_escape() {
    use gpui_kit::*;
    let mut s = table();
    let before = columns(&mut s);
    let undo = s.with(|e, _| e.document.undo_len());
    let (x, y, w, h) = cell_box(&mut s, 0, 0);
    let (from, to) = (at_page(&mut s, 0, x + w, y + h / 2.0), at_page(&mut s, 0, x + w + 30.0, y + h / 2.0));
    let (a, b) = (point(px(from.0), px(from.1)), point(px(to.0), px(to.1)));
    s.dispatch(vec![
        PlatformInput::MouseMove(MouseMoveEvent { position: a, ..Default::default() }),
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: a, click_count: 1, ..Default::default() }),
        PlatformInput::MouseMove(MouseMoveEvent { position: b, pressed_button: Some(MouseButton::Left), ..Default::default() }),
    ]);
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.border_drag.is_some())), "T14: the drag is on");
    s.key("escape");
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.border_drag.is_none())), "T14: Esc ended it");
    s.dispatch(vec![PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: b, click_count: 1, ..Default::default() })]);
    assert_eq!(columns(&mut s), before, "T14: nothing changed");
    assert_eq!(s.with(|e, _| e.document.undo_len()), undo, "T14: no undo step");
    // The button let go where nothing saw it (outside the window): the next move ends the drag without leaving it on.
    s.dispatch(vec![
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: a, click_count: 1, ..Default::default() }),
        PlatformInput::MouseMove(MouseMoveEvent { position: b, pressed_button: Some(MouseButton::Left), ..Default::default() }),
        PlatformInput::MouseMove(MouseMoveEvent { position: b, pressed_button: None, ..Default::default() }),
    ]);
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.border_drag.is_none())), "T14: a move with no button ends the drag");
}

// ---- R13, R14: the screen's dashed grid lines of a table with no borders (T44, T45, T47, T52) ----

/// The `bare` sides (bits 0 top, 1 right, 2 bottom, 3 left) of every cell of the first table on page 0.
fn bare_sides(s: &mut Scenario) -> Vec<u8> {
    s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let pagination = crate::flow_layout::pages(doc, &e.resources);
        pagination.pages[0].items.iter().filter_map(|it| if let crate::flow_layout::Item::Cell { bare, .. } = it { Some(*bare) } else { None }).collect()
    })
}

/// T44, T45: a table with no borders has the grid line on every side of every cell; one with borders on none; a table with borders on some sides only
/// has it on the others.
fn t44_t45_bare_sides() {
    let mut s = table();
    let with_borders = bare_sides(&mut s);
    assert_eq!(with_borders.len(), SIDE * SIDE, "T45: a layout item for each cell");
    assert!(with_borders.iter().all(|b| *b == 0), "T45: a table with borders has no bare side ({with_borders:?})");
    let (table_id, none, some) = s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let Some(Block::Table(t)) = doc.body.iter().find(|b| matches!(b, Block::Table(_))) else { panic!("a table") };
        let mut none = t.clone();
        for row in &mut none.rows {
            for cell in &mut row.cells {
                cell.borders = [None; 4];
            }
        }
        // Only the bottom side of the first row's cells has a border.
        let mut some = none.clone();
        let line = t.rows[0].cells[0].borders[2];
        for cell in &mut some.rows[0].cells {
            cell.borders[2] = line;
        }
        (t.id, none, some)
    });
    let replace = |s: &mut Scenario, table: ibis_doc_model::FlowTable| {
        s.update(move |e, _, cx| {
            let doc = e.flow().expect("a document");
            let (container, index) = ibis_doc_model::flow_command::locate(doc, table_id).expect("the table");
            e.run_flow(vec![ibis_doc_model::FlowCommand::ReplaceBlockRange { container, index, remove: 1, blocks: vec![Block::Table(table)] }], cx);
        });
        s.settle();
    };
    replace(&mut s, none);
    assert!(bare_sides(&mut s).iter().all(|b| *b == 0b1111), "T44: no border: every side of every cell is a grid line");
    replace(&mut s, some);
    let sides = bare_sides(&mut s);
    assert!(sides[..SIDE].iter().all(|b| *b == 0b1011), "T45: the first row has a border below, so no grid line there ({sides:?})");
    assert!(sides[SIDE..].iter().all(|b| *b == 0b1111), "T45: the other rows have all four");
}

/// T47: the grid lines are switched from 表のレイアウト, on by default (Word: View Gridlines, measured: on for a new window), and only in a table.
fn t47_switch() {
    use crate::shell::menu_context::ContextMenu;
    let mut s = table();
    caret_in(&mut s, 1, 1);
    assert!(s.with(|e, _| e.resources.table_gridlines), "T47: on by default");
    let bar = s.with(|e, _| e.menu_bar_all());
    let layout = bar.contexts.iter().find(|(c, _)| *c == ContextMenu::TableLayout).map(|(_, items)| items.clone()).expect("the table layout menu");
    let item = find(&layout, "docx.table.gridlines").expect("T47: the table layout menu has the switch");
    assert!(!item.disabled && item.checked, "T47: enabled, and checked while on");
    let handler = item.handler.clone().expect("a handler");
    s.update(|e, w, cx| handler(e, w, cx));
    s.settle();
    assert!(!s.with(|e, _| e.resources.table_gridlines), "T47: the switch turned it off");
    let bar = s.with(|e, _| e.menu_bar_all());
    let layout = bar.contexts.iter().find(|(c, _)| *c == ContextMenu::TableLayout).map(|(_, items)| items.clone()).expect("the table layout menu");
    assert!(!find(&layout, "docx.table.gridlines").expect("the switch").checked, "T47: and it is not checked");
}

/// T52, D6: the grid lines are painted on the screen only: the paint of a page keeps them out of print, and nothing else reads the switch.
fn t52_screen_only() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let paint = std::fs::read_to_string(root.join("src/page_view.rs")).expect("page_view.rs");
    assert!(paint.contains("if !print && table_gridlines && *bare != 0"), "T46/T52: the grid lines are painted when not printing");
    for (file, source) in [("toolbar.rs", "src/toolbar.rs"), ("editing.rs", "src/editing.rs"), ("save", "src/save.rs")] {
        let Ok(text) = std::fs::read_to_string(root.join(source)) else { continue };
        let uses = text.matches("table_gridlines").count();
        assert!(file != "save" && file != "editing.rs" || uses == 0, "D6: {source} does not read the screen's switch");
    }
    // The page grid (表示 > グリッド線) is another setting.
    assert!(!paint.contains("gridlines_open"), "D6: the page grid's switch is not the table's");
}

/// W4 (Word 365, `alt-drag-ruler.png`): while a column border is dragged with Alt the ruler shows the width of each stretch (margin, the columns, the rest of the page), summing to the page's width;
/// without Alt, or without a drag, it shows none.
fn w4_ruler_figures() {
    use gpui_kit::{point, px, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput};
    let mut s = table();
    let (x, y, w, h) = cell_box(&mut s, 0, 0);
    let (from, to) = (at_page(&mut s, 0, x + w, y + h / 2.0), at_page(&mut s, 0, x + w + 30.0, y + h / 2.0));
    assert!(s.with(|e, _| e.alt_drag_ruler_figures()).is_none(), "no drag: no figures");
    let alt = Modifiers { alt: true, ..Default::default() };
    let at = |p: (f32, f32)| point(px(p.0), px(p.1));
    s.dispatch(vec![
        PlatformInput::MouseMove(MouseMoveEvent { position: at(from), modifiers: alt, ..Default::default() }),
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: at(from), click_count: 1, modifiers: alt, ..Default::default() }),
        PlatformInput::MouseMove(MouseMoveEvent { position: at(to), pressed_button: Some(MouseButton::Left), modifiers: alt, ..Default::default() }),
    ]);
    let figures = s.with(|e, _| e.alt_drag_ruler_figures()).expect("W4: figures while Alt drags a border");
    assert_eq!(figures.len(), SIDE + 2, "W4: the margin, each column, the rest of the page");
    let page = s.with(|e, _| e.presentation().flow.as_ref().map(|d| d.page.size.width as f32 / 12_700.0)).expect("a page");
    assert!((figures.iter().map(|f| f.2).sum::<f32>() - page).abs() < 0.1, "W4: the stretches fill the page's width");
    assert!((figures[1].2 - (x + w - figures[0].1 + 30.0)).abs() < 0.5 || figures[1].2 > w, "W4: the dragged column is wider");
    s.dispatch(vec![PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: at(to), click_count: 1, modifiers: alt, ..Default::default() })]);
    assert!(s.with(|e, _| e.alt_drag_ruler_figures()).is_none(), "W4: the figures go with the drag");
    // Without Alt: none.
    drop(s);
    let mut s = table();
    let (x, y, w, h) = cell_box(&mut s, 0, 0);
    let (from, to) = (at_page(&mut s, 0, x + w, y + h / 2.0), at_page(&mut s, 0, x + w + 30.0, y + h / 2.0));
    s.dispatch(vec![
        PlatformInput::MouseMove(MouseMoveEvent { position: at(from), ..Default::default() }),
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: at(from), click_count: 1, ..Default::default() }),
        PlatformInput::MouseMove(MouseMoveEvent { position: at(to), pressed_button: Some(MouseButton::Left), ..Default::default() }),
    ]);
    assert!(s.with(|e, _| e.alt_drag_ruler_figures()).is_none(), "W4: no figures without Alt");
}

fn pt(emu: i64) -> f32 {
    emu as f32 / 12700.0
}

/// T9 (Word, measured W5): a cell merged across a border has no border there in its own row (no cursor), the border is there in the rows that are not merged and moves the columns below it
/// while the merged cell's width (the sum of the two columns) stays; the merged cell's right border moves in every row. A cell merged down has no border where it goes on.
fn t09_merged() {
    use crate::shell::border_drag::BorderAxis;
    let mut s = table();
    caret_in(&mut s, 0, 0);
    s.update(|e, _, cx| e.merge_right_cell(cx));
    s.settle();
    let before = columns(&mut s);
    let (x0, y0, w0, h0) = cell_box(&mut s, 0, 0);
    assert!((w0 - pt(before[0] + before[1])).abs() < 0.5, "the merged cell is two columns wide");
    let inside = at_page(&mut s, 0, x0 + pt(before[0]), y0 + h0 / 2.0);
    s.hover(inside);
    assert_eq!(cursor(&mut s), None, "T9: no border inside the merged cell");
    let (x1, y1, w1, h1) = cell_box(&mut s, 1, 0);
    let (from, to) = (at_page(&mut s, 0, x1 + w1, y1 + h1 / 2.0), at_page(&mut s, 0, x1 + w1 + 20.0, y1 + h1 / 2.0));
    s.hover(from);
    assert_eq!(cursor(&mut s), Some(BorderAxis::Column.cursor()), "T9: the same line is a border in an unmerged row");
    s.drag_with(from, to, gpui_kit::Modifiers { alt: true, ..Default::default() });
    let after = columns(&mut s);
    assert!(after[0] > before[0] && after[1] < before[1], "T9: the columns on either side of it move");
    assert_eq!(after[0] + after[1], before[0] + before[1], "T9: the merged cell keeps its width");
    // The merged cell's right border, in the merged row.
    let (x0, y0, w0, h0) = cell_box(&mut s, 0, 0);
    let (from, to) = (at_page(&mut s, 0, x0 + w0, y0 + h0 / 2.0), at_page(&mut s, 0, x0 + w0 + 20.0, y0 + h0 / 2.0));
    let before = columns(&mut s);
    s.drag_with(from, to, gpui_kit::Modifiers { alt: true, ..Default::default() });
    let after = columns(&mut s);
    assert!(after[1] > before[1] && after[2] < before[2], "T9: the merged cell's right border moves the second and third columns");
    // Merged down: no border where the cell goes on.
    drop(s);
    let mut s = table();
    caret_in(&mut s, 0, 2);
    s.update(|e, _, cx| e.merge_below_cell(cx));
    s.settle();
    let (x, y, w, _) = cell_box(&mut s, 1, 0);
    let on_open_row = at_page(&mut s, 0, x + w / 2.0, y);
    s.hover(on_open_row);
    assert_eq!(cursor(&mut s), Some(BorderAxis::Row.cursor()), "T9: the row border is there in an unmerged column");
    let (x, y, w, _) = cell_box(&mut s, 1, 2);
    let inside = at_page(&mut s, 0, x + w / 2.0, y);
    s.hover(inside);
    assert_eq!(cursor(&mut s), None, "T9: and not where the merged cell goes on");
}

/// T15: the guide line of a border being dragged is made while the button is down and gone when it comes up.
fn t15_guide() {
    use gpui_kit::{point, px, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput};
    let mut s = table();
    let (x, y, w, h) = cell_box(&mut s, 0, 0);
    let (from, to) = (at_page(&mut s, 0, x + w, y + h / 2.0), at_page(&mut s, 0, x + w + 30.0, y + h / 2.0));
    let at = |p: (f32, f32)| point(px(p.0), px(p.1));
    let black = gpui_kit::hsla(0.0, 0.0, 0.0, 1.0);
    assert!(s.with(|e, _| e.table_border_guide(0, 1.0, black).is_none()), "no drag, no guide");
    s.dispatch(vec![
        PlatformInput::MouseMove(MouseMoveEvent { position: at(from), ..Default::default() }),
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: at(from), click_count: 1, ..Default::default() }),
        PlatformInput::MouseMove(MouseMoveEvent { position: at(to), pressed_button: Some(MouseButton::Left), ..Default::default() }),
    ]);
    assert!(s.with(|e, _| e.table_border_guide(0, 1.0, black).is_some()), "T15: the guide shows while dragging");
    s.dispatch(vec![PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: at(to), click_count: 1, ..Default::default() })]);
    assert!(s.with(|e, _| e.table_border_guide(0, 1.0, black).is_none()), "T15: and is gone after");
}

/// T16: with a touch (or pen) the border is gripped within half of a 7 mm target, which the mouse's 2 px is not.
fn t16_touch() {
    use crate::shell::border_drag::BorderAxis;
    let mut s = table();
    let (x, y, w, h) = cell_box(&mut s, 0, 0);
    let near = at_page(&mut s, 0, x + w, y + h / 2.0);
    let k = s.with(|e, _| e.page_origin_pane(0, false).expect("the page").1);
    let off = (near.0 + 9.0, near.1);
    s.hover(off);
    assert_eq!(cursor(&mut s), None, "a mouse does not grip 9 px away");
    s.update(|e, _, _| e.set_touch_seen(true));
    s.hover(off);
    let touched = cursor(&mut s);
    assert_eq!(touched, Some(BorderAxis::Column.cursor()), "T16: a finger grips 9 px away (the target is 13.2 px each side at zoom {k})");
}

/// T17: the widths a drag made are in the saved file and read again.
fn t17_saved() {
    let mut s = table();
    let before = columns(&mut s);
    let (x, y, w, h) = cell_box(&mut s, 0, 0);
    let (from, to) = (at_page(&mut s, 0, x + w, y + h / 2.0), at_page(&mut s, 0, x + w + 30.0, y + h / 2.0));
    s.drag_with(from, to, gpui_kit::Modifiers { alt: true, ..Default::default() });
    let after = columns(&mut s);
    assert_ne!(after, before);
    s.save_as("test-issue355-drag.docx");
    s.reload_saved();
    assert_eq!(columns(&mut s), after, "T17: the widths are as dragged after saving and reading again");
}

/// T18: the drag is in points whatever the zoom: 30 pt of border is 30 x k pixels.
fn t18_zoom() {
    for menu in ["view.zoom-100", "view.zoom-200"] {
        let mut s = table();
        s.menu(menu);
        s.settle();
        let before = columns(&mut s);
        let k = s.with(|e, _| e.page_origin_pane(0, false).expect("the page").1);
        let (x, y, w, h) = cell_box(&mut s, 0, 0);
        let from = at_page(&mut s, 0, x + w, y + h / 2.0);
        s.drag_with(from, (from.0 + 30.0 * k, from.1), gpui_kit::Modifiers { alt: true, ..Default::default() });
        let after = columns(&mut s);
        assert!((pt(after[0] - before[0]) - 30.0).abs() < 0.3, "T18: {menu}: 30 pt wider ({} -> {})", pt(before[0]), pt(after[0]));
    }
}

/// T19: in the reading view (a view only) a border gives no cursor and a drag changes nothing.
fn t19_read_only() {
    let mut s = table();
    let before = columns(&mut s);
    s.menu("docx.view.read-mode");
    s.settle();
    assert!(s.with(|e, _| e.is_view_only_window()), "the reading view is a view only");
    let (x, y, w, h) = cell_box(&mut s, 0, 0);
    let from = at_page(&mut s, 0, x + w, y + h / 2.0);
    s.hover(from);
    assert_eq!(cursor(&mut s), None, "T19: no cursor over a border in a view only");
    s.drag(from, (from.0 + 30.0, from.1));
    assert_eq!(columns(&mut s), before, "T19: nothing was dragged");
}

/// T46, T48: the screen's grid lines switch (the window's `Resources`) is not in the file: saving with it on and off gives the same bytes.
fn t46_not_in_file() {
    let mut s = table();
    s.save_as("test-issue355-grid-a.docx");
    let a = std::fs::read(s.dir().join("test-issue355-grid-a.docx")).expect("saved");
    s.update(|e, _, _| e.resources.table_gridlines = !e.resources.table_gridlines);
    s.save_as("test-issue355-grid-b.docx");
    let b = std::fs::read(s.dir().join("test-issue355-grid-b.docx")).expect("saved");
    assert_eq!(a.len(), b.len(), "T46: the file is as long with the grid lines off");
    assert!(a == b, "T46/T48: the grid lines setting is not in the file");
}

/// Word 365 (`k0355_word_snap_win.ps1`, `snap.tsv`): the grid a column border snaps to depends on the ruler's unit: 0.25 cm for centimetres and inches (the same widths in both), 6 pt for
/// millimetres and points; the border's outer edge from the text area's left edge, less half the line.
fn t_units() {
    use crate::shell::editor::RulerUnit;
    for (unit, grid) in [(RulerUnit::Centimeters, 0.25 * 72.0 / 2.54), (RulerUnit::Inches, 0.25 * 72.0 / 2.54), (RulerUnit::Millimeters, 6.0), (RulerUnit::Points, 6.0)] {
        let mut s = table();
        s.update(|e, _, _| e.ruler_unit = unit);
        let (x, y, w, h) = cell_box(&mut s, 0, 0);
        let (from, to) = (at_page(&mut s, 0, x + w, y + h / 2.0), at_page(&mut s, 0, x + w + 30.0, y + h / 2.0));
        s.drag(from, to);
        let left = pt(columns(&mut s)[0]);
        let margin = s.with(|e, _| crate::flow_layout::pages(e.flow().expect("a document"), &e.resources).pages[0].text_area[0]);
        let half = cells(&mut s)[0][0].borders[1].as_ref().map_or(0.0, |b| pt(b.width) / 2.0);
        let on_grid = x + left + half - margin;
        assert!(((on_grid / grid).round() * grid - on_grid).abs() < 0.06, "{unit:?}: the border's outer edge is on the {grid} pt grid ({on_grid})");
    }
}

fn table_indent(s: &mut Scenario) -> i64 {
    let doc = s.document();
    let Some(Block::Table(t)) = doc.body.iter().find(|b| matches!(b, Block::Table(_))) else { panic!("a table") };
    t.indent
}

/// T3 (Word 365, `k0355_word_edge_win.ps1`, `edge2.log`): the table's left edge is a border (the resize cursor 3 px to its left): dragging it moves the first column's left side, the first column
/// gets narrower by what the indent gets larger, the right edge and the other columns stay (and the border snaps as the others). The top edge has no such border.
fn t03_edges() {
    use crate::shell::border_drag::BorderAxis;
    let mut s = table();
    let before = columns(&mut s);
    let indent = table_indent(&mut s);
    let (x, y, w, h) = cell_box(&mut s, 0, 0);
    let left = at_page(&mut s, 0, x, y + h / 2.0);
    s.hover(left);
    assert_eq!(cursor(&mut s), Some(BorderAxis::Column.cursor()), "T3: the cursor over the left edge");
    let to = at_page(&mut s, 0, x + 15.0, y + h / 2.0);
    s.drag_with(left, to, gpui_kit::Modifiers { alt: true, ..Default::default() });
    let after = columns(&mut s);
    let moved = table_indent(&mut s) - indent;
    assert!((pt(moved) - 15.0).abs() < 0.3, "T3: the indent is 15 pt more ({})", pt(moved));
    assert_eq!(after[0], before[0] - moved, "T3: the first column is as much narrower");
    assert_eq!(&after[1..], &before[1..], "T3: the other columns stay");
    s.key("cmd-z");
    assert_eq!((columns(&mut s), table_indent(&mut s)), (before.clone(), indent), "T3: one undo step");
    // The top edge: no border.
    let top = at_page(&mut s, 0, x + w / 2.0, y);
    s.hover(top);
    assert_eq!(cursor(&mut s), None, "T3: the top edge is not a border");
}

/// T49: a table with no borders has grid lines on a merged cell as one cell (all four sides, once) and on the outer cells holding a nested table (the nested one's own borders are its own). T51: the
/// guide of a border being dragged is made over the page's grid lines (a later child of the page than the lines).
fn t49_t51() {
    let mut s = table();
    let table_id = s.with(|e, _| match e.flow().expect("a document").body.iter().find(|b| matches!(b, Block::Table(_))) { Some(Block::Table(t)) => t.id, _ => panic!("a table") });
    let no_borders = |s: &mut Scenario| {
        s.update(move |e, _, cx| {
            let doc = e.flow().expect("a document");
            let Some(Block::Table(t)) = doc.body.iter().find(|b| matches!(b, Block::Table(_))) else { panic!("a table") };
            let mut none = t.clone();
            for row in &mut none.rows {
                for cell in &mut row.cells {
                    cell.borders = [None; 4];
                    cell.own_borders = [Some(None); 4];
                }
            }
            none.borders = [Some(None); 6];
            let (container, index) = ibis_doc_model::flow_command::locate(doc, table_id).expect("the table");
            e.run_flow(vec![ibis_doc_model::FlowCommand::ReplaceBlockRange { container, index, remove: 1, blocks: vec![Block::Table(none)] }], cx);
        });
        s.settle();
    };
    no_borders(&mut s);
    caret_in(&mut s, 0, 0);
    s.update(|e, _, cx| e.merge_right_cell(cx));
    s.settle();
    let sides = bare_sides(&mut s);
    assert_eq!(sides.len(), SIDE * SIDE - 1, "T49: the merged cell is one cell");
    assert!(sides.iter().all(|b| *b == 0b1111), "T49: every cell, the merged one too, has all four sides bare ({sides:?})");
    drop(s);
    let mut s = table();
    no_borders(&mut s);
    caret_in(&mut s, 1, 1);
    s.update(|e, _, cx| e.insert_table(2, 2, cx));
    s.settle();
    let sides = bare_sides(&mut s);
    assert_eq!(sides.iter().filter(|b| **b == 0b1111).count(), SIDE * SIDE, "T49: the outer cells are bare");
    assert_eq!(sides.iter().filter(|b| **b == 0).count(), 4, "T49: the nested table has its own borders and no grid line");
    // T51 (by the order the page is built in doc_ui.rs): the grid lines come before the guide.
    let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/doc_ui.rs")).expect("doc_ui.rs");
    let lines = source.find(".children(gridlines_element)").expect("the grid lines are a child of the page");
    let guide = source.find(".children(self.table_border_guide(").expect("the guide is a child of the page");
    assert!(lines < guide, "T51: the guide is made after the grid lines, so it shows over them");
}

// ---- The drag is one to one with the pointer; the layout's rounding of the edges is counted only where the snap puts the line (the review of 61fcfdd9e) ----
//
// Not changed by the fix (they hold on main before it, and say what the fix must not break): T5b, T6b, T11b, T10b (Alt). What the fix makes hold: T5/T13 (`t05_t13_column_drag`),
// T3b (`t_units`), and T10b (snap on a `w:gridBefore` table with no column-0 cell on the page), where the snap lands on the grid to the twip.

/// T5b: the mouse let go where it went down (with the snap and with Alt) leaves every width as it was, whatever the layout's rounding of the edges to 1/300 inch.
fn t05b_release_without_moving() {
    for alt in [false, true] {
        let mut s = table();
        let before = columns(&mut s);
        let (x, y, w, h) = cell_box(&mut s, 0, 0);
        let at = at_page(&mut s, 0, x + w, y + h / 2.0);
        s.drag_with(at, at, gpui_kit::Modifiers { alt, ..Default::default() });
        assert_eq!(columns(&mut s), before, "T5b: pressed and let go in the same place (alt {alt}): the widths are as they were");
    }
}

/// A table wider than the text: the layout fits its columns again (`shrunk_columns`), so the border is drawn tens of points from where the widths put it.
fn wide_table() -> Scenario {
    let mut s = table();
    let id = s.with(|e, _| match e.flow().expect("a document").body.iter().find(|b| matches!(b, Block::Table(_))) { Some(Block::Table(t)) => t.id, _ => panic!("a table") });
    let wide = 900 * 12_700;
    s.update(move |e, _, cx| {
        e.run_flow(vec![ibis_doc_model::FlowCommand::EditTable { table: id, edit: TableEdit::ColumnWidth { column: 0, width: wide } }], cx);
    });
    s.settle();
    s
}

/// T6b: in such a table the width changes by what the pointer moved (Alt: no snap), the next column by as much the other way (Next), the columns after it equally (Rest), and the table
/// is as wide as it was.
fn t06b_fitted_one_to_one() {
    let mut s = wide_table();
    let before = columns(&mut s);
    let (x, y, w, h) = cell_box(&mut s, 0, 0);
    assert!((w - pt(before[0])).abs() > 20.0, "T6b: the table is drawn narrower than its widths say (drawn {w} pt, widths {} pt)", pt(before[0]));
    let (from, to) = (at_page(&mut s, 0, x + w, y + h / 2.0), at_page(&mut s, 0, x + w + 12.0, y + h / 2.0));
    s.drag_with(from, to, gpui_kit::Modifiers { alt: true, ..Default::default() });
    let after = columns(&mut s);
    let moved = pt(after[0]) - pt(before[0]);
    assert!((moved - 12.0).abs() < 0.1, "T6b: the column is as much wider as the pointer moved ({moved} pt of 12)");
    assert!((pt(before[1]) - pt(after[1]) - moved).abs() < 0.1, "T6b: the next column is as much narrower ({} -> {})", pt(before[1]), pt(after[1]));
    assert!((after.iter().sum::<i64>() - before.iter().sum::<i64>()).abs() <= 635, "T6b: the table is as wide as it was");
    drop(s);
    if !cfg!(target_os = "macos") {
        let mut s = wide_table();
        let before = columns(&mut s);
        let (x, y, w, h) = cell_box(&mut s, 0, 0);
        let (from, to) = (at_page(&mut s, 0, x + w, y + h / 2.0), at_page(&mut s, 0, x + w + 12.0, y + h / 2.0));
        s.drag_with(from, to, gpui_kit::Modifiers { alt: true, control: true, ..Default::default() });
        let after = columns(&mut s);
        let moved = pt(after[0]) - pt(before[0]);
        assert!((moved - 12.0).abs() < 0.1, "T6b Ctrl: the column is as much wider as the pointer moved ({moved} pt of 12)");
        assert!((pt(after[1]) - pt(after[2])).abs() < 0.1, "T6b Ctrl: the columns after it are narrower by the same");
        assert!((after.iter().sum::<i64>() - before.iter().sum::<i64>()).abs() < 3 * 635, "T6b Ctrl: the table is as wide as it was");
    }
}

/// T11b: the inner table of a cell follows the pointer one to one (Alt), as the outer one does; its left edge is not the page's, so nothing may be counted from the leftmost cell.
fn t11b_nested_one_to_one() {
    let mut s = table();
    caret_in(&mut s, 0, 0);
    s.update(|e, _, cx| e.insert_table(2, 2, cx));
    s.settle();
    let nested = |s: &mut Scenario| -> Vec<i64> {
        let doc = s.document();
        let Some(Block::Table(t)) = doc.body.iter().find(|b| matches!(b, Block::Table(_))) else { panic!("a table") };
        t.rows[0].cells[0].blocks.iter().find_map(|b| if let Block::Table(n) = b { Some(n.columns.clone()) } else { None }).expect("the nested table")
    };
    let before = nested(&mut s);
    let geometry = s.with(|e, _| e.flow_cells());
    let inner = geometry.iter().map(|c| c.table).max().expect("tables");
    let first = geometry.iter().find(|c| c.table == inner && c.row == 0 && c.col == 0).expect("the inner first cell").clone();
    let (from, to) = (at_page(&mut s, first.page, first.x + first.w, first.y + first.h / 2.0), at_page(&mut s, first.page, first.x + first.w + 8.0, first.y + first.h / 2.0));
    s.drag_with(from, to, gpui_kit::Modifiers { alt: true, ..Default::default() });
    let after = nested(&mut s);
    let moved = pt(after[0]) - pt(before[0]);
    assert!((moved - 8.0).abs() < 0.1, "T11b: the inner column is as much wider as the pointer moved ({moved} pt of 8)");
    assert!((pt(before[1]) - pt(after[1]) - moved).abs() < 0.1, "T11b: the next inner column is as much narrower");
}

/// T10b: a table loaded from a `.docx` whose rows have `w:gridBefore="1"` and non-1/300-inch widths (2401 dxa), plus an indented table (`w:tblInd="720"`):
/// releasing without moving leaves every width unchanged, Alt-dragging follows the pointer 1-to-1, and snap-dragging lands the border on the 0.25 cm grid from the left margin.
fn t10b_grid_before_one_to_one_and_snap() {
    let cell = r#"<w:tc><w:tcPr><w:tcW w:w="2401" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>x</w:t></w:r></w:p></w:tc>"#;
    let row = format!(r#"<w:tr><w:trPr><w:gridBefore w:val="1"/><w:wBefore w:w="2401" w:type="dxa"/></w:trPr>{cell}{cell}</w:tr>"#);
    let body = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/><w:tblInd w:w="720" w:type="dxa"/><w:tblLayout w:type="fixed"/><w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:left w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:right w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="auto"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="auto"/></w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w="2401"/><w:gridCol w:w="2401"/><w:gridCol w:w="2401"/></w:tblGrid>{row}{row}</w:tbl>"#
    );
    let path = super::issue380_tests::make("issue355-grid-before", &body, "");

    // Verify 3 grid columns, 2 cells per row (`w:gridBefore="1"` parsed), and release-without-moving leaves all widths unchanged.
    {
        let mut s = Scenario::open(&path);
        s.size(1200., 800.);
        s.settle();
        let before = columns(&mut s);
        assert_eq!(before.len(), 3, "T10b: 3 grid columns from tblGrid");
        assert_eq!(cells(&mut s)[0].len(), 2, "T10b: 2 cells in the gridBefore=1 row");
        let c0 = s.with(|e, _| e.flow_cells()).iter().find(|c| c.row == 0).expect("first cell").clone();
        // The row starts after the grid column `w:gridBefore` skips, as Word draws it (K0192 Phase G, pg08; before that the layout put the first cell in column 0).
        assert_eq!(c0.col, 1, "T10b: the first cell is in grid column 1");
        let at = at_page(&mut s, c0.page, c0.x + c0.w, c0.y + c0.h / 2.0);
        for alt in [false, true] {
            s.drag_with(at, at, gpui_kit::Modifiers { alt, ..Default::default() });
            assert_eq!(columns(&mut s), before, "T10b: release without moving (alt={alt}) leaves widths unchanged");
        }
    }

    // Alt-drag (+12 pt) on the first cell's right border (the border of grid column 1) follows pointer 1-to-1; total width preserved.
    {
        let mut s = Scenario::open(&path);
        s.size(1200., 800.);
        s.settle();
        let before = columns(&mut s);
        let c0 = s.with(|e, _| e.flow_cells()).iter().find(|c| c.row == 0).expect("first cell").clone();
        let (from, to) = (at_page(&mut s, c0.page, c0.x + c0.w, c0.y + c0.h / 2.0), at_page(&mut s, c0.page, c0.x + c0.w + 12.0, c0.y + c0.h / 2.0));
        s.drag_with(from, to, gpui_kit::Modifiers { alt: true, ..Default::default() });
        let after = columns(&mut s);
        let moved = pt(after[1]) - pt(before[1]);
        assert!((moved - 12.0).abs() < 0.1, "T10b Alt: col 1 moved 1-to-1 ({moved} pt of 12)");
        assert!((pt(before[2]) - pt(after[2]) - moved).abs() < 0.1, "T10b Alt: col 2 narrowed equally");
        assert_eq!(after[0], before[0], "T10b Alt: col 0 (the skipped grid column) unchanged");
    }

    // Snap drag (no Alt, +30 pt, ruler in cm) on indented table lands border outer edge on the 0.25 cm grid from the page margin.
    {
        let mut s = Scenario::open(&path);
        s.size(1200., 800.);
        s.settle();
        let before = columns(&mut s);
        let c0 = s.with(|e, _| e.flow_cells()).iter().find(|c| c.row == 0).expect("first cell").clone();
        let (from, to) = (at_page(&mut s, c0.page, c0.x + c0.w, c0.y + c0.h / 2.0), at_page(&mut s, c0.page, c0.x + c0.w + 30.0, c0.y + c0.h / 2.0));
        s.drag(from, to);
        let after = columns(&mut s);
        let grid = 0.25 * 72.0 / 2.54;
        let margin = s.with(|e, _| crate::flow_layout::pages(e.flow().expect("a document"), &e.resources).pages[0].text_area[0]);
        let indent = s.with(|e, _| match e.flow().expect("a document").body.iter().find(|b| matches!(b, Block::Table(_))) { Some(Block::Table(t)) => pt(t.indent), _ => 0.0 });
        let half = cells(&mut s)[0][0].borders[1].as_ref().map_or(0.0, |b| pt(b.width) / 2.0);
        let on_grid = indent + pt(after[0]) + pt(after[1]) + half;
        let _ = margin;
        assert!(((on_grid / grid).round() * grid - on_grid).abs() < 0.06, "T10b snap: indented gridBefore border outer edge lands on 0.25 cm grid ({on_grid} pt, indent {indent}, half {half})");
        assert_eq!(after[0], before[0], "T10b snap: col 0 (the skipped grid column) unchanged");
        assert!((pt(after[1]) - pt(before[1]) - 30.0).abs() <= grid / 2.0 + 0.02, "T10b snap: col 1 moved ~30 pt ({} -> {})", pt(before[1]), pt(after[1]));
        assert_eq!(after.iter().sum::<i64>(), before.iter().sum::<i64>(), "T10b snap: total width preserved");
    }
}

/// T10c: a row that skips grid columns (`w:gridBefore`) under rows that do not, left to right and right to left: the leading edge of its first cell is gripped, the drag moves that
/// column's line in every row in one undo step, and the file saved has the widths in `w:wBefore` and each `w:tcW`.
fn t10c_first_cell_after_skipped_columns() {
    let cell = |text: &str| format!(r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc>"#);
    let whole = format!("<w:tr>{}{}{}</w:tr>", cell("a"), cell("b"), cell("c"));
    let skipping = format!(r#"<w:tr><w:trPr><w:gridBefore w:val="1"/><w:wBefore w:w="2000" w:type="dxa"/></w:trPr>{}{}</w:tr>"#, cell("d"), cell("e"));
    // With a row of every column above it, and with none (no cell of the table ends at that edge).
    for (bidi, sign, above) in [("", 1.0f32, &whole), ("<w:bidiVisual/>", -1.0, &whole), ("", 1.0, &skipping), ("<w:bidiVisual/>", -1.0, &skipping)] {
        let body = format!(
            r#"<w:tbl><w:tblPr>{bidi}<w:tblW w:w="6000" w:type="dxa"/><w:tblLayout w:type="fixed"/></w:tblPr><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid>{above}{skipping}</w:tbl>"#
        );
        let mut s = Scenario::open(&super::issue380_tests::make("issue355-grid-before-mixed", &body, ""));
        s.size(1200., 800.);
        s.settle();
        let before = columns(&mut s);
        let first = s.with(|e, _| e.flow_cells()).iter().find(|c| c.row == 1).expect("the skipping row's first cell").clone();
        assert_eq!(first.col, 1);
        let edge = if sign > 0.0 { first.x } else { first.x + first.w };
        let y = first.y + first.h / 2.0;
        let (from, to) = (at_page(&mut s, first.page, edge, y), at_page(&mut s, first.page, edge + sign * 15.0, y));
        s.hover(from);
        assert_eq!(s.with(|e, _| e.table_border_cursor()), Some(gpui_kit::CursorStyle::ResizeLeftRight), "T10c: the pointer over the first cell's leading edge {bidi}");
        s.drag_with(from, to, gpui_kit::Modifiers { alt: true, ..Default::default() });
        let after = columns(&mut s);
        assert!((pt(after[0]) - pt(before[0]) - 15.0).abs() < 0.1 && (pt(before[1]) - pt(after[1]) - 15.0).abs() < 0.1 && after[2] == before[2], "T10c {bidi}: {before:?} -> {after:?}");
        s.key("cmd-z");
        assert_eq!(columns(&mut s), before, "T10c {bidi}: one undo step");
        s.key("cmd-shift-z");
        s.save_as("test-issue355-grid-before.docx");
        let path = s.with(|e, _| e.path.clone()).expect("the saved file");
        let package = ibis_formats::ibis_ooxml::Package::open(std::fs::read(path).unwrap()).unwrap();
        let xml = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
        assert!(xml.contains(r#"<w:wBefore w:w="2300""#) && !xml.contains(r#"<w:wBefore w:w="2000""#), "T10c {bidi}: the width skipped is in the file");
        assert_eq!(xml.matches(r#"<w:tcW w:w="1700""#).count(), 2, "T10c {bidi}: each row's cell of the narrowed column");
        s.reload_saved();
        assert_eq!(columns(&mut s), after, "T10c {bidi}: the widths are in the file");
        // Without Alt the edge goes to the ruler's grid, as any column's border does.
        let first = s.with(|e, _| e.flow_cells()).iter().find(|c| c.row == 1).expect("the first cell").clone();
        let edge = if sign > 0.0 { first.x } else { first.x + first.w };
        let y = first.y + first.h / 2.0;
        let (from, to) = (at_page(&mut s, first.page, edge, y), at_page(&mut s, first.page, edge + sign * 20.0, y));
        s.drag(from, to);
        let snapped = columns(&mut s);
        let area = s.with(|e, _| crate::flow_layout::pages(e.flow().expect("a document"), &e.resources).pages[0].text_area);
        let first = s.with(|e, _| e.flow_cells()).iter().find(|c| c.row == 1).expect("the first cell").clone();
        let from_margin = if sign > 0.0 { first.x - area[0] } else { area[2] - first.x - first.w };
        let grid = 0.25 * 72.0 / 2.54;
        assert!((snapped[0] - after[0]) as f32 / 12_700.0 > 20.0 - grid, "T10c {bidi}: {after:?} -> {snapped:?}");
        assert!(((from_margin / grid).round() * grid - from_margin).abs() < 0.13, "T10c {bidi}: on the 0.25 cm grid ({from_margin} pt)");
    }
}

/// T20: a right-to-left table (`w:bidiVisual`): mirrored column layout and borders, RTL column border hover/drag (Next / Shift Alone / Ctrl Rest / leading outer edge / trailing outer edge / Undo-Redo / Alt ruler), visual drag cell selection, multi-cell shading, and save round-trip.
fn t20_bidi_visual_table() {
    let tc = |w: u32, text: &str| format!(r#"<w:tc><w:tcPr><w:tcW w:w="{w}" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc>"#);
    let r0 = format!("<w:tr>{}{}{}</w:tr>", tc(1440, "C00"), tc(2160, "C01"), tc(2880, "C02"));
    let r1 = format!("<w:tr>{}{}{}</w:tr>", tc(1440, "C10"), tc(2160, "C11"), tc(2880, "C12"));
    let body = format!(
        r#"<w:tbl><w:tblPr><w:bidiVisual/><w:tblW w:w="6480" w:type="dxa"/><w:tblInd w:w="720" w:type="dxa"/><w:tblLayout w:type="fixed"/><w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:left w:val="single" w:sz="12" w:space="0" w:color="FF0000"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:right w:val="single" w:sz="12" w:space="0" w:color="0000FF"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="888888"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="888888"/></w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w="1440"/><w:gridCol w:w="2160"/><w:gridCol w:w="2880"/></w:tblGrid>{r0}{r1}</w:tbl>"#
    );
    let path = super::issue380_tests::make("issue355-t20-bidi", &body, "");

    let table_indent = |s: &mut Scenario| -> f32 {
        let doc = s.document();
        let Some(Block::Table(t)) = doc.body.iter().find(|b| matches!(b, Block::Table(_))) else { panic!("a table") };
        pt(t.indent)
    };
    let shaded_places = |s: &mut Scenario| -> Vec<(usize, usize)> {
        let all = cells(s);
        (0..all.len()).flat_map(|r| (0..all[r].len()).map(move |c| (r, c))).filter(|&(r, c)| all[r][c].shading == Some(RED)).collect()
    };

    // T20a: layout order, right-margin alignment with tblInd, and mirrored left (#FF0000) / right (#0000FF) borders.
    let mut s = Scenario::open(&path);
    s.size(1200., 900.);
    s.settle();
    {
        let doc = s.document();
        let Some(Block::Table(t)) = doc.body.iter().find(|b| matches!(b, Block::Table(_))) else { panic!("a table") };
        assert!(t.bidi_visual, "T20a: w:bidiVisual read into FlowTable");
    }
    let (c0, c1, c2) = (cell_box(&mut s, 0, 0), cell_box(&mut s, 0, 1), cell_box(&mut s, 0, 2));
    assert!(c2.0 < c1.0 && c1.0 < c0.0, "T20a: visual order is C2 < C1 < C0 (got c2.x={}, c1.x={}, c0.x={})", c2.0, c1.0, c0.0);
    assert!((c2.0 + c2.2 - c1.0).abs() < 0.3 && (c1.0 + c1.2 - c0.0).abs() < 0.3, "T20a: adjacent RTL columns touch seamlessly");
    assert!((c0.2 - 72.0).abs() < 0.3 && (c1.2 - 108.0).abs() < 0.3 && (c2.2 - 144.0).abs() < 0.3, "T20a: column widths 72/108/144 pt");
    let text_right = s.with(|e, _| crate::flow_layout::pages(e.flow().expect("doc"), &e.resources).pages[0].text_area[2]);
    // tblInd=36 pt from right text margin; compat_mode<15 or >=15 shifts by at most half the 1.5 pt leading border (0.75 pt).
    let expected_right_gap = text_right - (c0.0 + c0.2);
    assert!((expected_right_gap - 36.0).abs() <= 1.0, "T20a: leading outer edge sits 36 pt left of right margin (gap={expected_right_gap})");
    // Mirrored border rects: red (w:left) is at visual RIGHT (c0.x + c0.w), blue (w:right) is at visual LEFT (c2.x).
    let vertical_borders: Vec<(f32, f32, f32)> = s.with(|e, _| {
        let pages = crate::flow_layout::pages(e.flow().expect("doc"), &e.resources);
        pages.pages[0]
            .items
            .iter()
            .filter_map(|it| match it {
                crate::flow_layout::Item::Rect { x, w, h, color, .. } if *w < 5.0 && *h > 5.0 => Some((*x + *w / 2.0, color.h, color.s)),
                _ => None,
            })
            .collect()
    });
    assert!(vertical_borders.iter().any(|&(x, h, s)| (x - (c0.0 + c0.2)).abs() < 1.5 && s > 0.5 && (h < 0.05 || h > 0.95)), "T20a: w:left (#FF0000) drawn at visual RIGHT edge (borders={vertical_borders:?})");
    assert!(vertical_borders.iter().any(|&(x, h, s)| (x - c2.0).abs() < 1.5 && s > 0.5 && (h - 0.666).abs() < 0.08), "T20a: w:right (#0000FF) drawn at visual LEFT edge (borders={vertical_borders:?})");

    // T20b: hover cursor + interior column drag in RTL (Next, Shift Alone, Ctrl Rest) + Undo/Redo.
    let mid_y = c0.1 + c0.3 / 2.0;
    let border_01 = at_page(&mut s, 0, c0.0, mid_y);
    s.hover(border_01);
    assert_eq!(s.with(|e, _| e.table_border_cursor()), Some(gpui_kit::CursorStyle::ResizeLeftRight), "T20b: hover over RTL interior border gives ResizeLeftRight");

    let initial = columns(&mut s);
    // Verify Alt-drag ruler figures are ordered visually left-to-right (C2, C1, C0) during an active RTL drag.
    let to_left_24 = at_page(&mut s, 0, c0.0 - 24.0, mid_y);
    let alt_mod = gpui_kit::Modifiers { alt: true, ..Default::default() };
    let at_pt = |p: (f32, f32)| gpui_kit::point(gpui_kit::px(p.0), gpui_kit::px(p.1));
    s.dispatch(vec![
        gpui_kit::PlatformInput::MouseMove(gpui_kit::MouseMoveEvent { position: at_pt(border_01), modifiers: alt_mod, ..Default::default() }),
        gpui_kit::PlatformInput::MouseDown(gpui_kit::MouseDownEvent { button: gpui_kit::MouseButton::Left, position: at_pt(border_01), click_count: 1, modifiers: alt_mod, ..Default::default() }),
        gpui_kit::PlatformInput::MouseMove(gpui_kit::MouseMoveEvent { position: at_pt(to_left_24), pressed_button: Some(gpui_kit::MouseButton::Left), modifiers: alt_mod, ..Default::default() }),
    ]);
    let figs = s.with(|e, _| e.alt_drag_ruler_figures()).expect("T20b: Alt-drag ruler figures");
    assert_eq!(figs.len(), 5, "T20b: left margin + 3 columns + right margin");
    assert!((figs[1].2 - 144.0).abs() < 0.5 && (figs[2].2 - 84.0).abs() < 0.5 && (figs[3].2 - 96.0).abs() < 0.5, "T20b: ruler figures follow visual order C2(144), C1(84), C0(96), got {figs:?}");
    s.dispatch(vec![gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent { button: gpui_kit::MouseButton::Left, position: at_pt(to_left_24), click_count: 1, modifiers: alt_mod, ..Default::default() })]);
    let after_next = columns(&mut s);
    assert!((pt(after_next[0]) - 96.0).abs() < 0.2, "T20b Next: dragging border 0-1 left grows col 0 (72 -> {})", pt(after_next[0]));
    assert!((pt(after_next[1]) - 84.0).abs() < 0.2, "T20b Next: dragging border 0-1 left shrinks col 1 (108 -> {})", pt(after_next[1]));
    assert!((pt(after_next[2]) - 144.0).abs() < 0.2, "T20b Next: col 2 unchanged ({})", pt(after_next[2]));
    assert_eq!(after_next.iter().sum::<i64>(), initial.iter().sum::<i64>(), "T20b Next: total width preserved");
    let c0_after = cell_box(&mut s, 0, 0);
    assert!((c0_after.0 - (c0.0 - 24.0)).abs() < 0.5, "T20b Next: visual border 0-1 moved 24 pt left ({} -> {})", c0.0, c0_after.0);
    s.key("cmd-z");
    assert_eq!(columns(&mut s), initial, "T20b Undo: restores exact initial widths in 1 step");
    s.key("cmd-shift-z");
    assert_eq!(columns(&mut s), after_next, "T20b Redo: restores resized widths");
    s.key("cmd-z");

    // Shift+Alt (Alone): dragging border 0-1 left grows col 0 only; col 1 & 2 unchanged.
    let c0 = cell_box(&mut s, 0, 0);
    let mid_y = c0.1 + c0.3 / 2.0;
    let (from, to) = (at_page(&mut s, 0, c0.0, mid_y), at_page(&mut s, 0, c0.0 - 20.0, mid_y));
    s.drag_with(from, to, gpui_kit::Modifiers { alt: true, shift: true, ..Default::default() });
    let after_alone = columns(&mut s);
    assert!((pt(after_alone[0]) - 92.0).abs() < 0.2, "T20b Shift Alone: col 0 grows +20 pt ({})", pt(after_alone[0]));
    assert!((pt(after_alone[1]) - 108.0).abs() < 0.2 && (pt(after_alone[2]) - 144.0).abs() < 0.2, "T20b Shift Alone: col 1 & 2 unchanged");
    s.key("cmd-z");
    assert_eq!(columns(&mut s), initial);

    // Ctrl+Alt (Rest): on non-macOS (on macOS Ctrl+click opens context menu), dragging border 0-1 left grows col 0 and shares shrinkage equally across col 1 & 2.
    if !cfg!(target_os = "macos") {
        let c0 = cell_box(&mut s, 0, 0);
        let mid_y = c0.1 + c0.3 / 2.0;
        let (from, to) = (at_page(&mut s, 0, c0.0, mid_y), at_page(&mut s, 0, c0.0 - 24.0, mid_y));
        s.drag_with(from, to, gpui_kit::Modifiers { alt: true, control: true, ..Default::default() });
        let after_rest = columns(&mut s);
        assert!((pt(after_rest[0]) - 96.0).abs() < 0.2, "T20b Ctrl Rest: col 0 grows +24 pt");
        assert!((pt(after_rest[1]) - pt(after_rest[2])).abs() < 0.2, "T20b Ctrl Rest: col 1 & 2 equalize");
        assert!((after_rest.iter().sum::<i64>() - initial.iter().sum::<i64>()).abs() <= 2 * 635, "T20b Ctrl Rest: total width preserved");
        s.key("cmd-z");
    }

    // T20c: outer edges in RTL: leading RIGHT edge moves col 0 + indent (keeping visual left fixed); trailing LEFT edge grows last col.
    let (c0, c2_before) = (cell_box(&mut s, 0, 0), cell_box(&mut s, 0, 2));
    let indent_before = table_indent(&mut s);
    let mid_y = c0.1 + c0.3 / 2.0;
    let lead_x = c0.0 + c0.2;
    let (from, to) = (at_page(&mut s, 0, lead_x, mid_y), at_page(&mut s, 0, lead_x - 18.0, mid_y));
    s.drag_with(from, to, gpui_kit::Modifiers { alt: true, ..Default::default() });
    let after_lead = columns(&mut s);
    assert!((pt(after_lead[0]) - 54.0).abs() < 0.2, "T20c leading edge left: col 0 shrinks 72 -> {}", pt(after_lead[0]));
    assert!((table_indent(&mut s) - indent_before - 18.0).abs() < 0.2, "T20c leading edge left: indent grows by 18 pt ({indent_before} -> {})", table_indent(&mut s));
    let c2_after_lead = cell_box(&mut s, 0, 2);
    assert!((c2_after_lead.0 - c2_before.0).abs() < 0.5, "T20c leading edge: visual left edge stays fixed ({} -> {})", c2_before.0, c2_after_lead.0);
    s.key("cmd-z");
    assert_eq!(columns(&mut s), initial);
    assert!((table_indent(&mut s) - indent_before).abs() < 0.1);

    // Trailing LEFT edge (col 2's left edge) dragged left grows col 2 only.
    let c2 = cell_box(&mut s, 0, 2);
    let mid_y = c2.1 + c2.3 / 2.0;
    let (from, to) = (at_page(&mut s, 0, c2.0, mid_y), at_page(&mut s, 0, c2.0 - 24.0, mid_y));
    s.drag_with(from, to, gpui_kit::Modifiers { alt: true, ..Default::default() });
    let after_trail = columns(&mut s);
    assert!((pt(after_trail[0]) - 72.0).abs() < 0.2 && (pt(after_trail[1]) - 108.0).abs() < 0.2, "T20c trailing edge: col 0 & 1 unchanged");
    assert!((pt(after_trail[2]) - 168.0).abs() < 0.2, "T20c trailing edge left: col 2 grows 144 -> {}", pt(after_trail[2]));

    // Also apply an interior resize so the saved state reflects both interior & outer RTL column resizes.
    let c0 = cell_box(&mut s, 0, 0);
    let mid_y = c0.1 + c0.3 / 2.0;
    let (from, to) = (at_page(&mut s, 0, c0.0, mid_y), at_page(&mut s, 0, c0.0 - 24.0, mid_y));
    s.drag_with(from, to, gpui_kit::Modifiers { alt: true, ..Default::default() });
    let final_widths = columns(&mut s);
    assert!((pt(final_widths[0]) - 96.0).abs() < 0.2 && (pt(final_widths[1]) - 84.0).abs() < 0.2 && (pt(final_widths[2]) - 168.0).abs() < 0.2);

    // T20d: visual mouse drag selection across RTL cells (right-to-left and reverse) + multi-cell shading.
    let (c0, c1, c10) = (cell_box(&mut s, 0, 0), cell_box(&mut s, 0, 1), cell_box(&mut s, 1, 0));
    let p_c0 = at_page(&mut s, 0, c0.0 + 10.0, c0.1 + c0.3 / 2.0);
    let p_c1 = at_page(&mut s, 0, c1.0 + 10.0, c1.1 + c1.3 / 2.0);
    s.drag(p_c0, p_c1);
    let sel = s.with(|e, _| e.selected_table_cells().map(|(_, v)| v)).unwrap_or_default();
    assert_eq!(sel, vec![(0, 0), (0, 1)], "T20d: dragging visually right-to-left from C0 to C1 selects logical (0,0) and (0,1)");
    shade(&mut s, Some(RED));
    assert_eq!(shaded_places(&mut s), vec![(0, 0), (0, 1)], "T20d: shading applies only to selected RTL cells (0,0) and (0,1)");
    s.key("cmd-z");
    assert!(shaded_places(&mut s).is_empty(), "T20d: undo removes multi-cell shading in 1 step");

    // Reverse drag: left-to-right & down from C1 (0, 1) to C10 (1, 0) selects 2x2 rectangle [(0,0),(0,1),(1,0),(1,1)].
    let p_c10 = at_page(&mut s, 0, c10.0 + 10.0, c10.1 + c10.3 / 2.0);
    s.drag(p_c1, p_c10);
    let sel_rect = s.with(|e, _| e.selected_table_cells().map(|(_, v)| v)).unwrap_or_default();
    assert_eq!(sel_rect, vec![(0, 0), (0, 1), (1, 0), (1, 1)], "T20d reverse drag: selects 2x2 rectangle across RTL columns 0..=1");
    shade(&mut s, Some(RED));
    assert_eq!(shaded_places(&mut s), vec![(0, 0), (0, 1), (1, 0), (1, 1)], "T20d reverse drag: shading applies to all 4 cells, leaving col 2 unshaded");

    // T20e: save & reload round-trip preserves w:bidiVisual, resized widths, shading, and RTL visual order.
    s.save_as("test-issue355-t20-bidi.docx");
    s.reload_saved();
    {
        let doc = s.document();
        let Some(Block::Table(t)) = doc.body.iter().find(|b| matches!(b, Block::Table(_))) else { panic!("a table") };
        assert!(t.bidi_visual, "T20e: w:bidiVisual preserved after save and reload");
    }
    assert_eq!(columns(&mut s), final_widths, "T20e: resized column widths survive save and reload");
    assert_eq!(shaded_places(&mut s), vec![(0, 0), (0, 1), (1, 0), (1, 1)], "T20e: multi-cell shading survives save and reload");
    let (rc0, rc1, rc2) = (cell_box(&mut s, 0, 0), cell_box(&mut s, 0, 1), cell_box(&mut s, 0, 2));
    assert!(rc2.0 < rc1.0 && rc1.0 < rc0.0, "T20e: visual RTL order preserved after reload");
    drop(s);

    // T20c-snap: snap drag (no Alt, cm ruler) aligns trailing border's outer edge to 0.25 cm grid from the right margin.
    {
        let mut snap = Scenario::open(&path);
        snap.size(1200., 900.);
        snap.settle();
        let before = columns(&mut snap);
        let c0 = cell_box(&mut snap, 0, 0);
        let mid_y = c0.1 + c0.3 / 2.0;
        let (from, to) = (at_page(&mut snap, 0, c0.0, mid_y), at_page(&mut snap, 0, c0.0 - 30.0, mid_y));
        snap.drag(from, to);
        let after = columns(&mut snap);
        let grid = 0.25 * 72.0 / 2.54;
        let text_right = snap.with(|e, _| crate::flow_layout::pages(e.flow().expect("doc"), &e.resources).pages[0].text_area[2]);
        let c0_after = cell_box(&mut snap, 0, 0);
        let half = cells(&mut snap)[0][0].borders[1].as_ref().map_or(0.0, |b| pt(b.width) / 2.0);
        let dist_from_right = text_right - (c0_after.0 - half);
        assert!(((dist_from_right / grid).round() * grid - dist_from_right).abs() < 0.3, "T20c snap: RTL border outer edge lands on 0.25 cm grid from right margin (dist={dist_from_right})");
        assert!((pt(after[0]) - pt(before[0]) - 30.0).abs() <= grid / 2.0 + 0.2, "T20c snap: col 0 grew ~30 pt ({} -> {})", pt(before[0]), pt(after[0]));
        assert_eq!(after.iter().sum::<i64>(), before.iter().sum::<i64>(), "T20c snap: total width preserved");
    }
}
