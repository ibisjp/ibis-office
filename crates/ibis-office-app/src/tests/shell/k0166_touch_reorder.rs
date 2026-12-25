// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0166: Touch drag on the right-edge grip of any reorderable table lifts the row immediately
//! (without waiting for long press), drags without triggering flick scroll, auto-scrolls near the
//! table edges (D2), drops with one Undo step, leaves non-grip touches as table scroll/tap, works
//! across all 12 reorderable tables (R5) and cross-table drag sources (R6/D3), keeps mouse drag
//! intact (R7/D1), cancels on a second finger or TouchPhase::Cancelled (R8), and meets touch
//! control_size for grip hit area (R9).
use super::{Scenario, button_probe as buttons};
use crate::docx::ext::*;
use crate::pptx::ext::*;
use crate::shell::chrome::{
    FORCED_SIDEBAR, SidebarPanel,
    data_table::DataTable,
    row_dnd::RowDnd,
    virtual_table::{TableColumn, TableRow, TableState},
};
use crate::shell::dialog::DialogMode;
use crate::shell::editor::BaseEditor;
use crate::xlsx::ext::*;
use gpui_kit::component::v_flex;
use gpui_kit::*;
use ibis_doc_model::{Chart, Command, ShapeKind};
use ibis_office_base::touch_mode;
use ibis_office_xlsx::scenarios::SheetSteps;
use std::cell::{Cell, RefCell};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0166_t1_t2_chart_series_touch_grip_lifts_and_reorders_with_undo", t1_t2_chart_series),
        ("shell::k0166_t3_edge_autoscroll_reaches_row_25", t3_edge_autoscroll),
        ("shell::k0166_t4_t5_touch_beside_grip_scrolls_and_taps", t4_t5_scroll_and_tap),
        ("shell::k0166_t6_all_12_reorderable_tables_work_by_touch_grip", t6_all_12_tables),
        ("shell::k0166_t7_cross_table_touch_drag_pivot_and_qat", t7_cross_table_drag),
        ("shell::k0166_t8_mouse_drag_from_name_and_grip", t8_mouse_drag),
        ("shell::k0166_t9_second_finger_and_cancel_restore_row", t9_second_finger_and_cancel),
        ("shell::k0166_t10_grip_hit_area_meets_touch_control_size", t10_grip_hit_size),
        ("shell::k0325_t03_a_grip_under_a_dialog_is_not_taken", k0325_t03),
    ]
}

