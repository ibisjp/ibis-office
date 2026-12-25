// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The ascent and descent of the fonts that draw a metafile's text, for `ibis-emf` (the baseline of a string, the height
//! of a line): from the font's file as Office takes them (`font_metrics::font_file_metrics`), else those of the typeface
//! Office has (`font_metrics::office_metrics`) when it is not installed.

use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

use gpui_kit::*;

use crate::font_metrics::{font_file_metrics, office_metrics};

struct Source {
    text_system: Arc<TextSystem>,
    installed: HashSet<String>,
}

static SOURCE: OnceLock<Source> = OnceLock::new();

/// Hand the text system to the metafile player. Call once the app has its text system (at start-up).
pub fn install(cx: &App) {
    // Once: listing the installed fonts takes tens of milliseconds, and every opened document (every page of the master
    // view) calls this.
    if SOURCE.get().is_some() {
        return;
    }
    let text_system = cx.text_system().clone();
    let installed = text_system.all_font_names().into_iter().collect();
    if SOURCE.set(Source { text_system, installed }).is_ok() {
        ibis_emf::set_font_metrics(metrics);
    }
}

/// The file of the installed typeface `name`, its index in a collection, and its variable-font axis coordinates;
/// `None` where this PC has not the typeface or the text system is not handed over yet (K0192 R10). Only the typeface itself: a cross-system stand-in of another
/// design (#446's metric aliases, K0273's rows: `typeface_lookup::resolve_font_for_measures`) would give the stand-in's measures, and every caller measures (GDI's text metrics, hinted advances, the family).
pub fn face_file_with_variations(name: &str) -> Option<(Arc<Vec<u8>>, u32, Vec<([u8; 4], f32)>)> {
    let source = SOURCE.get()?;
    let installed = crate::shape_view::system_font_names().unwrap_or(&source.installed); // typeface-ok: the list handed to the one lookup, not a name looked for
    let (family, weight, italic) = crate::typeface_lookup::resolve_font_for_measures(name.trim(), installed, None, true)?;
    let mut font = gpui_kit::font(family);
    font.weight = weight;
    if italic {
        font = font.italic();
    }
    let id = source.text_system.resolve_font(&font);
    let (data, index) = source.text_system.font_data(id)?;
    let variations = source.text_system.font_variations(id);
    Some((data, index, variations))
}

/// Whether this PC has the typeface `name` itself, by any of its names (`typeface_lookup::resolve_same_typeface`), not only a typeface of another design that stands in for it;
/// false where the text system is not handed over yet. Excel's rows ask it (`font_metrics::excel_row_metrics_by`, GitHub issue #305 T22). The same lookup as `Resources`'
/// (`typeface_lookup::resolve_same_typeface`, its `Fonts::itself`), here for GDI's metrics where GDI is not there (`font_metrics::face_gdi_metrics`), which `ibis_formats` calls
/// by a function pointer with no `Resources` (the PC's own list, as `face_file`).
pub fn has_typeface_itself(name: &str) -> bool {
    let Some(source) = SOURCE.get() else { return false };
    let installed = crate::shape_view::system_font_names().unwrap_or(&source.installed); // typeface-ok: the list handed to the one lookup, not a name looked for
    crate::typeface_lookup::resolve_same_typeface(name.trim(), installed, None, true).is_some()
}

/// The file of the installed typeface `name`'s regular face and its index in a collection; `None` where this PC has not the typeface (GitHub issue #364: what GDI files a
/// face's family by, `font_metrics::face_class`) or the text system is not handed over yet.
pub fn face_file(name: &str) -> Option<(Arc<Vec<u8>>, u32)> {
    let (data, index, _) = face_file_with_variations(name)?;
    Some((data, index))
}

/// The ascent and descent as fractions of the em size.
pub fn metrics(face: &str, bold: bool, italic: bool) -> Option<(f64, f64)> {
    let source = SOURCE.get()?;
    // The typeface itself and the stand-ins 0.8.12 measured by (K0273's metrics): a cross-system stand-in falls to the table of the typefaces Office ships.
    let installed = crate::shape_view::system_font_names().unwrap_or(&source.installed); // typeface-ok: the list handed to the one lookup, not a name looked for
    let found = if let Some((family, mut weight, face_italic)) = crate::typeface_lookup::resolve_font_for_measures(face, installed, None, true) {
        let named_weight = crate::shape_view::strip_weight_suffix(face).is_some()
            || weight != FontWeight::NORMAL;
        if bold && (!named_weight || weight < FontWeight::SEMIBOLD) {
            weight = FontWeight::BOLD;
        }
        let mut font = gpui_kit::font(family);
        font.weight = weight;
        if italic || face_italic {
            font = font.italic();
        }
        let id = source.text_system.resolve_font(&font);
        source.text_system.font_data(id).and_then(|(data, index)| font_file_metrics(&data, index))
    } else {
        None
    };
    found
        .or_else(|| office_metrics(face))
        .or_else(|| crate::shape_view::strip_weight_suffix(face).and_then(|(base, _)| office_metrics(base)))
        .map(|(a, d)| (f64::from(a), f64::from(d)))
}
