// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 自動回復 (DOCX-FILE-014/015, XLSX-FILE-014..016, PPTX-FILE-010/012), shared by the formats: the settings
//! (how often, where, whether the last version is kept), a snapshot of the open file written to the AutoRecover folder
//! every few minutes while it has unsaved edits, the panel that lists what is there to recover and opens it, and the
//! banner over a recovered file. The folder is `<data>/ibisOffice/AutoRecover` (not in the browser edition).

use std::path::{Path, PathBuf};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::InputState;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use crate::palette::rgb;

use crate::chrome::SidebarPanel;
use crate::editor::BaseEditor;
use crate::i18n::text;
use crate::icons::Material;

/// AutoRecover configuration stored persistently.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoRecoverConfig {
    /// 次の間隔で自動回復用データを保存する (Save AutoRecover info every X minutes).
    pub enabled: bool,
    /// 保存間隔（分、1〜120分、デフォルト10分）.
    pub interval_minutes: u32,
    /// 保存しないで終了する場合、最後に自動回復されたバージョンを残す (Keep last unsaved version).
    pub keep_last_unsaved: bool,
    /// カスタム保存先ディレクトリ（Noneの場合はデフォルト）.
    pub custom_location: Option<PathBuf>,
}

impl Default for AutoRecoverConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            interval_minutes: 10,
            keep_last_unsaved: true,
            custom_location: None,
        }
    }
}

/// The default directory for AutoRecover files.
pub(crate) fn default_autorecover_dir() -> PathBuf {
    // On this machine, not in the roaming profile (K0126): the unsaved work of a document is big and of this PC.
    let base = crate::app_data::local_base();
    let dir = base.unwrap_or_else(|| PathBuf::from(".")).join("ibisOffice").join("AutoRecover");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Where the config file is stored.
fn config_store_path() -> Option<PathBuf> {
    let base = crate::app_data::base();
    Some(base?.join("ibisOffice").join("autorecover-config.tsv"))
}

/// Load configuration from disk, or return default.
pub fn load_autorecover_config() -> AutoRecoverConfig {
    let Some(path) = config_store_path() else { return AutoRecoverConfig::default() };
    let Ok(content) = std::fs::read_to_string(path) else { return AutoRecoverConfig::default() };
    let mut config = AutoRecoverConfig::default();
    for line in content.lines() {
        let parts: Vec<&str> = line.splitn(2, '\t').collect();
        if parts.len() == 2 {
            match parts[0] {
                "enabled" => config.enabled = parts[1] == "1" || parts[1].eq_ignore_ascii_case("true"),
                "interval_minutes" => {
                    if let Ok(val) = parts[1].parse::<u32>() {
                        config.interval_minutes = val.clamp(1, 120);
                    }
                }
                "keep_last_unsaved" => config.keep_last_unsaved = parts[1] == "1" || parts[1].eq_ignore_ascii_case("true"),
                "custom_location" => {
                    config.custom_location = if parts[1].trim().is_empty() {
                        None
                    } else {
                        Some(PathBuf::from(parts[1].trim()))
                    };
                }
                _ => {}
            }
        }
    }
    config
}

/// Save configuration to disk.
pub fn save_autorecover_config(config: &AutoRecoverConfig) {
    let Some(path) = config_store_path() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let loc_str = config.custom_location.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let text = format!(
        "enabled\t{}\ninterval_minutes\t{}\nkeep_last_unsaved\t{}\ncustom_location\t{}\n",
        if config.enabled { "1" } else { "0" },
        config.interval_minutes,
        if config.keep_last_unsaved { "1" } else { "0" },
        loc_str
    );
    let _ = std::fs::write(path, text);
}

/// For the scenarios: the AutoRecover settings are the defaults (the file is taken away), so that what one scenario saved (a press of the save page's check box turned them off) is not the next one's start.
#[cfg(feature = "scenarios")]
pub fn reset_config_for_scenarios() {
    if let Some(path) = config_store_path() {
        let _ = std::fs::remove_file(path);
    }
}

/// Get effective directory for AutoRecover files.
pub(crate) fn effective_autorecover_dir(config: &AutoRecoverConfig) -> PathBuf {
    if let Some(custom) = &config.custom_location {
        if custom.is_dir() || std::fs::create_dir_all(custom).is_ok() {
            return custom.clone();
        }
    }
    default_autorecover_dir()
}

/// Format file size for human display.
pub(crate) fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Format timestamp from seconds.
pub(crate) fn format_timestamp_secs(secs: u64) -> String {
    let lt = ibis_doc_model::date_field::LocalTime::from_seconds(secs as i64);
    format!("{:04}-{:02}-{:02} {:02}:{:02}", lt.year, lt.month, lt.day, lt.hour, lt.minute)
}

/// An entry found in the AutoRecover directory.
#[derive(Clone, Debug)]
pub struct RecoveredFileEntry {
    pub path: PathBuf,
    pub(crate) file_name: String,
    pub(crate) modified_str: String,
    #[allow(dead_code)]
    pub(crate) size_bytes: u64,
    pub(crate) size_str: String,
}

/// The recovery files (`.docx`, `.xlsx`, `.pptx`) in the AutoRecover folder `dir`, the newest name first.
pub fn scan_recovered_files(dir: &Path) -> Vec<RecoveredFileEntry> {
    let mut entries = Vec::new();
    let Ok(read_dir) = std::fs::read_dir(dir) else { return entries };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.is_file() && path.extension().is_some_and(|ext| ["docx", "xlsx", "pptx"].iter().any(|e| ext.eq_ignore_ascii_case(e))) {
            let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let metadata = entry.metadata().ok();
            let size_bytes = metadata.as_ref().map(|m| m.len()).unwrap_or(0);
            let modified_str = metadata
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| format_timestamp_secs(d.as_secs()))
                .unwrap_or_else(|| "-".to_string());
            entries.push(RecoveredFileEntry { path, file_name, modified_str, size_bytes, size_str: format_file_size(size_bytes) });
        }
    }
    entries.sort_by(|a, b| b.path.cmp(&a.path));
    entries
}