thread_local! {
    static TEST_STATE: RefCell<(TableState, RowDnd)> = RefCell::new((Default::default(), Default::default()));
    static TEST_ITEMS: RefCell<Vec<usize>> = RefCell::new(Vec::new());
    static TEST_SELECTED: Cell<Option<usize>> = const { Cell::new(None) };
    static TEST_DROPS: RefCell<Vec<String>> = RefCell::new(Vec::new());
    /// The grips dragged by [`touch_drag_table_row`] that were not whole in their table (cut at its edge, or past it).
    static CUT_GRIPS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn test_state() -> (TableState, RowDnd) {
    TEST_STATE.with(|g| {
        let b = g.borrow();
        (b.0.clone(), b.1.clone())
    })
}

struct Reset;
impl Drop for Reset {
    fn drop(&mut self) {
        FORCED_SIDEBAR.with(|slot| slot.set(None));
        TEST_STATE.with(|s| *s.borrow_mut() = (Default::default(), Default::default()));
        TEST_ITEMS.with(|v| v.borrow_mut().clear());
        TEST_SELECTED.with(|c| c.set(None));
        TEST_DROPS.with(|d| d.borrow_mut().clear());
    }
}

fn long_table_panel(_: &mut BaseEditor, _: &mut Window, cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
    let (state, dnd) = test_state();
    let items = TEST_ITEMS.with(|v| v.borrow().clone());
    let selected = TEST_SELECTED.with(|c| c.get());
    let editor = cx.entity().downgrade();
    let count = items.len();
    let build = move |range: std::ops::Range<usize>, _: &mut Window, _: &mut App| -> Vec<TableRow> {
        range
            .filter_map(|i| items.get(i).copied().map(|id| (i, id)))
            .map(|(_i, id)| {
                let ed = editor.clone();
                let label = format!("Row {id}");
                TableRow::new(vec![div().child(label.clone()).into_any_element()])
                    .selected(selected == Some(id))
                    .on_click(move |_, _, cx| {
                        TEST_SELECTED.with(|c| c.set(Some(id)));
                        let _ = ed.update(cx, |_, cx| cx.notify());
                    })
                    .draggable(id as u64, SharedString::from(label))
                    .drop_between(id as u64)
            })
            .collect()
    };
    let table = DataTable::virtualized(
        "k0166-test-table",
        vec![TableColumn::flex("name")],
        vec![div().child("Name").into_any_element()],
        state,
        count,
        build,
        cx,
    )
    .row_height(30.)
    .drag_handles()
    .live_reorder()
    .fit_rows(10)
    .row_dnd(dnd, |_, ev, _, _| {
        TEST_DROPS.with(|d| d.borrow_mut().push(format!("{}->{} {:?}", ev.from, ev.target, ev.place)));
        TEST_ITEMS.with(|v| {
            let mut list = v.borrow_mut();
            if let (Some(from_idx), Some(to_idx)) = (
                list.iter().position(|&x| x as u64 == ev.from),
                list.iter().position(|&x| x as u64 == ev.target),
            ) {
                let item = list.remove(from_idx);
                list.insert(to_idx, item);
            }
        });
    });
    let body = v_flex().p_2().child(table).into_any_element();
    Some(SidebarPanel { title: "K0166".into(), body })
}

fn open_test_table(count: usize, touch: bool) -> (Scenario, Reset, Option<touch_mode::ForcedTouch>) {
    let forced = touch.then(touch_mode::ForcedTouch::new);
    TEST_STATE.with(|s| *s.borrow_mut() = (Default::default(), Default::default()));
    TEST_ITEMS.with(|v| *v.borrow_mut() = (1..=count).collect());
    TEST_SELECTED.with(|c| c.set(None));
    TEST_DROPS.with(|d| d.borrow_mut().clear());
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    let reset = Reset;
    s.size(1200., 800.);
    FORCED_SIDEBAR.with(|slot| slot.set(Some((long_table_panel, "k0166-test", DialogMode::Sidebar))));
    s.update(|e, _, cx| {
        e.sidebar_open = true;
        e.set_touch_seen(touch);
        cx.notify();
    });
    s.settle();
    (s, reset, forced)
}

/// Bounds of row `index` in table `table`, read from `button_probe` (`{table}-cell-*-{index}`).
fn probe_row_bounds(table: &str, index: usize) -> Bounds<Pixels> {
    let prefix = format!("{table}-cell-");
    let suffix = format!("-{index}");
    let mut found: Option<Bounds<Pixels>> = None;
    for key in buttons::all() {
        if key.starts_with(&prefix) && key.ends_with(&suffix)
            && let Some(b) = buttons::bounds(&key)
        {
            found = Some(match found {
                None => b,
                Some(acc) => {
                    let left = acc.origin.x.min(b.origin.x);
                    let top = acc.origin.y.min(b.origin.y);
                    let right = acc.right().max(b.right());
                    let bottom = acc.bottom().max(b.bottom());
                    Bounds::new(point(left, top), size(right - left, bottom - top))
                }
            });
        }
    }
    found.unwrap_or_else(|| panic!("{table} row {index} not found in button_probe: {:?}", buttons::all()))
}

/// Center of row `index`'s touch grip (uses recorded `{table}-grip-{index}` if present, else right edge of table).
fn probe_grip_point(table: &str, index: usize) -> Point<Pixels> {
    if let Some(b) = buttons::bounds(&format!("{table}-grip-{index}")) {
        return point(b.origin.x + b.size.width / 2., b.origin.y + b.size.height / 2.);
    }
    let surface = buttons::bounds(&format!("{table}-surface")).unwrap_or_else(|| panic!("{table}-surface not found"));
    let row = probe_row_bounds(table, index);
    point(surface.right() - px(12.), row.origin.y + row.size.height / 2.)
}

/// Upper quarter of row `target_idx` so a dragged row from below lands before it.
fn probe_upper_target(table: &str, target_idx: usize) -> Point<Pixels> {
    let b = probe_row_bounds(table, target_idx);
    point(b.origin.x + b.size.width / 2., b.origin.y + b.size.height * 0.2)
}

/// Center of row `target_idx` (for DropKind::Into targets).
fn probe_center_target(table: &str, target_idx: usize) -> Point<Pixels> {
    let b = probe_row_bounds(table, target_idx);
    point(b.origin.x + b.size.width / 2., b.origin.y + b.size.height / 2.)
}

/// Center of row `index`'s left name area (outside the grip).
fn name_point(dnd: &RowDnd, table: &'static str, index: usize) -> Point<Pixels> {
    let b = dnd.row_bounds(table, index).unwrap_or_else(|| panic!("{table} row {index} not painted"));
    point(b.origin.x + px(36.), b.origin.y + b.size.height / 2.)
}

/// Touch-drag row `from_idx`'s grip in `table` to `to`.
fn touch_drag_table_row(s: &mut Scenario, table: &str, from_idx: usize, to: Point<Pixels>, label: &str) {
    let from = probe_grip_point(table, from_idx);
    let grip = buttons::bounds(&format!("{table}-grip-{from_idx}")).unwrap_or_else(|| panic!("{label}: no grip"));
    let surface = buttons::bounds(&format!("{table}-surface")).unwrap_or_else(|| panic!("{label}: no surface"));
    if grip.origin.x < surface.origin.x || grip.right() > surface.right() {
        CUT_GRIPS.with(|c| c.borrow_mut().push(format!("{label}: the grip {grip:?} in {surface:?}")));
    }
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, from)]);
    for step in 1..=6 {
        let t = step as f32 / 6.0;
        let p = point(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Moved, p)]);
        s.advance_ms(16);
    }
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Ended, to)]);
    s.settle();
}

fn chart_series_names(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| {
        let ch = e
            .slide()
            .shapes
            .iter()
            .find_map(|sh| if let ShapeKind::Chart(c) = &sh.kind { Some(c.as_ref()) } else { None })
            .expect("chart on sheet");
        ch.groups
            .iter()
            .flat_map(|g| g.series.iter().map(|sr| sr.name.clone()))
            .collect()
    })
}

