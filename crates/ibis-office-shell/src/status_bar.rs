// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The status bar: the page, the format's items, hints, and the zoom
//! (− slider + percentage ▲ fit) at the bottom right, as in the mock.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::scroll::{Scrollbar, ScrollbarAxis, ScrollbarHandle};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::editor::{MAX_ZOOM, MIN_ZOOM, BaseEditor, Tool, zoom_levels};
use crate::format::with_format;

/// The status bar's height with a mouse (`touch_mode::bar_height` gives a finger's).
pub(crate) const STATUS_BAR_HEIGHT: f32 = 26.0;

impl BaseEditor {
    /// The status bar's texts, left to right: the page, the format's items,
    /// the hint (the zoom is not among them). For the scenario tests too.
    pub fn status_texts(&self) -> Vec<SharedString> {
        let slides = &self.presentation().slides;
        let index = self.presentation().slide_index(self.current_slide).unwrap_or(0);
        let hint: SharedString = match (self.tool, self.editing.is_some(), &self.status) {
            (Tool::TextBox, _, _) => crate::i18n::text("status.hint.textbox"),
            (Tool::Shape(_) | Tool::Line { .. }, _, _) => crate::i18n::text("status.hint.shape"),
            (_, true, _) => crate::i18n::text("status.hint.esc"),
            (_, _, Some(status)) => status.clone(),
            // The screen's own hint (`FormatEditor::status_hint`; a sheet's cell being typed into), then the notice of
            // a web image that could not be fetched.
            _ => with_format!(self, status_hint(self)).unwrap_or_else(|| if crate::render::web_image::curl_missing_notice() { "xlsx.image.curl-missing".into() } else { "".into() }),
        };
        // In the UI's language (the tables' texts by the Japanese one).
        let tr = |t: &str| crate::i18n::text(t);
        let mut texts = Vec::new();
        if with_format!(self, show_status_page_count(self)) {
            texts.push(SharedString::from(format!("{} {} / {}", tr(with_format!(self, page_noun())), index + 1, slides.len())));
        }
        texts.extend(with_format!(self, status_items(self)).into_iter().map(|t| tr(&t)));
        texts.push(tr(&hint));
        texts
    }

