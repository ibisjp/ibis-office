// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The values of a presentation that the sidebar panes show and change (K0148 item 17, `shell/chrome/binding.rs`): each is declared once with how it is read and how a change is made (one step of the
//! history). A pane reads and writes through these (`DOCUMENT_PROPERTIES.get(editor)`, `.set(editor, value, cx)`), and does not edit the document itself (`tests/binding_item17_rule.rs`, R21).
use crate::shell::chrome::binding::{DocumentAction, DocumentValue, DocumentValueAt};
use ibis_doc_model::{Command, DocProperties, EmbeddedFont, ShapeId, ShowProperties, Slide, SlideId, TextBody, Transition};

/// The document's properties (title, author, subject, keywords, the custom ones…): the 文書のプロパティ pane.
pub static DOCUMENT_PROPERTIES: DocumentValue<DocProperties> = DocumentValue::new(
    |editor| editor.presentation().properties.clone(),
    |editor, properties, cx| editor.run(vec![Command::SetDocumentProperties { properties }], cx),
);

/// The fonts embedded in the file (「フォントをファイルに埋め込む」 of the same pane).
pub static EMBEDDED_FONTS: DocumentValue<Vec<EmbeddedFont>> = DocumentValue::new(
    |editor| editor.presentation().fonts.clone(),
    |editor, fonts, cx| editor.run(vec![Command::SetEmbeddedFonts { fonts }], cx),
);

/// Whether a shape is decorative (the screen reader leaves it out): the アクセシビリティ pane marks it, the 読み上げ順序 pane toggles it. The key is the slide and the shape.
pub static SHAPE_DECORATIVE: DocumentValueAt<(SlideId, ShapeId), bool> = DocumentValueAt::new(
    |editor, (slide, shape)| editor.presentation().slide(*slide).is_some_and(|s| s.decorative_shapes.contains(shape)),
    |editor, (slide, shape), decorative, cx| editor.run(vec![Command::SetShapeDecorative { slide: *slide, shape: *shape, decorative }], cx),
);

/// A slide put in place of the one it was (the 互換性 pane's mending of a shape's effects, text warp or geometry, the 検査 pane's showing of hidden slides).
pub static REPLACE_SLIDE: DocumentAction<Slide> = DocumentAction::new(|editor, slide, cx| editor.run(vec![Command::SetSlide { slide }], cx));

/// Shapes taken out of a slide with what is attached to them (the 互換性 pane's mending by removing the shape).
pub static DELETE_SHAPES: DocumentAction<(SlideId, Vec<ShapeId>)> = DocumentAction::new(|editor, (slide, shapes), cx| editor.run(vec![Command::DeleteShape { slide, shapes, with_attached: true }], cx));

/// The colours of a shape's text, cells or line made strong enough against what is behind them (the アクセシビリティ チェック pane's mending of the contrast, #417): the command the pane worked out, one step.
pub static FIX_CONTRAST: DocumentAction<Command> = DocumentAction::new(|editor, command, cx| editor.execute(vec![command], cx));

/// Shapes of a slide put in a new order at once (the 読み上げ順序 pane's 自動整列): the shapes and the place each goes to, in one step.
pub static REORDER_SHAPES: DocumentAction<(SlideId, Vec<(ShapeId, usize)>)> =
    DocumentAction::new(|editor, (slide, moves), cx| editor.run(moves.into_iter().map(|(shape, index)| Command::MoveShape { slide, shape, index }).collect(), cx));

/// How the slide show runs (the スライド ショー pane: narration, timings, looping, the pen…).
pub static SHOW_PROPERTIES: DocumentValue<ShowProperties> = DocumentValue::new(
    |editor| editor.presentation().show_properties.clone(),
    |editor, properties, cx| editor.run(vec![Command::SetShowProperties { properties }], cx),
);

/// A slide's transition (the 画面切り替えのタイミング pane): the key is the slide.
pub static SLIDE_TRANSITION: DocumentValueAt<SlideId, Option<Transition>> = DocumentValueAt::new(
    |editor, slide| editor.presentation().slide(*slide).and_then(|s| s.transition.clone()),
    |editor, slide, transition, cx| editor.run(vec![Command::SetTransition { slide: *slide, transition }], cx),
);

/// The text of a shape (the 数式 pane puts a formula in the line of the selected shape's text): `None` for a shape with no text.
pub static SHAPE_TEXT_BODY: DocumentValueAt<(SlideId, ShapeId), Option<TextBody>> = DocumentValueAt::new(
    |editor, (slide, shape)| editor.presentation().slide(*slide).and_then(|s| s.shape(*shape)).and_then(|s| s.text_body().cloned()),
    |editor, (slide, shape), body, cx| {
        if let Some(body) = body {
            editor.run(vec![Command::SetTextBody { slide: *slide, shape: *shape, body }], cx);
        }
    },
);

/// The 検査 pane's removing of what a file should not carry, each in one step: the comments of these slides…
pub static CLEAR_COMMENTS: DocumentAction<Vec<SlideId>> =
    DocumentAction::new(|editor, slides, cx| editor.run(slides.into_iter().map(|slide| Command::SetComments { slide, comments: Vec::new() }).collect(), cx));

/// …the notes of these slides…
pub static CLEAR_NOTES: DocumentAction<Vec<SlideId>> =
    DocumentAction::new(|editor, slides, cx| editor.run(slides.into_iter().map(|slide| Command::SetNotes { slide, notes: String::new() }).collect(), cx));

/// …these slides themselves (the hidden ones)…
pub static DELETE_SLIDES: DocumentAction<Vec<SlideId>> = DocumentAction::new(|editor, slides, cx| editor.run(slides.into_iter().map(|slide| Command::DeleteSlide { slide }).collect(), cx));

/// …these slides put in place of the ones they were (all shown again when every slide was hidden)…
pub static REPLACE_SLIDES: DocumentAction<Vec<Slide>> = DocumentAction::new(|editor, slides, cx| editor.run(slides.into_iter().map(|slide| Command::SetSlide { slide }).collect(), cx));

/// …and these shapes, of any slides (the ones off the slide).
pub static DELETE_SHAPES_ON_SLIDES: DocumentAction<Vec<(SlideId, ShapeId)>> = DocumentAction::new(|editor, shapes, cx| {
    editor.run(shapes.into_iter().map(|(slide, shape)| Command::DeleteShape { slide, shapes: vec![shape], with_attached: true }).collect(), cx)
});
