// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 設定 > AI (#229): the page with the table of AI接続情報, how the AI's changes are applied, and the send log; and the dialog
//! "AI接続情報編集" that adds or edits one connection (service, name, address, key, model, テスト接続).
//!
//! The dialog is drawn in place of the settings (as ツールバーのカスタマイズ is) and comes back to them when it closes. The page is
//! built of the shared parts (`DataTable`, `radio_button`, `checkbox_button`, `dropdown_row`, `text_field_row`, `ActionBar`, the message
//! boxes), see `tasks/doc/design/ai-assistant-ui.md`.

use std::rc::Rc;

use gpui_kit::component::input::InputState;
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::*;

use super::connection::{self, ApplyMode, Connection, EnvVar, KeyPlace, Service, Status, UrlError};
use super::send_log;
use crate::chrome::data_table::DataTable;
use crate::chrome::virtual_table::{TableColumn, TableRow, TableState};
use crate::chrome::{
    ActionButtonKind, ActionDefinition, Dropdown, DropdownItem, SidebarPanel, TEXT_SECONDARY, action_bar, action_button, destructive_button, dropdown_row, icon, panel_note,
    primary_button, section_heading, text_field_row, transient_text_field,
};
use crate::editor::BaseEditor;
use crate::i18n::{format, text};
use crate::palette::rgb;

/// The key of the dialog's panel (the common dialog's `modal_named`).
pub(crate) const DIALOG_KEY: &str = "ai_connection_dialog";

/// What the service dropdown offers: the four services, and "read the key from an environment variable".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Service(Service),
    Env,
}

impl Source {
    const ALL: [Source; 6] = [Source::Service(Service::OpenAi), Source::Service(Service::Claude), Source::Service(Service::Gemini), Source::Service(Service::Compat), Source::Service(Service::Bedrock), Source::Env];

    fn label_id(self) -> &'static str {
        match self {
            Self::Service(Service::OpenAi) => "shell.ai.service.openai",
            Self::Service(Service::Claude) => "shell.ai.service.claude",
            Self::Service(Service::Gemini) => "shell.ai.service.gemini",
            Self::Service(Service::Compat) => "shell.ai.service.compat",
            Self::Service(Service::Bedrock) => "shell.ai.service.bedrock",
            Self::Env => "shell.ai.service.env",
        }
    }
}

/// What the test connection of the dialog is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TestState {
    Idle,
    Running,
    /// Told beside the button: the model that answered and how long it took.
    Done(SharedString),
    Failed,
}

/// Why a test was started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TestFor {
    /// The テスト接続 button: a failure is told in a message box with OK.
    Button,
    /// 保存: the connection is saved when the test passes; a failure asks whether to save anyway.
    Save,
}

/// What the dialog keeps while it is open.
pub struct AiEdit {
    /// The connection being edited, or the id a new one will have.
    id: String,
    is_new: bool,
    source: Source,
    env: EnvVar,
    name: Entity<InputState>,
    url: Entity<InputState>,
    key: Entity<InputState>,
    model: Entity<InputState>,
    /// Bedrock's region.
    region: Entity<InputState>,
    /// How an OpenAI-compatible connection talks, and the reasoning effort asked for.
    api_format: connection::ApiFormat,
    reasoning: String,
    /// The name the dialog put in the name field by itself (a name the user typed over is not replaced when the service changes).
    auto_name: String,
    /// The choices of the model: the service's own list once a test connection read it.
    models: Vec<String>,
    test: TestState,
    /// Counts the tests, so the answer of one that was left behind (the dialog closed, another started) is not used.
    generation: u64,
    /// The status the saved connection had (kept while it is edited).
    status: Status,
    /// The key field shows what is typed (the eye) instead of dots.
    reveal: bool,
    /// The field holds [`KEY_PLACEHOLDER`], standing for a key that is saved (the key itself is not opened to be shown; K0146): until the person edits the field, the key is left as it is.
    key_placeholder: bool,
    /// A key is saved for this connection (so emptying the field takes it away).
    key_saved: bool,
    /// The saved key as the eye showed it (opened when the eye was pressed, and only then; gone when the eye is pressed again, and with the dialog): the field holding it is no new key.
    key_real: Option<String>,
}

/// Whether the key field has an eye: there is something to see (a saved key, or what is typed).
fn eye_shown(edit: &AiEdit, cx: &App) -> bool {
    edit.key_saved || !edit.key.read(cx).value().is_empty()
}

/// What a saved key is shown as in the key field of the editor: a fixed number of dots, not the key (nor its length).
pub const KEY_PLACEHOLDER: &str = "\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}";

/// The key field of the connection editor: made here and nowhere else (the editor opens it with `key_field_start`, the eye makes it again with the other mode). `masked`: dots instead of the text. A key
/// the eye shows is a secret still: a field that has been masked is not given to an input method (`InputHandler::hides_text`, K0401).
fn key_field(value: String, masked: bool, window: &mut Window, cx: &mut App) -> Entity<InputState> {
    let field = crate::chrome::ShownText::name_input(value, window, cx);
    field.update(cx, |state, cx| {
        state.set_masked(true, window, cx);
        state.set_masked(masked, window, cx);
    });
    field
}

/// What the key field of the editor starts as, whatever opened the editor (the row, its edit button, Enter, the add button): found out once, here. `key_of` is the connection's
/// id when it has a key of its own (not one read from a variable). A key that is saved (sealed, or kept for this run) is the dots; one that is lost, not set, or of a new connection is empty.
/// Returns whether the field holds the dots, and its text.
fn key_field_start(key_of: Option<&str>) -> (bool, String) {
    let saved = key_of.is_some_and(|id| matches!(connection::key_place_again(id), KeyPlace::Saved | KeyPlace::Session));
    (saved, if saved { KEY_PLACEHOLDER.to_string() } else { String::new() })
}

/// What saving does to the key.
#[derive(Clone, Debug, PartialEq, Eq)]
enum KeyIntent {
    /// The field was not touched (or only some of the dots were taken away): the saved key stays.
    Unchanged,
    /// The field was emptied: the key is taken away.
    Clear,
    /// A new value was typed or pasted.
    Set(String),
}

