// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0140, the same text entered in the next place (the report on the Windows PC, Microsoft IME: a text box of a document, 「あ」 left composing, a click on the body, 「い」: the body showed
//! 「あい」). The screen puts the composing text in the place it was typed in and ends the input method's session (`BaseEditor::end_ime_session`, the one place: `commit_composition` for a
//! press, a menu, a save, the keyboard's hide button; `end_composing` for what a screen ends itself). An input method that sends its own commit of the same text after that (Microsoft IME and
//! Google Japanese Input do) is not entered a second time (`ime_replace_text`). The cases are the three screens' "composing in one place, a click on another, then typing":
//! the text box and the body of a document, the cell, the formula bar and a shape's text of a sheet, the text of a slide's shape. Each says: the place it was typed in holds the text
//! once, nothing is composing, the commit that comes after is not entered, and what is composed next is the next place's alone.
use super::Scenario;
use crate::docx::ext::*;
use crate::docx::scenarios::DocSteps;
use ibis_doc_model::{Block, FlowPos};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0140_l01_docx_text_box_then_body", l01_docx_box_then_body),
        ("shell::k0140_l02_docx_body_then_another_paragraph", l02_docx_body_then_paragraph),
        ("shell::k0140_l03_xlsx_cell_then_another_cell", l03_xlsx_cell_then_cell),
        ("shell::k0140_l04_xlsx_formula_bar_then_another_cell", l04_xlsx_bar_then_cell),
        ("shell::k0140_l05_pptx_shape_text_then_a_click_elsewhere", l05_pptx_shape_then_click),
        ("shell::k0140_l06_a_key_press_ends_the_memory_of_the_entered_text", l06_key_press),
        ("shell::k0140_l07_a_new_composition_ends_the_memory_of_the_entered_text", l07_new_composition),
    ]
}

const A: &str = "あ"; // i18n-ok: Japanese IME composition fixture (K0140).
const I: &str = "い"; // i18n-ok: Japanese IME composition fixture (K0140).

fn composing(s: &mut Scenario) -> bool {
    s.update(|e, window, cx| e.composing_for_scenario(window, cx))
}

fn remembered(s: &mut Scenario) -> Option<String> {
    s.with(|e, _| e.ime_entered_for_scenario())
}

fn paragraph_texts(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| e.flow().expect("a document").body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect())
}

fn box_texts(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| {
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
    })
}

/// The commit of the same text that the input method sends after the screen ended the session is not entered, whatever the place that now has the focus.
fn late_commit_is_ignored(s: &mut Scenario, what: &str, snapshot: fn(&mut Scenario) -> Vec<String>) {
    assert_eq!(remembered(s).as_deref(), Some(A), "{what}: the screen remembers what it entered");
    let before = snapshot(s);
    s.ime_commit(A);
    assert_eq!(snapshot(s), before, "{what}: the input method's own commit of 「あ」 is not entered again");
    assert_eq!(remembered(s), None, "{what}: that one commit uses the memory up");
}

/// L01: the report itself: 挿入 > テキスト ボックス, 「あ」 composing, a click on the body.
fn l01_docx_box_then_body() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    s.menu("insert.text-box");
    s.place_armed_here();
    s.settle();
    s.ime_compose(A);
    assert!(composing(&mut s), "setup: composing in the text box");
    let body = paragraph_texts(&mut s);
    s.click_text(FlowPos::new(id, 2));
    assert!(!composing(&mut s), "the composition ended with the click");
    assert!(box_texts(&mut s).iter().any(|t| t == A), "the text box holds 「あ」 once: {:?}", box_texts(&mut s));
    late_commit_is_ignored(&mut s, "text box then body", paragraph_texts);
    assert_eq!(paragraph_texts(&mut s), body, "the body has nothing of it");
    s.ime_compose(I);
    assert!(paragraph_texts(&mut s).iter().all(|t| !t.contains(&format!("{A}{I}"))), "the body does not show 「あい」");
    assert!(box_texts(&mut s).iter().any(|t| t == A), "the text box still holds 「あ」 only");
}

