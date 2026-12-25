// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/263)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The `xlsx_*_sql_query` tools (GitHub issue #263, stage 2): a SQL query over several files, kept in the workbook and loaded to a sheet. Names follow
//! `docs/rule/commandNamingRule.md` (`xlsx_add_sql_query`, `xlsx_refresh_sql_query`, `xlsx_list_sql_queries`). The files are read only inside the
//! folders the server allows. The tools exist on the desktop builds only (the temporary database is not on the web).
use ibis_doc_model::query::{Query, Source};
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
use ibis_doc_model::query::{self, QColumn, QTable, QType, SqlCheck, SqlData, SqlInput, SqlInputKind};
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
use ibis_doc_model::{CellValue, SheetCommand};
use serde_json::{Value, json};

use crate::catalog::{Access, Tool, document_id, object};
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
use crate::catalog::string;
use crate::error::ToolError;
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
use crate::paths;
use crate::service::{Args, Service};
use crate::tools_xlsx::sheets_of;
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
use crate::tools_xlsx::{sheet_edit, sheet_id};

pub(crate) fn tools() -> Vec<Tool> {
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows", target_os = "linux")), allow(unused_mut))]
    let mut out = vec![Tool {
        name: "xlsx_list_sql_queries",
        description: "The SQL queries of the workbook (made by xlsx_add_sql_query or the screen): name, the sheet they are loaded to, the SQL, the inputs (alias, file name, kind, table) and the checks.",
        access: Access::Read,
        returns_content: false,
        schema: &|| object(&[document_id()], &["document_id"]),
        run: list_sql_queries,
    }];
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    {
        out.push(Tool {
            name: "xlsx_add_sql_query",
            description: "Run one SELECT over 1 to 8 files (csv, tsv, parquet, sqlite, arrow, jsonl, avro, Access mdb and accdb; the files must be inside an allowed folder), load the result to a new sheet, and keep the query in the workbook. Only the files' names are kept. A check (a SELECT giving one number) over its limit stops the load.",
            access: Access::Edit,
            returns_content: false,
            schema: &|| {
                object(
                    &[
                        document_id(),
                        ("name", string("The query's name (also the new sheet's).")),
                        ("sql", string("One SELECT; the inputs' aliases are the table names.")),
                        ("inputs", json!({ "type": "array", "minItems": 1, "maxItems": 8, "items": object(&[("alias", string("The table name in the SQL.")), ("path", string("The file.")), ("table", string("The table of a SQLite or Access file."))], &["alias", "path"]) })),
                        ("checks", json!({ "type": "array", "items": object(&[("name", string("The check's name.")), ("sql", string("A SELECT giving one number.")), ("max", json!({ "type": "integer", "description": "The most it may give." }))], &["name", "sql", "max"]) })),
                    ],
                    &["document_id", "name", "sql", "inputs"],
                )
            },
            run: add_sql_query,
        });
        out.push(Tool {
            name: "xlsx_refresh_sql_query",
            description: "Run a SQL query of the workbook again over the files at `paths` (each input takes the file of its name) and write the result to its sheet. The result says how many rows it had and has now.",
            access: Access::Edit,
            returns_content: false,
            schema: &|| {
                object(
                    &[document_id(), ("name", string("The query's name.")), ("paths", json!({ "type": "array", "items": { "type": "string" }, "description": "The files (inside an allowed folder); one for each input, found by its file name." }))],
                    &["document_id", "name", "paths"],
                )
            },
            run: refresh_sql_query,
        });
    }
    out
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn kind_of(name: &str) -> Result<SqlInputKind, ToolError> {
    SqlInputKind::of_file(name).ok_or_else(|| ToolError::invalid(format!("{name}: not a csv, tsv, parquet, sqlite, arrow, jsonl, avro or Access (mdb, accdb) file")))
}

/// A CSV or TSV file as a table: the first record the headings, numbers as numbers, the rest text, an empty field empty.
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn read_delimited(path: &std::path::Path) -> Result<QTable, ToolError> {
    let bytes = std::fs::read(path).map_err(|e| ToolError::new("file_not_found", format!("{}: {e}", path.display())))?;
    let text = String::from_utf8_lossy(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)).into_owned();
    let delimiter = if path.extension().and_then(|e| e.to_str()).is_some_and(ibis_formats::document_types::is_tsv) { '\t' } else { ',' };
    let records = ibis_formats::csv::parse_with_delimiter(&text, delimiter);
    let mut records = records.into_iter();
    let head = records.next().ok_or_else(|| ToolError::invalid("the file is empty"))?;
    let columns: Vec<QColumn> = head.into_iter().map(|name| QColumn { name, ty: QType::Any }).collect();
    // How a CSV's fields are typed (K0149: the setting).
    let typing = ibis_calc::input::CsvTyping::current();
    let rows = records
        .map(|record| {
            (0..columns.len())
                .map(|i| match record.get(i).map(String::as_str) {
                    None | Some("") => CellValue::Empty,
                    Some(field) => typing.table_value(field),
                })
                .collect()
        })
        .collect();
    Ok(QTable { columns, rows })
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn data_of(input: &SqlInput, path: &std::path::Path) -> Result<SqlData, ToolError> {
    let table = |r: Result<QTable, String>| r.map(SqlData::Table).map_err(|e| ToolError::invalid(format!("{}: {e}", input.name)));
    if let Some(streamed) = query::sql_input_data(input.kind, path, input.table.as_deref()) {
        return Ok(streamed);
    }
    match input.kind {
        SqlInputKind::Csv => Ok(SqlData::Table(read_delimited(path)?)),
        SqlInputKind::Parquet => Ok(SqlData::ParquetFile(path.to_path_buf())),
        SqlInputKind::Sqlite => table(query::read_sqlite_table(path, input.table.as_deref().ok_or_else(|| ToolError::invalid("a SQLite input needs its table"))?)),
        SqlInputKind::ArrowIpc => table(query::read_arrow_ipc(path)),
        SqlInputKind::JsonLines => table(query::read_json_lines(path)),
        SqlInputKind::Avro => table(query::read_avro(path)),
        SqlInputKind::Access => table(query::read_access_table(path, input.table.as_deref().ok_or_else(|| ToolError::invalid("an Access input needs its table"))?)),
    }
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn run(inputs: &[(SqlInput, std::path::PathBuf)], sql: &str, checks: &[SqlCheck]) -> Result<QTable, ToolError> {
    let data = inputs.iter().map(|(input, path)| Ok((input.alias.clone(), data_of(input, path)?))).collect::<Result<Vec<_>, ToolError>>()?;
    let result = query::run_sql_data(&data, sql, checks, None).map_err(ToolError::invalid)?;
    if let Some(over) = result.violations.first() {
        return Err(ToolError::new("check_failed", format!("the check {} gave {} (limit {}); nothing was loaded", over.name, over.value, over.max)));
    }
    Ok(result.table)
}

fn describe(q: &Query) -> Option<Value> {
    let Source::Sql { sql, inputs, checks } = &q.source else { return None };
    Some(json!({
        "name": q.name,
        "sheet": q.output,
        "sql": sql,
        "inputs": inputs.iter().map(|i| json!({ "alias": i.alias, "file": i.name, "kind": i.kind.word(), "table": i.table })).collect::<Vec<_>>(),
        "checks": checks.iter().map(|c| json!({ "name": c.name, "sql": c.sql, "max": c.max })).collect::<Vec<_>>(),
    }))
}

fn list_sql_queries(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let open = service.open_document(args.str_arg("document_id")?)?;
    sheets_of(open)?;
    let queries: Vec<Value> = open.document.presentation().workbook.as_ref().map(|w| w.queries.iter().filter_map(describe).collect()).unwrap_or_default();
    Ok(json!({ "queries": queries }))
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn existing_path(service: &Service, path: &str, kind_name: &str) -> Result<std::path::PathBuf, ToolError> {
    let _ = kind_of(kind_name)?;
    paths::resolve(
        &service.allow_dirs,
        path,
        ibis_formats::document_types::subset_extensions(ibis_formats::document_types::PickerSubset::SqlDataSources),
        true,
    )
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn add_sql_query(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let id = args.str_arg("document_id")?;
    let name = args.str_arg("name")?.trim().to_string();
    if name.is_empty() || name.chars().count() > 31 || name.contains(['\\', '/', '?', '*', '[', ']', ':']) {
        return Err(ToolError::invalid("a query's name is 1 to 31 characters, without \\ / ? * [ ] :"));
    }
    let sql = args.str_arg("sql")?.to_string();
    let mut inputs: Vec<(SqlInput, std::path::PathBuf)> = Vec::new();
    for item in args.get("inputs").and_then(Value::as_array).ok_or_else(|| ToolError::invalid("inputs is a list"))? {
        let alias = item.str_arg("alias")?.to_string();
        let path = item.str_arg("path")?;
        let file = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let real = existing_path(service, path, &file)?;
        let table = item.opt_str("table")?.map(str::to_string);
        inputs.push((SqlInput { alias, name: file.clone(), kind: kind_of(&file)?, table }, real));
    }
    let mut checks = Vec::new();
    for item in args.get("checks").and_then(Value::as_array).into_iter().flatten() {
        let max = item.get("max").and_then(Value::as_i64).ok_or_else(|| ToolError::invalid("a check's max is a whole number"))?;
        checks.push(SqlCheck { name: item.str_arg("name")?.to_string(), sql: item.str_arg("sql")?.to_string(), max });
    }
    let table = run(&inputs, &sql, &checks)?;
    let rows = table.rows.len();
    let open = service.open_document(id)?;
    if open.document.presentation().workbook.as_ref().is_some_and(|w| w.queries.iter().any(|q| q.name.eq_ignore_ascii_case(&name))) {
        return Err(ToolError::invalid(format!("a query named {name} is there already")));
    }
    let (sheet, _) = {
        let first = sheets_of(open)?.first().map(|(_, n, _)| n.clone()).ok_or_else(|| ToolError::invalid("the workbook has no sheet"))?;
        sheet_id(open, &first)?
    };
    let query = Query::new(&name, Source::Sql { sql, inputs: inputs.into_iter().map(|(i, _)| i).collect(), checks });
    sheet_edit(service, id, vec![SheetCommand::LoadQuery { sheet, query, table }], json!({ "query": name, "rows": rows }))
}

/// The rows a query's sheet holds now (without the heading row).
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn rows_now(presentation: &ibis_doc_model::Presentation, q: &Query) -> usize {
    let Some(wb) = presentation.workbook.as_ref() else { return 0 };
    let Some(slide) = q.output.as_ref().and_then(|n| wb.sheet_index(n)).and_then(|i| wb.sheets[i].slide) else { return 0 };
    presentation.slide(slide).and_then(ibis_doc_model::sheet_calc::sheet_of_slide).map_or(0, |s| s.cells.iter().filter(|c| !c.text.is_empty()).map(|c| c.row + 1).max().unwrap_or(0).saturating_sub(1) as usize)
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn refresh_sql_query(service: &mut Service, args: &Value) -> Result<Value, ToolError> {
    let id = args.str_arg("document_id")?;
    let name = args.str_arg("name")?.to_string();
    let mut picked: Vec<(String, std::path::PathBuf)> = Vec::new();
    for p in args.get("paths").and_then(Value::as_array).ok_or_else(|| ToolError::invalid("paths is a list"))? {
        let p = p.as_str().ok_or_else(|| ToolError::invalid("a path is text"))?;
        let file = std::path::Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        picked.push((file.clone(), existing_path(service, p, &file)?));
    }
    let open = service.open_document(args.str_arg("document_id")?)?;
    sheets_of(open)?;
    let (query, before) = {
        let wb = open.document.presentation().workbook.as_ref().ok_or_else(|| ToolError::invalid("not a workbook"))?;
        let q = wb.queries.iter().find(|q| q.name.eq_ignore_ascii_case(&name)).cloned().ok_or_else(|| ToolError::new("not_found", format!("no query named {name}")))?;
        let before = rows_now(open.document.presentation(), &q);
        (q, before)
    };
    let Source::Sql { sql, inputs, checks } = query.source.clone() else { return Err(ToolError::invalid(format!("{name} is not a SQL query"))) };
    let found = query::match_files(&inputs, &picked);
    let mut ready = Vec::new();
    for (input, path) in inputs.iter().zip(found) {
        let path = path.ok_or_else(|| ToolError::invalid(format!("no file named {} (the input {}) in paths", input.name, input.alias)))?;
        ready.push((input.clone(), path));
    }
    let table = run(&ready, &sql, &checks)?;
    let after = table.rows.len();
    let sheet = {
        let open = service.open_document(id)?;
        let first = sheets_of(open)?.first().map(|(_, n, _)| n.clone()).ok_or_else(|| ToolError::invalid("the workbook has no sheet"))?;
        sheet_id(open, &first)?.0
    };
    sheet_edit(service, id, vec![SheetCommand::LoadQuery { sheet, query, table }], json!({ "query": name, "rows_before": before, "rows_after": after }))
}

#[cfg(all(test, any(target_os = "macos", target_os = "windows", target_os = "linux")))]
mod k0149_tests {
    use super::*;

    /// K0149 T10 (the MCP's SQL tool): a CSV read as a table follows the setting: off, a number is the text; on, a number is a number.
    #[test]
    fn a_csv_input_follows_the_csv_setting() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests/k0149-sql");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.csv");
        std::fs::write(&path, "a,b\n007,x\n1.5,\n").unwrap();
        let read = |on: bool| ibis_calc::input::with_csv_excel_compat(on, || read_delimited(&path).unwrap().rows);
        let off = read(false);
        assert_eq!(off[0], [CellValue::Text("007".into()), CellValue::Text("x".into())]);
        assert_eq!(off[1], [CellValue::Text("1.5".into()), CellValue::Empty]);
        let on = read(true);
        assert_eq!(on[0][0], CellValue::Number(7.0));
        assert_eq!(on[1][0], CellValue::Number(1.5));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