/// What the key field says (pure, for the tests): `saved` is whether a key is saved, `placeholder` whether the field holds the dots that stand for it, `real` the saved key when the eye showed it. A placeholder that is edited goes: what is typed is the new key; the dots alone, whole or in part, are no new key; the key the eye showed, left as it is, is no new key; a saved key's field emptied takes it away.
fn key_intent(value: &str, saved: bool, placeholder: bool, real: Option<&str>) -> KeyIntent {
    if !saved {
        return if value.is_empty() { KeyIntent::Unchanged } else { KeyIntent::Set(value.to_string()) };
    }
    if real == Some(value) {
        return KeyIntent::Unchanged;
    }
    if value.is_empty() {
        return KeyIntent::Clear;
    }
    if !placeholder {
        return KeyIntent::Set(value.to_string());
    }
    let typed: String = value.chars().filter(|c| *c != '\u{2022}').collect();
    if typed.is_empty() { KeyIntent::Unchanged } else { KeyIntent::Set(typed) }
}

fn format_label(format: connection::ApiFormat) -> &'static str {
    match format {
        connection::ApiFormat::Auto => "shell.ai.format.auto",
        connection::ApiFormat::Chat => "shell.ai.format.chat",
        connection::ApiFormat::Responses => "shell.ai.format.responses",
    }
}

fn url_error_id(error: &UrlError) -> &'static str {
    match error {
        UrlError::Empty => "shell.ai.url-error.empty",
        UrlError::Scheme => "shell.ai.url-error.scheme",
        UrlError::NoHost => "shell.ai.url-error.no-host",
        UrlError::Credentials => "shell.ai.url-error.credentials",
        UrlError::PlainHttp => "shell.ai.url-error.plain-http",
        UrlError::Malformed => "shell.ai.url-error.malformed",
    }
}

/// The words of a failed test for the message box: the summary, a line break, "詳細：…".
fn failure_message(error: &super::client::TestError) -> SharedString {
    error.message().into()
}

/// A connection as the table shows its status: a variable that is not set overrides what the last test said.
fn status_of(connection: &Connection) -> (&'static str, &'static str, u32) {
    if connection.env.is_some_and(|var| !connection::env_is_set(var)) {
        return ("warning", "shell.ai.status.no-variable", 0xb26a00);
    }
    match connection.status {
        Status::Connected => ("check_circle", "shell.ai.status.connected", 0x1a7f37),
        Status::Failed => ("error", "shell.ai.status.failed", 0xc5221f),
        Status::Untested => ("help", "shell.ai.status.untested", TEXT_SECONDARY),
    }
}

fn service_label(connection: &Connection) -> SharedString {
    text(Source::Service(connection.service).label_id())
}

/// The key that sends what is typed in the panel: a segment control (the shared row) of Enter and Shift+Enter, kept in the settings at once (the open panel reads it at each key).
/// K0206: the most characters of one send (the common number row). With a host that decides it (`maxChars`), the field shows the host's number and cannot be changed.
fn send_limit_row(cx: &Context<BaseEditor>) -> impl IntoElement {
    use super::chat::{SEND_LIMIT_MAX, SEND_LIMIT_MIN};
    let host = super::host_ai::max_chars();
    crate::chrome::control_row(
        text("shell.ai.send-limit.label"),
        crate::chrome::binding::settings_number(
            "settings-ai-send-limit",
            crate::chrome::SpinnerSpec::new(1000., 7).range(SEND_LIMIT_MIN as f32, SEND_LIMIT_MAX as f32).decimals(0),
            crate::chrome::binding::Binding::saved_by(
                |_| super::host_ai::max_chars().unwrap_or_else(super::chat::send_limit),
                |n: usize, _| {
                    if super::host_ai::max_chars().is_none() {
                        crate::settings::set(super::chat::SEND_LIMIT_KEY, &n.clamp(SEND_LIMIT_MIN, SEND_LIMIT_MAX).to_string());
                    }
                },
            ),
            cx,
        )
        .every_edit()
        .disabled(host.is_some()),
    )
}

/// K0248: the most rounds of tool calls allowed in one AI turn (the common number row).
fn tool_limit_row(cx: &Context<BaseEditor>) -> impl IntoElement {
    use super::chat::{TOOL_LIMIT_MAX, TOOL_LIMIT_MIN};
    crate::chrome::control_row(
        text("shell.ai.tool-limit.label"),
        crate::chrome::binding::settings_number(
            "settings-ai-tool-limit",
            crate::chrome::SpinnerSpec::new(1., 4).range(TOOL_LIMIT_MIN as f32, TOOL_LIMIT_MAX as f32).decimals(0),
            crate::chrome::binding::Binding::saved_by(
                |_| super::chat::tool_limit(),
                |n: usize, _| {
                    crate::settings::set(super::chat::TOOL_LIMIT_KEY, &n.clamp(TOOL_LIMIT_MIN, TOOL_LIMIT_MAX).to_string());
                },
            ),
            cx,
        )
        .every_edit(),
    )
}

fn send_key_row(cx: &Context<BaseEditor>) -> impl IntoElement {
    use crate::chrome::segment_control::SegmentItem;
    let now = connection::send_key();
    let items = [(connection::SendKey::Enter, "settings-ai-send-enter"), (connection::SendKey::ShiftEnter, "settings-ai-send-shift-enter")].map(|(key, id)| {
        SegmentItem::label(id, super::panel::send_key_label(key), key == now).on_click(cx.listener(move |_, _, _, cx| {
            connection::set_send_key(key);
            cx.notify();
        }))
    });
    crate::chrome::segment_control_row(text("shell.ai.send.heading"), items)
}

