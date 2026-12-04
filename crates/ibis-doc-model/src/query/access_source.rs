// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Microsoft Access files (.mdb, .accdb) as an input of the SQL query (GitHub issue #320), read only, desktop only. The files are read with `jetdb` (MIT OR Apache-2.0, pure Rust): the file is
//! opened for reading and never written (no lock file is made), the tables are streamed row by row into the temporary database, and a damaged file ends in a message, never in a panic.
//!
//! What a value becomes (the user's decisions of 2026-12-02): Yes/No is a logical value; Byte, Integer, Long and Large Number are whole numbers (a Large Number beyond 2^53 is its text); Single and Double
//! are numbers (a Single as its shortest decimal, 0.1 stays 0.1); Currency and Decimal are text with all their decimals (nothing is rounded); a date is ISO 8601 text (`1899-12-30`, or
//! `2026-12-02T09:30:00` with a time); a GUID is its text; Text and Memo are text; an OLE object or binary value is its bytes (a `BLOB` of the temporary database: the stream gives them as the
//! text `\0X` + hex that `sql_source::literal` writes as `X'..'`, the one place that knows it).
use super::{QColumn, QTable, QType};
use crate::CellValue;
use jetdb::{ColumnType, FileError, ObjectType, PageReader, TableDef, TableRows, Value};
use std::{collections::HashMap, path::Path};

const MAX_TABLES: usize = 1_024;
const MAX_ROWS: usize = 1_048_575;
const MAX_CELLS: usize = 5_000_000;
const MAX_TEXT_BYTES: usize = 128 * 1024 * 1024;
/// The largest number of columns of a table (Access's own limit is 255; more is a damaged file).
const MAX_COLUMNS: usize = 4_096;

/// The prefix that makes a text value of a streamed row a binary one (see the head of this file).
pub(super) const BLOB_PREFIX: &str = "\u{0}X";

/// Words for what the library says, with no internal mark in them.
fn describe(error: FileError) -> String {
    match error {
        FileError::PasswordRequired => "This Access database is protected by a password. Opening it with a password is not supported here yet.".into(),
        FileError::InvalidPassword => "The password of this Access database is not right.".into(),
        FileError::UnsupportedEncryption { .. } => "This Access database is encrypted in a way that is not supported.".into(),
        // 32 and 33: the file is open exclusively by another program (Access held it with DAO, `access_open_check_win.ps1`).
        FileError::Io(error) if matches!(error.raw_os_error(), Some(32 | 33)) || error.to_string().contains("os error 32") || error.to_string().contains("os error 33") => "The Access file is open exclusively in another program (Access, perhaps). Close it there, or select a copy of it.".into(),
        FileError::Io(error) => format!("The Access file cannot be read: {error}"),
        other => format!("The Access file is damaged or is not an Access database ({other})."),
    }
}

/// Runs `f`, turning a panic of the library on a damaged file into a message (the file is data from outside).
fn guarded<T>(f: impl FnOnce() -> Result<T, String> + std::panic::UnwindSafe) -> Result<T, String> {
    std::panic::catch_unwind(f).unwrap_or_else(|_| Err("The Access file is damaged (it could not be read).".into()))
}

fn open(path: &Path, password: Option<&str>) -> Result<PageReader, String> {
    if !std::fs::metadata(path).map_err(|error| error.to_string())?.is_file() {
        return Err("Select a local Access database file".into());
    }
    PageReader::open_with_password(path, password).map_err(describe)
}

/// The tables of the file the user can read: the user's tables (the system tables `MSys*` and the hidden ones are not in the list), linked ones included (reading them says what they are).
pub fn access_tables(path: &Path) -> Result<Vec<String>, String> {
    access_tables_with_password(path, None)
}

pub fn access_tables_with_password(path: &Path, password: Option<&str>) -> Result<Vec<String>, String> {
    let (path, password) = (path.to_path_buf(), password.map(str::to_string));
    guarded(move || {
        let mut reader = open(&path, password.as_deref())?;
        let names = jetdb::table_names(&mut reader).map_err(describe)?;
        if names.len() > MAX_TABLES {
            return Err("The Access database has too many tables to list".into());
        }
        if names.is_empty() {
            return Err("The Access database has no tables to import.".into());
        }
        // The linked tables are listed too: reading one says what it is (the link is never followed).
        let mut names = names;
        for entry in jetdb::read_catalog(&mut reader).map_err(describe)? {
            if matches!(entry.object_type, ObjectType::LinkedTable | ObjectType::LinkedOdbcTable) && !entry.is_system() && !names.contains(&entry.name) {
                names.push(entry.name);
            }
        }
        names.sort_by_key(|n| n.to_lowercase());
        Ok(names)
    })
}

