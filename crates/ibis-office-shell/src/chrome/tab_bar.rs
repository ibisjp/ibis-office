// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Shared document tab bar and single tab-transfer core for desktop (`K0214`) and Web (`K0213`).
//!
//! Single implementation of:
//! - tab strip rendering and tab switching (`Q21`, `Q22`),
//! - same-window reordering, cross-window tab transfer, window-outside detach, right-click move,
//!   and D36 merge-all-windows (`Q26`..=`Q42`, `D34`, `D44`..=`D47`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Anchor, Animation, AnimationExt as _, AnyElement, AnyWindowHandle, App, Bounds, Context, Div,
    ElementId, EntityId, FontWeight, Global, Hsla, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, ParentElement as _, PathBuilder, Pixels, Point, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, Window, anchored, canvas, deferred, div, point,
    px, size,
};
use ibis_formats::Kind;

#[cfg(not(target_family = "wasm"))]
use crate::chrome::{ActionButtonKind, ActionDefinition, action_bar};
use crate::chrome::tab_strip_drag::{
    self, TAB_SLIDE_ANIMATION_MS, TabStripDrag, within_vertical_detach_band,
};
use crate::chrome::{BORDER, ICON, Material, MenuEntry, MenuItem, TEXT, TEXT_SECONDARY, apply_title_drag};
use crate::editor::BaseEditor;
use crate::i18n::text;
#[cfg(not(target_family = "wasm"))]
use crate::i18n::format as format_i18n;
use crate::menu_context::format_color;
use crate::palette::{rgb, shade};

/// Drag threshold in logical pixels before a tab press becomes a drag (`K0214` T18 / Q26).
pub(crate) const TAB_DRAG_THRESHOLD: f32 = 5.0;
const TAB_MAX_WIDTH: f32 = 200.0;
/// The least width a tab takes while every tab has room for its name (K0214). When the strip has not that room the tabs shrink below it (K0289,
/// [`fit_tab_widths`]).
const TAB_MIN_WIDTH: f32 = 92.0;
const TAB_HEIGHT: f32 = 30.0;
/// The parts of a tab (K0214): the padding on each side, the format's icon, the close button, and the room between two parts.
const TAB_PAD_X: f32 = 8.0;
const TAB_ICON: f32 = 14.0;
/// The close button's side with a mouse (18); with fingers it is as tall as the touch controls ([`tab_close`]).
const TAB_CLOSE_MOUSE: f32 = 18.0;
/// The close button's side now (K0113 D01: with fingers every control is a finger's size; 36, the touch control height, which the tab's own
/// touch height ([`TAB_HEIGHT`] through `control_height`) holds).
fn tab_close() -> f32 {
    ibis_office_base::touch_mode::control_height(TAB_CLOSE_MOUSE)
}
const TAB_PART_GAP: f32 = 5.0;
/// The selected tab's 1 px left and right borders (inside its width).
const TAB_ACTIVE_BORDER_X: f32 = 2.0;
/// K0289: a tab other than the selected one is at least its icon and its padding (30 px), as Chromium's inactive tab is at least the room of one
/// favicon (`TabStyle::GetMinimumInactiveWidth`, `chrome/browser/ui/tabs/tab_style.cc`).
const TAB_ICON_ONLY_WIDTH: f32 = 2.0 * TAB_PAD_X + TAB_ICON;
/// K0289: the selected tab keeps its close button (36 px with its borders), as Chromium's active tab does (`TabStyle::GetMinimumActiveWidth`:
/// "Active tabs must always show a close button, and thus have a larger minimum size than inactive tabs").
fn tab_active_min_width() -> f32 {
    2.0 * TAB_PAD_X + tab_close() + TAB_ACTIVE_BORDER_X
}
/// K0289: below this width of its contents (the tab less its padding) a tab other than the selected one hides its close button: Chromium's
/// `Tab::kMinimumContentsWidthForCloseButtons` (68) and, for touch, `kTouchMinimumContentsWidthForCloseButtons` (100)
/// (`chrome/browser/ui/views/tabs/tab.h`: "Any smaller and they're too easy to hit on accident").
const TAB_CLOSE_MIN_CONTENTS: f32 = 68.0;
const TAB_TOUCH_CLOSE_MIN_CONTENTS: f32 = 100.0;
/// The room before the `+` and between it and the `▼` (K0214 D32); the tabs' room leaves them out (K0289).
const NEW_CONTROLS_PAD_L: f32 = 2.0;
const NEW_CONTROLS_GAP: f32 = 1.0;
/// The least room the drag area at the right of the `+` keeps in a window of tabs (K0214).
const TAB_DRAG_SPACER_MIN: f32 = 16.0;

/// K0289: the widths of the tabs (each the tab's outer width) in `room` (the strip's width less its padding and the gaps between tabs), as
/// Chromium's tab strip does: while every tab's own width (`natural`, at most [`TAB_MAX_WIDTH`]) fits, each has it; when they do not, the widest
/// are cut to one width (the narrower keep theirs) so that they fit, down to the icon ([`TAB_ICON_ONLY_WIDTH`]) and, for the selected one,
/// its close button ([`tab_active_min_width`]). When even those do not fit, every tab is at its least and the strip scrolls.
/// The cut width is a whole pixel, so that the tabs laid out side by side never pass `room` by a rounding.
pub(crate) fn fit_tab_widths(natural: &[f32], active: usize, room: f32) -> Vec<f32> {
    let least = |i: usize| if i == active { tab_active_min_width() } else { TAB_ICON_ONLY_WIDTH };
    let at = |cap: f32| natural.iter().enumerate().map(|(i, &n)| n.min(cap).max(least(i))).collect::<Vec<_>>();
    let total = |cap: f32| at(cap).iter().sum::<f32>();
    if natural.iter().sum::<f32>() <= room {
        return natural.to_vec();
    }
    let widest = natural.iter().copied().fold(0.0, f32::max);
    // `total` grows with the cap: the widest whole cap that fits.
    let (mut lo, mut hi) = (0.0f32, widest.ceil());
    if total(lo) > room {
        return at(lo);
    }
    while hi - lo > 1.0 {
        let mid = lo + ((hi - lo) * 0.5).floor();
        if total(mid) <= room { lo = mid } else { hi = mid }
    }
    at(lo)
}

/// Which parts a tab shows (K0289, [`tab_parts`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TabParts {
    pub icon: bool,
    pub name: bool,
    pub close: bool,
}

/// K0289: which parts a tab of `width` shows, as Chromium's `Tab::UpdateIconVisibility` decides: the selected tab keeps its close button and
/// shows its icon when that fits beside it; another tab shows its icon, then its close button only when its contents are at least
/// [`TAB_CLOSE_MIN_CONTENTS`]. The name takes what is left, and shows only when that is at least the width of its "…" (`ellipsis`: a name
/// narrower than that shows not even the ellipsis whole). `dirty` is the room of the unsaved mark (its gap and its ●) or 0.
pub(crate) fn tab_parts(width: f32, active: bool, dirty: f32, ellipsis: f32, touch: bool) -> TabParts {
    let contents = width - 2.0 * TAB_PAD_X - if active { TAB_ACTIVE_BORDER_X } else { 0.0 };
    let mut left = contents;
    let (icon, close);
    if active {
        close = true;
        left -= tab_close();
        icon = left >= TAB_ICON + TAB_PART_GAP;
        if icon {
            left -= TAB_ICON + TAB_PART_GAP;
        }
    } else {
        // (Chromium shows the icon clipped when nothing fits: a tab is never empty.)
        icon = true;
        left -= TAB_ICON;
        let least = if touch { TAB_TOUCH_CLOSE_MIN_CONTENTS } else { TAB_CLOSE_MIN_CONTENTS };
        close = contents >= least && left >= TAB_PART_GAP + tab_close();
        if close {
            left -= TAB_PART_GAP + tab_close();
        }
    }
    let name = left - TAB_PART_GAP - dirty >= ellipsis.max(1.0);
    TabParts { icon, name, close }
}
/// Inter-tab horizontal gap in logical pixels.
const TAB_GAP: f32 = 2.0;
/// Radius (logical px) for the active tab's top rounded corners and bottom concave R flares (`K0257` D4).
pub const TAB_CORNER_RADIUS: f32 = 6.0;

fn tab_height() -> f32 {
    ibis_office_base::touch_mode::control_height(TAB_HEIGHT)
}
/// Vertical slack (logical px) when targeting another window's tab bar (`K0214` T19).
#[cfg(not(target_family = "wasm"))]
const OTHER_STRIP_PAD_Y: f32 = 18.0;

/// Current drop classification while dragging a tab (`K0214` D34 / D44 / D46 / Q36 / Q39).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabDragDestination {
    /// Reordering inside the source window's own tab bar.
    SameWindow { target: usize },
    /// Hovering another ibisOffice window's tab bar to insert at `insert_index` (`0..=other_len`).
    OtherWindow {
        target_window: AnyWindowHandle,
        target_entity: EntityId,
        insert_index: usize,
    },
    /// Outside any ibisOffice tab bar: detaches to a new window (or moves a 1-tab window on desktop; reverts on Web).
    Detach,
}

/// Cross-window global state for an active tab drag so target windows can render insertion markers
/// without `thread_local!` (`window_state_rule` compliant; `K0214` D46 / Q36).
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub(crate) struct ActiveTabDrag {
    pub source_entity: EntityId,
    pub source_window: AnyWindowHandle,
    pub from: usize,
    pub document_id: u64,
    pub label: SharedString,
    pub kind: Kind,
    pub dirty: bool,
    pub tab_count_in_source: usize,
    pub grab_offset: Point<Pixels>,
    pub local_pos: Point<Pixels>,
    pub screen_pos: Point<Pixels>,
    pub destination: TabDragDestination,
}

#[derive(Default)]
pub(crate) struct ActiveTabDragGlobal(pub(crate) Option<ActiveTabDrag>);
impl Global for ActiveTabDragGlobal {}

/// In-progress tab drag tracked on the source `BaseEditor`, delegating horizontal reorder and
/// slide animation state to the shared [`TabStripDrag<u64>`] (`K0257` D1–D3).
#[derive(Clone, Debug)]
pub(crate) struct TabDragState {
    pub from: usize,
    pub document_id: u64,
    pub start_pos: Point<Pixels>,
    pub current_pos: Point<Pixels>,
    pub screen_pos: Point<Pixels>,
    pub grab_offset: Point<Pixels>,
    pub dragging: bool,
    pub destination: TabDragDestination,
    /// Shared strip-drag state machine (`1/3` swap threshold, `order`, `starts`, `generation`).
    pub strip: TabStripDrag<u64>,
    /// Fixed window-coordinate top Y of the tab inside the title bar for horizontal clamping (`K0257` D3).
    pub tab_top: f32,
}

