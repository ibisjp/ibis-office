// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0193: the words of the AI assistant's panel are selected by a drag of the pointer; when the pointer is let go a small button with the copy icon stands at the lower right of the selection's last
//! character and copies it; ⌘C (Ctrl+C on Windows and Linux) copies it too. Design: `tasks/doc/test-design/K0193.md`.
//!
//! The words are drawn as texts (`StyledText`), one for each paragraph of a reply, of the user's words or of a card: a *leaf*. A leaf is asked of the panel as it is drawn (`Select::hook`): it
//! says which part of it is selected and is entered, with its layout, in the list of the leaves of the frame. The pointer's positions are turned into (leaf, character) by those layouts, the
//! selection is two such places, and what is copied is the text of the leaves between them (the text as it is shown: no mark of Markdown).
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui_kit::*;

use crate::editor::BaseEditor;
use crate::i18n::text;
use crate::markdown_view::LeafMark;
use crate::shape_gesture::moved;

/// The key context of the conversation (while it has the focus): ⌘C and Esc are the selection's.
pub const KEY_CONTEXT: &str = "AiLog";

actions!(ai_select, [AiCopySelection, AiClearSelection]);

/// The keys of the conversation.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new(&format!("{}-c", crate::app::secondary_modifier()), AiCopySelection, Some(KEY_CONTEXT)), KeyBinding::new("escape", AiClearSelection, Some(KEY_CONTEXT))]);
}

/// The mark of the copy button (the scenarios read where it is).
const BUTTON_ID: &str = "ai-panel-copy-selection";
/// The side of the button, and of its icon.
const BUTTON_SIDE: f32 = 24.;
const ICON_SIZE: f32 = 16.;

/// Where a part is drawn, for the scenarios (nothing in the app).
fn probe(id: &str, bounds: Bounds<Pixels>) {
    #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
    crate::scenario::button_probe::record_bounds(id, bounds);
    #[cfg(not(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm"))))]
    let _ = (id, bounds);
}

/// A place in the words: the bubble (the message's number; the answer coming and the cards have numbers after the messages'), the leaf of it, and the byte of its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    bubble: usize,
    leaf: usize,
    offset: usize,
}

struct Leaf {
    bubble: usize,
    ordinal: usize,
    text: String,
    layout: TextLayout,
    ready: Rc<Cell<bool>>,
    /// A table cell that is beside another: a tab, not a line, comes before it in what is copied.
    beside: bool,
}

/// What the conversation keeps of the selection (the editor's `ai_chat.select`).
#[derive(Default)]
pub struct Select {
    leaves: Vec<Leaf>,
    /// The bubbles' places (the press that begins a selection is in one).
    bubbles: Vec<Rc<Cell<Option<Bounds<Pixels>>>>>,
    anchor: Option<Pos>,
    focus: Option<Pos>,
    /// The press that may become a drag: where it was and the place under it.
    press: Option<(Point<Pixels>, Pos)>,
    /// The pointer is dragging a selection (shared with the links: a press that drags is no click on a link).
    dragging: Rc<Cell<bool>>,
    /// Where the copy button was drawn last.
    button: Rc<Cell<Option<Bounds<Pixels>>>>,
    focus_handle: Option<FocusHandle>,
}

pub type Shared = Rc<RefCell<Select>>;

impl Select {
    /// A new frame is drawn: the leaves of the last are not the leaves now.
    pub fn begin_frame(&mut self) {
        self.leaves.clear();
        self.bubbles.clear();
    }

    pub fn focus_handle(&mut self, cx: &mut App) -> FocusHandle {
        self.focus_handle.get_or_insert_with(|| cx.focus_handle()).clone()
    }

    /// The selection's two ends, the first before the second; `None` when nothing is selected.
    fn span(&self) -> Option<(Pos, Pos)> {
        let (a, b) = (self.anchor?, self.focus?);
        (a != b).then(|| if a <= b { (a, b) } else { (b, a) })
    }

