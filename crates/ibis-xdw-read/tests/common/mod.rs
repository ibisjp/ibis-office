// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What the tests read of a picture command: its pixels as drawn at its own size (a `DrawPicture` is read from its file and turned), whichever way the page holds it.
#![allow(dead_code)]
use ibis_pdf::DisplayCmd;

/// `(width, height, rgba)` of a `DrawImage` or a `DrawPicture`; `None` for any other command (or a picture that does not read).
pub fn pixels(command: &DisplayCmd) -> Option<(u32, u32, Vec<u8>)> {
    match command {
        DisplayCmd::DrawImage { width, height, rgba, .. } => Some((*width, *height, rgba.clone())),
        DisplayCmd::DrawPicture { bounds, width, height, matrix, bytes } => {
            let placed = ibis_pixels::read_placed(bytes, (*width, *height), *matrix, [bounds.x0, bounds.y0, bounds.x1, bounds.y1], None).ok()?;
            Some((placed.width(), placed.height(), placed.into_raw()))
        }
        _ => None,
    }
}

pub fn is_picture(command: &DisplayCmd) -> bool {
    matches!(command, DisplayCmd::DrawImage { .. } | DisplayCmd::DrawPicture { .. })
}
