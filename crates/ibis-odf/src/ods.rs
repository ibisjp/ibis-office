// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! OpenDocument spreadsheets (`.ods`, ISO/IEC 26300): read as the `.xlsx`
//! made from them, as an old `.xls` is. Written from the OpenDocument
//! specification (version 1.2), not from any program's code.
//!
//! What is read: the sheets (names, hidden), cells (numbers, text, logical
//! values, dates and times, percentages, currencies; formulas with the
//! value last calculated), merged cells, column widths and row heights
//! (hidden columns and rows), the cell styles (font, size, bold, italic,
//! underline, strike, colour, fill, borders, alignment, wrap, rotation, the
//! number formats), hyperlinks in cells and named ranges.

use std::collections::{BTreeMap, HashMap};

pub(crate) mod chart;
mod features;
mod page;
mod shapes;

use roxmltree::{Document, Node};

use ibis_formats::Error;

const OFFICE: &str = "urn:oasis:names:tc:opendocument:xmlns:office:1.0";
const TABLE: &str = "urn:oasis:names:tc:opendocument:xmlns:table:1.0";
const TEXT: &str = "urn:oasis:names:tc:opendocument:xmlns:text:1.0";
const STYLE: &str = "urn:oasis:names:tc:opendocument:xmlns:style:1.0";
const FO: &str = "urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0";
const NUMBER: &str = "urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0";
const DRAW: &str = "urn:oasis:names:tc:opendocument:xmlns:drawing:1.0";
const SVG: &str = "urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0";
const DC: &str = "http://purl.org/dc/elements/1.1/";
const XLINK: &str = "http://www.w3.org/1999/xlink";
const CALCEXT: &str = "urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0";
const CONFIG: &str = "urn:oasis:names:tc:opendocument:xmlns:config:1.0";
const MIMETYPE: &str = "application/vnd.oasis.opendocument.spreadsheet";

/// Excel/OOXML worksheet grid bounds (ECMA-376 §18.2): 16,384 columns (`A`..`XFD`) and 1,048,576 rows (`1`..`1048576`).
const MAX_SHEET_COLS: u32 = 16_384;
const MAX_SHEET_ROWS: u32 = 1_048_576;
/// The letters of the last column (`MAX_SHEET_COLS`).
const LAST_COLUMN: &str = "XFD";

/// Parse a non-negative integer span attribute (`number-matrix-*-spanned`, `number-*-spanned`) clamped to `1..=max` without overflowing on huge digits (e.g. `u32::MAX` / `usize::MAX`).
fn parse_span(v: &str, max: u32) -> Option<u32> {
    let s = v.trim();
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n = s.parse::<u32>().unwrap_or(max);
    Some(n.clamp(1, max))
}

fn bad(message: &str) -> Error {
    Error::new(format!("OpenDocument スプレッドシート：{message}"))
}

/// Whether `data` is an OpenDocument spreadsheet (a zip whose `mimetype` says so).
pub fn is_ods(data: &[u8]) -> bool {
    if !data.starts_with(b"PK") {
        return false;
    }
    let Ok(archive) = ibis_formats::zip::Archive::new(data) else { return false };
    archive.read_bounded("mimetype", 256).ok().flatten().is_some_and(|m| m.starts_with(MIMETYPE.as_bytes()) || m.starts_with(b"application/vnd.oasis.opendocument.spreadsheet-template"))
}

fn attr<'a>(n: Node<'a, '_>, ns: &str, local: &str) -> Option<&'a str> {
    n.attribute((ns, local))
}

fn children<'a, 'i>(n: Node<'a, 'i>, ns: &'static str, local: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    n.children().filter(move |c| c.is_element() && c.tag_name().name() == local && c.tag_name().namespace() == Some(ns))
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

// ------------------------------------------------------------------ lengths

/// A length (`2.5cm`, `0.9in`, `12pt`, `10mm`, `20px`) in points.
fn points(text: &str) -> Option<f64> {
    let t = text.trim();
    let split = t.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(t.len());
    let (number, unit) = t.split_at(split);
    let v: f64 = number.trim().parse().ok()?;
    Some(match unit {
        "cm" => v / 2.54 * 72.0,
        "mm" => v / 25.4 * 72.0,
        "in" => v * 72.0,
        "pt" => v,
        "pc" => v * 12.0,
        "px" => v * 0.75,
        _ => return None,
    })
}

/// A length in EMU (914 400 to the inch).
fn emu(text: &str) -> Option<i64> {
    points(text).map(|p| (p * 12700.0).round() as i64)
}

/// A cell address such as `.E24` or `Sheet1.$E$24` as (column, row), both from 0.
fn cell_address(text: &str) -> Option<(u32, u32)> {
    let (_, cell) = split_reference(text);
    let cell = cell.replace('$', "");
    let letters: String = cell.chars().take_while(char::is_ascii_alphabetic).collect();
    let row: u32 = cell[letters.len()..].parse().ok()?;
    let col = letters.to_ascii_uppercase().bytes().fold(0u32, |a, b| a * 26 + (b - b'A') as u32 + 1);
    (col >= 1 && row >= 1).then(|| (col - 1, row - 1))
}

/// A picture on a sheet (`draw:frame` with a `draw:image`), anchored in a cell.
struct Picture {
    row: u32,
    col: u32,
    x: i64,
    y: i64,
    width: i64,
    height: i64,
    /// The cell the lower right corner is in, and the offsets in it.
    end: Option<(u32, u32, i64, i64)>,
    href: String,
    name: String,
    descr: String,
    /// An embedded chart (its object's folder in `href`) rather than a picture.
    chart: bool,
    /// `draw:image-opacity` of its style (a fraction; `None` opaque): its transparency (GitHub issue #365).
    opacity: Option<f64>,
}

/// The pictures of a cell (frames in it, each with its picture).
fn cell_pictures(cell: Node, row: u32, col: u32, styles: &shapes::Styles) -> Vec<Picture> {
    let mut out = Vec::new();
    for frame in children(cell, DRAW, "frame") {
        // A frame with an embedded object: a chart (its folder), whose picture is only a stand-in.
        let object = children(frame, DRAW, "object").next();
        if children(frame, DRAW, "object-ole").next().is_some() {
            continue;
        }
        let image = if object.is_some() { object } else { children(frame, DRAW, "image").next() };
        let Some(image) = image else { continue };
        let Some(href) = attr(image, XLINK, "href").filter(|h| !h.is_empty() && !h.starts_with('#')) else { continue };
        let length = |name: &str| attr(frame, SVG, name).and_then(emu).unwrap_or(0);
        // A frame with no height or width shows nothing, and does not widen the printed area.
        if length("width") <= 0 || length("height") <= 0 {
            continue;
        }
        let end = attr(frame, TABLE, "end-cell-address").and_then(cell_address).map(|(c, r)| (c, r, attr(frame, TABLE, "end-x").and_then(emu).unwrap_or(0), attr(frame, TABLE, "end-y").and_then(emu).unwrap_or(0)));
        let text_of = |n: &'static str| children(frame, SVG, n).next().map(|d| d.text().unwrap_or("").to_string()).unwrap_or_default();
        out.push(Picture { row, col, x: length("x"), y: length("y"), width: length("width"), height: length("height"), end, href: href.trim_start_matches("./").to_string(), name: attr(frame, DRAW, "name").unwrap_or("").to_string(), descr: text_of("desc"), chart: object.is_some(), opacity: attr(frame, DRAW, "style-name").and_then(|s| shapes::props(styles, s).get("image-opacity").and_then(|v| crate::odp_style::percent(v))) });
    }
    out
}

/// A column and a row with no width or height of their own.
const DEFAULT_COLUMN_POINTS: f64 = 48.0;
const DEFAULT_ROW_POINTS: f64 = 15.0;

fn emu_of_points(points: f64) -> i64 {
    (points * 12_700.0).round() as i64
}

/// The column (or row) that the point `offset` EMU after the start of column `index` is in, and how far into it. `sizes` are the sizes in order, each with how many have it; `default` is the size after
/// them. An offset within its own column (up to its far edge) stays as it is, as does one no column is left for.
fn past_cell(sizes: &[(u32, i64)], default: i64, limit: u32, index: u32, offset: i64) -> (u32, i64) {
    let (mut at, mut left) = (index, offset);
    let mut start = 0u32;
    for &(count, size) in sizes.iter().chain(std::iter::once(&(limit, default))) {
        let end = start.saturating_add(count).min(limit);
        if at >= start && at < end {
            if at == index && left <= size {
                return (index, offset);
            }
            let steps = if size > 0 { (left.max(0) / size).min((end - at) as i64) as u32 } else { end - at };
            if size > 0 && steps < end - at {
                return (at + steps, left - steps as i64 * size);
            }
            at = end;
            left -= steps as i64 * size;
        }
        start = end;
    }
    (index, offset)
}

// ------------------------------------------------------------------- styles

/// What a cell style says (a property left `None` is not said).
#[derive(Clone, Debug, Default)]
struct Format {
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    double_underline: bool,
    strike: Option<bool>,
    color: Option<String>,
    size: Option<f64>,
    font: Option<String>,
    fill: Option<String>,
    /// left, right, top, bottom: (style, width in points, colour)
    borders: [Option<(String, f64, String)>; 4],
    halign: Option<String>,
    valign: Option<String>,
    wrap: Option<bool>,
    rotation: Option<i32>,
    indent: Option<f64>,
    shrink: Option<bool>,
    /// `style:writing-mode` of the cell: `readingOrder`'s number.
    reading_order: Option<u8>,
    data_style: Option<String>,
    parent: Option<String>,
}

fn color(text: &str) -> Option<String> {
    let t = text.trim();
    if t == "transparent" {
        return None;
    }
    let hex = t.strip_prefix('#')?;
    (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit())).then(|| hex.to_ascii_uppercase())
}

/// The width of a border in pt as Excel reads it (see [`border`]); the words give the smallest width of their style.
fn border_width(part: &str) -> Option<f64> {
    match part {
        "thin" => return Some(0.75),
        "medium" => return Some(2.0),
        "thick" => return Some(3.0),
        _ => {}
    }
    let w = points(part)?;
    Some(if part.ends_with("pt") || part.ends_with("in") { w } else { 0.75 })
}

fn border(text: &str) -> Option<(String, f64, String)> {
    let t = text.trim();
    if t == "none" || t.is_empty() {
        return Some((String::new(), 0.0, String::new()));
    }
    let mut width = 0.75;
    let (mut style, mut rgb) = (String::from("solid"), String::from("000000"));
    for part in t.split_whitespace() {
        // Excel reads a border width only in pt and in, and the CSS words thin, medium and thick (measured, `-SaveAs toxlsx`:
        // the same widths in cm, mm, pc and px are all `thin`, even 2 mm; `thin`, `medium`, `thick` are those styles).
        if let Some(w) = border_width(part) {
            width = w;
        } else if let Some(c) = color(part) {
            rgb = c;
        } else {
            style = part.to_string();
        }
    }
    Some((style, width, rgb))
}

fn read_format(style: Node) -> Format {
    let mut f = Format { parent: attr(style, STYLE, "parent-style-name").map(str::to_string), data_style: attr(style, STYLE, "data-style-name").map(str::to_string), ..Format::default() };
    for p in children(style, STYLE, "text-properties") {
        if let Some(v) = attr(p, FO, "font-weight") {
            f.bold = Some(v == "bold" || v.parse::<u32>().is_ok_and(|n| n >= 600));
        }
        if let Some(v) = attr(p, FO, "font-style") {
            f.italic = Some(v == "italic" || v == "oblique");
        }
        if let Some(v) = attr(p, STYLE, "text-underline-style") {
            f.underline = Some(v != "none");
            f.double_underline = attr(p, STYLE, "text-underline-type") == Some("double");
        }
        if let Some(v) = attr(p, STYLE, "text-line-through-style") {
            f.strike = Some(v != "none");
        }
        if let Some(c) = attr(p, FO, "color").and_then(color) {
            f.color = Some(c);
        }
        if let Some(s) = attr(p, FO, "font-size").and_then(points) {
            f.size = Some(s);
        }
        if let Some(n) = attr(p, STYLE, "font-name").or_else(|| attr(p, FO, "font-family")) {
            f.font = Some(n.trim_matches('\'').to_string());
        }
    }
    for p in children(style, STYLE, "table-cell-properties") {
        if let Some(v) = attr(p, FO, "background-color") {
            f.fill = color(v);
        }
        if let Some(b) = attr(p, FO, "border") {
            let b = border(b);
            for slot in f.borders.iter_mut() {
                *slot = b.clone();
            }
        }
        for (i, name) in ["border-left", "border-right", "border-top", "border-bottom"].iter().enumerate() {
            if let Some(b) = attr(p, FO, name) {
                f.borders[i] = border(b);
            }
        }
        if let Some(v) = attr(p, STYLE, "vertical-align") {
            f.valign = Some(v.to_string());
        }
        if let Some(v) = attr(p, FO, "wrap-option") {
            f.wrap = Some(v == "wrap");
        }
        if let Some(v) = attr(p, STYLE, "rotation-angle").and_then(|a| a.parse::<i32>().ok()) {
            f.rotation = Some(v);
        }
        // ODF 1.3 20.xxx `style:direction="ttb"` (characters stacked top to bottom): Excel reads it as `textRotation="255"` (vertical
        // text; measured with toxlsx).
        if attr(p, STYLE, "direction") == Some("ttb") {
            f.rotation = Some(255);
        }
        if let Some(v) = attr(p, STYLE, "shrink-to-fit") {
            f.shrink = Some(v == "true");
        }
        if let Some(v) = attr(p, STYLE, "writing-mode") {
            f.reading_order = Some(match v {
                "lr-tb" | "lr" => 1,
                "rl-tb" | "rl" => 2,
                _ => 0,
            });
        }
    }
    for p in children(style, STYLE, "paragraph-properties") {
        if let Some(v) = attr(p, FO, "text-align") {
            f.halign = Some(v.to_string());
        }
        if let Some(v) = attr(p, FO, "margin-left").and_then(points) {
            f.indent = Some(v);
        }
    }
    f
}

/// The merged ranges that reach below the row they began in, by the columns they are in: the last one begun in a column is the one a covered cell is of. (Looked up
/// by column: a sheet can have tens of thousands of merges, and each of their covered cells asks, #249.)
#[derive(Default)]
struct Covers {
    /// By first column: the last column, the last row, the cell format of the first cell where it draws something (a fill, a border). No two share a column.
    spans: std::collections::BTreeMap<u32, (u32, u32, Option<usize>)>,
}

