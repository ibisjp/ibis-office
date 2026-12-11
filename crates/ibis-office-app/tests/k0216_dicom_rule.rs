// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0216 RT1-RT7 (`tasks/doc/test-design/K0159-K0216-dicom-dialog.md`): the medical image dialog uses the shared parts and makes none of
//! its own: the shared context menu, the shared test of the modifiers, the app's own Delete, undo and redo, the shared `edit.delete`; the
//! table of the areas is gone; the picture's black is not turned by the dark appearance; no cut, copy or paste.

use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The code of the dialog, without its comments (a comment may name what is not done).
fn dialog_code() -> String {
    read("crates/ibis-office-shell/src/dicom_dialog.rs").lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n")
}

#[test]
fn rt1_the_context_menu_is_the_shared_one() {
    let code = dialog_code();
    assert!(!code.contains("PopupMenu::build"), "RT1: the dialog builds no menu of its own");
    assert!(code.contains("open_popup_entries(") || code.contains("open_popup_entries_returning("), "RT1: the shared context menu opens it");
}

#[test]
fn rt2_the_table_of_areas_is_gone() {
    let code = dialog_code();
    for gone in ["dicom-range-", "dicom-ranges", "range-label", "dicom.insert.none", "dicom.insert.ranges"] {
        assert!(!code.contains(gone), "RT2: {gone} is not in the dialog any more");
    }
    let baseline = read("scripts/lint-ui-rows-baseline.tsv");
    assert!(!baseline.lines().any(|l| l.contains("dicom_dialog.rs") && l.contains("dicom-range")), "RT2: no line of the table is left in the baseline");
}

#[test]
fn rt3_the_modifiers_are_the_shared_test() {
    let code = dialog_code();
    assert!(code.contains("selection_handles::toggles_selection("), "RT3: the shared test of Ctrl and ⌘");
    for own in ["modifiers.control", "modifiers.platform", ".modifiers.secondary()"] {
        assert!(!code.contains(own), "RT3: the dialog does not read {own} itself");
    }
    let shared = read("crates/ibis-office-shell/src/selection_handles.rs");
    assert!(shared.contains("m.shift || toggles_selection(m)"), "RT3: `additive` is the same test with Shift");
}

#[test]
fn rt4_delete_undo_and_redo_are_the_apps_keys() {
    let dialog = read("crates/ibis-office-shell/src/dialog.rs");
    assert!(!dialog.contains("DicomDeleteRect"), "RT4: no key of the dialog's own for Delete");
    for key in ["\"ctrl-z\"", "\"cmd-z\"", "\"ctrl-y\"", "\"cmd-shift-z\""] {
        assert!(!dialog.contains(key) && !dialog_code().contains(key), "RT4: {key} is not bound for the dialog");
    }
    let editor = read("crates/ibis-office-shell/src/editor.rs");
    assert!(editor.contains("self.dicom_undo(true, cx)") && editor.contains("self.dicom_undo(false, cx)"), "RT4: the app's undo and redo go to the dialog while it is open");
    assert!(editor.contains("self.dicom_delete_rect(cx)"), "RT4: the app's Delete goes to the dialog while it is open");
}

#[test]
fn rt5_the_delete_line_is_the_shared_one() {
    let code = dialog_code();
    assert!(code.contains("MenuItem::tr(\"edit.delete\")"), "RT5: 削除 is `edit.delete`");
    assert!(!code.contains("dicom.rect.delete"));
    for entry in std::fs::read_dir(root().join("crates/ibis-office-base/i18n")).unwrap() {
        let dir = entry.unwrap().path();
        let table = dir.join("shell.tsv");
        if !table.exists() {
            continue;
        }
        let text = std::fs::read_to_string(&table).unwrap();
        for gone in ["dicom.rect.delete\t", "dicom.insert.ranges\t", "dicom.insert.none\t", "dicom.insert.range-label\t"] {
            assert!(!text.lines().any(|l| l.starts_with(gone)), "RT5, T8: {} still has {gone}", table.display());
        }
        assert!(text.lines().any(|l| l.starts_with("dicom.insert.hint-select\t") && l.contains("{key}")), "{}: the hint of the choice", table.display());
    }
}

#[test]
fn rt6_the_pictures_black_is_not_turned() {
    let code = dialog_code();
    assert!(!code.contains("bg(rgb(0xffffff))"), "RT6: no white of its own");
    assert!(!code.contains("bg(rgb(0x000000))"), "RT6: the picture's black is not a colour of the chrome");
    assert!(code.contains("palette::doc(0x000000)"), "RT6: it is the document's black");
}

#[test]
fn rt7_no_cut_copy_or_paste() {
    let code = dialog_code();
    for id in ["edit.cut", "edit.copy", "edit.paste", "write_to_clipboard", "ClipboardItem"] {
        assert!(!code.contains(id), "RT7: no {id}");
    }
}

/// The open context menu (`shape_edit.popup`) is painted in one shared place for every format. (The presentation's own code painted it: a menu
/// of a shared dialog was opened and not seen on the other screens.)
#[test]
fn rt9_the_open_context_menu_is_painted_in_one_shared_place() {
    fn walk(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())).flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|n| n != "tests") {
                    walk(&path, out);
                }
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    for krate in ["ibis-office-shell", "ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx"] {
        walk(&root().join("crates").join(krate).join("src"), &mut files);
    }
    let painters: Vec<_> = files.iter().filter(|f| std::fs::read_to_string(f).unwrap_or_default().contains("shape_edit.popup.as_ref()")).collect();
    assert!(painters.len() == 1 && painters[0].ends_with("shape_state.rs"), "RT9: only shape_state.rs (`render_context_popup`) paints the menu: {painters:?}");
    assert!(read("crates/ibis-office-shell/src/editor.rs").contains("self.render_context_popup()"), "RT9: the window paints it, for every format");
}
