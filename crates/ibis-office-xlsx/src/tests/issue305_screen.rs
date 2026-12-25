// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #305 on the screen (`tasks/doc/test-design/issue-305.md` T9 to T13 and T16): the pitch of the lines of wrapped cells in the window's device pixels, measured on screenshots
//! of the scenario's window (the tops of the dark bands of the text), against Excel 365's window (the design's tables, measured on this PC's Excel at 96 DPI and the submitter's at 192).
//!
//! This program's zoom of 100 % draws a point as one pixel; Excel's 100 % at 96 DPI draws it as 4/3 (a row of 409 pt is 545 pixels). So Excel's zoom `z` is this program's `z * 4/3`
//! (`EXCEL_ZOOM`), and the pixels are compared there.
use ibis_doc_model::{Command, SheetCommand, sheet_command::StyleChange};

use crate::ext::*;
use crate::shell::scenario::{Scenario, repo_root, with_window_scale};

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue305_t9_screen_pitch_96dpi", t9),
        ("xlsx::issue305_t10_screen_pitch_by_zoom", t10),
        ("xlsx::issue305_t11_screen_pitch_200_percent_scale", t11),
        ("xlsx::issue305_t12_overlay_screen_96dpi", t12),
        ("xlsx::issue305_t13_overlay_screen_200_percent_in_blank_lines", t13),
        ("xlsx::issue305_t16_edit_font_then_undo", t16),
    ]
}

/// This program's zoom that draws a sheet as Excel's 100 % does at 96 DPI (1.0 on Windows/Linux/Web where 100 % is 96 px/in, 4/3 on Mac where it is 72; #431).
const EXCEL_ZOOM: f32 = 96.0 / crate::shell::editor::SHEET_PX_PER_INCH_AT_100;

/// Logical pixels per typographic point at ibisOffice zoom `z`.
fn px_per_pt(z: f32) -> f32 {
    z * crate::shell::editor::SHEET_PX_PER_INCH_AT_100 / 72.0
}

/// The dark bands (text, or a black picture) of the screenshot between `x0` and `x1`, from `y0` to `y1`: `(top, bottom)` of each run of rows with a grey (not coloured) pixel darker than
/// `dark_below`, runs 3 pixels apart or closer taken as one.
fn bands(shot: &std::path::Path, x0: u32, x1: u32, y0: u32, y1: u32, dark_below: i32) -> Vec<(u32, u32)> {
    let image = image::open(shot).expect("the screenshot").to_rgba8();
    let (w, h) = image.dimensions();
    let dark = |x: u32, y: u32| {
        let p = image.get_pixel(x, y).0;
        let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
        r.max(g).max(b) < dark_below && (r - g).abs() < 24 && (g - b).abs() < 24
    };
    let mut out: Vec<(u32, u32)> = Vec::new();
    for y in y0..y1.min(h) {
        if (x0..x1.min(w)).any(|x| dark(x, y)) {
            match out.last_mut() {
                Some(b) if y <= b.1 + 3 => b.1 = y,
                _ => out.push((y, y)),
            }
        }
    }
    out
}

/// The picture of the overlay's workbook (a black frame of 4 x 2 boxes): the first row from `y0` down whose dark pixels fill 9 tenths of `x0..x1` (its top line) and the last such row
/// within `height` of it (its bottom line).
fn filled_rows(shot: &std::path::Path, x0: u32, x1: u32, y0: u32, y1: u32, height: u32) -> Option<(u32, u32)> {
    let image = image::open(shot).expect("the screenshot").to_rgba8();
    let full = |y: u32| (x0..x1).filter(|&x| image.get_pixel(x, y).0[..3].iter().all(|&c| c < 60)).count() as f32 >= 0.9 * (x1 - x0) as f32;
    let top = (y0..y1.min(image.height())).find(|&y| full(y))?;
    let bottom = (top..(top + height).min(image.height())).filter(|&y| full(y)).last()?;
    Some((top, bottom))
}

