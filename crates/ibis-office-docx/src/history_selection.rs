// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Undo and Redo bring back what was selected, as Word does (K0376; Word 16.0.20625 through COM, 27 operations, 2026-12-24): Undo the selection from before the edit, wherever the caret has gone since,
//! the formatting's edits too; Redo the caret from after it. An edit in a header undone from the body leaves the caret in the body.
//! Of a selection of several ranges, all come back (`test/fixtures/k0376/ranges.tsv`: two ranges made bold, deleted or typed over, undone and done again).
//!
//! Redo of a paragraph mark: the caret is after it, at the start of the second paragraph, as Word has it with the keys pressed by hand (measured: 1234, Enter after the 2, Undo, Redo, X gives 12 / X34). Word driven
//! through COM had it before the mark (E1), and so too for a line pasted inside a paragraph (C1) and over a selection (D2): these two were not measured by hand, and have the caret after them here like every other edit.

use std::collections::BTreeMap;

use ibis_doc_model::{FlowPos, flow_command};

use crate::ext::*;
use crate::shell::editor::BaseEditor;
use gpui_kit::Context;

/// What was selected.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Selected {
    /// The selection's fixed end.
    anchor: FlowPos,
    caret: FlowPos,
    /// The other ranges of a selection of several (DOCX-EDIT-004).
    extras: Vec<(FlowPos, FlowPos)>,
}

struct StepSelection {
    before: Option<Selected>,
    after: Option<Selected>,
    undone: bool,
}

/// The selections of the steps this window made, by the number of steps the document had after each (`Document::undo_len`).
#[derive(Default)]
pub(crate) struct HistorySelections {
    steps: BTreeMap<usize, StepSelection>,
    /// The step whose edit is done, and the caret not yet known to be put after it.
    pending: Option<usize>,
}

impl HistorySelections {
    /// An edit made the history `len` steps long, from `from`; `selected` was selected before it, and the oldest step that is kept is `oldest`. (An edit joined to the last step keeps that step's.)
    fn edited(&mut self, selected: Option<Selected>, from: usize, len: usize, oldest: usize) {
        if len > from {
            let _ = self.steps.split_off(&len);
            self.steps.insert(len, StepSelection { before: selected, after: None, undone: false });
            self.steps = self.steps.split_off(&oldest);
        }
        self.pending = Some(len);
    }

    fn settle(&mut self, selected: Option<Selected>) {
        if let Some(step) = self.pending.take().and_then(|at| self.steps.get_mut(&at)) {
            step.after = selected;
        }
    }

    /// The history is `len` steps long after an Undo or a Redo: what is to be selected. `None`: a step this window knows nothing of.
    fn stepped(&mut self, len: usize) -> Option<Selected> {
        if self.steps.get(&(len + 1)).is_some_and(|s| !s.undone) {
            // (Steps after it that are not undone were joined to it: they are gone.)
            self.steps.retain(|&at, s| at <= len + 1 || s.undone);
            let step = self.steps.get_mut(&(len + 1))?;
            step.undone = true;
            return step.before.clone();
        }
        let step = self.steps.get_mut(&len).filter(|s| s.undone)?;
        step.undone = false;
        step.after.clone()
    }
}

#[ibis_office_macros::editor_ext(HistorySelection)]
impl BaseEditor {
    /// The text selected now; `None` with a shape selected, or no caret.
    pub(crate) fn history_selected(&self) -> Option<Selected> {
        let (anchor, caret) = self.text_selection().filter(|_| self.selected_flow_shapes().is_empty())?;
        Some(Selected { anchor, caret, extras: self.doc_state().map(|s| s.extra_selections.clone()).unwrap_or_default() })
    }

    /// The caret is where the last edit put it: called before the next edit, and as the window is drawn.
    pub(crate) fn note_history_after(&mut self) {
        let selected = self.history_selected();
        if let Some(state) = self.doc_state_mut() {
            state.history.settle(selected);
        }
    }

