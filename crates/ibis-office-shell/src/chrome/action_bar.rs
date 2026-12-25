// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Screen code supplies data; this module creates every terminal command button.
use super::*;

pub(crate) type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type BoundsObserver = Rc<dyn Fn(Bounds<Pixels>, &mut Window, &mut App)>;

/// No widget or styling escape hatch: size, padding and colors belong to the renderer.
pub struct ActionDefinition {
    id: ElementId,
    label: SharedString,
    kind: ActionButtonKind,
    disabled: bool,
    icon: Option<Icon>,
    click: Option<ClickHandler>,
    observers: Vec<BoundsObserver>,
    no_submit: bool,
    /// The keyboard is on this button (Tab moves it, Enter or Space presses it): drawn with a focus ring.
    focused: bool,
    /// Esc does not press this button: it does something (コピー) rather than leave the box.
    not_cancel: bool,
    /// Marks a dialog cancel action so right-pane panel footers strip it structurally (K0229).
    is_cancel: bool,
}

/// Standard dialog action bar kinds (K0221 R1-R10, D1-D4).
/// Labels, ordering, primary/normal/destructive styling, and Cancel->Close switching are owned exclusively by `ActionBar`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogActionKind {
    /// OK (Primary) only — confirmation dialogs.
    Ok,
    /// OK (Primary) + Cancel (Normal) — apply-and-close dialogs (D5).
    OkCancel,
    /// OK (Primary) + Cancel/Close (Normal, switches to Close once applied: R3) + Apply (Normal, writes without closing).
    OkCloseApply,
    /// Close (Normal) only — informational dialogs.
    Close,
    /// Apply All (Normal) + Apply (Primary) + Cancel (Normal) — PowerPoint Header & Footer exception (D2).
    ApplyAllApplyCancel,
}

/// Standard right-pane panel action bar kinds (K0221 R9, K0223).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelActionKind {
    /// No footer buttons (instant apply; panel closes via top-right ×).
    None,
    /// Live-update panel: no buttons when live update is ON, Apply (Primary) only when OFF.
    LiveUpdate,
}

fn bar_id(prefix: &str, suffix: &str) -> SharedString {
    if prefix.is_empty() {
        SharedString::from(suffix.to_string())
    } else {
        SharedString::from(format!("{prefix}-{suffix}"))
    }
}

impl gpui_kit::prelude::FluentBuilder for ActionDefinition {}
impl ActionDefinition {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, kind: ActionButtonKind) -> Self {
        Self { id: id.into(), label: label.into(), kind, disabled: false, icon: None, click: None, observers: Vec::new(), no_submit: false, focused: false, not_cancel: false, is_cancel: false }
    }
    /// Mark this action as a dialog cancel button (omitted in right-pane panel footers, K0229).
    pub(crate) fn mark_cancel(mut self) -> Self { self.is_cancel = true; self }
    pub fn label(mut self, label: impl Into<SharedString>) -> Self { self.label = label.into(); self }
    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.click = Some(Rc::new(handler)); self
    }
    pub fn disabled(mut self, disabled: bool) -> Self { self.disabled = disabled; self }
    /// Enter does not press this button even when it is the only plain one (it abandons a mode, such as range picking, instead of finishing the dialog).
    pub fn no_submit(mut self) -> Self { self.no_submit = true; self }
    /// Esc does not press this button even when it is the last plain one (a message box's コピー: Esc closes the box, it does not copy).
    pub fn not_cancel(mut self) -> Self { self.not_cancel = true; self }
    /// The keyboard's button of the bar (a focus ring around it).
    pub fn focused(mut self, focused: bool) -> Self { self.focused = focused; self }
    #[allow(dead_code)] // Shared-control option; no action button has an icon yet.
    pub(crate) fn icon(mut self, icon: impl Into<Icon>) -> Self { self.icon = Some(icon.into()); self }
    pub fn on_bounds(mut self, observer: impl Fn(Bounds<Pixels>, &mut Window, &mut App) + 'static) -> Self {
        self.observers.push(Rc::new(observer)); self
    }
    fn render(self, cx: &App, access: &crate::access_key::Resolved) -> AnyElement {
        #[cfg(any(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)), all(feature = "web-test", target_family = "wasm")))]
        crate::scenario::button_probe::record_label(&self.id, access.text.as_ref());
        let mut button = styled_action_button(self.id, ActionButtonStyle { kind: self.kind }, Some(cx))
            .small();
        // The access letter is underlined by the bar (shell/access_key.rs); without one it is the plain label.
        button = if access.underline.is_some() {
            button.accessibility_label(access.text.clone()).child(crate::access_key::label_element(access))
        } else { button.label(access.text.clone()) };
        if let Some(icon) = self.icon { button = button.icon(icon); }
        if let Some(handler) = self.click { button = button.on_click(move |event,w,cx| handler(event,w,cx)); }
        // The red of a destructive button is its own and not the theme's, so the button does not grey itself: 削除 that cannot be pressed looked as if it could.
        if self.disabled && self.kind == ActionButtonKind::Destructive { button = button.opacity(0.45); }
        let button = super::guard_disabled_button(button, self.disabled);
        // The keyboard's button: a ring outside it in the selection colour (macOS draws its focus ring so).
        let button: AnyElement = if self.focused {
            div().flex_none().rounded(px(8.)).border_2().border_color(rgb(crate::chrome::PRIMARY_BUTTON_BG)).p(px(1.)).child(button).into_any_element()
        } else { button };
        if self.observers.is_empty() { return button; }
        let observers = self.observers;
        div().relative().flex_none().child(button).child(canvas(|_,_,_| (), move |bounds,_,w,cx| {
            for observer in &observers { observer(bounds,w,cx); }
        }).absolute().inset_0()).into_any_element()
    }
}

