// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Editing a shape's text in place, through the shell's text input
//! (`shell/input.rs`: typing and the Japanese input method reach
//! `FormatEditor`'s input hooks) and the keys. The caret and the selection
//! are positions in the shape's text (characters of `TextBody::text`,
//! paragraphs joined by `\n`); every change is a command, so formatting a
//! selection keeps the edit going. Text being composed is kept here and
//! shown in the shape, not put in the document, until it is committed.

use std::ops::Range;

use gpui_kit::*;
use ibis_doc_model::{Command, ShapeId, ShapeKind, TextBody};

use crate::editor::BaseEditor;
use crate::format::with_format;

/// The text edit in progress.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEditing {
    pub shape: ShapeId,
    /// Where the selection started, and the caret (its moving end).
    pub anchor: usize,
    pub caret: usize,
    /// Text the input method is composing, shown at the caret.
    pub marked: Option<String>,
    /// How the input method underlines each clause of `marked` (UTF-16 units of it; empty when the platform does not say).
    pub marked_clauses: Vec<ImeClause>,
    /// The shape was made by this edit: typing joins its undo step, and it
    /// goes if left empty (as PowerPoint drops an empty new text box).
    pub is_new: bool,
    /// The last change was typing, so more typing joins its undo step.
    pub typing: bool,
    /// The cell (row, column) of a table whose text is edited, instead of
    /// the shape's own text.
    pub cell: Option<(usize, usize)>,
    /// The other corner of the cells selected with it (Shift+click), for
    /// セルの結合.
    pub cell_anchor: Option<(usize, usize)>,
    /// The edit gave the shape an empty text body (its undo length right
    /// after). Left with no input at all, the body is taken back, so a mere
    /// click does not change the shape (and its undo history).
    pub added_body: Option<usize>,
}

impl TextEditing {
    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
}

/// The UTF-16 offset of each character position of `text`, and the end.
// limit-ok: sized by data already in memory (the input's own length), not by a number read from a file
fn utf16_offsets(text: &str) -> Vec<usize> {
    let mut out = Vec::with_capacity(text.len() + 1);
    let mut at = 0;
    for c in text.chars() {
        out.push(at);
        at += c.len_utf16();
    }
    out.push(at);
    out
}

fn to_char(offsets: &[usize], utf16: usize) -> usize {
    offsets.iter().position(|&o| o >= utf16).unwrap_or(offsets.len().saturating_sub(1))
}

