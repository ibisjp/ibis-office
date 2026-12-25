// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! CSV / TSV: opened as a workbook of one sheet (the values read as Excel reads
//! them: numbers, dates, percentages and formulas as typed), supporting UTF-8
//! (with or without BOM), UTF-16, and Shift_JIS (CP932); with auto-detected
//! delimiters (comma, tab, semicolon), and writing sheets as CSV or TSV.

use ibis_calc::input::Typed;
use ibis_doc_model::{CellValue, Presentation};

use crate::Error;

pub use encoding_rs;

/// Character encodings supported for CSV / TSV export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CsvEncoding {
    /// UTF-8 with a BOM (\xEF\xBB\xBF) - Excel default 「CSV UTF-8」
    #[default]
    Utf8Bom,
    /// UTF-8 without a BOM
    Utf8,
    /// Shift_JIS (CP932 / Windows-31J) - Japanese Windows Excel 「CSV (コンマ区切り)」
    ShiftJis,
}

/// Encodes `text` as Shift_JIS (CP932 / Windows-31J) bytes.
pub fn encode_sjis(text: &str) -> Vec<u8> {
    let (cow, _, _) = encoding_rs::SHIFT_JIS.encode(text);
    cow.into_owned()
}


/// Options for exporting a sheet to delimited text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CsvOptions {
    pub encoding: CsvEncoding,
    pub delimiter: char,
}

impl Default for CsvOptions {
    fn default() -> Self {
        Self {
            encoding: CsvEncoding::Utf8Bom,
            delimiter: ',',
        }
    }
}

/// Whether `data` is not a ZIP package (so taken for CSV/text data).
pub fn is_csv(data: &[u8]) -> bool {
    !data.starts_with(b"PK\x03\x04")
}

/// Decodes CSV bytes into a UTF-8 string.
/// Supports UTF-8 (with or without BOM), UTF-16LE/BE (with BOM),
/// and Shift_JIS (CP932 / Windows-31J).
pub fn decode(data: &[u8]) -> Result<String, Error> {
    if let Some(stripped) = data.strip_prefix(b"\xEF\xBB\xBF") {
        return String::from_utf8(stripped.to_vec())
            .map_err(|e| Error::new(format!("UTF-8 CSV の読み込みに失敗しました: {e}")));
    }
    if let Some(stripped) = data.strip_prefix(b"\xFF\xFE") {
        let (cow, _, had_errors) = encoding_rs::UTF_16LE.decode(stripped);
        if !had_errors {
            return Ok(cow.into_owned());
        }
    }
    if let Some(stripped) = data.strip_prefix(b"\xFE\xFF") {
        let (cow, _, had_errors) = encoding_rs::UTF_16BE.decode(stripped);
        if !had_errors {
            return Ok(cow.into_owned());
        }
    }
    // Try valid UTF-8
    if let Ok(s) = std::str::from_utf8(data) {
        return Ok(s.to_string());
    }
    // Try Shift_JIS (CP932)
    let (cow, _, had_errors) = encoding_rs::SHIFT_JIS.decode(data);
    if !had_errors {
        return Ok(cow.into_owned());
    }
    Err(Error::new("CSVの文字コードを判定できませんでした（UTF-8 または Shift_JIS 形式である必要があります）"))
}

/// The character encoding the text file is read in (テキスト/CSV から の
/// ファイル元): found from the bytes (自動), or the one chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextEncoding {
    #[default]
    Auto,
    Utf8,
    /// Shift_JIS (CP932 / Windows-31J).
    ShiftJis,
    /// UTF-16 (little endian unless the byte order mark says big endian).
    Utf16,
}

/// Decodes `data` in the chosen encoding; a byte order mark of UTF-8 or
/// UTF-16 is left out. A byte that is not valid in it is an error (the
/// text file would be shown garbled).
pub fn decode_as(data: &[u8], encoding: TextEncoding) -> Result<String, Error> {
    let fail = |name: &str| Error::new(format!("{name} として読み込めませんでした"));
    match encoding {
        TextEncoding::Auto => decode(data),
        TextEncoding::Utf8 => {
            let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
            String::from_utf8(data.to_vec()).map_err(|_| fail("UTF-8"))
        }
        TextEncoding::ShiftJis => {
            let (cow, _, had_errors) = encoding_rs::SHIFT_JIS.decode(data);
            if had_errors { Err(fail("Shift_JIS")) } else { Ok(cow.into_owned()) }
        }
        TextEncoding::Utf16 => {
            let (enc, body) = match data.strip_prefix(b"\xFE\xFF") {
                Some(rest) => (encoding_rs::UTF_16BE, rest),
                None => (encoding_rs::UTF_16LE, data.strip_prefix(b"\xFF\xFE").unwrap_or(data)),
            };
            let (cow, _, had_errors) = enc.decode(body);
            if had_errors { Err(fail("UTF-16")) } else { Ok(cow.into_owned()) }
        }
    }
}

/// What a text file is read with (テキスト/CSV から): the encoding, the
/// delimiter (`None`: found from the text), and the row to start from
/// (1 for the first), the rows before it left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportOptions {
    pub encoding: TextEncoding,
    pub delimiter: Option<char>,
    pub start_row: usize,
    /// Fixed-width columns: each line is cut before the characters at these positions (from 0, rising); an empty
    /// list has them found from the text ([`detect_fixed_breaks`]). `None` reads delimited fields.
    pub fixed: Option<Vec<usize>>,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self { encoding: TextEncoding::Auto, delimiter: None, start_row: 1, fixed: None }
    }
}

