// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0163 (a picture from the photo library on a phone or tablet): every chooser that inserts or replaces a picture gives the platform the
//! one chooser (`BaseEditor::pick_image_paths`), which on iOS and Android asks Photos or Files in the shared message box. The choosers are listed here; a new one
//! (or one that goes back to an empty filter) fails this rule. The filter is empty on a computer (the file dialog is as before).

use std::path::Path;

fn source(relative: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(relative)).unwrap_or_else(|e| panic!("{relative}: {e}"))
}

/// The text of a function from its `fn name(` to the next `pub(crate) fn ` / `fn ` at the same indent.
fn function(text: &str, name: &str) -> String {
    let start = text.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("fn {name}"));
    let rest = &text[start..];
    let end = rest[10..].find("\n    fn ").or_else(|| rest[10..].find("\n    pub(crate) fn ")).or_else(|| rest[10..].find("\n    pub fn ")).map_or(rest.len(), |i| i + 10);
    rest[..end].to_string()
}

#[test]
fn every_picture_chooser_has_the_picture_filter() {
    let table: &[(&str, &[&str])] = &[
        ("ibis-office-docx/src/editing.rs", &["doc_pick_picture", "doc_pick_picture_bullet", "doc_pick_replacement_picture", "doc_pick_replace_picture_control"]),
        ("ibis-office-pptx/src/editing.rs", &["pick_picture_file", "pick_fill_picture", "pick_background_picture"]),
        ("ibis-office-pptx/src/slide_zoom.rs", &["pick_zoom_image"]),
        ("ibis-office-pptx/src/clips.rs", &["pick_clip_poster_image"]),
        ("ibis-office-xlsx/src/shape_edit.rs", &["pick_sheet_picture", "pick_sheet_pictures_in_cells"]),
        ("ibis-office-vsdx/src/picture.rs", &["pick_diagram_picture"]),
    ];
    for (file, names) in table {
        let text = source(file);
        for name in *names {
            let body = function(&text, name);
            assert!(body.contains(".pick_image_paths("), "{file} {name}: the one picture chooser");
            assert!(!body.contains("prompt_for_paths("), "{file} {name}: no chooser of its own");
        }
    }
}

#[test]
fn only_the_listed_choosers_use_the_picture_filter() {
    let mut total = 0;
    for file in ["ibis-office-docx/src/editing.rs", "ibis-office-pptx/src/editing.rs", "ibis-office-pptx/src/slide_zoom.rs", "ibis-office-pptx/src/clips.rs", "ibis-office-xlsx/src/shape_edit.rs", "ibis-office-vsdx/src/picture.rs"] {
        total += source(file).matches(".pick_image_paths(").count();
    }
    // The chooser itself (the shell) is the only place that asks the platform: the OS layers hold no words.
    let shell = source("ibis-office-shell/src/pick_image.rs");
    assert!(shell.contains("shell.pick-image.photos") && shell.contains("shell.pick-image.files"));
    // The apps' own code (apps/, not in the public tree: skipped there).
    for native in ["apps/ios/main.m", "apps/android/src/jp/ne/ibis/ibisOffice/IbisActivity.java"] {
        let Some(text) = ibis_doc_model::test_fixture::app_text(native) else { break };
        assert!(!text.contains("フォト") && !text.contains("Photo Library") && !text.contains("AlertDialog"), "{native}: no chooser words in the OS layer");
    }
    // The picture formats are not listed in the OS layers (the shell calls the two pickers by name; the layers do not guess from a filter).
    for layer in ["gpui-ios/src/platform.rs", "gpui-android/src/platform.rs", "gpui-ios/src/bridge.rs", "gpui-android/src/jni_bridge.rs"] {
        let text = source(layer);
        assert!(!text.contains("\"heic\"") && !text.contains("is_picture_filter") && !text.contains("PICTURES"), "{layer}: no list of picture formats");
    }
    assert_eq!(total, 12, "the picture choosers (a new one: add it to the table above and to the design's list)");
}