impl Covers {
    fn insert(&mut self, (first, last): (u32, u32), last_row: u32, xf: Option<usize>) {
        // What others have of these columns goes; the columns beside keep them.
        let begun_before = self.spans.range(..first).next_back().map(|(&at, &span)| (at, span)).filter(|(_, (end, ..))| *end >= first);
        let inside: Vec<u32> = self.spans.range(first..=last).map(|(&at, _)| at).collect();
        let mut beyond = None;
        if let Some((at, (end, row, format))) = begun_before {
            self.spans.insert(at, (first - 1, row, format));
            beyond = (end > last).then_some((end, row, format));
        }
        for at in inside {
            let span = self.spans.remove(&at);
            beyond = span.filter(|(end, ..)| *end > last).or(beyond);
        }
        if let Some(span) = beyond {
            self.spans.insert(last + 1, span);
        }
        self.spans.insert(first, (last, last_row, xf));
    }

    fn at(&self, row: u32, column: u32) -> Option<usize> {
        let (_, &(last, last_row, xf)) = self.spans.range(..=column).next_back()?;
        if column <= last && row <= last_row { xf } else { None }
    }
}

/// `base` with what `over` says on top.
fn merged(base: &Format, over: &Format) -> Format {
    let mut out = base.clone();
    macro_rules! take {
        ($($field:ident),*) => { $(if over.$field.is_some() { out.$field = over.$field.clone(); })* };
    }
    take!(bold, italic, underline, strike, color, size, font, fill, halign, valign, wrap, rotation, indent, shrink, reading_order, data_style);
    if over.underline.is_some() {
        out.double_underline = over.double_underline;
    }
    for i in 0..4 {
        if over.borders[i].is_some() {
            out.borders[i] = over.borders[i].clone();
        }
    }
    out
}

// ------------------------------------------------------------ number styles

fn quoted(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    if text == "%" {
        return "%".into();
    }
    if text.chars().all(|c| c == ' ' || c == '-' || c == '/' || c == ':' || c == '(' || c == ')' || c == ',' || c == '.') {
        return text.replace(' ', "\\ ").replace(',', "\\,").replace('.', "\\.");
    }
    format!("\"{}\"", text.replace('"', "\"\""))
}

fn node_text(n: Node) -> String {
    n.descendants().filter(|d| d.is_text()).filter_map(|d| d.text()).collect()
}

/// An Excel format code made of the `number:*-style` element's parts.
pub(crate) fn number_code(style: Node, all: &HashMap<String, String>) -> Option<String> {
    let kind = style.tag_name().name();
    let mut code = String::new();
    let mut seen_minutes_context = false;
    let mut gengou = false;
    for part in style.children().filter(|c| c.is_element()) {
        let name = part.tag_name().name();
        let style_attr = |n: &str| attr(part, NUMBER, n);
        match name {
            "number" => {
                let decimals = style_attr("decimal-places").and_then(|d| d.parse::<usize>().ok()).unwrap_or(0);
                let min_int = style_attr("min-integer-digits").and_then(|d| d.parse::<usize>().ok()).unwrap_or(1);
                let grouping = style_attr("grouping") == Some("true");
                // A number with no `number:decimal-places` shows as many decimals as the value has: Excel reads it as General (113: N0 with
                // 54.2 shown as 54.2; toxlsx gives numFmtId 0 for the cell style of such a number).
                if kind == "number-style" && style_attr("decimal-places").is_none() && !grouping && min_int <= 1 && style_attr("display-factor").is_none() {
                    code.push_str("General");
                    continue;
                }
                // `number:embedded-text` (`number:position` P) is text inside the integer digits, P digits from the right (Excel's `# ### ##0` is
                // two of them, at 3 and 6): its code has one digit placeholder per position up to the highest one plus the digit left of it,
                // `0` for the first `min-integer-digits` from the right and `#` for the rest, the text quoted between them (the toxlsx of 092).
                let embedded: Vec<(usize, String)> = part
                    .children()
                    .filter(|c| c.is_element() && c.tag_name().name() == "embedded-text")
                    .filter_map(|c| Some((attr(c, NUMBER, "position")?.parse::<usize>().ok()?, node_text(c))))
                    .collect();
                let int = if embedded.iter().any(|(p, _)| *p > 0) && !grouping {
                    let top = embedded.iter().map(|(p, _)| *p).max().unwrap_or(0);
                    let mut s = String::new();
                    for i in (0..=top).rev() {
                        s.push(if i < min_int { '0' } else { '#' });
                        if i > 0 {
                            for (_, t) in embedded.iter().filter(|(p, _)| *p == i) {
                                s.push_str(&format!("\"{}\"", t.replace('"', "\"\"")));
                            }
                        }
                    }
                    s
                } else {
                    // Excel reads `number:min-integer-digits="0"` as `#` digits only, so a zero shows as nothing (measured with toxlsx: grouping
                    // with 0 gives `#,###`, which Excel's PDF prints blank for 0, and 1 gives `#,##0`).
                    match (grouping, min_int) {
                        (true, 0) => "#,###".to_string(),
                        (false, 0) => "#".to_string(),
                        (true, n) => "#,##".to_string() + &"0".repeat(n),
                        (false, n) => "0".repeat(n),
                    }
                };
                code.push_str(&int);
                if decimals > 0 {
                    code.push('.');
                    code.push_str(&"0".repeat(decimals));
                }
                // The display factor 1000 or more drops thousands: a comma.
                if style_attr("display-factor").is_some_and(|f| f == "1000") {
                    code.push(',');
                }
                // Embedded text at position 0 follows the number (Excel's `(#,##0)`: `(` is text before, `)` is embedded at 0; the toxlsx of 010
                // is `#,##0 ;[Red](#,##0)`).
                for (_, t) in embedded.iter().filter(|(p, _)| *p == 0) {
                    code.push_str(&quoted(t));
                }
            }
            "scientific-number" => {
                let decimals = style_attr("decimal-places").and_then(|d| d.parse::<usize>().ok()).unwrap_or(2);
                code.push('0');
                if decimals > 0 {
                    code.push('.');
                    code.push_str(&"0".repeat(decimals));
                }
                code.push_str("E+00");
            }
            "fraction" => {
                let digits = style_attr("max-denominator-value").map_or(1, |d| d.len().max(1));
                code.push_str(&format!("# {}/{}", "?".repeat(digits), "?".repeat(digits)));
            }
            "text" => code.push_str(&quoted(&node_text(part))),
            // `number:fill-character` is Excel's repeat character, `* ` in a format code (`*` and the character; the toxlsx of 002 is
            // `" "* #,##0" "` for the accounting format, ODF's `<number:text> </number:text><number:fill-character> </number:fill-character>`).
            "fill-character" => {
                if let Some(c) = node_text(part).chars().next() {
                    code.push('*');
                    code.push(c);
                }
            }
            "text-content" => code.push('@'),
            "currency-symbol" => {
                let symbol = node_text(part);
                code.push_str(&format!("[${symbol}]"));
            }
            "day" => code.push_str(if style_attr("style") == Some("long") { "dd" } else { "d" }),
            "day-of-week" => code.push_str(if style_attr("style") == Some("long") { "dddd" } else { "ddd" }),
            "month" => {
                let textual = style_attr("textual") == Some("true");
                let long = style_attr("style") == Some("long");
                code.push_str(match (textual, long) {
                    (true, true) => "mmmm",
                    (true, false) => "mmm",
                    (false, true) => "mm",
                    _ => "m",
                });
            }
            // The year of the Japanese calendar (`number:calendar="gengou"`) is the era's year, Excel's `e` (`ee` long); the code of a date with
            // one starts with the locale of that calendar, 30411 with a month in it and 30000 without (the toxlsx of 026, 099, 127: `[$-30411]ggge年m月d日`,
            // `[$-30000]ggge年`, `[$-30000]e`).
            "year" if style_attr("calendar") == Some("gengou") => {
                gengou = true;
                code.push_str(if style_attr("style") == Some("long") { "ee" } else { "e" });
            }
            "year" => code.push_str(if style_attr("style") == Some("long") { "yyyy" } else { "yy" }),
            "era" => code.push_str(if style_attr("style") == Some("long") { "ggg" } else { "g" }),
            "hours" => {
                seen_minutes_context = true;
                code.push_str(if style_attr("style") == Some("long") { "hh" } else { "h" });
            }
            "minutes" => {
                let _ = seen_minutes_context;
                code.push_str(if style_attr("style") == Some("long") { "mm" } else { "m" });
            }
            "seconds" => {
                code.push_str(if style_attr("style") == Some("long") { "ss" } else { "s" });
                if let Some(d) = style_attr("decimal-places").and_then(|d| d.parse::<usize>().ok()).filter(|d| *d > 0) {
                    code.push('.');
                    code.push_str(&"0".repeat(d));
                }
            }
            "am-pm" => code.push_str("AM/PM"),
            _ => {}
        }
    }
    if gengou && kind == "date-style" {
        let month = style.children().any(|c| c.is_element() && c.tag_name().name() == "month");
        code = format!("[$-{}]{code}", if month { "30411" } else { "30000" });
    }
    if kind == "percentage-style" && !code.contains('%') {
        code.push('%');
    }
    // A time past 24 hours (`number:truncate-on-overflow="false"`): hours in brackets (ODF-S1: avoid turning `hh` into `[[h]h]`).
    if kind == "time-style" && attr(style, NUMBER, "truncate-on-overflow") == Some("false") && !code.contains("[h") {
        if code.contains("hh") {
            code = code.replacen("hh", "[hh]", 1);
        } else if code.contains('h') {
            code = code.replacen('h', "[h]", 1);
        }
    }
    // The section's text colour (`style:text-properties fo:color`) is Excel's colour in brackets in front of the section (the toxlsx of 010: a red
    // `(#,##0)` is `[Red](#,##0)`); only the eight colours Excel names.
    if !code.is_empty()
        && let Some(color) = children(style, STYLE, "text-properties").find_map(|t| attr(t, FO, "color"))
    {
        let name = match color.trim_start_matches('#').to_uppercase().as_str() {
            "FF0000" => Some("Red"),
            "0000FF" => Some("Blue"),
            "00FF00" => Some("Green"),
            "00FFFF" => Some("Cyan"),
            "FF00FF" => Some("Magenta"),
            "FFFF00" => Some("Yellow"),
            "FFFFFF" => Some("White"),
            "000000" => Some("Black"),
            _ => None,
        };
        if let Some(name) = name {
            code = format!("[{name}]{code}");
        }
    }
    // Positive, negative and zero: Excel writes `#,##0;-#,##0;` (an empty zero section) as the style itself holding the zero section (here nothing: an empty
    // number:text-style) with `style:map` value()>0 and value()<0 naming the positive and the negative sections' styles.
    let target = |cond: &str| -> Option<&String> {
        children(style, STYLE, "map").find(|m| attr(*m, STYLE, "condition").is_some_and(|c| c.replace(' ', "") == cond)).and_then(|m| attr(m, STYLE, "apply-style-name")).and_then(|n| all.get(n))
    };
    if let (Some(positive), Some(negative)) = (target("value()>0"), target("value()<0")) {
        // A third map on value()=0 names the zero section's style, and the style's own parts are then the text section.
        if let Some(zero) = target("value()=0") {
            return Some(if code.is_empty() { format!("{positive};{negative};{zero}") } else { format!("{positive};{negative};{zero};{code}") });
        }
        return Some(format!("{positive};{negative};{code}"));
    }
    if code.is_empty() {
        return None;
    }
    // Positive, negative and zero sections via `style:map` (ODF-S1: handle `value()=0` alongside main-positive or main-negative styles).
    let neg_map = target("value()<0");
    let pos_ge_map = target("value()>=0");
    let zero_map = target("value()=0");
    if let Some(pos) = pos_ge_map {
        // Main style is negative; value()>=0 names positive section.
        if let Some(zero) = zero_map {
            code = format!("{pos};{code};{zero}");
        } else {
            code = format!("{pos};{code}");
        }
    } else if neg_map.is_some() || zero_map.is_some() {
        let neg = neg_map.map(String::as_str).unwrap_or(&code);
        if let Some(zero) = zero_map {
            code = format!("{code};{neg};{zero}");
        } else {
            code = format!("{code};{neg}");
        }
    }
    Some(code)
}

// ----------------------------------------------------------------- formulas

/// An Excel sheet reference's name part: quoted when it needs it.
fn sheet_ref(name: &str) -> String {
    let plain = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') && !name.chars().next().is_some_and(|c| c.is_ascii_digit());
    if plain { name.to_string() } else { format!("'{}'", name.replace('\'', "''")) }
}

/// One side of a range in OpenFormula (`$Sheet1.A1`, `.A1`, `'My Sheet'.$B$2`):
/// its sheet (if given) and cell.
fn split_reference(part: &str) -> (Option<String>, String) {
    let p = part.trim();
    let (sheet_text, cell) = if let Some(rest) = p.strip_prefix('$').filter(|r| r.starts_with('\'')).or(Some(p).filter(|r| r.starts_with('\''))) {
        // A quoted sheet name, up to the closing quote (a doubled quote inside).
        let bytes: Vec<char> = rest.chars().collect();
        let mut i = 1;
        let mut name = String::new();
        while i < bytes.len() {
            if bytes[i] == '\'' {
                if bytes.get(i + 1) == Some(&'\'') {
                    name.push('\'');
                    i += 2;
                    continue;
                }
                break;
            }
            name.push(bytes[i]);
            i += 1;
        }
        let after: String = bytes.get(i + 1..).map(|r| r.iter().collect()).unwrap_or_default();
        (Some(name), after.trim_start_matches('.').to_string())
    } else if let Some(dot) = p.rfind('.') {
        let sheet = p[..dot].trim_start_matches('$');
        (if sheet.is_empty() { None } else { Some(sheet.to_string()) }, p[dot + 1..].to_string())
    } else {
        (None, p.to_string())
    };
    (sheet_text, cell)
}

/// Split an ODF range expression (`$Sheet1.A1:$Sheet3.A1`, `$'Q1:Q2'.A1`) at the first `:` outside single quotes
/// (treating `''` inside quotes as an escaped single quote; ODF-S3).
pub(super) fn split_range_colon(s: &str) -> (&str, Option<&str>) {
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut in_quote = false;
    while i < bytes.len() {
        match bytes[i] {
            b'\'' => {
                if in_quote && bytes.get(i + 1) == Some(&b'\'') {
                    i += 2;
                    continue;
                }
                in_quote = !in_quote;
            }
            b':' if !in_quote => return (&s[..i], Some(&s[i + 1..])),
            _ => {}
        }
        i += 1;
    }
    (s, None)
}

/// Format an Excel 3D sheet range prefix (`Sheet1:Sheet3!` or `'Sheet 1:Sheet 3'!`).
fn sheet_range_prefix(a: &str, b: &str) -> String {
    let plain = |name: &str| !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') && !name.chars().next().is_some_and(|c| c.is_ascii_digit());
    if plain(a) && plain(b) {
        format!("{a}:{b}!")
    } else {
        format!("'{}:{}'!", a.replace('\'', "''"), b.replace('\'', "''"))
    }
}

