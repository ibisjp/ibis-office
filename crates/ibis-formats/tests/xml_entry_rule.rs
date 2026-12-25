// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issues #350, #351: the XML parts of an OOXML package (document, styles, theme, chart, drawing, relationships, ...) are read by `Package::read` / `read_xml` / `relationships`, which refuse a part
//! whose elements nest past `MAX_ELEMENT_NESTING` (`package.rs`). A reader that takes the bytes of a part from the archive by itself goes round that check, so the files that do are listed here, each with
//! its reason; a new one fails until it goes through the package (or is listed with a reason).

use std::path::Path;

/// The files outside `package.rs` that read an archive entry directly, and why that is safe.
const LISTED: &[(&str, &str)] = &[
    ("art_borders.rs", "the PNG of an art border, not XML"),
    ("blank.rs", "tests (the blank file made by this program)"),
    ("chart_template.rs", "the chart XML of a template this program wrote (checked below where it is read)"),
    ("hwpx.rs", "the HWPX reader checks the nesting of each XML part itself (`MAX_ELEMENT_NESTING`, hwpx.rs)"),
    ("lib.rs", "the mimetype entry, not XML"),
    ("markdown.rs", "tests"),
    ("ppt.rs", "reads only through `xml_bytes`, which checks the nesting (the one `archive.read(` in it)"),
    ("repair.rs", "the parts are put back into a package that `Package` checks when it is read"),
    ("xls.rs", "a theme part that is copied into the xlsx it makes (`Package` checks it when that is read)"),
    ("xlsb.rs", "the XML parts are copied into the xlsx it makes (`Package` checks them when it is read); the relationships and the content types it parses itself are only listed by their top-level children"),
    ("zip.rs", "the archive itself and its tests"),
];

#[test]
fn xml_parts_come_through_the_package() {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("src")).unwrap().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.extension().is_none_or(|e| e != "rs") || name == "package.rs" {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        if text.contains("archive.read(") || text.contains("archive.read_bounded(") {
            found.push(name);
        }
    }
    let unlisted: Vec<&String> = found.iter().filter(|n| !LISTED.iter().any(|(l, _)| l == n)).collect();
    assert!(unlisted.is_empty(), "these read an archive entry by themselves, round the nesting check of `Package::read`: {unlisted:?}");
    let package = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/package.rs")).unwrap();
    // In package.rs the entries are read in `read` alone, which checks the nesting (`relationships` goes through it since GitHub issue #499).
    let ppt = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ppt.rs")).unwrap();
    assert_eq!(ppt.matches("archive.read(").count(), 1, "ppt.rs reads an archive entry outside `xml_bytes`");
    assert_eq!(package.matches("archive.read(").count(), 1, "package.rs reads an entry in a second place: check its nesting too");
    // The other is `read_xml_stepped` (GitHub issue #418, D2): it unpacks a big part a slice at a time through `archive.open(` (so it is not the `archive.read(` above) and checks the nesting
    // of the whole part before it gives it back. `read_head` also opens an entry, for the first bytes only (what stands at the start of a part); it hands no part to a parser, so it needs no check.
    assert_eq!(package.matches("archive.open(").count(), 2, "package.rs opens an entry in a third place (`read_xml_stepped`, `read_head`): say what it does and check its nesting");
    assert_eq!(package.matches("nesting::check_bytes(").count(), 2, "each of them (`read`, `read_xml_stepped`) checks XML limits");
}