    /// An edit was made with `selected` before it, on a history of `from` steps.
    pub(crate) fn note_history_before(&mut self, selected: Option<Selected>, from: usize) {
        let (len, kept) = (self.document.undo_len(), self.document.undo_steps());
        if let Some(state) = self.doc_state_mut() {
            state.history.edited(selected, from, len, len.saturating_sub(kept));
        }
    }

    /// After an Undo or a Redo. A step made by something else than an edit of this window's text: the end of the text it changed, or the caret stays.
    pub(crate) fn select_after_history(&mut self, cx: &mut Context<Self>) {
        self.note_history_after();
        let len = self.document.undo_len();
        let before = self.doc_state().and_then(|s| s.laid_out.clone());
        let caret = self.doc_state().and_then(|s| s.caret);
        let kept = self.doc_state_mut().and_then(|s| s.history.stepped(len));
        let target = kept.or_else(|| {
            let end = flow_command::changed_text_end(before.as_deref()?, self.flow()?, caret.map(|c| c.para))?;
            Some(Selected { anchor: end, caret: end, extras: Vec::new() })
        });
        self.relayout_if_changed();
        let Some(Selected { anchor, caret: caret_to, extras }) = target else { return };
        if self.text_editing().is_some() || !self.selected_flow_shapes().is_empty() {
            return;
        }
        let Some(doc) = self.flow() else { return };
        let valid = |pos: FlowPos| flow_command::paragraph(doc, pos.para).map(|p| FlowPos::new(pos.para, pos.offset.min(p.len())));
        let in_body = |pos: FlowPos| flow_command::all_paragraphs(doc).iter().any(|p| p.id == pos.para);
        let (Some(anchor), Some(caret_to)) = (valid(anchor), valid(caret_to)) else { return };
        if caret.is_some_and(in_body) && !in_body(caret_to) {
            return;
        }
        let extras = extras.into_iter().filter_map(|(a, b)| Some((valid(a)?, valid(b)?))).filter(|(a, b)| a != b).collect();
        self.set_caret(anchor, false, cx);
        if caret_to != anchor {
            self.set_caret(caret_to, true, cx);
        }
        if let Some(state) = self.doc_state_mut() {
            state.extra_selections = extras;
        }
        // Undone while a text is composed (#383 T12): it is laid out where the caret is now.
        self.sync_ime_layout(false, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(n: usize) -> Option<Selected> {
        Some(Selected { anchor: FlowPos::new(1, n), caret: FlowPos::new(1, n), extras: Vec::new() })
    }

    #[test]
    fn a_step_undone_and_redone_gives_its_two_selections() {
        let mut h = HistorySelections::default();
        h.edited(at(0), 0, 1, 0);
        h.settle(at(1));
        h.edited(at(5), 1, 2, 0);
        h.settle(at(6));
        assert_eq!((h.stepped(1), h.stepped(0)), (at(5), at(0)));
        assert_eq!((h.stepped(1), h.stepped(2)), (at(1), at(6)));
        // Undone, and another edit made: the old step is forgotten.
        assert_eq!(h.stepped(1), at(5));
        h.edited(at(2), 1, 2, 0);
        h.settle(at(3));
        assert_eq!((h.stepped(1), h.stepped(2)), (at(2), at(3)));
    }

    #[test]
    fn steps_joined_or_let_go_are_not_mistaken() {
        let mut h = HistorySelections::default();
        for n in 0..3 {
            h.edited(at(n), n, n + 1, 0);
            h.settle(at(n + 10));
        }
        // Steps 2 and 3 became one (`merge_undo_since`): Undo, and the Redo is a Redo.
        assert_eq!(h.stepped(1), at(1));
        assert_eq!(h.stepped(2), at(11));
        // A step of another window: nothing is known.
        assert_eq!(h.stepped(3), None);
    }
}
