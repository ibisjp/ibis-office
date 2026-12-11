// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 線種と網かけ (K0151, design `tasks/doc/test-design/K0151-table-borders-sidebar.md`): the sidebar of a table's (and a paragraph's)
//! borders and shading, as Word's 線種とページ罫線と網かけの設定 dialog sets them. One way opens it ([`open_borders_shading`]), from
//! every entry (the table design menu, the right-click menu of a table, the borders lists of the toolbar, the paragraph borders list).
//!
//! What Applying writes is what Word writes for the same choice (this PC's Word through COM, `scripts/corpus/k0151_word_truth.ps1`,
//! `test/fixtures/office-truth/k0151/`):
//! - セル: each selected cell's own edges (`w:tcBorders`), the selection's outer edges from the top, right, bottom and left lines and
//!   the edges between selected cells from the inside lines; the cell across an outer edge gets the same line on its facing edge
//!   (Word writes both sides of the edge). A selection of every cell of the table is the table's (`w:tblBorders`), as Word writes it.
//! - 表: the table's borders (`w:tblBorders`); the cells' own edges are left as they are.
//! - 段落: each selected paragraph's borders (`w:pBdr`; the inside horizontal line is `w:between`), and in a selection of cells every
//!   paragraph of every selected cell.
use gpui_kit::component::v_flex;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use ibis_doc_model::flow_command::{self, Container};
use ibis_doc_model::{Block, BorderStyle, FlowBorder, FlowCommand, FlowDocument, FlowTable, Rgb};
use std::sync::Arc;

use crate::ext::*;
use crate::shell::chrome::{LiveUpdate, MenuEntry, MenuItem, SidebarPanel};
use crate::shell::editor::BaseEditor;
use crate::shell::i18n::text;

/// The command that opens the panel (`commandNamingRule.md` 4 B: a verb first, the document screen's own).
pub(crate) const COMMAND: &str = "docx.show-borders-and-shading";

/// リアルタイム更新 of the panel (K0223): kept in the settings file under this key (ON until it is turned off).
pub(crate) const LIVE_UPDATE_KEY: &str = "docx.borders-shading.live-update";
const LIVE_UPDATE: crate::shell::chrome::LiveUpdate = crate::shell::chrome::LiveUpdate::new(LIVE_UPDATE_KEY);

/// Where the choices go (Word's 設定対象).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    Cell,
    Table,
    Paragraph,
}

/// Word's 種類: なし, 囲む, すべて, 格子 and 指定.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Setting {
    None,
    Box,
    All,
    Grid,
    Custom,
}

/// One edge of the preview: the selection's cells disagree (left as they are), no line, or a line; the edges in the model's order (`flow_table_borders`, which the panel and
/// `docx_set_table_borders` share).
pub(crate) use ibis_doc_model::flow_table_borders::{BOTTOM, BorderEdit as Edge, DIAGONAL_DOWN, DIAGONAL_UP, INSIDE_H, INSIDE_V, LEFT, RIGHT, TOP};

/// The line styles of the panel: the one list of `paragraph_decorations::BORDERS` (T34), those Word's dialog has (with widths).
pub(crate) fn styles() -> impl Iterator<Item = (BorderStyle, &'static [i64])> {
    super::paragraph_decorations::BORDERS.iter().filter(|(_, _, w)| !w.is_empty()).map(|&(_, s, w)| (s, w))
}

/// The widths a style may have (eighths of a point).
pub(crate) fn widths_of(style: BorderStyle) -> &'static [i64] {
    styles().find(|(s, _)| *s == style).map_or(&[2, 4, 6, 8, 12, 18, 24, 36, 48][..], |(_, w)| w)
}

/// A width as Word's list shows it (1/4 pt, 2 1/4 pt…).
fn width_label(eighths: i64) -> String {
    let whole = eighths / 8;
    let part = match eighths % 8 {
        2 => "1/4",
        4 => "1/2",
        6 => "3/4",
        _ => "",
    };
    match (whole, part) {
        (0, p) => format!("{p} pt"),
        (w, "") => format!("{w} pt"),
        (w, p) => format!("{w} {p} pt"),
    }
}

