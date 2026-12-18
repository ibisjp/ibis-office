// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0155 structural rules (K55-U1, K55-U3, K55-13):
//! - K55-U1: Web PDF font resolution and glyph embedding route through a single shared pipeline
//!   (`web_pdf.rs` -> `web_pdf_fonts.rs` -> `font_setup.rs::pdf_fallback_chain_for` -> `pdf_vector.rs`)
//!   with no format-specific PDF font fallback fork.
//! - K55-U3: `fontDownload: false` performs zero network fetches in `web.rs::pdf_font_by_id` and
//!   never silently drops unresolved glyphs (`missing_glyphs` increments whenever neither a font file
//!   nor a non-empty Canvas raster XObject is produced).
//! - K55-13: Every CJK / BIZ UD fallback constant referenced by `font_setup.rs` is published in
//!   `publish/docs/font-list.txt` with `SIL OFL 1.1` license and a `license_url`.

use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

/// K55-U1: Web PDF font resolution has a single definition (`web_pdf_fonts::give_fonts`) and
/// format crates (`docx`/`xlsx`/`pptx`/`pdf`/`vsdx`) never implement separate Web PDF font fallbacks.
#[test]
fn k0155_u1_single_web_pdf_font_pipeline() {
    let root = repo_root();
    let web_pdf = std::fs::read_to_string(root.join("crates/ibis-office-app/src/web_pdf.rs")).expect("read web_pdf.rs");
    let web_pdf_fonts = std::fs::read_to_string(root.join("crates/ibis-office-app/src/web_pdf_fonts.rs")).expect("read web_pdf_fonts.rs");
    let pdf_vector = std::fs::read_to_string(root.join("crates/ibis-office-app/src/pdf_vector.rs")).expect("read pdf_vector.rs");

    assert!(web_pdf.contains("crate::web_pdf_fonts::give_fonts(&mut writer).await"), "web_pdf.rs must call shared give_fonts");
    assert!(web_pdf_fonts.contains("pdf_fallback_chain_for("), "web_pdf_fonts.rs must delegate fallback selection to font_setup::pdf_fallback_chain_for");
    assert!(web_pdf_fonts.contains("writer.mark_raster_glyph("), "web_pdf_fonts.rs must route color emoji / online Dingbats via PdfWriter::mark_raster_glyph");
    assert!(pdf_vector.contains("fn draw_raster_glyph("), "pdf_vector.rs must host the single raster glyph XObject painter");

    for format_crate in ["ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx", "ibis-office-pdf", "ibis-office-vsdx"] {
        let src_dir = root.join("crates").join(format_crate).join("src");
        if let Ok(entries) = std::fs::read_dir(&src_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("rs")
                    && let Ok(text) = std::fs::read_to_string(&p)
                {
                    assert!(
                        !text.contains("pdf_fallback_chain_for") && !text.contains("pdf_font_by_id"),
                        "K55-U1: format crate {} must not fork Web PDF font fallback",
                        p.display()
                    );
                }
            }
        }
    }
}

/// K55-U3: `fontDownload: false` blocks both font-list and font-file fetches in `web.rs`,
/// gates Dingbat rasterization behind `pdf_font_download_enabled()`, and increments `missing_glyphs`
/// whenever a glyph cannot be rendered.
#[test]
fn k0155_u3_offline_no_download_and_missing_glyphs_contract() {
    let root = repo_root();
    let web_rs = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/web.rs")).expect("read web.rs");
    let web_pdf_fonts = std::fs::read_to_string(root.join("crates/ibis-office-app/src/web_pdf_fonts.rs")).expect("read web_pdf_fonts.rs");
    let pdf_vector = std::fs::read_to_string(root.join("crates/ibis-office-app/src/pdf_vector.rs")).expect("read pdf_vector.rs");

    let start = web_rs.find("pub async fn pdf_font_by_id(").expect("pdf_font_by_id in web.rs");
    let body = &web_rs[start..(start + 900).min(web_rs.len())];
    assert!(
        body.matches("!crate::host::options().font_download").count() >= 2,
        "K55-U3: pdf_font_by_id must guard both list fetch and font download when fontDownload is false"
    );
    assert!(
        web_pdf_fonts.contains("if ibis_office_shell::web::pdf_font_download_enabled()"),
        "K55-U3: Dingbat Canvas fallback must be disabled when fontDownload is false"
    );
    assert!(
        pdf_vector.contains("self.missing_glyphs += 1;"),
        "K55-U3: PdfWriter must count glyphs that cannot be embedded or rasterized"
    );
}

/// K55-13: Every CJK / BIZ UD fallback constant referenced by `font_setup.rs` is declared in
/// `publish/docs/font-list.txt` with SIL OFL 1.1 license and `license_url`.
#[test]
fn k0155_13_font_list_contains_all_cjk_fallbacks_with_ofl_license() {
    use ibis_office_shell::font_setup::{
        PDF_FALLBACK_GOTHIC, PDF_FALLBACK_KR_SANS, PDF_FALLBACK_KR_SERIF, PDF_FALLBACK_MINCHO,
        PDF_FALLBACK_SC_SANS, PDF_FALLBACK_SC_SERIF, PDF_FALLBACK_TC_SANS, PDF_FALLBACK_TC_SERIF,
        parse_list,
    };

    let list_text = std::fs::read_to_string(repo_root().join("publish/docs/font-list.txt"))
        .expect("read publish/docs/font-list.txt");
    let entries = parse_list(&list_text);

    for (id, file) in [
        PDF_FALLBACK_GOTHIC,
        PDF_FALLBACK_MINCHO,
        PDF_FALLBACK_SC_SANS,
        PDF_FALLBACK_SC_SERIF,
        PDF_FALLBACK_KR_SANS,
        PDF_FALLBACK_KR_SERIF,
        PDF_FALLBACK_TC_SANS,
        PDF_FALLBACK_TC_SERIF,
    ] {
        let entry = entries
            .iter()
            .find(|e| e.id == id && e.file == file)
            .unwrap_or_else(|| panic!("K55-13: missing ({id}, {file}) in publish/docs/font-list.txt"));
        assert!(
            entry.license.contains("OFL"),
            "K55-13: {id} must carry an OFL license, got {:?}",
            entry.license
        );
        assert!(
            !entry.license_url.is_empty(),
            "K55-13: {id} must specify license_url"
        );
        assert!(
            entry.size > 0 && entry.sha256.is_some(),
            "K55-13: {id} must specify size and sha256"
        );
    }
}
