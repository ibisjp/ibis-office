// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! App-wide measured tabs: intrinsic scrolling tabs or equal tabs with intrinsic fallback.
use super::{PRIMARY_BUTTON_BG, action_button};
use crate::palette::rgb;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::component::{h_flex,Sizable as _};
use gpui_kit::*;
use std::{cell::Cell, rc::Rc};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabMode {
    Intrinsic,
    Equal,
}
struct TabItem {
    label: SharedString,
    click: Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>,
}
struct Indicator { from:(f32,f32), target:(f32,f32), started:crate::clock::Instant }
impl Indicator {
    fn value(&self)->((f32,f32),bool){let (t,moving)=super::motion::selection_progress(self.started.elapsed().as_secs_f32());((self.from.0+(self.target.0-self.from.0)*t,self.from.1+(self.target.1-self.from.1)*t),moving)}
}
struct Tabs {
    id: &'static str,
    items: Vec<TabItem>,
    selected: usize,
    mode: TabMode,
    /// The most a tab is of the control's width (K0148 item 11): a longer label is cut with an ellipsis (its whole is the tooltip's) and the one that is selected is kept in view.
    max_fraction: Option<f32>,
}
pub(crate) fn tab_control<T: 'static>(
    labels: impl IntoIterator<Item = SharedString>,
    selected: usize,
    id: &'static str,
    change: impl Fn(&mut T, usize, &mut Context<T>) + 'static,
    cx: &Context<T>,
) -> Div {
    tab_control_with_mode(labels, selected, id, TabMode::Equal, change, cx)
}
/// Tabs that scroll sideways when they do not fit (a finger's flick, the wheel), each at most `max_fraction` of the control's width and cut with an ellipsis when its label is longer; the
/// selected tab is brought into view (K0148 item 11: the settings window's pages when it is narrow).
pub(crate) fn tab_control_scrolling<T: 'static>(
    labels: impl IntoIterator<Item = SharedString>,
    selected: usize,
    id: &'static str,
    max_fraction: f32,
    change: impl Fn(&mut T, usize, &mut Context<T>) + 'static,
    cx: &Context<T>,
) -> Div {
    tab_control_inner(labels, selected, id, TabMode::Intrinsic, Some(max_fraction), change, cx)
}
pub fn tab_control_with_mode<T: 'static>(
    labels: impl IntoIterator<Item = SharedString>,
    selected: usize,
    id: &'static str,
    mode: TabMode,
    change: impl Fn(&mut T, usize, &mut Context<T>) + 'static,
    cx: &Context<T>,
) -> Div {
    tab_control_inner(labels, selected, id, mode, None, change, cx)
}
fn tab_control_inner<T: 'static>(
    labels: impl IntoIterator<Item = SharedString>,
    selected: usize,
    id: &'static str,
    mode: TabMode,
    max_fraction: Option<f32>,
    change: impl Fn(&mut T, usize, &mut Context<T>) + 'static,
    cx: &Context<T>,
) -> Div {
    let change = Rc::new(change);
    let items = labels
        .into_iter()
        .enumerate()
        .map(|(i, label)| {
            let change = change.clone();
            TabItem {
                label,
                click: Rc::new(cx.listener(move |owner, _, _, cx| change(owner, i, cx))),
            }
        })
        .collect();
    div().w_full().min_w_0().child(Tabs {
        id,
        items,
        selected,
        mode,
        max_fraction,
    })
}
impl IntoElement for Tabs {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}
impl Element for Tabs {
    type RequestLayoutState = (AnyElement, Rc<Cell<Pixels>>);
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        Some(SharedString::from(format!("tabs-layout-{}", self.id)).into())
    }
    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let measured = id
            .map(|id| {
                window.with_element_state(id, |old: Option<Rc<Cell<Pixels>>>, _| {
                    let v = old.unwrap_or_else(|| Rc::new(Cell::new(px(264.))));
                    (v.clone(), v)
                })
            })
            .unwrap_or_default();
        let available = f32::from(measured.get()).max(1.);
        let natural = self
            .items
            .iter()
            .map(|item| {
                let mut probe = div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .whitespace_nowrap()
                    .child(item.label.clone())
                    .into_any_element();
                f32::from(
                    probe
                        .layout_as_root(
                            size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
                            window,
                            cx,
                        )
                        .width,
                ) + 22.
            })
            .collect::<Vec<_>>();
        let equal = available / self.items.len().max(1) as f32;
        let intrinsic = self.mode == TabMode::Intrinsic || natural.iter().any(|w| *w > equal);
        let cap = self.max_fraction.map(|f| available * f);
        // (Whole pixels: the measure and the drawing are of one value, so the strip's reach is where the last tab ends.)
        let widths = natural
            .iter()
            .map(|w| if intrinsic { cap.map_or(*w, |c| w.min(c)).round() } else { equal })
            .collect::<Vec<_>>();
        // A label that does not fit its tab is cut and ends with an ellipsis (its whole is the tooltip's).
        let shown_labels: Vec<SharedString> = self
            .items
            .iter()
            .zip(natural.iter().zip(widths.iter()))
            .map(|(item, (natural, width))| {
                if *natural <= *width + 0.5 {
                    return item.label.clone();
                }
                let chars: Vec<char> = item.label.chars().collect();
                let fits = |n: usize, window: &mut Window, cx: &mut App| {
                    let text: String = chars[..n].iter().collect::<String>() + "…";
                    let mut probe = div().text_size(px(14.)).font_weight(FontWeight::MEDIUM).whitespace_nowrap().child(SharedString::from(text)).into_any_element();
                    f32::from(probe.layout_as_root(size(AvailableSpace::MaxContent, AvailableSpace::MaxContent), window, cx).width) + 22. <= *width
                };
                let (mut low, mut high) = (0usize, chars.len());
                while low < high {
                    let mid = (low + high + 1) / 2;
                    if fits(mid, window, cx) { low = mid } else { high = mid - 1 }
                }
                SharedString::from(chars[..low].iter().collect::<String>() + "…")
            })
            .collect();
        let total = widths.iter().sum::<f32>();
        let max_scroll = (total - available).max(0.);
        let scroll = window
            .use_keyed_state(
                SharedString::from(format!("tabs-scroll-{}", self.id)),
                cx,
                |_, _| ScrollHandle::new(),
            )
            .read(cx)
            .clone();
        let wheel = scroll.clone();
        let selected=self.selected.min(widths.len().saturating_sub(1));
        let target=(widths.iter().take(selected).sum::<f32>(),widths.get(selected).copied().unwrap_or(0.));
        // The tab that is selected is brought into view when the selection changes (not at every frame: a flick may have taken the strip elsewhere).
        if self.max_fraction.is_some() && max_scroll > 0. {
            let seen = window.use_keyed_state(SharedString::from(format!("tabs-seen-{}", self.id)), cx, |_, _| Rc::new(Cell::new(None::<usize>))).read(cx).clone();
            if seen.get() != Some(selected) {
                seen.set(Some(selected));
                let at = -f32::from(scroll.offset().x);
                let (start, width) = target;
                // (The view's own width when it is known: the control's measured one is its outer box.)
                let view = f32::from(scroll.bounds().size.width);
                let view = if view > 1. { view } else { available };
                let wanted = if start < at { start } else if start + width > at + view { start + width - view } else { at };
                if (wanted - at).abs() > 0.5 {
                    // (How far the strip goes is by the width of the view that clips it, which the control's measured one (its outer box, a frame behind) is not always.)
                    // (The strip's own reach when it has been laid out: what is past the view, by the handle's measure.)
                    let reach = f32::from(scroll.max_offset().x);
                    let reach = if reach > 0. { reach } else { (total - view).max(0.) };
                    scroll.set_offset(point(px(-wanted.clamp(0., reach)), px(0.)));
                }
            }
        }
        let indicator=window.use_keyed_state(SharedString::from(format!("tabs-indicator-{}",self.id)),cx,|_,_|std::cell::RefCell::new(Indicator{from:target,target,started:crate::clock::Instant::now()}));
        let (at,animating)={let mut state=indicator.read(cx).borrow_mut();let (current,_)=state.value();if state.target!=target{state.from=current;state.target=target;state.started=crate::clock::Instant::now();}if cx.reduce_motion(){(target,false)}else{state.value()}};
        if animating {window.request_animation_frame();}
        let mut strip = h_flex().relative()
            .w(px(total))
            .min_w(px(total))
            .flex_none()
            .items_stretch();
        for (i, (item, width)) in self.items.iter().zip(widths.iter().copied()).enumerate() {
            let click = item.click.clone();
            let slot = item.click.clone();
            strip = strip.child(
                div()
                    .id((
                        SharedString::from(format!("tab-control-slot-{}", self.id)),
                        i,
                    ))
                    .w(px(width))
                    .flex_none()
                    .relative()
                    .h(px(ibis_office_base::touch_mode::control_height(32.)))
                    .hover(|s|s.bg(rgb(0xeeeeee)))
                    .on_click(move |e, w, cx| slot(e, w, cx))
                    .map(|d| {
                        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                        let d = { let key = format!("{}-{}", self.id, i); d.child(canvas(|_, _, _| (), move |b, _, _, _| crate::scenario::button_probe::record_bounds(&key, b)).absolute().inset_0()) };
                        d
                    })
                    .child(
                        action_button((self.id, i))
                            .small()
                            .ghost()
                            .h(px(ibis_office_base::touch_mode::control_height(32.)))
                            .min_h(px(ibis_office_base::touch_mode::control_height(32.)))
                            .max_h(px(ibis_office_base::touch_mode::control_height(32.)))
                            .w_full()
                            .px(px(8.))
                            .rounded(px(0.))
                            .hover(|s|s.bg(gpui_kit::transparent_black()).text_color(rgb(if self.selected==i{PRIMARY_BUTTON_BG}else{0x1f1f1f})))
                            .text_size(px(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .label(shown_labels[i].clone())
                            .tooltip(item.label.clone())
                            .text_color(rgb(if self.selected == i {
                                PRIMARY_BUTTON_BG
                            } else {
                                0x1f1f1f
                            }))
                            .on_click(move |e, w, cx| {
                                click(e, w, cx);
                                cx.stop_propagation();
                            }),
                    )
            );
        }
        #[cfg_attr(not(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm"))),allow(unused_variables))]
        let probe_id=format!("tab-indicator-{}",self.id);
        strip=strip.child(div().absolute().left(px(at.0)).w(px(at.1)).bottom_0().h(px(4.)).bg(rgb(PRIMARY_BUTTON_BG)).child(canvas(|_,_,_|(),move|bounds,_,_,_|{
            #[cfg(not(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm"))))]
            let _=bounds;
            #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
            crate::scenario::button_probe::record_bounds(&probe_id,bounds);
        }).absolute().inset_0()));
        let root_probe = format!("{}s", self.id);
        let root = div()
            .relative()
            .w_full()
            .min_w_0()
            .map(|d| {
                #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
                let d = d.child(canvas(|_, _, _| (), move |b, _, _, _| crate::scenario::button_probe::record_bounds(&root_probe, b)).absolute().inset_0());
                #[cfg(not(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm"))))]
                let _ = &root_probe;
                d
            })
            .child(
                div()
                    .id(SharedString::from(format!("tabs-viewport-{}", self.id)))
                    .w_full()
                    .min_w_0()
                    .overflow_x_scroll()
                    .track_scroll(&scroll)
                    .on_scroll_wheel(move |e: &ScrollWheelEvent, w, cx| {
                        // A finger's scroll is the strip's own (it stretches and coasts: K0065, K0078).
                        if e.touch_fingers != 0 {
                            return;
                        }
                        if max_scroll > 0. {
                            let delta = e.delta.pixel_delta(px(20.));
                            let dx = if delta.x != px(0.) { delta.x } else { delta.y };
                            wheel.set_offset(point(
                                (wheel.offset().x + dx).clamp(px(-max_scroll), px(0.)),
                                px(0.),
                            ));
                            w.refresh();
                            cx.stop_propagation();
                        }
                    })
                    .child(strip),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(1.))
                    .bg(rgb(PRIMARY_BUTTON_BG)),
            )
            .into_any_element();
        // Tabs that are cut show the common bar under them for as long as they are cut, as the settings' panes do (K0147 T1): in a band of the bar's own width below the tabs, which
        // clips the place that takes a press to the band (with fingers it would be a finger's size and lie over the tabs, taking their taps; the strip itself is flicked).
        let root = if self.max_fraction.is_some() && max_scroll > 0. {
            div().w_full().min_w_0().child(root)
                .child(div().relative().w_full().h(px(super::scrollbar::BAR_ACROSS)).overflow_hidden()
                    .child(super::horizontal_scrollbar_overlay(SharedString::from(format!("tabs-scrollbar-{}", self.id)), scroll.clone())))
                .into_any_element()
        } else { root };
        let mut root = root;
        (root.request_layout(window, cx), (root, measured))
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if (state.1.get() - bounds.size.width).abs() > px(0.5) {
            state.1.set(bounds.size.width);
            window.refresh();
        }
        state.0.prepaint(window, cx);
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        state.0.paint(window, cx);
    }
}