impl BaseEditor {
    /// The page 設定 > AI.
    pub(crate) fn settings_ai(&self, cx: &mut Context<Self>) -> Div {
        // The browser has no connections to edit: with a host that stands in for the AI (K0110) the administrator decides; without one there is none.
        if cfg!(target_family = "wasm") || !super::available() {
            return v_flex().gap_2().child(panel_note(text(if super::host_ai::available() { "shell.ai.host-managed" } else { "shell.ai.web-unavailable" })));
        }
        let connections = connection::list();
        // The table of the connections, as high as its rows (no scroll bar of its own: the page scrolls).
        let add = cx.listener(|e, _, window, cx| e.ai_edit_open(None, window, cx));
        let mut edits: Vec<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>> = Vec::new();
        let mut deletes: Vec<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>> = Vec::new();
        for connection in &connections {
            let (edit_id, delete_id) = (connection.id.clone(), connection.id.clone());
            edits.push(Rc::new(cx.listener(move |e, _, window, cx| e.ai_edit_open(Some(edit_id.clone()), window, cx))));
            deletes.push(Rc::new(cx.listener(move |e, _, _, cx| e.ai_ask_delete(delete_id.clone(), cx))));
        }
        let narrow = self.settings_is_narrow();
        let (focus, selected_row) = self.settings.as_ref().map(|s| (s.ai_focus.clone(), s.ai_row)).unzip();
        let select_row = |i: usize| cx.listener(move |e, _, window, cx| e.ai_select_row(i, window, cx));
        let selects: Vec<Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>> = (0..connections.len()).map(|i| Rc::new(select_row(i)) as Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>).collect();
        // A wide table has a column for each of the three (a connection is a service and an address and a key: the destination and the model are not the table's, K0138); a narrow one (the dialog under 720 px) has
        // the name and the status, and the service under the name in a second line.
        let head = |id: &str| div().text_sm().child(text(id)).into_any_element();
        let (columns, header) = if narrow {
            (vec![TableColumn::flex("name"), TableColumn::fixed("status", 104.)], vec![head("shell.ai.table.name"), head("shell.ai.table.status")])
        } else {
            (
                vec![TableColumn::flex("name"), TableColumn::fixed("service", 120.), TableColumn::fixed("status", 104.)],
                vec![head("shell.ai.table.name"), head("shell.ai.table.service"), head("shell.ai.table.status")],
            )
        };
        let count = connections.len();
        let tooltip_delete = text("shell.ai.table.delete");
        let rows = connections.clone();
        let build = move |range: std::ops::Range<usize>, _: &mut Window, _: &mut App| -> Vec<TableRow> {
            range
                .filter_map(|i| rows.get(i).map(|c| (i, c)))
                .map(|(i, c)| {
                    let (status_icon, status_id, color) = status_of(c);
                    let cell = |s: SharedString| div().min_w_0().truncate().text_sm().child(s).into_any_element();
                    let status = h_flex().gap_1().items_center().child(icon(status_icon, 16., rgb(color).into())).child(div().text_sm().child(text(status_id))).into_any_element();
                    let (edit, delete) = (edits[i].clone(), deletes[i].clone());
                    let click = edit.clone();
                    let select = selects[i].clone();
                    let cells = if narrow {
                        let second = service_label(c).to_string();
                        let name = v_flex().min_w_0().child(div().min_w_0().truncate().text_sm().child(c.name.clone())).child(div().min_w_0().truncate().text_xs().text_color(rgb(TEXT_SECONDARY)).child(second)).into_any_element();
                        vec![name, status]
                    } else {
                        vec![cell(c.name.clone().into()), cell(service_label(c)), status]
                    };
                    TableRow::new(cells)
                        .selected(selected_row.flatten() == Some(i))
                        .on_click(move |ev, w, cx| {
                            select(ev, w, cx);
                            click(ev, w, cx)
                        })
                        .action("ai-delete", "delete", tooltip_delete.clone(), move |ev, w, cx| delete(ev, w, cx))
                })
                .collect()
        };
        let empty = v_flex()
            .gap_2()
            .p_3()
            .items_start()
            .child(div().text_sm().text_color(rgb(TEXT_SECONDARY)).child(text("shell.ai.settings.empty")))
            .child(primary_button("settings-ai-add-empty").label(text("shell.ai.settings.add")).on_click(cx.listener(|e, _, window, cx| e.ai_edit_open(None, window, cx))))
            .into_any_element();
        let table = DataTable::virtualized("settings-ai-table", columns, header, TableState::default(), count, build, cx).row_actions(1).auto_height().empty(empty);
        let table = if narrow { table.row_height(52.) } else { table };
        // The table is one tab stop; the arrows move between the rows, Enter edits the row, Delete asks to delete it.
        let table = {
            let wrap = div().id("settings-ai-table-keys").w_full().on_key_down(cx.listener(|e, ev: &KeyDownEvent, window, cx| e.ai_table_key(ev.keystroke.key.as_str(), window, cx)));
            match &focus {
                Some(focus) => wrap.track_focus(focus),
                None => wrap,
            }
            .child(table)
        };

        // How the AI's changes are applied.
        let apply = crate::chrome::binding::settings_radios(
            vec![("settings-ai-apply-auto", ApplyMode::Auto, text("shell.ai.apply.auto")), ("settings-ai-apply-ask", ApplyMode::Ask, text("shell.ai.apply.ask"))],
            crate::chrome::binding::Binding::saved_by(|_| connection::apply_mode(), |mode, _| connection::set_apply_mode(mode)),
            cx,
        );

        // The send log: the switch, and the buttons that work on a log that is there.
        let has_log = send_log::summary().is_some();
        let log_buttons = h_flex()
            .gap_2()
            .flex_wrap()
            .child(action_button("settings-ai-log-open").label(text("shell.ai.log.open")).disabled(!has_log).on_click(cx.listener(|_, _, _, cx| {
                #[cfg(target_family = "wasm")]
                let _ = cx;
                #[cfg(not(target_family = "wasm"))]
                if let Some(path) = send_log::path() {
                    crate::external::open_with_system(&path, cx);
                }
            })))
            .child(action_button("settings-ai-log-folder").label(text(folder_button_id())).disabled(!has_log).on_click(cx.listener(|_, _, _, cx| {
                #[cfg(target_family = "wasm")]
                let _ = cx;
                #[cfg(not(target_family = "wasm"))]
                if let Some(path) = send_log::path() {
                    crate::external::reveal_path(&path, cx);
                }
            })))
            .child(destructive_button("settings-ai-log-delete", cx).label(text("shell.ai.log.delete")).disabled(!has_log).on_click(cx.listener(|e, _, _, cx| e.ai_ask_delete_log(cx))));

        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(section_heading(text("shell.ai.settings.connections")))
                    .child(primary_button("settings-ai-add").label(text("shell.ai.settings.add")).on_click(add)),
            )
            .child(table)
            .child(send_key_row(cx))
            .child(div().mt_2().child(crate::chrome::binding::settings_checkbox("settings-ai-web-search", text("shell.ai.web-search.label"), crate::chrome::binding::Binding::saved_by(|_| connection::web_search_enabled(), |on, _| connection::set_web_search_enabled(on)), cx)))
            .child(panel_note(text("shell.ai.web-search.note")))
            .child(send_limit_row(cx))
            .children(super::host_ai::max_chars().map(|_| panel_note(text("shell.ai.send-limit.host-note"))))
            .child(tool_limit_row(cx))
            .child(div().mt_2().child(section_heading(text("shell.ai.apply.heading"))))
            .child(apply)
            .child(div().mt_2().child(section_heading(text("shell.ai.log.heading"))))
            .child(crate::chrome::binding::settings_checkbox("settings-ai-send-log", text("shell.ai.log.record"), crate::chrome::binding::Binding::saved_by(|_| connection::send_log_enabled(), |on, _| connection::set_send_log_enabled(on)), cx))
            .child(log_buttons)
            .child(panel_note(text("shell.ai.log.note")))
    }

    /// A row of the table was picked (clicked or reached by the arrows).
    fn ai_select_row(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(settings) = self.settings.as_mut() {
            settings.ai_row = Some(row);
            window.focus(&settings.ai_focus, cx);
        }
        cx.notify();
    }

    /// The keys of the table: the arrows (Home, End), Enter (edit) and Delete or Backspace (delete).
    pub(crate) fn ai_table_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let all = connection::list();
        if all.is_empty() {
            return;
        }
        let Some(settings) = self.settings.as_mut() else { return };
        let last = all.len() - 1;
        let row = settings.ai_row.map(|r| r.min(last));
        let next = match key {
            "down" => Some(row.map_or(0, |r| (r + 1).min(last))),
            "up" => Some(row.map_or(last, |r| r.saturating_sub(1))),
            "home" => Some(0),
            "end" => Some(last),
            _ => None,
        };
        if let Some(next) = next {
            settings.ai_row = Some(next);
            cx.notify();
            return;
        }
        let Some(row) = row else { return };
        match key {
            "enter" => self.ai_edit_open(Some(all[row].id.clone()), window, cx),
            "delete" | "backspace" => self.ai_ask_delete(all[row].id.clone(), cx),
            _ => {}
        }
    }

    /// 削除: asks first (the key is taken out of the vault too).
    pub(crate) fn ai_ask_delete(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(found) = connection::find(&id) else { return };
        let message = format("shell.ai.delete.message", &[("name", &found.name)]);
        self.ask_with_buttons(
            text("shell.ai.delete.title"),
            message.into(),
            text("shell.ai.table.delete"),
            text("_shell.cancel"),
            Rc::new(move |_, cx| {
                connection::delete(&id);
                cx.notify();
            }),
            cx,
        );
    }

    /// ログを削除: asks first, with how many files and how large they are.
    fn ai_ask_delete_log(&mut self, cx: &mut Context<Self>) {
        let Some((count, bytes)) = send_log::summary() else { return };
        let message = format!(
            "{}\n{}\n{}",
            text("shell.ai.log.delete.question"),
            format("shell.ai.log.delete.files", &[("count", &count), ("size", &send_log::size_text(bytes))]),
            text("shell.ai.log.delete.warning")
        );
        self.ask_with_buttons(
            text("shell.ai.log.delete.title"),
            message.into(),
            text("shell.ai.table.delete"),
            text("_shell.cancel"),
            Rc::new(|_, cx| {
                if let Err(error) = send_log::delete() {
                    log::warn!("the AI send log was not deleted: {error}");
                }
                cx.notify();
            }),
            cx,
        );
    }

    // -----------------------------------------------------------------------------------------------------------------------------
    // The dialog

    /// Open the dialog for connection `id`, or for a new one.
    pub fn ai_edit_open(&mut self, id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let existing = id.as_deref().and_then(connection::find);
        let is_new = existing.is_none();
        let key_of_existing = existing.as_ref().filter(|c| c.env.is_none()).map(|c| c.id.clone());
        let (source, env, name, url, model, status, id, region, api_format, reasoning) = match &existing {
            Some(c) => (
                c.env.map_or(Source::Service(c.service), |_| Source::Env),
                c.env.unwrap_or(EnvVar::OpenAiApiKey),
                c.name.clone(),
                c.base_url.clone(),
                String::new(),
                c.status,
                c.id.clone(),
                if c.region.is_empty() { "us-east-1".to_string() } else { c.region.clone() },
                c.api_format,
                c.reasoning.clone(),
            ),
            None => {
                let default = Service::OpenAi;
                (Source::Service(default), EnvVar::OpenAiApiKey, connection::unique_name(default.default_name(), None), default.fixed_url().unwrap_or_default().to_string(), String::new(), Status::Untested, connection::new_id(), "us-east-1".to_string(), connection::ApiFormat::Auto, String::new())
            }
        };
        // The key field's start is decided in one place (`key_field_start`), when the editor is opened (once), and not each time it is drawn.
        let (key_placeholder, key_text) = key_field_start(key_of_existing.as_deref());
        let input = |value: String, window: &mut Window, cx: &mut Context<Self>| crate::chrome::ShownText::name_input(value, window, cx);
        let name_input = input(name.clone(), window, cx);
        let url_input = input(url, window, cx);
        let key_input = key_field(key_text, true, window, cx);
        let model_input = input(model, window, cx);
        let region_input = input(region, window, cx);
        name_input.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        let edit = AiEdit { id, is_new, source, env, name: name_input, url: url_input, key: key_input, model: model_input, region: region_input, api_format, reasoning, auto_name: if is_new { name } else { String::new() }, models: Vec::new(), test: TestState::Idle, generation: 0, status, reveal: false, key_placeholder, key_saved: key_placeholder, key_real: None };
        if let Some(settings) = self.settings.as_mut() {
            settings.ai_edit = Some(edit);
        }
        // A child of the settings dialog (K0134): the settings stay drawn behind it and come back when it is closed.
        self.open_child_dialog(|_| {});
        cx.notify();
    }

    /// The eye of the key field: the key shows as typed, or as dots again. (The field is made again with the other mode: the text stays.)
    pub fn ai_edit_toggle_reveal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.ai_edit_mut() else { return };
        edit.reveal = !edit.reveal;
        let mut value = edit.key.read(cx).value().to_string();
        if edit.reveal && edit.key_placeholder {
            // The eye is pressed over the dots that stand for the saved key: the key is opened now (this once) and shown.
            let real = connection::load_key(&edit.id).unwrap_or_default();
            value = real.clone();
            edit.key_real = Some(real);
            edit.key_placeholder = false;
        } else if !edit.reveal && edit.key_real.as_deref() == Some(value.as_str()) {
            // Hidden again and not edited: the dots stand for it again and the key is not held.
            value = KEY_PLACEHOLDER.to_string();
            edit.key_placeholder = true;
            edit.key_real = None;
        }
        let reveal = edit.reveal;
        let input = key_field(value, !reveal, window, cx);
        input.update(cx, |state, cx| state.focus(window, cx));
        if let Some(edit) = self.ai_edit_mut() {
            edit.key = input;
        }
        cx.notify();
    }

    fn ai_edit_set_format(&mut self, format: connection::ApiFormat, cx: &mut Context<Self>) {
        if let Some(edit) = self.ai_edit_mut() {
            edit.api_format = format;
        }
        cx.notify();
    }

    fn ai_edit_set_reasoning(&mut self, effort: &str, cx: &mut Context<Self>) {
        if let Some(edit) = self.ai_edit_mut() {
            edit.reasoning = effort.to_string();
        }
        cx.notify();
    }

    /// For the scenarios: fill the fields of the dialog as the user would type them.
    #[cfg(any(test, feature = "scenarios"))]
    pub fn ai_edit_fill(&mut self, name: &str, url: &str, key: &str, model: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.ai_edit_mut() else { return };
        let (n, u, k, m) = (edit.name.clone(), edit.url.clone(), edit.key.clone(), edit.model.clone());
        edit.source = Source::Service(Service::Compat);
        for (input, value) in [(n, name), (u, url), (k, key), (m, model)] {
            input.update(cx, |state, cx| state.set_value(value.to_string(), window, cx));
        }
        cx.notify();
    }

    /// For the scenarios: what the key field holds, and whether it shows the text.
    #[cfg(any(test, feature = "scenarios"))]
    pub fn ai_edit_key_for_scenarios(&self, cx: &App) -> Option<(String, bool)> {
        let edit = self.settings.as_ref()?.ai_edit.as_ref()?;
        Some((edit.key.read(cx).value().to_string(), edit.reveal))
    }

    /// For the scenarios: the key field is edited (what the person types or pastes, or empties).
    #[cfg(any(test, feature = "scenarios"))]
    pub fn ai_edit_type_key_for_scenarios(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.ai_edit_mut() else { return };
        let k = edit.key.clone();
        k.update(cx, |state, cx| state.set_value(value.to_string(), window, cx));
        cx.notify();
    }

    /// For the scenarios: with all of the key field selected, whether the field is masked and whether the selection may be copied out (a masked field keeps its text out of the clipboard; AK11).
    #[cfg(any(test, feature = "scenarios"))]
    pub fn ai_edit_key_copy_for_scenarios(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<(bool, bool)> {
        let key = self.settings.as_ref()?.ai_edit.as_ref()?.key.clone();
        key.update(cx, |state, cx| state.select_all(window, cx));
        let state = key.read(cx);
        Some((state.context_menu_capabilities().is_masked(), state.is_copyable()))
    }

    /// For the scenarios: the key field of the editor that is open.
    #[cfg(any(test, feature = "scenarios"))]
    pub fn ai_edit_key_field_for_scenarios(&self) -> Option<Entity<InputState>> {
        Some(self.settings.as_ref()?.ai_edit.as_ref()?.key.clone())
    }

    /// For the scenarios: whether the key field has its eye.
    #[cfg(any(test, feature = "scenarios"))]
    pub fn ai_edit_eye_for_scenarios(&self, cx: &App) -> bool {
        self.settings.as_ref().and_then(|s| s.ai_edit.as_ref()).is_some_and(|edit| eye_shown(edit, cx))
    }

    /// For the scenarios: the buttons of the dialog.
    #[cfg(any(test, feature = "scenarios"))]
    pub fn ai_edit_press_save(&mut self, cx: &mut Context<Self>) {
        self.ai_edit_save(cx);
    }

    #[cfg(any(test, feature = "scenarios"))]
    pub fn ai_edit_press_test(&mut self, cx: &mut Context<Self>) {
        self.ai_edit_start_test(TestFor::Button, cx);
    }

    /// The dialog is open (tests).
    pub fn ai_edit_is_open(&self) -> bool {
        self.settings.as_ref().is_some_and(|s| s.ai_edit.is_some())
    }

    fn ai_edit_mut(&mut self) -> Option<&mut AiEdit> {
        self.settings.as_mut()?.ai_edit.as_mut()
    }

    /// The service dropdown: OpenAI, Claude and Gemini fix the address; 互換 lets it be typed; 環境変数 takes the service of the variable.
    pub(crate) fn ai_edit_set_source(&mut self, source: Source, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.ai_edit_mut() else { return };
        edit.source = source;
        edit.models.clear();
        edit.test = TestState::Idle;
        edit.generation += 1;
        let service = match source {
            Source::Service(service) => service,
            Source::Env => edit.env.service(),
        };
        let (name, url, previous_auto) = (edit.name.clone(), edit.url.clone(), edit.auto_name.clone());
        let id = edit.id.clone();
        if let Some(fixed) = service.fixed_url() {
            url.update(cx, |state, cx| state.set_value(fixed, window, cx));
        } else if source == Source::Service(Service::Compat) {
            url.update(cx, |state, cx| state.set_value("", window, cx));
        } else if source == Source::Service(Service::Bedrock) {
            // Bedrock's runtime of the region (the address can be changed: a private endpoint).
            let region = edit.region.read(cx).value().trim().to_string();
            url.update(cx, |state, cx| state.set_value(connection::bedrock_url(if region.is_empty() { "us-east-1" } else { &region }), window, cx));
        }
        // A name the dialog gave itself follows the service; one the user typed stays.
        if name.read(cx).value().as_ref() == previous_auto.as_str() || name.read(cx).value().is_empty() {
            let wanted = connection::unique_name(service.default_name(), Some(&id));
            name.update(cx, |state, cx| state.set_value(wanted.clone(), window, cx));
            if let Some(edit) = self.ai_edit_mut() {
                edit.auto_name = wanted;
            }
        }
        cx.notify();
    }

    fn ai_edit_set_env(&mut self, env: EnvVar, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(edit) = self.ai_edit_mut() {
            edit.env = env;
        }
        self.ai_edit_set_source(Source::Env, window, cx);
    }

    /// What saving does to the key (see [`KeyIntent`]).
    fn ai_edit_key_intent(&self, cx: &App) -> KeyIntent {
        match self.settings.as_ref().and_then(|s| s.ai_edit.as_ref()) {
            Some(edit) => key_intent(edit.key.read(cx).value().as_ref(), edit.key_saved, edit.key_placeholder, edit.key_real.as_deref()),
            None => KeyIntent::Unchanged,
        }
    }

    /// The connection the fields say, and the key typed (empty when none). `Err` is the message box's words (the address is refused).
    fn ai_edit_collect(&mut self, cx: &mut Context<Self>) -> Result<(Connection, String), SharedString> {
        let edit = self.settings.as_ref().and_then(|s| s.ai_edit.as_ref()).ok_or_else(SharedString::default)?;
        let (service, env) = match edit.source {
            Source::Service(service) => (service, None),
            Source::Env => (edit.env.service(), Some(edit.env)),
        };
        let base_url = match service.fixed_url() {
            Some(fixed) => fixed.to_string(),
            None => match connection::check_base_url(edit.url.read(cx).value().as_ref()) {
                Ok(checked) => checked.url,
                Err(error) => return Err(text(url_error_id(&error))),
            },
        };
        let typed_name = edit.name.read(cx).value().trim().to_string();
        let name = if typed_name.is_empty() { connection::unique_name(service.default_name(), Some(&edit.id)) } else { typed_name };
        // The key typed: the new value only (the placeholder, or nothing, is no key; whether a key is taken away is `ai_edit_key_intent`).
        let key = match key_intent(edit.key.read(cx).value().as_ref(), edit.key_saved, edit.key_placeholder, edit.key_real.as_deref()) {
            KeyIntent::Set(value) => value,
            KeyIntent::Unchanged | KeyIntent::Clear => String::new(),
        };
        let region = if service == Service::Bedrock { edit.region.read(cx).value().trim().to_string() } else { String::new() };
        Ok((Connection { id: edit.id.clone(), name, service, base_url, env, status: edit.status, region, api_format: edit.api_format, reasoning: edit.reasoning.clone() }, key))
    }

    /// テスト接続 and 保存: ask the service, off the UI thread.
    fn ai_edit_start_test(&mut self, purpose: TestFor, cx: &mut Context<Self>) {
        let intent = self.ai_edit_key_intent(cx);
        let (connection, typed) = match self.ai_edit_collect(cx) {
            Ok(found) => found,
            Err(message) => return self.show_alert(text("shell.ai.test.title"), message, cx),
        };
        let key = if connection.env.is_some() {
            // The variable is read here (the user pressed the test); a model named by `ANTHROPIC_MODEL` is the one tried when none is typed.
            connection::credentials_of(&connection).map(|c| c.key).unwrap_or_default()
        } else if !typed.is_empty() {
            typed
        } else if intent == KeyIntent::Clear {
            // The field was emptied: tried without a key.
            String::new()
        } else {
            connection::load_key(&connection.id).unwrap_or_default()
        };
        let Some(edit) = self.ai_edit_mut() else { return };
        if edit.test == TestState::Running {
            return;
        }
        edit.generation += 1;
        let generation = edit.generation;
        if connection.env.is_some() && key.is_empty() {
            let error = super::client::TestError { models: Vec::new(), summary: "shell.ai.error.no-variable", detail: connection.env.map(|v| v.name().to_string()).unwrap_or_default() };
            return self.ai_edit_test_done(generation, purpose, Err(error), cx);
        }
        if connection.env.is_none() && key.is_empty() && connection::key_place(&connection.id) == KeyPlace::Lost {
            // A key was saved and cannot be opened: the person is told to type it again (not an empty key sent).
            let error = super::client::TestError { models: Vec::new(), summary: "shell.ai.error.key-lost", detail: String::new() };
            return self.ai_edit_test_done(generation, purpose, Err(error), cx);
        }
        if connection.env.is_none() && key.is_empty() && !matches!(connection.service, Service::Compat | Service::Bedrock) {
            let error = super::client::TestError { models: Vec::new(), summary: "shell.ai.error.key-unset", detail: String::new() };
            return self.ai_edit_test_done(generation, purpose, Err(error), cx);
        }
        edit.test = TestState::Running;
        let target = super::client::TestTarget { service: connection.service, base_url: connection.base_url.clone(), model: connection::last_model(&connection.id), key, region: connection.region.clone(), format: connection.api_format, connection_id: Some(connection.id.clone()), max_seconds: super::client::TEST_TIMEOUT_SECONDS };
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { super::client::test_connection(&target) }).await;
            this.update(cx, |this, cx| this.ai_edit_test_done(generation, purpose, result, cx)).ok();
        })
        .detach();
    }

    /// What the test found.
    fn ai_edit_test_done(&mut self, generation: u64, purpose: TestFor, result: Result<super::client::TestOk, super::client::TestError>, cx: &mut Context<Self>) {
        let Some(edit) = self.ai_edit_mut() else { return };
        if edit.generation != generation {
            return;
        }
        match result {
            Ok(ok) => {
                // K0138: a connection has no model to name: the test says how many models the service has.
                let shown = if ok.models.is_empty() { format("shell.ai.test.ok-no-model", &[("millis", &ok.millis)]) } else { crate::i18n::plural("shell.ai.test.ok-models", Some(ok.models.len() as u64), &[("count", &ok.models.len()), ("millis", &ok.millis)]) };
                // The model that answered is said too (a connection has no model of its own: this is the one that was asked).
                let shown = if ok.model.is_empty() { shown.to_string() } else { format!("{shown} ({})", ok.model) };
                edit.test = TestState::Done(shown.into());
                if !ok.models.is_empty() {
                    edit.models = ok.models;
                }
                edit.status = Status::Connected;
                if purpose == TestFor::Save {
                    self.ai_edit_finish_save(cx);
                }
            }
            Err(error) => {
                edit.test = TestState::Failed;
                edit.status = Status::Failed;
                // The service's own models, read before the failure (the model was not found, or the question was refused): the choices are these from now on.
                if !error.models.is_empty() {
                    edit.models = error.models.clone();
                }
                let message = failure_message(&error);
                match purpose {
                    TestFor::Button => self.show_alert(text("shell.ai.test.title"), message, cx),
                    TestFor::Save => {
                        let question = format!("{}\n{}", text("shell.ai.save.question"), error.message());
                        self.ask_with_buttons(text("shell.ai.test.title"), question.into(), text("shell.ai.dialog.save"), text("_shell.cancel"), Rc::new(|e, cx| e.ai_edit_finish_save(cx)), cx);
                    }
                }
            }
        }
        cx.notify();
    }

    /// 保存: the address is checked, then the connection is tested (the answer saves it, or asks).
    fn ai_edit_save(&mut self, cx: &mut Context<Self>) {
        self.ai_edit_start_test(TestFor::Save, cx);
    }

    /// Keep the connection and its key, and close the dialog.
    pub(crate) fn ai_edit_finish_save(&mut self, cx: &mut Context<Self>) {
        let intent = self.ai_edit_key_intent(cx);
        let Ok((connection, typed)) = self.ai_edit_collect(cx) else { return };
        let is_new = self.settings.as_ref().and_then(|s| s.ai_edit.as_ref()).is_some_and(|e| e.is_new);
        connection::save(&connection);
        if connection.env.is_some() {
            // The key is read from the variable when the connection is used; none is kept.
            connection::delete_key(&connection.id);
        } else if !typed.is_empty() {
            connection::save_key(&connection.id, &typed);
        } else if intent == KeyIntent::Clear {
            // The field was emptied: no key is kept (a send says it is not set).
            connection::delete_key(&connection.id);
        }
        if is_new && crate::settings::get(connection::SELECTED_KEY).is_none() {
            connection::select(&connection.id);
        }
        if let Some(settings) = self.settings.as_mut() {
            settings.ai_edit = None;
        }
        self.close_child_dialog();
        cx.notify();
    }

    /// The dialog's panel while it is open.
    pub(crate) fn ai_connection_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let edit = self.settings.as_ref()?.ai_edit.as_ref()?;
        let editor = cx.weak_entity();
        let source = edit.source;
        let env = edit.env;
        let id = edit.id.clone();
        let test = edit.test.clone();
        let fixed_url = match source {
            Source::Service(service) => service.fixed_url().is_some(),
            Source::Env => true,
        };
        let service = match source {
            Source::Service(service) => service,
            Source::Env => env.service(),
        };

        let service_items = Source::ALL
            .into_iter()
            .map(|choice| DropdownItem::new(text(choice.label_id())).checked(choice == source).on_select(Rc::new(move |e, window, cx| e.ai_edit_set_source(choice, window, cx))))
            .collect();
        let service_row = dropdown_row(text("shell.ai.dialog.service"), Dropdown::new("ai-edit-service", text(source.label_id()), service_items, &editor).fill_width());
        let env_row = (source == Source::Env).then(|| {
            let items = EnvVar::ALL
                .into_iter()
                .map(|var| DropdownItem::new(var.name()).checked(var == env).on_select(Rc::new(move |e, window, cx| e.ai_edit_set_env(var, window, cx))))
                .collect();
            dropdown_row(text("shell.ai.dialog.env"), Dropdown::new("ai-edit-env", env.name(), items, &editor).fill_width())
        });

        let name_row = text_field_row(text("shell.ai.dialog.name"), transient_text_field(&edit.name).full_width());
        let url_row = text_field_row(text("shell.ai.dialog.url"), transient_text_field(&edit.url).full_width().disabled(fixed_url));
        let url_note = if fixed_url {
            None
        } else {
            let typed = edit.url.read(cx).value().to_string();
            Some(match connection::check_base_url(&typed) {
                Ok(checked) if checked.private_network => text("shell.ai.url-note.private"),
                Ok(_) => text("shell.ai.url-note"),
                Err(UrlError::Empty) => text("shell.ai.url-note"),
                Err(error) => text(url_error_id(&error)),
            })
        };

        let key_row: AnyElement = if service == Service::Bedrock {
            let region_row = text_field_row(text("shell.ai.dialog.region"), transient_text_field(&edit.region).full_width());
            v_flex().gap_1().child(region_row).child(panel_note(text("shell.ai.dialog.aws-note"))).into_any_element()
        } else if source == Source::Env {
            let note = if connection::env_is_set(env) { format("shell.ai.dialog.key-env-set", &[("name", &env.name())]) } else { format("shell.ai.dialog.key-env-unset", &[("name", &env.name())]) };
            let set = connection::env_is_set(env);
            div().text_sm().text_color(if set { rgb(TEXT_SECONDARY) } else { rgb(0xc5221f) }).child(note).into_any_element()
        } else {
            let place = connection::key_place_known(&id).unwrap_or(KeyPlace::None);
            let note = match place {
                KeyPlace::Saved => None,
                KeyPlace::Session => Some(text("shell.ai.dialog.key-session")),
                KeyPlace::Lost => Some(text("shell.ai.dialog.key-lost")),
                KeyPlace::None if service == Service::Compat => Some(text("shell.ai.dialog.key-optional")),
                KeyPlace::None if service == Service::Bedrock => None,
                KeyPlace::None => Some(text("shell.ai.dialog.key-unset")),
            };
            let eye = if edit.reveal { "visibility_off" } else { "visibility" };
            let eye_tip = text(if edit.reveal { "shell.ai.dialog.key-hide" } else { "shell.ai.dialog.key-show" });
            // The eye is for a key that can be seen: a saved one, or one that is typed (a lost or unset key has nothing to show).
            let field = transient_text_field(&edit.key).full_width();
            let field = if eye_shown(edit, cx) { field.trailing_icon("ai-edit-key-eye", eye, eye_tip, cx, |e, window, cx| e.ai_edit_toggle_reveal(window, cx)) } else { field };
            v_flex().gap_1().child(text_field_row(text("shell.ai.dialog.key"), field)).children(note.map(panel_note)).into_any_element()
        };

        // For an OpenAI-compatible connection: how it talks (Chat Completions or Responses), and the reasoning effort asked for.
        let openai_rows: Vec<AnyElement> = if matches!(service, Service::OpenAi | Service::Compat) {
            let format = edit.api_format;
            let format_items = connection::ApiFormat::ALL
                .into_iter()
                .map(|f| DropdownItem::new(text(format_label(f))).checked(f == format).on_select(Rc::new(move |e, _, cx| e.ai_edit_set_format(f, cx))))
                .collect();
            let effort = edit.reasoning.clone();
            let mut effort_items = vec![DropdownItem::new(text("shell.ai.effort.none")).checked(effort.is_empty()).on_select(Rc::new(|e, _, cx| e.ai_edit_set_reasoning("", cx)))];
            effort_items.extend(connection::REASONING_EFFORTS.into_iter().map(|name| DropdownItem::new(name).checked(effort == name).on_select(Rc::new(move |e, _, cx| e.ai_edit_set_reasoning(name, cx)))));
            let effort_label: SharedString = if effort.is_empty() { text("shell.ai.effort.none") } else { effort.clone().into() };
            vec![
                dropdown_row(text("shell.ai.dialog.format"), Dropdown::new("ai-edit-format", text(format_label(format)), format_items, &editor).fill_width()).into_any_element(),
                dropdown_row(text("shell.ai.dialog.effort"), Dropdown::new("ai-edit-effort", effort_label, effort_items, &editor).fill_width()).into_any_element(),
            ]
        } else {
            Vec::new()
        };

        let status: Option<AnyElement> = match &test {
            TestState::Idle | TestState::Failed => None,
            TestState::Running => Some(div().id("ai-test-status").text_sm().text_color(rgb(TEXT_SECONDARY)).child(text("shell.ai.test.running")).into_any_element()),
            TestState::Done(shown) => Some(h_flex().id("ai-test-status").gap_1().items_center().child(icon("check_circle", 16., rgb(0x1a7f37).into())).child(div().text_sm().child(shown.clone())).into_any_element()),
        };
        let test_row = h_flex()
            .gap_2()
            .items_center()
            .child(action_button("ai-edit-test").label(text("shell.ai.dialog.test")).disabled(test == TestState::Running).on_click(cx.listener(|e, _, _, cx| e.ai_edit_start_test(TestFor::Button, cx))))
            .children(status);

        let body = crate::chrome::panel_form()
            .child(service_row)
            .children(env_row)
            .child(name_row)
            .child(url_row)
            .children(url_note.map(panel_note))
            .child(key_row)
            .children(openai_rows)
            .child(test_row);
        let actions = action_bar()
            .action(ActionDefinition::new("ai-edit-save", text("shell.ai.dialog.save"), ActionButtonKind::Primary).disabled(test == TestState::Running).on_click(cx.listener(|e, _, _, cx| e.ai_edit_save(cx))))
            .action(crate::chrome::dialog_cancel_definition(cx));
        Some(SidebarPanel::with_footer(text("shell.ai.dialog.title"), body.into_any_element(), actions))
    }
}