static CARET_BLINK_VISIBLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Per-window caret blink state for shape text editing (PPTX / DOCX text box / VSDX / XLSX shape, #392 H1).
/// Keeps each window isolated and stops the 530 ms blink timer whenever the window is inactive or focus leaves the editor.
pub(crate) struct CaretBlinkState {
    pub(crate) visible: std::cell::Cell<bool>,
    pub(crate) generation: std::cell::Cell<u64>,
    pub(crate) running_shape: std::cell::Cell<Option<u64>>,
    pub(crate) watching_focus: std::cell::Cell<bool>,
    pub(crate) window_ever_active: std::cell::Cell<bool>,
}

impl Default for CaretBlinkState {
    fn default() -> Self {
        Self {
            visible: std::cell::Cell::new(true),
            generation: std::cell::Cell::new(0),
            running_shape: std::cell::Cell::new(None),
            watching_focus: std::cell::Cell::new(false),
            window_ever_active: std::cell::Cell::new(false),
        }
    }
}

pub fn caret_blink_visible() -> bool {
    CARET_BLINK_VISIBLE.load(std::sync::atomic::Ordering::Relaxed)
}

impl BaseEditor {
    /// Whether this editor window is active and owns keyboard focus for shape-text caret blinking (#392 H1).
    pub fn is_caret_blink_focused(&self, window: &Window) -> bool {
        let window_active = if window.is_window_active() {
            self.caret_blink.window_ever_active.set(true);
            true
        } else {
            // Headless Scenario's `TestWindow::is_active()` starts `false` until `simulate_window_active`
            // is called; on real OS builds (and once activated in a scenario), `!is_window_active()` stops blinking.
            cfg!(feature = "scenarios") && !self.caret_blink.window_ever_active.get()
        };
        window_active && self.focus_handle.is_focused(window)
    }

    /// Whether the shape-text caret should currently be painted in `window` (#392 H1).
    pub fn is_caret_blink_visible(&self, window: &Window) -> bool {
        self.is_caret_blink_focused(window) && self.caret_blink.visible.get()
    }

    /// Stop this window's shape-text caret blink timer without scheduling a redraw.
    pub fn stop_caret_blink(&self) {
        self.caret_blink.running_shape.set(None);
        self.caret_blink.generation.set(self.caret_blink.generation.get().wrapping_add(1));
        self.caret_blink.visible.set(true);
    }

    /// Reset the caret to solid-visible on a keystroke, click, or edit start.
    /// The next `sync_caret_blink(window, cx)` starts the 530 ms timer if the window is active and focused.
    pub fn restart_caret_blink(&self, _cx: &mut Context<Self>) {
        use std::sync::atomic::Ordering::Relaxed;
        self.caret_blink.visible.set(true);
        CARET_BLINK_VISIBLE.store(true, Relaxed);
        self.caret_blink.running_shape.set(None);
        self.caret_blink.generation.set(self.caret_blink.generation.get().wrapping_add(1));
    }

    /// Synchronize the per-window 530 ms caret blink timer with focus, window activation, and `text_editing()` (#392 H1).
    pub fn sync_caret_blink(&self, window: &mut Window, cx: &mut Context<Self>) {
        use std::sync::atomic::Ordering::Relaxed;
        if !self.caret_blink.watching_focus.replace(true) {
            let focus = self.focus_handle.clone();
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.caret_blink.window_ever_active.set(true);
                    if this.text_editing().is_some() && this.focus_handle.is_focused(window) {
                        this.restart_caret_blink(cx);
                        this.sync_caret_blink(window, cx);
                        cx.notify();
                    }
                } else {
                    let was_running = this.caret_blink.running_shape.get().is_some();
                    this.stop_caret_blink();
                    if was_running && this.text_editing().is_some() {
                        cx.notify();
                    }
                }
            })
            .detach();
            cx.on_focus(&focus, window, |this, window, cx| {
                if this.text_editing().is_some() && this.is_caret_blink_focused(window) {
                    this.restart_caret_blink(cx);
                    this.sync_caret_blink(window, cx);
                    cx.notify();
                }
            })
            .detach();
            cx.on_blur(&focus, window, |this, _window, cx| {
                let was_running = this.caret_blink.running_shape.get().is_some();
                this.stop_caret_blink();
                if was_running && this.text_editing().is_some() {
                    cx.notify();
                }
            })
            .detach();
        }

        let active_shape = if self.is_caret_blink_focused(window) {
            self.text_editing().map(|e| e.shape.0)
        } else {
            None
        };
        let Some(active_shape) = active_shape else {
            if self.caret_blink.running_shape.get().is_some() {
                self.stop_caret_blink();
            }
            return;
        };
        if self.caret_blink.running_shape.get() == Some(active_shape) {
            return;
        }
        self.caret_blink.visible.set(true);
        CARET_BLINK_VISIBLE.store(true, Relaxed);
        self.caret_blink.running_shape.set(Some(active_shape));
        let generation = self.caret_blink.generation.get().wrapping_add(1);
        self.caret_blink.generation.set(generation);
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(530)).await;
                let ok = this
                    .update_in(cx, |this, window, cx| {
                        if this.caret_blink.generation.get() != generation
                            || this.text_editing().is_none()
                            || !this.is_caret_blink_focused(window)
                        {
                            if this.caret_blink.generation.get() == generation {
                                this.caret_blink.running_shape.set(None);
                                this.caret_blink.visible.set(true);
                            }
                            return false;
                        }
                        let v = !this.caret_blink.visible.get();
                        this.caret_blink.visible.set(v);
                        CARET_BLINK_VISIBLE.store(v, Relaxed);
                        crate::frame_stats::count("blink_notify");
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !ok {
                    break;
                }
            }
        })
        .detach();
    }
    pub fn text_editing(&self) -> Option<&TextEditing> {
        self.shape_edit.edit.as_ref()
            .or_else(|| self.editing.as_ref().map(|e| &e.edit))
            .or_else(|| with_format!(self, box_text_edit(self)))
    }

    pub fn text_editing_mut(&mut self) -> Option<&mut TextEditing> {
        if self.uses_shape_edit() {
            return self.shape_edit.edit.as_mut();
        }
        if self.editing.is_some() {
            return self.editing.as_mut().map(|e| &mut e.edit);
        }
        with_format!(self, box_text_edit_mut(self))
    }

    /// The text body being edited: the shape's, or its table cell's.
    pub fn edited_body(&self) -> Option<&TextBody> {
        if with_format!(self, box_edit_active(self)) {
            return with_format!(self, box_edit_body(self));
        }
        let edit = self.text_editing()?;
        let shape = self.slide().shape(edit.shape)?;
        match (edit.cell, &shape.kind) {
            (Some((r, c)), ShapeKind::Table(table)) => table.rows.get(r)?.cells.get(c).map(|cell| &cell.text),
            (Some(_), _) => None,
            (None, _) => shape.text_body(),
        }
    }

    /// The text being edited.
    pub fn edited_text(&self) -> Option<String> {
        // A shape with no text body yet is edited as an empty text (the input method asks for its text and its places).
        self.edited_body().map(TextBody::text).or_else(|| self.text_editing().filter(|e| e.cell.is_none()).map(|_| String::new()))
    }

    /// `commands` on the edited shape's text as commands on the edited
    /// cell's when a table cell is edited (the others as they are).
    pub fn in_edited_cell(&self, commands: Vec<Command>) -> Vec<Command> {
        let Some(edit) = self.text_editing() else { return commands };
        let Some((row, column)) = edit.cell else { return commands };
        commands
            .into_iter()
            .map(|c| match &c {
                Command::ReplaceTextRange { shape, .. } | Command::SetCharacterFormat { shape, .. } | Command::SetParagraphFormat { shape, .. } | Command::SetTextBody { shape, .. }
                    if *shape == edit.shape =>
                {
                    Command::InCell { row, column, command: Box::new(c) }
                }
                _ => c,
            })
            .collect()
    }

    /// Tab (`forward`) or Shift+Tab in a table: edit the next (previous)
    /// cell that is not covered by another, with its text selected, as
    /// PowerPoint does; nothing past the table's ends.
    pub fn next_table_cell(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((shape, Some((row, column)))) = self.text_editing().map(|e| (e.shape, e.cell)) else { return };
        let Some(ShapeKind::Table(table)) = self.slide().shape(shape).map(|s| &s.kind) else { return };
        let cells: Vec<(usize, usize)> =
            table.rows.iter().enumerate().flat_map(|(r, row)| row.cells.iter().enumerate().filter(|(_, c)| !c.merged).map(move |(c, _)| (r, c))).collect();
        let Some(at) = cells.iter().position(|&c| c == (row, column)) else { return };
        let next = if forward { cells.get(at + 1) } else { at.checked_sub(1).and_then(|i| cells.get(i)) };
        let Some(&next) = next else {
            // Tab in the last cell: a row more, and the caret in its first cell (as PowerPoint).
            if forward && !self.slide().shape(shape).is_some_and(|s| matches!(&s.kind, ShapeKind::Table(t) if t.has_merges())) {
                let rows = match self.slide().shape(shape).map(|s| &s.kind) {
                    Some(ShapeKind::Table(t)) => t.rows.len(),
                    _ => return,
                };
                self.table_insert_row(true, window, cx);
                if self.slide().shape(shape).is_some_and(|s| matches!(&s.kind, ShapeKind::Table(t) if t.rows.len() == rows + 1)) {
                    self.begin_table_cell_edit(shape, (rows, 0), window, cx);
                    if let Some(e) = self.text_editing_mut() {
                        e.anchor = 0;
                    }
                }
            }
            return;
        };
        self.begin_table_cell_edit(shape, next, window, cx);
        if let Some(e) = self.text_editing_mut() {
            e.anchor = 0;
        }
        cx.notify();
    }

    /// Start editing the text of cell `cell` of table `shape`, with the
    /// caret at its end.
    pub fn begin_table_cell_edit(&mut self, shape: ShapeId, cell: (usize, usize), window: &mut Window, cx: &mut Context<Self>) {
        if self.text_editing().is_some_and(|e| e.shape == shape && e.cell == Some(cell)) {
            return;
        }
        self.end_text_edit(window, cx);
        let len = match self.slide().shape(shape).map(|s| &s.kind) {
            Some(ShapeKind::Table(t)) => t.rows.get(cell.0).and_then(|r| r.cells.get(cell.1)).map(|c| c.text.text().chars().count()),
            _ => None,
        };
        let Some(len) = len else { return };
        if self.uses_shape_edit() {
            self.shape_edit.edit = Some(TextEditing { shape, anchor: len, caret: len, marked: None, marked_clauses: Vec::new(), is_new: false, typing: false, cell: Some(cell), cell_anchor: None, added_body: None });
        }
        self.set_selection(vec![shape]);
        self.focus_handle.focus(window, cx);
        self.restart_caret_blink(cx);
        cx.notify();
    }

    /// Start editing the text of `shape` with the caret at its end (or
    /// selecting all of it).
    pub fn begin_text_edit(&mut self, shape: ShapeId, is_new: bool, select_all: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.text_editing().is_some_and(|e| e.shape == shape) {
            return;
        }
        self.end_text_edit(window, cx);
        crate::format::with_format!(self, text_edit_starting(self));
        let Ok(added_body) = self.give_text_body(shape) else { return };
        let Some(len) = self.slide().shape(shape).and_then(|s| s.text_body()).map(|b| b.text().chars().count()) else { return };
        let anchor = if select_all { 0 } else { len };
        if self.uses_shape_edit() {
            self.shape_edit.edit = Some(TextEditing { shape, anchor, caret: len, marked: None, marked_clauses: Vec::new(), is_new, typing: false, cell: None, cell_anchor: None, added_body });
        }
        self.set_selection(vec![shape]);
        self.focus_handle.focus(window, cx);
        self.restart_caret_blink(cx);
        cx.notify();
    }

    /// A shape with no text body yet (made by another program, pasted from one) gets an empty one to type into (`TextBody::in_a_shape`), on the sheet and the slide alike (the document's own shapes get
    /// it from `SetShapeText`). The undo step the body was added at, to `body_added_and_untouched`; `Err` where the edit was refused.
    pub fn give_text_body(&mut self, shape: ShapeId) -> Result<Option<usize>, ()> {
        let slide = self.current_slide;
        let Some(s) = self.slide().shape(shape) else { return Ok(None) };
        let ShapeKind::Auto(auto) = &s.kind else { return Ok(None) };
        if s.text_body().is_some() {
            return Ok(None);
        }
        let mut auto = auto.clone();
        auto.text = Some(crate::shape_items::centred_body());
        let kind = Box::new(ShapeKind::Auto(auto));
        if let Err(err) = self.document.execute(vec![Command::SetShapeKind { slide, shape, kind }]) {
            log::warn!("edit rejected: {err}");
            return Err(());
        }
        Ok(Some(self.document.undo_len()))
    }

    /// The body the first text typed into `shape`, one without a body, gives it: a document's shape has its text in the colour the file says (K0409, `SetShapeText`).
    fn body_typed_into(&self, shape: ShapeId) -> TextBody {
        let said = self.document.presentation().flow.as_ref().and_then(|d| d.empty_shape_text.get(&shape).copied());
        TextBody::in_a_shape_of(said)
    }

    /// Whether the body `give_text_body` added is still empty and nothing was done since: it is then taken back (`retract_last`, no redo step).
    pub fn body_added_and_untouched(&self, shape: ShapeId, added_body: Option<usize>) -> bool {
        added_body.is_some_and(|n| n == self.document.undo_len()) && self.slide().shape(shape).and_then(|s| s.text_body()).is_none_or(|b| b.text().trim().is_empty())
    }

    /// Take back the empty text body that a click gave a shape, when nothing
    /// was typed, and leave the text edit. A change of the shape other than
    /// its text (a fill, say) then sees the shape as it was, which the saved
    /// file can hold. Returns whether it did.
    pub fn drop_untouched_body(&mut self) -> bool {
        let untouched = self.text_editing().is_some_and(|e| {
            e.cell.is_none() && e.marked.is_none() && self.body_added_and_untouched(e.shape, e.added_body)
        });
        if !untouched || with_format!(self, box_edit_active(self)) || self.editing.is_some() {
            return false;
        }
        if self.uses_shape_edit() {
            self.shape_edit.pending_click = None;
            self.shape_edit.goal_x = None;
            self.shape_edit.edit = None;
        }
        self.document.retract_last();
        self.sync_selection();
        true
    }

    /// Finish editing (a new text box left empty goes).
    pub fn end_text_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Composed text not committed yet is put in first.
        if self.text_editing().is_some_and(|e| e.marked.is_some()) {
            // The input method's session ends with it: what it was composing is not carried on to the next place (#202).
            self.end_composing(cx);
        }
        if with_format!(self, box_edit_active(self)) {
            with_format!(self, box_edit_commit(self, window, cx));
            return;
        }
        if self.editing.is_some() {
            self.commit_edit(window, cx);
            return;
        }
        let edit = if self.uses_shape_edit() {
            self.shape_edit.pending_click = None;
            self.shape_edit.goal_x = None;
            self.shape_edit.edit.take()
        } else {
            None
        };
        let Some(edit) = edit else {
            return;
        };
        let empty = edit.cell.is_none() && self.slide().shape(edit.shape).and_then(|s| s.text_body()).is_none_or(|b| b.text().trim().is_empty());
        if edit.is_new && empty {
            self.document.retract_last();
            self.set_selection(Vec::new());
        } else if empty && self.body_added_and_untouched(edit.shape, edit.added_body) {
            // Nothing was typed: the body the edit added goes (no redo step).
            self.document.retract_last();
        }
        self.sync_selection();
        // A box of a chain: the text flows again (the box shows its own part while it is edited).
        self.reflow_chain_of(edit.shape, cx);
        cx.notify();
    }

    /// Apply a change of the edited text as a command; typing joins the
    /// last step while it goes on (and a new box's typing its insertion).
    fn edit_text(&mut self, command: Command, typing: bool, cx: &mut Context<Self>) -> bool {
        let Some(edit) = self.text_editing().cloned() else { return false };
        let join = edit.is_new || (typing && edit.typing);
        let command = self.in_edited_cell(vec![command]);
        let result = if join { self.document.amend_last(command) } else { self.document.execute(command) };
        if let Err(err) = result {
            log::warn!("edit rejected: {err}");
            return false;
        }
        if let Some(e) = self.text_editing_mut() {
            e.typing = typing;
            if !join {
                e.is_new = false;
            }
        }
        if edit.cell.is_none() {
            self.fit_shape_to_text(edit.shape);
        }
        if self.format_info().several_windows.as_ref().is_some_and(|w| w.follow_shape_edits) {
            self.sync_peers(cx);
        }
        self.restart_caret_blink(cx);
        cx.notify();
        true
    }

    fn edit_text_splice(&mut self, start: usize, remove: usize, insert: &str, typing: bool, cx: &mut Context<Self>) -> bool {
        if let Some(done) = with_format!(self, box_edit_splice(self, start, remove, insert, typing, cx)) {
            return done;
        }
        let Some(edit) = self.text_editing().cloned() else { return false };
        let command = Command::ReplaceTextRange { slide: self.current_slide, shape: edit.shape, at: start, remove, insert: insert.to_string() };
        self.edit_text(command, typing, cx)
    }

    /// Put `text` in place of the selection (or at the caret).
    pub fn shape_type_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.delete_chain_selection(true, cx);
        let Some(edit) = self.text_editing().cloned() else { return };
        let range = edit.range();
        if self.edit_text_splice(range.start, range.len(), text, true, cx) {
            let at = range.start + text.chars().count();
            if let Some(e) = self.text_editing_mut() {
                e.anchor = at;
                e.caret = at;
            }
            if self.pages_are_slides() {
                // A web address or a mail address finished by a space or Enter becomes a link (as PowerPoint's autoformat).
                if matches!(text, " " | "\n" | "\u{3000}") {
                    // 自動修正: a typo or a mark typed out (`teh`, `(c)`) is put right first (as PowerPoint's AutoCorrect).
                    let end = self.autocorrect_before(range.start, cx);
                    self.autolink_before(end, cx);
                }
                // "- " or "1. " at the start of a paragraph: a bulleted or numbered list (as PowerPoint's autoformat).
                if text == " " {
                    self.autolist_after_space(range.start, cx);
                }
            }
        }
        self.flow_edited_chain(cx);
    }

    /// A space typed at `space_at`, after a bullet mark (`-`, `*`, `•`) or a number (`1.`, `2)`) that is all
    /// of the paragraph before it: the mark taken away and the paragraph made a bulleted or numbered list.
    fn autolist_after_space(&mut self, space_at: usize, cx: &mut Context<Self>) {
        let Some(edit) = self.text_editing().cloned() else { return };
        let Some(chars) = self.edited_text().map(|t| t.chars().collect::<Vec<char>>()) else { return };
        let space_at = space_at.min(chars.len());
        let start = chars[..space_at].iter().rposition(|&c| c == '\n').map_or(0, |i| i + 1);
        let marker: String = chars[start..space_at].iter().collect();
        let numbered = !marker.is_empty() && marker.len() <= 4 && marker.chars().last().is_some_and(|c| c == '.' || c == ')') && marker[..marker.len() - 1].chars().all(|c| c.is_ascii_digit()) && marker.len() > 1;
        let kind = match marker.as_str() {
            "-" | "*" | "•" | "・" | "–" => ibis_doc_model::ListKind::Bullet, // i18n-ok（入力の記号）
            _ if numbered => ibis_doc_model::ListKind::Numbered,
            _ => return,
        };
        // Not a paragraph that is that kind of list already.
        if self.selected_list() == Some(kind) {
            return;
        }
        let slide = self.current_slide;
        let remove = Command::ReplaceTextRange { slide, shape: edit.shape, at: start, remove: marker.chars().count() + 1, insert: String::new() };
        if !self.edit_text(remove, false, cx) {
            return;
        }
        if let Some(e) = self.text_editing_mut() {
            e.anchor = start;
            e.caret = start;
        }
        let command = Command::SetParagraphFormat { slide, shape: edit.shape, start, end: start, format: ibis_doc_model::ParagraphFormat { list: Some(kind), ..Default::default() } };
        let commands = self.in_edited_cell(vec![command]);
        self.run(commands, cx);
    }

    /// 自動修正: the word just before `end` (the typed space or Enter's place) replaced by what the table of
    /// corrections has for it. The place the typed space is at after that.
    fn autocorrect_before(&mut self, end: usize, cx: &mut Context<Self>) -> usize {
        let Some(edit) = self.text_editing().cloned() else { return end };
        let Some(chars) = self.edited_text().map(|t| t.chars().collect::<Vec<char>>()) else { return end };
        let end = end.min(chars.len());
        let start = chars[..end].iter().rposition(|c| c.is_whitespace()).map_or(0, |i| i + 1);
        let word: String = chars[start..end].iter().collect();
        // Not what follows a character of a word (`(c)` in the middle of one is not the mark).
        let Some(correct) = autocorrection(&word) else { return end };
        let slide = self.current_slide;
        let command = Command::ReplaceTextRange { slide, shape: edit.shape, at: start, remove: word.chars().count(), insert: correct.clone() };
        if !self.edit_text(command, false, cx) {
            return end;
        }
        let space_at = start + correct.chars().count();
        // The caret after the typed space that follows.
        if let Some(e) = self.text_editing_mut() {
            e.anchor = space_at + 1;
            e.caret = space_at + 1;
        }
        space_at
    }

    /// The word just before `end` (the typed space or Enter's place) made a link if it is a web or mail address.
    fn autolink_before(&mut self, end: usize, cx: &mut Context<Self>) {
        let Some(edit) = self.text_editing().cloned() else { return };
        let Some(chars) = self.edited_text().map(|t| t.chars().collect::<Vec<char>>()) else { return };
        let end = end.min(chars.len());
        let start = chars[..end].iter().rposition(|c| c.is_whitespace()).map_or(0, |i| i + 1);
        let mut word: String = chars[start..end].iter().collect();
        // Marks that end a sentence are not the address's.
        let trimmed = word.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', '）', '。', '、']).len();
        let cut = word.chars().count() - word[..trimmed].chars().count();
        word.truncate(trimmed);
        let end = end - cut;
        let url = autolink_target(&word);
        let Some(url) = url else { return };
        let slide = self.current_slide;
        let command = Command::SetCharacterFormat { slide, shape: edit.shape, start, end, format: ibis_doc_model::CharacterFormat { link: Some(Some(ibis_doc_model::SlideLink::Url(url))), color:Some(ibis_doc_model::Rgb(0x0563c1)),underline:Some(true), ..Default::default() } };
        let commands = self.in_edited_cell(vec![command]);
        self.run(commands, cx);
    }

    /// Backspace (`forward`: Delete): the selection, or the character before
    /// (after) the caret.
    pub fn delete_text(&mut self, forward: bool, cx: &mut Context<Self>) {
        if self.delete_chain_selection(false, cx) {
            return;
        }
        let Some(edit) = self.text_editing().cloned() else { return };
        let chars: Vec<char> = self.edited_text().map(|t| t.chars().collect()).unwrap_or_default();
        let mut range = edit.range();
        if range.is_empty() {
            // One character; a kanji with its variation selectors (an IVS, #158) goes whole.
            range = if forward {
                range.start..crate::render::rich_text::next_cluster_boundary(&chars, range.start)
            } else {
                crate::render::rich_text::backspace_boundary(&chars, range.start)..range.start
            };
        }
        if range.is_empty() {
            return;
        }
        if self.edit_text_splice(range.start, range.len(), "", false, cx) {
            if let Some(e) = self.text_editing_mut() {
                e.anchor = range.start;
                e.caret = range.start;
            }
        }
        self.flow_edited_chain(cx);
    }

    /// ⌘C ⌘X: the selected text on the system's clipboard (`cut`: and taken away). `false` when no text is edited.
    pub fn copy_edited_text(&mut self, cut: bool, cx: &mut Context<Self>) -> bool {
        if let Some(done) = crate::format::with_format!(self, own_text_copy(self, cut, cx)) {
            return done;
        }
        let Some(edit) = self.text_editing().cloned() else { return false };
        let range = edit.range();
        if range.is_empty() {
            return true;
        }
        let whole = if self.chain_select_all_active() { self.chain_selected_text() } else { None };
        let Some(text) = whole.or_else(|| self.edited_text().map(|t| t.chars().skip(range.start).take(range.len()).collect::<String>())) else { return true };
        crate::native_shape_clipboard::clear_simulated();
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        if cut {
            self.delete_text(false, cx);
        }
        true
    }

    /// ⌘V in a text: the clipboard's text put in (paragraphs as they are), in place of the selection. `false` if none.
    pub fn paste_edited_text(&mut self, cx: &mut Context<Self>) -> bool {
        // Shapes copied last (nothing was copied since, text included): they are pasted as shapes, whatever text is being edited (K0132, question 7: the same on every screen).
        if self.text_editing().is_some() && self.shape_edit.clipboard_stamp == Some(Self::system_clipboard_stamp(cx)) && (self.paste_shapes(cx) || self.paste_office_shapes(cx)) {
            return true;
        }
        if let Some(done) = crate::format::with_format!(self, own_text_paste(self, cx)) {
            return done;
        }
        if self.text_editing().is_none() {
            return false;
        }
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else { return false };
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        if text.is_empty() {
            return false;
        }
        self.shape_type_text(&text, cx);
        true
    }

    /// Picture bytes `(name, data)` dropped on the slide at `position` (window pixels):
    /// each inserted via `insert_picture`, centered at `position` (2nd+ offset by `PASTE_OFFSET`)
    /// and clamped inside the slide; empty placeholder replacements stay in their placeholder (K0230 R5/R9/T11).
    pub fn drop_picture_bytes_on_slide(&mut self, items: Vec<(String, Vec<u8>)>, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.is_read_only() || self.shape_edit.find.is_some() {
            return false;
        }
        // Validate before ending active text edit so corrupt/invalid drops leave edit state untouched (K0230 T8).
        let valid: Vec<(String, Vec<u8>)> = items
            .into_iter()
            .filter(|(name, data)| {
                let format = ibis_doc_model::MediaFormat::from_path(name);
                crate::shape_items::validated_picture_size(format, data).is_some()
            })
            .collect();
        if valid.is_empty() {
            return false;
        }
        let Some(layout) = self.slide_layout() else { return false };
        let at = layout.to_emu(position);
        self.end_text_edit(window, cx);
        let size = self.presentation().size_of(self.slide());
        let slide_rect = ibis_doc_model::EmuRect::new(0, 0, size.width, size.height);
        let mut inserted = Vec::new();
        let mut placed_step = 0usize;
        for (name, data) in valid {
            let undo_before = self.document.undo_len();
            let turn = ibis_formats::photo::PhotoTurn::of(ibis_doc_model::MediaFormat::from_path(&name), &data);
            let Some(id) = self.insert_picture(&name, data, cx) else { continue };
            if !self.slide().placeholders.contains_key(&id)
                && let Some(frame) = self.slide().shape(id).map(|s| s.frame)
            {
                // (Placed by the box it is seen in: a photo on its side is as wide as its frame is high.)
                let (seen_w, seen_h) = turn.sides((frame.width, frame.height));
                let target = turn.frame(crate::shape_items::place_dropped_floating(seen_w, seen_h, (at.x, at.y), slide_rect, placed_step));
                if target != frame {
                    let slide = self.current_slide;
                    self.run(vec![Command::SetFrame { slide, frames: vec![(id, target)], with_attached: true }], cx);
                    self.document.merge_undo_since(undo_before);
                }
                placed_step += 1;
            }
            inserted.push(id);
        }
        if !inserted.is_empty() {
            self.set_selection(inserted);
            true
        } else {
            false
        }
    }

    /// What the system's clipboard holds, as a number (to tell that something else was copied since).
    pub(crate) fn system_clipboard_stamp(cx: &Context<Self>) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        if let Some(item) = cx.read_from_clipboard() {
            for entry in item.entries() {
                match entry {
                    ClipboardEntry::String(s) => s.text().hash(&mut hasher),
                    ClipboardEntry::Image(i) => i.bytes.hash(&mut hasher),
                    ClipboardEntry::ExternalPaths(p) => p.paths().hash(&mut hasher),
                }
            }
        }
        crate::native_shape_clipboard::read().hash(&mut hasher);
        hasher.finish()
    }

    /// ⌘C on shapes: what other applications can take of them goes on the system's clipboard: a
    /// picture's image (one picture selected), else the text of the shapes (paragraphs; shapes
    /// apart by a blank line). The shapes themselves are kept here (for pasting here).
    pub fn write_shapes_to_system_clipboard(&mut self, cx: &mut Context<Self>) {
        self.write_shapes_to_system_clipboard_only(cx);
        // The shapes are what was copied last: ⌘V over a text being edited pastes them as shapes (`paste_edited_text`).
        self.stamp_shape_clipboard(cx);
    }

    fn write_shapes_to_system_clipboard_only(&mut self, cx: &mut Context<Self>) {
        let shapes: Vec<ibis_doc_model::Shape> = self.selected_shapes().into_iter().cloned().collect();
        if self.copy_office_shapes(&shapes,cx){return;}
        let picture = crate::shape_clipboard::single_picture_clipboard_image(self.presentation(), &shapes);
        if let Some(image) = picture {
            return cx.write_to_clipboard(ClipboardItem::new_image(&image));
        }
        let texts: Vec<String> = shapes.iter().filter_map(|s| s.text_body().map(|b| b.text())).filter(|t| !t.is_empty()).collect();
        if !texts.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(texts.join("\n\n")));
        }
    }

    /// The shapes copied: what the system's clipboard holds now is noted, so a later copy in another application is told.
    pub fn stamp_shape_clipboard(&mut self, cx: &mut Context<Self>) {
        crate::native_shape_clipboard::set_cell_picture(None);
        let stamp = Self::system_clipboard_stamp(cx);
        self.shape_edit.clipboard_stamp = Some(stamp);
    }

    /// ⌘V on the slide: what was copied last, the shapes (copied here) or what another application put on the clipboard since.
    pub fn paste_from_clipboards(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let stamp = self.shape_edit.clipboard_stamp;
        let external_is_newer = stamp != Some(Self::system_clipboard_stamp(cx));
        if !external_is_newer && self.paste_shapes(cx) {
            return true;
        }
        self.paste_office_shapes(cx) || self.paste_text_as_text_box(window, cx) || self.paste_shapes(cx)
    }

    /// ⌘V with no text edited and no shapes copied: the clipboard's text in a new text box in the middle of the slide.
    pub(crate) fn paste_text_as_text_box(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // A picture (a screenshot, a copied image) or picture files (copied in the Finder) come first.
        let item = cx.read_from_clipboard();
        {
            let mut inserted = false;
            for entry in item.iter().flat_map(|item| item.entries()) {
                match entry {
                    // The picture is read below, named by what its bytes are.
                    ClipboardEntry::Image(_) => {}
                    ClipboardEntry::ExternalPaths(paths) => {
                        for path in paths.paths() {
                            let ok = ibis_formats::document_types::is_picture_path(path);
                            if let (true, Ok(data)) = (ok, std::fs::read(path)) {
                                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                                inserted |= self.insert_picture(&name, data, cx).is_some();
                            }
                        }
                    }
                    ClipboardEntry::String(_) => {}
                }
            }
            // A drawing (SVG, a metafile) or a bitmap: a TIFF or a metafile is a picture, not an unsupported image.
            if !inserted && let Some((name, bytes)) = crate::native_shape_clipboard::clipboard_picture(item.as_ref()) {
                inserted = self.insert_picture(&name, bytes, cx).is_some();
            }
            if inserted {
                return true;
            }
        }
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else { return false };
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        if text.trim().is_empty() {
            return false;
        }
        // Cells copied from a worksheet (rows of text with tabs between the cells): a table.
        let lines: Vec<&str> = text.trim_end_matches('\n').split('\n').collect();
        let grid: Vec<Vec<String>> = lines.iter().map(|l| l.split('\t').map(|c| c.trim().to_string()).collect()).collect();
        let columns = grid.first().map_or(0, Vec::len);
        if columns >= 2 && grid.len() >= 1 && grid.iter().all(|r| r.len() == columns) && columns <= 30 && grid.len() <= 100 {
            self.insert_slide_table_with(grid.len(), columns, Some(&grid), window, cx);
            return true;
        }
        let size = self.presentation().size_of(self.slide());
        let frame = self.presentation().default_text_box_frame(ibis_doc_model::EmuPoint::new(size.width / 4, size.height / 3));
        let id = self.document.ids().new_shape_id();
        self.insert_shape(ibis_doc_model::Shape::text_box(id, frame, &text), cx);
        self.set_selection(vec![id]);
        let _ = window;
        true
    }

    /// ⌥← ⌥→ (and with Shift: the selection): the caret to the start of the previous word or the end
    /// of the next one.
    pub(crate) fn word_target(&self, forward: bool) -> Option<usize> {
        let edit = self.text_editing()?;
        let chars: Vec<char> = self.edited_text()?.chars().collect();
        Some(word_boundary(&chars, edit.caret.min(chars.len()), forward))
    }

    /// ⌥⌫ ⌥⌦ (⌘⌫: to the start of the line): the selection, else the text to the word's (line's) edge, taken away.
    pub(crate) fn delete_to(&mut self, forward: bool, line: bool, cx: &mut Context<Self>) {
        let Some(edit) = self.text_editing().cloned() else { return };
        if !edit.range().is_empty() {
            return self.delete_text(forward, cx);
        }
        let Some(chars) = self.edited_text().map(|t| t.chars().collect::<Vec<char>>()) else { return };
        let caret = edit.caret.min(chars.len());
        let to = if line {
            if forward { chars[caret..].iter().position(|&c| c == '\n').map_or(chars.len(), |i| caret + i) } else { chars[..caret].iter().rposition(|&c| c == '\n').map_or(0, |i| i + 1) }
        } else {
            word_boundary(&chars, caret, forward)
        };
        if to == caret {
            return self.delete_text(forward, cx);
        }
        let (start, end) = (caret.min(to), caret.max(to));
        if self.edit_text_splice(start, end - start, "", false, cx) && let Some(e) = self.text_editing_mut() {
            e.anchor = start;
            e.caret = start;
        }
        self.flow_edited_chain(cx);
    }

    /// Shift+Enter: a line break (a new line of the same paragraph).
    pub(crate) fn insert_line_break(&mut self, cx: &mut Context<Self>) {
        self.delete_chain_selection(true, cx);
        if self.format_info().shapes.break_is_typed {
            self.shape_type_text("\n", cx);
            return;
        }
        let Some(edit) = self.text_editing().cloned() else { return };
        let slide = self.current_slide;
        let Some(mut body) = self.edited_body().cloned() else { return };
        let range = edit.range();
        body.splice(range.start, range.len(), "\n");
        // The paragraph the break started.
        let mut at = 0;
        for i in 0..body.paragraphs.len() {
            let len = body.paragraphs[i].text().chars().count();
            if at == range.start + 1 && i > 0 {
                body.paragraphs[i].line_break = true;
                break;
            }
            at += len + 1;
        }
        body.unify_lines();
        let command = Command::SetTextBody { slide, shape: edit.shape, body };
        if self.edit_text(command, false, cx) {
            if let Some(e) = self.text_editing_mut() {
                e.anchor = range.start + 1;
                e.caret = range.start + 1;
            }
        }
        self.flow_edited_chain(cx);
    }

    /// Move the caret to `to`; with `extend`, the selection's end.
    pub fn shape_move_caret(&mut self, to: usize, extend: bool, cx: &mut Context<Self>) {
        let chars: Vec<char> = self.edited_text().map(|t| t.chars().collect()).unwrap_or_default();
        let len = chars.len();
        // A caret dropped inside a character cluster (a finger's handle dragged into an IVS, an emoji family, a letter and its mark) goes to the nearer border of the cluster (K0116 H10, K0121).
        let to = to.min(len);
        let to = if to > 0 && to < len {
            let (start, end) = crate::render::rich_text::cluster_bounds(&chars, to);
            if start < to { if to - start <= end - to { start } else { end } } else { to }
        } else {
            to
        };
        if let Some(e) = self.text_editing_mut() {
            e.caret = to.min(len);
            if !extend {
                e.anchor = e.caret;
            }
            e.typing = false;
        }
        self.restart_caret_blink(cx);
        cx.notify();
    }

    /// Where the caret goes for a key: left, right, a line up or down (the
    /// paragraph before or after, at the same place), the paragraph's start
    /// or end, the text's start or end.
    pub(crate) fn caret_target(&self, key: &str, whole: bool, extend: bool) -> Option<usize> {
        let edit = self.text_editing()?;
        let text = self.edited_text()?;
        let chars: Vec<char> = text.chars().collect();
        let caret = edit.caret.min(chars.len());
        // In a paragraph that runs right to left Left is the next character of the text and Right the one before, mixed lines too (measured on
        // PowerPoint 365: Left from the start of a Hebrew word, "abc" and another Hebrew word goes 0, 1, 2 ... 11; over a selection Left is its end and Right its start; Home
        // is the line's start and End its end, K0129 T71).
        let key = match key {
            "left" | "right" if !whole && self.caret_marks().is_some_and(|m| m.paragraph_rtl(caret)) => if key == "left" { "right" } else { "left" },
            _ => key,
        };
        let start_of_line = chars[..caret].iter().rposition(|&c| c == '\n').map_or(0, |i| i + 1);
        let end_of_line = chars[caret..].iter().position(|&c| c == '\n').map_or(chars.len(), |i| caret + i);
        let column = caret - start_of_line;
        // By the lines as painted, when they are known.
        if !whole
            && matches!(key, "up" | "down" | "home" | "end")
            && let Some(to) = self.caret_marks().and_then(|m| m.line_target(caret, key, self.goal_x(caret)))
        {
            return Some(to);
        }
        Some(match (key, whole) {
            ("up", true) | ("home", true) => 0,
            ("down", true) | ("end", true) => chars.len(),
            // Without Shift, a selection collapses to its end first.
            ("left", _) => {
                let r = edit.range();
                if !r.is_empty() && !extend { r.start } else { crate::render::rich_text::prev_cluster_boundary(&chars, caret) }
            }
            ("right", _) => {
                let r = edit.range();
                if !r.is_empty() && !extend { r.end } else { crate::render::rich_text::next_cluster_boundary(&chars, caret) }
            }
            ("home", false) => start_of_line,
            ("end", false) => end_of_line,
            ("up", false) => {
                if start_of_line == 0 {
                    0
                } else {
                    let prev_start = chars[..start_of_line - 1].iter().rposition(|&c| c == '\n').map_or(0, |i| i + 1);
                    (prev_start + column).min(start_of_line - 1)
                }
            }
            ("down", false) => {
                if end_of_line >= chars.len() {
                    chars.len()
                } else {
                    let next_start = end_of_line + 1;
                    let next_end = chars[next_start..].iter().position(|&c| c == '\n').map_or(chars.len(), |i| next_start + i);
                    (next_start + column).min(next_end)
                }
            }
            _ => return None,
        })
    }

    /// The edited shape's text with the composing text shown at the caret,
    /// for drawing; `None` when nothing is being composed.
    pub fn composing_body(&self, shape: ShapeId) -> Option<TextBody> {
        self.composing_body_as(shape, false)
    }

    /// `composing_body`; with `word_box` the clauses are drawn as Word draws a text box of a document (measured with the Microsoft IME on
    /// Windows 11, Word 16.0, tasks/doc/ime138-check-20261110/): the clause being converted is reversed (white on navy, no line) and
    /// the other clauses have a thin dotted line, where Word draws a paragraph of the page with a thick line under the clause being
    /// converted and thin solid lines under the others.
    pub fn composing_body_as(&self, shape: ShapeId, word_box: bool) -> Option<TextBody> {
        // A box of a chain: the text flowed through the boxes with the composing text in it (the boxes after the one being edited
        // show what the text pushes on into them).
        if let Some(display) = self.chain_display(word_box) {
            return display.bodies.iter().find(|(id, _)| *id == shape).map(|(_, body)| body.clone());
        }
        let edit = self.text_editing().filter(|e| e.shape == shape)?;
        let marked = edit.marked.as_ref()?;
        // A shape with no text body yet (a program that writes none): what is composed is drawn in the body the first typed text will give it (`give_text_body`, centred), so the composing text shows and has a place for the candidates (K0140 D8).
        let mut body = self.edited_body().cloned().or_else(|| edit.cell.is_none().then(|| self.body_typed_into(edit.shape)))?;
        let range = edit.range();
        body.splice(range.start, range.len(), marked);
        ime_formats(&mut body, range.start, marked, &edit.marked_clauses, word_box);
        Some(body)
    }

    pub fn commit_marked(&mut self, cx: &mut Context<Self>) {
        let Some(marked) = self.text_editing_mut().and_then(|e| e.marked.take()) else { return };
        if !marked.is_empty() {
            self.shape_type_text(&marked, cx);
        }
        with_format!(self, box_edit_changed(self));
    }

    // ----- The input hooks (see `shell/input.rs`) ----------------------------

    pub fn input_text_for_range(&self, range: Range<usize>, adjusted: &mut Option<Range<usize>>) -> Option<String> {
        let text = self.edited_text()?;
        let offsets = utf16_offsets(&text);
        let (start, end) = (to_char(&offsets, range.start), to_char(&offsets, range.end));
        *adjusted = Some(offsets[start]..offsets[end]);
        Some(text.chars().skip(start).take(end - start).collect())
    }

    pub fn input_selected_range(&self) -> Option<UTF16Selection> {
        let edit = self.text_editing()?;
        let text = self.edited_text()?;
        let offsets = utf16_offsets(&text);
        let r = edit.range();
        let at = |i: usize| offsets[i.min(offsets.len() - 1)];
        Some(UTF16Selection { range: at(r.start)..at(r.end), reversed: edit.caret < edit.anchor })
    }

    /// The UTF-16 offset in the edited text of the character at `p`.
    pub fn input_index_for_point(&self, p: Point<Pixels>) -> Option<usize> {
        let i = self.text_index_at(p)?;
        let offsets = utf16_offsets(&self.edited_text()?);
        offsets.get(i).copied()
    }

    pub fn input_marked_range(&self) -> Option<Range<usize>> {
        let edit = self.text_editing()?;
        let marked = edit.marked.as_ref()?;
        let text = self.edited_text()?;
        let offsets = utf16_offsets(&text);
        let start = offsets[edit.range().start.min(offsets.len() - 1)];
        Some(start..start + marked.encode_utf16().count())
    }

    pub fn input_replace(&mut self, range: Option<Range<usize>>, text: &str, cx: &mut Context<Self>) {
        if self.text_editing().is_none() {
            return;
        }
        if let Some(e) = self.text_editing_mut() {
            e.marked = None;
            e.marked_clauses = Vec::new();
        }
        if let (Some(range), Some(all)) = (range, self.edited_text()) {
            let offsets = utf16_offsets(&all);
            let (start, end) = (to_char(&offsets, range.start), to_char(&offsets, range.end));
            // A range inside a character cluster (a kanji and its variation selector, an emoji family, a base and its combining mark) takes the whole cluster.
            let chars: Vec<char> = all.chars().collect();
            let (mut start, mut end) = (start.min(chars.len()), end.min(chars.len()));
            start = crate::render::rich_text::snap_back_to_cluster(&chars, start);
            end = crate::render::rich_text::snap_on_to_cluster(&chars, end);
            if let Some(e) = self.text_editing_mut() {
                e.anchor = start;
                e.caret = end;
            }
        }
        self.shape_type_text(text, cx);
        with_format!(self, box_edit_changed(self));
    }

    pub fn input_mark(&mut self, text: &str, cx: &mut Context<Self>) {
        if let Some(e) = self.text_editing_mut() {
            e.marked = (!text.is_empty()).then(|| text.to_string());
            e.marked_clauses = Vec::new();
        }
        with_format!(self, box_edit_changed(self));
        cx.notify();
    }

    /// The clauses of the composing text and how the input method underlines them, for `composing_body`.
    pub fn input_set_clauses(&mut self, clauses: Vec<ImeClause>, cx: &mut Context<Self>) {
        if let Some(e) = self.text_editing_mut() {
            e.marked_clauses = if e.marked.is_some() { clauses } else { Vec::new() };
        }
        with_format!(self, box_edit_changed(self));
        cx.notify();
    }

    /// The text being composed is put in and the input method's session ends with it (K0140: the focus goes to another place, a click on the page, a panel, a button): the system's
    /// input method keeps showing its candidates and carries what it composed on to the next place unless it is told. For what the app itself does to the editor; what the input method sends
    /// (`input_unmark`) is its own end of the session. Deferred: the window is borrowed while the editor updates.
    pub fn end_composing(&mut self, cx: &mut Context<Self>) {
        let composing = self.text_editing().and_then(|e| e.marked.clone());
        self.commit_marked(cx);
        if composing.is_some() {
            self.end_ime_session(composing, cx);
        }
    }

    pub fn input_unmark(&mut self, cx: &mut Context<Self>) {
        self.commit_marked(cx);
    }
}

