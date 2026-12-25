// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The menu bar and the menu it opens (2026-10-07, #12 and #15).
//!
//! The bar keeps which menu is open itself (not a `DropdownMenu` button per
//! menu), so that moving the pointer onto another menu's name while one is
//! open closes it and opens the other, as the macOS menu bar does. A menu
//! that does not fit the window shows a window of its lines between two
//! fixed rows ▲ and ▼: hovering a row scrolls, the wheel scrolls, and a
//! bar at the right edge (shown while the pointer is there) scrolls by
//! pressing or dragging.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::base::ElementExt as _;
use gpui_kit::*;
use crate::palette::rgb;

use crate::chrome::{APP_BG, MenuEntry, MenuId, Submenu, fill_menu_entries, menu_width_for_entries_in};
use crate::editor::BaseEditor;
use crate::icons::Material;
use crate::menu_context::{context_tone, ContextMenu};
use crate::menu_layout::TitleMenu;

/// A line of a menu is this tall with a mouse (the 2 px gap is on top of it), a separator `SEPARATOR_HEIGHT`.
const ITEM_ROW: f32 = 26.0;
/// The height of a line of a menu now (K0113 D, K0133 item 3: a finger's size, 40, when the application is used with fingers). The fork's `PopupMenu` draws its lines this tall too
/// (`install_item_row_height`), submenus and every other menu of the application with it.
pub fn item_row() -> f32 {
    // Batch 2 item 5: 36 with fingers (K0133 had 40: the menu's lines are tight, and a menu that is cut shows more of them); the menu bar's row and the toolbar's buttons stay a finger's 40.
    if ibis_office_base::touch_mode::now() { ibis_office_base::touch_mode::TOUCH_CONTROL_HEIGHT } else { ITEM_ROW }
}
/// A line and the gap under it: what a menu's lines are laid out by.
fn item_height() -> f32 {
    item_row() + 2.0
}
/// Tells the fork's `PopupMenu` how tall a line is (once; it asks at every frame, so the value follows the touch-or-mouse value).
pub(crate) fn install_item_row_height() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| gpui_kit::component::menu::set_item_height_provider(|| Some(item_row())));
}
const SEPARATOR_HEIGHT: f32 = 8.0;
/// The menu's padding.
const MENU_PADDING: f32 = 8.0;
/// The room a submenu leaves at the window's top and bottom (`submenu_room_for_viewport`). A menu's margins from the window's edges are [`popup_margins`].
const WINDOW_MARGIN: f32 = 12.0;
/// What a menu (of the menu bar, a context menu, the window list) keeps from the edges of the window's safe area, the one place that says it: 8 at the top and the sides
/// (K0148 item 4), at the bottom only what its lines need. A menu is a window over the window, as Office's are: it may cover the status bar to the window's bottom (#459 and #448 T14,
/// the coordinator's answer B of 2026-12-19). A margin at the bottom showed the status bar's words half under the menu, and a short window had fewer rows of it.
pub fn popup_margins() -> Edges<Pixels> {
    // (The safe area and a soft keyboard's cover are not here: what an anchored popup may cover is the window less them already, `gpui_kit::set_safe_insets`.
    // At the bottom, half the menu's padding: a `PopupMenu`'s lines (its "items") are painted that far right of and below the box `anchored` places, as tall as it,
    // seen on k0269 T16 at 390x600: the box at 24 to 600, the lines at 28 to 604. Why the fork's `PopupMenu` does so is not found yet: tasks/todo-docx.md.)
    Edges { top: px(8.), right: px(8.), bottom: px(MENU_PADDING / 2.0), left: px(8.) }
}
/// How far below the menu bar a menu of it begins (`render_open_menu`'s offset).
const MENU_TOP_GAP: f32 = 4.0;
/// Bottom of the menu bar, where a menu starts.
pub(crate) fn bar_bottom() -> f32 {
    ibis_office_base::touch_mode::control_size(36.0) + menu_bar_height()
}
/// How often a hovered ▲ or ▼ scrolls by one line, in milliseconds.
const SCROLL_MS: u64 = 70;
const MENU_WIDTH: f32 = 280.0;
/// Apply the same viewport limit to roots and arbitrarily deep submenus.
pub(crate) fn fitted_menu_width(width:f32, viewport:f32)->f32 {
    width.min(crate::chrome::MENU_ITEM_MAX_WIDTH).min((viewport-2.*WINDOW_MARGIN).max(1.))
}


fn height_of(entry: &MenuEntry) -> f32 {
    match entry {
        MenuEntry::Separator => SEPARATOR_HEIGHT,
        MenuEntry::Tiles(items) => crate::menu_tiles::row_height_of(items),
        _ => item_height(),
    }
}

/// How many lines, starting at `start`, fit in `budget` pixels.
fn lines_from(entries: &[MenuEntry], start: usize, budget: f32) -> usize {
    let mut used = 0.0;
    let mut n = 0;
    for entry in &entries[start.min(entries.len())..] {
        used += height_of(entry);
        if used > budget {
            break;
        }
        n += 1;
    }
    n
}

/// The window of a menu: the lines shown, `start..end`, and whether it is cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Visible {
    pub start: usize,
    pub end: usize,
    pub cut: bool,
}

/// Which lines of `entries` show, from `start` (moved into the range that is
/// possible), when the menu may be `height` pixels tall.
pub fn visible(entries: &[MenuEntry], start: usize, height: f32) -> Visible {
    let all: f32 = entries.iter().map(height_of).sum::<f32>() + MENU_PADDING;
    if all <= height {
        return Visible { start: 0, end: entries.len(), cut: false };
    }
    // Two fixed rows (▲ ▼) take the room of two lines.
    let budget = (height - MENU_PADDING - 2.0 * item_height()).max(item_height());
    // The last start that still fills the window to the end.
    let mut max_start = entries.len();
    let mut used = 0.0;
    while max_start > 0 && used + height_of(&entries[max_start - 1]) <= budget {
        max_start -= 1;
        used += height_of(&entries[max_start]);
    }
    let start = start.min(max_start);
    let end = (start + lines_from(entries, start, budget)).max((start + 1).min(entries.len()));
    Visible { start, end, cut: true }
}

struct MenuScroll {
    entries: Rc<Vec<MenuEntry>>,
    /// The first line shown (partly or whole): kept from the pixel offset for what reads it by lines.
    start: usize,
    width: f32,
    editor: WeakEntity<BaseEditor>,
    popup: WeakEntity<PopupMenu>,
    room: MenuRoom,
    /// The bar the menu hangs from is at the window's bottom (`narrow_layout::bars_at_bottom`), set when the menu opens.
    at_bottom: bool,
    bars: [Bounds<Pixels>; 2],
    scrollbar: Rc<crate::menu_scrollbar::ScrollbarState>,
    scroll_task: Option<Task<()>>,
    /// The scroll of the menu's lines: a cut menu is a scrolling `Div` (the popup's own, K0078), so a finger's drag moves it by pixels, it coasts and stretches past
    /// its ends as every scroll does since K0065, and the wheel is the `Div`'s.
    handle: ScrollHandle,
}

/// Where a menu opens, which sets how tall it may be.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuRoom {
    /// Below its name in the menu bar.
    BelowBar,
    /// Beside a row of a menu (a submenu or a dropdown).
    Beside,
}

impl MenuScroll {
    /// How tall the menu may be in `window`.
    fn room(&self, window: &Window) -> f32 {
        match self.room {
            MenuRoom::BelowBar => BaseEditor::menu_room(window, self.at_bottom),
            MenuRoom::Beside => BaseEditor::submenu_room(window),
        }
    }

    fn on_bar(&self, dir: i32, at: Point<Pixels>) -> bool {
        let mut bounds = self.bars[usize::from(dir > 0)];
        let slack = px(item_height());
        if dir > 0 {
            bounds.origin.y -= slack;
        }
        bounds.size.height += slack;
        bounds.contains(&at)
    }

    /// The top of line `index` from the top of the lines.
    fn row_top(&self, index: usize) -> f32 {
        self.entries[..index.min(self.entries.len())].iter().map(height_of).sum()
    }