#[derive(IntoElement)]
pub struct ActionBar {
    definitions: Vec<ActionDefinition>,
    align_end: bool,
    nowrap: bool,
    scope: crate::access_key::Scope,
}
impl ActionBar {
    pub(super) fn new() -> Self { Self { definitions: Vec::new(), align_end: false, nowrap: false, scope: crate::access_key::Scope::Dialog } }
    /// Which layer owns the Alt access keys of this bar (default: a dialog). A message box says `MessageBox`,
    /// a pane footer `Off`. Nothing else about the keys is a screen's business (shell/access_key.rs).
    pub(crate) fn access_scope(mut self, scope: crate::access_key::Scope) -> Self { self.scope = scope; self }
    pub fn action(mut self, definition: ActionDefinition) -> Self { self.definitions.push(definition); self }
    pub fn actions(mut self, definitions: impl IntoIterator<Item=ActionDefinition>) -> Self { self.definitions.extend(definitions); self }
    pub(crate) fn submit_action(&self)->(Option<ClickHandler>,bool,bool){
        if let Some(primary)=self.definitions.iter().find(|d|matches!(d.kind,ActionButtonKind::Primary)){return (primary.click.clone().filter(|_|!primary.disabled),false,true);}
        if self.definitions.len()==1 && matches!(self.definitions[0].kind,ActionButtonKind::Normal) && !self.definitions[0].no_submit {let d=&self.definitions[0];return (d.click.clone().filter(|_|!d.disabled),true,true);}
        (None,false,false)
    }
    /// The buttons as the keyboard sees them (message box: shell/message_box.rs): kind, enabled, what a press runs, whether Esc may press it.
    pub(crate) fn key_buttons(&self) -> Vec<(ActionButtonKind, bool, Option<ClickHandler>, bool)> {
        self.definitions.iter().map(|d| (d.kind, !d.disabled, d.click.clone(), !d.not_cancel)).collect()
    }
    /// The keyboard is on button `index` (a ring around it); the others lose it.
    pub(crate) fn focus_button(mut self, index: usize) -> Self {
        for (i, d) in self.definitions.iter_mut().enumerate() { d.focused = i == index; }
        self
    }
    /// K0229: panels in the right pane never display a Cancel button (dialogs keep theirs).
    /// Strips any cancel action from the bar and returns `None` if nothing remains.
    pub(crate) fn without_panel_cancels(mut self) -> Option<Self> {
        let cancel_label = crate::i18n::text("_shell.cancel");
        self.definitions.retain(|d| !d.is_cancel && d.label.as_ref() != cancel_label.as_ref());
        (!self.definitions.is_empty()).then_some(self)
    }
    pub fn into_definitions(self) -> Vec<ActionDefinition> { self.definitions }
    pub fn justify_end(mut self) -> Self { self.align_end = true; self }
    pub fn flex_nowrap(mut self) -> Self { self.nowrap = true; self }

