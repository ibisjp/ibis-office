// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #372 (`tasks/doc/test-design/issue-372.md`): the ways in to the PNG export of a workbook, with the ibisOffice program the app finds
//! (`file_actions::export_program`, built next to this binary).
//! T11 (R4): the command line's `--export png`, MCP's `app_export_document` and the menu's ファイル > 書き出し > PNG give the same pixels for F1, F3 and F5, pixel for pixel.
//! T13: an edit made through MCP and not saved is in what MCP exports (B1 made red: red where the black B1 was), and the file is not changed.
//! T14: MCP's `range` of a book of two sheets: page 2 is the second sheet (F5) with the same pixels as F5's own export, and all the pages are two pictures.
use std::path::{Path, PathBuf};

use super::issue372_pixels::*;
use crate::shell::scenario::Scenario;
use ibis_doc_service::{Limits, Service};
use serde_json::json;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue372_t11_the_command_line_mcp_and_the_menu_export_the_same_pixels", same_pixels),
        ("xlsx::issue372_t13_an_unsaved_mcp_edit_is_exported", unsaved_edit),
        ("xlsx::issue372_t14_mcp_range_of_two_sheets", two_sheets),
    ]
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A folder of the test with the book copied in.
fn sandbox(test: &str, book: &str) -> PathBuf {
    let dir = repo().join("target/scenario/issue372").join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(repo().join("test/editing/issue372").join(book), dir.join(book)).unwrap();
    dir.canonicalize().unwrap()
}

fn program() -> PathBuf {
    ibis_office_shell::file_actions::export_program().expect("the ibisOffice program next to the scenarios (cargo build --release -p ibis-office-app)")
}

fn picture(path: &Path) -> image::RgbImage {
    image::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).to_rgb8()
}

fn cli_into(dir: &Path, book: &str, folder: &str) -> Vec<image::RgbImage> {
    let out = dir.join(folder);
    std::fs::create_dir_all(&out).unwrap();
    let status = std::process::Command::new(program()).args(["--export", "png", "--out-dir"]).arg(&out).arg(dir.join(book)).status().unwrap();
    assert!(status.success(), "--export png {book}");
    let mut files: Vec<_> = std::fs::read_dir(&out).unwrap().filter_map(|e| e.ok().map(|e| e.path())).collect();
    files.sort();
    files.iter().map(|f| picture(f)).collect()
}

fn service(dir: &Path) -> Service {
    let mut s = Service::new(&[dir.to_path_buf()], false, Limits::default());
    s.set_exporter(Some(program()));
    s
}

