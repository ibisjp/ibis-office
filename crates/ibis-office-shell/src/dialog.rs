// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Movable, resizable settings dialogs. Modal dialogs freeze edits, not the document viewport.
mod resize;
use resize::ResizeEdge;
use gpui_kit::*;
use crate::format::with_format;
use std::rc::Rc;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::component::{h_flex, v_flex};
use super::{chrome::{SidebarPanel, BORDER, TEXT}, editor::BaseEditor, palette::rgb};
use gpui_kit::base::FocusTrapElement as _;

pub(crate) mod form;
pub use form::SubmitType;
actions!(dialog,[SubmitEnter,SubmitModifiedEnter]);
pub fn init(cx:&mut App){crate::settings_dialog::bind_keys(cx);crate::ai::select::bind_keys(cx);cx.bind_keys([
    KeyBinding::new("ctrl-tab",crate::chrome::InsertLiteralTab,Some(crate::chrome::MULTI_LINE_TAB_CONTEXT)),
    KeyBinding::new("enter",SubmitEnter,Some("Dialog")),
    KeyBinding::new(if cfg!(target_os="macos"){"cmd-enter"}else{"ctrl-enter"},SubmitModifiedEnter,Some("Dialog")),
]);}

/// A question waiting for its answer (`BaseEditor::ask`).
pub struct PendingAsk {
    pub title: SharedString,
    pub message: SharedString,
    pub(crate) on_ok: std::rc::Rc<dyn Fn(&mut BaseEditor, &mut Context<BaseEditor>)>,
    /// The buttons are はい and いいえ (a yes-or-no question such as deleting a sheet), not OK and キャンセル.
    pub yes_no: bool,
    /// The words of the two buttons when they are neither OK/キャンセル nor はい/いいえ (`ask_with_buttons`).
    pub labels: Option<(SharedString, SharedString)>,
    /// A third answer, shown between the first and キャンセル (K0163: Photos / Files): its words and what it runs.
    pub alt: Option<(SharedString, std::rc::Rc<dyn Fn(&mut BaseEditor, &mut Context<BaseEditor>)>)>,
    /// What キャンセル (or Escape) runs, when it is more than closing the question (#460: the file that was read is not opened).
    pub(crate) on_cancel: Option<std::rc::Rc<dyn Fn(&mut BaseEditor, &mut Context<BaseEditor>)>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DialogMode {
    #[default]
    Sidebar,
    Modal,
    Modeless,
}

/// One authority for input ownership. A confirmation always supersedes a settings/range session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InteractionLayer { Document, Settings, SheetRange, Message, Save, External, FileChanged, CommentDelete, TabTransfer, Alert, Ask, About }
impl InteractionLayer {
    pub fn allows_range_pick(self) -> bool { self == Self::SheetRange }
    pub fn is_confirmation(self) -> bool { matches!(self,Self::Message|Self::Save|Self::External|Self::FileChanged|Self::CommentDelete|Self::TabTransfer|Self::Alert|Self::Ask|Self::About) }
}

#[derive(Clone, Copy)]
pub enum DialogDrag {
    Move { pointer: Point<Pixels>, origin: Point<Pixels> },
    Resize { pointer: Point<Pixels>, bounds: Bounds<Pixels>, edge: ResizeEdge },
}

/// The dialogs that keep the size the user gave them (K0045): `(dialog key, width setting, height setting)`. The size is written when a
/// resize ends and read when the dialog opens; the settings are the app's own (the file on the desktop, the localStorage in the browser).
const REMEMBERED_SIZE: &[(&str, &str, &str)] = &[("host_file_dialog", "dialog.host-file.width", "dialog.host-file.height")];

fn remembered_size_keys(key: Option<&str>) -> Option<(&'static str, &'static str)> {
    let key = key?;
    REMEMBERED_SIZE.iter().find(|(k, _, _)| *k == key).map(|(_, w, h)| (*w, *h))
}

fn remembered_number(setting: &str) -> Option<f32> {
    crate::settings::get(setting).and_then(|v| <f32 as super::chrome::binding::SettingValue>::parse(&v)).filter(|v| v.is_finite() && *v > 0.)
}

/// The height between the safe area's top and a soft keyboard that covers `covered` of the window above the safe area's bottom.
fn room_above_keyboard(window_height: Pixels, safe: [f32; 4], covered: f32) -> Pixels {
    px((f32::from(window_height) - safe[1] - safe[3] - covered).max(64.0))
}

/// The place of a dialog that is at `base` when a soft keyboard that covers `covered` pixels of a window `window_height` high is up (K0148 item 14): its bottom at the keyboard's top, its top at
/// the safe area's bottom at the highest (it is cut shorter then, and scrolls).
pub(crate) fn above_keyboard(base: Bounds<Pixels>, window_height: Pixels, safe: [f32; 4], covered: f32) -> Bounds<Pixels> {
    let keyboard_top = f32::from(window_height) - safe[3] - covered;
    let height = f32::from(base.size.height).min(f32::from(room_above_keyboard(window_height, safe, covered)));
    Bounds::new(point(base.origin.x, px(keyboard_top - height)), size(base.size.width, px(height)))
}

/// The size the user gave the dialog `key` last time (not yet fitted to the window), if it keeps one.
pub(crate) fn remembered_size(key: Option<&str>) -> Option<(f32, f32)> {
    let (w, h) = remembered_size_keys(key)?;
    Some((remembered_number(w)?, remembered_number(h)?))
}

#[derive(Default)]
pub struct DialogState {
    pub mode: DialogMode,
    pub key: Option<&'static str>,
    pub active: bool,
    pub title: SharedString,
    pub bounds: Option<Bounds<Pixels>>,
    /// Where the dialog is drawn while a soft keyboard is up (K0148 item 14): `bounds` moved up above the keyboard. `bounds` itself stays where the dialog is when there is none (what the content's
    /// measuring, the user's moving and the fitting to the window work on).
    pub lifted: Option<Bounds<Pixels>>,
    pub drag: Option<DialogDrag>,
    pub user_resized: bool,
    pub user_moved: bool,
    /// The size of the window the dialog was last placed in: when the window's size changes, a dialog the user has not moved is placed again by the rule it opened by (centred, or at the
    /// right edge for the ones that open there), and one the user has not resized takes its opening width again as far as the window allows (K0147: it stayed where a low window had put it).
    pub(crate) placed_in: Option<(Size<Pixels>, [f32; 4])>,
    /// The window's size changed: the next measuring of the content places the dialog again by its height (then this is cleared).
    pub(crate) recentre: bool,
    /// Center once using the measured content, then preserve the top across content changes.
    pub(crate) content_measured: bool,
    /// The highest the dialog's content has been since it opened (K0215 T34): it does not get lower again while it is open, so that another tab of it, or less in it, does not
    /// make it jump (it stays as high as the highest tab shown).
    pub(crate) tallest: Pixels,
    pub footer_height: Pixels,
    /// The attribute `esc_closes` turned OFF (`SidebarPanel::esc_closes(false)`): Escape does not close this modal dialog.
    pub(crate) esc_blocked: bool,
    pub focus: Option<FocusHandle>,
    pub(crate) focus_initialized: bool,
    pub form_controls:Vec<gpui_kit::component::form_controls::FormControl>,
    pub submit:form::SubmitType,
    pub(crate) submit_handler:Option<super::chrome::action_bar::ClickHandler>,
    pub(crate) single_normal:bool,
    pub(crate) has_submit_action:bool,
    /// A field of the dialog took the Enter that is being dispatched (`on_field_enter`): the dialog's own Enter (its default button) is not done for it. Put down by `dialog_enter` and, if that
    /// does not come, at the end of the dispatch.
    pub(crate) enter_used:bool,
    pub(crate) confirmation_restore: Option<FocusHandle>,
    pub scroll: ScrollHandle,
    pub overlay: Option<AnyElement>,
    /// The dialog this one was opened from, which stays open behind it (a parent dialog; the child is modal over it).
    /// The parent is drawn as it was (`inert`: it neither measures itself nor takes the pointer) until the child closes
    /// and gives it back as `BaseEditor::dialog`.
    pub parent: Option<Box<DialogState>>,
    /// Set only while the parent of a child dialog is drawn.
    pub inert: bool,
    /// The open dialog is one of the format's own (`Format::extra_dialogs`) drawn over the dialog it was opened from (K0134).
    pub extra_child: bool,
    /// `parent` is the state of a dialog under the format's last extra dialog, drawn each frame from the stack of `Format::extra_dialogs` (not opened with `open_child_dialog`).
    pub stacked: bool,
}

impl BaseEditor {
    pub fn interaction_layer(&self) -> InteractionLayer {
        if self.office_path_confirm_dialog_open {InteractionLayer::External}
        else if self.save_confirm_dialog_open {InteractionLayer::Save}
        else if self.external_update_dialog_open() {InteractionLayer::FileChanged}
        else if self.comment_delete.is_some() {InteractionLayer::CommentDelete}
        else if self.tab_transfer_confirm_open() {InteractionLayer::TabTransfer}
        else if self.alert.is_some() {InteractionLayer::Alert}
        else if self.ask.is_some() || self.count_question.is_some() {InteractionLayer::Ask}
        else if self.about_open {InteractionLayer::About}
        else if self.panel_message.is_some() {InteractionLayer::Message}
        else if with_format!(self, range_pick_active(self)) {InteractionLayer::SheetRange}
        else if self.dialog.active {InteractionLayer::Settings}
        else {InteractionLayer::Document}
    }
    /// Render and route from the same discriminant. Callers cannot place a confirmation below a modeless panel.
    pub(crate) fn render_dialog_stack(&mut self, d: Stateful<Div>, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let layer=self.interaction_layer();
        if layer.is_confirmation() {
            // Native text input and widget actions must not keep targeting a covered field.
            if self.dialog.confirmation_restore.is_none() {
                self.dialog.confirmation_restore=window.focused(cx).or_else(||Some(self.focus_handle.clone()));
                self.focus_handle.focus(window,cx);
            }
        } else if let Some(previous)=self.dialog.confirmation_restore.take() {
            if self.has_document {previous.focus(window,cx);} else {self.focus_handle.focus(window,cx);}
        }
        // A count question has its field focused and selected (the keys stay on the editor under any other confirmation).
        if layer == InteractionLayer::Ask {
            self.focus_count_question(window, cx);
        }
        if !matches!(layer, InteractionLayer::External|InteractionLayer::Save|InteractionLayer::FileChanged|InteractionLayer::CommentDelete|InteractionLayer::TabTransfer|InteractionLayer::Alert|InteractionLayer::Ask|InteractionLayer::Message) { self.msgbox.clear(); }
        let d=d.children(self.dialog.overlay.take());
        match layer {
            InteractionLayer::External=>d.child(self.render_office_path_confirm_dialog(window,cx)),
            InteractionLayer::Save=>d.child(self.render_save_confirm_dialog(window,cx)),
            #[cfg(not(target_family = "wasm"))]
            InteractionLayer::FileChanged=>d.child(self.render_external_update_dialog(cx)),
            InteractionLayer::CommentDelete=>d.child(self.render_delete_confirm(cx)),
            #[cfg(not(target_family = "wasm"))]
            InteractionLayer::TabTransfer=>d.child(crate::chrome::tab_bar::render_tab_transfer_confirm_dialog(self, cx)),
            InteractionLayer::Alert=>d.child(self.render_alert(cx)),
            InteractionLayer::Ask if self.count_question.is_some()=>d.child(self.render_count_question(cx)),
            InteractionLayer::Ask=>d.child(self.render_ask(cx)),
            InteractionLayer::About=>d.child(self.render_about(cx)),
            InteractionLayer::Message=>d.child(self.render_panel_message(cx)),
            _=>d.children(self.render_hyperlink_context()),
        }
    }
    /// Whether the D45 confirmation dialog for transferring a sole tab with a pending AI proposal is showing.
    fn tab_transfer_confirm_open(&self) -> bool {
        #[cfg(not(target_family = "wasm"))]
        { self.pending_tab_transfer.is_some() }
        #[cfg(target_family = "wasm")]
        { false }
    }
    /// Whether the question about the file changed by another app is showing (shell/file_watch.rs; never in the browser).
    fn external_update_dialog_open(&self) -> bool {
        #[cfg(not(target_family = "wasm"))]
        { self.watch.dialog }
        #[cfg(target_family = "wasm")]
        { false }
    }
    /// Show `message` under `title` in a message box with OK, over the dimmed window (the backdrop).
    pub fn show_alert(&mut self, title: SharedString, message: SharedString, cx: &mut Context<Self>) {
        self.alert = Some((title, message));
        self.dialog.drag = None;
        cx.notify();
    }
    pub fn dismiss_alert(&mut self, cx: &mut Context<Self>) {
        self.alert = None;
        cx.notify();
    }
    /// The message box of `show_alert`: OK (or Enter, Escape) closes it.
    pub(crate) fn render_alert(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use super::chrome::{ActionButtonKind, ActionDefinition, action_bar};
        let (title, message) = self.alert.clone().unwrap_or_default();
        let ok = ActionDefinition::new("alert-ok", super::i18n::text("shell.action.ok"), ActionButtonKind::Primary)
            .on_click(cx.listener(|this, _, _, cx| this.dismiss_alert(cx)));
        // The words of an alert can be copied whole (a service's error is sent to someone who can read it).
        let copy_text = message.to_string();
        let copy = ActionDefinition::new("alert-copy", super::i18n::text("_shell.copy"), ActionButtonKind::Normal)
            .not_cancel()
            .on_click(cx.listener(move |_, _, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()))));
        super::message_box::message_box("alert-dialog", title, message, action_bar().action(ok).action(copy), &self.msgbox, true, cx)
    }
    /// Ask `message` under `title` in a message box with OK and キャンセル; OK runs `on_ok`, キャンセル (or Escape) does nothing.
    pub fn ask(&mut self, title: SharedString, message: SharedString, on_ok: Rc<dyn Fn(&mut BaseEditor, &mut Context<BaseEditor>)>, cx: &mut Context<Self>) {
        self.ask = Some(PendingAsk { title, message, on_ok, yes_no: false, labels: None, alt: None, on_cancel: None });
        self.dialog.drag = None;
        cx.notify();
    }
    /// Whether a question is open.
    pub fn ask_open(&self) -> bool {
        self.ask.is_some()
    }
    /// The words of the question that is open (for the scenarios).
    pub fn ask_message(&self) -> Option<SharedString> {
        self.ask.as_ref().map(|a| a.message.clone())
    }
    /// `ask` with the buttons はい and いいえ (the user's K0019: deleting a sheet asks so).
    pub fn ask_yes_no(&mut self, title: SharedString, message: SharedString, on_yes: Rc<dyn Fn(&mut BaseEditor, &mut Context<BaseEditor>)>, cx: &mut Context<Self>) {
        self.ask = Some(PendingAsk { title, message, on_ok: on_yes, yes_no: true, labels: None, alt: None, on_cancel: None });
        self.dialog.drag = None;
        cx.notify();
    }
    /// `ask` with the words of the two buttons given (the first runs `on_ok`; the second, or Escape, closes), e.g. 取り除く… and 閉じる.
    pub fn ask_with_buttons(&mut self, title: SharedString, message: SharedString, ok_label: SharedString, cancel_label: SharedString, on_ok: Rc<dyn Fn(&mut BaseEditor, &mut Context<BaseEditor>)>, cx: &mut Context<Self>) {
        self.ask = Some(PendingAsk { title, message, on_ok, yes_no: false, labels: Some((ok_label, cancel_label)), alt: None, on_cancel: None });
        self.dialog.drag = None;
        cx.notify();
    }
    /// A question with three answers (K0163, the picture's source): `first` and `second` each run their own action, キャンセル (or Escape) does nothing.
    pub fn ask_with_alternative(&mut self, title: SharedString, first: (SharedString, Rc<dyn Fn(&mut BaseEditor, &mut Context<BaseEditor>)>),
        second: (SharedString, Rc<dyn Fn(&mut BaseEditor, &mut Context<BaseEditor>)>), cx: &mut Context<Self>) {
        self.ask = Some(PendingAsk { title, message: SharedString::default(), on_ok: first.1, yes_no: false, labels: Some((first.0, super::i18n::text("shell.action.cancel"))), alt: Some(second), on_cancel: None });
        self.dialog.drag = None;
        cx.notify();
    }
    /// A question with a message and three answers (K0284, a Marp deck's edits its Markdown does not keep): `first` (the primary button, Enter) and
    /// `second` each run their own action, キャンセル (or Escape) does nothing.
    pub fn ask_with_three(&mut self, title: SharedString, message: SharedString, first: (SharedString, Rc<dyn Fn(&mut BaseEditor, &mut Context<BaseEditor>)>),
        second: (SharedString, Rc<dyn Fn(&mut BaseEditor, &mut Context<BaseEditor>)>), cx: &mut Context<Self>) {
        self.ask = Some(PendingAsk { title, message, on_ok: first.1, yes_no: false, labels: Some((first.0, super::i18n::text("shell.action.cancel"))), alt: Some(second), on_cancel: None });
        self.dialog.drag = None;
        cx.notify();
    }
    /// A question with はい (the primary button, Enter), いいえ and キャンセル (Escape), each running its own action (#460: 「常に読み取り専用で開く」).
    pub fn ask_yes_no_cancel(&mut self, title: SharedString, message: SharedString, on_yes: Rc<dyn Fn(&mut BaseEditor, &mut Context<BaseEditor>)>,
        on_no: Rc<dyn Fn(&mut BaseEditor, &mut Context<BaseEditor>)>, on_cancel: Rc<dyn Fn(&mut BaseEditor, &mut Context<BaseEditor>)>, cx: &mut Context<Self>) {
        self.ask = Some(PendingAsk {
            title,
            message,
            on_ok: on_yes,
            yes_no: false,
            labels: Some((super::i18n::text("shell.action.yes"), super::i18n::text("shell.action.cancel"))),
            alt: Some((super::i18n::text("shell.action.no"), on_no)),
            on_cancel: Some(on_cancel),
        });
        self.dialog.drag = None;
        cx.notify();
    }
    /// The answer of `ask`: OK runs what was asked, キャンセル drops it (and runs `on_cancel` when the question has one).
    pub fn answer_ask(&mut self, ok: bool, cx: &mut Context<Self>) {
        if let Some(pending) = self.ask.take() {
            if ok {
                (pending.on_ok)(self, cx);
            } else if let Some(cancel) = pending.on_cancel {
                cancel(self, cx);
            }
        }
        cx.notify();
    }
    /// The third answer of `ask_with_alternative`.
    pub fn answer_ask_alt(&mut self, cx: &mut Context<Self>) {
        if let Some(pending) = self.ask.take() {
            if let Some((_, run)) = pending.alt {
                run(self, cx);
            }
        }
        cx.notify();
    }
    /// The message box of `ask`: OK and キャンセル.
    pub(crate) fn render_ask(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (title, message) = self.ask.as_ref().map(|a| (a.title.clone(), a.message.clone())).unwrap_or_default();
        let yes_no = self.ask.as_ref().is_some_and(|a| a.yes_no);
        let (ok_key, cancel_key) = if yes_no { ("shell.action.yes", "shell.action.no") } else { ("shell.action.ok", "shell.action.cancel") };
        let labels = self.ask.as_ref().and_then(|a| a.labels.clone());
        let (ok_text, cancel_text) = labels.map_or_else(|| (super::i18n::text(ok_key), super::i18n::text(cancel_key)), |(a, b)| (a, b));
        // K0163: a third answer (Files) between the first (Photos) and キャンセル.
        let alt_text = self.ask.as_ref().and_then(|a| a.alt.as_ref().map(|(text, _)| text.clone()));
        let actions = self.question_actions(ok_text, cancel_text, alt_text, cx);
        super::message_box::message_box_body("ask-dialog", title, message, None, actions, &self.msgbox, false, None, cx)
    }
    /// The buttons of a question on the confirmations' layer (`InteractionLayer::Ask`: `ask` and the count of `ask_count`): the first answers yes, the second (or
    /// Escape) no, both through `answer_question`, which goes to the question that is open. One pair for both, so they look and answer the same. `alt`: a third
    /// answer between them (`ask_with_alternative`, K0163), through `answer_ask_alt`.
    pub(crate) fn question_actions(&self, ok_text: SharedString, cancel_text: SharedString, alt: Option<SharedString>, cx: &mut Context<Self>) -> super::chrome::ActionBar {
        use super::chrome::{ActionButtonKind, ActionDefinition, action_bar};
        let ok = ActionDefinition::new("ask-ok", ok_text, ActionButtonKind::Primary)
            .on_click(cx.listener(|this, _, _, cx| this.answer_question(true, cx)));
        let cancel = ActionDefinition::new("ask-cancel", cancel_text, ActionButtonKind::Normal)
            .on_click(cx.listener(|this, _, _, cx| this.answer_question(false, cx)));
        let bar = action_bar().action(ok);
        let bar = match alt {
            Some(alt_text) => bar.action(ActionDefinition::new("ask-alt", alt_text, ActionButtonKind::Normal).on_click(cx.listener(|this, _, _, cx| this.answer_ask_alt(cx)))),
            None => bar,
        };
        bar.action(cancel)
    }
    /// Show the About screen as a modal dialog inside the window (every platform: shell/about.rs).
    pub fn show_about(&mut self, cx: &mut Context<Self>) {
        self.about_open = true;
        self.about_license_view = None;
        self.dialog.drag = None;
        #[cfg(not(target_family = "wasm"))]
        {
            self.about_licenses = super::about::collect_desktop_licenses();
        }
        #[cfg(target_family = "wasm")]
        {
            self.about_licenses.clear();
            let editor = cx.weak_entity();
            cx.spawn(async move |_, cx| {
                let items = crate::web::downloaded_item_licenses().await;
                let _ = editor.update(cx, |this, cx| {
                    if this.about_open {
                        this.about_licenses = items;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        cx.notify();
    }
    pub(crate) fn dismiss_about(&mut self, cx: &mut Context<Self>) {
        self.about_open = false;
        self.about_license_view = None;
        cx.notify();
    }
    pub(crate) fn dismiss_about_license(&mut self, cx: &mut Context<Self>) {
        self.about_license_view = None;
        cx.notify();
    }
    pub(crate) fn dismiss_about_or_child(&mut self, cx: &mut Context<Self>) {
        if self.about_license_view.is_some() {
            self.dismiss_about_license(cx);
        } else {
            self.dismiss_about(cx);
        }
    }
    pub(crate) fn open_about_license(&mut self, id: String, file: super::about::LicenseFile, cx: &mut Context<Self>) {
        let title: SharedString = format!("{id} - {}", file.name).into();
        #[cfg(not(target_family = "wasm"))]
        {
            use std::io::Read as _;
            // Cap read at 1 MiB (licence texts are a few KB; avoids memory spikes on unexpected files).
            const MAX_LICENCE_BYTES: u64 = 1024 * 1024;
            if let Ok(f) = std::fs::File::open(&file.path) {
                let mut bytes = Vec::new();
                if f.take(MAX_LICENCE_BYTES).read_to_end(&mut bytes).is_ok() {
                    let body = String::from_utf8_lossy(&bytes);
                    self.about_license_view = Some(super::about::AboutLicenseView::plain(title, &body));
                    cx.notify();
                }
            }
        }
        #[cfg(target_family = "wasm")]
        {
            let editor = cx.weak_entity();
            let key = file.idb_key;
            cx.spawn(async move |_, cx| {
                if let Some(bytes) = crate::web::font_load_one(&key).await {
                    const MAX_LICENCE_BYTES: usize = 1024 * 1024;
                    let slice = &bytes[..bytes.len().min(MAX_LICENCE_BYTES)];
                    let body = String::from_utf8_lossy(slice).into_owned();
                    let _ = editor.update(cx, |this, cx| {
                        if this.about_open {
                            this.about_license_view = Some(super::about::AboutLicenseView::plain(title, &body));
                            cx.notify();
                        }
                    });
                }
            })
            .detach();
        }
    }
    pub(crate) fn render_about(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = cx.weak_entity();
        let on_open_license: Rc<dyn Fn(String, super::about::LicenseFile, &mut Window, &mut App)> = Rc::new(move |id, file, _, cx| {
            let _ = editor.update(cx, |this, cx| this.open_about_license(id, file, cx));
        });
        let editor = cx.weak_entity();
        let on_bundled_licenses: Rc<dyn Fn(&mut App)> = Rc::new(move |cx| {
            let _ = editor.update(cx, |this, cx| {
                this.about_license_view = super::about::bundled_licenses_view();
                cx.notify();
            });
        });
        super::about::render_modal(
            &self.about_licenses,
            &self.about_licenses_scroll,
            self.about_license_view.as_ref(),
            on_open_license,
            on_bundled_licenses,
            cx.listener(|this, _, _, cx| this.dismiss_about_license(cx)),
            cx.listener(|this, _, _, cx| this.dismiss_about(cx)),
            cx,
        )
    }
    pub fn show_panel_message(&mut self, text: SharedString, cx: &mut Context<Self>) {
        with_format!(self, panel_message_shown(self));
        self.panel_message=Some(text);
        self.dialog.drag=None;
        if let Some(dnd)=&self.active_row_dnd {dnd.cancel();}
        cx.notify();
    }
    pub fn dismiss_panel_message(&mut self, cx: &mut Context<Self>) {
        self.panel_message = None;
        with_format!(self, panel_message_dismissed(self, cx));
        cx.notify();
    }
    /// The message of `show_panel_message`: the shared message box with OK (Enter and Escape press it). A format may put it
    /// beside what it is about (`panel_message_origin`: the sheet's rejected cell, which stays in view).
    pub(crate) fn render_panel_message(&self, cx: &Context<Self>) -> impl IntoElement {
        use super::chrome::{ActionButtonKind, ActionDefinition, action_bar};
        let editor = cx.entity().downgrade();
        let place = super::message_box::MessageBoxPlace {
            origin: with_format!(self, panel_message_origin(self)),
            measured: Box::new(move |bounds, cx| {
                let editor = editor.clone();
                cx.defer(move |cx| { let _ = editor.update(cx, |e, cx| { with_format!(e, panel_message_measured(e, bounds, cx)); }); });
            }),
        };
        let ok = ActionDefinition::new("panel-message-ok", super::i18n::text("shell.action.ok"), ActionButtonKind::Primary)
            .on_click(cx.listener(|e, _, _, cx| e.dismiss_panel_message(cx)));
        super::message_box::message_box_at("panel-message", super::i18n::text("shell.panel-message.title"),
            self.panel_message.clone().unwrap_or_default(), action_bar().action(ok), &self.msgbox, false, Some(place), cx)
    }
    /// The panel dialog now open, for the scenarios that press its primary (coloured) button (#261): `None` when no dialog is open;
    /// else whether the dialog has a primary button and, when it is enabled, what a press of it runs.
    pub fn open_dialog_primary(&self) -> Option<(bool, Option<crate::chrome::action_bar::ClickHandler>)> {
        self.dialog.active.then(|| (self.dialog.has_submit_action, self.dialog.submit_handler.clone()))
    }
    pub fn dialog_is_modal(&self) -> bool {
        self.dialog.active && self.dialog.mode == DialogMode::Modal
    }

    pub fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A print panel closed with its × (or Esc) is Cancel: the CMYK mode set in it goes back.
        if matches!(self.dialog.key, Some("print_panel" | "doc_print_panel" | "xlsx_print_panel")) {
            self.cancel_print_cmyk(cx);
        }
        if self.dialog.key==Some("dicom_dialog") && self.dicom_close_tags(false,cx){return;}
        if self.dialog.key==Some("color_picker_dialog"){self.close_color_picker_dialog(window,cx);return;}
        if self.dialog.key==Some("cmyk_profile_dialog"){self.close_cmyk_profile_chooser(window,cx);return;}
        if self.theme_colors_ui.editing && matches!(self.dialog.key,Some("docx_theme_panel"|"xlsx_theme_panel"|"theme_panel")) {self.set_theme_colors_editor(false,window,cx);return;}
        if with_format!(self, close_dialog(self, window, cx)) { return; }
        if self.dialog.key.is_some_and(|key|key.contains("autocorrect")) && self.cancel_autocorrect_entry() { self.dialog.bounds=None;cx.notify();return; }
        // A pane that stays on screen behind the dialog (the dialog is its child, K0134) stays when the dialog is closed.
        let keep_chart_pane = with_format!(self, keeps_sidebar_after_dialog(self)) || (self.dialog.active && self.right_pane.shown);
        // A child dialog closed (Escape, ×): its draft goes and the parent is the open dialog again; the parent is not closed with it (K0134).
        let depth_of = |d: &DialogState| { let mut n = 0; let mut cur = d.parent.as_deref(); while let Some(p) = cur { n += 1; cur = p.parent.as_deref(); } n };
        let was_child = self.dialog.parent.is_some();
        let depth_before = depth_of(&self.dialog);
        self.discard_current_dialog();
        if was_child && self.dialog.parent.is_some() && !self.dialog.stacked && depth_of(&self.dialog) >= depth_before {
            // The child's state is gone and its screen did not give the parent back: it is the open dialog again.
            self.close_child_dialog();
        }
        // The parent is the open dialog again (the chain can be longer than two: the grandparent stays behind it).
        if was_child && depth_of(&self.dialog) < depth_before && self.dialog.active {
            cx.notify();
            return;
        }
        self.finish_dialog_close(keep_chart_pane, window, cx);
    }

    /// Reset dialog layout/overlay state when switching dialog content in place (K0162 R10: single owner in `dialog.rs`).
    pub fn reset_dialog_state(&mut self) {
        self.dialog = Default::default();
    }

    /// Single terminal step for closing any dialog (K0162 R10): clears dialog state, updates `sidebar_open`, releases pointer capture, and restores editor focus.
    pub fn finish_dialog_close(&mut self, keep_sidebar: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_open = keep_sidebar;
        self.dialog.active = false;
        self.dialog.overlay = None;
        self.dialog.key = None;
        self.dialog.bounds = None;
        self.dialog.drag = None;
        window.release_pointer();
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// Single terminal step for closing a child dialog (restoring its parent) or a standalone dialog (`finish_dialog_close`).
    pub fn finish_child_or_dialog_close(&mut self, keep_sidebar: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.close_child_dialog() {
            window.release_pointer();
            cx.notify();
            return;
        }
        self.finish_dialog_close(keep_sidebar, window, cx);
    }

    /// Close the dialog via the single `close_dialog` exit from callbacks that only hold `Context<Self>` (such as `PendingAsk::on_ok`).
    pub fn close_dialog_deferred(&mut self, cx: &mut Context<Self>) {
        let editor = cx.weak_entity();
        cx.defer(move |cx| {
            let Some(handle) = cx.active_window().or_else(|| cx.windows().into_iter().next()) else { return };
            let _ = handle.update(cx, |_, window, cx| {
                let _ = editor.update(cx, |e, cx| e.close_dialog(window, cx));
            });
        });
    }

    /// Discard only the current command's UI draft. Applied document edits and unrelated live panes stay intact.
    pub(crate) fn discard_current_dialog(&mut self) {
        let Some(key) = self.dialog.key.take() else { return; };
        #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
        if super::chrome::discard_forced_dialog(key) {
            return;
        }
        match key {
            "symbol_panel" => {
                self.symbol = None;
                with_format!(self, discard_dialog(self, key));
                return;
            }
            "autorecover_settings_panel" => { self.autorecover_settings = None; return; }
            "recover_unsaved_panel" => { self.recover_unsaved = None; return; }
            "replace_fonts_panel" => { self.replace_fonts = None; return; }
            "rename_file_panel" => { self.rename_file = None; return; }
            "dicom_dialog" => { self.dicom_dialog = None; return; }
            #[cfg(not(target_family = "wasm"))]
            "password_dialog" => { self.password_dialog = None; return; }
            "host_file_dialog" => { self.host_fd_discard(); return; }
            "zoom_dialog" => { self.zoom_dialog_open = false; return; }
            "font_setup_dialog" => { self.font_setup_discard(); return; }
            "toolbar_customize_dialog" => { if let Some(s) = self.settings.as_mut() { s.customize = None; } self.close_child_dialog(); return; }
            "ai_connection_dialog" => { if let Some(s) = self.settings.as_mut() { s.ai_edit = None; } self.close_child_dialog(); return; }
            "settings_dialog" => { self.settings = None; self.toolbar_search_open = None; self.toolbar_search_submenu = None; return; }
            _ => {}
        }
        with_format!(self, discard_dialog(self, key));
    }

    /// Modal settings block background selection and commands, but retain the scrollbars and zoom controls.
    pub(crate) fn dialog_allows_pointer(&self, position: Point<Pixels>, _window: &Window) -> bool {
        // The save question is a higher-priority overlay and supplies its own backdrop.
        if self.interaction_layer().is_confirmation() { return true; }
        if !self.dialog_is_modal() { return true; }
        if self.dialog.lifted.or(self.dialog.bounds).is_some_and(|b| b.contains(&position)) { return true; }
        // Native title row: window dragging and window controls remain available, and so does the logo, which opens the start window.
        if position.y < px(36.) { return true; }
        if self.logo_bounds.get().is_some_and(|b| b.contains(&position)) { return true; }
        if self.workspace_bounds.is_some_and(|b| b.contains(&position)) { return true; }
        self.zoom_controls_bounds.get().is_some_and(|b| b.contains(&position))
    }

    /// Run before keymap resolution, so format-specific superscript bindings cannot consume viewport zoom.
    pub(crate) fn modal_viewport_keystroke(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        if !self.dialog_is_modal() || self.save_confirm_dialog_open { return; }
        // Some formats bind Cmd++ to character formatting. Modal viewport zoom takes precedence.
        if (key.modifiers.platform || key.modifiers.control) && matches!(key.key.as_str(), "+" | "=" | "-" | "0") {
            match key.key.as_str() {
                "+" | "=" => self.step_zoom(true, window, cx),
                "-" => self.step_zoom(false, window, cx),
                "0" if key.modifiers.alt => self.set_zoom(None, window, cx),
                _ => self.set_zoom(Some(1.), window, cx),
            }
            cx.stop_propagation();
            return;
        }
    }

    /// Whether a menu or a dropdown list (one that is closed by an outside click, not a hover tip) is open: it takes Escape
    /// before the modal dialog under it does. Popovers, selects and the dropdown menus register with `GlobalState`; the fallback
    /// context menu (Linux) lives in `Root`'s native-menu overlay (K0241); the menu bar's menu is the editor's.
    pub(crate) fn popup_takes_escape(&self, window: &Window, cx: &App) -> bool {
        gpui_kit::component::global_state::GlobalState::is_in_deferred_context(cx)
            || gpui_kit::component::Root::is_native_menu_open(window, cx)
            || self.open_menu.is_some()
    }

    pub fn cancel_table_reorder(&mut self,window:&mut Window,cx:&mut Context<Self>)->bool{
        if self.active_row_dnd.as_ref().is_some_and(|d|d.dragging().is_some()&&d.cancel()){window.release_pointer();cx.notify();return true;}
        false
    }
    /// Alt+letter on the topmost layer's action bar (shell/access_key.rs). True when the press was an access key (handled or swallowed).
    fn access_key_pressed(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        use super::access_key::{Pressed, Scope, dispatch};
        let scope = match self.interaction_layer() {
            InteractionLayer::Document | InteractionLayer::SheetRange => Scope::Off,
            // A modal dialog owns the keys; a modeless one only while the focus is in it.
            InteractionLayer::Settings => if self.dialog_is_modal() || self.dialog.focus.as_ref().is_some_and(|f| f.contains_focused(window, cx)) {Scope::Dialog} else {Scope::Off},
            _ => Scope::MessageBox,
        };
        match dispatch(window, key, scope) {
            Pressed::No => false,
            Pressed::Disabled => true,
            Pressed::Click(handler) => { window.defer(cx, move |w, cx| handler(&ClickEvent::default(), w, cx)); true }
        }
    }
    pub(crate) fn dialog_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key=="escape"&&self.cancel_table_reorder(window,cx){cx.stop_propagation();return;}
        let key = &event.keystroke;
        if self.customize_key(event, window, cx) {window.prevent_default();cx.stop_propagation();return;}
        if self.access_key_pressed(key, window, cx) {window.prevent_default();cx.stop_propagation();return;}
        // The menu bar's keys: Alt+letter, Alt+J, Alt+D, F10 (Windows and Linux).
        if self.bar_key_down(key, window, cx) {window.prevent_default();cx.stop_propagation();return;}
        // The count question's field takes the keys it types and moves with (digits, arrows, Backspace): only Escape and Enter answer
        // the question (K0171 T23; the other confirmations have no field and keep every key from the page under them).
        if self.interaction_layer()==InteractionLayer::Ask && self.count_question.is_some() && !matches!(key.key.as_str(),"escape"|"enter") {return;}
        if self.interaction_layer().is_confirmation() {
            if self.panel_message.is_some() && matches!(key.key.as_str(),"escape"|"enter") {self.dismiss_panel_message(cx);}
            else if self.interaction_layer()==InteractionLayer::External && key.key == "escape" {self.close_office_path_confirm_dialog(cx);}
            else if self.save_confirm_dialog_open && key.key == "escape" {self.close_save_confirm_dialog(cx);}
            // Enter presses the primary button, 保存.
            else if self.save_confirm_dialog_open && key.key == "enter" {self.confirm_save_and_close(window, cx);}
            else if self.comment_delete.is_some() && key.key == "escape" {self.comment_delete = None; cx.notify();}
            else if self.interaction_layer()==InteractionLayer::Alert && matches!(key.key.as_str(),"escape"|"enter") {self.dismiss_alert(cx);}
            else if self.interaction_layer()==InteractionLayer::Ask && key.key == "escape" {self.answer_question(false, cx);}
            else if self.interaction_layer()==InteractionLayer::Ask && key.key == "enter" {self.answer_question(true, cx);}
            else if self.interaction_layer()==InteractionLayer::About && matches!(key.key.as_str(),"escape"|"enter") {self.dismiss_about_or_child(cx);}
            else if self.interaction_layer()==InteractionLayer::FileChanged {
                // Escape is いいえ.
                if key.key == "escape" {self.dismiss_external_update_if_open(cx);}
            }
            cx.stop_propagation();
            return;
        }
        if key.key=="enter" && !key.modifiers.alt && self.dialog_enter(if cfg!(target_os="macos"){key.modifiers.platform}else{key.modifiers.control},key.modifiers.shift,window,cx) {window.prevent_default();cx.stop_propagation();return;}
        // Up and Down choose among the options of the insert or delete cells dialog and of 並べ替える範囲の確認.
        if matches!(key.key.as_str(),"up"|"down") && !key.modifiers.platform && !key.modifiers.control && !key.modifiers.alt && !key.modifiers.shift && with_format!(self, dialog_arrow_step(self, if key.key=="down"{1}else{-1}, cx)) {cx.stop_propagation();return;}
        if !self.dialog_is_modal() { return; }
        if self.save_confirm_dialog_open {
            if key.key == "escape" { self.close_save_confirm_dialog(cx); }
            cx.stop_propagation();
            return;
        }
        if key.key == "escape" {
            if self.dismiss_toolbar_dropdown(window,cx) {cx.stop_propagation();return;}
            if self.cancel_table_reorder(window,cx){cx.stop_propagation();return;}
            // A drag in the dialog is cancelled by Escape; the dialog stays.
            if cx.stop_active_drag(window){cx.stop_propagation();return;}
            // A menu or dropdown list that is open takes Escape (it closes itself); the dialog stays.
            if self.popup_takes_escape(window, cx){return;}
            // An input method that is composing takes Escape (it cancels the composition); the dialog stays.
            if self.dialog.form_controls.iter().any(|c|c.focus.as_ref().is_some_and(|f|f.is_focused(window))&&c.composing.clone().is_some_and(|f|f(window,cx))){return;}
            // The dialog attribute `esc_closes` (default ON).
            if !self.dialog.esc_blocked {self.close_dialog(window, cx);}
            cx.stop_propagation();
            return;
        }
        // A focused field still edits its own text; keyboard navigation must never reach the document.
        let searching = self.toolbar_search_open.and_then(|id| self.toolbar_search_inputs.get(id))
            .is_some_and(|input| input.read(cx).focus_handle(cx).is_focused(window));
        if !searching && !self.dialog.focus.as_ref().is_some_and(|f| f.contains_focused(window, cx)) {
            cx.stop_propagation();
        }
    }

    /// `pub` for the unit test of the Enter order (`shell::enter_used_mark_*`); the editor calls it from the dialog's Enter action only.
    #[doc(hidden)]
    pub fn dialog_enter(&mut self,modified:bool,shift:bool,window:&mut Window,cx:&mut Context<Self>)->bool {
        if shift || !self.dialog.active || self.font_size_menu_open || self.toolbar_search_open.is_some()
            || !(self.dialog_is_modal() || self.dialog.focus.as_ref().is_some_and(|f|f.contains_focused(window,cx))) {return false;}
        // A field that did something with this Enter (`on_field_enter`) is the Enter's: the default button is not pressed for it as well (it would do the same twice).
        if std::mem::take(&mut self.dialog.enter_used){return false;}
        let composing=self.dialog.form_controls.iter().find(|c|c.focus.as_ref().is_some_and(|f|f.is_focused(window))).and_then(|c|c.composing.clone());
        if composing.is_some_and(|f|f(window,cx)){return false;}
        if self.dialog.has_submit_action && form::shortcut(self.dialog.submit,&self.dialog.form_controls,self.dialog.single_normal,modified) {if let Some(handler)=self.dialog.submit_handler.clone(){
            // What the field with the focus does with this Enter (`on_field_enter`) it does from its event, which comes after the action: the mark is looked at again when the button's turn comes.
            let editor=cx.weak_entity();
            window.defer(cx,move|w,cx|{
                if !editor.update(cx,|e,_|std::mem::take(&mut e.dialog.enter_used)).unwrap_or(false){handler(&ClickEvent::default(),w,cx);}
            });
        }return true;}
        // Do not let old single-field Enter callbacks bypass a multi-field form's policy.
        self.dialog.has_submit_action && self.dialog.form_controls.iter().any(|c|c.kind==gpui_kit::component::form_controls::ControlKind::Text && c.focus.as_ref().is_some_and(|f|f.is_focused(window)))
    }

    /// The Enter that a field of the dialog took (`on_field_enter`) is marked as used, for `dialog_enter` to see.
    #[doc(hidden)]
    pub fn field_took_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog.enter_used = true;
        // The Enter goes up to the dialog within this dispatch; if it does not (no dialog is open, or the action does not come), the mark must not wait for the next Enter.
        let editor = cx.weak_entity();
        window.defer(cx, move |_, cx| {
            editor.update(cx, |e, _| e.dialog.enter_used = false).ok();
        });
    }

    /// Actions dispatch before ordinary key handlers. Block document actions in capture,
    /// while leaving the input widget's own copy/paste/undo actions available.
    pub(crate) fn guard_panel_actions(&self, mut element: Stateful<Div>, cx: &Context<Self>) -> Stateful<Div> {
        // Enter (with Ctrl or Cmd too) goes to the field that has the focus first (a single-line field takes its text with it: `PressEnter`, and lets the action go on); the dialog's own Enter (its
        // default button, as the form's policy says: `form::shortcut`) is done when the action comes back up here, so a field that used the Enter is not also the dialog's OK. A field that does
        // not use it (a button, a list) lets it through as before.
        element=element.on_action(cx.listener(|e,action:&gpui_kit::component::input::Enter,w,cx|{if e.dialog_enter(action.secondary,action.shift,w,cx){cx.stop_propagation();}else{cx.propagate();}}));
        let names: Vec<_> = cx.all_action_names().iter().copied().filter(|name| {
            name.starts_with("ibis_office::") || name.starts_with("docx::") || name.starts_with("pptx::")
        }).collect();
        // The actions Enter and Escape are bound to (CancelTool, a sheet's SelectCellDown, ...): they reach this guard
        // before the key handlers, so the message box of `show_alert` closes on them here.
        let closes_alert: Vec<std::any::TypeId> = ["enter", "escape"].iter()
            .filter_map(|key| Keystroke::parse(key).ok())
            .flat_map(|key| cx.all_bindings_for_input(&[key]))
            .map(|binding| binding.action().as_any().type_id())
            .collect();
        for name in names {
            if ["::OpenStartWindow", "::Quit", "::AndroidBack"]
                .iter().any(|suffix| name.ends_with(suffix)) { continue; }
            let Ok(action) = cx.build_action(name, None) else { continue; };
            let editor = cx.weak_entity();
            let closes_alert = closes_alert.contains(&action.as_any().type_id());
            // The medical image dialog has its own Delete, undo and redo (K0216 D3): they reach it (`BaseEditor::delete_selection`, `undo`, `redo`).
            let dicom_own = ["::DeleteSelection", "::Undo", "::Redo"].iter().any(|suffix| name.ends_with(suffix));
            element.interactivity().capture_action_type(action.as_any().type_id(), move |_, window, app| {
                editor.update(app, |this, cx| {
                    // A command that does not only look at the sheet shown has every sheet of a workbook opened a sheet at a time read first (#418).
                    this.read_before_input(Some(name), None);
                    // The grid inside the chart's data pane is a sheet editor of its own: its keys (Enter, the arrows, Tab, copy, ...) go
                    // to it, as they do in a sheet (Esc closes the dialog, unless a cell is being typed in).
                    if this.chart_grid_takes_keys(name.ends_with("::CancelTool"), window, cx) {return;}
                    if name.ends_with("::CancelTool")&&this.dismiss_toolbar_dropdown(window,cx){cx.stop_propagation();return;}
                    if name.ends_with("::CancelTool")&&this.cancel_table_reorder(window,cx){cx.stop_propagation();return;}
                    if dicom_own && this.dicom_dialog.is_some() && !this.interaction_layer().is_confirmation() {return;}
                    if this.dialog_is_modal() || this.interaction_layer().is_confirmation() {
                        if closes_alert && this.interaction_layer()==InteractionLayer::Alert {this.dismiss_alert(cx);}
                        else if closes_alert && this.interaction_layer()==InteractionLayer::About {this.dismiss_about_or_child(cx);}
                        else if closes_alert && this.interaction_layer()==InteractionLayer::Ask {this.answer_question(name.ends_with("::CancelTool") == false, cx);}
                        else if name.ends_with("::CancelTool") {
                            if this.office_path_confirm_dialog_open { this.close_office_path_confirm_dialog(cx); }
                            else if this.save_confirm_dialog_open { this.close_save_confirm_dialog(cx); }
                            else if this.dismiss_external_update_if_open(cx) {}
                            else if this.comment_delete.is_some() {this.comment_delete = None; cx.notify();}
                            else if this.panel_message.is_some() {this.dismiss_panel_message(cx);}
                            else if !this.interaction_layer().is_confirmation() && !this.dialog.esc_blocked && !this.popup_takes_escape(window, cx) && !cx.has_active_drag() { this.close_dialog(window, cx); }
                        }
                        cx.stop_propagation();
                    }
                }).ok();
            });
        }
        element
    }

    /// A drag of the dialog ended: a resize keeps the size for the next time the dialog opens (K0045), a splitter keeps its place.
    pub(crate) fn finish_dialog_drag(&mut self, drag: DialogDrag) {
        match drag {
            DialogDrag::Resize { .. } => {
                if let (Some((w, h)), Some(bounds)) = (remembered_size_keys(self.dialog.key), self.dialog.bounds) {
                    crate::settings::set(w, &format!("{}", f32::from(bounds.size.width).round() as i32));
                    crate::settings::set(h, &format!("{}", f32::from(bounds.size.height).round() as i32));
                }
            }
            DialogDrag::Move { .. } => {}
        }
    }

    pub(crate) fn move_dialog(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.dialog.drag else { return false; };
        let Some(mut bounds) = self.dialog.bounds else { return false; };
        let viewport = window.viewport_size();
        match drag {
            DialogDrag::Move { pointer, origin } => {
                let offset = event.position - pointer;
                self.dialog.user_moved = true;
                bounds.origin.x = origin.x + offset.x;
                bounds.origin.y = origin.y + offset.y;
            }
            DialogDrag::Resize { pointer, bounds: original, edge } => {
                self.dialog.user_resized = true;
                // (A dialog the user has given a size by its edges stays where they left it when the window changes.)
                self.dialog.user_moved = true;
                bounds = edge.bounds(original, event.position-pointer, viewport);
            }
        }
        self.dialog.bounds = Some(bounds);
        cx.notify();
        true
    }

    /// The width the open dialog opens at (before it is fitted to the window).
    fn dialog_preferred_width(&self) -> f32 {
        match self.dialog.key {
            Some("presentation_properties_panel") | Some("sheet_doc_properties_panel") => 520. * 0.7,
            Some("font_panel") => 520. * 0.6,
            Some("docx_compress_panel") | Some("compress_panel") => 520. * 0.55,
            Some("fit_text_panel") | Some("tate_chu_yoko_panel") => 320.,
            // K0211 R1: 2.5 times the 320 px it was drawn at (its 208 px was raised to the 320 px minimum), so its rows stay on one line.
            Some("ruby_panel") => 800.,
            Some("style_panel") | Some("doc_properties_panel") => 520. * 0.8,
            Some("cells_dialog_panel") | Some("sort_ask_panel") | Some("cell_size_panel") | Some("grid_guides_panel") => 520. * 0.7,
            Some("tab_stop_editor") => 320.,
            Some("names_dialog") => 400.,
            Some("pivot_value_dialog") => 400.,
            Some("pivot_field_dialog") => 360.,
            Some("autofilter_condition_dialog") => 400.,
            Some("autofilter_top_dialog") => 340.,
            Some("data_table_panel") => 364.,
            Some("conditional_panel") => 650.,
            Some("conditional_rule_editor") => 480.,
            Some("chart_series_editor") => if with_format!(self, range_pick_active(self)) {320.} else {520.},
            Some("merge_recipients") | Some("merge_import") => 820.,
            Some("scenario_manager_panel") => 760.,
            Some("paragraph_panel") => 520. * 0.8,
            Some("animation_options_panel") => 360.,
            Some("tab_panel") => 520. * 0.7,
            // The page setup dialog is 30 % wider than the default (its segment rows hold many items).
            Some("page_setup_panel") => 520. * 1.3,
            Some("settings_dialog") => crate::settings_dialog::DIALOG_WIDTH,
            Some("toolbar_customize_dialog") => crate::toolbar_customize::DIALOG_WIDTH,
            Some("host_file_dialog") => crate::host_file_dialog::DIALOG_WIDTH,
            Some("dicom_dialog") => crate::dicom_dialog::DIALOG_WIDTH,
            _ => 520.,
        }
    }

    /// The top and bottom of the part of the window a dialog is placed in and held to (K0215 T34): under the menu bar and the toolbar (over the toolbar when the bars are at the
    /// window's bottom), 8 points from them and from the edge of the window's safe area (a press under Android's status bar is the system's: a close button there cannot be pressed, K0305).
    /// A window too low to leave 260 points that way gives the whole height of its safe area.
    pub fn dialog_area(&self, viewport: Size<Pixels>) -> (Pixels, Pixels) {
        const GAP: f32 = 8.;
        let bar = self.toolbar_bounds.get();
        let [_, safe_top, _, safe_bottom] = crate::safe_area::current();
        let (safe_top, safe_bottom) = (px(safe_top), viewport.height - px(safe_bottom));
        let (mut top, mut bottom) = (safe_top + px(GAP), safe_bottom - px(GAP));
        if bar.size.height > px(0.) && bar.bottom() <= viewport.height {
            if bar.origin.y + bar.size.height / 2. < viewport.height / 2. {
                top = top.max(bar.bottom() + px(GAP));
            } else {
                bottom = bottom.min(bar.origin.y - px(GAP));
            }
        }
        if bottom - top < px(260.) { (safe_top, safe_bottom) } else { (top, bottom) }
    }

    /// Where the top of a dialog `height` high goes in the dialog's area: in its middle, and at its top when the dialog is higher.
    pub fn dialog_top(&self, height: Pixels, viewport: Size<Pixels>) -> Pixels {
        let (top, bottom) = self.dialog_area(viewport);
        top + ((bottom - top - height) / 2.).max(px(0.))
    }

    /// Where the left edge of the open dialog `width` wide is put in a window `viewport` big: at the right edge for the ones that open beside what they are about, else centred. Inside the safe area (a
    /// phone on its side has its cutout there).
    fn dialog_left(&self, width: Pixels, viewport: Size<Pixels>) -> Pixels {
        let [left, _, right, _] = crate::safe_area::current();
        let (left, right) = (px(left), viewport.width - px(right));
        if matches!(self.dialog.key,Some("tab_stop_editor" | "chart_series_editor" | "names_dialog")) {(right-width).max(left)} else if self.dialog.key==Some("animation_options_panel") {
            // At the main window's right edge, next to the animation pane (the list stays in sight).
            let pane=if self.right_pane.shown {px(self.sidebar_width.max(super::chrome::SIDEBAR_WIDTH))} else {px(0.)};
            (right-pane-width).max(left)
        } else {(left + (right - left - width) / 2.).max(left)}
    }

    pub(crate) fn render_dialog(&mut self, panel: SidebarPanel, footer: Option<crate::chrome::ActionBar>, mode: DialogMode,
        window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let backdrop = super::chrome::take_panel_backdrop() && mode == DialogMode::Modal;
        self.dialog.esc_blocked = !super::chrome::take_panel_esc_closes();
        let (panel,footer,mode)=if with_format!(self, range_pick_active(self)) && self.dialog.key!=Some("chart_series_editor") {
            let owner_title=panel.title.clone();
            let mut picker=with_format!(self, range_pick_panel(self, cx)).unwrap();picker.title=owner_title;
            let footer=super::chrome::take_sidebar_footer();
            (picker,footer,DialogMode::Modeless)
        } else {(panel,footer,mode)};
        // The default footer (閉じる only) is for a dialog with nothing to send: it is not a default button, Enter does not close it (Esc and a press do).
        let footer=footer.or_else(||Some(super::chrome::action_bar().action({let close=super::chrome::ActionDefinition::new("dialog-default-close",super::i18n::text("_shell.close"),super::chrome::ActionButtonKind::Normal).on_click(cx.listener(|e,_,w,cx|e.close_dialog(w,cx)));close.no_submit()})));
        let options=form::OPTIONS.with(|o|o.get());
        let header=super::chrome::take_panel_header();
        let title_actions=super::chrome::take_panel_title_actions();
        let header_height=if header.is_some(){px(super::chrome::panel::PANEL_HEADER_HEIGHT)}else{px(0.)};
        let (submit_handler,single_normal,has_submit_action)=footer.as_ref().map(|f|f.submit_action()).unwrap_or_default();
        self.dialog.submit=options.submit;self.dialog.submit_handler=submit_handler;self.dialog.single_normal=single_normal;self.dialog.has_submit_action=has_submit_action;
        let viewport = window.viewport_size();
        let safe = crate::safe_area::current();
        // The window's safe area: no dialog is wider or higher than it.
        let room = size(viewport.width - px(safe[0] + safe[2]), viewport.height - px(safe[1] + safe[3]));
        let is_opening = self.dialog.title != panel.title || self.dialog.bounds.is_none();
        if is_opening {
            let preferred = self.dialog_preferred_width();
            let width = px(preferred).min(room.width).max(px(320.));
            self.dialog.user_resized = false;
            self.dialog.user_moved = false;
            self.dialog.content_measured = false;
            self.dialog.tallest = px(0.);
            self.dialog.focus_initialized = false;
            self.dialog.footer_height = if footer.is_some() { px(super::chrome::button_height() + 2. * super::chrome::ACTION_BAR_PADDING_Y + 1.) } else { px(0.) };
            let (area_top, area_bottom) = self.dialog_area(viewport);
            let height = px(560.).min((area_bottom - area_top).max(px(180.)));
            // The size the user gave it last time (kept to the window's view), else the default.
            let remembered = remembered_size(self.dialog.key);
            let (width, height) = match remembered {
                Some((w, h)) => (px(w).min(room.width).max(px(320.).min(room.width)), px(h).min(room.height).max(px(260.).min(room.height))),
                None => (width, height),
            };
            self.dialog.bounds = Some(Bounds::new(
                point(self.dialog_left(width, viewport), self.dialog_top(height, viewport)), size(width, height)));
            // A remembered size is a size the user chose: the height is the bounds' own, not the content's.
            self.dialog.user_resized = remembered.is_some();
            self.dialog.title = panel.title.clone();
            self.dialog.scroll = ScrollHandle::new();
            self.dialog.recentre = false;
        } else if let Some(mut bounds) = self.dialog.bounds && self.dialog.placed_in.is_some_and(|v| v != (viewport, safe)) {
            // The window's size or its safe area (told after the first drawing on a phone) changed (K0147): placed again as it opened, unless the user has moved or resized it.
            if !self.dialog.user_resized {
                bounds.size.width = px(self.dialog_preferred_width()).min(room.width).max(px(320.));
            }
            if !self.dialog.user_moved {
                bounds.origin.x = self.dialog_left(bounds.size.width, viewport);
                bounds.origin.y = self.dialog_top(bounds.size.height, viewport);
                self.dialog.recentre = true;
            }
            self.dialog.bounds = Some(bounds);
        }
        self.dialog.placed_in = Some((viewport, safe));
        let focus = self.dialog.focus.get_or_insert_with(|| cx.focus_handle()).clone();
        if is_opening && mode == DialogMode::Modal {
            // K0168 R6: a modal dialog opening moves focus away from the document/panel; complete any active IME composition first.
            self.commit_composition(window, cx);
            crate::text_field_registry::commit_focused_composition(window, cx);
        }
        self.dialog.mode = mode;
        self.dialog.active = true;
        // A dialog with a remembered size follows the window when it gets narrower or lower (the remembered value stays as it was).
        if remembered_size_keys(self.dialog.key).is_some() {
            let corner = point(px(safe[0]), px(safe[1]));
            let mut fitted = self.dialog.bounds.unwrap();
            fitted.origin = fitted.origin - corner;
            fitted = resize::fit_to_viewport(fitted, room);
            fitted.origin = fitted.origin + corner;
            if Some(fitted) != self.dialog.bounds { self.dialog.bounds = Some(fitted); }
        }
        // K0148 item 14: with a soft keyboard up the dialog is drawn with its bottom at the keyboard's top (and its top not above the safe area's: it is cut shorter); `bounds` is not moved.
        let covered = self.soft_keyboard.covered();
        self.dialog.lifted = (covered > 0.5).then(|| above_keyboard(self.dialog.bounds.unwrap(), viewport.height, safe, covered));
        let bounds = self.dialog.lifted.unwrap_or(self.dialog.bounds.unwrap());
        let scroll = self.dialog.scroll.clone();
        let manual = self.dialog.user_resized;
        let inert = self.dialog.inert;
        let autocorrect_parent = with_format!(self, autocorrect_dialog_parent_open(self));
        let fill_height = !with_format!(self, range_pick_active(self)) && (matches!(self.dialog.key,Some("field_panel"|"function_panel"|"dedupe_panel"|"settings_dialog"|"toolbar_customize_dialog"|"host_file_dialog")) || (autocorrect_parent && matches!(self.dialog.key,Some("doc_autocorrect_panel"|"autocorrect_panel"|"pptx_autocorrect_panel"))));
        let (area_top, area_bottom) = self.dialog_area(viewport);
        // Over a soft keyboard the room is what is left between the safe area's top and the keyboard: the content is cut (it scrolls), not the footer.
        let max_height = if self.dialog.lifted.is_some() { room_above_keyboard(viewport.height, safe, covered) } else { (area_bottom - area_top).max(px(100.)) };
        let tallest = self.dialog.tallest.min(max_height);
        // The settings dialog is as high as its content wants (the table fills it), not as high as the window allows.
        let fixed_height = match self.dialog.key { Some("toolbar_customize_dialog") => Some(px(crate::toolbar_customize::DIALOG_HEIGHT).min(max_height)), Some("settings_dialog") => Some(px(crate::settings_dialog::DIALOG_HEIGHT).min(max_height)), Some("host_file_dialog") => Some(px(crate::host_file_dialog::DIALOG_HEIGHT).min(max_height)), _ => None };
        let max_body = (max_height - px(46.) - self.dialog.footer_height - header_height).max(px(0.));
        let editor_measure = cx.entity().downgrade();
        let footer_measure = cx.entity().downgrade();
        // Track the actual content as a direct scroll child so its minimum width
        // contributes to horizontal overflow, while auto-width content still reflows.
        let body=form::Content{body:panel.body,editor:cx.weak_entity(),key:self.dialog.key,options}.into_any_element();
        let body = if fill_height {super::chrome::panel_body(body).h_full().into_any_element()} else {body};
        let dialog = v_flex().id("settings-dialog").occlude().absolute().left(bounds.origin.x).top(bounds.origin.y)
            .w(bounds.size.width).min_w(px(320.))
            .when(manual || fill_height, |d| d.h(if fill_height && !manual { fixed_height.unwrap_or(max_height) } else { bounds.size.height }).min_h(if fill_height {px(260.)} else {px(180.)}.min(max_height)))
            .when(!manual && !fill_height, |d| d.h_auto().min_h(tallest).max_h(max_height))
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .focus_trap("settings-dialog-trap", &focus).key_context("Dialog")
            .on_action(cx.listener(|e,_:&SubmitEnter,w,cx|{if e.dialog_enter(false,false,w,cx){cx.stop_propagation();}else{cx.propagate();}}))
            .on_action(cx.listener(|e,_:&SubmitModifiedEnter,w,cx|{if e.dialog_enter(true,false,w,cx){cx.stop_propagation();}else{cx.propagate();}}))
            .bg(rgb(0xffffff)).border_1().border_color(rgb(BORDER)).rounded(px(8.)).shadow_lg()
            .child(h_flex().id("settings-dialog-title").relative().h(px(44.)).flex_none().px(px(12.)).gap(px(4.))
                .items_center().justify_between().border_b_1().border_color(rgb(BORDER))
                .child(if inert { div().absolute().left_0().top_0().bottom_0().right(px(44.)).into_any_element() } else { dialog_drag_surface(cx).into_any_element() })
                .child(div().flex_1().min_w_0().truncate().text_size(px(14.)).font_weight(FontWeight::MEDIUM).text_color(rgb(TEXT))
                    .child(super::chrome::panel::panel_title(&panel.title)))
                .child(h_flex().flex_none().items_center().gap(px(2.)).children(title_actions).child(super::chrome::panel_close_button(&cx.weak_entity(), super::chrome::PanelPlace::Dialog, (!inert).then(|| -> super::chrome::Handler { std::rc::Rc::new(|this, window, cx| this.close_dialog(window, cx)) })))))
            .children(header.map(super::chrome::panel::panel_header_host))
            .child(div().relative().min_h_0().w_full()
                .when(manual || fill_height, |d| d.flex_1())
                // Held as high as its highest tab (`tallest`): the body takes the room, the footer stays at the bottom.
                .when(!manual && !fill_height, |d| d.flex_grow(1.))
                .child(div().id("settings-dialog-body").w_full()
                    .when(manual || fill_height, |d| d.h_full())
                    .when(!manual && !fill_height, |d| d.max_h(max_body))
                    .when(!fill_height, |d|d.p(px(super::chrome::FORM_PADDING)).overflow_scroll().track_scroll(&scroll))
                    .when(fill_height, |d|d.overflow_hidden()).child(crate::text_field_registry::scroll_scope(scroll.clone(), body)))
                .when(!fill_height, |d|d.child(super::chrome::always_visible_scrollbar_overlay("settings-dialog-scrollbar", scroll.clone(), None))
                    .child(super::chrome::horizontal_scrollbar_overlay("settings-dialog-horizontal-scrollbar", scroll))))
            .when_some(footer, |d, footer| d.child(super::chrome::action_bar_host(footer.access_scope(if inert {super::access_key::Scope::Off} else {super::access_key::Scope::Dialog}))
                .when(!inert, |d| d.child(canvas(|_, _, _| (), move |measured, _, _, cx| {
                    let editor = footer_measure.clone();
                    cx.defer(move |cx| { let _ = editor.update(cx, |this, cx| {
                        if (this.dialog.footer_height - measured.size.height).abs() > px(0.5) {
                            this.dialog.footer_height = measured.size.height; cx.notify();
                        }
                    }); });
                }).absolute().inset_0()))))
            .when(!inert, |d| d.child(canvas(|_, _, _| (), move |measured, _, _, cx| {
                let editor = editor_measure.clone();
                cx.defer(move |cx| { let _ = editor.update(cx, |this, cx| {
                    let Some(mut actual) = this.dialog.bounds else { return; };
                    if !this.dialog.active { return; }
                    // The absolute measurement canvas covers the padding box; include both 1px borders.
                    let outer_height = measured.size.height + px(2.);
                    let first_measurement = !this.dialog.content_measured;
                    this.dialog.content_measured = true;
                    let recentre = std::mem::take(&mut this.dialog.recentre);
                    this.dialog.tallest = this.dialog.tallest.max(outer_height);
                    let before = actual;
                    let grew = first_measurement || (actual.size.height - outer_height).abs() > px(0.5);
                    if grew {
                        actual.size.height = outer_height;
                    }
                    // Placed by what is drawn now (the toolbar's place is the one of this frame: a window made wider puts its bars back at the top).
                    let (area_top, area_bottom) = this.dialog_area(viewport);
                    if !this.dialog.user_resized && (first_measurement || recentre) && !this.dialog.user_moved {
                        actual.origin.y = this.dialog_top(actual.size.height, viewport);
                    } else if grew && !this.dialog.user_resized && actual.bottom() > area_bottom + px(0.5) {
                        // Higher than before (another tab): up only as far as the area's bottom makes it (its top stays where it can; where the user moved it, it stays).
                        actual.origin.y = (area_bottom - actual.size.height).max(area_top.min(actual.origin.y));
                    }
                    if first_measurement || actual != before {
                        this.dialog.bounds = Some(actual); cx.notify();
                    }
                }); });
            }).absolute().inset_0()))
            .children(if inert { Vec::new() } else { resize::handles(cx) })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if let Some(drag) = this.dialog.drag.take() { this.finish_dialog_drag(drag); }
                cx.stop_propagation();
            }))
            .into_any_element();
        // The attribute `backdrop` (default OFF): a dim layer behind the modal dialog, the same as `confirmation_surface(_, true)`.
        if backdrop { div().absolute().inset_0().bg(gpui_kit::rgba(BACKDROP_COLOR)).child(dialog).into_any_element() } else { dialog }
    }
}

