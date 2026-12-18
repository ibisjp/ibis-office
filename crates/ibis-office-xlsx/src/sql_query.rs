// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/263)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! データ > データの取得 > 複数のファイルを SQL で集計…: the inputs (files), the SQL and an optional check are asked in a panel; the run copies
//! the inputs to a temporary database, runs the SELECT, and the result opens in the クエリ エディター (閉じて読み込む puts it on the sheet). The
//! definition (file names, SQL, check) is kept in the query; 更新 asks for the files again by their names (the folder is never stored).
//! GitHub issue #263 (the idea follows masanork's fork).
#[cfg_attr(target_family = "wasm", allow(unused_imports))] // Only the desktop build uses it.
use std::path::PathBuf;

/// Where an input's data is in this session: a file (desktop) or the bytes the browser read (the browser has no paths).
#[cfg(not(target_family = "wasm"))]
type Located = PathBuf;
#[cfg(target_family = "wasm")]
type Located = std::sync::Arc<Vec<u8>>;

use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::component::v_flex;
use gpui_kit::*;
use ibis_doc_model::query::{self, QTable, Query, SqlCheck, SqlInput, SqlInputKind, Source};

use crate::ext::*;
use crate::shell::chrome::SidebarPanel;
use crate::shell::editor::BaseEditor;
use crate::shell::i18n::text;

/// An input being set: what is stored, the file when it is known in this session, and the table name's field.
pub(crate) struct SqlPanelInput {
    pub(crate) input: SqlInput,
    pub(crate) path: Option<Located>,
    pub(crate) alias: Entity<InputState>,
}

pub(crate) struct SqlQueryPanel {
    pub(crate) inputs: Vec<SqlPanelInput>,
    pub(crate) sql: Entity<TextareaState>,
    pub(crate) check_sql: Entity<TextareaState>,
    pub(crate) check_max: Entity<InputState>,
    pub(crate) message: String,
    /// The query being edited, if any.
    pub(crate) existing: Option<Query>,
}

#[cfg(not(target_family = "wasm"))]
/// Reads one input as a table.
fn read_input(input: &SqlInput, path: &std::path::Path) -> Result<QTable, String> {
    match input.kind {
        SqlInputKind::Csv => crate::import_delimited::read_delimited_query(path, "_shell.auto", None, 1, true),
        SqlInputKind::Parquet => query::read_parquet(path),
        SqlInputKind::Sqlite => query::read_sqlite_table(path, input.table.as_deref().ok_or("The SQLite table is not chosen")?),
        SqlInputKind::ArrowIpc => query::read_arrow_ipc(path),
        SqlInputKind::JsonLines => query::read_json_lines(path),
        SqlInputKind::Avro => query::read_avro(path),
        SqlInputKind::Access => query::read_access_table(path, input.table.as_deref().ok_or("The Access table is not chosen")?),
    }
}

#[cfg(not(target_family = "wasm"))]
/// Runs the inputs through the SQL: the result table, or the reason it cannot be loaded (a check that is over its limit stops it).
fn run_inputs(inputs: &[(SqlInput, PathBuf)], sql: &str, checks: &[SqlCheck]) -> Result<QTable, String> {
    let mut data = Vec::with_capacity(inputs.len());
    for (input, path) in inputs {
        // A file that can be read row by row (Parquet, SQLite, JSON Lines, Avro, a CSV over 64 MiB) is copied to the temporary database that way;
        // the others are read into a table first.
        let one = match query::sql_input_data(input.kind, path, input.table.as_deref()) {
            Some(streamed) => streamed,
            None => query::SqlData::Table(read_input(input, path).map_err(|error| format!("{}: {error}", input.name))?),
        };
        data.push((input.alias.clone(), one));
    }
    let run = query::run_sql_data(&data, sql, checks, None)?;
    if let Some(over) = run.violations.first() {
        return Err(crate::shell::i18n::format("query.sql-check-over", &[("name", &over.name), ("value", &over.value.to_string()), ("max", &over.max.to_string())]));
    }
    Ok(run.table)
}

