// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #429 (`tasks/doc/test-design/issue-429.md`): the ways to hidden rows other than a file's, and the screen.
//! The books are `scripts/issue429/make_fixtures.py`'s (`test/editing/issue429/`); Excel prints none of their red but `v00-shown`'s
//! (`xlsx_issue429_hidden_borders::issue429_excel_prints_no_hidden_cell_and_the_shown_red`), and `h00-hidden` is `v00-shown` with rows 6-8 hidden in the file.
//! T10: rows hidden through MCP (`xlsx_hide_rows`) print as the same rows hidden in the file do, with no red.
//! T11: undone (`app_undo_document`), the rows print again, red as `v00-shown`.
//! T12: saved after hiding and opened again, the rows are still hidden and print with no red.
//! T13-T15: on the screen (標準, 改ページ プレビュー, ページ レイアウト), the hidden rows' red borders, fill and text are not drawn (they pass before the fix: they
//! keep it from moving to the screen).
use std::path::{Path, PathBuf};

use crate::shell::scenario::Scenario;
use ibis_doc_service::{Limits, Service};
use serde_json::json;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue429_t13_the_normal_view_draws_no_hidden_border", || screen("normal")),
        ("xlsx::issue429_t14_the_page_break_preview_draws_no_hidden_border", || screen("pageBreakPreview")),
        ("xlsx::issue429_t10_rows_hidden_through_mcp_print_no_line", hidden_through_mcp),
        ("xlsx::issue429_t11_hidden_rows_undone_print_again", undone),
        ("xlsx::issue429_t12_hidden_rows_saved_and_opened_again_print_no_line", saved_and_opened),
        ("xlsx::issue429_t15_the_page_layout_view_draws_no_hidden_border", || screen("pageLayout")),
    ]
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn reddish(p: &image::Rgb<u8>) -> bool {
    let [r, g, b] = p.0;
    i16::from(r) - i16::from(g) > 60 && i16::from(r) - i16::from(b) > 60
}

fn reds(img: &image::RgbImage) -> usize {
    img.pixels().filter(|p| reddish(p)).count()
}

/// A folder of the test with the books copied in.
fn sandbox(test: &str, books: &[&str]) -> Option<PathBuf> {
    ibis_doc_model::test_fixture::folder("editing")?;
    let dir = repo().join("target/scenario/issue429").join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for book in books {
        std::fs::copy(repo().join("test/editing/issue429").join(book), dir.join(book)).unwrap();
    }
    Some(dir.canonicalize().unwrap())
}

fn service(dir: &Path) -> Service {
    let mut s = Service::new(&[dir.to_path_buf()], false, Limits::default());
    s.set_exporter(Some(ibis_office_shell::file_actions::export_program().expect("the ibisOffice program next to the scenarios (cargo build --release -p ibis-office-app)")));
    s
}

