// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0224 (design `tasks/doc/test-design/k0224-table-cell-selection.md`, the numbers are that document's): the cells a drag or Shift+arrows selects are painted whole (and the row's end mark
//! when the drag goes out past the last column), and the shading chosen in 線種と網かけ for selected cells is the cells' shading, drawn.

use super::scenarios::DocSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, FlowDocument, FlowPos, Rgb};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0224_s1_drag_past_the_cell_end_selects_the_empty_cell", s1 as fn()),
        ("docx::k0224_s2_drag_across_empty_cells_paints_each_whole_cell", s2),
        ("docx::k0224_s3_drag_to_beyond_the_last_column_selects_the_row_with_its_end_mark", s3),
        ("docx::k0224_s4_text_cell_is_whole_cell_only_after_the_cell_end", s4),
        ("docx::k0224_s5_reverse_drags_select_the_same_cells", s5),
        ("docx::k0224_s6_shift_arrows_make_the_same_selection_as_the_drag", s6),
        ("docx::k0224_s7_two_row_drag_paints_the_rectangle", s7),
        ("docx::k0224_s8_cell_colour_with_marks_on_and_off", s8),
        ("docx::k0224_s9_shading_goes_to_the_cell_not_the_paragraph", s9),
        ("docx::k0224_s10_shading_of_the_caret_cell", s10),
        ("docx::k0224_s11_shading_with_text_cells_is_a_cell_shading", s11),
        ("docx::k0224_s12_cell_shading_round_trips", s12),
        ("docx::k0224_s13_one_undo_removes_the_whole_shading", s13),
        ("docx::k0224_s14_one_place_draws_the_cell_selection_and_one_place_picks_shading_cells", s14),
        ("docx::k0224_s15_text_selection_outside_tables_is_unchanged", s15),
        ("docx::k0225_a_shading_alone_leaves_the_lines", k0225),
        ("docx::k0226_a_choice_of_one_has_no_row", k0226_rule),
    ]
}

const RED: Rgb = Rgb(0xFF0000);
const ROWS: usize = 2;
const COLS: usize = 3;

/// A 2 x 3 table (empty cells) in a document.
fn table() -> Scenario {
    crate::shell::settings::set(crate::borders_shading::LIVE_UPDATE_KEY, "0"); // K0223: these are of 適用
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (_, id, _) = super::scenarios::text_paragraph(&mut s, 0);
    s.click_text(FlowPos::new(id, 0));
    s.update(|e, _, cx| e.insert_table(ROWS, COLS, cx));
    s.settle();
    s
}

fn the_table(doc: &FlowDocument) -> &ibis_doc_model::FlowTable {
    let Some(Block::Table(t)) = doc.body.iter().find(|b| matches!(b, Block::Table(_))) else { panic!("a table") };
    t
}

fn cell_paragraph(s: &mut Scenario, r: usize, c: usize) -> u32 {
    let doc = s.document();
    match the_table(&doc).rows[r].cells[c].blocks.first() {
        Some(Block::Paragraph(p)) => p.id,
        _ => panic!("a paragraph in the cell"),
    }
}

/// Text typed in cell (r, c).
fn type_in(s: &mut Scenario, r: usize, c: usize, text: &str) {
    let id = cell_paragraph(s, r, c);
    s.update(|e, _, cx| e.set_caret(FlowPos::new(id, 0), false, cx));
    s.update(|e, _, cx| e.type_text(text, cx));
    s.settle();
}

fn at_page(s: &mut Scenario, x: f32, y: f32) -> (f32, f32) {
    s.with(|e, _| {
        let (origin, k) = e.page_origin_pane(0, false).expect("the page");
        (f32::from(origin.x) + x * k, f32::from(origin.y) + y * k)
    })
}

fn cell_box(s: &mut Scenario, r: u32, c: u32) -> (f32, f32, f32, f32) {
    s.with(|e, _| e.flow_cells().iter().find(|g| g.page == 0 && g.row == r && g.col == c).map(|g| (g.x, g.y, g.w, g.h)).expect("a cell"))
}