/// The composing text `marked`, put in `body` at `at`, shown as input methods show what is being composed: each clause as the input method
/// gives it (`render::ime_text`).
pub(crate) fn ime_formats(body: &mut TextBody, at: usize, marked: &str, clauses: &[ImeClause], word_box: bool) {
    for span in crate::render::ime_text::spans(marked, clauses) {
        let format = if word_box && span.thick {
            ibis_doc_model::CharacterFormat {
                color: Some(ibis_doc_model::Rgb::WHITE),
                highlight: Some(Some(ibis_doc_model::Rgb::from_rgb(0, 0, 128))),
                ..Default::default()
            }
        } else if word_box && span.line == gpui_kit::ImeLine::Solid {
            ibis_doc_model::CharacterFormat { underline: Some(true), underline_kind: Some(ibis_doc_model::Underline::Dotted), ..Default::default() }
        } else {
            ibis_doc_model::CharacterFormat { underline: Some(true), underline_kind: Some(crate::render::ime_text::run_underline(&span)), ..Default::default() }
        };
        body.format_runs(at + span.range.start, at + span.range.end, &format);
    }
}

/// Where the caret and the selected text are drawn, relative to the slide
/// (pixels at `scale`), as rectangles.
pub struct CaretGeometry {
    pub caret: Bounds<Pixels>,
    pub selection: Vec<Bounds<Pixels>>,
}

