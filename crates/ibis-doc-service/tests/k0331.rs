// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0331: a sheet hidden in the file (hidden and very hidden) is read with all it has, so that saving keeps it: as it is when it stays hidden
//! (every part of it byte for byte), and with what is read when it is shown, changed and saved (a link added keeps the one there).
//! The book: test/fixtures/k0331-hidden-parts (make.py).

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use ibis_ooxml::package::Package;
use serde_json::{Value, json};

const SHEETS: [(&str, &str); 2] = [("Hid", "xl/worksheets/sheet2.xml"), ("Very", "xl/worksheets/sheet3.xml")];

/// What a hidden sheet has, by the marks of its XML (and the print area, a name of the workbook).
const MARKS: [(&str, &str); 10] = [
    ("validation", "<dataValidation "),
    ("conditional format", "<conditionalFormatting"),
    ("link", "<hyperlink "),
    ("table", "<tablePart "),
    ("picture and chart", "<drawing "),
    ("comment", "<legacyDrawing "),
    ("tab colour", "<tabColor "),
    ("filter (the table's)", "<tableParts"),
    ("sparkline", "sparkline>"),
    ("protection", "<sheetProtection "),
];

struct T {
    s: Service,
    dir: PathBuf,
}

impl T {
    fn new(test: &str) -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0331-hidden-parts/hidden-parts.xlsx"), dir.join("book.xlsx")).unwrap();
        let dir = dir.canonicalize().unwrap();
        Self { s: Service::new(&[dir.clone()], false, Limits::default()), dir }
    }

    fn call(&mut self, tool: &str, args: Value) -> Result<Value, String> {
        self.s.call(tool, &args).map_err(|e| format!("{tool}: {} {}", e.code, e.message))
    }

    fn open(&mut self, name: &str) -> String {
        self.call("app_open_document", json!({ "path": self.dir.join(name).to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string()
    }

    fn save(&mut self, x: &str, name: &str) -> Result<(), String> {
        self.call("app_save_document", json!({ "document_id": x, "path": self.dir.join(name).to_string_lossy(), "overwrite": true })).map(|_| ())
    }

    fn package(&self, name: &str) -> Package {
        Package::open(std::fs::read(self.dir.join(name)).unwrap()).unwrap()
    }
}

/// The parts of the sheet `part` and every part it reaches (drawings, charts, pictures, comments, tables), with their bytes.
fn reached(p: &Package, part: &str) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut todo = vec![part.to_string()];
    while let Some(name) = todo.pop() {
        if out.iter().any(|(n, _)| *n == name) {
            continue;
        }
        let Ok(bytes) = p.read(&name) else { continue };
        out.push((ibis_ooxml::package::relationships_part(&name), p.read(&ibis_ooxml::package::relationships_part(&name)).unwrap_or_default()));
        if let Ok(rels) = p.relationships(&name) {
            todo.extend(rels.iter().filter_map(|r| r.target_part(&name)));
        }
        out.push((name, bytes));
    }
    out.sort();
    out
}

fn marks(p: &Package, part: &str) -> Vec<&'static str> {
    let xml = String::from_utf8(p.read(part).unwrap()).unwrap();
    MARKS.iter().filter(|(_, m)| xml.contains(m)).map(|(k, _)| *k).collect()
}

fn print_area(p: &Package, sheet: &str) -> bool {
    let wb = String::from_utf8(p.read("xl/workbook.xml").unwrap()).unwrap();
    wb.contains("_xlnm.Print_Area") && (wb.contains(&format!("{sheet}!$A$1:$D$6")) || wb.contains(&format!("'{sheet}'!$A$1:$D$6")))
}