/// Where in cell (r, c) the pointer is: `Start` its left edge (before the text), `Past` past its text and the end mark (inside the cell), `Out` right of the table (the row's end mark).
#[derive(Clone, Copy)]
enum Where {
    Start,
    Past,
    Out,
}

fn pointer(s: &mut Scenario, r: u32, c: u32, at: Where) -> (f32, f32) {
    let (x, y, w, h) = cell_box(s, r, c);
    // The cell's first position (where its text starts: the margin in).
    let first = s.with(|e, _| {
        let id = {
            let doc = e.flow().expect("a document");
            let Some(Block::Table(t)) = doc.body.iter().find(|b| matches!(b, Block::Table(_))) else { panic!("a table") };
            let Some(Block::Paragraph(p)) = t.rows[r as usize].cells.iter().scan(0u32, |col, cell| { let at = *col; *col += cell.span.max(1); Some((at, cell)) }).find(|(at, _)| *at == c).and_then(|(_, cell)| cell.blocks.first()) else { panic!("a paragraph") };
            p.id
        };
        e.flow_lines_arc().iter().find(|l| l.page == 0 && l.para == id).map(|l| l.x).expect("its line")
    });
    let x = match at {
        Where::Start => first,
        Where::Past => x + w - 6.0,
        Where::Out => x + w + 8.0,
    };
    at_page(s, x, y + h / 2.0)
}

fn drag(s: &mut Scenario, from: (u32, u32, Where), to: (u32, u32, Where)) {
    let (a, b) = (pointer(s, from.0, from.1, from.2), pointer(s, to.0, to.1, to.2));
    s.drag(a, b);
    s.settle();
}

fn selected(s: &mut Scenario) -> Vec<(usize, usize)> {
    s.with(|e, _| e.selected_table_cells().map(|(_, c)| c).unwrap_or_default())
}

/// The boxes the selection is painted with on page 0.
fn boxes(s: &mut Scenario) -> Vec<(f32, f32, f32, f32)> {
    s.with(|e, _| {
        let lines = e.flow_lines_arc();
        e.selection_boxes(&lines, 0, e.ordered_selection())
    })
}

/// Whether the whole of cell (r, c) is covered by one box.
fn painted(s: &mut Scenario, r: u32, c: u32) -> bool {
    let (x, y, w, h) = cell_box(s, r, c);
    boxes(s).iter().any(|&(bx, by, bw, bh)| bx <= x + 1.0 && by <= y + 1.0 && bx + bw >= x + w - 1.0 && by + bh >= y + h - 1.0)
}

fn painted_cells(s: &mut Scenario) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    for r in 0..ROWS as u32 {
        for c in 0..COLS as u32 {
            if painted(s, r, c) {
                out.push((r, c));
            }
        }
    }
    out
}

/// Whether a box lies right of the table's last cell on row `r` (the row's end mark).
fn end_mark_box(s: &mut Scenario, r: u32) -> bool {
    let (x, y, w, h) = cell_box(s, r, COLS as u32 - 1);
    boxes(s).iter().any(|&(bx, by, bw, bh)| bx >= x + w - 0.5 && by <= y + h && by + bh >= y && bw > 0.5)
}

fn marks(s: &mut Scenario, on: bool) {
    s.update(|e, _, _| e.edit_marks(|open, options| {
        *open = on;
        options.show_paragraph_marks = on;
    }));
    s.settle();
}

fn s1() {
    let mut s = table();
    // Pressed in cell (0, 0) and still before its end mark: no selection; past it: the cell.
    drag(&mut s, (0, 0, Where::Start), (0, 0, Where::Start));
    assert!(painted_cells(&mut s).is_empty() && boxes(&mut s).is_empty(), "S1: before the end mark nothing is painted");
    drag(&mut s, (0, 0, Where::Start), (0, 0, Where::Past));
    assert_eq!(painted_cells(&mut s), vec![(0, 0)], "S1: past the end mark the cell is painted");
    assert_eq!(selected(&mut s), vec![(0, 0)], "S1: and selected");
}

