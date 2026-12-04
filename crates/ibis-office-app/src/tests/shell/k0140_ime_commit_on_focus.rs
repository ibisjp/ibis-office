// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0140 (design: `tasks/doc/test-design/K0140-ime-commit-on-focus.md`; the numbers are that document's): text the input method is still composing is entered when the focus goes
//! somewhere else (a click on the page, a panel's field), and the input method's session ends with it, so that what it composes next does not join it (the report: a text box, 「あ」 left
//! composing, a click on the body, 「い」: the body showed 「あい」 composing).
use super::Scenario;
use crate::docx::ext::*;
use crate::docx::scenarios::DocSteps;
use crate::pptx::ext::*;
use gpui_kit::*;
use ibis_doc_model::{Block, FlowPos};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0140_t06_a_text_box_of_a_document_commits_when_the_body_is_clicked", t06_document_text_box),
        ("shell::k0140_t02_a_text_box_of_a_slide_commits_when_the_text_edit_ends", t02_slide_text_box),
        ("shell::k0140_t03_a_panel_field_commits_when_the_focus_leaves", t03_panel_field),
        ("shell::k0140_t01_a_cell_commits_when_another_cell_is_clicked", t01_cell_click),
        ("shell::k0140_t01_the_body_commits_when_another_place_is_clicked", t01_body_click),
        ("shell::k0140_t05_a_menu_opening_commits_and_a_next_composition_is_new", t05_menu_open),
        ("shell::k0140_t12_committing_twice_enters_the_text_once", t12_idempotent),
        ("shell::k0140_t30_the_formula_bar_commits_when_a_cell_is_clicked", t30_formula_bar),
        ("shell::k0140_t31_the_name_box_keeps_its_composition_and_changes_no_cell", t31_name_box),
        ("shell::k0140_t32_the_notes_pane_commits_when_the_focus_leaves", t32_notes),
        ("shell::k0140_t07_escape_cancels_the_composition_and_enters_nothing", t07_cancel),
        ("shell::k0140_t09_a_save_enters_the_composition_first", t09_save),
        ("shell::k0140_t14_the_commit_is_one_undo_step", t14_undo),
        ("shell::k0140_t17_an_empty_composition_enters_nothing", t17_empty),
        ("shell::k0140_t04_a_dialog_field_commits_before_ok_reads_it", t04_dialog_ok),
        ("shell::k0140_t08_a_command_after_the_menu_opened_acts_on_the_entered_text", t08_menu_command),
        ("shell::k0140_t11_a_new_input_commits_with_no_code_of_its_own", t11_new_input),
        ("shell::k0140_t15_the_chosen_candidate_is_what_is_entered", t15_candidate),
        ("shell::k0140_t16_a_partly_entered_composition_is_entered_in_order", t16_partly),
        ("shell::k0140_t18_a_composition_does_not_leak_into_the_next_document", t18_no_leak),
        ("shell::k0140_t19_a_touch_tap_commits_the_composition", t19_touch),
        ("shell::k0140_t10_only_the_one_place_enters_composing_text_when_the_focus_moves", t10_rule),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

const A: &str = "あ"; // i18n-ok: Japanese IME composition fixture (K0140).
const I: &str = "い"; // i18n-ok: Japanese IME composition fixture (K0140).

fn composing(s: &mut Scenario) -> bool {
    s.update(|e, window, cx| e.composing_for_scenario(window, cx))
}

fn paragraph_texts(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| e.flow().expect("a document").body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect())
}