fn open(s: &mut Service, dir: &Path, book: &str) -> String {
    s.call("app_open_document", &json!({ "path": dir.join(book).to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string()
}

/// MCP's export of the document to `<name>.png`: the pictures it wrote, in order.
fn mcp(s: &mut Service, dir: &Path, id: &str, name: &str, extra: serde_json::Value) -> Vec<image::RgbImage> {
    let mut args = json!({ "document_id": id, "format": "png", "path": dir.join(format!("{name}.png")).to_string_lossy(), "overwrite": true });
    for (k, v) in extra.as_object().unwrap() {
        args[k] = v.clone();
    }
    let result = s.call("app_export_document", &args).unwrap_or_else(|e| panic!("app_export_document: {} {}", e.code, e.message));
    let paths: Vec<PathBuf> = result["files"].as_array().map(|a| a.iter().map(|p| PathBuf::from(p.as_str().unwrap())).collect()).unwrap_or_else(|| {
        let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|e| e == "png") && p.file_name().unwrap().to_string_lossy().starts_with(&format!("{name}-"))).collect();
        files.sort();
        files
    });
    paths.iter().map(|p| picture(p)).collect()
}

/// The menu's PNG of `book` (ファイル > 書き出し > PNG, the save dialog answered with `dir/<name>.png`), read back when it is written whole.
fn menu_png(s: &mut Scenario, dir: &Path, book: &str, name: &str) -> image::RgbImage {
    let target = dir.join(format!("{name}.png"));
    let _ = std::fs::remove_file(&target);
    ibis_office_shell::scenario::button_probe::answer_paths_with(Some(target.clone()));
    s.menu("file.export.png");
    let started = std::time::Instant::now();
    let mut out = None;
    while out.is_none() && started.elapsed() < std::time::Duration::from_secs(200) {
        s.settle();
        out = target.is_file().then(|| image::open(&target).ok().map(|i| i.to_rgb8())).flatten();
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    ibis_office_shell::scenario::button_probe::answer_paths_with(None);
    out.unwrap_or_else(|| panic!("{book}: the menu's PNG was not written"))
}

fn same_pixels() {
    for book in ["f1-red.xlsx", "f3-typefaces.xlsx", "f5-shapes.xlsx"] {
        let dir = sandbox(&format!("t11-{}", book.trim_end_matches(".xlsx")), book);
        // The same file exported again is the same pixels (the glyphs' texture tiles have a gutter: a tile next to another, made in another order, is not read).
        // Each run is its own process, so each meets DirectWrite's rare other edges of the first glyphs (#401, below: the same 16 pixels of F3, also seen
        // here between two command line runs under load): one run of the five may be the odd one, the other four are the same pixels and are the command line's.
        let runs: Vec<Vec<image::RgbImage>> = (1..=5).map(|run| cli_into(&dir, book, &format!("cli{run}"))).collect();
        let by_cli = runs.iter().find(|r| runs.iter().filter(|o| o == r).count() >= 4).cloned().unwrap_or_else(|| {
            panic!("{book}: the export run five times gives the same pixels at least four times ({:?} the same as the first)", runs.iter().map(|o| *o == runs[0]).collect::<Vec<_>>())
        });
        let mut service = service(&dir);
        let id = open(&mut service, &dir, book);
        let by_mcp = mcp(&mut service, &dir, &id, "mcp", json!({}));
        // The menu: the window's ファイル > 書き出し > PNG, the save dialog answered with a path. Exported once first, and that one not compared (#401): DirectWrite
        // now and then gives the first glyphs a process draws other edges (F3: 16 pixels of メイリオ's ア and Meiryo UI's A, about 15 of 255, 1 run in 4 to 10, on main too)
        // from what ibisOffice hands it the same every time (the glyphs, sizes, positions, rendering and grid-fit modes and bounds); the exports after it are the same pixels.
        // `tasks/doc/reports/2026-12-08-401-directwrite-first-glyphs.md`.
        let mut s = Scenario::open(&format!("test/editing/issue372/{book}"));
        s.settle();
        let _first = menu_png(&mut s, &dir, book, "menu-first");
        let by_menu = menu_png(&mut s, &dir, book, "menu");
        assert_eq!(by_cli.len(), 1, "{book}: one page");
        assert_eq!(by_mcp.len(), 1, "{book}: one picture by MCP");
        assert!(by_cli[0] == by_mcp[0], "{book}: MCP's pixels are the command line's");
        assert!(by_cli[0] == by_menu, "{book}: the menu's pixels are the command line's");
    }
}

fn unsaved_edit() {
    let book = "f1-red.xlsx";
    let dir = sandbox("t13", book);
    let before_file = std::fs::read(dir.join(book)).unwrap();
    let mut service = service(&dir);
    let id = open(&mut service, &dir, book);
    let plain = mcp(&mut service, &dir, &id, "plain", json!({})).remove(0);
    let sheet = service.call("xlsx_list_sheets", &json!({ "document_id": id })).unwrap()["sheets"][0]["name"].as_str().unwrap().to_string();
    service.call("xlsx_set_format", &json!({ "document_id": id, "sheet": sheet, "range": "B1", "color": "#FF0000" })).unwrap();
    let edited = mcp(&mut service, &dir, &id, "edited", json!({})).remove(0);
    // The first red line: red only in A1 before, in A1 and B1 after.
    let right = |img: &image::RgbImage| {
        let (top, bottom) = band_rows(img, reddish)[0];
        ink(img, (0, top, img.width(), bottom + 1), |p| reddish(p)).unwrap().2
    };
    let (a, b) = (right(&plain), right(&edited));
    let (columns, _) = (grid(&plain, true), ());
    assert!(b > a + 20, "T13: B1's text is red in the export of the unsaved edit (the red of the first line ends at {b}, at {a} before; columns {columns:?})");
    assert_eq!(std::fs::read(dir.join(book)).unwrap(), before_file, "T13: the file itself is not changed by the export");
}

fn two_sheets() {
    let dir = sandbox("t14", "f8-two-sheets.xlsx");
    std::fs::copy(repo().join("test/editing/issue372/f5-shapes.xlsx"), dir.join("f5-shapes.xlsx")).unwrap();
    let mut service = service(&dir);
    let two = open(&mut service, &dir, "f8-two-sheets.xlsx");
    let alone = open(&mut service, &dir, "f5-shapes.xlsx");
    let all = mcp(&mut service, &dir, &two, "all", json!({}));
    assert_eq!(all.len(), 2, "T14: two sheets of a page each: two pictures");
    let second = mcp(&mut service, &dir, &two, "second", json!({ "range": "2" }));
    assert_eq!(second.len(), 1, "T14: range 2 is one picture");
    let f5 = mcp(&mut service, &dir, &alone, "f5", json!({}));
    assert!(second[0] == f5[0], "T14: page 2 is F5, the same pixels as F5's own export");
    assert!(all[1] == f5[0], "T14: and the second of all the pages");
    assert!(all[0] != f5[0], "the first page is the first sheet");
}