/// What Office makes of the size of a text box that fits itself to its text (`a:spAutoFit`): the text's extent and the insets, together, times 517/512 (1.009766). Measured in PowerPoint 365 and Excel 365
/// on 2026-12-01 (`tasks/doc/test-design/K0142-office.md`, "the fit of an empty box"): with the box not wrapped and its text empty, "x" or "あ", in Calibri, Arial, Yu Gothic and MS Mincho at 11, 18, 24
/// and 36 pt, every height is (line + 7.2 pt) x 517/512 to six digits (PowerPoint: the line 1.2 times the size whatever the typeface; Excel: the typeface's `hhea` total, `sheet_line_em`) and every
/// width is (text + 14.4 pt) x 517/512 (an empty box 14.4 x 517/512 = 14.5406 against the 14.5458 read, 0.005 pt). The ratio is the same in both programs and every size and typeface, so it is not a
/// property of a font; why Office has it is not found (the insets read back as 7.2 and 3.6 pt, the shape's size is 1 per cent larger than its parts).
/// A measured value the user allowed as an exception (2026-12-08, board d-K0142 answer A; docs/rule/measuredConstantsRule.md "測った係数を使ってよい例外"): only here.
pub const AUTOFIT_SCALE: (i64, i64) = (517, 512);

impl BaseEditor {
    /// The size (EMU) a text box with `body` has to fit its text (`a:spAutoFit`): its lines as they are drawn and the insets around them, times `AUTOFIT_SCALE`. The width is the widest line (an empty line: 0)
    /// where the text is not wrapped, `frame_width` where it is.
    pub fn fitted_text_size(&self, body: &TextBody, frame_width: i64) -> (i64, i64) {
        let text = self.resources.window_text_system();
        let inner = if body.wrap { (frame_width - body.insets.left - body.insets.right).max(1) as f64 } else { f64::from(u32::MAX) };
        let (widest, height) = self.resources.body_extent(body, inner, 1.0, &text);
        let to_emu = |points: f32| (points as f64 * ibis_doc_model::EMU_PER_POINT as f64).round() as i64;
        let scaled = |emu: i64| (emu as i128 * AUTOFIT_SCALE.0 as i128 / AUTOFIT_SCALE.1 as i128) as i64;
        let width = if body.wrap { frame_width } else { scaled(to_emu(widest) + body.insets.left + body.insets.right) };
        (width, scaled(to_emu(height) + body.insets.top + body.insets.bottom))
    }

