// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #404 (`tasks/doc/test-design/issue-404-marp.md`): a Marp deck exported by the command line (E4) and the pptx it writes the same as the
//! MCP server's, saved or exported (E7: the program's `--export pptx` makes all of them, its boxes fitted as the window fits them).

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::json;

fn dir(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/issue404-export")
        .join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(deck(), dir.join("basic.md")).unwrap();
    dir.canonicalize().unwrap()
}

fn deck() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/issue404/basic.md")
}

fn export(format: &str, file: &Path, out: &Path) {
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .args(["--export", format, "--out-dir"])
        .arg(out)
        .arg(file)
        .output()
        .expect("the app runs");
    assert!(
        done.status.success(),
        "--export {format}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
}

/// The parts of a pptx that say what the slides are (the slides, their notes, the theme), by name.
fn slide_parts(pptx: &[u8]) -> Vec<(String, Vec<u8>)> {
    let package = ibis_ooxml::Package::open(pptx.to_vec()).unwrap();
    let mut names: Vec<String> = package
        .names()
        .filter(|n| {
            n.starts_with("ppt/slides/slide")
                || n.starts_with("ppt/notesSlides/")
                || *n == "ppt/theme/theme1.xml"
        })
        .map(str::to_string)
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|n| {
            let data = package.read(&n).unwrap();
            (n, data)
        })
        .collect()
}

#[test]
fn issue404_e4_cli_export_of_a_deck() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    let dir = dir("e4");
    let file = dir.join("basic.md");
    // PDF: 5 pages.
    export("pdf", &file, &dir);
    let pdf = ibis_office_pdf::PdfViewerState::open(std::fs::read(dir.join("basic.pdf")).unwrap())
        .unwrap();
    assert_eq!(pdf.page_count(), 5, "the PDF's pages");
    // PNG: one picture for each slide.
    let png = dir.join("png");
    std::fs::create_dir_all(&png).unwrap();
    export("png", &file, &png);
    let pictures = std::fs::read_dir(&png)
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "png"))
        .count();
    assert_eq!(pictures, 5, "the PNGs");
    // pptx: 5 slides, read back.
    export("pptx", &file, &dir);
    let back = ibis_odf::read(&std::fs::read(dir.join("basic.pptx")).unwrap()).unwrap();
    assert_eq!(back.slides.len(), 5);
}

#[test]
fn issue404_e7_the_cli_and_the_mcp_server_write_one_pptx() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    let dir = dir("e7");
    let file = dir.join("basic.md");
    let cli = dir.join("cli");
    std::fs::create_dir_all(&cli).unwrap();
    export("pptx", &file, &cli);
    let mut s =
        ibis_doc_service::Service::new(&[dir.clone()], false, ibis_doc_service::Limits::default());
    // The server as `ibisOffice --mcp` makes it: the program itself exports.
    s.set_exporter(Some(PathBuf::from(env!("CARGO_BIN_EXE_ibisOffice"))));
    let id = s
        .call(
            "app_open_document",
            &json!({ "path": file.to_string_lossy() }),
        )
        .unwrap()["document_id"]
        .as_str()
        .unwrap()
        .to_string();
    s.call(
        "app_save_document",
        &json!({ "document_id": id, "path": dir.join("mcp.pptx").to_string_lossy() }),
    )
    .unwrap();
    s.call("app_export_document", &json!({ "document_id": id, "format": "pptx", "path": dir.join("export.pptx").to_string_lossy() })).unwrap();
    assert!(
        slide_parts(&std::fs::read(dir.join("export.pptx")).unwrap())
            == slide_parts(&std::fs::read(cli.join("basic.pptx")).unwrap()),
        "app_export_document's pptx is the command line's"
    );
    let (a, b) = (
        slide_parts(&std::fs::read(cli.join("basic.pptx")).unwrap()),
        slide_parts(&std::fs::read(dir.join("mcp.pptx")).unwrap()),
    );
    assert_eq!(
        a.iter().map(|p| &p.0).collect::<Vec<_>>(),
        b.iter().map(|p| &p.0).collect::<Vec<_>>(),
        "the same parts"
    );
    assert!(
        a.iter().any(|p| p.0.starts_with("ppt/notesSlides/")),
        "the notes are written"
    );
    for ((name, x), (_, y)) in a.iter().zip(&b) {
        assert!(
            x == y,
            "{name} differs between the command line and the MCP server"
        );
    }
}

#[test]
fn issue404_t8_a_theme_chosen_is_the_pptx_colour_scheme() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    let dir = dir("t8");
    let file = dir.join("basic.md");
    let mut s =
        ibis_doc_service::Service::new(&[dir.clone()], false, ibis_doc_service::Limits::default());
    let id = s
        .call(
            "app_open_document",
            &json!({ "path": file.to_string_lossy() }),
        )
        .unwrap()["document_id"]
        .as_str()
        .unwrap()
        .to_string();
    for theme in ibis_formats::marp::themes::themes() {
        let colors: serde_json::Map<String, serde_json::Value> = theme
            .colors
            .iter()
            .map(|(slot, rgb)| (slot.clone(), json!(format!("#{:06X}", rgb.0))))
            .collect();
        s.call(
            "pptx_set_theme",
            &json!({ "document_id": id, "colors": colors }),
        )
        .unwrap();
        let out = dir.join(format!("{}.pptx", theme.name));
        s.call(
            "app_save_document",
            &json!({ "document_id": id, "path": out.to_string_lossy() }),
        )
        .unwrap();
        let package = ibis_ooxml::Package::open(std::fs::read(&out).unwrap()).unwrap();
        let xml = String::from_utf8(package.read("ppt/theme/theme1.xml").unwrap()).unwrap();
        let scheme = &xml[xml.find("<a:clrScheme").expect("a colour scheme")
            ..xml.find("</a:clrScheme>").unwrap()];
        assert_eq!(theme.colors.len(), 12, "{}", theme.name);
        for (slot, rgb) in &theme.colors {
            let at = scheme
                .find(&format!("<a:{slot}>"))
                .unwrap_or_else(|| panic!("{}: no {slot}", theme.name));
            let entry = &scheme[at..at + scheme[at..].find(&format!("</a:{slot}>")).unwrap()];
            assert!(
                entry.to_uppercase().contains(&format!("{:06X}", rgb.0)),
                "{} {slot}: {entry}",
                theme.name
            );
        }
    }
}