/// Cover the document's hitboxes, underneath its actual scrollbars. Wheel events pass through.
pub fn viewport_shield() -> Div {
    div().absolute().inset_0().block_mouse_except_scroll()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// Capture the title grab so fields cannot become hovered during a drag.
fn dialog_drag_surface(cx: &Context<BaseEditor>) -> impl IntoElement {
    let editor = cx.entity().downgrade();
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            let down = editor.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                    let _ = down.update(cx, |this, cx| {
                        if this.toolbar_search_open.is_some() || this.interaction_layer().is_confirmation() { return; }
                        if let Some(bounds)=this.dialog.bounds {
                            if let Some(edge)=resize::edge_at(bounds,event.position) {
                                this.dialog.drag=Some(DialogDrag::Resize{pointer:event.position,bounds,edge});
                                window.capture_pointer(hitbox.id);cx.notify();cx.stop_propagation();
                            }
                        }
                    });
                }
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left && hitbox.is_hovered(window) {
                    let _ = down.update(cx, |this, cx| {
                        if let Some(bounds) = this.dialog.bounds {
                            this.dialog.drag = Some(DialogDrag::Move { pointer: event.position, origin: bounds.origin });
                            window.capture_pointer(hitbox.id);
                            cx.notify();
                            cx.stop_propagation();
                        }
                    });
                }
            });
            let released = editor.clone();
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                    let _ = released.update(cx, |this, cx| {
                        if let Some(drag)=this.dialog.drag.take() {
                            this.finish_dialog_drag(drag);
                            window.release_pointer(); cx.notify(); cx.stop_propagation();
                        }
                    });
                }
            });
            let moving = editor.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    let _ = moving.update(cx, |this, cx| {
                        if this.move_dialog(event, window, cx) { cx.stop_propagation(); }
                    });
                }
            });
        },
    ).absolute().left_0().top_0().bottom_0().right(px(44.))
}

