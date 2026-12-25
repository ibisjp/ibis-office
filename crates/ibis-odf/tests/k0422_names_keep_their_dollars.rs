// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0422: a defined name saved in an .ods keeps which parts of its reference are fixed (`$`), for a cell and a range, of the workbook and of a sheet. What is not fixed is written as seen from A1, as in a workbook of Excel.
use ibis_doc_model::{DefinedName, Presentation};
use ibis_ooxml::zip::Archive;
use std::sync::Arc;

fn names(p: &Presentation) -> Vec<(String, Option<usize>, String)> {
    let mut names: Vec<_> = p.workbook.iter().flat_map(|w| &w.names).filter(|n| n.name.starts_with("K0422")).map(|n| (n.name.clone(), n.sheet, n.formula.clone())).collect();
    names.sort();
    names
}

fn zip_part(bytes: &[u8], name: &str) -> String {
    let archive = Archive::new(bytes.to_vec().into()).unwrap();
    let entry = archive.entries().iter().find(|e| e.name == name).unwrap_or_else(|| panic!("missing zip entry {name}"));
    String::from_utf8(archive.read(entry).unwrap()).unwrap()
}

/// A workbook with each way of fixing a cell and a range, as a name of the workbook and as one of its first sheet.
fn book_with_names() -> Presentation {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/k0129-rtl-order.xlsx");
    let mut book = ibis_formats::open(std::fs::read(path).expect("the sample")).expect("opens").presentation;
    let workbook = Arc::make_mut(book.workbook.as_mut().expect("a workbook"));
    let sheet = ibis_calc::formula::quote_sheet(&workbook.sheets[0].name.clone());
    for (i, range) in RANGES.iter().enumerate() {
        for scope in [None, Some(0)] {
            workbook.names.push(DefinedName { name: format!("K0422_{}{i}", if scope.is_some() { "sheet" } else { "book" }), sheet: scope, formula: format!("{sheet}!{range}"), hidden: false });
        }
    }
    book
}

const RANGES: [&str; 8] = ["$B$3", "B3", "$B3", "B$3", "$B$3:$D$9", "B3:D9", "$B3:D$9", "B$3:$D9"];

#[test]
fn k0422_the_dollars_of_a_name() {
    let book = book_with_names();
    let wanted = names(&book);
    assert_eq!(wanted.len(), RANGES.len() * 2);
    let ods = ibis_odf::write_ods(&book).expect("an .ods");
    assert_eq!(names(&ibis_odf::open(ods.clone()).expect("opens").presentation), wanted);
    let xml = zip_part(&ods, "content.xml");
    let written: Vec<&str> = xml.split("<table:named-range ").skip(1).filter(|n| n.starts_with("table:name=\"K0422")).collect();
    assert_eq!(written.len(), wanted.len(), "each is a range, not an expression");
    for n in written {
        let base = n.split("table:base-cell-address=\"").nth(1).and_then(|b| b.split('"').next()).expect("a base");
        assert!(base.ends_with(".$A$1"), "seen from A1: {base}");
    }
}