    /// The frame of a text box put by a click at `at` (its top left): empty, as big as one empty line of `body` with its insets (Office's: it grows with what is typed, `fit_shape_to_text`).
    pub fn click_text_box_frame(&self, body: &TextBody, at: ibis_doc_model::EmuPoint) -> ibis_doc_model::EmuRect {
        let (w, h) = self.fitted_text_size(body, 0);
        ibis_doc_model::EmuRect::new(at.x, at.y, w, h)
    }

    /// A slide's text box put by a click at `at` (its top left), not dragged out: empty, not wrapped and fitting itself to its text (`wrap="none"`, `a:spAutoFit`), as one empty line of its font high and
    /// its insets wide, as Office makes it (PowerPoint's: 14.55 x 29.08 pt at 18 pt). The slide's text box defaults apply.
    pub fn click_text_box(&self, id: ShapeId, at: ibis_doc_model::EmuPoint) -> ibis_doc_model::Shape {
        let mut shape = self.presentation().object_defaults.apply_to_text_box(ibis_doc_model::Shape::text_box(id, ibis_doc_model::EmuRect::new(at.x, at.y, 0, 0), ""));
        if let ShapeKind::TextBox(body) = &mut shape.kind {
            body.wrap = false;
            body.autofit = ibis_doc_model::TextAutofit::ResizeShape;
            shape.frame = self.click_text_box_frame(body, at);
        }
        shape
    }

    /// A shape whose text fits itself (`TextAutofit::ResizeShape`) takes the size its text needs, the edge its text is aligned to staying where it is (a centred text keeps the centre) and the top staying
    /// where it is. Joins the last undo step (typing and its fit are one step).
    pub(crate) fn fit_shape_to_text(&mut self, shape: ShapeId) {
        let slide = self.current_slide;
        let Some(found) = self.slide().shape(shape) else { return };
        let Some(body) = found.text_body() else { return };
        if body.autofit != ibis_doc_model::TextAutofit::ResizeShape || body.vertical || body.sideways != 0 || found.rotation != 0 {
            return;
        }
        let frame = found.frame;
        let align = body.paragraphs.first().and_then(|p| p.align).unwrap_or(body.style.align);
        let (width, height) = self.fitted_text_size(body, frame.width);
        if (width, height) == (frame.width, frame.height) {
            return;
        }
        let x = match align {
            ibis_doc_model::TextAlign::Center => frame.x + (frame.width - width) / 2,
            ibis_doc_model::TextAlign::Right => frame.x + frame.width - width,
            _ => frame.x,
        };
        if let Err(err) = self.document.amend_last(vec![Command::SetFrame { slide, frames: vec![(shape, ibis_doc_model::EmuRect::new(x, frame.y, width, height))], with_attached: false }]) {
            log::warn!("fit rejected: {err}");
        }
    }
}

impl BaseEditor {
    /// The caret and selection, laid out as the text is drawn: each
    /// paragraph a line (long lines are not wrapped here yet), placed by
    /// the body's insets, vertical anchor and each paragraph's alignment.
    /// (Until the drawn text's positions are recorded by the renderer.)
    pub fn caret_geometry(&self, scale: f32) -> Option<CaretGeometry> {
        crate::frame_stats::count("caret_geometry_fallback");
        let edit = self.text_editing()?;
        let shape = self.slide().shape(edit.shape)?;
        let body = shape.text_body()?;
        let f = shape.frame;
        let frame = Bounds::new(point(px(f.x as f32 * scale), px(f.y as f32 * scale)), size(px(f.width as f32 * scale), px(f.height as f32 * scale)));
        self.text_geometry(body, frame, scale, edit.caret, edit.range())
    }

