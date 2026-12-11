// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0142 (design: `tasks/doc/test-design/K0142-shape-gestures-same.md`; the numbers are that document's), the rules over the sources of the three screens: the insert mode, the cursor of a shape and the
//! rotation handle are decided in the shell, once.

use super::k0141_selection_rule::sources;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0142_t19_one_function_decides_the_rotation_handle", t19_rotation_handle),
        ("shell::k0142_t20_the_cursor_of_a_shape_is_decided_in_the_shell", t20_cursor),
        ("shell::k0142_t21_the_insert_mode_is_the_shells", t21_insert_mode),
        ("shell::k0142_t22_every_ui_entry_goes_through_the_one_insert_mode", t22_one_insert_mode),
        ("shell::k0142_t33_the_cursor_is_chosen_in_one_place", t33_one_place),
        ("shell::k0142_t34_one_table_from_place_to_cursor", t34_one_table),
        ("shell::k0142_t35_our_own_cursor_pictures", t35_own_pictures),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

const SCREENS: [&str; 3] = ["ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx"];

/// Files (of any screen or of the shell) that place a rotation handle but do not ask `shape_items::can_turn`.
pub(crate) fn rotation_without_can_turn(files: &[(String, String)]) -> Vec<String> {
    files
        .iter()
        .filter(|(_, t)| t.lines().any(|l| !l.trim_start().starts_with("//") && l.contains("rotation_handle_point(")))
        .filter(|(_, t)| !t.contains("can_turn("))
        .map(|(n, _)| n.clone())
        .collect()
}

/// T19: whether a shape has the rotation handle is `shape_items::can_turn`; every file that places the handle asks it (the document adds only that the shape floats).
fn t19_rotation_handle() {
    let negative = vec![("a.rs".to_string(), "let h = interaction::rotation_handle_point(f, r, a);\n".to_string())];
    assert_eq!(rotation_without_can_turn(&negative), vec!["a.rs".to_string()], "the scan sees a handle that is placed without the condition");
    let mut bad = Vec::new();
    for dir in SCREENS.iter().chain(["ibis-office-shell"].iter()) {
        let files: Vec<_> = sources(dir).into_iter().filter(|(n, _)| n != "interaction.rs").collect();
        for n in rotation_without_can_turn(&files) {
            bad.push(format!("{dir}/{n}"));
        }
    }
    assert!(bad.is_empty(), "a file places a rotation handle without `can_turn`: {bad:?}");
}

/// The lines of `source` that give a cursor of the hand or the I beam.
pub(crate) fn hand_or_ibeam(source: &str) -> Vec<String> {
    source.lines().map(str::trim).filter(|l| !l.starts_with("//")).filter(|l| l.contains("CursorStyle::OpenHand") || l.contains("CursorStyle::Move") || l.contains("CursorStyle::IBeam")).map(str::to_string).collect()
}

/// T20: the hand over a shape's frame, body and handles is `selection_handles` (the shell): the three screens name `OpenHand` only where it is not a shape: the sheet's cells (the fill handle, a note).
fn t20_cursor() {
    assert_eq!(hand_or_ibeam("w.set_cursor_style(CursorStyle::OpenHand, &hit);\n").len(), 1, "the scan sees a hand");
    let allowed: [(&str, &str); 2] = [("ibis-office-xlsx", "sheet_ui.rs"), ("ibis-office-xlsx", "notes.rs")];
    let mut bad = Vec::new();
    for dir in SCREENS {
        for (name, text) in sources(dir) {
            if allowed.contains(&(dir, name.as_str())) {
                continue;
            }
            for l in hand_or_ibeam(&text).into_iter().filter(|l| l.contains("OpenHand") || l.contains("CursorStyle::Move")) {
                bad.push(format!("{dir}/{name}: {l}"));
            }
        }
    }
    assert!(bad.is_empty(), "a screen gives the hand of a shape itself: {bad:?}");
}

