// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0177 to K0179 T16 (`tasks/doc/test-design/K0177-K0179-xlsx-pdf-borders-wrap.md`, R11), looked for in the source: where a printed cell's borders, its text's start,
//! the room under its last baseline and its glyphs' advances are set, no typeface's name, no row or page number decides; the advances of a printed or shown cell's
//! text are rounded in one function, which every path that lays a cell's text out (painted, measured for the wrap, the printed regions, the line counts) calls;
//! and the two tables of #364 (the user's exceptions of 12-07) are as long as before.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The text of the function `name` of `source`, from `fn name` to the next item at the left margin.
fn body<'a>(source: &'a str, name: &str) -> &'a str {
    let at = source.find(&format!("fn {name}(")).or_else(|| source.find(&format!("fn {name}<"))).unwrap_or_else(|| panic!("fn {name}"));
    let rest = &source[at..];
    let end = rest[1..].find("\n}\n").map_or(rest.len(), |e| e + 3);
    &rest[..end]
}

/// (1) No typeface's name in the functions that set the printed borders' and text's places, the room under the last baseline and the advances.
#[test]
fn k0177_k0179_t16_no_typeface_or_row_in_the_rules() {
    let view = read("crates/ibis-office-xlsx/src/sheet_view.rs");
    let digit = read("crates/ibis-formats/src/font_digit.rs");
    let functions = [
        (&view, "whole_point_advances"),
        (&view, "printed_row_belows"),
        (&view, "printed_bottom_below"),
        (&view, "printed_text_start_pt"),
        (&view, "printed_text_room_padding_pt"),
        (&view, "border_quads"),
        (&digit, "printed_line_parts_uncached"),
        (&digit, "char_advance_pt"),
        (&digit, "max_digit_px"),
    ];
    for (source, name) in functions {
        let text = body(source, name);
        for typeface in ["\"Arial", "\"BIZ UD", "\"Calibri", "\"Times New Roman", "\"Segoe", "\"Meiryo", "\"Yu Gothic", "\"游", "\"Tahoma", "\"Verdana"] {
            let code: Vec<&str> = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect();
            assert!(!code.iter().any(|l| l.contains(typeface)), "{name} names a typeface ({typeface})");
        }
        // The reproducers' rows and pages (vc's row 66 on page 11 and row 7, ids 619 and 796; vd's B8) are not named.
        for number in ["== 66", "== 65", "== 11", "== 10", "619", "796", "== 7 ", "== 6 "] {
            let code: Vec<&str> = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect();
            assert!(!code.iter().any(|l| l.contains(number)), "{name} tells a row or page by its number ({number})");
        }
    }
}

/// (2) The advances of a cell's text are rounded in one function (`whole_point_advances`), and these are all the paths that call it: the painted line (plain and rich text),
/// the width measured for the wrap and the column (`printed_shaped_width`), the scenario helpers (`shown_texts`, `shaped_cell_glyphs` for K0237), and the screen's edit layout (plain and rich text).
/// A new path that laid a cell's text out without it would break the lines where they are not drawn.
#[test]
fn k0177_k0179_t16_one_rounding_of_the_advances() {
    let view = read("crates/ibis-office-xlsx/src/sheet_view.rs");
    assert_eq!(view.matches("fn whole_point_advances(").count(), 1);
    let calls = view.matches("whole_point_advances(&mut line").count();
    assert_eq!(calls, 7, "the paths that lay a cell's text out (listed above); a new one is added here with its reason");
    assert!(view.contains("pub fn printed_shaped_width("), "the one measure of a printed text's width");
}

/// (3) The two tables of #364 (the exceptions the user allowed, 12-07) are as long as before K0177 to K0179: no row was added for them.
#[test]
fn k0177_k0179_t16_the_364_tables_are_as_before() {
    let sheet = read("crates/ibis-doc-model/src/sheet.rs");
    assert!(sheet.contains("const LETTER_ON_A4_PERCENT: [(u32, u32, u32); 12]"));
    assert!(sheet.contains("const PRINT_SCALE_S: [(&str, f64, f64); 103]"));
}