    /// How far the lines are scrolled (pixels; 0 at the top).
    fn offset(&self) -> f32 {
        (-f32::from(self.handle.offset().y)).max(0.0)
    }

    /// The most they can be scrolled: as the scroll area laid out says, and before it has laid out, all the lines' height less the room.
    fn max_offset(&self, window: &Window) -> f32 {
        let laid_out = f32::from(self.handle.max_offset().y);
        if laid_out > 0.0 {
            laid_out
        } else {
            (self.entries.iter().map(height_of).sum::<f32>() + MENU_PADDING - self.room(window)).max(0.0)
        }
    }

    /// The first line that is shown at `offset` (the one the top edge is in).
    fn first_row_at(&self, offset: f32) -> usize {
        let mut top = 0.0;
        for (index, entry) in self.entries.iter().enumerate() {
            top += height_of(entry);
            if top > offset + 0.5 {
                return index;
            }
        }
        self.entries.len().saturating_sub(1)
    }
}

/// Scroll the menu so that line `start` is at the top (moved into the possible range); whether anything moved.
// limit-ok: not a call of itself: calls the free function of the same name
fn scroll_menu_to(state: &Rc<std::cell::RefCell<MenuScroll>>, start: usize, window: &mut Window, cx: &mut App) -> bool {
    let _ = cx;
    let mut s = state.borrow_mut();
    let target = s.row_top(start).min(s.max_offset(window));
    let before = s.offset();
    if (target - before).abs() < 0.5 {
        return false;
    }
    let x = s.handle.offset().x;
    s.handle.set_offset(point(x, px(-target)));
    s.start = s.first_row_at(target);
    drop(s);
    window.refresh();
    true
}

fn scroll_menu_by(state: &Rc<std::cell::RefCell<MenuScroll>>, lines: i32, window: &mut Window, cx: &mut App) -> bool {
    let current = {
        let s = state.borrow();
        s.first_row_at(s.offset())
    };
    let next = (current as i64 + lines as i64).max(0) as usize;
    scroll_menu_to(state, next, window, cx)
}

fn menu_hover_scroll(state: &Rc<std::cell::RefCell<MenuScroll>>, dir: i32, hovered: bool, window: &mut Window, cx: &mut App) {
    if !hovered {
        state.borrow_mut().scroll_task = None;
        return;
    }
    if state.borrow().scroll_task.is_some() {
        return;
    }
    scroll_menu_by(state, dir, window, cx);
    let state_loop = state.clone();
    let task = window.spawn(cx, async move |cx| {
        loop {
            cx.background_executor().timer(std::time::Duration::from_millis(SCROLL_MS)).await;
            let go = cx
                .update(|window, cx| {
                    let on_row = state_loop.borrow().on_bar(dir, window.mouse_position());
                    if !on_row {
                        return false;
                    }
                    scroll_menu_by(&state_loop, dir, window, cx)
                })
                .unwrap_or(false);
            if !go {
                state_loop.borrow_mut().scroll_task = None;
                break;
            }
        }
    });
    state.borrow_mut().scroll_task = Some(task);
}

/// How thick the soft shadow at the edge of a cut menu is with fingers, in pixels (K0148 item 9).
const MENU_EDGE_SHADOW: f32 = 4.0;

/// The soft shadow along the top (`top`) or the bottom of a cut menu: full width, `MENU_EDGE_SHADOW` high, dark at the edge and clear inward; it takes no press.
fn menu_edge_shadow(top: bool) -> Div {
    let (dark, clear) = (hsla(0.0, 0.0, 0.0, 0.16), hsla(0.0, 0.0, 0.0, 0.0));
    let (from, to) = if top { (dark, clear) } else { (clear, dark) };
    let shadow = div().absolute().left_0().right_0().h(px(MENU_EDGE_SHADOW)).map(|d| if top { d.top_0() } else { d.bottom_0() }).bg(linear_gradient(180., linear_color_stop(from, 0.), linear_color_stop(to, 1.)));
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let shadow = shadow.child(crate::scenario::button_probe::probe_child(if top { "menu-shadow-top" } else { "menu-shadow-bottom" }));
    shadow
}

/// The ▲ (`dir` -1) or ▼ (1) of a cut menu: laid over the first or the last line, scrolls by a line when pressed and while hovered.
fn menu_scroll_row(dir: i32, state: &Rc<std::cell::RefCell<MenuScroll>>, background: Hsla) -> Stateful<Div> {
    let state_hover = state.clone();
    let state_click = state.clone();
    let state_prepaint = state.clone();
    div()
        .id(if dir < 0 { "menu-scroll-up" } else { "menu-scroll-down" })
        .occlude()
        .absolute()
        .left_0()
        .right_0()
        .map(|d| if dir < 0 { d.top_0() } else { d.bottom_0() })
        .h(px(item_height() - 2.))
        .bg(background)
        .flex()
        .items_center()
        .justify_center()
        .child(
            Icon::new(Material(if dir < 0 { "keyboard_arrow_up" } else { "keyboard_arrow_down" }))
                .size(px(18.))
                .text_color(rgb(0x5f6368)),
        )
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            scroll_menu_by(&state_click, dir, window, cx);
            cx.stop_propagation();
        })
        .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_hover(move |hovered, window, cx| {
            menu_hover_scroll(&state_hover, dir, *hovered, window, cx);
        })
        .on_prepaint(move |bounds, _, _| {
            state_prepaint.borrow_mut().bars[usize::from(dir > 0)] = bounds;
            #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
            crate::scenario::button_probe::record_bounds(if dir < 0 { "menu-scroll-up" } else { "menu-scroll-down" }, bounds);
        })
}

/// What is laid over a cut menu: the ▲ and ▼ where there is more above or below, and the scroll bar. They do not scroll with the lines.
fn menu_overlay(state: &Rc<std::cell::RefCell<MenuScroll>>, window: &mut Window, cx: &mut App) -> AnyElement {
    let (offset, max) = {
        let s = state.borrow();
        (s.offset(), s.max_offset(window))
    };
    let background = cx.theme().popover;
    let touch = ibis_office_base::touch_mode::now();
    let state_canvas = state.clone();
    div()
        .absolute()
        .inset_0()
        // With fingers (K0148 item 9) a menu has no ▲ and ▼ rows (a flick is quicker): a soft shadow of 4 px along the edge that has more beyond it says it scrolls.
        .when(offset > 0.5 && !touch, |d| d.child(menu_scroll_row(-1, state, background)))
        .when(offset < max - 0.5 && !touch, |d| d.child(menu_scroll_row(1, state, background)))
        .when(offset > 0.5 && touch, |d| d.child(menu_edge_shadow(true)))
        .when(offset < max - 0.5 && touch, |d| d.child(menu_edge_shadow(false)))
        .child(
            canvas(
                |bounds, _, _| bounds,
                move |bounds, _, window, _| {
                    let (entries_len, offset, view_h, scrollbar_state) = {
                        let s = state_canvas.borrow();
                        (s.entries.len().max(1), s.offset(), f32::from(bounds.size.height) - MENU_PADDING, s.scrollbar.clone())
                    };
                    let (start, end) = {
                        let s = state_canvas.borrow();
                        let start = s.first_row_at(offset);
                        let mut end = start;
                        let mut used = s.row_top(start) - offset;
                        while end < s.entries.len() && used < view_h {
                            used += height_of(&s.entries[end]);
                            end += 1;
                        }
                        (start, end.max(start + 1))
                    };
                    state_canvas.borrow_mut().start = start;
                    // The track is the popup's right edge, the height of its lines.
                    let track_bounds = Bounds::new(
                        point(bounds.origin.x + bounds.size.width - px(crate::menu_scrollbar::TRACK_WIDTH), bounds.origin.y + px(MENU_PADDING / 2.0)),
                        size(px(crate::menu_scrollbar::TRACK_WIDTH), px((f32::from(bounds.size.height) - MENU_PADDING).max(16.0))),
                    );
                    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                    crate::scenario::button_probe::record_bounds("submenu-popup", bounds);
                    // Each cut menu by its left edge as well (the last one drawn is `submenu-popup`): K0283's press scrolls a line into the menu it is in.
                    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                    crate::scenario::button_probe::record_bounds(&format!("menu-popup@{}", f32::from(bounds.origin.x).round() as i32), bounds);
                    let scroll_state = state_canvas.clone();
                    crate::menu_scrollbar::paint(window, crate::menu_scrollbar::Scrollbar {
                        track: track_bounds,
                        start,
                        end,
                        total: entries_len,
                        state: scrollbar_state,
                        scroll_to: Rc::new(move |start, window, cx| { scroll_menu_to(&scroll_state, start, window, cx); }),
                        // Only the names the scenarios find them by differ.
                        probes: match state_canvas.borrow().room {
                            MenuRoom::BelowBar => ("menu-scrollbar-track", "menu-scrollbar-thumb"),
                            MenuRoom::Beside => ("submenu-scroll-track", "submenu-scroll-thumb"),
                        },
                    });
                },
            )
            .absolute()
            .inset_0(),
        )
        .into_any_element()
}

