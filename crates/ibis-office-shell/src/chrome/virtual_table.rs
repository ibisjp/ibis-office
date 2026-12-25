// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The scrolling mode of the shared table (`DataTable::virtualized`): a pane with one table in it. The header row
//! stays where it is, only the value rows scroll (and only they have a scrollbar), the rows are made for the
//! visible range alone (so tens of thousands of rows stay light), and the columns that say so are resized by
//! dragging the border of their heading. The pane around it uses `SidebarPanel::fill`, which leaves the pane without
//! a scrollbar of its own.
use super::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ops::Range;
use super::data_table::table_surface;
use super::row_dnd::{DropHandler, DropKind, RowDnd};

/// The background of a group row (a heading row inside the rows).
pub(crate) const GROUP_ROW_BG: u32 = 0xf8f9fb;
/// The size of a row-end action button, and the gap between two.
const ACTION_SIZE: f32 = 28.;
/// The size of a row's action button now (K0113 D).
fn action_size() -> f32 {
    ibis_office_base::touch_mode::control_size(ACTION_SIZE)
}
/// The room of the grip at the end of a draggable row (`DataTable::drag_handles`).
const GRIP_WIDTH: f32 = 24.;
/// A table is "wide" (its `TableRow::action_when_wide` buttons show) when, with every button and the grip in place, the flex
/// column keeps at least this much for its text.
const WIDE_FLEX_MIN: f32 = 120.;
/// The width of the handle at the end of a resizable column's heading.
const RESIZE_HANDLE: f32 = 6.;

/// How wide a column is.
#[derive(Clone, Copy, Debug)]
pub enum ColumnWidth {
    Fixed(f32),
    /// Dragged by the border of its heading, between `min` and `max`.
    Resizable { min: f32, default: f32, max: f32 },
    /// Takes what the other columns leave. At most one.
    Flex,
}

#[derive(Clone, Copy, Debug)]
pub struct TableColumn {
    pub id: &'static str,
    pub width: ColumnWidth,
}

impl TableColumn {
    pub const fn fixed(id: &'static str, width: f32) -> Self {
        Self { id, width: ColumnWidth::Fixed(width) }
    }
    pub const fn resizable(id: &'static str, min: f32, default: f32, max: f32) -> Self {
        Self { id, width: ColumnWidth::Resizable { min, default, max } }
    }
    pub const fn flex(id: &'static str) -> Self {
        Self { id, width: ColumnWidth::Flex }
    }
}

pub struct Drag {
    id: &'static str,
    x0: f32,
    w0: f32,
    min: f32,
    max: f32,
}

#[derive(Default)]
struct ColumnState {
    widths: BTreeMap<&'static str, f32>,
    drag: Option<Drag>,
}

/// What the screen keeps for one table: the scroll position and the dragged column widths. Cloning shares them.
#[derive(Clone, Default)]
pub struct TableState {
    pub scroll: UniformListScrollHandle,
    columns: Rc<RefCell<ColumnState>>,
    built: Rc<RefCell<Range<usize>>>,
    largest_batch: Rc<Cell<usize>>,
}

/// How often in a row a width goes back to the one before, or a text between cut and whole, and is still drawn again: once for the frame laid out before the width was
/// known and once for a window made wider and narrower again by its edge.
const MOST_TURNS: u8 = 2;

/// What a table was measured to be where it is painted: kept by its place in the window (`DataTable::render`, keyed by the element's id and its parents'), not in the
/// `TableState` its screen gives. A screen may make that state anew for each frame, or draw one state in two places of two widths (a pane and a dialog over it):
/// what one frame or place measured was then lost to, or taken for, the other's, and each asked for another frame without end (#456).
///
/// A frame is asked for only when what was measured changes what is drawn, and not when it goes there and back without a calm frame between (`MOST_TURNS`: two tables
/// of one id in one parent still share a place).
#[derive(Default)]
pub(crate) struct Measured {
    /// The width of the rows' area as of the last layout (0 before the first), for the actions that show only in a wide table and the columns' widths.
    body_width: Cell<f32>,
    /// The width before that one, and how often it went back to the one before, until a paint finds the width as it was.
    width_before: Cell<(Option<f32>, u8)>,
    /// Which text cells (`{id}-head-{column}`, `{id}-cell-{column}-{row}`) were cut at their painted width as of the last paint (#456): those get the tooltip with the whole text.
    cut: RefCell<std::collections::HashSet<SharedString>>,
    /// The cells that went between cut and whole since a paint last found them as they were, and how often.
    cut_turns: RefCell<std::collections::HashMap<SharedString, u8>>,
}

impl Measured {
    pub(crate) fn body_width(&self) -> f32 {
        self.body_width.get()
    }

    /// The rows' area is `w` px wide now. Whether the table should look at how it is drawn in that width.
    fn set_body_width(&self, w: f32) -> bool {
        let was = self.body_width.get();
        if (was - w).abs() <= 0.5 {
            self.width_before.set((None, 0));
            return false;
        }
        self.body_width.set(w);
        let (before, turns) = self.width_before.get();
        let turns = if before.is_some_and(|b| (b - w).abs() <= 0.5) { turns.saturating_add(1) } else { turns };
        self.width_before.set((Some(was), turns));
        turns <= MOST_TURNS
    }

    /// The cell `key` is cut now, or is not. Whether the table should be drawn again for its tooltip.
    fn set_cut(&self, key: SharedString, now: bool) -> bool {
        let changed = if now { self.cut.borrow_mut().insert(key.clone()) } else { self.cut.borrow_mut().remove(&key) };
        let mut turns = self.cut_turns.borrow_mut();
        if !changed {
            turns.remove(&key);
            return false;
        }
        let turn = turns.entry(key).or_insert(0);
        *turn = turn.saturating_add(1);
        *turn <= MOST_TURNS
    }
}

impl TableState {
    pub fn width(&self, column: &TableColumn) -> f32 {
        match column.width {
            ColumnWidth::Fixed(w) => w,
            ColumnWidth::Resizable { min, default, max } => self.columns.borrow().widths.get(column.id).copied().unwrap_or(default).clamp(min, max),
            ColumnWidth::Flex => 0.,
        }
    }

    /// Scroll so that the row is in view (nothing moves if it already is).
    pub fn scroll_to(&self, index: usize) {
        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
    }

    /// The scroll offset of the rows, in px (0 at the top).
    pub fn scrolled(&self) -> f32 {
        -f32::from(self.scroll.0.borrow().base_handle.offset().y)
    }

    /// The height of the rows' viewport as of the last layout (0 before the first).
    pub(crate) fn viewport(&self) -> f32 {
        f32::from(self.scroll.0.borrow().base_handle.bounds().size.height)
    }

    /// The most the rows can scroll, in px.
    pub fn max_scroll(&self) -> f32 {
        f32::from(self.scroll.0.borrow().base_handle.max_offset().y)
    }

    /// The rows the screen should have ready: the visible ones and a screenful on each side.
    pub fn window(&self, row_height: f32, count: usize) -> Range<usize> {
        let viewport = if self.viewport() > 0. { self.viewport() } else { 800. };
        let visible = (viewport / row_height).ceil() as usize + 1;
        let first = (self.scrolled() / row_height).floor().max(0.) as usize;
        first.saturating_sub(visible).min(count)..(first + 2 * visible).min(count)
    }

    /// The range of rows the last frame made (the rows the list asked for), and (`largest_batch`) the most it asked for at once.
    pub fn last_built(&self) -> Range<usize> {
        self.built.borrow().clone()
    }