/// The panel's state: what it shows and what Apply writes.
pub(crate) struct BordersShadingState {
    pub(crate) scope: Scope,
    pub(crate) setting: Setting,
    pub(crate) edges: [Edge; 8],
    /// The edges as the document had them when the panel was read (K0225: an edge the panel did not change is left as it is, not written: a table's lines come from its style).
    read_edges: [Edge; 8],
    /// 種類 was chosen (every edge of it is written, the ones it turns off too).
    setting_chosen: bool,
    pub(crate) style: BorderStyle,
    /// Eighths of a point.
    pub(crate) width: i64,
    /// None: automatic.
    pub(crate) color: Option<Rgb>,
    /// The theme colour `color` is (Word's `w:themeColor` with its tint or shade, K0151 T14); none for a colour of its own.
    pub(crate) color_theme: Option<ibis_doc_model::ThemeRef>,
    /// The fill: `Some(None)` no colour, `None` left as it is (the selection's cells disagree).
    pub(crate) shading: Option<Option<Rgb>>,
    /// The fill as the document had it when the panel was read (a fill the panel did not change is not written).
    read_shading: Option<Option<Rgb>>,
    /// リアルタイム更新 (K0223): on, every change is applied as it is made.
    pub(crate) live: bool,
    /// What the panel was read from: the selection and the document (a change of either reads it again).
    read_from: ((Option<(u32, Vec<(usize, usize)>)>, Option<(u32, u32)>), Arc<FlowDocument>),
}

/// The cells and the table a scope of cells is about.
struct CellTarget {
    table: u32,
    cells: Vec<(usize, usize)>,
}

fn table_of(doc: &FlowDocument, id: u32) -> Option<(Container, usize, &FlowTable)> {
    let (container, index) = flow_command::locate(doc, id)?;
    match flow_command::blocks(doc, container)?.get(index)? {
        Block::Table(t) => Some((container, index, t)),
        _ => None,
    }
}

use ibis_doc_model::flow_table_borders::{cell_count as all_cells, cells_over, grid};

/// A line of the panel's style, width and colour.
fn line(style: BorderStyle, width: i64, color: Option<Rgb>, theme: Option<ibis_doc_model::ThemeRef>) -> FlowBorder {
    FlowBorder { width: width * 12_700 / 8, color: color.unwrap_or(Rgb::BLACK), style, space: 0, art: None, auto: color.is_none() && theme.is_none(), theme }
}

/// The value the edges have together (`Mixed` when they disagree).
fn together(values: impl IntoIterator<Item = Option<FlowBorder>>) -> Edge {
    let mut out: Option<Edge> = None;
    for v in values {
        let e = v.map_or(Edge::Off, Edge::On);
        match out {
            None => out = Some(e),
            Some(o) if o != e => return Edge::Mixed,
            _ => {}
        }
    }
    out.unwrap_or(Edge::Off)
}

/// The setting the edges make (the six of a table or cells, the four and the between line of paragraphs).
/// 格子's inside lines (this PC's Word, `grid-table`, `grid-block` and `grid-table-wide` of `k0151_word_truth.ps1`: with the line 1/2 pt or
/// 2 1/4 pt chosen, the outside lines are it and the inside ones single 3/4 pt, `w:sz="6"`). The colour is the line's (Word's truths are of
/// the automatic colour only).
fn grid_inside(line: &FlowBorder) -> FlowBorder {
    FlowBorder { width: 6 * 12_700 / 8, style: BorderStyle::Single, art: None, ..*line }
}

fn setting_of(edges: &[Edge; 8], inside: bool) -> Setting {
    let outer = &edges[..4];
    let inner: &[Edge] = if inside { &edges[4..6] } else { &[] };
    if outer.iter().chain(inner).all(|e| *e == Edge::Off) {
        return Setting::None;
    }
    let first = outer[0];
    if !matches!(first, Edge::On(_)) || outer.iter().any(|e| *e != first) {
        return Setting::Custom;
    }
    if inner.iter().all(|e| *e == Edge::Off) {
        Setting::Box
    } else if inner.iter().all(|e| *e == first) {
        Setting::All
    } else if let Edge::On(b) = first
        && inner.iter().all(|e| *e == Edge::On(grid_inside(&b)))
    {
        Setting::Grid
    } else {
        Setting::Custom
    }
}

#[ibis_office_macros::editor_ext(BordersShading)]
impl BaseEditor {
    /// The cells the selection covers (K0224: the one place the panel and the paragraph scope ask `selected_table_cells`).
    fn borders_selected_cells(&self) -> Option<(u32, Vec<(usize, usize)>)> {
        self.selected_table_cells()
    }

    /// The cells a scope of cells is about: the selected ones, the caret's alone when the selection is in one cell.
    fn borders_cell_target(&self) -> Option<CellTarget> {
        let (table, cells) = self.borders_selected_cells().filter(|(_, c)| !c.is_empty()).or_else(|| self.table_at_caret().map(|(t, r, c)| (t, vec![(r, c)])))?;
        Some(CellTarget { table, cells })
    }

    /// The scope the panel opens with: the table when every cell of it is selected, the cells in a table, the paragraphs elsewhere.
    fn borders_scope_now(&self) -> Scope {
        let Some(target) = self.borders_cell_target() else { return Scope::Paragraph };
        let whole = self.flow().and_then(|d| table_of(d, target.table)).is_some_and(|(_, _, t)| target.cells.len() == all_cells(t) && all_cells(t) > 1);
        if whole { Scope::Table } else { Scope::Cell }
    }

