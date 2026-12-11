// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What a click on a shape does, for the three screens (GitHub issue #366, the user's rule in issues F238, the test design
//! `tasks/doc/test-design/issue-366-shape-click.md`): the one decision. The document's, the sheet's and the slide's views say what was
//! clicked (`ShapeClick`) and do what `decide_shape_click` answers; none decides on its own whether a click edits a shape's text (the
//! rule test `shell::issue366_t21_one_function_decides_what_a_click_on_a_shape_does` keeps it so).
//!
//! - A text box (and a placeholder of a slide, D3): a click inside it edits its text, with or without letters in it, beside them too.
//! - Any other shape that holds text: a click on its letters edits it at the point; a click beside them, or on a shape with no letters,
//!   selects it (the white handles; Delete removes it). A double click edits it (an empty one, or beside its letters: D4).
//! - A line, a connector, a picture, a chart, a table: a click selects (a table's cell is edited by its own second click: D6).
//! - A click on the frame's band (`selection_handles::BORDER_SLOP_PX`), and a click with Shift or Ctrl (⌘), only select.
//! - A group: the first click selects the whole group; a click on one of its shapes once the group is selected selects that shape
//!   alone (D5); from then on the shape is clicked as any other.
//!
//! The answer for one click is given when the mouse goes up without moving (a press and a drag move the shape: R14, D9); a double
//! click's second press asks with `clicks: 2`.

use ibis_doc_model::{Shape, ShapeKind, TextBody};

/// How far (window pixels) round a line's letters a click is still on them: the band of a frame's border (`BORDER_SLOP_PX`), so that
/// a click on the edge of a letter edits and a click a few pixels off it selects, at every zoom.
pub const LETTER_SLOP_PX: f32 = crate::selection_handles::BORDER_SLOP_PX;

/// What a shape is to a click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickKind {
    /// A text box: a click inside edits its text.
    TextBox,
    /// A slide's placeholder (タイトル, 本文): as a text box (D3).
    Placeholder,
    /// A shape that holds text (a rectangle, an ellipse, a callout…): a click on its letters edits, beside them or with none selects.
    Shape,
    /// A shape with no text of its own (a line, a connector, a picture, a chart, a table, a control): a click selects.
    NoText,
}

/// Where the click is against the shape's letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Letters {
    /// The shape has no letters (no text, an empty one, line breaks or white space only: D2).
    None,
    /// It has letters, and the click is not on them.
    Beside,
    /// The click is on its letters (`TextPositions::on_letters`).
    On,
}

/// The shape's group, against what is selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InGroup {
    /// Not in a group, or it is the shape selected alone (a click into its group already took it).
    No,
    /// In a group not selected: the click selects the whole group.
    GroupNotSelected,
    /// In a group that is selected as a whole: the click selects this shape alone.
    GroupSelected,
}

/// One click on a shape, as the screen saw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeClick {
    pub kind: ClickKind,
    pub letters: Letters,
    /// On the band of the shape's frame (K0015).
    pub on_border: bool,
    /// Shift, Ctrl or ⌘ held (`selection_handles::additive`): the click adds the shape to the selection or takes it out.
    pub additive: bool,
    /// 1 for a click (the mouse went up without moving), 2 or more for a double click's second press.
    pub clicks: usize,
    pub group: InGroup,
}

/// What the click does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickAnswer {
    /// The shape is selected (white handles).
    Select,
    /// The whole group of the shape is selected.
    SelectGroup,
    /// The shape alone is selected, out of its selected group.
    SelectMember,
    /// Its text is edited (light blue handles), the caret where it was clicked.
    EditText,
    /// The selection is changed by the screen's additive click (Shift, Ctrl, ⌘): not edited.
    ToggleSelection,
}

/// The one decision of a click on a shape (see the module).
pub fn decide_shape_click(c: ShapeClick) -> ClickAnswer {
    if c.additive {
        return ClickAnswer::ToggleSelection;
    }
    match c.group {
        InGroup::GroupNotSelected => return ClickAnswer::SelectGroup,
        InGroup::GroupSelected => return ClickAnswer::SelectMember,
        InGroup::No => {}
    }
    if c.on_border {
        return ClickAnswer::Select;
    }
    match (c.kind, c.clicks >= 2, c.letters) {
        (ClickKind::NoText, _, _) => ClickAnswer::Select,
        (ClickKind::TextBox | ClickKind::Placeholder, _, _) => ClickAnswer::EditText,
        (ClickKind::Shape, true, _) | (ClickKind::Shape, false, Letters::On) => ClickAnswer::EditText,
        (ClickKind::Shape, false, _) => ClickAnswer::Select,
    }
}