fn s2() {
    let mut s = table();
    drag(&mut s, (0, 0, Where::Start), (0, 1, Where::Past));
    assert_eq!(selected(&mut s), vec![(0, 0), (0, 1)], "S2");
    assert_eq!(painted_cells(&mut s), vec![(0, 0), (0, 1)], "S2: each whole cell is painted, the third is not");
}

fn s3() {
    let mut s = table();
    marks(&mut s, true);
    drag(&mut s, (0, 0, Where::Start), (0, 2, Where::Out));
    assert_eq!(selected(&mut s), vec![(0, 0), (0, 1), (0, 2)], "S3");
    assert_eq!(painted_cells(&mut s), vec![(0, 0), (0, 1), (0, 2)], "S3: every cell of the row");
    assert!(end_mark_box(&mut s, 0), "S3: the row's end mark is painted");
    // Not out of the table: no end mark.
    drag(&mut s, (0, 0, Where::Start), (0, 2, Where::Past));
    assert!(!end_mark_box(&mut s, 0), "S3: the end mark only when the drag goes out of the last column");
}

fn s4() {
    let mut s = table();
    type_in(&mut s, 0, 0, "abc");
    type_in(&mut s, 0, 1, "defghi");
    // (0, 2) stays empty. Into the middle of cell (0, 1)'s text: its text only.
    let (x, y, _w, h) = cell_box(&mut s, 0, 1);
    let from = pointer(&mut s, 0, 0, Where::Start);
    let to = at_page(&mut s, x + 12.0, y + h / 2.0);
    s.drag(from, to);
    s.settle();
    assert!(painted(&mut s, 0, 0), "S4: the first cell is whole");
    assert!(!painted(&mut s, 0, 1), "S4: the second cell is a text selection, not whole");
    // Past the second cell's end: whole. Then the empty third cell.
    drag(&mut s, (0, 0, Where::Start), (0, 1, Where::Past));
    assert_eq!(painted_cells(&mut s), vec![(0, 0), (0, 1)], "S4: past the end of the text the cell is whole");
    drag(&mut s, (0, 0, Where::Start), (0, 2, Where::Past));
    assert_eq!(painted_cells(&mut s), vec![(0, 0), (0, 1), (0, 2)], "S4: with the empty cell");
}

fn s5() {
    let mut s = table();
    marks(&mut s, true);
    drag(&mut s, (0, 2, Where::Out), (0, 0, Where::Start));
    assert_eq!(selected(&mut s), vec![(0, 0), (0, 1), (0, 2)], "S5: right to left");
    let right_to_left = boxes(&mut s);
    drag(&mut s, (0, 0, Where::Start), (0, 2, Where::Out));
    assert_eq!(boxes(&mut s).len(), right_to_left.len(), "S5: the same boxes as left to right: {:?} / {:?}", boxes(&mut s), right_to_left);
    drag(&mut s, (1, 1, Where::Past), (0, 1, Where::Start));
    assert_eq!(selected(&mut s), vec![(0, 1), (1, 1)], "S5: bottom to top");
    assert_eq!(painted_cells(&mut s), vec![(0, 1), (1, 1)], "S5: bottom to top, painted");
}

