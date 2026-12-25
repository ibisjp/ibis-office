// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0422: the names of a workbook through an .ods. The design is `tasks/doc/test-design/K0422.md` (T01... are its numbers); the files are made by `scripts/gen_k0422_fixtures.py`, excel-names.ods by Excel
//! from names.xlsx, and what Excel says of them is in the design.

use std::path::PathBuf;
use std::sync::Arc;

use ibis_doc_model::Presentation;
use ibis_formats::SaveOptions;
use ibis_ooxml::zip::Archive;

type Name = (String, Option<usize>, String);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(root().join("test/fixtures/k0422").join(name)).expect("the fixture")
}

fn names(p: &Presentation) -> Vec<Name> {
    let mut names: Vec<Name> = p.workbook.iter().flat_map(|w| &w.names).map(|n| (n.name.clone(), n.sheet, n.formula.clone())).collect();
    names.sort();
    names
}

fn content(ods: &[u8]) -> String {
    let archive = Archive::new(ods.to_vec().into()).unwrap();
    let entry = archive.entries().iter().find(|e| e.name == "content.xml").expect("content.xml");
    String::from_utf8(archive.read(entry).unwrap()).unwrap()
}

/// What differs, one line each.
fn differences(wanted: &[Name], got: &[Name]) -> Vec<String> {
    let mut out: Vec<String> = wanted.iter().filter(|w| !got.contains(w)).map(|w| format!("{w:?}, read as {:?}", got.iter().find(|g| (&g.0, g.1) == (&w.0, w.1)).map(|g| &g.2))).collect();
    out.extend(got.iter().filter(|g| !wanted.iter().any(|w| (&w.0, w.1) == (&g.0, g.1))).map(|g| format!("not in the workbook: {g:?}")));
    out
}

/// T00: the names of the workbook are those written in it.
#[test]
fn t00_the_names_of_the_workbook() {
    let names = names(&ibis_formats::read(&fixture("names.xlsx")).unwrap());
    assert_eq!(names.len(), 36);
    assert!(names.contains(&("Own_range2".into(), Some(0), "Sheet1!$B3:D$9".into())) && names.contains(&("Quote_cell".into(), None, "'It''s'!$C4".into())));
}