    /// The edges the selection has for `scope`.
    fn borders_read(&self, scope: Scope) -> ([Edge; 8], Option<Option<Rgb>>) {
        let mut edges = [Edge::Off; 8];
        let doc = self.flow();
        match scope {
            Scope::Table => {
                if let Some((_, _, t)) = self.borders_cell_target().and_then(|target| doc.and_then(|d| table_of(d, target.table))) {
                    for (i, b) in t.borders.iter().enumerate() {
                        edges[i] = b.flatten().map_or(Edge::Off, Edge::On);
                    }
                    let fills: Vec<_> = t.rows.iter().flat_map(|r| r.cells.iter().map(|c| c.shading)).collect();
                    let shading = fills.first().copied().filter(|f| fills.iter().all(|x| x == f));
                    return (edges, shading);
                }
            }
            Scope::Cell => {
                if let Some(target) = self.borders_cell_target()
                    && let Some((_, _, t)) = doc.and_then(|d| table_of(d, target.table))
                {
                    let selected = |r: usize, c: usize| target.cells.contains(&(r, c));
                    let mut sides: [Vec<Option<FlowBorder>>; 8] = Default::default();
                    for &(r, c) in &target.cells {
                        let Some(cell) = t.rows.get(r).and_then(|row| row.cells.get(c)) else { continue };
                        let range = grid(t, r, c).unwrap_or((0, 1));
                        let above = r > 0 && cells_over(t, r - 1, range).iter().any(|&a| selected(r - 1, a));
                        let below = cells_over(t, r + 1, range).iter().any(|&b| selected(r + 1, b));
                        let left = c > 0 && selected(r, c - 1);
                        let right = selected(r, c + 1);
                        sides[if above { INSIDE_H } else { TOP }].push(cell.borders[0]);
                        sides[if right { INSIDE_V } else { RIGHT }].push(cell.borders[1]);
                        sides[if below { INSIDE_H } else { BOTTOM }].push(cell.borders[2]);
                        sides[if left { INSIDE_V } else { LEFT }].push(cell.borders[3]);
                        sides[DIAGONAL_DOWN].push(cell.diagonals[0]);
                        sides[DIAGONAL_UP].push(cell.diagonals[1]);
                    }
                    for (i, s) in sides.into_iter().enumerate() {
                        edges[i] = together(s);
                    }
                    let fills: Vec<_> = target.cells.iter().filter_map(|&(r, c)| t.rows.get(r)?.cells.get(c)).map(|c| c.shading).collect();
                    let shading = fills.first().copied().filter(|f| fills.iter().all(|x| x == f));
                    return (edges, shading);
                }
            }
            Scope::Paragraph => {
                let paragraphs = self.borders_paragraphs();
                let mut sides: [Vec<Option<FlowBorder>>; 5] = Default::default();
                for p in &paragraphs {
                    for i in 0..4 {
                        sides[i].push(p.borders[i]);
                    }
                    sides[4].push(p.border_between);
                }
                for (i, s) in sides.into_iter().enumerate() {
                    edges[i] = together(s);
                }
                let fills: Vec<_> = paragraphs.iter().map(|p| p.shading).collect();
                let shading = fills.first().copied().filter(|f| fills.iter().all(|x| x == f));
                return (edges, shading);
            }
        }
        (edges, Some(None))
    }

    /// The paragraphs of the selection: every paragraph of the selected cells when cells are selected.
    fn borders_paragraphs(&self) -> Vec<ibis_doc_model::FlowParagraph> {
        let Some(doc) = self.flow() else { return vec![] };
        if let Some((table, cells)) = self.borders_selected_cells().filter(|(_, c)| c.len() > 1)
            && let Some((_, _, t)) = table_of(doc, table)
        {
            return cells.iter().filter_map(|&(r, c)| t.rows.get(r)?.cells.get(c)).flat_map(|c| super::block_tree::paragraphs(&c.blocks)).cloned().collect();
        }
        let Some((a, b)) = self.selected_paragraphs() else { return vec![] };
        let (Some((container, first)), Some((other, last))) = (flow_command::locate(doc, a), flow_command::locate(doc, b)) else { return vec![] };
        if container != other || first > last {
            return vec![];
        }
        flow_command::blocks(doc, container).map(|list| super::block_tree::paragraphs(&list[first..=last]).into_iter().cloned().collect()).unwrap_or_default()
    }

    /// The selection and the document the panel reads.
    fn borders_now(&self) -> Option<((Option<(u32, Vec<(usize, usize)>)>, Option<(u32, u32)>), Arc<FlowDocument>)> {
        Some(((self.borders_selected_cells(), self.selected_paragraphs()), self.flow()?.clone()))
    }