    /// Where the characters of `body` are, worked out from the body and its frame (`frame`, in the pixels the caller's rectangles are in; `scale`: pixels per EMU, which the insets and the font sizes are
    /// in): the caret at character `caret` and the selection `range`. The ONE layout of a shape's text that is not read from what was painted (the painted positions are those of the frame before: an input
    /// method asks where its text is as it is marked, before the next frame): for a slide's shape, a sheet's, and a document's (K0140 D8).
    pub fn text_geometry(&self, body: &TextBody, frame: Bounds<Pixels>, scale: f32, caret_at: usize, range: Range<usize>) -> Option<CaretGeometry> {
        use ibis_doc_model::{EMU_PER_POINT, LineSpacing, TextAlign, VerticalAnchor};
        let px_per_point = scale * EMU_PER_POINT as f32;
        // Each paragraph: (its text, its line height and space above, in px).
        let mut lines = Vec::new();
        let mut total = 0.0;
        for (i, p) in body.paragraphs.iter().enumerate() {
            // The typeface the text is drawn in: a run that names none takes the theme's for its text (K0140 D8, `run_text_style`), so the widths are of what the paint draws.
            let text = p.text();
            let style = self.resources.run_text_style(body, p.runs.first().map(|r| &r.style).unwrap_or(&p.end_style), &text);
            let size = ibis_doc_model::autofit_font_size_pt(style.font_size_pt(), body.font_scale) * px_per_point;
            let height = match p.line_spacing {
                Some(LineSpacing::Percent(v)) => size * 1.2 * v as f32 / 100_000.0,
                Some(LineSpacing::Points(v)) => v as f32 / 100.0 * px_per_point,
                None => size * 1.2,
            };
            let above = if i == 0 { 0.0 } else { p.space_before as f32 / 100.0 * px_per_point };
            let font = crate::render::shape_view::body_font(&style, &self.resources);
            lines.push((text, height, above, style, size, font, p.align.unwrap_or(body.style.align), p.margin_left, p.indent));
            total += height + above;
        }
        let (left, top) = (f32::from(frame.origin.x), f32::from(frame.origin.y));
        let inner_w = f32::from(frame.size.width) - (body.insets.left + body.insets.right) as f32 * scale;
        let inner_h = f32::from(frame.size.height) - (body.insets.top + body.insets.bottom) as f32 * scale;
        let x0 = left + body.insets.left as f32 * scale;
        let mut y = top + body.insets.top as f32 * scale
            + match body.anchor {
                VerticalAnchor::Top => 0.0,
                VerticalAnchor::Middle => ((inner_h - total) / 2.0).max(0.0),
                VerticalAnchor::Bottom => (inner_h - total).max(0.0),
            };
        let mut at = 0usize;
        let mut caret = None;
        let mut selection = Vec::new();
        for (text, height, above, _style, font_size, font, align, margin, indent) in &lines {
            y += above;
            let chars: Vec<char> = text.chars().collect();
            let width = |n: usize| self.resources.text_width(&chars[..n.min(chars.len())].iter().collect::<String>(), font, *font_size);
            let full = width(chars.len());
            let start_x = x0 + (*margin + *indent).max(0) as f32 * scale;
            let room = inner_w - (*margin + *indent).max(0) as f32 * scale;
            let offset = match align {
                TextAlign::Left | TextAlign::Justify | TextAlign::Distributed => 0.0,
                TextAlign::Center => ((room - full) / 2.0).max(0.0),
                TextAlign::Right => (room - full).max(0.0),
            };
            let x_of = |n: usize| start_x + offset + width(n);
            let end = at + chars.len();
            if caret_at >= at && caret_at <= end && caret.is_none() {
                caret = Some(Bounds::new(point(px(x_of(caret_at - at)), px(y)), size(px(1.5), px(*height))));
            }
            let (a, b) = (range.start.max(at), range.end.min(end));
            if a < b || (range.start <= at && range.end > end) {
                let (xa, xb) = (x_of(a.saturating_sub(at)), if range.end > end { x_of(chars.len()) + font_size * 0.3 } else { x_of(b - at) });
                selection.push(Bounds::new(point(px(xa), px(y)), size(px((xb - xa).max(1.0)), px(*height))));
            }
            at = end + 1;
            y += height;
        }
        let caret = caret.unwrap_or_else(|| Bounds::new(point(px(x0), px(y)), size(px(1.5), px(12.0))));
        Some(CaretGeometry { caret, selection })
    }

    /// The words of the edited text the spell checker does not know, as ranges of characters (for the red wavy line
    /// under them while the text is edited). The checker is asked again only when the text has changed.
    pub fn misspelled_ranges(&self) -> Vec<Range<usize>> {
        if !crate::spelling::available() || !crate::autocorrect::settings().spell_as_you_type || self.text_editing().is_some_and(|e| e.marked.is_some()) {
            return Vec::new();
        }
        if !self.uses_shape_edit() {
            return Vec::new();
        }
        let Some(text) = self.edited_text() else { return Vec::new() };
        let mut cache = self.shape_edit.spell_cache.borrow_mut();
        if let Some((cached, found)) = cache.as_ref().filter(|(t, _)| *t == text) {
            let _ = cached;
            return found.clone();
        }
        let found: Vec<Range<usize>> = crate::spelling::check_by_settings(&text, None).into_iter().map(|m| m.start..m.end).collect();
        *cache = Some((text, found.clone()));
        found
    }

    /// What the caret and the selection marks are, for painting them
    /// where the edited text was painted.
    pub fn caret_marks(&self) -> Option<CaretMarks> {
        let edit = self.text_editing()?;
        let shape = edit.shape;
        // Text composed in a chain: the caret is at the end of it, in the box it reaches.
        let display = self.chain_display(false);
        let body = match &display {
            Some(d) => d.bodies.iter().find(|(id, _)| *id == d.caret_box).map(|(_, b)| b.clone())?,
            None => self.composing_body(shape).or_else(|| self.edited_body().cloned())?,
        };
        let lengths = body.paragraphs.iter().map(|p| p.runs.iter().map(|r| r.text.chars().count()).sum()).collect();
        let range = edit.range();
        let (caret, selection) = match &edit.marked {
            Some(_) if display.is_some() => (display.as_ref().map(|d| d.caret), 0..0),
            Some(m) => (Some(range.start + m.chars().count()), 0..0),
            None if range.is_empty() => (Some(edit.caret), 0..0),
            None => (None, range),
        };
        let positions = self
            .uses_shape_edit()
            .then(|| self.shape_edit.positions.clone())
            .or_else(|| self.editing.as_ref().map(|e| e.positions.clone()))
            .or_else(|| with_format!(self, box_edit_positions(self)))?;
        Some(CaretMarks { positions, lengths, caret, selection })
    }

    /// The character (in the edited text) at `p` (window pixels), from
    /// where the text was last painted.
    pub fn text_index_at(&self, p: Point<Pixels>) -> Option<usize> {
        let marks = self.caret_marks()?;
        let list = marks.painted()?;
        // In the text's own coordinates (it may be turned).
        let (x, y) = list.first()?.text_point(f32::from(p.x), f32::from(p.y));
        // Text in columns: the column at x, then its line at y (the paragraphs are not stacked where they are painted).
        if list.iter().any(|q| q.lines.iter().any(|l| l.column > 0)) {
            let lines = || list.iter().enumerate().flat_map(|(n, q)| q.lines.iter().map(move |l| (n, q, l)));
            let column = lines()
                .min_by(|a, b| {
                    let distance = |l: &crate::render::rich_text::LinePosition| if x < l.left { l.left - x } else { (x - l.right).max(0.0) };
                    distance(a.2).total_cmp(&distance(b.2))
                })?
                .2
                .column;
            let (n, q, line) = lines().filter(|(_, _, l)| l.column == column).find(|(_, _, l)| y < l.top + l.height).or_else(|| lines().filter(|(_, _, l)| l.column == column).last())?;
            return Some(marks.lengths[..n].iter().map(|n| n + 1).sum::<usize>() + q.index_in_line(x, line));
        }
        // The paragraph at y, or the nearest one.
        let index = list
            .iter()
            .position(|q| y < f32::from(q.bounds.origin.y + q.bounds.size.height))
            .unwrap_or(list.len().saturating_sub(1));
        let local = list.get(index)?.index_at(x, y);
        Some(marks.lengths[..index].iter().map(|n| n + 1).sum::<usize>() + local)
    }

    /// The word (or, with `paragraph`, the paragraph) around character
    /// `i` of the edited text, as a range of characters.
    pub fn text_unit_around(&self, i: usize, paragraph: bool) -> (usize, usize) {
        let chars: Vec<char> = self.edited_text().unwrap_or_default().chars().collect();
        let i = i.min(chars.len());
        if paragraph {
            let a = chars[..i].iter().rposition(|&c| c == '\n').map_or(0, |k| k + 1);
            let b = chars[i..].iter().position(|&c| c == '\n').map_or(chars.len(), |k| i + k);
            return (a, b);
        }
        // Letters and digits, hiragana, katakana and kanji each make words.
        let class = |c: char| match c {
            '\n' => 0,
            c if crate::render::rich_text::is_cluster_extender(c) => 5,
            c if c.is_whitespace() => 1,
            '\u{3040}'..='\u{309F}' => 3,
            '\u{30A0}'..='\u{30FF}' | '\u{FF66}'..='\u{FF9F}' => 4,
            '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}' | '\u{F900}'..='\u{FAFF}' | '々' => 5,
            c if c.is_alphanumeric() || c == '_' => 2,
            _ => 6,
        };
        // The character at i, or the one before it at the end of a word.
        let k = if i < chars.len() && class(chars[i]) != 0 { i } else if i > 0 { i - 1 } else { return (i, i) };
        let c = class(chars[k]);
        if c == 0 {
            return (i, i);
        }
        let a = chars[..k].iter().rposition(|&x| class(x) != c).map_or(0, |p| p + 1);
        let mut b = chars[k..].iter().position(|&x| class(x) != c).map_or(chars.len(), |p| k + p);
        // A word takes the spaces after it, as in PowerPoint.
        if c != 1 {
            while b < chars.len() && class(chars[b]) == 1 {
                b += 1;
            }
        }
        (a, b)
    }

    /// The x (the text's own coordinates) ↑↓ keep to from `caret`, when
    /// they were the keys that put it there.
    fn goal_x(&self, caret: usize) -> Option<f32> {
        let (at, x) = self
            .shape_edit
            .goal_x
            .or_else(|| self.editing.as_ref().and_then(|e| e.goal_x))
            .or_else(|| with_format!(self, box_edit_goal_x(self)))?;
        (at == caret).then_some(x)
    }

    /// Move the caret a line up or down (`key`), keeping to the x it had
    /// when the first of these keys was pressed, as PowerPoint does.
    pub(crate) fn move_caret_vertically(&mut self, key: &str, extend: bool, cx: &mut Context<Self>) {
        let Some(caret) = self.text_editing().map(|e| e.caret) else { return };
        let goal = self.goal_x(caret).or_else(|| self.caret_marks().and_then(|m| m.rects(true)).and_then(|(c, _)| c).map(|b| f32::from(b.origin.x)));
        let Some(to) = self.caret_target(key, false, extend) else { return };
        // The first or the last line of a box of linked text boxes: the caret goes on in the box before or after.
        if !extend && self.move_caret_across_boxes_vertically(key, to, cx) {
            return;
        }
        self.shape_move_caret(to, extend, cx);
        if let Some(goal) = goal {
            if self.uses_shape_edit() {
                self.shape_edit.goal_x = Some((to, goal));
            } else if let Some(edit) = self.editing.as_mut() {
                edit.goal_x = Some((to, goal));
            } else {
                with_format!(self, box_edit_set_goal_x(self, (to, goal)));
            }
        }
    }