/// The definition of `table` and the readers' calculated-column map, or a message (a linked table says it is one).
fn find_table(reader: &mut PageReader, table: &str) -> Result<(TableDef, HashMap<String, ColumnType>), String> {
    let catalog = jetdb::read_catalog(reader).map_err(describe)?;
    let entry = catalog
        .iter()
        .find(|e| e.name == table && !e.is_system() && matches!(e.object_type, ObjectType::Table | ObjectType::LinkedTable | ObjectType::LinkedOdbcTable))
        .ok_or_else(|| format!("Access table does not exist: {table}"))?;
    if matches!(entry.object_type, ObjectType::LinkedTable | ObjectType::LinkedOdbcTable) {
        return Err(format!("The table \"{table}\" is linked to another file or database and is not read (the link is not followed)."));
    }
    let def = jetdb::read_table_def(reader, &entry.name, entry.table_page).map_err(describe)?;
    let calculated = jetdb::calculated_column_types_in(&catalog, &def);
    Ok((def, calculated))
}

fn column_type(ty: ColumnType) -> QType {
    match ty {
        ColumnType::Boolean => QType::Logical,
        ColumnType::Byte | ColumnType::Int | ColumnType::Long => QType::Whole,
        ColumnType::Float | ColumnType::Double => QType::Decimal,
        ColumnType::Text | ColumnType::Memo | ColumnType::Money | ColumnType::Numeric | ColumnType::Guid | ColumnType::Timestamp | ColumnType::DateTimeExtended => QType::Text,
        _ => QType::Any,
    }
}

/// An OLE date (days since 1899-12-30, the time the fraction of the day; before that day the fraction is still the time of day, not subtracted) as ISO 8601.
fn iso_date(days: f64) -> Option<String> {
    if !days.is_finite() || days.abs() > 3_000_000.0 {
        return None;
    }
    let whole = days.trunc();
    let seconds = (days.fract().abs() * 86_400.0).round() as i64;
    let (whole, seconds) = if seconds >= 86_400 { (whole + days.signum(), 0) } else { (whole, seconds) };
    // 1899-12-30 is day -25,569 of the Unix epoch; the civil date from days (H. Hinnant's algorithm).
    let z = whole as i64 - 25_569 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let (year, doy) = (yoe + era * 400, doe - (365 * yoe + yoe / 4 - yoe / 100));
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    Some(if seconds == 0 { format!("{year:04}-{month:02}-{day:02}") } else { format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60) })
}

fn blob_text(bytes: &[u8]) -> String {
    // limit-ok: the caller (`cell`) has refused a value whose text would be over the row's 128 MiB budget before it asks for this, and the bytes are already in memory (read from a file of at most `MAX_INPUT_BYTES`).
    let mut text = String::with_capacity(BLOB_PREFIX.len() + bytes.len() * 2);
    text.push_str(BLOB_PREFIX);
    for b in bytes {
        text.push_str(&format!("{b:02x}"));
    }
    text
}

fn cell(value: Value, budget: &mut usize) -> Result<CellValue, String> {
    if let Value::Binary(bytes) = &value
        && bytes.len().saturating_mul(2) > *budget
    {
        return Err("The binary value is over the 128 MiB limit of a row's text".into());
    }
    let mut take = |text: String| -> Result<CellValue, String> {
        *budget = budget.checked_sub(text.len()).ok_or("The text of the row is over the 128 MiB limit")?;
        Ok(CellValue::Text(text))
    };
    Ok(match value {
        Value::Null => CellValue::Empty,
        Value::Bool(b) => CellValue::Bool(b),
        Value::Byte(n) => CellValue::Number(f64::from(n)),
        Value::Int(n) => CellValue::Number(f64::from(n)),
        Value::Long(n) => CellValue::Number(f64::from(n)),
        Value::BigInt(n) if n.unsigned_abs() < 1 << 53 => CellValue::Number(n as f64),
        Value::BigInt(n) => take(n.to_string())?,
        Value::Float(f) => CellValue::Number(format!("{f}").parse::<f64>().unwrap_or(f64::from(f))).finite(),
        Value::Double(f) => CellValue::Number(f).finite(),
        Value::Text(t) => take(t)?,
        Value::Binary(bytes) => take(blob_text(&bytes))?,
        Value::Money(t) | Value::Numeric(t) | Value::Guid(t) => take(t)?,
        Value::DateTimeExtended(t) => take(t.replacen(' ', "T", 1))?,
        Value::Timestamp(days) => match iso_date(days) {
            Some(t) => take(t)?,
            None => CellValue::Empty,
        },
        _ => CellValue::Empty,
    })
}