    /// `narrow_touch`: a narrow window on a touch device (`narrow_layout::bars_at_bottom`, K0080): the zoom's slider, − / + and percentage are left out.
    pub(crate) fn render_status_bar(&self, narrow_touch: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let mut texts = self.status_texts();
        let hint = texts.pop().unwrap_or_default();
        let layout = self.status_layout.clone();
        // The screen's page tabs (`FormatEditor::status_tab_scroll`; a workbook's sheet tabs) scroll with a scrollbar
        // here, from the tabs' left edge to the zoom slider.
        let tab_scrollbar = with_format!(self, status_tab_scroll(self)).and_then(|scroll| {
            let [bar_left, bar_right, zoom_left] = layout.get();
            let left = f32::from(scroll.bounds().left()) - bar_left;
            let right = zoom_left - bar_left - 8.0;
            // Only while the tabs scroll, and where there is room.
            let visible = bar_right > bar_left && right - left > 24.0 && scroll.max_offset().x > px(0.5);
            visible.then(|| {
                let width = px(right - left);
                let wheel = scroll.clone();
                let strip = div().absolute().top_0().h(px(12.)).left(px(left)).w(width)
                // The wheel over the bar scrolls the tabs sideways, a vertical
                // one too (as over the tabs themselves).
                .on_scroll_wheel(move |event: &ScrollWheelEvent, window, cx| {
                    // A finger's scroll is the tabs' own (they stretch at their ends and coast: K0065, K0078): the bar stands for them.
                    if event.touch_fingers != 0 {
                        let delta = event.delta.pixel_delta(px(20.));
                        let amount = if delta.x.abs() >= delta.y.abs() { delta.x } else { delta.y };
                        wheel.finger_scroll_x(amount, event.touch_phase);
                        window.refresh();
                        cx.stop_propagation();
                        return;
                    }
                    let delta = event.delta.pixel_delta(px(20.));
                    let amount = if delta.x.abs() >= delta.y.abs() { delta.x } else { delta.y };
                    let (offset, max) = (wheel.offset(), wheel.max_offset().x);
                    let x = (offset.x + amount).clamp(-max, px(0.));
                    wheel.set_offset(point(x, offset.y));
                    window.refresh();
                    cx.stop_propagation();
                })
                .child(
                    div().absolute().inset_0().child(
                        Scrollbar::new(&TabsScroll { handle: scroll, width })
                            .id("sheet-tabs-scrollbar")
                            .axis(ScrollbarAxis::Horizontal)
                            .viewport_from_layout(),
                    ),
                );
                #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
                let strip = strip.child(probe("sheet-tabs-strip"));
                strip
            })
        });
        let (left_texts, right_texts) = if with_format!(self, status_items_at_right()) && !texts.is_empty() {
            let right = texts.split_off(1);
            (texts, right)
        } else {
            (texts, Vec::new())
        };
        let right_layout = self.status_layout.clone();
        let page_buttons = self.kind() == ibis_formats::Kind::Presentation && ibis_office_base::touch_mode::now();
        let page_index = self.presentation().slide_index(self.current_slide).unwrap_or(0);
        let (at_first, at_last) = (page_index == 0, page_index + 1 >= self.presentation().slides.len());
        let pressed = theme.tokens.button_active;
        h_flex()
            .relative()
            .h(px(ibis_office_base::touch_mode::bar_height(STATUS_BAR_HEIGHT)))
            .flex_shrink_0()
            // #470 (found on Windows): a press on the status bar (its zoom buttons, its texts) leaves the keys where they were. The window's root
            // tracks a focus of its own (`window_focus`), so a press on a part that takes no focus would give it to the root, and what is typed after
            // the zoom's + or - would not reach the page or the shape's text. (Its fields and the slider take the focus they need themselves.)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .map(|d| {
                #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                let d = d.child(crate::scenario::button_probe::probe_child("status-bar"));
                d
            })
            .px_3()
            .gap_4()
            .items_center()
            .text_xs()
            .text_color(theme.muted_foreground)
            .bg(theme.title_bar)
            .border_t_1()
            .border_color(theme.title_bar_border)
            .child(crate::editor::bounds_observer({
                let layout = layout.clone();
                move |bounds, window, _| {
                    let mut now = layout.get();
                    let was = now;
                    (now[0], now[1]) = (f32::from(bounds.left()), f32::from(bounds.right()));
                    layout.set(now);
                    // Drawn again once with a measure that changed (a window
                    // resized), so the scrollbar is not a frame behind.
                    if (was[0] - now[0]).abs() > 0.5 || (was[1] - now[1]).abs() > 0.5 {
                        window.refresh();
                    }
                }
            }))
            // K0133 item 16: a presentation used with fingers has ＜ and ＞ (the previous and the next slide) before the page number.
            // (Batch 2 item 7: one group, so that the two are as far apart as the toolbar's buttons are, not the status bar's gap between its texts.)
            .when(page_buttons, |d| d.child(h_flex().gap(px(crate::chrome::TOOLBAR_BUTTON_GAP)).flex_none().child(page_button("status-page-prev", "chevron_left", at_first, pressed, cx.listener(|this, _, window, cx| this.step_slide(false, window, cx)))).child(page_button("status-page-next", "chevron_right", at_last, pressed, cx.listener(|this, _, window, cx| this.step_slide(true, window, cx))))))
            .children(left_texts.into_iter().enumerate().map(|(i, text)| {
                if i != 0 {
                    return div().child(text).into_any_element();
                }
                // The first text is the page (K0133: the scenarios read where it is).
                let page = div().relative().child(text);
                #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
                let page = page.child(probe("status-page"));
                page.into_any_element()
            }))
            .child(div().relative().flex_1().child(hint).child(crate::editor::bounds_observer({
                let fold = self.status_zoom_fold.clone();
                move |bounds, window, _| {
                    let mut now = fold.get();
                    now.slack = f32::from(bounds.size.width);
                    if now.settle() {
                        window.refresh();
                    }
                    fold.set(now);
                }
            })))
            .child(
                h_flex()
                    .relative()
                    .gap_4()
                    .items_center()
                    // Where the right-aligned summary + zoom controls begin:
                    // the sheet tabs' scrollbar ends before it.
                    .child(crate::editor::bounds_observer({
                        let fold = self.status_zoom_fold.clone();
                        move |bounds, window, _| {
                            let mut now = right_layout.get();
                            let was = now[2];
                            now[2] = f32::from(bounds.left());
                            right_layout.set(now);
                            // (#459) How far the zoom runs past the bar's inner right edge (its padding `px_3`, 12).
                            let mut folded = fold.get();
                            if now[1] > now[0] {
                                folded.overflow = f32::from(bounds.right()) - (now[1] - 12.0);
                            }
                            let changed = folded.settle();
                            fold.set(folded);
                            if (was - now[2]).abs() > 0.5 || changed {
                                window.refresh();
                            }
                        }
                    }))
                    .children(right_texts)
                    .child(self.render_zoom(narrow_touch, cx)),
            )
            .children(tab_scrollbar)
    }

    /// Zoom of the status bar: − / slider / +, the percentage with ▲ for
    /// the list of zooms, and fitting the slide to the window.
    fn render_zoom(&self, narrow_touch: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let zoom = self.current_zoom();
        let pressed = cx.theme().tokens.button_active;
        // A little slack, so a zoom rounded onto a limit still counts as there.
        let (at_min, at_max) = (zoom <= MIN_ZOOM * 1.001, zoom >= MAX_ZOOM * 0.999);
        let bounds = self.zoom_controls_bounds.clone();
        let level = self.status_zoom_fold.get().level;
        let (with_slider, with_steps) = (level < 1, level < 2);
        if narrow_touch {
            // Nothing of the zoom is drawn, so nothing of it is kept as where it was (the sheet tabs' scroll bar and the dialogs read these).
            self.zoom_controls_bounds.set(None);
            self.zoom_trigger_bounds.set(None);
        }
        let group = h_flex()
            .relative()
            .when(!narrow_touch, |d| d.child(crate::editor::bounds_observer(move |b, _, _| bounds.set(Some(b)))))
            .gap_1()
            .items_center()
            .when(!narrow_touch, |d| {
                let out = with_steps.then(|| zoom_step_button("zoom-out", IconName::Minus, "view.zoom-out", at_min, pressed)
                    .when(!at_min, |d| d.on_click(cx.listener(|this, _, window, cx| this.step_zoom(false, window, cx)))));
                #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
                let out = out.map(|out| out.child(probe("status-zoom-out")));
                let slider = with_slider.then(|| div().relative().w(px(ZOOM_SLIDER_WIDTH)).h(px(ibis_office_base::touch_mode::control_height(24.))).flex().items_center().child(crate::chrome::slider("zoom-slider", &self.zoom_slider).aria_label(crate::i18n::text("view.zoom"))));
                #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
                let slider = slider.map(|slider| slider.child(probe("status-zoom-slider")));
                let plus = with_steps.then(|| zoom_step_button("zoom-in", IconName::Plus, "view.zoom-in", at_max, pressed)
                    .when(!at_max, |d| d.on_click(cx.listener(|this, _, window, cx| this.step_zoom(true, window, cx)))));
                #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
                let plus = plus.map(|plus| plus.child(probe("status-zoom-in")));
                d.children(out).children(slider).children(plus).child(self.render_zoom_menu(cx))
            })
            .when(with_format!(self, can_fit()), |d| {
                let fit = zoom_fit_button(self.zoom.is_none(), crate::i18n::text(with_format!(self, fit_tooltip())), pressed)
                    .on_click(cx.listener(|this, _, window, cx| this.set_zoom(None, window, cx)));
                #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                let fit = crate::scenario::button_probe::observe_control(fit, "zoom-fit".into());
                d.child(fit)
            });
        // Scenario measurement (K0080): where the zoom's parts are drawn.
        #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
        let group = group.child(probe("status-zoom-controls"));
        group
    }

    /// The percentage with the pulldown's arrow (up: the list opens upwards), as one button, and the list of zooms it opens: the
    /// zooms of `zoom_levels`, 「指定」 (a zoom typed in), and 「画面にフィット」
    /// (not for a worksheet, which is not fitted from here).
    fn render_zoom_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = cx.entity().downgrade();
        let shown = (self.current_zoom() * 100.0).round() as u32;
        let fitted = self.zoom.is_none();
        let can_fit = with_format!(self, can_fit());
        let input = self.zoom_input.clone();
        let on_open_change = {
            let editor = editor.clone();
            move |open: &bool, window: &mut Window, cx: &mut App| {
                editor.update(cx, |this, cx| this.set_zoom_menu_open(*open, window, cx)).ok();
            }
        };
        Popover::new("zoom-menu")
            .anchor(Anchor::BottomRight)
            .open(self.zoom_menu_open)
            .on_open_change(on_open_change)
            .trigger(ZoomTrigger { percent: format!("{:.0}%", self.current_zoom() * 100.0).into(), selected: false, bounds: self.zoom_trigger_bounds.clone() })
            .p_1()
            .min_w(px(132.))
            .content(move |_, _, cx| {
                let theme = cx.theme();
                let (hover, muted) = (theme.accent, theme.muted_foreground);
                // A row of the list, with a check mark if it is the zoom shown.
                let row = |id: ElementId, checked: bool| {
                    crate::chrome::dropdown_list::option(id,checked,false,true)
                        .h(px(24.)).px_2().gap_2().text_sm()
                        .child(div().w(px(12.)).children(crate::chrome::dropdown_list::checkmark(checked,true,crate::palette::rgb(0x1f1f1f).into())))
                };
                let choose = |zoom: Option<f32>| {
                    let editor = editor.clone();
                    move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                        editor
                            .update(cx, |this, cx| {
                                this.set_zoom(zoom, window, cx);
                                this.set_zoom_menu_open(false, window, cx);
                            })
                            .ok();
                    }
                };
                let levels = zoom_levels().into_iter().map(|percent| {
                    row(("zoom-level", percent as usize).into(), !fitted && percent == shown)
                        .cursor_pointer()
                        .hover(|s| s.bg(hover))
                        .child(SharedString::from(format!("{percent}%")))
                        .on_click(choose(Some(percent as f32 / 100.0)))
                });
                v_flex()
                    .children(levels)
                    .child(
                        row("zoom-custom".into(), false)
                            .child(crate::i18n::text("view.zoom-custom"))
                            .child(Input::new(&input).xsmall().w(px(56.)))
                            .child(div().text_color(muted).child("%")),
                    )
                    .when(can_fit, |d| {
                        d.child(
                            row("zoom-fit-item".into(), fitted)
                                .cursor_pointer()
                                .hover(|s| s.bg(hover))
                                .child(crate::i18n::text("view.zoom-fit"))
                                .on_click(choose(None)),
                        )
                    })
            })
    }

    /// Open or close the list of zooms; opening puts the zoom shown in 「指定」.
    pub fn set_zoom_menu_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if open {
            let percent = format!("{:.0}", self.current_zoom() * 100.0);
            self.zoom_input.update(cx, |input, cx| input.set_value(percent, window, cx));
        } else if self.zoom_menu_open {
            self.focus_handle.focus(window, cx);
        }
        self.zoom_menu_open = open;
        cx.notify();
    }
}