    /// The most rows the list has asked for at once, since the table was made.
    pub fn largest_batch(&self) -> usize {
        self.largest_batch.get()
    }

    pub fn dragging(&self) -> bool {
        self.columns.borrow().drag.is_some()
    }
}

/// A heading row of the table: one cell over the whole row, in the same rows (the same scrolling and the same
/// making of the visible rows only) as the rows below it. `collapsed` is `None` for a heading that does not fold;
/// the screen keeps whether it is folded and makes the rows below accordingly (`TableRow::on_click` toggles).
pub struct GroupHeader {
    pub icon: Option<&'static str>,
    pub label: SharedString,
    pub count: Option<usize>,
    pub collapsed: Option<bool>,
}

/// What a row is dragged by: its id (the screen's own number) and the label that follows the pointer.
pub struct RowDrag {
    pub id: u64,
    pub label: SharedString,
}

/// A button at the end of a row (delete, settings…).
pub struct RowAction {
    /// Shown only when the table is wide (see `WIDE_FLEX_MIN`).
    pub(crate) wide_only: bool,
    pub id: &'static str,
    pub icon: &'static str,
    pub tooltip: SharedString,
    pub on_click: Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>,
}

/// How a text cell is styled when rendered by `DataTable` (`TableCell::text`).
#[derive(Clone, Debug, Default)]
pub struct CellTextStyle {
    pub font_size: Option<Pixels>,
    /// Font size relative to `window.rem_size()` (`0.75` for `text_xs`, `0.875` for `text_sm`).
    pub rem_scale: Option<f32>,
    pub font_weight: Option<FontWeight>,
    pub text_color: Option<u32>,
    pub italic: bool,
    pub underline: bool,
    pub line_through: bool,
    pub padding_x: Option<Pixels>,
    pub padding_right: Option<Pixels>,
    pub cursor_pointer: bool,
}

/// Text and style kept alongside a cell so `virtual_table` can measure truncation and show a
/// hover tooltip containing the full text when (and only when) the cell overflows its width.
#[derive(Clone, Debug)]
pub(crate) struct CellMeta {
    pub full_text: SharedString,
    pub style: CellTextStyle,
    /// Horizontal px taken by sibling chrome in the same cell (leading icon, sort arrow, badge, checkbox).
    pub extra_width: f32,
    /// Optional second line inside the same cell (e.g. Animation Pane effect title + subtitle).
    pub secondary_text: Option<(SharedString, CellTextStyle)>,
}

/// One heading or data cell of a `DataTable::virtualized` / `reorder_list`.
///
/// Pass plain text (`TableCell::text(...)` or a `SharedString`/`String`/`&'static str`), styled
/// text (`TableCell::text(...).text_xs().font_weight(FontWeight::MEDIUM).secondary()`), a custom
/// element with full text for overflow tooltips (`TableCell::with_text(element, full_text)`), or
/// any `AnyElement` (`TableCell::element(el)` / `el.into()`).
pub struct TableCell {
    pub(crate) element: Option<AnyElement>,
    pub(crate) meta: Option<CellMeta>,
    pub(crate) id: Option<ElementId>,
    pub(crate) on_click: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
    pub(crate) leading: Option<AnyElement>,
    pub(crate) trailing: Option<AnyElement>,
}

impl TableCell {
    /// A text cell rendered and measured by the shared table; gets a hover tooltip automatically when truncated.
    pub fn text(text: impl Into<SharedString>) -> Self {
        Self {
            element: None,
            meta: Some(CellMeta { full_text: text.into(), style: CellTextStyle::default(), extra_width: 0., secondary_text: None }),
            id: None,
            on_click: None,
            leading: None,
            trailing: None,
        }
    }

    /// A custom element with no automatic overflow tooltip (e.g. an icon, button, checkbox, or element with its own tooltip).
    pub fn element(element: impl IntoElement) -> Self {
        Self { element: Some(element.into_any_element()), meta: None, id: None, on_click: None, leading: None, trailing: None }
    }

    /// An empty placeholder cell.
    pub fn empty() -> Self {
        Self::element(div())
    }

    /// A custom element whose text `full_text` should appear in a hover tooltip if it overflows the cell width.
    pub fn with_text(element: impl IntoElement, full_text: impl Into<SharedString>) -> Self {
        Self {
            element: Some(element.into_any_element()),
            meta: Some(CellMeta { full_text: full_text.into(), style: CellTextStyle::default(), extra_width: 0., secondary_text: None }),
            id: None,
            on_click: None,
            leading: None,
            trailing: None,
        }
    }

    pub fn text_xs(mut self) -> Self {
        if let Some(m) = self.meta.as_mut() {
            m.style.rem_scale = Some(0.75);
            m.style.font_size = None;
        }
        self
    }

    pub fn text_sm(mut self) -> Self {
        if let Some(m) = self.meta.as_mut() {
            m.style.rem_scale = Some(0.875);
            m.style.font_size = None;
        }
        self
    }

    pub fn text_size(mut self, size: Pixels) -> Self {
        if let Some(m) = self.meta.as_mut() {
            m.style.font_size = Some(size);
            m.style.rem_scale = None;
        }
        self
    }

    pub fn font_weight(mut self, weight: FontWeight) -> Self {
        if let Some(m) = self.meta.as_mut() {
            m.style.font_weight = Some(weight);
        }
        self
    }

    pub fn text_color(mut self, color: u32) -> Self {
        if let Some(m) = self.meta.as_mut() {
            m.style.text_color = Some(color);
        }
        self
    }

    pub fn secondary(self) -> Self {
        self.text_color(TEXT_SECONDARY)
    }

    pub fn italic(mut self) -> Self {
        if let Some(m) = self.meta.as_mut() {
            m.style.italic = true;
        }
        self
    }

    pub fn underline(mut self) -> Self {
        if let Some(m) = self.meta.as_mut() {
            m.style.underline = true;
        }
        self
    }

    pub fn line_through(mut self) -> Self {
        if let Some(m) = self.meta.as_mut() {
            m.style.line_through = true;
        }
        self
    }

    pub fn px(mut self, pad: Pixels) -> Self {
        if let Some(m) = self.meta.as_mut() {
            m.style.padding_x = Some(pad);
        }
        self
    }

    pub fn pr(mut self, pad: Pixels) -> Self {
        if let Some(m) = self.meta.as_mut() {
            m.style.padding_right = Some(pad);
        }
        self
    }

    pub fn cursor_pointer(mut self) -> Self {
        if let Some(m) = self.meta.as_mut() {
            m.style.cursor_pointer = true;
        }
        self
    }

    /// Reserves `width` px for sibling chrome inside a `TableCell::with_text` element when measuring overflow.
    pub fn extra_width(mut self, width: f32) -> Self {
        if let Some(m) = self.meta.as_mut() {
            m.extra_width += width;
        }
        self
    }

    /// Places a fixed element before the text (e.g. a file or object icon) and accounts for its width + gap.
    pub fn leading(mut self, element: impl IntoElement, width_with_gap: f32) -> Self {
        self.leading = Some(element.into_any_element());
        if let Some(m) = self.meta.as_mut() {
            m.extra_width += width_with_gap;
        }
        self
    }

    /// Places a fixed element after the text (e.g. a sort arrow or scope badge) and accounts for its width + gap.
    pub fn trailing(mut self, element: impl IntoElement, width_with_gap: f32) -> Self {
        self.trailing = Some(element.into_any_element());
        if let Some(m) = self.meta.as_mut() {
            m.extra_width += width_with_gap;
        }
        self
    }