/// Read-only snapshot of an active tab drag for verification and diagnostics (`K0257` T09–T11).
#[derive(Clone, Debug)]
pub struct TabDragSnapshot {
    pub document_id: u64,
    pub dragging: bool,
    pub destination: TabDragDestination,
    pub order: Vec<u64>,
    pub generation: usize,
    pub dragged_left: f32,
    pub tab_top: f32,
    pub preview_origin: (f32, f32),
    pub in_strip_visual: bool,
}

/// Inspect the current document tab drag state on `editor` (read-only).
pub fn tab_drag_snapshot(editor: &BaseEditor, window: &Window) -> Option<TabDragSnapshot> {
    let drag = editor.tab_drag.as_ref()?;
    Some(TabDragSnapshot {
        document_id: drag.document_id,
        dragging: drag.dragging,
        destination: drag.destination,
        order: drag.strip.order.clone(),
        generation: drag.strip.generation,
        dragged_left: drag.strip.dragged_left(),
        tab_top: drag.tab_top,
        preview_origin: preview_origin(drag, window),
        in_strip_visual: is_in_strip_visual(drag.destination),
    })
}

/// Whether the drag preview stays horizontally constrained inside the title-bar strip (`K0257` D3).
/// On Web (`wasm32`) and single-window mobile, the tab never detaches visually into a free card.
fn is_in_strip_visual(destination: TabDragDestination) -> bool {
    if cfg!(target_family = "wasm") || crate::mobile_os::is_single_window() {
        return true;
    }
    matches!(destination, TabDragDestination::SameWindow { .. })
}

/// Compute the top-left origin of the tab drag preview overlay (`render_tab_drag_preview`).
fn preview_origin(drag: &TabDragState, window: &Window) -> (f32, f32) {
    if is_in_strip_visual(drag.destination) {
        (drag.strip.dragged_left() - TAB_CORNER_RADIUS, drag.tab_top)
    } else {
        let vp = window.viewport_size();
        let x = f32::from(drag.current_pos.x - drag.grab_offset.x)
            .clamp(4.0, (f32::from(vp.width) - 180.0).max(4.0));
        let y = f32::from(drag.current_pos.y - drag.grab_offset.y)
            .clamp(4.0, (f32::from(vp.height) - 44.0).max(4.0));
        (x, y)
    }
}

/// Deferred cross-window transfer awaiting confirmation because the source window has only 1 tab
/// and holds a pending AI proposal (`K0214` D45 / Q35).
#[cfg(not(target_family = "wasm"))]
#[derive(Clone, Copy, Debug)]
pub(crate) struct PendingTabTransfer {
    pub document_id: u64,
    pub target_window: AnyWindowHandle,
    pub target_entity: EntityId,
    pub insert_index: Option<usize>,
}

/// Result of attempting to transfer a tab into another window (`K0214` D34 / D45 / Q41).
#[cfg(not(target_family = "wasm"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferOutcome {
    Moved,
    NeedsConfirm,
    Rejected,
}

/// Result of finishing a tab drag on pointer-up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabDragFinish {
    None,
    Reordered,
    Transferred,
    NeedsConfirm,
    Detached,
    MovedWindow,
    Reverted,
}

/// Shared tab switching entry point (`K0214` Q22: single place called by desktop and Web tab bars).
pub(crate) fn switch_document_tab(
    editor: &mut BaseEditor,
    index: usize,
    window: &mut Window,
    cx: &mut Context<BaseEditor>,
) {
    editor.select_tab(index, window, cx);
}

/// Shared tab reordering entry point (`K0214` T6 / Q10 / Q26 / Q41: called by drag reorder and context menu).
pub(crate) fn move_document_tab(
    editor: &mut BaseEditor,
    from: usize,
    to: usize,
    window: &mut Window,
    cx: &mut Context<BaseEditor>,
) -> bool {
    editor.move_tab(from, to, window, cx)
}

/// Single core entry point for detaching a tab to a new window (or moving a 1-tab window on outside drop; `K0214` D34 / D36 / D44 / Q28 / Q29 / Q32 / Q39 / Q41).
/// On Web (`wasm32`), never opens a popup or new window and returns `false` so the tab stays safely in place (`Q39`).
pub(crate) fn detach_document_tab(
    editor: &mut BaseEditor,
    index: usize,
    drop_placement: Option<(Point<Pixels>, Point<Pixels>)>,
    window: &mut Window,
    cx: &mut Context<BaseEditor>,
) -> bool {
    #[cfg(target_family = "wasm")]
    {
        let _ = (editor, index, drop_placement, window, cx);
        false
    }
    #[cfg(not(target_family = "wasm"))]
    {
        if index >= editor.tabs.len() || crate::mobile_os::is_single_window() {
            return false;
        }
        if editor.tabs.len() <= 1 {
            // D44 / Q32: dropping a 1-tab window's sole tab outside moves that window instead of spawning a new one.
            if let Some((drop_pos, grab_offset)) = drop_placement {
                return crate::app::move_window_to_drop_position(window, drop_pos, grab_offset, cx);
            }
            return false;
        }
        let source_size = crate::app::plain_bounds(window.inner_window_bounds()).size;
        let Some(tab) = editor.take_tab_for_transfer(index, window, cx) else {
            return false;
        };
        let placement = drop_placement.map(|(drop_pos, grab_offset)| (drop_pos, grab_offset, source_size));
        crate::app::open_window_with_tab_at(tab, placement, cx);
        true
    }
}

/// Look up the [`BaseEditor`] entity hosted inside an application window handle (`Root` -> `BaseEditor`).
#[cfg(not(target_family = "wasm"))]
fn editor_of_window(handle: AnyWindowHandle, cx: &mut App) -> Option<gpui_kit::Entity<BaseEditor>> {
    let root = handle.downcast::<gpui_kit::component::Root>()?;
    root.update(cx, |root, _, _| root.view().clone().downcast::<BaseEditor>().ok())
        .ok()
        .flatten()
}

/// Single core entry point for transferring a tab from `editor` to another ibisOffice window
/// (`K0214` D34 / D45 / T19 / T22 / T25 / T28 / Q27 / Q30 / Q31 / Q35 / Q40 / Q41).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn transfer_tab_to_window(
    editor: &mut BaseEditor,
    tab_index: usize,
    target_window: AnyWindowHandle,
    target_entity: EntityId,
    insert_index: Option<usize>,
    confirmed: bool,
    window: &mut Window,
    cx: &mut Context<BaseEditor>,
) -> TransferOutcome {
    if target_entity == editor.entity_id || tab_index >= editor.tabs.len() {
        return TransferOutcome::Rejected;
    }
    // Verify the target window is still alive and hosts a BaseEditor before modifying the source.
    let Some(target_editor) = editor_of_window(target_window, cx) else {
        return TransferOutcome::Rejected;
    };
    if target_editor.entity_id() != target_entity {
        return TransferOutcome::Rejected;
    }

    let doc_id = editor.tabs[tab_index].document_id;
    let is_last_tab = editor.tabs.len() <= 1;
    // D45 / Q35: closing a 1-tab source window that still holds a pending AI proposal asks first.
    if is_last_tab && !confirmed && editor.ai_chat.proposal().is_some() {
        editor.pending_tab_transfer = Some(PendingTabTransfer {
            document_id: doc_id,
            target_window,
            target_entity,
            insert_index,
        });
        editor.msgbox.clear();
        cx.notify();
        return TransferOutcome::NeedsConfirm;
    }

    let tab = if is_last_tab {
        if editor.ai_chat.proposal().is_some() {
            editor.ai_reject_proposal(cx);
        }
        let Some(tab) = editor.take_last_tab_for_transfer(window, cx) else {
            return TransferOutcome::Rejected;
        };
        tab
    } else {
        let Some(tab) = editor.take_tab_for_transfer(tab_index, window, cx) else {
            return TransferOutcome::Rejected;
        };
        tab
    };

    let mut tab_slot = Some(tab);
    let inserted = target_window
        .update(cx, |_, target_win, cx| {
            if let Some(tab) = tab_slot.take() {
                target_editor.update(cx, |target, cx| {
                    target.receive_transferred_tab(tab, insert_index, target_win, cx);
                });
            }
        })
        .is_ok();
    if !inserted || tab_slot.is_some() {
        // Target window disappeared concurrently: restore the tab into the source window so zero edits are lost.
        if let Some(tab) = tab_slot.take() {
            editor.receive_transferred_tab(tab, Some(tab_index), window, cx);
        }
        return TransferOutcome::Rejected;
    }

    if is_last_tab {
        // Source window became empty after transferring its sole tab: close without confirmation (Q30 / Q31).
        crate::app::close_editor_window(false, editor.last_visible_window_state, window, cx);
    }
    crate::front::bring_to_front(cx, target_window);
    crate::app::set_app_menus(cx);
    TransferOutcome::Moved
}

/// Single core entry point for D36 「すべてのウィンドウをこの窓のタブにまとめる」 (`K0214` T10 / Q41).
/// Uses the same `take_last_tab_for_transfer` / `take_tab_for_transfer` + `receive_transferred_tab` primitives as drag/menu transfer.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn merge_all_windows_into_tab_bar(
    editor: &mut BaseEditor,
    window: &mut Window,
    cx: &mut Context<BaseEditor>,
) -> usize {
    let my_id = editor.entity_id;
    let mut others: Vec<(AnyWindowHandle, gpui_kit::Entity<BaseEditor>)> = Vec::new();
    for handle in cx.windows() {
        let Some(other) = editor_of_window(handle, cx) else { continue };
        if other.entity_id() == my_id {
            continue;
        }
        if other.read(cx).tabs.iter().any(|t| t.has_document) {
            others.push((handle, other));
        }
    }
    let mut moved = 0usize;
    let original_active_id = editor.active_document_id();
    for (handle, other_editor) in others {
        let mut extracted = Vec::new();
        let _ = handle.update(cx, |_, other_win, cx| {
            other_editor.update(cx, |other, cx| {
                while other.tabs.len() > 1 {
                    if let Some(tab) = other.take_tab_for_transfer(0, other_win, cx) {
                        if tab.has_document {
                            extracted.push(tab);
                        }
                    } else {
                        break;
                    }
                }
                if let Some(tab) = other.take_last_tab_for_transfer(other_win, cx) {
                    if tab.has_document {
                        extracted.push(tab);
                    }
                }
            });
            other_win.remove_window();
        });
        for tab in extracted {
            editor.receive_transferred_tab(tab, None, window, cx);
            moved += 1;
        }
    }
    if moved > 0 {
        if let Some(idx) = editor.tab_index_by_document_id(original_active_id) {
            editor.select_tab(idx, window, cx);
        }
        crate::app::set_app_menus(cx);
    }
    moved
}