fn open_chart_series_panel_with_3_series(s: &mut Scenario) {
    let chart_id = s.with(|e, _| {
        e.slide()
            .shapes
            .iter()
            .find(|sh| matches!(sh.kind, ShapeKind::Chart(_)))
            .expect("chart")
            .id
    });
    s.update(move |e, _, cx| {
        e.selection = Some(chart_id);
        e.change_sheet_chart(
            |c: &mut Chart| {
                while c.groups[0].series.len() < 3 {
                    let mut dup = c.groups[0].series[0].clone();
                    let n = c.groups[0].series.len() + 1;
                    dup.name = format!("Series {n}");
                    c.groups[0].series.push(dup);
                }
                for (i, sr) in c.groups[0].series.iter_mut().enumerate() {
                    if sr.name.is_empty() {
                        sr.name = format!("Series {}", i + 1);
                    }
                }
            },
            cx,
        );
    });
    s.update(|e, w, cx| e.open_sheet_chart_panel(w, cx));
    s.settle();
    if buttons::bounds("chart-series-rows-surface").is_none() {
        buttons::click(s, "NamedInteger(\"chart-format-tab\", 1)");
        s.settle();
    }
}

fn docx_floating_heights(s: &mut Scenario) -> Vec<u32> {
    s.with(|e, _| {
        let mut out = Vec::new();
        if let Some(doc) = e.flow() {
            for block in &doc.body {
                if let ibis_doc_model::Block::Paragraph(p) = block {
                    for run in &p.runs {
                        if let ibis_doc_model::FlowRunKind::Shape(sh) = &run.kind
                            && let Some(f) = &sh.floating
                        {
                            out.push(f.relative_height);
                        }
                    }
                }
            }
        }
        out
    })
}

/// T1 & T2:
/// - T1 (R1): On a reorderable table, `TouchPhase::Started` on row 2's grip immediately sets
///   `RowDnd::dragging()` on that very frame (no long-press wait, no 4px move needed).
/// - T2 (R2, R3): On Chart Format > Series tab (3 series), dragging row 2's grip above row 1
///   does not scroll the table, lifting reorders to [1, 0, 2], and one `edit.undo` restores [0, 1, 2].
fn t1_t2_chart_series() {
    let _probe = buttons::Probe::new();
    // T1: Immediate `RowDnd::dragging()` on TouchPhase::Started (no time advance, no move).
    {
        let (mut s, _reset, _touch) = open_test_table(3, true);
        let (state, dnd) = test_state();
        let scroll_before = state.scrolled();
        let grip1 = probe_grip_point("k0166-test-table", 1);
        let target0 = probe_upper_target("k0166-test-table", 0);

        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, grip1)]);
        assert_eq!(
            dnd.dragging(),
            Some(("k0166-test-table", 2)),
            "T1: RowDnd::dragging() must be row 2 immediately on TouchPhase::Started without waiting"
        );
        for step in 1..=6 {
            let t = step as f32 / 6.0;
            let p = point(grip1.x, grip1.y + (target0.y - grip1.y) * t);
            s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Moved, p)]);
            s.advance_ms(16);
            assert!(
                (state.scrolled() - scroll_before).abs() < 0.5,
                "T2: table scroll must not move during grip drag"
            );
        }
        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Ended, target0)]);
        s.settle();
        assert_eq!(TEST_ITEMS.with(|v| v.borrow().clone()), vec![2, 1, 3], "T2: reordered to 2,1,3");
    }

    // T1 + T2 on real Chart Format > Series tab with Undo 1 step.
    {
        let _touch = touch_mode::ForcedTouch::new();
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        s.update(|e, _, cx| {
            e.set_touch_seen(true);
            cx.notify();
        });
        open_chart_series_panel_with_3_series(&mut s);
        let before = chart_series_names(&mut s);
        assert!(before.len() >= 3, "need at least 3 series, got {before:?}");
        let target0 = probe_upper_target("chart-series-rows", 0);
        touch_drag_table_row(&mut s, "chart-series-rows", 1, target0, "T2 chart-series-rows");

        let after = chart_series_names(&mut s);
        let mut expected = before.clone();
        expected.swap(0, 1);
        assert_eq!(after, expected, "T2: chart series must reorder to [1, 0, 2..]");

        s.menu("edit.undo");
        s.settle();
        assert_eq!(chart_series_names(&mut s), before, "T2: one undo step restores original chart series order");
    }
}

