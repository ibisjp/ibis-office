// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0179 on the screen (`tasks/doc/test-design/K0177-K0179-xlsx-pdf-borders-wrap.md` T11, T13 and T14): how many lines a wrapped cell's text takes in the window, counted on
//! screenshots of the scenario's window (the dark bands of the text in the cell), against Excel 365's screen (E3(c): `Range.CopyPicture xlScreen` at 96 DPI and 100 %,
//! `test/fixtures/office-truth/2026-12-09-k0177/e3c-screen.tsv`) and Excel's window at 75, 100 and 200 % (E4, `e4-window.tsv`). Excel's 100 % is this program's 4/3 (`EXCEL_ZOOM`, as `issue305_screen`).
use crate::ext::*;
use crate::shell::scenario::{Scenario, repo_root, with_window_scale};

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![("xlsx::k0179_t13_typing_wraps", t13)]
}

/// Not yet met: the Arial 20 cell of the columns 25.75, 25.875 and 26 wide is 1 line in this window and 2 on Excel's screen at 100 % (as in Excel's PDF, 1; T11 has the other 63
/// cells). T14: the result of the run against E4 is in tasks/doc/handoff-test.md.
pub(super) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("xlsx::k0179_t11_screen_lines", t11), ("xlsx::k0179_t14_screen_zoom", t14)]
}

const EXCEL_ZOOM: f32 = 4.0 / 3.0;
const BOOK: &str = "test/fixtures/office-truth/k0177/k0179-wrap.xlsx";

/// E3(c): (sheet, row, font, size, Excel's screen lines).
fn excel() -> Vec<(String, u32, String, String, usize)> {
    std::fs::read_to_string(repo_root().join("test/fixtures/office-truth/2026-12-09-k0177/e3c-screen.tsv"))
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("sheet"))
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Some((f[0].to_string(), f[1].parse().ok()?, f[2].to_string(), f[3].to_string(), f[4].parse().ok()?))
        })
        .collect()
}

fn open(path: &str) -> Scenario {
    with_window_scale(1.0, || {
        let mut s = Scenario::open(path);
        s.size(1600., 1300.);
        s.settle();
        s
    })
}

fn zoom(s: &mut Scenario, z: f32) {
    s.update(move |e, w, cx| e.set_zoom(Some(z), w, cx));
    s.settle();
}

/// The lines of text in the screenshot between `x0..x1` and `y0..y1`: runs of rows with a dark grey pixel, a run that starts less than `pitch` under the line's first row being
/// part of that line (a glyph of strokes apart, as "う"'s, is one line).
fn bands(shot: &std::path::Path, x0: u32, x1: u32, y0: u32, y1: u32, pitch: u32) -> usize {
    let image = image::open(shot).expect("the screenshot").to_rgba8();
    let (w, h) = image.dimensions();
    let dark = |x: u32, y: u32| {
        let p = image.get_pixel(x, y).0;
        let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
        r.max(g).max(b) < 128 && (r - g).abs() < 24 && (g - b).abs() < 24
    };
    let mut out: Vec<(u32, u32)> = Vec::new();
    for y in y0..y1.min(h) {
        let n = (x0..x1.min(w)).filter(|&x| dark(x, y)).count() as u32;
        // (A line across the cell, a border or the selection's frame, is not text.)
        if n > 0 && n < (x1 - x0) * 8 / 10 {
            match out.last_mut() {
                Some(b) if y <= b.1 + 3 || y < b.0 + pitch => b.1 = y,
                _ => out.push((y, y)),
            }
        }
    }
    out.len()
}

/// The lines the text of `sheet`!A`row` takes in the window at zoom `z` (the sheet gone to and zoomed, the cell scrolled into view, its inside less 3 pixels a side, the
/// selection moved off it).
/// `size`: the cell's font size in points (a line's glyphs are at most 0.7 of it apart, in the line).
fn lines(s: &mut Scenario, sheet: &str, row: u32, z: f32, size: f32) -> usize {
    let reference = format!("'{sheet}'!A{row}");
    let first = reference.clone();
    let away = format!("'{sheet}'!C{row}");
    s.update(move |e, w, cx| {
        e.go_to_reference(&first, w, cx);
    });
    s.settle();
    // (The zoom is each sheet's own: set again on the sheet gone to, and the cell gone to again, into view at that zoom.)
    zoom(s, z);
    let again = reference.clone();
    s.update(move |e, w, cx| {
        e.go_to_reference(&again, w, cx);
    });
    s.settle();
    s.update(move |e, w, cx| {
        e.go_to_reference(&away, w, cx);
    });
    s.settle();
    let k = s.update(|_, w, _| w.scale_factor());
    let (x0, x1, y0, y1) = s.with(move |e, _| {
        let c = e.cell_center(0, row - 1).expect("the cell's centre");
        let (_, sheet) = e.current_sheet().expect("a sheet");
        let pt = |v: i64| v as f32 / ibis_doc_model::EMU_PER_POINT as f32 * z;
        let (w, h) = (pt(sheet.columns.first().copied().unwrap_or(sheet.default_column)), pt(sheet.rows.get(row as usize - 1).copied().unwrap_or(sheet.default_row)));
        let (cx, cy) = (f32::from(c.x), f32::from(c.y));
        let (left, top) = (cx - w / 2.0, cy - h / 2.0);
        (((left + 3.0) * k) as u32, ((left + w - 3.0) * k) as u32, ((top + 3.0) * k) as u32, ((top + h - 3.0) * k) as u32)
    });
    let shot = s.screenshot(&format!("k0179-{sheet}-A{row}-{}", (z * 100.0).round()));
    bands(&shot, x0, x1, y0, y1, (size * 0.7 * z * k) as u32)
}

