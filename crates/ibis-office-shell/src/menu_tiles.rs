// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A grid of pictures in a menu (2026-11-03): the items that have a picture ([`MenuItem::thumb`]) are drawn as the
//! picture over the name, [`COLUMNS`] to a row, instead of one line each (the 挿入 > グラフ submenu of a
//! spreadsheet). The items stay plain `MenuItem`s for everything that looks them up (ids, the menu search, the
//! scenarios); `group_tiles` turns them into rows only when a menu is filled.
//!
//! A row is one item of the popup, so the arrow keys up and down move between rows as between lines, Enter
//! chooses the tile the row is on, and the left and right arrows move between the tiles of the selected row
//! (the left arrow in the first column still closes the submenu). The pointer chooses the tile it is on.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::menu::PopupMenuItem;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::chrome::{MenuEntry, MenuItem, TEXT};
use crate::editor::BaseEditor;
use crate::palette::rgb;

/// Tiles in a row.
pub(crate) const COLUMNS: usize = 2;
/// A tile's width and its padding; the picture is the width inside the padding, 4:3.
const TILE_WIDTH: f32 = 124.0;
const TILE_PADDING: f32 = 4.0;
const THUMB_WIDTH: f32 = TILE_WIDTH - 2.0 * TILE_PADDING;
const THUMB_HEIGHT: f32 = THUMB_WIDTH * 3.0 / 4.0;
/// The tile width of a grid of small pictures (the shapes, K0006 F): the picture is half the chart's picture ([`THUMB_WIDTH`] / 2), with the same padding.
pub const SMALL_TILE_WIDTH: f32 = THUMB_WIDTH / 2.0 + 2.0 * TILE_PADDING;
/// The name under the picture: 12 px text with 16 px line height and explicit bottom padding for descenders (#452).
const LABEL_GAP: f32 = 2.0;
pub(crate) const CAPTION_FONT_SIZE: f32 = 12.0;
pub(crate) const CAPTION_LINE_HEIGHT: f32 = 16.0;
pub(crate) const CAPTION_BOTTOM_PAD: f32 = 4.0;
const CAPTION_SIDE_SLACK: f32 = 4.0;
pub(crate) const MIN_CAPTION_LINES: usize = 2;
pub(crate) const MAX_CAPTION_LINES: usize = 4;
const LABEL_HEIGHT: f32 = MIN_CAPTION_LINES as f32 * CAPTION_LINE_HEIGHT + CAPTION_BOTTOM_PAD;
const TILE_HEIGHT: f32 = TILE_PADDING + THUMB_HEIGHT + LABEL_GAP + LABEL_HEIGHT + TILE_PADDING;
/// What `PopupMenu` adds around an item's content: 2 px between items (the rows of a menu are 2 px apart: measured with the scenario
/// `menus_20261109_chart_submenu`, the tiles' rows are `TILE_HEIGHT + 2` apart; an earlier 8 px for padding made the scroll bar
/// reach out of the popup); and 4 px (`p_1`) plus 8 px (`px_2`) at each side.
const ROW_EXTRA_HEIGHT: f32 = 2.0;
const POPUP_EXTRA_WIDTH: f32 = 24.0;

/// How tall a default 2-line row of tiles is in a menu, the 2 px gap to the next line included (the scrolling of a long menu
/// counts it as the height of a line).
pub const ROW_HEIGHT: f32 = TILE_HEIGHT + ROW_EXTRA_HEIGHT;

/// Computed grid and caption layout attached to each tile item before a tile menu is sized and painted (#452).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TileCaptionLayout {
    /// Effective tile width (px) for this grid (>= base tile width, clamped to popup max / viewport).
    pub tile_width: f32,
    /// Thumbnail width (px) kept compact at the base tile's picture width.
    pub thumb_width: f32,
    /// Pre-wrapped caption lines (1..=MAX_CAPTION_LINES, with explicit `…` if clamped).
    pub lines: Vec<String>,
    /// Shared caption line count for all tiles in the same row (MIN_CAPTION_LINES..=MAX_CAPTION_LINES).
    pub row_lines: usize,
}

