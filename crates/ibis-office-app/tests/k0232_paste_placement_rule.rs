// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0232 T16 (rule test): sheet shape paste placement lives in a single function (`position_sheet_paste`),
//! copy-origin state lives in a single struct (`SheetCopyOrigin`), and `copy_office_shapes` notifies the
//! format via `note_copied_shapes` so all copy/cut entry points share one path.
use std::path::Path;

fn read_rel(rel: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()))
}

#[test]
fn k0232_single_placement_function_and_copy_origin_struct() {
    let placement = read_rel("../ibis-office-xlsx/src/paste_placement.rs");
    assert_eq!(
        placement.matches("fn position_sheet_paste").count(),
        1,
        "sheet shape paste placement must have exactly one position_sheet_paste function"
    );
    assert_eq!(
        placement.matches("struct SheetCopyOrigin").count(),
        1,
        "copy-origin state must be held in a single SheetCopyOrigin struct"
    );
    assert!(
        placement.contains("fn note_sheet_shape_copy"),
        "paste_placement.rs must expose note_sheet_shape_copy"
    );

    let shape_clip = read_rel("../ibis-office-shell/src/shape_clipboard.rs");
    assert!(
        shape_clip.contains("note_copied_shapes(self, shapes, paste_stamp)"),
        "copy_office_shapes must record copy origin through FormatEditor::note_copied_shapes"
    );
    assert!(
        shape_clip.contains("place_pasted_shapes(self, &mut shapes, paste_stamp)"),
        "paste_office_shapes must place shapes through FormatEditor::place_pasted_shapes"
    );

    let xlsx_lib = read_rel("../ibis-office-xlsx/src/lib.rs");
    assert!(
        xlsx_lib.contains("fn note_copied_shapes(") && xlsx_lib.contains("editor.note_sheet_shape_copy("),
        "Workbook FormatEditor must forward note_copied_shapes to note_sheet_shape_copy"
    );
    assert!(
        xlsx_lib.contains("fn place_pasted_shapes(") && xlsx_lib.contains("editor.position_sheet_paste("),
        "Workbook FormatEditor must forward place_pasted_shapes to position_sheet_paste"
    );

    // Ensure no duplicate sheet paste-origin placement exists in other xlsx source files.
    let xlsx_src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-xlsx/src");
    for entry in std::fs::read_dir(&xlsx_src).expect("read xlsx/src").flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy();
        if name == "paste_placement.rs" {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            !text.contains("clipboard.sheet-copy-origin") && !text.contains("clipboard.sheet-placement"),
            "{name} must not bypass paste_placement.rs to touch paste-placement memory keys directly"
        );
    }
}
