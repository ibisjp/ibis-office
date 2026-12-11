// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0141: which shapes of the document are selected is the shell's `shape_edit.selection` (the one state of the three screens), the shapes named by where they are anchored
//! (`FlowPos::as_shape_id`). The first is the primary: what the handles are drawn on and what the keys, menus and panels act on. This file is the only place of the document
//! screen that writes it; everything else reads it through `shape_is_selected` / `selected_flow_shapes` / `primary_selected_shape` (`all_selected_shapes` for the frames).

use ibis_doc_model::FlowPos;

use crate::ext::*;
use crate::shell::editor::BaseEditor;

#[ibis_office_macros::editor_ext(ShapeSelection)]
impl BaseEditor {
    /// A shape is selected (the white handles; a shape whose text is edited has `box_edit` and none here).
    pub fn shape_is_selected(&self) -> bool {
        !self.shape_edit.selection.is_empty()
    }

    /// The selected shapes, the primary first.
    pub(crate) fn selected_flow_shapes(&self) -> Vec<FlowPos> {
        self.shape_edit.selection.iter().filter_map(|&id| FlowPos::from_shape_id(id)).collect()
    }

    /// The primary of the selection, named when it was selected.
    pub(crate) fn primary_selected_shape(&self) -> Option<FlowPos> {
        self.shape_edit.selection.first().and_then(|&id| FlowPos::from_shape_id(id))
    }

    /// The only write of the selection: `shapes` (the primary first, a place once).
    pub(crate) fn select_flow_shapes(&mut self, shapes: &[FlowPos]) {
        let mut ids: Vec<ibis_doc_model::ShapeId> = Vec::new();
        for s in shapes {
            let id = s.as_shape_id();
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        self.shape_edit.selection = ids;
        let named_on = self.presentation().flow.clone();
        if let Some(state) = self.doc_state_mut() {
            state.shapes_named_on = named_on;
        }
    }

    /// Nothing is selected.
    pub(crate) fn clear_shape_selection(&mut self) {
        self.select_flow_shapes(&[]);
    }

    /// `primary` is the selected shape, and `rest` stay selected with it.
    pub(crate) fn select_shape(&mut self, primary: FlowPos, rest: &[FlowPos]) {
        let mut all = vec![primary];
        all.extend_from_slice(rest);
        self.select_flow_shapes(&all);
    }

    /// The shape the caret stands on selected (a picture or shape just inserted or chosen elsewhere), with the ones selected so far; nothing when the caret is not on one.
    pub(crate) fn select_shape_at_caret(&mut self) {
        let keep = self.selected_flow_shapes();
        let primary = keep.first().copied().or_else(|| self.caret_shape());
        match primary {
            Some(p) => self.select_shape(p, &keep),
            None => self.clear_shape_selection(),
        }
    }

    /// The shape the caret is on or just after (the selected one while the selection is not made yet).
    pub(crate) fn caret_shape(&self) -> Option<FlowPos> {
        self.text_box_at_caret().map(|i| i.at).or_else(|| {
            let (start, _) = self.ordered_selection()?;
            self.floating_text_box_frame_of(start)
                .map(|_| start)
                .or_else(|| (start.offset > 0).then(|| FlowPos::new(start.para, start.offset - 1)).filter(|&prev| self.floating_text_box_frame_of(prev).is_some()))
        })
    }

    /// The document changed under the selection (text or a shape put before it, a deletion, an undo, a split): each selected shape is named where it is
    /// in `new`, found by what it is in `old` (the document it was named in: `State::shapes_named_on`; a shape by its id; a picture or another object only when it is still the same thing at the same place). A
    /// name that finds nothing is dropped, so the handles drawn and what the keys act on stay one shape, never another shape or text (K0141 T23-T26).
    pub(crate) fn follow_selected_shapes(&mut self, old: &ibis_doc_model::FlowDocument, new: &ibis_doc_model::FlowDocument) {
        use ibis_doc_model::flow_command::all_paragraphs_everywhere;
        use ibis_doc_model::{FlowParagraph, FlowRunKind};
        fn run_at(p: &FlowParagraph, offset: usize) -> Option<&FlowRunKind> {
            let mut at = 0;
            for r in &p.runs {
                if at == offset && !matches!(r.kind, FlowRunKind::Text(_)) {
                    return Some(&r.kind);
                }
                at += r.len();
                if at > offset {
                    return None;
                }
            }
            None
        }
        let old_paras = all_paragraphs_everywhere(old);
        let new_paras = all_paragraphs_everywhere(new);
        fn find<'a>(id: u32, paras: &[&'a FlowParagraph]) -> Option<&'a FlowParagraph> {
            paras.iter().find(|p| p.id == id).copied()
        }
        let mut kept = Vec::new();
        for at in self.selected_flow_shapes() {
            let same_place = find(at.para, &new_paras).and_then(|p| run_at(p, at.offset));
            // Named after the change (a shape just put in, selected before the pages were laid out again): it is where it was named.
            let Some(was) = find(at.para, &old_paras).and_then(|p| run_at(p, at.offset)) else {
                kept.extend(same_place.map(|_| at));
                continue;
            };
            let followed = match was {
                FlowRunKind::Shape(shape) => {
                    if matches!(same_place, Some(FlowRunKind::Shape(s)) if s.id == shape.id) {
                        Some(at)
                    } else {
                        new_paras.iter().find_map(|p| {
                            let mut offset = 0;
                            for r in &p.runs {
                                if matches!(&r.kind, FlowRunKind::Shape(s) if s.id == shape.id) {
                                    return Some(FlowPos::new(p.id, offset));
                                }
                                offset += r.len();
                            }
                            None
                        })
                    }
                }
                FlowRunKind::Picture { media, .. } => {
                    matches!(same_place, Some(FlowRunKind::Picture { media: m, .. }) if m == media).then_some(at)
                }
                FlowRunKind::PictureControl { media, .. } => {
                    matches!(same_place, Some(FlowRunKind::PictureControl { media: m, .. }) if m == media).then_some(at)
                }
                other => (same_place == Some(other)).then_some(at),
            };
            kept.extend(followed);
        }
        self.select_flow_shapes(&kept);
    }
}
