// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The app's one shared icon button (`K0264`): consistent hover highlight, pressed active state,
//! pointer cursor, disabled styling, light/dark theme tokens, touch-mode sizing, tooltip, and
//! `button_probe` measurement across inline (`Ghost`) and floating (`Floating`) variants.
use std::rc::Rc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{disabled_color, icon};

/// Visual surface of an [`IconButton`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconButtonVariant {
    /// Transparent surface until hovered/pressed (inline row / panel actions).
    Ghost,
    /// Elevated surface with background, border, and shadow (floating copy / scroll-to-bottom actions).
    Floating,
}

/// Corner geometry of an [`IconButton`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IconButtonShape {
    /// Full pill / circle (`rounded_full`).
    Circle,
    /// Rounded square with the given corner radius in pixels.
    Rounded(f32),
}

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Inline ghost icon button (`28 px` desktop, scaled in touch mode, circular, `18 px` icon).
pub fn icon_button(id: impl Into<ElementId>, icon_name: &'static str) -> IconButton {
    IconButton::new(id, icon_name, IconButtonVariant::Ghost)
}

/// Floating elevated icon button (`32 px` desktop, scaled in touch mode, circular, theme surface + border + shadow).
pub fn floating_icon_button(id: impl Into<ElementId>, icon_name: &'static str) -> IconButton {
    IconButton::new(id, icon_name, IconButtonVariant::Floating)
}

#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon_name: &'static str,
    variant: IconButtonVariant,
    shape: IconButtonShape,
    size_px: f32,
    respect_touch_size: bool,
    icon_size: f32,
    icon_color: Option<Hsla>,
    bg_color: Option<Hsla>,
    border_color: Option<Hsla>,
    subtle_shadow: bool,
    tooltip: Option<SharedString>,
    aria_label: Option<SharedString>,
    disabled: bool,
    stop_propagation: bool,
    probe_id: Option<String>,
    on_click: Option<ClickHandler>,
}

impl IconButton {
    pub fn new(id: impl Into<ElementId>, icon_name: &'static str, variant: IconButtonVariant) -> Self {
        let size_px = match variant {
            IconButtonVariant::Ghost => 28.0,
            IconButtonVariant::Floating => 32.0,
        };
        Self {
            id: id.into(),
            icon_name,
            variant,
            shape: IconButtonShape::Circle,
            size_px,
            respect_touch_size: true,
            icon_size: 18.0,
            icon_color: None,
            bg_color: None,
            border_color: None,
            subtle_shadow: false,
            tooltip: None,
            aria_label: None,
            disabled: false,
            stop_propagation: false,
            probe_id: None,
            on_click: None,
        }
    }

