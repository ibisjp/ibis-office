// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0372, K0374: what was deleted or replaced is not to be found in the saved file, by its text (every text to delete begins with 秘) or by its parts. The files are of Word, Excel and
//! PowerPoint (`scripts/corpus/k0372_left_behind_win.ps1 -Make`), and so is what is left (`-Delete` of the same script, 2026-12-24).

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use ibis_ooxml::{Package, package::relationships_part};
use serde_json::{Value, json};

struct File {
    s: Service,
    id: Value,
    dir: PathBuf,
    kind: &'static str,
}

impl File {
    fn open(test: &str, kind: &'static str) -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = root.join("target/doc-service-tests").join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        std::fs::copy(root.join("test/editing/k0372").join(format!("left.{kind}")), dir.join(format!("a.{kind}"))).unwrap();
        let mut s = Service::new(&[dir.clone()], false, Limits::default());
        let id = s.call("app_open_document", &json!({ "path": dir.join(format!("a.{kind}")).to_string_lossy() })).unwrap()["document_id"].clone();
        Self { s, id, dir, kind }
    }

    fn call(&mut self, tool: &str, mut args: Value) -> Value {
        args["document_id"] = self.id.clone();
        self.s.call(tool, &args).unwrap_or_else(|e| panic!("{tool} {args}: {e}"))
    }