/// A ＜ or ＞ of the status bar (K0133 item 16): a finger's size, dimmed and dead at the first or the last page.
fn page_button(id: &'static str, icon: &'static str, disabled: bool, pressed: gpui_kit::component::theme::ThemeToken, on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Stateful<Div> {
    let hover = crate::palette::shade(0.27, 0.08);
    let label = if id == "status-page-prev" { crate::i18n::text("_shell.previous") } else { crate::i18n::text("_shell.next") };
    div()
        .id(id)
        .role(gpui_kit::Role::Button)
        .aria_label(label)
        .accessibility_id(id)
        .relative()
        .size(px(ibis_office_base::touch_mode::control_height(22.)))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded_sm()
        .when(!disabled, |d| d.cursor_pointer().hover(move |s| s.bg(hover)).active(move |s| s.bg(pressed)).on_click(on_click))
        .child(gpui_kit::component::Icon::new(crate::icons::Material(icon)).size(px(20.)).when(disabled, |i| i.opacity(0.4)))
        .map(|d| {
            #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
            return crate::scenario::button_probe::observe_control(d, id.into());
            #[cfg(not(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm"))))]
            d
        })
}

/// The button that fits the page to the window (K0133 item 15): the button is the size of the − and + beside it (the one that is pressed), and the grey of its "on" state and of the
/// hover is drawn `FIT_BACKGROUND_INSET` inside it, so that the grey has a margin (it was drawn to the very edge of the button).
const FIT_BACKGROUND_INSET: f32 = 2.0;
fn zoom_fit_button(on: bool, tooltip: SharedString, pressed: gpui_kit::component::theme::ThemeToken) -> Stateful<Div> {
    let grey = crate::palette::shade(0.27, 0.08);
    div()
        .id("zoom-fit")
        .role(gpui_kit::Role::Button)
        .aria_label(tooltip.clone())
        .accessibility_id("zoom-fit")
        .group("zoom-fit-group")
        .relative()
        .min_w(px(ibis_office_base::touch_mode::control_height(22.)))
        .h(px(ibis_office_base::touch_mode::control_height(22.)))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(
            {
                // Layer the pressed state token over the "on" fill (K0152) rather than replacing it, so pressing while already
                // toggled on still shifts the surface by the full 12 % pressed layer (>= 24) while keeping the idle "on" tint unchanged.
                let background = div()
                    .id("zoom-fit-fill")
                    .absolute()
                    .top(px(FIT_BACKGROUND_INSET))
                    .bottom(px(FIT_BACKGROUND_INSET))
                    .left(px(FIT_BACKGROUND_INSET))
                    .right(px(FIT_BACKGROUND_INSET))
                    .rounded_sm()
                    .when(on, |d| d.bg(grey))
                    .group_hover("zoom-fit-group", move |s| s.bg(grey))
                    .child(div().id("zoom-fit-pressed").absolute().inset_0().rounded_sm().group_active("zoom-fit-group", move |s| s.bg(pressed)));
                #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
                let background = background.child(probe("zoom-fit-background"));
                background
            },
        )
        .child(gpui_kit::component::Icon::new(IconName::Fullscreen).size(px(14.)))
        .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tooltip.clone()).build(window, cx))
}