/// The column (from 0) and row (from 0) of a reference such as `B3`.
fn cell_of(reference: &str) -> (u32, u32) {
    let letters: String = reference.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    let column = letters.chars().fold(0u32, |n, c| n * 26 + (c as u32 - 'A' as u32 + 1)) - 1;
    (column, reference[letters.len()..].parse::<u32>().unwrap() - 1)
}

fn zoom(s: &mut Scenario, z: f32) {
    s.update(move |e, w, cx| e.set_zoom(Some(z), w, cx));
    s.settle();
}

fn go(s: &mut Scenario, reference: &str) {
    let r = reference.to_string();
    s.update(move |e, w, cx| {
        e.go_to_reference(&r, w, cx);
    });
    s.settle();
}

/// The device pixels per pixel of the window.
fn device(s: &mut Scenario) -> f32 {
    s.update(|_, w, _| w.scale_factor())
}

/// The tops of the lines of a cell (scrolled into view), in device pixels: the bands from the cell's top to its bottom (or the workspace's) in its first 30 points of width (the
/// characters every line starts with). The cell's edges are its size (a point is `z` pixels of the window) around its centre.
fn cell_line_tops(s: &mut Scenario, sheet_cell: &str, z: f32) -> Vec<u32> {
    go(s, sheet_cell);
    let reference = sheet_cell.rsplit('!').next().unwrap();
    let (column, row) = cell_of(reference);
    let k = device(s);
    let (x0, x1, y0, y1) = s.with(move |e, _| {
        let c = e.cell_center(column, row).expect("the cell's centre");
        let (_, sheet) = e.current_sheet().expect("a sheet");
        let px_pt = px_per_pt(z);
        let pt = |v: i64| v as f32 / ibis_doc_model::EMU_PER_POINT as f32 * px_pt;
        let (w, h) = (pt(sheet.columns.get(column as usize).copied().unwrap_or(sheet.default_column)), pt(sheet.rows.get(row as usize).copied().unwrap_or(sheet.default_row)));
        let ws = e.workspace_bounds.expect("the workspace");
        let (cx, cy) = (f32::from(c.x), f32::from(c.y));
        let (left, top) = (cx - w / 2.0, cy - h / 2.0);
        let bottom = (top + h).min(f32::from(ws.origin.y + ws.size.height) - crate::sheet_ui::SCROLLBAR_ROOM);
        (((left + 3.0) * k) as u32, ((left + 30.0 * px_pt) * k) as u32, ((top + 2.0) * k) as u32, ((bottom - 1.0) * k) as u32)
    });
    let shot = s.screenshot(&sheet_cell.replace('!', "-"));
    bands(&shot, x0, x1, y0, y1, 120).into_iter().map(|b| b.0).collect()
}

fn pitch(tops: &[u32], lines: usize) -> Option<f32> {
    (tops.len() >= lines).then(|| (tops[lines - 1] - tops[0]) as f32 / (lines - 1) as f32)
}

/// `issue-305-excel.tsv`: id, font, size, wrap, Excel's screen pitch (96 DPI, px).
fn excel_table() -> Vec<(u32, String, f32, String, u32)> {
    std::fs::read_to_string(repo_root().join("tasks/doc/test-design/issue-305-excel.tsv"))
        .unwrap()
        .lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Some((f[0].parse().ok()?, f[1].to_string(), f[2].parse().ok()?, f[5].to_string(), f[7].parse().ok()?))
        })
        .collect()
}

/// The cell of each id of `line-pitch-matrix.cases.json`.
fn matrix_cells() -> std::collections::HashMap<u32, String> {
    let text = std::fs::read_to_string(repo_root().join("test/fixtures/issue305/line-pitch-matrix.cases.json")).unwrap();
    let mut out = std::collections::HashMap::new();
    for part in text.split('{').skip(1) {
        let field = |name: &str| part.split(&format!("\"{name}\": ")).nth(1).map(|v| v.split([',', '}']).next().unwrap().trim().trim_matches('"').to_string());
        if let (Some(id), Some(cell)) = (field("id"), field("cell")) {
            out.insert(id.parse().unwrap(), cell);
        }
    }
    out
}