/// Compute insertion slot (`0..=bounds.len()`) when dropping a tab into another window's tab bar (`K0214` T19 / Q27).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn insert_index_for_x(bounds: &[Bounds<Pixels>], x: f32) -> usize {
    for (i, b) in bounds.iter().enumerate() {
        let mid = f32::from(b.origin.x) + f32::from(b.size.width) * 0.5;
        if x < mid {
            return i;
        }
    }
    bounds.len()
}

#[cfg(not(target_family = "wasm"))]
fn strip_contains_point(strip: Bounds<Pixels>, pos: Point<Pixels>, pad_y: f32) -> bool {
    let w = f32::from(strip.size.width);
    let h = f32::from(strip.size.height);
    if w <= 0.0 || h <= 0.0 {
        return false;
    }
    let sx = f32::from(strip.origin.x);
    let sy = f32::from(strip.origin.y);
    let px = f32::from(pos.x);
    let py = f32::from(pos.y);
    px >= sx && px <= sx + w && py >= sy - pad_y && py <= sy + h + pad_y
}

fn active_drag_global(cx: &App) -> Option<ActiveTabDrag> {
    cx.try_global::<ActiveTabDragGlobal>()
        .and_then(|g| g.0.clone())
}

fn set_active_drag_global(drag: Option<ActiveTabDrag>, cx: &mut App) {
    let prev_target = active_drag_global(cx).and_then(|d| match d.destination {
        TabDragDestination::OtherWindow { target_window, .. } => Some(target_window),
        _ => None,
    });
    let next_target = drag.as_ref().and_then(|d| match d.destination {
        TabDragDestination::OtherWindow { target_window, .. } => Some(target_window),
        _ => None,
    });
    if cx.try_global::<ActiveTabDragGlobal>().is_none() {
        cx.set_global(ActiveTabDragGlobal(drag));
    } else {
        cx.global_mut::<ActiveTabDragGlobal>().0 = drag;
    }
    // Refresh affected target window(s) so cross-window insertion markers appear/clear immediately.
    if let Some(win) = prev_target {
        let _ = win.update(cx, |_, window, _| window.refresh());
    }
    if let Some(win) = next_target
        && Some(win) != prev_target
    {
        let _ = win.update(cx, |_, window, _| window.refresh());
    }
}

/// Start tracking a tab press (becomes an active drag once movement exceeds [`TAB_DRAG_THRESHOLD`]).
pub(crate) fn begin_tab_drag(
    editor: &mut BaseEditor,
    index: usize,
    local_pos: Point<Pixels>,
    window: &Window,
) {
    let Some(tab) = editor.tabs.get(index) else { return };
    let tab_bounds = editor.tab_bounds.borrow();
    let bar_bounds = *editor.tab_bar_bounds.borrow();
    let scroll_offset_x = if editor.tabs.len() > 1 {
        f32::from(editor.tab_bar_scroll.offset().x)
    } else {
        0.0
    };
    let outer_of = |i: usize, b: Bounds<Pixels>| -> Bounds<Pixels> {
        if i == editor.active_tab && f32::from(b.size.width) > 0.0 && f32::from(b.size.height) > 0.0 {
            Bounds::new(
                point(b.origin.x - px(1.0), b.origin.y - px(1.0)),
                size(b.size.width + px(2.0), b.size.height + px(1.0)),
            )
        } else {
            b
        }
    };
    let dragged_bounds = tab_bounds
        .get(index)
        .filter(|b| f32::from(b.size.width) > 0.0 && f32::from(b.size.height) > 0.0)
        .map(|&b| outer_of(index, b));
    let grab_offset = dragged_bounds
        .map(|b| point(local_pos.x - b.origin.x, local_pos.y - b.origin.y))
        .unwrap_or_else(|| point(px(40.0), px(14.0)));
    let tab_h = tab_height();
    let tab_top = dragged_bounds
        .map(|b| f32::from(b.origin.y))
        .unwrap_or_else(|| {
            let bar_bottom = if f32::from(bar_bounds.size.height) > 0.0 {
                f32::from(bar_bounds.bottom())
            } else {
                crate::chrome::title_row_height()
            };
            (bar_bottom - tab_h).max(0.0)
        });
    let order: Vec<u64> = editor.tabs.iter().map(|t| t.document_id).collect();
    let mut widths: HashMap<u64, f32> = HashMap::with_capacity(editor.tabs.len());
    for (i, t) in editor.tabs.iter().enumerate() {
        let w = tab_bounds
            .get(i)
            .map(|&b| f32::from(outer_of(i, b).size.width))
            .filter(|&w| w > 0.5)
            .unwrap_or(TAB_MIN_WIDTH);
        widths.insert(t.document_id, w);
    }
    let view_left = if let Some(first) = tab_bounds.first().filter(|b| f32::from(b.size.width) > 0.5) {
        f32::from(outer_of(0, *first).origin.x) - scroll_offset_x
    } else if f32::from(bar_bounds.size.width) > 0.5 {
        f32::from(bar_bounds.origin.x) + TAB_CORNER_RADIUS
    } else {
        TAB_CORNER_RADIUS
    };
    let scroll_bounds = editor.tab_bar_scroll.bounds();
    let view_right = if editor.tabs.len() > 1 && f32::from(scroll_bounds.size.width) > 0.5 {
        (f32::from(scroll_bounds.right()) - TAB_CORNER_RADIUS).max(view_left + 1.0)
    } else if f32::from(bar_bounds.size.width) > 0.5 {
        (f32::from(bar_bounds.right()) - TAB_CORNER_RADIUS).max(view_left + 1.0)
    } else {
        (f32::from(window.viewport_size().width) - TAB_CORNER_RADIUS).max(view_left + 1.0)
    };
    let strip = TabStripDrag::new(
        tab.document_id,
        (f32::from(local_pos.x), f32::from(local_pos.y)),
        f32::from(grab_offset.x),
        (view_left, view_right),
        scroll_offset_x,
        TAB_GAP,
        order,
        widths,
    );
    drop(tab_bounds);
    let screen_pos = window.bounds().origin + local_pos;
    editor.tab_drag = Some(TabDragState {
        from: index,
        document_id: tab.document_id,
        start_pos: local_pos,
        current_pos: local_pos,
        screen_pos,
        grab_offset,
        dragging: false,
        destination: TabDragDestination::SameWindow { target: index },
        strip,
        tab_top,
    });
}

/// Classify a tab drag pointer position into same-window reorder (via shared [`TabStripDrag`]),
/// another window's tab bar, or outside detach (`K0257` D1–D3).
fn classify_drag_destination(
    editor: &BaseEditor,
    drag: &mut TabDragState,
    local_pos: Point<Pixels>,
    screen_pos: Point<Pixels>,
    window: &Window,
    cx: &mut Context<BaseEditor>,
) -> TabDragDestination {
    #[cfg(not(target_family = "wasm"))]
    let _ = &cx;
    #[cfg(target_family = "wasm")]
    let _ = (screen_pos, cx);
    #[cfg(not(target_family = "wasm"))]
    if !crate::mobile_os::is_single_window() {
        let my_id = editor.entity_id;
        // Collect unique other windows ordered by MRU so overlapping windows prefer the front one.
        let mut candidates: Vec<(AnyWindowHandle, gpui_kit::Entity<BaseEditor>)> = Vec::new();
        for entry in crate::open_documents::OpenDocuments::mru(cx) {
            if entry.id == my_id || candidates.iter().any(|(_, e)| e.entity_id() == entry.id) {
                continue;
            }
            if let Some(other) = entry.editor.upgrade() {
                candidates.push((entry.window, other));
            }
        }
        // Fallback: also include any open BaseEditor windows not yet in MRU (e.g. freshly created).
        for handle in cx.windows() {
            let Some(other) = editor_of_window(handle, cx) else { continue };
            if other.entity_id() == my_id || candidates.iter().any(|(_, e)| e.entity_id() == other.entity_id()) {
                continue;
            }
            candidates.push((handle, other));
        }

        for (other_win, other_editor) in candidates {
            let other_id = other_editor.entity_id();
            let hit = other_win
                .update(cx, |_, ow, cx| {
                    let other = other_editor.read(cx);
                    if !other.has_document {
                        return None;
                    }
                    let win_bounds = ow.bounds();
                    let raw_strip = *other.tab_bar_bounds.borrow();
                    let strip_local = if f32::from(raw_strip.size.width) > 0.0 && f32::from(raw_strip.size.height) > 0.0 {
                        raw_strip
                    } else {
                        Bounds::new(point(px(0.), px(0.)), size(win_bounds.size.width, px(40.)))
                    };
                    let strip_screen = Bounds::new(win_bounds.origin + strip_local.origin, strip_local.size);
                    if !strip_contains_point(strip_screen, screen_pos, OTHER_STRIP_PAD_Y) {
                        return None;
                    }
                    let other_local_x = f32::from(screen_pos.x - win_bounds.origin.x);
                    let tab_bounds = other.tab_bounds.borrow();
                    let idx = if tab_bounds.len() == other.tabs.len()
                        && tab_bounds.iter().all(|b| f32::from(b.size.width) > 0.0)
                    {
                        insert_index_for_x(&tab_bounds, other_local_x)
                    } else {
                        other.tabs.len()
                    };
                    Some(idx)
                })
                .ok()
                .flatten();
            if let Some(insert_index) = hit {
                return TabDragDestination::OtherWindow {
                    target_window: other_win,
                    target_entity: other_id,
                    insert_index,
                };
            }
        }
    }

    // Check this window's vertical clamp band `[strip_top - 0.5 * H, strip_bottom + 0.5 * H]` (K0257 D3).
    let raw_own = *editor.tab_bar_bounds.borrow();
    let title_h = if f32::from(raw_own.size.height) > 0.0 {
        f32::from(raw_own.size.height)
    } else {
        crate::chrome::title_row_height()
    };
    let strip_top = if f32::from(raw_own.size.height) > 0.0 {
        f32::from(raw_own.origin.y)
    } else {
        0.0
    };
    let strip_bottom = strip_top + title_h;
    let vp_w = f32::from(window.viewport_size().width);
    let px_f = f32::from(local_pos.x);
    let py_f = f32::from(local_pos.y);

    if px_f >= 0.0 && px_f <= vp_w && within_vertical_detach_band(py_f, strip_top, strip_bottom, title_h) {
        let (mut scroll_offset_x, max_scroll_x) = if editor.tabs.len() > 1 {
            (
                f32::from(editor.tab_bar_scroll.offset().x),
                f32::from(editor.tab_bar_scroll.max_offset().x).max(0.0),
            )
        } else {
            (0.0, 0.0)
        };
        if let Some(next_offset) = tab_strip_drag::edge_scroll(px_f, drag.strip.view, scroll_offset_x, max_scroll_x) {
            editor
                .tab_bar_scroll
                .set_offset(point(px(next_offset), editor.tab_bar_scroll.offset().y));
            scroll_offset_x = next_offset;
        }
        drag.strip.moved(px_f, scroll_offset_x);
        let target = drag
            .strip
            .order
            .iter()
            .position(|&id| id == drag.document_id)
            .unwrap_or(drag.from);
        return TabDragDestination::SameWindow { target };
    }

    TabDragDestination::Detach
}