/// T3 (R2, D2): 30 rows in a 10-row-tall table. Dragging row 3's grip to the bottom edge and
/// holding stationary auto-scrolls the table so dropping lands at row 25 or beyond. Also verifies
/// mouse drag edge auto-scroll works through the same shared mechanism (D2).
fn t3_edge_autoscroll() {
    let _probe = buttons::Probe::new();
    let (mut s, _reset, _touch) = open_test_table(30, true);
    let (state, dnd) = test_state();
    let surface = buttons::bounds("k0166-test-table-surface").expect("table surface bounds");
    let grip2 = probe_grip_point("k0166-test-table", 2); // 3rd row (id = 3)
    let bottom_edge = point(grip2.x, surface.bottom() - px(6.));

    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, grip2)]);
    assert_eq!(dnd.dragging(), Some(("k0166-test-table", 3)), "T3: row 3 lifted immediately");
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Moved, bottom_edge)]);
    for _ in 0..140 {
        s.advance_ms(16);
        if state.scrolled() >= state.max_scroll() - 2. && state.max_scroll() > 0. {
            s.advance_ms(16);
            s.advance_ms(16);
            break;
        }
    }
    assert!(state.scrolled() > 200., "T3: edge auto-scroll must scroll down (scrolled={})", state.scrolled());
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Ended, bottom_edge)]);
    s.settle();

    let pos = TEST_ITEMS.with(|v| v.borrow().iter().position(|&id| id == 3).unwrap());
    assert!(pos >= 24, "T3: row 3 must reach at least 25th place (0-based >= 24), landed at {pos}");

    drop(_touch);
    drop(_reset);
    drop(s);

    // D2: Mouse drag also triggers edge auto-scroll.
    let (mut s, _reset, _touch) = open_test_table(30, false);
    let (state, dnd) = test_state();
    let surface = buttons::bounds("k0166-test-table-surface").expect("table surface bounds");
    let row2 = name_point(&dnd, "k0166-test-table", 2);
    let bottom_edge = point(row2.x, surface.bottom() - px(6.));
    s.dispatch(vec![
        PlatformInput::MouseMove(MouseMoveEvent { position: row2, ..Default::default() }),
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: row2, click_count: 1, ..Default::default() }),
        PlatformInput::MouseMove(MouseMoveEvent { position: point(row2.x, row2.y + px(8.)), pressed_button: Some(MouseButton::Left), ..Default::default() }),
        PlatformInput::MouseMove(MouseMoveEvent { position: bottom_edge, pressed_button: Some(MouseButton::Left), ..Default::default() }),
    ]);
    for _ in 0..140 {
        s.advance_ms(16);
        if state.scrolled() >= state.max_scroll() - 2. && state.max_scroll() > 0. {
            s.advance_ms(16);
            s.advance_ms(16);
            break;
        }
    }
    assert!(state.scrolled() > 200., "T3/D2: mouse drag edge auto-scroll must also scroll (scrolled={})", state.scrolled());
    s.dispatch(vec![PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: bottom_edge, click_count: 1, ..Default::default() })]);
    s.settle();
    let pos = TEST_ITEMS.with(|v| v.borrow().iter().position(|&id| id == 3).unwrap());
    assert!(pos >= 24, "T3/D2: mouse drag row 3 must also reach >= 24, landed at {pos}");
}

/// T4 & T5 (R4): Touching beside the grip and tapping selects the row (T5); flicking upward scrolls
/// the table (including momentum coasting) without lifting or reordering any row (T4).
fn t4_t5_scroll_and_tap() {
    let _probe = buttons::Probe::new();
    let (mut s, _reset, _touch) = open_test_table(30, true);
    let (state, dnd) = test_state();
    let initial_items = TEST_ITEMS.with(|v| v.borrow().clone());

    // T5: Tap on row 1's name selects row 2 (id = 2) and does not drag.
    let name1 = name_point(&dnd, "k0166-test-table", 1);
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, name1)]);
    assert_eq!(dnd.carried(), None, "T5: finger on name must not carry row");
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Ended, name1)]);
    s.settle();
    assert_eq!(TEST_SELECTED.with(|c| c.get()), Some(2), "T5: tap beside grip selects the row");
    assert_eq!(TEST_ITEMS.with(|v| v.borrow().clone()), initial_items, "T5: order unchanged");

    // T4: Fast upward swipe on row 8's name (near the bottom of the 10-row viewport so every move
    // stays inside the table) scrolls the table and coasts with momentum, without reordering.
    let name8 = name_point(&dnd, "k0166-test-table", 8);
    assert!(state.scrolled() < 1., "T4: starts at top");
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, name8)]);
    assert_eq!(dnd.carried(), None, "T4: finger on name must not carry row");
    for step in 1..=5 {
        let p = point(name8.x, name8.y - px(26. * step as f32));
        s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Moved, p)]);
        s.advance_ms(16);
    }
    let end_p = point(name8.x, name8.y - px(130.));
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Ended, end_p)]);
    let scrolled_at_end = state.scrolled();
    assert!(scrolled_at_end > 100., "T4: upward swipe beside grip must scroll the table (scrolled={scrolled_at_end})");
    for _ in 0..15 {
        s.advance_ms(16);
    }
    let scrolled_after_coast = state.scrolled();
    assert!(
        scrolled_after_coast > scrolled_at_end + 5.,
        "T4: flick must continue coasting ({scrolled_at_end} -> {scrolled_after_coast})"
    );
    assert_eq!(dnd.carried(), None, "T4: never dragged a row");
    assert_eq!(TEST_ITEMS.with(|v| v.borrow().clone()), initial_items, "T4: order unchanged");
}