    pub fn has_selection(&self) -> bool {
        self.span().is_some()
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging.get()
    }

    pub fn clear(&mut self) {
        self.anchor = None;
        self.focus = None;
        self.press = None;
        self.dragging.set(false);
    }

    /// A bubble is drawn: its place is kept as it is painted (`bubble_place`).
    pub fn bubble(&mut self) -> Rc<Cell<Option<Bounds<Pixels>>>> {
        let place = Rc::new(Cell::new(None));
        self.bubbles.push(place.clone());
        place
    }

    /// A leaf is drawn: it is entered, and told which part of it is selected.
    fn enter(&mut self, bubble: usize, ordinal: usize, text: &str, beside: bool, layout: &TextLayout) -> LeafMark {
        let ready = Rc::new(Cell::new(false));
        let selected = self.span().and_then(|(start, end)| {
            let key = (bubble, ordinal);
            if key < (start.bubble, start.leaf) || key > (end.bubble, end.leaf) {
                return None;
            }
            let from = if key == (start.bubble, start.leaf) { start.offset } else { 0 };
            let to = if key == (end.bubble, end.leaf) { end.offset } else { text.len() };
            let (from, to) = (from.min(text.len()), to.min(text.len()));
            (from < to).then_some(from..to)
        });
        self.leaves.push(Leaf { bubble, ordinal, text: text.to_string(), layout: layout.clone(), ready: ready.clone(), beside });
        LeafMark { selected, ready, dragging: self.dragging.clone() }
    }

    /// The place in the words nearest to the point: the leaf whose place is nearest (by the lines first, then across), and the character in it.
    fn locate(&self, at: Point<Pixels>) -> Option<Pos> {
        let mut best: Option<(f32, f32, &Leaf)> = None;
        for leaf in self.leaves.iter().filter(|l| l.ready.get()) {
            let b = leaf.layout.bounds();
            let gap = |value: Pixels, low: Pixels, high: Pixels| f32::from((low - value).max(value - high).max(px(0.)));
            let (dy, dx) = (gap(at.y, b.top(), b.bottom()), gap(at.x, b.left(), b.right()));
            if best.as_ref().is_none_or(|(y, x, _)| (dy, dx) < (*y, *x)) {
                best = Some((dy, dx, leaf));
            }
        }
        let (_, _, leaf) = best?;
        let index = match leaf.layout.index_for_position(at) {
            Ok(i) | Err(i) => i,
        };
        let mut offset = index.min(leaf.text.len());
        while !leaf.text.is_char_boundary(offset) {
            offset -= 1;
        }
        Some(Pos { bubble: leaf.bubble, leaf: leaf.ordinal, offset })
    }

    fn in_a_bubble(&self, at: Point<Pixels>) -> bool {
        self.bubbles.iter().any(|b| b.get().is_some_and(|b| b.contains(&at)))
    }

    /// The button of the mouse goes down in the conversation. Returns whether the picture changes.
    pub fn down(&mut self, at: Point<Pixels>) -> bool {
        if self.button.get().is_some_and(|b| b.contains(&at)) {
            return false;
        }
        let had = self.has_selection();
        self.clear();
        if self.in_a_bubble(at) {
            self.press = self.locate(at).map(|pos| (at, pos));
        }
        had
    }

    /// The pointer moves with the button down. Returns whether the picture changes.
    pub fn drag(&mut self, at: Point<Pixels>) -> bool {
        let Some((from, pos)) = self.press else { return false };
        if !self.dragging.get() && !moved(from, at) {
            return false;
        }
        self.dragging.set(true);
        self.anchor = Some(pos);
        self.focus = self.locate(at).or(self.focus);
        true
    }