/// The dim colour behind a dialog whose `backdrop` attribute is ON.
pub(crate) const BACKDROP_COLOR: u32 = 0x00000066;

/// A blocking overlay must always occlude lower hitboxes and consume all pointer phases.
/// `backdrop` is the dialog attribute (default OFF): ON dims the window behind (`BACKDROP_COLOR`), OFF stays transparent.
pub(crate) fn confirmation_surface(id: &'static str, backdrop: bool) -> Stateful<Div> {
    div().id(id).absolute().inset_0().occlude().flex().items_center().justify_center()
        .when(backdrop, |d| d.bg(gpui_kit::rgba(BACKDROP_COLOR)))
        .on_mouse_down(MouseButton::Left,|_,_,cx|cx.stop_propagation())
        .on_mouse_down(MouseButton::Right,|_,_,cx|cx.stop_propagation())
        .on_mouse_up(MouseButton::Left,|_,_,cx|cx.stop_propagation())
        .on_scroll_wheel(|_,_,cx|cx.stop_propagation())
}

impl BaseEditor {
    /// Opens a dialog from the dialog that is open (K0134, docs/rule/uiDesignRule.md 3): the dialog that is open now is kept as the parent, which stays drawn behind the child and
    /// takes nothing while the child is open (`DialogState::parent`, `inert`); `open` makes the child (it sets the state of the new dialog as it does for a dialog opened from a
    /// document). With no dialog open, or one that is not active, the new dialog has no parent. The child goes away with `close_child_dialog`, which gives the parent back.
    /// A screen does not write `dialog.parent = ..` by itself (`dialog_parent_is_written_only_here` in the tests).
    pub fn open_child_dialog(&mut self, open: impl FnOnce(&mut Self)) {
        let keep = self.dialog.active;
        let parent = keep.then(|| std::mem::take(&mut self.dialog));
        open(self);
        self.dialog.parent = parent.map(Box::new);
    }

