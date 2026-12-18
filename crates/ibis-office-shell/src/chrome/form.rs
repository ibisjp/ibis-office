// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Shared flowing forms and tables for panes and dialogs.
use super::*;

pub(crate) const FORM_GAP: f32 = 8.;
pub const FORM_PADDING: f32 = 12.;

pub fn panel_form() -> Div {
    // The dialog/pane host supplies FORM_PADDING exactly once.
    v_flex().gap(px(FORM_GAP)).text_sm()
}

/// The heading of a group of controls in a pane or a dialog: the standard font size of the panels, medium weight.
pub fn section_heading(label: impl Into<SharedString>) -> Div {
    div().text_sm().font_weight(FontWeight::MEDIUM).text_color(rgb(TEXT)).child(label.into())
}

/// An explanation under a control or a heading: the standard font size of the panels, in the secondary colour.
pub fn panel_note(label: impl Into<SharedString>) -> Div {
    div().text_sm().text_color(rgb(TEXT_SECONDARY)).child(label.into())
}

/// An absent message contributes neither a line box nor a flex gap.
pub fn panel_message(message: &str) -> Option<Div> {
    (!message.is_empty()).then(|| {
        div()
            .text_sm()
            .child(SharedString::from(message.to_string()))
    })
}