    /// Opens the panel with the selection's borders and shading (K0151 R1-R3, R9): the one way every entry takes.
    pub fn open_borders_shading(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.read_borders_shading(cx);
        if let Some(state) = self.doc_state_mut() {
            state.helper = Default::default();
            state.ruby = None;
            state.merge = None;
            state.text_box = None;
            state.font_edit = None;
            state.color_edit = None;
            state.picture_edit = None;
            state.table_size = None;
            state.style_edit = None;
            state.link = None;
            state.find = None;
            state.comments = None;
            state.paragraph_edit = None;
            state.tab_edit = None;
        }
        self.sidebar_open = true;
        cx.notify();
    }

    /// The panel's state read from the selection (a second opening, from any entry, reads it again into the one panel).
    fn read_borders_shading(&mut self, cx: &mut Context<Self>) {
        let Some(read_from) = self.borders_now() else { return };
        let scope = self.borders_scope_now();
        let (edges, shading) = self.borders_read(scope);
        let first = edges.iter().find_map(|e| if let Edge::On(b) = e { Some(*b) } else { None });
        let (style, width, color, color_theme) = first.map_or((BorderStyle::Single, 4, None, None), |b| (if b.style == BorderStyle::Thick { BorderStyle::Single } else { b.style }, (b.width * 8 / 12_700).max(2), (!b.auto || b.theme.is_some()).then_some(b.color), b.theme));
        let setting = setting_of(&edges, scope != Scope::Paragraph);
        if let Some(state) = self.doc_state_mut() {
            state.borders_shading = Some(BordersShadingState { scope, setting, edges, read_edges: edges, setting_chosen: false, style, width, color, color_theme, shading, read_shading: shading, live: LIVE_UPDATE.is_on(), read_from });
        }
        cx.notify();
    }