/// T6 (R5): Every one of the 12 reorderable tables in `K0166-touch-reorder-table-grip.md` §2
/// reorders row 1 above row 0 when dragged by its touch grip.
fn t6_all_12_tables() {
    CUT_GRIPS.with(|c| c.borrow_mut().clear());
    let _touch = touch_mode::ForcedTouch::new();
    let _probe = buttons::Probe::new();

    // 1. chart-series-rows (XLSX chart format > Series)
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        s.update(|e, _, cx| { e.set_touch_seen(true); cx.notify(); });
        open_chart_series_panel_with_3_series(&mut s);
        let before = chart_series_names(&mut s);
        let to = probe_upper_target("chart-series-rows", 0);
        touch_drag_table_row(&mut s, "chart-series-rows", 1, to, "1. chart-series-rows");
        let after = chart_series_names(&mut s);
        assert_eq!(after[0], before[1], "1. chart-series-rows reordered");
    }

    // 2. conditional-rules-table (XLSX conditional formatting manager)
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        s.update(|e, _, cx| {
            e.set_touch_seen(true);
            let si = e.current_slide;
            let make = |formula: &str, priority: u32| ibis_doc_model::ConditionalFormat {
                source_index: None,
                ranges: vec![ibis_doc_model::CellRange { first_column: 0, first_row: 0, last_column: 0, last_row: 5 }],
                rules: vec![ibis_doc_model::CfRule {
                    kind: ibis_doc_model::CfKind::Expression(formula.to_string()),
                    priority,
                    stop: false,
                    style: None,
                }],
            };
            e.run_sheet(
                vec![
                    ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::AddConditional { sheet: si, format: make("A1>10", 1) }),
                    ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::AddConditional { sheet: si, format: make("A1>20", 2) }),
                ],
                cx,
            );
            cx.notify();
        });
        s.menu("xlsx.conditional");
        s.settle();
        let before: Vec<u32> = s.with(|e, _| {
            e.current_sheet().unwrap().1.conditional.iter().map(|cf| cf.rules[0].priority).collect()
        });
        assert_eq!(before.len(), 2);
        let to = probe_upper_target("conditional-rules-table", 0);
        touch_drag_table_row(&mut s, "conditional-rules-table", 1, to, "2. conditional-rules-table");
        let after: Vec<u32> = s.with(|e, _| {
            e.current_sheet().unwrap().1.conditional.iter().map(|cf| cf.rules[0].priority).collect()
        });
        assert_ne!(after, before, "2. conditional-rules-table priorities reordered: {before:?} -> {after:?}");
    }

    // 3. pivot-fields-table / pivot-layout-table (XLSX pivot fields)
    {
        let mut s = Scenario::open("test/editing/xlsx-pivot-not-refreshed.xlsx");
        s.size(1400., 900.);
        s.update(|e, _, cx| { e.set_touch_seen(true); cx.notify(); });
        s.click_cell("K5");
        s.menu("xlsx.pivot-insert");
        s.settle();
        buttons::click(&mut s, "pivot-create");
        s.settle();
        // Drag 2 fields from `pivot-fields-table` into the Row area ("drop here" is row 5), then reorder them in `pivot-layout-table`.
        let drop_row = probe_center_target("pivot-layout-table", 5);
        touch_drag_table_row(&mut s, "pivot-fields-table", 0, drop_row, "3a. pivot-fields-table -> row");
        let drop_row2 = probe_center_target("pivot-layout-table", 5);
        touch_drag_table_row(&mut s, "pivot-fields-table", 1, drop_row2, "3b. pivot-fields-table -> row");
        let before = s.with(|e, _| e.current_sheet().unwrap().1.pivots[0].row_fields.clone());
        assert_eq!(before.len(), 2, "3. two fields placed in Row area: {before:?}");
        // Scroll `pivot-layout-table` down so both placed row items (rows 5 and 6) are inside the viewport.
        let layout_box = buttons::bounds("pivot-layout-table-surface").expect("pivot-layout-table-surface");
        s.wheel(
            (f32::from(layout_box.origin.x + layout_box.size.width / 2.), f32::from(layout_box.origin.y + layout_box.size.height / 2.)),
            -200.,
        );
        s.settle();
        let to = probe_upper_target("pivot-layout-table", 5);
        touch_drag_table_row(&mut s, "pivot-layout-table", 6, to, "3c. pivot-layout-table reorder");
        let after = s.with(|e, _| e.current_sheet().unwrap().1.pivots[0].row_fields.clone());
        assert_eq!(after, vec![before[1], before[0]], "3. pivot-layout-table reordered");
    }

    // 4. sheet-selection-table (XLSX selection pane)
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        s.update(|e, w, cx| {
            e.set_touch_seen(true);
            e.insert_sheet_shape("rect", cx);
            e.insert_sheet_shape("rect", cx);
            e.open_xlsx_selection_pane(w, cx);
            cx.notify();
        });
        s.settle();
        let before: Vec<_> = s.with(|e, _| e.slide().shapes.iter().map(|sh| sh.id).collect());
        let to = probe_upper_target("sheet-selection-table", 0);
        touch_drag_table_row(&mut s, "sheet-selection-table", 1, to, "4. sheet-selection-table");
        let after: Vec<_> = s.with(|e, _| e.slide().shapes.iter().map(|sh| sh.id).collect());
        assert_ne!(after, before, "4. sheet-selection-table reordered");
    }

    // 5. sort-levels-table (XLSX sort levels)
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        s.update(|e, w, cx| {
            e.set_touch_seen(true);
            // Drawn wider, as a user can: at the first width the columns, buttons and grip of touch mode do not fit, and the grip is past the window's edge, where no finger can reach (K0338).
            e.sidebar_width = 420.;
            e.open_sort_panel(w, cx);
            cx.notify();
        });
        s.settle();
        buttons::click(&mut s, "sort-add");
        s.settle();
        // Confirm child dialog to add the 2nd level, then set its column to "B" so the two levels are distinct.
        s.key("enter");
        s.settle();
        s.update(|e, w, cx| {
            let inp = e.wb().sort_edit.as_ref().unwrap().levels[1].0.clone();
            inp.update(cx, |i, cx| i.set_value("B", w, cx));
            cx.notify();
        });
        s.settle();
        let before: Vec<String> = s.with(|e, cx| {
            e.wb().sort_edit.as_ref().unwrap().levels.iter().map(|(inp, _)| inp.read(cx).value().to_string()).collect()
        });
        assert!(before.len() >= 2 && before[0] != before[1], "5. sort levels distinct: {before:?}");
        let to = probe_upper_target("sort-levels-table", 0);
        let (grip, width) = (probe_grip_point("sort-levels-table", 1), s.with(|e, _| e.sidebar_width));
        assert!(grip.x < px(1200.), "setup: the grip {grip:?} is in the window, with a sidebar of {width}");
        touch_drag_table_row(&mut s, "sort-levels-table", 1, to, "5. sort-levels-table");
        let after: Vec<String> = s.with(|e, cx| {
            e.wb().sort_edit.as_ref().unwrap().levels.iter().map(|(inp, _)| inp.read(cx).value().to_string()).collect()
        });
        assert_eq!(after[0], before[1], "5. sort-levels-table reordered");
    }

    // 6. pptx-selection-table (Shell selection pane)
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 900.);
        s.update(|e, _, cx| {
            e.set_touch_seen(true);
            if e.shape_edit.selection_pane.is_none() {
                e.toggle_selection_pane(cx);
            }
            cx.notify();
        });
        s.settle();
        let before: Vec<_> = s.with(|e, _| e.slide().shapes.iter().map(|sh| sh.id).collect());
        assert!(before.len() >= 2);
        let to = probe_upper_target("pptx-selection-table", 0);
        touch_drag_table_row(&mut s, "pptx-selection-table", 1, to, "6. pptx-selection-table");
        let after: Vec<_> = s.with(|e, _| e.slide().shapes.iter().map(|sh| sh.id).collect());
        assert_ne!(after, before, "6. pptx-selection-table reordered");
    }

    // 7. toolbar-customize-order (Shell QAT / toolbar customize)
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        crate::shell::qat::reset();
        s.update(|e, w, cx| {
            e.set_touch_seen(true);
            e.open_settings(0, w, cx);
            e.open_toolbar_customize("qat", w, cx);
            cx.notify();
        });
        s.settle();
        // Start from clean QAT, add two commands so row 1 can be dragged above row 0.
        buttons::click(&mut s, "toolbar-customize-commands-toolbar-customize-add-1");
        buttons::click(&mut s, "toolbar-customize-commands-toolbar-customize-add-2");
        buttons::click(&mut s, "toolbar-customize-ok");
        s.settle();
        let before = crate::shell::qat::commands();
        assert!(before.len() >= 2, "7. need at least 2 QAT items: {before:?}");
        s.update(|e, w, cx| {
            e.open_settings(0, w, cx);
            e.open_toolbar_customize("qat", w, cx);
            cx.notify();
        });
        s.settle();
        let to = probe_upper_target("toolbar-customize-order", 0);
        touch_drag_table_row(&mut s, "toolbar-customize-order", 1, to, "7. toolbar-customize-order");
        buttons::click(&mut s, "toolbar-customize-ok");
        s.settle();
        let after = crate::shell::qat::commands();
        assert_eq!(after[0], before[1], "7. toolbar-customize-order reordered: {before:?} -> {after:?}");
        crate::shell::qat::reset();
    }

    // 8. merge-recipient-table (DOCX mail merge recipients)
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 900.);
        s.update(|e, w, cx| {
            e.set_touch_seen(true);
            e.open_merge(w, cx);
            e.set_merge_data(
                vec!["Name".into()],
                vec![vec!["Alice".into()], vec!["Bob".into()], vec!["Carol".into()]],
                cx,
            );
            e.open_merge_task(crate::docx::merge_panel::MergeDialog::Recipients, cx);
            cx.notify();
        });
        s.settle();
        let before: Vec<String> = s.with(|e, _| {
            e.doc_state().unwrap().merge.as_ref().unwrap().records.iter().map(|r| r[0].clone()).collect()
        });
        let to = probe_upper_target("merge-recipient-table", 0);
        touch_drag_table_row(&mut s, "merge-recipient-table", 1, to, "8. merge-recipient-table");
        let after: Vec<String> = s.with(|e, _| {
            e.doc_state().unwrap().merge.as_ref().unwrap().records.iter().map(|r| r[0].clone()).collect()
        });
        assert_eq!(after[0], before[1], "8. merge-recipient-table reordered");
    }

    // 9. docx-selection-floating (DOCX selection pane floating objects)
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.size(1200., 900.);
        s.update(|e, _, cx| {
            e.set_touch_seen(true);
            e.doc_insert_shape("rect", cx);
            e.doc_insert_shape("rect", cx);
            e.open_selection_pane(cx);
            cx.notify();
        });
        s.settle();
        let before = docx_floating_heights(&mut s);
        assert!(before.len() >= 2, "9. need at least 2 floating shapes, got {before:?}");
        let to = probe_upper_target("docx-selection-floating", 0);
        touch_drag_table_row(&mut s, "docx-selection-floating", 1, to, "9. docx-selection-floating");
        let after = docx_floating_heights(&mut s);
        assert_ne!(after, before, "9. docx-selection-floating reordered: {before:?} -> {after:?}");
    }

    // 10. anim-table (PPTX animation pane)
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 900.);
        s.update(|e, _, cx| {
            e.set_touch_seen(true);
            let ids: Vec<_> = e.slide().shapes.iter().take(2).map(|sh| sh.id).collect();
            let anims = vec![
                crate::pptx::animation_ui::effect(ids[0], ibis_doc_model::AnimationClass::Entrance, ibis_doc_model::AnimationLook::Fade),
                crate::pptx::animation_ui::effect(ids[1], ibis_doc_model::AnimationClass::Entrance, ibis_doc_model::AnimationLook::Zoom),
            ];
            let slide = e.current_slide;
            e.run(vec![Command::SetAnimations { slide, animations: anims }], cx);
            if e.pptx().is_none_or(|st| !st.animation_pane) {
                e.toggle_animation_pane(cx);
            }
            cx.notify();
        });
        s.settle();
        let before: Vec<_> = s.with(|e, _| e.slide().animations.iter().map(|a| a.shape).collect());
        assert_eq!(before.len(), 2);
        let to = probe_upper_target("anim-table", 0);
        touch_drag_table_row(&mut s, "anim-table", 1, to, "10. anim-table");
        let after: Vec<_> = s.with(|e, _| e.slide().animations.iter().map(|a| a.shape).collect());
        assert_eq!(after, vec![before[1], before[0]], "10. anim-table reordered");
    }

    // 11. pptx-reading-order-table (PPTX reading order pane)
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 900.);
        s.update(|e, _, cx| {
            e.set_touch_seen(true);
            e.open_reading_order_pane(cx);
            cx.notify();
        });
        s.settle();
        let before: Vec<_> = s.with(|e, _| e.slide().shapes.iter().map(|sh| sh.id).collect());
        assert!(before.len() >= 2);
        let to = probe_upper_target("pptx-reading-order-table", 0);
        touch_drag_table_row(&mut s, "pptx-reading-order-table", 1, to, "11. pptx-reading-order-table");
        let after: Vec<_> = s.with(|e, _| e.slide().shapes.iter().map(|sh| sh.id).collect());
        assert_eq!(after[0], before[1], "11. pptx-reading-order-table reordered");
    }

    // 12. pptx-smartart-text-table (PPTX SmartArt text pane)
    {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1200., 900.);
        s.update(|e, _, cx| {
            e.set_touch_seen(true);
            e.insert_smartart_with_items(
                crate::shell::smartart::SmartArtKind::BasicBlockList,
                &["First", "Second", "Third"],
                None,
                cx,
            );
            if e.pptx().is_none_or(|st| !st.smartart_text_pane) {
                e.toggle_smartart_text_pane(cx);
            }
            cx.notify();
        });
        s.settle();
        let before = s.with(|e, _| e.selected_smartart_data().unwrap().4);
        assert_eq!(before, vec!["First", "Second", "Third"]);
        let to = probe_upper_target("pptx-smartart-text-table", 0);
        touch_drag_table_row(&mut s, "pptx-smartart-text-table", 1, to, "12. pptx-smartart-text-table");
        let after = s.with(|e, _| e.selected_smartart_data().unwrap().4);
        assert_eq!(after, vec!["Second", "First", "Third"], "12. pptx-smartart-text-table reordered");
    }

    let cut = CUT_GRIPS.with(|c| c.take());
    assert!(cut.is_empty(), "every grip is whole in its table: {cut:#?}");
}

