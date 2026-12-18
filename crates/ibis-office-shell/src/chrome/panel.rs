// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! One content/action layout for every right pane: flowing when it fits, sticky when it overflows.
use super::*;
#[derive(Clone, Copy, Default)]
pub(crate) struct PanelMeasurements {
    pub body: f32,
    pub footer: f32,
    pub room: f32,
}
fn measure(
    slot: u8,
    state: Rc<std::cell::Cell<PanelMeasurements>>,
    editor: WeakEntity<BaseEditor>,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, _, cx| {
            let mut m = state.get();
            let value = f32::from(b.size.height);
            let old = match slot {
                0 => m.body,
                1 => m.footer,
                _ => m.room,
            };
            if (old - value).abs() > 0.5 {
                match slot {
                    0 => m.body = value,
                    1 => m.footer = value,
                    _ => m.room = value,
                };
                state.set(m);
                let e = editor.clone();
                cx.defer(move |cx| {
                    let _ = e.update(cx, |_, cx| cx.notify());
                });
            }
        },
    )
    .absolute()
    .inset_0()
}
pub(crate) fn panel_contents(
    body: AnyElement,
    pinned: Option<AnyElement>,
    footer: Option<crate::chrome::ActionBar>,
    scroll: ScrollHandle,
    state: Rc<std::cell::Cell<PanelMeasurements>>,
    editor: WeakEntity<BaseEditor>,
    fill: bool,
) -> Div {
    let footer = footer.and_then(crate::chrome::ActionBar::without_panel_cancels);
    if fill {
        return fill_contents(body, footer);
    }
    let m = state.get();
    // A pinned part keeps the body scrolling above it, whatever the room.
    let sticky = pinned.is_some() || footer.is_none() || m.room == 0. || m.body + m.footer > m.room;
    let body = div()
        .relative()
        .w_full()
        .flex_none()
        .bg(rgb(0xffffff))
        .child(super::panel_body(body))
        .child(measure(0, state.clone(), editor.clone()));
    let body = div()
        .relative()
        .w_full()
        .min_h_0()
        .when(sticky, |d| d.flex_1())
        .when(!sticky, |d| d.flex_none())
        .child({
            let inner = div()
                .id("sidebar-body")
                .w_full()
                // The panel's scroll handle is on its body whether it scrolls now or not (K0148 item 15): what brings a field into view finds the view.
                .track_scroll(&scroll)
                .when(sticky, |d| {
                    d.h_full().overflow_y_scroll().no_bounce()
                })
                .child(crate::text_field_registry::scroll_scope(scroll.clone(), body));
            // A scrolling panel stretches past an end and springs back, as `UIScrollView` does (K0065, `gpui-base`'s `ScrollBounce`).
            // The wrapper is there whether the panel scrolls or not (K0228): a part's own focus lives under the ids above it, so the body must not change its place in the tree when a panel's bar
            // comes and goes (the live update check box turned off draws 適用, the body stops scrolling: the check box lost the keys).
            gpui_kit::base::ScrollBounce::new("sidebar-bounce", &scroll, inner).enabled(sticky).touch_only().into_any_element()
        })
        .when(sticky, |d| {
            d.child(always_visible_scrollbar_overlay(
                "sidebar-scrollbar",
                scroll,
                None,
            ))
        });
    let flow = v_flex()
        .w_full()
        .min_h_0()
        .when(sticky, |d| d.h_full())
        .child(body)
        .when_some(pinned, |d, p| {
            d.child(div().id("sidebar-pinned").w_full().flex_none().px(px(super::form::FORM_PADDING)).py(px(8.)).border_t_1().border_color(rgb(super::BORDER)).bg(rgb(0xffffff)).child(p))
        })
        .when_some(footer, |d, f| {
            d.child(
                action_bar_host(f.access_scope(crate::access_key::Scope::Off)).id("sidebar-footer")
                    .child(measure(1, state.clone(), editor.clone())),
            )
        });
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_hidden()
        .bg(rgb(0xf4f5f6))
        .child(flow)
        .child(measure(2, state, editor))
}
/// A pane with one table: no scrolling of the pane itself. The body is the pane's height less the footer, so the
/// table inside decides what scrolls.
fn fill_contents(body: AnyElement, footer: Option<crate::chrome::ActionBar>) -> Div {
    let flow = v_flex()
        .w_full()
        .h_full()
        .min_h_0()
        .child(
            div()
                .w_full()
                .flex_1()
                .min_h_0()
                .bg(rgb(0xffffff))
                .p(px(super::form::FORM_PADDING))
                .child(div().size_full().child(body)),
        )
        .when_some(footer, |d, f| d.child(action_bar_host(f.access_scope(crate::access_key::Scope::Off)).id("sidebar-footer")));
    div().relative().flex_1().min_h_0().w_full().overflow_hidden().bg(rgb(0xf4f5f6)).child(flow)
}
/// The height of the panel header area (a tab control: 32 px, no space above it: the title area has its own). Fixed, so a dialog can reserve it.
pub(crate) const PANEL_HEADER_HEIGHT: f32 = 32.;
/// The panel header area: under the title, above the body, never scrolling with it.
pub(crate) fn panel_header_host(header: AnyElement) -> Stateful<Div> {
    div().id("panel-header").w_full().h(px(PANEL_HEADER_HEIGHT)).flex_none().px(px(super::form::FORM_PADDING)).bg(rgb(0xffffff)).child(header)
}
pub(crate) fn panel_title(title: &str) -> SharedString {
    let translated = crate::i18n::text(title);
    let title = translated.trim_end();
    title
        .strip_suffix('…')
        .or_else(|| title.strip_suffix("..."))
        .unwrap_or(title)
        .trim_end()
        .to_string()
        .into()
}