#[test]
fn k0331_a_hidden_sheet_saved_as_it_is_keeps_every_part() {
    let mut t = T::new("k0331_as_it_is");
    let x = t.open("book.xlsx");
    t.save(&x, "out.xlsx").unwrap();
    let (old, new) = (t.package("book.xlsx"), t.package("out.xlsx"));
    for (sheet, part) in SHEETS {
        assert_eq!(marks(&old, part).len(), MARKS.len(), "{sheet}: the book has every kind");
        let (a, b) = (reached(&old, part), reached(&new, part));
        assert_eq!(a.iter().map(|p| &p.0).collect::<Vec<_>>(), b.iter().map(|p| &p.0).collect::<Vec<_>>(), "{sheet}: the parts");
        for ((name, was), (_, now)) in a.iter().zip(&b) {
            assert!(was == now, "{sheet}: {name} changed");
        }
        assert!(print_area(&new, sheet), "{sheet}: the print area");
    }
}

/// The call on the book's sheet, which is protected: the protection is taken off for it and put back (K0402: a protected sheet refuses).
fn call_unprotected(t: &mut T, tool: &str, args: Value) -> Result<Value, String> {
    let protect = |on: bool| json!({ "document_id": args["document_id"], "sheet": args["sheet"], "value": on });
    t.call("xlsx_set_protection", protect(false))?;
    let done = t.call(tool, args.clone())?;
    t.call("xlsx_set_protection", protect(true))?;
    Ok(done)
}

/// Shown, `change`d (none, or a tool and its arguments), saved: every kind is still in the sheet's XML, and read again.
fn shown_and_saved(sheet: &str, part: &str, change: Option<(&str, Value)>, links: usize) -> Result<(), String> {
    let mut t = T::new(&format!("k0331_{sheet}_{}", change.as_ref().map_or("none", |c| c.0)));
    let x = t.open("book.xlsx");
    t.call("xlsx_show_sheet", json!({ "document_id": x, "sheet": sheet }))?;
    if let Some((tool, mut args)) = change.clone() {
        args["document_id"] = json!(x);
        args["sheet"] = json!(sheet);
        call_unprotected(&mut t, tool, args)?;
    }
    t.save(&x, "out.xlsx")?;
    let new = t.package("out.xlsx");
    let mut want: Vec<&str> = MARKS.iter().map(|m| m.0).collect();
    if let Some(("xlsx_set_protection", _)) = change.as_ref().map(|c| (c.0, ())) {
        want.retain(|k| *k != "protection");
    }
    let has = marks(&new, part);
    let lost: Vec<_> = want.iter().filter(|k| !has.contains(k)).collect();
    if !lost.is_empty() {
        return Err(format!("lost from the XML: {lost:?}"));
    }
    if !print_area(&new, sheet) {
        return Err("the print area is lost".into());
    }
    let y = t.open("out.xlsx");
    let got = t.call("xlsx_list_hyperlinks", json!({ "document_id": y, "sheet": sheet }))?["hyperlinks"].as_array().map_or(0, Vec::len);
    if got != links {
        return Err(format!("{got} links read again, not {links}"));
    }
    let comments = t.call("xlsx_list_comments", json!({ "document_id": y, "sheet": sheet }))?.to_string();
    if !comments.contains("\"Ann\"") {
        return Err(format!("the comment's author: {comments}"));
    }
    Ok(())
}

#[test]
fn k0331_a_hidden_sheet_shown_changed_and_saved_keeps_what_it_has() {
    let changes: Vec<Option<(&str, Value)>> = vec![
        None,
        Some(("xlsx_set_cells", json!({ "range": "B2", "values": 7 }))),
        Some(("xlsx_set_hyperlink", json!({ "range": "J10", "url": "https://example.com/" }))),
        Some(("xlsx_insert_shape", json!({ "kind": "rect", "frame": { "x": 10, "y": 200, "width": 60, "height": 30 } }))),
        Some(("xlsx_clear_cells", json!({ "range": "A5:B5", "what": "contents" }))),
    ];
    let mut failed = Vec::new();
    // A very hidden sheet is shown only by a macro (K0318): the hidden one.
    for (sheet, part) in &SHEETS[..1] {
        let (sheet, part) = (*sheet, *part);
        for change in &changes {
            let links = if matches!(change, Some(("xlsx_set_hyperlink", _))) { 2 } else { 1 };
            if let Err(e) = shown_and_saved(sheet, part, change.clone(), links) {
                failed.push(format!("{sheet} {:?}: {e}", change.as_ref().map(|c| c.0)));
            }
        }
    }
    assert!(failed.is_empty(), "{} failed:\n{}", failed.len(), failed.join("\n"));
}