/// The settings panel's state.
pub struct AutoRecoverSettingsPanel {
    pub enabled: bool,
    pub interval_input: Entity<InputState>,
    pub keep_last_unsaved: bool,
    pub(crate) location_input: Entity<InputState>,
    pub disable_for_this_file: bool,
    pub message: String,
}

/// The recovery panel's state.
pub struct RecoverUnsavedPanel {
    pub entries: Vec<RecoveredFileEntry>,
    pub(crate) message: String,
}

/// How often (ms) the timer looks whether a snapshot is due.
const TICK_MS: u64 = 30_000;

impl BaseEditor {
    /// The extension of the snapshot of the open file.
    fn autorecover_extension(&self) -> &'static str {
        self.format_info().extension
    }

    /// A snapshot of the open file in the AutoRecover folder (`<name>_autorecover_<id>.<ext>`, the same file each time).
    #[cfg(not(target_family = "wasm"))]
    pub fn write_autorecover_snapshot(&mut self) -> Result<PathBuf, String> {
        let (stem, _) = self.name_parts();
        let config = load_autorecover_config();
        let dir = effective_autorecover_dir(&config);
        let _ = std::fs::create_dir_all(&dir);
        let id = self.file_id;
        let target = dir.join(format!("{stem}_autorecover_{id}.{}", self.autorecover_extension()));
        // save-entry-ok: the automatic recovery copy (no name the user chose, and it is not the file)
        self.copy_to(&target)?;
        self.active_autorecover_file = Some(target.clone());
        self.last_autorecover_ms = crate::clock::unix_millis();
        Ok(target)
    }

    /// The timer's look: a snapshot when it is on, this file has edits not saved and the interval has passed. Whether it
    /// wrote one.
    #[cfg(not(target_family = "wasm"))]
    pub fn autorecover_tick(&mut self, now_ms: u64) -> bool {
        self.autorecover_tick_result(now_ms).is_ok_and(|wrote| wrote)
    }

    /// `autorecover_tick`, with the reason when the snapshot could not be written. The next try is a whole interval later (the failure is not tried, and told, again at
    /// every look of the timer).
    #[cfg(not(target_family = "wasm"))]
    pub fn autorecover_tick_result(&mut self, now_ms: u64) -> Result<bool, String> {
        let config = load_autorecover_config();
        let doc_freq = crate::format::with_format!(self, autorecover_minutes(self));
        if !config.enabled || self.autorecover_off || doc_freq == Some(0) || !self.has_document || self.is_recovered || !self.document.can_undo() {
            return Ok(false);
        }
        let interval_minutes = doc_freq.filter(|&f| f > 0).unwrap_or(config.interval_minutes);
        if now_ms.saturating_sub(self.last_autorecover_ms) < u64::from(interval_minutes) * 60_000 {
            return Ok(false);
        }
        match self.write_autorecover_snapshot() {
            Ok(_) => Ok(true),
            Err(error) => {
                self.last_autorecover_ms = now_ms;
                Err(error)
            }
        }
    }

    /// What the timer does at each look: a snapshot when one is due, and a failure to write it told like any failed save (the file is not in the AutoRecover folder: a crash would
    /// lose the edits).
    #[cfg(not(target_family = "wasm"))]
    pub fn autorecover_tick_told(&mut self, now_ms: u64, cx: &mut Context<Self>) {
        if let Err(error) = self.autorecover_tick_result(now_ms) {
            self.tell_save_failure(&error, cx);
        }
    }

    /// Start the timer of this window (once): every half minute it looks whether a snapshot is due.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn start_autorecover_timer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.autorecover_timer_started || cfg!(feature = "scenarios") {
            return;
        }
        self.autorecover_timer_started = true;
        self.last_autorecover_ms = crate::clock::unix_millis();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(TICK_MS)).await;
                // A snapshot that could not be written is told like any failed save (the file is not in the AutoRecover folder: a crash would lose the edits).
                if this.update(cx, |this, cx| this.autorecover_tick_told(crate::clock::unix_millis(), cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// The snapshot goes when the file is saved (or its recovery is dismissed).
    pub fn cleanup_active_autorecover_file(&mut self) {
        #[cfg(not(target_family = "wasm"))]
        if let Some(path) = self.active_autorecover_file.take() {
            if path.exists() {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    /// Closed without saving: the snapshot stays as `Unsaved_…` when that is asked for (and there are edits), else it goes.
    pub(crate) fn preserve_or_cleanup_autorecover_on_discard(&mut self) {
        #[cfg(not(target_family = "wasm"))]
        {
            let config = load_autorecover_config();
            if let Some(path) = self.active_autorecover_file.take() {
                if config.keep_last_unsaved && self.document.can_undo() && path.exists() {
                    let dir = path.parent().unwrap_or(Path::new("."));
                    let (stem, _) = self.name_parts();
                    let unsaved = dir.join(format!("Unsaved_{stem}_{}.{}", crate::clock::unix_millis(), self.autorecover_extension()));
                    let _ = std::fs::rename(&path, &unsaved);
                } else if path.exists() {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
    }

    /// Dismiss the banner: the file is no longer a recovered one, its snapshot goes.
    pub(crate) fn dismiss_recovery_banner(&mut self, cx: &mut Context<Self>) {
        self.is_recovered = false;
        self.cleanup_active_autorecover_file();
        cx.notify();
    }

    /// The band over a recovered file: save it under a name, or let it go.
    pub fn render_recovery_banner(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.is_recovered {
            return None;
        }
        Some(
            h_flex()
                .id("autorecover-banner")
                .w_full()
                .py_1()
                .px_3()
                .bg(rgb(0xfff8e1))
                .border_b_1()
                .border_color(rgb(0xffd54f))
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(Icon::new(Material("history")).size(px(18.)).text_color(rgb(0xd97706)))
                        .child(div().text_xs().font_weight(FontWeight::MEDIUM).text_color(rgb(0x5d4037)).child(text("shell.autorecover.banner"))),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(crate::chrome::primary_button("autorecover-banner-save-as").xsmall().label(text("shell.autorecover.save-as")).on_click(cx.listener(|this, _, window, cx| this.save_as(&crate::actions::SaveAs, window, cx))))
                        .child(Button::new("autorecover-banner-dismiss").ghost().xsmall().label(text("shell.autorecover.discard")).on_click(cx.listener(|this, _, _, cx| this.dismiss_recovery_banner(cx)))),
                )
                .into_any_element(),
        )
    }

    // ---- 自動回復の設定 -------------------------------------------------------------------------------------

    /// ツール > 自動回復の設定…: the panel, with the settings now in force.
    pub fn open_autorecover_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let config = load_autorecover_config();
        let doc_freq = crate::format::with_format!(self, autorecover_minutes(self));
        let interval_val = doc_freq.filter(|&f| f > 0).unwrap_or(config.interval_minutes);
        let location = config.custom_location.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| default_autorecover_dir().to_string_lossy().into_owned());
        let interval_input = cx.new(|cx| InputState::new(window, cx).default_value(interval_val.to_string()));
        let location_input = cx.new(|cx| InputState::new(window, cx).default_value(location));
        let disable_for_this_file = self.autorecover_off || doc_freq == Some(0);
        self.autorecover_settings = Some(AutoRecoverSettingsPanel { enabled: config.enabled, interval_input, keep_last_unsaved: config.keep_last_unsaved, location_input, disable_for_this_file, message: String::new() });
        self.recover_unsaved = None;
        self.sidebar_open = true;
        cx.notify();
    }

    /// Keep the settings in the panel: the file, and this file's own switch.
    pub fn save_autorecover_settings(&mut self, cx: &mut Context<Self>) {
        let Some(panel) = self.autorecover_settings.as_ref() else { return };
        let (interval, location) = (panel.interval_input.read(cx).value().trim().to_string(), panel.location_input.read(cx).value().trim().to_string());
        let (enabled, keep_last_unsaved, disable) = (panel.enabled, panel.keep_last_unsaved, panel.disable_for_this_file);
        let message = |this: &mut Self, m: String| {
            if let Some(p) = this.autorecover_settings.as_mut() {
                p.message = m;
            }
        };
        let interval_minutes = match interval.parse::<u32>() {
            Ok(v) if (1..=120).contains(&v) => v,
            _ => {
                message(self, text("shell.autorecover.error-interval").to_string());
                return cx.notify();
            }
        };
        let custom_location = if location.is_empty() || location == default_autorecover_dir().to_string_lossy() {
            None
        } else {
            let path = PathBuf::from(&location);
            if let Err(e) = std::fs::create_dir_all(&path) {
                message(self, format!("{}: {e}", text("shell.autorecover.error-path")));
                return cx.notify();
            }
            Some(path)
        };
        save_autorecover_config(&AutoRecoverConfig { enabled, interval_minutes, keep_last_unsaved, custom_location });
        self.autorecover_off = disable;
        // A file that keeps its own interval (a document's) takes it too: 0 turns the snapshots off for this file.
        crate::format::with_format!(self, set_autorecover_minutes(self, if disable { 0 } else { interval_minutes }, cx));
        message(self, text("shell.autorecover.saved").to_string());
        cx.notify();
    }

    pub fn autorecover_settings_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let panel = self.autorecover_settings.as_ref()?;
        let (enabled, keep, disable, message) = (panel.enabled, panel.keep_last_unsaved, panel.disable_for_this_file, panel.message.clone());
        let (interval_input, location_input) = (panel.interval_input.clone(), panel.location_input.clone());
        let check = |id: &'static str, on: bool, label: &'static str, set: fn(&mut AutoRecoverSettingsPanel)| {
            crate::chrome::checkbox_row("", [crate::chrome::checkbox_button(id,text(label),on,false,cx.listener(move |this, _, _, cx| {
                if let Some(p) = this.autorecover_settings.as_mut() {
                    set(p);
                }
                cx.notify();
            }))])
        };
        let note = |label: &'static str| div().text_sm().text_color(cx.theme().muted_foreground).child(text(label));
        let body = v_flex()
            .gap(px(10.))
            .p(px(12.))
            .p_0().child(check("autorecover-enabled", enabled, "shell.autorecover.enable", |p| p.enabled = !p.enabled))
            .child(v_flex().gap(px(4.)).child(note("shell.autorecover.minutes")).child(crate::chrome::text_field(&interval_input).unit(text("field.minutes"),px(28.)).spinner("autorecover-interval", crate::chrome::SpinnerSpec::new(1.0, 3).range(1.0, 120.0).integer_only(), cx, |_, _, _, _| {})))
            .child(check("autorecover-keep", keep, "shell.autorecover.keep", |p| p.keep_last_unsaved = !p.keep_last_unsaved))
            .child(
                v_flex()
                    .gap(px(4.))
                    .child(note("shell.autorecover.location"))
                    .child(crate::chrome::text_field(&location_input).full_width().path_picker("autorecover-browse",crate::chrome::PathMode::Folder,&[],cx,|_,_,_,_|{}))
                    .child(crate::chrome::action_button("autorecover-reset").small().w(px(160.)).self_start().label(text("shell.autorecover.reset-location")).on_click(cx.listener(|this, _, window, cx| {
                        let default = default_autorecover_dir().to_string_lossy().into_owned();
                        if let Some(p) = this.autorecover_settings.as_ref() {
                            p.location_input.update(cx, |input, cx| input.set_value(default, window, cx));
                        }
                        cx.notify();
                    }))),
            )
            .child(check("autorecover-disable", disable, "shell.autorecover.disable-file", |p| p.disable_for_this_file = !p.disable_for_this_file))
            .child(crate::chrome::action_button("autorecover-now").w(px(160.)).self_start().label(text("shell.autorecover.save-now")).on_click(cx.listener(|this, _, _, cx| {
                #[cfg(not(target_family = "wasm"))]
                let m = match this.write_autorecover_snapshot() {
                    Ok(path) => format!("{} ({})", text("shell.autorecover.now-done"), path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
                    Err(e) => format!("{}: {e}", text("shell.autorecover.now-failed")),
                };
                #[cfg(target_family = "wasm")]
                let m = text("shell.autorecover.wasm").to_string();
                if let Some(p) = this.autorecover_settings.as_mut() {
                    p.message = m;
                }
                cx.notify();
            })))
            .when(!message.is_empty(), |el| el.child(div().p(px(8.)).rounded_md().bg(cx.theme().accent.opacity(0.1)).text_sm().text_color(cx.theme().accent).child(message)))
            ;
        let panel_terminal_actions = crate::chrome::action_bar()
                    .action(crate::chrome::ActionDefinition::new("autorecover-save", text("shell.autorecover.save"), crate::chrome::ActionButtonKind::Primary).on_click(cx.listener(|this, _, _, cx| this.save_autorecover_settings(cx))))
                    .action(crate::chrome::ActionDefinition::new("autorecover-cancel", text("_shell.cancel"), crate::chrome::ActionButtonKind::Normal).on_click(cx.listener(|this, _, _, cx| {
                        this.autorecover_settings = None;
                        cx.notify();
                    })));
        Some(SidebarPanel::with_footer(text("shell.autorecover.settings-title"), body.into_any_element(), panel_terminal_actions))
    }

    // ---- 未保存のファイルの回復 -----------------------------------------------------------------------------

    /// ファイル > 未保存のファイルの回復…: the panel, with what the AutoRecover folder holds.
    pub fn open_recover_unsaved(&mut self, cx: &mut Context<Self>) {
        let entries = scan_recovered_files(&effective_autorecover_dir(&load_autorecover_config()));
        self.recover_unsaved = Some(RecoverUnsavedPanel { entries, message: String::new() });
        self.autorecover_settings = None;
        self.sidebar_open = true;
        cx.notify();
    }

    /// Open the recovery file `index` of the panel: untitled (saving asks for a name), with the banner.
    pub fn open_recovered_entry(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.recover_unsaved.as_ref().and_then(|p| p.entries.get(index)).cloned() else { return };
        #[cfg(not(target_family = "wasm"))]
        match crate::read_file::read_file(&entry.path) {
            Ok(loaded) => {
                if loaded.jtd_original.is_some() {
                    if let Some(panel) = self.recover_unsaved.as_mut() {
                        panel.message = text("file.jtd-read-only").to_string();
                    }
                    cx.notify();
                    return;
                }
                let name: SharedString = crate::i18n::format("shell.autorecover.recovered-name", &[("file_name", &entry.file_name)]).into();
                self.load(loaded.presentation, name, window, cx);
                self.set_loaded_source(loaded.source);
                self.path = None;
                self.is_recovered = true;
                self.active_autorecover_file = Some(entry.path);
                self.recover_unsaved = None;
                self.set_status(text("shell.autorecover.opened").to_string(), cx);
            }
            Err(err) => {
                if let Some(p) = self.recover_unsaved.as_mut() {
                    p.message = format!("{}: {}", text("shell.autorecover.open-failed"), crate::read_file::readable(&err));
                }
                cx.notify();
            }
        }
        #[cfg(target_family = "wasm")]
        let _ = (entry, window, cx);
    }

    pub(crate) fn delete_recovered_entry(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(path) = self.recover_unsaved.as_ref().and_then(|p| p.entries.get(index)).map(|e| e.path.clone()) {
            #[cfg(not(target_family = "wasm"))]
            let _ = std::fs::remove_file(path);
            #[cfg(target_family = "wasm")]
            let _ = path;
        }
        let entries = scan_recovered_files(&effective_autorecover_dir(&load_autorecover_config()));
        if let Some(p) = self.recover_unsaved.as_mut() {
            p.entries = entries;
            p.message = text("shell.autorecover.deleted").to_string();
        }
        cx.notify();
    }

    pub fn recover_unsaved_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let panel = self.recover_unsaved.as_ref()?;
        let (entries, message) = (panel.entries.clone(), panel.message.clone());
        let body = v_flex()
            .gap(px(12.))
            .p(px(12.))
            .p_0().child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(div().text_sm().font_weight(FontWeight::BOLD).child(format!("{} ({})", text("shell.autorecover.recover-title"), entries.len())))
,
            )
            .when(!message.is_empty(), |el| el.child(div().p(px(8.)).rounded_md().bg(cx.theme().accent.opacity(0.1)).text_sm().text_color(cx.theme().accent).child(message)))
            .when(entries.is_empty(), |el| el.child(div().p(px(16.)).text_sm().text_color(cx.theme().muted_foreground).child(text("shell.autorecover.empty"))))
            .children(entries.iter().enumerate().map(|(idx, entry)| {
                v_flex()
                    .id(("recovered-item", idx))
                    .p(px(8.))
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().border)
                    .gap(px(6.))
                    .child(div().text_sm().font_weight(FontWeight::BOLD).child(entry.file_name.clone()))
                    .child(h_flex().justify_between().text_sm().text_color(cx.theme().muted_foreground).child(entry.modified_str.clone()).child(entry.size_str.clone()))
                    .child(
                        h_flex()
                            .justify_end().w_full()
                            .gap(px(6.))
                            .child(crate::chrome::action_button(("recover-open", idx)).small().label(text("shell.autorecover.open")).on_click(cx.listener(move |this, _, window, cx| this.open_recovered_entry(idx, window, cx))))
                            .child(crate::chrome::destructive_button(("recover-delete", idx),cx).small().label(text("_shell.delete")).on_click(cx.listener(move |this, _, _, cx| this.delete_recovered_entry(idx, cx)))),
                    )
            }));
        let footer = crate::chrome::action_bar()
            .action(crate::chrome::ActionDefinition::new("recover-refresh", text("shell.autorecover.refresh"), crate::chrome::ActionButtonKind::Normal)
                .on_click(cx.listener(|this, _, _, cx| this.open_recover_unsaved(cx))))

            .action(crate::chrome::dialog_cancel_definition(cx));
        Some(SidebarPanel::with_footer(text("shell.autorecover.recover-title"), body.into_any_element(), footer))
    }
}