/// L02: the body of a document: 「あ」 composing, another paragraph is clicked.
fn l02_docx_body_then_paragraph() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    let (id, _) = s.paragraph(0);
    s.click_text(FlowPos::new(id, 0));
    s.ime_compose(A);
    let (id1, _) = s.paragraph(1);
    s.click_text(FlowPos::new(id1, 0));
    assert!(!composing(&mut s), "the composition ended with the click");
    assert!(paragraph_texts(&mut s)[0].starts_with(A), "the first paragraph holds 「あ」");
    late_commit_is_ignored(&mut s, "body then paragraph", paragraph_texts);
    s.ime_compose(I);
    assert!(!paragraph_texts(&mut s)[0].contains(&format!("{A}{I}")), "the first paragraph has no 「あい」");
}

/// L03: a cell of a sheet, another cell is clicked.
fn l03_xlsx_cell_then_cell() {
    use crate::xlsx::scenarios::SheetSteps;
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 900.);
    s.click_cell("K20");
    s.ime_compose(A);
    s.click_cell("K22");
    assert!(!composing(&mut s), "the composition ended with the click");
    assert_eq!(s.shown("K20"), A, "the cell holds 「あ」 once");
    late_commit_is_ignored(&mut s, "cell then cell", |s| {
        use crate::xlsx::scenarios::SheetSteps;
        vec![s.shown("K20"), s.shown("K22")]
    });
    s.ime_compose(I);
    assert_eq!(s.shown("K20"), A, "what is composed next is not put in the first cell");
}

/// L04: the formula bar, another cell is clicked.
fn l04_xlsx_bar_then_cell() {
    use crate::xlsx::scenarios::SheetSteps;
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 900.);
    s.click_cell("K20");
    s.click((600.0, 123.0));
    s.ime_compose(A);
    s.click_cell("K22");
    assert!(!composing(&mut s), "the composition ended with the click");
    assert_eq!(s.shown("K20"), A, "the cell of the bar holds 「あ」 once");
    late_commit_is_ignored(&mut s, "formula bar then cell", |s| {
        use crate::xlsx::scenarios::SheetSteps;
        vec![s.shown("K20"), s.shown("K22")]
    });
}

/// L05: a slide's shape: 「あ」 composing in its text, a click outside any text.
fn l05_pptx_shape_then_click() {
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
    assert!(composing(&mut s), "setup: composing in the shape");
    s.click((5.0, 880.0));
    assert!(!composing(&mut s), "the composition ended with the click");
    fn texts(s: &mut Scenario) -> Vec<String> {
        s.with(|e, _| e.slide().shapes.iter().filter_map(|sh| sh.text_body().map(|b| b.paragraphs.iter().map(|p| p.text()).collect::<String>())).collect())
    }
    assert!(texts(&mut s).iter().any(|t| t == A), "the shape holds 「あ」 once: {:?} ({id:?})", texts(&mut s));
    late_commit_is_ignored(&mut s, "shape then click", texts);
}

/// L06: a key press ends the memory: the same text typed afterwards is typed (the memory is for the one commit that comes with the click, not a time).
fn l06_key_press() {
    use crate::xlsx::scenarios::SheetSteps;
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 900.);
    s.click_cell("K20");
    s.ime_compose(A);
    s.click_cell("K22");
    assert_eq!(remembered(&mut s).as_deref(), Some(A));
    s.key("right");
    assert_eq!(remembered(&mut s), None, "a key press ends the memory");
}

/// L07: a new composition ends the memory.
fn l07_new_composition() {
    use crate::xlsx::scenarios::SheetSteps;
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 900.);
    s.click_cell("K20");
    s.ime_compose(A);
    s.click_cell("K22");
    assert_eq!(remembered(&mut s).as_deref(), Some(A));
    s.ime_compose(I);
    assert_eq!(remembered(&mut s), None, "a new composition ends the memory");
}