/// T11: the 66 cells of "915-01 あいう" in Arial 20 (row 4) and Calibri 11 (row 8) over the 33 widths, at Excel's 100 %: as many lines as Excel's screen.
fn t11() {
    let mut s = open(BOOK);
    zoom(&mut s, EXCEL_ZOOM);
    let (mut off, mut checked) = (Vec::new(), 0);
    for (sheet, row, font, size, want) in excel().into_iter().filter(|c| c.1 == 4 || c.1 == 8) {
        let got = lines(&mut s, &sheet, row, EXCEL_ZOOM, size.parse().unwrap());
        checked += 1;
        if got != want {
            off.push(format!("{sheet} A{row} {font} {size}: {got} lines, Excel's screen {want}"));
        }
    }
    eprintln!("T11: {checked} cells, {} off", off.len());
    assert_eq!(checked, 66);
    assert!(off.is_empty(), "{}", off.join("\n"));
}

/// E4: (sheet, cell's row, size, Excel's zoom in percent, lines in Excel's window) of k0179-wrap.xlsx' A4 cells.
fn window() -> Vec<(String, u32, f32, f32, usize)> {
    std::fs::read_to_string(repo_root().join("test/fixtures/office-truth/2026-12-09-k0177/e4-window.tsv"))
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("sheet"))
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f[1] == "A4").then_some(())?;
            Some((f[0].to_string(), 4, f[3].parse().ok()?, f[4].parse().ok()?, f[5].parse().ok()?))
        })
        .collect()
}

/// T14: the Arial 20 cell (A4) of every width at Excel's 75, 100 and 200 %: as many lines as Excel's window at that zoom (E4).
fn t14() {
    let mut s = open(BOOK);
    let mut off = Vec::new();
    let cells = window();
    assert_eq!(cells.len(), 99, "E4: 33 sheets at 3 zooms");
    for percent in [75.0f32, 100.0, 200.0] {
        let z = percent / 100.0 * EXCEL_ZOOM;
        zoom(&mut s, z);
        for (sheet, row, size, _, want) in cells.iter().filter(|c| c.3 == percent) {
            let got = lines(&mut s, sheet, *row, z, *size);
            if got != *want {
                off.push(format!("{sheet} A{row} at {percent} %: {got} lines, Excel's window {want}"));
            }
        }
    }
    assert!(off.is_empty(), "{} of 99 off:\n{}", off.len(), off.join("\n"));
}

/// T13: typed into an empty Arial 20 cell of a column 24 wide, wrapped (w24's A4, its text deleted first): "915-01 あいう", Enter. As many lines as Excel's screen; undone, empty
/// (no line); done again, the same lines.
fn t13() {
    let (_, _, _, size, want) = excel().into_iter().find(|c| c.0 == "w24" && c.1 == 4).expect("w24's A4 in E3(c)");
    let size: f32 = size.parse().unwrap();
    let mut s = open(BOOK);
    zoom(&mut s, EXCEL_ZOOM);
    s.update(|e, w, cx| {
        e.go_to_reference("'w24'!A4", w, cx);
    });
    s.settle();
    s.key("delete");
    s.settle();
    assert_eq!(lines(&mut s, "w24", 4, EXCEL_ZOOM, size), 0, "deleted");
    s.update(|e, w, cx| {
        e.go_to_reference("'w24'!A4", w, cx);
    });
    s.settle();
    s.type_text("915-01 ");
    s.ime("あいう", "あいう");
    s.key("enter");
    s.settle();
    let typed = lines(&mut s, "w24", 4, EXCEL_ZOOM, size);
    s.key("secondary-z");
    s.settle();
    let undone = lines(&mut s, "w24", 4, EXCEL_ZOOM, size);
    s.key("secondary-shift-z");
    s.settle();
    let redone = lines(&mut s, "w24", 4, EXCEL_ZOOM, size);
    assert_eq!((typed, undone, redone), (want, 0, want), "typed, undone, done again (Excel's screen: {want})");
}