/// The `table:cell-range-address` of a name as its reference in a workbook (`Sheet1!$B$3:$D$9`); `None` without a sheet.
fn named_range_text(range: &str) -> Option<String> {
    let (a_str, b_opt) = split_range_colon(range);
    let (sheet_a, cell_a) = split_reference(a_str);
    let sheet_a = sheet_a?;
    let Some(b_str) = b_opt else { return Some(format!("{}!{cell_a}", sheet_ref(&sheet_a))) };
    let (sheet_b, cell_b) = split_reference(b_str);
    Some(match sheet_b.filter(|b| b != &sheet_a) {
        Some(b) if cell_a == cell_b => format!("{}{cell_a}", sheet_range_prefix(&sheet_a, &b)),
        Some(b) => format!("{}{}", sheet_range_prefix(&sheet_a, &b), cells_text(&cell_a, &cell_b)),
        None => format!("{}!{}", sheet_ref(&sheet_a), cells_text(&cell_a, &cell_b)),
    })
}

/// The cells `a` to `b` as Excel says them: a whole column or row as one (`whole_lines`).
fn cells_text(a: &str, b: &str) -> String {
    whole_lines(a, b).unwrap_or_else(|| format!("{a}:{b}"))
}

/// The cells `a` to `b` as whole columns or rows when they are: all the rows of the sheet are whole columns (`$B$1:$C$1048576` is `$B:$C`), all its columns whole rows (`$A$3:$XFD$4` is `$3:$4`, and so
/// is the whole sheet, `$1:$1048576`). Excel writes a whole column or row in an .ods with its first and last cells, and reads it as one again (K0461; measured, `tasks/doc/test-design/K0422.md` D1).
fn whole_lines(a: &str, b: &str) -> Option<String> {
    // The column and the row of a cell, each with its `$`.
    let parts = |cell: &str| {
        let row = cell.rfind(|c: char| c.is_ascii_alphabetic()).map_or(0, |at| at + 1);
        (cell[..row].to_string(), cell[row..].to_string())
    };
    let ((a_column, a_row), (b_column, b_row)) = (parts(a), parts(b));
    let is = |part: &str, name: &str| part.trim_start_matches('$').eq_ignore_ascii_case(name);
    if is(&a_column, "A") && is(&b_column, LAST_COLUMN) && !a_row.is_empty() && !b_row.is_empty() {
        return Some(format!("{a_row}:{b_row}"));
    }
    (is(&a_row, "1") && is(&b_row, &MAX_SHEET_ROWS.to_string()) && !a_column.is_empty() && !b_column.is_empty()).then(|| format!("{a_column}:{b_column}"))
}

