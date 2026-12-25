// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! AIアシスタント (#229, #231), the right sidebar's panel: opened from ウィンドウ ▸ サイドバー ▸ AIアシスタント, from the button at the left end of
//! the title row's buttons, and by ⌃⌘A (Mac) / Alt+Shift+A (Windows, Linux). Stage 2: the panel itself. With no AI接続情報 its middle says what is
//! needed, with a button that opens 設定 > AI; with one, the connection dropdown (the one chosen is the app's, `app.ai.selected-connection`),
//! the conversation's place, the line that says where a message goes, and the input. Sending and answering are the next stage (the send
//! button is grey until then).

use std::rc::Rc;

use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::connection::{self, Connection};
use crate::chrome::{Dropdown, DropdownItem, SidebarPanel, TEXT_SECONDARY, action_button, icon, primary_button, text_area_field};
use crate::editor::BaseEditor;
use crate::i18n::{format, text};
use crate::palette::rgb;

/// The purple of the AIアシスタント's mark (the title row's button, the panel's title).
pub(crate) const AI_COLOR: u32 = 0x7c4dff;

/// The title row's button face: the sparkle in the purple gradient (`icons/ibis/ai-sparkle.svg`, drawn for ibisOffice; a colour picture, as the
/// icon part is one colour), on a pale ground while the panel is open.
pub(crate) fn title_face(open: bool) -> AnyElement {
    static SPARKLE: std::sync::OnceLock<std::sync::Arc<Image>> = std::sync::OnceLock::new();
    let image = SPARKLE.get_or_init(|| std::sync::Arc::new(Image::from_bytes(ImageFormat::Svg, include_bytes!("../../icons/ibis/ai-sparkle.svg").to_vec()))).clone();
    div().size(px(28.)).flex().items_center().justify_center().rounded_full().when(open, |d| d.bg(rgb(0xece6fd))).child(img(image).size(px(20.))).into_any_element() // body-picture-ok: an icon of the assistant panel, not a picture of a document
}

/// What an open panel keeps.
pub struct AiPanelState {
    input: Entity<TextareaState>,
    /// A model name typed in place of the dropdown's choices (the one that is not in the list), and whether that field is shown.
    model_input: Entity<InputState>,
    custom_model: bool,
}

/// The shortcut as the menus write it, for the system it is shown on: Mac ⌃⌘A; Windows and Linux Alt+Shift+A (⌃⌥A is AltGr on some
/// layouts, Ctrl+Shift+A is 「すべて大文字」: `tasks/doc/design/ai-assistant-ui.md` 3 節).
pub(crate) fn shortcut() -> &'static str {
    if cfg!(target_os = "macos") { "⌃⌘A" } else { "⌥⇧A" }
}

impl AiPanelState {
    pub fn input(&self) -> Entity<TextareaState> {
        self.input.clone()
    }

    /// The field of the model typed in the "other" row (scenarios).
    pub(crate) fn model_field(&self) -> Entity<InputState> {
        self.model_input.clone()
    }
}

impl BaseEditor {
    /// Whether the AI assistant is currently the front panel of the right pane (checked state & tests).
    pub fn ai_panel_is_open(&self) -> bool {
        self.ai_panel.is_some() && self.sidebar_open && self.right_pane_stack.last() == Some(&crate::chrome::AI_PANE_KEY)
    }

