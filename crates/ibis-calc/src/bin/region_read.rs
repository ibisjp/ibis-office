// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Reads the inputs of the region measurement (`scripts/region/patterns.tsv`, design `tasks/doc/design/K0039-region-measure.md`) the way ibisOffice reads them now, and
//! writes the answers in the same columns as `scripts/region/measure.ps1` (Excel's), so that `scripts/region/compare.py` can lay the two side by side.
//!
//! ```text
//! ibis-region-read scripts/region/patterns.tsv > target/region/out/ibis.tsv
//! ```
//!
//! type (a cell typed into) is `input::parse_input`; csv is `input::parse_imported`; value, datevalue, timevalue, numbervalue and formula_local are the formulas, calculated by the
//! engine (`recalc::evaluate`); display is `numfmt::format_text_only`. ibisOffice has no regional setting yet: every row is the same whatever the Windows region.

use std::io::Write;

use ibis_calc::eval::{Book, convert};
use ibis_calc::input::{Typed, parse_imported, parse_input};
use ibis_calc::numfmt;
use ibis_calc::recalc;
use ibis_calc::value::CellValue;

/// A book with nothing in it (the formulas of the patterns refer to no cell).
struct Empty;

impl Book for Empty {
    fn sheet_count(&self) -> usize {
        1
    }
    fn sheet_name(&self, _sheet: usize) -> &str {
        "Sheet1"
    }
    fn value(&self, _sheet: usize, _row: u32, _column: u32) -> CellValue {
        CellValue::Empty
    }
    fn formula(&self, _sheet: usize, _row: u32, _column: u32) -> Option<&str> {
        None
    }
    fn for_each_cell(&self, _sheet: usize, _area: (u32, u32, u32, u32), _f: &mut dyn FnMut(u32, u32, &CellValue)) {}
    fn extent(&self, _sheet: usize) -> (u32, u32) {
        (100, 100)
    }
    fn defined_name(&self, _name: &str, _sheet: Option<usize>) -> Option<String> {
        None
    }
}

/// A JSON string (`"..."` with `\\`, `\"`, `\n`, `\uXXXX` and surrogate pairs) as text.
fn json_string(s: &str) -> String {
    let s = s.trim();
    let inner = s.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(s);
    let mut units: Vec<u16> = Vec::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            let mut buf = [0u16; 2];
            units.extend_from_slice(c.encode_utf16(&mut buf));
            continue;
        }
        match chars.next() {
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                units.push(u16::from_str_radix(&hex, 16).unwrap_or(0xfffd));
            }
            Some('n') => units.push(b'\n' as u16),
            Some('r') => units.push(b'\r' as u16),
            Some('t') => units.push(b'\t' as u16),
            Some('b') => units.push(8),
            Some('f') => units.push(12),
            Some(other) => {
                let mut buf = [0u16; 2];
                units.extend_from_slice(other.encode_utf16(&mut buf));
            }
            None => {}
        }
    }
    String::from_utf16_lossy(&units)
}

/// As the PowerShell script writes a text: printable ASCII as it is, the backslash doubled, every other UTF-16 unit as `\uXXXX`.
fn esc(s: &str) -> String {
    let mut out = String::new();
    for unit in s.encode_utf16() {
        match unit {
            0x5c => out.push_str("\\\\"),
            0x20..=0x7e => out.push(unit as u8 as char),
            _ => out.push_str(&format!("\\u{unit:04x}")),
        }
    }
    out
}

/// What a number with this format is (the same reading as measure.ps1's `Read-Cell`).
fn kind_of_format(fmt: &str) -> &'static str {
    if fmt.is_empty() || fmt == "General" {
        return "number";
    }
    let quoted = regex::Regex::new(r#""[^"]*"|\[[^\]]*\]|\\."#).unwrap();
    let bare = quoted.replace_all(fmt, "");
    let mut has_date = bare.chars().any(|c| "dDyYgGeE".contains(c));
    let has_time = bare.chars().any(|c| "hHsS".contains(c)) || regex::Regex::new(r"\[h+\]").unwrap().is_match(fmt);
    if regex::Regex::new(r"E[+-]").unwrap().is_match(&bare) {
        has_date = false;
    }
    if has_date && has_time {
        "datetime"
    } else if has_date {
        "date"
    } else if has_time {
        "time"
    } else if fmt.contains('%') {
        "percent"
    } else if fmt.contains(['$', '\u{a5}', '\u{20ac}', '\u{a3}']) || fmt.contains("[$") {
        "currency"
    } else if fmt.contains("?/?") {
        "fraction"
    } else {
        "number"
    }
}

