// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0321: a change the writer does not write is told apart from a failure of the save, by the kind of the error and not by its words, whichever way the bytes are made; and
//! undoing is named as the way out only where it is one.

use std::path::Path;
use std::sync::Arc;

use ibis_doc_model::Presentation;
use ibis_doc_service::save_bytes::{self, SaveError, SaveRequest};
use ibis_formats::save_format::SaveFacts;
use ibis_formats::{Kind, Opened};

fn opened(name: &str) -> Opened {
    ibis_formats::open(std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing").join(name)).unwrap()).unwrap()
}

/// The error of `model` saved under `name`.
fn error_of(opened: &Opened, model: &Presentation, name: &str) -> SaveError {
    let request = SaveRequest { model, source: Some(&opened.source), name, facts: SaveFacts::of(model, None), sheet: 0, copy: false };
    match save_bytes::bytes(&request) {
        Ok(_) => panic!("{name}: saved"),
        Err(error) => error,
    }
}

/// The document's default paragraph style taken out: the writer deletes no style.
fn without_a_style(model: &Presentation) -> Presentation {
    let mut model = model.clone();
    let styles = Arc::make_mut(&mut Arc::make_mut(model.flow.as_mut().unwrap()).styles);
    let id = styles.default_paragraph.clone().unwrap();
    assert!(styles.styles.remove(&id).is_some());
    model
}

#[test]
fn a_refused_change_says_that_undoing_it_lets_the_file_be_saved() {
    let document = opened("docx-report.docx");
    let no_style = without_a_style(&document.presentation);

    let book = ibis_formats::open(ibis_formats::blank_file(Kind::Workbook).unwrap()).unwrap();
    // A name the sheet did not get by the command that renames one.
    let mut other_name = book.presentation.clone();
    Arc::make_mut(other_name.workbook.as_mut().unwrap()).sheets[0].name = "Other".into();

    let deck = opened("pptx-chart-inserted-by-powerpoint.pptx");
    let mut other_chart = deck.presentation.clone();
    let chart = other_chart.slides.iter_mut().flat_map(|s| &mut s.shapes).find_map(|s| match &mut s.kind {
        ibis_doc_model::ShapeKind::Chart(chart) => Some(chart),
        _ => None,
    });
    let title = chart.unwrap().title.as_mut().expect("the sample's chart has a title");
    title.style.font = Some("NonexistentTestFont".into());
    title.style.font_source = ibis_doc_model::ChartFontSource::Direct;

    for (opened, model, names) in [(&document, &no_style, ["a.docx", "a.dotx"]), (&book, &other_name, ["a.xlsx", "a.xltx"]), (&deck, &other_chart, ["a.pptx", "a.ppsx"])] {
        for name in names {
            let error = error_of(opened, model, name);
            let said = error.to_string();
            let SaveError::Change { why, undo: true } = error else { panic!("{name}: {error:?}") };
            assert!(why.ends_with("まだ保存できません"), "{name}: {why}");
            // What the server and the command line say: the writer's words and nothing else, as before (programs tell the errors by them).
            assert_eq!(said, why, "{name}");
        }
        assert!(matches!(save_bytes::package(&opened.source, model), Err(SaveError::Change { undo: true, .. })));
        // Undone, it is saved: what the words promise.
        assert!(save_bytes::package(&opened.source, &opened.presentation).is_ok());
    }
}

/// What a Markdown document is refused for may have been in it when it was opened: undoing is not promised.
#[test]
fn a_document_of_another_format_is_not_told_to_undo() {
    let markdown = ibis_formats::markdown::open_markdown_with_base_dir(b"# Title\n\nText\n".to_vec(), None).unwrap();
    let error = error_of(&markdown, &without_a_style(&markdown.presentation), "a.docx");
    assert!(matches!(error, SaveError::Change { undo: false, .. }), "{error:?}");
}

/// A failure is not a change to undo.
#[test]
fn a_failure_is_not_a_refused_change() {
    let document = opened("docx-report.docx");
    let error = save_bytes::of_writer(&ibis_formats::Error::new("the zip is broken"), &document.source, &document.presentation);
    assert!(matches!(&error, SaveError::Failed(why) if why == "the zip is broken"), "{error:?}");
    assert_eq!(error.to_string(), "the zip is broken");
}
