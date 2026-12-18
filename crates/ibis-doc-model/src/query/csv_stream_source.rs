// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A large delimited text file read record by record (GitHub issue #263): what the SQL query takes a CSV or TSV over `MAX_TABLE_BYTES` as. The
//! file must be UTF-8 (a smaller one is read as a table, which detects the encoding and the delimiter); the delimiter is a tab for `.tsv`, else a
//! comma. The first record is the column names. A field that is a number is a number, an empty one is empty, the rest is text.
use super::{QColumn, QType, RowEvent};
use crate::CellValue;
use std::{fs::File, io::{BufReader, Read}, path::Path};

/// The size of a delimited file that is read as a table (the query editor's limit); a larger one is streamed.
pub const MAX_TABLE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_COLUMNS: usize = 16_384;
const MAX_FIELD_BYTES: usize = 1024 * 1024;

/// Splits a UTF-8 byte stream into records. Quotes may span lines; a doubled quote inside quotes is one quote.
struct Records<R: Read> {
    bytes: std::io::Bytes<BufReader<R>>,
    delimiter: u8,
    started: bool,
    done: bool,
}

impl<R: Read> Records<R> {
    fn next_record(&mut self) -> Result<Option<Vec<String>>, String> {
        if self.done {
            return Ok(None);
        }
        let mut fields: Vec<Vec<u8>> = Vec::new();
        let mut field: Vec<u8> = Vec::new();
        let mut quoted = false;
        let mut was_quoted = false;
        let mut any = false;
        loop {
            let byte = match self.bytes.next() {
                Some(b) => Some(b.map_err(|error| error.to_string())?),
                None => None,
            };
            let Some(b) = byte else {
                self.done = true;
                if !any && fields.is_empty() && field.is_empty() {
                    return Ok(None);
                }
                break;
            };
            any = true;
            if field.len() > MAX_FIELD_BYTES {
                return Err("A field of the delimited file is over 1 MiB".into());
            }
            if quoted {
                if b == b'"' {
                    // A doubled quote is a quote; a single one ends the quoted part.
                    match self.bytes.next() {
                        Some(Ok(b'"')) => field.push(b'"'),
                        Some(Ok(next)) => {
                            quoted = false;
                            if next == self.delimiter {
                                fields.push(std::mem::take(&mut field));
                                was_quoted = false;
                            } else if next == b'\n' {
                                break;
                            } else if next != b'\r' {
                                field.push(next);
                            }
                        }
                        Some(Err(error)) => return Err(error.to_string()),
                        None => {
                            self.done = true;
                            break;
                        }
                    }
                } else {
                    field.push(b);
                }
            } else if b == b'"' && field.is_empty() && !was_quoted {
                quoted = true;
                was_quoted = true;
            } else if b == self.delimiter {
                fields.push(std::mem::take(&mut field));
                was_quoted = false;
            } else if b == b'\n' {
                break;
            } else if b != b'\r' {
                field.push(b);
            }
        }
        fields.push(field);
        if !self.started {
            self.started = true;
            if let Some(first) = fields.first_mut() {
                if first.starts_with(&[0xEF, 0xBB, 0xBF]) {
                    first.drain(..3);
                }
            }
        }
        fields.into_iter().map(|f| String::from_utf8(f).map_err(|_| "A delimited file over 64 MiB must be UTF-8".to_string())).collect::<Result<Vec<_>, _>>().map(Some)
    }
}

fn field_cell(field: String, typing: ibis_calc::input::CsvTyping) -> CellValue {
    typing.table_value(&field)
}

