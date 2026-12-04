// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/263)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A query written in SQL over several inputs (GitHub issue #263). The inputs (tables read from CSV, Parquet, SQLite, Arrow IPC, JSON Lines and
//! Avro files) are copied to a temporary database (a file in a temporary folder that is removed when the run ends), a single `SELECT` runs on
//! it, and the rows come back as a table. The idea (the temporary database, the check that only one `SELECT` runs) follows masanork's fork;
//! the storage of the definition and the names follow this program.
use super::sql_def::{SqlCheck, valid_alias, MAX_SQL_BYTES, MAX_INPUTS};
#[cfg(not(target_family = "wasm"))]
use super::sql_def::SqlInputKind;
#[cfg(not(target_family = "wasm"))]
use super::RowEvent;
use super::{QColumn, QTable, QType};
use crate::CellValue;
use std::sync::Arc;
#[cfg(not(target_family = "wasm"))]
use turso_core::PlatformIO;
use turso_core::{Connection, Database, Numeric, OpenFlags, OpenOptions, SqliteDialect, ValueRef};

const MAX_ROWS: usize = 1_048_575;
const MAX_TEXT_BYTES: usize = 128 * 1024 * 1024;
const BATCH_ROWS: usize = 200;
#[cfg(not(target_family = "wasm"))]
/// The prefix of the temporary folders (old ones left by a crash are removed by `clean_temporary_databases`).
pub const TEMP_PREFIX: &str = "ibis-datasets-";

/// A check that did not hold.
#[derive(Clone, Debug, PartialEq)]
pub struct CheckResult {
    pub name: String,
    pub value: f64,
    pub max: i64,
}

/// The result of a run: the table and the checks that were over their limit.
#[derive(Debug)]
pub struct SqlRun {
    pub table: QTable,
    pub violations: Vec<CheckResult>,
}

/// Checks that `sql` is one `SELECT` (a `WITH` included) and nothing that reaches outside the temporary database.
pub fn validate_select(sql: &str) -> Result<(), String> {
    use turso_parser::ast::{Cmd, Stmt};
    if sql.trim().is_empty() {
        return Err("Write a SELECT statement".into());
    }
    if sql.len() > MAX_SQL_BYTES {
        return Err("The SQL is longer than 16 KiB".into());
    }
    let mut commands = turso_parser::parser::Parser::new(sql.as_bytes());
    let first = commands.next().ok_or("Write a SELECT statement")?.map_err(|error| error.to_string())?;
    match first {
        Cmd::Stmt(Stmt::Select(_)) => {}
        _ => return Err("Only a SELECT statement can run".into()),
    }
    if commands.next().is_some() {
        return Err("Only one SELECT statement can run".into());
    }
    // Functions that read or write files or load code: refused by name wherever the engine has them.
    let lower = sql.to_ascii_lowercase();
    for name in ["readfile", "writefile", "load_extension", "fsdir", "edit"] {
        let mut from = 0;
        while let Some(at) = lower[from..].find(name) {
            let start = from + at;
            let end = start + name.len();
            let before = lower[..start].chars().next_back().is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
            let after = lower[end..].trim_start().starts_with('(');
            if before && after {
                return Err(format!("The function {name} cannot be used"));
            }
            from = end;
        }
    }
    Ok(())
}

fn quote_identifier(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn sql_type(ty: QType) -> &'static str {
    match ty {
        QType::Whole | QType::Int32 | QType::Logical => "INTEGER",
        QType::Decimal | QType::Currency | QType::Percentage | QType::Date | QType::DateTime | QType::DateTimeZone | QType::Time | QType::Duration => "REAL",
        QType::Text => "TEXT",
        QType::Any => "",
    }
}

/// For the tests of `access_source` (the blob literal).
#[cfg(test)]
pub(super) fn literal_for_tests(value: &CellValue, ty: QType, out: &mut String) {
    literal(value, ty, out)
}

fn literal(value: &CellValue, ty: QType, out: &mut String) {
    match value {
        CellValue::Empty => out.push_str("NULL"),
        CellValue::Number(n) if n.is_finite() => {
            if matches!(ty, QType::Whole | QType::Int32) && n.fract() == 0.0 && n.abs() < 9.0e15 {
                out.push_str(&format!("{}", *n as i64));
            } else {
                out.push_str(&format!("{n:?}"));
            }
        }
        CellValue::Number(_) => out.push_str("NULL"),
        CellValue::Bool(b) => out.push_str(if *b { "1" } else { "0" }),
        // An Access binary value, as `access_source` gives it (a NUL, X and the bytes in hex), is a blob literal.
        CellValue::Text(t) if t.starts_with("\0X") && t[2..].bytes().all(|b| b.is_ascii_hexdigit()) => {
            out.push_str("X'");
            out.push_str(&t[2..]);
            out.push('\'');
        }
        CellValue::Text(t) => {
            out.push('\'');
            out.push_str(&t.replace('\'', "''").replace('\0', ""));
            out.push('\'');
        }
        CellValue::Error(e) => {
            out.push('\'');
            out.push_str(e.as_str());
            out.push('\'');
        }
    }
}

#[cfg(not(target_family = "wasm"))]
/// A temporary folder that is removed when it is dropped.
fn temporary_folder(parent: &std::path::Path) -> Result<tempfile::TempDir, String> {
    tempfile::Builder::new().prefix(TEMP_PREFIX).tempdir_in(parent).map_err(|error| error.to_string())
}

#[cfg(not(target_family = "wasm"))]
/// Removes the `ibis-datasets-*` folders of the temporary folder that are older than a day (left by a crash). Returns how many.
pub fn clean_temporary_databases() -> usize {
    // The app's own temporary folder, and the system's shared one where the versions before K0126 made them (one scan of it each start: cheap, and only the `ibis-datasets-*` folders older than a day).
    // (The app's own is only looked at: where it is not made yet there is nothing in it, and a start makes no empty folder.)
    let system = std::env::temp_dir(); // temp-ok: the folder the versions before made them in, only read to clean
    let mut removed = crate::app_temp::existing_app_temp_dir().map_or(0, |own| clean_temporary_databases_in(&own));
    removed += clean_temporary_databases_in(&system);
    removed
}

