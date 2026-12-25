// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Shared dropdown content, including a focus-preserving cell-completion host.
use super::*;

pub(crate) const MAX_WIDTH: f32 = 600.;
/// Rank cheaply by Unicode character count, and shape at most the longest 100 entries.
pub fn content_width<T>(items:&[T], label:impl Fn(&T)->String, measure:impl Fn(&T)->f32, minimum:f32)->f32 {
    let mut ranked:Vec<_>=items.iter().enumerate().map(|(i,item)|(i,label(item).chars().count())).collect();
    ranked.sort_by(|a,b|b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    ranked.into_iter().take(100).fold(minimum,|w,(i,_)|w.max(measure(&items[i]))).min(MAX_WIDTH)
}
ibis_tls::thread_local! {
    /// The family the windows' text is drawn in: the theme's (`Root` sets it on everything inside).
    static UI_FONT: std::cell::RefCell<Option<SharedString>> = const { std::cell::RefCell::new(None) };
}

/// Keeps [`ui_font`] on the theme's family, now and at each change of the theme. Called once, when the app starts.
pub fn follow_ui_font(cx: &mut App) {
    let note = |cx: &mut App| {
        let family = cx.theme().font_family.clone();
        UI_FONT.with(|f| *f.borrow_mut() = Some(family));
    };
    note(cx);
    cx.observe_global::<gpui_kit::component::Theme>(note).detach();
}

/// The font a label of the chrome is drawn in, for measuring it. `Window::text_style` alone is the foundation's default outside a drawing (a menu that is being opened), and that is another typeface where
/// the app chose its own (Android and iOS: the texts were measured in one face and drawn in another).
pub(crate) fn ui_font(window: &Window) -> Font {
    let mut font = window.text_style().font();
    if font.family == TextStyle::default().font_family && let Some(family) = UI_FONT.with(|f| f.borrow().clone()) {
        font.family = family;
    }
    font
}

pub(crate) fn label_width(window:&Window,label:&str,size:f32)->f32 {
    label_width_weighted(window,label,size,ui_font(window).weight)
}
/// `label_width` in a given weight: the one place outside the dropdown's own rows that measures a label (K0215's rule), e.g. a document tab's name (K0289).
pub(crate) fn label_width_weighted(window:&Window,label:&str,size:f32,weight:FontWeight)->f32 {
    if label.is_empty() { return 0.0; }
    let mut font=ui_font(window);
    font.weight=weight;
    let run=TextRun {len:label.len(),font,color:rgb(TEXT).into(),background_color:None,underline:None,strikethrough:None};
    f32::from(window.text_system().shape_line(SharedString::from(label.to_owned()),px(size),&[run],None).width)
}

pub(crate) const ROW_HEIGHT: f32 = 28.;
/// The height of a row now: 28 with a mouse, `TOUCH_CONTROL_HEIGHT` with fingers (K0148 item 1).
pub(crate) fn row_height() -> f32 {
    ibis_office_base::touch_mode::control_height(ROW_HEIGHT)
}
const PADDING: f32 = 6.;

pub(crate) fn surface() -> Div {
    v_flex().p(px(PADDING)).gap(px(PADDING)).bg(rgb(0xffffff)).text_size(px(14.)).text_color(rgb(TEXT)).on_mouse_down_stop()
}

pub(crate) fn list(id: impl Into<ElementId>, scroll: &ScrollHandle) -> Stateful<Div> {
    div().id(id).size_full().min_h_0().overflow_y_scroll().track_scroll(scroll).flex().flex_col()
}

pub fn option(id: impl Into<ElementId>, selected: bool, highlighted: bool, enabled: bool) -> Stateful<Div> {
    div().id(id).w_full().min_w_0().h(px(row_height())).px(px(6.)).rounded(px(4.))
        .flex().flex_none().items_center().gap(px(6.))
        .when(selected, |d| d.bg(rgb(SELECTED_ROW_BG)))
        .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(if selected { Hsla::from(rgb(SELECTED_ROW_BG)) } else { crate::palette::shade(0.,0.08) })))
        .when(highlighted && !selected, |d| d.bg(crate::palette::shade(0.,0.08)))
}

pub(crate) fn checkmark(checked:bool,show:bool,color:Hsla)->Option<Icon> {
    (checked && show).then(||icon("check",16.,color))
}