fn open(path: &str, scale: f32) -> Scenario {
    with_window_scale(scale, || {
        let mut s = Scenario::open(path);
        s.size(1600., 1300.);
        s.settle();
        s
    })
}

/// T9: the 148 cells of 6 lines of `line-pitch-matrix.xlsx` (18 typefaces at 9 to 36 pt, kana and abc, bold) at a scale of 1 and Excel's 100 %: each pitch within 1 pixel of Excel's.
fn t9() {
    let cells = matrix_cells();
    let mut s = open("test/fixtures/issue305/line-pitch-matrix.xlsx", 1.0);
    zoom(&mut s, EXCEL_ZOOM);
    let (mut off, mut checked) = (Vec::new(), 0);
    for (id, font, size, wrap, excel) in excel_table() {
        if wrap != "newline" {
            continue;
        }
        let tops = cell_line_tops(&mut s, &cells[&id], EXCEL_ZOOM);
        let ours = pitch(&tops, 6).unwrap_or_else(|| panic!("{id} {font} {size}: 6 lines on the screen, {tops:?}"));
        checked += 1;
        if (ours - excel as f32).abs() > 1.0 {
            off.push(format!("{id} {font} {size}: {ours:.2} px, Excel {excel}"));
        }
    }
    eprintln!("T9: {checked} cells, {} off: {off:?}", off.len());
    assert_eq!(checked, 148);
    assert!(off.is_empty(), "{off:?}");
}

/// T10: `line-pitch-zoom.xlsx` (8 typefaces, 11 pt, 10 lines) at Excel's 75, 90, 100, 125, 150 and 200 %: each pitch within 1 pixel of Excel's window.
fn t10() {
    let excel: [(&str, [Option<u32>; 6]); 8] = [
        ("A2", [Some(18), Some(22), Some(24), Some(30), Some(36), Some(48)]),
        ("B2", [Some(15), Some(18), Some(20), Some(25), Some(30), Some(40)]),
        ("C2", [Some(19), Some(23), Some(25), Some(31), Some(38), Some(50)]),
        ("D2", [Some(16), Some(19), Some(21), Some(26), Some(32), Some(42)]),
        ("E2", [Some(14), Some(16), Some(18), Some(23), Some(27), Some(36)]),
        ("F2", [Some(19), Some(23), Some(25), Some(31), Some(38), Some(50)]),
        ("G2", [Some(14), Some(16), Some(18), Some(23), Some(27), Some(36)]),
        ("H2", [Some(14), Some(17), Some(19), Some(24), Some(29), None]),
    ];
    let mut s = open("test/fixtures/issue305/line-pitch-zoom.xlsx", 1.0);
    let mut off = Vec::new();
    for (i, percent) in [75.0f32, 90.0, 100.0, 125.0, 150.0, 200.0].into_iter().enumerate() {
        let z = percent / 100.0 * EXCEL_ZOOM;
        zoom(&mut s, z);
        for (cell, values) in &excel {
            let Some(want) = values[i] else { continue };
            let tops = cell_line_tops(&mut s, cell, z);
            let ours = pitch(&tops, 10).unwrap_or_else(|| panic!("{cell} at {percent} %: 10 lines, {tops:?}"));
            if (ours - want as f32).abs() > 1.0 {
                off.push(format!("{cell} {percent}%: {ours:.2} px, Excel {want}"));
            }
        }
    }
    assert!(off.is_empty(), "{off:?}");
}

/// T11: a scale of 2 (192 DPI), Excel's 100 %: 11 pt lines of 5 typefaces of `line-pitch-matrix.xlsx` within 0.4 pt of the submitter's Excel (the issue's table).
fn t11() {
    let excel = [("C2", "游明朝", 17.25f32), ("C7", "BIZ UDゴシック", 12.37), ("C19", "Calibri", 14.25), ("C6", "Meiryo UI", 15.00), ("C3", "游ゴシック", 17.62)]; // i18n-ok (typeface names)
    let mut s = open("test/fixtures/issue305/line-pitch-matrix.xlsx", 2.0);
    zoom(&mut s, EXCEL_ZOOM);
    let k = device(&mut s);
    assert_eq!(k, 2.0);
    let mut off = Vec::new();
    for (cell, font, want) in excel {
        let tops = cell_line_tops(&mut s, cell, EXCEL_ZOOM);
        let ours = pitch(&tops, 6).unwrap() / k / 96.0 * 72.0;
        eprintln!("T11 {font}: {ours:.2} pt (Excel {want})");
        if (ours - want).abs() > 0.4 {
            off.push(format!("{font}: {ours:.2} pt, Excel {want}"));
        }
    }
    assert!(off.is_empty(), "{off:?}");
}