    /// The child dialog is done (OK, Cancel, the close box, Escape): the parent, if it has one, is the open dialog again as it was, and `true` is returned; with none, the dialog is
    /// left to the caller to close (`false`).
    pub fn close_child_dialog(&mut self) -> bool {
        let Some(parent) = self.dialog.parent.take() else { return false };
        self.dialog = *parent;
        self.dialog.overlay = None;
        self.dialog.drag = None;
        self.dialog.inert = false;
        // The focus went with the child: the parent takes it again when it is drawn.
        self.dialog.focus_initialized = false;
        true
    }

    /// No parent behind the open dialog (a dialog that was opened by itself).
    pub fn clear_dialog_parent(&mut self) {
        self.dialog.parent = None;
    }

    /// Which children of the settings dialog are open: (the AI connection's editor, the toolbar's customization) (for the tests).
    pub fn settings_children_open(&self) -> (bool, bool) {
        self.settings.as_ref().map_or((false, false), |s| (s.ai_edit.is_some(), s.customize.is_some()))
    }

    /// The category the settings dialog shows (for the tests); `None` when it is not open.
    pub fn settings_category(&self) -> Option<usize> {
        self.settings.as_ref().map(|s| s.category)
    }

    /// Whether the open dialog is a child (it has a parent behind it).
    pub fn dialog_is_child(&self) -> bool {
        self.dialog.parent.is_some() || self.dialog.extra_child
    }
}