    /// Put the caret where the click that started the edit was, now that
    /// the text has been painted.
    pub fn place_caret_at_pending_click(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.shape_edit.pending_click.take() else { return };
        if let Some(i) = self.text_index_at(p) {
            self.shape_move_caret(i, false, cx);
        }
    }

    /// The place of the text being composed for the input method's candidate window (`bounds_for_range`, K0140 D8): the rectangle of the character the input method asks about (`range`, in the UTF-16 units of the edited
    /// text, the composing text in it), as the document's body gives it (`doc_bounds_for_range`: the candidates open under the clause that is being converted, not always under the end of the text); outside a composition, the caret.
    /// The one function of every text being edited on a shape, a text box, a slide or a sheet.
    pub fn composing_bounds(&self, range: Range<usize>) -> Option<Bounds<Pixels>> {
        let edit = self.text_editing()?;
        let Some(marked) = edit.marked.as_ref() else { return self.caret_bounds() };
        let base = self.edited_text()?;
        let offsets = utf16_offsets(&base);
        let first = edit.range().start.min(offsets.len() - 1);
        let (start_u, marked_u) = (offsets[first], marked.encode_utf16().count());
        let index = if range.start <= start_u {
            to_char(&offsets, range.start)
        } else if range.start < start_u + marked_u {
            let (mut units, mut chars) = (0, 0);
            for c in marked.chars() {
                if start_u + units >= range.start {
                    break;
                }
                units += c.len_utf16();
                chars += 1;
            }
            first + chars
        } else {
            first + marked.chars().count() + to_char(&offsets, range.start - marked_u).saturating_sub(first)
        };
        // What was painted gives the place (wrapped lines, turned text) when it is the painted text of this composition; before the next frame has painted it (an input method asks as it marks) the place is worked out
        // by `text_geometry` from the composing text and its frame, the same for the three screens.
        if let Some((Some(caret), _)) = self.caret_marks().map(|m| m.with_caret(index)).and_then(|m| m.polygons(true)) {
            return Some(Self::quad_bounds(caret));
        }
        let (frame, scale) = self.edited_frame()?;
        let body = self.composing_body(edit.shape)?;
        let geometry = self.text_geometry(&body, frame, scale, index, 0..0)?;
        Some(geometry.caret)
    }

    /// The frame of the shape being edited in the window and the pixels one EMU is: a slide's or a sheet's shape from the layout, a text box of a document from its page (`FormatEditor::box_edit_window_frame`).
    pub fn edited_frame(&self) -> Option<(Bounds<Pixels>, f32)> {
        if with_format!(self, box_edit_active(self)) {
            return with_format!(self, box_edit_window_frame(self));
        }
        let layout = self.slide_layout()?;
        let shape = self.slide().shape(self.text_editing()?.shape)?;
        let f = shape.frame;
        let s = layout.scale;
        Some((Bounds::new(layout.origin + point(px(f.x as f32 * s), px(f.y as f32 * s)), size(px(f.width as f32 * s), px(f.height as f32 * s))), s))
    }

    /// The rectangle around a (perhaps turned) four-cornered caret.
    fn quad_bounds(caret: [(f32, f32); 4]) -> Bounds<Pixels> {
        let xs = caret.map(|p| p.0);
        let ys = caret.map(|p| p.1);
        let (l, r) = (xs.iter().copied().fold(f32::MAX, f32::min), xs.iter().copied().fold(f32::MIN, f32::max));
        let (t, b) = (ys.iter().copied().fold(f32::MAX, f32::min), ys.iter().copied().fold(f32::MIN, f32::max));
        Bounds::new(point(px(l), px(t)), size(px(r - l), px(b - t)))
    }

    /// The caret in the window (for the input method's candidate window).
    pub fn caret_bounds(&self) -> Option<Bounds<Pixels>> {
        if let Some((Some(caret), _)) = self.caret_marks().and_then(|m| m.polygons(true)) {
            // Around the (perhaps turned) caret.
            return Some(Self::quad_bounds(caret));
        }
        // Before the text has been painted: worked out from the text and the frame (`text_geometry`).
        let edit = self.text_editing()?;
        let (frame, scale) = self.edited_frame()?;
        let body = self.edited_body().cloned().or_else(|| edit.cell.is_none().then(|| self.body_typed_into(edit.shape)))?;
        Some(self.text_geometry(&body, frame, scale, edit.caret, edit.range())?.caret)
    }
}

/// The caret and the selection of the edited text, painted where its
/// characters were painted (`TextPositions`, written as the text is drawn).
#[derive(Clone)]
pub struct CaretMarks {
    positions: crate::render::rich_text::TextPositions,
    /// The characters of each paragraph drawn.
    lengths: Vec<usize>,
    /// The caret shown (none while text is selected).
    caret: Option<usize>,
    selection: Range<usize>,
}

impl CaretMarks {
    /// These marks with the caret at character `index` and nothing selected (the rectangle of a character asked by the input method).
    fn with_caret(&self, index: usize) -> CaretMarks {
        CaretMarks { positions: self.positions.clone(), lengths: self.lengths.clone(), caret: Some(index), selection: 0..0 }
    }

    /// These marks with characters `range` as the selection and no caret (for the rectangles of a word).
    pub fn with_selection(&self, range: Range<usize>) -> CaretMarks {
        CaretMarks { positions: self.positions.clone(), lengths: self.lengths.clone(), caret: None, selection: range }
    }

    /// Each paragraph's positions, when the text drawn is this text.
    fn painted(&self) -> Option<Vec<crate::render::rich_text::ParagraphPositions>> {
        let list = self.positions.paragraphs.borrow();
        if list.len() != self.lengths.len() {
            return None;
        }
        let out: Vec<_> = list.iter().map(|p| p.borrow().clone()).collect();
        out.iter().zip(&self.lengths).all(|(p, n)| p.chars.len() == *n && !p.lines.is_empty()).then_some(out)
    }

    /// Where a key moves the caret from `caret` by the painted lines: up
    /// or down a line (to the same x), or to its line's start or end.
    fn line_target(&self, caret: usize, key: &str, goal: Option<f32>) -> Option<usize> {
        let list = self.painted()?;
        let starts: Vec<usize> = self.lengths.iter().scan(0, |at, n| { let s = *at; *at += n + 1; Some(s) }).collect();
        let total = self.lengths.iter().sum::<usize>() + self.lengths.len().saturating_sub(1);
        let n = starts.iter().rposition(|&s| s <= caret)?;
        let p = &list[n];
        let local = (caret - starts[n]).min(p.chars.len());
        let (x, line) = p.caret(local);
        let x = goal.unwrap_or(x);
        let l = *p.lines.get(line)?;
        // (Moving to a line of another column keeps the distance from the column's left edge.)
        let at = |n: usize, line: &crate::render::rich_text::LinePosition| starts[n] + list[n].index_in_line(x - l.left + line.left, line);
        Some(match key {
            "home" => starts[n] + l.start,
            "end" => {
                let wrapped = l.end < p.chars.len();
                let space = l.end > l.start && wrapped;
                starts[n] + if space { l.end - 1 } else { l.end }
            }
            "up" if line > 0 => at(n, &p.lines[line - 1]),
            "up" if n > 0 => at(n - 1, list[n - 1].lines.last()?),
            "up" => 0,
            "down" if line + 1 < p.lines.len() => at(n, &p.lines[line + 1]),
            "down" if n + 1 < list.len() => at(n + 1, list[n + 1].lines.first()?),
            "down" => total,
            _ => return None,
        })
    }

    /// Whether the paragraph that has the character `caret` runs from right to left (its base direction, `a:pPr/@rtl`).
    pub(crate) fn paragraph_rtl(&self, caret: usize) -> bool {
        let Some(list) = self.painted() else { return false };
        let starts: Vec<usize> = self.lengths.iter().scan(0, |at, n| { let s = *at; *at += n + 1; Some(s) }).collect();
        starts.iter().rposition(|&s| s <= caret).is_some_and(|n| list[n].rtl)
    }