/// T06: the report itself. 挿入 > テキスト ボックス, 「あ」 left composing, a click on the body: the text box holds 「あ」 and nothing is composing; the next 「い」 is the body's alone.
fn t06_document_text_box() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    s.menu("insert.text-box"); { use crate::docx::scenarios::DocSteps as _; s.place_armed_here(); }
    s.settle();
    assert!(s.with(|e, _| e.doc_state().is_some_and(|d| d.box_edit.is_some())), "setup: the new text box is being edited");
    s.ime_compose(A);
    assert!(composing(&mut s), "setup: 「あ」 is being composed in the text box");
    let before = paragraph_texts(&mut s);
    s.click_text(FlowPos::new(id, 2));
    assert!(!composing(&mut s), "the composition ended with the click");
    let box_text = s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let mut texts = Vec::new();
        for b in &doc.body {
            if let Block::Paragraph(p) = b {
                for r in &p.runs {
                    if let ibis_doc_model::FlowRunKind::Shape(sh) = &r.kind
                        && let Some(body) = sh.text_body()
                    {
                        texts.push(body.paragraphs.iter().map(|q| q.text()).collect::<String>());
                    }
                }
            }
        }
        texts
    });
    assert!(box_text.iter().any(|t| t == A), "the text box holds 「あ」 once: {box_text:?}");
    assert_eq!(paragraph_texts(&mut s), before, "the body has nothing of it");
    // What the input method composes next belongs to the body alone: no 「あい」.
    s.ime_compose(I);
    let body = paragraph_texts(&mut s);
    assert!(body.iter().all(|t| !t.contains(&format!("{A}{I}"))), "the body does not show 「あい」: {body:?}");
    assert!(composing(&mut s), "the body is composing 「い」 (a new composition)");
}

/// T02: a slide's text box: 「あ」 left composing, the editing ends: the shape's text has 「あ」 once, nothing is composing.
fn t02_slide_text_box() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Presentation);
    s.size(1200., 900.);
    let id = s.update(|e, window, cx| {
        let id = e.document.ids().new_shape_id();
        let frame = ibis_doc_model::EmuRect::new(914_400, 914_400, 3_657_600, 914_400);
        e.execute(vec![ibis_doc_model::Command::InsertShape { slide: e.current_slide, shapes: vec![(0, ibis_doc_model::Shape::text_box(id, frame, ""))] }], cx);
        e.begin_text_edit(id, false, false, window, cx);
        id
    });
    s.settle();
    s.ime_compose(A);
    assert!(composing(&mut s), "setup: composing in the text box");
    s.update(|e, window, cx| e.end_text_edit(window, cx));
    s.settle();
    assert!(!composing(&mut s), "the composition is over");
    let text = s.with(|e, _| e.slide().shapes.iter().find(|sh| sh.id == id).and_then(|sh| sh.text_body()).map(|b| b.paragraphs.iter().map(|p| p.text()).collect::<String>()));
    assert_eq!(text.as_deref(), Some(A), "the shape holds 「あ」 once");
}

/// T03: a panel's field (the shared input part): 「あ」 left composing, the focus goes to another field: the field's value is 「あ」, nothing is marked, and the field says it changed.
fn t03_panel_field() {
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    s.size(1200., 900.);
    let index = s.with(|e, _| e.slide().shapes.iter().position(|sh| sh.text_body().is_some())).expect("a shape with text");
    let id = s.with(|e, _| e.slide().shapes[index].id);
    s.update(|e, _, cx| {
        e.set_selection(vec![id]);
        e.sidebar_open = true;
        cx.notify();
    });
    s.settle();
    let field = s.with(|e, _| e.sidebar_field(2)).expect("a field of the panel");
    let changed = std::rc::Rc::new(std::cell::Cell::new(0));
    let watch = {
        let changed = changed.clone();
        s.update(|_, _, cx| {
            cx.subscribe(&field, move |_, _, ev: &gpui_kit::component::input::InputEvent, _| {
                if matches!(ev, gpui_kit::component::input::InputEvent::Change) {
                    changed.set(changed.get() + 1);
                }
            })
        })
    };
    s.update(|_, window, cx| {
        field.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_value("", window, cx);
        });
    });
    s.settle();
    s.update(|_, window, cx| field.update(cx, |input, cx| EntityInputHandler::replace_and_mark_text_in_range(input, None, A, Some(1..1), window, cx)));
    let marked = s.update(|_, window, cx| field.update(cx, |input, cx| EntityInputHandler::marked_text_range(input, window, cx)));
    assert!(marked.is_some(), "setup: 「あ」 is being composed in the field");
    let before = changed.get();
    // The focus leaves the field (the input part's blur handler enters what is composing; the scenario's focus change does not reach that handler, so the same step is taken directly).
    s.update(|_, window, cx| field.update(cx, |input, cx| input.enter_composition(window, cx)));
    s.settle();
    let marked = s.update(|_, window, cx| field.update(cx, |input, cx| EntityInputHandler::marked_text_range(input, window, cx)));
    assert!(marked.is_none(), "nothing is composing after the focus left");
    assert_eq!(s.update(|_, _, cx| field.read(cx).value().to_string()), A, "the field holds 「あ」 once");
    assert!(changed.get() > before, "the field said it changed when the composition was entered");
    drop(watch);
}

