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

#[test]
fn issue404_s1_mcp_edited_deck_refits_shrinking_boxes() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    let dir = dir("mcp_edited_fit");
    let file = dir.join("basic.md");
    let mut s =
        ibis_doc_service::Service::new(&[dir.clone()], false, ibis_doc_service::Limits::default());
    s.set_exporter(Some(PathBuf::from(env!("CARGO_BIN_EXE_ibisOffice"))));
    let id = s
        .call("app_open_document", &json!({ "path": file.to_string_lossy() }))
        .unwrap()["document_id"]
        .as_str()
        .unwrap()
        .to_string();
    // Replace slide 2 via MCP with overflowing content so the document becomes dirty and requires post-edit refit.
    let long_items: String = (1..=28)
        .map(|i| format!("- 編集後の長文箇条書き項目 {i}：MCP 経由の差し替え後に自動縮小が再適用されることを確認するための文章です。"))
        .collect::<Vec<_>>()
        .join("\n");
    let md = format!("## MCP 編集後テスト\n\n{long_items}");
    s.call(
        "pptx_replace_slide_markdown",
        &json!({ "document_id": id, "slide": 2, "markdown": md }),
    )
    .unwrap();
    let out = dir.join("edited.pptx");
    s.call(
        "app_save_document",
        &json!({ "document_id": id, "path": out.to_string_lossy(), "overwrite": true }),
    )
    .unwrap();
    let back = ibis_odf::read(&std::fs::read(&out).unwrap()).unwrap();
    assert_eq!(back.slides.len(), 5);
    let slide2 = &back.slides[1];
    let body_shape = slide2
        .shapes
        .iter()
        .find(|sh| sh.text_body().is_some_and(|tb| tb.paragraphs.iter().any(|p| p.runs.iter().any(|r| r.text.contains("編集後の長文箇条書き項目")))))
        .expect("edited body shape preserved in saved pptx");
    let scale = body_shape.text_body().unwrap().font_scale;
    assert!(scale < 100_000, "edited Marp deck saved via MCP must refit shrinking boxes, got font_scale={scale}");
}

/// `#404` stage 3b T18: Vault-generated Marp `.md` exports cleanly via `--export pptx` and `--export pdf`.
#[test]
fn issue404_vault_t18_cli_export_pptx_and_pdf() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/issue404-export/vault_t18");
    let _ = std::fs::remove_dir_all(&base);
    let vault = base.join("vault");
    let out = base.join("out");
    std::fs::create_dir_all(vault.join("concepts")).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(
        vault.join("index.md"),
        "---\ntitle: Vault Export Check\nsubtitle: Stage 3b T18\n---\n",
    )
    .unwrap();
    std::fs::write(
        vault.join("concepts/alpha.md"),
        "---\ntype: concept\ntitle: Alpha Service\n---\n# Alpha Service\n- Fast pure-Rust pipeline\n- Connects to [[concepts/beta]]\n",
    )
    .unwrap();
    std::fs::write(
        vault.join("concepts/beta.md"),
        "---\ntype: concept\ntitle: Beta Worker\n---\n# Beta Worker\n- Deterministic rendering\n",
    )
    .unwrap();
    let deck_md = base.join("vault-deck.md");

    let mut s = ibis_doc_service::Service::new(
        &[base.canonicalize().unwrap()],
        false,
        ibis_doc_service::Limits::default(),
    );
    let res = s
        .call(
            "pptx_add_slides_from_folder",
            &json!({
                "folder": vault.to_string_lossy(),
                "output_path": deck_md.to_string_lossy(),
            }),
        )
        .expect("pptx_add_slides_from_folder");
    let slide_count = res["slide_count"].as_u64().unwrap() as usize;
    assert_eq!(slide_count, 4);

    export("pptx", &deck_md, &out);
    export("pdf", &deck_md, &out);

    let pptx_bytes = std::fs::read(out.join("vault-deck.pptx")).expect("exported pptx");
    let back = ibis_odf::read(&pptx_bytes).expect("open exported pptx");
    assert_eq!(back.slides.len(), slide_count);

    let pdf_bytes = std::fs::read(out.join("vault-deck.pdf")).expect("exported pdf");
    assert!(pdf_bytes.starts_with(b"%PDF-"), "valid PDF header");
    assert!(pdf_bytes.len() > 2000, "non-empty PDF ({} bytes)", pdf_bytes.len());
    let pdf_latin = String::from_utf8_lossy(&pdf_bytes);
    let page_objs = pdf_latin.matches("/Type /Page\n").count()
        + pdf_latin.matches("/Type /Page ").count()
        + pdf_latin.matches("/Type /Page/").count()
        + pdf_latin.matches("/Type/Page\n").count()
        + pdf_latin.matches("/Type/Page ").count()
        + pdf_latin.matches("/Type/Page/").count();
    assert_eq!(page_objs, slide_count, "PDF page objects match slide count");
}