/// Height reserved for a tile caption block of `lines` lines, including descender bottom clearance.
pub(crate) fn caption_height(lines: usize) -> f32 {
    lines.max(MIN_CAPTION_LINES) as f32 * CAPTION_LINE_HEIGHT + CAPTION_BOTTOM_PAD
}

/// The base width of the tile of `item`: its own `tile_width`, or [`TILE_WIDTH`].
fn tile_width_of(item: &MenuItem) -> f32 {
    if item.tile_width > 0.0 { item.tile_width } else { TILE_WIDTH }
}

/// The effective width of `item` (using its computed grid layout when present).
fn effective_tile_width_of(item: &MenuItem) -> f32 {
    item.tile_layout.as_ref().map_or_else(|| tile_width_of(item), |l| l.tile_width)
}

/// The height of a tile with thumbnail width `thumb_width` and `row_lines` caption lines.
fn tile_height_for_parts(thumb_width: f32, row_lines: usize) -> f32 {
    TILE_PADDING + thumb_width * 3.0 / 4.0 + LABEL_GAP + caption_height(row_lines) + TILE_PADDING
}

/// The effective height of a tile item.
fn effective_tile_height_of(item: &MenuItem) -> f32 {
    match &item.tile_layout {
        Some(l) => tile_height_for_parts(l.thumb_width, l.row_lines),
        None => {
            let thumb_w = (tile_width_of(item) - 2.0 * TILE_PADDING).max(16.0);
            tile_height_for_parts(thumb_w, MIN_CAPTION_LINES)
        }
    }
}

/// How tall a row of `items` is (the 2 px gap to the next line included).
pub(crate) fn row_height_of(items: &[MenuItem]) -> f32 {
    items.first().map_or(TILE_HEIGHT, effective_tile_height_of) + ROW_EXTRA_HEIGHT
}

/// How many tiles the row of `item` has.
fn columns_of(item: &MenuItem) -> usize {
    if item.tile_columns == 0 { COLUMNS } else { item.tile_columns }
}

/// How wide a menu with a row of `n` tiles of the default width is at least.
#[cfg(test)]
pub(crate) fn row_width(n: usize) -> f32 {
    n.max(1) as f32 * TILE_WIDTH + POPUP_EXTRA_WIDTH
}

/// How wide a menu with the row `items` is at least (the row's own `tile_columns` of tiles, a blank one included).
pub(crate) fn row_width_of(items: &[MenuItem]) -> f32 {
    let columns = items.first().map_or(COLUMNS, columns_of).max(items.len());
    columns as f32 * items.first().map_or(TILE_WIDTH, effective_tile_width_of) + POPUP_EXTRA_WIDTH
}

/// Scripts that wrap naturally at character/cluster boundaries without inter-word spaces (CJK, Thai, Lao, Khmer, Myanmar).
fn is_unspaced_script(c: char) -> bool {
    matches!(
        c as u32,
        0x0E00..=0x0EFF
            | 0x1000..=0x109F
            | 0x1780..=0x17FF
            | 0x2E80..=0x303F
            | 0x3040..=0x33FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0xFF00..=0xFFEF
            | 0x20000..=0x3FFFF
    )
}

#[derive(Clone, Copy)]
struct CaptionToken<'a> {
    text: &'a str,
    space_before: bool,
}

/// Split `label` into natural wrapping units at whitespace and after breakable punctuation (`-`, `/`, `–`, `—`).
fn split_caption_tokens(label: &str) -> Vec<CaptionToken<'_>> {
    let mut tokens = Vec::new();
    let mut start: Option<usize> = None;
    let mut pending_space = false;
    for (idx, ch) in label.char_indices() {
        if ch.is_whitespace() {
            if let Some(s) = start.take() {
                tokens.push(CaptionToken { text: &label[s..idx], space_before: pending_space && !tokens.is_empty() });
            }
            pending_space = true;
            continue;
        }
        if start.is_none() {
            start = Some(idx);
        }
        if matches!(ch, '-' | '/' | '–' | '—') {
            let end = idx + ch.len_utf8();
            if let Some(s) = start.take() {
                tokens.push(CaptionToken { text: &label[s..end], space_before: pending_space && !tokens.is_empty() });
                pending_space = false;
            }
        }
    }
    if let Some(s) = start {
        tokens.push(CaptionToken { text: &label[s..], space_before: pending_space && !tokens.is_empty() });
    }
    tokens
}