/// The id of the close button every panel has (the right pane, a dialog, the navigation pane, the slide list, the notes pane); the scenarios and the rule test find it by this.
pub const PANEL_CLOSE_ID: &str = "panel-close";

/// Where a panel is drawn. The × is the same part everywhere; the place only keeps two of them on one screen apart (the slide list and the notes pane beside the right pane), for the
/// scenarios' probes: the right pane's and the dialog's are found as `panel-close`, the others as `panel-close/<place>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelPlace {
    RightPane,
    Dialog,
    Navigation,
    SlideList,
    Notes,
}
impl PanelPlace {
    pub fn probe_id(self) -> &'static str {
        match self {
            Self::RightPane | Self::Dialog => PANEL_CLOSE_ID,
            Self::Navigation => "panel-close/navigation",
            Self::SlideList => "panel-close/slide-list",
            Self::Notes => "panel-close/notes",
        }
    }
}

#[derive(IntoElement)]
struct PanelCloseButton {
    editor: WeakEntity<BaseEditor>,
    place: PanelPlace,
    close: Option<Handler>,
}

impl RenderOnce for PanelCloseButton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let enabled = self.close.is_some();
        let pressed = cx.theme().tokens.button_active;
        let button = div()
            .id(ElementId::NamedChild(std::sync::Arc::new(PANEL_CLOSE_ID.into()), self.place.probe_id().into()))
            .role(gpui_kit::Role::Button)
            .aria_label(crate::i18n::text("_shell.close"))
            .accessibility_id(self.place.probe_id())
            .size(px(super::title_button_width()))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded_full()
            .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(crate::palette::shade(0.27, 0.08))).active(move |s| s.bg(pressed)))
            .child(icon("close", 20.0, if enabled { rgb(ICON).into() } else { disabled_color() }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when_some(self.close, |d, h| d.on_click(listener(&self.editor, &h)))
            .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new(crate::i18n::text("_shell.close")).build(window, cx));
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        let button = crate::scenario::button_probe::observe_control(button, self.place.probe_id().into());
        button
    }
}

/// The × at the top right of a panel: the ONE close button of every panel (2026-12-10: a panel without × is not made). There is no way to leave it out;
/// `close` is what it does (a dialog's cancel; a pane's hide). `None` (a dialog behind another one, out of reach) draws it greyed and does nothing.
pub fn panel_close_button(editor: &WeakEntity<BaseEditor>, place: PanelPlace, close: Option<Handler>) -> AnyElement {
    PanelCloseButton { editor: editor.clone(), place, close }.into_any_element()
}