    /// Open the panel, bring it back to the front if another panel is covering it, or close it when it is currently in front (the title row's button, the menu row and the key).
    pub fn toggle_ai_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Not by any way in where the edition has no assistant (K0301); in the browser without a host the panel still says so.
        if !crate::mobile_os::has_online_features() {
            return;
        }
        if self.ai_panel_is_open() {
            self.close_right_pane(window, cx);
            return;
        }
        // The settings dialog (it stays open behind the connection's own dialog after it is saved) is the dialog the panel would be drawn under (`settings_panel` comes first): it goes, as the title row's other buttons
        // do for the dialog they open over (K0137: the button showed the settings window again and not the panel).
        while self.dialog.active && self.settings.is_some() {
            let was = self.dialog.parent.is_some();
            self.close_dialog(window, cx);
            if !was {
                break;
            }
        }
        if self.ai_panel.is_none() {
            let input = cx.new(|cx| TextareaState::new(window, cx).auto_grow_keeping(1, 5).placeholder(text("shell.ai.panel.placeholder")));
            let model_input = cx.new(|cx| InputState::new(window, cx).placeholder(text("shell.ai.panel.model-placeholder")));
            cx.subscribe_in(&model_input, window, |this, field, event: &InputEvent, _window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    let typed = field.read(cx).value().trim().to_string();
                    if let Some(selected) = connection::selected()
                        && !typed.is_empty()
                    {
                        connection::set_last_model(&selected.id, &typed);
                    }
                    if let Some(panel) = this.ai_panel.as_mut() {
                        panel.custom_model = false;
                    }
                    cx.notify();
                }
            })
            .detach();
            self.ai_panel = Some(AiPanelState { input, model_input, custom_model: false });
        }
        self.promote_right_pane(crate::chrome::AI_PANE_KEY);
        cx.notify();
        window.refresh();
    }

    /// The panel while it is open, in the right pane.
    pub(crate) fn ai_assistant_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        self.ai_panel.as_ref()?;
        // The models of the connection in use are read when they are not known (K0138).
        if !super::host_ai::available()
            && let Some(selected) = connection::selected()
        {
            self.ai_models_ensure(&selected, cx);
        }
        let state = self.ai_panel.as_ref()?;
        let connections = connection::list();
        // What is above the conversation (the connection's dropdown, or the host's name) is the panel's header strip, the part every panel has under its title (K0139): no gap of its own.
        let (header, body): (Option<AnyElement>, AnyElement) = if super::host_ai::available() {
            // K0110: the host stands in for the AI: its name, no connection to choose.
            let label: SharedString = super::host_ai::label().map(SharedString::from).unwrap_or_else(|| text("shell.ai.panel.host-label"));
            let heading = h_flex().gap_1().items_center().child(icon("auto_awesome", 16., rgb(AI_COLOR).into())).child(div().text_sm().font_weight(FontWeight::MEDIUM).child(label)).into_any_element();
            (Some(heading), self.ai_chat_column(state.input.clone(), None, cx))
        } else {
            match connection::selected() {
                None => (None, self.ai_empty_body()),
                Some(selected) => {
                    let (picker, body) = self.ai_chat_body(&connections, &selected, state.input.clone(), cx);
                    (picker, body)
                }
            }
        };
        let title: SharedString = text("sidebar.ai-assistant");
        // K0207 / K0249: the new session's button (`+` icon) is in the title row, at the right end, left of ✕ (the common part's `title_actions`).
        let new_session = action_button("ai-panel-new-session")
            .ghost()
            .icon(crate::icons::Material("add"))
            .tooltip(text("shell.ai.panel.new-session"))
            .on_click(cx.listener(|e, _, _, cx| e.ai_new_session(cx)))
            .into_any_element();
        let panel = SidebarPanel { title, body }.fill().title_actions(vec![new_session]);
        Some(match header {
            Some(header) => panel.header(header),
            None => panel,
        })
    }

    /// No connection: what is needed and the button to the settings.
    fn ai_empty_body(&self) -> AnyElement {
        v_flex()
            .w_full()
            .gap_2()
            .items_center()
            .text_center()
            .p_3()
            .pt_6()
            // iconbtn-ok: decorative empty-state hero icon (non-clickable)
            .child(icon("auto_awesome", 32., rgb(AI_COLOR).into()))
            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(text("shell.ai.panel.empty-title")))
            .child(div().text_sm().text_color(rgb(TEXT_SECONDARY)).child(text("shell.ai.panel.empty-note")))
            .child(primary_button("ai-panel-connect").label(text("shell.ai.panel.connect")).on_click(|_, _, cx| crate::settings_dialog::open_at(crate::settings_dialog::CATEGORY_AI, cx)))
            .into_any_element()
    }

    /// A connection is chosen: the dropdown with the gear and the model's row (both only until the session's first ask is answered, K0207), the conversation, where a message goes, the input.
    fn ai_chat_body(&self, connections: &[Connection], selected: &Connection, input: Entity<TextareaState>, cx: &mut Context<Self>) -> (Option<AnyElement>, AnyElement) {
        let editor = cx.weak_entity();
        let mut items: Vec<DropdownItem> = connections
            .iter()
            .map(|c| {
                let id = c.id.clone();
                // The name only (K0138 L1); the address is added, faintly, only to tell two connections of the same name apart.
                let label = if connections.iter().filter(|other| other.name == c.name).count() > 1 { format!("{}  {}", c.name, c.host()) } else { c.name.clone() };
                // A connection that reads a variable that is not set says so (the choice stays: the variable may be set before it is used).
                let label = if c.env.is_some_and(|var| !connection::env_is_set(var)) { format("shell.ai.panel.no-variable", &[("label", &label)]) } else { label };
                DropdownItem::new(label).checked(c.id == selected.id).on_select(Rc::new(move |_, _, cx| {
                    connection::select(&id);
                    cx.notify();
                }))
            })
            .collect();
        items.push(DropdownItem::new(text("shell.ai.panel.connection-settings")).icon("settings").on_select(Rc::new(|_, _, cx| crate::settings_dialog::open_at(crate::settings_dialog::CATEGORY_AI, cx))));
        let current: SharedString = selected.name.clone().into();
        // The dropdowns at the top show until the AI starts responding without a connection/service error; a connection/service error or a new session shows them again (K0207 / K0249). The model's typed name (「その他」) stays while it is being typed.
        let show_top = !self.ai_chat.answered();
        let custom = self.ai_panel.as_ref().is_some_and(|p| p.custom_model);
        let header = show_top.then(|| {
            crate::chrome::control_action_row(
                "",
                Dropdown::new("ai-panel-connection", current, items, &editor).fill_width(),
                [action_button("ai-panel-gear").icon(crate::icons::Material("settings")).tooltip(text("shell.ai.panel.connection-settings")).on_click(|_, _, cx| crate::settings_dialog::open_at(crate::settings_dialog::CATEGORY_AI, cx))],
            )
            .into_any_element()
        });
        // The header is a strip of one row (`PANEL_HEADER_HEIGHT`): the connection's dropdown. The model's dropdown (K0138: the service's own list, or a name typed) is the first row of the body, under it: put in the strip it was cut off and could not be seen.
        let body = v_flex()
            .size_full()
            .gap_2()
            .when(show_top || custom, |d| d.child(self.ai_model_row(selected, &editor, cx)))
            .child(div().flex_1().min_h_0().w_full().child(self.ai_chat_column(input, Some(selected), cx)))
            .into_any_element();
        (header, body)
    }

    /// The items of the model's list: the service's own models (the built-in candidates until they are read, or when they cannot be), and the line to type another name (K0138). The dropdown at the top and the model's icon under the input show the same.
    fn ai_model_items(&self, selected: &Connection) -> Vec<DropdownItem> {
        let default = connection::default_model_of(selected);
        let in_use = super::models::model_in_use(selected, &default);
        let id = selected.id.clone();
        let mut items: Vec<DropdownItem> = super::models::choices(selected)
            .into_iter()
            .map(|name| {
                let (id, value) = (id.clone(), name.clone());
                DropdownItem::new(name.clone()).checked(name == in_use).on_select(Rc::new(move |_, _, cx| {
                    connection::set_last_model(&id, &value);
                    cx.notify();
                }))
            })
            .collect();
        items.push(DropdownItem::new(text("shell.ai.panel.model-other")).icon("edit").on_select(Rc::new(|e: &mut BaseEditor, window, cx| {
            if let Some(panel) = e.ai_panel.as_mut() {
                panel.custom_model = true;
                let field = panel.model_input.clone();
                field.update(cx, |state, cx| state.focus(window, cx));
            }
            cx.notify();
        })));
        items
    }

    /// The model of the connection: a dropdown of the model list, with a way to type another name (K0138).
    fn ai_model_row(&self, selected: &Connection, editor: &WeakEntity<BaseEditor>, _cx: &mut Context<Self>) -> AnyElement {
        let known = super::models::known(&selected.id);
        let default = connection::default_model_of(selected);
        let in_use = super::models::model_in_use(selected, &default);
        let (custom, model_input) = self.ai_panel.as_ref().map(|p| (p.custom_model, p.model_input.clone())).unzip();
        let mut column = v_flex().w_full().gap_1();
        if custom == Some(true) && let Some(model_input) = model_input {
            column = column.child(crate::chrome::transient_text_field(&model_input).full_width());
        } else {
            let items = self.ai_model_items(selected);
            let label: SharedString = if known == Some(super::models::Models::Loading) { text("shell.ai.panel.model-loading") } else { in_use.clone().into() };
            column = column.child(crate::chrome::dropdown_row("", Dropdown::new("ai-panel-model", label, items, editor).fill_width()));
        }
        let note = match &known {
            Some(super::models::Models::Failed(_)) => Some(text("shell.ai.panel.model-list-failed").to_string()),
            _ => None,
        };
        if let Some(note) = note {
            column = column.child(div().text_xs().text_color(rgb(TEXT_SECONDARY)).child(note));
        }
        column.into_any_element()
    }

    /// The conversation column: the conversation, the input and the button (what is above it, the connection's dropdown or the host's name, is the panel's header).
    fn ai_chat_column(&self, input: Entity<TextareaState>, models_of: Option<&Connection>, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.ai_chat.is_busy();
        // Shift+Enter sends (Enter is a new line); Esc stops an answer that is coming. The field takes Enter as an action (`input::Enter`, with
        // `shift` set for Shift+Enter): it is taken here before the field's own, which would make a new line.
        let enter = cx.listener(|e, action: &gpui_kit::component::input::Enter, window, cx| {
            // An input method that is composing owns Enter and Shift+Enter (they settle the composition): nothing is sent then.
            let composing = e.ai_panel.as_ref().map(|p| p.input()).is_some_and(|input| input.update(cx, |state, cx| EntityInputHandler::marked_text_range(state, window, cx).is_some_and(|r| !r.is_empty())));
            if connection::enter_sends(action.shift) && !action.secondary && !composing {
                cx.stop_propagation();
                e.ai_send(window, cx);
            } else {
                cx.propagate();
            }
        });
        let escape = cx.listener(|e, _: &gpui_kit::component::input::Escape, _window, cx| {
            if e.ai_chat.is_busy() {
                cx.stop_propagation();
                e.ai_stop(cx);
            } else {
                cx.propagate();
            }
        });
        let button = if busy {
            crate::chrome::keep_field_focus(action_button("ai-panel-stop").label(text("shell.ai.panel.stop")).on_click(cx.listener(|e, _, _, cx| e.ai_stop(cx)))).into_any_element()
        } else {
            crate::chrome::keep_field_focus(primary_button("ai-panel-send").label(text("shell.ai.panel.send")).on_click(cx.listener(|e, _, window, cx| e.ai_send(window, cx)))).into_any_element()
        };
        let mut chips = h_flex().gap_1().flex_wrap();
        for (i, (name, _)) in self.ai_chat.attachments.iter().enumerate() {
            chips = chips.child(
                super::select::marked(div().id(format!("ai-attachment-{i}")), format!("ai-attachment-{i}"))
                    .px_2()
                    .py_1()
                    .rounded(px(8.))
                    .bg(rgb(0xece6fd))
                    .text_xs()
                    .cursor_pointer()
                    .child(format!("{name}  ×"))
                    .on_click(cx.listener(move |e, _, _, cx| e.ai_detach(i, cx))),
            );
        }
        #[cfg(not(target_family = "wasm"))]
        let attach = action_button("ai-panel-attach").ghost().icon(crate::icons::Material("add")).tooltip(text("shell.ai.panel.attach")).on_click(cx.listener(|e, _, window, cx| e.ai_pick_attachments(window, cx))).into_any_element();
        #[cfg(target_family = "wasm")]
        let attach = div().into_any_element();
        // K0207: under the input, the model's icon (the model list) and the gear (the settings' AI page) follow ＋; through the host the host decides the model and the connection, so there are neither.
        let (models, gear): (Option<AnyElement>, Option<AnyElement>) = match models_of {
            Some(selected) => {
                let entries: Vec<crate::chrome::MenuEntry> = self.ai_model_items(selected).into_iter().map(|i| i.menu().into()).collect();
                let button = action_button("ai-panel-models").ghost().icon(crate::icons::Material("neurology")).tooltip(text("shell.ai.panel.models"));
                // ui-row-ok: an icon button that opens the model list under the input (no label row: the bottom row of the input)
                let models = Dropdown::with_button("ai-panel-models", button, entries, true, 0, &cx.weak_entity()).into_any_element();
                let gear = action_button("ai-panel-ai-settings")
                    .ghost()
                    .icon(crate::icons::Material("settings"))
                    .tooltip(text("shell.ai.panel.connection-settings"))
                    .on_click(|_, _, cx| crate::settings_dialog::open_at(crate::settings_dialog::CATEGORY_AI, cx))
                    .into_any_element();
                (Some(models), Some(gear))
            }
            None => (None, None),
        };
        // A file dropped on the input is attached (K0194).
        let field = super::select::marked(div().id("ai-panel-input").w_full().capture_action(enter).capture_action(escape).child(text_area_field(&input)), "ai-panel-input".to_string());
        #[cfg(not(target_family = "wasm"))]
        let field = field.on_drop(cx.listener(|e, paths: &ExternalPaths, _, cx| e.ai_attach_paths(paths.paths(), cx)));
        v_flex()
            .size_full()
            .gap_2()
            .child(div().flex_1().min_h_0().w_full().child(self.ai_conversation(cx)))
            .child(chips)
            .child(field)
            .child(h_flex().gap_2().items_center().justify_between().child(h_flex().gap_1().items_center().child(attach).children(models).children(gear)).child(div().flex_1().min_w_0().truncate().text_sm().text_color(rgb(TEXT_SECONDARY)).child(send_key_guide())).child(button))
            .into_any_element()
    }
}

