// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Optional pointer-reorder behavior shared by editable data tables.
use super::*;
pub(crate) fn table_surface() -> Div {
    v_flex()
        .w_full()
        .border_1()
        .border_color(rgb(BORDER))
        .rounded_md()
        .overflow_hidden()
}
pub const TABLE_ROW_HEIGHT: f32 = 36.;
/// What a medium button takes around its label: the padding (`px_2p5`, 10 px each side, in the component), its 1 px border each side, and rounding headroom.
const BUTTON_ROOM: f32 = 2.0 * 10.0 + 6.0;
/// Horizontal room around text in a fitted heading or text column (4 px padding each side + 4 px rounding/fallback headroom).
const TEXT_COLUMN_ROOM: f32 = 12.0;
/// Room the flex column keeps before fitted columns wrap multi-word labels onto two lines (so a single word like `OpenDocument` still fits).
pub(crate) const FIT_MIN_FLEX: f32 = 160.0;
/// Hard floor kept for a `ColumnWidth::Flex` column even when fitted columns' single-word floors would otherwise squeeze it below readable width (K0238 RN10).
const MIN_FLEX_GUARD: f32 = 132.0;
/// The height of a table's row now (K0113 D).
pub fn table_row_height() -> f32 {
    ibis_office_base::touch_mode::control_size(TABLE_ROW_HEIGHT)
}
/// How long a row takes to move aside for a dragged row (`live_reorder`).
pub(crate) const REORDER_MOVE_MS: u64 = 160;
/// The easing of that move (ease-out, cubic).
pub(crate) fn reorder_ease(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}
/// The shadow of a row lifted by the pointer (`live_reorder`): one above and
/// one below the row, so it stands out from the rows it floats over.
pub(crate) fn lifted_row_shadow() -> Vec<BoxShadow> {
    [-3., 3.]
        .into_iter()
        .map(|dy| BoxShadow { color: gpui_kit::black().opacity(0.18), offset: point(px(0.), px(dy)), blur_radius: px(6.), spread_radius: px(0.), inset: false })
        .collect()
}
/// Where a row carried by the pointer stands among the rows it may take the places of (`lo..=hi`): it passes a neighbour when
/// the centre of the carried row (`center`) passes the neighbour's centre. `at` is where it stood, `top_of(k)` the top of the
/// place of row `k`, `height` the one height of the rows. The live reorder of `RowDnd` (`live_reorder`).
pub(crate) fn reorder_step(mut at: usize, lo: usize, hi: usize, center: f32, height: f32, top_of: impl Fn(usize) -> f32) -> usize {
    while at < hi && center >= top_of(at + 1) + height / 2. {
        at += 1;
    }
    while at > lo && center <= top_of(at - 1) + height / 2. {
        at -= 1;
    }
    at
}
/// The heading row's background in every table (a light grey); `DataTable::header_bg` overrides it.
pub(crate) const TABLE_HEADER_BG: u32 = 0xf3f4f6;
/// What a screen keeps for one reorderable list (`DataTable::reorder_list`): the table's scroll and the drag of its rows. Cloning shares them.
#[derive(Clone, Default)]
pub struct ListState {
    /// The table's id (set when the table is made).
    id: Rc<std::cell::Cell<&'static str>>,
    pub table: super::virtual_table::TableState,
    pub dnd: super::row_dnd::RowDnd,
}
impl ListState {
    /// The bounds row `index` was last painted at.
    pub fn row_bounds(&self, index: usize) -> Option<Bounds<Pixels>> {
        self.dnd.row_bounds(self.id.get(), index)
    }
    /// Give up a drag in progress (Escape). Whether there was one.
    #[allow(dead_code)] // Part of the list's drag API; the window's Escape handling does not call it yet.
    pub(crate) fn cancel(&self) -> bool {
        self.dnd.cancel()
    }
    /// The id of the row that is dragged (or held).
    pub fn dragging(&self) -> Option<u64> {
        self.dnd.carried().map(|(_, id)| id)
    }
    /// How far below its own place the dragged row (row `index`) is carried.
    pub fn lift_offset(&self, index: usize) -> Option<f32> {
        self.dnd.lift_offset(self.id.get(), index)
    }
}
/// A control in a row that has its own click: pressing it does not begin to drag the row.
pub fn no_drag(child: impl IntoElement) -> Div {
    div().child(child).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}
