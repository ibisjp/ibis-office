// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #355 (design: `tasks/doc/test-design/issue-355.md`), the slide's table: a border between two columns or two rows is dragged as PowerPoint 365's is
//! (measured by `scripts/corpus/k0355_ppt_border_drag_win.ps1`, results in `tasks/scratch/k0355-ppt/ppt.tsv`): the resize cursor over the grip, the line goes to the pointer
//! once it has moved 3 pixels, the next column gives way (Shift, Ctrl, Alt change nothing), a column keeps 16.4 pt, a row its text's height, one undo step.
use crate::ext::*;
use crate::shell::border_drag::BorderAxis;
use crate::shell::scenario::Scenario;
use ibis_doc_model::ShapeKind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("pptx::issue355_p1_the_cursor_over_a_table_border_is_powerpoints_grip", p1_cursor),
        ("pptx::issue355_p2_a_column_border_follows_the_pointer_and_the_next_column_gives_way", p2_column),
        ("pptx::issue355_p3_a_row_border_follows_the_pointer_down_to_the_texts_height", p3_row),
        ("pptx::issue355_p5_a_press_not_on_a_border_still_moves_the_table", p5_not_on_a_border),
    ]
}

/// A slide with a 3 x 4 table selected.
fn slide() -> Scenario {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1400., 900.);
    s.update(|e, w, cx| e.insert_slide_table(3, 4, w, cx));
    s.settle();
    s
}

/// The table's frame, columns and row heights (EMU).
fn geometry(s: &mut Scenario) -> (ibis_doc_model::EmuRect, Vec<i64>, Vec<i64>) {
    s.with(|e, _| {
        let sh = e.selected_shapes()[0].clone();
        let ShapeKind::Table(t) = &sh.kind else { panic!("a table") };
        (sh.frame, t.columns.clone(), t.row_heights(sh.frame.height))
    })
}

/// Window pixels of the slide's (x, y) EMU.
fn px(s: &mut Scenario, x: i64, y: i64) -> (f32, f32) {
    s.with(|e, _| {
        let l = e.slide_layout().expect("a slide");
        (f32::from(l.origin.x) + x as f32 * l.scale, f32::from(l.origin.y) + y as f32 * l.scale)
    })
}

fn scale(s: &mut Scenario) -> f32 {
    s.with(|e, _| e.slide_layout().expect("a slide").scale)
}

fn hover_axis(s: &mut Scenario) -> Option<BorderAxis> {
    s.with(|e, _| e.pptx().and_then(|p| p.table_border_hover))
}

fn p1_cursor() {
    let mut s = slide();
    let (f, cols, rows) = geometry(&mut s);
    let (bx, by) = px(&mut s, f.x + cols[0], f.y + rows[0] / 2);
    let (rx, ry) = px(&mut s, f.x + cols[0] / 2, f.y + rows[0]);
    for (dx, want) in [(-9.0, false), (-8.0, true), (-4.0, true), (-1.0, true), (0.0, true), (2.0, false)] {
        s.hover((bx + dx, by));
        assert_eq!(hover_axis(&mut s) == Some(BorderAxis::Column), want, "P1: a column border, {dx} px from the line");
    }
    for (dy, want) in [(-3.0, false), (-1.0, true), (4.0, true), (8.0, true), (10.0, false)] {
        s.hover((rx, ry + dy));
        assert_eq!(hover_axis(&mut s) == Some(BorderAxis::Row) , want, "P1: a row border, {dy} px from the line");
    }
    s.hover((bx - 40.0, by));
    assert_eq!(hover_axis(&mut s), None, "P1: inside a cell");
}

fn p2_column() {
    let mut s = slide();
    let (f, cols, _) = geometry(&mut s);
    let k = scale(&mut s);
    let (bx, by) = px(&mut s, f.x + cols[0], f.y + 100_000);
    // 1 and 2 pixels change nothing; 36 pixels right of the grip's middle: the line goes there.
    s.drag((bx - 4.0, by), (bx - 2.0, by));
    assert_eq!(geometry(&mut s).1, cols, "P2: under 3 pixels nothing moves");
    s.drag((bx - 4.0, by), (bx + 32.0, by));
    let (frame, now, _) = geometry(&mut s);
    let moved = now[0] - cols[0];
    assert!((moved as f32 * k - 32.0).abs() < 1.0, "P2: the line is where the pointer is ({} px)", moved as f32 * k);
    assert_eq!(now[1], cols[1] - moved, "P2: the next column gives way");
    assert_eq!(now.iter().sum::<i64>(), cols.iter().sum::<i64>(), "P2: the table's width is the same");
    assert_eq!(frame.width, f.width);
    // Shift, Ctrl and Alt change nothing (PowerPoint, measured).
    s.key("cmd-z");
    assert_eq!(geometry(&mut s).1, cols, "P2: one undo step");
    // As far left as it goes: 16.4 pt.
    s.drag((bx - 4.0, by), (bx - 4.0 - 4000.0, by));
    let (_, now, _) = geometry(&mut s);
    assert_eq!(now[0], crate::editing::MIN_COLUMN_EMU, "P2: a column is left 16.4 pt");
    assert_eq!(now.iter().sum::<i64>(), cols.iter().sum::<i64>());
}

fn p3_row() {
    let mut s = slide();
    let (f, cols, rows) = geometry(&mut s);
    let k = scale(&mut s);
    let (rx, ry) = px(&mut s, f.x + cols[0] / 2, f.y + rows[0]);
    s.drag((rx, ry + 3.0), (rx, ry + 3.0 + 30.0));
    let (frame, _, now) = geometry(&mut s);
    let grown = now[0] - rows[0];
    assert!((grown as f32 * k - 33.0).abs() < 1.0, "P3: the line is where the pointer is ({} px)", grown as f32 * k);
    assert_eq!(frame.height, f.height + grown, "P3: the table grows");
    assert_eq!(now[1], rows[1]);
    s.key("cmd-z");
    assert_eq!(geometry(&mut s).2, rows, "P3: one undo step");
    // Dragged up as far as it goes, the row keeps its text's height.
    s.drag((rx, ry + 3.0), (rx, ry - 4000.0));
    let (_, _, now) = geometry(&mut s);
    let least = s.with(|e, _| {
        let ShapeKind::Table(t) = &e.selected_shapes()[0].kind else { panic!("a table") };
        t.row_text_height(&t.rows[0])
    });
    assert_eq!(now[0], least, "P3: a row keeps the height of its text");
}

fn p5_not_on_a_border() {
    let mut s = slide();
    let (f, cols, _) = geometry(&mut s);
    let (mx, my) = px(&mut s, f.x + cols[0] / 2, f.y + 100_000);
    s.drag((mx, my), (mx + 60.0, my));
    assert_eq!(geometry(&mut s).1, cols, "a press inside a cell does not move a border");
}