/// The one rule for a list that opens from a drop-down button (#95): the list's upper left corner is put on the button's
/// lower left corner (the two left edges line up and the list hangs below the button). When the list is too wide to fit between the
/// button's left edge and the window's right edge (a button at the right end of the title row), its upper right corner is put on
/// the button's lower right corner instead (the two right edges line up). The window keeps it in view through `snap_to_window` either way.
/// Returns the point and the corner of the list to put there, for `anchored().anchor(corner).position(point)`.
pub fn below_button(button: Bounds<Pixels>, list_width: Pixels, viewport: Size<Pixels>) -> (Point<Pixels>, Anchor) {
    if button.left() + list_width <= viewport.width || button.right() < list_width {
        (button.bottom_left(), Anchor::TopLeft)
    } else {
        (button.bottom_right(), Anchor::TopRight)
    }
}

#[derive(IntoElement)]
pub struct AnchoredDropdown {
    pub trigger: Bounds<Pixels>,
    pub width: Pixels,
    pub labels: Vec<String>,
    pub rows: Vec<AnyElement>,
    pub scroll: ScrollHandle,
    pub measured: Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    /// Called for a press outside the list, anywhere in the window (the menu bar, the toolbar, the status bar too: GitHub issue #284, Excel closes the list there).
    /// The press is not stopped: it goes on to what is under it.
    pub on_outside: Option<Rc<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>>,
}
impl RenderOnce for AnchoredDropdown {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let viewport = window.viewport_size();
        let desired_height = px(self.rows.len() as f32 * row_height() + PADDING * 2. + 2.);
        let below = (viewport.height-self.trigger.bottom()).max(px(0.));
        let above = self.trigger.top().max(px(0.));
        let upward = desired_height.min(px(320.)) > below;
        let height = desired_height.min(px(320.)).min(if upward { above } else { below });
        let width = px(content_width(&self.labels,|s|s.clone(),|s|label_width(window,s,14.)+PADDING*2.+12.+10.+2.,f32::from(self.width))).min(viewport.width);
        let position = point(self.trigger.left().clamp(px(0.),(viewport.width-width).max(px(0.))),
            if upward { self.trigger.top()-height } else { self.trigger.bottom() });
        let scroll = self.scroll;
        let content = surface().relative().w(width).min_w(width).max_w(width).h(height)
            .border_1().border_color(rgb(BORDER)).rounded(px(6.)).shadow_md()
            // The wheel over the list scrolls the list, never the sheet under it (GitHub issue #284). The list scrolls by itself while it can; this
            // takes what it left (at its ends, or a list that does not take it) so that it does not reach the sheet.
            .on_scroll_wheel({
                let scroll = scroll.clone();
                move |event: &ScrollWheelEvent, _, cx| {
                    // A finger's scroll (touch_fingers not 0) is the list's own: it stretches at its end and coasts (K0065, K0078); only a wheel or a trackpad is taken here.
                    if event.touch_fingers != 0 {
                        return;
                    }
                    let mut offset = scroll.offset();
                    let max = f32::from(scroll.max_offset().y);
                    offset.y = (offset.y + event.delta.pixel_delta(px(20.)).y).clamp(px(-max), px(0.));
                    scroll.set_offset(offset);
                    cx.stop_propagation();
                }
            })
            .child(div().relative().flex_1().min_h_0().w_full()
                .child(list("validation-choices-list", &scroll).children(self.rows))
                .child(always_visible_scrollbar_overlay("validation-choices-scrollbar", scroll, None)))
            .child(canvas(|_,_,_|(),move |b,_,_,_|self.measured.set(Some(b))).absolute().inset_0());
        let content = match self.on_outside {
            Some(outside) => content.on_mouse_down_out(move |event, window, cx| outside(event, window, cx)),
            None => content,
        };
        // Explicitly choose the edge of the whole trigger rectangle; switching a point anchor
        // would align an upward popup to the trigger's bottom instead of its top.
        deferred(anchored().position(position).snap_to_window().child(content)).with_priority(2)
    }
}

/// Overlay a `PopupMenu` submenu beside an open searchable dropdown list (K0286).
pub(crate) fn submenu_overlay(position: Point<Pixels>, anchor: Anchor, popup: Entity<PopupMenu>) -> AnyElement {
    deferred(
        anchored()
            .position(position)
            .anchor(anchor)
            .snap_to_window_with_margin(crate::menu_bar::popup_margins())
            .child(
                div()
                    .occlude()
                    .relative()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_up(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .child(popup),
            ),
    )
    .with_priority(gpui_kit::base::POPUP_PRIORITY + 1)
    .into_any_element()
}