/// The words of the button that shows the log in the file manager: the system's own name for it.
fn folder_button_id() -> &'static str {
    if cfg!(target_os = "macos") {
        "shell.ai.log.folder-mac"
    } else if cfg!(windows) {
        "shell.ai.log.folder-windows"
    } else {
        "shell.ai.log.folder-other"
    }
}

#[cfg(test)]
mod key_intent_tests {
    // Not `super::*`: it holds gpui's own `test` attribute, which `#[test]` would then be.
    use super::{key_intent, KeyIntent, KEY_PLACEHOLDER};

    /// K0138 N1/N2 (written, not run yet): the three notes of the connection's edit (the key is kept, the key is sealed, the format's note) are neither drawn nor in the 19 tables; the saved key is still the dots (KEY_PLACEHOLDER, K0146).
    #[test]
    fn the_edit_has_no_notes_about_the_key_kept_the_seal_and_the_format() {
        let source = include_str!("settings_page.rs").split("mod key_intent_tests").next().unwrap();
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../ibis-office-base/i18n");
        for gone in ["shell.ai.dialog.key-kept", "shell.ai.dialog.key-seal-note", "shell.ai.dialog.format-note"] {
            assert!(!source.contains(&format!("\"{gone}\"")), "{gone} is not drawn");
            for entry in std::fs::read_dir(dir).unwrap().flatten().filter(|e| e.path().is_dir()) {
                let table = std::fs::read_to_string(entry.path().join("shell.tsv")).unwrap();
                assert!(!table.lines().any(|l| l.starts_with(&format!("{gone}\t"))), "{gone} is not in {:?}", entry.file_name());
            }
        }
        assert!(super::KEY_PLACEHOLDER.chars().count() == 12 && super::KEY_PLACEHOLDER.chars().all(|c| c == '\u{2022}'), "the saved key still shows as dots");
    }