/// Update an in-progress tab drag from a pointer move (both live mouse events and tests use this exact path).
pub(crate) fn update_tab_drag(
    editor: &mut BaseEditor,
    local_pos: Point<Pixels>,
    screen_pos: Point<Pixels>,
    window: &Window,
    cx: &mut Context<BaseEditor>,
) -> bool {
    let Some(mut drag) = editor.tab_drag.clone() else {
        return false;
    };
    // Guard against the dragged tab disappearing mid-drag (Q37 / K0257 T15).
    let Some(current_idx) = editor.tab_index_by_document_id(drag.document_id) else {
        cancel_tab_drag(editor, cx);
        return false;
    };
    // Keep `drag.strip` in sync if another non-dragged tab was closed externally mid-drag.
    if drag.strip.order.len() != editor.tabs.len() {
        drag.strip.order.retain(|id| editor.tab_index_by_document_id(*id).is_some());
        drag.strip.original.retain(|id| editor.tab_index_by_document_id(*id).is_some());
        drag.strip.widths.retain(|id, _| editor.tab_index_by_document_id(*id).is_some());
    }
    drag.from = current_idx;
    drag.current_pos = local_pos;
    drag.screen_pos = screen_pos;
    let dx = f32::from(local_pos.x - drag.start_pos.x);
    let dy = f32::from(local_pos.y - drag.start_pos.y);
    if !drag.dragging && (dx * dx + dy * dy).sqrt() >= TAB_DRAG_THRESHOLD {
        drag.dragging = true;
    }
    if drag.dragging {
        drag.destination = classify_drag_destination(editor, &mut drag, local_pos, screen_pos, window, cx);
        let tab = &editor.tabs[drag.from];
        let dirty = editor.tab_is_dirty_at(drag.from);
        let active = ActiveTabDrag {
            source_entity: editor.entity_id,
            source_window: window.window_handle(),
            from: drag.from,
            document_id: drag.document_id,
            label: tab.display_label(),
            kind: tab.format.kind(),
            dirty,
            tab_count_in_source: editor.tabs.len(),
            grab_offset: drag.grab_offset,
            local_pos,
            screen_pos,
            destination: drag.destination,
        };
        set_active_drag_global(Some(active), cx);
        cx.notify();
    }
    editor.tab_drag = Some(drag);
    true
}

/// Finish a tab drag on pointer release, routing every outcome through the single transfer core (`Q41`).
pub(crate) fn finish_tab_drag(
    editor: &mut BaseEditor,
    window: &mut Window,
    cx: &mut Context<BaseEditor>,
) -> TabDragFinish {
    let Some(drag) = editor.tab_drag.take() else {
        return TabDragFinish::None;
    };
    set_active_drag_global(None, cx);
    if !drag.dragging {
        cx.notify();
        return TabDragFinish::Reverted;
    }
    let Some(from) = editor.tab_index_by_document_id(drag.document_id) else {
        cx.notify();
        return TabDragFinish::Reverted;
    };
    match drag.destination {
        TabDragDestination::SameWindow { target } => {
            if target != from && move_document_tab(editor, from, target, window, cx) {
                TabDragFinish::Reordered
            } else {
                cx.notify();
                TabDragFinish::Reverted
            }
        }
        TabDragDestination::OtherWindow {
            target_window,
            target_entity,
            insert_index,
        } => {
            #[cfg(not(target_family = "wasm"))]
            {
                match transfer_tab_to_window(
                    editor,
                    from,
                    target_window,
                    target_entity,
                    Some(insert_index),
                    false,
                    window,
                    cx,
                ) {
                    TransferOutcome::Moved => TabDragFinish::Transferred,
                    TransferOutcome::NeedsConfirm => TabDragFinish::NeedsConfirm,
                    TransferOutcome::Rejected => {
                        cx.notify();
                        TabDragFinish::Reverted
                    }
                }
            }
            #[cfg(target_family = "wasm")]
            {
                let _ = (target_window, target_entity, insert_index);
                cx.notify();
                TabDragFinish::Reverted
            }
        }
        TabDragDestination::Detach => {
            let was_single = editor.tabs.len() <= 1;
            if detach_document_tab(editor, from, Some((drag.screen_pos, drag.grab_offset)), window, cx) {
                if was_single {
                    TabDragFinish::MovedWindow
                } else {
                    TabDragFinish::Detached
                }
            } else {
                cx.notify();
                TabDragFinish::Reverted
            }
        }
    }
}

/// Cancel an active tab drag (Escape, window deactivation / Alt+Tab, or dragged tab closed; `K0214` T26 / Q37).
pub(crate) fn cancel_tab_drag(editor: &mut BaseEditor, cx: &mut Context<BaseEditor>) -> bool {
    let had = editor.tab_drag.take().is_some();
    if active_drag_global(cx).is_some_and(|d| d.source_entity == editor.entity_id) {
        set_active_drag_global(None, cx);
    }
    if had {
        cx.notify();
    }
    had
}

fn new_tab_default_kind(current: Kind) -> Kind {
    match current {
        Kind::Document | Kind::Workbook | Kind::Presentation | Kind::Diagram => current,
        Kind::Pdf => Kind::Document,
    }
}

/// Paint bottom-left and bottom-right inverted concave R flares (`R = TAB_CORNER_RADIUS`) flush
/// with an active document tab's bottom edge (`K0257` D4 / R07).
///
/// The fill extends 1 px into the tab's vertical border along the bottom `R` pixels so the straight
/// `.border_l_1()` / `.border_r_1()` terminates cleanly at `y1 - R` and continues smoothly along
/// the concave quarter-circle stroke with zero gap or vertical seam.
fn paint_tab_bottom_flares(
    bounds: Bounds<Pixels>,
    active_bg: Hsla,
    border_color: Hsla,
    window: &mut Window,
) {
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    if w <= 2.0 || h <= TAB_CORNER_RADIUS {
        return;
    }
    let r = TAB_CORNER_RADIUS;
    // Cubic Bézier kappa for a quarter-circle arc: 4/3 * (sqrt(2) - 1).
    let k = 0.55228475 * r;
    let x0 = f32::from(bounds.origin.x);
    let x1 = f32::from(bounds.right());
    let y1 = f32::from(bounds.bottom());

    // Left concave fillet: [x0 - r .. x0 + 1] x [y1 - r .. y1]
    let mut left_fill = PathBuilder::fill();
    left_fill.move_to(point(px(x0 + 1.0), px(y1 - r)));
    left_fill.line_to(point(px(x0 + 0.5), px(y1 - r)));
    left_fill.cubic_bezier_to(
        point(px(x0 + 0.5 - r), px(y1)),
        point(px(x0 + 0.5), px(y1 - r + k)),
        point(px(x0 + 0.5 - r + k), px(y1)),
    );
    left_fill.line_to(point(px(x0 + 1.0), px(y1)));
    left_fill.close();
    if let Ok(path) = left_fill.build() {
        window.paint_path(path, active_bg);
    }

    let mut left_stroke = PathBuilder::stroke(px(1.0));
    left_stroke.move_to(point(px(x0 + 0.5), px(y1 - r)));
    left_stroke.cubic_bezier_to(
        point(px(x0 + 0.5 - r), px(y1 - 0.5)),
        point(px(x0 + 0.5), px(y1 - r + k)),
        point(px(x0 + 0.5 - r + k), px(y1 - 0.5)),
    );
    if let Ok(path) = left_stroke.build() {
        window.paint_path(path, border_color);
    }

    // Right concave fillet: [x1 - 1 .. x1 + r] x [y1 - r .. y1]
    let mut right_fill = PathBuilder::fill();
    right_fill.move_to(point(px(x1 - 1.0), px(y1 - r)));
    right_fill.line_to(point(px(x1 - 0.5), px(y1 - r)));
    right_fill.cubic_bezier_to(
        point(px(x1 - 0.5 + r), px(y1)),
        point(px(x1 - 0.5), px(y1 - r + k)),
        point(px(x1 - 0.5 + r - k), px(y1)),
    );
    right_fill.line_to(point(px(x1 - 1.0), px(y1)));
    right_fill.close();
    if let Ok(path) = right_fill.build() {
        window.paint_path(path, active_bg);
    }

    let mut right_stroke = PathBuilder::stroke(px(1.0));
    right_stroke.move_to(point(px(x1 - 0.5), px(y1 - r)));
    right_stroke.cubic_bezier_to(
        point(px(x1 - 0.5 + r), px(y1 - 0.5)),
        point(px(x1 - 0.5), px(y1 - r + k)),
        point(px(x1 - 0.5 + r - k), px(y1 - 0.5)),
    );
    if let Ok(path) = right_stroke.build() {
        window.paint_path(path, border_color);
    }
}

/// The width of `label` in the tab's font at `size` px and `weight` (K0289: a tab's own width).
fn measure_tab_text(window: &Window, label: &str, size: f32, weight: FontWeight) -> f32 {
    super::dropdown_list::label_width_weighted(window, label, size, weight)
}