fn fill_menu_window(
    menu: PopupMenu,
    state: &Rc<std::cell::RefCell<MenuScroll>>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let (entries, room, width, editor) = {
        let s = state.borrow();
        (s.entries.clone(), s.room(window), s.width, s.editor.clone())
    };
    let width = fitted_menu_width(width, f32::from(window.viewport_size().width));
    let menu = menu.min_w(px(width)).max_w(px(width));
    if !visible(&entries, 0, room).cut {
        return fill_menu_entries(menu.scrollable(false), &entries, width, &editor, window, cx);
    }
    // A cut menu is the popup's own scrolling `Div` (K0078): all its lines, as tall as the room, scrolled by pixels. Its scroll bar and arrows are ours, laid over it.
    let mut menu = menu.scrollable(true).show_scrollbar(false).max_h(px(room));
    state.borrow_mut().handle = menu.scroll_handle();
    let overlay_state = state.clone();
    menu = menu.overlay(move |window, cx| menu_overlay(&overlay_state, window, cx));
    fill_menu_entries(menu, &entries, width, &editor, window, cx)
}

/// Fill a submenu or dropdown `PopupMenu` with `entries`, using the same `▲`/`▼` hover rows,
/// mouse-wheel scrolling, and always-visible scrollbar as the main menu bar when the entries
/// exceed the available window height (#136).
pub(crate) fn fill_scrollable_popup_menu(
    menu: PopupMenu,
    entries: Vec<MenuEntry>,
    width: f32,
    editor: &WeakEntity<BaseEditor>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let room = BaseEditor::submenu_room(window);
    let width=fitted_menu_width(width,f32::from(window.viewport_size().width));
    let view = visible(&entries, 0, room);
    if !view.cut {
        return fill_menu_entries(menu.min_w(px(width)).max_w(px(width)).scrollable(false), &entries, width, editor, window, cx);
    }
    let state = Rc::new(std::cell::RefCell::new(MenuScroll {
        entries: Rc::new(entries),
        start: 0,
        width,
        editor: editor.clone(),
        popup: cx.entity().downgrade(),
        room: MenuRoom::Beside,
        at_bottom: false,
        bars: Default::default(),
        scrollbar: Default::default(),
        scroll_task: None,
        handle: ScrollHandle::new(),
    }));
    fill_menu_window(menu, &state, window, cx)
}

/// The menu that is open: the popup, and the same scrolling state (`MenuScroll`) a submenu has.
pub struct OpenMenu {
    ix: usize,
    /// The corner of the popup that is put on its anchor point (`TopRight` for the title row's Draw button).
    anchor: Anchor,
    /// Which menu it is (`None` for the ▾ that holds the menus that do not fit).
    menu: Option<BarMenu>,
    scroll: Rc<std::cell::RefCell<MenuScroll>>,
    popup: Entity<PopupMenu>,
    _dismiss: Subscription,
}

impl OpenMenu {
    pub fn index(&self) -> usize {
        self.ix
    }
    /// The menu's popup (the keys of the bar ask it whether an arrow is the bar's).
    pub fn popup_entity(&self) -> &Entity<PopupMenu> {
        &self.popup
    }
    /// How wide the menu is drawn (the scenarios find a point of the window beside it: #459 T10).
    pub fn width(&self) -> f32 {
        self.scroll.borrow().width
    }
    /// The first line shown.
    pub fn start(&self) -> usize {
        let s = self.scroll.borrow();
        s.first_row_at(s.offset())
    }

    /// How far the menu is scrolled, in pixels (the heights of the lines above the first one shown). Read by the scenarios of
    /// `tasks/doc/test-design/K0077-menu-finger-scroll.md`; the fix makes the menu scroll by pixels and keeps this the pixel offset.
    pub fn scrolled_px(&self) -> f32 {
        self.scroll.borrow().offset()
    }

    /// The scenarios: the lines scrolled `by` pixels (down), as far as they go.
    #[cfg(feature = "scenarios")]
    pub fn scroll_by_for_scenarios(&self, by: f32) {
        let s = self.scroll.borrow();
        let to = by.min(f32::from(s.handle.max_offset().y).max(0.0));
        s.handle.set_offset(point(px(0.0), px(-to)));
    }

    /// The most the menu can be scrolled, 0 when it is not cut.
    pub fn max_scrolled_px(&self, window: &Window) -> f32 {
        let s = self.scroll.borrow();
        if visible(&s.entries, 0, s.room(window)).cut { s.max_offset(window) } else { 0.0 }
    }

    /// How far the menu's lines are drawn past an end by a finger's pull (positive past the top, negative past the bottom), in pixels:
    /// the rubber band of K0065.
    pub fn stretch_px(&self) -> f32 {
        f32::from(self.scroll.borrow().handle.bounce_offset().y)
    }
}

/// A menu of the bar: one of the screen's static menus, or a context menu of the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarMenu {
    Static(MenuId),
    Context(ContextMenu),
}

impl BarMenu {
    /// Its key in the tables of the UI's words (also the id of its parts in the bar).
    pub fn key(self) -> &'static str {
        match self {
            BarMenu::Static(id) => id.key(),
            BarMenu::Context(id) => id.key(),
        }
    }

    pub(crate) fn label(self) -> SharedString {
        crate::i18n::text(self.key())
    }

    /// The name as the bar draws it: with its access key (`ファイル(F)`, the letter to be underlined while Alt is held) on Windows and Linux for a
    /// static menu; plain for a context menu (Alt+J goes round them) and on the other systems.
    pub fn display(self) -> crate::access_key::Resolved {
        let label = self.label();
        match self {
            BarMenu::Static(id) => match id.access_letter() {
                Some(letter) => crate::access_key::menu_label(&label, letter),
                None => crate::access_key::Resolved { text: label.to_string(), underline: None, key: None },
            },
            BarMenu::Context(_) => crate::access_key::Resolved { text: label.to_string(), underline: None, key: None },
        }
    }
}

/// The index of the ▾ (the menus that do not fit) among the bar's menus, for `open_menu_at`.
pub const OVERFLOW_IX: usize = usize::MAX;
/// The index of the title row's Draw button's menu, for `open_menu_at` (it is not a menu of the bar).
pub(crate) const DRAW_IX: usize = usize::MAX - 1;
/// The ▾ button's width (the toolbar's small triangle).
const MORE_WIDTH: f32 = 24.0;
/// Room left at the right end of the bar.
const BAR_TRAILING: f32 = 8.0;
/// The logo's height in the bar (the old `28 * 0.8 * 0.8`: it stays as it was).
const LOGO_HEIGHT_IN_BAR: f32 = 28. * 0.8 * 0.8;
/// How long a note shows in the bar, in seconds.
const NOTICE_SECONDS: u64 = 5;
/// A context menu that appears fades in this long, in milliseconds (spec 4.1).
const FADE_MS: u64 = 280;
/// The width of the thin line between the static menus and the context menus (1 and a margin of 4 each side).
const GROUP_LINE_WIDTH: f32 = 9.0;