    fn save(&mut self, name: &str) -> Package {
        let path = self.dir.join(format!("{name}.{}", self.kind));
        self.call("app_save_document", json!({ "path": path.to_string_lossy() }));
        let bytes = std::fs::read(&path).unwrap();
        ibis_formats::read(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        let package = Package::open(bytes).unwrap();
        // Every relationship leads to a part, and no content type is of a part that is not there.
        for part in std::iter::once(String::new()).chain(package.names().map(str::to_string)) {
            for r in package.relationships(&part).unwrap_or_default() {
                if let Some(target) = r.target_part(&part).filter(|t| !t.is_empty()) {
                    assert!(package.contains(&target), "{name}: {part} -> {target}");
                }
            }
        }
        let types = String::from_utf8(package.read("[Content_Types].xml").unwrap()).unwrap();
        for of in types.split("PartName=\"/").skip(1) {
            let of = of.split('"').next().unwrap();
            assert!(package.contains(of), "{name}: the content type of {of}");
        }
        package
    }
}

/// The parts with a text that begins with 秘, and the parts whose name has one of `kinds`.
fn left(package: &Package, kinds: &[&str]) -> Vec<String> {
    let mut found: Vec<String> = package.names().filter(|n| kinds.iter().any(|k| n.contains(k)) || String::from_utf8_lossy(&package.read(n).unwrap()).contains('秘')).map(str::to_string).collect();
    found.sort();
    found
}

fn picture(package: &Package, rgb: [u8; 3]) -> bool {
    package.names().filter(|n| n.contains("/media/")).any(|n| rgb_of(&package.read(n).unwrap()) == rgb)
}

/// The colour of a picture of the files (16 × 16 of one colour, told by its size: 79 bytes red, 81 blue).
fn rgb_of(bytes: &[u8]) -> [u8; 3] {
    if bytes.len() == 79 { [200, 0, 0] } else { [0, 0, 200] }
}
const RED: [u8; 3] = [200, 0, 0];
const BLUE: [u8; 3] = [0, 0, 200];

#[test]
fn k0372_a_text_of_a_cell_replaced_cleared_or_of_a_deleted_row() {
    for (name, tool, args) in [
        ("replaced", "xlsx_replace_text", json!({ "find": "秘", "replace": "公" })),
        ("cleared", "xlsx_clear_cells", json!({ "sheet": "残シート", "range": "A2:A3", "what": "all" })),
        ("rows", "xlsx_delete_rows", json!({ "sheet": "残シート", "at": 2, "count": 2 })),
    ] {
        let mut f = File::open(&format!("k0372-{name}"), "xlsx");
        let sheet = |p: &Package| p.read("xl/worksheets/sheet3.xml").unwrap();
        let before = sheet(&Package::open(std::fs::read(f.dir.join("a.xlsx")).unwrap()).unwrap());
        f.call(tool, args);
        let saved = f.save("saved");
        let strings = String::from_utf8(saved.read("xl/sharedStrings.xml").unwrap()).unwrap();
        assert!(!strings.contains("秘A") && !strings.contains("秘B") && strings.contains("残A"), "{name}: {strings}");
        assert_eq!(strings.contains("秘店一"), name != "replaced", "{name}: a text still shown stays: {strings}");
        // A sheet that did not change is written as it was.
        assert_eq!(sheet(&saved) == before, name != "replaced", "{name}");
        // Undone: the texts are back.
        f.call("app_undo_document", json!({}));
        let strings = String::from_utf8(f.save("undone").read("xl/sharedStrings.xml").unwrap()).unwrap();
        assert!(strings.contains("秘A") && strings.contains("書式"), "{name}: {strings}");
        f.call("app_redo_document", json!({}));
        let strings = String::from_utf8(f.save("redone").read("xl/sharedStrings.xml").unwrap()).unwrap();
        assert!(!strings.contains("秘A"), "{name}: {strings}");
    }
}

#[test]
fn k0374_a_deleted_sheet_leaves_no_part() {
    let mut f = File::open("k0374-sheet", "xlsx");
    f.call("xlsx_clear_cells", json!({ "sheet": "残シート", "range": "A2:A5", "what": "all" }));
    f.call("xlsx_delete_comment", json!({ "sheet": "残シート", "cell": "A1" }));
    f.call("xlsx_replace_text", json!({ "find": "秘店", "replace": "公店" }));
    f.call("xlsx_delete_sheet", json!({ "sheet": "秘シート" }));
    let saved = f.save("saved");
    // The pivot's copy of its source stays until it is refreshed, in Excel too; the copy of the other workbook's values stays here and not in Excel (its own item).
    let rest: Vec<String> = left(&saved, &["chart", "comments", "vmlDrawing"]).into_iter().filter(|n| !n.contains("externalLink")).collect();
    assert_eq!(rest, ["xl/pivotCache/pivotCacheDefinition1.xml"]);
    assert!(picture(&saved, RED) && !picture(&saved, BLUE) || picture(&saved, BLUE) && !picture(&saved, RED), "the picture of the sheet that stays");
    for _ in 0..4 {
        f.call("app_undo_document", json!({}));
    }
    let undone = f.save("undone");
    assert!(picture(&undone, RED) && picture(&undone, BLUE));
    assert!(left(&undone, &["charts/chart"]).iter().any(|n| n.contains("charts/chart")));
}

#[test]
fn k0374_a_deleted_slide_or_picture_leaves_no_part() {
    let mut f = File::open("k0374-slide", "pptx");
    f.call("pptx_delete_slide", json!({ "slide": 2 }));
    let saved = f.save("saved");
    assert_eq!(left(&saved, &["comments", "notesSlide", "thumbnail"]), Vec::<String>::new());
    assert!(picture(&saved, BLUE) != picture(&saved, RED));
    f.call("app_undo_document", json!({}));
    let undone = f.save("undone");
    assert!(picture(&undone, RED) && picture(&undone, BLUE));

    let slide = f.call("pptx_get_slide", json!({ "slide": 1 }));
    let shape = slide["shapes"].as_array().unwrap().iter().find(|s| s["kind"] == "picture").unwrap_or_else(|| panic!("{slide}"))["shape_id"].clone();
    f.call("pptx_delete_shape", json!({ "slide": 1, "shapes": [shape] }));
    let saved = f.save("picture");
    assert!(picture(&saved, BLUE) != picture(&saved, RED));
    f.call("app_undo_document", json!({}));
    let undone = f.save("picture-undone");
    assert!(picture(&undone, RED) && picture(&undone, BLUE));
}

#[test]
fn k0374_a_deleted_text_of_a_document_leaves_no_part() {
    let mut f = File::open("k0374-document", "docx");
    f.call("docx_delete_text", json!({ "range": { "from": { "paragraph": 1, "offset": 0 }, "to": { "paragraph": 3, "offset": 0 } } }));
    let saved = f.save("saved");
    assert_eq!(left(&saved, &[]), Vec::<String>::new());
    assert!(picture(&saved, RED) && !picture(&saved, BLUE) || picture(&saved, BLUE) && !picture(&saved, RED));
    f.call("app_undo_document", json!({}));
    let undone = f.save("undone");
    assert!(picture(&undone, RED) && picture(&undone, BLUE));
    assert_eq!(left(&undone, &[]), ["word/comments.xml", "word/document.xml", "word/footnotes.xml"]);
}

#[test]
fn k0374_a_comment_in_a_note_goes_with_the_note() {
    let bytes = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/k0372/left.docx")).unwrap();
    let mut package = Package::open(bytes).unwrap();
    let mut change = |part: &str, from: &str, to: &str| {
        let xml = String::from_utf8(package.read(part).unwrap()).unwrap();
        assert!(xml.contains(from), "{part}");
        package.set_bytes(part, xml.replacen(from, to, 1).into_bytes());
    };
    change("word/footnotes.xml", "<w:t>秘脚注</w:t></w:r>", "<w:t>秘脚注</w:t></w:r><w:r><w:commentReference w:id=\"7\"/></w:r>");
    change("word/comments.xml", "</w:comments>", "<w:comment w:id=\"7\" w:author=\"a\"><w:p><w:r><w:t>秘コメント二</w:t></w:r></w:p></w:comment></w:comments>");
    let mut f = File::open("k0374-comment-in-note", "docx");
    std::fs::write(f.dir.join("b.docx"), package.save(Default::default()).unwrap()).unwrap();
    f.id = f.s.call("app_open_document", &json!({ "path": f.dir.join("b.docx").to_string_lossy() })).unwrap()["document_id"].clone();
    f.call("docx_delete_text", json!({ "range": { "from": { "paragraph": 1, "offset": 0 }, "to": { "paragraph": 3, "offset": 0 } } }));
    assert_eq!(left(&f.save("saved"), &[]), Vec::<String>::new());
}

#[test]
fn k0374_what_no_part_named_before_stays_and_no_edit_changes_nothing() {
    // A file with a part nothing names, and a part of a kind this program does not know, named by its kind only.
    let bytes = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/k0372/left.xlsx")).unwrap();
    let mut package = Package::open(bytes.clone()).unwrap();
    package.set_bytes("xl/media/stray.png", b"stray".to_vec());
    package.set_bytes("xl/custom/known.bin", b"known".to_vec());
    package.set_override("/xl/custom/known.bin".trim_start_matches('/'), "application/octet-stream").unwrap();
    package.set_override("xl/media/stray.png", "image/png").unwrap();
    package.add_relationship("xl/workbook.xml", "http://example.com/unknown", "custom/known.bin", false).unwrap();
    let bytes = package.save(Default::default()).unwrap();
    let mut f = File::open("k0374-strays", "xlsx");
    std::fs::write(f.dir.join("b.xlsx"), &bytes).unwrap();
    f.id = f.s.call("app_open_document", &json!({ "path": f.dir.join("b.xlsx").to_string_lossy() })).unwrap()["document_id"].clone();
    f.save("untouched");
    assert!(std::fs::read(f.dir.join("untouched.xlsx")).unwrap() == bytes, "no edit: byte for byte");
    f.call("xlsx_delete_sheet", json!({ "sheet": "秘シート" }));
    let saved = f.save("saved");
    assert!(saved.contains("xl/media/stray.png") && saved.contains("xl/custom/known.bin"));
    assert!(saved.contains(&relationships_part("xl/workbook.xml")));
}