/// T7 (R6, D3): Cross-table touch drag from source tables that have `row_dnd` without explicit
/// `drag_handles()` (Pivot fields -> Row area, QAT commands -> Order list) shows a touch grip and
/// lifts/drops immediately.
fn t7_cross_table_drag() {
    let _touch = touch_mode::ForcedTouch::new();
    let _probe = buttons::Probe::new();

    // Pivot: drag field 0 from `pivot-fields-table` onto the Row placeholder in `pivot-layout-table`.
    {
        let mut s = Scenario::open("test/editing/xlsx-pivot-not-refreshed.xlsx");
        s.size(1400., 900.);
        s.update(|e, _, cx| { e.set_touch_seen(true); cx.notify(); });
        s.click_cell("K5");
        s.menu("xlsx.pivot-insert");
        s.settle();
        buttons::click(&mut s, "pivot-create");
        s.settle();

        assert!(
            buttons::bounds("pivot-fields-table-grip-0").is_some(),
            "T7/D3: pivot-fields-table must show a touch grip in touch mode"
        );
        let target = probe_center_target("pivot-layout-table", 5);
        touch_drag_table_row(&mut s, "pivot-fields-table", 0, target, "T7 pivot cross-table");

        let row_fields = s.with(|e, _| e.current_sheet().unwrap().1.pivots[0].row_fields.clone());
        assert_eq!(row_fields, vec![0], "T7: field 0 must be dropped into Pivot Row area");
    }

    // QAT: drag first draggable command from `toolbar-customize-commands` onto `toolbar-customize-order`.
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        s.size(1200., 900.);
        s.update(|e, w, cx| {
            e.set_touch_seen(true);
            e.open_settings(0, w, cx);
            e.open_toolbar_customize("qat", w, cx);
            cx.notify();
        });
        s.settle();
        buttons::click(&mut s, "toolbar-customize-reset");
        s.settle();

        let count_order_rows = || {
            buttons::all()
                .into_iter()
                .filter(|k| k.starts_with("toolbar-customize-order-toolbar-customize-remove-"))
                .count()
        };
        let before_count = count_order_rows();
        assert!(
            buttons::bounds("toolbar-customize-commands-grip-1").is_some(),
            "T7/D3: toolbar-customize-commands must show a touch grip on command rows in touch mode"
        );
        let target = probe_upper_target("toolbar-customize-order", 0);
        touch_drag_table_row(&mut s, "toolbar-customize-commands", 1, target, "T7 QAT cross-table");

        let after_count = count_order_rows();
        assert_eq!(after_count, before_count + 1, "T7: command dragged from command list must be added to QAT order");
    }
}