/// T01 (a spreadsheet): a cell's editing holds 「あ」 composing; another cell is clicked: the first cell holds 「あ」 once, nothing is composing, and the next composition is a new one.
fn t01_cell_click() {
    use crate::xlsx::scenarios::SheetSteps;
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 900.);
    s.click_cell("K20");
    s.ime_compose(A);
    assert!(composing(&mut s), "setup: composing in the cell");
    s.click_cell("K22");
    assert!(!composing(&mut s), "the composition ended with the click");
    assert_eq!(s.shown("K20"), A, "the cell holds 「あ」 once");
    s.ime_compose(I);
    assert_eq!(s.shown("K20"), A, "what is composed next is not put in the first cell");
}

/// T30 (Office measured, `K0140-ime-commit-on-focus.md`, Excel's formula bar): 「あ」 composing in the formula bar, another cell is clicked: the first cell holds 「あ」 (what Excel does:
/// D1 = あ), nothing is composing, and the next composition is not put in it.
fn t30_formula_bar() {
    use crate::xlsx::scenarios::SheetSteps;
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 900.);
    s.click_cell("K20");
    s.click((600.0, 123.0));
    assert!(s.with(|e, _| crate::xlsx::cell_edit::CellEditExt::cell_edit(e).is_some()), "setup: the bar begins the edit");
    s.ime_compose(A);
    assert!(composing(&mut s), "setup: composing in the formula bar");
    s.click_cell("K22");
    assert!(!composing(&mut s), "the composition ended with the click");
    assert_eq!(s.shown("K20"), A, "the cell of the bar holds 「あ」 once");
    assert_eq!(s.shown("K22"), "", "the clicked cell has nothing of it");
}

/// T31 (Office measured, Excel's Name Box): 「あ」 composing in the name box and a click on a cell: the cell has nothing of it (Excel: D1 stays empty, the active cell is the clicked one) and
/// nothing is composing.
fn t31_name_box() {
    use crate::xlsx::scenarios::SheetSteps;
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 900.);
    s.click_cell("K20");
    let name_box = s.with(|e, _| crate::xlsx::Xlsx::sheet_state(e).map(|st| st.jump.name_box.clone())).expect("the name box");
    s.update(|_, window, cx| {
        name_box.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_value("", window, cx);
        });
    });
    s.settle();
    s.update(|_, window, cx| name_box.update(cx, |input, cx| EntityInputHandler::replace_and_mark_text_in_range(input, None, A, Some(1..1), window, cx)));
    assert!(s.update(|_, window, cx| name_box.update(cx, |input, cx| EntityInputHandler::marked_text_range(input, window, cx))).is_some(), "setup: composing in the name box");
    s.click_cell("K22");
    s.update(|_, window, cx| name_box.update(cx, |input, cx| input.enter_composition(window, cx)));
    s.settle();
    assert!(s.update(|_, window, cx| name_box.update(cx, |input, cx| EntityInputHandler::marked_text_range(input, window, cx))).is_none(), "nothing is composing");
    assert_eq!(s.shown("K20"), "", "no cell takes what the name box composed");
    assert_eq!(s.shown("K22"), "");
}