/// The browser version reads a CSV or TSV (UTF-8, UTF-16 or Shift_JIS, as the text import does) from the bytes the browser gave; the other kinds need files.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
fn read_input_bytes(input: &SqlInput, data: &[u8]) -> Result<QTable, String> {
    use ibis_doc_model::query::{QColumn, QType};
    use ibis_doc_model::CellValue;
    if input.kind != SqlInputKind::Csv {
        return Err(text("query.sql-web-csv-only").to_string());
    }
    let text_data = ibis_formats::csv::decode(data).map_err(|error| error.to_string())?;
    let delimiter = if ibis_formats::document_types::name_has_ext(&input.name, ibis_formats::document_types::EXT_TSV) { '\t' } else { ',' };
    let mut records = ibis_formats::csv::parse_with_delimiter(&text_data, delimiter).into_iter();
    let head = records.next().ok_or("The file is empty")?;
    if head.is_empty() || head.len() > 16_384 {
        return Err("The file has no columns or too many".into());
    }
    let columns: Vec<QColumn> = head.into_iter().map(|name| QColumn { name, ty: QType::Any }).collect();
    // How a CSV's fields are typed (K0149: the setting).
    let typing = ibis_calc::input::CsvTyping::current();
    let rows = records
        .map(|record| {
            (0..columns.len())
                .map(|i| match record.get(i).map(String::as_str) {
                    None | Some("") => CellValue::Empty,
                    Some(field) => super::sql_query_data::csv_field_value(field, typing),
                })
                .collect()
        })
        .collect();
    Ok(QTable { columns, rows })
}

/// Runs the inputs (their bytes) through the SQL on a database in memory (the browser has no temporary folder; the limits are those of `run_sql_in_memory`).
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
// limit-ok: sized by the text, list or cells already held, not by a number read from a file
fn run_inputs_in_memory(inputs: &[(SqlInput, std::sync::Arc<Vec<u8>>)], sql: &str, checks: &[SqlCheck]) -> Result<QTable, String> {
    let mut tables = Vec::with_capacity(inputs.len());
    for (input, data) in inputs {
        tables.push((input.alias.clone(), read_input_bytes(input, data).map_err(|error| format!("{}: {error}", input.name))?));
    }
    let run = query::run_sql_in_memory(&tables, sql, checks, None)?;
    if let Some(over) = run.violations.first() {
        return Err(crate::shell::i18n::format("query.sql-check-over", &[("name", &over.name), ("value", &over.value.to_string()), ("max", &over.max.to_string())]));
    }
    Ok(run.table)
}

#[cfg(target_family = "wasm")]
fn run_inputs(inputs: &[(SqlInput, Located)], sql: &str, checks: &[SqlCheck]) -> Result<QTable, String> {
    run_inputs_in_memory(inputs, sql, checks)
}