    /// K0146: the placeholder untouched, or with some dots taken away, leaves the key; emptied takes it away; typed or pasted is the new key (the dots that were there go); with no placeholder (a new connection, a lost or unset key) empty is nothing and text is the key.
    #[test]
    fn the_key_field_says_what_saving_does() {
        assert_eq!(key_intent(KEY_PLACEHOLDER, true, true, None), KeyIntent::Unchanged);
        assert_eq!(key_intent("\u{2022}\u{2022}\u{2022}", true, true, None), KeyIntent::Unchanged, "some dots taken away by a stray backspace do not take the key away");
        assert_eq!(key_intent("", true, true, None), KeyIntent::Clear);
        assert_eq!(key_intent("sk-new", true, true, None), KeyIntent::Set("sk-new".into()));
        assert_eq!(key_intent(&format!("{KEY_PLACEHOLDER}sk-new"), true, true, None), KeyIntent::Set("sk-new".into()), "typed after the dots: the dots go");
        assert_eq!(key_intent("", false, false, None), KeyIntent::Unchanged);
        assert_eq!(key_intent("sk-new", false, false, None), KeyIntent::Set("sk-new".into()));
        // The eye showed the key: left as it is, it is no new key; changed it is; emptied it is taken away.
        assert_eq!(key_intent("sk-real", true, false, Some("sk-real")), KeyIntent::Unchanged);
        assert_eq!(key_intent("sk-other", true, false, Some("sk-real")), KeyIntent::Set("sk-other".into()));
        assert_eq!(key_intent("", true, false, Some("sk-real")), KeyIntent::Clear);
    }
}