/// The overlay workbook (`overlay-blank-lines.xlsx`: 游明朝 11 pt lines 01 to 21, 3 blank lines, 22 to 31 in A2:H3, a black picture 371 pt under A2's top) at Excel's `percent`:
/// (the picture's top less the top of "01", in lines; the bands of the text left of the picture; the picture's rows).
fn overlay(scale: f32, percent: f32) -> (f32, Vec<(u32, u32)>, (u32, u32)) {
    let mut s = open("test/fixtures/issue305/overlay-blank-lines.xlsx", scale);
    let z = percent / 100.0 * EXCEL_ZOOM;
    zoom(&mut s, z);
    go(&mut s, "A1");
    let k = device(&mut s);
    let (left, top, bottom) = s.with(move |e, _| {
        let (a, b, c) = (e.cell_center(0, 0).unwrap(), e.cell_center(1, 0).unwrap(), e.cell_center(2, 0).unwrap());
        let b_left = f32::from(b.x) - (f32::from(c.x) - f32::from(b.x)) / 2.0;
        let a_left = 2.0 * f32::from(a.x) - b_left;
        let ws = e.workspace_bounds.unwrap();
        // Row 1 is 18 pt: its bottom is 9 pt under its centre.
        (a_left, f32::from(a.y) + 9.0 * px_per_pt(z), f32::from(ws.origin.y + ws.size.height) - crate::sheet_ui::SCROLLBAR_ROOM)
    });
    let px_pt = px_per_pt(z);
    let shot = s.screenshot(&format!("overlay-{percent}"));
    // The text's first characters, left of the picture (15 pt in from A's left edge).
    let text = bands(&shot, ((left + 2.0) * k) as u32, ((left + 12.0 * px_pt) * k) as u32, ((top + 1.0) * k) as u32, (bottom * k) as u32, 200);
    let picture = filled_rows(&shot, ((left + 40.0 * px_pt) * k) as u32, ((left + 200.0 * px_pt) * k) as u32, ((top + 1.0) * k) as u32, (bottom * k) as u32, (32.0 * px_pt * k) as u32).expect("the picture");
    let lines = pitch(&text.iter().map(|b| b.0).collect::<Vec<_>>(), 15).expect("15 lines");
    ((picture.0 - text[0].0) as f32 / lines, text, picture)
}

/// T12: scale 1, Excel's 75, 90 and 100 %: the picture's top is 20.28, 19.91 and 20.33 lines under the top of "01" (within 0.15) and not on "22".
fn t12() {
    let mut off = Vec::new();
    for (percent, want) in [(75.0, 20.28f32), (90.0, 19.91), (100.0, 20.33)] {
        let (lines, text, picture) = overlay(1.0, percent);
        let clear_of_22 = text.get(21).is_none_or(|b| picture.1 < b.0);
        eprintln!("T12 {percent}%: {lines:.2} lines (Excel {want}), picture {picture:?}, 21 {:?} 22 {:?}", text.get(20), text.get(21));
        if (lines - want).abs() > 0.15 || !clear_of_22 {
            off.push(format!("{percent}%: {lines:.2} lines, Excel {want}; clear of 22: {clear_of_22}"));
        }
    }
    assert!(off.is_empty(), "{off:?}");
}