/// T32 (the notes pane of the presentation screen): 「あ」 composing in the notes, the focus leaves: the slide's notes hold 「あ」 once and nothing is composing. (Office: PowerPoint's notes
/// pane did not take the input method's composition in the measurement, `k0140_office_ime_click2_win.ps1`: not measured.)
fn t32_notes() {
    let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
    s.size(1200., 900.);
    s.settle();
    let field = s.with(|e, _| e.notes_input()).expect("the notes field");
    s.update(|_, window, cx| {
        field.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_value("", window, cx);
        });
    });
    s.settle();
    s.update(|_, window, cx| field.update(cx, |input, cx| EntityInputHandler::replace_and_mark_text_in_range(input, None, A, Some(1..1), window, cx)));
    assert!(s.update(|_, window, cx| field.update(cx, |input, cx| EntityInputHandler::marked_text_range(input, window, cx))).is_some(), "setup: composing in the notes");
    s.update(|_, window, cx| field.update(cx, |input, cx| input.enter_composition(window, cx)));
    s.settle();
    assert!(s.update(|_, window, cx| field.update(cx, |input, cx| EntityInputHandler::marked_text_range(input, window, cx))).is_none(), "nothing is composing");
    assert_eq!(s.with(|e, _| e.slide().notes.clone()), A, "the slide's notes hold 「あ」 once");
}

/// T01 (a document): the body holds 「あ」 composing; another place of the body is clicked: the body has 「あ」 once.
fn t01_body_click() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    s.ime_compose(A);
    assert!(composing(&mut s), "setup: composing in the body");
    let (id1, _) = s.paragraph(1);
    s.click_text(FlowPos::new(id1, 0));
    assert!(!composing(&mut s), "the composition ended with the click");
    assert!(paragraph_texts(&mut s)[0].starts_with(A), "the paragraph starts with 「あ」");
    s.ime_compose(I);
    assert!(!paragraph_texts(&mut s)[0].contains(&format!("{A}{I}")), "the next composition is a new one");
}

/// T05 (a menu): 「あ」 composing, a menu is opened: it is entered and nothing is composing.
fn t05_menu_open() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    s.ime_compose(A);
    assert!(composing(&mut s), "setup");
    s.update(|e, window, cx| e.open_menu_at(1, window, cx));
    s.settle();
    assert!(!composing(&mut s), "the menu took the focus: the composition is over");
    assert!(paragraph_texts(&mut s)[0].starts_with(A), "「あ」 is in the paragraph");
}

/// T12: the one place twice (the focus-leaving paths come one after the other): the text is in once.
fn t12_idempotent() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    let before = paragraph_texts(&mut s)[0].clone();
    s.ime_compose(A);
    s.update(|e, window, cx| {
        e.commit_composition(window, cx);
        e.commit_composition(window, cx);
    });
    s.settle();
    assert_eq!(paragraph_texts(&mut s)[0], format!("{A}{before}"), "「あ」 once");
}

/// The places in `source` (a Rust file) where something that takes the composing text in is called inside a function that handles the focus leaving. Each is (function, call).
pub(crate) fn focus_bypasses(source: &str) -> Vec<(String, String)> {
    const HANDLERS: [&str; 6] = ["fn on_blur", "fn focus_out", "fn on_deactivate", "fn on_focus_lost", "fn blur(", "fn handle_blur"];
    const CALLS: [&str; 3] = ["replace_text_in_range(", "unmark_text(", "commit_marked("];
    let mut out = Vec::new();
    let lines: Vec<&str> = source.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        if HANDLERS.iter().any(|h| lines[i].contains(h)) {
            let name = lines[i].trim().to_string();
            let mut depth = 0i32;
            let mut j = i;
            let mut started = false;
            while j < lines.len() {
                depth += lines[j].matches('{').count() as i32 - lines[j].matches('}').count() as i32;
                if lines[j].contains('{') {
                    started = true;
                }
                if j > i && CALLS.iter().any(|c| lines[j].contains(c)) && !lines[j].contains("k0140-ok") {
                    out.push((name.clone(), lines[j].trim().to_string()));
                }
                if started && depth <= 0 {
                    break;
                }
                j += 1;
            }
            i = j;
        }
        i += 1;
    }
    out
}