#[cfg(not(target_family = "wasm"))]
/// `clean_temporary_databases` for one folder.
pub fn clean_temporary_databases_in(folder: &std::path::Path) -> usize {
    let mut removed = 0;
    let Ok(entries) = std::fs::read_dir(folder) else { return 0 };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with(TEMP_PREFIX) {
            continue;
        }
        let old = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age.as_secs() > 24 * 3600);
        if old && entry.path().is_dir() && std::fs::remove_dir_all(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(not(target_family = "wasm"))]
fn open_temporary(dir: &std::path::Path) -> Result<(Arc<Database>, Arc<Connection>), String> {
    let path = dir.join("datasets.sqlite");
    let path = path.to_str().ok_or("The temporary folder's name is not valid UTF-8")?;
    let io = Arc::new(PlatformIO::new().map_err(|error| error.to_string())?);
    let options = OpenOptions::new(Arc::new(SqliteDialect)).flags(OpenFlags::Create);
    let database = Database::open(io, path, options).map_err(|error| error.to_string())?;
    let connection = database.connect().map_err(|error| error.to_string())?;
    Ok((database, connection))
}

/// An input's data: a table already in memory, or a Parquet file that is copied to the temporary database row by row (a large one never has
/// its table in memory).
pub enum SqlData {
    Table(QTable),
    #[cfg(not(target_family = "wasm"))]
    ParquetFile(std::path::PathBuf),
    #[cfg(not(target_family = "wasm"))]
    /// A file of another kind read row by row (SQLite, JSON Lines, Avro, and a CSV over `MAX_TABLE_BYTES`).
    Stream { kind: SqlInputKind, path: std::path::PathBuf, table: Option<String> },
}

#[cfg(not(target_family = "wasm"))]
/// The most bytes of one input file (a larger one is refused before it is read; the temporary database is on the disk, not in memory).
pub const MAX_INPUT_BYTES: u64 = 1024 * 1024 * 1024;
#[cfg(not(target_family = "wasm"))]
/// The most bytes of all the input files of one query together (the temporary database is on the disk).
pub const MAX_TOTAL_INPUT_BYTES: u64 = 4 * MAX_INPUT_BYTES;

#[cfg(not(target_family = "wasm"))]
/// The way an input file is loaded when it can be read row by row: `None` for a kind or a size that is read as a table first (a CSV up to
/// `MAX_TABLE_BYTES`, which detects its encoding and delimiter; Arrow IPC, which is checked whole before it is decoded).
pub fn sql_input_data(kind: SqlInputKind, path: &std::path::Path, table: Option<&str>) -> Option<SqlData> {
    match kind {
        SqlInputKind::Parquet => Some(SqlData::ParquetFile(path.to_path_buf())),
        SqlInputKind::Sqlite | SqlInputKind::JsonLines | SqlInputKind::Avro | SqlInputKind::Access => Some(SqlData::Stream { kind, path: path.to_path_buf(), table: table.map(str::to_string) }),
        SqlInputKind::Csv if std::fs::metadata(path).is_ok_and(|m| m.len() > super::MAX_TABLE_BYTES) => Some(SqlData::Stream { kind, path: path.to_path_buf(), table: None }),
        SqlInputKind::ArrowIpc if std::fs::metadata(path).is_ok_and(|m| m.len() > super::MAX_TABLE_BYTES) => Some(SqlData::Stream { kind, path: path.to_path_buf(), table: None }),
        SqlInputKind::Csv | SqlInputKind::ArrowIpc => None,
    }
}

/// Collects rows into INSERT statements of `BATCH_ROWS` rows.
#[cfg_attr(target_family = "wasm", allow(dead_code))] // Only the desktop build uses it.
struct Inserter<'a> {
    connection: &'a Arc<Connection>,
    head: String,
    types: Vec<QType>,
    pending: String,
    count: usize,
}