/// T8 (R7, D1): Mouse drag from the row's name AND from its grip both reorder as before.
fn t8_mouse_drag() {
    let _probe = buttons::Probe::new();
    let (mut s, _reset, _touch) = open_test_table(4, false);
    let dnd = test_state().1;

    let from = name_point(&dnd, "k0166-test-table", 1);
    let to = probe_upper_target("k0166-test-table", 0);
    s.drag_through(&[
        (f32::from(from.x), f32::from(from.y)),
        (f32::from(from.x), f32::from(from.y) - 6.),
        (f32::from(to.x), f32::from(to.y)),
        (f32::from(to.x), f32::from(to.y) - 0.5),
    ]);
    s.settle();
    assert_eq!(TEST_ITEMS.with(|v| v.borrow().clone()), vec![2, 1, 3, 4], "T8: mouse drag from name reorders");

    let from = probe_grip_point("k0166-test-table", 1);
    let to = probe_upper_target("k0166-test-table", 0);
    s.drag_through(&[
        (f32::from(from.x), f32::from(from.y)),
        (f32::from(from.x), f32::from(from.y) - 6.),
        (f32::from(to.x), f32::from(to.y)),
        (f32::from(to.x), f32::from(to.y) - 0.5),
    ]);
    s.settle();
    assert_eq!(TEST_ITEMS.with(|v| v.borrow().clone()), vec![1, 2, 3, 4], "T8: mouse drag from grip reorders");
}

