// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! `Workbooks.Open` and `Workbooks.OpenText` of a text file (GitHub issue #252, `tasks/doc/test-design/issue-252-vba-text-open-local.md`):
//! the bytes read in the code page Excel reads them in (`Origin`, the byte order mark), split by the delimiters Excel splits them by, and each
//! field typed as Excel types a field of a text file (a number, a date, with the number format it gives the cell). The rules are what
//! Microsoft 365 for Windows answered (`test/fixtures/issue252-vba/excel.windows.tsv`); the table of the code pages follows the reporter's
//! (Yuusuke9228, commit 663a1ae7 of his fork, measured on Japanese Windows), which Excel's answers here agree with.

use ibis_vba::HostError;

/// How the bytes are read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Coding {
    /// The byte order mark if there is one, else the system's code page (`Workbooks.Open`).
    SystemOrBom,
    /// A code page (`encoding_rs` by `codepage`'s table); a UTF-16 byte order mark still wins (Excel reads UTF-16 by its mark whatever the Origin).
    CodePage(u16),
    /// The IBM PC's code page 437 (not in `encoding_rs`).
    Dos437,
    /// ISO 8859-1 byte for byte.
    Latin1,
    /// US-ASCII: a byte above 127 is an error.
    Ascii,
    /// UTF-7 (code page 65000).
    Utf7,
    /// A .csv given to `OpenText` with an `Origin` other than the system's code page by number: each byte on its own, a character of the
    /// code page's single bytes (a lead byte of a double-byte page is `・`; a page with no single byte above 127, UTF-8, is ISO 8859-1).
    /// Excel's answers: sjis.csv with Origin 2 is 「・ｼ・O」, with 65001 the bytes as Latin-1; with 932 it is 「名前」.
    ByteByByte(u16),
}

fn refused() -> HostError {
    HostError::new(1004, "Method 'OpenText' of object 'Workbooks' failed")
}

/// The coding of `OpenText`'s `Origin` (`None`: not given). `ansi`: the system's ANSI code page.
pub(crate) fn open_text_coding(origin: Option<i32>, ansi: u16) -> Result<Coding, HostError> {
    Ok(match origin {
        // xlMacintosh, xlWindows, xlMSDOS and 0 are the system's code page (Japanese Windows: 932 for all four).
        None | Some(0..=3) => Coding::CodePage(ansi),
        // Japanese Windows reads the Western Windows, Mac and DOS Latin pages through its own code page (Excel's answers: 日本 for 850, 1252, 10000).
        Some(850 | 1252 | 10000) if is_double_byte(ansi) => Coding::CodePage(ansi),
        Some(437) => Coding::Dos437,
        Some(20127) => Coding::Ascii,
        Some(28591) => Coding::Latin1,
        Some(65000) => Coding::Utf7,
        // UTF-16 (1200, 1201), ISO-2022-JP (50220) and EUC-JP as 51932, and 4 (no code page) are refused.
        Some(1200 | 1201 | 50220 | 51932) => return Err(refused()),
        // Excel reads Turkish ISO 8859-9 as Windows-1254 (the same letters where the words are).
        Some(28599) => Coding::CodePage(1254),
        Some(page) => {
            let page = u16::try_from(page).map_err(|_| refused())?;
            if codepage::to_encoding(page).is_none() {
                return Err(refused());
            }
            Coding::CodePage(page)
        }
    })
}

/// The coding of `Open`'s `Origin`: only the platforms (xlMacintosh 1, xlWindows 2, xlMSDOS 3) are taken; a code page is error 1004.
pub(crate) fn open_coding(origin: Option<i32>, ansi: u16) -> Result<Coding, HostError> {
    match origin {
        None => Ok(Coding::SystemOrBom),
        Some(1..=3) => open_text_coding(origin, ansi),
        Some(_) => Err(HostError::new(1004, "Method 'Open' of object 'Workbooks' failed")),
    }
}

fn is_double_byte(page: u16) -> bool {
    matches!(page, 932 | 936 | 949 | 950)
}