    /// Records a second line inside a custom two-line cell so overflow of either line triggers a tooltip.
    pub fn secondary_line(mut self, text: impl Into<SharedString>, style: CellTextStyle) -> Self {
        if let Some(m) = self.meta.as_mut() {
            m.secondary_text = Some((text.into(), style));
        }
        self
    }

    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }

    pub(crate) fn into_parts(self) -> (AnyElement, Option<CellMeta>) {
        if let Some(el) = self.element {
            return (el, self.meta);
        }
        let Some(meta) = self.meta else {
            return (div().into_any_element(), None);
        };
        let style = &meta.style;
        let apply_text_style = |mut d: Div| -> Div {
            if let Some(size) = style.font_size {
                d = d.text_size(size);
            } else if let Some(scale) = style.rem_scale {
                if (scale - 0.75).abs() < 0.01 {
                    d = d.text_xs();
                } else if (scale - 0.875).abs() < 0.01 {
                    d = d.text_sm();
                } else {
                    d = d.text_size(px(16. * scale));
                }
            }
            if let Some(weight) = style.font_weight {
                d = d.font_weight(weight);
            }
            if let Some(color) = style.text_color {
                d = d.text_color(rgb(color));
            }
            if style.italic {
                d = d.italic();
            }
            if style.underline {
                d = d.underline();
            }
            if style.line_through {
                d = d.line_through();
            }
            d
        };
        let mut root = if self.leading.is_some() || self.trailing.is_some() {
            let text_box = apply_text_style(div())
                .min_w_0()
                .overflow_hidden()
                .when(self.trailing.is_none(), |d| d.flex_1())
                .when(self.trailing.is_some(), |d| d.flex_shrink_1())
                .child(meta.full_text.clone());
            let mut row = h_flex().w_full().min_w_0().items_center().gap_1();
            if let Some(lead) = self.leading {
                row = row.child(div().flex_none().flex().items_center().child(lead));
            }
            row = row.child(text_box);
            if let Some(trail) = self.trailing {
                row = row.child(div().flex_none().flex().items_center().child(trail));
            }
            row
        } else {
            apply_text_style(div()).w_full().min_w_0().child(meta.full_text.clone())
        };
        if let Some(pad) = style.padding_x {
            root = root.px(pad);
        }
        if let Some(pad) = style.padding_right {
            root = root.pr(pad);
        }
        if style.cursor_pointer || self.on_click.is_some() {
            root = root.cursor_pointer();
        }
        let el = if let Some(click) = self.on_click {
            let id = self.id.unwrap_or_else(|| ElementId::Name(SharedString::from(format!("table-cell-click-{}", meta.full_text))));
            root.id(id).on_click(move |ev, w, cx| click(ev, w, cx)).into_any_element()
        } else if let Some(id) = self.id {
            root.id(id).into_any_element()
        } else {
            root.into_any_element()
        };
        (el, Some(meta))
    }
}

impl From<AnyElement> for TableCell {
    fn from(element: AnyElement) -> Self {
        Self::element(element)
    }
}

impl From<SharedString> for TableCell {
    fn from(text: SharedString) -> Self {
        Self::text(text)
    }
}

impl From<String> for TableCell {
    fn from(text: String) -> Self {
        Self::text(text)
    }
}

impl From<&'static str> for TableCell {
    fn from(text: &'static str) -> Self {
        Self::text(text)
    }
}

/// A row of the table.
#[derive(Default)]
pub struct TableRow {
    /// One element per column, in the order of the columns (unused by a group row).
    pub cells: Vec<AnyElement>,
    /// Optional text metadata per cell (aligned with `cells`, empty when constructed via struct literal).
    pub(crate) cell_meta: Vec<Option<CellMeta>>,
    pub selected: bool,
    pub on_click: Option<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
    /// The row itself neither highlights under the pointer nor takes the click: its cells do (a tree row whose arrow and label are two targets).
    pub parts_hit: bool,
    /// Makes the row a heading row.
    pub group: Option<GroupHeader>,
    /// The row can be dragged (needs `DataTable::row_dnd`).
    pub drag: Option<RowDrag>,
    /// The row takes drops (its id, and whether as a whole or above/below).
    pub drop: Option<(u64, DropKind)>,
    /// Called when the button goes down on the (draggable) row, with the press's window.
    pub on_press: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    /// Which rows this one may change places with (`drag_scope`); 0 for the rows that are free.
    pub scope: u64,
    /// Buttons at the end of the row (the table reserves `DataTable::row_actions` of them).
    pub actions: Vec<RowAction>,
}

impl TableRow {
    pub fn new(cells: Vec<impl Into<TableCell>>) -> Self {
        let (elements, meta): (Vec<AnyElement>, Vec<Option<CellMeta>>) = cells.into_iter().map(|cell| cell.into().into_parts()).unzip();
        Self { cells: elements, cell_meta: meta, ..Self::default() }
    }

    /// A heading row.
    pub fn group(icon: Option<&'static str>, label: impl Into<SharedString>) -> Self {
        Self { group: Some(GroupHeader { icon, label: label.into(), count: None, collapsed: None }), ..Self::default() }
    }

    pub fn count(mut self, count: usize) -> Self {
        if let Some(g) = self.group.as_mut() {
            g.count = Some(count);
        }
        self
    }

    /// The heading folds: `collapsed` is its state now (the screen toggles it in `on_click`).
    pub fn collapsible(mut self, collapsed: bool) -> Self {
        if let Some(g) = self.group.as_mut() {
            g.collapsed = Some(collapsed);
        }
        self
    }

    /// The cells take the pointer (hover and click) themselves, not the row as a whole.
    pub fn parts_hit(mut self) -> Self {
        self.parts_hit = true;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }

    /// Draggable by `id` (the label follows the pointer).
    pub fn draggable(mut self, id: u64, label: impl Into<SharedString>) -> Self {
        self.drag = Some(RowDrag { id, label: label.into() });
        self
    }

    /// The row stays among the rows of the same scope (a number the screen gives; the rows of one text box's paragraphs, say) when
    /// it is dragged in a `live_reorder` table, and a row without a scope does not stop among them: it goes past them.
    /// Something to do when the button goes down on the row (a screen that changes the rows when one is picked up).
    pub fn on_press(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(f));
        self
    }

    pub fn drag_scope(mut self, scope: u64) -> Self {
        self.scope = scope;
        self
    }

    /// Takes a dropped row above or below itself.
    pub fn drop_between(mut self, id: u64) -> Self {
        self.drop = Some((id, DropKind::Between));
        self
    }

    /// Takes a dropped row as a whole (a group row, or the placeholder of an empty group).
    pub fn drop_into(mut self, id: u64) -> Self {
        self.drop = Some((id, DropKind::Into));
        self
    }

    pub fn action(mut self, id: &'static str, icon: &'static str, tooltip: impl Into<SharedString>, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.actions.push(RowAction { wide_only: false, id, icon, tooltip: tooltip.into(), on_click: Rc::new(f) });
        self
    }

    /// A button that shows only when the table is wide enough (the room is not kept when it is narrow). Add it after the
    /// buttons that always show, and count it in `DataTable::wide_actions`.
    pub fn action_when_wide(mut self, id: &'static str, icon: &'static str, tooltip: impl Into<SharedString>, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.actions.push(RowAction { wide_only: true, id, icon, tooltip: tooltip.into(), on_click: Rc::new(f) });
        self
    }
}