fn s6() {
    let mut s = table();
    let id = cell_paragraph(&mut s, 0, 0);
    s.update(|e, _, cx| e.set_caret(FlowPos::new(id, 0), false, cx));
    s.settle();
    let mut seen = Vec::new();
    for key in ["shift-right", "shift-right", "shift-right", "shift-right", "shift-down", "shift-left", "shift-up"] {
        s.key(key);
        s.settle();
        seen.push((selected(&mut s), painted_cells(&mut s)));
    }
    // Every step paints exactly the cells it selects, each whole.
    for (i, (cells, painted)) in seen.iter().enumerate() {
        let want: Vec<(u32, u32)> = cells.iter().map(|&(r, c)| (r as u32, c as u32)).collect();
        assert_eq!(&want, painted, "S6: step {i}: the cells selected are the cells painted");
    }
    assert!(seen.iter().any(|(c, _)| c.len() > 1), "S6: the keys grew the selection over cells");
}

fn s7() {
    let mut s = table();
    drag(&mut s, (0, 1, Where::Start), (1, 2, Where::Past));
    assert_eq!(selected(&mut s), vec![(0, 1), (0, 2), (1, 1), (1, 2)], "S7");
    assert_eq!(painted_cells(&mut s), vec![(0, 1), (0, 2), (1, 1), (1, 2)], "S7: the rectangle, no other cell");
}

fn s8() {
    let mut s = table();
    for on in [true, false] {
        marks(&mut s, on);
        drag(&mut s, (0, 0, Where::Start), (0, 2, Where::Out));
        assert_eq!(painted_cells(&mut s), vec![(0, 0), (0, 1), (0, 2)], "S8: marks {on}: the cells are painted");
        // D1 (Word's measure, O1): the row's end mark box is shown with the marks on only.
        assert_eq!(end_mark_box(&mut s, 0), on, "S8: marks {on}: the end mark's box");
    }
}

fn pixel(s: &mut Scenario, label: &str, r: u32, c: u32) -> [u8; 3] {
    let image = image::open(s.screenshot(label)).expect("the screenshot").to_rgba8();
    let k = image.width() as f32 / 1200.0;
    let (x, y, w, h) = cell_box(s, r, c);
    let (px, py) = at_page(s, x + w - 8.0, y + h - 3.0);
    let p = image.get_pixel((px * k) as u32, (py * k) as u32).0;
    [p[0], p[1], p[2]]
}

fn open_and_apply(s: &mut Scenario, color: Option<Rgb>) {
    s.menu(crate::borders_shading::COMMAND);
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.borders_shading.is_some())), "the panel is open");
    s.update(|e, _, cx| e.choose_borders_shading(color, cx));
    s.update(|e, w, cx| e.apply_borders_shading(w, cx));
    s.settle();
}

fn cell_fills(s: &mut Scenario) -> Vec<(usize, usize)> {
    let doc = s.document();
    let mut out = Vec::new();
    for (r, row) in the_table(&doc).rows.iter().enumerate() {
        for (c, cell) in row.cells.iter().enumerate() {
            if cell.shading == Some(RED) {
                out.push((r, c));
            }
        }
    }
    out
}

fn no_paragraph_shading(s: &mut Scenario) -> bool {
    let doc = s.document();
    the_table(&doc).rows.iter().flat_map(|r| &r.cells).flat_map(|c| &c.blocks).all(|b| !matches!(b, Block::Paragraph(p) if p.shading.is_some()))
}

fn s9() {
    for (from, to, want) in [
        ((0, 0, Where::Start), (0, 1, Where::Past), vec![(0, 0), (0, 1)]),
        ((0, 0, Where::Start), (0, 2, Where::Out), vec![(0, 0), (0, 1), (0, 2)]),
        ((0, 1, Where::Start), (1, 2, Where::Past), vec![(0, 1), (0, 2), (1, 1), (1, 2)]),
    ] {
        let mut s = table();
        drag(&mut s, from, to);
        open_and_apply(&mut s, Some(RED));
        assert_eq!(cell_fills(&mut s), want, "S9: the selected cells, and only they, have the cell's shading");
        assert!(no_paragraph_shading(&mut s), "S9: no paragraph has a shading");
        let (r, c) = (want[0].0 as u32, want[0].1 as u32);
        // The selection (a blue veil) is let go, to see the cell's own colour.
        let (_, first, _) = super::scenarios::text_paragraph(&mut s, 0);
        s.update(|e, _, cx| e.set_caret(FlowPos::new(first, 0), false, cx));
        s.settle();
        let p = pixel(&mut s, "k0224-s9", r, c);
        assert!(p[0] > 200 && p[1] < 60 && p[2] < 60, "S9: the cell is drawn red: {p:?}");
    }
}