/// Widest space/hyphen-delimited word of a spaced script in `label` (used to avoid mid-word breaks in narrow tiles).
fn widest_spaced_word(label: &str, measure: &impl Fn(&str) -> f32) -> f32 {
    let mut max_w: f32 = 0.0;
    for tok in split_caption_tokens(label) {
        if tok.text.chars().any(is_unspaced_script) {
            continue;
        }
        max_w = max_w.max(measure(tok.text));
    }
    max_w
}

/// Truncate `line` so that `prefix + "…"` fits within `max_width` (with small floating-point tolerance).
fn clamp_line_with_ellipsis(line: &str, max_width: f32, measure: &impl Fn(&str) -> f32) -> String {
    let ellipsis = "…";
    let trimmed = line.trim_end();
    if trimmed.ends_with(ellipsis) && measure(trimmed) <= max_width + 0.05 {
        return trimmed.to_string();
    }
    let bounds: Vec<usize> = trimmed.char_indices().map(|(i, _)| i).chain(std::iter::once(trimmed.len())).collect();
    let mut best = 0usize;
    for &b in &bounds {
        let prefix = trimmed[..b].trim_end();
        let cand = format!("{prefix}{ellipsis}");
        if measure(&cand) <= max_width + 0.05 {
            best = b;
        } else {
            break;
        }
    }
    let prefix = trimmed[..best].trim_end();
    if prefix.is_empty() {
        ellipsis.to_string()
    } else {
        format!("{prefix}{ellipsis}")
    }
}

/// Wrap `label` into at most `max_lines` lines within `max_width` px using `measure`.
/// Breaks at spaces and after hyphens/slashes first; only splits inside a token when that single token exceeds `max_width`.
/// If text still exceeds `max_lines`, the last line is clamped with an explicit trailing `…`.
pub(crate) fn wrap_caption(label: &str, max_width: f32, max_lines: usize, measure: &impl Fn(&str) -> f32) -> Vec<String> {
    let max_lines = max_lines.max(1);
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return vec![String::new()];
    }
    if measure(trimmed) <= max_width + 0.05 {
        return vec![trimmed.to_string()];
    }
    let tokens = split_caption_tokens(trimmed);
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut overflowed = false;

    'outer: for tok in tokens {
        let sep = if current.is_empty() || !tok.space_before { "" } else { " " };
        let candidate = if current.is_empty() {
            tok.text.to_string()
        } else {
            format!("{current}{sep}{}", tok.text)
        };
        if measure(&candidate) <= max_width + 0.05 {
            current = candidate;
            continue;
        }
        if !current.is_empty() {
            if lines.len() + 1 >= max_lines {
                // Append the next piece so ellipsis keeps as much of the last line as fits.
                current = candidate;
                overflowed = true;
                break 'outer;
            }
            lines.push(std::mem::take(&mut current));
        }
        // Place `tok.text` on a fresh line; split by character only if this single token exceeds `max_width`.
        if measure(tok.text) <= max_width + 0.05 {
            current.push_str(tok.text);
        } else {
            let mut rest = tok.text;
            while !rest.is_empty() {
                if measure(rest) <= max_width + 0.05 {
                    current.push_str(rest);
                    break;
                }
                if lines.len() + 1 >= max_lines {
                    current.push_str(rest);
                    overflowed = true;
                    break 'outer;
                }
                let mut cut = 0usize;
                for (i, ch) in rest.char_indices() {
                    let end = i + ch.len_utf8();
                    if measure(&rest[..end]) <= max_width + 0.05 {
                        cut = end;
                    } else {
                        break;
                    }
                }
                if cut == 0 {
                    cut = rest.chars().next().map_or(rest.len(), char::len_utf8);
                }
                lines.push(rest[..cut].to_string());
                rest = &rest[cut..];
            }
        }
    }
    if !current.is_empty() || lines.is_empty() {
        lines.push(current);
    }
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        overflowed = true;
    }
    if overflowed || lines.last().is_some_and(|l| measure(l) > max_width + 0.05) {
        if let Some(last) = lines.last_mut() {
            *last = clamp_line_with_ellipsis(last, max_width, measure);
        }
    }
    lines
}