    // -----------------------------------------------------------------------
    // K0221 typed dialog & panel action bars (R1-R10, D1-D5).
    // Screens supply only callbacks and an id prefix; labels, ordering,
    // primary/normal styling, and Cancel -> Close switching are owned here.
    // -----------------------------------------------------------------------

    /// `DialogActionKind::Ok`: single primary OK button (`{prefix}-ok`).
    pub fn ok(prefix: &str, on_ok: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        Self::new().action(
            ActionDefinition::new(bar_id(prefix, "ok"), crate::i18n::text("shell.action.ok"), ActionButtonKind::Primary)
                .on_click(on_ok),
        )
    }

    /// `DialogActionKind::OkCancel`: OK (Primary) + Cancel (Normal, `mark_cancel`).
    pub fn ok_cancel(
        prefix: &str,
        on_ok: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self::new()
            .action(ActionDefinition::new(bar_id(prefix, "ok"), crate::i18n::text("shell.action.ok"), ActionButtonKind::Primary).on_click(on_ok))
            .action(ActionDefinition::new(bar_id(prefix, "cancel"), crate::i18n::text("shell.action.cancel"), ActionButtonKind::Normal).mark_cancel().on_click(on_cancel))
    }

    /// `DialogActionKind::OkCloseApply`: OK (Primary) + Cancel/Close (Normal, switches to Close when `applied` is true: R3) + Apply (Normal).
    pub fn ok_close_apply(
        prefix: &str,
        applied: bool,
        on_ok: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_apply: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        let cancel_label = if applied { crate::i18n::text("shell.action.close") } else { crate::i18n::text("shell.action.cancel") };
        Self::new()
            .action(ActionDefinition::new(bar_id(prefix, "ok"), crate::i18n::text("shell.action.ok"), ActionButtonKind::Primary).on_click(on_ok))
            .action(ActionDefinition::new(bar_id(prefix, "cancel"), cancel_label, ActionButtonKind::Normal).mark_cancel().on_click(on_close))
            .action(ActionDefinition::new(bar_id(prefix, "apply"), crate::i18n::text("_shell.apply"), ActionButtonKind::Normal).on_click(on_apply))
    }

    /// `DialogActionKind::Close`: single Close (Normal) button (`{prefix}-close`).
    pub fn close(prefix: &str, on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        Self::new().action(
            ActionDefinition::new(bar_id(prefix, "close"), crate::i18n::text("shell.action.close"), ActionButtonKind::Normal)
                .mark_cancel()
                .on_click(on_close),
        )
    }

    /// `DialogActionKind::ApplyAllApplyCancel`: Apply to All Slides (Normal) + Apply (Primary) + Cancel (Normal) — PowerPoint Header & Footer exception (D2).
    pub fn apply_all_apply_cancel(
        prefix: &str,
        on_apply_all: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_apply: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        on_cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self::new()
            .action(ActionDefinition::new(bar_id(prefix, "all"), crate::i18n::text("_shell.apply-to-all-slides"), ActionButtonKind::Normal).on_click(on_apply_all))
            .action(ActionDefinition::new(bar_id(prefix, "apply"), crate::i18n::text("_shell.apply"), ActionButtonKind::Primary).on_click(on_apply))
            .action(ActionDefinition::new(bar_id(prefix, "cancel"), crate::i18n::text("shell.action.cancel"), ActionButtonKind::Normal).mark_cancel().on_click(on_cancel))
    }