/// The one table of the app (#456): every table is made with `virtualized`, `reorder_list` or `reorder_list_dnd`, whose cells are one line, cut with an
/// ellipsis and a tooltip of the whole text (a table whose rows grow, `auto_height`, wraps). There is no other way to make one
/// (`crates/ibis-office-app/tests/issue456_tables_rule.rs`).
#[derive(IntoElement)]
pub struct DataTable {
    id: &'static str,
    height: f32,
    editor: WeakEntity<BaseEditor>,
    virt: super::virtual_table::Virtual,
    header_bg: u32,
}
impl DataTable {
    /// The scrolling table of a pane with one table (see `virtual_table.rs`): the heading row stays, only the value
    /// rows scroll and have a scrollbar, and `build` is asked for the visible rows alone. `header` has one element
    /// per column; `build` returns one `TableRow` per row of the range, each with one element per column.
    pub fn virtualized(
        id: &'static str,
        columns: Vec<super::virtual_table::TableColumn>,
        header: Vec<impl Into<super::virtual_table::TableCell>>,
        state: super::virtual_table::TableState,
        count: usize,
        build: impl Fn(std::ops::Range<usize>, &mut Window, &mut App) -> Vec<super::virtual_table::TableRow> + 'static,
        cx: &Context<BaseEditor>,
    ) -> Self {
        let header: Vec<super::virtual_table::TableCell> = header.into_iter().map(Into::into).collect();
        let virt = super::virtual_table::Virtual { columns, header, state, count, build: Rc::new(build), empty: None, dnd: None, row_actions: 0, wide_actions: 0, drag_handle: false, live_reorder: false, fit_rows: None, auto_height: false, headerless: false, fit: Vec::new(), fitted: None, measured: Default::default() };
        Self { id, height: table_row_height(), editor: cx.weak_entity(), virt, header_bg: TABLE_HEADER_BG }
    }
    /// The heading row's background, when it must differ from the app-wide `TABLE_HEADER_BG`.
    #[allow(dead_code)] // Shared-control option; no table has another heading colour yet.
    pub(crate) fn header_bg(mut self, color: u32) -> Self {
        self.header_bg = color;
        self
    }
    /// What the scrolling table shows in place of the rows when there are none.
    pub fn empty(mut self, element: AnyElement) -> Self {
        let v = &mut self.virt;
        v.empty = Some(element);
        self
    }
    /// Rows are dragged between this table and the others that share `dnd`, and `on_drop` is told what fell on a row
    /// of this table (the ids the rows were given with `TableRow::draggable`, `drop_between`, `drop_into`).
    pub fn row_dnd(
        mut self,
        dnd: super::row_dnd::RowDnd,
        on_drop: impl Fn(&mut BaseEditor, super::row_dnd::RowDropEvent, &mut Window, &mut Context<BaseEditor>) + 'static,
    ) -> Self {
        let v = &mut self.virt;
        v.dnd = Some((dnd, Rc::new(on_drop)));
        self
    }

    /// The rows of this table dragged by `row_dnd` reorder live, as `reorderable` tables do: the rows between the dragged
    /// row's place and the place it would take slide aside (with the table's one move animation) and the dragged row goes
    /// to that place, instead of an insertion line. For a table whose rows only change places among themselves (every
    /// row `drop_between`, no group rows).
    pub fn live_reorder(mut self) -> Self {
        let v = &mut self.virt;
        v.live_reorder = true;
        self
    }

    /// The most buttons (`TableRow::action`) a row has at its end; the room is kept in every row and the heading row.
    pub fn row_actions(mut self, most: usize) -> Self {
        let v = &mut self.virt;
        v.row_actions = most;
        self
    }

    /// How many of the `row_actions` (the last ones) are `TableRow::action_when_wide`: they show only when the table is wide.
    pub fn wide_actions(mut self, count: usize) -> Self {
        let v = &mut self.virt;
        v.wide_actions = count;
        self
    }

    /// A draggable row (`TableRow::draggable`) ends in the three-line grip that says it can be dragged (after the row's
    /// buttons). The room is kept in every row and the heading row, so the columns line up.
    pub fn drag_handles(mut self) -> Self {
        let v = &mut self.virt;
        v.drag_handle = true;
        self
    }

    /// The table stands among other controls of a pane (it does not fill the pane): as high as its rows, up to `most` of them, then it scrolls.
    pub fn fit_rows(mut self, most: usize) -> Self {
        let v = &mut self.virt;
        v.fit_rows = Some(most);
        self
    }