pub(crate) type RowBuilder = Rc<dyn Fn(Range<usize>, &mut Window, &mut App) -> Vec<TableRow>>;

/// How a fixed column's width is measured from the language's text when the table is drawn (`DataTable::fit_button_column`, `DataTable::fit_text_column`).
pub(crate) struct ColumnFit {
    pub id: &'static str,
    pub labels: Vec<SharedString>,
    /// Text size as a multiple of `window.rem_size()` (`1.0` for buttons / `text_base`, `0.875` for `text_sm`, `0.75` for `text_xs`).
    pub text_scale: f32,
    /// Horizontal room around the text (padding and border).
    pub room: f32,
    /// Lower bound of the column width (e.g. a check box's hit target).
    pub min_width: f32,
    /// When the table is narrow, whether multi-word (or CJK) text may wrap down to its widest unbreakable token instead of squeezing the flex column.
    pub wrap_words: bool,
}

pub(crate) struct Virtual {
    pub columns: Vec<TableColumn>,
    pub header: Vec<TableCell>,
    pub state: TableState,
    pub count: usize,
    pub build: RowBuilder,
    pub empty: Option<AnyElement>,
    /// The drag and drop the table takes part in, and what it does with a drop on one of its rows.
    pub dnd: Option<(RowDnd, DropHandler)>,
    /// The most buttons a row has at its end (their room is kept in the heading row too, so the columns line up).
    pub row_actions: usize,
    /// How many of `row_actions` (the last ones) are `action_when_wide`.
    pub wide_actions: usize,
    /// A draggable row ends in the three-line grip (`drag_handle`) that says it can be dragged; the room is kept in every row and the heading row.
    pub drag_handle: bool,
    /// The dragged row's table reorders live (`DataTable::live_reorder`).
    pub live_reorder: bool,
    /// A table in a pane that is not filled by it (a list among other controls): as high as its rows, up to this many (`DataTable::fit_rows`).
    pub fit_rows: Option<usize>,
    /// Variable-height rows and heading (`DataTable::auto_height`): all rows are laid out in flow so wrapped text grows the row instead of clipping.
    pub auto_height: bool,
    /// No heading row (`DataTable::headerless`).
    pub headerless: bool,
    /// Columns whose widths are measured from the language's text (`DataTable::fit_button_column`, `DataTable::fit_text_column`).
    pub fit: Vec<ColumnFit>,
    /// The widths of the columns of `fit` in rows `f32` px wide (0: not measured yet).
    pub fitted: Option<Rc<dyn Fn(f32) -> BTreeMap<&'static str, f32>>>,
    /// What the table was measured to be in its place (`DataTable::render` gives it).
    pub measured: Rc<Measured>,
}

/// The widths of a table's columns, from the width of its rows (0: not measured yet): the same for the frame that is drawn and for telling whether a new width changes it.
struct ColumnWidths {
    columns: Vec<TableColumn>,
    state: TableState,
    fitted: Option<Rc<dyn Fn(f32) -> BTreeMap<&'static str, f32>>>,
    /// What each heading needs to show whole; none when the columns do not grow to their headings.
    needs: Option<Vec<f32>>,
    /// The grip, the padding of a row and all the buttons at its end.
    beside: f32,
}

impl ColumnWidths {
    fn at(&self, body: f32) -> Vec<f32> {
        let fitted = self.fitted.as_ref().map(|f| f(body)).unwrap_or_default();
        let mut widths: Vec<f32> = self.columns.iter().map(|c| fitted.get(c.id).copied().unwrap_or_else(|| self.state.width(c))).collect();
        let Some(needs) = self.needs.as_ref().filter(|_| body > 0.) else { return widths };
        let state = self.state.columns.borrow();
        let flex_need: f32 = self.columns.iter().zip(needs).filter(|(c, _)| matches!(c.width, ColumnWidth::Flex)).map(|(_, n)| n.max(WIDE_FLEX_MIN)).sum();
        let mut spare = body - widths.iter().sum::<f32>() - self.beside - flex_need;
        for ((column, width), need) in self.columns.iter().zip(widths.iter_mut()).zip(needs) {
            if spare <= 0. {
                break;
            }
            let most = match column.width {
                ColumnWidth::Fixed(_) => width.max(*need),
                ColumnWidth::Resizable { max, .. } if !state.widths.contains_key(column.id) => max,
                _ => continue,
            };
            let grow = (need.min(most) - *width).max(0.).min(spare);
            *width += grow;
            spare -= grow;
        }
        widths
    }
}

fn eid(id: &str, part: &str) -> ElementId {
    SharedString::from(format!("{id}-{part}")).into()
}

fn cell_box(column: &TableColumn, width: f32, auto_height: bool) -> Div {
    let d = if auto_height { div().flex().items_center() } else { div().h_full().flex().items_center().overflow_hidden() };
    match column.width {
        ColumnWidth::Flex => d.flex_1().min_w_0(),
        _ => d.w(px(width)).flex_none(),
    }
}

fn resolved_text_style(cell_style: &CellTextStyle, window: &Window) -> TextStyle {
    let mut style = window.text_style();
    if let Some(size) = cell_style.font_size {
        style.font_size = size.into();
    } else if let Some(scale) = cell_style.rem_scale {
        style.font_size = rems(scale).into();
    }
    if let Some(weight) = cell_style.font_weight {
        style.font_weight = weight;
    }
    if cell_style.italic {
        style.font_style = FontStyle::Italic;
    }
    style
}

/// Whether `text` shaped in `cell_style` overflows `max_width`, matching GPUI's `TextLayout::layout` truncation check.
fn text_exceeds(text: &SharedString, cell_style: &CellTextStyle, max_width: f32, window: &Window) -> bool {
    if text.is_empty() || max_width <= 0. {
        return false;
    }
    let style = resolved_text_style(cell_style, window);
    let font_size = style.font_size.to_pixels(window.rem_size());
    let line_height = window.pixel_snap(style.line_height.to_pixels(font_size.into(), window.rem_size()));
    let runs = [style.to_run(text.len())];
    window
        .text_system()
        .shape_text(text.clone(), font_size, &runs, None, None)
        .ok()
        .is_some_and(|lines| lines.iter().any(|line| f32::from(line.size(line_height).width) > max_width))
}

/// The padding of a cell's text, left and right, in px.
fn side_padding(meta: &CellMeta) -> f32 {
    meta.style.padding_x.map_or(0., f32::from) * 2. + meta.style.padding_right.map_or(0., f32::from)
}

/// The width a heading needs to show whole: its text as shaped, its padding and the chrome beside it, rounded up to the pixel (#456).
fn heading_width(meta: &CellMeta, window: &Window) -> f32 {
    if meta.full_text.is_empty() {
        return 0.;
    }
    let style = resolved_text_style(&meta.style, window);
    let font_size = style.font_size.to_pixels(window.rem_size());
    let runs = [style.to_run(meta.full_text.len())];
    let text = window.text_system().shape_text(meta.full_text.clone(), font_size, &runs, None, None).ok().map_or(0., |lines| lines.iter().map(|l| f32::from(l.width())).fold(0., f32::max));
    (text + side_padding(meta) + meta.extra_width).ceil() + 1.
}