    /// The button is let go: the drag ends (the copy button comes).
    pub fn up(&mut self, at: Point<Pixels>) -> bool {
        let was = self.dragging.get();
        if was {
            self.focus = self.locate(at).or(self.focus);
        }
        self.dragging.set(false);
        self.press = None;
        was
    }

    /// The words selected, as they are shown: the paragraphs in the order they are drawn, a line between them (a tab between the cells of a row).
    pub fn selected_text(&self) -> Option<String> {
        let (start, end) = self.span()?;
        let mut out = String::new();
        let mut first = true;
        for leaf in &self.leaves {
            let key = (leaf.bubble, leaf.ordinal);
            if key < (start.bubble, start.leaf) || key > (end.bubble, end.leaf) {
                continue;
            }
            let from = if key == (start.bubble, start.leaf) { start.offset } else { 0 };
            let to = if key == (end.bubble, end.leaf) { end.offset } else { leaf.text.len() };
            let (from, to) = (from.min(leaf.text.len()), to.min(leaf.text.len()));
            if from >= to {
                continue;
            }
            if !first {
                out.push(if leaf.beside { '\t' } else { '\n' });
            }
            out.push_str(&leaf.text[from..to]);
            first = false;
        }
        (!out.is_empty()).then_some(out)
    }

    /// Where the selection's last character is (the top left of the character, and the line's height), when the leaf has been laid out.
    fn end_place(&self) -> Option<(Point<Pixels>, Pixels)> {
        let (_, end) = self.span()?;
        let leaf = self.leaves.iter().find(|l| l.bubble == end.bubble && l.ordinal == end.leaf && l.ready.get())?;
        Some((leaf.layout.position_for_index(end.offset)?, leaf.layout.line_height()))
    }
}

/// The hook of the Markdown and plain views for the bubble `bubble`: each paragraph asked for is a leaf of it, in order.
pub fn hook(shared: &Shared, bubble: usize) -> impl Fn(&str, bool, &TextLayout) -> LeafMark + 'static {
    let shared = shared.clone();
    let next = Cell::new(0usize);
    move |text, beside, layout| {
        let ordinal = next.get();
        next.set(ordinal + 1);
        shared.borrow_mut().enter(bubble, ordinal, text, beside, layout)
    }
}

/// A bubble's or a card's holder: it is drawn where its place is kept (the press that begins a selection is in one) and, for a message, marked for the scenarios.
pub fn with_place(holder: Div, shared: &Shared, mark: Option<String>) -> Div {
    let place = shared.borrow_mut().bubble();
    holder.relative().child(
        canvas(
            |_, _, _| (),
            move |bounds, _, _, _| {
                place.set(Some(bounds));
                if let Some(mark) = &mark {
                    probe(mark, bounds);
                }
            },
        )
        .absolute()
        .inset_0(),
    )
}

/// A holder marked for the scenarios (where it is drawn; nothing in the app).
pub fn marked<E: ParentElement + Styled>(holder: E, mark: String) -> E {
    holder.relative().child(canvas(|_, _, _| (), move |bounds, _, _, _| probe(&mark, bounds)).absolute().inset_0())
}

impl BaseEditor {
    /// ⌘C / the copy button: the selected words go to the clipboard (the selection stays). Returns whether there were words.
    pub(crate) fn ai_copy_selection(&mut self, cx: &mut Context<Self>) -> bool {
        let words = self.ai_chat.select.borrow().selected_text();
        match words {
            Some(words) => {
                cx.write_to_clipboard(ClipboardItem::new_string(words));
                true
            }
            None => false,
        }
    }
}

