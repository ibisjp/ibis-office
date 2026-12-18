// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0230 T12 / T13j structural rules (`tasks/doc/test-design/K0230.md`):
//! - Picture file extensions live in ONE authoritative table (`ibis_doc_model::document_types::PICTURE_EXTENSIONS`).
//! - External desktop drops and browser Web drops enter through ONE unified shell path (`handle_external_drop` / `handle_web_drop` -> path-independent `drop_picture_bytes` -> `Format::drop_pictures`).
//! - All 4 screens (PPTX, DOCX, XLSX, VSDX) route dropped pictures through the SAME insertion function as their file-picker command and the ONE shared sizing/placement math (`fit_within_aspect` / `place_dropped_floating`).

use std::path::Path;

fn source(relative: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(relative)).unwrap_or_else(|e| panic!("{relative}: {e}"))
}

#[test]
fn k0230_t12_picture_extensions_have_one_home() {
    let model = source("ibis-doc-model/src/document_types.rs");
    assert!(model.contains("pub const PICTURE_EXTENSIONS"), "single picture extension list in document_types.rs");
    for required in ["png", "jpg", "jpeg", "gif", "bmp", "svg", "tif", "tiff", "emf", "wmf"] {
        assert!(ibis_formats::document_types::is_picture_extension(required), "missing {required}");
        assert!(ibis_formats::document_types::is_picture_extension(&required.to_ascii_uppercase()), "case-insensitive {required}");
        assert!(ibis_formats::document_types::is_picture_name(&format!("photo.{required}")), "is_picture_name {required}");
        assert!(ibis_formats::document_types::is_picture_name(&format!("dir/photo.{}", required.to_ascii_uppercase())), "is_picture_name upper {required}");
    }
    assert!(!ibis_formats::document_types::is_picture_extension("docx"));
    assert!(!ibis_formats::document_types::is_picture_extension("zip"));
    assert!(!ibis_formats::document_types::is_picture_name("deck.md"));
    assert!(!ibis_formats::document_types::is_picture_name(".png"));

    // No duplicate hardcoded extension list across all 4 screens (shell, xlsx, docx, vsdx).
    let text_edit = source("ibis-office-shell/src/text_edit.rs");
    assert!(text_edit.contains("ibis_formats::document_types::is_picture_path"), "is_dropped_picture must delegate to document_types");
    assert!(!text_edit.contains(r#""png" | "jpg" | "jpeg""#), "no duplicate picture extension list in text_edit.rs");

    let xlsx_shape = source("ibis-office-xlsx/src/shape_edit.rs");
    assert!(xlsx_shape.contains("ibis_formats::document_types::is_picture_path"), "xlsx clipboard path filter must delegate to document_types");
    assert!(!xlsx_shape.contains(r#""png" | "jpg" | "jpeg""#), "no duplicate picture extension list in shape_edit.rs");

    let vsdx_picture = source("ibis-office-vsdx/src/picture.rs");
    assert!(!vsdx_picture.contains(r#""png" | "jpg" | "jpeg""#), "no duplicate picture extension list in vsdx/picture.rs");
    let vsdx_editor = source("ibis-office-vsdx/src/editor.rs");
    assert!(!vsdx_editor.contains(r#""png" | "jpg" | "jpeg""#), "no duplicate picture extension list in vsdx/editor.rs");
}

#[test]
fn k0230_t12_single_drop_entrypoint_and_bytes_based_api() {
    let editor = source("ibis-office-shell/src/editor.rs");
    assert!(editor.contains("handle_external_drop("), "window root routes ExternalPaths to handle_external_drop");
    assert!(editor.contains("pub fn handle_web_drop(&mut self, items: Vec<(String, Vec<u8>)>"), "Web drop routes through handle_web_drop (K0230 R10 / #404 A9)");
    assert!(editor.contains("pub fn drop_picture_bytes(&mut self, items: Vec<(String, Vec<u8>)>"), "path-independent (name, bytes, position) entrypoint for desktop & Web parity (R10)");

    let app_lib = source("ibis-office-app/src/lib.rs");
    assert!(app_lib.contains("set_file_drop_handler("), "wasm_entry wires browser drops to gpui_web::set_file_drop_handler");
    assert!(app_lib.contains("editor.handle_web_drop("), "wasm_entry dispatches browser drops through BaseEditor::handle_web_drop");

    // No duplicate ExternalPaths on_drop in PPTX slide_view or VSDX editor (prevents double insertion P7).
    let slide_view = source("ibis-office-pptx/src/slide_view.rs");
    assert!(!slide_view.contains(".on_drop("), "slide_view must not duplicate window ExternalPaths on_drop");
    let vsdx_editor = source("ibis-office-vsdx/src/editor.rs");
    assert!(!vsdx_editor.contains(".on_drop("), "vsdx editor must not duplicate window ExternalPaths on_drop");
    assert!(vsdx_editor.contains("fn drop_pictures("), "DiagramFormat implements FormatEditor::drop_pictures (T13c)");
}

#[test]
fn k0230_t12_t13j_drop_reuses_command_insert_and_shared_placement_all_4_screens() {
    let text_edit = source("ibis-office-shell/src/text_edit.rs");
    assert!(text_edit.contains("self.insert_picture(&name, data, cx)"), "PPTX drop reuses insert_picture");
    assert!(text_edit.contains("place_dropped_floating("), "PPTX drop uses shared place_dropped_floating");

    let xlsx_shape = source("ibis-office-xlsx/src/shape_edit.rs");
    assert!(xlsx_shape.contains("self.insert_sheet_picture_impl(&name, data, false, Some("), "XLSX drop reuses insert_sheet_picture_impl");
    assert!(xlsx_shape.contains("place_dropped_floating("), "XLSX drop uses shared place_dropped_floating");

    let docx_edit = source("ibis-office-docx/src/editing.rs");
    assert!(docx_edit.contains("self.doc_insert_picture_impl(data, format, max_visible, cx)"), "DOCX drop reuses doc_insert_picture_impl");
    assert!(docx_edit.contains("fit_within_aspect("), "DOCX insert/drop uses shared fit_within_aspect");
    assert!(docx_edit.contains("validated_picture_size("), "DOCX insert/drop uses shared validated_picture_size");

    // T13j / RV9: VSDX shares the exact same placement/sizing formulas and routes both menu & drop through insert_prepared_picture.
    let vsdx_picture = source("ibis-office-vsdx/src/picture.rs");
    assert!(vsdx_picture.contains("fit_within_aspect("), "VSDX insert/drop uses shared fit_within_aspect");
    assert!(vsdx_picture.contains("place_dropped_floating("), "VSDX drop uses shared place_dropped_floating");
    assert!(vsdx_picture.contains("fn insert_prepared_picture("), "VSDX menu & drop share one insertion core (RV9)");
    assert!(vsdx_picture.contains("fn drop_diagram_pictures("), "VSDX drop entry exists");
    assert!(vsdx_picture.contains("prepare_vsdx_bitmap("), "VSDX uses shared prepare_vsdx_bitmap");
}