/// The room at the bar's left: the logo's padding when the logo shows, else 8.
fn bar_leading(show_logo: bool) -> f32 {
    if show_logo { (8. + 12. - 2. * MENU_BAR_BUTTON_PADDING).max(0.) } else { 8. }
}

/// Where the parts of the bar go (`BaseEditor::bar_layout`).
pub(crate) struct BarLayout {
    show_logo: bool,
    leading: f32,
    /// The indices (into the bar's menus) that show, and those folded into the ▾, each in the bar's order.
    pub(crate) visible: Vec<usize>,
    pub(crate) hidden: Vec<usize>,
}

/// In what order a menu is folded into the ▾ when the window is too narrow (spec 4.3): first the Help menu, then the
/// static menus that are used least, then the context menus from the right; the File, Edit, Insert, View and Window
/// menus never are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fold {
    Never,
    /// Folded at this rank (smaller first).
    Rank(u32),
}

/// A menu of the bar as the layout sees it: how wide its name is (with the button's padding) and when it folds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BarSlot {
    pub width: f32,
    pub fold: Fold,
}

/// Which of the static menus are used least, in the order they fold (spec 4.3).
fn static_fold_rank(kind: ibis_formats::Kind, id: MenuId) -> Fold {
    let order: &[MenuId] = crate::format::info(kind).fold_order;
    match id {
        MenuId::Help => Fold::Rank(0),
        id => order.iter().position(|m| *m == id).map_or(Fold::Never, |i| Fold::Rank(1 + i as u32)),
    }
}

/// The slots of the bar's menus, in the bar's order (the static menus, then the context menus: these fold from the right).
fn bar_slots(menus: &[BarMenu], kind: ibis_formats::Kind, window: &Window) -> Vec<BarSlot> {
    let contexts = menus.iter().filter(|m| matches!(m, BarMenu::Context(_))).count();
    let mut seen_contexts = 0;
    menus
        .iter()
        .map(|menu| {
            match menu {
                BarMenu::Static(id) => BarSlot {
                    width: cached_bar_label_width(window, &menu.display().text, false) + 2. * MENU_BAR_BUTTON_PADDING,
                    fold: static_fold_rank(kind, *id),
                },
                BarMenu::Context(_) => {
                    let label = menu.label();
                    let first = seen_contexts == 0;
                    let rank = 1000 + (contexts - 1 - seen_contexts) as u32;
                    seen_contexts += 1;
                    BarSlot {
                        width: cached_bar_label_width(window, &label, true) + 2. * MENU_BAR_BUTTON_PADDING + if first { GROUP_LINE_WIDTH } else { 0.0 },
                        fold: Fold::Rank(rank),
                    }
                }
            }
        })
        .collect()
}

struct BarWidthEntry {
    ts_gen: u64,
    font: gpui_kit::Font,
    bold: bool,
    label: String,
    width: f32,
}

fn cached_bar_label_width(window: &Window, label: &str, bold: bool) -> f32 {
    use std::hash::{Hash, Hasher};
    let ts_gen = (std::sync::Arc::as_ptr(window.text_system()) as usize as u64)
        ^ crate::render::shape_view::fonts_generation().wrapping_mul(0xA24B_AED4_963E_E407);
    let font = crate::chrome::dropdown_list::ui_font(window);
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    ts_gen.hash(&mut hasher);
    font.hash(&mut hasher);
    bold.hash(&mut hasher);
    label.hash(&mut hasher);
    let key = hasher.finish();
    ibis_tls::thread_local! {
        static WIDTHS: std::cell::RefCell<std::collections::HashMap<u64, BarWidthEntry>> =
            std::cell::RefCell::new(std::collections::HashMap::new());
    }
    if let Some(width) = WIDTHS.with(|cache| {
        cache
            .borrow()
            .get(&key)
            .filter(|e| e.ts_gen == ts_gen && e.bold == bold && e.label == label && e.font == font)
            .map(|e| e.width)
    }) {
        return width;
    }
    let width = if bold {
        bold_label_width(window, label, 14.)
    } else {
        crate::chrome::dropdown_list::label_width(window, label, 14.)
    };
    WIDTHS.with(|cache| {
        let mut map = cache.borrow_mut();
        if map.len() >= 256 {
            map.clear();
        }
        map.insert(
            key,
            BarWidthEntry {
                ts_gen,
                font,
                bold,
                label: label.to_owned(),
                width,
            },
        );
    });
    width
}

/// How wide `label` is in the bold type of a context menu's name.
fn bold_label_width(window: &Window, label: &str, size: f32) -> f32 {
    let mut font = crate::chrome::dropdown_list::ui_font(window);
    font.weight = FontWeight::BOLD;
    let run = TextRun { len: label.len(), font, color: rgb(crate::chrome::TEXT).into(), background_color: None, underline: None, strikethrough: None };
    f32::from(window.text_system().shape_line(SharedString::from(label.to_owned()), px(size), &[run], None).width)
}

/// Which menus show and which fold into the ▾ (spec 4.3): `(visible, hidden)` as indices of `slots`, each in order.
/// The menus that can fold do so by their rank, smallest first, until what is left (and the ▾ itself, when something
/// is folded) fits in `available`. Nothing is kept: the same widths give the same answer, so widening the window
/// brings the menus back as they were.
pub(crate) fn overflow_split(slots: &[BarSlot], available: f32, more_width: f32) -> (Vec<usize>, Vec<usize>) {
    let mut hidden: Vec<usize> = Vec::new();
    loop {
        let used: f32 = slots.iter().enumerate().filter(|(i, _)| !hidden.contains(i)).map(|(_, s)| s.width).sum::<f32>() + if hidden.is_empty() { 0.0 } else { more_width };
        if used <= available {
            break;
        }
        let next = slots
            .iter()
            .enumerate()
            .filter(|(i, s)| !hidden.contains(i) && matches!(s.fold, Fold::Rank(_)))
            .min_by_key(|(_, s)| match s.fold {
                Fold::Rank(r) => r,
                Fold::Never => u32::MAX,
            })
            .map(|(i, _)| i);
        let Some(next) = next else { break };
        hidden.push(next);
    }
    hidden.sort_unstable();
    let visible = (0..slots.len()).filter(|i| !hidden.contains(i)).collect();
    (visible, hidden)
}

impl BaseEditor {
    /// How tall a menu may be in this window.
    pub(crate) fn menu_room(window: &Window, at_bottom: bool) -> f32 {
        // (K0148 item 4: the room is the safe area's inside.)
        let safe = crate::safe_area::current();
        if at_bottom {
            // The menu rises from the bar at the bottom: above it are the toolbar's and the menu bar's rows below it, and the title row above.
            return f32::from(window.viewport_size().height) - safe[1] - safe[3] - crate::safe_area::keyboard_cover() - menu_bar_height() - (crate::chrome::toolbar_row_height() + 8.0) - (ibis_office_base::touch_mode::control_size(36.0) + 8.0) - WINDOW_MARGIN;
        }
        // (The margin at the bottom is `popup_margins`'s. The menu begins `MENU_TOP_GAP` below the bar.)
        f32::from(window.viewport_size().height) - safe[1] - safe[3] - crate::safe_area::keyboard_cover() - bar_bottom() - MENU_TOP_GAP - MENU_PADDING / 2.0
    }

    /// How tall a submenu opened from a row inside a menu may be in this window (#136).
    /// Submenus open below their parent row (e.g., row 8 in `ツール > 変更履歴の記録`),
    /// so we reserve room for the parent row offset so the submenu never overflows the bottom of the window.
    pub fn submenu_room(window: &Window) -> f32 {
        let safe = crate::safe_area::current();
        Self::submenu_room_for_viewport(f32::from(window.viewport_size().height) - safe[1] - safe[3] - crate::safe_area::keyboard_cover())
    }

    pub(crate) fn submenu_room_for_viewport(viewport_h: f32) -> f32 {
        // (A margin at the top and the bottom: a submenu, a context menu or a list of the title row starts where its row or button is, not at the window's top, and some
        // are placed without `popup_margins` (the submenus of `gpui_kit`'s popup menu); kept inside the window whatever its start.)
        (viewport_h - 2.0 * WINDOW_MARGIN).max(item_height() + MENU_PADDING)
    }