/// Whether the text of `meta` is cut in a slot `width` px wide (less its padding and the chrome beside the text): either line, for a cell of two.
fn cell_is_cut(meta: &CellMeta, width: f32, window: &Window) -> bool {
    let pad_h = side_padding(meta);
    let avail = width - meta.extra_width - pad_h;
    if avail <= 0. {
        return false;
    }
    text_exceeds(&meta.full_text, &meta.style, avail, window) || meta.secondary_text.as_ref().is_some_and(|(text, style)| text_exceeds(text, style, avail, window))
}

/// The whole text of a cut cell, for its tooltip (a cell of two lines: both, one under the other).
fn cell_tooltip_text(meta: &CellMeta) -> SharedString {
    match meta.secondary_text.as_ref() {
        Some((second, _)) if !second.is_empty() && !meta.full_text.is_empty() => SharedString::from(format!("{}\n{}", meta.full_text, second)),
        Some((second, _)) if meta.full_text.is_empty() => second.clone(),
        _ => meta.full_text.clone(),
    }
}

/// A heading's or a cell's slot with the tooltip of its whole text when the last paint cut it (#456). Whether it is cut is measured where it is painted, in the
/// slot's own width and the inherited font, and a change lays the table out again: the width of a flex column or of a dragged one is known only then.
fn with_cut_tooltip(slot: Stateful<Div>, key: SharedString, meta: Option<CellMeta>, measured: &Rc<Measured>, editor: &WeakEntity<BaseEditor>) -> Stateful<Div> {
    let Some(meta) = meta else { return slot };
    let mut slot = slot.relative();
    if measured.cut.borrow().contains(&key) {
        let tip = cell_tooltip_text(&meta);
        slot = slot.tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx));
    }
    let (measured, editor) = (measured.clone(), editor.clone());
    slot.child(
        canvas(
            move |bounds, window, cx| {
                if measured.set_cut(key, cell_is_cut(&meta, f32::from(bounds.size.width), window)) {
                    cx.defer(move |cx| {
                        let _ = editor.update(cx, |_, cx| cx.notify());
                    });
                }
            },
            |_, _, _, _| (),
        )
        .absolute()
        .size_full(),
    )
}