/// A formula of the document (`of:=SUM([.A1:.A3];2)`) as an Excel formula without the `=`.
fn formula_to_excel(text: &str) -> String {
    let t = text.trim();
    let t = t.strip_prefix("of:").or_else(|| t.strip_prefix("oooc:")).or_else(|| t.strip_prefix("msoxl:")).unwrap_or(t);
    let t = t.strip_prefix('=').unwrap_or(t);
    let chars: Vec<char> = t.chars().collect();
    let mut out = String::with_capacity(t.len());
    let mut i = 0;
    let mut array_depth = 0;
    // Of each open parenthesis: whether it holds the arguments of a function, where its last argument starts in `out`, and whether that one joins references.
    let mut parens: Vec<(bool, usize, bool)> = Vec::new();
    // `SUM([.A1]~[.B2])`: the joined references of an argument are in their own parentheses in Excel.
    let close_argument = |out: &mut String, paren: &(bool, usize, bool)| {
        if let (true, start, true) = *paren {
            out.insert(start, '(');
            out.push(')');
        }
    };
    while i < chars.len() {
        let c = chars[i];
        match c {
            '(' => {
                let call = i > 0 && (chars[i - 1].is_alphanumeric() || matches!(chars[i - 1], '_' | '.' | ')'));
                out.push('(');
                parens.push((call, out.len(), false));
                i += 1;
            }
            ')' => {
                if let Some(paren) = parens.pop() {
                    close_argument(&mut out, &paren);
                }
                out.push(')');
                i += 1;
            }
            // The union of references (ODF 1.3 part 4, 6.4.13).
            '~' => {
                if let Some(paren) = parens.last_mut() {
                    paren.2 = true;
                }
                out.push(',');
                i += 1;
            }
            // `$$` marks a name (ODF 1.3 part 4, 5.11).
            '$' if chars.get(i + 1) == Some(&'$') => i += 2,
            '"' => {
                // A string: copied, a doubled quote inside stays.
                out.push('"');
                i += 1;
                while i < chars.len() {
                    out.push(chars[i]);
                    if chars[i] == '"' {
                        if chars.get(i + 1) == Some(&'"') {
                            out.push('"');
                            i += 2;
                            continue;
                        }
                        break;
                    }
                    i += 1;
                }
                i += 1;
            }
            '[' => {
                // A reference: up to the closing bracket outside quotes.
                let mut j = i + 1;
                let mut quote = false;
                while j < chars.len() && (quote || chars[j] != ']') {
                    if chars[j] == '\'' {
                        quote = !quote;
                    }
                    j += 1;
                }
                let inner: String = chars[i + 1..j.min(chars.len())].iter().collect();
                let (a, b) = split_range_colon(&inner);
                let (sheet_a, cell_a) = split_reference(a);
                if let Some(b) = b {
                    let (sheet_b, cell_b) = split_reference(b);
                    if let (Some(sa), Some(sb)) = (sheet_a.as_deref(), sheet_b.as_deref())
                        && sa != sb
                    {
                        out.push_str(&sheet_range_prefix(sa, sb));
                        out.push_str(&cell_a);
                        if cell_b != cell_a {
                            out.push(':');
                            out.push_str(&cell_b);
                        }
                    } else {
                        let prefix = sheet_a.as_deref().map(|s| format!("{}!", sheet_ref(s))).unwrap_or_default();
                        out.push_str(&prefix);
                        out.push_str(&cell_a);
                        out.push(':');
                        out.push_str(&cell_b);
                    }
                } else {
                    let prefix = sheet_a.as_deref().map(|s| format!("{}!", sheet_ref(s))).unwrap_or_default();
                    out.push_str(&prefix);
                    out.push_str(&cell_a);
                }
                i = j + 1;
            }
            '{' => {
                array_depth += 1;
                out.push('{');
                i += 1;
            }
            '}' => {
                array_depth -= 1;
                out.push('}');
                i += 1;
            }
            ';' => {
                if array_depth == 0
                    && let Some(paren) = parens.last_mut()
                {
                    close_argument(&mut out, paren);
                    *paren = (paren.0, out.len() + 1, false);
                }
                out.push(',');
                i += 1;
            }
            '|' if array_depth > 0 => {
                out.push(';');
                i += 1;
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    // The prefixes of functions Excel also has under its own names.
    // Excel writes its `@` as `COM.MICROSOFT.SINGLE(` (GitHub issue #345): the file's own form of it.
    out.replace("COM.MICROSOFT.SINGLE(", "_xlfn.SINGLE(").replace("COM.MICROSOFT.", "").replace("ORG.OPENOFFICE.", "")
}

// ------------------------------------------------------------------- values

/// An ISO date or date-time (`2024-01-31`, `2024-01-31T12:30:00`) as a serial number.
fn date_serial(text: &str) -> Option<f64> {
    let (date, time) = text.split_once('T').map_or((text, None), |(d, t)| (d, Some(t)));
    let mut it = date.split('-');
    let (y, m, d): (i64, i64, i64) = (it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?);
    let days = ibis_calc::eval::convert::days_from_civil(y, m, d) + 25569;
    let fraction = match time {
        Some(t) => {
            let mut p = t.trim_end_matches('Z').split(':');
            let (h, mi): (f64, f64) = (p.next()?.parse().ok()?, p.next().and_then(|v| v.parse().ok()).unwrap_or(0.0));
            let s: f64 = p.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
            (h * 3600.0 + mi * 60.0 + s) / 86400.0
        }
        None => 0.0,
    };
    Some(days as f64 + fraction)
}

/// A duration (`PT12H30M00S`) as a fraction of a day (more than 1 past a day).
fn time_serial(text: &str) -> Option<f64> {
    let t = text.strip_prefix('P')?;
    let (day_part, time_part) = t.split_once('T').unwrap_or((t, ""));
    let mut seconds = 0.0;
    let mut number = String::new();
    for c in day_part.chars() {
        if c == 'D' {
            seconds += number.parse::<f64>().ok()? * 86400.0;
            number.clear();
        } else if c.is_ascii_digit() || c == '.' {
            number.push(c);
        }
    }
    number.clear();
    for c in time_part.chars() {
        match c {
            'H' => {
                seconds += number.parse::<f64>().ok()? * 3600.0;
                number.clear();
            }
            'M' => {
                seconds += number.parse::<f64>().ok()? * 60.0;
                number.clear();
            }
            'S' => {
                seconds += number.parse::<f64>().ok()?;
                number.clear();
            }
            c if c.is_ascii_digit() || c == '.' => number.push(c),
            _ => {}
        }
    }
    Some(seconds / 86400.0)
}

/// The text of a cell (`text:p`s with their spaces, tabs and line breaks) and a link in it.
fn cell_text(cell: Node) -> (String, Option<String>) {
    // limit-ok: the nodes are those of a content.xml whose element nesting past MAX_ELEMENT_NESTING was refused at the start of the reading (`check_nesting`, lib.rs)
    fn collect(n: Node, out: &mut String, link: &mut Option<String>) {
        for c in n.children() {
            if c.is_text() {
                out.push_str(c.text().unwrap_or(""));
            } else if c.is_element() {
                match (c.tag_name().namespace(), c.tag_name().name()) {
                    (Some(TEXT), "s") => out.push_str(&" ".repeat(attr(c, TEXT, "c").and_then(|v| v.parse().ok()).unwrap_or(1))),
                    // The annotation of a ruby (furigana, the phonetic guide of Excel) is not part of the cell's text; its base is.
                    (Some(TEXT), "ruby-text") => {}
                    (Some(TEXT), "tab") => out.push('\t'),
                    (Some(TEXT), "line-break") => out.push('\n'),
                    (Some(TEXT), "a") => {
                        if link.is_none() {
                            *link = attr(c, XLINK, "href").map(str::to_string);
                        }
                        collect(c, out, link);
                    }
                    // The text of a note is not the cell's text (the note is read on its own).
                    (Some(OFFICE), "annotation") => {}
                    _ => collect(c, out, link),
                }
            }
        }
    }
    let mut out = String::new();
    let mut link = None;
    let mut first = true;
    // The paragraphs of the cell, also those in a list, a visible section or a legacy numbered paragraph, in order.
    let paragraphs = crate::odf::through(cell, crate::odf::text_container).filter(|node| node.has_tag_name((TEXT, "p")) || node.has_tag_name((TEXT, "h")));
    for p in paragraphs {
        if !first {
            out.push('\n');
        }
        first = false;
        collect(p, &mut out, &mut link);
    }
    (out, link)
}

/// The runs of a string cell whose text has `text:span`s of its own style, as the `is` element of an inline string
/// (`<r><rPr>..</rPr><t>..</t></r>`), with the text they make. A run with no span style has no `rPr` (it is the cell's font); a
/// run in a span has the cell's font with what the span's text style says on top. `None` when no span has a style.
/// Excel keeps these runs: an ODS whose cell is `.` and a span `Alabama` in another colour from the cell's is saved as a shared
/// string of two runs (`-SaveAs toxlsx` of a cell filled white with a black span).
fn cell_runs(cell: Node, text_styles: &HashMap<String, Format>, base: &Format, defaults: &(String, f64)) -> Option<(String, String)> {
    // limit-ok: the nodes are those of a content.xml whose element nesting past MAX_ELEMENT_NESTING was refused at the start of the reading (`check_nesting`, lib.rs)
    fn walk(n: Node, style: Option<&Format>, text_styles: &HashMap<String, Format>, out: &mut Vec<(String, Option<Format>)>, any: &mut bool) {
        for c in n.children() {
            if c.is_text() {
                out.push((c.text().unwrap_or("").to_string(), style.cloned()));
            } else if c.is_element() {
                match (c.tag_name().namespace(), c.tag_name().name()) {
                    (Some(TEXT), "s") => out.push((" ".repeat(attr(c, TEXT, "c").and_then(|v| v.parse().ok()).unwrap_or(1)), style.cloned())),
                    (Some(TEXT), "ruby-text") => {}
                    (Some(TEXT), "tab") => out.push(("	".into(), style.cloned())),
                    (Some(TEXT), "line-break") => out.push(("
".into(), style.cloned())),
                    (Some(TEXT), "span" | "a") => {
                        let own = attr(c, TEXT, "style-name").and_then(|s| text_styles.get(s));
                        *any |= own.is_some();
                        let merged_style = match (style, own) {
                            (Some(o), Some(i)) => Some(merged(o, i)),
                            (None, Some(i)) => Some(i.clone()),
                            (Some(o), None) => Some(o.clone()),
                            (None, None) => None,
                        };
                        walk(c, merged_style.as_ref(), text_styles, out, any);
                    }
                    _ => walk(c, style, text_styles, out, any),
                }
            }
        }
    }
    let mut runs: Vec<(String, Option<Format>)> = Vec::new();
    let mut any = false;
    let mut first = true;
    for p in children(cell, TEXT, "p") {
        if !first {
            runs.push(("
".into(), None));
        }
        first = false;
        walk(p, None, text_styles, &mut runs, &mut any);
    }
    if !any {
        return None;
    }
    let mut xml = String::new();
    let mut plain = String::new();
    for (text, style) in runs.iter().filter(|(t, _)| !t.is_empty()) {
        plain.push_str(text);
        xml.push_str("<r>");
        if let Some(over) = style {
            let f = merged(base, over);
            xml.push_str(&format!("<rPr><rFont val=\"{}\"/><family val=\"2\"/>", esc(f.font.as_deref().unwrap_or(&defaults.0))));
            if f.bold == Some(true) {
                xml.push_str("<b/>");
            }
            if f.italic == Some(true) {
                xml.push_str("<i/>");
            }
            if f.strike == Some(true) {
                xml.push_str("<strike/>");
            }
            if let Some(c) = &f.color {
                xml.push_str(&format!("<color rgb=\"FF{c}\"/>"));
            }
            xml.push_str(&format!("<sz val=\"{}\"/>", ibis_calc::number_to_xml(f.size.unwrap_or(defaults.1))));
            if f.underline == Some(true) {
                xml.push_str(if f.double_underline { "<u val=\"double\"/>" } else { "<u/>" });
            }
            xml.push_str("</rPr>");
        }
        xml.push_str(&format!("<t xml:space=\"preserve\">{}</t></r>", esc(text)));
    }
    Some((xml, plain))
}

// ---------------------------------------------------------------- the book

#[derive(Default)]
struct Styles {
    fonts: Vec<String>,
    fills: Vec<String>,
    borders: Vec<String>,
    formats: Vec<String>,
    xfs: Vec<String>,
    /// The formats of conditional formats (`dxfs`).
    dxfs: Vec<String>,
    index: HashMap<String, usize>,
}

impl Styles {
    fn intern(list: &mut Vec<String>, xml: String) -> usize {
        match list.iter().position(|x| *x == xml) {
            Some(i) => i,
            None => {
                list.push(xml);
                list.len() - 1
            }
        }
    }

    /// The index of a conditional format's format (`dxf`).
    fn dxf(&mut self, xml: &str) -> usize {
        Self::intern(&mut self.dxfs, xml.to_string())
    }

    /// The index of the cell format (`cellXfs`) for `f` and the number format code.
    fn xf(&mut self, f: &Format, code: Option<&str>, defaults: &(String, f64)) -> usize {
        let font = {
            let mut x = String::from("<font>");
            if f.bold == Some(true) {
                x.push_str("<b/>");
            }
            if f.italic == Some(true) {
                x.push_str("<i/>");
            }
            if f.strike == Some(true) {
                x.push_str("<strike/>");
            }
            if f.underline == Some(true) {
                x.push_str(if f.double_underline { "<u val=\"double\"/>" } else { "<u/>" });
            }
            x.push_str(&format!("<sz val=\"{}\"/>", ibis_calc::number_to_xml(f.size.unwrap_or(defaults.1))));
            if let Some(c) = &f.color {
                x.push_str(&format!("<color rgb=\"FF{c}\"/>"));
            }
            x.push_str(&format!("<name val=\"{}\"/><family val=\"2\"/></font>", esc(f.font.as_deref().unwrap_or(&defaults.0))));
            x
        };
        let font_id = Self::intern(&mut self.fonts, font);
        let fill_id = match &f.fill {
            Some(c) => Self::intern(&mut self.fills, format!("<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FF{c}\"/><bgColor indexed=\"64\"/></patternFill></fill>")) + 2,
            None => 0,
        };
        let side = |name: &str, b: &Option<(String, f64, String)>| match b {
            Some((style, width, rgb)) if !style.is_empty() => {
                // Measured with `-SaveAs toxlsx` (widths from 0.05 to 6 pt, finer around the changes, in pt and in): a solid line is
                // thin below 2 pt (1.99 pt, 0.0277 in), medium from 2 pt (0.0278 in) to below 3 pt (2.99 pt, 0.0416 in) and thick from 3 pt
                // (0.0417 in); a dashed line is dashed below 2 pt and mediumDashed from 2 pt (3 pt and 6 pt too); dotted and double
                // stay dotted and double at every width; there is no hair (0.05 pt is thin).
                let kind = match (style.as_str(), *width) {
                    ("double", _) => "double",
                    ("dotted", _) => "dotted",
                    ("dashed", w) if w >= 2.0 => "mediumDashed",
                    ("dashed", _) => "dashed",
                    (_, w) if w >= 3.0 => "thick",
                    (_, w) if w >= 2.0 => "medium",
                    _ => "thin",
                };
                format!("<{name} style=\"{kind}\"><color rgb=\"FF{rgb}\"/></{name}>")
            }
            _ => format!("<{name}/>"),
        };
        let border_xml = format!("<border>{}{}{}{}<diagonal/></border>", side("left", &f.borders[0]), side("right", &f.borders[1]), side("top", &f.borders[2]), side("bottom", &f.borders[3]));
        let border_id = if border_xml == "<border><left/><right/><top/><bottom/><diagonal/></border>" { 0 } else { Self::intern(&mut self.borders, border_xml) + 1 };
        let num_id = match code {
            None => 0,
            Some(c) => Self::intern(&mut self.formats, c.to_string()) + 164,
        };
        let horizontal = match f.halign.as_deref() {
            Some("center") => Some("center"),
            Some("end") | Some("right") => Some("right"),
            Some("start") | Some("left") => Some("left"),
            Some("justify") => Some("justify"),
            _ => None,
        };
        let vertical = match f.valign.as_deref() {
            Some("top") => Some("top"),
            Some("middle") => Some("center"),
            Some("bottom") => Some("bottom"),
            _ => None,
        };
        let mut alignment = String::new();
        if let Some(h) = horizontal {
            alignment.push_str(&format!(" horizontal=\"{h}\""));
        }
        if let Some(v) = vertical {
            alignment.push_str(&format!(" vertical=\"{v}\""));
        }
        if f.wrap == Some(true) {
            alignment.push_str(" wrapText=\"1\"");
        }
        if f.shrink == Some(true) {
            alignment.push_str(" shrinkToFit=\"1\"");
        }
        if let Some(order @ (1 | 2)) = f.reading_order {
            alignment.push_str(&format!(" readingOrder=\"{order}\""));
        }
        if let Some(r) = f.rotation.filter(|r| *r != 0) {
            let r = if r == 255 { 255 } else { r.rem_euclid(360) };
            alignment.push_str(&format!(" textRotation=\"{}\"", if r == 255 { 255 } else if r <= 90 { r } else if r >= 270 { 90 + (360 - r) } else { 0 }));
        }
        // Excel reads fo:margin-left as indent levels of 10pt (0.353cm is what it writes for indent 1), rounded to the
        // nearest level. Measured by opening ODS files with margin-left 0..1.5cm and saving them as xlsx: 0.1764cm -> 0,
        // 0.1765cm -> 1, 0.5292cm -> 1, 0.53cm -> 2, 0.882cm -> 2, 0.8825cm -> 3 (lengths are kept in 1/100 mm).
        if let Some(indent) = f.indent.map(|i| (i / 10.0).round() as u32).filter(|i| *i > 0) {
            alignment.push_str(&format!(" indent=\"{indent}\""));
        }
        let xf = format!(
            "<xf numFmtId=\"{num_id}\" fontId=\"{font_id}\" fillId=\"{fill_id}\" borderId=\"{border_id}\" xfId=\"0\" applyNumberFormat=\"1\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\"{}>{}</xf>",
            if alignment.is_empty() { "" } else { " applyAlignment=\"1\"" },
            if alignment.is_empty() { String::new() } else { format!("<alignment{alignment}/>") }
        );
        let key = xf.clone();
        if let Some(&i) = self.index.get(&key) {
            return i;
        }
        self.xfs.push(xf);
        self.index.insert(key, self.xfs.len() - 1);
        self.xfs.len() - 1
    }

    fn xml(&self, defaults: &(String, f64)) -> String {
        let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">");
        if !self.formats.is_empty() {
            s.push_str(&format!("<numFmts count=\"{}\">", self.formats.len()));
            for (i, c) in self.formats.iter().enumerate() {
                s.push_str(&format!("<numFmt numFmtId=\"{}\" formatCode=\"{}\"/>", 164 + i, esc(c)));
            }
            s.push_str("</numFmts>");
        }
        // The first font is the default's (what a cell with no style of its own has).
        s.push_str(&format!("<fonts count=\"{}\">", self.fonts.len()));
        for f in &self.fonts {
            s.push_str(f);
        }
        s.push_str("</fonts>");
        let _ = defaults;
        s.push_str(&format!("<fills count=\"{}\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill>", self.fills.len() + 2));
        for f in &self.fills {
            s.push_str(f);
        }
        s.push_str("</fills>");
        s.push_str(&format!("<borders count=\"{}\"><border><left/><right/><top/><bottom/><diagonal/></border>", self.borders.len() + 1));
        for b in &self.borders {
            s.push_str(b);
        }
        s.push_str("</borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>");
        s.push_str(&format!("<cellXfs count=\"{}\">", self.xfs.len()));
        for x in &self.xfs {
            s.push_str(x);
        }
        s.push_str("</cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>");
        if !self.dxfs.is_empty() {
            s.push_str(&format!("<dxfs count=\"{}\">{}</dxfs>", self.dxfs.len(), self.dxfs.concat()));
        }
        s.push_str("</styleSheet>");
        s
    }
}

fn column_letters(mut n: u32) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, (b'A' + (n % 26) as u8) as char);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    out
}

/// Parse frozen pane positions (`(frozen_cols, frozen_rows)`) per sheet name from ODF `settings.xml`
/// (`ooo:view-settings` -> `Views` -> `Tables` -> sheet entry; ODF-S5).
fn parse_frozen_panes(xml: &str) -> HashMap<String, (u32, u32)> {
    let mut out = HashMap::new();
    let Some(doc) = crate::parse_lenient(xml, true) else { return out };
    let root = doc.root_element();
    for settings in children(root, OFFICE, "settings") {
        for set in children(settings, CONFIG, "config-item-set") {
            if attr(set, CONFIG, "name") != Some("ooo:view-settings") {
                continue;
            }
            for views in children(set, CONFIG, "config-item-map-indexed") {
                if attr(views, CONFIG, "name") != Some("Views") {
                    continue;
                }
                for view in children(views, CONFIG, "config-item-map-entry") {
                    for tables in children(view, CONFIG, "config-item-map-named") {
                        if attr(tables, CONFIG, "name") != Some("Tables") {
                            continue;
                        }
                        for entry in children(tables, CONFIG, "config-item-map-entry") {
                            let Some(sheet_name) = attr(entry, CONFIG, "name") else { continue };
                            let mut h_mode = 0i32;
                            let mut v_mode = 0i32;
                            let mut h_pos: Option<u32> = None;
                            let mut v_pos: Option<u32> = None;
                            let mut pos_right: Option<u32> = None;
                            let mut pos_bottom: Option<u32> = None;
                            for item in children(entry, CONFIG, "config-item") {
                                let Some(k) = attr(item, CONFIG, "name") else { continue };
                                let val = item.text().unwrap_or("").trim();
                                match k {
                                    "HorizontalSplitMode" => h_mode = val.parse().unwrap_or(0),
                                    "VerticalSplitMode" => v_mode = val.parse().unwrap_or(0),
                                    "HorizontalSplitPosition" => h_pos = val.parse().ok(),
                                    "VerticalSplitPosition" => v_pos = val.parse().ok(),
                                    "PositionRight" => pos_right = val.parse().ok(),
                                    "PositionBottom" => pos_bottom = val.parse().ok(),
                                    _ => {}
                                }
                            }
                            let cols = if h_mode == 2 { h_pos.or(pos_right).unwrap_or(0) } else { 0 };
                            let rows = if v_mode == 2 { v_pos.or(pos_bottom).unwrap_or(0) } else { 0 };
                            if cols > 0 || rows > 0 {
                                out.insert(sheet_name.to_string(), (cols, rows));
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

/// A spreadsheet document as the bytes of an `.xlsx` made from it.
pub fn to_xlsx(data: &[u8]) -> Result<Vec<u8>, Error> {
    let archive = ibis_formats::zip::Archive::new(data)?;
    let content = archive.read("content.xml")?.ok_or_else(|| bad("content.xml がありません"))?;
    let content = String::from_utf8(content).map_err(|_| bad("content.xml が UTF-8 ではありません"))?;
    crate::check_nesting("content.xml", &content)?;
    let doc = Document::parse_with_options(&content, roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() }).map_err(|e| bad(&format!("content.xml を読めません：{e}")))?;
    let styles_doc_text = archive.read("styles.xml")?.and_then(|b| String::from_utf8(b).ok());
    let styles_doc = styles_doc_text.as_deref().and_then(|t| crate::parse_lenient(t, true));
    let settings_text = archive.read("settings.xml")?.and_then(|b| String::from_utf8(b).ok());
    let frozen_panes = settings_text.as_deref().map(parse_frozen_panes).unwrap_or_default();
    let root = doc.root_element();
    let body = children(root, OFFICE, "body").next().ok_or_else(|| bad("本文がありません"))?;
    let spreadsheet = children(body, OFFICE, "spreadsheet").next().ok_or_else(|| bad("スプレッドシートではありません"))?;

    // Styles: named ones (styles.xml and the document's), the data styles, the defaults.
    let mut cell_styles: HashMap<String, Format> = HashMap::new();
    let mut column_widths: HashMap<String, f64> = HashMap::new();
    let mut cell_maps: HashMap<String, Vec<(String, String)>> = HashMap::new();
    let mut column_break_styles: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut row_heights: HashMap<String, f64> = HashMap::new();
    let mut row_optimal: std::collections::HashSet<String> = std::collections::HashSet::new();
    // The master page of a table style (its page setup).
    let mut table_masters: HashMap<String, String> = HashMap::new();
    // The table styles that hide their sheet (`table:display="false"` of the style's table properties, where Excel writes it).
    let mut hidden_styles: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut data_nodes: Vec<Node> = Vec::new();
    // The graphic, paragraph and text styles (for the shapes).
    let mut drawing_styles: shapes::Styles = HashMap::new();
    // The character formats of the automatic text styles (`style:family="text"`), for the runs of a rich text cell.
    let mut text_styles: HashMap<String, Format> = HashMap::new();
    let mut default_format = Format::default();
    let mut sources: Vec<Node> = Vec::new();
    if let Some(sd) = &styles_doc {
        sources.push(sd.root_element());
    }
    sources.push(root);
    for source in sources.iter().copied() {
        for holder_name in ["styles", "automatic-styles"] {
            for holder in children(source, OFFICE, holder_name) {
                for st in holder.children().filter(|c| c.is_element()) {
                    let name = attr(st, STYLE, "name");
                    match st.tag_name().name() {
                        "style" => {
                            let Some(name) = name else { continue };
                            match attr(st, STYLE, "family") {
                                Some("table-cell") => {
                                    if let Some(display) = attr(st, STYLE, "display-name") {
                                        cell_styles.entry(display.to_string()).or_insert_with(|| read_format(st));
                                    }
                                    cell_styles.insert(name.to_string(), read_format(st));
                                    let maps: Vec<(String, String)> = children(st, STYLE, "map").filter_map(|m| Some((attr(m, STYLE, "condition")?.to_string(), attr(m, STYLE, "apply-style-name")?.to_string()))).collect();
                                    if !maps.is_empty() {
                                        cell_maps.insert(name.to_string(), maps);
                                    }
                                }
                                Some("graphic" | "paragraph" | "text") => {
                                    if attr(st, STYLE, "family") == Some("text") {
                                        text_styles.insert(name.to_string(), read_format(st));
                                    }
                                    let mut p = HashMap::new();
                                    for props in st.children().filter(|c| c.is_element()) {
                                        for a in props.attributes() {
                                            p.insert(a.name().to_string(), a.value().to_string());
                                        }
                                    }
                                    drawing_styles.insert(name.to_string(), (attr(st, STYLE, "parent-style-name").map(str::to_string), p));
                                }
                                Some("table") => {
                                    if children(st, STYLE, "table-properties").next().is_some_and(|p| attr(p, TABLE, "display") == Some("false")) {
                                        hidden_styles.insert(name.to_string());
                                    }
                                    if let Some(m) = attr(st, STYLE, "master-page-name") {
                                        table_masters.insert(name.to_string(), m.to_string());
                                    }
                                }
                                Some("table-column") => {
                                    if let Some(w) = children(st, STYLE, "table-column-properties").next().and_then(|p| attr(p, STYLE, "column-width")).and_then(points) {
                                        column_widths.insert(name.to_string(), w);
                                    }
                                    if children(st, STYLE, "table-column-properties").next().is_some_and(|p| attr(p, FO, "break-before") == Some("page")) {
                                        column_break_styles.insert(name.to_string());
                                    }
                                }
                                Some("table-row") => {
                                    if let Some(p) = children(st, STYLE, "table-row-properties").next() {
                                        if let Some(h) = attr(p, STYLE, "row-height").and_then(points) {
                                            row_heights.insert(name.to_string(), h);
                                        }
                                        if attr(p, STYLE, "use-optimal-row-height") == Some("true") {
                                            row_optimal.insert(name.to_string());
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                        "default-style" if attr(st, STYLE, "family") == Some("table-cell") => default_format = read_format(st),
                        "number-style" | "percentage-style" | "currency-style" | "date-style" | "time-style" | "text-style" | "boolean-style" if st.tag_name().namespace() == Some(NUMBER) => data_nodes.push(st),
                        _ => {}
                    }
                }
            }
        }
    }
    // The cell style named "Default" (the style Excel writes for its Normal style) is the default when the file has no default style.
    if default_format.font.is_none() {
        if let Some(f) = cell_styles.get("Default") {
            default_format.font = f.font.clone();
            default_format.size = default_format.size.or(f.size);
        }
    }
    let pages = page::collect(&sources);
    // Number format codes by style name (a mapped style's code needed first: two passes).
    let mut codes: HashMap<String, String> = HashMap::new();
    for _ in 0..2 {
        for n in &data_nodes {
            let Some(name) = attr(*n, STYLE, "name") else { continue };
            if let Some(code) = number_code(*n, &codes) {
                codes.insert(name.to_string(), code);
            } else if n.tag_name().name() == "text-style" {
                codes.insert(name.to_string(), "@".into());
            }
        }
    }
    let default_font = (default_format.font.clone().unwrap_or_else(|| "Arial".into()), default_format.size.unwrap_or(10.0));
    let resolve = |name: &str| -> Format {
        let mut chain = Vec::new();
        let mut at = Some(name.to_string());
        while let Some(n) = at {
            if chain.len() > 16 {
                break;
            }
            let f = cell_styles.get(&n).cloned().unwrap_or_default();
            at = f.parent.clone();
            chain.push(f);
        }
        let mut out = default_format.clone();
        for f in chain.iter().rev() {
            out = merged(&out, f);
        }
        out
    };
    // The number format code of each cell style (the codes of its data style, through its parents).
    let cell_style_codes: HashMap<String, String> = cell_styles.keys().filter_map(|name| Some((name.clone(), codes.get(&resolve(name).data_style?)?.clone()))).collect();

    let mut styles = Styles::default();
    // Style 0: the default (`Normal`).
    styles.xf(&default_format, None, &default_font);
    let mut sheet_xml: Vec<(String, String)> = Vec::new(); // (name, xml)
    let mut sheet_rels: Vec<String> = Vec::new();
    let mut hidden_sheets: Vec<bool> = Vec::new();
    let mut names_xml = String::new();
    let mut budget_cells = 8_000_000usize;
    // The data validations: the definitions by name.
    let mut validation_defs: HashMap<String, Node> = HashMap::new();
    for defs in children(spreadsheet, TABLE, "content-validations") {
        for d in children(defs, TABLE, "content-validation") {
            if let Some(n) = attr(d, TABLE, "name") {
                validation_defs.insert(n.to_string(), d);
            }
        }
    }
    let mut media_files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut media_by_href: HashMap<String, String> = HashMap::new();
    let mut drawings: Vec<(usize, String, String)> = Vec::new();
    // The notes' parts by sheet: (sheet number, comments, legacy drawing).
    let mut note_parts: Vec<(usize, String, String)> = Vec::new();
    // The charts' parts, and the sheets they read.
    let mut chart_parts: Vec<(String, String)> = Vec::new();
    // The rows in use of each sheet (for a print area that runs to the last row of the grid).
    let mut used_rows: Vec<u32> = Vec::new();
    let mut has_matrix_formulas = false;
    let chart_tables: Vec<(String, Node)> = children(spreadsheet, TABLE, "table").map(|t| (attr(t, TABLE, "name").unwrap_or("Sheet").to_string(), t)).collect();
    for table in children(spreadsheet, TABLE, "table") {
        let name = attr(table, TABLE, "name").unwrap_or("Sheet").to_string();
        // A table named for another file (`'file:///...'#Sheet`) is the cached data of an external reference (Excel writes one per sheet
        // of the file a formula refers to): Excel does not show it.
        let external_cache = name.starts_with("'file:") || name.starts_with("'http:") || name.starts_with("'https:");
        hidden_sheets.push(attr(table, TABLE, "display") == Some("false") || attr(table, TABLE, "style-name").is_some_and(|s| hidden_styles.contains(s)) || external_cache);
        // Columns.
        let mut cols = String::new();
        let mut col = 0u32;
        let mut col_default_style: Vec<(u32, u32, String)> = Vec::new();
        // The widths of the columns and the heights of the rows in order, each with how many have it (EMU; 0 for hidden ones), for what is anchored past its own cell (`past_cell`).
        let (mut widths, mut heights): (Vec<(u32, i64)>, Vec<(u32, i64)>) = (Vec::new(), Vec::new());
        // The last column of the sheet whose style has fo:break-before="page" (see where it is written).
        let mut last_column_break: Option<u32> = None;
        {
            // The columns through nested groups and header columns, in order.
            for c in crate::odf::table_columns(table) {
                let repeat = attr(c, TABLE, "number-columns-repeated").and_then(|v| v.parse::<u32>().ok()).unwrap_or(1).min(MAX_SHEET_COLS);
                let width = attr(c, TABLE, "style-name").and_then(|s| column_widths.get(s)).copied();
                let hidden = crate::odf::column_hidden(c);
                widths.push((repeat, if hidden { 0 } else { emu_of_points(width.unwrap_or(DEFAULT_COLUMN_POINTS)) }));
                if col > 0 && attr(c, TABLE, "style-name").is_some_and(|s| column_break_styles.contains(s)) {
                    last_column_break = Some(col + repeat - 1);
                }
                if let Some(s) = attr(c, TABLE, "default-cell-style-name") {
                    col_default_style.push((col, col + repeat - 1, s.to_string()));
                }
                if width.is_some() || hidden {
                    // The width in characters of the digit width the reader uses.
                    let digit = ibis_formats::EXCEL_METRICS.digit_pt(Some(default_font.0.as_str()), default_font.1);
                    let chars = width.unwrap_or(DEFAULT_COLUMN_POINTS) / digit;
                    // The columns' default cell style (`table:default-cell-style-name`) is the column's `style` where it shows something (a border or a fill): Excel draws it in the
                    // empty cells of the column (the ones the text of a cell reaches in print), and in xlsx `<col style>` means the same.
                    let style_attr = attr(c, TABLE, "default-cell-style-name")
                        .map(&resolve)
                        .filter(|f| f.fill.is_some() || f.borders.iter().any(Option::is_some))
                        .map(|f| format!(" style=\"{}\"", styles.xf(&f, None, &default_font)))
                        .unwrap_or_default();
                    cols.push_str(&format!("<col min=\"{}\" max=\"{}\" width=\"{}\" customWidth=\"1\"{}{}/>", col + 1, col + repeat, ibis_calc::number_to_xml((chars * 256.0).ceil() / 256.0), if hidden { " hidden=\"1\"" } else { "" }, style_attr));
                }
                col += repeat;
            }
        }
        let mut rows_xml = String::new();
        let mut merges: Vec<String> = Vec::new();
        let mut covers = Covers::default();
        let mut links: Vec<(String, String)> = Vec::new();
        let mut pictures: Vec<Picture> = Vec::new();
        let mut drawn: Vec<shapes::Shape> = Vec::new();
        // The notes: (row, column, author, text).
        let mut notes: Vec<(u32, u32, String, String)> = Vec::new();
        // The cells by cell style whose style has style:map conditions (conditional formats Excel writes that way).
        let mut map_cells: std::collections::BTreeMap<String, std::collections::BTreeSet<(u32, u32)>> = std::collections::BTreeMap::new();
        let mut validation_cells: std::collections::BTreeMap<String, std::collections::BTreeSet<(u32, u32)>> = std::collections::BTreeMap::new();
        let mut row = 0u32;
        let mut max_row = 0u32;
        let mut max_col = 0u32;
        let mut pending_rows = String::new();
        // The rows through nested groups and header rows, in order.
        let row_nodes: Vec<Node> = crate::odf::table_rows(table).collect();
        // Rows covered by a merge from above (their cells are covered ones, skipped).
        // The sheet's standard row height: Excel writes it as the style of the last row, which repeats to the end of the sheet (measured on
        // 127 ods with toxlsx: `sheetFormatPr/@defaultRowHeight` equals that row's `style:row-height` in every one).
        let default_row_height = row_nodes.last().and_then(|r| attr(*r, TABLE, "style-name")).and_then(|s| row_heights.get(s)).copied().filter(|h| *h > 0.0);
        for r in row_nodes {
            let row_repeat = attr(r, TABLE, "number-rows-repeated").and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
            let row_style = attr(r, TABLE, "style-name");
            let height = row_style.and_then(|s| row_heights.get(s)).copied();
            let optimal_height = row_style.is_some_and(|s| row_optimal.contains(s));
            let row_hidden = crate::odf::row_hidden(r);
            heights.push((row_repeat, if row_hidden { 0 } else { emu_of_points(height.or(default_row_height).unwrap_or(DEFAULT_ROW_POINTS)) }));
            // The cells of the row: (column, xml) once, for each repeat of the row.
            let mut cells: Vec<(u32, String)> = Vec::new();
            let mut c = 0u32;
            for cell in r.children().filter(|n| n.is_element()) {
                let covered = cell.tag_name().name() == "covered-table-cell";
                if !covered && cell.tag_name().name() != "table-cell" {
                    continue;
                }
                let repeat = attr(cell, TABLE, "number-columns-repeated").and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
                if covered {
                    // A shape or a picture can be anchored to a covered cell too (Excel draws a text box anchored there, positioned from that cell).
                    drawn.extend(shapes::cell_shapes(cell, row, c, &drawing_styles));
                    pictures.extend(cell_pictures(cell, row, c, &drawing_styles));
                    // Excel gives every cell a merge covers the format of the merge's first cell, whatever style the covered cell
                    // has (an ODS whose covered cells have no style, or have another one, is saved with the first cell's format
                    // on all of them: `-SaveAs toxlsx`), so the borders on the far edges of the merge are kept.
                    for k in 0..repeat.min(1024) {
                        let col = c + k;
                        if let Some(xf) = covers.at(row, col) {
                            cells.push((col, format!("<c r=\"{}{}\" s=\"{xf}\"/>", column_letters(col), row + 1)));
                        }
                    }
                    c += repeat;
                    continue;
                }
                let value_type = attr(cell, OFFICE, "value-type").or_else(|| attr(cell, CALCEXT, "value-type"));
                let formula = attr(cell, TABLE, "formula");
                let style_name = attr(cell, TABLE, "style-name").map(str::to_string).or_else(|| col_default_style.iter().find(|(a, b, _)| *a <= c && c <= *b).map(|x| x.2.clone()));
                if let Some(s) = style_name.as_ref().filter(|s| cell_maps.contains_key(*s)) {
                    let set = map_cells.entry(s.clone()).or_default();
                    for rr in 0..row_repeat.min(2048) {
                        for cc in 0..repeat.min(1024) {
                            set.insert((row + rr, c + cc));
                        }
                    }
                }
                if let Some(v) = attr(cell, TABLE, "content-validation-name") {
                    let set = validation_cells.entry(v.to_string()).or_default();
                    for rr in 0..row_repeat.min(2048) {
                        for cc in 0..repeat.min(1024) {
                            set.insert((row + rr, c + cc));
                        }
                    }
                }
                if let Some(note) = children(cell, OFFICE, "annotation").next() {
                    let author = children(note, DC, "creator").next().map(|a| a.text().unwrap_or("").to_string()).unwrap_or_default();
                    let text = children(note, TEXT, "p").map(|p| p.descendants().filter(|d| d.is_text()).filter_map(|d| d.text()).collect::<String>()).collect::<Vec<_>>().join("\n");
                    notes.push((row, c, author, text));
                }
                let found_shapes = shapes::cell_shapes(cell, row, c, &drawing_styles);
                let has_shapes = !found_shapes.is_empty();
                drawn.extend(found_shapes);
                let frames = cell_pictures(cell, row, c, &drawing_styles);
                let has_frames = !frames.is_empty();
                pictures.extend(frames);
                let has_content = value_type.is_some() || formula.is_some() || has_frames || has_shapes || children(cell, OFFICE, "annotation").next().is_some();
                // Excel reads a run of 524288 rows (half of the 1048576 rows of a sheet) or more as the format of the rest of the sheet,
                // not as cells: a run of empty white-filled cells that long adds no rows to what is printed. Measured with Excel (the same
                // ODS with one run of white-filled cells, the rows after it unstyled): 523990 rows and 524287 rows print every row (9894 and
                // 9898 pages), 524288, 524289 and 560000 rows print 1 page.
                if !has_content && row_repeat >= 524_288 {
                    c += repeat;
                    continue;
                }
                // A run of empty unstyled cells, or a very long run of empty styled ones, is skipped.
                // An empty merged cell stays a merge: Excel's `toxlsx` keeps the `mergeCell` of an empty spanned cell with a plain style (9 of 214
                // merges of one ODS had no value and no border or fill), and the cell takes its xf, which the covered cells copy.
                let spanned = ["number-columns-spanned", "number-rows-spanned"].iter().any(|a| attr(cell, TABLE, a).and_then(|v| v.parse::<u32>().ok()).is_some_and(|n| n > 1));
                if !has_content && !spanned && (style_name.is_none() || repeat > 64) {
                    c += repeat;
                    continue;
                }
                let format = style_name.as_deref().map(&resolve).unwrap_or_else(|| default_format.clone());
                // An empty cell whose style draws nothing (no fill, no border; a validation or a font only) is not part of what is
                // shown or printed: a validation over a whole column would otherwise make the sheet a million rows long.
                if !has_content && !spanned && format.fill.is_none() && format.borders.iter().all(Option::is_none) {
                    c += repeat;
                    continue;
                }
                let mut code = format.data_style.as_deref().and_then(|d| codes.get(d)).cloned();
                let (text, link) = cell_text(cell);
                // The value as the cell element for the sheet (`t`, `v`).
                let number = |name: &str| attr(cell, OFFICE, name).and_then(|v| v.parse::<f64>().ok());
                let (t, v): (Option<&str>, Option<String>) = match value_type {
                    Some("float") | Some("percentage") | Some("currency") => (None, number("value").map(ibis_calc::number_to_xml)),
                    Some("date") => {
                        if code.is_none() {
                            code = Some("yyyy/m/d".into());
                        }
                        (None, attr(cell, OFFICE, "date-value").and_then(date_serial).map(ibis_calc::number_to_xml))
                    }
                    Some("time") => {
                        if code.is_none() {
                            code = Some("h:mm:ss".into());
                        }
                        (None, attr(cell, OFFICE, "time-value").and_then(time_serial).map(ibis_calc::number_to_xml))
                    }
                    Some("boolean") => (Some("b"), Some(if attr(cell, OFFICE, "boolean-value") == Some("true") { "1".into() } else { "0".into() })),
                    Some("string") => (Some("str"), Some(attr(cell, OFFICE, "string-value").map_or(text.clone(), str::to_string))),
                    Some("error") => (Some("e"), Some(text.clone())),
                    _ => (None, None),
                };
                if value_type == Some("percentage") && code.is_none() {
                    code = Some("0%".into());
                }
                let xf = styles.xf(&format, code.as_deref(), &default_font);
                let rich = if formula.is_none() && value_type == Some("string") { cell_runs(cell, &text_styles, &format, &default_font) } else { None };
                let span_cols = attr(cell, TABLE, "number-columns-spanned").and_then(|v| parse_span(v, MAX_SHEET_COLS)).unwrap_or(1);
                let span_rows = attr(cell, TABLE, "number-rows-spanned").and_then(|v| parse_span(v, MAX_SHEET_ROWS)).unwrap_or(1);
                let matrix_cols = attr(cell, TABLE, "number-matrix-columns-spanned").and_then(|v| parse_span(v, MAX_SHEET_COLS));
                let matrix_rows = attr(cell, TABLE, "number-matrix-rows-spanned").and_then(|v| parse_span(v, MAX_SHEET_ROWS));
                for k in 0..repeat.min(if has_content { 1024 } else { 64 }) {
                    let col_index = c.saturating_add(k);
                    let start_row = row.saturating_add(1);
                    let reference = format!("{}{}", column_letters(col_index), start_row);
                    let mut x = format!("<c r=\"{reference}\" s=\"{xf}\"");
                    match (formula, &v, t) {
                        (Some(f), v, t) => {
                            let kind = match t {
                                Some("str") => " t=\"str\"",
                                Some("b") => " t=\"b\"",
                                Some("e") => " t=\"e\"",
                                _ => "",
                            };
                            x.push_str(kind);
                            if k == 0 && (matrix_cols.is_some() || matrix_rows.is_some()) {
                                has_matrix_formulas = true;
                                let mc = matrix_cols.unwrap_or(1).clamp(1, MAX_SHEET_COLS);
                                let mr = matrix_rows.unwrap_or(1).clamp(1, MAX_SHEET_ROWS);
                                let end_col = col_index.saturating_add(mc - 1).min(MAX_SHEET_COLS - 1);
                                let end_row = row.saturating_add(mr).min(MAX_SHEET_ROWS);
                                let aref = if (end_col <= col_index && end_row <= start_row) || end_col < col_index || end_row < start_row {
                                    reference.clone()
                                } else {
                                    format!("{reference}:{}{}", column_letters(end_col), end_row)
                                };
                                x.push_str(&format!(" cm=\"1\"><f t=\"array\" ref=\"{aref}\">{}</f>", esc(&formula_to_excel(f))));
                            } else {
                                x.push_str(&format!("><f>{}</f>", esc(&formula_to_excel(f))));
                            }
                            if let Some(v) = v {
                                x.push_str(&format!("<v>{}</v>", esc(v)));
                            }
                            x.push_str("</c>");
                        }
                        (None, Some(v), Some("str")) if rich.as_ref().is_some_and(|(_, plain)| plain == v) => {
                            x.push_str(&format!(" t=\"inlineStr\"><is>{}</is></c>", rich.as_ref().map_or("", |(xml, _)| xml)));
                        }
                        (None, Some(v), Some("str")) => x.push_str(&format!(" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", esc(v))),
                        (None, Some(v), Some(kind)) => x.push_str(&format!(" t=\"{kind}\"><v>{}</v></c>", esc(v))),
                        (None, Some(v), None) => x.push_str(&format!("><v>{v}</v></c>")),
                        (None, None, _) => x.push_str("/>"),
                    }
                    cells.push((col_index, x));
                    if k == 0 && (span_cols > 1 || span_rows > 1) {
                        let end_col = col_index.saturating_add(span_cols - 1).min(MAX_SHEET_COLS - 1);
                        let end_row0 = row.saturating_add(span_rows - 1).min(MAX_SHEET_ROWS - 1);
                        if end_col >= col_index && end_row0 >= row && (end_col > col_index || end_row0 > row) {
                            // (A cell with nothing in it whose format draws nothing is not kept, as above; merged rows of the whole width would be more cells than a sheet may have.)
                            let draws = format.fill.is_some() || format.borders.iter().any(Option::is_some);
                            covers.insert((col_index, end_col), end_row0, draws.then_some(xf));
                            merges.push(format!("{reference}:{}{}", column_letters(end_col), end_row0 + 1));
                        }
                    }
                    if k == 0
                        && let Some(link) = &link
                    {
                        links.push((reference.clone(), link.clone()));
                    }
                }
                max_col = max_col.max(c + repeat.min(1024));
                c += repeat;
            }
            let has_cells = !cells.is_empty();
            let styled = (height.is_some() && !optimal_height) || row_hidden;
            if has_cells || styled {
                for k in 0..row_repeat.min(if has_cells { 2048 } else { 64 }) {
                    let index = row + k;
                    // A row of other rows' repeats has its cells moved down.
                    let mut x = format!("<row r=\"{}\"", index + 1);
                    // ODF-S2: `style:use-optimal-row-height="true"` omits `ht`/`customHeight="1"` so wrapped and
                    // vertically stacked cells expand automatically instead of clipping to the cached 1-line height.
                    if let Some(h) = height.filter(|_| !optimal_height) {
                        x.push_str(&format!(" ht=\"{}\" customHeight=\"1\"", ibis_calc::number_to_xml(h)));
                    }
                    if row_hidden {
                        x.push_str(" hidden=\"1\"");
                    }
                    x.push('>');
                    for (col_index, cell_xml) in &cells {
                        x.push_str(&cell_xml.replacen(&format!("r=\"{}{}\"", column_letters(*col_index), row + 1), &format!("r=\"{}{}\"", column_letters(*col_index), index + 1), 1));
                        if budget_cells == 0 {
                            return Err(bad("セルが多すぎます"));
                        }
                        budget_cells -= 1;
                    }
                    x.push_str("</row>");
                    // A row with only a height or a hiding is kept when a row with cells follows it (a trailing run of them is not
                    // part of what is shown or printed).
                    if has_cells {
                        rows_xml.push_str(&pending_rows);
                        pending_rows.clear();
                        rows_xml.push_str(&x);
                        max_row = max_row.max(index + 1);
                    } else {
                        pending_rows.push_str(&x);
                    }
                }
            }
            row += row_repeat;
        }
        // OpenDocument counts the place of a frame from the cell it is in, however far it is (`svg:y="7cm"` in a row of 5 mm); the sheet's anchor is the cell the corner is in (GitHub issue #249).
        for p in &mut pictures {
            (p.col, p.x) = past_cell(&widths, emu_of_points(DEFAULT_COLUMN_POINTS), MAX_SHEET_COLS, p.col, p.x);
            (p.row, p.y) = past_cell(&heights, emu_of_points(default_row_height.unwrap_or(DEFAULT_ROW_POINTS)), MAX_SHEET_ROWS, p.row, p.y);
        }
        for s in &mut drawn {
            (s.col, s.x) = past_cell(&widths, emu_of_points(DEFAULT_COLUMN_POINTS), MAX_SHEET_COLS, s.col, s.x);
            (s.row, s.y) = past_cell(&heights, emu_of_points(default_row_height.unwrap_or(DEFAULT_ROW_POINTS)), MAX_SHEET_ROWS, s.row, s.y);
        }
        let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">");
        let layout = attr(table, TABLE, "style-name").and_then(|s| table_masters.get(s)).and_then(|m| pages.of_master(m));
        let (sheet_pr, page_xml) = page::xml(layout.as_ref());
        xml.push_str(&sheet_pr);
        used_rows.push(max_row.max(1));
        xml.push_str(&format!("<dimension ref=\"A1:{}{}\"/>", column_letters(max_col.max(1) - 1), max_row.max(1)));
        let pane_xml = match frozen_panes.get(&name).copied() {
            Some((cols, rows)) if cols > 0 || rows > 0 => {
                let mut p = String::from("<pane");
                if cols > 0 {
                    p.push_str(&format!(" xSplit=\"{cols}\""));
                }
                if rows > 0 {
                    p.push_str(&format!(" ySplit=\"{rows}\""));
                }
                p.push_str(&format!(" topLeftCell=\"{}{}\" state=\"frozen\"/>", column_letters(cols), rows + 1));
                p
            }
            _ => String::new(),
        };
        xml.push_str(&format!("<sheetViews><sheetView workbookViewId=\"0\">{pane_xml}</sheetView></sheetViews><sheetFormatPr defaultRowHeight=\"{}\" ibisEmptyRowsAsSaved=\"1\"/>", ibis_calc::number_to_xml(default_row_height.unwrap_or(DEFAULT_ROW_POINTS))));
        if !cols.is_empty() {
            xml.push_str(&format!("<cols>{cols}</cols>"));
        }
        xml.push_str(&format!("<sheetData>{rows_xml}</sheetData>"));
        if !merges.is_empty() {
            xml.push_str(&format!("<mergeCells count=\"{}\">", merges.len()));
            for m in &merges {
                xml.push_str(&format!("<mergeCell ref=\"{m}\"/>"));
            }
            xml.push_str("</mergeCells>");
        }
        let (cond_xml, covered_cond_cells) = features::conditional_xml(table, &|n| cell_styles.get(n).cloned(), &mut styles);
        xml.push_str(&cond_xml);
        // ODF-S4: evaluate `style:map` on cells not already covered by `calcext:conditional-formats` so both coexist
        // on the same sheet without duplicating overlapping LibreOffice/ibis rules.
        let filtered_map_cells: std::collections::BTreeMap<String, std::collections::BTreeSet<(u32, u32)>> = if covered_cond_cells.is_empty() {
            map_cells
        } else {
            map_cells
                .into_iter()
                .filter_map(|(k, set)| {
                    let rem: std::collections::BTreeSet<(u32, u32)> = set.into_iter().filter(|pos| !covered_cond_cells.contains(pos)).collect();
                    (!rem.is_empty()).then_some((k, rem))
                })
                .collect()
        };
        if !filtered_map_cells.is_empty() {
            xml.push_str(&features::style_map_xml(&filtered_map_cells, &cell_maps, &|n| cell_styles.get(n).cloned(), &mut styles, 1000));
        }
        xml.push_str(&features::validations_xml(&validation_defs, &validation_cells));
        let mut rels = String::new();
        if !links.is_empty() {
            xml.push_str("<hyperlinks>");
            for (i, (reference, target)) in links.iter().enumerate() {
                if let Some(location) = target.strip_prefix('#') {
                    xml.push_str(&format!("<hyperlink ref=\"{reference}\" location=\"{}\"/>", esc(&location.replace('.', "!"))));
                } else {
                    xml.push_str(&format!("<hyperlink ref=\"{reference}\" r:id=\"rId{}\"/>", i + 1));
                    rels.push_str(&format!("<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>", i + 1, esc(target)));
                }
            }
            xml.push_str("</hyperlinks>");
        }
        xml.push_str(&page_xml);
        // Excel keeps only the LAST column break of an ODS sheet (fo:break-before="page" on a column style) and drops every earlier column break and every
        // row break. Measured by saving ODS files with 1 to 6 column breaks and with row breaks as xlsx: breaks at 4,8,12 left one break (id 12),
        // 3,6,9,12,15,18 left id 18, 4 and 8 left 8, and any number of row breaks left none.
        if let Some(b) = last_column_break {
            xml.push_str(&format!("<colBreaks count=\"1\" manualBreakCount=\"1\"><brk id=\"{b}\" max=\"1048575\" man=\"1\"/></colBreaks>"));
        }
        // The pictures: a drawing part with the anchors, and the images (read from the package) related from it.
        let mut anchors = String::new();
        let mut drawing_rels = String::new();
        for (n, pic) in pictures.iter().enumerate() {
            let rid = format!("rId{}", n + 1);
            let from = format!("<xdr:from><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:from>", pic.col, pic.x.max(0), pic.row, pic.y.max(0));
            let name = if pic.name.is_empty() { format!("Picture {}", n + 1) } else { pic.name.clone() };
            let body = if pic.chart {
                // A chart: its part, read from the object's folder.
                let Some(content) = archive.read(&format!("{}/content.xml", pic.href.trim_end_matches('/'))).ok().flatten().and_then(|b| String::from_utf8(b).ok()) else { continue };
                let Some(chart) = chart::read_chart(&content, &chart_tables) else { continue };
                let xml = ibis_formats::xls_chart::chart_xml(&chart, &chart::OdsCells { tables: chart_tables.clone(), formats: cell_style_codes.clone() }, &|n| ibis_formats::series_name(n)); // i18n-ok（文書に保存する名前）
                let xml = crate::odp_chart_style::style_chart(xml, &content, false);
                chart_parts.push((format!("xl/charts/chart{}.xml", chart_parts.len() + 1), xml));
                drawing_rels.push_str(&format!("<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart\" Target=\"../charts/chart{}.xml\"/>", chart_parts.len()));
                format!("<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"{}\" name=\"{}\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{}\" cy=\"{}\"/></xdr:xfrm><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:chart xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" r:id=\"{rid}\"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/>", n + 2, esc(&name), pic.width, pic.height)
            } else {
                let Ok(Some(bytes)) = archive.read(&pic.href) else { continue };
                let ext = pic.href.rsplit('.').next().unwrap_or("png").to_ascii_lowercase();
                let file = match media_by_href.get(&pic.href) {
                    Some(f) => f.clone(),
                    None => {
                        let f = format!("image{}.{}", media_files.len() + 1, ext);
                        media_files.push((format!("xl/media/{f}"), bytes));
                        media_by_href.insert(pic.href.clone(), f.clone());
                        f
                    }
                };
                drawing_rels.push_str(&format!("<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/{file}\"/>"));
                format!("<xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"{}\" name=\"{}\" descr=\"{}\"/><xdr:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill>{}<a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic><xdr:clientData/>", n + 2, esc(&name), esc(&pic.descr), crate::odp_style::blip(&rid, pic.opacity), pic.width, pic.height)
            };
            match pic.end {
                Some((c, r, dx, dy)) => anchors.push_str(&format!("<xdr:twoCellAnchor editAs=\"oneCell\">{from}<xdr:to><xdr:col>{c}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{r}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:to>{body}</xdr:twoCellAnchor>", dx.max(0), dy.max(0))),
                None => anchors.push_str(&format!("<xdr:oneCellAnchor>{from}<xdr:ext cx=\"{}\" cy=\"{}\"/>{body}</xdr:oneCellAnchor>", pic.width, pic.height)),
            }
        }
        for (k, shape) in drawn.iter().enumerate() {
            anchors.push_str(&shapes::anchor_xml(shape, 1000 + k));
        }
        let mut rels = rels;
        if !anchors.is_empty() {
            xml.push_str("<drawing r:id=\"rIdDrawing\"/>");
            rels.push_str(&format!("<Relationship Id=\"rIdDrawing\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing\" Target=\"../drawings/drawing{}.xml\"/>", sheet_xml.len() + 1));
            drawings.push((sheet_xml.len() + 1, format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">{anchors}</xdr:wsDr>"), drawing_rels));
        }
        if !notes.is_empty() {
            let n = sheet_xml.len() + 1;
            let mut authors: Vec<&str> = Vec::new();
            let mut list = String::new();
            let mut shapes = String::new();
            for (k, (r, c, author, text)) in notes.iter().enumerate() {
                let at = authors.iter().position(|a| *a == author).unwrap_or_else(|| {
                    authors.push(author);
                    authors.len() - 1
                });
                list.push_str(&format!("<comment ref=\"{}{}\" authorId=\"{at}\"><text><r><t xml:space=\"preserve\">{}</t></r></text></comment>", column_letters(*c), r + 1, esc(text)));
                shapes.push_str(&format!("<v:shape id=\"_x0000_s{}\" type=\"#_x0000_t202\" style=\"position:absolute;margin-left:80pt;margin-top:2pt;width:108pt;height:60pt;z-index:{};visibility:hidden\" fillcolor=\"#ffffe1\" o:insetmode=\"auto\"><v:fill color2=\"#ffffe1\"/><v:shadow on=\"t\" color=\"black\" obscured=\"t\"/><v:path o:connecttype=\"none\"/><v:textbox style=\"mso-direction-alt:auto\"><div style=\"text-align:left\"></div></v:textbox><x:ClientData ObjectType=\"Note\"><x:MoveWithCells/><x:SizeWithCells/><x:Anchor>{}, 15, {}, 2, {}, 15, {}, 16</x:Anchor><x:AutoFill>False</x:AutoFill><x:Row>{r}</x:Row><x:Column>{c}</x:Column></x:ClientData></v:shape>", 1024 * n + k + 1, k + 1, c + 1, r.saturating_sub(1), c + 3, r + 3));
            }
            let authors: String = authors.iter().map(|a| format!("<author>{}</author>", esc(a))).collect();
            let comments = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<comments xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><authors>{authors}</authors><commentList>{list}</commentList></comments>");
            let vml = format!("<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"{n}\"/></o:shapelayout><v:shapetype id=\"_x0000_t202\" coordsize=\"21600,21600\" o:spt=\"202\" path=\"m,l,21600r21600,l21600,xe\"><v:stroke joinstyle=\"miter\"/><v:path gradientshapeok=\"t\" o:connecttype=\"rect\"/></v:shapetype>{shapes}</xml>");
            xml.push_str("<legacyDrawing r:id=\"rIdVml\"/>");
            rels.push_str(&format!("<Relationship Id=\"rIdComments\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments\" Target=\"../comments{n}.xml\"/><Relationship Id=\"rIdVml\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/vmlDrawing\" Target=\"../drawings/vmlDrawing{n}.vml\"/>"));
            note_parts.push((n, comments, vml));
        }
        xml.push_str("</worksheet>");
        sheet_xml.push((name, xml));
        sheet_rels.push(rels);
    }
    if sheet_xml.is_empty() {
        return Err(bad("シートがありません"));
    }
    // Named ranges (`table:named-range`) and workbook-level named expressions (`table:named-expression`, ODF-S3).
    for expressions in children(spreadsheet, TABLE, "named-expressions") {
        for n in children(expressions, TABLE, "named-range") {
            let (Some(name), Some(range)) = (attr(n, TABLE, "name"), attr(n, TABLE, "cell-range-address")) else { continue };
            let Some(text) = named_range_text(range) else { continue };
            names_xml.push_str(&format!("<definedName name=\"{}\">{}</definedName>", esc(name), esc(&text)));
        }
        for n in children(expressions, TABLE, "named-expression") {
            let (Some(name), Some(expression)) = (attr(n, TABLE, "name"), attr(n, TABLE, "expression")) else { continue };
            let expr = formula_to_excel(expression);
            if !expr.is_empty() {
                names_xml.push_str(&format!("<definedName name=\"{}\">{}</definedName>", esc(name), esc(&expr)));
            }
        }
    }
    // The names of one sheet (`table:named-expressions` in the table, scope the sheet) and its print ranges (`table:print-ranges`,
    // ODF 1.3 19.680): Excel writes the print area as a sheet's named range "Print_Area".
    let range_text = |range: &str, used: u32| -> Option<String> {
        let (a_str, b_opt) = split_range_colon(range);
        let (sheet_a, cell_a) = split_reference(a_str);
        match (sheet_a, b_opt) {
            // A range to the last row of the grid (1048576) is as long as the sheet's rows in use, as Excel prints it.
            (Some(s), Some(b_str)) => {
                let (_, b) = split_reference(b_str);
                let digits = b.trim_start_matches('$').trim_start_matches(|c: char| c.is_ascii_alphabetic()).trim_start_matches('$');
                let b = if digits == "1048576" { format!("{}{used}", b.trim_end_matches(|c: char| c.is_ascii_digit())) } else { b };
                Some(format!("{}!{cell_a}:{b}", sheet_ref(&s)))
            }
            (Some(s), None) => Some(format!("{}!{cell_a}", sheet_ref(&s))),
            _ => None,
        }
    };
    for (i, table) in children(spreadsheet, TABLE, "table").enumerate() {
        let mut print_area: Option<String> = None;
        // Excel keeps `_xlnm.Print_Titles` after `_xlnm.Print_Area` (its names are in alphabetical order); the print layout reads
        // the titles only when they come after the area (the xlsx reader of the app drops them otherwise).
        let mut print_titles: Option<String> = None;
        for expressions in children(table, TABLE, "named-expressions") {
            // Excel writes the title columns and rows together as a named expression (`of:=['S'.$A:.$A]~['S'.$2:.$4]`: the
            // parts joined by `~`), and keeps them as `_xlnm.Print_Titles` (`'S'!$A:$A,'S'!$2:$4`; `-SaveAs toxlsx`).
            for n in children(expressions, TABLE, "named-expression") {
                let Some(name) = attr(n, TABLE, "name") else { continue };
                if name != "Print_Titles" {
                    if let Some(expression) = attr(n, TABLE, "expression") {
                        let expr = formula_to_excel(expression);
                        if !expr.is_empty() {
                            names_xml.push_str(&format!("<definedName name=\"{}\" localSheetId=\"{i}\">{}</definedName>", esc(name), esc(&expr)));
                        }
                    }
                    continue;
                }
                let Some(expression) = attr(n, TABLE, "expression").and_then(|e| e.strip_prefix("of:=")) else { continue };
                let parts: Option<Vec<String>> = expression
                    .split('~')
                    .map(|part| {
                        let part = part.strip_prefix('[')?.strip_suffix(']')?;
                        let (a_str, b_opt) = split_range_colon(part);
                        let (sheet, cell_a) = split_reference(a_str);
                        let sheet = sheet?;
                        let range = match b_opt {
                            Some(b_str) => format!("{cell_a}:{}", split_reference(b_str).1),
                            None => cell_a,
                        };
                        Some(format!("{}!{range}", sheet_ref(&sheet)))
                    })
                    .collect();
                if let Some(parts) = parts {
                    print_titles = Some(parts.join(","));
                }
            }
            for n in children(expressions, TABLE, "named-range") {
                let (Some(name), Some(range)) = (attr(n, TABLE, "name"), attr(n, TABLE, "cell-range-address")) else { continue };
                if name == "Print_Area" {
                    print_area = range_text(range, used_rows.get(i).copied().unwrap_or(1)).or(print_area);
                } else if name == "Print_Titles" {
                    // Excel writes the title rows as `$A$r1:$XFD$r2` and the title columns as `$A$1:$C$1048576` (whole-sheet
                    // extent on the other axis); the workbook name is `_xlnm.Print_Titles` with `$r1:$r2` / `$A:$C`.
                    let (a_str, b_opt) = split_range_colon(range);
                    if let ((Some(s), a), Some(b_str)) = (split_reference(a_str), b_opt)
                        && let Some(lines) = whole_lines(&a, &split_reference(b_str).1)
                    {
                        // (The titles are fixed, whatever the file says.)
                        let fixed: Vec<String> = lines.split(':').map(|line| format!("${}", line.trim_start_matches('$'))).collect();
                        print_titles = Some(format!("{}!{}", sheet_ref(&s), fixed.join(":")));
                    }
                } else if let Some(text) = named_range_text(range) {
                    names_xml.push_str(&format!("<definedName name=\"{}\" localSheetId=\"{i}\">{}</definedName>", esc(name), esc(&text)));
                }
            }
        }
        if print_area.is_none() {
            let ranges: Vec<String> = attr(table, TABLE, "print-ranges").unwrap_or("").split_whitespace().filter_map(|r| range_text(r, used_rows.get(i).copied().unwrap_or(1))).collect();
            if !ranges.is_empty() {
                print_area = Some(ranges.join(","));
            }
        }
        if let Some(text) = print_area {
            names_xml.push_str(&format!("<definedName name=\"_xlnm.Print_Area\" localSheetId=\"{i}\">{}</definedName>", esc(&text)));
        }
        if let Some(text) = print_titles {
            names_xml.push_str(&format!("<definedName name=\"_xlnm.Print_Titles\" localSheetId=\"{i}\">{}</definedName>", esc(&text)));
        }
    }

    // The package.
    let mut zip = ibis_ooxml::zip::Writer::new();
    let meta = ibis_ooxml::zip::EntryMeta::new();
    let put = |zip: &mut ibis_ooxml::zip::Writer, name: &str, data: &str| zip.add(name, meta, data.as_bytes()).map_err(|e| bad(&format!("{e}")));
    let mut types = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"vml\" ContentType=\"application/vnd.openxmlformats-officedocument.vmlDrawing\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Default Extension=\"jpg\" ContentType=\"image/jpeg\"/><Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/><Default Extension=\"gif\" ContentType=\"image/gif\"/><Default Extension=\"bmp\" ContentType=\"image/bmp\"/><Default Extension=\"tif\" ContentType=\"image/tiff\"/><Default Extension=\"tiff\" ContentType=\"image/tiff\"/><Default Extension=\"svg\" ContentType=\"image/svg+xml\"/><Default Extension=\"emf\" ContentType=\"image/x-emf\"/><Default Extension=\"wmf\" ContentType=\"image/x-wmf\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>");
    let mut workbook_rels = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    let mut sheets = String::new();
    for (i, (name, _)) in sheet_xml.iter().enumerate() {
        types.push_str(&format!("<Override PartName=\"/xl/worksheets/sheet{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>", i + 1));
        workbook_rels.push_str(&format!("<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{}.xml\"/>", i + 1, i + 1));
        sheets.push_str(&format!("<sheet name=\"{}\" sheetId=\"{}\"{} r:id=\"rId{}\"/>", esc(name), i + 1, if hidden_sheets[i] { " state=\"hidden\"" } else { "" }, i + 1));
    }
    let styles_rid = sheet_xml.len() + 1;
    workbook_rels.push_str(&format!("<Relationship Id=\"rId{styles_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>"));
    if has_matrix_formulas {
        types.push_str("<Override PartName=\"/xl/metadata.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheetMetadata+xml\"/>");
        workbook_rels.push_str(&format!("<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/sheetMetadata\" Target=\"metadata.xml\"/>", styles_rid + 1));
    }
    workbook_rels.push_str("</Relationships>");
    for (n, ..) in &drawings {
        types.push_str(&format!("<Override PartName=\"/xl/drawings/drawing{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawing+xml\"/>"));
    }
    for (name, _) in &chart_parts {
        types.push_str(&format!("<Override PartName=\"/{name}\" ContentType=\"application/vnd.openxmlformats-officedocument.drawingml.chart+xml\"/>"));
    }
    for (n, ..) in &note_parts {
        types.push_str(&format!("<Override PartName=\"/xl/comments{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml\"/>"));
    }
    types.push_str("</Types>");
    put(&mut zip, "[Content_Types].xml", &types)?;
    put(&mut zip, "_rels/.rels", "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>")?;
    let defined = if names_xml.is_empty() { String::new() } else { format!("<definedNames>{names_xml}</definedNames>") };
    put(&mut zip, "xl/workbook.xml", &format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><bookViews><workbookView/></bookViews><sheets>{sheets}</sheets>{defined}<calcPr calcId=\"191029\"/></workbook>"))?;
    put(&mut zip, "xl/_rels/workbook.xml.rels", &workbook_rels)?;
    put(&mut zip, "xl/styles.xml", &styles.xml(&default_font))?;
    if has_matrix_formulas {
        put(
            &mut zip,
            "xl/metadata.xml",
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<metadata xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:xda=\"http://schemas.microsoft.com/office/spreadsheetml/2017/dynamicarray\"><metadataTypes count=\"1\"><metadataType name=\"XLDAPR\" minSupportedVersion=\"120000\" copy=\"1\" pasteAll=\"1\" pasteValues=\"1\" merge=\"1\" splitFirst=\"1\" rowColShift=\"1\" clearFormats=\"1\" clearComments=\"1\" assign=\"1\" coerce=\"1\" cellMeta=\"1\"/></metadataTypes><futureMetadata name=\"XLDAPR\" count=\"1\"><bk><extLst><ext uri=\"{bdbb8cdc-fa1e-496e-a857-3c3f30c029c3}\"><xda:dynamicArrayProperties fDynamic=\"1\" fCollapsed=\"0\"/></ext></extLst></bk></futureMetadata><cellMetadata count=\"1\"><bk><rc t=\"1\" v=\"0\"/></bk></cellMetadata></metadata>",
        )?;
    }
    for (i, (_, xml)) in sheet_xml.iter().enumerate() {
        put(&mut zip, &format!("xl/worksheets/sheet{}.xml", i + 1), xml)?;
        if !sheet_rels[i].is_empty() {
            put(&mut zip, &format!("xl/worksheets/_rels/sheet{}.xml.rels", i + 1), &format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{}</Relationships>", sheet_rels[i]))?;
        }
    }
    for (n, xml, rels) in &drawings {
        put(&mut zip, &format!("xl/drawings/drawing{n}.xml"), xml)?;
        put(&mut zip, &format!("xl/drawings/_rels/drawing{n}.xml.rels"), &format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rels}</Relationships>"))?;
    }
    for (name, xml) in &chart_parts {
        put(&mut zip, name, xml)?;
    }
    for (n, comments, vml) in &note_parts {
        put(&mut zip, &format!("xl/comments{n}.xml"), comments)?;
        put(&mut zip, &format!("xl/drawings/vmlDrawing{n}.vml"), vml)?;
    }
    for (name, bytes) in &media_files {
        zip.add(name, meta, bytes).map_err(|e| bad(&format!("{e}")))?;
    }
    let _ = BTreeMap::<u8, u8>::new();
    zip.finish().map_err(|e| bad(&format!("{e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_are_made_excels() {
        assert_eq!(formula_to_excel("of:=SUM([.A1:.A3];2)"), "SUM(A1:A3,2)");
        assert_eq!(formula_to_excel("of:=[.B2]*[$Sheet2.C3]+1"), "B2*Sheet2!C3+1");
        assert_eq!(formula_to_excel("of:=IF([.A1]>0;\"a;b\";\"c\")"), "IF(A1>0,\"a;b\",\"c\")");
        assert_eq!(formula_to_excel("of:=SUM(['My Sheet'.A1:.B2])"), "SUM('My Sheet'!A1:B2)");
        assert_eq!(formula_to_excel("of:=[Data.$A$1]~[Data.B2]"), "Data!$A$1,Data!B2");
        assert_eq!(formula_to_excel("of:=AREAS(([.A1]~[.B2]))+SUM([.A1]~[.B2];3;[.C1]~[.C3])"), "AREAS((A1,B2))+SUM((A1,B2),3,(C1,C3))");
        assert_eq!(formula_to_excel("of:=$$Rate+1&\"$$~\""), "Rate+1&\"$$~\"");
        assert_eq!(formula_to_excel("of:=SUM({1;2|3;4})"), "SUM({1,2;3,4})");
        assert_eq!(formula_to_excel("of:=COM.MICROSOFT.CONCAT([.A1];[.B1])"), "CONCAT(A1,B1)");
        assert_eq!(formula_to_excel("of:=LEN(COM.MICROSOFT.SINGLE([.A1:.A3]))"), "LEN(_xlfn.SINGLE(A1:A3))");
    }

    #[test]
    fn lengths_dates_and_times() {
        assert!((points("2.54cm").unwrap() - 72.0).abs() < 1e-9);
        assert!((points("1in").unwrap() - 72.0).abs() < 1e-9);
        assert_eq!(date_serial("2024-01-31"), Some(45322.0));
        assert!((date_serial("2024-01-31T12:00:00").unwrap() - 45322.5).abs() < 1e-9);
        assert!((time_serial("PT12H30M00S").unwrap() - 0.520_833_333_333_333_3).abs() < 1e-12);
        assert_eq!(column_letters(0), "A");
        assert_eq!(column_letters(27), "AB");
    }

    #[test]
    fn a_small_document_becomes_a_workbook() {
        let content = r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:number="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0">
<office:automatic-styles>
<number:percentage-style style:name="N11"><number:number number:decimal-places="1" number:min-integer-digits="1"/><number:text>%</number:text></number:percentage-style>
<style:style style:name="ce1" style:family="table-cell"><style:text-properties fo:font-weight="bold" fo:color="#ff0000"/></style:style>
<style:style style:name="ce2" style:family="table-cell" style:data-style-name="N11"/>
<style:style style:name="co1" style:family="table-column"><style:table-column-properties style:column-width="2.54cm"/></style:style>
</office:automatic-styles>
<office:body><office:spreadsheet>
<table:table table:name="Data"><table:table-column table:style-name="co1"/><table:table-column/>
<table:table-row><table:table-cell office:value-type="string" table:style-name="ce1"><text:p>Total</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="12.5"/></table:table-row>
<table:table-row><table:table-cell table:formula="of:=[.B1]*2" office:value-type="float" office:value="25"/><table:table-cell office:value-type="percentage" office:value="0.125" table:style-name="ce2"/></table:table-row>
</table:table></office:spreadsheet></office:body></office:document-content>"##;
        let mut zip = ibis_ooxml::zip::Writer::new();
        let meta = ibis_ooxml::zip::EntryMeta::new();
        zip.add("mimetype", meta, MIMETYPE.as_bytes()).unwrap();
        zip.add("content.xml", meta, content.as_bytes()).unwrap();
        let ods = zip.finish().unwrap();
        assert!(is_ods(&ods));
        let xlsx = to_xlsx(&ods).unwrap();
        let p = ibis_formats::read(&xlsx).unwrap();
        let sheet = ibis_doc_model::sheet_calc::sheet_of_slide(&p.slides[0]).unwrap();
        let value = |r: u32, c: u32| sheet.cell(r, c).map(|x| x.value.clone());
        assert_eq!(value(0, 0), Some(ibis_doc_model::CellValue::Text("Total".into())));
        assert_eq!(value(0, 1), Some(ibis_doc_model::CellValue::Number(12.5)));
        assert_eq!(sheet.cell(1, 0).and_then(|c| c.formula.clone()).as_deref(), Some("B1*2"));
        assert_eq!(value(1, 0), Some(ibis_doc_model::CellValue::Number(25.0)));
        let style = |r: u32, c: u32| sheet.styles[sheet.cell(r, c).unwrap().style as usize].clone();
        assert!(style(0, 0).bold);
        assert_eq!(style(0, 0).color, ibis_doc_model::Rgb(0xFF0000));
        assert_eq!(style(1, 1).number_format, "0.0%");
        assert_eq!(sheet.cell(1, 1).unwrap().text, "12.5%");
    }

    /// GitHub issue #249: a pie's data labels show the value in the number format of its cells (`4,622pcs`: the chart's `c:numCache` formatCode is the first cell's) and the percentage
    /// in the format of the labels' own data style (`0.0%`, `c:numFmt` of the `c:dLbls`).
    #[test]
    fn a_pie_labels_keep_the_cells_format_and_the_percentage_format() {
        let content = r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:number="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink">
<office:automatic-styles>
<number:number-style style:name="N5"><number:number number:decimal-places="0" number:grouping="true"/><number:text>pcs</number:text></number:number-style>
<style:style style:name="ce5" style:family="table-cell" style:data-style-name="N5"/>
</office:automatic-styles>
<office:body><office:spreadsheet>
<table:table table:name="Data"><table:table-column/><table:table-column/>
<table:table-row><table:table-cell office:value-type="string"><text:p>Alpha</text:p><draw:frame svg:x="0in" svg:y="0in" svg:width="3in" svg:height="2in"><draw:object xlink:href="Object 1/"/></draw:frame></table:table-cell><table:table-cell office:value-type="float" office:value="4622" table:style-name="ce5"><text:p>4,622pcs</text:p></table:table-cell></table:table-row>
<table:table-row><table:table-cell office:value-type="string"><text:p>Beta</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="412" table:style-name="ce5"><text:p>412pcs</text:p></table:table-cell></table:table-row>
</table:table></office:spreadsheet></office:body></office:document-content>"##;
        let chart = r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:chart="urn:oasis:names:tc:opendocument:xmlns:chart:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:number="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0">
<office:automatic-styles>
<number:percentage-style style:name="N49"><number:number number:decimal-places="1" number:min-decimal-places="1" number:min-integer-digits="1"/><number:text>%</number:text></number:percentage-style>
<style:style style:family="chart" style:name="G0S0" style:data-style-name="N49"><style:chart-properties chart:link-data-style-to-source="false" chart:data-label-number="value-and-percentage" chart:data-label-text="true"/></style:style>
</office:automatic-styles>
<office:body><office:chart><chart:chart chart:class="chart:circle" svg:width="216pt" svg:height="144pt"><chart:plot-area>
<chart:axis chart:dimension="x" chart:name="primary-x"><chart:categories table:cell-range-address="Data.$A$1:.$A$2"/></chart:axis>
<chart:series chart:values-cell-range-address="Data.$B$1:.$B$2" chart:class="chart:circle" chart:style-name="G0S0"><chart:data-label chart:style-name="G0S0"/></chart:series>
</chart:plot-area></chart:chart></office:chart></office:body></office:document-content>"##;
        let mut zip = ibis_ooxml::zip::Writer::new();
        let meta = ibis_ooxml::zip::EntryMeta::new();
        zip.add("mimetype", meta, MIMETYPE.as_bytes()).unwrap();
        zip.add("content.xml", meta, content.as_bytes()).unwrap();
        zip.add("Object 1/content.xml", meta, chart.as_bytes()).unwrap();
        let ods = zip.finish().unwrap();
        let xlsx = to_xlsx(&ods).unwrap();
        let part = ibis_formats::test_files::part_text(&xlsx, "xl/charts/chart1.xml").expect("the chart part");
        assert!(part.contains("<c:formatCode>") && part.contains("pcs&quot;</c:formatCode>"), "the values keep the cells' format: {part}");
        assert!(part.contains(r#"<c:numFmt formatCode="0.0%" sourceLinked="0"/>"#), "the labels' percentage format: {part}");
    }

    /// K0461: only the whole height or width of the sheet is a whole column or row, and each part keeps its `$`.
    #[test]
    fn k0461_whole_columns_and_rows_of_a_name() {
        for (range, expected) in [
            ("Sheet1.$B$1:Sheet1.$C$1048576", Some("Sheet1!$B:$C")),
            ("Sheet1.B$1:.$C1048576", Some("Sheet1!B:$C")),
            ("Sheet1.$A$3:Sheet1.$XFD$4", Some("Sheet1!$3:$4")),
            ("Sheet1.$A3:.$XFD$4", Some("Sheet1!3:$4")),
            ("Sheet1.$A$1:Sheet1.$XFD$1048576", Some("Sheet1!$1:$1048576")),
            ("Sheet1.$B$2:Sheet1.$C$1048576", Some("Sheet1!$B$2:$C$1048576")),
            ("Sheet1.$B$3:Sheet1.$XFD$4", Some("Sheet1!$B$3:$XFD$4")),
            ("Sheet1.$B:.$C", Some("Sheet1!$B:$C")),
            ("Sheet1.$B$3", Some("Sheet1!$B$3")),
            ("$Sheet1.$B$1:$Sheet3.$C$1048576", Some("Sheet1:Sheet3!$B:$C")),
            (".$B$3", None),
        ] {
            assert_eq!(named_range_text(range).as_deref(), expected, "{range}");
        }
    }

    /// K0461: a name of one sheet that spans several sheets keeps them all, as one of the workbook does; the print area still ends at the last row in use, and the print titles are whole rows.
    #[test]
    fn k0461_the_names_of_one_sheet() {
        let ranges = |list: &[(&str, &str)]| {
            let names: String = list.iter().map(|(name, range)| format!(r#"<table:named-range table:name="{name}" table:base-cell-address="Sheet1.$A$1" table:cell-range-address="{range}"/>"#)).collect();
            format!("<table:named-expressions>{names}</table:named-expressions>")
        };
        let row = r#"<table:table-row><table:table-cell office:value-type="float" office:value="1"/></table:table-row>"#;
        let across = "Sheet1.$B$3:Sheet3.$C$4";
        let own = ranges(&[("Own", across), ("Column", "Sheet1.$B$1:Sheet1.$C$1048576"), ("Print_Area", "Sheet1.$A$1:Sheet1.$B$1048576"), ("Print_Titles", "Sheet1.$A$1:Sheet1.$XFD$2")]);
        let content = format!(
            r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"><office:body><office:spreadsheet><table:table table:name="Sheet1">{row}{row}{row}{own}</table:table><table:table table:name="Sheet2">{row}</table:table><table:table table:name="Sheet3">{row}</table:table>{}</office:spreadsheet></office:body></office:document-content>"#,
            ranges(&[("Book", across)])
        );
        let mut zip = ibis_ooxml::zip::Writer::new();
        let meta = ibis_ooxml::zip::EntryMeta::new();
        zip.add("mimetype", meta, MIMETYPE.as_bytes()).unwrap();
        zip.add("content.xml", meta, content.as_bytes()).unwrap();
        let workbook = ibis_formats::test_files::part_text(&to_xlsx(&zip.finish().unwrap()).unwrap(), "xl/workbook.xml").expect("the workbook part");
        for expected in [
            r#"<definedName name="Book">Sheet1:Sheet3!$B$3:$C$4</definedName>"#,
            r#"<definedName name="Own" localSheetId="0">Sheet1:Sheet3!$B$3:$C$4</definedName>"#,
            r#"<definedName name="Column" localSheetId="0">Sheet1!$B:$C</definedName>"#,
            r#"<definedName name="_xlnm.Print_Area" localSheetId="0">Sheet1!$A$1:$B$3</definedName>"#,
            r#"<definedName name="_xlnm.Print_Titles" localSheetId="0">Sheet1!$1:$2</definedName>"#,
        ] {
            assert!(workbook.contains(expected), "{expected}: {workbook}");
        }
    }

    /// With `ODS_OUT` set, the workbooks made from the test files are written there (to be checked with the validator).
    #[test]
    fn the_workbooks_made_from_documents_are_written_for_checking() {
        let Ok(dir) = std::env::var("ODS_OUT") else { return };
        for name in ["ods_features_lo.ods", "lo_pictures.ods", "ods_charts_lo.ods", "ods_shapes_lo.ods"] {
            let data = std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();
            std::fs::write(std::path::Path::new(&dir).join(format!("{name}.xlsx")), to_xlsx(&data).unwrap()).unwrap();
        }
    }
}