/// The text of `bytes` read in `coding`, `ansi` being the system's code page.
pub(crate) fn decode(bytes: &[u8], coding: Coding, ansi: u16) -> Result<String, HostError> {
    // A UTF-16 file is read by its mark whatever the Origin (Excel's answers for utf16.txt: Origin 932, 2 and 65001 all read it).
    if let Some(text) = utf16_by_mark(bytes) {
        return Ok(text);
    }
    let page = match coding {
        Coding::SystemOrBom => {
            if let Some(rest) = bytes.strip_prefix(b"\xEF\xBB\xBF") {
                return Ok(String::from_utf8_lossy(rest).into_owned());
            }
            ansi
        }
        Coding::CodePage(page) => page,
        Coding::Dos437 => {
            return Ok(bytes.iter().map(|&b| if b < 128 { char::from(b) } else { DOS_HIGH[usize::from(b - 128)] }).collect());
        }
        Coding::Latin1 => return Ok(bytes.iter().copied().map(char::from).collect()),
        Coding::Ascii => {
            return if bytes.is_ascii() { Ok(bytes.iter().copied().map(char::from).collect()) } else { Err(refused()) };
        }
        Coding::Utf7 => return utf7(bytes).ok_or_else(refused),
        Coding::ByteByByte(page) => {
            let encoding = codepage::to_encoding(page).ok_or_else(refused)?;
            return Ok(bytes
                .iter()
                .map(|&b| {
                    let one = [b];
                    let (text, bad) = encoding.decode_without_bom_handling(&one);
                    match text.chars().next() {
                        Some(c) if !bad => c,
                        _ if is_double_byte(page) => '・',
                        _ => char::from(b),
                    }
                })
                .collect());
        }
    };
    let encoding = codepage::to_encoding(page).ok_or_else(refused)?;
    if is_double_byte(page) {
        return Ok(double_byte(bytes, |b| {
            let (text, bad) = encoding.decode_without_bom_handling(b);
            (!bad).then(|| text.into_owned())
        }));
    }
    // The code page as named: a UTF-8 mark under another code page is read as that page's characters (Excel: 932 on a file with the mark
    // shows the mark's bytes), and under 65001 it is the mark.
    let bytes = if page == 65001 { bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes) } else { bytes };
    Ok(encoding.decode_without_bom_handling(bytes).0.into_owned())
}

/// A double-byte code page as Windows reads it (MultiByteToWideChar): a lead byte takes the next byte with it whatever it is, a line break
/// too (Excel's answers: utf8.csv read in 932 loses the break after its first line, whose last byte 0x98 is a lead byte, and its second line
/// joins the first); a pair that is no character is `・`, the page's default character. A UTF-8 mark at the start is dropped (Excel's answers:
/// utf8bom.csv in 932 begins 「蜷榊燕」).
fn double_byte(bytes: &[u8], decode: impl Fn(&[u8]) -> Option<String>) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let mut out = String::with_capacity(bytes.len()); // limit-ok: sized by the text already held, not by a number read from a file
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b < 0x80 {
            out.push(char::from(b));
            i += 1;
            continue;
        }
        if let Some(one) = decode(&bytes[i..i + 1]) {
            out.push_str(&one);
            i += 1;
            continue;
        }
        // A lead byte (no character alone): the pair, or the default character for both.
        let end = (i + 2).min(bytes.len());
        match decode(&bytes[i..end]).filter(|two| two.chars().count() == 1) {
            Some(two) => out.push_str(&two),
            None => out.push('・'),
        }
        i = end;
    }
    out
}

fn utf16_by_mark(bytes: &[u8]) -> Option<String> {
    let (le, rest) = match bytes {
        [0xFF, 0xFE, rest @ ..] => (true, rest),
        [0xFE, 0xFF, rest @ ..] => (false, rest),
        _ => return None,
    };
    let units = rest.chunks_exact(2).map(|p| if le { u16::from_le_bytes([p[0], p[1]]) } else { u16::from_be_bytes([p[0], p[1]]) });
    Some(char::decode_utf16(units).map(|c| c.unwrap_or('\u{FFFD}')).collect())
}

/// How the fields are split.
#[derive(Clone, Debug, Default)]
pub(crate) struct Split {
    pub tab: bool,
    pub semicolon: bool,
    pub comma: bool,
    pub space: bool,
    pub other: Option<char>,
    pub consecutive: bool,
    /// The quote of a field (TextQualifier: 1 double, 2 single, -4142 none).
    pub quote: Option<char>,
}

impl Split {
    pub(crate) fn comma() -> Self {
        Self { comma: true, quote: Some('"'), ..Self::default() }
    }

    fn is_delimiter(&self, c: char) -> bool {
        (self.tab && c == '\t') || (self.semicolon && c == ';') || (self.comma && c == ',') || (self.space && c == ' ') || self.other == Some(c)
    }
}

