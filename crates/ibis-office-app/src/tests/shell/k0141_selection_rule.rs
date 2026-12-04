// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0141 (design: `tasks/doc/test-design/K0141-shape-selection-single-state.md`; the numbers are that document's), the rules: which shapes are selected is the shell's `shape_edit.selection` on all
//! three screens (the document names its shapes by where they are anchored, `FlowPos::as_shape_id`); it is written in a few named places and no screen has a selection of its own, so what the handles
//! are drawn on and what the keys, menus and panels act on cannot be two shapes.

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0141_t18_the_selection_is_written_in_one_place", t18_written_in_one_place),
        ("shell::k0141_t19_handles_and_operations_read_the_one_selection", t19_read_in_one_place),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// The lines of `source` that write the shell's selection (`shape_edit.selection` assigned, cleared, pushed to, retained).
pub(crate) fn direct_writes(source: &str) -> Vec<String> {
    const WRITES: [&str; 9] = [".selection = ", ".selection.clear()", ".selection.push(", ".selection.retain(", ".selection.remove(", ".selection.insert(", ".selection.extend(", ".selection.truncate(", ".selection.drain("];
    source
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with("//"))
        .filter(|l| l.find("shape_edit").is_some_and(|at| WRITES.iter().any(|w| l[at..].contains(&format!("shape_edit{w}")))))
        .map(str::to_string)
        .collect()
}

/// The lines of `source` that declare a selection of a screen's own: the names the document used to keep (`shape_selected`, `selected_shapes`, `primary_shape`) or a list of shapes of its own
/// (`Vec<ShapeId>`, `Vec<FlowPos>` named like a selection).
pub(crate) fn own_selection_state(source: &str) -> Vec<String> {
    source
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with("//") && !l.starts_with("let ") && !l.contains("fn "))
        .filter(|l| {
            ["shape_selected: ", "selected_shapes: ", "primary_shape: "].iter().any(|n| l.contains(n))
                || (l.contains("selection") && (l.contains(": Vec<ShapeId>") || l.contains(": Vec<FlowPos>") || l.contains(": Vec<ibis_doc_model::ShapeId>")) && l.starts_with("pub"))
        })
        .map(str::to_string)
        .collect()
}

pub(crate) fn sources(dir: &str) -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(dir).join("src");
    let mut out = Vec::new();
    fn walk(d: &std::path::Path, out: &mut Vec<(String, String)>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n == "tests") {
                    continue;
                }
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs")
                && let Ok(t) = std::fs::read_to_string(&p)
            {
                out.push((p.file_name().unwrap().to_string_lossy().to_string(), t));
            }
        }
    }
    walk(&root, &mut out);
    out
}

/// T18: the selection of shapes is written by `BaseEditor::set_selection` / `sync_selection` / the gesture restore (the shell), and by the document's `shape_selection.rs` (its shapes are named by place:
/// the shell's `set_selection` names a shape of a slide); no other file of the three screens writes it.
fn t18_written_in_one_place() {
    let negative = "if let Some(state) = self.doc_state_mut() {
    self.shape_edit.selection = vec![a];
}
";
    assert_eq!(direct_writes(negative).len(), 1, "the scan sees a write of its own");
    assert_eq!(direct_writes("e.shape_edit.selection.clear();
").len(), 1, "and a clear");
    assert!(direct_writes("e.set_selection(vec![id]);
let n = self.shape_edit.selection.len();
").is_empty(), "set_selection and a read are not writes");
    let allowed = ["shape_selection.rs", "shape_editing.rs", "gesture.rs"];
    let mut bad = Vec::new();
    for dir in ["ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx", "ibis-office-shell"] {
        for (name, text) in sources(dir) {
            if allowed.contains(&name.as_str()) {
                continue;
            }
            for l in direct_writes(&text) {
                bad.push(format!("{dir}/{name}: {l}"));
            }
        }
    }
    assert!(bad.is_empty(), "a file other than the shell's set_selection / the document's shape_selection.rs writes the selection itself: {bad:?}");
}

/// T19: none of the three screens keeps a selection of its own; the handles and the operations read the one (`shape_edit.selection`; the document through `primary_selected_shape` /
/// `selected_flow_shapes`).
fn t19_read_in_one_place() {
    assert_eq!(own_selection_state("    pub(crate) selected_shapes: Vec<FlowPos>,
").len(), 1, "the scan sees a selection of its own");
    assert_eq!(own_selection_state("    pub shape_selected: bool,
").len(), 1);
    assert!(own_selection_state("    pub selection: Vec<ShapeId>,
").len() == 1);
    assert!(own_selection_state("let selection: Vec<ShapeId> = e.selected_ids();
").is_empty(), "a local list is not state");
    let mut bad = Vec::new();
    for dir in ["ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx"] {
        for (name, text) in sources(dir) {
            // `view_state.rs`: the saved view of a slide (what to put back when it is shown again, written back through `set_selection`), not the selection.
            if name == "view_state.rs" {
                continue;
            }
            for l in own_selection_state(&text) {
                bad.push(format!("{dir}/{name}: {l}"));
            }
        }
    }
    assert!(bad.is_empty(), "a screen keeps a selection of its own: {bad:?}");
    let panel = sources("ibis-office-docx").into_iter().find(|(n, _)| n == "text_box_panel.rs").expect("text_box_panel.rs").1;
    assert!(panel.contains("fn text_box_at_caret") && panel.contains("primary_selected_shape()"), "text_box_at_caret reads the named primary");
    let overlay = panel.split("pub(crate) fn text_box_overlay").nth(1).expect("the overlay").split("
    }
").next().unwrap().to_string();
    assert!(overlay.contains("all_selected_shapes()"), "the handles are drawn from all_selected_shapes");
    assert!(!overlay.contains("ordered_selection") && !overlay.contains(".caret"), "the overlay does not look at the caret on its own");
    let frame = panel.split("pub fn selected_text_box_frame").nth(1).expect("selected_text_box_frame").split("
    }
").next().unwrap().to_string();
    assert!(frame.contains("primary_selected_shape"), "the frame of the selection is the named primary's");
}