    /// Open menu `ix` of the bar (the static menus, then the context menus), closing the one that is open. `OVERFLOW_IX` is
    /// the ▾, whose menu lists the menus that do not fit as submenus.
    pub fn open_menu_at(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        // K0140 / K0168: the focus goes to the menu; complete any active IME composition first (a command of the menu then acts on it).
        self.commit_composition(window, cx);
        crate::text_field_registry::commit_focused_composition(window, cx);
        let items = self.bar_items();
        let (menu, entries) = if ix == DRAW_IX {
            (None, self.title_menu_entries(TitleMenu::Draw))
        } else if ix == OVERFLOW_IX {
            let (_, hidden) = self.bar_split(&items, window);
            let entries: Vec<MenuEntry> = hidden
                .into_iter()
                .filter_map(|i| items.get(i))
                .map(|(menu, entries)| MenuEntry::Submenu(Submenu { id: menu.key(), icon: None, label: menu.key().into(), items: entries.clone(), access: Some(menu.display()).filter(|d| d.key.is_some()) }))
                .collect();
            if entries.is_empty() {
                return;
            }
            (None, entries)
        } else {
            let Some((menu, entries)) = items.into_iter().nth(ix) else {
                return;
            };
            (Some(menu), entries)
        };
        // The lines' access keys (Windows and Linux): the menu's own level, which `fill_menu` is not asked to make.
        let mut entries = crate::menu_tiles::group_tiles(entries);
        let max_popup_width = fitted_menu_width(crate::chrome::MENU_ITEM_MAX_WIDTH, f32::from(window.viewport_size().width));
        crate::menu_tiles::layout_tile_rows(&mut entries, Some(window), max_popup_width);
        crate::chrome::assign_access_keys(&mut entries);
        self.sync_shortcut_display_context(window);
        let width = fitted_menu_width(menu_width_for_entries_in(window, &entries).max(MENU_WIDTH), f32::from(window.viewport_size().width));
        // A menu of the bar hangs from the left of its name; the Draw button's follows the one rule of the drop-down buttons.
        let anchor = if ix == DRAW_IX {
            self.draw_button_bounds.get().map_or(Anchor::TopRight, |b| crate::chrome::dropdown_list::below_button(b, px(width), window.viewport_size()).1)
        } else if crate::narrow_layout::bars_at_bottom(self, window) {
            // The bar is at the window's bottom (a narrow window of a touch device, K0061, K0077): the menu rises from its name.
            Anchor::BottomLeft
        } else {
            Anchor::TopLeft
        };
        // The same scrolling state, ▲▼ rows, wheel and scroll bar as a submenu's; only the room differs.
        let scroll = Rc::new(std::cell::RefCell::new(MenuScroll {
            entries: Rc::new(entries),
            start: 0,
            width,
            editor: cx.entity().downgrade(),
            popup: WeakEntity::new_invalid(),
            room: MenuRoom::BelowBar,
            at_bottom: crate::narrow_layout::bars_at_bottom(self, window),
            bars: Default::default(),
            scrollbar: Default::default(),
            scroll_task: None,
            handle: ScrollHandle::new(),
        }));
        let built = scroll.clone();
        let popup = PopupMenu::build(window, cx, move |menu, window, cx| {
            built.borrow_mut().popup = cx.entity().downgrade();
            fill_menu_window(menu, &built, window, cx)
        });
        popup.focus_handle(cx).focus(window, cx);
        let dismiss = cx.subscribe_in(&popup, window, |this, popup, _: &DismissEvent, window, cx| {
            this.open_menu = None;
            this.menu_dismissed_from_bar(popup.read(cx).dismissed_by_cancel(), cx);
            this.menu_dismissed_at = Some(window.mouse_position());
            this.focus_back_after_menu(popup.read(cx).focus_handle(cx), window, cx);
            cx.notify();
        });
        self.open_menu = Some(OpenMenu { ix, anchor, menu, scroll, popup, _dismiss: dismiss });
        cx.notify();
    }

    /// The menus of the bar in the order of `open_menu_at`'s index: the static menus, then the context menus of the
    /// selection.
    pub fn bar_items(&self) -> Vec<(BarMenu, Vec<MenuEntry>)> {
        // The start window (no file open) has the menus of `start_menu.rs`.
        if !self.has_document {
            return self.start_menus().into_iter().map(|(id, entries)| (BarMenu::Static(id), entries)).collect();
        }
        let bar = self.menu_bar_all();
        let mut items: Vec<(BarMenu, Vec<MenuEntry>)> = bar.statics.menus.into_iter().map(|(id, entries)| (BarMenu::Static(id), entries)).collect();
        items.extend(bar.contexts.into_iter().map(|(id, entries)| (BarMenu::Context(id), entries)));
        items
    }

    /// The bar's menu IDs without constructing full menu entry trees and command handlers.
    // limit-ok: sized by data already in memory (the input's own length), not by a number read from a file
    pub(crate) fn bar_menu_ids(&self) -> Vec<BarMenu> {
        if !self.has_document {
            return self.start_menus().into_iter().map(|(id, _)| BarMenu::Static(id)).collect();
        }
        let specs = crate::menu_layout::bar_specs(self.kind(), self.document_bar_slots());
        let mut menus = Vec::with_capacity(specs.len() + self.bar_contexts.len());
        for (spec, _, _) in specs {
            menus.push(BarMenu::Static(spec.id));
        }
        for &context in &self.bar_contexts {
            menus.push(BarMenu::Context(context));
        }
        menus
    }

    /// Which menus of `items` show in the bar and which are folded into the ▾ at this window's width.
    fn bar_split(&self, items: &[(BarMenu, Vec<MenuEntry>)], window: &Window) -> (Vec<usize>, Vec<usize>) {
        let layout = self.bar_layout(items, window);
        (layout.visible, layout.hidden)
    }

    /// A menu closed: the editor takes the keyboard back, unless the item's own handler moved it to something else
    /// (the sheet tab's name field of 編集 > シート > シートの名前を変更... (#174), a dialog's field): taking it
    /// back then would leave that field open but out of reach of the keys.
    pub fn focus_back_after_menu(&self, popup: FocusHandle, window: &mut Window, cx: &mut Context<Self>) {
        let moved_away = window.focused(cx).is_some_and(|h| h != popup && h != self.focus_handle && !popup.contains_focused(window, cx));
        if !moved_away {
            self.focus_handle.focus(window, cx);
        }
    }

    /// Close a context menu that is open when its target is gone, and tell why (spec 4.3); another open menu stays open
    /// when the context menus come and go. Called once a frame, before the bar is drawn.
    pub(crate) fn sync_context_menus(&mut self, cx: &mut Context<Self>) {
        let now = crate::menu_context::visible_contexts(&self.context_state());
        let previous = std::mem::replace(&mut self.bar_contexts, now.clone());
        if let Some(BarMenu::Context(open)) = self.open_menu.as_ref().and_then(|o| o.menu)
            && !now.contains(&open)
        {
            self.open_menu = None;
            let _ = previous;
            self.say_in_bar(crate::i18n::text("menu.context.gone"), cx);
            cx.notify();
        }
    }