/// The rows of `text`, each field as it is written (the quotes taken off). A quoted field may hold line breaks.
pub(crate) fn split_rows(text: &str, split: &Split, start_row: usize) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    let mut was_delimiter = false;
    while let Some(c) = chars.next() {
        if quoted {
            if Some(c) == split.quote {
                if chars.peek() == split.quote.as_ref() {
                    field.push(c);
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        if Some(c) == split.quote && field.is_empty() {
            quoted = true;
            was_delimiter = false;
            continue;
        }
        if c == '\r' || c == '\n' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
            was_delimiter = false;
            continue;
        }
        if split.is_delimiter(c) {
            if split.consecutive && was_delimiter {
                continue;
            }
            row.push(std::mem::take(&mut field));
            was_delimiter = true;
            continue;
        }
        was_delimiter = false;
        field.push(c);
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.into_iter().skip(start_row.saturating_sub(1)).collect()
}

// Upper half of the IBM PC code page 437 (the lower half is ASCII).
const DOS_HIGH: [char; 128] = [
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å', 'É', 'æ', 'Æ', 'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£',
    '¥', '₧', 'ƒ', 'á', 'í', 'ó', 'ú', 'ñ', 'Ñ', 'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»', '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕', '╣',
    '║', '╗', '╝', '╜', '╛', '┐', '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦', '╠', '═', '╬', '╧', '╨', '╤', '╥', '╙', '╘', '╒', '╓',
    '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐', '▀', 'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∞', 'φ', 'ε', '∩', '≡', '±', '≥', '≤',
    '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■', '\u{a0}',
];

/// UTF-7: shifted runs carry big-endian UTF-16 units in base64 without padding.
fn utf7(input: &[u8]) -> Option<String> {
    if !input.is_ascii() {
        return None;
    }
    let mut iter = input.iter().copied().peekable();
    let mut result = String::with_capacity(input.len()); // limit-ok: sized by the text already held, not by a number read from a file
    let mut units = Vec::new();
    while let Some(byte) = iter.next() {
        if byte != b'+' {
            result.push(char::from(byte));
            continue;
        }
        if iter.next_if_eq(&b'-').is_some() {
            result.push('+');
            continue;
        }
        units.clear();
        let (mut bits, mut count) = (0_u32, 0);
        while let Some(&next) = iter.peek() {
            let digit = match next {
                b'A'..=b'Z' => next - b'A',
                b'a'..=b'z' => next - b'a' + 26,
                b'0'..=b'9' => next - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => break,
            };
            iter.next();
            bits = (bits << 6) | u32::from(digit);
            count += 6;
            if count >= 16 {
                count -= 16;
                units.push((bits >> count) as u16);
                bits &= (1 << count) - 1;
            }
        }
        if units.is_empty() || bits != 0 || count > 4 {
            return None;
        }
        for ch in char::decode_utf16(units.iter().copied()) {
            result.push(ch.ok()?);
        }
        iter.next_if_eq(&b'-');
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins_as_excel_reads_them_on_japanese_windows() {
        let sjis = b"\x93\xfa\x96\x7b"; // 日本 in Shift_JIS
        for origin in [None, Some(0), Some(1), Some(2), Some(3), Some(850), Some(932), Some(1252), Some(10000)] {
            let coding = open_text_coding(origin, 932).unwrap();
            assert_eq!(decode(sjis, coding, 932).unwrap(), "日本", "{origin:?}");
        }
        for origin in [4, 1200, 1201, 50220, 51932] {
            assert_eq!(open_text_coding(Some(origin), 932).unwrap_err().number, 1004, "{origin}");
        }
        assert_eq!(open_coding(Some(65001), 932).unwrap_err().number, 1004);
        assert_eq!(decode(b"\xef\xbb\xbfA", Coding::SystemOrBom, 932).unwrap(), "A");
        assert_eq!(decode(b"\xff\xfeA\0", Coding::CodePage(932), 932).unwrap(), "A");
    }

    #[test]
    fn utf7_shift_boundaries() {
        assert_eq!(utf7(b"+- +Z3FOrA!+2D3eAA-").as_deref(), Some("+ 東京!😀"));
        assert!(utf7(b"+AAEAA-").is_none());
    }

    #[test]
    fn quoted_fields_and_start_row() {
        let rows = split_rows("a,\"1,234\"\r\nb,c\n", &Split::comma(), 1);
        assert_eq!(rows, vec![vec!["a".to_string(), "1,234".into()], vec!["b".into(), "c".into()]]);
        assert_eq!(split_rows("a\nb\n", &Split::comma(), 2), vec![vec!["b".to_string()]]);
    }
}

/// What `Open` or `OpenText` was asked for, as the host reads its arguments.
#[derive(Clone, Debug)]
pub(crate) struct TextImport {
    pub coding: Coding,
    pub split: Split,
    pub start_row: usize,
    /// `DecimalSeparator` and `ThousandsSeparator` (`OpenText`): a field is read as a number with these.
    pub decimal: Option<char>,
    pub thousands: Option<char>,
}

/// The workbook of a text file: one sheet named as the file without its extension, each field typed as Excel types it (a number, a date, a
/// logical value; with the number format Excel gives the cell: `1,234` is 1234 shown `#,##0`, `2026/12/22` is a date).
pub(crate) fn text_workbook(path: &std::path::Path, bytes: &[u8], import: &TextImport, ansi: u16) -> Result<crate::protocol::WorkbookSnapshot, HostError> {
    use crate::protocol::{CellSnapshot, CellValJson, SheetSnapshot, WorkbookSnapshot};
    use ibis_calc::input::{Typed, parse_imported};
    let text = decode(bytes, import.coding, ansi)?;
    let rows = split_rows(&text, &import.split, import.start_row);
    let mut cells = Vec::new();
    for (r, row) in rows.iter().enumerate() {
        for (c, field) in row.iter().enumerate() {
            if field.is_empty() {
                continue;
            }
            let field = match (import.decimal, import.thousands) {
                (None, None) => field.clone(),
                (decimal, thousands) => with_separators(field, decimal.unwrap_or('.'), thousands.unwrap_or(',')),
            };
            let (value, number_format) = match parse_imported(&field, false) {
                Typed::Value(v, format) => (v, format.map(str::to_owned)),
                // A field that looks like a formula is the text it is (a text file's field is data).
                Typed::Formula(_) => (ibis_calc::CellValue::Text(field.clone()), None),
            };
            let value = match value {
                ibis_calc::CellValue::Number(n) => CellValJson::Number(n),
                ibis_calc::CellValue::Bool(b) => CellValJson::Bool(b),
                ibis_calc::CellValue::Error(e) => CellValJson::Error(e.to_string()),
                ibis_calc::CellValue::Text(t) => CellValJson::Text(t),
                ibis_calc::CellValue::Empty => continue,
            };
            cells.push(CellSnapshot { row: r as u32, col: c as u32, value, number_format, ..CellSnapshot::default() });
        }
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let sheet = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Sheet1".into());
    Ok(WorkbookSnapshot {
        name,
        path: Some(path.to_string_lossy().into_owned()),
        sheets: vec![SheetSnapshot { name: sheet.clone(), code_name: sheet, cells, ..SheetSnapshot::shown() }],
        ..WorkbookSnapshot::default()
    })
}

/// `field` with its separators put as the reader takes them (`.` and `,`), when it is a number written with `decimal` and `thousands`.
fn with_separators(field: &str, decimal: char, thousands: char) -> String {
    let t = field.trim();
    let numeric = !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || c == decimal || c == thousands || matches!(c, '-' | '+' | '%' | 'E' | 'e'));
    if !numeric {
        return field.to_owned();
    }
    t.chars()
        .filter(|&c| c != thousands)
        .map(|c| if c == decimal { '.' } else { c })
        .collect()
}

/// `Workbooks.Open`'s parameters, in order.
pub(crate) const OPEN_PARAMETERS: [&str; 15] = [
    "filename", "updatelinks", "readonly", "format", "password", "writerespassword", "ignorereadonlyrecommended", "origin", "delimiter",
    "editable", "notify", "converter", "addtomru", "local", "corruptload",
];

/// `Workbooks.OpenText`'s parameters, in order.
pub(crate) const OPEN_TEXT_PARAMETERS: [&str; 18] = [
    "filename", "origin", "startrow", "datatype", "textqualifier", "consecutivedelimiter", "tab", "semicolon", "comma", "space", "other",
    "otherchar", "fieldinfo", "textvisuallayout", "decimalseparator", "thousandsseparator", "trailingminusnumbers", "local",
];