/// Where the columns of a text in fixed-width columns begin: a position where, in every one of the first lines, the
/// character before is blank (or past the line's end) and one of the lines has a character, after something.
pub fn detect_fixed_breaks(text: &str, start_row: usize) -> Vec<usize> {
    let lines: Vec<Vec<char>> = text.lines().skip(start_row.max(1) - 1).take(200).filter(|l| !l.trim().is_empty()).map(|l| l.chars().collect()).collect();
    let width = lines.iter().map(Vec::len).max().unwrap_or(0);
    let blank = |c: usize| lines.iter().all(|l| l.get(c).is_none_or(|ch| ch.is_whitespace()));
    let mut out = Vec::new();
    let mut seen_text = false;
    for c in 0..width {
        if !blank(c) {
            if seen_text && c > 0 && blank(c - 1) {
                out.push(c);
            }
            seen_text = true;
        }
    }
    out
}

/// The line `line` cut before the characters at `breaks`, each part without its blanks at the ends (parts past the end
/// of the line are left out, as Excel does).
pub fn split_fixed(line: &str, breaks: &[usize]) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let (mut out, mut start) = (Vec::new(), 0);
    for &b in breaks {
        if b <= start || b >= chars.len() {
            continue;
        }
        out.push(chars[start..b].iter().collect::<String>().trim().to_string());
        start = b;
    }
    out.push(chars[start..].iter().collect::<String>().trim().to_string());
    out
}

/// A text file read: its records (from the start row), and the delimiter used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    pub rows: Vec<Vec<String>>,
    pub delimiter: char,
}

/// The records of a text file as `options` say.
pub fn import(data: &[u8], options: &ImportOptions) -> Result<Imported, Error> {
    let text = decode_as(data, options.encoding)?;
    if let Some(breaks) = &options.fixed {
        let skip = options.start_row.max(1) - 1;
        let breaks = if breaks.is_empty() { detect_fixed_breaks(&text, options.start_row) } else { breaks.clone() };
        let rows = text.lines().skip(skip).map(|l| split_fixed(l, &breaks)).collect();
        return Ok(Imported { rows, delimiter: ' ' });
    }
    let delimiter = options.delimiter.unwrap_or_else(|| detect_delimiter(&text));
    let rows = parse_with_delimiter(&text, delimiter).into_iter().skip(options.start_row.max(1) - 1).collect();
    Ok(Imported { rows, delimiter })
}

/// Detects the field delimiter: comma (`,`), tab (`\t`), or semicolon (`;`).
pub fn detect_delimiter(text: &str) -> char {
    let mut comma_count = 0usize;
    let mut tab_count = 0usize;
    let mut semicolon_count = 0usize;
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    let mut lines = 0;

    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                }
                '"' => quoted = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => quoted = true,
            ',' => comma_count += 1,
            '\t' => tab_count += 1,
            ';' => semicolon_count += 1,
            '\n' | '\r' => {
                lines += 1;
                if lines >= 50 {
                    break;
                }
            }
            _ => {}
        }
    }

    // As many commas as semicolons (`1,5;2,5` is a line of two numbers of a decimal comma, `1;5,2` the same of a decimal point): the region's list separator decides (Excel
    // takes only that one; here a file with a clear majority of the other is read by the other).
    let region_list = ibis_calc::region::current().list_separator;
    if tab_count > 0 && tab_count >= comma_count && tab_count >= semicolon_count {
        '\t'
    } else if semicolon_count > 0 && (semicolon_count > comma_count || (semicolon_count == comma_count && region_list == ';')) {
        ';'
    } else {
        ','
    }
}

/// Iterator yielding records of fields separated by `delimiter`.
pub struct CsvRecordIter<'a> {
    text: &'a str,
    pos: usize,
    delimiter: char,
    field: String,
    record: Vec<String>,
    quoted: bool,
    finished: bool,
}

impl<'a> CsvRecordIter<'a> {
    pub fn new(text: &'a str, delimiter: char) -> Self {
        Self {
            text,
            pos: 0,
            delimiter,
            field: String::new(),
            record: Vec::new(),
            quoted: false,
            finished: false,
        }
    }

    /// The current byte offset into the underlying text.
    pub fn position(&self) -> usize {
        self.pos
    }
}

impl<'a> Iterator for CsvRecordIter<'a> {
    type Item = Vec<String>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.finished {
            return None;
        }
        let text = self.text;
        let delimiter = self.delimiter;
        while self.pos < text.len() {
            let s = &text[self.pos..];
            let mut chars = s.chars();
            let c = chars.next().unwrap();
            let len = c.len_utf8();
            self.pos += len;

            if self.quoted {
                if c == '"' {
                    if chars.next() == Some('"') {
                        self.field.push('"');
                        self.pos += 1;
                    } else {
                        self.quoted = false;
                    }
                } else {
                    self.field.push(c);
                }
                continue;
            }

            match c {
                '"' if self.field.is_empty() => self.quoted = true,
                c if c == delimiter => self.record.push(std::mem::take(&mut self.field)),
                '\r' if chars.next() == Some('\n') => {
                    self.pos += 1;
                    self.record.push(std::mem::take(&mut self.field));
                    return Some(std::mem::take(&mut self.record));
                }
                '\n' | '\r' => {
                    self.record.push(std::mem::take(&mut self.field));
                    return Some(std::mem::take(&mut self.record));
                }
                _ => self.field.push(c),
            }
        }
        self.finished = true;
        if !self.field.is_empty() || !self.record.is_empty() {
            self.record.push(std::mem::take(&mut self.field));
            Some(std::mem::take(&mut self.record))
        } else {
            None
        }
    }
}

/// Records of fields separated by `delimiter`: quotes around a field, `""` for a
/// quote inside one, CRLF or LF between records.
pub fn parse_with_delimiter(text: &str, delimiter: char) -> Vec<Vec<String>> {
    CsvRecordIter::new(text, delimiter).collect()
}