/// Shown, the sheet's link is in the list at once; one link deleted is the only one gone (saved, the file has none of it).
#[test]
fn k0331_a_link_of_a_hidden_sheet_is_listed_when_shown_and_deleted_alone() {
    for (sheet, part) in &SHEETS[..1] {
        let (sheet, part) = (*sheet, *part);
        let mut t = T::new(&format!("k0331_link_{sheet}"));
        let x = t.open("book.xlsx");
        t.call("xlsx_show_sheet", json!({ "document_id": x, "sheet": sheet })).unwrap();
        let listed = t.call("xlsx_list_hyperlinks", json!({ "document_id": x, "sheet": sheet })).unwrap().to_string();
        assert!(listed.contains("D4") && listed.contains("example.org"), "{sheet}: listed when shown: {listed}");
        call_unprotected(&mut t, "xlsx_set_hyperlink", json!({ "document_id": x, "sheet": sheet, "range": "J10", "url": "https://example.com/" })).unwrap();
        call_unprotected(&mut t, "xlsx_set_hyperlink", json!({ "document_id": x, "sheet": sheet, "range": "D4" })).unwrap();
        t.save(&x, "out.xlsx").unwrap();
        let xml = String::from_utf8(t.package("out.xlsx").read(part).unwrap()).unwrap();
        assert!(xml.contains("ref=\"J10\"") && !xml.contains("ref=\"D4\""), "{sheet}: only the deleted link is gone");
        let others = marks(&t.package("out.xlsx"), part);
        assert_eq!(others.len(), MARKS.len(), "{sheet}: the other kinds stay: {others:?}");
    }
}

/// K0328: rows taken out of what a name sees (part of it, or all of it) are taken out of the formulas that use the name at once, and
/// back with undo.
#[test]
fn k0328_rows_deleted_from_a_name_reach_the_formulas_through_it() {
    let mut t = T::new("k0328_rows");
    let bytes = ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap();
    std::fs::write(t.dir.join("c.xlsx"), bytes).unwrap();
    let x = t.open("c.xlsx");
    let sheet = t.call("xlsx_list_sheets", json!({ "document_id": x })).unwrap()["sheets"][0]["name"].as_str().unwrap().to_string();
    let values: Vec<Vec<Value>> = (1..=13).map(|v| vec![json!(v)]).collect();
    t.call("xlsx_set_cells", json!({ "document_id": x, "sheet": sheet, "range": "B1:B13", "values": values })).unwrap();
    t.call("xlsx_add_name", json!({ "document_id": x, "name": "Counts", "refers_to": format!("{sheet}!$B$2:$B$13") })).unwrap();
    t.call("xlsx_set_cells", json!({ "document_id": x, "sheet": sheet, "range": "D1", "values": "=SUM(Counts)" })).unwrap();
    let d1 = |t: &mut T| t.call("xlsx_get_cells", json!({ "document_id": x, "sheet": sheet, "range": "D1" })).unwrap()["rows"][0][0].clone();
    assert_eq!(d1(&mut t), json!(90.0));
    t.call("xlsx_delete_rows", json!({ "document_id": x, "sheet": sheet, "at": 5 })).unwrap();
    assert_eq!(d1(&mut t), json!(85.0), "a row of the name taken out");
    t.call("app_undo_document", json!({ "document_id": x })).unwrap();
    assert_eq!(d1(&mut t), json!(90.0), "undone");
    t.call("app_redo_document", json!({ "document_id": x })).unwrap();
    assert_eq!(d1(&mut t), json!(85.0), "done again");
    t.call("xlsx_delete_rows", json!({ "document_id": x, "sheet": sheet, "at": 2, "count": 11 })).unwrap();
    assert!(d1(&mut t).to_string().to_lowercase().contains("ref"), "all of the name taken out: {}", d1(&mut t));
}