/// T01: the 36 names through an .ods: the eight ways of `$` of the workbook and of a sheet, whole columns and rows, several ranges, formulas, constants, names of one name, names to another sheet and to
/// one whose name is quoted.
#[test]
fn t01_through_an_ods() {
    let book = ibis_formats::read(&fixture("names.xlsx")).unwrap();
    let ods = ibis_odf::write_ods(&book).unwrap();
    let wrong = differences(&names(&book), &names(&ibis_odf::read(&ods).unwrap()));
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T02: a second time through, and back into an .xlsx.
#[test]
fn t02_twice_and_back_to_a_workbook() {
    let book = ibis_formats::read(&fixture("names.xlsx")).unwrap();
    let once = ibis_odf::read(&ibis_odf::write_ods(&book).unwrap()).unwrap();
    let twice = ibis_odf::read(&ibis_odf::write_ods(&once).unwrap()).unwrap();
    assert_eq!(differences(&names(&book), &names(&twice)), Vec::<String>::new(), "twice");
    let opened = ibis_odf::open(ibis_odf::write_ods(&book).unwrap()).unwrap();
    let xlsx = opened.source.save(&opened.presentation, SaveOptions::default()).unwrap();
    assert_eq!(differences(&names(&book), &names(&ibis_formats::read(&xlsx).unwrap())), Vec::<String>::new(), "back to a workbook");
}

/// T03: the .ods Excel makes of the workbook is read as the same names. Excel writes a sheet's name without its space (`Two_words`) and a whole column or row
/// as all its cells (`$B$1:$C$1048576`), and reads them as `$B:$C` again (D1).
#[test]
fn t03_the_ods_of_excel() {
    let as_excel = |f: &str| f.replace("'Two words'", "Two_words");
    let wanted: Vec<Name> = names(&ibis_formats::read(&fixture("names.xlsx")).unwrap()).into_iter().map(|(n, s, f)| (n, s, as_excel(&f))).collect();
    let got = names(&ibis_odf::read(&fixture("excel-names.ods")).unwrap());
    let wrong = differences(&wanted, &got);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T04: a name is seen from A1 whatever `table:base-cell-address` says, as Excel reads it (D1: with a base of C5, `B3` is `Sheet1!B3` from A1 and `Sheet1!D7` from C5), and a file read that way is written
/// with the base Excel writes, `$A$1`.
#[test]
fn t04_the_base_cell() {
    let book = ibis_odf::read(&fixture("other-base.ods")).unwrap();
    let wanted: Vec<Name> = [("Fixed", "Sheet1!$B$3"), ("FromA1", "Sheet1!B3"), ("Mixed", "Sheet1!$B3:D$9"), ("Relative", "Sheet1!B3"), ("SameCell", "Sheet1!B3")].map(|(n, f)| (n.to_string(), None, f.to_string())).to_vec();
    assert_eq!(names(&book), wanted);
    let ods = ibis_odf::write_ods(&book).unwrap();
    assert_eq!(names(&ibis_odf::read(&ods).unwrap()), wanted);
    for tag in content(&ods).split("<table:named-range ").skip(1) {
        let base = tag.split("table:base-cell-address=\"").nth(1).and_then(|t| t.split('"').next()).unwrap();
        assert!(base.trim_start_matches('$').ends_with(".$A$1") || base.ends_with(".A1"), "{base}");
    }
}

/// T05: what is written for each of the eight ways of `$` is what Excel writes: a `table:named-range` with the address as it is.
#[test]
fn t05_the_address_is_written_as_excel_does() {
    fn addresses(ods: &[u8]) -> Vec<(String, String)> {
        let xml = content(ods);
        let attribute = |tag: &str, name: &str| tag.split(&format!("{name}=\"")).nth(1).and_then(|t| t.split('"').next()).unwrap_or_default().to_string();
        let mut out: Vec<(String, String)> = xml.split("<table:named-range ").skip(1).map(|t| t.split('>').next().unwrap()).map(|t| (attribute(t, "table:name"), attribute(t, "table:cell-range-address"))).filter(|(n, _)| n.contains("_cell") || n.contains("_range")).collect();
        out.sort();
        out
    }
    // (Excel does not quote a name of letters, and `Two words` has no space there: T03.)
    let plain = |v: Vec<(String, String)>| v.into_iter().filter(|(n, _)| n.starts_with("Book_") || n.starts_with("Own_")).map(|(n, a)| (n, a.replace("'Sheet1'", "Sheet1").replace("$Sheet1", "Sheet1"))).collect::<Vec<_>>();
    let ours = plain(addresses(&ibis_odf::write_ods(&ibis_formats::read(&fixture("names.xlsx")).unwrap()).unwrap()));
    let excels = plain(addresses(&fixture("excel-names.ods")));
    assert_eq!(excels.len(), 16, "setup");
    assert_eq!(ours, excels);
}

/// T06: a workbook without names, one with a single name, and what is not a name's (the print area and titles, the cells and formulas) are as they were.
#[test]
fn t06_nothing_else_is_changed() {
    let book = ibis_formats::read(&fixture("names.xlsx")).unwrap();
    let mut empty = book.clone();
    Arc::make_mut(empty.workbook.as_mut().unwrap()).names.clear();
    let ods = ibis_odf::write_ods(&empty).unwrap();
    assert!(!content(&ods).contains("table:named-") && names(&ibis_odf::read(&ods).unwrap()).is_empty());
    let mut one = book.clone();
    Arc::make_mut(one.workbook.as_mut().unwrap()).names.retain(|n| n.name == "Book_cell0");
    let one = ibis_odf::read(&ibis_odf::write_ods(&one).unwrap()).unwrap();
    assert_eq!(names(&one).len(), 1);
    // The cells of a workbook written with and without its names.
    let table = |ods: &[u8]| {
        let xml = content(ods);
        xml.split("<table:table-row").skip(1).map(|r| r.split("</table:table-row>").next().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(table(&ibis_odf::write_ods(&book).unwrap()), table(&ods));
}

/// T07 (for D2, run by hand): `target/k0422/put/names.ods`, for `scripts/corpus/k0422_excel_names_win.ps1`.
#[test]
#[ignore = "K0422: writes the file for Excel"]
fn t07_writes_the_file_for_excel() {
    let dir = root().join("target/k0422/put");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("names.ods"), ibis_odf::write_ods(&ibis_formats::read(&fixture("names.xlsx")).unwrap()).unwrap()).unwrap();
}