/// Records of fields: automatically detects delimiter (comma, tab, semicolon).
pub fn parse(text: &str) -> Vec<Vec<String>> {
    let delimiter = detect_delimiter(text);
    parse_with_delimiter(text, delimiter)
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub(crate) fn column_name(mut n: u32) -> String {
    let mut s = String::new();
    n += 1;
    while n > 0 {
        let r = (n - 1) % 26;
        s.insert(0, (b'A' + r as u8) as char);
        n = (n - 1) / 26;
    }
    s
}

/// The family a text file's cells are shown in unless another is chosen.
pub const DEFAULT_FONT: &str = "游ゴシック";

/// A workbook (`.xlsx` bytes) of one sheet named `name` holding the CSV/TSV values.
pub fn workbook_from(text: &str, name: &str) -> Result<Vec<u8>, Error> {
    let delimiter = detect_delimiter(text);
    workbook_from_with_delimiter(text, name, delimiter)
}

/// The font a text file's cells are shown in (#243): the family and the size in points. The workbook's default font is this one, so
/// the rows are fitted to it as to any workbook's.
#[derive(Clone, Debug, PartialEq)]
pub struct CsvFont {
    pub name: String,
    pub size_pt: f32,
}

/// A workbook (`.xlsx` bytes) of one sheet named `name` holding the delimited values.
pub fn workbook_from_with_delimiter(text: &str, name: &str, delimiter: char) -> Result<Vec<u8>, Error> {
    workbook_from_with_font(text, name, delimiter, None)
}

/// As `workbook_from_with_delimiter`, with the default font `font` (None: 游ゴシック 12 pt, the usual).
pub fn workbook_from_with_font(text: &str, name: &str, delimiter: char, font: Option<&CsvFont>) -> Result<Vec<u8>, Error> {
    workbook_build(text, name, delimiter, font, None, None, false, ibis_calc::input::CsvTyping::EXCEL)
}

/// As `workbook_from_with_delimiter`, for a CSV or TSV a user's file holds: its fields are typed as the setting says (K0149: `xlsx.csv.excel-compat`, off by default: every field stays text).
pub fn workbook_from_file(text: &str, name: &str, delimiter: char) -> Result<Vec<u8>, Error> {
    workbook_build(text, name, delimiter, None, None, None, false, ibis_calc::input::CsvTyping::current())
}

/// A new, empty workbook (ファイル > 新規作成) with Microsoft 365's "Office" theme (GitHub issue #290, Japanese defaults).
pub fn blank_workbook() -> Result<Vec<u8>, Error> {
    blank_workbook_for_locale("ja")
}

/// As `blank_workbook`; with `right_to_left` its sheet runs right to left (a new workbook of a Hebrew or Arabic UI, K0129 Q2).
pub fn blank_workbook_for(right_to_left: bool) -> Result<Vec<u8>, Error> {
    blank_workbook_for_locale(if right_to_left { "ar" } else { "ja" })
}

/// A new, empty workbook tailored to the UI `locale` (19 languages + future `pl` + non-CJK fallback; #434).
pub fn blank_workbook_for_locale(locale: &str) -> Result<Vec<u8>, Error> {
    let d = crate::LocaleDefaults::for_locale(locale);
    workbook_build(
        "",
        &crate::sheet_name(1),
        ',',
        None,
        Some(d),
        Some(crate::new_file::theme_365_for_locale(&d)),
        d.right_to_left,
        ibis_calc::input::CsvTyping::EXCEL,
    )
}

/// The empty workbook another kind of file (DPC, UKE, the review of an SBOM) is read into. As a text file's, in 游ゴシック 12 pt: how such a file looks does not follow the size of new
/// workbooks (K0418).
pub(crate) fn workbook_for_import() -> Result<Vec<u8>, Error> {
    let theme = crate::new_file::theme_365_for_locale(&crate::LocaleDefaults::for_locale("ja"));
    workbook_build("", &crate::sheet_name(1), ',', None, None, Some(theme), false, ibis_calc::input::CsvTyping::EXCEL)
}

fn workbook_build(
    text: &str,
    name: &str,
    delimiter: char,
    font: Option<&CsvFont>,
    locale: Option<crate::LocaleDefaults>,
    theme: Option<String>,
    right_to_left: bool,
    typing: ibis_calc::input::CsvTyping,
) -> Result<Vec<u8>, Error> {
    let records = parse_with_delimiter(text, delimiter);
    // Number formats the values take (as typing them gives), by code.
    let mut formats: Vec<String> = Vec::new();
    let mut rows = String::new();
    for (r, record) in records.iter().enumerate() {
        let mut cells = String::new();
        for (c, field) in record.iter().enumerate() {
            if field.is_empty() {
                continue;
            }
            let at = format!("{}{}", column_name(c as u32), r + 1);
            match typing.parse(field, false) {
                Typed::Formula(f) => cells.push_str(&format!(r#"<c r="{at}"><f>{}</f></c>"#, escape(&ibis_calc::formula::to_file(&f)))),
                Typed::Value(v, format) => {
                    let style = match format {
                        Some(code) => {
                            let i = formats.iter().position(|f| f == code).unwrap_or_else(|| {
                                formats.push(code.to_string());
                                formats.len() - 1
                            });
                            format!(r#" s="{}""#, i + 1)
                        }
                        None => String::new(),
                    };
                    match v {
                        CellValue::Number(n) => cells.push_str(&format!(r#"<c r="{at}"{style}><v>{}</v></c>"#, ibis_calc::eval::number_to_text(n))),
                        CellValue::Bool(b) => cells.push_str(&format!(r#"<c r="{at}" t="b"><v>{}</v></c>"#, u8::from(b))),
                        CellValue::Text(t) => cells.push_str(&format!(r#"<c r="{at}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#, escape(&t))),
                        CellValue::Error(e) => cells.push_str(&format!(r#"<c r="{at}" t="e"><v>{}</v></c>"#, e.as_str())),
                        CellValue::Empty => {}
                    }
                }
            }
        }
        rows.push_str(&format!(r#"<row r="{}">{cells}</row>"#, r + 1));
    }
    let num_fmts: String = formats.iter().enumerate().map(|(i, f)| format!(r#"<numFmt numFmtId="{}" formatCode="{}"/>"#, 164 + i, escape(f))).collect();
    let xfs: String = (0..formats.len()).map(|i| format!(r#"<xf numFmtId="{}" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1" applyAlignment="1"><alignment vertical="center"/></xf>"#, 164 + i)).collect();
    // The usual font, or the one chosen (#243), or the UI locale's default (#434). Non-Japanese
    // locale defaults omit `<scheme val="minor"/>` so `xlsx.rs`'s Japanese scheme resolver never
    // overrides `Calibri` / `DengXian` / `Microsoft JhengHei` / `Malgun Gothic` with `游ゴシック`.
    let (font_xml, row_height, normal_style_name) = match (font, locale) {
        (Some(f), _) => (
            format!(r#"<font><sz val="{}"/><color theme="1"/><name val="{}"/><family val="2"/><charset val="128"/></font>"#, f.size_pt, escape(&f.name)),
            format!("{}", (f.size_pt as f64 * 20.0 / 12.0 * 4.0).ceil() / 4.0),
            "標準", // i18n-ok（日本語 Excel 既定のセルスタイル名）
        ),
        (None, Some(d)) => (
            format!(
                r#"<font><sz val="{}"/><color theme="1"/><name val="{}"/><family val="2"/><charset val="{}"/>{}</font>"#,
                d.xlsx_size_pt,
                escape(d.xlsx_font),
                d.xlsx_charset,
                if d.is_japanese { r#"<scheme val="minor"/>"# } else { "" },
            ),
            d.xlsx_row_height.to_string(),
            d.xlsx_normal_style_name,
        ),
        // A text file, and what is read into a workbook of ours: 12 pt, not the 11 pt of a new workbook (K0418).
        (None, None) => (
            r#"<font><sz val="12"/><color theme="1"/><name val="游ゴシック"/><family val="2"/><charset val="128"/><scheme val="minor"/></font>"#.to_string(),
            "20".to_string(),
            "標準", // i18n-ok（日本語 Excel 既定のセルスタイル名）
        ),
    };
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">{}<fonts count="1">{font_xml}</fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"><alignment vertical="center"/></xf></cellStyleXfs><cellXfs count="{}"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"><alignment vertical="center"/></xf>{xfs}</cellXfs><cellStyles count="1"><cellStyle name="{normal_style_name}" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#,
        if formats.is_empty() { String::new() } else { format!(r#"<numFmts count="{}">{num_fmts}</numFmts>"#, formats.len()) },
        formats.len() + 1
    );
    // K0418: a new Japanese workbook says no width of its columns, as Excel's: the width is worked out from the typeface's digit (`xlsx::base_column_width`, 72 px).
    let base_columns = if locale.is_some_and(|d| d.is_japanese) { "" } else { "baseColWidth=\"10\" " };
    let right_to_left_attr = if right_to_left { "rightToLeft=\"1\" " } else { "" };
    let sheet = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><dimension ref="A1"/><sheetViews><sheetView {right_to_left_attr}tabSelected="1" workbookViewId="0"/></sheetViews><sheetFormatPr {base_columns}defaultRowHeight="{row_height}" customHeight="1"/><sheetData>{rows}</sheetData><pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/></worksheet>"#
    );
    let mut parts: Vec<(&str, String)> = vec![
        ("[Content_Types].xml", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/></Types>"#.to_string()),
        ("_rels/.rels", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.to_string()),
        ("xl/workbook.xml", format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><bookViews><workbookView/></bookViews><sheets><sheet name="{}" sheetId="1" r:id="rId1"/></sheets><calcPr calcId="191029" fullCalcOnLoad="1"/></workbook>"#, escape(name))),
        ("xl/_rels/workbook.xml.rels", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#.to_string()),
        ("xl/worksheets/sheet1.xml", sheet),
        ("xl/styles.xml", styles),
    ];
    if let Some(theme) = theme {
        for (part, xml) in parts.iter_mut() {
            match *part {
                "[Content_Types].xml" => *xml = xml.replace("</Types>", r#"<Override PartName="/xl/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/></Types>"#),
                "xl/_rels/workbook.xml.rels" => *xml = xml.replace("</Relationships>", r#"<Relationship Id="rIdTheme" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/></Relationships>"#),
                _ => {}
            }
        }
        parts.push(("xl/theme/theme1.xml", theme));
    }
    let mut writer = ibis_ooxml::zip::Writer::new();
    for (name, xml) in parts {
        writer.add(name, ibis_ooxml::zip::EntryMeta::default(), xml.as_bytes()).map_err(|e| Error::new(format!("{e}")))?;
    }
    writer.finish().map_err(|e| Error::new(format!("{e}")))
}

/// The sheet at slide index `slide` of a workbook as CSV: UTF-8 with a
/// BOM, CRLF between records, each cell's text as it shows, quoted when it
/// holds a comma, a quote or a line break.
pub fn sheet_to_csv(presentation: &Presentation, slide: usize) -> Vec<u8> {
    sheet_to_delimited(presentation, slide, CsvOptions::default())
}

/// The sheet at slide index `slide` of a workbook as TSV (tab-separated values):
/// UTF-8 with a BOM, CRLF between records.
pub fn sheet_to_tsv(presentation: &Presentation, slide: usize) -> Vec<u8> {
    sheet_to_delimited(
        presentation,
        slide,
        CsvOptions {
            encoding: CsvEncoding::Utf8Bom,
            delimiter: '\t',
        },
    )
}

/// The sheet at slide index `slide` of a workbook as Shift_JIS CSV (standard Japanese
/// Excel CSV format): CRLF between records.
pub fn sheet_to_csv_sjis(presentation: &Presentation, slide: usize) -> Vec<u8> {
    sheet_to_delimited(
        presentation,
        slide,
        CsvOptions {
            encoding: CsvEncoding::ShiftJis,
            delimiter: ',',
        },
    )
}

/// The sheet at slide index `slide` formatted with custom encoding and delimiter options.
pub fn sheet_to_delimited(presentation: &Presentation, slide: usize, options: CsvOptions) -> Vec<u8> {
    let mut text = String::new();
    if let Some(sheet) = presentation.slides.get(slide).and_then(ibis_doc_model::sheet_calc::sheet_of_slide) {
        let (rows, columns) = sheet.cells.iter().filter(|c| !c.text.is_empty()).fold((0, 0), |(r, c), x| (r.max(x.row + 1), c.max(x.column + 1)));
        let delimiter_str = options.delimiter.to_string();
        for row in 0..rows {
            let fields: Vec<String> = (0..columns)
                .map(|column| {
                    let cell_text = sheet.cell(row, column).map_or(String::new(), |c| c.text.clone());
                    if cell_text.contains([options.delimiter, '"', '\n', '\r']) {
                        format!("\"{}\"", cell_text.replace('"', "\"\""))
                    } else {
                        cell_text
                    }
                })
                .collect();
            text.push_str(&fields.join(&delimiter_str));
            text.push_str("\r\n");
        }
    }
    match options.encoding {
        CsvEncoding::Utf8Bom => {
            // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
            let mut bytes = Vec::with_capacity(3 + text.len());
            bytes.extend_from_slice(b"\xEF\xBB\xBF");
            bytes.extend_from_slice(text.as_bytes());
            bytes
        }
        CsvEncoding::Utf8 => text.into_bytes(),
        CsvEncoding::ShiftJis => {
            let (cow, _, _) = encoding_rs::SHIFT_JIS.encode(&text);
            cow.into_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_text_file_is_read_in_the_chosen_encoding_and_delimiter() {
        let sjis = encode_sjis("品名;数量\r\nりんご;3\r\n");
        assert!(decode_as(&sjis, TextEncoding::Utf8).is_err(), "Shift_JIS bytes are not UTF-8");
        let got = import(&sjis, &ImportOptions { encoding: TextEncoding::ShiftJis, ..Default::default() }).unwrap();
        assert_eq!(got.delimiter, ';');
        assert_eq!(got.rows, vec![vec!["品名", "数量"], vec!["りんご", "3"]]);
        // The delimiter chosen, and the first rows left out.
        let got = import(b"title\n\na b\nc d\n", &ImportOptions { delimiter: Some(' '), start_row: 3, ..Default::default() }).unwrap();
        assert_eq!(got.rows, vec![vec!["a", "b"], vec!["c", "d"]]);
        // UTF-16 with a byte order mark.
        let mut utf16 = vec![0xFF, 0xFE];
        utf16.extend("x,y".encode_utf16().flat_map(|u| u.to_le_bytes()));
        assert_eq!(import(&utf16, &ImportOptions { encoding: TextEncoding::Utf16, ..Default::default() }).unwrap().rows, vec![vec!["x", "y"]]);
        assert_eq!(decode_as(b"\xEF\xBB\xBFabc", TextEncoding::Utf8).unwrap(), "abc");
    }

    use super::*;

    /// The sheet of an opened workbook (the first slide's).
    fn sheet_of(presentation: &Presentation) -> ibis_doc_model::Sheet {
        presentation.slides[0].shapes.iter().find_map(|s| if let ibis_doc_model::ShapeKind::Sheet(sheet) = &s.kind { Some((**sheet).clone()) } else { None }).expect("a sheet")
    }

    /// A text file is opened by making the cells from its records; that must give what writing the workbook and reading it gives.
    #[test]
    fn opening_a_text_file_gives_what_reading_its_workbook_gives() {
        let mut text = String::from("Date,Name,Qty,Rate,Flag,Note,Formula
");
        for i in 0..25_000 {
            text.push_str(&format!("2000/1/{},item {i},{},{}.5%,{},\"line one
line two {i}\",=B{}
", i % 28 + 1, i * 7, i % 100, if i % 2 == 0 { "TRUE" } else { "x" }, i + 1));
        }
        text.push_str(",,,,,
 12,\"a \"\"quoted\"\" cell\",#N/A,1e3,0.1234567890123456789,,
");
        let (old, _) = {
            let o = crate::open(workbook_from(&text, "Sheet1").unwrap()).unwrap();
            (sheet_of(&o.presentation), ())
        };
        let new = crate::open(text.clone().into_bytes()).unwrap();
        let (mut old, new_sheet) = (old, sheet_of(&new.presentation));
        // The formats the old way wrote into its workbook (numbered from 1) are not in the empty workbook the new way saves into: its styles say none.
        for style in &mut old.styles {
            style.xf = style.xf.filter(|&xf| xf == 0);
            // A text file opened sits its cells at the top (issue #17); the workbook written from it does not say so.
            style.vertical = ibis_doc_model::CellVerticalAlign::Top;
            style.vertical_set = true;
        }
        assert_eq!(old.cells.len(), new_sheet.cells.len());
        for (a, b) in old.cells.iter().zip(&new_sheet.cells) {
            assert_eq!(a, b);
        }
        assert_eq!(old.styles, new_sheet.styles);
        assert_eq!(old.rows, new_sheet.rows);
        assert_eq!(old.columns, new_sheet.columns);
        assert!(old == new_sheet, "the rest of the sheet differs");
    }

    /// A cell of about 100 lines (a quoted cell of a text file) makes its row as high as Excel's automatic height goes (409.5 pt), not the 2,000 pt its lines add up to; the rows around it are as high as one line.
    #[test]
    fn a_cell_of_many_lines_makes_a_row_no_higher_than_excels_most() {
        let lines: Vec<String> = (0..100).map(|i| format!("line {i}")).collect();
        let text = format!("a,b\r\nx,y\r\nz,\"{}\"\r\nw,v\r\n", lines.join("\n"));
        let opened = crate::open(text.into_bytes()).unwrap();
        let sheet = sheet_of(&opened.presentation);
        let most = (409.5 * 12700.0) as i64;
        assert_eq!(sheet.rows[2] as i64, most);
        assert!((sheet.rows[1] as i64) < most / 10 && (sheet.rows[3] as i64) < most / 10);
    }

    /// Saving the opened text file as a workbook keeps its cells (the opened workbook holds none of them, they are changes).
    #[test]
    fn a_text_file_saved_as_a_workbook_keeps_its_cells() {
        let text = "a,b,c
1,2.5,x
2000/1/5,10%,\"p
q\"
";
        let opened = crate::open(text.as_bytes().to_vec()).unwrap();
        let saved = opened.source.save(&opened.presentation, crate::save::SaveOptions::default()).unwrap();
        let again = crate::open(saved).unwrap();
        let (a, b) = (sheet_of(&opened.presentation), sheet_of(&again.presentation));
        assert_eq!(a.cells.len(), b.cells.len());
        for (x, y) in a.cells.iter().zip(&b.cells) {
            assert_eq!((x.row, x.column, &x.value, &x.text), (y.row, y.column, &y.value, &y.text));
        }
    }

    #[test]
    fn records() {
        assert_eq!(parse("a,b\r\n\"c,d\",\"e\"\"f\"\n"), vec![vec!["a", "b"], vec!["c,d", "e\"f"]]);
        assert_eq!(parse("1,,3"), vec![vec!["1", "", "3"]]);
    }

    /// K0418: a new Japanese workbook has the size, the rows and the columns Microsoft Excel 365 (Windows, ja-JP) makes one with (`scripts/corpus/k0418_excel_new_book_win.ps1`: 11 pt, 18.75 pt,
    /// 72 px); a text file and the other files read into a workbook of ours look as before, and so do the new workbooks of the other languages.
    #[test]
    fn a_new_japanese_workbook_is_as_excels_and_what_is_opened_is_as_before() {
        let look = |bytes: Vec<u8>| {
            let package = ibis_ooxml::Package::open(bytes.clone()).unwrap();
            let format = String::from_utf8(package.read("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
            let format = format.split("<sheetFormatPr ").nth(1).unwrap().split("/>").next().unwrap().to_string();
            let presentation = crate::save::open(bytes).unwrap().presentation;
            let sheet = sheet_of(&presentation);
            (presentation.workbook.as_ref().unwrap().default_style.as_ref().unwrap().font_size, sheet.default_row as f64 / 12_700.0, (sheet.default_column as f64 / 9525.0).round(), format)
        };
        let new = look(blank_workbook_for_locale("ja").unwrap());
        assert_eq!((new.0, new.3.as_str()), (1100, r#"defaultRowHeight="18.75" customHeight="1""#));
        assert_eq!(new, look(blank_workbook().unwrap()));
        #[cfg(windows)]
        assert_eq!((new.1, new.2), (18.75, 72.0));
        let before = r#"baseColWidth="10" defaultRowHeight="20" customHeight="1""#;
        for (what, bytes) in [("a text file", workbook_from("a,b\n1,2\n", "test").unwrap()), ("another file", workbook_for_import().unwrap())] {
            let made = look(bytes);
            assert_eq!((made.0, made.3.as_str()), (1200, before), "{what}");
        }
        for locale in ["en", "ko", "zh-Hans", "zh-Hant", "ar", "vi"] {
            let made = look(blank_workbook_for_locale(locale).unwrap());
            assert_eq!((made.0, made.3.as_str()), (1100, r#"baseColWidth="10" defaultRowHeight="15" customHeight="1""#), "{locale}");
        }
    }

    /// #243: a text file opened with a chosen font is shown in it (the cells' style, and a row as high as the size needs); without
    /// one, in the usual 游ゴシック 12 pt.
    #[test]
    fn a_text_file_is_opened_in_the_chosen_font() {
        let text = b"a,b\n1,2\n".to_vec();
        let style_of = |font: Option<&CsvFont>| {
            let (opened, _) = crate::save::open_progressive_with(text.clone(), usize::MAX, font).unwrap();
            let sheet = ibis_doc_model::sheet_calc::sheet_of_slide(&opened.presentation.slides[0]).unwrap().clone();
            let style = sheet.styles[sheet.cell(1, 0).unwrap().style as usize].clone();
            (style.font, style.font_size, sheet.rows[1])
        };
        let (font, size, usual_row) = style_of(None);
        assert_eq!((font.as_deref(), size), (Some("游ゴシック"), 1200));
        let (font, size, row) = style_of(Some(&CsvFont { name: "Arial".into(), size_pt: 24.0 }));
        assert_eq!((font.as_deref(), size), (Some("Arial"), 2400));
        assert!(row > usual_row, "a 24 pt row is higher than a 12 pt one");
    }

    #[test]
    fn round_trip() {
        let bytes = workbook_from("品名,数量,日付\nりんご,3,2026/9/30\n\"み,かん\",1.5,=B2*2\n", "test").unwrap();
        let opened = crate::save::open(bytes).unwrap();
        let sheet = ibis_doc_model::sheet_calc::sheet_of_slide(&opened.presentation.slides[0]).unwrap().clone();
        assert_eq!(sheet.cell(1, 1).unwrap().value, CellValue::Number(3.0));
        assert_eq!(sheet.cell(1, 2).unwrap().text, "2026/9/30");
        assert_eq!(sheet.cell(2, 0).unwrap().value, CellValue::Text("み,かん".into()));
        assert_eq!(sheet.cell(2, 2).unwrap().formula.as_deref(), Some("B2*2"));
        let csv = String::from_utf8(sheet_to_csv(&opened.presentation, 0)).unwrap();
        assert!(csv.starts_with("\u{feff}品名,数量,日付\r\n"));
        assert!(csv.contains("\"み,かん\""));
    }

    #[test]
    fn shift_jis_decoding() {
        // Shift_JIS bytes for "品名,数量\r\nりんご,3\r\n①株式会社,100"
        let (sjis_bytes, _, _) = encoding_rs::SHIFT_JIS.encode("品名,数量\r\nりんご,3\r\n①株式会社,100");
        let decoded = decode(&sjis_bytes).expect("Shift_JIS decode succeeds");
        assert_eq!(decoded, "品名,数量\r\nりんご,3\r\n①株式会社,100");

        // Parse Shift_JIS CSV via open
        let opened = crate::save::open(sjis_bytes.to_vec()).unwrap();
        let sheet = ibis_doc_model::sheet_calc::sheet_of_slide(&opened.presentation.slides[0]).unwrap().clone();
        assert_eq!(sheet.cell(0, 0).unwrap().text, "品名");
        assert_eq!(sheet.cell(1, 0).unwrap().text, "りんご");
        assert_eq!(sheet.cell(2, 0).unwrap().text, "①株式会社");
    }

    #[test]
    fn tsv_delimiter_detection() {
        let tsv = "ID\t名前\t部署\r\n101\t田中\t開発部\r\n102\t佐藤\t営業部\r\n";
        assert_eq!(detect_delimiter(tsv), '\t');
        let records = parse(tsv);
        assert_eq!(records, vec![
            vec!["ID", "名前", "部署"],
            vec!["101", "田中", "開発部"],
            vec!["102", "佐藤", "営業部"],
        ]);

        let opened = crate::save::open(tsv.as_bytes().to_vec()).unwrap();
        let sheet = ibis_doc_model::sheet_calc::sheet_of_slide(&opened.presentation.slides[0]).unwrap().clone();
        assert_eq!(sheet.cell(0, 0).unwrap().text, "ID");
        assert_eq!(sheet.cell(0, 1).unwrap().text, "名前");
        assert_eq!(sheet.cell(1, 1).unwrap().text, "田中");
    }

    #[test]
    fn semicolon_delimiter_detection() {
        let semi = "product;price;tax\r\napple;100;10\r\norange;150;15\r\n";
        assert_eq!(detect_delimiter(semi), ';');
        let records = parse(semi);
        assert_eq!(records[0], vec!["product", "price", "tax"]);
        assert_eq!(records[1], vec!["apple", "100", "10"]);
    }

    #[test]
    fn delimited_export_formats() {
        let bytes = workbook_from("品名,単価\nバナナ,120\n", "test").unwrap();
        let opened = crate::save::open(bytes).unwrap();

        // 1. TSV export
        let tsv_bytes = sheet_to_tsv(&opened.presentation, 0);
        let tsv_str = decode(&tsv_bytes).unwrap();
        assert!(tsv_str.contains("品名\t単価\r\n"));
        assert!(tsv_str.contains("バナナ\t120\r\n"));

        // 2. Shift_JIS CSV export
        let sjis_bytes = sheet_to_csv_sjis(&opened.presentation, 0);
        assert!(!sjis_bytes.starts_with(b"\xEF\xBB\xBF"));
        let decoded_sjis = decode(&sjis_bytes).unwrap();
        assert!(decoded_sjis.contains("品名,単価\r\n"));
        assert!(decoded_sjis.contains("バナナ,120\r\n"));
    }

    #[test]
    fn fixed_width_columns_are_found_and_cut() {
        let text = "Code  Name       Qty\nA001  Apple        3\nB020  Mandarin    12\n";
        assert_eq!(detect_fixed_breaks(text, 1), [6, 17]);
        assert_eq!(split_fixed("A001  Apple        3", &[6, 17]), ["A001", "Apple", "3"]);
        // Past the end of a short line: left out.
        assert_eq!(split_fixed("A001", &[6, 17]), ["A001"]);
        let imported = import(text.as_bytes(), &ImportOptions { fixed: Some(Vec::new()), start_row: 2, ..Default::default() }).unwrap();
        assert_eq!(imported.rows, [vec!["A001", "Apple", "3"], vec!["B020", "Mandarin", "12"]]);
    }

    // ---- K0149: opening a CSV or TSV reads each field as Excel would only when the setting is on (off: every field stays text) ----

    /// The sheet of the text file `text`, opened with the setting `on` or off.
    fn opened_with(on: bool, text: &str) -> ibis_doc_model::Sheet {
        ibis_calc::input::with_csv_excel_compat(on, || sheet_of(&crate::open(text.as_bytes().to_vec()).unwrap().presentation))
    }

    fn at(sheet: &ibis_doc_model::Sheet, row: u32, column: u32) -> &ibis_doc_model::SheetCell {
        sheet.cells.iter().find(|c| c.row == row && c.column == column).unwrap_or_else(|| panic!("no cell at row {row}, column {column}"))
    }

    /// Every field of the first row is text exactly as written, with no formula.
    fn assert_all_text(sheet: &ibis_doc_model::Sheet, fields: &[&str]) {
        for (column, field) in fields.iter().enumerate() {
            let cell = at(sheet, 0, column as u32);
            assert_eq!(cell.value, CellValue::Text((*field).to_string()), "{field}: the value");
            assert_eq!(cell.text, *field, "{field}: what is shown");
            assert!(cell.formula.is_none(), "{field}: no formula");
        }
    }

    const DATES: [&str; 3] = ["12/31", "1-2", "2026/12/02"];
    const FORMULAS: [&str; 4] = ["=A1+B1", "+1", "-1+2", "@SUM(A1)"];
    const AS_WRITTEN: [&str; 9] = ["007", "0123", "12345678901234567890", "1e5", "1,234", "50%", "$100", "TRUE", "(1)"];

    fn csv_row(fields: &[&str], delimiter: char) -> String {
        let quoted: Vec<String> = fields.iter().map(|f| if f.contains(delimiter) { format!("\"{f}\"") } else { f.to_string() }).collect();
        format!("{}\n", quoted.join(&delimiter.to_string()))
    }

    /// K0149 T1: with the setting off (the default) `12/31`, `1-2` and `2026/12/02` are not dates: they are the text.
    #[test]
    fn t1_off_dates_stay_text() {
        assert_all_text(&opened_with(false, &csv_row(&DATES, ',')), &DATES);
    }

    /// K0149 T2: off, `=A1+B1`, `+1`, `-1+2` and `@SUM(A1)` are not formulas: they are the text, shown as typed.
    #[test]
    fn t2_off_formulas_stay_text() {
        assert_all_text(&opened_with(false, &csv_row(&FORMULAS, ',')), &FORMULAS);
    }

    /// K0149 T3: off, numbers, a leading 0, a long digit string, an exponent, a thousands comma, a percent, a currency, a logical value and a bracketed number are the text as written.
    #[test]
    fn t3_off_numbers_stay_text_as_written() {
        assert_all_text(&opened_with(false, &csv_row(&AS_WRITTEN, ',')), &AS_WRITTEN);
    }

    /// K0149 T4: opening with the setting off and saving as CSV gives each field's text back: with a BOM or none, Shift_JIS, CRLF or LF, quoted fields, a field with a line break and a field with the delimiter.
    #[test]
    fn t4_off_a_round_trip_keeps_every_field() {
        let fields = ["007", "12/31", "=A1+B1", "a,b", "line one\nline two", "say \"hi\"", "日本語", "1e5"];
        let records = vec![fields.iter().map(|f| f.to_string()).collect::<Vec<_>>(), vec!["0123".into(), "50%".into(), "TRUE".into(), "x".into(), "y".into(), "z".into(), "".into(), "(1)".into()]];
        let quote = |f: &str| if f.contains([',', '"', '\n']) { format!("\"{}\"", f.replace('"', "\"\"")) } else { f.to_string() };
        let body = |eol: &str| records.iter().map(|r| r.iter().map(|f| quote(f)).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join(eol) + eol;
        for (label, bytes) in [
            ("UTF-8 with a BOM, CRLF", [&[0xEF, 0xBB, 0xBF][..], body("\r\n").as_bytes()].concat()),
            ("UTF-8, LF", body("\n").into_bytes()),
            ("UTF-8, CRLF", body("\r\n").into_bytes()),
            ("Shift_JIS, CRLF", encode_sjis(&body("\r\n"))),
        ] {
            let opened = ibis_calc::input::with_csv_excel_compat(false, || crate::open(bytes.clone()).unwrap());
            let saved = sheet_to_csv(&opened.presentation, 0);
            let back = parse(decode(&saved).unwrap().trim_start_matches('\u{feff}'));
            let want = parse(decode(&bytes).unwrap().trim_start_matches('\u{feff}'));
            assert_eq!(back, want, "{label}: the fields after opening and saving");
        }
    }

    /// K0149 T5: the same for a TSV (tab-separated).
    #[test]
    fn t5_off_a_tsv_is_the_same() {
        assert_all_text(&opened_with(false, &csv_row(&DATES, '\t')), &DATES);
        assert_all_text(&opened_with(false, &csv_row(&FORMULAS, '\t')), &FORMULAS);
        assert_all_text(&opened_with(false, &csv_row(&["007", "0123", "12345678901234567890", "1e5", "50%", "$100", "TRUE", "(1)"], '\t')), &["007", "0123", "12345678901234567890", "1e5", "50%", "$100", "TRUE", "(1)"]);
        // A TSV saved back is the same fields.
        let opened = ibis_calc::input::with_csv_excel_compat(false, || crate::open(csv_row(&["007", "12/31", "=A1+B1"], '\t').into_bytes()).unwrap());
        let tsv = String::from_utf8(sheet_to_tsv(&opened.presentation, 0)).unwrap();
        assert_eq!(parse_with_delimiter(tsv.trim_start_matches('\u{feff}'), '\t'), vec![vec!["007", "12/31", "=A1+B1"]]);
    }

    /// K0149 T6: with the setting on the opening is what it was: a date, a formula, a number.
    #[test]
    fn t6_on_is_excels_reading() {
        let dates = opened_with(true, &csv_row(&DATES, ','));
        for column in 0..3 {
            assert!(matches!(at(&dates, 0, column).value, CellValue::Number(_)), "{}: a date is a number", DATES[column as usize]);
        }
        let formulas = opened_with(true, &csv_row(&["=A1+B1", "x"], ','));
        assert!(at(&formulas, 0, 0).formula.is_some(), "=A1+B1 is a formula");
        let numbers = opened_with(true, &csv_row(&["007", "50%", "TRUE", "1e5"], ','));
        assert_eq!(at(&numbers, 0, 0).value, CellValue::Number(7.0));
        assert_eq!(at(&numbers, 0, 1).value, CellValue::Number(0.5));
        assert_eq!(at(&numbers, 0, 2).value, CellValue::Bool(true));
        assert_eq!(at(&numbers, 0, 3).value, CellValue::Number(100000.0));
    }

    /// K0149: the file's text read the way the setting says by `workbook_from_file` (the merge's recipients) as well; the data a program writes (`workbook_from`) is typed as always.
    #[test]
    fn the_workbook_of_a_file_follows_the_setting_and_a_program_makes_its_own() {
        let typed_cell = |bytes: Vec<u8>| sheet_of(&crate::open(bytes).unwrap().presentation);
        let off = ibis_calc::input::with_csv_excel_compat(false, || workbook_from_file("007,12/31\n", "Sheet1", ',').unwrap());
        let off = typed_cell(off);
        assert_eq!(at(&off, 0, 0).value, CellValue::Text("007".into()));
        let on = ibis_calc::input::with_csv_excel_compat(true, || workbook_from_file("007,12/31\n", "Sheet1", ',').unwrap());
        assert_eq!(at(&typed_cell(on), 0, 0).value, CellValue::Number(7.0));
        // A program's data (a chart's) is typed whatever the setting.
        let made = ibis_calc::input::with_csv_excel_compat(false, || workbook_from("007,12/31\n", "Sheet1").unwrap());
        assert_eq!(at(&typed_cell(made), 0, 0).value, CellValue::Number(7.0));
    }
}