    /// The table is as high as all its rows (and the heading row): it has no scroll bar of its own, so the page that holds it is the one that
    /// scrolls (the table of the AI接続情報 in the settings, #229, and the file-associations table, K0238). Rows and heading grow vertically when text wraps.
    pub fn auto_height(mut self) -> Self {
        let v = &mut self.virt;
        v.auto_height = true;
        v.fit_rows = Some(usize::MAX);
        self
    }

    /// The column `id` holds buttons (`action_button` / `wrapping_action_button`) whose labels the language gives: wide enough for one line when the table has room,
    /// and able to wrap multi-word labels down to the widest unbreakable word when the pane is narrow so the flex column never collapses (K0203, K0238 RN10).
    pub fn fit_button_column(mut self, id: &'static str, labels: Vec<SharedString>) -> Self {
        let v = &mut self.virt;
        v.fit.push(super::virtual_table::ColumnFit { id, labels, text_scale: 1.0, room: BUTTON_ROOM, min_width: 0., wrap_words: true });
        self
    }

    /// The column `id` fits its heading or cell labels in the active language and display scale (K0238): wide enough for one line when the table has room, and able to wrap
    /// multi-word (or CJK) headings down to the widest unbreakable word when the dialog or pane is narrow, while never shrinking below `min_width`.
    pub fn fit_text_column(mut self, id: &'static str, labels: Vec<SharedString>, text_scale: f32, min_width: f32) -> Self {
        let v = &mut self.virt;
        v.fit.push(super::virtual_table::ColumnFit { id, labels, text_scale, room: TEXT_COLUMN_ROOM, min_width, wrap_words: true });
        self
    }

    /// No heading row.
    pub fn headerless(mut self) -> Self {
        let v = &mut self.virt;
        v.headerless = true;
        self
    }

    /// A list the user reorders by dragging its rows (the series of a chart, the objects of a slide...): the shared scrolling table
    /// with its lifted row, shadow and live move (`live_reorder`). `build` makes the rows of the visible range (each `TableRow` with its
    /// own `draggable(id, label)` and `drop_between(id)`); `commit` is told the id of the row that was moved and the id of the row whose
    /// place it took (the row that stood where the moved row now is).
    pub fn reorder_list(
        id: &'static str,
        columns: Vec<super::virtual_table::TableColumn>,
        header: Vec<impl Into<super::virtual_table::TableCell>>,
        list: &ListState,
        count: usize,
        build: impl Fn(std::ops::Range<usize>, &mut Window, &mut App) -> Vec<super::virtual_table::TableRow> + 'static,
        commit: impl Fn(&mut BaseEditor, usize, usize, &mut Window, &mut Context<BaseEditor>) + 'static,
        cx: &Context<BaseEditor>,
    ) -> Self {
        Self::reorder_list_dnd(id, columns, header, list, count, build, move |e, ev, w, cx| commit(e, ev.from as usize, ev.target as usize, w, cx), cx)
    }

    /// As `reorder_list`, and the drop is handed over whole: rows of another table that shares `list.dnd` (the commands to put in a
    /// list: `TableRow::draggable` rows of a table with `row_dnd`) can be dropped on the rows, with the insertion line, and `on_drop`
    /// tells the table the row came from (`RowDropEvent::from_table`). A row of the list itself moves live and `on_drop`'s target is
    /// the place it took.
    pub fn reorder_list_dnd(
        id: &'static str,
        columns: Vec<super::virtual_table::TableColumn>,
        header: Vec<impl Into<super::virtual_table::TableCell>>,
        list: &ListState,
        count: usize,
        build: impl Fn(std::ops::Range<usize>, &mut Window, &mut App) -> Vec<super::virtual_table::TableRow> + 'static,
        on_drop: impl Fn(&mut BaseEditor, super::row_dnd::RowDropEvent, &mut Window, &mut Context<BaseEditor>) + 'static,
        cx: &Context<BaseEditor>,
    ) -> Self {
        list.id.set(id);
        Self::virtualized(id, columns, header, list.table.clone(), count, build, cx).drag_handles().live_reorder().row_dnd(list.dnd.clone(), on_drop)
    }