    /// Show `text` in the bar for a few seconds.
    pub(crate) fn say_in_bar(&mut self, text: SharedString, cx: &mut Context<Self>) {
        self.menu_notice = Some(text);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(NOTICE_SECONDS)).await;
            this.update(cx, |this, cx| {
                this.menu_notice = None;
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn close_menu(&mut self, cx: &mut Context<Self>) {
        self.open_menu = None;
        cx.notify();
    }

    /// Show the menu's lines from `start` (moved into the possible range).
    // limit-ok: not a call of itself: calls the free function of the same name
    pub fn scroll_menu_to(&mut self, start: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(scroll) = self.open_menu.as_ref().map(|open| open.scroll.clone()) else {
            return;
        };
        if scroll_menu_to(&scroll, start, window, cx) {
            cx.notify();
        }
    }

    /// The menu bar: the static menus, a thin line and the context menus of the selection (coloured), then the ▾ that holds
    /// the menus that do not fit (right after the last one that does). The Help menu is in the row like the others
    /// (the first to be folded into the ▾).
    pub(crate) fn render_menu_bar(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let menus = self.bar_menu_ids();
        let layout = self.bar_layout_menus(&menus, window);
        let open_ix = self.open_menu.as_ref().map(|o| o.ix);
        let logo_height = LOGO_HEIGHT_IN_BAR;
        let dark = crate::palette::is_dark();
        // The Help menu stands with the others, at the left (the user's decision, 2026-11-08); it is still the first folded into the ▾.
        let main: Vec<usize> = layout.visible.clone();
        let help: Option<usize> = None;
        let first_context = main.iter().copied().find(|i| matches!(menus[*i], BarMenu::Context(_)));
        let kind = self.kind();
        let one = |cx: &mut Context<Self>, ix: usize| -> AnyElement {
            let menu = menus[ix];
            let selected = open_ix == Some(ix);
            let id_key = menu.key();
            let tone = matches!(menu, BarMenu::Context(_)).then(|| context_tone(kind, dark));
            let button = menu_bar_button_unobserved(SharedString::from(format!("menu-button-{id_key}")));
            let display = menu.display();
            let focused = self.bar_keys.focus == Some(ix);
            let shown_keys = display.key.is_some() && ((self.bar_keys.alt_held && !self.bar_keys.alt_with_ctrl) || self.bar_keys.focus.is_some());
            let menu_label = menu.label();
            let button = match tone {
                None if display.key.is_some() => {
                    // The key's letter is underlined only while Alt is held or the bar has the focus (F10).
                    let resolved = if shown_keys { display.clone() } else { crate::access_key::Resolved { underline: None, ..display.clone() } };
                    button.child(div().text_size(px(14.)).child(crate::access_key::label_element(&resolved)))
                }
                None => button.label(menu_label.clone()).text_size(px(14.)),
                Some(tone) => button.child(div().text_size(px(14.)).font_weight(FontWeight::BOLD).text_color(crate::palette::doc(tone.fg)).child(menu_label.clone())),
            };
            let button = button
                .accessibility_label(menu_label)
                .accessibility_id(SharedString::from(format!("menu-button-{id_key}")))
                .selected(selected || focused)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        // Stop propagation to avoid dragging the window.
                        window.prevent_default();
                        cx.stop_propagation();
                        // The press that closed the menu (a press outside it
                        // closes it before this runs) does not open it again.
                        let pressed_to_close = this.menu_dismissed_at.take().is_some_and(|p| p == event.position);
                        if selected || pressed_to_close {
                            this.close_menu(cx);
                        } else {
                            this.open_menu_at(ix, window, cx);
                        }
                    }),
                );
            let name = div()
                .id(SharedString::from(format!("menu-{id_key}")))
                .relative()
                // With fingers a heading is at least a finger wide: the box round the button has the width the button is stretched to (a button's own min width does not widen its parent).
                .min_w(px(ibis_office_base::touch_mode::control_size(0.)))
                .child(match tone {
                    Some(tone) => {
                        let mut bg: Hsla = crate::palette::doc(tone.bg).into();
                        bg.a = tone.bg_alpha;
                        div().rounded(px(MENU_BAR_BUTTON_RADIUS)).bg(bg).child(button).into_any_element()
                    }
                    None => button.into_any_element(),
                })
                // While a menu is open, the pointer on another menu's name opens that one.
                .on_hover(cx.listener(move |this, hovered: &bool, window, cx| {
                    if *hovered && this.open_menu.as_ref().is_some_and(|o| o.menu != Some(menu)) {
                        this.open_menu_at(ix, window, cx);
                    }
                }))
                .when(selected, |d| d.child(self.render_open_menu()));
            // The scenario tests measure the heading by its box (see `menu_bar_button_unobserved`).
            #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
            let name = crate::scenario::button_probe::observe_control(name, SharedString::from(format!("menu-button-{id_key}")).into());
            // A context menu that appears fades in (not with the system's reduced motion).
            match tone {
                Some(_) if !cx.reduce_motion() => name
                    .with_animation(SharedString::from(format!("menu-fade-{id_key}")), Animation::new(std::time::Duration::from_millis(FADE_MS)), |d, t| d.opacity(t))
                    .into_any_element(),
                _ => name.into_any_element(),
            }
        };
        let overflow_open = open_ix == Some(OVERFLOW_IX);
        let muted: Hsla = rgb(crate::chrome::TEXT_SECONDARY).into();
        let scrolls = self.bars_scroll(window);
        let bar = h_flex()
            .relative()
            .h(px(menu_bar_height()))
            .flex_shrink_0()
            .pl(px(layout.leading))
            .items_center()
            .bg(rgb(APP_BG))
            .when(layout.show_logo, |bar| {
                bar.child(div().relative().child({
                    // The logo opens the start window: a modal dialog leaves it available (`dialog_allows_pointer`).
                    let bounds = self.logo_bounds.clone();
                    crate::editor::bounds_observer(move |b, _, _| bounds.set(Some(b)))
                }).child({
                    let logo = menu_bar_button("editor-app-logo".into()).child(crate::chrome::brand_logo("editor-app-logo-image", logo_height, false));
                    // With a host (ibisWorks) the logo opens the start view the host gave (`startUrl`) in a new tab; a host without one
                    // has a logo that does nothing (no cursor, no tooltip). K0037.
                    if crate::host::is_connected() {
                        match crate::host::options().start_url {
                            Some(url) => logo.cursor_pointer().tooltip(crate::i18n::text("shell.start-window")).on_click(cx.listener(move |_, _, _, cx| crate::external::open_url(&url, cx))).into_any_element(),
                            // No start view: the logo is only a picture, not a button (no highlight under the pointer, no click; K0037).
                            None => div().h(px(menu_bar_button_height())).px(px(MENU_BAR_BUTTON_PADDING)).flex().items_center().child(crate::chrome::brand_logo("editor-app-logo-image", logo_height, false)).into_any_element(),
                        }
                    } else {
                        #[cfg(not(target_arch = "wasm32"))]
                        let logo = logo.cursor_pointer().tooltip(crate::i18n::text("shell.start-window")).on_click(cx.listener(|_, _, _, cx| crate::app::show_start_window(cx)));
                        // The Web version has one editor in a page: the start view is this page in another tab (K0016).
                        #[cfg(target_arch = "wasm32")]
                        let logo = logo.cursor_pointer().tooltip(crate::i18n::text("shell.start-window")).on_click(cx.listener(|_, _, _, _| crate::web::open_in_new_tab("")));
                        logo.into_any_element()
                    }
                }))
            })
            .children(main.iter().copied().flat_map(|ix| {
                let mut parts: Vec<AnyElement> = Vec::new();
                if Some(ix) == first_context {
                    parts.push(div().w(px(1.)).h(px(16.)).mx(px(4.)).bg(crate::palette::shade(0.0, 0.15)).into_any_element());
                }
                parts.push(one(cx, ix));
                parts
            }).collect::<Vec<_>>())
            .when(!layout.hidden.is_empty(), |bar| {
                bar.child(
                    div().id("menu-overflow").relative().child(
                        menu_bar_button("menu-button-overflow".into())
                            .w(px(MORE_WIDTH))
                            .px(px(0.))
                            // iconbtn-ok: menu bar overflow trigger using menu_bar_button
                            .child(crate::chrome::icon("arrow_drop_down", 16.0, rgb(crate::chrome::TEXT).into()))
                            .tooltip(crate::i18n::text("menu.overflow"))
                            .selected(overflow_open)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                    let pressed_to_close = this.menu_dismissed_at.take().is_some_and(|p| p == event.position);
                                    if overflow_open || pressed_to_close {
                                        this.close_menu(cx);
                                    } else {
                                        this.open_menu_at(OVERFLOW_IX, window, cx);
                                    }
                                }),
                            ),
                    )
                    .when(overflow_open, |d| d.child(self.render_open_menu())),
                )
            })
            .child(div().flex_1())
            .when_some(self.menu_notice.clone(), |bar, text| bar.child(div().px(px(8.)).text_size(px(12.)).text_color(muted).child(text)))
            .when_some(help, |bar, ix| bar.child(one(cx, ix)))
            .child(div().w(px(BAR_TRAILING)));
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        let bar = bar.child(crate::scenario::button_probe::probe_child("menu-bar"));
        if !scrolls {
            return bar.into_any_element();
        }
        // A touch device's narrow window: the bar scrolls sideways by a swipe (no scroll bar), with a shadow at each end with more to show.
        let scroll = self.menu_bar_scroll.clone();
        div()
            .relative()
            .w_full()
            .h(px(menu_bar_height()))
            .flex_shrink_0()
            .overflow_hidden()
            .bg(rgb(APP_BG))
            // The swipe stretches past an end and springs back, as `UIScrollView` does (K0065, `gpui-base`'s `ScrollBounce`).
            .child(gpui_kit::base::ScrollBounce::new("menu-bar-bounce", &scroll, div().id("menu-bar-scroll").flex().size_full().overflow_x_scroll().no_bounce().track_scroll(&scroll).child(bar.flex_none().min_w_full())).axis(Axis::Horizontal).enabled(true).touch_only())
            .child(crate::narrow_layout::edge_shadows(&scroll))
            .into_any_element()
    }

    /// Where the bar's parts go at this window's width: whether the logo shows, the room at its left, and which menus of
    /// `items` show and which are folded into the ▾.
    pub(crate) fn bar_layout(&self, items: &[(BarMenu, Vec<MenuEntry>)], window: &Window) -> BarLayout {
        let menus: Vec<BarMenu> = items.iter().map(|(m, _)| *m).collect();
        self.bar_layout_menus(&menus, window)
    }

    pub(crate) fn bar_layout_menus(&self, menus: &[BarMenu], window: &Window) -> BarLayout {
        let slots = bar_slots(menus, self.kind(), window);
        let viewport = f32::from(window.viewport_size().width);
        let total: f32 = slots.iter().map(|s| s.width).sum();
        let logo_width = LOGO_HEIGHT_IN_BAR * crate::chrome::LOGO_ASPECT + 2.0 * MENU_BAR_BUTTON_PADDING;
        let show_logo = viewport >= 8. + total + 16. + LOGO_HEIGHT_IN_BAR * crate::chrome::LOGO_ASPECT + 12.;
        let leading = bar_leading(show_logo);
        let available = viewport - leading - if show_logo { logo_width } else { 0.0 } - BAR_TRAILING;
        // A touch device's narrow window scrolls the bar sideways: nothing is folded into the ▾ (K0061).
        let (visible, hidden) = if self.bars_scroll(window) { ((0..slots.len()).collect(), Vec::new()) } else { overflow_split(&slots, available, MORE_WIDTH) };
        BarLayout { show_logo, leading, visible, hidden }
    }

    /// The Draw button of the title row: a round icon button that opens the Ink panel (the same on the three screens; K0004).
    pub(crate) fn render_draw_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let open = self.open_menu.as_ref().is_some_and(|o| o.ix == DRAW_IX);
        let ink_open = crate::format::with_format!(self, ink_panel_open(self));
        let bounds = self.draw_button_bounds.clone();
        let anchor = self.open_menu.as_ref().map_or(Anchor::TopRight, |o| o.anchor);
        let draw_tip = crate::i18n::text(if ink_open { "_shell.hide-ink-panel" } else { "_shell.show-ink-panel" });
        let button = div()
            .id("title-draw")
            .role(gpui_kit::Role::Button)
            .aria_label(draw_tip.clone())
            .accessibility_id("title-draw")
            .relative()
            .size(px(crate::chrome::title_button_width()))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .hover(|s| s.bg(crate::palette::shade(0.27, 0.08)))
            .when(open, |d| d.bg(crate::palette::shade(0.27, 0.08)))
            // Filled while the Ink panel is open (as the comments button is while its panel is).
            // iconbtn-ok: titlebar ink toggle switches filled/outlined icon and opens dropdown on mouse_down
            .child(if ink_open { Icon::new(Material::fill("draw")).size(px(20.)).text_color(rgb(crate::chrome::ICON)).into_any_element() } else { crate::chrome::icon("draw", 20.0, rgb(crate::chrome::ICON).into()).into_any_element() })
            .child(crate::editor::bounds_observer(move |b, _, _| bounds.set(Some(b))))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    // The press that closed the menu (a press outside it closes it first) does not open it again.
                    let pressed_to_close = this.menu_dismissed_at.take().is_some_and(|p| p == event.position);
                    if this.dialog_is_modal() {
                        return;
                    }
                    if open || pressed_to_close {
                        this.close_menu(cx);
                    } else if ink_open {
                        // Pressed while the Ink panel is open: it closes (the user, K0004, 2026-11-13).
                        crate::format::with_format!(this, close_ink_panel(this, cx));
                    } else {
                        // The button opens the Ink panel (the user, K0004, 2026-11-12); the Draw menu is the menu bar's.
                        this.close_menu(cx);
                        this.open_ink_panel_from_title(window, cx);
                    }
                }),
            )
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(crate::i18n::text(if ink_open { "_shell.hide-ink-panel" } else { "_shell.show-ink-panel" })).build(window, cx))
            .when(open, |d| {
                let corner = div().absolute().top(px(32.));
                d.child(if anchor == Anchor::TopLeft { corner.left_0() } else { corner.right_0() }.child(self.render_open_menu()))
            });
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        let button = crate::scenario::button_probe::observe_control(button, "title-draw".into());
        button.into_any_element()
    }

    /// The popup of the open menu below its name. Everything inside it (▲▼ rows, wheel, scroll bar) is the
    /// submenus' too (`MenuScroll`).
    pub(crate) fn render_open_menu(&self) -> impl IntoElement {
        let open = self.open_menu.as_ref().expect("a menu is open");
        deferred(
            anchored()
                .anchor(open.anchor)
                // (K0148 item 3: a menu that rises from the bar at the bottom ends where the bar begins: the anchor is the bottom of the button, the menu is lifted by its
                // height. A menu below the bar begins `MENU_TOP_GAP` under it. An offset of the anchored element, not of its child: the window's edges are kept by what is
                // painted, #459.)
                .offset(if matches!(open.anchor, Anchor::BottomLeft | Anchor::BottomRight) { point(px(0.), px(-menu_bar_button_height())) } else { point(px(0.), px(MENU_TOP_GAP)) })
                .snap_to_window_with_margin(popup_margins())
                .child(
                div()
                    .occlude()
                    .relative()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_up(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .child(open.popup.clone()),
            ),
        )
        .with_priority(gpui_kit::base::POPUP_PRIORITY)
    }
}