    fn borders_edit(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut BordersShadingState)) {
        if let Some(p) = self.doc_state_mut().and_then(|s| s.borders_shading.as_mut()) {
            change(p);
        }
        cx.notify();
    }

    /// A value of the panel was changed (K0223): with リアルタイム更新 on it is applied now, as one undoable change.
    fn borders_changed(&mut self, cx: &mut Context<Self>) {
        if self.doc_state().and_then(|s| s.borders_shading.as_ref()).is_some_and(|p| p.live) {
            self.apply_borders_changes(cx);
        }
    }

    /// リアルタイム更新 turned on or off: turned on, the values not applied yet are applied now (K0223 D2).
    pub(crate) fn set_borders_live(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Some(p) = self.doc_state_mut().and_then(|s| s.borders_shading.as_mut()) {
            p.live = on;
        }
        if on {
            self.apply_borders_changes(cx);
        }
        cx.notify();
    }

    /// The line the panel's style, width and colour make.
    fn borders_line(p: &BordersShadingState) -> FlowBorder {
        line(p.style, p.width, p.color, p.color_theme)
    }

    /// 種類: the edges of the setting, with the panel's line.
    pub(crate) fn choose_borders_setting(&mut self, setting: Setting, cx: &mut Context<Self>) {
        self.borders_edit(cx, |p| {
            p.setting = setting;
            p.setting_chosen = true;
            let l = Edge::On(Self::borders_line(p));
            let inside = p.scope != Scope::Paragraph;
            let keep_diagonals = [p.edges[DIAGONAL_DOWN], p.edges[DIAGONAL_UP]];
            p.edges = match setting {
                Setting::None => [Edge::Off; 8],
                Setting::Box => [l, l, l, l, Edge::Off, Edge::Off, Edge::Off, Edge::Off],
                Setting::All => [l, l, l, l, l, if inside { l } else { Edge::Off }, Edge::Off, Edge::Off],
                Setting::Grid => {
                    let thin = Edge::On(grid_inside(&Self::borders_line(p)));
                    [l, l, l, l, thin, if inside { thin } else { Edge::Off }, Edge::Off, Edge::Off]
                }
                Setting::Custom => p.edges,
            };
            if setting == Setting::Custom || setting == Setting::None {
                if setting == Setting::None {
                    p.edges[DIAGONAL_DOWN] = Edge::Off;
                    p.edges[DIAGONAL_UP] = Edge::Off;
                }
            } else {
                p.edges[DIAGONAL_DOWN] = keep_diagonals[0];
                p.edges[DIAGONAL_UP] = keep_diagonals[1];
            }
        });
        self.borders_changed(cx);
    }

    /// 指定: one edge on or off (with the panel's line); the setting becomes 指定.
    pub(crate) fn toggle_borders_edge(&mut self, edge: usize, cx: &mut Context<Self>) {
        self.borders_edit(cx, |p| {
            // Only the edges the panel shows for the scope (the diagonals for a cell, no inside vertical line for paragraphs).
            if edge >= 8 || (p.scope != Scope::Cell && edge >= DIAGONAL_DOWN) || (p.scope == Scope::Paragraph && edge == INSIDE_V) {
                return;
            }
            p.edges[edge] = match p.edges[edge] {
                Edge::On(_) => Edge::Off,
                _ => Edge::On(Self::borders_line(p)),
            };
            p.setting = Setting::Custom;
        });
        self.borders_changed(cx);
    }

    /// The edges of a setting other than 指定 follow the line chosen; under 指定 the line is for the edges turned on next (Word's dialog).
    fn borders_restyle(p: &mut BordersShadingState) {
        if p.setting == Setting::Custom || p.setting == Setting::None {
            return;
        }
        let l = Self::borders_line(p);
        for (i, e) in p.edges.iter_mut().enumerate() {
            if matches!(e, Edge::On(_)) {
                // (格子's inside lines stay single 3/4 pt in the line's colour.)
                *e = Edge::On(if p.setting == Setting::Grid && (i == INSIDE_H || i == INSIDE_V) { grid_inside(&l) } else { l });
            }
        }
    }

    pub(crate) fn choose_borders_style(&mut self, style: BorderStyle, cx: &mut Context<Self>) {
        self.borders_edit(cx, |p| {
            p.style = style;
            // A width the style does not take becomes the nearest one it takes (Word's list offers only those).
            let widths = widths_of(style);
            if !widths.contains(&p.width) {
                p.width = *widths.iter().min_by_key(|w| (**w - p.width).abs()).unwrap_or(&4);
            }
            Self::borders_restyle(p);
        });
        self.borders_changed(cx);
    }

    pub(crate) fn choose_borders_width(&mut self, width: i64, cx: &mut Context<Self>) {
        self.borders_edit(cx, |p| {
            if widths_of(p.style).contains(&width) {
                p.width = width;
                Self::borders_restyle(p);
            }
        });
        self.borders_changed(cx);
    }

    pub(crate) fn choose_borders_color(&mut self, color: Option<Rgb>, cx: &mut Context<Self>) {
        self.borders_edit(cx, |p| {
            p.color = color;
            p.color_theme = None;
            Self::borders_restyle(p);
        });
        self.borders_changed(cx);
    }

    /// A theme colour of the palette (as Word writes it: the slot with its tint or shade), `rgb` what it gives.
    pub(crate) fn choose_borders_theme_color(&mut self, rgb: Rgb, theme: ibis_doc_model::FlowThemeColor, cx: &mut Context<Self>) {
        let theme = ibis_doc_model::ThemeRef::from_word(&theme.name, theme.tint.as_deref(), theme.shade.as_deref(), rgb);
        self.borders_edit(cx, |p| {
            p.color = Some(rgb);
            p.color_theme = theme;
            Self::borders_restyle(p);
        });
        self.borders_changed(cx);
    }

    pub(crate) fn choose_borders_shading(&mut self, color: Option<Rgb>, cx: &mut Context<Self>) {
        self.borders_edit(cx, |p| p.shading = Some(color));
        self.borders_changed(cx);
    }

    pub(crate) fn choose_borders_scope(&mut self, scope: Scope, cx: &mut Context<Self>) {
        if scope != Scope::Paragraph && self.borders_cell_target().is_none() {
            return;
        }
        let (edges, shading) = self.borders_read(scope);
        self.borders_edit(cx, |p| {
            p.scope = scope;
            p.edges = edges;
            p.read_edges = edges;
            p.setting_chosen = false;
            p.shading = shading;
            p.read_shading = shading;
            p.setting = setting_of(&edges, scope != Scope::Paragraph);
        });
    }

    /// Apply (K0151 R4-R8, R10): the panel's edges and fill to the scope, as one undoable change.
    pub(crate) fn apply_borders_shading(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.apply_borders_changes(cx);
        self.focus_handle.focus(window, cx);
    }

    /// What the panel changed, written to the document as one undoable change (nothing written, no step, when nothing changed).
    fn apply_borders_changes(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.doc_state().and_then(|s| s.borders_shading.as_ref()) else { return };
        let scope = p.scope;
        let shading = if p.shading == p.read_shading { None } else { p.shading };
        // K0225: only what the panel changed is written (a shading alone leaves every line as it was).
        let edges: [Edge; 8] = std::array::from_fn(|i| if p.setting_chosen || p.edges[i] != p.read_edges[i] { p.edges[i] } else { Edge::Mixed });
        let commands = match scope {
            Scope::Paragraph => self.borders_paragraph_commands(&edges, shading),
            Scope::Cell | Scope::Table => self.borders_table_commands(scope, &edges, shading),
        };
        if let Some(commands) = commands
            && !commands.is_empty()
        {
            self.run_flow(commands, cx);
        }
        // Read back what the document has now (the panel shows the selection's borders).
        let read = self.borders_now();
        let (edges, shading) = self.borders_read(scope);
        self.borders_edit(cx, |p| {
            if let Some(r) = read {
                p.read_from = r;
            }
            p.edges = edges;
            p.read_edges = edges;
            p.setting_chosen = false;
            p.shading = shading;
            p.read_shading = shading;
            p.setting = setting_of(&edges, scope != Scope::Paragraph);
        });
    }

    /// The table replaced with the edges set on the cells (or the table) of the selection.
    fn borders_table_commands(&self, scope: Scope, edges: &[Edge; 8], shading: Option<Option<Rgb>>) -> Option<Vec<FlowCommand>> {
        let target = self.borders_cell_target()?;
        let doc = self.flow()?;
        let (container, index, t) = table_of(doc, target.table)?;
        let table = ibis_doc_model::flow_table_borders::with_borders(t, &target.cells, scope == Scope::Table, edges, shading)?;
        if &table == t {
            return Some(vec![]);
        }
        Some(vec![FlowCommand::ReplaceBlockRange { container, index, remove: 1, blocks: vec![Block::Table(table)] }])
    }

    /// The paragraphs of the selection (or of the selected cells) replaced with the edges and the fill.
    fn borders_paragraph_commands(&self, edges: &[Edge; 8], shading: Option<Option<Rgb>>) -> Option<Vec<FlowCommand>> {
        let doc = self.flow()?;
        let change = |d: &mut ibis_doc_model::ParaFormat| {
            for (i, slot) in d.borders.iter_mut().enumerate() {
                match edges[i] {
                    Edge::Mixed => {}
                    Edge::Off => *slot = Some(None),
                    Edge::On(b) => *slot = Some(Some(b)),
                }
            }
            match edges[INSIDE_H] {
                Edge::Mixed => {}
                Edge::Off => d.border_between = Some(None),
                Edge::On(b) => d.border_between = Some(Some(b)),
            }
            if let Some(fill) = shading {
                d.shading = Some(fill);
            }
        };
        let restyle = |blocks: &mut [Block]| {
            super::block_tree::each_paragraph(blocks, &mut |p| {
                let mut direct = p.direct.clone();
                change(&mut direct);
                p.direct = direct;
                p.resolve(&doc.styles);
            });
        };
        if let Some((table, cells)) = self.borders_selected_cells().filter(|(_, c)| c.len() > 1) {
            let (container, index, t) = table_of(doc, table)?;
            let mut new = t.clone();
            for (r, c) in cells {
                if let Some(cell) = new.rows.get_mut(r).and_then(|row| row.cells.get_mut(c)) {
                    restyle(&mut cell.blocks);
                }
            }
            if &new == t {
                return Some(vec![]);
            }
            return Some(vec![FlowCommand::ReplaceBlockRange { container, index, remove: 1, blocks: vec![Block::Table(new)] }]);
        }
        let (a, b) = self.selected_paragraphs()?;
        let (Some((container, first)), Some((other, last))) = (flow_command::locate(doc, a), flow_command::locate(doc, b)) else { return None };
        if container != other || first > last {
            return None;
        }
        let list = flow_command::blocks(doc, container)?;
        let mut blocks = list[first..=last].to_vec();
        restyle(&mut blocks);
        if blocks == list[first..=last] {
            return Some(vec![]);
        }
        Some(vec![FlowCommand::ReplaceBlockRange { container, index: first, remove: last - first + 1, blocks }])
    }

    /// Closes the panel (what was applied stays).
    pub(crate) fn close_borders_shading(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(state) = self.doc_state_mut() {
            state.borders_shading = None;
        }
        self.sidebar_open = false;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// The panel follows the selection and the document (an edit, another selection): read again when they change.
    fn borders_follow(&mut self, cx: &mut Context<Self>) {
        let Some(now) = self.borders_now() else { return };
        let stale = self.doc_state().and_then(|s| s.borders_shading.as_ref()).is_some_and(|p| p.read_from.0 != now.0 || !Arc::ptr_eq(&p.read_from.1, &now.1));
        if stale {
            self.read_borders_shading(cx);
        }
    }

    /// The palettes of 色 (自動 first, Word's theme rows) and 網かけの色 (色なし first); "その他の色…" of each opens the colour picker as a
    /// child of the panel (K0151 T27).
    pub(crate) fn borders_palettes(&self) -> (Vec<MenuEntry>, Vec<MenuEntry>) {
        let Some(p) = self.doc_state().and_then(|s| s.borders_shading.as_ref()) else { return (vec![], vec![]) };
        let (color, shading) = (p.color, p.shading);
        let palette = |auto_label: &'static str, current: Option<Rgb>, pick: crate::shell::color_palette::PickColor| {
            let none = MenuItem::tr(auto_label).checked(current.is_none()).on({
                let pick = pick.clone();
                move |e, w, cx| pick(e, None, w, cx)
            });
            let colors: Vec<_> = crate::shell::color_editor::palette_colors().into_iter().map(|c| (SharedString::from(format!("#{:06X}", c.0)), c, "color.swatch")).collect();
            crate::shell::color_palette::simple_palette(Some(none), Some(&super::toolbar::theme_ten(self)), &colors, current, pick)
        };
        let color_pick: crate::shell::color_palette::PickColor = std::rc::Rc::new(|e, c, _, cx| e.choose_borders_color(c, cx));
        let shading_pick: crate::shell::color_palette::PickColor = std::rc::Rc::new(|e, c, _, cx| e.choose_borders_shading(c, cx));
        let mut color_entries = palette("_shell.auto", color, color_pick);
        // The line's theme colours are Word's (the slot with its tint or shade, kept and written back), as the text colour's.
        let current_theme = self.doc_state().and_then(|s| s.borders_shading.as_ref()).and_then(|p| p.color_theme).and_then(|t| t.word_attrs()).map(|(n, t, sh)| ibis_doc_model::FlowThemeColor::new(n, t, sh));
        let rows = super::toolbar::word_theme_rows(self, current_theme.as_ref(), color, false, std::rc::Rc::new(|e, rgb, tc, cx| e.choose_borders_theme_color(rgb, tc, cx)));
        if let Some(MenuEntry::Palette(p)) = color_entries.first_mut() {
            p.theme = rows;
        }
        let shading_entries = palette("docx.borders-shading.no-color", shading.flatten(), shading_pick);
        (color_entries, shading_entries)
    }

    pub fn borders_shading_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        self.doc_state()?.borders_shading.as_ref()?;
        self.borders_follow(cx);
        let p = self.doc_state()?.borders_shading.as_ref()?;
        let in_table = self.borders_cell_target().is_some();
        let (scope, setting, edges, style, width, color, shading) = (p.scope, p.setting, p.edges, p.style, p.width, p.color, p.shading);
        let weak = cx.weak_entity();
        use crate::shell::chrome::{self, SegmentControlRow, ToolbarItem, segment_control::SegmentItem};
        // 種類.
        let settings: &[(Setting, &str)] = if scope == Scope::Paragraph {
            &[(Setting::None, "_shell.none"), (Setting::Box, "docx.borders-shading.box"), (Setting::All, "docx.borders-shading.all"), (Setting::Custom, "docx.borders-shading.custom")]
        } else {
            &[(Setting::None, "_shell.none"), (Setting::Box, "docx.borders-shading.box"), (Setting::All, "docx.borders-shading.all"), (Setting::Grid, "docx.borders-shading.grid"), (Setting::Custom, "docx.borders-shading.custom")]
        };
        let setting_row = SegmentControlRow::new(chrome::segment_control::Mode::Intrinsic).label(text("docx.borders-shading.setting")).children(
            settings.iter().enumerate().map(|(i, &(s, label))| SegmentItem::label(("borders-setting", i), text(label), setting == s).on_click(cx.listener(move |e, _, _, cx| e.choose_borders_setting(s, cx)))),
        );
        // 指定: the edges, one button each (the diagonals for cells only, the inside vertical line not for paragraphs).
        let mut edge_buttons: Vec<(usize, &'static str, &'static str)> = vec![
            (TOP, "border_top", "_shell.top"),
            (BOTTOM, "border_bottom", "_shell.bottom"),
            (LEFT, "border_left", "_shell.left"),
            (RIGHT, "border_right", "_shell.right"),
            (INSIDE_H, "border_horizontal", "docx.borders-shading.inside-horizontal"),
        ];
        if scope != Scope::Paragraph {
            edge_buttons.push((INSIDE_V, "border_vertical", "docx.borders-shading.inside-vertical"));
        }
        if scope == Scope::Cell {
            edge_buttons.push((DIAGONAL_DOWN, "border_style", "docx.cell.diagonal.down"));
            edge_buttons.push((DIAGONAL_UP, "border_style", "docx.cell.diagonal.up"));
        }
        let edge_row = chrome::toolbar_row(
            text("docx.borders-shading.edges"),
            edge_buttons.into_iter().map(|(i, icon, tip)| {
                let w = weak.clone();
                ToolbarItem::icon(("borders-edge", i), icon).on(matches!(edges[i], Edge::On(_))).tooltip(text(tip)).on_click(move |_, _, cx| {
                    let _ = w.update(cx, |e, cx| e.toggle_borders_edge(i, cx));
                })
            }),
        );
        // 線の種類 and 線の太さ.
        let style_items: Vec<MenuEntry> = styles()
            .map(|(s, _)| {
                MenuItem::new("docx.borders-shading.style-item", text(super::paragraph_decorations::border_label(s))).checked(s == style).on(move |e, _, cx| e.choose_borders_style(s, cx)).into()
            })
            .collect();
        let style_dropdown = chrome::Dropdown::from_entries("borders-style", text(super::paragraph_decorations::border_label(style)), style_items, true, 0, &weak);
        let width_items: Vec<MenuEntry> = [2i64, 4, 6, 8, 12, 18, 24, 36, 48]
            .into_iter()
            .map(|w| {
                // i18n-ok (a width in points, as Word's list writes it)
                MenuItem::new("docx.borders-shading.width-item", width_label(w)).checked(w == width).disabled(!widths_of(style).contains(&w)).on(move |e, _, cx| e.choose_borders_width(w, cx)).into()
            })
            .collect();
        let width_dropdown = chrome::Dropdown::from_entries("borders-width", width_label(width), width_items, true, 0, &weak);
        let (color_entries, shading_entries) = self.borders_palettes();
        // The button shows the colour and its name (自動, 色なし or #RRGGBB); the palette has the theme's, the standard and the recent colours.
        let swatch_button = |id: &'static str, current: Option<Rgb>, none_label: &'static str| {
            let name: SharedString = current.map_or_else(|| text(none_label), |c| format!("#{:06X}", c.0).into());
            let swatch = div().size(px(14.)).flex_none().rounded(px(2.)).border_1().border_color(crate::shell::palette::rgb(chrome::BORDER)).bg(crate::shell::palette::doc(current.map_or(0xffffff, |c| c.0)));
            chrome::dropdown_button(id, gpui_kit::component::h_flex().gap_2().items_center().child(swatch).child(div().text_sm().child(name)).into_any_element()).w(chrome::FIELD_WIDTH)
        };
        let color_input = chrome::ColorPaletteDropdown::from_palette("borders-color", swatch_button("borders-color", color, "_shell.auto"), color_entries, &weak);
        let shading_input = chrome::ColorPaletteDropdown::from_palette("borders-shading", swatch_button("borders-shading", shading.flatten(), "docx.borders-shading.no-color"), shading_entries, &weak);
        // 設定対象.
        let scope_row = SegmentControlRow::new(chrome::segment_control::Mode::Intrinsic).label(text("docx.borders-shading.apply-to")).children(
            [(Scope::Cell, "docx.borders-shading.cell"), (Scope::Table, "docx.borders-shading.table"), (Scope::Paragraph, "docx.borders-shading.paragraph")]
                .into_iter()
                .enumerate()
                .filter(|(_, (s, _))| in_table || *s == Scope::Paragraph)
                .map(|(i, (s, label))| SegmentItem::label(("borders-scope", i), text(label), scope == s).on_click(cx.listener(move |e, _, _, cx| e.choose_borders_scope(s, cx)))),
        );
        let body = v_flex()
            .gap_2()
            .child(scope_row)
            .child(setting_row)
            .child(edge_row)
            .child(chrome::dropdown_row(text("docx.borders-shading.style"), style_dropdown))
            .child(chrome::dropdown_row(text("docx.borders-shading.width"), width_dropdown))
            .child(chrome::color_row(text("docx.borders-shading.color"), color_input))
            .when(true, |b| b.child(chrome::color_row(text("docx.borders-shading.shading"), shading_input)));
        // リアルタイム更新 (K0223): the last item. On, no action bar; off, 適用 alone (the × of the panel closes it).
        let live = p.live;
        let body = body.child(LIVE_UPDATE.row("borders-shading-live-update", live, {
            let w = weak.clone();
            move |on, _, cx| {
                let _ = w.update(cx, |e, cx| e.set_borders_live(on, cx));
            }
        }));
        let apply = chrome::ActionDefinition::new("borders-shading-apply", text("_shell.apply"), chrome::ActionButtonKind::Primary).on_click(cx.listener(|e, _, w, cx| e.apply_borders_shading(w, cx)));
        Some(match LiveUpdate::footer(live, apply) {
            Some(footer) => SidebarPanel::with_footer(text("docx.borders-shading.title"), body.into_any_element(), footer),
            None => SidebarPanel { title: text("docx.borders-shading.title"), body: body.into_any_element() },
        })
    }
}

/// The menu line that opens the panel (the table's and the paragraph's borders lists, the table design menu, the right-click menu).
pub(super) fn menu_item(editor: &BaseEditor) -> MenuEntry {
    let enabled = editor.flow().is_some() && editor.selected_paragraphs().is_some();
    MenuItem::tr(COMMAND).icon("border_outer").disabled(!enabled).on(|e, w, cx| e.open_borders_shading(w, cx)).into()
}