/// (kind, value2, text, numfmt) of a value with the number format the engine gave it.
fn describe(value: &CellValue, fmt: Option<&str>) -> (String, String, String, String) {
    let fmt = fmt.unwrap_or("General");
    match value {
        CellValue::Empty => ("empty".into(), String::new(), String::new(), fmt.into()),
        CellValue::Bool(b) => ("bool".into(), if *b { "True" } else { "False" }.into(), String::new(), fmt.into()),
        CellValue::Text(t) => ("text".into(), t.clone(), t.clone(), fmt.into()),
        CellValue::Error(e) => ("error".into(), e.as_str().into(), e.as_str().into(), fmt.into()),
        CellValue::Number(n) => {
            let text = numfmt::format_text_only(value, if fmt == "General" { "General" } else { fmt }, false);
            (kind_of_format(fmt).into(), format!("{n:?}"), text, fmt.into())
        }
    }
}

fn calculate(formula: &str) -> (String, String, String, String) {
    let (value, unsupported) = recalc::evaluate(&Empty, (0, 0, 0), formula.strip_prefix('=').unwrap_or(formula));
    let (kind, v2, text, fmt) = describe(&value, None);
    if unsupported {
        return ("unsupported".into(), v2, text, fmt);
    }
    (kind, v2, text, fmt)
}

fn quote(text: &str) -> String {
    text.replace('"', "\"\"")
}

fn main() {
    // `--region de-DE` reads by that region's settings (data/regions.tsv); without it, as ibisOffice reads with no region set (the legacy reading).
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut region_name = String::from("ibis");
    if let Some(i) = args.iter().position(|a| a == "--region") {
        let name = args.get(i + 1).cloned().expect("--region needs a name");
        let region = ibis_calc::region::Region::named(&name).unwrap_or_else(|| panic!("no region {name} in data/regions.tsv"));
        ibis_calc::region::set_current(region);
        region_name = name;
        args.drain(i..=i + 1);
    }
    let path = args.first().cloned().expect("usage: ibis-region-read [--region NAME] <patterns.tsv>");
    let tsv = std::fs::read_to_string(&path).expect("patterns.tsv");
    // Dates without a year take this year (measure.ps1 recorded Excel's own year the same day).
    convert::set_current_year(2026);
    let out = std::io::stdout();
    let mut out = out.lock();
    writeln!(out, "region\tgroup\tid\tmethod\tinput\tkind\tvalue2\ttext\tnumfmt\terror\tnote").unwrap();
    for line in tsv.lines().skip(1) {
        let fields: Vec<&str> = line.splitn(4, '\t').collect();
        if fields.len() < 4 {
            continue;
        }
        let (id, group, methods, input) = (fields[0], fields[1], fields[2], json_string(fields[3]));
        // typev, typef, typel and typec are `type` read in other ways in Excel (Range.Value, Formula, FormulaLocal, Text to Columns); ibisOffice reads a typed text one way.
        let methods: Vec<&str> = methods.split(',').flat_map(|m| if m == "type" { vec!["type", "typev", "typef", "typel", "typec"] } else { vec![m] }).collect();
        for method in methods {
            let (kind, value2, text, numfmt, note) = match method {
                "type" | "typev" | "typef" | "typel" | "typec" => match parse_input(&input, false) {
                    Typed::Formula(f) => {
                        let (k, v, t, n) = calculate(&f);
                        (k, v, t, n, "formula".to_string())
                    }
                    Typed::Value(v, fmt) => {
                        let (k, v2, t, n) = describe(&v, fmt);
                        (k, v2, t, n, String::new())
                    }
                },
                "csv" => match parse_imported(&input, false) {
                    Typed::Formula(f) => {
                        let (k, v, t, n) = calculate(&f);
                        (k, v, t, n, "formula".to_string())
                    }
                    Typed::Value(v, fmt) => {
                        let (k, v2, t, n) = describe(&v, fmt);
                        (k, v2, t, n, String::new())
                    }
                },
                "datevalue" | "value" | "timevalue" | "numbervalue" => {
                    let name = method.to_uppercase();
                    let (k, v, t, n) = calculate(&format!("{name}(\"{}\")", quote(&input)));
                    (k, v, t, n, String::new())
                }
                "formula_local" => {
                    let (k, v, t, n) = calculate(&input);
                    (k, v, t, n, "en-US syntax only".to_string())
                }
                "display" => {
                    let (value, fmt) = input.split_once('|').unwrap_or((input.as_str(), "General"));
                    let n: f64 = value.parse().unwrap_or(f64::NAN);
                    let text = numfmt::format_text_only(&CellValue::Number(n), fmt, false);
                    (kind_of_format(fmt).to_string(), format!("{n:?}"), text, fmt.to_string(), String::new())
                }
                _ => ("skipped".into(), String::new(), String::new(), String::new(), "not read by ibisOffice's calc crate".to_string()),
            };
            writeln!(out, "{region_name}\t{group}\t{id}\t{method}\t{}\t{kind}\t{}\t{}\t{}\t\t{}", esc(&input), esc(&value2), esc(&text), esc(&numfmt), esc(&note)).unwrap();
        }
    }
}