/// Height of a menu bar item's hover/selected rounded rectangle.
pub const MENU_BAR_BUTTON_HEIGHT: f32 = 24.;
/// The height of the menu bar's row now (K0153 item 2: 28 with a mouse, 40 with fingers: the row is as tall as its buttons).
pub fn menu_bar_height() -> f32 {
    ibis_office_base::touch_mode::menu_bar_height(28.0)
}
/// The height of the menu bar's button now (K0113 D).
pub fn menu_bar_button_height() -> f32 {
    // With fingers the button fills the row (K0153 item 2: its pressed part is the row's 40); with a mouse it is 24 in a row of 28.
    if ibis_office_base::touch_mode::now() { menu_bar_height() } else { MENU_BAR_BUTTON_HEIGHT }
}
/// Horizontal padding inside a menu bar item (the label or the logo).
pub(crate) const MENU_BAR_BUTTON_PADDING: f32 = 8.;
/// Corner radius of a menu bar item's hover/selected rectangle.
pub(crate) const MENU_BAR_BUTTON_RADIUS: f32 = 4.;
/// One menu bar item: the menus and the ibisOffice logo share its shape, hover and selected colours.
pub(crate) fn menu_bar_button(id: SharedString) -> Button {
    let button = menu_bar_button_unobserved(id.clone());
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let button = crate::scenario::button_probe::observe(button, id.into());
    button
}