/// Compute unified per-grid tile widths and per-row wrapped captions for every `MenuEntry::Tiles` run in `entries`.
pub(crate) fn layout_tile_rows(entries: &mut [MenuEntry], window: Option<&Window>, max_popup_width: f32) {
    let measure = |s: &str| crate::chrome::measure_menu_text(window, s, CAPTION_FONT_SIZE);
    layout_tile_rows_with(entries, max_popup_width, &measure);
}

/// Inspect the computed tile layout (`(id, full_label, wrapped_lines, tile_width, row_lines)`) for all tiles in `entries`
/// using `window`'s active UI font (for scenario tests verifying R11–R14 across all tiles including scrolled rows).
pub fn inspect_tile_rows(entries: &[MenuEntry], window: &Window, max_popup_width: f32) -> Vec<(String, String, Vec<String>, f32, usize)> {
    let mut grouped = group_tiles(entries.to_vec());
    layout_tile_rows(&mut grouped, Some(window), max_popup_width);
    let mut out = Vec::new();
    for entry in grouped {
        if let MenuEntry::Tiles(items) = entry {
            for item in items {
                let full = crate::chrome::menu_item_display_label(&item).to_string();
                if let Some(layout) = item.tile_layout {
                    out.push((item.id.to_string(), full, layout.lines, layout.tile_width, layout.row_lines));
                }
            }
        }
    }
    out
}

/// Pure testable core of [`layout_tile_rows`] using an arbitrary text width measurer.
pub(crate) fn layout_tile_rows_with(entries: &mut [MenuEntry], max_popup_width: f32, measure: &impl Fn(&str) -> f32) {
    let mut i = 0;
    while i < entries.len() {
        let Some((cols, base_w)) = (match &entries[i] {
            MenuEntry::Tiles(items) if !items.is_empty() => Some((columns_of(&items[0]), tile_width_of(&items[0]))),
            _ => None,
        }) else {
            i += 1;
            continue;
        };
        let mut end = i + 1;
        while end < entries.len() {
            let same_grid = matches!(
                &entries[end],
                MenuEntry::Tiles(items) if !items.is_empty()
                    && columns_of(&items[0]) == cols
                    && (tile_width_of(&items[0]) - base_w).abs() < 0.01
            );
            if !same_grid {
                break;
            }
            end += 1;
        }
        let max_tile_w = ((max_popup_width - POPUP_EXTRA_WIDTH) / cols.max(1) as f32).floor().max(32.0);
        let mut widest_word: f32 = 0.0;
        for entry in &entries[i..end] {
            if let MenuEntry::Tiles(items) = entry {
                for item in items {
                    let label = crate::chrome::menu_item_display_label(item);
                    widest_word = widest_word.max(widest_spaced_word(&label, measure));
                }
            }
        }
        let needed_tile_w = (widest_word + CAPTION_SIDE_SLACK + 2.0 * TILE_PADDING).ceil();
        let tile_width = base_w.max(needed_tile_w).min(max_tile_w);
        let base_thumb_w = (base_w - 2.0 * TILE_PADDING).max(16.0);
        let thumb_width = base_thumb_w.min((tile_width - 2.0 * TILE_PADDING).max(16.0));
        let text_budget = (tile_width - 2.0 * TILE_PADDING - CAPTION_SIDE_SLACK).max(16.0);

        for entry in &mut entries[i..end] {
            if let MenuEntry::Tiles(items) = entry {
                let wrapped: Vec<Vec<String>> = items
                    .iter()
                    .map(|item| {
                        let label = crate::chrome::menu_item_display_label(item);
                        wrap_caption(&label, text_budget, MAX_CAPTION_LINES, measure)
                    })
                    .collect();
                let row_lines = wrapped.iter().map(Vec::len).max().unwrap_or(MIN_CAPTION_LINES).clamp(MIN_CAPTION_LINES, MAX_CAPTION_LINES);
                for (item, lines) in items.iter_mut().zip(wrapped) {
                    item.tile_layout = Some(TileCaptionLayout { tile_width, thumb_width, lines, row_lines });
                }
            }
        }
        i = end;
    }
}