fn open(s: &mut Service, path: &Path) -> String {
    s.call("app_open_document", &json!({ "path": path.to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string()
}

/// MCP's PNG of the document (its first page) at 288 dpi.
fn png(s: &mut Service, dir: &Path, id: &str, name: &str) -> image::RgbImage {
    let path = dir.join(format!("{name}.png"));
    let result = s.call("app_export_document", &json!({ "document_id": id, "format": "png", "path": path.to_string_lossy(), "overwrite": true, "dpi": 288 }))
        .unwrap_or_else(|e| panic!("app_export_document: {} {}", e.code, e.message));
    let first = result["files"].as_array().and_then(|a| a.first()).and_then(|p| p.as_str()).map(PathBuf::from).unwrap_or(path);
    image::open(&first).unwrap_or_else(|e| panic!("{}: {e}", first.display())).to_rgb8()
}

fn sheet(s: &mut Service, id: &str) -> String {
    s.call("xlsx_list_sheets", &json!({ "document_id": id })).unwrap()["sheets"][0]["name"].as_str().unwrap().to_string()
}

fn hide(s: &mut Service, id: &str) {
    let name = sheet(s, id);
    s.call("xlsx_hide_rows", &json!({ "document_id": id, "sheet": name, "at": 6, "count": 3 })).unwrap_or_else(|e| panic!("xlsx_hide_rows: {} {}", e.code, e.message));
}

fn hidden_through_mcp() {
    let Some(dir) = sandbox("t10", &["v00-shown.xlsx", "h00-hidden.xlsx"]) else { return };
    let mut s = service(&dir);
    let shown = open(&mut s, &dir.join("v00-shown.xlsx"));
    let in_file = open(&mut s, &dir.join("h00-hidden.xlsx"));
    let before = png(&mut s, &dir, &shown, "before");
    assert!(reds(&before) > 0, "v00's shown rows print their red (the measure sees it)");
    hide(&mut s, &shown);
    let hidden = png(&mut s, &dir, &shown, "hidden");
    let file = png(&mut s, &dir, &in_file, "file");
    assert_eq!(reds(&hidden), 0, "rows 6-8 hidden through MCP print no red (Excel prints none)");
    assert!(hidden == file, "rows hidden through MCP print as the same rows hidden in the file");
}

fn undone() {
    let Some(dir) = sandbox("t11", &["v00-shown.xlsx"]) else { return };
    let mut s = service(&dir);
    let id = open(&mut s, &dir.join("v00-shown.xlsx"));
    let before = png(&mut s, &dir, &id, "before");
    hide(&mut s, &id);
    let hidden = png(&mut s, &dir, &id, "hidden");
    s.call("app_undo_document", &json!({ "document_id": id })).unwrap();
    let after = png(&mut s, &dir, &id, "after");
    assert_eq!(reds(&hidden), 0, "hidden: no red");
    assert!(after == before, "undone, the page is the one before the rows were hidden (the red borders back)");
}

fn saved_and_opened() {
    let Some(dir) = sandbox("t12", &["v00-shown.xlsx", "h00-hidden.xlsx"]) else { return };
    let mut s = service(&dir);
    let id = open(&mut s, &dir.join("v00-shown.xlsx"));
    hide(&mut s, &id);
    let saved = dir.join("saved.xlsx");
    s.call("app_save_document", &json!({ "document_id": id, "path": saved.to_string_lossy(), "overwrite": true })).unwrap();
    let mut again = service(&dir);
    let reopened = open(&mut again, &saved);
    let in_file = open(&mut again, &dir.join("h00-hidden.xlsx"));
    let name = sheet(&mut again, &reopened);
    let used = again.call("xlsx_get_used_range", &json!({ "document_id": reopened, "sheet": name })).unwrap();
    let text = used.to_string();
    assert!(text.contains("hidden"), "the rows are still hidden after saving and opening again: {text}");
    let page = png(&mut again, &dir, &reopened, "reopened");
    let file = png(&mut again, &dir, &in_file, "file");
    assert_eq!(reds(&page), 0, "saved and opened again: no red");
    assert!(page == file, "saved and opened again, the page is the one of the rows hidden in the file");
}

/// The window with `s-<view>.xlsx` (rows 6-8 hidden, red borders, fill and text) and with `s-<view>-plain.xlsx` (the same rows hidden, no format):
/// the same red in both (none from the hidden cells).
fn screen(view: &str) {
    if ibis_doc_model::test_fixture::folder("editing").is_none() { return }
    let picture = |book: String| {
        let mut s = Scenario::open(&format!("test/editing/issue429/{book}"));
        s.settle();
        let (width, rgba) = s.picture();
        let height = rgba.len() as u32 / 4 / width;
        let img = image::RgbaImage::from_raw(width, height, rgba).expect("the picture");
        image::DynamicImage::ImageRgba8(img).to_rgb8()
    };
    let red = reds(&picture(format!("s-{view}.xlsx")));
    let plain = reds(&picture(format!("s-{view}-plain.xlsx")));
    if view == "normal" {
        let shown = reds(&picture("v00-shown.xlsx".into()));
        assert!(shown > plain, "the measure sees red cells on the screen: v00's shown red rows give {shown} red pixels, {plain} without them");
    }
    assert_eq!(red, plain, "{view}: the hidden rows' red is drawn ({red} red pixels, {plain} without the format)");
}
