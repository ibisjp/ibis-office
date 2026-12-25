// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Undo and Redo while a cell (or a note) is being typed into: they step through what was typed since the edit began and stay in the cell. The workbook's own history is not
//! touched until the entry is finished (K0377: an Undo in the middle of an entry took back an earlier step of the sheet under it, or did nothing in a new workbook).
//!
//! A step is Excel's (16.0.20625, 56 cases, 2026-12-24: tasks/doc/requests/K0377-excel-undo-while-typing.md): all that is typed on end, with what Backspace takes away and what an input method puts in. Moving
//! the caret ends it, and a paste is a step of its own. With no step left nothing happens: the cell stays open and the cells entered before stay as they are.
//! Not measured, and taken the same way: Delete and a line break are typing; a font change, a cell pointed at and a name chosen from the list are steps of their own.
use ibis_doc_model::CellRun;

use super::cell_edit::CellEdit;
use crate::ext::*;
use crate::shell::editor::BaseEditor;
use gpui_kit::*;

/// The most steps kept (each holds the entry's text, 32,767 letters at most).
const KEPT: usize = 100;

/// The text of the edit at one moment.
#[derive(Clone, Debug)]
struct Moment {
    text: String,
    runs: Option<Vec<CellRun>>,
    caret: usize,
    anchor: Option<usize>,
}

/// What a change is: what is typed (and erased, and composed) goes on with the step of what was typed just before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Typed,
    Other,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct EditHistory {
    undo: Vec<Moment>,
    redo: Vec<Moment>,
    /// Where the caret was after what was typed last, while the caret has not been moved: what is typed there is the same step.
    typed_to: Option<usize>,
}

impl CellEdit {
    fn moment(&self) -> Moment {
        Moment { text: self.text.clone(), runs: self.runs.clone(), caret: self.caret, anchor: self.anchor }
    }

    fn is_at(&self, m: &Moment) -> bool {
        self.text == m.text && self.runs == m.runs
    }

    /// Before the text or its fonts change by `change`: keep what they are, unless the change goes on with the last step.
    pub(crate) fn before_change(&mut self, change: Change) {
        self.history.redo.clear();
        // What an input method changes in the text it composes was kept when the composition began.
        let goes_on = change == Change::Typed && (self.marked.is_some() || (self.selection().is_none() && self.history.typed_to == Some(self.caret)));
        if !goes_on {
            let now = self.moment();
            self.history.undo.push(now);
            if self.history.undo.len() > KEPT {
                self.history.undo.remove(0);
            }
        }
        self.history.typed_to = None;
    }

    /// After a change of `change`: what is typed at the caret goes on with what was typed.
    pub(crate) fn after_change(&mut self, change: Change) {
        self.history.typed_to = (change == Change::Typed).then_some(self.caret);
    }

    /// The caret is moved, or text selected: what is typed next is a new step, also back at the same place.
    pub(crate) fn end_typing(&mut self) {
        self.history.typed_to = None;
    }

    fn can_step(&self, back: bool) -> bool {
        let steps = if back { &self.history.undo } else { &self.history.redo };
        steps.iter().any(|m| !self.is_at(m))
    }

    /// One step back (or on again). False when there is none.
    pub(crate) fn step_history(&mut self, back: bool) -> bool {
        self.history.typed_to = None;
        let now = self.moment();
        loop {
            let to = if back { self.history.undo.pop() } else { self.history.redo.pop() };
            let Some(to) = to else { return false };
            // A composition given up leaves the text as it was: not a step.
            if self.is_at(&to) {
                continue;
            }
            if back { self.history.redo.push(now) } else { self.history.undo.push(now) }
            self.text = to.text;
            self.runs = to.runs;
            self.caret = to.caret;
            self.anchor = to.anchor;
            self.pointed = None;
            self.pending = None;
            self.line_nav.set(Default::default());
            return true;
        }
    }
}

#[ibis_office_macros::editor_ext(CellEditHistory)]
impl BaseEditor {
    /// Whether Undo and Redo have a step in the text being typed into a cell; `None`: nothing is being typed.
    pub(crate) fn cell_edit_history(&self) -> Option<(bool, bool)> {
        self.cell_edit().map(|e| (e.can_step(true), e.can_step(false)))
    }

    /// Undo (`back`) or Redo while a cell is being typed into. True when it was the entry's (also with no step left: the sheet is not changed under an open entry).
    pub(crate) fn step_cell_edit_history(&mut self, back: bool, cx: &mut Context<Self>) -> bool {
        let Some(edit) = self.cell_edit_mut() else { return false };
        // The text being composed is taken in as it stands (as when the entry is finished), then stepped back over.
        let composed = edit.marked_text();
        edit.marked = None;
        edit.marked_clauses = Vec::new();
        edit.step_history(back);
        if composed.is_some() {
            self.end_ime_session(composed, cx);
        }
        cx.notify();
        true
    }
}