    /// `PanelActionKind::None` / `PanelActionKind::LiveUpdate` (K0221 R9, K0223):
    /// Right-pane panels never carry OK / Cancel / Close. Returns `None` when live update is ON, or a single primary Apply button when OFF.
    pub fn panel_live_update(
        prefix: &str,
        live_update: bool,
        on_apply: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Option<Self> {
        if live_update {
            return None;
        }
        Some(
            Self::new()
                .access_scope(crate::access_key::Scope::Off)
                .action(ActionDefinition::new(bar_id(prefix, "apply"), crate::i18n::text("_shell.apply"), ActionButtonKind::Primary).on_click(on_apply)),
        )
    }

    /// Domain-verb Primary + Cancel dialog (e.g. "実行" + Cancel before Goal Seek finds a solution,
    /// or "本文を置換" + Cancel in Mail Merge). Standard OK / Apply dialogs must use `ok_cancel` / `ok_close_apply`.
    pub fn primary_cancel(
        primary_id: impl Into<ElementId>,
        primary_label: impl Into<SharedString>,
        on_primary: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        cancel_id: impl Into<ElementId>,
        on_cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self::new()
            .action(ActionDefinition::new(primary_id, primary_label, ActionButtonKind::Primary).on_click(on_primary))
            .action(ActionDefinition::new(cancel_id, crate::i18n::text("shell.action.cancel"), ActionButtonKind::Normal).mark_cancel().on_click(on_cancel))
    }

    /// D4 (2026-12-11 user decision): destructive action (delete / remove / clear) always sits last in the bar.
    pub fn with_destructive(
        self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.with_destructive_disabled(id, label, false, on_click)
    }

    /// Disable or enable the button `id` (an extra action that does nothing for now).
    pub fn disabled_for(mut self, id: &str, disabled: bool) -> Self {
        if let Some(d) = self.definitions.iter_mut().find(|d| d.id.to_string() == id) {
            d.disabled = disabled;
        }
        self
    }

    /// D4: destructive action always sits last, with an optional disabled state.
    pub fn with_destructive_disabled(
        mut self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        disabled: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.definitions.push(
            ActionDefinition::new(id, label, ActionButtonKind::Destructive)
                .disabled(disabled)
                .not_cancel()
                .on_click(on_click),
        );
        self
    }

    /// Secondary non-destructive domain action (e.g. "選択箇所と一致するように更新", "ファイルから適用").
    /// Inserted immediately before any trailing destructive buttons so D4 holds structurally.
    pub fn with_extra(
        mut self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        let pos = self
            .definitions
            .iter()
            .position(|d| d.kind == ActionButtonKind::Destructive)
            .unwrap_or(self.definitions.len());
        self.definitions.insert(
            pos,
            ActionDefinition::new(id, label, ActionButtonKind::Normal)
                .not_cancel()
                .on_click(on_click),
        );
        self
    }

    /// Override only the ElementId of the Primary button (cannot alter label, order, or kind: R1).
    pub fn ok_id(mut self, id: impl Into<ElementId>) -> Self {
        if let Some(d) = self.definitions.iter_mut().find(|d| d.kind == ActionButtonKind::Primary) {
            d.id = id.into();
        }
        self
    }

    /// Override only the ElementId of the Cancel/Close button (cannot alter label, order, or kind: R1).
    pub fn cancel_id(mut self, id: impl Into<ElementId>) -> Self {
        if let Some(d) = self.definitions.iter_mut().find(|d| d.is_cancel) {
            d.id = id.into();
        }
        self
    }

    /// Override only the ElementId of the non-primary Apply button in `ok_close_apply` (cannot alter label, order, or kind: R1).
    pub fn apply_id(mut self, id: impl Into<ElementId>) -> Self {
        let apply_label = crate::i18n::text("_shell.apply");
        if let Some(d) = self
            .definitions
            .iter_mut()
            .find(|d| d.kind == ActionButtonKind::Normal && !d.is_cancel && d.label.as_ref() == apply_label.as_ref())
        {
            d.id = id.into();
        }
        self
    }

    /// Attach a bounds observer (for scenario UI hit-testing) to the button with matching ElementId string.
    pub fn on_bounds_for(
        mut self,
        id: &str,
        observer: impl Fn(Bounds<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        if let Some(d) = self.definitions.iter_mut().find(|d| d.id.to_string() == id) {
            d.observers.push(Rc::new(observer));
        }
        self
    }

    /// Disable or enable the primary (OK / Apply) action without letting screens rebuild the bar.
    pub fn primary_disabled(mut self, disabled: bool) -> Self {
        if let Some(d) = self.definitions.iter_mut().find(|d| d.kind == ActionButtonKind::Primary) {
            d.disabled = disabled;
        }
        self
    }

    /// Read-only inspection of the bar's buttons `(id, label, kind)` for unit & scenario tests (K0221 T01/T02/T10/T12).
    pub fn button_specs(&self) -> Vec<(String, String, ActionButtonKind)> {
        self.definitions.iter().map(|d| (d.id.to_string(), d.label.to_string(), d.kind)).collect()
    }
}
impl RenderOnce for ActionBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Alt access keys: resolved for the whole bar (no duplicates), registered for this draw, off where the OS has none.
        let on = crate::access_key::supported() && self.scope != crate::access_key::Scope::Off;
        let labels: Vec<&str> = self.definitions.iter().map(|d| d.label.as_ref()).collect();
        let resolved = crate::access_key::resolve(&labels, on);
        if on {
            for (d, r) in self.definitions.iter().zip(&resolved) {
                if let Some(key) = r.key { crate::access_key::register(window, self.scope, key, d.click.clone().filter(|_| !d.disabled)); }
            }
        }
        h_flex().w_full().flex_none().justify_center().items_center().flex_wrap().gap_2()
            .when(self.align_end, |row| row.justify_end())
            .when(self.nowrap, |row| row.flex_nowrap())
            .px(px(12.)).py_0().bg(rgb(0xffffff))
            .children(self.definitions.into_iter().zip(resolved).map(|(definition, access)| definition.render(cx, &access)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{self, Language};

    fn noop(_: &ClickEvent, _: &mut Window, _: &mut App) {}

    static LANG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[::core::prelude::v1::test]
    fn k0221_t01_all_dialog_and_panel_kinds_own_order_labels_and_primary() {
        let _guard = LANG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let orig = i18n::language();
        i18n::show(Language::Japanese);

        let ok = ActionBar::ok("dlg", noop).button_specs();
        assert_eq!(ok, vec![("dlg-ok".into(), "OK".into(), ActionButtonKind::Primary)]);

        let ok_cancel = ActionBar::ok_cancel("dlg", noop, noop).button_specs();
        assert_eq!(
            ok_cancel,
            vec![
                ("dlg-ok".into(), "OK".into(), ActionButtonKind::Primary),
                ("dlg-cancel".into(), i18n::text("shell.action.cancel").to_string(), ActionButtonKind::Normal),
            ]
        );

        // R3: unapplied -> Cancel, applied -> Close.
        let unapplied = ActionBar::ok_close_apply("dlg", false, noop, noop, noop).button_specs();
        assert_eq!(
            unapplied,
            vec![
                ("dlg-ok".into(), "OK".into(), ActionButtonKind::Primary),
                ("dlg-cancel".into(), i18n::text("shell.action.cancel").to_string(), ActionButtonKind::Normal),
                ("dlg-apply".into(), i18n::text("_shell.apply").to_string(), ActionButtonKind::Normal),
            ]
        );
        let applied = ActionBar::ok_close_apply("dlg", true, noop, noop, noop).button_specs();
        assert_eq!(
            applied,
            vec![
                ("dlg-ok".into(), "OK".into(), ActionButtonKind::Primary),
                ("dlg-cancel".into(), i18n::text("shell.action.close").to_string(), ActionButtonKind::Normal),
                ("dlg-apply".into(), i18n::text("_shell.apply").to_string(), ActionButtonKind::Normal),
            ]
        );

        let close = ActionBar::close("dlg", noop).button_specs();
        assert_eq!(close, vec![("dlg-close".into(), i18n::text("shell.action.close").to_string(), ActionButtonKind::Normal)]);

        let hf = ActionBar::apply_all_apply_cancel("pptx-hf", noop, noop, noop).button_specs();
        assert_eq!(
            hf,
            vec![
                ("pptx-hf-all".into(), i18n::text("_shell.apply-to-all-slides").to_string(), ActionButtonKind::Normal),
                ("pptx-hf-apply".into(), i18n::text("_shell.apply").to_string(), ActionButtonKind::Primary),
                ("pptx-hf-cancel".into(), i18n::text("shell.action.cancel").to_string(), ActionButtonKind::Normal),
            ]
        );

        // D4: destructive action always placed last.
        let with_del = ActionBar::ok_cancel("dlg", noop, noop)
            .with_destructive("dlg-del", "削除", noop)
            .button_specs();
        assert_eq!(with_del.len(), 3);
        assert_eq!(with_del[2], ("dlg-del".into(), "削除".into(), ActionButtonKind::Destructive));

        // R9: PanelLiveUpdate ON -> None; OFF -> Apply only (no OK/Cancel/Close).
        assert!(ActionBar::panel_live_update("pane", true, noop).is_none());
        let off = ActionBar::panel_live_update("pane", false, noop).expect("OFF shows Apply").button_specs();
        assert_eq!(off, vec![("pane-apply".into(), i18n::text("_shell.apply").to_string(), ActionButtonKind::Primary)]);

        // D4: destructive action always sits last even when extra actions are added afterwards.
        let with_extra_and_del = ActionBar::ok_close_apply("style", false, noop, noop, noop)
            .ok_id("style-apply")
            .cancel_id("dialog-cancel")
            .apply_id("style-apply-keep")
            .with_destructive("style-del", "Delete", noop)
            .with_extra("style-match", "Match", noop)
            .button_specs();
        assert_eq!(
            with_extra_and_del.iter().map(|(id, _, k)| (id.as_str(), *k)).collect::<Vec<_>>(),
            vec![
                ("style-apply", ActionButtonKind::Primary),
                ("dialog-cancel", ActionButtonKind::Normal),
                ("style-apply-keep", ActionButtonKind::Normal),
                ("style-match", ActionButtonKind::Normal),
                ("style-del", ActionButtonKind::Destructive),
            ],
            "D4: destructive action must remain last even when with_extra is chained afterwards"
        );

        i18n::show(orig);
    }

    #[::core::prelude::v1::test]
    fn k0221_t10_t12_all_19_languages_have_non_empty_labels_and_unique_access_keys() {
        let _guard = LANG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let orig = i18n::language();
        assert_eq!(Language::ALL.len(), 20);
        for lang in Language::ALL {
            i18n::show(lang);
            for (name, bar) in [
                ("Ok", ActionBar::ok("d", noop)),
                ("OkCancel", ActionBar::ok_cancel("d", noop, noop)),
                ("OkCloseApply(false)", ActionBar::ok_close_apply("d", false, noop, noop, noop)),
                ("OkCloseApply(true)", ActionBar::ok_close_apply("d", true, noop, noop, noop)),
                ("Close", ActionBar::close("d", noop)),
                ("ApplyAllApplyCancel", ActionBar::apply_all_apply_cancel("d", noop, noop, noop)),
            ] {
                let specs = bar.button_specs();
                let labels: Vec<&str> = specs.iter().map(|(_, l, _)| l.as_str()).collect();
                for (id, label, _) in &specs {
                    assert!(!label.trim().is_empty(), "{lang:?} {name} {id}: empty label");
                }
                let resolved = crate::access_key::resolve(&labels, true);
                let mut seen = std::collections::HashSet::new();
                for (r, label) in resolved.iter().zip(&labels) {
                    if let Some(k) = r.key {
                        assert!(seen.insert(k), "{lang:?} {name}: duplicate access key {k:?} for {label:?} in {labels:?}");
                    }
                }
            }
        }
        // D4: destructive action always sits last even when extra actions are added afterwards.
        let with_extra_and_del = ActionBar::ok_close_apply("style", false, noop, noop, noop)
            .ok_id("style-apply")
            .cancel_id("dialog-cancel")
            .apply_id("style-apply-keep")
            .with_destructive("style-del", "Delete", noop)
            .with_extra("style-match", "Match", noop)
            .button_specs();
        assert_eq!(
            with_extra_and_del.iter().map(|(id, _, k)| (id.as_str(), *k)).collect::<Vec<_>>(),
            vec![
                ("style-apply", ActionButtonKind::Primary),
                ("dialog-cancel", ActionButtonKind::Normal),
                ("style-apply-keep", ActionButtonKind::Normal),
                ("style-match", ActionButtonKind::Normal),
                ("style-del", ActionButtonKind::Destructive),
            ],
            "D4: destructive action must remain last even when with_extra is chained afterwards"
        );

        i18n::show(orig);
    }
}