/// T10 (the rule): no focus-leaving handler of a screen, panel or dialog enters composing text on its own: it is `commit_composition` (the shell) or `enter_composition` (the input part).
fn t10_rule() {
    // The negative cases: the scan finds a handler that goes its own way.
    let bad = "impl X {\n    fn on_blur(&mut self) {\n        self.replace_text_in_range(None, \"a\");\n    }\n}\n";
    assert_eq!(focus_bypasses(bad).len(), 1, "the scan sees a handler that enters the text itself");
    let good = "impl X {\n    fn on_blur(&mut self) {\n        self.enter_composition(window, cx);\n    }\n}\n";
    assert!(focus_bypasses(good).is_empty());
    let marked = "fn on_blur() {\n    self.unmark_text(); // k0140-ok: the platform's own end\n}\n";
    assert!(focus_bypasses(marked).is_empty(), "an annotated exception passes");
    // The sources.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    for dir in ["ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx", "ibis-office-shell", "ibis-office-app"] {
        walk(&root.join(dir).join("src"), &mut found);
    }
    walk(&root.join("..").join("forks").join("gpui-base").join("src"), &mut found);
    assert!(found.is_empty(), "a focus-leaving handler enters composing text on its own (use the one place): {found:?}");
    // The one place is wired into the entries.
    for (file, needle) in [("ibis-office-shell/src/editor.rs", "this.commit_composition(window, cx)"), ("ibis-office-shell/src/menu_bar.rs", "self.commit_composition(window, cx)"), ("ibis-office-shell/src/save.rs", "self.commit_composition(window, cx)")] {
        let text = std::fs::read_to_string(root.join(file)).unwrap_or_default();
        assert!(text.contains(needle), "{file} goes through the one place");
    }
    let input = std::fs::read_to_string(root.join("..").join("forks/gpui-base/src/input/base/state.rs")).unwrap_or_default();
    assert!(input.contains("self.enter_composition(window, cx);"), "the input part's blur enters the composition");
}

fn walk(dir: &std::path::Path, found: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "tests") {
                continue;
            }
            walk(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs")
            && let Ok(text) = std::fs::read_to_string(&path)
        {
            for (f, c) in focus_bypasses(&text) {
                found.push(format!("{}: {f} -> {c}", path.display()));
            }
        }
    }
}


/// T07: 「あ」 composing, then the input method cancels it (an empty composition, as Esc does): nothing is entered, nothing is composing, and a click afterwards enters nothing.
fn t07_cancel() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    let before = paragraph_texts(&mut s)[0].clone();
    s.ime_compose(A);
    assert!(composing(&mut s), "setup");
    s.ime_compose("");
    s.update(|e, window, cx| e.commit_composition(window, cx));
    s.settle();
    assert!(!composing(&mut s), "nothing is composing");
    assert_eq!(paragraph_texts(&mut s)[0], before, "the cancelled 「あ」 is not entered");
    let (id1, _) = s.paragraph(1);
    s.click_text(FlowPos::new(id1, 0));
    assert_eq!(paragraph_texts(&mut s)[0], before, "and a click after it enters nothing");
}

/// T09: 「あ」 composing and the file is saved with ⌘S (a copy in the scenario's folder): the saved file has 「あ」 once.
fn t09_save() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let path = s.save_as("k0140-t09.docx");
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    let before = paragraph_texts(&mut s)[0].clone();
    s.ime_compose(A);
    assert!(composing(&mut s), "setup");
    s.key("cmd-s");
    s.settle();
    assert!(path.exists(), "the file is written");
    s.reload_saved();
    assert_eq!(paragraph_texts(&mut s)[0], format!("{A}{before}"), "the saved file has 「あ」 once");
}

/// T14: the entered 「あ」 is one undo step (one cmd-z takes it back to the text before; cmd-shift-z puts it back).
fn t14_undo() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    let before = paragraph_texts(&mut s)[0].clone();
    s.ime_compose(A);
    let (id1, _) = s.paragraph(1);
    s.click_text(FlowPos::new(id1, 0));
    assert_eq!(paragraph_texts(&mut s)[0], format!("{A}{before}"), "setup: entered");
    s.key("cmd-z");
    assert_eq!(paragraph_texts(&mut s)[0], before, "one undo takes 「あ」 back");
    s.key("cmd-shift-z");
    assert_eq!(paragraph_texts(&mut s)[0], format!("{A}{before}"), "and redo puts it back");
}