/// What `shape` is to a click: a text box, a placeholder (`placeholder`: the slide says it is one), a shape that holds text, or one with none.
/// A text box read from a file or filled or outlined is an `AutoShape` that says it was made as one (`AutoShape::text_box`).
pub fn click_kind(shape: &Shape, placeholder: bool) -> ClickKind {
    match &shape.kind {
        ShapeKind::TextBox(_) => ClickKind::TextBox,
        ShapeKind::Auto(a) if crate::shape_items::is_connector_geometry(&a.geometry) => ClickKind::NoText,
        ShapeKind::Auto(_) if placeholder => ClickKind::Placeholder,
        ShapeKind::Auto(a) if a.text_box => ClickKind::TextBox,
        ShapeKind::Auto(_) => ClickKind::Shape,
        _ => ClickKind::NoText,
    }
}

/// Whether a text has letters: a character that is not white space (D2).
pub fn has_letters(body: Option<&TextBody>) -> bool {
    body.is_some_and(|b| b.paragraphs.iter().any(|p| p.runs.iter().any(|r| r.text.chars().any(|c| !c.is_whitespace()))))
}

/// The group of a clicked shape against the selection: `whole`, the shapes of the outermost group it is in (one: no group); `selected`, the
/// selection before the press. The group counts as selected when the selection is in it alone (the whole group, or some of its shapes after a
/// click into it); a selection that reaches out of it (a group and other shapes, as after Ungroup) is not, and the click selects the group.
pub fn in_group<T: PartialEq>(whole: &[T], selected: &[T], shape: &T) -> InGroup {
    if whole.len() <= 1 || selected.len() == 1 && selected[0] == *shape {
        InGroup::No
    } else if !selected.is_empty() && selected.iter().all(|s| whole.contains(s)) {
        InGroup::GroupSelected
    } else {
        InGroup::GroupNotSelected
    }
}

/// Where the window's `point` is against `shape`'s letters, as they were last painted (`drawn`: the shape's slot of the screen's
/// `Resources::drawn_texts`). A shape with letters that were not painted (off the screen) is clicked beside them.
pub fn letters_at(shape: &Shape, drawn: Option<&crate::render::rich_text::TextPositions>, point: (f32, f32)) -> Letters {
    if !has_letters(shape.text_body()) {
        return Letters::None;
    }
    if drawn.is_some_and(|d| d.on_letters(point.0, point.1, LETTER_SLOP_PX)) { Letters::On } else { Letters::Beside }
}

/// Whether one click at a window point inside `shape` (off its border band, not in a group, no modifier) edits its text,
/// decided by `decide_shape_click` so the cursor over a shape's interior never disagrees with what a click there does
/// (GitHub issue #366 T24). `drawn` is queried lazily at paint and mouse-move time so freshly painted text positions are seen.
pub fn body_edits_predicate(
    shape: &Shape,
    placeholder: bool,
    drawn: crate::render::rich_text::DrawnTexts,
) -> std::rc::Rc<dyn Fn(gpui_kit::Point<gpui_kit::Pixels>) -> bool> {
    let kind = click_kind(shape, placeholder);
    let has_text = has_letters(shape.text_body());
    let id = shape.id;
    std::rc::Rc::new(move |at| {
        let letters = if !has_text {
            Letters::None
        } else if drawn.get(id).is_some_and(|d| d.on_letters(f32::from(at.x), f32::from(at.y), LETTER_SLOP_PX)) {
            Letters::On
        } else {
            Letters::Beside
        };
        decide_shape_click(ShapeClick { kind, letters, on_border: false, additive: false, clicks: 1, group: InGroup::No }) == ClickAnswer::EditText
    })
}

impl crate::editor::BaseEditor {
    /// A click on `shape` of the slide or the sheet shown, at the window's point `at` (`clicks`: 1 for a click, 2 for a double click's
    /// second press; `additive`: Shift, Ctrl or ⌘ held), as it stands before the press changes the selection.
    pub fn slide_shape_click(&self, shape: ibis_doc_model::ShapeId, at: gpui_kit::Point<gpui_kit::Pixels>, clicks: usize, additive: bool) -> ClickAnswer {
        let slide = self.slide();
        let Some(s) = slide.shape(shape) else { return ClickAnswer::Select };
        let selected = self.selected_ids();
        let whole = crate::group_box::selected_by_click(&slide.groups, shape);
        let group = in_group(&whole, &selected, &shape);
        let on_border = self.slide_layout().is_some_and(|layout| {
            let p = layout.to_emu(at);
            let f = s.frame;
            crate::selection_handles::on_border((f.x as f32, f.y as f32, f.width as f32, f.height as f32), s.rotation, (p.x as f32, p.y as f32), crate::selection_handles::BORDER_SLOP_PX / layout.scale)
        });
        decide_shape_click(ShapeClick {
            kind: click_kind(s, slide.placeholders.contains_key(&shape)),
            letters: letters_at(s, self.resources.drawn_texts.get(shape).as_ref(), (f32::from(at.x), f32::from(at.y))),
            on_border,
            additive,
            clicks,
            group,
        })
    }
}