/// The lines that declare an insert mode of a screen's own (a field or a type), not the shell's `tool`.
pub(crate) fn own_insert_mode(source: &str) -> Vec<String> {
    source
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with("//") && !l.starts_with("let "))
        .filter(|l| l.starts_with("pub draw_shape:") || l.starts_with("draw_shape:") || l.starts_with("pub(crate) draw_shape:") || l.starts_with("pub enum Tool") || l.starts_with("enum Tool") || l.starts_with("pub(crate) enum Tool") || l.contains("shape_edit.tool"))
        .map(str::to_string)
        .collect()
}

/// T21: the insert mode of the three screens is `BaseEditor::tool` (one type, one field): no screen declares a mode of its own (`draw_shape`, an own `Tool`) or reads the old second field.
fn t21_insert_mode() {
    assert_eq!(own_insert_mode("    pub draw_shape: Option<DrawKind>,\n").len(), 1, "the scan sees a mode of its own");
    assert_eq!(own_insert_mode("self.shape_edit.tool = Tool::Select;\n").len(), 1);
    assert!(own_insert_mode("self.tool = Tool::Select;\n").is_empty());
    let mut bad = Vec::new();
    for dir in SCREENS {
        for (name, text) in sources(dir) {
            // `analysis_panel.rs`: its `Tool` is the data analysis tool of the 分析 dialog, not an insert mode.
            if name == "analysis_panel.rs" {
                continue;
            }
            for l in own_insert_mode(&text) {
                bad.push(format!("{dir}/{name}: {l}"));
            }
        }
    }
    assert!(bad.is_empty(), "a screen keeps an insert mode of its own: {bad:?}");
}

/// The functions that put a shape, a text box or a line at once (no insert mode): the insert mode's end calls them, and the MCP's tools (another crate) may.
const AT_ONCE: [&str; 9] = [
    "doc_insert_shape(",
    "doc_insert_connector(",
    "insert_text_box_at_caret(",
    "doc_insert_text_box(",
    "insert_sheet_shape(",
    "insert_sheet_textbox(",
    "insert_sheet_shape_in(",
    "insert_sheet_textbox_in(",
    "insert_sheet_connector_in(",
];

/// The calls of `AT_ONCE` in `source` (not their definitions, not comments).
pub(crate) fn at_once_calls(source: &str) -> Vec<String> {
    source
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with("//") && !l.starts_with("///") && !l.contains("fn "))
        .filter(|l| AT_ONCE.iter().any(|f| l.contains(f)))
        .map(str::to_string)
        .collect()
}

