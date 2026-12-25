// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The handles at the two ends of the selected text of a text being edited (a shape's, a cell's), for a touch screen (K0116; a document's own selection has its in
//! `ibis-office-docx`'s `touch_handles.rs`): as an iOS text area has them, a bar along the line at the left edge of the selection's start with a knob **above** it, and a bar
//! at the right edge of its end with a knob **below** it. A finger that goes down within `reach` pixels of a knob (22: 44 across, Apple's guide for a touch target) is the page's mouse with the
//! shift key held: the other end is the anchor and the dragged end follows the finger, as the line the bar is on says (the knob is held off the line).
use crate::editor::BaseEditor;
use crate::touch_handle_art::Bar;
use gpui_kit::*;

/// One handle of the edited text: whether it is the start's, its bar (window pixels: level, or slanted along a turned text), the middle of its knob and of its line, and the character offset of its end.
pub struct TextHandle {
    pub is_start: bool,
    pub bar: Bar,
    pub knob: Point<Pixels>,
    pub line: Point<Pixels>,
    /// The top and the bottom of the bar (window pixels): where it ends highest and lowest.
    pub top: f32,
    pub bottom: f32,
    pub offset: usize,
}

impl TextHandle {
    fn new(is_start: bool, bar: Bar, offset: usize) -> Self {
        let (knob, line) = (bar.knob(), bar.middle());
        Self { is_start, bar, knob: point(px(knob.0), px(knob.1)), line: point(px(line.0), px(line.1)), top: bar.a.1.min(bar.b.1), bottom: bar.a.1.max(bar.b.1), offset }
    }
}

impl BaseEditor {
    /// The two handles of the edited text's selection (a range of at least a character, in horizontal lines): none while an input method composes, with no range, or when the text is turned.
    pub fn touch_text_handles(&self) -> Vec<TextHandle> {
        // (Not over a slide show, which is drawn in the window's place: the text's selection stays under it.)
        if !self.is_touch_device() || crate::format::with_format!(self, show_in_main(self)) {
            return Vec::new();
        }
        // A text a format edits by itself (a worksheet's cell) says where its ends are.
        if self.text_editing().is_none() {
            return crate::format::with_format!(self, touch_text_ends(self))
                .into_iter()
                .map(|(is_start, x, top, bottom)| TextHandle::new(is_start, Bar::level(is_start, x, top, bottom), 0))
                .collect();
        }
        let Some(edit) = self.text_editing().filter(|e| e.marked.is_none() && !e.range().is_empty()) else { return Vec::new() };
        let range = edit.range();
        let Some(marks) = self.caret_marks() else { return Vec::new() };
        let Some((_, quads)) = marks.polygons(false) else { return Vec::new() };
        let (Some(first), Some(last)) = (quads.first(), quads.last()) else { return Vec::new() };
        // Corners, in the text's own order: top left, top right, bottom right, bottom left (a turned text, a rotated shape's or a vertical one's, has them turned with it). The start's bar is the left
        // edge of the first rectangle with its knob off the top end, the end's the right edge of the last with its knob off the bottom end: slanted along the text when it is.
        let start = Bar { a: first[0], b: first[3] };
        let end = Bar { a: last[2], b: last[1] };
        vec![TextHandle::new(true, start, range.start), TextHandle::new(false, end, range.end)]
    }

    /// The handles as elements placed by window pixels (put once in the window's root, over everything that is not a menu or a dialog).
    pub fn touch_text_handle_elements(&self) -> Vec<AnyElement> {
        let colour = hsla(0.58, 0.9, 0.5, 1.0);
        self.touch_text_handles().into_iter().map(|h| crate::touch_handle_art::element(h.bar, colour)).collect()
    }

    /// A finger that goes down at `position`: when it is within `reach` pixels of a knob, that handle is taken: the other end becomes the anchor and this one the caret, and the answer
    /// is how far the finger's place is from the line the bar is on (the drag is sent at the line's place).
    pub fn touch_grab_text_handle(&mut self, position: Point<Pixels>, reach: f32) -> Option<Point<Pixels>> {
        let handles = self.touch_text_handles();
        let d = |h: &TextHandle| (f32::from(position.x - h.knob.x)).powi(2) + (f32::from(position.y - h.knob.y)).powi(2);
        let grabbed = handles.iter().filter(|h| d(h).sqrt() <= reach).min_by(|a, b| d(a).total_cmp(&d(b)))?;
        let other = handles.iter().find(|h| h.is_start != grabbed.is_start)?;
        let (anchor, caret) = (other.offset, grabbed.offset);
        let edit = self.text_editing_mut()?;
        edit.anchor = anchor;
        edit.caret = caret;
        Some(point(grabbed.line.x - position.x, grabbed.line.y - position.y))
    }
}
