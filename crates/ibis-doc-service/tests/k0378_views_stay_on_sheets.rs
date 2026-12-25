// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0378: after a sheet is deleted, added, moved or hidden, every window of the saved workbook and every custom view is on a sheet that is there and shows.

use std::path::Path;

use ibis_doc_service::{Limits, Service};
use ibis_ooxml::Package;
use serde_json::{Value, json};

/// A workbook of sheets A, B, ..., whose two windows are on the last one, with a custom view of it.
fn workbook(sheets: usize) -> Vec<u8> {
    let mut package = Package::open(ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap()).unwrap();
    let part = package.names().find(|n| n.starts_with("xl/worksheets/")).unwrap().to_string();
    let xml = package.read(&part).unwrap();
    for r in package.relationships("xl/workbook.xml").unwrap().into_iter().filter(|r| r.kind.ends_with("/worksheet")) {
        package.remove_relationship("xl/workbook.xml", &r.id).unwrap();
    }
    package.remove(&part);
    package.remove_override(&part).unwrap();
    let mut list = String::new();
    for i in 0..sheets {
        let name = format!("worksheets/k{i}.xml");
        package.set_bytes(&format!("xl/{name}"), xml.clone());
        package.set_override(&format!("xl/{name}"), "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml").unwrap();
        let rid = package.add_relationship("xl/workbook.xml", "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet", &name, false).unwrap();
        list += &format!("<sheet name=\"{}\" sheetId=\"{}\" r:id=\"{rid}\"/>", (b'A' + i as u8) as char, 11 + i);
    }
    let last = sheets - 1;
    let view = format!("<workbookView xWindow=\"0\" yWindow=\"0\" windowWidth=\"9000\" windowHeight=\"6000\" firstSheet=\"{last}\" activeTab=\"{last}\"/>");
    package.set_bytes(
        "xl/workbook.xml",
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><bookViews>{view}{view}</bookViews><sheets>{list}</sheets><customWorkbookViews><customWorkbookView name=\"v\" guid=\"{{11111111-2222-3333-4444-555555555555}}\" windowWidth=\"600\" windowHeight=\"400\" activeSheetId=\"{}\"/></customWorkbookViews></workbook>",
            11 + last
        )
        .into_bytes(),
    );
    package.save(Default::default()).unwrap()
}

/// The values of the attribute `attr` (a name after a space, so `localSheetId` is not `sheetId`).
fn numbers(xml: &str, attr: &str) -> Vec<usize> {
    xml.split(&format!(" {attr}=\"")).skip(1).map(|t| t.split('"').next().unwrap().parse().unwrap()).collect()
}

#[test]
fn k0378_no_window_and_no_view_on_a_sheet_that_is_not_there() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests/k0378");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = dir.canonicalize().unwrap();
    let delete = |s: &str| ("xlsx_delete_sheet", json!({ "sheet": s }));
    let hide = |s: &str| ("xlsx_hide_sheet", json!({ "sheet": s }));
    let cases: Vec<(&str, usize, Vec<(&str, Value)>)> = vec![
        ("last-of-2", 2, vec![delete("B")]),
        ("last-of-3", 3, vec![delete("C")]),
        ("both-of-3", 3, vec![delete("C"), delete("B")]),
        ("first-of-2", 2, vec![delete("A")]),
        ("last-after-a-hidden", 3, vec![hide("B"), delete("C")]),
        ("last-hidden", 3, vec![hide("C")]),
        ("added-then-last-deleted", 2, vec![("xlsx_add_sheet", json!({ "name": "N" })), delete("N"), delete("B")]),
        ("moved-then-deleted", 3, vec![("xlsx_move_sheet", json!({ "sheet": "C", "index": 0 })), delete("C")]),
    ];
    for (name, sheets, commands) in cases {
        let path = |n: &str| dir.join(format!("{name}{n}.xlsx")).to_string_lossy().to_string();
        std::fs::write(path(""), workbook(sheets)).unwrap();
        let mut s = Service::new(&[dir.clone()], false, Limits::default());
        let id = s.call("app_open_document", &json!({ "path": path("") })).unwrap()["document_id"].clone();
        for (tool, mut args) in commands {
            args["document_id"] = id.clone();
            s.call(tool, &args).unwrap_or_else(|e| panic!("{name}: {tool} {args}: {e}"));
        }
        s.call("app_save_document", &json!({ "document_id": id, "path": path("-saved") })).unwrap();
        let xml = String::from_utf8(Package::open(std::fs::read(path("-saved")).unwrap()).unwrap().read("xl/workbook.xml").unwrap()).unwrap();
        let shows: Vec<bool> = xml.split("<sheet ").skip(1).map(|s| !s.split('>').next().unwrap().contains("hidden")).collect();
        for attr in ["activeTab", "firstSheet"] {
            for at in numbers(&xml, attr) {
                assert!(shows.get(at) == Some(&true), "{name}: {attr} {at} of {shows:?}: {xml}");
            }
        }
        assert!(numbers(&xml, "sheetId").contains(&numbers(&xml, "activeSheetId")[0]), "{name}: {xml}");
    }
}