#[cfg(not(target_family = "wasm"))]
fn sql_data_filters() -> Vec<gpui_kit::PathFilter> {
    crate::shell::open_filters::subset_filters(
        "file.open-filter.subset.sql-data",
        ibis_formats::document_types::PickerSubset::SqlDataSources,
    )
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux", target_family = "wasm"))]
#[ibis_office_macros::editor_ext(SqlQueryExt)]
impl BaseEditor {
    /// The panel, new or on the SQL query `existing`.
    pub(crate) fn open_sql_query_panel(&mut self, existing: Option<Query>, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_cell_edit(cx);
        let (sql, inputs, checks) = match existing.as_ref().map(|q| &q.source) {
            Some(Source::Sql { sql, inputs, checks }) => (sql.clone(), inputs.clone(), checks.clone()),
            _ => (String::new(), Vec::new(), Vec::new()),
        };
        let sql_state = cx.new(|cx| {
            let mut s = TextareaState::new(window, cx);
            s.set_value(sql, window, cx);
            s
        });
        let check = checks.first().cloned();
        let check_sql = cx.new(|cx| {
            let mut s = TextareaState::new(window, cx);
            s.set_value(check.as_ref().map(|c| c.sql.clone()).unwrap_or_default(), window, cx);
            s
        });
        let check_max = crate::shell::chrome::ShownNumber::one(check.as_ref().map_or(0, |c| c.max), 1.0, crate::shell::chrome::SpinnerSpec::new(1.0, 0)).input(window, cx);
        let inputs = inputs
            .into_iter()
            .map(|input| {
                let alias = input.alias.clone();
                SqlPanelInput { alias: crate::shell::chrome::ShownText::name_input(alias, window, cx), input, path: None }
            })
            .collect();
        let panel = SqlQueryPanel { inputs, sql: sql_state, check_sql, check_max, message: String::new(), existing };
        let state = self.wb_mut();
        state.close_settings();
        state.panels.sql_query = Some(panel);
        self.sidebar_open = true;
        cx.notify();
    }

    fn sql_panel_message(&mut self, message: String, cx: &mut Context<Self>) {
        if let Some(p) = self.wb_mut().panels.sql_query.as_mut() {
            p.message = message;
        }
        cx.notify();
    }

    #[cfg(not(target_family = "wasm"))]
    /// 「ファイルを追加」: the files are added as inputs (a SQLite file gives one input per table).
    fn add_sql_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(gpui_kit::PathPromptOptions { files: true, directories: false, filters: sql_data_filters(), multiple: true, prompt: None });
        let document_id = self.file_id;
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            this.update_in(cx, |this, window, cx| {
                if this.file_id != document_id {
                    return;
                }
                this.add_sql_input_files(paths, window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// 「ファイルを追加」 in the browser: one file a time, as the browser gives it (the bytes).
    #[cfg(target_family = "wasm")]
    fn add_sql_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let document_id = self.file_id;
        cx.spawn_in(window, async move |this, cx| {
            let Ok(files) = crate::web::pick_files(&ibis_formats::document_types::web_accept_for_subset(ibis_formats::document_types::PickerSubset::DelimitedText)).await else { return };
            this.update_in(cx, |this, window, cx| {
                if this.file_id == document_id {
                    for (name, data) in files {
                        this.add_sql_input_bytes(name, data, window, cx);
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    #[cfg(target_family = "wasm")]
    fn add_sql_input_bytes(&mut self, name: String, data: Vec<u8>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(kind) = SqlInputKind::of_file(&name) else {
            return self.sql_panel_message(crate::shell::i18n::format("query.sql-unknown-file", &[("name", &name)]), cx);
        };
        if kind != SqlInputKind::Csv {
            return self.sql_panel_message(text("query.sql-web-csv-only").to_string(), cx);
        }
        let Some(panel) = self.sheet_state().and_then(|s| s.panels.sql_query.as_ref()) else { return };
        if panel.inputs.len() >= query::MAX_INPUTS {
            return self.sql_panel_message(crate::shell::i18n::plural("query.sql-too-many", Some(query::MAX_INPUTS as u64), &[("max", &query::MAX_INPUTS.to_string())]), cx);
        }
        let taken: Vec<String> = panel.inputs.iter().map(|i| i.alias.read(cx).value().to_string()).collect();
        let alias = query::alias_for_file(&name, &taken);
        let input = SqlInput { alias: alias.clone(), name, kind, table: None };
        let item = SqlPanelInput { alias: crate::shell::chrome::ShownText::name_input(alias, window, cx), input, path: Some(std::sync::Arc::new(data)) };
        if let Some(p) = self.wb_mut().panels.sql_query.as_mut() {
            p.inputs.push(item);
            p.message = String::new();
        }
        cx.notify();
    }

    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn add_sql_input_files(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let mut added: Vec<(SqlInput, PathBuf)> = Vec::new();
        let mut message = String::new();
        let taken = |panel: &SqlQueryPanel, added: &[(SqlInput, PathBuf)], cx: &App| -> Vec<String> {
            panel.inputs.iter().map(|i| i.alias.read(cx).value().to_string()).chain(added.iter().map(|(i, _)| i.alias.clone())).collect()
        };
        for path in paths {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let Some(kind) = SqlInputKind::of_file(&name) else {
                message = crate::shell::i18n::format("query.sql-unknown-file", &[("name", &name)]);
                continue;
            };
            let tables: Vec<Option<String>> = if matches!(kind, SqlInputKind::Sqlite | SqlInputKind::Access) {
                match if kind == SqlInputKind::Access { query::access_tables(&path) } else { query::sqlite_tables(&path) } {
                    Ok(tables) if !tables.is_empty() => tables.into_iter().map(Some).collect(),
                    Ok(_) => {
                        message = text("query.sqlite-no-tables").to_string();
                        continue;
                    }
                    Err(error) => {
                        message = error;
                        continue;
                    }
                }
            } else {
                vec![None]
            };
            for table in tables {
                let Some(panel) = self.sheet_state().and_then(|s| s.panels.sql_query.as_ref()) else { return };
                if panel.inputs.len() + added.len() >= query::MAX_INPUTS {
                    message = crate::shell::i18n::plural("query.sql-too-many", Some(query::MAX_INPUTS as u64), &[("max", &query::MAX_INPUTS.to_string())]);
                    break;
                }
                let basis = match &table {
                    Some(table) => format!("{name}.{table}.x"),
                    None => name.clone(),
                };
                let alias = query::alias_for_file(&basis, &taken(panel, &added, cx));
                added.push((SqlInput { alias, name: name.clone(), kind, table }, path.clone()));
            }
        }
        let items: Vec<SqlPanelInput> = added
            .into_iter()
            .map(|(input, path)| {
                let alias = input.alias.clone();
                SqlPanelInput { alias: crate::shell::chrome::ShownText::name_input(alias, window, cx), input, path: Some(path) }
            })
            .collect();
        if let Some(p) = self.wb_mut().panels.sql_query.as_mut() {
            p.inputs.extend(items);
            p.message = message;
        }
        cx.notify();
    }

    /// 実行: the definition from the panel, the files asked for when they are not known yet, then the run.
    pub(crate) fn run_sql_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.sheet_state().and_then(|s| s.panels.sql_query.as_ref()) else { return };
        let sql = p.sql.read(cx).value().to_string();
        let check_sql = p.check_sql.read(cx).value().trim().to_string();
        let check_max = p.check_max.read(cx).value().trim().to_string();
        if p.inputs.is_empty() {
            return self.sql_panel_message(text("query.sql-no-inputs").to_string(), cx);
        }
        let mut inputs = Vec::new();
        for item in &p.inputs {
            let alias = item.alias.read(cx).value().trim().to_string();
            if !query::valid_alias(&alias) {
                return self.sql_panel_message(crate::shell::i18n::format("query.sql-bad-alias", &[("alias", &alias)]), cx);
            }
            if inputs.iter().any(|(i, _): &(SqlInput, Option<Located>)| i.alias.eq_ignore_ascii_case(&alias)) {
                return self.sql_panel_message(crate::shell::i18n::format("query.sql-alias-twice", &[("alias", &alias)]), cx);
            }
            inputs.push((SqlInput { alias, ..item.input.clone() }, item.path.clone()));
        }
        if let Err(error) = query::validate_select(&sql) {
            return self.sql_panel_message(error, cx);
        }
        let mut checks = Vec::new();
        if !check_sql.is_empty() {
            let crate::shell::chrome::Typed::Value(max) = crate::shell::chrome::ShownNumber::one(0, 1.0, crate::shell::chrome::SpinnerSpec::new(1.0, 0)).resolve(&check_max) else {
                return self.sql_panel_message(text("query.sql-bad-max").to_string(), cx);
            };
            if let Err(error) = query::validate_select(&check_sql) {
                return self.sql_panel_message(error, cx);
            }
            checks.push(SqlCheck { name: "check".into(), sql: check_sql, max: max as i64 });
        }
        let existing = p.existing.clone();
        self.start_sql_run(inputs, sql, checks, existing, false, true, window, cx);
    }

    /// The query's 更新 (also from the クエリと接続 list): the files are asked for by name.
    pub(crate) fn refresh_sql_query(&mut self, query: Query, window: &mut Window, cx: &mut Context<Self>) {
        let Source::Sql { sql, inputs, checks } = query.source.clone() else { return };
        let inputs = inputs.into_iter().map(|input| (input, None)).collect();
        self.start_sql_run(inputs, sql, checks, Some(query), true, false, window, cx);
    }

    /// Asks for the files that are not known, then reads, runs and gives the table to the query editor (or the refresh).
    #[allow(clippy::too_many_arguments)]
    fn start_sql_run(&mut self, inputs: Vec<(SqlInput, Option<Located>)>, sql: String, checks: Vec<SqlCheck>, existing: Option<Query>, refresh: bool, from_panel: bool, window: &mut Window, cx: &mut Context<Self>) {
        let document_id = self.file_id;
        let missing = inputs.iter().any(|(_, path)| path.is_none());
        #[cfg(not(target_family = "wasm"))]
        let picked = missing.then(|| cx.prompt_for_paths(gpui_kit::PathPromptOptions { files: true, directories: false, filters: sql_data_filters(), multiple: true, prompt: None }));
        #[cfg(target_family = "wasm")]
        let _ = missing;
        cx.spawn_in(window, async move |this, cx| {
            let mut inputs = inputs;
            // In the browser the files are asked for once, several at a time, and each input takes the file of its name (as on the desktop).
            #[cfg(target_family = "wasm")]
            if inputs.iter().any(|(_, data)| data.is_none()) {
                let Ok(files) = crate::web::pick_files(&ibis_formats::document_types::web_accept_for_subset(ibis_formats::document_types::PickerSubset::DelimitedText)).await else { return };
                if files.is_empty() {
                    return;
                }
                for (input, data) in inputs.iter_mut() {
                    if data.is_none() {
                        *data = files.iter().find(|(name, _)| name.eq_ignore_ascii_case(&input.name)).map(|(_, bytes)| std::sync::Arc::new(bytes.clone()));
                    }
                }
                if let Some((input, _)) = inputs.iter().find(|(_, data)| data.is_none()) {
                    let message = crate::shell::i18n::format("query.sql-file-missing", &[("name", &input.name), ("alias", &input.alias)]);
                    this.update_in(cx, |this, _, cx| if this.file_id == document_id {
                        if from_panel { this.sql_panel_message(message, cx) } else { this.set_status(message, cx) }
                    }).ok();
                    return;
                }
            }
            #[cfg(not(target_family = "wasm"))]
            if let Some(picked) = picked {
                let Ok(Ok(Some(paths))) = picked.await else { return };
                let named: Vec<(String, PathBuf)> = paths.into_iter().map(|p| (p.file_name().unwrap_or_default().to_string_lossy().into_owned(), p)).collect();
                let wanted: Vec<SqlInput> = inputs.iter().map(|(i, _)| i.clone()).collect();
                let found = query::match_files(&wanted, &named);
                for ((_, path), found) in inputs.iter_mut().zip(found) {
                    if path.is_none() {
                        *path = found;
                    }
                }
                if let Some((input, _)) = inputs.iter().find(|(_, path)| path.is_none()) {
                    let message = crate::shell::i18n::format("query.sql-file-missing", &[("name", &input.name), ("alias", &input.alias)]);
                    this.update_in(cx, |this, _, cx| if this.file_id == document_id {
                        if from_panel { this.sql_panel_message(message, cx) } else { this.set_status(message, cx) }
                    }).ok();
                    return;
                }
            }
            let ready: Vec<(SqlInput, Located)> = inputs.into_iter().filter_map(|(i, p)| p.map(|p| (i, p))).collect();
            let definition = Source::Sql { sql: sql.clone(), inputs: ready.iter().map(|(i, _)| i.clone()).collect(), checks: checks.clone() };
            let result = cx.background_executor().spawn(async move { run_inputs(&ready, &sql, &checks) }).await;
            this.update_in(cx, |this, window, cx| {
                if this.file_id != document_id {
                    return;
                }
                match result {
                    Err(error) if from_panel => this.sql_panel_message(error, cx),
                    result => {
                        if from_panel {
                            this.wb_mut().panels.sql_query = None;
                            this.close_dialog(window, cx);
                        }
                        this.finish_external_query(definition, result, existing, refresh, window, cx);
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    #[cfg(not(target_family = "wasm"))]
    /// データ > SQL のクエリをすべて更新: every SQL query of the book (at most 12) over the files picked once (each input takes the file of its name);
    /// a query whose files are missing, or whose check is over its limit, is left as it was and named in the message.
    pub(crate) fn refresh_all_sql_queries(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        const MAX_QUERIES: usize = 12;
        self.commit_cell_edit(cx);
        let queries: Vec<Query> = self.presentation().workbook.as_ref().map(|w| w.queries.iter().filter(|q| matches!(q.source, Source::Sql { .. })).take(MAX_QUERIES).cloned().collect()).unwrap_or_default();
        if queries.is_empty() {
            return self.set_status(text("query.sql-none").to_string(), cx);
        }
        let picked = cx.prompt_for_paths(gpui_kit::PathPromptOptions { files: true, directories: false, filters: sql_data_filters(), multiple: true, prompt: None });
        let document_id = self.file_id;
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let named: Vec<(String, PathBuf)> = paths.into_iter().map(|p| (p.file_name().unwrap_or_default().to_string_lossy().into_owned(), p)).collect();
            let results = cx
                .background_executor()
                .spawn({
                    let queries = queries.clone();
                    async move {
                        queries
                            .into_iter()
                            .map(|q| {
                                let Source::Sql { sql, inputs, checks } = &q.source else { return (q.clone(), Err(String::new())) };
                                let found = query::match_files(inputs, &named);
                                let ready: Result<Vec<(SqlInput, PathBuf)>, String> = inputs
                                    .iter()
                                    .zip(found)
                                    .map(|(input, path)| path.map(|p| (input.clone(), p)).ok_or_else(|| crate::shell::i18n::format("query.sql-file-missing", &[("name", &input.name), ("alias", &input.alias)])))
                                    .collect();
                                let result = ready.and_then(|ready| run_inputs(&ready, sql, checks));
                                (q, result)
                            })
                            .collect::<Vec<_>>()
                    }
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                if this.file_id != document_id {
                    return;
                }
                let (mut done, mut failed) = (Vec::new(), Vec::new());
                for (q, result) in results {
                    let definition = q.source.clone();
                    match result {
                        Ok(table) => {
                            this.finish_external_query(definition, Ok(table), Some(q.clone()), true, window, cx);
                            done.push(q.name.clone());
                        }
                        Err(error) => failed.push(format!("{}: {error}", q.name)),
                    }
                }
                let summary = crate::shell::i18n::format("query.sql-refreshed-all", &[("done", &done.len()), ("failed", &failed.len())]);
                this.set_status(if failed.is_empty() { summary } else { format!("{summary} {}", failed.join(" / ")) }, cx);
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn sql_query_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        use crate::shell::chrome::{ActionButtonKind, ActionDefinition, action_bar};
        let p = self.sheet_state()?.panels.sql_query.as_ref()?;
        let heading = |key: &str| div().text_sm().font_weight(FontWeight::BOLD).child(text(key));
        let mut body = v_flex().gap_2().p_0();
        body = body.child(heading("query.sql-inputs"));
        if p.inputs.is_empty() {
            body = body.child(div().text_sm().child(text("query.sql-no-inputs")));
        }
        for (index, item) in p.inputs.iter().enumerate() {
            let label = match &item.input.table {
                Some(table) => format!("{} · {table}", item.input.name),
                None => item.input.name.clone(),
            };
            body = body.child(
                v_flex()
                    .gap_1()
                    .child(div().text_sm().child(SharedString::from(label)))
                    .child(
                        div().flex().items_center().gap_1()
                            // ui-row-ok: the table name of an input file of the list, beside its 削除 button (an item of the list of inputs)
                            .child(div().flex_1().child(crate::shell::chrome::text_field(&item.alias).full_width()))
                            .child(
                                crate::shell::chrome::action_button(("sql-input-remove", index))
                                    .label(text("_shell.delete"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(p) = this.wb_mut().panels.sql_query.as_mut() {
                                            if index < p.inputs.len() {
                                                p.inputs.remove(index);
                                            }
                                        }
                                        cx.notify();
                                    })),
                            ),
                    ),
            );
        }
        body = body.child(
            action_bar().action(
                ActionDefinition::new("sql-input-add", "", ActionButtonKind::Normal)
                    .label(text("query.sql-add-file"))
                    .disabled(p.inputs.len() >= query::MAX_INPUTS)
                    .on_click(cx.listener(|this, _, window, cx| this.add_sql_inputs(window, cx))),
            ),
        );
        body = body.child(heading("query.sql-sql")).child(div().min_h(px(120.)).child(crate::shell::chrome::text_area_field(&p.sql).tab_indents()));
        body = body.child(heading("query.sql-check")).child(div().text_sm().child(text("query.sql-check-note")));
        body = body.child(div().min_h(px(60.)).child(crate::shell::chrome::text_area_field(&p.check_sql).tab_indents()));
        body = body.child(crate::shell::chrome::text_field_row(text("query.sql-check-max"), crate::shell::chrome::text_field(&p.check_max)));
        if !p.message.is_empty() {
            body = body.children(crate::shell::chrome::panel_message(&p.message));
        }
        let actions = action_bar()
            .action(
                ActionDefinition::new("sql-run", "", ActionButtonKind::Primary)
                    .label(text("query.sql-run"))
                    .on_click(cx.listener(|this, _, window, cx| this.run_sql_panel(window, cx))),
            )
            .action(crate::shell::chrome::dialog_cancel_definition(cx));
        Some(SidebarPanel::with_footer(text("xlsx.query-from-sql"), body.into_any_element(), actions))
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: GPUI's `test` attribute would shadow the standard one.
    use super::{run_inputs_in_memory, SqlCheck, SqlInput, SqlInputKind};
    use ibis_doc_model::CellValue;
    use std::sync::Arc;

    fn input(alias: &str, name: &str, kind: SqlInputKind) -> SqlInput {
        SqlInput { alias: alias.into(), name: name.into(), kind, table: None }
    }

    /// GitHub issue #263, the browser version: the bytes of two CSV files (what the browser's file picker gives) are joined and grouped on a database in memory, as the run in
    /// Chrome did (East 150.5, West 10), refreshed over changed bytes, and what is not a CSV, over the limit or not a SELECT is refused.
    #[test]
    fn csv_bytes_are_joined_and_grouped_in_memory() {
        let orders = Arc::new(b"id,store_id,amount
1,1,100
2,1,50.5
3,2,10
4,9,
".to_vec());
        let stores = Arc::new("id,region
1,East
2,West
".as_bytes().to_vec());
        let sql = "SELECT s.region AS region, SUM(o.amount) AS total FROM orders o JOIN stores s ON o.store_id = s.id GROUP BY s.region ORDER BY s.region";
        let inputs = vec![(input("orders", "orders.csv", SqlInputKind::Csv), orders), (input("stores", "stores.csv", SqlInputKind::Csv), stores.clone())];
        let table = run_inputs_in_memory(&inputs, sql, &[]).unwrap();
        assert_eq!(table.rows, vec![vec![CellValue::Text("East".into()), CellValue::Number(150.5)], vec![CellValue::Text("West".into()), CellValue::Number(10.0)]]);
        // The refresh: one amount changes.
        let changed = Arc::new(b"id,store_id,amount
1,1,200
2,1,50.5
3,2,10
4,9,
".to_vec());
        let inputs = vec![(input("orders", "orders.csv", SqlInputKind::Csv), changed), (input("stores", "stores.csv", SqlInputKind::Csv), stores.clone())];
        assert_eq!(run_inputs_in_memory(&inputs, sql, &[]).unwrap().rows[0][1], CellValue::Number(250.5));
        // A check over its limit stops it; a tab separated file and a Shift_JIS one read.
        let check = SqlCheck { name: "check".into(), sql: "SELECT COUNT(*) FROM orders o LEFT JOIN stores s ON o.store_id = s.id WHERE s.id IS NULL".into(), max: 0 };
        assert!(run_inputs_in_memory(&inputs, sql, &[check]).is_err());
        let tsv = Arc::new(b"a	b
1	2
".to_vec());
        let one = vec![(input("t", "t.tsv", SqlInputKind::Csv), tsv)];
        assert_eq!(run_inputs_in_memory(&one, "SELECT a + b AS s FROM t", &[]).unwrap().rows[0][0], CellValue::Number(3.0));
        // "name", a line break, the Shift_JIS bytes of the hiragana a (0x82 0xA0), a line break.
        let sjis = Arc::new(vec![110u8, 97, 109, 101, 10, 0x82, 0xa0, 10]);
        let one = vec![(input("t", "t.csv", SqlInputKind::Csv), sjis)];
        assert_eq!(run_inputs_in_memory(&one, "SELECT name FROM t", &[]).unwrap().rows[0][0], CellValue::Text("あ".into()));
        // Refused: a kind the browser cannot read, a statement that is not a SELECT.
        let parquet = vec![(input("t", "t.parquet", SqlInputKind::Parquet), Arc::new(Vec::new()))];
        assert!(run_inputs_in_memory(&parquet, "SELECT 1 FROM t", &[]).is_err());
        assert!(run_inputs_in_memory(&inputs, "DELETE FROM orders", &[]).is_err());
    }

    /// K0149 T10 (the browser's SQL panel): the CSV bytes a table is made of are typed as the setting says: off, `007` stays the text `007`; on, a number is a number; an empty field is empty.
    #[test]
    fn a_csv_of_the_panel_follows_the_csv_setting() {
        let table = |on: bool| ibis_calc::input::with_csv_excel_compat(on, || super::read_input_bytes(&input("t", "t.csv", SqlInputKind::Csv), b"a,b\n007,x\n1.5,\n").unwrap());
        let off = table(false);
        assert_eq!(off.rows[0], [CellValue::Text("007".into()), CellValue::Text("x".into())]);
        assert_eq!(off.rows[1], [CellValue::Text("1.5".into()), CellValue::Empty]);
        let on = table(true);
        assert_eq!(on.rows[0][0], CellValue::Number(7.0));
        assert_eq!(on.rows[1][0], CellValue::Number(1.5));
    }
}