/// T13: scale 2, Excel's 90 % (the submitter's window): the picture's top 21.5 lines (within 0.2) under the top of "01", the picture between the bottom of "21" and the top of "22".
fn t13() {
    let (lines, text, picture) = overlay(2.0, 90.0);
    eprintln!("T13: {lines:.2} lines, picture {picture:?}, 21 {:?} 22 {:?}", text.get(20), text.get(21));
    assert!((lines - 21.5).abs() <= 0.2, "{lines:.2} lines, Excel 21.5");
    assert!(picture.0 > text[20].1 && picture.1 < text[21].0, "the picture {picture:?} between 21 {:?} and 22 {:?}", text[20], text[21]);
}

/// T16: 3 lines typed into an empty cell (Alt+Enter) in 游明朝 11 pt, then Calibri 20 pt, Undo and Redo: the pitch is Excel's screen pitch of the font at each step (24 and 35 pixels
/// at 96 DPI, T9's table).
fn t16() {
    let mut s = open("test/fixtures/issue305/line-pitch-zoom.xlsx", 1.0);
    zoom(&mut s, EXCEL_ZOOM);
    let format = |s: &mut Scenario, change: StyleChange| {
        s.update(move |e, _, cx| {
            let sheet = e.current_slide;
            let range = ibis_doc_model::CellRange { first_row: 9, first_column: 1, last_row: 9, last_column: 1 };
            e.run_sheet(vec![Command::Sheet(SheetCommand::SetFormat { sheet, ranges: vec![range], change })], cx);
        });
        s.settle();
    };
    // Row 10 tall enough for 3 lines of 20 pt (the pitch is what is measured, not the fit of the row), and column B wide enough for a line of 20 pt: in the fixture's width
    // “01 あいうえお” wraps at 20 pt (in Excel too), the 6 lines are taller than the row, and the bottom-aligned block cuts the first line's top, which is not the pitch.
    s.update(|e, _, cx| {
        let sheet = e.current_slide;
        e.run_sheet(vec![Command::Sheet(SheetCommand::SetSize { sheet, axis: ibis_doc_model::sheet_command::Axis::Rows, first: 9, last: 9, size: 150 * ibis_doc_model::EMU_PER_POINT })], cx);
        e.run_sheet(vec![Command::Sheet(SheetCommand::SetSize { sheet, axis: ibis_doc_model::sheet_command::Axis::Columns, first: 1, last: 1, size: 200 * ibis_doc_model::EMU_PER_POINT })], cx);
    });
    format(&mut s, StyleChange::Font(Some("游明朝".into()))); // i18n-ok (typeface name)
    format(&mut s, StyleChange::FontSize(1100));
    format(&mut s, StyleChange::WrapText(true));
    go(&mut s, "B10");
    s.type_text("01 あいうえお"); // i18n-ok (test text)
    s.key("alt-enter");
    s.type_text("02 あいうえお"); // i18n-ok (test text)
    s.key("alt-enter");
    s.type_text("03 あいうえお"); // i18n-ok (test text)
    s.key("enter");
    s.settle();
    let mut steps = Vec::new();
    let mut measure = |s: &mut Scenario, label: &str| {
        let tops = cell_line_tops(s, "B10", EXCEL_ZOOM);
        let p = pitch(&tops, 3).unwrap_or_else(|| panic!("{label}: 3 lines, {tops:?}"));
        steps.push((label.to_string(), p));
        p
    };
    let yu = measure(&mut s, "游明朝 11"); // i18n-ok (typeface name)
    format(&mut s, StyleChange::Font(Some("Calibri".into())));
    format(&mut s, StyleChange::FontSize(2000));
    let calibri = measure(&mut s, "Calibri 20");
    // Undo and redo as the scenarios write them: cmd, which is Ctrl on Windows and Linux (`scenario::platform_keystroke`); a Mac's ctrl-z is no undo.
    s.key("cmd-z");
    s.key("cmd-z");
    s.settle();
    let undone = measure(&mut s, "undo");
    s.key("cmd-y");
    s.key("cmd-y");
    s.settle();
    let redone = measure(&mut s, "redo");
    eprintln!("T16: {steps:?}");
    assert!((yu - 24.0).abs() <= 1.0 && (undone - 24.0).abs() <= 1.0, "{steps:?}");
    assert!((calibri - 35.0).abs() <= 1.0 && (redone - 35.0).abs() <= 1.0, "{steps:?}");
}