/// T22: every entry of the user interface (the menus, the ribbon, the palette, the toolbars, the keys) arms the one insert mode; only the mode's end puts the shape (`draw_table.rs` of
/// the document, whose click puts the usual size at the caret; `shape_edit.rs` of the sheet, whose end of the mode and wrappers are there), nothing else calls the functions that put it at
/// once. The MCP's tools are in another crate and may.
fn t22_one_insert_mode() {
    assert_eq!(at_once_calls("            DrawKind::TextBox => self.insert_text_box_at_caret(None, window, cx),
").len(), 1, "the scan sees a call");
    assert!(at_once_calls("    pub fn doc_insert_text_box(&mut self) {
").is_empty(), "a definition is not a call");
    let allowed: [(&str, &str); 3] = [("ibis-office-docx", "draw_table.rs"), ("ibis-office-docx", "text_box_panel.rs"), ("ibis-office-xlsx", "shape_edit.rs")];
    let mut bad = Vec::new();
    for dir in SCREENS.iter().copied().chain(["ibis-office-shell"]) {
        for (name, text) in sources(dir) {
            if allowed.contains(&(dir, name.as_str())) {
                continue;
            }
            for l in at_once_calls(&text) {
                bad.push(format!("{dir}/{name}: {l}"));
            }
        }
    }
    assert!(bad.is_empty(), "an entry puts a shape at once, not through the insert mode: {bad:?}");
    // In the allowed files, the wrappers that put at once are called only by the mode (none of them from a menu): `doc_insert_text_box` and `insert_sheet_shape`, `insert_sheet_textbox` by nobody.
    for dir in SCREENS {
        for (name, text) in sources(dir) {
            for l in at_once_calls(&text).into_iter().filter(|l| l.contains("doc_insert_text_box(") || l.contains("insert_sheet_shape(") || l.contains("insert_sheet_textbox(")) {
                bad.push(format!("{dir}/{name}: {l}"));
            }
        }
    }
    assert!(bad.is_empty(), "a wrapper that puts at once is called: {bad:?}");
}

/// The lines of `source` that name a cursor (`CursorStyle::`), leaving out comments and the file's tests (after `#[cfg(test)]`).
pub(crate) fn named_cursors(source: &str) -> Vec<String> {
    source
        .lines()
        .take_while(|l| l.trim() != "#[cfg(test)]")
        .map(str::trim)
        .filter(|l| !l.starts_with("//"))
        .filter(|l| l.contains("CursorStyle::"))
        .map(str::to_string)
        .collect()
}

/// The files outside the document area that may name a cursor themselves: a dialog's edge that sizes it (`dialog/resize.rs`), a slider of a
/// panel (`gradient_slider.rs`). A line is added here only with the commander's agreement (K0142-cursor.md T33).
const CURSOR_OUTSIDE_THE_DOCUMENT: [(&str, &str); 2] = [("ibis-office-shell", "resize.rs"), ("ibis-office-shell", "gradient_slider.rs")];

/// T33 (C5): the cursor of the document area is chosen in one place, `shell::cursor_place` (the place's table); the three screens and the rest
/// of the shell name no `CursorStyle` (they name a `CursorPlace`). The fork's mapping to the system's cursors is the other step (per OS).
fn t33_one_place() {
    assert_eq!(named_cursors(".cursor(CursorStyle::OpenHand)
#[cfg(test)]
let x = CursorStyle::Arrow;
").len(), 1, "the scan sees a cursor and skips the tests");
    let mut bad = Vec::new();
    for dir in SCREENS.iter().copied().chain(["ibis-office-shell"]) {
        for (name, text) in sources(dir) {
            if name == "cursor_place.rs" || CURSOR_OUTSIDE_THE_DOCUMENT.contains(&(dir, name.as_str())) {
                continue;
            }
            for l in named_cursors(&text) {
                bad.push(format!("{dir}/{name}: {l}"));
            }
        }
    }
    assert!(bad.is_empty(), "a file names a cursor instead of a `CursorPlace`: {bad:#?}");
}

/// The functions of `source` that return a cursor (`-> CursorStyle`) without asking the table (`CursorPlace`) in their body.
pub(crate) fn own_cursor_functions(source: &str) -> Vec<String> {
    let lines: Vec<&str> = source.lines().take_while(|l| l.trim() != "#[cfg(test)]").collect();
    let mut out = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        if l.trim_start().starts_with("//") || !l.contains("-> CursorStyle") || !l.contains("fn ") {
            continue;
        }
        let body: String = lines[i..lines.len().min(i + 12)].concat();
        if !body.contains("CursorPlace") && !body.contains("cursor_place::") {
            out.push(l.trim().to_string());
        }
    }
    out
}

/// T34 (C5): from a place to a cursor there is one table. The screens answer where the mouse is; a function of theirs that returns a cursor
/// asks the table. Every place has a cursor of the table, and the same place on the three screens is the same variant (a table's column
/// border of the document and of the slide and the sheet's heading border are `ColumnBorder`, through `BorderAxis`).
fn t34_one_table() {
    use crate::shell::cursor_place::CursorPlace;
    assert_eq!(own_cursor_functions("    pub fn c(&self) -> CursorStyle {
        CursorStyle::Arrow
    }
").len(), 1, "the scan sees a function of its own");
    assert!(own_cursor_functions("    pub fn c(self) -> CursorStyle {
        CursorPlace::Text.cursor()
    }
").is_empty());
    let mut bad = Vec::new();
    for dir in SCREENS.iter().copied().chain(["ibis-office-shell"]) {
        for (name, text) in sources(dir) {
            if name == "cursor_place.rs" || CURSOR_OUTSIDE_THE_DOCUMENT.contains(&(dir, name.as_str())) {
                continue;
            }
            for l in own_cursor_functions(&text) {
                bad.push(format!("{dir}/{name}: {l}"));
            }
        }
    }
    assert!(bad.is_empty(), "a function returns a cursor without the table: {bad:#?}");
    // Every place has its cursor (the table is total: a `match` without a default arm), and the borders of the three screens are one place.
    let distinct: std::collections::HashSet<_> = CursorPlace::ALL.iter().collect();
    assert_eq!(distinct.len(), CursorPlace::ALL.len(), "a place is listed twice");
    assert_eq!(crate::shell::border_drag::BorderAxis::Column.cursor(), CursorPlace::ColumnBorder.cursor());
    assert_eq!(crate::shell::border_drag::BorderAxis::Row.cursor(), CursorPlace::RowBorder.cursor());
    for (screen, file) in [("ibis-office-docx", "table_border.rs"), ("ibis-office-pptx", "slide_view.rs"), ("ibis-office-xlsx", "sheet_ui.rs")] {
        let text = sources(screen).into_iter().find(|(n, _)| n == file).map(|(_, t)| t).unwrap_or_default();
        assert!(text.contains("BorderAxis"), "{screen}/{file}: a border's cursor is the one place `ColumnBorder`/`RowBorder` (through `BorderAxis`)");
    }
}

/// Every file under `dir` (recursively), skipping the build's folders.
fn files_under(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n == "target" || n == ".git" || n == "node_modules") {
                continue;
            }
            files_under(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// T35 (C3): a cursor picture of ibisOffice's own is drawn by ibis, never taken out of Office. Office's own cursors are not copied (the
/// user decides first, `K0142-cursor.md` 7 節): no cursor file (`.cur`, `.ani`) is in the crates or the forks except in a folder whose
/// `README.md` says ibis drew them and how, and no picture there is byte for byte a picture of Office's cursors saved by the measurement
/// (`target/k0142-office/<App>/places/cursor-*.png`, when this PC has measured).
fn t35_own_pictures() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let mut ours = Vec::new();
    files_under(&root.join("crates"), &mut ours);
    files_under(&root.join("forks"), &mut ours);
    let is_cursor = |p: &std::path::Path| p.extension().is_some_and(|x| x == "cur" || x == "ani");
    let mut bad = Vec::new();
    for p in ours.iter().filter(|p| is_cursor(p)) {
        let readme = p.parent().map(|d| d.join("README.md")).and_then(|r| std::fs::read_to_string(r).ok()).unwrap_or_default();
        if !(readme.contains("アイビス") && readme.contains("描")) {
            bad.push(format!("{}: a cursor file without a README.md that says ibis drew it", p.display()));
        }
    }
    let mut office = Vec::new();
    for app in ["Word", "Excel", "PowerPoint"] {
        let dir = root.join("target").join("k0142-office").join(app).join("places");
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if n.starts_with("cursor-") && n.ends_with(".png") && let Ok(b) = std::fs::read(e.path()) {
                    office.push((n, b));
                }
            }
        }
    }
    for p in ours.iter().filter(|p| is_cursor(p) || p.extension().is_some_and(|x| x == "png")) {
        let Ok(len) = std::fs::metadata(p).map(|m| m.len()) else { continue };
        if !office.iter().any(|(_, b)| b.len() as u64 == len) {
            continue;
        }
        let Ok(bytes) = std::fs::read(p) else { continue };
        for (name, b) in &office {
            if *b == bytes {
                bad.push(format!("{}: the same bytes as Office's cursor {name}", p.display()));
            }
        }
    }
    assert!(bad.is_empty(), "a cursor picture that ibis did not draw (T35): {bad:#?}");
}
