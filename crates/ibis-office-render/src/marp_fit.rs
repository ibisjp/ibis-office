// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The boxes of a Marp deck fitted to their text (GitHub #404): what `ibis_formats::marp::build` placed by the slide's margins is measured here
//! with the typefaces' own glyphs and lines, as the slide draws them (`Resources::body_extent`, the measure of every text box), never with a
//! guessed width per kind of character.
//!
//! - A box that shrinks its text on overflow (`TextAutofit::Shrink`, PowerPoint's `a:normAutofit`) gets the largest `fontScale` whose text fits in it:
//!   100 % when it fits as it is. The scales tried go down by 2.5 % (`FONT_SCALE_STEP`): every `fontScale` PowerPoint wrote in the files of `test/`
//!   (217 presentations: 92.5, 90, 85, 75, 62.5 and 50 %) is a multiple of it.
//! - A table's rows are as high as their cells' text; a table higher than its room has its text made smaller by the same steps.
//!
//! Every way a deck is opened or written runs this once (`fit`): the window as it loads the file, the command line's export, the MCP server's export
//! through the command line. A deck fitted is marked so (`MarpOrigin::fitted`); what the fitting changed is a part of what the slides were made as,
//! so saving the deck as Markdown keeps the slides not edited as they were.

use std::sync::Arc;

use ibis_doc_model::text::{TextAutofit, TextBody};
use ibis_doc_model::{EMU_PER_POINT, Presentation, ShapeKind};

use crate::shape_view::Resources;

/// The step of the scales tried, 1/1000 of a per cent (2.5 %).
pub const FONT_SCALE_STEP: u32 = 2_500;
/// The smallest scale tried (25 %): a box whose text does not fit even so is left at it.
pub const FONT_SCALE_MIN: u32 = 25_000;

/// The height (points, at one pixel to a point) of `body`'s text set `width` EMU wide, as it is drawn.
fn text_height(resources: &Resources, body: &TextBody, width: f64, text: &gpui_kit::WindowTextSystem) -> f64 {
    f64::from(resources.body_extent(body, width.max(1.0), 1.0, text).1)
}

/// The room (EMU) inside `body`'s insets of a box `width` × `height`.
fn room(body: &TextBody, width: i64, height: i64) -> (f64, f64) {
    ((width - body.insets.left - body.insets.right) as f64, (height - body.insets.top - body.insets.bottom) as f64 / EMU_PER_POINT as f64)
}

/// The largest scale (of `FONT_SCALE_STEP`s, from 100 %) at which `body` fits a box `width` × `height` EMU.
pub fn fitting_scale(resources: &Resources, body: &TextBody, width: i64, height: i64, text: &gpui_kit::WindowTextSystem) -> u32 {
    let (inner_w, inner_h) = room(body, width, height);
    let mut trial = body.clone();
    let mut scale = 100_000;
    loop {
        trial.font_scale = scale;
        if scale <= FONT_SCALE_MIN || text_height(resources, &trial, inner_w, text) <= inner_h {
            return scale;
        }
        scale -= FONT_SCALE_STEP;
    }
}

/// Whether `body` at its own scale fits a box `width` × `height` EMU.
pub fn fits(resources: &Resources, body: &TextBody, width: i64, height: i64, text: &gpui_kit::WindowTextSystem) -> bool {
    let (inner_w, inner_h) = room(body, width, height);
    text_height(resources, body, inner_w, text) <= inner_h
}

/// Fit every shrinking text box (`TextAutofit::Shrink`) and table in `presentation` to its frame using real glyph metrics.
pub fn fit_shrink_boxes(presentation: &mut Presentation, resources: &Resources) {
    let text = resources.window_text_system();
    for slide in &mut presentation.slides {
        for shape in &mut slide.shapes {
            let (w, h) = (shape.frame.width, shape.frame.height);
            match &mut shape.kind {
                ShapeKind::TextBox(body) if body.autofit == TextAutofit::Shrink => body.font_scale = fitting_scale(resources, body, w, h, &text),
                ShapeKind::Auto(auto) => {
                    if let Some(body) = auto.text.as_mut().filter(|b| b.autofit == TextAutofit::Shrink) {
                        body.font_scale = fitting_scale(resources, body, w, h, &text);
                    }
                }
                ShapeKind::Table(table) => {
                    // The rows' heights at a scale of the text (the cells' runs at that size).
                    let heights = |table: &ibis_doc_model::table::Table, scale: u32| -> Vec<i64> {
                        table
                            .rows
                            .iter()
                            .map(|row| {
                                row.cells
                                    .iter()
                                    .zip(&table.columns)
                                    .map(|(cell, column)| {
                                        let mut body = cell.text.clone();
                                        body.font_scale = scale;
                                        let (inner_w, _) = room(&body, *column, 0);
                                        (text_height(resources, &body, inner_w, &text) * EMU_PER_POINT as f64).ceil() as i64 + body.insets.top + body.insets.bottom
                                    })
                                    .max()
                                    .unwrap_or(0)
                            })
                            .collect()
                    };
                    let mut scale = 100_000;
                    let mut rows = heights(table, scale);
                    while scale > FONT_SCALE_MIN && rows.iter().sum::<i64>() > h {
                        scale -= FONT_SCALE_STEP;
                        rows = heights(table, scale);
                    }
                    // A table has no scale of its own: its cells' text is set at the size found.
                    if scale < 100_000 {
                        for cell in table.rows.iter_mut().flat_map(|r| r.cells.iter_mut()) {
                            let size = |hundredths: u32| (ibis_doc_model::autofit_font_size_pt(hundredths as f32 / 100.0, scale) * 100.0).round() as u32;
                            cell.text.style.font_size = size(cell.text.style.font_size);
                            for paragraph in &mut cell.text.paragraphs {
                                for run in &mut paragraph.runs {
                                    run.style.font_size = run.style.font_size.map(size);
                                }
                                paragraph.end_style.font_size = paragraph.end_style.font_size.map(size);
                            }
                        }
                    }
                    for (row, height) in table.rows.iter_mut().zip(&rows) {
                        row.height = *height;
                    }
                    shape.frame.height = rows.iter().sum::<i64>();
                }
                _ => {}
            }
        }
    }
}

/// Fit the boxes of `presentation`, a Marp deck not yet fitted (nothing else is changed); `true` when it was one.
pub fn fit(presentation: &mut Presentation, resources: &Resources) -> bool {
    let Some(origin) = presentation.marp.clone().filter(|o| !o.fitted) else { return false };
    fit_shrink_boxes(presentation, resources);
    // What the slides are made as now: the fitted slides.
    let mut origin = (*origin).clone();
    for own in &mut origin.slides {
        if let Some(slide) = presentation.slides.iter().find(|s| s.id == own.id) {
            own.built = slide.clone();
        }
    }
    origin.fitted = true;
    presentation.marp = Some(Arc::new(origin));
    true
}