/// Lets the scenarios see a part of a tab (`doc-tab-name-<i>`, `doc-tab-close-<i>`, K0289 T05), as `doc-tab-<i>` is.
fn observe_tab_part(part: Stateful<Div>, id: String) -> Stateful<Div> {
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let part = crate::scenario::button_probe::observe_control(part, id.into());
    #[cfg(not(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm"))))]
    let _ = id;
    part
}

/// Shared document tab bar rendered inside the title row (`K0214` T3 / T15 / T16 / Q6 / Q21 / Q22 / Q36; `K0257` D1–D4).
pub(crate) fn render_document_tab_bar(
    editor: &BaseEditor,
    name_fits: bool,
    window: &Window,
    cx: &mut Context<BaseEditor>,
) -> AnyElement {
    let viewport = f32::from(window.viewport_size().width);
    let narrow = viewport < 520.0;
    let tab_count = editor.tabs.len();
    let single_tab = tab_count == 1;
    let active_idx = editor.active_tab;
    let tab_h = tab_height();
    let touch = ibis_office_base::touch_mode::now();
    let active_bg = cx.theme().background;
    let accent = cx.theme().tokens.accent;
    let drag = editor.tab_drag.clone();
    let active_drag = drag.as_ref().filter(|d| d.dragging);
    let drag_positions: HashMap<u64, f32> = active_drag
        .map(|d| d.strip.positions())
        .unwrap_or_default();
    let incoming_insert: Option<usize> = active_drag_global(cx).and_then(|g| match g.destination {
        TabDragDestination::OtherWindow { target_entity, insert_index, .. } if target_entity == editor.entity_id => {
            Some(insert_index.min(tab_count))
        }
        _ => None,
    });
    let bounds_store: Rc<RefCell<Vec<Bounds<Pixels>>>> = editor.tab_bounds.clone();
    let strip_bounds_store: Rc<RefCell<Bounds<Pixels>>> = editor.tab_bar_bounds.clone();
    {
        let mut b = bounds_store.borrow_mut();
        if b.len() != tab_count {
            b.resize(tab_count, Bounds::default());
        }
    }

    let hide_single_for_narrow = single_tab && !name_fits;

    // The `+` and `▼` at the right of the tabs (K0214 D32 / K0269 D4); their width is taken from the tabs' room (K0289).
    #[cfg(not(target_family = "wasm"))]
    let shows_new_controls =
        viewport >= crate::narrow_layout::NARROW_LAYOUT_WIDTH && !hide_single_for_narrow && !crate::host::is_connected();
    #[cfg(target_family = "wasm")]
    let shows_new_controls = false;
    let plus_size = ibis_office_base::touch_mode::control_height(24.);
    let dropdown_w = ibis_office_base::touch_mode::control_height(18.);
    let new_controls_w = if shows_new_controls { NEW_CONTROLS_PAD_L + plus_size + NEW_CONTROLS_GAP + dropdown_w } else { 0.0 };
    let spacer_min = if !narrow && !single_tab { TAB_DRAG_SPACER_MIN } else { 0.0 };

    // K0289: each tab's width. The room is the bar's width of the frame before (the bar is `flex_1`, so its width does not follow the tabs';
    // when it changes the bar's canvas asks for one more frame). Before the bar is first laid out, the tabs have their own widths.
    let bar_w = f32::from(editor.tab_bar_bounds.borrow().size.width);
    let ellipsis_w = measure_tab_text(window, "…", 12.5, FontWeight::NORMAL);
    let dot_w = measure_tab_text(window, "●", 10.0, FontWeight::NORMAL);
    let dirty_room = |i: usize| if editor.tab_is_dirty_at(i) { TAB_PART_GAP + dot_w } else { 0.0 };
    let tab_widths: Vec<f32> = if single_tab {
        Vec::new()
    } else if let Some(d) = active_drag {
        // While a tab is dragged the strip keeps the widths it was measured with (`K0257`: the drag's geometry).
        editor.tabs.iter().map(|t| d.strip.width(t.document_id)).collect()
    } else {
        let natural: Vec<f32> = editor
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let is_active = i == active_idx;
                let weight = if is_active { FontWeight::MEDIUM } else { FontWeight::NORMAL };
                let name = measure_tab_text(window, &t.display_label(), 12.5, weight);
                let own = 2.0 * TAB_PAD_X + TAB_ICON + TAB_PART_GAP + name + dirty_room(i) + TAB_PART_GAP + tab_close()
                    + if is_active { TAB_ACTIVE_BORDER_X } else { 0.0 };
                own.ceil().clamp(TAB_MIN_WIDTH, TAB_MAX_WIDTH)
            })
            .collect();
        if bar_w > 0.5 {
            let room = bar_w - 2.0 * TAB_CORNER_RADIUS - new_controls_w - spacer_min - (tab_count.saturating_sub(1)) as f32 * TAB_GAP;
            fit_tab_widths(&natural, active_idx, room)
        } else {
            natural
        }
    };
    // K0289: when the tabs take other widths than they were painted with (the strip grew or shrank, a tab was opened or closed), bring the
    // selected tab into sight again: the scroll was set for the old widths. (A tab's recorded bounds are inside its borders: the selected
    // tab's 1 px on each side.)
    if active_drag.is_none() && incoming_insert.is_none() && !tab_widths.is_empty() {
        let painted = bounds_store.borrow();
        let changed = tab_widths.iter().enumerate().any(|(i, &w)| {
            let border = if i == active_idx { TAB_ACTIVE_BORDER_X } else { 0.0 };
            painted.get(i).is_none_or(|b| (f32::from(b.size.width) + border - w).abs() > 0.5)
        });
        if changed {
            editor.tab_bar_scroll.scroll_to_item(active_idx);
        }
    }

    let mut strip = h_flex()
        .id("document-tab-strip")
        .relative()
        .min_w_0()
        .max_w_full()
        .h_full()
        .px(px(TAB_CORNER_RADIUS))
        .items_end()
        .gap(px(TAB_GAP))
        .when(single_tab, |d| d.overflow_hidden())
        .when(!single_tab, |d| d.overflow_x_scroll().track_scroll(&editor.tab_bar_scroll));

    if !hide_single_for_narrow {
    // During an active drag, render tabs in `drag.strip.order` with an invisible gap in the dragged
    // tab's slot (no duplicate source tab) and slide-animate shifted neighbours (`K0257` D1–D3 / R03 / R06).
    let shown: Vec<usize> = match active_drag {
        Some(d) => {
            let mut ordered: Vec<usize> = d
                .strip
                .order
                .iter()
                .filter_map(|&doc_id| editor.tabs.iter().position(|t| t.document_id == doc_id))
                .collect();
            for i in 0..tab_count {
                if !ordered.contains(&i) {
                    ordered.push(i);
                }
            }
            ordered
        }
        None => (0..tab_count).collect(),
    };

    for (visual_pos, i) in shown.into_iter().enumerate() {
        let tab = &editor.tabs[i];
        let doc_id = tab.document_id;
        if let Some(d) = active_drag
            && doc_id == d.document_id
        {
            strip = strip.child(
                div()
                    .id(("doc-tab-gap", doc_id))
                    .flex_shrink_0()
                    .h(px(tab_h))
                    .w(px(d.strip.width(doc_id))),
            );
            continue;
        }

        let is_active = i == active_idx;
        let kind = tab.format.kind();
        let icon_name = crate::format::info(kind).icon;
        let icon_color = rgb(format_color(kind));
        let label = tab.display_label();
        let tooltip_label = label.clone();
        let dirty = editor.tab_is_dirty_at(i);
        let tab_w = tab_widths.get(i).copied();
        let parts = match tab_w {
            Some(w) => tab_parts(w, is_active, dirty_room(i), ellipsis_w, touch),
            None => TabParts { icon: true, name: true, close: true },
        };
        let show_drop_left = incoming_insert == Some(visual_pos);
        let show_drop_right = incoming_insert == Some(tab_count) && visual_pos + 1 == tab_count;

        let name_el = if !parts.name {
            // Hidden, but laid out at no width so that what observes it sees that (K0289 T05).
            let name = div().id(if is_active { ElementId::from("title-file-name") } else { ElementId::from(("doc-tab-name", i)) }).flex_none().w(px(0.)).h_full().overflow_hidden();
            let name = if is_active { observe_tab_part(name, "title-file-name".into()) } else { name };
            observe_tab_part(name, format!("doc-tab-name-{i}")).into_any_element()
        } else if is_active {
            let name = div()
                .id("title-file-name")
                .when(parts.icon, |d| d.ml(px(TAB_PART_GAP)))
                .flex_1()
                .min_w_0()
                .h_full()
                .line_height(px(tab_h))
                .truncate()
                .text_size(px(12.5))
                .font_weight(FontWeight::MEDIUM)
                .child(label);
            #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
            let name = crate::scenario::button_probe::observe_control(name, "title-file-name".into());
            observe_tab_part(name, format!("doc-tab-name-{i}")).into_any_element()
        } else {
            let name = div()
                .id(("doc-tab-name", i))
                .when(parts.icon, |d| d.ml(px(TAB_PART_GAP)))
                .flex_1()
                .min_w_0()
                .h_full()
                .line_height(px(tab_h))
                .truncate()
                .text_size(px(12.5))
                .child(label);
            observe_tab_part(name, format!("doc-tab-name-{i}")).into_any_element()
        };

        // With its name the unsaved mark is a ● after it; without (a narrow tab), a dot on the icon's corner, as Chrome marks a tab (K0289 T11).
        let dirty_el = (dirty && parts.name).then(|| {
            if is_active {
                div()
                    .id("title-dirty-mark")
                    .ml(px(TAB_PART_GAP))
                    .flex_none()
                    .text_size(px(10.))
                    .text_color(rgb(ICON))
                    .child("●")
                    .into_any_element()
            } else {
                div()
                    .id(("doc-tab-dirty", i))
                    .ml(px(TAB_PART_GAP))
                    .flex_none()
                    .text_size(px(10.))
                    .text_color(rgb(TEXT_SECONDARY))
                    .child("●")
                    .into_any_element()
            }
        });

        // Without its name an unsaved tab is marked by a dot on the corner of its icon, as Chrome marks a tab (K0289 T11); the selected tab
        // too narrow for its icon has the dot on its close button.
        let mut dirty_dot = (dirty && !parts.name).then(|| {
            observe_tab_part(
                div()
                    .id(("doc-tab-dirty-dot", i))
                    .absolute()
                    .top(px(-2.))
                    .right(px(-3.))
                    .size(px(6.))
                    .rounded_full()
                    .bg(if is_active { rgb(ICON) } else { rgb(TEXT_SECONDARY) }),
                format!("doc-tab-dirty-dot-{i}"),
            )
        });
        let close_dot = if parts.icon { None } else { dirty_dot.take() };
        let close_btn = if !parts.close {
            div().id(("doc-tab-close", i)).flex_none().w(px(0.)).h(px(tab_close())).overflow_hidden()
        } else {
            div()
            .id(("doc-tab-close", i))
            .when(parts.icon || parts.name, |d| d.ml(px(TAB_PART_GAP)))
            .role(gpui_kit::Role::Button)
            .aria_label(text("tab.close"))
            .flex_none()
            .size(px(tab_close()))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .cursor_pointer()
            .text_color(if is_active { rgb(ICON) } else { rgb(TEXT_SECONDARY) })
            .hover(|s| s.bg(shade(0.0, 0.12)).text_color(rgb(TEXT)))
            .child(Icon::new(Material("close")).size(px(12.)))
            .when_some(close_dot, |d, dot| d.relative().child(dot))
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                // Keep tab selection/drag from triggering when pressing the tab's × button.
                cx.stop_propagation();
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.close_tab(i, window, cx);
                cx.stop_propagation();
            }))
            .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new(text("tab.close")).build(window, cx))
        };
        let close_btn = observe_tab_part(close_btn, format!("doc-tab-close-{i}"));

        let icon_el = parts.icon.then(|| {
            div()
                .relative()
                .flex_none()
                .child(Icon::new(Material::fill(icon_name)).size(px(TAB_ICON)).text_color(icon_color))
                .children(dirty_dot.take())
        });
        // A tab of one part (its icon, or the selected one's close button) centres it, as Chromium does.
        let one_part = usize::from(parts.icon) + usize::from(parts.name) + usize::from(parts.close) == 1;

        let bounds_ref = bounds_store.clone();
        let tab_box = h_flex()
            .id(("doc-tab", i))
            .role(gpui_kit::Role::Tab)
            .aria_label(tooltip_label.clone())
            .aria_selected(is_active)
            .relative()
            .h(px(tab_h))
            .when(single_tab, |d| d.min_w_0().max_w_full())
            .when(single_tab, |d| d.flex_shrink(1.0))
            .when_some(tab_w, |d, w| d.flex_none().w(px(w)).overflow_hidden())
            .px(px(TAB_PAD_X))
            .items_center()
            .when(one_part, |d| d.justify_center())
            .rounded_t(px(TAB_CORNER_RADIUS))
            .cursor_pointer()
            .when(is_active, |d| {
                d.bg(active_bg)
                    .text_color(rgb(TEXT))
                    .border_t_1()
                    .border_l_1()
                    .border_r_1()
                    .border_color(rgb(BORDER))
            })
            .when(!is_active, |d| {
                d.text_color(rgb(TEXT_SECONDARY))
                    .hover(|s| s.bg(shade(0.0, 0.06)).text_color(rgb(TEXT)))
            })
            .when(show_drop_left, |d| d.border_l_2().border_color(accent))
            .when(show_drop_right, |d| d.border_r_2().border_color(accent))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, _, _| {
                        let mut list = bounds_ref.borrow_mut();
                        if i < list.len() {
                            list[i] = bounds;
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
            .children(icon_el)
            .child(name_el)
            .children(dirty_el)
            .when(!parts.name && parts.icon && parts.close, |d| d.child(div().flex_1()))
            .child(close_btn)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    begin_tab_drag(this, i, event.position, window);
                    switch_document_tab(this, i, window, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, _, window, cx| {
                    this.close_tab(i, window, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    open_tab_context_menu(this, i, event.position, window, cx);
                    cx.stop_propagation();
                }),
            )
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tooltip_label.clone()).build(window, cx));

        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        let tab_box = crate::scenario::button_probe::observe_control(tab_box, format!("doc-tab-{i}").into());

        let tab_element: AnyElement = match active_drag.and_then(|d| {
            let from = *d.strip.starts.get(&doc_id)?;
            let to = *drag_positions.get(&doc_id)?;
            ((from - to).abs() > 0.5).then_some((d.strip.generation, from, to))
        }) {
            Some((generation, from, to)) => tab_box
                .with_animation(
                    SharedString::from(format!("doc-tab-slide-{generation}-{doc_id}")),
                    Animation::new(Duration::from_millis(TAB_SLIDE_ANIMATION_MS))
                        .with_easing(|t| 1. - (1. - t).powi(3)),
                    move |el, t| el.left(px((from - to) * (1. - t))),
                )
                .into_any_element(),
            None => tab_box.into_any_element(),
        };

        // Visible 3 px insertion bar for incoming cross-window tab drops (D46 / Q36).
        if incoming_insert == Some(visual_pos) {
            strip = strip.child(
                div()
                    .id("tab-drag-insert-indicator")
                    .w(px(3.))
                    .h(px(tab_h - 4.))
                    .mb(px(2.))
                    .rounded(px(2.))
                    .bg(accent)
                    .flex_none(),
            );
        }
        strip = strip.child(tab_element);
        if incoming_insert == Some(tab_count) && visual_pos + 1 == tab_count {
            strip = strip.child(
                div()
                    .id("tab-drag-insert-indicator")
                    .w(px(3.))
                    .h(px(tab_h - 4.))
                    .mb(px(2.))
                    .rounded(px(2.))
                    .bg(accent)
                    .flex_none(),
            );
        }
    }

    // Paint the stationary active tab's bottom concave R flares AFTER all tabs so adjacent tabs
    // never occlude them (`K0257` D4 / R07). Skip while the active tab itself is being dragged
    // (its flares are painted by `render_tab_drag_preview` during in-strip drag).
    let active_tab_dragging = active_drag.is_some_and(|d| {
        editor.tabs.get(active_idx).is_some_and(|t| t.document_id == d.document_id)
    });
    if !active_tab_dragging && active_idx < tab_count {
        let flare_bounds_store = bounds_store.clone();
        let flare_border: Hsla = rgb(BORDER).into();
        strip = strip.child(
            canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let list = flare_bounds_store.borrow();
                    if let Some(&inner) = list.get(active_idx)
                        && f32::from(inner.size.width) > 0.0
                    {
                        // `tab_box`'s inner canvas is inset by its 1 px top/left/right borders;
                        // expand back to the outer border box so the concave stroke meets
                        // `.border_l_1()` / `.border_r_1()` with zero horizontal jog.
                        let outer = Bounds::new(
                            point(inner.origin.x - px(1.0), inner.origin.y - px(1.0)),
                            size(inner.size.width + px(2.0), inner.size.height + px(1.0)),
                        );
                        paint_tab_bottom_flares(outer, active_bg, flare_border, window);
                    }
                },
            )
            // K0289: of no size, at the start of the tabs. The scroll's extent is from its children's bounds, so a canvas over the whole strip
            // (`inset_0`, from its left edge before the padding) made it scroll by its padding though the tabs fitted. The canvas paints at the
            // tabs' recorded bounds, not at its own.
            .absolute()
            .top_0()
            .left(px(TAB_CORNER_RADIUS))
            .size_0(),
        );
    }
    }

    // Desktop and tablet (`>= 720px`) `+` (same-kind new tab) and `▼` (choose kind) buttons (K0214 D32 / K0269 D4).
    // Shown on both desktop and mobile tablets at `>= NARROW_LAYOUT_WIDTH` (`720px`, including 1-tab iPad mini portrait 744 px);
    // omitted only when host-connected (single-document host iframe).
    #[cfg(not(target_family = "wasm"))]
    let new_controls: Option<Div> = if shows_new_controls {
        let default_kind = new_tab_default_kind(editor.kind());
        let plus_btn = div()
            .id("doc-tab-new")
            .role(gpui_kit::Role::Button)
            .aria_label(text("tab.new"))
            .accessibility_id("doc-tab-new")
            .size(px(plus_size))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .cursor_pointer()
            .text_color(rgb(ICON))
            .hover(|s| s.bg(shade(0.0, 0.08)))
            .child(Icon::new(Material("add")).size(px(16.)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, window, cx| {
                this.shape_edit.popup = None;
                this.new_tab_of_kind(default_kind, window, cx);
                cx.stop_propagation();
            }))
            .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new(text("tab.new")).build(window, cx));
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        let plus_btn = crate::scenario::button_probe::observe_control(plus_btn, "doc-tab-new".into());

        let dropdown_btn = div()
            .id("doc-tab-new-menu")
            .role(gpui_kit::Role::Button)
            .aria_label(text("tab.new"))
            .accessibility_id("doc-tab-new-menu")
            .w(px(dropdown_w))
            .h(px(plus_size))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .cursor_pointer()
            .text_color(rgb(ICON))
            .hover(|s| s.bg(shade(0.0, 0.08)))
            .child(Icon::new(Material("arrow_drop_down")).size(px(16.)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, event: &gpui_kit::ClickEvent, window, cx| {
                let click_x = f32::from(event.position().x);
                let anchor_x = if click_x > 1.0 {
                    (click_x - 9.0).max(8.0)
                } else {
                    this.tab_bounds
                        .borrow()
                        .last()
                        .map(|b| f32::from(b.origin.x) + f32::from(b.size.width) + 24.0)
                        .unwrap_or(240.0)
                };
                let anchor_y = (tab_height() + 6.0).max(f32::from(event.position().y));
                open_new_tab_kind_menu(this, Point::new(px(anchor_x), px(anchor_y)), window, cx);
                cx.stop_propagation();
            }))
            .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new(text("tab.new-menu")).build(window, cx));
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        let dropdown_btn = crate::scenario::button_probe::observe_control(dropdown_btn, "doc-tab-new-menu".into());

        Some(
            h_flex()
                .flex_none()
                .items_center()
                .h_full()
                .gap(px(NEW_CONTROLS_GAP))
                .pl(px(NEW_CONTROLS_PAD_L))
                .child(plus_btn)
                .child(dropdown_btn),
        )
    } else {
        None
    };
    #[cfg(target_family = "wasm")]
    let new_controls: Option<Div> = None;

    let drag_spacer = apply_title_drag(
        div().flex_1().when(spacer_min > 0.0, |d| d.min_w(px(spacer_min))).when(spacer_min == 0.0, |d| d.min_w_0()).h_full(),
        window,
    );

    let scroll = editor.tab_bar_scroll.clone();
    let dragging = active_drag.is_some();
    // K0289: the first frame the strip scrolls in (its scroll has no bounds yet), GPUI takes the request to show the selected tab before it
    // knows that the strip scrolls sideways, and drops it: ask again after this frame.
    let unplaced = !single_tab && f32::from(editor.tab_bar_scroll.bounds().size.width) <= 0.0;
    let bar = h_flex()
        .id("document-tab-bar")
        .relative()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .h_full()
        .items_center()
        .when(incoming_insert.is_some(), |d| d.bg(shade(0.0, 0.05)))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    *strip_bounds_store.borrow_mut() = bounds;
                    // K0289: the tabs were fitted to `bar_w`; when the bar is laid out wider or narrower (the window resized), fit them again
                    // in the next frame and bring the selected tab back into sight.
                    if unplaced || (!single_tab && (f32::from(bounds.size.width) - bar_w).abs() > 0.5) {
                        if !dragging {
                            scroll.scroll_to_item(active_idx);
                        }
                        window.request_animation_frame();
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
        .child(strip)
        .children(new_controls)
        .child(drag_spacer);
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    let bar = crate::scenario::button_probe::observe_control(bar, "document-tab-bar".into());
    bar.into_any_element()
}