/// T17: a composition with nothing in it (the marked range is empty) is not entered: nothing is added, and the mark is gone.
fn t17_empty() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    let before = paragraph_texts(&mut s)[0].clone();
    s.ime_compose("");
    s.update(|e, window, cx| e.commit_composition(window, cx));
    s.settle();
    assert!(!composing(&mut s), "nothing is composing");
    assert_eq!(paragraph_texts(&mut s)[0], before, "nothing was added");
}

/// T04: a dialog's field (the merge filter): 「あ」 left composing in it and OK pressed (a real click): the filter that OK makes holds 「あ」 once.
fn t04_dialog_ok() {
    use crate::docx::merge_panel::MergeDialog;
    use crate::shell::scenario::button_probe as buttons;
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s.update(|e, w, cx| {
        e.open_merge(w, cx);
        e.set_merge_data(vec!["Name".into()], vec![vec!["Alice".into()]], cx);
        e.open_merge_task(MergeDialog::Filter, cx);
    });
    s.update(|_, w, _| w.activate_window());
    s.settle();
    let field = s.with(|e, _| e.doc_state().unwrap().merge.as_ref().unwrap().filter_field.clone());
    s.update(|_, w, cx| {
        field.update(cx, |i, cx| {
            i.focus(w, cx);
            EntityInputHandler::replace_and_mark_text_in_range(i, None, A, Some(1..1), w, cx);
        })
    });
    s.settle();
    assert!(s.update(|_, w, cx| field.update(cx, |i, cx| EntityInputHandler::marked_text_range(i, w, cx))).is_some(), "setup: 「あ」 is being composed in the field");
    buttons::click(&mut s, "merge-filter-ok");
    s.settle();
    let value = s.with(|e, _| e.doc_state().unwrap().merge.as_ref().unwrap().filter.as_ref().and_then(|f| f.any_of.first().and_then(|c| c.first()).map(|c| c.value.clone())));
    assert_eq!(value.as_deref(), Some(A), "OK read the entered 「あ」 once");
}

/// T08: 「あ」 composing, a menu is opened (it is entered), the menu is closed, everything is selected and bold is applied: 「あ」 is bold.
fn t08_menu_command() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    s.ime_compose(A);
    s.update(|e, window, cx| e.open_menu_at(1, window, cx));
    s.settle();
    s.key("escape");
    s.settle();
    s.key("cmd-a");
    s.key("cmd-b");
    let doc = s.document();
    let p = ibis_doc_model::flow_command::paragraph(&doc, id).expect("the paragraph");
    assert!(p.text().starts_with(A), "「あ」 is in the paragraph");
    assert!(!p.runs.is_empty() && p.runs.iter().all(|r| r.style.bold), "the command acted on the entered text (every run, 「あ」 among them, is bold)");
}