/// The layer over the conversation: it keeps the conversation's place (`ai-panel-log`) and, when the pointer is let go over a selection, draws the copy button at the lower right of its last
/// character (inside the conversation's view). It is the last child, so the texts are laid out before it asks where a character is.
pub fn layer(shared: &Shared, editor: Entity<BaseEditor>, foreground: Hsla, background: Hsla, border: Hsla) -> impl IntoElement {
    let shared = shared.clone();
    let tooltip: SharedString = text("shell.ai.panel.copy-selection");
    canvas(
        move |bounds, window, cx| {
            probe("ai-panel-log", bounds);
            let (selecting, place) = {
                let s = shared.borrow();
                (s.has_selection() && !s.is_dragging(), s.end_place())
            };
            let slot = shared.borrow().button.clone();
            slot.set(None);
            let Some((at, line)) = place.filter(|_| selecting) else { return (shared.clone(), None) };
            // The end of the selection is out of the view (scrolled away): no button.
            if at.y + line < bounds.top() || at.y > bounds.bottom() {
                return (shared.clone(), None);
            }
            let side = px(BUTTON_SIDE);
            let left = (at.x + px(2.)).min(bounds.right() - side).max(bounds.left());
            let top = (at.y + line).min(bounds.bottom() - side).max(bounds.top());
            let mut button = div()
                .id(BUTTON_ID)
                .size(side)
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .bg(background)
                .border_1()
                .border_color(border)
                .shadow_sm()
                .cursor_pointer()
                .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tooltip.clone()).build(window, cx))
                .child(crate::chrome::icon("content_copy", ICON_SIZE, foreground))
                .on_click(move |_, _, cx| {
                    editor.update(cx, |this, cx| {
                        this.ai_copy_selection(cx);
                    });
                })
                .into_any_element();
            button.prepaint_as_root(point(left, top), size(AvailableSpace::Definite(side), AvailableSpace::Definite(side)), window, cx);
            slot.set(Some(Bounds::new(point(left, top), size(side, side))));
            (shared.clone(), Some(button))
        },
        move |_, state, window, cx| {
            if let (shared, Some(mut button)) = state {
                button.paint(window, cx);
                if let Some(bounds) = shared.borrow().button.get() {
                    probe(BUTTON_ID, bounds);
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

/// The conversation's mouse and keys (K0193): press, drag and release select; a press elsewhere, and Esc, clear; ⌘C copies.
pub fn wire(log: Stateful<Div>, handle: &FocusHandle, cx: &mut Context<BaseEditor>) -> Stateful<Div> {
    log.track_focus(handle)
        .key_context(KEY_CONTEXT)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, event: &MouseDownEvent, window, cx| {
                let shared = this.ai_chat.select.clone();
                let handle = shared.borrow_mut().focus_handle(cx);
                if !shared.borrow().button.get().is_some_and(|b| b.contains(&event.position)) {
                    window.focus(&handle, cx);
                }
                if shared.borrow_mut().down(event.position) {
                    cx.notify();
                }
            }),
        )
        .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
            if event.pressed_button == Some(MouseButton::Left) && this.ai_chat.select.clone().borrow_mut().drag(event.position) {
                cx.notify();
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, event: &MouseUpEvent, _, cx| {
                if this.ai_chat.select.clone().borrow_mut().up(event.position) {
                    cx.notify();
                }
            }),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(|this, event: &MouseUpEvent, _, cx| {
                if this.ai_chat.select.clone().borrow_mut().up(event.position) {
                    cx.notify();
                }
            }),
        )
        .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _, cx| {
            let shared = this.ai_chat.select.clone();
            let on_button = shared.borrow().button.get().is_some_and(|b| b.contains(&event.position));
            if !on_button && shared.borrow().has_selection() {
                shared.borrow_mut().clear();
                cx.notify();
            }
        }))
        .on_action(cx.listener(|this, _: &AiCopySelection, _, cx| {
            if !this.ai_copy_selection(cx) {
                cx.propagate();
            }
        }))
        .on_action(cx.listener(|this, _: &AiClearSelection, _, cx| {
            let shared = this.ai_chat.select.clone();
            if shared.borrow().has_selection() {
                shared.borrow_mut().clear();
                cx.notify();
            } else {
                cx.propagate();
            }
        }))
}