    pub fn variant(mut self, variant: IconButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Set the desktop button side in pixels (expanded in touch mode via `touch_mode::control_size`).
    pub fn size(mut self, px_side: f32) -> Self {
        self.size_px = px_side;
        self.respect_touch_size = true;
        self
    }

    /// Set a fixed button side in pixels (for overlays whose caller computes exact anchor bounds).
    pub fn fixed_size(mut self, px_side: f32) -> Self {
        self.size_px = px_side;
        self.respect_touch_size = false;
        self
    }

    pub fn icon_size(mut self, px_size: f32) -> Self {
        self.icon_size = px_size;
        self
    }

    pub fn circle(mut self) -> Self {
        self.shape = IconButtonShape::Circle;
        self
    }

    pub fn rounded_px(mut self, radius: f32) -> Self {
        self.shape = IconButtonShape::Rounded(radius);
        self
    }

    pub fn icon_color(mut self, color: Hsla) -> Self {
        self.icon_color = Some(color);
        self
    }

    pub fn bg_color(mut self, color: Hsla) -> Self {
        self.bg_color = Some(color);
        self
    }

    pub fn border_color(mut self, color: Hsla) -> Self {
        self.border_color = Some(color);
        self
    }

    pub fn shadow_sm(mut self) -> Self {
        self.subtle_shadow = true;
        self
    }

    pub fn tooltip(mut self, label: impl Into<SharedString>) -> Self {
        self.tooltip = Some(label.into());
        self
    }

    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Call `cx.stop_propagation()` when clicked (for action icons inside clickable list/table rows).
    pub fn stop_propagation(mut self) -> Self {
        self.stop_propagation = true;
        self
    }

    /// Record laid-out bounds under `key` for scenario tests (`scenarios` / `web-test`).
    pub fn probe(mut self, key: impl Into<String>) -> Self {
        self.probe_id = Some(key.into());
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    /// Effective accessibility label (explicit `aria_label`, falling back to `tooltip` or `icon_name`).
    pub fn effective_aria_label(&self) -> SharedString {
        self.aria_label
            .clone()
            .or_else(|| self.tooltip.clone())
            .unwrap_or_else(|| SharedString::from(self.icon_name))
    }

    /// Effective button side in pixels for the current pointer/touch mode.
    pub fn effective_size_px(&self) -> f32 {
        if self.respect_touch_size {
            ibis_office_base::touch_mode::control_size(self.size_px)
        } else {
            self.size_px
        }
    }
}

impl RenderOnce for IconButton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let side = px(self.effective_size_px());
        let hover_bg = theme.secondary;
        let button_active = theme.tokens.button_active;
        let glyph_color = if self.disabled {
            disabled_color()
        } else {
            self.icon_color.unwrap_or(theme.foreground)
        };
        let surface_bg = self.bg_color.unwrap_or(theme.background);
        let surface_border = self.border_color.unwrap_or(theme.border);
        let disabled = self.disabled;
        let stop_prop = self.stop_propagation;
        let tooltip = self.tooltip.clone();
        let probe_id = self.probe_id.clone();
        let focus_id = self.id.clone();
        let aria_label = self.effective_aria_label();

        let mut el = div()
            .id(self.id)
            .role(gpui_kit::Role::Button)
            .aria_label(aria_label)
            .relative()
            .size(side)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .map(|d| match self.shape {
                IconButtonShape::Circle => d.rounded_full(),
                IconButtonShape::Rounded(r) => d.rounded(px(r)),
            })
            .when(self.variant == IconButtonVariant::Floating, |d| {
                let d = d.bg(surface_bg).border_1().border_color(surface_border);
                if self.subtle_shadow { d.shadow_sm() } else { d.shadow_md() }
            })
            .when(!disabled, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .active(move |s| s.bg(button_active))
            })
            .when(disabled, |d| d.cursor_default().opacity(0.6))
            .when_some(tooltip, |d, tip| {
                d.tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx))
            })
            .child(icon(self.icon_name, self.icon_size, glyph_color));

        if !disabled {
            if let Some(handler) = self.on_click {
                el = el.on_click(move |event, window, cx| {
                    handler(event, window, cx);
                    if stop_prop {
                        cx.stop_propagation();
                    }
                });
            }
        } else if stop_prop {
            el = el.on_click(|_, _, cx| cx.stop_propagation());
        }

        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        if let Some(key) = probe_id {
            if disabled {
                crate::scenario::button_probe::record_disabled(&ElementId::from(SharedString::from(key.clone())));
            }
            el = el.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, _, _| crate::scenario::button_probe::record_bounds(&key, bounds),
                )
                .absolute()
                .inset_0(),
            );
        }
        #[cfg(not(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm"))))]
        let _ = probe_id;

        super::keyboard::keyboard_part(el, focus_id, disabled)
    }
}

#[cfg(test)]
mod tests {
    use super::{IconButtonShape, IconButtonVariant, floating_icon_button, icon_button};

    #[test]
    fn icon_button_defaults_and_builder_contract() {
        let ghost = icon_button("test-ghost", "edit").tooltip("Edit");
        assert_eq!(ghost.variant, IconButtonVariant::Ghost);
        assert_eq!(ghost.shape, IconButtonShape::Circle);
        assert_eq!(ghost.size_px, 28.0);
        assert_eq!(ghost.icon_size, 18.0);
        assert!(!ghost.disabled);
        assert_eq!(ghost.effective_aria_label().as_ref(), "Edit");

        let floating = floating_icon_button("test-float", "content_copy")
            .fixed_size(24.0)
            .icon_size(14.0)
            .rounded_px(6.0)
            .aria_label("Copy selection")
            .disabled(true);
        assert_eq!(floating.variant, IconButtonVariant::Floating);
        assert_eq!(floating.shape, IconButtonShape::Rounded(6.0));
        assert_eq!(floating.effective_size_px(), 24.0);
        assert_eq!(floating.icon_size, 14.0);
        assert!(floating.disabled);
        assert_eq!(floating.effective_aria_label().as_ref(), "Copy selection");
    }
}