/// The guide under the input (K0138): only Shift+Enter is told, whichever way the setting is: "⇧↩ to send" when Shift+Enter sends, "⇧↩ for a new line" when Enter sends (shown by `chrome::shown_shortcut`).
pub(crate) fn send_key_guide() -> String {
    let keys = send_key_label(connection::SendKey::ShiftEnter);
    match connection::send_key() {
        connection::SendKey::Enter => format("shell.ai.panel.newline-key", &[("keys", &keys)]),
        connection::SendKey::ShiftEnter => format("shell.ai.panel.send-key", &[("keys", &keys)]),
    }
}

/// How the key that sends is shown (the one rule, `chrome::shown_shortcut`: ↩ and ⇧↩ on a Mac, Enter and Shift+Enter elsewhere); used by the panel's guide and the settings' choice.
pub(crate) fn send_key_label(key: connection::SendKey) -> String {
    let (shortcut, plain) = match key {
        connection::SendKey::Enter => ("↩", "Enter"),
        connection::SendKey::ShiftEnter => ("⇧↩", "Shift+Enter"),
    };
    crate::chrome::shown_shortcut(shortcut).unwrap_or_else(|| plain.to_string())
}

#[cfg(test)]
mod tests {
    /// N4: the screen is called 「AIアシスタント」 (English 「AI Assistant」): no label says 「Assistant」 alone, and the Japanese never says it in English.
    #[test]
    fn ai229_no_bare_assistant_label() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../ibis-office-base/i18n");
        for language in ["ja", "en"] {
            let table = std::fs::read_to_string(format!("{dir}/{language}/shell.tsv")).expect("the table");
            let mut seen = 0;
            for line in table.lines() {
                let Some((key, value)) = line.split_once('\t') else { continue };
                if !(key.starts_with("shell.ai.") || key == "sidebar.ai-assistant" || key == "settings.ai") {
                    continue;
                }
                seen += 1;
                if language == "ja" {
                    assert!(!value.contains("Assistant"), "{key}: {value}");
                } else {
                    let bare = value.replace("AI Assistant", "");
                    assert!(!bare.contains("Assistant"), "{key}: {value}");
                }
            }
            assert!(seen > 50, "the AI words were found ({seen})");
        }
    }
}
