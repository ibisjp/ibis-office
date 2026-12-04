// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Arbitrary transition duration and automatic advancement in seconds.
use gpui_kit::component::input::InputState;
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::component::v_flex;
use gpui_kit::*;
use crate::shell::palette::rgb;
use ibis_doc_model::{SlideId, Transition};
use crate::shell::shape_state::ContextPopup;
use crate::shell::chrome::SidebarPanel;
use crate::shell::editor::BaseEditor;
use crate::ext::*;

pub(crate) struct TimingPanel {
    pub(crate) duration: Entity<InputState>,
    pub(crate) after: Entity<InputState>,
    pub(crate) automatic: bool,
    pub(crate) on_click: bool,
    slide: SlideId,
    snapshot: Option<Transition>,
    error: Option<SharedString>,
}

fn milliseconds(value: &str,max:u32) -> Option<u32> {
    let seconds: f64 = value.trim().parse().ok()?;
    let ms = (seconds * 1000.).round();
    (seconds.is_finite() && seconds >= 0. && ms <= max as f64).then_some(ms as u32)
}

#[ibis_office_macros::editor_ext(TimingPanelExt)]
impl BaseEditor {
    pub fn open_timing_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_text_edit(window, cx);
        let snapshot=self.slide().transition.clone();
        let t = snapshot.clone().unwrap_or_else(|| Transition::new(""));
        let slide = self.current_slide;
        let duration = cx.new(|cx| InputState::new(window, cx).default_value(format!("{:.3}", t.duration as f64 / 1000.)));
        let after = cx.new(|cx| InputState::new(window, cx).default_value(format!("{:.3}", t.after.unwrap_or(0) as f64 / 1000.)));
        self.shape_edit.gradient_panel = None; self.shape_edit.shadow_panel = None; self.shape_edit.glow_panel = None; self.shape_edit.paragraph_panel = None; self.shape_edit.size_panel = None; self.shape_edit.insets_panel = None;
        self.shape_edit.find = None; self.shape_edit.frame_panel = None; self.shape_edit.header_footer = None; self.shape_edit.crop_panel = None;
        self.shape_edit.chart_panel = None;
        if let Some(s) = self.pptx_mut() {
            s.section_panel=None;       s.comments = None;    
            s.timing_panel = Some(TimingPanel { duration: duration.clone(), after, automatic: t.after.is_some(), on_click: t.on_click, slide, snapshot, error: None });
        }
        self.sidebar_open = true;
        duration.update(cx, |f, cx| f.focus(window, cx));
        cx.notify();
    }

    pub(crate) fn toggle_timing_panel(&mut self, automatic: bool, cx: &mut Context<Self>) {
        if let Some(p) = self.pptx_mut().and_then(|s| s.timing_panel.as_mut()) {
            if automatic { p.automatic = !p.automatic; } else { p.on_click = !p.on_click; }
        }
        cx.notify();
    }

    pub(crate) fn apply_timing_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.pptx().and_then(|s| s.timing_panel.as_ref()) else { return };
        let duration = milliseconds(p.duration.read(cx).value().as_ref(),u32::MAX);
        let after = if p.automatic { milliseconds(p.after.read(cx).value().as_ref(),i32::MAX as u32).map(Some) } else { Some(None) };
        let (Some(duration), Some(after)) = (duration, after) else {
            if let Some(p) = self.pptx_mut().and_then(|s| s.timing_panel.as_mut()) { p.error = Some(crate::shell::i18n::text("pptx.timing-panel.enter-finite-numbers-duration-0").into()); }
            return cx.notify();
        };
        if self.presentation().slide(p.slide).map(|s|&s.transition)!=Some(&p.snapshot) {
            if let Some(p)=self.pptx_mut().and_then(|s|s.timing_panel.as_mut()) {p.error=Some(crate::shell::i18n::text("pptx.timing-panel.target-slide-transition-settings").into());}
            return cx.notify();
        }
        let (slide, on_click) = (p.slide, p.on_click);
        if let Some(target) = self.presentation().slide(slide) {
            let mut t = target.transition.clone().unwrap_or_else(|| Transition::new(""));
            t.duration = duration; t.after = after; t.on_click = on_click;
            if target.transition.as_ref() != Some(&t) { crate::document_values::SLIDE_TRANSITION.set(self, &slide, Some(t), cx); }
        }
        self.close_timing_panel(window, cx);
    }

    pub(crate) fn close_timing_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = self.pptx_mut() { s.timing_panel = None; }
        self.focus_handle.focus(window, cx); cx.notify();
    }

    pub(crate) fn set_timing_panel_duration(&mut self, seconds: f64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dur) = self.pptx().and_then(|s| s.timing_panel.as_ref()).map(|p| p.duration.clone()) else { return };
        dur.update(cx, |s, cx| s.set_value(format!("{seconds:.3}"), window, cx));
        cx.notify();
    }

    pub(crate) fn set_timing_panel_after(&mut self, seconds: Option<f64>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(after) = self.pptx().and_then(|s| s.timing_panel.as_ref()).map(|p| p.after.clone()) else { return };
        if let Some(p) = self.pptx_mut().and_then(|s| s.timing_panel.as_mut()) {
            p.automatic = seconds.is_some();
        }
        if let Some(sec) = seconds {
            after.update(cx, |s, cx| s.set_value(format!("{sec:.3}"), window, cx));
        }
        cx.notify();
    }

    pub(crate) fn apply_timing_panel_to_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.apply_timing_panel(window, cx);
        self.apply_transition_to_all(cx);
    }

    pub(crate) fn timing_panel_context_menu_entries(&self) -> Vec<crate::shell::chrome::MenuEntry> {
        use crate::shell::chrome::{MenuEntry, MenuItem};
        let Some(p) = self.pptx().and_then(|s| s.timing_panel.as_ref()) else {
            return Vec::new();
        };
        let click = p.on_click;
        let automatic = p.automatic;
        vec![
            MenuItem::tr("_shell.apply")
                .icon("check")
                .on(|this, window, cx| this.apply_timing_panel(window, cx))
                .into(),
            MenuItem::tr("transition.all")
                .icon("done_all")
                .on(|this, window, cx| this.apply_timing_panel_to_all(window, cx))
                .into(),
            MenuEntry::Separator,
            MenuItem::tr("transition.duration.500")
                .on(|this, window, cx| this.set_timing_panel_duration(0.5, window, cx))
                .into(),
            MenuItem::tr("transition.duration.1000")
                .on(|this, window, cx| this.set_timing_panel_duration(1.0, window, cx))
                .into(),
            MenuItem::tr("transition.duration.2000")
                .on(|this, window, cx| this.set_timing_panel_duration(2.0, window, cx))
                .into(),
            MenuEntry::Separator,
            MenuItem::tr("transition.on-click")
                .checked(click)
                .on(|this, _, cx| this.toggle_timing_panel(false, cx))
                .into(),
            MenuItem::tr("transition.after.none")
                .checked(!automatic)
                .on(|this, window, cx| this.set_timing_panel_after(None, window, cx))
                .into(),
            MenuItem::tr("transition.after.1000")
                .on(|this, window, cx| this.set_timing_panel_after(Some(1.0), window, cx))
                .into(),
            MenuItem::tr("transition.after.5000")
                .on(|this, window, cx| this.set_timing_panel_after(Some(5.0), window, cx))
                .into(),
            MenuItem::tr("transition.after.10000")
                .on(|this, window, cx| this.set_timing_panel_after(Some(10.0), window, cx))
                .into(),
            MenuEntry::Separator,
            MenuItem::tr("_shell.close")
                .icon("close")
                .on(|this, window, cx| this.close_timing_panel(window, cx))
                .into(),
        ]
    }

    pub(crate) fn open_timing_panel_context_menu(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.end_text_edit(window, cx);
        let items = self.timing_panel_context_menu_entries();
        if items.is_empty() {
            return;
        }
        self.focus_handle.focus(window, cx);
        let entries = std::rc::Rc::new(items);
        let editor = cx.entity().downgrade();
        let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
            crate::shell::chrome::fill_menu(menu.min_w(px(220.)), &entries, &editor, window, cx)
        });
        let dismiss = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, window, cx| {
            this.shape_edit.popup = None;
            cx.notify();
            this.focus_handle.focus(window, cx);
        });
        menu.read(cx).focus_handle(cx).focus(window, cx);
        self.shape_edit.popup = Some(ContextPopup { menu, position, _dismiss: dismiss });
        cx.notify();
    }

    pub fn timing_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let p = self.pptx()?.timing_panel.as_ref()?;
        let title=self.presentation().slide_index(p.slide).map(|i|crate::shell::i18n::format("pptx.timing-panel.transition-timing-slide-index", &[("index", &(i+1))])).unwrap_or_else(||crate::shell::i18n::text("pptx.timing-panel.timing-deleted-slide").to_string());
        let (duration, after, automatic, click, error) = (p.duration.clone(), p.after.clone(), p.automatic, p.on_click, p.error.clone());
        let mut body = v_flex()
            .id("pptx-timing-panel")
            .gap_2()
            .px(px(18.))
            .py(px(8.))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_timing_panel_context_menu(event.position, window, cx);
                }),
            )
            .child(crate::shell::chrome::text_field_row(crate::shell::i18n::text("pptx.timing-panel.transition-duration-s"), crate::shell::chrome::text_field(&duration).unit(crate::shell::i18n::text("pptx.common.seconds-unit"), px(24.)).spinner("pptx-timing-duration", crate::shell::chrome::SpinnerSpec::new(0.25, 6).min(0.0), cx, |_, _, _, _| {})))
            .child(crate::shell::chrome::checkbox_row("", [crate::shell::chrome::checkbox_button("pptx-timing-click", crate::shell::i18n::text("pptx.timing-panel.mouse-click-2"), click, false, cx.listener(|e, _, _, cx| e.toggle_timing_panel(false, cx)))]))
            .child(crate::shell::chrome::checkbox_row("", [crate::shell::chrome::checkbox_button("pptx-timing-auto", crate::shell::i18n::text("pptx.timing-panel.after-2"), automatic, false, cx.listener(|e, _, _, cx| e.toggle_timing_panel(true, cx)))]))
            .child(crate::shell::chrome::text_field_row(crate::shell::i18n::text("pptx.timing-panel.advance-after-s"), crate::shell::chrome::text_field(&after).disabled(!automatic).unit(crate::shell::i18n::text("pptx.common.seconds-unit"), px(24.)).spinner("pptx-timing-after", crate::shell::chrome::SpinnerSpec::new(1.0, 6).min(0.0), cx, |_, _, _, _| {})));
        if let Some(error) = error { body = body.child(div().text_sm().text_color(rgb(0xb3261e)).child(error)); }
        let panel_actions = crate::shell::chrome::action_bar()
            .action(crate::shell::chrome::ActionDefinition::new("pptx-timing-apply", crate::shell::i18n::text("_shell.apply"), crate::shell::chrome::ActionButtonKind::Primary).on_click(cx.listener(|e, _, w, cx| e.apply_timing_panel(w, cx))))
            .action(crate::shell::chrome::ActionDefinition::new("pptx-timing-cancel", crate::shell::i18n::text("_shell.cancel"), crate::shell::chrome::ActionButtonKind::Normal).on_click(cx.listener(|e, _, w, cx| e.close_timing_panel(w, cx))));
        Some(SidebarPanel::with_footer(title, body.into_any_element(), panel_actions))
    }
}
