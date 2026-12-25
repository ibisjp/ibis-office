// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! `Range.Text`: the text a cell shows (GitHub issue #252, `tasks/doc/test-design/issue-252-vba-text-open-local.md` R1). The value in its
//! number format; a number of General with as many digits as its column holds; a number, a logical value or an error its column cannot hold
//! as `#` across the column; a string as it is, whatever its column. Widths are compared in the pixels of a 96 dpi screen at 100 % (the
//! screen's scale is not the document's: Excel answers the same at every scale, and the reporter's 43e8cb88 put GDI's pixels back into
//! points for the same reason). The host measures the text in the cell's font (`HOST_OP_MEASURE_TEXT`: the DLL has no fonts); without a
//! host (the DLL's own tests) the text is not fitted.

use ibis_vba_abi::IbisVbaHostVtable;
use serde::{Deserialize, Serialize};

use crate::protocol::CellValJson;

/// Ask the host for the widths of `texts` in a font (pixels of a 96 dpi screen) and the font's widest digit (`ibis_vba_abi::HOST_OP_MEASURE_TEXT`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MeasureTextRequest {
    pub font: String,
    pub size: f64,
    #[serde(default)]
    pub bold: bool,
    pub texts: Vec<String>,
    /// The workbook's standard font and size (the column's padding and characters are counted in its digit).
    #[serde(default)]
    pub standard_font: Option<String>,
    #[serde(default)]
    pub standard_size: Option<f64>,
}

/// The host's answer to [`MeasureTextRequest`].
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MeasureTextResponse {
    /// The width of each text, in pixels of a 96 dpi screen.
    pub widths: Vec<f64>,
    /// The cell's padding inside its column, in the same pixels (ECMA-376 Part 1 18.3.1.13: from the font's widest digit).
    pub padding: f64,
    /// The standard font's widest digit (what the column's characters are counted in), in the same pixels.
    #[serde(default)]
    pub standard_digit: f64,
}

/// What is needed of a cell.
pub(crate) struct Cell<'a> {
    pub value: &'a CellValJson,
    pub number_format: Option<&'a str>,
    pub font: &'a str,
    pub size: f64,
    pub bold: bool,
    /// The column's width, in points (`None`: the standard width, 8 characters of the standard font's digit).
    pub column_pt: Option<f64>,
    pub standard_font: &'a str,
    pub standard_size: f64,
}

fn calc_value(v: &CellValJson) -> ibis_calc::CellValue {
    match v {
        CellValJson::Empty => ibis_calc::CellValue::Empty,
        CellValJson::Number(n) => ibis_calc::CellValue::Number(*n),
        CellValJson::Text(t) => ibis_calc::CellValue::Text(t.clone()),
        CellValJson::Bool(b) => ibis_calc::CellValue::Bool(*b),
        CellValJson::Error(e) => ibis_calc::CellValue::Error(ibis_calc::CellError::parse(e).unwrap_or(ibis_calc::CellError::Value)),
    }
}