#[cfg_attr(target_family = "wasm", allow(dead_code))] // Only the desktop build uses it.
impl Inserter<'_> {
    fn push(&mut self, row: &[CellValue]) -> Result<(), String> {
        self.pending.push(if self.count == 0 { ' ' } else { ',' });
        self.pending.push('(');
        for (c, ty) in self.types.iter().enumerate() {
            if c > 0 {
                self.pending.push(',');
            }
            literal(row.get(c).unwrap_or(&CellValue::Empty), *ty, &mut self.pending);
        }
        self.pending.push(')');
        self.count += 1;
        if self.count >= BATCH_ROWS {
            self.flush()?;
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<(), String> {
        if self.count > 0 {
            let sql = format!("{}{}", self.head, self.pending);
            self.connection.execute(sql).map_err(|error| error.to_string())?;
            self.pending.clear();
            self.count = 0;
        }
        Ok(())
    }
}

#[cfg_attr(target_family = "wasm", allow(dead_code))] // Only the desktop build uses it.
fn create_table(connection: &Arc<Connection>, alias: &str, columns: &[QColumn]) -> Result<(), String> {
    if columns.is_empty() {
        return Err(format!("{alias}: the input has no columns"));
    }
    let defs = columns.iter().map(|c| format!("{} {}", quote_identifier(&c.name), sql_type(c.ty))).collect::<Vec<_>>().join(", ");
    connection.execute(format!("CREATE TABLE {} ({defs})", quote_identifier(alias))).map_err(|error| error.to_string())
}

#[cfg(not(target_family = "wasm"))]
fn load_parquet(connection: &Arc<Connection>, alias: &str, path: &std::path::Path) -> Result<(), String> {
    load_rows(connection, alias, &mut |on_event| super::parquet_source::stream_parquet(path, on_event))
}

#[cfg(not(target_family = "wasm"))]
fn load_stream(connection: &Arc<Connection>, alias: &str, kind: SqlInputKind, path: &std::path::Path, table: Option<&str>) -> Result<(), String> {
    use super::{access_source::stream_access_table, avro_source::stream_avro, csv_stream_source::stream_delimited, json_lines_source::stream_json_lines, sqlite_source::stream_sqlite_table, arrow_ipc_source::stream_arrow_ipc};
    load_rows(connection, alias, &mut |on_event| match kind {
        SqlInputKind::Sqlite => stream_sqlite_table(path, table.ok_or("The SQLite table is not chosen")?, on_event),
        SqlInputKind::JsonLines => stream_json_lines(path, on_event),
        SqlInputKind::Avro => stream_avro(path, on_event),
        SqlInputKind::Access => stream_access_table(path, table.ok_or("The Access table is not chosen")?, on_event),
        SqlInputKind::Csv => stream_delimited(path, on_event),
        SqlInputKind::ArrowIpc => stream_arrow_ipc(path, on_event),
        SqlInputKind::Parquet => Err("This kind of file is not read row by row".into()),
    })
}

#[cfg(not(target_family = "wasm"))]
/// Copies the rows a reader gives (the columns first) into a new table of the temporary database.
fn load_rows(connection: &Arc<Connection>, alias: &str, read: &mut dyn FnMut(&mut dyn FnMut(RowEvent) -> Result<(), String>) -> Result<(), String>) -> Result<(), String> {
    let mut inserter: Option<Inserter> = None;
    read(&mut |event| {
        match event {
            RowEvent::Columns(columns) => {
                create_table(connection, alias, columns)?;
                inserter = Some(Inserter { connection, head: format!("INSERT INTO {} VALUES", quote_identifier(alias)), types: columns.iter().map(|c| c.ty).collect(), pending: String::new(), count: 0 });
            }
            RowEvent::Row(row) => inserter.as_mut().ok_or("The file gave a row before its columns")?.push(&row)?,
        }
        Ok(())
    })?;
    if let Some(inserter) = inserter.as_mut() {
        inserter.flush()?;
    }
    Ok(())
}

fn load_input(connection: &Arc<Connection>, alias: &str, table: &QTable) -> Result<(), String> {
    if table.columns.is_empty() {
        return Err(format!("{alias}: the input has no columns"));
    }
    let columns = table.columns.iter().map(|c| format!("{} {}", quote_identifier(&c.name), sql_type(c.ty))).collect::<Vec<_>>().join(", ");
    connection.execute(format!("CREATE TABLE {} ({columns})", quote_identifier(alias))).map_err(|error| error.to_string())?;
    let head = format!("INSERT INTO {} VALUES ", quote_identifier(alias));
    for batch in table.rows.chunks(BATCH_ROWS) {
        let mut sql = head.clone();
        for (r, row) in batch.iter().enumerate() {
            if r > 0 {
                sql.push(',');
            }
            sql.push('(');
            for (c, column) in table.columns.iter().enumerate() {
                if c > 0 {
                    sql.push(',');
                }
                literal(row.get(c).unwrap_or(&CellValue::Empty), column.ty, &mut sql);
            }
            sql.push(')');
        }
        connection.execute(sql).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn value_cell(value: ValueRef<'_>, budget: &mut usize) -> Result<(CellValue, Option<QType>), String> {
    Ok(match value {
        ValueRef::Null => (CellValue::Empty, None),
        ValueRef::Numeric(Numeric::Integer(v)) => (CellValue::Number(v as f64), Some(QType::Whole)),
        ValueRef::Numeric(Numeric::Float(v)) => {
            let v: f64 = v.into();
            if v.is_finite() { (CellValue::Number(v), Some(QType::Decimal)) } else { (CellValue::Empty, None) }
        }
        ValueRef::Text(t) => {
            let text = t.as_str();
            *budget = budget.checked_sub(text.len()).ok_or("The result's text is over 128 MiB")?;
            (CellValue::Text(text.chars().take(32_767).collect()), Some(QType::Text))
        }
        ValueRef::Blob(_) => return Err("A BLOB value cannot be a spreadsheet cell".into()),
    })
}

/// Runs `sql` on `connection` and collects the rows (at most `limit`).
fn run_select(connection: &Arc<Connection>, sql: &str, limit: usize) -> Result<QTable, String> {
    let mut stmt = connection.prepare(sql).map_err(|error| error.to_string())?;
    let width = stmt.num_columns();
    if width == 0 || width > 16_384 {
        return Err("The result has no columns or too many".into());
    }
    let mut result = QTable { columns: (0..width).map(|i| QColumn { name: stmt.get_column_name(i).into_owned(), ty: QType::Any }).collect(), rows: Vec::new() };
    let mut types: Vec<Option<QType>> = vec![None; width];
    let mut budget = MAX_TEXT_BYTES;
    while let Some(row) = stmt.run_one_step_blocking(|| Ok(()), || Ok(())).map_err(|error| error.to_string())? {
        if result.rows.len() >= limit {
            break;
        }
        let mut values = Vec::with_capacity(width);
        for (index, inferred) in types.iter_mut().enumerate() {
            let (value, kind) = value_cell(row.get_value(index).as_ref(), &mut budget)?;
            if let Some(kind) = kind {
                *inferred = Some(match (*inferred, kind) {
                    (None, k) => k,
                    (Some(p), k) if p == k => k,
                    (Some(QType::Whole), QType::Decimal) | (Some(QType::Decimal), QType::Whole) => QType::Decimal,
                    _ => QType::Any,
                });
            }
            values.push(value);
        }
        result.rows.push(values);
    }
    for (column, inferred) in result.columns.iter_mut().zip(types) {
        column.ty = inferred.unwrap_or(QType::Any);
    }
    Ok(result)
}

#[cfg(not(target_family = "wasm"))]
/// Runs one `SELECT` over `inputs` (each a table under its alias). `limit` is the most rows given back (a preview takes fewer than the
/// sheet's 1,048,575). The checks run on the same temporary database.
pub fn run_sql(inputs: &[(String, QTable)], sql: &str, checks: &[SqlCheck], limit: Option<usize>) -> Result<SqlRun, String> {
    let data: Vec<(String, SqlData)> = inputs.iter().map(|(alias, table)| (alias.clone(), SqlData::Table(table.clone()))).collect();
    run_sql_data(&data, sql, checks, limit)
}

#[cfg(not(target_family = "wasm"))]
/// `run_sql` over inputs that may be Parquet files streamed into the temporary database.
pub fn run_sql_data(inputs: &[(String, SqlData)], sql: &str, checks: &[SqlCheck], limit: Option<usize>) -> Result<SqlRun, String> {
    run_sql_in(&crate::app_temp::app_temp_dir(), inputs, sql, checks, limit)
}

/// The checks that do not need the data: one `SELECT`, the number and names of the inputs, the checks' SQL.
fn validate_inputs_and_sql<'a>(aliases: impl Iterator<Item = &'a str> + Clone, sql: &str, checks: &[SqlCheck]) -> Result<(), String> {
    validate_select(sql)?;
    let aliases: Vec<&str> = aliases.collect();
    if aliases.is_empty() || aliases.len() > MAX_INPUTS {
        return Err(format!("Give 1 to {MAX_INPUTS} inputs"));
    }
    for (index, alias) in aliases.iter().enumerate() {
        if !valid_alias(alias) {
            return Err(format!("The input name {alias} cannot be a table name"));
        }
        if aliases[..index].iter().any(|other| other.eq_ignore_ascii_case(alias)) {
            return Err(format!("The input name {alias} is used twice"));
        }
    }
    for check in checks {
        validate_select(&check.sql).map_err(|error| format!("{}: {error}", check.name))?;
    }
    Ok(())
}

#[cfg(not(target_family = "wasm"))]
/// `run_sql` with the temporary folder made in `parent`.
pub(super) fn run_sql_in(parent: &std::path::Path, inputs: &[(String, SqlData)], sql: &str, checks: &[SqlCheck], limit: Option<usize>) -> Result<SqlRun, String> {
    validate_inputs_and_sql(inputs.iter().map(|(alias, _)| alias.as_str()), sql, checks)?;
    let mut total = 0u64;
    for (alias, data) in inputs {
        let path = match data {
            SqlData::Table(_) => continue,
            SqlData::ParquetFile(path) | SqlData::Stream { path, .. } => path,
        };
        let size = std::fs::metadata(path).map_err(|error| format!("{alias}: {error}"))?.len();
        if size > MAX_INPUT_BYTES {
            return Err(format!("{alias}: the file is {} MiB, over the {} MiB limit of one input", size >> 20, MAX_INPUT_BYTES >> 20));
        }
        total += size;
        if total > MAX_TOTAL_INPUT_BYTES {
            return Err(format!("The input files are over {} MiB together (the limit of one query)", MAX_TOTAL_INPUT_BYTES >> 20));
        }
    }
    let dir = temporary_folder(parent)?;
    let (database, connection) = open_temporary(dir.path())?;
    let run = execute(&connection, inputs, sql, checks, limit);
    drop(connection);
    drop(database);
    drop(dir);
    run
}

/// The wall clock of the in-memory database, seconds since 1970 (`datetime('now')` in a query reads it; nothing sets it yet, so it is 0: the browser version
/// has no setter wired).
static WALL_CLOCK_SECONDS: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// `turso_core::MemoryIO` with a clock of its own: Turso's clock reads `std::time::Instant`, which panics on wasm32-unknown-unknown (found by running the
/// first browser build). The monotonic time is a counter (one microsecond a reading: it only has to move forward), the random numbers are from
/// a counter-seeded generator (a query that is a report does not need strong ones).
#[derive(Default)]
struct MemoryOnlyIo {
    inner: turso_core::MemoryIO,
    ticks: std::sync::atomic::AtomicU64,
}

impl MemoryOnlyIo {
    fn next(&self) -> u64 {
        let mut x = self.ticks.fetch_add(1, std::sync::atomic::Ordering::Relaxed).wrapping_add(0x9E37_79B9_7F4A_7C15);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ (x >> 31)
    }
}

impl turso_core::Clock for MemoryOnlyIo {
    fn current_time_monotonic(&self) -> turso_core::MonotonicInstant {
        turso_core::MonotonicInstant::from_nanos(self.ticks.fetch_add(1, std::sync::atomic::Ordering::Relaxed) as u128 * 1_000)
    }

    fn current_time_wall_clock(&self) -> turso_core::WallClockInstant {
        turso_core::WallClockInstant { secs: WALL_CLOCK_SECONDS.load(std::sync::atomic::Ordering::Relaxed), micros: 0 }
    }
}

impl turso_core::IO for MemoryOnlyIo {
    fn open_file(&self, path: &str, flags: OpenFlags, direct: bool) -> turso_core::Result<Arc<dyn turso_core::File>> {
        self.inner.open_file(path, flags, direct)
    }

    fn remove_file(&self, path: &str) -> turso_core::Result<()> {
        self.inner.remove_file(path)
    }

    fn generate_random_number(&self) -> i64 {
        self.next() as i64
    }

    fn fill_bytes(&self, dest: &mut [u8]) {
        for chunk in dest.chunks_mut(8) {
            let bytes = self.next().to_le_bytes();
            chunk.copy_from_slice(&bytes[..chunk.len()]);
        }
    }
}

/// The most bytes of one input table of an in-memory run, and of all of them (the browser version keeps the whole database in memory).
pub const MAX_MEMORY_INPUT_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_MEMORY_TOTAL_BYTES: usize = 256 * 1024 * 1024;

/// What a table takes in memory, roughly: 16 bytes a cell and the length of each text.
fn approximate_bytes(table: &QTable) -> usize {
    table.rows.iter().map(|row| row.iter().map(|c| 16 + if let CellValue::Text(t) = c { t.len() } else { 0 }).sum::<usize>()).sum()
}

/// `run_sql` over tables only, on a database that is in memory and has no file or folder (the browser version has no temporary folder; the whole
/// input is in memory then, so the inputs are limited by what the browser gives, GitHub issue #263).
pub fn run_sql_in_memory(inputs: &[(String, QTable)], sql: &str, checks: &[SqlCheck], limit: Option<usize>) -> Result<SqlRun, String> {
    validate_inputs_and_sql(inputs.iter().map(|(alias, _)| alias.as_str()), sql, checks)?;
    let mut total = 0usize;
    for (alias, table) in inputs {
        let size = approximate_bytes(table);
        if size > MAX_MEMORY_INPUT_BYTES {
            return Err(format!("{alias}: the table is about {} MiB, over the {} MiB limit of one input in the browser", size >> 20, MAX_MEMORY_INPUT_BYTES >> 20));
        }
        total += size;
        if total > MAX_MEMORY_TOTAL_BYTES {
            return Err(format!("The input tables are over {} MiB together (the limit of one query in the browser)", MAX_MEMORY_TOTAL_BYTES >> 20));
        }
    }
    let io: Arc<dyn turso_core::IO> = Arc::new(MemoryOnlyIo::default());
    let options = OpenOptions::new(Arc::new(SqliteDialect)).flags(OpenFlags::Create);
    let database = Database::open(io, ":memory:", options).map_err(|error| error.to_string())?;
    let connection = database.connect().map_err(|error| error.to_string())?;
    let data: Vec<(String, SqlData)> = inputs.iter().map(|(alias, table)| (alias.clone(), SqlData::Table(table.clone()))).collect();
    // Turso asks `std::time::SystemTime` for 'now' (a panic in the browser): the time words are given as the app's time before the run (without a clock, as the tests that
    // gave none, the query is run as it is).
    let (sql, checks) = match ibis_calc::eval::convert::now_unix_seconds() {
        Some(seconds) => (
            super::sql_now::with_time(sql, seconds),
            checks.iter().map(|c| SqlCheck { sql: super::sql_now::with_time(&c.sql, seconds), ..c.clone() }).collect::<Vec<_>>(),
        ),
        None => (sql.to_string(), checks.to_vec()),
    };
    let run = execute(&connection, &data, &sql, &checks, limit);
    drop(connection);
    drop(database);
    run
}

/// Loads the inputs into the database, runs the `SELECT` and the checks.
fn execute(connection: &Arc<Connection>, inputs: &[(String, SqlData)], sql: &str, checks: &[SqlCheck], limit: Option<usize>) -> Result<SqlRun, String> {
    let connection = connection.clone();
    for (alias, data) in inputs {
        match data {
            SqlData::Table(table) => load_input(&connection, alias, table)?,
            #[cfg(not(target_family = "wasm"))]
            SqlData::ParquetFile(path) => load_parquet(&connection, alias, path)?,
            #[cfg(not(target_family = "wasm"))]
            SqlData::Stream { kind, path, table } => load_stream(&connection, alias, *kind, path, table.as_deref())?,
        }
    }
    // The inputs are loaded: from here on the connection only reads.
    connection.set_query_only(true);
    let table = run_select(&connection, sql, limit.unwrap_or(MAX_ROWS).min(MAX_ROWS))?;
    let mut violations = Vec::new();
    for check in checks {
        let got = run_select(&connection, &check.sql, 1).map_err(|error| format!("{}: {error}", check.name))?;
        let value = match got.rows.first().and_then(|r| r.first()) {
            Some(CellValue::Number(n)) => *n,
            Some(CellValue::Empty) | None => 0.0,
            _ => return Err(format!("{}: the check must give a number", check.name)),
        };
        if value > check.max as f64 {
            violations.push(CheckResult { name: check.name.clone(), value, max: check.max });
        }
    }
    Ok(SqlRun { table, violations })
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    fn table(names: &[&str], rows: Vec<Vec<CellValue>>) -> QTable {
        QTable { columns: names.iter().map(|n| QColumn { name: (*n).into(), ty: QType::Any }).collect(), rows }
    }
    fn n(v: f64) -> CellValue {
        CellValue::Number(v)
    }
    fn t(v: &str) -> CellValue {
        CellValue::Text(v.into())
    }

    fn orders() -> (String, QTable) {
        ("orders".into(), table(&["id", "store_id", "amount"], vec![vec![n(1.0), n(1.0), n(100.0)], vec![n(2.0), n(1.0), n(50.5)], vec![n(3.0), n(2.0), n(10.0)], vec![n(4.0), n(9.0), CellValue::Empty]]))
    }
    fn stores() -> (String, QTable) {
        ("stores".into(), table(&["id", "region"], vec![vec![n(1.0), t("East")], vec![n(2.0), t("West o'neil")]]))
    }

    /// T1: SELECT and GROUP BY give the hand-worked values; numbers, text and empty cells survive.
    #[test]
    fn select_and_group_by_give_the_hand_worked_values() {
        let run = run_sql(&[orders()], "SELECT store_id, SUM(amount) AS total, COUNT(*) AS n FROM orders GROUP BY store_id ORDER BY store_id", &[], None).unwrap();
        assert_eq!(run.table.names(), ["store_id", "total", "n"]);
        assert_eq!(run.table.rows, vec![vec![n(1.0), n(150.5), n(2.0)], vec![n(2.0), n(10.0), n(1.0)], vec![n(9.0), CellValue::Empty, n(1.0)]]);
        let all = run_sql(&[stores()], "SELECT * FROM stores ORDER BY id", &[], None).unwrap();
        assert_eq!(all.table.rows[1], vec![n(2.0), t("West o'neil")]);
    }

    /// T2: a join of two inputs.
    #[test]
    fn two_inputs_are_joined() {
        let sql = "SELECT s.region, SUM(o.amount) AS total FROM orders o JOIN stores s ON o.store_id = s.id GROUP BY s.region ORDER BY s.region";
        let run = run_sql(&[orders(), stores()], sql, &[], None).unwrap();
        assert_eq!(run.table.rows, vec![vec![t("East"), n(150.5)], vec![t("West o'neil"), n(10.0)]]);
        let limited = run_sql(&[orders()], "SELECT * FROM orders", &[], Some(2)).unwrap();
        assert_eq!(limited.table.rows.len(), 2);
    }

    /// T5: only one SELECT runs; nothing that writes, attaches, reads files or loads code.
    #[test]
    fn only_one_select_is_accepted() {
        for sql in [
            "INSERT INTO orders VALUES (9,9,9)", "UPDATE orders SET id = 1", "DELETE FROM orders", "CREATE TABLE x(a)", "DROP TABLE orders",
            "ATTACH DATABASE 'x.db' AS x", "PRAGMA table_info(orders)", "SELECT 1; SELECT 2", "SELECT 1; DROP TABLE orders", "", "   ",
            "SELECT readfile('a.txt')", "SELECT load_extension('x')", "SELECT writefile('a', 'b')",
        ] {
            assert!(run_sql(&[orders()], sql, &[], None).is_err(), "{sql:?} must be refused");
        }
        let long = format!("SELECT '{}'", "a".repeat(MAX_SQL_BYTES));
        assert!(validate_select(&long).is_err());
        assert!(validate_select("WITH x AS (SELECT 1 AS a) SELECT a FROM x").is_ok());
        assert!(validate_select("SELECT 1 AS readfile_x").is_ok());
        // Aliases: a name that cannot be a table name, and the same twice.
        assert!(run_sql(&[("a b".into(), orders().1)], "SELECT 1", &[], None).is_err());
        assert!(run_sql(&[("a".into(), orders().1), ("A".into(), stores().1)], "SELECT 1", &[], None).is_err());
    }

    /// T13: a check over its limit is reported, one within it is not.
    #[test]
    fn a_check_over_its_limit_is_reported() {
        let unmatched = SqlCheck { name: "unmatched".into(), sql: "SELECT COUNT(*) FROM orders o LEFT JOIN stores s ON o.store_id = s.id WHERE s.id IS NULL".into(), max: 0 };
        let loose = SqlCheck { name: "loose".into(), sql: unmatched.sql.clone(), max: 1 };
        let run = run_sql(&[orders(), stores()], "SELECT COUNT(*) FROM orders", &[unmatched, loose], None).unwrap();
        assert_eq!(run.violations, vec![CheckResult { name: "unmatched".into(), value: 1.0, max: 0 }]);
    }

    /// T14: the temporary folder is gone after the run (also after an error), and the old ones are cleaned.
    #[test]
    fn the_temporary_folder_is_removed() {
        let parent = tempfile::tempdir().unwrap();
        let count = || std::fs::read_dir(parent.path()).unwrap().count();
        run_sql_in(parent.path(), &[(orders().0, SqlData::Table(orders().1))], "SELECT 1", &[], None).unwrap();
        assert_eq!(count(), 0);
        assert!(run_sql_in(parent.path(), &[(orders().0, SqlData::Table(orders().1))], "SELECT nope FROM orders", &[], None).is_err());
        assert_eq!(count(), 0);
    }

    #[test]
    fn kinds_by_file_name() {
        assert_eq!(SqlInputKind::of_file("A.CSV"), Some(SqlInputKind::Csv));
        assert_eq!(SqlInputKind::of_file("a.parquet"), Some(SqlInputKind::Parquet));
        assert_eq!(SqlInputKind::of_file("a.txt"), Some(SqlInputKind::Csv));
        assert_eq!(SqlInputKind::of_file("a.xyz"), None);
        for kind in [SqlInputKind::Csv, SqlInputKind::Parquet, SqlInputKind::Sqlite, SqlInputKind::ArrowIpc, SqlInputKind::JsonLines, SqlInputKind::Avro] {
            assert_eq!(SqlInputKind::from_word(kind.word()), Some(kind));
        }
    }

    /// T4 (run by hand, `-- --ignored t4`): a Parquet file of `IBIS_T4_ROWS` rows (default 10 million) is grouped through the temporary database without its
    /// table in memory. It prints the time; the peak memory is read by the script that runs it (`target/t4/peak.ps1`).
    #[test]
    #[ignore = "a large run, by hand"]
    fn t4_a_large_parquet_is_grouped_without_holding_its_table() {
        use parquet::data_type::{DoubleType, Int64Type};
        use parquet::file::{properties::WriterProperties, writer::SerializedFileWriter};
        use parquet::schema::parser::parse_message_type;
        let rows: i64 = std::env::var("IBIS_T4_ROWS").ok().and_then(|v| v.parse().ok()).unwrap_or(10_000_000);
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/t4");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("big-{rows}.parquet"));
        if !path.exists() {
            let schema = Arc::new(parse_message_type("message t { REQUIRED INT64 id; REQUIRED INT64 store; REQUIRED DOUBLE amount; }").unwrap());
            let props = Arc::new(WriterProperties::builder().build());
            let mut writer = SerializedFileWriter::new(std::fs::File::create(&path).unwrap(), schema, props).unwrap();
            let group = 1_000_000i64;
            let mut at = 0;
            while at < rows {
                let n = group.min(rows - at);
                let ids: Vec<i64> = (at..at + n).collect();
                let stores: Vec<i64> = ids.iter().map(|i| i % 10).collect();
                let amounts: Vec<f64> = ids.iter().map(|i| (i % 100) as f64).collect();
                let mut rg = writer.next_row_group().unwrap();
                let mut c = rg.next_column().unwrap().unwrap();
                c.typed::<Int64Type>().write_batch(&ids, None, None).unwrap();
                c.close().unwrap();
                let mut c = rg.next_column().unwrap().unwrap();
                c.typed::<Int64Type>().write_batch(&stores, None, None).unwrap();
                c.close().unwrap();
                let mut c = rg.next_column().unwrap().unwrap();
                c.typed::<DoubleType>().write_batch(&amounts, None, None).unwrap();
                c.close().unwrap();
                rg.close().unwrap();
                at += n;
            }
            writer.close().unwrap();
        }
        let started = ibis_calc::clock::monotonic_nanos().unwrap_or(0);
        let run = run_sql_data(&[("t".into(), SqlData::ParquetFile(path))], "SELECT store, COUNT(*) AS n, SUM(amount) AS total FROM t GROUP BY store ORDER BY store", &[], None).unwrap();
        eprintln!("T4: {rows} rows grouped in {:.1} s", (ibis_calc::clock::monotonic_nanos().unwrap_or(0) - started) as f64 / 1e9);
        assert_eq!(run.table.rows.len(), 10);
        let total: f64 = run.table.rows.iter().map(|r| if let CellValue::Number(n) = r[1] { n } else { 0.0 }).sum();
        assert_eq!(total, rows as f64);
    }

    /// GitHub issue #263: SQLite, JSON Lines, Avro and a delimited file are copied to the temporary database row by row and give what the same file read
    /// as a table gives; an input over `MAX_INPUT_BYTES` is refused.
    #[test]
    fn streamed_kinds_give_what_their_tables_give() {
        let dir = tempfile::tempdir().unwrap();
        let sql = "SELECT COUNT(*) AS n, SUM(amount) AS total FROM t";
        let sum = |data: SqlData| {
            let run = run_sql_data(&[("t".into(), data)], sql, &[], None).unwrap();
            run.table.rows[0].clone()
        };
        let want = |n: f64, total: f64| vec![CellValue::Number(n), CellValue::Number(total)];
        // SQLite: the fixture's table has amounts 37 and 12.5 (and a text one that SUM reads as 0).
        let sqlite = dir.path().join("s.sqlite3");
        std::fs::write(&sqlite, include_bytes!("fixtures/external.sqlite3")).unwrap();
        let by_table = {
            let t = super::super::read_sqlite_table(&sqlite, "sales \"2026\"").unwrap();
            run_sql_data(&[("t".into(), SqlData::Table(t))], sql, &[], None).unwrap().table.rows[0].clone()
        };
        let streamed = sum(sql_input_data(SqlInputKind::Sqlite, &sqlite, Some("sales \"2026\"")).unwrap());
        assert_eq!(streamed, by_table);
        // JSON Lines: a field that first appears on the third line is still a column of every row.
        let jsonl = dir.path().join("a.jsonl");
        std::fs::write(&jsonl, "{\"amount\":1}
{\"amount\":2.5,\"x\":\"a\"}
{\"x\":\"b\",\"amount\":3,\"late\":true}
").unwrap();
        assert_eq!(sum(sql_input_data(SqlInputKind::JsonLines, &jsonl, None).unwrap()), want(3.0, 6.5));
        // A delimited file (comma, quotes with a newline inside, a short row).
        let csv = dir.path().join("a.csv");
        std::fs::write(&csv, "id,amount,note
1,10,\"a,
b\"
2,5.5
3,,x
").unwrap();
        let data = SqlData::Stream { kind: SqlInputKind::Csv, path: csv.clone(), table: None };
        assert_eq!(sum(data), want(3.0, 15.5));
        assert!(sql_input_data(SqlInputKind::Csv, &csv, None).is_none(), "a small CSV is read as a table");
        // Avro.
        let avro = dir.path().join("a.avro");
        {
            use apache_avro::{types::Value, Schema, Writer};
            let schema = Schema::parse_str(r#"{"type":"record","name":"r","fields":[{"name":"amount","type":"long"},{"name":"note","type":["null","string"]}]}"#).unwrap();
            let mut writer = Writer::new(&schema, Vec::new()).unwrap();
            for (amount, note) in [(4i64, Some("a")), (6, None)] {
                let note = match note { Some(t) => Value::Union(1, Box::new(Value::String(t.into()))), None => Value::Union(0, Box::new(Value::Null)) };
                writer.append_value(Value::Record(vec![("amount".into(), Value::Long(amount)), ("note".into(), note)])).unwrap();
            }
            std::fs::write(&avro, writer.into_inner().unwrap()).unwrap();
        }
        assert_eq!(sum(sql_input_data(SqlInputKind::Avro, &avro, None).unwrap()), want(2.0, 10.0));
        // The limit is on the file's size (checked before it is read): a sparse file stands for a big one.
        let big = dir.path().join("big.jsonl");
        let file = std::fs::File::create(&big).unwrap();
        file.set_len(MAX_INPUT_BYTES + 1).unwrap();
        let error = run_sql_data(&[("t".into(), SqlData::Stream { kind: SqlInputKind::JsonLines, path: big, table: None })], sql, &[], None).err().unwrap();
        assert!(error.contains("limit of one input"), "{error}");
        // Five files of 1 GiB each are over the limit of all of them together.
        let mut many = Vec::new();
        for i in 0..5 {
            let path = dir.path().join(format!("m{i}.jsonl"));
            std::fs::File::create(&path).unwrap().set_len(MAX_INPUT_BYTES).unwrap();
            many.push((format!("m{i}"), SqlData::Stream { kind: SqlInputKind::JsonLines, path, table: None }));
        }
        let error = run_sql_data(&many, "SELECT 1 FROM m0", &[], None).err().unwrap();
        assert!(error.contains("together"), "{error}");
    }

    /// The in-memory database (the browser version's) gives the time of the app's clock for `'now'`, `CURRENT_TIMESTAMP` and `CURRENT_DATE` (Turso reads `SystemTime` for them,
    /// which panics in the browser): the words are replaced by the time before the run, in the query and in the checks.
    #[test]
    fn in_memory_database_gives_the_time_of_the_apps_clock() {
        // 2023-11-14 22:13:20 UTC.
        ibis_calc::eval::convert::set_thread_clock(Some(|| (1_700_000_000_000, 0)));
        let inputs = vec![("t".to_string(), table(&["x"], vec![vec![n(1.0)]]))];
        let sql = "SELECT datetime('now') AS a, date('now') AS b, CURRENT_TIMESTAMP AS c, CURRENT_DATE AS d, strftime('%Y', 'now') AS e, 'it is now' AS f FROM t";
        let check = SqlCheck { name: "year".into(), sql: "SELECT CAST(strftime('%Y', 'now') AS INTEGER) - 2023 FROM t".into(), max: 0 };
        let run = run_sql_in_memory(&inputs, sql, &[check], None);
        ibis_calc::eval::convert::set_thread_clock(None);
        let run = run.unwrap();
        let text = |s: &str| CellValue::Text(s.into());
        assert_eq!(run.table.rows[0], vec![text("2023-11-14 22:13:20"), text("2023-11-14"), text("2023-11-14 22:13:20"), text("2023-11-14"), text("2023"), text("it is now")]);
        assert!(run.violations.is_empty(), "the check saw 2023 too: {:?}", run.violations);
    }

    /// GitHub issue #263 (browser version): the same query on a database in memory (no temporary folder) gives the same table as the one on the disk.
    #[test]
    fn in_memory_database_gives_what_the_disk_gives() {
        let sql = "SELECT s.region AS region, SUM(o.amount) AS total FROM orders o JOIN stores s ON o.store_id = s.id GROUP BY s.region ORDER BY s.region";
        let inputs = vec![orders(), stores()];
        let disk = run_sql(&inputs, sql, &[], None).unwrap();
        let memory = run_sql_in_memory(&inputs, sql, &[], None).unwrap();
        assert_eq!(memory.table, disk.table);
        assert_eq!(memory.table.rows.len(), 2);
        assert!(run_sql_in_memory(&inputs, "DELETE FROM orders", &[], None).is_err());
        assert!(run_sql_in_memory(&[], sql, &[], None).is_err());
        // The limits of the browser version: a table of about 65 MiB is refused, and so are five of 60 MiB together.
        let big = |mib: usize| table(&["x"], vec![vec![CellValue::Text("a".repeat(mib << 20))]]);
        let error = run_sql_in_memory(&[("t".into(), big(65))], "SELECT 1 FROM t", &[], None).err().unwrap();
        assert!(error.contains("limit of one input"), "{error}");
        let five: Vec<(String, QTable)> = (0..5).map(|i| (format!("t{i}"), big(60))).collect();
        let error = run_sql_in_memory(&five, "SELECT 1 FROM t0", &[], None).err().unwrap();
        assert!(error.contains("together"), "{error}");
    }

    /// T3: wide synthetic inputs (20,000 orders over 3 tables; text with quotes and Japanese, empty cells, decimals) grouped and joined by the SQL give what
    /// plain loops over the same rows give (no DuckDB on this PC: the reference is a second way of working it out).
    #[test]
    fn t3_joins_and_aggregates_match_plain_loops() {
        let mut seed = 12345u64;
        let mut next = move |m: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) % m
        };
        let regions = ["東", "西", "O'Hara", "North \"N\""];
        let stores: Vec<(i64, &str)> = (0..40).map(|i| (i as i64, regions[i % 4])).collect();
        let products: Vec<(i64, f64)> = (0..25).map(|i| (i as i64, 1.25 + i as f64 * 0.5)).collect();
        let orders: Vec<(i64, i64, i64, Option<i64>)> = (0..20_000).map(|i| (i as i64, next(45) as i64, next(25) as i64, if next(10) == 0 { None } else { Some(1 + next(9) as i64) })).collect();
        let order_table = table(&["id", "store_id", "product_id", "qty"], orders.iter().map(|(i, s, p, q)| vec![n(*i as f64), n(*s as f64), n(*p as f64), q.map_or(CellValue::Empty, |q| n(q as f64))]).collect());
        let store_table = table(&["id", "region"], stores.iter().map(|(i, r)| vec![n(*i as f64), t(r)]).collect());
        let product_table = table(&["id", "price"], products.iter().map(|(i, p)| vec![n(*i as f64), n(*p)]).collect());
        let inputs = vec![("orders".to_string(), order_table), ("stores".to_string(), store_table), ("products".to_string(), product_table)];
        let sql = "SELECT s.region AS region, COUNT(*) AS lines, SUM(o.qty) AS qty, SUM(o.qty * p.price) AS sales FROM orders o JOIN stores s ON o.store_id = s.id JOIN products p ON o.product_id = p.id GROUP BY s.region ORDER BY s.region";
        let run = run_sql(&inputs, sql, &[], None).unwrap();
        // The reference: the same join and sums in plain loops (an order whose store does not exist is not in the inner join; NULL qty is skipped by SUM).
        let mut expected: std::collections::BTreeMap<&str, (f64, f64, f64, bool)> = std::collections::BTreeMap::new();
        for (_, store, product, qty) in &orders {
            let Some((_, region)) = stores.iter().find(|(i, _)| i == store) else { continue };
            let price = products.iter().find(|(i, _)| i == product).unwrap().1;
            let e = expected.entry(region).or_insert((0.0, 0.0, 0.0, false));
            e.0 += 1.0;
            if let Some(q) = qty {
                e.1 += *q as f64;
                e.2 += *q as f64 * price;
                e.3 = true;
            }
        }
        // ORDER BY on text is by code point in the engine; the reference's BTreeMap is too (both bytewise UTF-8).
        assert_eq!(run.table.rows.len(), expected.len());
        for (row, (region, (lines, qty, sales, any))) in run.table.rows.iter().zip(&expected) {
            assert_eq!(row[0], t(region));
            assert_eq!(row[1], n(*lines));
            if *any {
                assert_eq!(row[2], n(*qty), "{region}");
                let CellValue::Number(got) = row[3] else { panic!("sales") };
                assert!((got - sales).abs() < 1e-6 * sales.abs().max(1.0), "{region}: {got} vs {sales}");
            }
        }
        // A LEFT JOIN counts the orders whose store does not exist (stores 40 to 44): another way to the same number.
        let missing = orders.iter().filter(|(_, s, _, _)| *s >= 40).count() as f64;
        let run = run_sql(&inputs, "SELECT COUNT(*) FROM orders o LEFT JOIN stores s ON o.store_id = s.id WHERE s.id IS NULL", &[], None).unwrap();
        assert_eq!(run.table.rows[0][0], n(missing));
        // AVG, MIN, MAX and DISTINCT over the order lines.
        let run = run_sql(&inputs, "SELECT COUNT(DISTINCT store_id) AS d, MIN(qty) AS lo, MAX(qty) AS hi, AVG(qty) AS mean FROM orders", &[], None).unwrap();
        let qtys: Vec<f64> = orders.iter().filter_map(|o| o.3).map(|q| q as f64).collect();
        let distinct: std::collections::BTreeSet<i64> = orders.iter().map(|o| o.1).collect();
        assert_eq!(run.table.rows[0][0], n(distinct.len() as f64));
        assert_eq!(run.table.rows[0][1], n(qtys.iter().cloned().fold(f64::MAX, f64::min)));
        assert_eq!(run.table.rows[0][2], n(qtys.iter().cloned().fold(f64::MIN, f64::max)));
        let CellValue::Number(mean) = run.table.rows[0][3] else { panic!("avg") };
        assert!((mean - qtys.iter().sum::<f64>() / qtys.len() as f64).abs() < 1e-9);
    }
}
