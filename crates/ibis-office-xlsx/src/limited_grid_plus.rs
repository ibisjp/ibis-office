// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 限られたグリッド表示 (#273, T94): the + after the last column and below the last row, as a control the keyboard reaches. It takes a place in the Tab order, shows the focus (a thicker
//! border, as the table's check boxes do), and Space or Enter adds one (what a press does), the menu key opens the menu of the right press (insert several, shrink), Esc gives
//! the focus back to the sheet.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ibis_doc_model::sheet_command::Axis;

use crate::ext::*;
use crate::shell::chrome::PRIMARY_BUTTON_BG;
use crate::shell::editor::BaseEditor;
use super::sheet_ui::{HEADER_BACKGROUND, HEADER_LINE, HEADER_SELECTED, HEADER_TEXT};

#[derive(IntoElement)]
pub(crate) struct GridPlus {
    id: &'static str,
    tip: &'static str,
    axis: Axis,
    editor: Entity<BaseEditor>,
    focus: FocusHandle,
    frame: (Pixels, Pixels, Pixels, Pixels),
}

impl GridPlus {
    pub(crate) fn new(id: &'static str, tip: &'static str, axis: Axis, editor: Entity<BaseEditor>, focus: FocusHandle) -> Self {
        Self { id, tip, axis, editor, focus, frame: (px(0.), px(0.), px(0.), px(0.)) }
    }

    /// Where it is put: left, top, width, height.
    pub(crate) fn at(mut self, left: Pixels, top: Pixels, width: Pixels, height: Pixels) -> Self {
        self.frame = (left, top, width, height);
        self
    }
}

impl RenderOnce for GridPlus {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let (id, tip, axis) = (self.id, self.tip, self.axis);
        let focused = self.focus.is_focused(window);
        #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
        crate::shell::scenario::button_probe::record_focus(id, self.focus.clone());
        // The scenarios read where the + is drawn (an inner box of the same size: the probe makes its element relative).
        let inner = div().id(SharedString::from(format!("{id}-box"))).size_full().flex().items_center().justify_center().child("+");
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        let inner = crate::shell::scenario::button_probe::observe_control(inner, id.into());
        let (left, top, width, height) = self.frame;
        let (click, menu, key, down_focus) = (self.editor.clone(), self.editor.clone(), self.editor.clone(), self.focus.clone());
        div()
            .id(id)
            .role(gpui_kit::Role::Button)
            .aria_label(crate::shell::i18n::text(tip))
            .track_focus(&self.focus)
            .absolute()
            .left(left)
            .top(top)
            .w(width)
            .h(height)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(rgb(HEADER_BACKGROUND))
            .text_color(rgb(HEADER_TEXT))
            .border_1()
            .border_color(rgb(if focused { PRIMARY_BUTTON_BG } else { HEADER_LINE }))
            .when(focused, |d| d.border_2())
            .hover(|d| d.bg(rgb(HEADER_SELECTED)))
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(crate::shell::i18n::text(tip)).build(window, cx))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| down_focus.focus(window, cx))
            .on_click(move |_, _, cx| click.update(cx, |this, cx| this.grid_add(axis, 1, cx)))
            .on_mouse_down(MouseButton::Right, move |e: &MouseDownEvent, window, cx| {
                let position = e.position;
                menu.update(cx, |this, cx| this.grid_plus_menu(axis, position, window, cx));
                cx.stop_propagation();
            })
            // Enter and Tab are bound to the sheet's actions, which the + is inside of: the + takes them (Enter adds one, Tab goes on to the + of the rows or back to the sheet, Shift+Tab back).
            .on_action({
                let editor = self.editor.clone();
                move |_: &crate::sheet_ui::CellEnter, _, cx| editor.update(cx, |this, cx| this.grid_add(axis, 1, cx))
            })
            .on_action({
                let editor = self.editor.clone();
                move |_: &crate::SelectCellDown, _, cx| editor.update(cx, |this, cx| this.grid_add(axis, 1, cx))
            })
            .on_action({
                let editor = self.editor.clone();
                move |_: &crate::sheet_ui::CellTab, window, cx| editor.update(cx, |this, cx| this.grid_plus_tab(axis, true, window, cx))
            })
            .on_action({
                let editor = self.editor.clone();
                move |_: &crate::SelectCellRight, window, cx| editor.update(cx, |this, cx| this.grid_plus_tab(axis, true, window, cx))
            })
            .on_action({
                let editor = self.editor.clone();
                move |_: &crate::SelectCellLeft, window, cx| editor.update(cx, |this, cx| this.grid_plus_tab(axis, false, window, cx))
            })
            .on_action({
                let editor = self.editor.clone();
                move |_: &crate::CancelTool, window, cx| editor.update(cx, |this, cx| this.focus_handle.focus(window, cx))
            })
            .on_key_down(move |e: &KeyDownEvent, window, cx| {
                let k = &e.keystroke;
                match k.key.as_str() {
                    "space" | "enter" => key.update(cx, |this, cx| this.grid_add(axis, 1, cx)),
                    "menu" => {
                        let at = window.mouse_position();
                        key.update(cx, |this, cx| this.grid_plus_menu(axis, at, window, cx));
                    }
                    _ => return,
                }
                cx.stop_propagation();
            })
            .child(inner)
    }
}