    pub fn row_height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }
}
impl RenderOnce for DataTable {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        {
            let mut v = self.virt;
            // What is measured as the table is painted (its width, the texts that were cut) is kept by its place in the window, whatever `TableState` the screen gives.
            v.measured = window.use_keyed_state(SharedString::from(format!("{}-measured", self.id)), cx, |_, _| Rc::new(super::virtual_table::Measured::default())).read(cx).clone();
            let fits = std::mem::take(&mut v.fit);
            if !fits.is_empty() {
                let rem = f32::from(window.rem_size());
                let mut ideal: std::collections::BTreeMap<&'static str, f32> = std::collections::BTreeMap::new();
                let mut floor: std::collections::BTreeMap<&'static str, f32> = std::collections::BTreeMap::new();
                for fit in fits {
                    let size = rem * fit.text_scale;
                    let measure = |text: &str| super::dropdown_list::label_width(window, text, size) + fit.room;
                    let mut col_ideal = fit.min_width;
                    let mut col_floor = fit.min_width;
                    for label in &fit.labels {
                        let full = measure(label);
                        col_ideal = col_ideal.max(full);
                        let min_w = if !fit.wrap_words {
                            full
                        } else if label.chars().any(char::is_whitespace) {
                            label.split_whitespace().map(&measure).fold(fit.min_width, f32::max)
                        } else if label.chars().any(is_cjk_or_breakable) {
                            full.min((full * 0.58 + size).ceil()).max(fit.min_width)
                        } else {
                            full
                        };
                        col_floor = col_floor.max(min_w);
                    }
                    let e_ideal = ideal.entry(fit.id).or_insert(0.);
                    *e_ideal = e_ideal.max(col_ideal.ceil());
                    let e_floor = floor.entry(fit.id).or_insert(0.);
                    *e_floor = e_floor.max(col_floor.ceil());
                }
                // (A fitted column is a fixed one: its width is the one `fitted` says.)
                for column in &mut v.columns {
                    if let Some(&w) = ideal.get(column.id) {
                        column.width = super::virtual_table::ColumnWidth::Fixed(w);
                    }
                }
                let (columns, state, drag_handle, row_actions) = (v.columns.clone(), v.state.clone(), v.drag_handle, v.row_actions);
                v.fitted = Some(Rc::new(move |body_w: f32| {
                    let mut chosen: std::collections::BTreeMap<&'static str, f32> = ideal.clone();
                    if body_w > 0. {
                        let has_flex = columns.iter().any(|c| matches!(c.width, super::virtual_table::ColumnWidth::Flex));
                        let other_fixed: f32 = columns
                            .iter()
                            .filter(|c| !ideal.contains_key(c.id))
                            .map(|c| state.width(c))
                            .sum();
                        let fitted_total: f32 = ideal.values().sum();
                        let overhead = 8. + if drag_handle { ibis_office_base::touch_mode::control_size(24.) } else { 0. } + row_actions as f32 * ibis_office_base::touch_mode::control_size(28.);
                        let flex_target = if has_flex { FIT_MIN_FLEX } else { 0. };
                        let deficit = (other_fixed + fitted_total + overhead + flex_target) - body_w;
                        if deficit > 0. {
                            let shrinkable: f32 = ideal.iter().map(|(id, &w)| (w - floor.get(id).copied().unwrap_or(w)).max(0.)).sum();
                            if shrinkable > 0. {
                                let ratio = (deficit / shrinkable).min(1.0);
                                for (id, w) in &mut chosen {
                                    let lo = floor.get(id).copied().unwrap_or(*w);
                                    *w = (*w - (*w - lo).max(0.) * ratio).ceil().max(lo);
                                }
                            }
                        }
                        // K0238 RN10 safety guard: never let fitted fixed columns squeeze a flex column below readable width or overflow the table surface.
                        let chosen_total: f32 = chosen.values().sum();
                        let flex_guard = if has_flex { MIN_FLEX_GUARD.min((body_w - other_fixed - overhead).max(0.) * 0.45) } else { 0. };
                        let budget = (body_w - other_fixed - overhead - flex_guard).max(0.);
                        if chosen_total > budget && chosen_total > 0. {
                            let scale = budget / chosen_total;
                            for w in chosen.values_mut() {
                                *w = (*w * scale).floor().max(1.);
                            }
                        }
                    }
                    chosen
                }));
            }
            if let Some((dnd, _)) = v.dnd.as_ref() {
                let (dnd, editor) = (dnd.clone(), self.editor.clone());
                cx.defer(move |cx| {
                    let _ = editor.update(cx, |e, _| e.active_row_dnd = Some(dnd));
                });
            }
            super::virtual_table::render(self.id, self.height, v, self.editor, self.header_bg, window, cx)
        }
    }
}

/// Whether `c` belongs to a script that wraps without spaces (CJK, Kana, Hangul, Thai), so a fitted column heading may wrap onto two lines when the table is narrow.
fn is_cjk_or_breakable(c: char) -> bool {
    matches!(c as u32, 0x0E00..=0x0E7F | 0x3000..=0x30FF | 0x3400..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}