/// Reads the file record by record: the columns (the first record), then each following record as a row of the same width.
pub(super) fn stream_delimited(path: &Path, on_event: &mut dyn FnMut(RowEvent) -> Result<(), String>) -> Result<(), String> {
    if !path.is_file() {
        return Err("Select a local CSV or TSV file".into());
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let delimiter = if path.extension().and_then(|e| e.to_str()).is_some_and(crate::document_types::is_tsv) { b'\t' } else { b',' };
    let file = File::open(path).map_err(|error| format!("{name}: {error}"))?;
    stream_records(BufReader::new(file), delimiter, on_event).map_err(|error| format!("{name}: {error}"))
}

fn stream_records(reader: impl Read, delimiter: u8, on_event: &mut dyn FnMut(RowEvent) -> Result<(), String>) -> Result<(), String> {
    let mut records = Records { bytes: BufReader::new(reader).bytes(), delimiter, started: false, done: false };
    let head = records.next_record()?.ok_or("The file is empty")?;
    if head.is_empty() || head.len() > MAX_COLUMNS {
        return Err("The file has no columns or too many".into());
    }
    let width = head.len();
    let columns: Vec<QColumn> = head.into_iter().map(|name| QColumn { name, ty: QType::Any }).collect();
    on_event(RowEvent::Columns(&columns))?;
    // How a CSV's fields are typed (K0149: the setting).
    let typing = ibis_calc::input::CsvTyping::current();
    let mut line = 1usize;
    while let Some(record) = records.next_record()? {
        line += 1;
        if record.len() > width && record.iter().skip(width).any(|f| !f.is_empty()) {
            return Err(format!("Record {line} has more fields than the header"));
        }
        let mut row: Vec<CellValue> = record.into_iter().take(width).map(|f| field_cell(f, typing)).collect();
        row.resize(width, CellValue::Empty);
        on_event(RowEvent::Row(row))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &str, delimiter: u8) -> Result<(Vec<String>, Vec<Vec<CellValue>>), String> {
        let mut names = Vec::new();
        let mut out = Vec::new();
        stream_records(text.as_bytes(), delimiter, &mut |event| {
            match event {
                RowEvent::Columns(c) => names = c.iter().map(|c| c.name.clone()).collect(),
                RowEvent::Row(r) => out.push(r),
            }
            Ok(())
        })?;
        Ok((names, out))
    }

    #[test]
    fn quotes_newlines_bom_and_short_rows() {
        let (names, out) = rows("\u{feff}a,b,c\r\n1,\"x,\"\"y\"\"\nz\",\r\n2.5,t\r\n\r\n", b',').unwrap();
        assert_eq!(names, ["a", "b", "c"]);
        assert_eq!(out[0], [CellValue::Number(1.), CellValue::Text("x,\"y\"\nz".into()), CellValue::Empty]);
        assert_eq!(out[1], [CellValue::Number(2.5), CellValue::Text("t".into()), CellValue::Empty]);
        assert_eq!(out.len(), 3, "a blank line is a row of one empty field");
        assert!(rows("a\tb\n1\t2\t3\n", b'\t').is_err(), "more fields than the header");
        assert_eq!(rows("a,b\n1,2", b',').unwrap().1.len(), 1, "no newline at the end");
    }

    /// K0149 T10: a CSV the SQL panel and the datasets read as a table follows the setting: off, a number is the text (`007` stays `007`); on, a number is a number; empty is empty either way.
    #[test]
    fn the_setting_decides_whether_a_number_is_a_number() {
        let read = |on: bool| ibis_calc::input::with_csv_excel_compat(on, || rows("a,b,c\n007,12/31,\n1.5,x,y\n", b',').unwrap().1);
        let off = read(false);
        assert_eq!(off[0], [CellValue::Text("007".into()), CellValue::Text("12/31".into()), CellValue::Empty]);
        assert_eq!(off[1], [CellValue::Text("1.5".into()), CellValue::Text("x".into()), CellValue::Text("y".into())]);
        let on = read(true);
        assert_eq!(on[0], [CellValue::Number(7.0), CellValue::Text("12/31".into()), CellValue::Empty]);
        assert_eq!(on[1][0], CellValue::Number(1.5));
    }
}