/// The one way a dialog's or panel's text field does something with Enter (apply, load, add): `handler` runs on `PressEnter`, and the Enter is marked as used, so the dialog's own Enter (the default
/// button, as `form::shortcut` says) is not done for it as well. A panel does not subscribe to `InputEvent::PressEnter` itself (`scripts/lint-enter-field.py`).
pub fn on_field_enter(
    field: &Entity<gpui_kit::component::input::InputState>,
    window: &mut Window,
    cx: &mut Context<BaseEditor>,
    handler: impl Fn(&mut BaseEditor, &Entity<gpui_kit::component::input::InputState>, &mut Window, &mut Context<BaseEditor>) + 'static,
) -> Subscription {
    field_enter_subscription(field, window, cx, false, handler)
}

/// `on_field_enter` for a field that takes the plain Enter only: Ctrl/Cmd+Enter is the dialog's own (it presses the default button), so it is not marked and the handler does not run for it
/// (the paragraph panel: the field and the button both applying made the second say "nothing changed").
pub fn on_field_plain_enter(
    field: &Entity<gpui_kit::component::input::InputState>,
    window: &mut Window,
    cx: &mut Context<BaseEditor>,
    handler: impl Fn(&mut BaseEditor, &Entity<gpui_kit::component::input::InputState>, &mut Window, &mut Context<BaseEditor>) + 'static,
) -> Subscription {
    field_enter_subscription(field, window, cx, true, handler)
}

fn field_enter_subscription(
    field: &Entity<gpui_kit::component::input::InputState>,
    window: &mut Window,
    cx: &mut Context<BaseEditor>,
    plain_only: bool,
    handler: impl Fn(&mut BaseEditor, &Entity<gpui_kit::component::input::InputState>, &mut Window, &mut Context<BaseEditor>) + 'static,
) -> Subscription {
    cx.subscribe_in(field, window, move |this, field, event: &gpui_kit::component::input::InputEvent, window, cx| {
        if let gpui_kit::component::input::InputEvent::PressEnter { secondary, .. } = event
            && !(plain_only && *secondary)
        {
            this.field_took_enter(window, cx);
            handler(this, field, window, cx);
        }
    })
}