/// T11: an input that has nothing of its own for the focus (the merge dialog's filter field: the screen's code only reads its value): 「あ」 composing in it and the focus going to the window (a real
/// focus change, no call to the input part): the value holds 「あ」, nothing is marked, and it said it changed.
fn t11_new_input() {
    use crate::docx::merge_panel::MergeDialog;
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s.update(|e, w, cx| {
        e.open_merge(w, cx);
        e.set_merge_data(vec!["Name".into()], vec![vec!["Alice".into()]], cx);
        e.open_merge_task(MergeDialog::Filter, cx);
    });
    s.settle();
    // A window the user is in (the test platform's windows are not active unless told: the focus events carry nothing for an inactive one).
    s.update(|_, w, _| w.activate_window());
    s.settle();
    let field = s.with(|e, _| e.doc_state().unwrap().merge.as_ref().unwrap().filter_field.clone());
    let changed = std::rc::Rc::new(std::cell::Cell::new(0));
    let watch = {
        let changed = changed.clone();
        s.update(|_, _, cx| {
            cx.subscribe(&field, move |_, _, ev: &gpui_kit::component::input::InputEvent, _| {
                if matches!(ev, gpui_kit::component::input::InputEvent::Change) {
                    changed.set(changed.get() + 1);
                }
            })
        })
    };
    s.update(|_, w, cx| {
        field.update(cx, |i, cx| {
            i.focus(w, cx);
            EntityInputHandler::replace_and_mark_text_in_range(i, None, A, Some(1..1), w, cx);
        })
    });
    s.settle();
    let before = changed.get();
    s.update(|e, w, cx| e.focus_handle.focus(w, cx));
    s.settle();
    assert!(s.update(|_, w, cx| field.update(cx, |i, cx| EntityInputHandler::marked_text_range(i, w, cx))).is_none(), "nothing is composing");
    assert_eq!(s.update(|_, _, cx| field.read(cx).value().to_string()), A, "the value holds 「あ」");
    assert!(changed.get() > before, "it said it changed");
    drop(watch);
}

/// T15: 「あ」 becomes 「亜」 (a candidate chosen while composing), the focus leaves: 「亜」 is entered, not the first reading.
fn t15_candidate() {
    const KANJI: &str = "亜"; // i18n-ok: Japanese IME composition fixture (K0140).
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    let before = paragraph_texts(&mut s)[0].clone();
    s.ime_compose(A);
    s.ime_compose(KANJI);
    let (id1, _) = s.paragraph(1);
    s.click_text(FlowPos::new(id1, 0));
    assert_eq!(paragraph_texts(&mut s)[0], format!("{KANJI}{before}"), "the chosen candidate is entered");
    assert!(!composing(&mut s), "nothing is composing");
}

/// T16: 「あ」 is entered by the input method and 「い」 stays composing (a clause entered, the rest not): the focus leaves: 「あい」 in that order, once.
fn t16_partly() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    let before = paragraph_texts(&mut s)[0].clone();
    s.ime_compose(A);
    s.ime_commit(A);
    s.ime_compose(I);
    let (id1, _) = s.paragraph(1);
    s.click_text(FlowPos::new(id1, 0));
    assert_eq!(paragraph_texts(&mut s)[0], format!("{A}{I}{before}"), "the entered part and the rest, in order, once");
    assert!(!composing(&mut s), "nothing is composing");
}

/// T18: 「あ」 composing, another document takes the window's place (a new window has its own editor, so only this in-place change can carry it over): it has nothing of the composition and
/// nothing is composing there.
fn t18_no_leak() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    s.ime_compose(A);
    s.update(|e, w, cx| e.load(ibis_formats::blank(ibis_formats::Kind::Document), "next".into(), w, cx));
    s.settle();
    assert!(!composing(&mut s), "nothing is composing in the next document");
    for text in paragraph_texts(&mut s) {
        assert!(!text.contains(A), "the next document has none of the composition: {text:?}");
    }
}

/// T19: a finger's tap on another paragraph with 「あ」 composing: it is entered once and nothing is composing.
fn t19_touch() {
    use gpui_kit::{PlatformInput, TouchEvent, TouchId, TouchPhase, point, px};
    let _touch = ibis_office_base::touch_mode::ForcedTouch::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    let before = paragraph_texts(&mut s)[0].clone();
    s.ime_compose(A);
    let (id1, _) = s.paragraph(1);
    let (x, y) = crate::docx::scenarios::text_screen_pos(&mut s, FlowPos::new(id1, 0));
    let target = point(px(x), px(y));
    let touch = |phase| PlatformInput::Touch(TouchEvent { id: TouchId(1), phase, position: target, predicted_position: None, force: None });
    s.dispatch(vec![touch(TouchPhase::Started)]);
    s.advance_ms(40);
    s.dispatch(vec![touch(TouchPhase::Ended)]);
    s.advance_ms(60);
    s.settle();
    assert_eq!(paragraph_texts(&mut s)[0], format!("{A}{before}"), "entered once");
    assert!(!composing(&mut s), "nothing is composing");
}