    /// `rects` in the window: each a four-cornered polygon (turned with the
    /// text when it is).
    pub fn polygons(&self, caret: bool) -> Option<(Option<[(f32, f32); 4]>, Vec<[(f32, f32); 4]>)> {
        let (c, selection) = self.rects(caret)?;
        let list = self.painted()?;
        let p = list.first()?;
        let quad = |b: Bounds<Pixels>| p.corners(f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
        Some((c.map(quad), selection.into_iter().map(quad).collect()))
    }

    /// The caret (with `caret` even when text is selected: at the moving
    /// end) and the selected text's rectangles, in the text's own
    /// coordinates (the window's unless the text is turned).
    pub fn rects(&self, caret: bool) -> Option<(Option<Bounds<Pixels>>, Vec<Bounds<Pixels>>)> {
        let list = self.painted()?;
        let locate = |i: usize| {
            let mut at = 0;
            for (n, len) in self.lengths.iter().enumerate() {
                if i <= at + len {
                    return (n, i - at);
                }
                at += len + 1;
            }
            let last = self.lengths.len().saturating_sub(1);
            (last, self.lengths.get(last).copied().unwrap_or(0))
        };
        let caret_at = |i: usize| {
            let (n, local) = locate(i);
            let p = &list[n];
            let (x, line) = p.caret(local);
            let l = p.lines.get(line).or(p.lines.last())?;
            Some(Bounds::new(point(px(x), px(l.top)), size(px(1.5), px(l.height))))
        };
        let shown = self.caret.or(if caret && !self.selection.is_empty() { Some(self.selection.end) } else { None });
        let caret = shown.and_then(caret_at);
        let mut selection = Vec::new();
        if !self.selection.is_empty() {
            let (first, a) = locate(self.selection.start);
            let (last, b) = locate(self.selection.end);
            for (n, p) in list.iter().enumerate().take(last + 1).skip(first) {
                let from = if n == first { a } else { 0 };
                let to = if n == last { b } else { p.chars.len() };
                // The paragraph's end is selected too.
                let past_end = n < last;
                for line in &p.lines {
                    let (s, e) = (from.max(line.start), to.min(line.end));
                    let at_end = past_end && line.end == p.chars.len();
                    if s >= e && !(at_end && from <= line.end) {
                        continue;
                    }
                    let end_of = |i: usize| p.chars.get(i).map_or(line.x, |c| c.x + c.advance);
                    // The drawn pieces of the selected characters: characters next to each other as drawn are one rectangle, so a selection
                    // across right to left and left to right text is the rectangles of its pieces (K0129 T71).
                    let mut pieces: Vec<(f32, f32)> = Vec::new();
                    if s < e && !p.rtl && !p.chars[s..e].iter().any(|c| c.rtl) {
                        pieces.push((p.chars[s].x, end_of(e - 1)));
                    } else if s < e {
                        let mut spans: Vec<(f32, f32)> = p.chars[s..e].iter().map(|c| (c.x, c.x + c.advance)).collect();
                        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
                        for (l, r) in spans {
                            match pieces.last_mut() {
                                Some(last) if l <= last.1 + 0.5 => last.1 = last.1.max(r),
                                _ => pieces.push((l, r)),
                            }
                        }
                    } else {
                        let x = if line.end > line.start { if p.rtl { p.chars[line.end - 1].x } else { end_of(line.end - 1) } } else { line.x };
                        pieces.push((x, x));
                    }
                    if at_end {
                        // The paragraph's end mark is at the end of the line as the paragraph runs (the left of a right to left paragraph).
                        let extra = line.height * 0.25;
                        if p.rtl {
                            let first = pieces.first_mut().unwrap();
                            first.0 -= extra;
                        } else {
                            let last = pieces.last_mut().unwrap();
                            last.1 += extra;
                        }
                    }
                    for (xa, xb) in pieces {
                        selection.push(Bounds::new(point(px(xa), px(line.top)), size(px((xb - xa).max(1.0)), px(line.height))));
                    }
                }
            }
        }
        Some((caret, selection))
    }
}

/// What kind of character `c` is for moving by words: spaces, letters and digits, hiragana,
/// katakana, ideographs, and the marks between (each run of one kind is a word).
fn word_class(c: char) -> u8 {
    match c {
        // A variation selector belongs to the character before it.
        c if crate::render::rich_text::is_cluster_extender(c) => 4,
        c if c.is_whitespace() => 0,
        '\u{3041}'..='\u{309f}' => 2,
        '\u{30a0}'..='\u{30ff}' | '\u{ff66}'..='\u{ff9f}' => 3,
        '\u{4e00}'..='\u{9fff}' | '\u{3400}'..='\u{4dbf}' | '\u{3005}' => 4,
        c if c.is_alphanumeric() || c == '_' => 1,
        _ => 5,
    }
}

/// The word class of each character (K0121 F05): that of the base of its character cluster, so that a word runs on over an IVS, a combining mark, a ZWJ emoji or a flag
/// (the selectors and marks are no word of their own) and a caret that moves by words never stops inside a cluster.
// limit-ok: sized by data already in memory (the input's own length), not by a number read from a file
fn cluster_classes(chars: &[char]) -> Vec<u8> {
    let mut classes = Vec::with_capacity(chars.len());
    let mut at = 0;
    while at < chars.len() {
        let end = crate::render::rich_text::next_cluster_boundary(chars, at).max(at + 1);
        let class = word_class(chars[at]);
        classes.extend(std::iter::repeat_n(class, end - at));
        at = end;
    }
    classes
}

/// Where the caret goes from `from` by a word: to the end of the next one (`forward`), or the start of
/// the previous one, over the spaces before it.
pub fn word_boundary(chars: &[char], from: usize, forward: bool) -> usize {
    let n = chars.len();
    let cls = cluster_classes(chars);
    let mut i = from.min(n);
    if forward {
        while i < n && cls[i] == 0 {
            i += 1;
        }
        if i < n {
            let class = cls[i];
            while i < n && cls[i] == class {
                i += 1;
            }
        }
    } else {
        while i > 0 && cls[i - 1] == 0 {
            i -= 1;
        }
        if i > 0 {
            let class = cls[i - 1];
            while i > 0 && cls[i - 1] == class {
                i -= 1;
            }
        }
    }
    i
}

/// Windows' Ctrl+→: the start of the next word (over the rest of this one and the spaces after it); Ctrl+←: the start of this word, or of the
/// previous one at its start (PowerPoint for Windows, 2026-11-18, #210: where it breaks a Japanese run into words is its dictionary's, not the
/// character classes' here).
pub fn word_start(chars: &[char], from: usize, forward: bool) -> usize {
    let n = chars.len();
    let cls = cluster_classes(chars);
    let mut i = from.min(n);
    if forward {
        if i < n {
            let class = cls[i];
            while i < n && cls[i] == class && class != 0 {
                i += 1;
            }
        }
        while i < n && cls[i] == 0 {
            i += 1;
        }
        i
    } else {
        word_boundary(chars, from, false)
    }
}

/// Windows' Ctrl+↑ / Ctrl+↓ (the keys that move by lines, in horizontal text): the start of this paragraph (of the previous one when the caret is
/// at the start of this), the start of the next one (the end of the text in the last). Measured on PowerPoint for Windows in horizontal
/// and in every vertical text (#210).
pub fn paragraph_boundary(chars: &[char], from: usize, forward: bool) -> usize {
    let n = chars.len();
    let from = from.min(n);
    if forward {
        chars[from..].iter().position(|&c| c == '\n').map_or(n, |i| from + i + 1)
    } else {
        let start = chars[..from].iter().rposition(|&c| c == '\n').map_or(0, |i| i + 1);
        if from > start {
            start
        } else if start == 0 {
            0
        } else {
            chars[..start - 1].iter().rposition(|&c| c == '\n').map_or(0, |i| i + 1)
        }
    }
}

#[cfg(test)]
mod windows_key_tests {
    use super::{paragraph_boundary, word_start};

    #[test]
    fn ctrl_arrows_move_by_words_and_paragraphs_as_powerpoint_for_windows() {
        let t: Vec<char> = "あいうえ\nおかきく\nけこさし".chars().collect();
        // PowerPoint (eaVert and horizontal alike, caret 8 = after お か, 1-based Start): Ctrl+↑ to the paragraph's start 6, Ctrl+↓ to 11.
        assert_eq!(paragraph_boundary(&t, 7, false), 5);
        assert_eq!(paragraph_boundary(&t, 7, true), 10);
        // At a paragraph's start the previous one's; at the first, 0; in the last, the end of the text.
        assert_eq!(paragraph_boundary(&t, 5, false), 0);
        assert_eq!(paragraph_boundary(&t, 0, false), 0);
        assert_eq!(paragraph_boundary(&t, 11, true), t.len());
        let w: Vec<char> = "Hello, world  です".chars().collect();
        assert_eq!(word_start(&w, 0, true), 5);
        assert_eq!(word_start(&w, 5, true), 7);
        assert_eq!(word_start(&w, 7, true), 14);
        assert_eq!(word_start(&w, 14, false), 7);
    }
}

#[cfg(test)]
mod word_tests {
    use super::word_boundary;

    #[test]
    fn caret_moves_by_words() {
        let t: Vec<char> = "Hello, world  です。カタカナ漢字".chars().collect();
        assert_eq!(t.len(), 23);
        // Forward: to the end of the next word, over the spaces.
        let forward: Vec<usize> = [0, 5, 6, 12, 16, 17, 21].iter().map(|&i| word_boundary(&t, i, true)).collect();
        assert_eq!(forward, [5, 6, 12, 16, 17, 21, 23]);
        // Back: to the start of the previous one.
        let back: Vec<usize> = [14, 23, 21, 7, 0].iter().map(|&i| word_boundary(&t, i, false)).collect();
        assert_eq!(back, [7, 21, 17, 5, 0]);
    }
}

/// What the typed `word` is corrected to (自動修正): by the AutoCorrect all the formats share (`shell::autocorrect`: its
/// list, the case of the word kept, two initial capitals…). `None` for a word it leaves as it is.
fn autocorrection(word: &str) -> Option<String> {
    let settings = crate::autocorrect::settings();
    if !settings.as_you_type {
        return None;
    }
    let corrected = settings.correct_word(word, false);
    (corrected != word).then_some(corrected)
}

#[cfg(test)]
mod autocorrect_tests {
    use super::autocorrection;

    #[test]
    fn the_table_corrects_what_it_knows() {
        assert_eq!(autocorrection("teh").as_deref(), Some("the"));
        assert_eq!(autocorrection("Teh").as_deref(), Some("The"));
        assert_eq!(autocorrection("(c)").as_deref(), Some("©"));
        assert_eq!(autocorrection("i").as_deref(), Some("I"));
        assert_eq!(autocorrection("I"), None);
        assert_eq!(autocorrection("the"), None);
        assert_eq!(autocorrection("日本語"), None);
    }
}

/// The address `word` is, if it is a web address (`http://`, `https://`, `www.`) or a mail address.
fn autolink_target(word: &str) -> Option<String> {
    let lower = word.to_ascii_lowercase();
    let rest = |prefix: &str| lower.strip_prefix(prefix).is_some_and(|r| r.len() >= 3 && r.contains('.') && r.is_ascii());
    if rest("http://") || rest("https://") {
        return Some(word.to_string());
    }
    if lower.starts_with("www.") && lower.len() > 6 && lower.is_ascii() && lower[4..].contains('.') {
        return Some(format!("http://{word}"));
    }
    if let Some((local, domain)) = word.split_once('@')
        && !local.is_empty()
        && local.chars().all(|c| c.is_ascii_alphanumeric() || "._%+-".contains(c))
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && domain.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))
    {
        return Some(format!("mailto:{word}"));
    }
    None
}

#[cfg(test)]
mod autolink_tests {
    use super::autolink_target;

    #[test]
    fn web_and_mail_addresses_are_found() {
        assert_eq!(autolink_target("https://example.com/a").as_deref(), Some("https://example.com/a"));
        assert_eq!(autolink_target("www.example.jp").as_deref(), Some("http://www.example.jp"));
        assert_eq!(autolink_target("taro@example.co.jp").as_deref(), Some("mailto:taro@example.co.jp"));
        for not in ["example", "http://", "www.", "a@b", "@example.com", "100.5", "日本語.jp"] {
            assert_eq!(autolink_target(not), None, "{not}");
        }
    }
}

#[cfg(test)]
mod k0121_f05_tests {
    use super::{word_boundary, word_start};
    use crate::render::rich_text::{next_cluster_boundary, prev_cluster_boundary};

    /// K0121 F05: a caret that moves by words (Ctrl+arrows, and the ends of a double-click word, `word_boundary`) never stops inside a character cluster, and a word runs on over the
    /// marks and selectors of its characters.
    #[test]
    fn word_moves_never_stop_inside_a_cluster() {
        let samples = [
            "\u{845B}\u{E0100}", "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}", "\u{1F1EF}\u{1F1F5}", "1\u{FE0F}\u{20E3}", "e\u{301}", "\u{304B}\u{3099}", "\u{1F44D}\u{1F3FD}",
        ];
        for sample in samples {
            let text: Vec<char> = format!("ab {sample}cd {sample} {sample}{sample}").chars().collect();
            let on_boundary = |i: usize| i == 0 || i >= text.len() || next_cluster_boundary(&text, prev_cluster_boundary(&text, i)) == i;
            for from in (0..=text.len()).filter(|&i| on_boundary(i)) {
                for forward in [true, false] {
                    for to in [word_boundary(&text, from, forward), word_start(&text, from, forward)] {
                        assert!(on_boundary(to), "{sample:?}: from {from} {forward} to {to} is inside a cluster");
                    }
                }
            }
        }
        // A word runs on over a combining mark: "é" and "abc" are one.
        let text: Vec<char> = "e\u{301}abc d".chars().collect();
        assert_eq!(word_boundary(&text, 0, true), 5);
    }
}

/// Whether `path` is a picture file accepted by drag-and-drop (delegates to the single authoritative list in `document_types`, K0230 T12).
pub fn is_dropped_picture(path: &std::path::Path) -> bool {
    ibis_formats::document_types::is_picture_path(path)
}