fn s10() {
    let mut s = table();
    let id = cell_paragraph(&mut s, 1, 1);
    s.update(|e, _, cx| e.set_caret(FlowPos::new(id, 0), false, cx));
    s.settle();
    open_and_apply(&mut s, Some(RED));
    assert_eq!(cell_fills(&mut s), vec![(1, 1)], "S10");
    assert!(no_paragraph_shading(&mut s), "S10: no paragraph has a shading");
}

fn s11() {
    let mut s = table();
    type_in(&mut s, 0, 0, "abc");
    type_in(&mut s, 0, 1, "def");
    drag(&mut s, (0, 0, Where::Start), (0, 2, Where::Past));
    open_and_apply(&mut s, Some(RED));
    assert_eq!(cell_fills(&mut s), vec![(0, 0), (0, 1), (0, 2)], "S11: the cells with text too");
    assert!(no_paragraph_shading(&mut s), "S11: the paragraphs of the text are not shaded");
}

fn xml_of(path: &std::path::Path) -> String {
    use ibis_formats::ibis_ooxml::zip::Archive;
    let archive = Archive::open_file(path).expect("the saved file");
    let entry = archive.entries().iter().find(|e| e.name == "word/document.xml").expect("document.xml");
    String::from_utf8(archive.read(entry).expect("read")).expect("utf-8")
}

fn s12() {
    let mut s = table();
    drag(&mut s, (0, 0, Where::Start), (0, 1, Where::Past));
    open_and_apply(&mut s, Some(RED));
    let path = s.save_as("k0224-s12.docx");
    let xml = xml_of(&path);
    let in_tc = xml.matches("<w:tcPr>").count();
    assert!(in_tc >= 2, "S12: cells have properties");
    let tc_shd = xml.split("<w:tc>").skip(1).filter(|c| c.split("</w:tcPr>").next().is_some_and(|p| p.contains("<w:shd") && p.contains("FF0000"))).count();
    assert_eq!(tc_shd, 2, "S12: two cells have w:tcPr/w:shd FF0000");
    let ppr_shd = xml.split("<w:pPr>").skip(1).filter(|p| p.split("</w:pPr>").next().is_some_and(|p| p.contains("<w:shd"))).count();
    assert_eq!(ppr_shd, 0, "S12: no w:pPr/w:shd");
    drop(s);
    let mut back = Scenario::open(path.to_str().expect("a path"));
    back.size(1200., 900.);
    assert_eq!(cell_fills(&mut back), vec![(0, 0), (0, 1)], "S12: read back");
}

fn s13() {
    let mut s = table();
    drag(&mut s, (0, 0, Where::Start), (0, 2, Where::Out));
    let before = s.with(|e, _| e.document.undo_len());
    open_and_apply(&mut s, Some(RED));
    assert_eq!(s.with(|e, _| e.document.undo_len()), before + 1, "S13: one step");
    s.key(if cfg!(target_os = "macos") { "cmd-z" } else { "ctrl-z" });
    s.settle();
    assert!(cell_fills(&mut s).is_empty(), "S13: one undo takes every cell's shading away");
    s.key(if cfg!(target_os = "macos") { "cmd-shift-z" } else { "ctrl-y" });
    s.settle();
    assert_eq!(cell_fills(&mut s), vec![(0, 0), (0, 1), (0, 2)], "S13: redo");
}