/// The menu bar item without the scenario tests' probe. A button's probe measures the inside of the button (its content, less the padding); a menu's heading is measured where it is drawn, by its box
/// (the box round it), which is what a finger meets.
fn menu_bar_button_unobserved(id: SharedString) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .h(px(menu_bar_button_height()))
        .px(px(MENU_BAR_BUTTON_PADDING))
        // With fingers a heading is at least a finger wide (K0113: 40), whatever its label's width.
        .min_w(px(ibis_office_base::touch_mode::control_size(0.)))
        .rounded(px(MENU_BAR_BUTTON_RADIUS))
}

#[cfg(test)]
mod tests {
    use super::{overflow_split, BarSlot, Fold, BaseEditor, visible};
    use crate::chrome::{MenuEntry, MenuItem};

    /// #459 (the coordinator's answer B): every menu (of the bar, a context menu, the window list, the sheet's menus) keeps to the window by `popup_margins`, the one place that
    /// says how near the window's edges a menu comes. A popup that is no menu (a panel of the sheet: the filter, the pivot table's, a comment's card, the note, the autocomplete) is
    /// named here with what it keeps.
    #[test]
    fn issue459_every_menu_keeps_to_the_window_by_popup_margins() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let panels = ["ibis-office-xlsx/src/autocomplete.rs", "ibis-office-xlsx/src/comment_card.rs", "ibis-office-xlsx/src/filter.rs", "ibis-office-xlsx/src/notes.rs", "ibis-office-xlsx/src/pivot.rs"];
        let mut bad = Vec::new();
        let mut menus = 0;
        for krate in ["ibis-office-shell", "ibis-office-xlsx", "ibis-office-docx", "ibis-office-pptx"] {
            let mut stack = vec![root.join(krate).join("src")];
            while let Some(dir) = stack.pop() {
                for entry in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{dir:?}: {e}")).flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        if path.file_name().is_some_and(|n| n != "tests") {
                            stack.push(path);
                        }
                        continue;
                    }
                    if path.extension().is_none_or(|e| e != "rs") {
                        continue;
                    }
                    let name = path.strip_prefix(&root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    // (The product's code: the tests below name it too.)
                    let product = text.split("#[cfg(test)]").next().unwrap_or_default();
                    for (n, line) in product.lines().enumerate() {
                        let code = line.split("//").next().unwrap_or("");
                        if !code.contains("snap_to_window_with_margin(") {
                            continue;
                        }
                        if code.contains("snap_to_window_with_margin(popup_margins())") || code.contains("menu_bar::popup_margins())") {
                            menus += 1;
                        } else if !panels.contains(&name.as_str()) {
                            bad.push(format!("{name}:{}: {}", n + 1, line.trim()));
                        }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "a popup keeps its own margin from the window's edges, not popup_margins:\n{}", bad.join("\n"));
        assert!(menus >= 6, "the menus that use popup_margins were found ({menus})");
    }

    #[test]
    fn submenu_room_cuts_long_track_changes_submenu_and_reaches_last_item() {
        let mut entries: Vec<MenuEntry> = Vec::new();
        for i in 0..23 {
            if i == 5 || i == 13 {
                entries.push(MenuEntry::Separator);
            }
            let id: &'static str = if i == 22 {
                "docx.track.change-user-name"
            } else {
                "docx.track.item"
            };
            entries.push(MenuItem::new(id, format!("Item {i}")).into());
        }
        assert_eq!(entries.len(), 25);

        assert!(!visible(&entries,0,BaseEditor::submenu_room_for_viewport(800.)).cut,"use the available height in a roomy window");
        let room = BaseEditor::submenu_room_for_viewport(560.0);
        let initial = visible(&entries, 0, room);
        assert!(initial.cut, "25-entry submenu in a 560px window must be scrollable (cut: true)");
        assert_eq!(initial.start, 0);
        assert!(initial.end < entries.len());

        let scrolled_to_end = visible(&entries, entries.len(), room);
        assert!(scrolled_to_end.cut);
        assert_eq!(scrolled_to_end.end, entries.len(), "Scrolling to the bottom must include the last item (docx.track.change-user-name)");
        assert!(scrolled_to_end.start > 0);
    }

    /// The menu a menu bar opens and every submenu go through one scrolling part (`MenuScroll`): one definition of
    /// each piece, so a change to one cannot leave the other behind (a second copy fails here).
    #[test]
    fn menu_and_submenu_share_one_scrolling_implementation() {
        let source = include_str!("menu_bar.rs");
        let production = &source[..source.find("#[cfg(test)]").unwrap()];
        for piece in ["struct MenuScroll", "fn menu_scroll_row(", "fn menu_hover_scroll(", "fn scroll_menu_to(state:", "fn scroll_menu_by(", "fn fill_menu_window("] {
            assert_eq!(production.matches(piece).count(), 1, "{piece}");
        }
        for old in ["struct SubmenuScroll", "fn scroll_row(", "fn fill_window(", "struct OpenMenuParts", "fn render_menu_scrollbar"] {
            assert!(!production.contains(old), "{old} is a second copy");
        }
        assert!(production.contains("menu_scrollbar::paint"), "the scroll bar is drawn by the shared part");
        assert_eq!(production.matches("menu_scrollbar::paint(").count(), 1, "and from one place");
    }

    /// The slots of a document's bar: File, Edit, Insert, Design, Review, View, Window, Help and two context menus (each 60 wide).
    fn slots() -> Vec<BarSlot> {
        let never = |w| BarSlot { width: w, fold: Fold::Never };
        let rank = |w, r| BarSlot { width: w, fold: Fold::Rank(r) };
        vec![never(60.), never(60.), never(60.), rank(60., 3), rank(60., 5), never(60.), never(60.), rank(60., 0), rank(60., 1001), rank(60., 1000)]
    }

    /// Help folds first, then the least used static menus, then the context menus from the right; the ▾ takes room too.
    #[test]
    fn menu_overflow_order() {
        let s = slots();
        let (visible, hidden) = overflow_split(&s, 1000., 24.);
        assert_eq!((visible.len(), hidden.len()), (10, 0), "room for all: nothing folded");
        // 10 menus are 600 wide. At 590 something folds, and the ▾ (24) must fit with what is left.
        let (_, hidden) = overflow_split(&s, 590., 24.);
        assert_eq!(hidden, vec![7], "Help first");
        let (_, hidden) = overflow_split(&s, 540., 24.);
        assert_eq!(hidden, vec![3, 7], "then the least used static menu (Design, rank 3, before Review, rank 5)");
        let (_, hidden) = overflow_split(&s, 480., 24.);
        assert_eq!(hidden, vec![3, 4, 7]);
        let (_, hidden) = overflow_split(&s, 400., 24.);
        assert_eq!(hidden, vec![3, 4, 7, 9], "the context menus go after the static ones, from the right (index 9 is the rightmost)");
        let (visible, hidden) = overflow_split(&s, 100., 24.);
        assert_eq!(visible, vec![0, 1, 2, 5, 6], "File, Edit, Insert, View and Window are never folded");
        assert_eq!(hidden, vec![3, 4, 7, 8, 9]);
    }

    /// The same widths give the same answer: a window made narrower and wider again shows what it showed.
    #[test]
    fn menu_overflow_restores() {
        let s = slots();
        let before = overflow_split(&s, 700., 24.);
        let _narrow = overflow_split(&s, 300., 24.);
        assert_eq!(overflow_split(&s, 700., 24.), before);
        // With nothing folded the ▾ takes no room.
        assert_eq!(overflow_split(&s, 600., 24.).1, Vec::<usize>::new());
    }

    /// The ▾ is where the last menu that is shown ends: what folds is only the menus after the ones that stay, never a gap
    /// in the middle of the always-shown ones.
    #[test]
    fn menu_overflow_hides_by_rank_only() {
        let s = slots();
        let (visible, hidden) = overflow_split(&s, 250., 24.);
        for i in &hidden {
            assert!(matches!(s[*i].fold, Fold::Rank(_)), "{i} cannot fold");
        }
        assert_eq!(visible.len() + hidden.len(), s.len());
    }
}