/// Floating drag preview while dragging a tab (`K0214` D46 / Q36; `K0257` D3 / D4 / R04 / R06 / R07).
///
/// While inside the vertical clamp band (`SameWindow`, or always on Web / single-window mobile),
/// locks Y strictly to `drag.tab_top`, clamps X to `drag.strip.dragged_left()`, and renders the
/// active-tab card with bottom-left / bottom-right inverted concave R flares.
/// Once outside the `0.5 * H` margin on desktop multi-window, tracks the cursor freely with the
/// detach badge.
pub(crate) fn render_tab_drag_preview(
    editor: &BaseEditor,
    window: &Window,
    cx: &Context<BaseEditor>,
) -> Option<AnyElement> {
    let drag = editor.tab_drag.as_ref().filter(|d| d.dragging)?;
    let tab = editor.tabs.get(drag.from)?;
    let accent = cx.theme().tokens.accent;
    let active_bg = cx.theme().background;
    let border_hsla: Hsla = rgb(BORDER).into();
    let icon_name = crate::format::info(tab.format.kind()).icon;
    let icon_color = rgb(format_color(tab.format.kind()));
    let label = tab.display_label();
    let dirty = editor.tab_is_dirty_at(drag.from);
    let tab_h = tab_height();
    let (x, y) = preview_origin(drag, window);

    let preview: AnyElement = if is_in_strip_visual(drag.destination) {
        let dragged_w = drag.strip.width(drag.document_id);
        // K0289: the card shows what a tab of its width shows (a narrow tab is dragged as its icon). The card is not pressed, so it is
        // laid out as a tab other than the selected one (the icon before the close button), less the selected tab's borders.
        let ellipsis_w = measure_tab_text(window, "…", 12.5, FontWeight::MEDIUM);
        let dot_w = measure_tab_text(window, "●", 10.0, FontWeight::NORMAL);
        let parts = tab_parts(
            dragged_w - TAB_ACTIVE_BORDER_X,
            false,
            if dirty { TAB_PART_GAP + dot_w } else { 0.0 },
            ellipsis_w,
            ibis_office_base::touch_mode::now(),
        );
        let card = h_flex()
            .w(px(dragged_w))
            .h(px(tab_h))
            .px(px(TAB_PAD_X))
            .gap(px(TAB_PART_GAP))
            .items_center()
            .overflow_hidden()
            .when(!parts.name && !parts.close, |d| d.justify_center())
            .rounded_t(px(TAB_CORNER_RADIUS))
            .bg(active_bg)
            .text_color(rgb(TEXT))
            .border_t_1()
            .border_l_1()
            .border_r_1()
            .border_color(rgb(BORDER))
            .shadow_sm()
            .child(Icon::new(Material::fill(icon_name)).size(px(TAB_ICON)).flex_none().text_color(icon_color))
            .when(parts.name, |d| {
                d.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .line_height(px(tab_h))
                        .truncate()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .child(label),
                )
            })
            .when(dirty && parts.name, |d| {
                d.child(div().flex_none().text_size(px(10.)).text_color(rgb(ICON)).child("●"))
            })
            .when(parts.close, |d| d.child(
                div()
                    .flex_none()
                    .size(px(tab_close()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(ICON))
                    .child(Icon::new(Material("close")).size(px(12.))),
            ));
        div()
            .id("tab-drag-preview")
            .relative()
            .px(px(TAB_CORNER_RADIUS))
            .child(card)
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let card_bounds = Bounds::new(
                            point(bounds.origin.x + px(TAB_CORNER_RADIUS), bounds.origin.y),
                            size(px(dragged_w), bounds.size.height),
                        );
                        paint_tab_bottom_flares(card_bounds, active_bg, border_hsla, window);
                    },
                )
                .absolute()
                .inset_0(),
            )
            .into_any_element()
    } else {
        #[cfg(not(target_family = "wasm"))]
        let detach_hint: Option<SharedString> = match drag.destination {
            TabDragDestination::Detach if !crate::mobile_os::is_single_window() => {
                if editor.tabs.len() <= 1 {
                    Some(text("tab.drag-move-window"))
                } else {
                    Some(text("tab.drag-new-window"))
                }
            }
            _ => None,
        };
        #[cfg(target_family = "wasm")]
        let detach_hint: Option<SharedString> = None;

        v_flex()
            .id("tab-drag-preview")
            .gap(px(4.))
            .child(
                h_flex()
                    .max_w(px(TAB_MAX_WIDTH + 24.0))
                    .h(px(tab_h))
                    .px(px(10.))
                    .gap(px(6.))
                    .items_center()
                    .rounded(px(TAB_CORNER_RADIUS))
                    .bg(cx.theme().popover)
                    .text_color(rgb(TEXT))
                    .border_1()
                    .when(detach_hint.is_some(), |d| d.border_color(accent))
                    .when(detach_hint.is_none(), |d| d.border_color(rgb(BORDER)))
                    .shadow_md()
                    .opacity(0.92)
                    .child(Icon::new(Material::fill(icon_name)).size(px(TAB_ICON)).flex_none().text_color(icon_color))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .child(label),
                    )
                    .when(dirty, |d| {
                        d.child(div().flex_none().text_size(px(10.)).text_color(rgb(ICON)).child("●"))
                    }),
            )
            .when_some(detach_hint, |d, hint| {
                d.child(
                    h_flex()
                        .id("tab-drag-detach-badge")
                        .px(px(TAB_PAD_X))
                        .py(px(3.))
                        .gap(px(5.))
                        .items_center()
                        .rounded(px(4.))
                        .bg(cx.theme().popover)
                        .border_1()
                        .border_color(accent)
                        .text_color(rgb(TEXT))
                        .text_xs()
                        .shadow_sm()
                        .child(Icon::new(Material("open_in_new")).size(px(12.)).text_color(accent))
                        .child(hint),
                )
            })
            .into_any_element()
    };

    Some(
        deferred(
            anchored()
                .position(point(px(x), px(y)))
                .anchor(Anchor::TopLeft)
                .child(preview),
        )
        .with_priority(gpui_kit::base::POPUP_PRIORITY)
        .into_any_element(),
    )
}