fn s14() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let text = |f: &str| std::fs::read_to_string(root.join(f)).unwrap_or_default();
    // One function makes the boxes of a selection (the cells' and the row end's included).
    let mut makers = Vec::new();
    for entry in std::fs::read_dir(&root).expect("src") {
        let path = entry.expect("entry").path();
        if path.extension().is_some_and(|e| e == "rs")
            && let Ok(t) = std::fs::read_to_string(&path)
            && t.contains("fn selection_cell_boxes")
        {
            makers.push(path.file_name().expect("name").to_string_lossy().to_string());
        }
    }
    assert_eq!(makers.len(), 1, "S14: one place makes the cells' selection boxes: {makers:?}");
    let ui = text("doc_ui.rs");
    assert_eq!(ui.matches("selection_cell_boxes(").count(), 1, "S14: selection_boxes calls it, once");
    // The cells shading goes to are `borders_cell_target`'s: no other call of `selected_table_cells` in the module.
    let shading = text("borders_shading.rs");
    let direct = shading.lines().filter(|l| l.contains("selected_table_cells()") && !l.trim_start().starts_with("//")).count();
    assert_eq!(direct, 1, "S14: borders_shading asks selected_table_cells only in borders_cell_target ({direct})");
}

fn s15() {
    // A drag from the paragraph before the table into it is a text selection: the boxes are the text's, no cell is painted whole unless it is covered.
    let mut s = table();
    let (_, id, _) = super::scenarios::text_paragraph(&mut s, 0);
    let from = s.with(|e, _| {
        let lines = e.flow_lines_arc();
        let l = lines.iter().find(|l| l.para == id).expect("the line");
        let (origin, k) = e.page_origin_pane(0, false).expect("page");
        (f32::from(origin.x) + (l.x + 1.0) * k, f32::from(origin.y) + (l.y + l.h / 2.0) * k)
    });
    let to = pointer(&mut s, 0, 0, Where::Start);
    s.drag(from, to);
    s.settle();
    assert!(!boxes(&mut s).is_empty(), "S15: the text before the table is painted");
    assert!(painted_cells(&mut s).len() <= 1, "S15: no cell but the one the end is in");
}

/// K0226: a segmented row with one item is not shown (the common part decides, `SegmentControlRow`), so the panel's 設定対象 has no row outside a table.
fn k0226_rule() {
    let text = include_str!("../../../ibis-office-shell/src/chrome/control_row.rs");
    assert!(text.contains("if self.items.len() < 2"), "K0226: SegmentControlRow shows no row for fewer than two items");
    let panel = include_str!("../borders_shading.rs");
    assert!(panel.contains(".filter(|(_, (s, _))| in_table || *s == Scope::Paragraph)"), "K0226: the panel gives only the items it has, the row decides");
}

/// K0225: a shading changed alone leaves every line as it was, whatever the scope; a line changed alone leaves the shading.
fn k0225() {
    use crate::borders_shading::Scope;
    let lines = |s: &mut Scenario| -> String {
        let doc = s.document();
        let t = the_table(&doc);
        format!("{:?}|{:?}", t.borders, t.rows.iter().map(|r| r.cells.iter().map(|c| (c.own_borders, c.borders)).collect::<Vec<_>>()).collect::<Vec<_>>())
    };
    for scope in [Scope::Cell, Scope::Table, Scope::Paragraph] {
        let mut s = table();
        let id = cell_paragraph(&mut s, 1, 1);
        s.update(|e, _, cx| e.set_caret(FlowPos::new(id, 0), false, cx));
        s.settle();
        let before = lines(&mut s);
        s.menu(crate::borders_shading::COMMAND);
        s.settle();
        s.update(|e, _, cx| e.choose_borders_scope(scope, cx));
        s.update(|e, _, cx| e.choose_borders_shading(Some(RED), cx));
        s.update(|e, w, cx| e.apply_borders_shading(w, cx));
        s.settle();
        assert_eq!(lines(&mut s), before, "K0225: {scope:?}: the shading alone left the lines");
    }
}