/// `entries` with every run of items that have a picture made into rows of [`COLUMNS`] tiles (or the items' own `tile_columns`) (separators inside
/// such a run are dropped: the grid is one block).
// limit-ok: sized by data already in memory (the input's own length), not by a number read from a file
pub(crate) fn group_tiles(entries: Vec<MenuEntry>) -> Vec<MenuEntry> {
    let is_tile = |entry: &MenuEntry| matches!(entry, MenuEntry::Item(item) if item.thumb.is_some());
    let mut out: Vec<MenuEntry> = Vec::with_capacity(entries.len());
    let mut run: Vec<MenuItem> = Vec::new();
    let flush = |run: &mut Vec<MenuItem>, out: &mut Vec<MenuEntry>| {
        let columns = run.first().map_or(COLUMNS, columns_of);
        for row in run.chunks(columns) {
            out.push(MenuEntry::Tiles(row.to_vec()));
        }
        run.clear();
    };
    let mut entries = entries.into_iter().peekable();
    while let Some(entry) = entries.next() {
        match entry {
            MenuEntry::Item(item) if item.thumb.is_some() => {
                // A run of tiles is one grid: a change of the number of columns starts another.
                if run.first().is_some_and(|first| columns_of(first) != columns_of(&item)) {
                    flush(&mut run, &mut out);
                }
                run.push(item)
            }
            MenuEntry::Separator if !run.is_empty() && entries.peek().is_some_and(is_tile) => {}
            other => {
                flush(&mut run, &mut out);
                out.push(other);
            }
        }
    }
    flush(&mut run, &mut out);
    out
}

/// The row of tiles `items` (at most [`COLUMNS`]) as an item of a popup menu.
///
/// Which tile a finger or the pointer is on is the foundation's hit test (gpui): each tile is an element of its own, with its own press, click and hover colours, so a touch down, move and up, a click and a hover
/// all come to the same tile and nothing here computes a tile from a point or a number. The one number kept is the tile the arrow keys are on (`key_tile`), shown only while the last input was the keyboard,
/// and chosen by Enter (the row's confirm, which a pointer's click on a tile leaves to the tile).
pub(crate) fn tile_row(items: &[MenuItem], editor: &WeakEntity<BaseEditor>) -> PopupMenuItem {
    let items: Rc<Vec<MenuItem>> = Rc::new(items.to_vec());
    let key_tile: Rc<Cell<usize>> = Rc::new(Cell::new(0));
    let was_selected: Rc<Cell<bool>> = Rc::new(Cell::new(false));
    let row = {
        let (key_active, key_count) = (key_tile.clone(), items.len());
        let (items, key_tile, was_selected, editor) = (items.clone(), key_tile.clone(), was_selected.clone(), editor.clone());
        PopupMenuItem::element_with_selection(move |selected, window, cx| {
            // A row the keys come to starts at its first tile.
            if !selected {
                was_selected.set(false);
            } else if !was_selected.replace(true) {
                key_tile.set(0);
            }
            let count = items.len();
            let blank_width = items.first().map_or(TILE_WIDTH, effective_tile_width_of);
            let blank_height = items.first().map_or(TILE_HEIGHT, effective_tile_height_of);
            let current = key_tile.get().min(count.saturating_sub(1));
            let by_keys = selected && window.last_input_was_keyboard();
            let mut tiles = h_flex().w_full().items_start();
            for (index, item) in items.iter().enumerate() {
                tiles = tiles.child(tile(item, by_keys && current == index, &editor, window, cx));
            }
            for index in count..items.first().map_or(COLUMNS, columns_of) {
                // A blank in the last row: nothing to choose.
                tiles = tiles.child(div().id(SharedString::from(format!("menu-tile-blank-{index}"))).w(px(blank_width)).h(px(blank_height)));
            }
            div().relative().w_full().child(tiles)
        })
        .hoverable(false)
        // The left and right arrows move between the tiles of the selected row; the left arrow in the first column
        // is left to the menu (it closes the submenu), and the right arrow in the last column does nothing.
        .on_horizontal_key({
            let (key_tile, count) = (key_active, key_count);
            move |right, window, _| {
                let now = key_tile.get().min(count.saturating_sub(1));
                let next = match (right, now) {
                    (true, n) if n + 1 < count => n + 1,
                    (false, n) if n > 0 => n - 1,
                    _ => return right,
                };
                key_tile.set(next);
                window.refresh();
                true
            }
        })
    };
    // Enter: the tile the arrow keys are on (the popup runs this, then closes the menu). A click of the pointer or a finger is the tile's own (its `on_click`), and the popup's confirm after it only closes the menu.
    let (items, key_tile, editor) = (items, key_tile, editor.clone());
    row.on_click(move |_, window, cx| {
        if !window.last_input_was_keyboard() {
            return;
        }
        let Some(handler) = items.get(key_tile.get()).filter(|item| item.enabled()).and_then(|item| item.handler.clone()) else { return };
        run(&handler, &editor, window, cx);
    })
}