/// Shared 4-kind new-tab menu entries (`K0256` `+ ▼` and `K0269` `< 720px` title menu).
pub(crate) fn new_tab_kind_entries() -> Vec<MenuEntry> {
    let kinds = [
        ("tab.new.document", Kind::Document, "file.new.document"),
        ("tab.new.workbook", Kind::Workbook, "file.new.workbook"),
        ("tab.new.presentation", Kind::Presentation, "file.new.presentation"),
        ("tab.new.diagram", Kind::Diagram, "file.new.diagram"),
    ];
    kinds
        .into_iter()
        .map(|(id, kind, label_key)| {
            MenuItem::new(id, label_key)
                .format_mark(format_color(kind), crate::format::info(kind).icon)
                .on(move |this, window, cx| {
                    this.new_tab_of_kind(kind, window, cx);
                })
                .into()
        })
        .collect()
}

/// Stable static probe IDs for open tabs listed inside the `< 720px` title `PopupMenu` (`K0269`).
fn narrow_tab_switch_id(index: usize) -> &'static str {
    const IDS: [&str; 32] = [
        "tab.narrow.switch.0", "tab.narrow.switch.1", "tab.narrow.switch.2", "tab.narrow.switch.3",
        "tab.narrow.switch.4", "tab.narrow.switch.5", "tab.narrow.switch.6", "tab.narrow.switch.7",
        "tab.narrow.switch.8", "tab.narrow.switch.9", "tab.narrow.switch.10", "tab.narrow.switch.11",
        "tab.narrow.switch.12", "tab.narrow.switch.13", "tab.narrow.switch.14", "tab.narrow.switch.15",
        "tab.narrow.switch.16", "tab.narrow.switch.17", "tab.narrow.switch.18", "tab.narrow.switch.19",
        "tab.narrow.switch.20", "tab.narrow.switch.21", "tab.narrow.switch.22", "tab.narrow.switch.23",
        "tab.narrow.switch.24", "tab.narrow.switch.25", "tab.narrow.switch.26", "tab.narrow.switch.27",
        "tab.narrow.switch.28", "tab.narrow.switch.29", "tab.narrow.switch.30", "tab.narrow.switch.31",
    ];
    IDS.get(index).copied().unwrap_or("tab.narrow.switch")
}