/// The cell's text as it is shown.
pub(crate) fn shown(cell: &Cell, host: &IbisVbaHostVtable) -> String {
    let code = cell.number_format.filter(|c| !c.is_empty()).unwrap_or("General");
    let value = calc_value(cell.value);
    let text = ibis_calc::numfmt::format_text_only(&value, code, false);
    let number = match cell.value {
        CellValJson::Empty | CellValJson::Text(_) => return text,
        CellValJson::Number(n) => Some(*n),
        CellValJson::Bool(_) | CellValJson::Error(_) => None,
    };
    // A number in the text format `@` is shown as General (Excel's answers).
    let general = number.is_some() && (code.eq_ignore_ascii_case("general") || code == "@");
    // A date or time format of a number outside Excel's dates (before 1900-01-00, after 9999-12-31) is `#` across the column.
    let no_date = number.is_some_and(|n| ibis_calc::numfmt::is_date_format(code) && !(0.0..2_958_466.0).contains(&n));
    let text = if general { ibis_calc::numfmt::general(number.unwrap_or_default(), 11) } else { text };
    let mut texts = vec![text.clone(), "#".to_owned()];
    if let (true, Some(n)) = (general, number) {
        texts.extend((1..=11).rev().map(|w| ibis_calc::numfmt::general(n, w)));
        // A negative number that rounds to no digit is "-0" in General and "0" in `@` (Excel's answers for -0.4 and -0.125 from 2
        // characters to 3.5 at 11 pt, `test/fixtures/issue252-vba/narrow.windows.tsv`).
        if n < 0.0 && n > -0.5 {
            texts.push(if code == "@" { "0" } else { "-0" }.to_owned());
        }
    }
    // The one digit a number rounds to (its width measured: `@` shows it only where it fits).
    let digit_text = number.filter(|n| *n >= 0.0 && n.round() < 10.0).map(|n| format!("{}", n.round() as u8));
    if let Some(t) = &digit_text {
        texts.push(t.clone());
    }
    let Some(measured) = measure(host, cell, &texts) else {
        return text;
    };
    // The room: the column in whole pixels less the padding (as the sheet's screen lays a cell out, `sheet_view.rs`).
    let column_px = match cell.column_pt {
        Some(pt) => ((pt * 96.0 / 72.0) + 0.5 + 1e-3).floor(),
        None => standard_column_px(measured.standard_digit),
    };
    let room = column_px - measured.padding;
    let fits = |w: f64| w <= room + 0.01;
    let hashes = || "#".repeat((room.max(0.0) / measured.widths[1].max(0.1)).floor() as usize);
    if no_date {
        return hashes();
    }
    if general {
        // General has at most as many characters as the room holds of the standard font's widest digit (ECMA-376 Part 1 18.3.1.13 counts a
        // column in them; Excel's answers: 3.14159 and 1.2E+11 in 8.43 characters, 0.13 in 5), and of those as many as fit in the cell's
        // font. A column too narrow for any shows General's one digit when the number rounds to one, else `#`; the text format `@` shows
        // `#` across the column.
        let digit = if measured.standard_digit > 0.0 { measured.standard_digit } else { measured.widths[1].max(0.1) };
        let chars = (((room / digit) + 1e-6).floor() as usize).clamp(1, 11);
        let candidates = texts.len() - usize::from(digit_text.is_some());
        for (t, w) in texts[..candidates].iter().zip(&measured.widths).skip(2) {
            if t.trim_start_matches('-').chars().count() <= chars && fits(*w) {
                return t.clone();
            }
        }
        // Too narrow for any: a number that rounds to one digit is that digit (General shows it even past the cell's edge; the text
        // format `@` only when it fits), else `#` across the column (General at least one).
        if code == "@" {
            if let Some(t) = digit_text.filter(|_| fits(*measured.widths.last().unwrap_or(&f64::MAX))) {
                return t;
            }
            return hashes();
        }
        if let Some(t) = digit_text {
            return t;
        }
        let h = hashes();
        return if h.is_empty() { "#".to_owned() } else { h };
    }
    if fits(measured.widths[0]) {
        return text;
    }
    hashes()
}

/// The pixels of a column of the standard width: `baseColWidth` 8 digits and the padding, rounded up to a multiple of 8 pixels (ECMA-376
/// Part 1 18.3.1.81; as `ibis_formats::xlsx::base_column_width` for Windows, which this library cannot depend on: 8 digits of 7 px make 64).
fn standard_column_px(digit: f64) -> f64 {
    if digit <= 0.0 {
        return 64.0;
    }
    let padding = 2.0 * (digit / 4.0).ceil() + 1.0;
    ((8.0 * digit + padding) / 8.0).ceil() * 8.0
}

fn measure(host: &IbisVbaHostVtable, cell: &Cell, texts: &[String]) -> Option<MeasureTextResponse> {
    let request = MeasureTextRequest { font: cell.font.to_owned(), size: cell.size, bold: cell.bold, texts: texts.to_vec(), standard_font: Some(cell.standard_font.to_owned()), standard_size: Some(cell.standard_size) };
    let bytes = serde_json::to_vec(&request).ok()?;
    let (status, out) = host.invoke(ibis_vba_abi::HOST_OP_MEASURE_TEXT, &bytes)?;
    if status != 0 {
        return None;
    }
    let response: MeasureTextResponse = serde_json::from_slice(&out).ok()?;
    (response.widths.len() == texts.len()).then_some(response)
}