/// Runs a tile's command (as the menu's other items run theirs).
fn run(handler: &crate::chrome::Handler, editor: &WeakEntity<BaseEditor>, window: &mut Window, cx: &mut App) {
    editor.update(cx, |this, cx| {
        this.ruler_settings_open = false;
        crate::chrome::dispatch(handler, this, window, cx)
    }).ok();
}

/// One tile: the picture over the name. It has its own hit area: the hover colour, the pressed colour (a finger down or the button down, the colour a pressed button has) and the click are its own.
fn tile(item: &MenuItem, by_keys: bool, editor: &WeakEntity<BaseEditor>, window: &Window, cx: &mut App) -> impl IntoElement {
    let enabled = item.enabled();
    let label = crate::chrome::menu_item_display_label(item);
    let (tile_width, thumb_width, lines, row_lines) = match &item.tile_layout {
        Some(layout) => (layout.tile_width, layout.thumb_width, layout.lines.clone(), layout.row_lines),
        None => {
            let tw = tile_width_of(item);
            let thumb_w = (tw - 2.0 * TILE_PADDING).max(16.0);
            let budget = (tw - 2.0 * TILE_PADDING - CAPTION_SIDE_SLACK).max(16.0);
            let measure = |s: &str| crate::chrome::measure_menu_text(Some(window), s, CAPTION_FONT_SIZE);
            let lines = wrap_caption(&label, budget, MAX_CAPTION_LINES, &measure);
            let rl = lines.len().clamp(MIN_CAPTION_LINES, MAX_CAPTION_LINES);
            (tw, thumb_w, lines, rl)
        }
    };
    let thumb_height = thumb_width * 3.0 / 4.0;
    let tile_height = tile_height_for_parts(thumb_width, row_lines);
    let picture = match (&item.thumb, editor.upgrade()) {
        (Some(thumb), Some(editor)) => thumb(editor.read(cx), thumb_width),
        _ => div().into_any_element(),
    };
    let tooltip = label.clone();
    let (accent, pressed_color) = (cx.theme().tokens.accent, cx.theme().tokens.button_active);
    let handler = item.handler.clone();
    let editor = editor.clone();
    let mut caption = v_flex()
        .w_full()
        .h(px(caption_height(row_lines)))
        .pb(px(CAPTION_BOTTOM_PAD))
        .text_size(px(CAPTION_FONT_SIZE))
        .line_height(px(CAPTION_LINE_HEIGHT))
        .text_color(rgb(TEXT));
    for line in lines {
        caption = caption.child(div().w_full().h(px(CAPTION_LINE_HEIGHT)).whitespace_nowrap().child(line));
    }
    let tile = v_flex()
        .id(SharedString::from(format!("menu-item-{}", item.id)))
        .w(px(tile_width))
        .h(px(tile_height))
        .p(px(TILE_PADDING))
        .gap(px(LABEL_GAP))
        .items_center()
        .rounded(px(4.))
        .when(by_keys && enabled, |d| d.bg(accent))
        .when(!enabled, |d| d.opacity(0.45))
        .when(enabled, |d| {
            d.hover(move |style| style.bg(accent))
                .active(move |style| style.bg(pressed_color))
                .on_click(move |_, window, cx| {
                    if let Some(handler) = &handler {
                        run(handler, &editor, window, cx);
                    }
                })
        })
        .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tooltip.clone()).build(window, cx))
        .child(
            div()
                .relative()
                .flex_none()
                .w(px(thumb_width))
                .h(px(thumb_height))
                .overflow_hidden()
                .rounded(px(2.))
                .border_1()
                .border_color(crate::palette::shade(0.0, 0.2))
                .bg(rgb(0xffffff))
                .child(picture),
        )
        .child(caption);
    // The scenarios find a tile by its item's id, as they find a line.
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let tile = {
        let id = SharedString::from(format!("menu-item-{}", item.id));
        crate::scenario::button_probe::observe_control(tile, id.into())
    };
    tile
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tile a finger or the pointer is on is the foundation's hit test: this file decides the tile from no point, no bounds and no number of a press, a hover or a "pressed" mark. (The one number is the tile of the arrow keys.)
    #[core::prelude::v1::test]
    fn the_tile_pressed_is_not_computed_from_a_point_or_a_number() {
        let source = include_str!("menu_tiles.rs");
        let code = source.split("\n#[cfg(test)]\nmod tests").next().unwrap_or(source);
        let code: String = code.lines().filter(|line| !line.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
        for forbidden in ["on_mouse_down", "on_hover", "pressed.set", "pressed:", "by_pointer", "event.position", ".position", "Bounds", "contains("] {
            assert!(!code.contains(forbidden), "menu_tiles.rs computes the tile from `{forbidden}`: a tile is an element with its own hover, active and click");
        }
        assert!(code.contains(".active(") && code.contains(".hover(") && code.contains(".on_click("), "a tile has its own hover, active and click");
    }

    fn tile_item(id: &'static str) -> MenuEntry {
        MenuItem::new(id, id).on(|_, _, _| {}).thumb(|_, _| div().into_any_element()).into()
    }

    // `use gpui_kit::*` in the parent brings gpui's own `test` attribute into scope through `use super::*`; it expands without end on a plain test. The std one is named in full.
    #[core::prelude::v1::test]
    fn items_with_a_picture_become_rows_of_two_and_separators_between_them_go() {
        let entries = vec![
            MenuItem::new("first", "first").on(|_, _, _| {}).into(),
            MenuEntry::Separator,
            tile_item("a"),
            tile_item("b"),
            MenuEntry::Separator,
            tile_item("c"),
        ];
        let grouped = group_tiles(entries);
        let shape: Vec<String> = grouped
            .iter()
            .map(|e| match e {
                MenuEntry::Item(i) => format!("item {}", i.id),
                MenuEntry::Separator => "separator".into(),
                MenuEntry::Tiles(t) => format!("tiles {}", t.iter().map(|i| i.id).collect::<Vec<_>>().join("+")),
                _ => "other".into(),
            })
            .collect();
        assert_eq!(shape, ["item first", "separator", "tiles a+b", "tiles c"]);
    }

    // `use gpui_kit::*` in the parent brings gpui's own `test` attribute into scope through `use super::*`; it expands without end on a plain test. The std one is named in full.
    #[core::prelude::v1::test]
    fn a_row_is_as_tall_as_its_tiles_and_the_menu_as_wide_as_its_row() {
        assert_eq!(ROW_HEIGHT, 4.0 + 87.0 + 2.0 + (2.0 * 16.0 + 4.0) + 4.0 + 2.0);
        assert_eq!(row_width(COLUMNS), 2.0 * TILE_WIDTH + 24.0);
        // The small tiles' picture is half the chart's.
        assert_eq!(SMALL_TILE_WIDTH - 2.0 * TILE_PADDING, THUMB_WIDTH / 2.0);
    }

    /// T06 (#452 R11/R12/R13/R18): dynamic tile widths & row heights prevent descender clipping,
    /// hidden 3rd/4th lines, indistinguishable truncations, and mid-word breaks; single-tile last rows
    /// and extreme long single words stay aligned and ellipsized without panicking.
    #[core::prelude::v1::test]
    fn issue452_tile_caption_layout_no_clip_and_aligned() {
        // R11: explicit descender bottom padding beyond N * line_height
        assert!(CAPTION_BOTTOM_PAD >= 4.0 && CAPTION_LINE_HEIGHT >= 16.0);
        assert!(caption_height(2) >= 2.0 * CAPTION_LINE_HEIGHT + 4.0);
        assert!(caption_height(3) > caption_height(2));

        let measure = |s: &str| crate::chrome::text_width(s, CAPTION_FONT_SIZE);
        let mk_shape = |id: &'static str, label: &'static str| -> MenuEntry {
            MenuItem::new(id, label)
                .on(|_, _, _| {})
                .thumb(|_, _| div().into_any_element())
                .tile_columns(4)
                .tile_width(SMALL_TILE_WIDTH)
                .into()
        };

        // Polish shapes + German shapes + single-tile last row
        let mut entries = group_tiles(vec![
            mk_shape("s1", "Łącznik zakrzywiony"),
            mk_shape("s2", "Łącznik zakrzywiony ze strzałką"),
            mk_shape("s3", "Geschwungener Verbinder"),
            mk_shape("s4", "Gleichschenkliges Dreieck"),
            mk_shape("s5", "Elbow-Pfeilverbinder"),
        ]);
        layout_tile_rows_with(&mut entries, 600.0, &measure);
        assert_eq!(entries.len(), 2, "5 tiles in 4-col grid -> 2 rows (4 + 1)");
        let MenuEntry::Tiles(row0) = &entries[0] else { panic!("row0") };
        let MenuEntry::Tiles(row1) = &entries[1] else { panic!("row1") };
        assert_eq!(row1.len(), 1, "last row has 1 tile");
        // All tiles in row0 share the same row_lines & grid width
        let l0 = row0[0].tile_layout.as_ref().unwrap();
        let l1 = row0[1].tile_layout.as_ref().unwrap();
        assert_eq!(l0.row_lines, l1.row_lines);
        assert_eq!(l0.tile_width, l1.tile_width);
        assert!(row_width_of(row0) <= 600.0 && (row_width_of(row0) - row_width_of(row1)).abs() < 0.01);
        // Distinct Polish connector captions are not truncated to the same prefix
        assert_ne!(l0.lines.join(" "), l1.lines.join(" "));
        assert_eq!(l0.lines.join(" "), "Łącznik zakrzywiony");
        assert_eq!(l1.lines.join(" "), "Łącznik zakrzywiony ze strzałką");
        // German words are not split mid-word
        for (item, expected_word) in [(&row0[2], "Geschwungener"), (&row0[3], "Gleichschenkliges"), (&row1[0], "Pfeilverbinder")] {
            let layout = item.tile_layout.as_ref().unwrap();
            assert!(layout.lines.iter().any(|ln| ln.contains(expected_word)), "word {expected_word:?} was broken mid-word in {:?}", layout.lines);
        }

        // Extreme single long word & over-4-line caption clamp cleanly with '…' and never exceed budget
        let extreme = "Supercalifragilisticexpialidocious".repeat(4);
        let wrapped = wrap_caption(&extreme, 100.0, MAX_CAPTION_LINES, &measure);
        assert_eq!(wrapped.len(), MAX_CAPTION_LINES);
        assert!(wrapped.last().unwrap().ends_with('…'), "extreme caption must end with ellipsis: {wrapped:?}");
        for ln in &wrapped {
            assert!(measure(ln) <= 100.05, "line exceeded budget: {ln:?}");
        }
    }
}