/// A non-finite number is no value.
trait Finite {
    fn finite(self) -> CellValue;
}
impl Finite for CellValue {
    fn finite(self) -> CellValue {
        match self {
            CellValue::Number(n) if !n.is_finite() => CellValue::Empty,
            other => other,
        }
    }
}

/// Reads a table row by row (the columns, then each row) without holding it; a row that cannot be read ends the reading with a message (nothing is dropped without a word).
pub(super) fn stream_access_table(path: &Path, table: &str, on_event: &mut dyn FnMut(super::RowEvent) -> Result<(), String>) -> Result<(), String> {
    stream_access_table_with_password(path, None, table, on_event)
}

pub(super) fn stream_access_table_with_password(path: &Path, password: Option<&str>, table: &str, on_event: &mut dyn FnMut(super::RowEvent) -> Result<(), String>) -> Result<(), String> {
    let mut reader = open(path, password)?;
    let (def, calculated) = guarded(std::panic::AssertUnwindSafe(|| find_table(&mut reader, table)))?;
    if def.columns.is_empty() || def.columns.len() > MAX_COLUMNS {
        return Err("The Access table has an unsupported number of columns".into());
    }
    let columns: Vec<QColumn> = def.columns.iter().map(|c| QColumn { name: c.name.clone(), ty: column_type(c.col_type) }).collect();
    on_event(super::RowEvent::Columns(&columns))?;
    let mut rows = TableRows::new(&def, &calculated);
    let mut height = 0usize;
    loop {
        let next = guarded(std::panic::AssertUnwindSafe(|| rows.next_row(&mut reader).map_err(describe)))?;
        let Some(row) = next else { break };
        height += 1;
        let mut budget = MAX_TEXT_BYTES;
        let mut values = Vec::with_capacity(columns.len());
        for (index, value) in row.values.into_iter().enumerate() {
            let name = columns.get(index).map_or("", |c| c.name.as_str());
            values.push(cell(value, &mut budget).map_err(|error| format!("Row {height}, {name}: {error}"))?);
        }
        on_event(super::RowEvent::Row(values))?;
    }
    if rows.skipped_rows() > 0 {
        return Err(format!("{} row(s) of the Access table \"{table}\" could not be read (the file is damaged).", rows.skipped_rows()));
    }
    Ok(())
}

/// A table read whole (the query editor's tables): the rows of a table as cells, within the sizes of a sheet.
pub fn read_access_table(path: &Path, table: &str) -> Result<QTable, String> {
    read_access_table_with_password(path, None, table)
}

pub fn read_access_table_with_password(path: &Path, password: Option<&str>, table: &str) -> Result<QTable, String> {
    let mut result = QTable { columns: Vec::new(), rows: Vec::new() };
    stream_access_table_with_password(path, password, table, &mut |event| {
        match event {
            super::RowEvent::Columns(columns) => result.columns = columns.to_vec(),
            super::RowEvent::Row(row) => {
                let height = result.rows.len() + 1;
                if height > MAX_ROWS || height.saturating_mul(result.columns.len()) > MAX_CELLS {
                    return Err("The Access table exceeds the query editor's table size limit".into());
                }
                for (index, value) in row.iter().enumerate() {
                    if let CellValue::Text(text) = value
                        && text.encode_utf16().take(32_768).count() > 32_767
                    {
                        return Err(format!("Row {height}, {}: text exceeds the spreadsheet cell limit", result.columns.get(index).map_or("", |c| c.name.as_str())));
                    }
                }
                result.rows.push(row);
            }
        }
        Ok(())
    })?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_iso_8601() {
        assert_eq!(iso_date(0.0).as_deref(), Some("1899-12-30"));
        assert_eq!(iso_date(1.0).as_deref(), Some("1899-12-31"));
        assert_eq!(iso_date(25_569.0).as_deref(), Some("1970-01-01"));
        assert_eq!(iso_date(2_958_465.0).as_deref(), Some("9999-12-31"));
        assert_eq!(iso_date(46_358.5).as_deref(), Some("2026-12-02T12:00:00"));
        assert_eq!(iso_date(-1.0).as_deref(), Some("1899-12-29"));
        assert_eq!(iso_date(f64::NAN), None);
    }
}