/// The − / + button of the zoom: the same hover (and size) as the percentage's button beside it.
fn zoom_step_button(id: &'static str, icon: IconName, tooltip: &'static str, disabled: bool, pressed: gpui_kit::component::theme::ThemeToken) -> Stateful<Div> {
    let hover = crate::palette::shade(0.27, 0.08);
    div()
        .id(id)
        .role(gpui_kit::Role::Button)
        .aria_label(crate::i18n::text(tooltip))
        .accessibility_id(id)
        .relative()
        .size(px(ibis_office_base::touch_mode::control_height(22.)))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded_sm()
        .when(!disabled, |d| d.cursor_pointer().hover(move |s| s.bg(hover)).active(move |s| s.bg(pressed)))
        .child(gpui_kit::component::Icon::new(icon).size(px(14.)).when(disabled, |i| i.opacity(0.4)))
        .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(crate::i18n::text(tooltip)).build(window, cx))
}

/// The zoom percentage with the toolbar's pulldown arrow turned up: all of it is the button of the list of zooms, with the hover of the toolbar's buttons.
#[derive(IntoElement)]
struct ZoomTrigger {
    percent: SharedString,
    selected: bool,
    bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
}

impl gpui_kit::component::Selectable for ZoomTrigger {
    fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.selected
    }
}