/// T9 (R8): A second finger arriving while dragging OR `TouchPhase::Cancelled` cancels the drag
/// and leaves the row order unchanged.
fn t9_second_finger_and_cancel() {
    let _probe = buttons::Probe::new();
    let (mut s, _reset, _touch) = open_test_table(4, true);
    let dnd = test_state().1;

    let from = probe_grip_point("k0166-test-table", 1);
    let to = probe_upper_target("k0166-test-table", 0);
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, from)]);
    assert_eq!(dnd.dragging(), Some(("k0166-test-table", 2)));
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Moved, to)]);
    let second = point(from.x - px(40.), from.y + px(20.));
    s.dispatch(vec![Scenario::finger_event(2, TouchPhase::Started, second)]);
    s.dispatch(vec![Scenario::finger_event(2, TouchPhase::Ended, second)]);
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Ended, to)]);
    s.settle();
    assert_eq!(dnd.carried(), None, "T9: second finger cancels the drag");
    assert_eq!(TEST_ITEMS.with(|v| v.borrow().clone()), vec![1, 2, 3, 4], "T9: order unchanged after second finger");

    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, from)]);
    assert_eq!(dnd.dragging(), Some(("k0166-test-table", 2)));
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Moved, to)]);
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Cancelled, to)]);
    s.settle();
    assert_eq!(dnd.carried(), None, "T9: Cancelled cancels the drag");
    assert_eq!(TEST_ITEMS.with(|v| v.borrow().clone()), vec![1, 2, 3, 4], "T9: order unchanged after Cancelled");
}

/// T10 (R9): In touch mode, the grip hit area's width and height both meet `touch_mode::control_size`
/// (`>= touch_mode::min_target()`). In mouse mode, row height stays at the compact desktop height.
fn t10_grip_hit_size() {
    let _probe = buttons::Probe::new();
    let min = touch_mode::min_target();
    {
        let (_s, _reset, _touch) = open_test_table(4, true);
        let dnd = test_state().1;
        let row = dnd.row_bounds("k0166-test-table", 0).expect("row 0 painted");
        assert!(
            f32::from(row.size.height) >= min - 0.5,
            "T10/R9: row height in touch mode must be >= min_target ({min}), got {:?}",
            row.size.height
        );
        let grip = buttons::bounds("k0166-test-table-grip-0").expect("T10: grip bounds must be recorded");
        assert!(
            f32::from(grip.size.width) >= min - 0.5,
            "T10/R9: grip width must be >= min_target ({min}), got {:?}",
            grip.size.width
        );
        assert!(
            f32::from(grip.size.height) >= min - 0.5,
            "T10/R9: grip height must be >= min_target ({min}), got {:?}",
            grip.size.height
        );
    }
    {
        let (_s, _reset, _touch) = open_test_table(4, false);
        let dnd = test_state().1;
        let row = dnd.row_bounds("k0166-test-table", 0).expect("row 0 painted in mouse mode");
        assert!(
            (f32::from(row.size.height) - 30.).abs() < 1.,
            "T10: mouse mode row height stays 30px, got {:?}",
            row.size.height
        );
    }
}

/// K0325: a finger on what covers a grip (a menu over the panel) does not lift the row under it.
fn k0325_t03() {
    use crate::shell::chrome::{MenuEntry, MenuItem};
    use std::sync::atomic::{AtomicU32, Ordering};
    static PRESSED: AtomicU32 = AtomicU32::new(0);
    let _probe = buttons::Probe::new();
    let (mut s, _reset, _touch) = open_test_table(4, true);
    let dnd = test_state().1;
    let at = probe_grip_point("k0166-test-table", 1);
    // (The menu's left edge is 40 pixels left of the grip, its first line at the grip's height.)
    s.update(|e, w, cx| {
        let line = MenuItem::new("k0325", "A line long enough to go over the grip").on(|_, _, _| {
            PRESSED.fetch_add(1, Ordering::Relaxed);
        });
        e.open_popup_entries(vec![MenuEntry::Item(line)], point(at.x - px(40.), at.y - px(18.)), w, cx);
    });
    s.settle();
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Started, at)]);
    assert_eq!(dnd.dragging(), None, "the row under the menu is not lifted");
    s.dispatch(vec![Scenario::finger_event(1, TouchPhase::Ended, at)]);
    s.settle();
    assert_eq!(PRESSED.load(Ordering::Relaxed), 1, "setup: the menu's line was over the grip");
    assert_eq!(TEST_ITEMS.with(|v| v.borrow().clone()), vec![1, 2, 3, 4], "the order is as it was");
}
