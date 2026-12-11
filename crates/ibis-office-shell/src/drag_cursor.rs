// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A drag in the document area keeps the cursor it started with, on the three screens (K0142, `tasks/doc/test-design/K0142-cursor.md`
//! C4, T32): Word, Excel and PowerPoint keep the cursor of the place pressed while the button is down (a heading dragged over the cells
//! keeps the heading's arrow, a column's border dragged keeps the sizing arrows, the selection bar dragged over the text keeps its
//! arrow; measured, T27 `D` rows), and show the place's cursor again when the button is let go.
//!
//! `element`, in the editor's root, records at a left press in the document area the cursor the window showed there, and forgets it at
//! the release. While it is kept, it asks for it over the whole window, so the places the mouse passes do not change it.
//! A drag that has a cursor of its own (a sheet's cells moved or copied, the fill handle with Ctrl: `CursorPlace::CellsMoving` and the
//! rest) says so with `set`, and that one is kept from then on.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::*;

/// The cursor of the drag under way, if one is (shared by the editor's root and the element that asks for it).
#[derive(Clone, Default)]
pub struct DragCursor(Rc<Cell<Option<CursorStyle>>>);

impl DragCursor {
    /// A left press in `area` (the document area): the cursor shown there is kept until the release.
    fn press(&self, window: &Window, event: &MouseDownEvent, area: Option<Bounds<Pixels>>) {
        let inside = event.button == MouseButton::Left && area.is_some_and(|a| a.contains(&event.position));
        self.0.set(inside.then(|| window.requested_cursor_style()));
    }

    /// The button let go: the cursor of the place under the mouse again.
    pub fn release(&self) {
        self.0.set(None);
    }

    /// A drag whose own cursor is `style` (only while a drag is under way: nothing otherwise).
    pub fn set(&self, style: CursorStyle) {
        if self.0.get().is_some() {
            self.0.set(Some(style));
        }
    }

    /// The cursor kept now.
    pub fn kept(&self) -> Option<CursorStyle> {
        self.0.get()
    }

    /// The element that records the press in `area` (the document area) and forgets it at the release, both as the window gets them (a
    /// press on a part drawn over the root, such as a sheet's headings, does not reach the root's own listeners), and asks for the kept
    /// cursor over the whole window (a request of the window wins over the places' hitboxes). A move with no button down forgets it
    /// too (a release outside the window that did not come back).
    pub fn element(&self, area: Option<Bounds<Pixels>>) -> AnyElement {
        let kept = self.clone();
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let pressed = kept.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, _| {
                    if phase == DispatchPhase::Capture {
                        pressed.press(window, event, area);
                    }
                });
                let released = kept.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, _| {
                    if phase == DispatchPhase::Capture {
                        released.release();
                    }
                });
                let forget = kept.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, _| {
                    if phase == DispatchPhase::Capture && event.pressed_button.is_none() {
                        forget.release();
                    }
                });
                if let Some(style) = kept.kept() {
                    window.set_window_cursor_style(style);
                }
            },
        )
        .absolute()
        .size_0()
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::DragCursor;
    use gpui_kit::CursorStyle;

    #[test]
    fn set_only_while_a_drag_is_under_way() {
        let d = DragCursor::default();
        d.set(CursorStyle::ClosedHand);
        assert_eq!(d.kept(), None);
        d.0.set(Some(CursorStyle::OpenHand));
        d.set(CursorStyle::ClosedHand);
        assert_eq!(d.kept(), Some(CursorStyle::ClosedHand));
        d.release();
        assert_eq!(d.kept(), None);
    }
}