pub(crate) fn render(id: &'static str, height: f32, v: Virtual, editor: WeakEntity<BaseEditor>, header_bg: u32, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let Virtual { columns, header, state, count, build, empty, dnd, row_actions: all_actions, wide_actions, drag_handle, live_reorder, fit_rows, auto_height, headerless, fit: _, fitted, measured } = v;
    // K0166 (D3): in touch mode, any table participating in row_dnd gets the right-edge grip so
    // cross-table sources (Pivot fields, QAT commands) can be lifted immediately by finger too.
    let drag_handle = drag_handle || (dnd.is_some() && ibis_office_base::touch_mode::now());
    // K0166 (R9): the grip's hit area meets `touch_mode::control_size` in both width and height
    // (+1 px for the row's 1 px bottom border so inner `h_full()` stays >= `min_target()`).
    let height = if drag_handle && ibis_office_base::touch_mode::now() {
        ibis_office_base::touch_mode::control_size(height).max(ibis_office_base::touch_mode::min_target() + 1.)
    } else {
        height
    };
    let grip_width = if drag_handle { ibis_office_base::touch_mode::control_size(GRIP_WIDTH) } else { 0. };
    // A heading wider than its column takes room the table has to spare (#456): the column grows to the heading, from its text as it is shaped (no
    // width per language), while the flex columns keep room for their own headings. A column the user dragged keeps its width.
    // Only with a flex column to take the room from: the table keeps its width, so the width measured below does not move with it.
    let grows_to_headings = !auto_height && !headerless && columns.iter().any(|c| matches!(c.width, ColumnWidth::Flex));
    let needs = grows_to_headings.then(|| {
        // A resizable column gives its handle the last `RESIZE_HANDLE` px of its width.
        let handle = |c: &TableColumn| if matches!(c.width, ColumnWidth::Resizable { .. }) { RESIZE_HANDLE } else { 0. };
        columns.iter().zip(header.iter()).map(|(c, cell)| cell.meta.as_ref().map_or(0., |m| heading_width(m, window) + handle(c))).collect()
    });
    let column_widths = ColumnWidths { columns: columns.clone(), state: state.clone(), fitted, needs, beside: grip_width + 2. * 4. + all_actions as f32 * action_size() };
    let widths = column_widths.at(measured.body_width());
    if let (Some((d, _)), true) = (dnd.as_ref(), live_reorder) {
        d.set_live(id, count, height);
    }
    // The buttons that show only in a wide table: wide when the flex column keeps `WIDE_FLEX_MIN` with everything in place.
    // (`beside` has the `px_1` of a row, both sides.)
    let is_wide = move |body: f32, widths: &[f32], beside: f32| wide_actions > 0 && body - widths.iter().sum::<f32>() - beside >= WIDE_FLEX_MIN;
    let wide = is_wide(measured.body_width(), &widths, column_widths.beside);
    let row_actions = if wide { all_actions } else { all_actions - wide_actions.min(all_actions) };
    let actions_width = row_actions as f32 * action_size();

    // The heading row: fixed (or min_h in auto_height so wrapped headings never clip). Each resizable column ends in a handle.
    let head_height = if headerless { 0. } else { height };
    let mut head = h_flex().id(eid(id, "head")).relative().w_full().flex_none().px_1().items_center().bg(rgb(header_bg)).when(!headerless, |d| d.border_b_1().border_color(rgb(BORDER)));
    head = if auto_height && !headerless {
        head.min_h(px(head_height)).py(px(4.))
    } else {
        head.h(px(head_height)).overflow_hidden()
    };
    for ((column, width), cell) in columns.iter().zip(widths.iter()).zip(header) {
        let (cell_el, meta) = cell.into_parts();
        let mut b = cell_box(column, *width, auto_height);
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        {
            let key = format!("{id}-head-{}", column.id);
            b = b.relative().child(canvas(|_, _, _| (), move |bounds, _, _, _| crate::scenario::button_probe::record_bounds(&key, bounds)).absolute().inset_0());
        }
        let content = div().flex_1().min_w_0().when(!auto_height, |d| d.truncate()).child(cell_el);
        let slot = div()
            .id(SharedString::from(format!("{id}-head-slot-{}", column.id)))
            .flex_1()
            .min_w_0()
            .when(!auto_height, |d| d.h_full().flex().items_center().overflow_hidden())
            .child(content);
        // A table whose rows grow (`auto_height`) wraps its text: nothing is cut (R6).
        let slot = if auto_height { slot } else { with_cut_tooltip(slot, SharedString::from(format!("{id}-head-{}", column.id)), meta, &measured, &editor) };
        b = b.child(slot);
        if let ColumnWidth::Resizable { min, max, .. } = column.width {
            let (cid, w0) = (column.id, *width);
            let st = state.clone();
            b = b.child(
                div()
                    .id(eid(id, cid))
                    .w(px(RESIZE_HANDLE))
                    .h_full()
                    .flex_none()
                    .cursor_col_resize()
                    .child(div().mx_auto().w(px(1.)).h_full().bg(rgb(BORDER)))
                    .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, _, cx| {
                        st.columns.borrow_mut().drag = Some(Drag { id: cid, x0: f32::from(ev.position.x), w0, min, max });
                        cx.stop_propagation();
                    }),
            );
        }
        head = head.child(b);
    }
    if row_actions > 0 {
        head = head.child(div().w(px(actions_width)).h_full().flex_none());
    }
    if drag_handle {
        head = head.child(div().w(px(grip_width)).h_full().flex_none());
    }
    // The drag follows the pointer anywhere in the window.
    let (moving_state, up_state) = (state.clone(), state.clone());
    let (moving_editor, up_editor) = (editor.clone(), editor.clone());
    head = head.child(
        canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                let (st, ed) = (moving_state.clone(), moving_editor.clone());
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let moved = {
                        let mut c = st.columns.borrow_mut();
                        let Some(d) = c.drag.as_ref() else { return };
                        let w = (d.w0 + f32::from(ev.position.x) - d.x0).clamp(d.min, d.max);
                        let id = d.id;
                        c.widths.insert(id, w);
                        true
                    };
                    if moved {
                        let _ = ed.update(cx, |_, cx| cx.notify());
                    }
                });
                let (st, ed) = (up_state.clone(), up_editor.clone());
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && st.columns.borrow_mut().drag.take().is_some() {
                        let _ = ed.update(cx, |_, cx| cx.notify());
                    }
                });
            },
        )
        .absolute()
        .size_0(),
    );

    // The drag of a row follows the pointer anywhere in the window, and ends where the button goes up.
    if let Some((dnd, handler)) = dnd.clone() {
        dnd.handle(id, handler);
        dnd.register_scroll(id, state.scroll.0.borrow().base_handle.clone());
        let (moving, up, touching) = (dnd.clone(), dnd.clone(), dnd.clone());
        let (moving_editor, up_editor, touching_editor) = (editor.clone(), editor.clone(), editor.clone());
        head = head.child(
            canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let (dnd, ed) = (moving.clone(), moving_editor.clone());
                    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, w, cx| {
                        if phase != DispatchPhase::Capture || !dnd.pressed() {
                            return;
                        }
                        if dnd.moved(ev.position) {
                            ensure_edge_autoscroll(&dnd, &ed, w, cx);
                            let _ = ed.update(cx, |_, cx| cx.notify());
                            cx.stop_propagation();
                        }
                    });
                    let (dnd, ed) = (up.clone(), up_editor.clone());
                    window.on_mouse_event(move |ev: &MouseUpEvent, phase, w, cx| {
                        if phase != DispatchPhase::Capture || ev.button != MouseButton::Left || !dnd.pressed() {
                            return;
                        }
                        if finish_row_drag(&dnd, &ed, w, cx) {
                            cx.stop_propagation();
                        }
                    });
                    // A finger that took a row's grip (below) drives the same drag: it follows the finger, is dropped where the finger is lifted, and goes back where it was when the touch is taken back
                    // (a second finger, the palm: `TouchPhase::Cancelled`, as Escape does).
                    let (dnd, ed) = (touching.clone(), touching_editor.clone());
                    window.on_mouse_event(move |ev: &TouchDragEvent, phase, w, cx| {
                        if !phase.bubble() || ev.phase == TouchPhase::Started || !dnd.pressed() {
                            return;
                        }
                        match ev.phase {
                            TouchPhase::Moved => {
                                if dnd.moved(ev.position) {
                                    ensure_edge_autoscroll(&dnd, &ed, w, cx);
                                    let _ = ed.update(cx, |_, cx| cx.notify());
                                }
                            }
                            TouchPhase::Ended => {
                                finish_row_drag(&dnd, &ed, w, cx);
                            }
                            _ => {
                                dnd.cancel();
                                let _ = ed.update(cx, |_, cx| cx.notify());
                            }
                        }
                        cx.stop_propagation();
                    });
                },
            )
            .absolute()
            .size_0(),
        );
    }

    // The value rows: only the ones in view are made (or all rows in flow when `auto_height`, so wrapped text grows the row instead of clipping).
    let body = if let Some(empty) = empty.filter(|_| count == 0) {
        div().id(eid(id, "empty")).flex_1().min_h_0().w_full().child(empty)
    } else {
        let (built, total) = (state.built.clone(), state.largest_batch.clone());
        let row_columns = columns.clone();
        let row_widths = widths.clone();
        let row_dnd = dnd.as_ref().map(|(d, _)| d.clone());
        let (row_measured, row_editor) = (measured.clone(), editor.clone());
        let render_row = Rc::new(move |i: usize, row: TableRow| -> AnyElement {
            // A live reorder shows the move itself, no insertion line.
            // (A row of another table dragged over it, the commands onto the order: the insertion line, as ever.)
            let hover = row_dnd.as_ref().filter(|d| !live_reorder || d.dragging().is_some_and(|(t, _)| t != id)).and_then(|d| d.hover()).filter(|(t, at, _)| *t == id && *at == i).map(|(_, _, place)| place);
            let slide = row_dnd.as_ref().filter(|_| live_reorder).and_then(|d| d.live_shift(id, i));
            let held = row_dnd.as_ref().zip(row.drag.as_ref()).is_some_and(|(d, drag)| d.carried() == Some((id, drag.id)));
            // The rows may have changed since the press (a screen that folds rows when one is picked up): the held row's place is where it is now.
            if let (true, Some(d)) = (held, row_dnd.as_ref()) {
                d.rebase(id, i);
            }
            let dragged = row_dnd.as_ref().zip(row.drag.as_ref()).is_some_and(|(d, drag)| d.dragging() == Some((id, drag.id)));
            let grouped = row.group.is_some();
            let row_scope = row.scope;
            let mut line = h_flex()
                .id((id, i))
                .relative()
                .w_full()
                .when(auto_height, |d| d.min_h(px(height)))
                .when(!auto_height, |d| d.h(px(height)))
                .flex_none()
                .px_1()
                .items_center()
                .cursor_pointer()
                .border_b_1()
                .border_color(rgb(BORDER))
                .bg(rgb(if hover == Some(super::row_dnd::DropPlace::Into) {
                    DROP_TINT
                } else if row.selected {
                    SELECTED_ROW_BG
                } else if grouped {
                    GROUP_ROW_BG
                } else {
                    0xffffff
                }))
                .when(dragged && !live_reorder, |d| d.opacity(0.45));
            if !row.selected && !row.parts_hit && hover != Some(super::row_dnd::DropPlace::Into) {
                line = line.hover(|s| s.bg(rgb(0xf1f3f4)));
            }
            if let Some(g) = row.group {
                line = line.child(group_cell(g));
            } else {
                let mut cell_metas = row.cell_meta.into_iter();
                for ((column, width), cell) in row_columns.iter().zip(row_widths.iter()).zip(row.cells) {
                    let meta = cell_metas.next().flatten();
                    let boxed = cell_box(column, *width, auto_height);
                    // Scenario tests measure the cell where it was painted (what a cell's content must stay inside).
                    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                    let boxed = {
                        let key = format!("{id}-cell-{}-{i}", column.id);
                        boxed.relative().child(canvas(|_, _, _| (), move |b, _, _, _| crate::scenario::button_probe::record_bounds(&key, b)).absolute().inset_0())
                    };
                    let content = div()
                        .when(!auto_height, |d| d.flex_1().min_w_0().truncate())
                        .when(auto_height, |d| d.w_full().min_w_0())
                        .child(cell);
                    let slot = div()
                        .id(SharedString::from(format!("{id}-cell-slot-{}-{i}", column.id)))
                        .w_full()
                        .min_w_0()
                        .when(!auto_height, |d| d.h_full().flex().items_center().overflow_hidden())
                        .child(content);
                    let slot = if auto_height { slot } else { with_cut_tooltip(slot, SharedString::from(format!("{id}-cell-{}-{i}", column.id)), meta, &row_measured, &row_editor) };
                    line = line.child(boxed.child(slot));
                }
            }
            if row.actions.iter().any(|a| wide || !a.wide_only) {
                let mut actions = h_flex().h_full().flex_none().justify_end().items_center().w(px(actions_width)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
                for a in row.actions.into_iter().filter(|a| wide || !a.wide_only) {
                    let click = a.on_click;
                    let tip = a.tooltip;
                    actions = actions.child(
                        div()
                            .id((a.id, i))
                            .size(px(action_size()))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .cursor_pointer()
                            .hover(|s| s.bg(crate::palette::shade(0.27, 0.08)))
                            .relative()
                            .child(icon(a.icon, 18., rgb(0x1f1f1f).into()))
                            .children({
                                // Scenario tests click the row's buttons where they were painted.
                                #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                                {
                                    let key = format!("{id}-{}-{i}", a.id);
                                    Some(canvas(|_, _, _| (), move |b, _, _, _| crate::scenario::button_probe::record_bounds(&key, b)).absolute().inset_0())
                                }
                                #[cfg(not(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm"))))]
                                {
                                    None::<Div>
                                }
                            })
                            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx))
                            .on_click(move |ev, w, cx| {
                                click(ev, w, cx);
                                cx.stop_propagation();
                            }),
                    );
                }
                line = line.child(actions);
            } else if row_actions > 0 && !grouped {
                line = line.child(div().w(px(actions_width)).h_full().flex_none());
            }
            if drag_handle && !grouped {
                let mut grip = div().w(px(grip_width)).h_full().flex_none().flex().items_center().justify_center().children(row.drag.is_some().then(|| icon("drag_handle", 18., rgb(TEXT_SECONDARY).into())));
                // A finger that comes down on the grip lifts the row at once (K0166): the touch is taken before it can be a scroll, a tap or a long press, and the row follows the finger as it
                // follows the mouse after its press. A finger anywhere else on the row is the table's scroll.
                if let (Some(d), Some(drag)) = (row_dnd.clone(), row.drag.as_ref()) {
                    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                    {
                        let key = format!("{id}-grip-{i}");
                        grip = grip.child(canvas(|_, _, _| (), move |b, _, _, _| crate::scenario::button_probe::record_bounds(&key, b)).absolute().inset_0());
                    }
                    let (label, did, scope, on_press) = (drag.label.clone(), drag.id, row.scope, row.on_press.clone());
                    grip = grip.child(
                        canvas(
                            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                            move |_, hitbox, window, _| {
                                let (d, label, on_press) = (d.clone(), label.clone(), on_press.clone());
                                window.on_mouse_event(move |ev: &TouchDragEvent, phase, window, cx| {
                                    if !phase.bubble() || ev.phase != TouchPhase::Started || window.default_prevented() || !hitbox.is_hovered_at(ev.start_position, window) {
                                        return;
                                    }
                                    // (The hitbox and not the place alone: a menu or a dialog may lie over the grip, K0325.)
                                    window.prevent_default();
                                    d.grab(id, did, i, scope, label.clone(), ev.start_position);
                                    if let Some(f) = on_press.as_ref() {
                                        f(window, cx);
                                    }
                                    window.refresh();
                                });
                            },
                        )
                        .absolute()
                        .inset_0(),
                    );
                }
                line = line.child(grip.relative());
            }
            if let (Some(d), Some(drag)) = (row_dnd.clone(), row.drag) {
                let label = drag.label;
                let did = drag.id;
                let scope = row.scope;
                let on_press = row.on_press.clone();
                line = line.on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, window, cx| {
                    d.press(id, did, i, scope, label.clone(), ev.position);
                    if let Some(f) = on_press.as_ref() {
                        f(window, cx);
                    }
                    // A live table lifts the row at once.
                    window.refresh();
                });
            }
            // A live reorder registers the row where the list puts it (the slot), not where the move has taken it: the
            // row that slides is inside the slot.
            let mut slot_register = None;
            if let (Some(d), Some((drop_id, kind))) = (row_dnd.clone(), row.drop) {
                if live_reorder {
                    slot_register = Some((d, drop_id, kind));
                } else {
                    line = line.child(
                        canvas(|_, _, _| (), move |bounds, _, _, _| d.register(id, i, drop_id, kind, row_scope, bounds)).absolute().inset_0(),
                    );
                }
            }
            match hover {
                Some(super::row_dnd::DropPlace::Before) => {
                    line = line.child(div().absolute().left_0().right_0().top(px(-1.)).h(px(2.)).bg(rgb(PRIMARY_BUTTON_BG)));
                }
                Some(super::row_dnd::DropPlace::After) => {
                    line = line.child(div().absolute().left_0().right_0().bottom(px(-1.)).h(px(2.)).bg(rgb(PRIMARY_BUTTON_BG)));
                }
                _ => {}
            }
            if let Some(click) = row.on_click.filter(|_| !row.parts_hit) {
                line = line.on_click(move |ev, w, cx| click(ev, w, cx));
            }
            if !live_reorder {
                return line.into_any_element();
            }
            let mut slot = div().relative().w_full().h(px(height)).flex_none();
            if let Some((d, drop_id, kind)) = slot_register {
                slot = slot.child(canvas(|_, _, _| (), move |bounds, _, _, _| d.register(id, i, drop_id, kind, row_scope, bounds)).absolute().inset_0());
            }
            // The dragged row is carried by the pointer, in front of the rows (deferred), with the lifted row's shadow
            // (what `reorderable` tables draw); the others slide aside.
            let lift = if held { row_dnd.as_ref().and_then(|d| d.lift_offset(id, i)) } else { None };
            let moving = match slide {
                _ if lift.is_some() => deferred(line.top(px(lift.unwrap_or(0.))).shadow(super::data_table::lifted_row_shadow())).with_priority(1).into_any_element(),
                Some((from, to, moves)) if from != to => line
                    .with_animation(
                        SharedString::from(format!("{id}-slide-{i}-{moves}")),
                        Animation::new(std::time::Duration::from_millis(super::data_table::REORDER_MOVE_MS)).with_easing(super::data_table::reorder_ease),
                        move |row, t| row.top(px((from as f32 + (to - from) as f32 * t) * height)),
                    )
                    .into_any_element(),
                Some((_, to, _)) => line.top(px(to as f32 * height)).into_any_element(),
                None => line.into_any_element(),
            };
            slot.child(moving).into_any_element()
        });
        let (drawn, ed) = (widths.clone(), editor.clone());
        let measure = canvas(|_, _, _| (), move |b, _, _, cx| {
            let w = f32::from(b.size.width);
            if !measured.set_body_width(w) {
                return;
            }
            // The columns or the buttons that show only in a wide table are others in this width: lay out again.
            let now = column_widths.at(w);
            let moved = now.iter().zip(&drawn).any(|(a, b)| (a - b).abs() > 0.01);
            if moved || is_wide(w, &now, column_widths.beside) != wide {
                cx.defer(move |cx| { let _ = ed.update(cx, |_, cx| cx.notify()); });
            }
        }).absolute().size_full();
        if auto_height {
            *built.borrow_mut() = 0..count;
            if let Some(d) = dnd.as_ref().map(|(d, _)| d) {
                d.forget(id);
            }
            let rows = build(0..count, window, cx);
            total.set(total.get().max(rows.len()));
            let children: Vec<AnyElement> = rows.into_iter().enumerate().map(|(i, row)| render_row(i, row)).collect();
            div().id(eid(id, "body")).relative().w_full().child(measure).child(v_flex().w_full().children(children))
        } else {
            let list_dnd = dnd.as_ref().map(|(d, _)| d.clone());
            let list = uniform_list(eid(id, "rows"), count, move |range, window, cx| {
                *built.borrow_mut() = range.clone();
                if let Some(d) = list_dnd.as_ref() {
                    d.forget(id);
                }
                let rows = build(range.clone(), window, cx);
                total.set(total.get().max(rows.len()));
                rows.into_iter().enumerate().map(|(n, row)| render_row(range.start + n, row)).collect()
            })
            .track_scroll(&state.scroll)
            .size_full();
            let scroll_state = state.clone();
            div()
                .id(eid(id, "body"))
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .on_scroll_wheel(move |_, _, cx| {
                    // When the table itself can scroll, stop the scroll event from bubbling to an outer
                    // SidebarPanel's ScrollBounce, which would otherwise see the outer panel's offset
                    // unchanged, treat it as overscroll, and swallow the rest of the touch gesture (K0166 T4).
                    if scroll_state.max_scroll() > 0.5 {
                        cx.stop_propagation();
                    }
                })
                .child(list)
                .child(measure)
                .child(always_visible_scrollbar_overlay(eid(id, "scrollbar"), state.scroll.0.borrow().base_handle.clone(), None))
        }
    };

    // A live reorder carries the row itself while its slot is in view; once auto-scroll carries the
    // pointer past the dragged row's own range, show the floating ghost label so it stays visible.
    let carried_out_of_view = live_reorder
        && dnd
            .as_ref()
            .and_then(|(d, _)| d.dragged_index(id))
            .is_some_and(|idx| !state.last_built().contains(&idx));
    let ghost = dnd.as_ref().filter(|_| !live_reorder || carried_out_of_view).and_then(|(d, _)| d.ghost(id)).map(|(label, at)| super::row_dnd::ghost_element(label, at));
    // A list among other controls is as high as its rows (the heading row, the rows up to `fit_rows`, the frame's two lines).
    let surface = table_surface().id(id);
    let surface = if auto_height {
        surface.flex_none()
    } else {
        match fit_rows {
            Some(most) => surface.h(px(head_height + height * count.clamp(1, most.max(1)) as f32 + 2.)).flex_none(),
            None => surface.h_full().min_h_0(),
        }
    };
    // Scenario tests measure the table where it was painted (the edge the cells must stay inside).
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let surface = {
        let key = format!("{id}-surface");
        surface.relative().child(canvas(|_, _, _| (), move |b, _, _, _| crate::scenario::button_probe::record_bounds(&key, b)).absolute().inset_0())
    };
    surface.child(head).child(body).children(ghost)
}