/// Open the `< 720px` narrow title file-name tap menu using the shared `PopupMenu` (`BaseEditor::open_popup_entries`, `K0269` D2/D3/D6).
/// Order (strict per `K0269`):
/// - Upper section: all open tabs in order (format icon/color, active checkmark, dirty `●`, switch on click),
///   tab close (`tab.close`, optional `tab.close-others`), and 4-kind new-tab items (when not host-connected).
/// - Horizontal separator (`MenuEntry::Separator`).
/// - Lower section: shared file-name items (`rename_file.rs::file_name_menu_entries_for_tab`, identical to `K0267`).
pub(crate) fn open_narrow_title_tab_menu(
    editor: &mut BaseEditor,
    position: Point<Pixels>,
    window: &mut Window,
    cx: &mut Context<BaseEditor>,
) {
    if editor.dialog_is_modal() || !editor.has_document {
        return;
    }
    let active_idx = editor.active_tab;
    let active_doc_id = editor.active_document_id();
    let tab_count = editor.tabs.len();
    let on_host = crate::host::is_connected();

    let mut entries: Vec<MenuEntry> = Vec::new();
    for i in 0..tab_count {
        let tab = &editor.tabs[i];
        let doc_id = tab.document_id;
        let kind = tab.format.kind();
        let dirty = editor.tab_is_dirty_at(i);
        let label = if dirty {
            format!("● {}", tab.display_label())
        } else {
            tab.display_label().to_string()
        };
        entries.push(
            MenuItem::new(narrow_tab_switch_id(i), label)
                .format_mark(format_color(kind), crate::format::info(kind).icon)
                .checked(i == active_idx)
                .on(move |this, window, cx| {
                    if let Some(cur) = this.tab_index_by_document_id(doc_id) {
                        this.select_tab(cur, window, cx);
                    }
                })
                .into(),
        );
    }

    entries.push(
        MenuItem::tr("tab.close")
            .icon("close")
            .on(move |this, window, cx| {
                if let Some(cur) = this.tab_index_by_document_id(active_doc_id) {
                    this.close_tab(cur, window, cx);
                }
            })
            .into(),
    );
    if tab_count >= 2 && !on_host {
        entries.push(
            MenuItem::tr("tab.close-others")
                .icon("close")
                .on(move |this, window, cx| {
                    if let Some(cur) = this.tab_index_by_document_id(active_doc_id)
                        && this.tabs.len() >= 2
                    {
                        this.close_other_tabs(cur, window, cx);
                    }
                })
                .into(),
        );
    }
    if !on_host {
        entries.extend(new_tab_kind_entries());
    }

    if let Some(file_items) = editor.file_name_menu_entries_for_tab(active_doc_id, true)
        && !file_items.is_empty()
    {
        entries.push(MenuEntry::Separator);
        entries.extend(file_items);
    }

    editor.open_popup_entries(entries, position, window, cx);
}

/// Open the `+ ▼` new-tab kind selector using the shared `PopupMenu` (`BaseEditor::open_popup_entries`, K0256).
#[cfg(not(target_family = "wasm"))]
pub(crate) fn open_new_tab_kind_menu(
    editor: &mut BaseEditor,
    position: Point<Pixels>,
    window: &mut Window,
    cx: &mut Context<BaseEditor>,
) {
    editor.open_popup_entries(new_tab_kind_entries(), position, window, cx);
}

/// Open the tab right-click context menu using the shared `PopupMenu` (`BaseEditor::open_popup_entries`, K0256).
/// Every item resolves the target tab by its immutable `document_id` so closing the tab externally
/// while the menu is open never panics or acts on another tab (K0256 T10).
pub(crate) fn open_tab_context_menu(
    editor: &mut BaseEditor,
    tab_idx: usize,
    position: Point<Pixels>,
    window: &mut Window,
    cx: &mut Context<BaseEditor>,
) {
    let Some(tab_doc_id) = editor.tabs.get(tab_idx).map(|t| t.document_id) else {
        return;
    };
    let tab_count = editor.tabs.len();
    let can_left = tab_idx > 0;
    let can_right = tab_idx + 1 < tab_count;
    let can_close_others = tab_count >= 2;

    // K0267: upper section = shared file-name items (`rename_file.rs`), separator, lower section = tab operations.
    let mut entries: Vec<MenuEntry> = editor
        .file_name_menu_entries_for_tab(tab_doc_id, true)
        .unwrap_or_default();
    if !entries.is_empty() {
        entries.push(MenuEntry::Separator);
    }
    entries.extend([
        MenuItem::new("tab.move-left", "tab.move-left")
            .disabled(!can_left)
            .on(move |this, window, cx| {
                if let Some(cur) = this.tabs.iter().position(|t| t.document_id == tab_doc_id)
                    && cur > 0
                {
                    move_document_tab(this, cur, cur - 1, window, cx);
                }
            })
            .into(),
        MenuItem::new("tab.move-right", "tab.move-right")
            .disabled(!can_right)
            .on(move |this, window, cx| {
                if let Some(cur) = this.tabs.iter().position(|t| t.document_id == tab_doc_id)
                    && cur + 1 < this.tabs.len()
                {
                    move_document_tab(this, cur, cur + 1, window, cx);
                }
            })
            .into(),
    ]);

    #[cfg(not(target_family = "wasm"))]
    if !crate::mobile_os::is_single_window() {
        let can_detach = tab_count >= 2;
        entries.push(
            MenuItem::new("window.move-tab-to-new-window", "window.move-tab-to-new-window")
                .disabled(!can_detach)
                .on(move |this, window, cx| {
                    let Some(tab_idx) = this.tabs.iter().position(|t| t.document_id == tab_doc_id) else {
                        return;
                    };
                    if this.tabs.len() >= 2 {
                        detach_document_tab(this, tab_idx, None, window, cx);
                    }
                })
                .into(),
        );
        // T28 / Q40 / D47: enumerate other open document windows so tabs can be moved across
        // windows even without global drag coordinates (e.g. Wayland or keyboard/mouse accessibility).
        let mut other_windows: Vec<(AnyWindowHandle, EntityId, SharedString)> = Vec::new();
        for doc in &editor.open_documents {
            if doc.id == editor.entity_id
                || !doc.active_in_window
                || other_windows.iter().any(|(_, id, _)| *id == doc.id)
            {
                continue;
            }
            other_windows.push((doc.window, doc.id, doc.name.clone()));
        }
        for doc in &editor.open_documents {
            if doc.id == editor.entity_id || other_windows.iter().any(|(_, id, _)| *id == doc.id) {
                continue;
            }
            other_windows.push((doc.window, doc.id, doc.name.clone()));
        }
        for (target_window, target_entity, title) in other_windows {
            let row_label: SharedString = format_i18n("tab.move-to-window", &[("name", &title)]).into();
            entries.push(
                MenuItem::new("tab.move-to-window", row_label)
                    .on(move |this, window, cx| {
                        let Some(tab_idx) = this.tabs.iter().position(|t| t.document_id == tab_doc_id) else {
                            return;
                        };
                        transfer_tab_to_window(
                            this,
                            tab_idx,
                            target_window,
                            target_entity,
                            None,
                            false,
                            window,
                            cx,
                        );
                    })
                    .into(),
            );
        }
    }

    entries.push(MenuEntry::Separator);
    entries.push(
        MenuItem::new("tab.close", "tab.close")
            .on(move |this, window, cx| {
                if let Some(cur) = this.tabs.iter().position(|t| t.document_id == tab_doc_id) {
                    this.close_tab(cur, window, cx);
                }
            })
            .into(),
    );
    entries.push(
        MenuItem::new("tab.close-others", "tab.close-others")
            .disabled(!can_close_others)
            .on(move |this, window, cx| {
                if let Some(cur) = this.tabs.iter().position(|t| t.document_id == tab_doc_id)
                    && this.tabs.len() >= 2
                {
                    this.close_other_tabs(cur, window, cx);
                }
            })
            .into(),
    );

    editor.open_popup_entries(entries, position, window, cx);
}

/// D45 confirmation dialog shown when transferring the sole tab out of a window that still holds
/// a pending AI proposal (`K0214` T25 / Q35). Uses the common `message_box` + `action_bar` component.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn render_tab_transfer_confirm_dialog(
    editor: &BaseEditor,
    cx: &mut Context<BaseEditor>,
) -> impl IntoElement {
    let confirm = ActionDefinition::new(
        "tab-transfer-confirm-ok",
        text("tab.transfer-proposal-confirm.move"),
        ActionButtonKind::Destructive,
    )
    .on_click(cx.listener(|this, _, window, cx| {
        this.confirm_pending_tab_transfer(window, cx);
    }));
    let cancel = ActionDefinition::new(
        "tab-transfer-confirm-cancel",
        text("shell.action.cancel"),
        ActionButtonKind::Normal,
    )
    .on_click(cx.listener(|this, _, _, cx| {
        this.cancel_pending_tab_transfer(cx);
    }));
    let actions = action_bar().action(confirm).action(cancel);
    crate::message_box::message_box(
        "tab-transfer-confirm-dialog",
        text("tab.transfer-proposal-confirm.title"),
        text("tab.transfer-proposal-confirm.message"),
        actions,
        &editor.msgbox,
        true,
        cx,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// K0289: with room, each tab has its own width; without, the widest are cut to one whole width; then icons, the selected keeps its close button.
    #[test]
    fn k0289_fit_tab_widths_shrinks_evenly_down_to_the_icon() {
        let natural = [150.0, 120.0, 100.0, 92.0];
        assert_eq!(fit_tab_widths(&natural, 0, 500.0), natural.to_vec());
        let w = fit_tab_widths(&natural, 0, 400.0);
        assert!(w.iter().sum::<f32>() <= 400.0 && w[0] == w[1] && w[2] <= w[0] && w[3] <= w[0], "{w:?}");
        let w = fit_tab_widths(&natural, 1, 200.0);
        assert!(w.iter().sum::<f32>() <= 200.0 && (w[0] - w[2]).abs() < 0.5 && w[1] >= tab_active_min_width(), "{w:?}");
        let w = fit_tab_widths(&natural, 2, 50.0);
        assert_eq!(w, vec![TAB_ICON_ONLY_WIDTH, TAB_ICON_ONLY_WIDTH, tab_active_min_width(), TAB_ICON_ONLY_WIDTH]);
        // Never wider in less room.
        let mut before = f32::MAX;
        for room in (100..=500).rev().step_by(7) {
            let hi = fit_tab_widths(&natural, 0, room as f32).iter().copied().fold(0.0, f32::max);
            assert!(hi <= before);
            before = hi;
        }
    }

    /// K0289: an icon tab shows its icon alone; the close button of another tab needs Chromium's 68 px of contents (100 by touch); the selected
    /// tab keeps its close button and shows the icon when it fits beside it.
    #[test]
    fn k0289_tab_parts_follow_chromium() {
        let p = |w, a, t| tab_parts(w, a, 0.0, 10.0, t);
        assert_eq!(p(30.0, false, false), TabParts { icon: true, name: false, close: false });
        assert_eq!(p(60.0, false, false), TabParts { icon: true, name: true, close: false });
        assert_eq!(p(84.0, false, false), TabParts { icon: true, name: true, close: true });
        assert!(!p(110.0, false, true).close && p(116.0, false, true).close);
        assert_eq!(p(36.0, true, false), TabParts { icon: false, name: false, close: true });
        assert_eq!(p(55.0, true, false), TabParts { icon: true, name: false, close: true });
        assert_eq!(p(100.0, true, false), TabParts { icon: true, name: true, close: true });
    }
}
