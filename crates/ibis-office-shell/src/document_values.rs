// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The values of a presentation that the sidebar panes of the shell (the ones every format shares: the slide size, the selection, the chart) show and change (K0148 item 17, `chrome/binding.rs`): each is
//! declared once with how it is read and how a change is made. A pane reads and writes through these and does not edit the document itself (`tests/binding_item17_rule.rs`, R21).
use crate::chrome::binding::{DocumentValue, DocumentValueAt};
use ibis_doc_model::{Command, ShapeId, ShapeKind, SlideId};

/// The number the first slide has (the スライドのサイズ pane).
pub static FIRST_SLIDE_NUMBER: DocumentValue<usize> = DocumentValue::new(
    |editor| editor.presentation().first_slide_number,
    |editor, number, cx| editor.run(vec![Command::SetFirstSlideNumber { number }], cx),
);

/// Where a shape is in its slide's order (the 選択 pane's list, the 読み上げ順序 pane: the order the shapes are read in and stacked in): the key is the slide and the shape.
pub static SHAPE_POSITION: DocumentValueAt<(SlideId, ShapeId), Option<usize>> = DocumentValueAt::new(
    |editor, (slide, shape)| editor.presentation().slide(*slide).and_then(|s| s.shape_index(*shape)),
    |editor, (slide, shape), index, cx| {
        if let Some(index) = index {
            editor.run(vec![Command::MoveShape { slide: *slide, shape: *shape, index }], cx);
        }
    },
);

/// What a shape is (an auto shape, a picture, a chart…): the グラフ pane changes a chart's data or kind through it.
pub static SHAPE_KIND: DocumentValueAt<(SlideId, ShapeId), Option<ShapeKind>> = DocumentValueAt::new(
    |editor, (slide, shape)| editor.presentation().slide(*slide).and_then(|s| s.shape(*shape)).map(|s| s.kind.clone()),
    |editor, (slide, shape), kind, cx| {
        if let Some(kind) = kind {
            editor.run(vec![Command::SetShapeKind { slide: *slide, shape: *shape, kind: Box::new(kind) }], cx);
        }
    },
);

/// Whether a shape is hidden (the 選択 pane's eye).
pub static SHAPE_HIDDEN: DocumentValueAt<(SlideId, ShapeId), bool> = DocumentValueAt::new(
    |editor, (slide, shape)| editor.presentation().slide(*slide).is_some_and(|s| s.hidden_shapes.contains(shape)),
    |editor, (slide, shape), hidden, cx| editor.run(vec![Command::SetShapeHidden { slide: *slide, shape: *shape, hidden }], cx),
);

/// The name of a shape (the 選択 pane's rename); `None` while it has none of its own.
pub static SHAPE_NAME: DocumentValueAt<(SlideId, ShapeId), Option<String>> = DocumentValueAt::new(
    |editor, (slide, shape)| editor.presentation().slide(*slide).and_then(|s| s.shape_names.get(shape).cloned()),
    |editor, (slide, shape), name, cx| {
        if let Some(name) = name {
            editor.run(vec![Command::SetShapeName { slide: *slide, shape: *shape, name }], cx);
        }
    },
);