/// The tint of a row that takes the drop being dragged over it.
const DROP_TINT: u32 = 0xe6f0fb;

/// A group row's one cell: the fold arrow (when it folds), the icon, the label in bold, the count.
fn group_cell(g: GroupHeader) -> AnyElement {
    let mut cell = h_flex().w_full().h_full().min_w_0().gap(px(6.)).items_center().px_1();
    if let Some(collapsed) = g.collapsed {
        cell = cell.child(icon(if collapsed { "chevron_right" } else { "expand_more" }, 18., rgb(TEXT_SECONDARY).into()));
    }
    if let Some(name) = g.icon {
        cell = cell.child(icon(name, 16., rgb(TEXT_SECONDARY).into()));
    }
    cell = cell.child(div().min_w_0().truncate().text_size(px(12.)).font_weight(FontWeight::BOLD).text_color(rgb(TEXT)).child(g.label));
    if let Some(n) = g.count {
        cell = cell.child(div().flex_none().text_size(px(12.)).text_color(rgb(TEXT_SECONDARY)).child(SharedString::from(n.to_string())));
    }
    cell.into_any_element()
}

/// While a row is dragged near the top or bottom edge of a scrollable table, scrolls the table on
/// at 16 ms intervals and keeps `RowDnd` hover synchronized with the newly visible rows (K0166 D2).
fn ensure_edge_autoscroll(dnd: &RowDnd, editor: &WeakEntity<BaseEditor>, window: &mut Window, cx: &mut App) {
    if dnd.edge_scroll_step().is_none() {
        return;
    }
    let Some(guard) = dnd.try_start_autoscroll() else {
        return;
    };
    let (dnd, ed) = (dnd.clone(), editor.clone());
    window
        .spawn(cx, async move |cx| {
            let _guard = guard;
            let mut needs_post_paint_refresh = false;
            loop {
                cx.background_executor().timer(crate::touch_scroll::EDGE_TICK).await;
                let keep_going = cx
                    .update(|window, app| {
                        if dnd.dragging().is_none() {
                            return false;
                        }
                        if needs_post_paint_refresh {
                            needs_post_paint_refresh = false;
                            if dnd.refresh_hover() && ed.update(app, |_, cx| cx.notify()).is_err() {
                                return false;
                            }
                        }
                        let Some((table, scroll, step)) = dnd.edge_scroll_step() else {
                            return false;
                        };
                        let offset = scroll.offset();
                        let max_y = f32::from(scroll.max_offset().y);
                        let old_y = f32::from(offset.y);
                        let new_y = (old_y + step).clamp(-max_y, 0.);
                        let delta_y = new_y - old_y;
                        if delta_y.abs() <= 0.01 {
                            return false;
                        }
                        scroll.set_offset(point(offset.x, px(new_y)));
                        dnd.scrolled_by(table, delta_y);
                        needs_post_paint_refresh = true;
                        if ed.update(app, |_, cx| cx.notify()).is_err() {
                            return false;
                        }
                        window.refresh();
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
}

/// The end of a row's drag, by the mouse's release or by a finger's lift: the drop is made (the handler's `RowDropEvent`), and the screen drawn again. Whether a row was being dragged.
fn finish_row_drag(dnd: &RowDnd, editor: &WeakEntity<BaseEditor>, window: &mut Window, cx: &mut App) -> bool {
    let was_drag = dnd.dragging().is_some();
    let drop = dnd.released();
    let _ = editor.update(cx, |e, cx| {
        if let Some((handler, event)) = drop {
            handler(e, event, window, cx);
        }
        cx.notify();
    });
    was_drag
}

#[cfg(test)]
mod measured_tests {
    use super::{MOST_TURNS, Measured};

    /// #456 T12: a width that comes back (a window's edge dragged there and back) is looked at again; one that goes there and back without end is not.
    #[test]
    fn issue456_t12_a_width_that_comes_back_is_looked_at_a_few_times() {
        let m = Measured::default();
        assert!(m.set_body_width(300.) && m.set_body_width(500.) && m.set_body_width(300.), "there and back");
        assert!(!m.set_body_width(300.2), "the same width");
        let asked = (0..100).filter(|n| m.set_body_width(if n % 2 == 0 { 500. } else { 300. })).count();
        assert!(asked <= MOST_TURNS as usize + 2, "{asked} of 100");
        assert!(!m.set_body_width(m.body_width()) && m.set_body_width(420.), "after a calm frame a change counts again");
    }

    /// #456 T12: the same of a text that is cut in one place and whole in the other.
    #[test]
    fn issue456_t12_a_text_between_cut_and_whole_asks_a_few_times() {
        let m = Measured::default();
        assert!(m.set_cut("a".into(), true) && !m.set_cut("a".into(), true));
        assert_eq!((0..100).filter(|n| m.set_cut("a".into(), n % 2 == 1)).count(), MOST_TURNS as usize);
        assert!(m.set_cut("b".into(), true), "another text is its own");
    }
}