impl RenderOnce for ZoomTrigger {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let hover = crate::palette::shade(0.27, 0.08);
        let pressed = cx.theme().tokens.button_active;
        div()
            .id("zoom-menu-button")
            .role(gpui_kit::Role::Button)
            .aria_label(SharedString::from(format!("{} {}", crate::i18n::text("view.zoom"), self.percent)))
            .accessibility_id("zoom-menu-button")
            .relative()
            .h(px(ibis_office_base::touch_mode::control_height(22.)))
            .pl_1()
            .flex()
            .items_center()
            .rounded_sm()
            .cursor_pointer()
            .when(self.selected, |d| d.bg(hover))
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(pressed))
            .child(crate::editor::bounds_observer({
                let cell = self.bounds.clone();
                move |bounds, _, _| cell.set(Some(bounds))
            }))
            .child(div().min_w(px(36.)).text_right().child(self.percent))
            .child(gpui_kit::component::Icon::new(crate::icons::Material("arrow_drop_down")).size(px(16.)).rotate(percentage(0.5)))
            .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new(crate::i18n::text("view.zoom-menu")).build(window, cx))
    }
}

/// `n` with a comma every three digits, as in `12,345`.
pub fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::thousands;

    #[test]
    fn thousands_groups_digits() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(1234567), "1,234,567");
    }
}

