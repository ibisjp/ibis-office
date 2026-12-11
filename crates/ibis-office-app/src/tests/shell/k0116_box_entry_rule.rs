// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0116 h24c (the rule): every way into the text of a shape or text box (the in-place edit) goes through one gate per screen, and the gate that can be reached for a shape that is not on the
//! screen shows it first (the document's `start_box_edit_at` scrolls its page into view; the sheet's and the slide's gates are reached by a pointer on a drawn shape, and the callers are a closed
//! list). A new way in (a search, a Tab, a jump, a tool) either uses the gate or is added to the list here, which is where it is decided whether it needs to show the shape.

use super::k0141_selection_rule::sources;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0116_h24c_rule_the_box_edit_is_made_in_one_gate_that_shows_the_page", box_edit_one_gate),
        ("shell::k0116_h24c_rule_the_ways_into_a_shapes_text_are_a_closed_list", closed_list_of_entries),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// The names of the files (of the screen's `src`) with a line that calls `name(` and is not its definition or a comment.
pub(crate) fn callers_of(dir: &str, name: &str) -> Vec<String> {
    let call = format!("{name}(");
    let def = format!("fn {name}");
    let mut out: Vec<String> = sources(dir)
        .into_iter()
        .filter(|(_, t)| t.lines().map(str::trim).any(|l| !l.starts_with("//") && l.contains(&call) && !l.contains(&def)))
        .map(|(n, _)| format!("{dir}/{n}"))
        .collect();
    out.sort();
    out
}

fn assigns(source: &str, field: &str) -> usize {
    source.lines().map(str::trim).filter(|l| !l.starts_with("//") && (l.contains(&format!("{field} = Some(")) || l.contains(&format!("{field}=Some(")))).count()
}

fn box_edit_one_gate() {
    assert_eq!(callers_of("ibis-office-docx", "zzz_not_there"), Vec::<String>::new(), "the scan finds nothing that is not there");
    assert_eq!(assigns("state.box_edit = Some(edit);\n// box_edit = Some(x)\n", "box_edit"), 1, "the scan counts an assignment and not a comment");
    let docx = sources("ibis-office-docx");
    let mut writers: Vec<(String, usize)> = docx.iter().map(|(n, t)| (n.clone(), assigns(t, "box_edit"))).filter(|(_, c)| *c > 0).collect();
    writers.sort();
    // text_box_panel.rs: `start_box_edit_at` (the gate). editing.rs: the undo/redo of a text box puts back the edit that was in progress (it is on the screen already).
    assert_eq!(writers, vec![("editing.rs".to_string(), 1), ("text_box_panel.rs".to_string(), 1)], "box_edit is made in start_box_edit_at (and put back by an undo)");
    let panel = &docx.iter().find(|(n, _)| n == "text_box_panel.rs").expect("text_box_panel.rs").1;
    let gate = panel.split("pub(crate) fn start_box_edit_at").nth(1).expect("the gate").split("\n    pub(crate) fn ").next().unwrap();
    assert!(gate.contains("scroll_into_view"), "the gate shows the page of the box it enters (a box on a page that is not on the screen has no text positions)");
    assert!(gate.find("box_edit = Some(").unwrap() < gate.find("scroll_into_view").unwrap(), "the page is shown once the edit is set (the positions are made when it is painted)");
}

fn closed_list_of_entries() {
    // The document: in-place edit of a box by `begin_box_edit` (double click), `start_box_edit_at` (a click on a shape's body, a new box); both reach the one gate.
    assert_eq!(callers_of("ibis-office-docx", "start_box_edit_at"), vec!["ibis-office-docx/doc_ui.rs", "ibis-office-docx/text_box_panel.rs"], "the callers of the document's gate");
    assert_eq!(callers_of("ibis-office-docx", "begin_box_edit_or_handle"), vec!["ibis-office-docx/doc_ui.rs"], "a double click");
    // The sheet (`begin_edit`) and the slide (`begin_text_edit`, `begin_table_cell_edit`): a pointer on a drawn shape, a search or a spelling hit on the slide being shown, a menu / symbol on the selection.
    let mut shell_edit = callers_of("ibis-office-shell", "begin_edit");
    shell_edit.retain(|f| !f.ends_with("comments.rs"));
    assert_eq!(shell_edit, vec!["ibis-office-shell/editor.rs"], "the sheet's text edit is begun from a pointer (a double click, a click on a shape, an inserted box)");
    // sheet_ui.rs: Enter on the shape selected alone (white) edits its text, as on the slide (GitHub issue #366 R7): the shape was selected on the screen.
    assert_eq!(callers_of("ibis-office-xlsx", "begin_edit"), vec!["ibis-office-xlsx/shape_edit.rs", "ibis-office-xlsx/sheet_ui.rs"], "a box inserted on the sheet, Enter on a selected shape");
    assert_eq!(
        callers_of("ibis-office-shell", "begin_text_edit"),
        vec!["ibis-office-shell/find.rs", "ibis-office-shell/spelling_panel.rs"],
        "the shell's callers (the slide of a hit is selected first: it is shown)"
    );
    assert_eq!(
        callers_of("ibis-office-pptx", "begin_text_edit"),
        vec!["ibis-office-pptx/shape_menu.rs", "ibis-office-pptx/slide_view.rs", "ibis-office-pptx/symbols.rs"],
        "the slide's callers"
    );
    let mut cells = callers_of("ibis-office-pptx", "begin_table_cell_edit");
    cells.extend(callers_of("ibis-office-shell", "begin_table_cell_edit"));
    cells.sort();
    assert_eq!(
        cells,
        vec!["ibis-office-pptx/editing.rs", "ibis-office-pptx/shape_menu.rs", "ibis-office-pptx/slide_view.rs", "ibis-office-shell/find.rs", "ibis-office-shell/shape_editing.rs", "ibis-office-shell/spelling_panel.rs", "ibis-office-shell/text_edit.rs"],
        "the callers of the table cell edit"
    );
    // The edits themselves are made in the gates only.
    let shell = sources("ibis-office-shell");
    let writes = |field: &str| -> Vec<String> { let mut v: Vec<String> = shell.iter().filter(|(_, t)| assigns(t, field) > 0).map(|(n, _)| n.clone()).collect(); v.sort(); v };
    assert_eq!(writes("shape_edit.edit"), vec!["text_edit.rs"], "the slide's edit is made in begin_text_edit / begin_table_cell_edit");
    assert_eq!(writes("self.editing"), vec!["editor.rs"], "the sheet's edit is made in begin_edit");
}