/// The sheet tabs' scroll handle as the scrollbar in the status bar sees it:
/// the scrollbar is `width` wide (it ends before the zoom controls), which is
/// the viewport the thumb travels in, so the content is the tabs' scrolling
/// range plus that width (the handle's own viewport is wider: the thumb would
/// stop short of the end).
#[derive(Clone)]
struct TabsScroll {
    handle: gpui::ScrollHandle,
    width: Pixels,
}

impl ScrollbarHandle for TabsScroll {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        let bounds = self.handle.bounds();
        Bounds::new(bounds.origin, gpui_kit::size(self.width, bounds.size.height))
    }

    fn offset(&self) -> Point<Pixels> {
        self.handle.offset()
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        self.handle.set_offset(offset);
    }

    fn content_size(&self) -> Size<Pixels> {
        gpui_kit::size(self.width + self.handle.max_offset().x, self.handle.bounds().size.height)
    }
}

/// Scenario measurement: records the bounds of its (relative) parent under `id` (`tests/button_probe.rs`).
#[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
fn probe(id: &'static str) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds, _, _, _| crate::scenario::button_probe::record_bounds(id, bounds)).absolute().inset_0()
}

/// The zoom slider's width in the status bar.
const ZOOM_SLIDER_WIDTH: f32 = 120.0;

/// How much of the status bar's zoom is folded away when the bar has no room for it (#459: a narrow desktop window with the setting `touch`,
/// whose buttons are the large ones, ran the zoom past the window's right edge). One status bar for the three screens, so they fold alike.
/// Level 0 is everything; 1 leaves out the slider; 2 also − and +, keeping the percentage (its list has every zoom) and fitting.
/// Decided from what was drawn: the zoom running past the bar's inner right edge folds one more level; the free room (the stretching space
/// before the zoom) as wide as the last part folded unfolds it, so a fold never makes room for itself to come back the next frame.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct ZoomFold {
    pub level: u8,
    /// How far the zoom runs past the bar's inner right edge (px; under 0, inside).
    pub overflow: f32,
    /// The width of the stretching space before the zoom (px).
    pub slack: f32,
}

impl ZoomFold {
    /// The width the parts of `level` take (each with the group's gap, `gap_1`).
    fn width_of(level: u8) -> f32 {
        const GAP: f32 = 4.0;
        match level {
            1 => ZOOM_SLIDER_WIDTH + GAP,
            2 => 2.0 * (ibis_office_base::touch_mode::control_height(22.) + GAP),
            _ => 0.0,
        }
    }

    /// One step towards the level the measures ask for; whether the level changed.
    pub fn settle(&mut self) -> bool {
        if self.overflow > 0.5 && self.level < 2 {
            self.level += 1;
            // The next frame measures again.
            (self.overflow, self.slack) = (0.0, 0.0);
            return true;
        }
        if self.level > 0 && self.overflow <= 0.5 && self.slack >= Self::width_of(self.level) {
            self.level -= 1;
            (self.overflow, self.slack) = (0.0, 0.0);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod zoom_fold_tests {
    use super::ZoomFold;

    #[test]
    fn folds_while_it_runs_over_and_unfolds_only_with_room() {
        let mut f = ZoomFold { overflow: 30.0, ..Default::default() };
        assert!(f.settle());
        assert_eq!(f.level, 1);
        // Room smaller than the slider: stays folded.
        f.slack = ZoomFold::width_of(1) - 1.0;
        assert!(!f.settle());
        f.slack = ZoomFold::width_of(1);
        assert!(f.settle());
        assert_eq!(f.level, 0);
        f.overflow = 1.0;
        f.settle();
        f.overflow = 1.0;
        f.settle();
        f.overflow = 1.0;
        assert!(!f.settle(), "two levels at most");
        assert_eq!(f.level, 2);
    }
}
