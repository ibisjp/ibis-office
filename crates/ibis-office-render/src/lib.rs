// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Drawing the document model: shapes, text, charts, tables and pictures,
//! shared by the views of every format (and the export).
//!
//! Depends on: `ibis-office-base` (and the model crates). Nothing above it: what a format draws as a shape (a worksheet, a page
//! of a document) is asked of the format through `shape_view::format_hooks`, whose functions the app hands over when it starts (`register_hooks.rs`).
//! Known compromise of the split (stage 1): every module and most items are `pub` (they were `pub(crate)`); narrow them to what
//! the other crates use when the formats are cut out.

pub mod chart_view;
pub mod map_view;
#[cfg(target_os = "macos")]
mod mac_face_weight;
pub mod fallback_widths;
pub mod font_metrics;
pub(crate) mod glyph_outline;
pub mod glyph_text;
#[cfg(target_family = "wasm")]
pub mod browser_raster;
pub mod bevel;
pub(crate) mod blur_shadow;
pub use blur_shadow::bgra_picture;
pub mod metafile_fonts;
pub mod picture_svg;
pub(crate) mod soft_edge;
pub mod cmyk_jpeg;
pub use ibis_office_base::picture_cache;

/// What a scenario's pictures leave in the process (the caches of the main thread, the limit and the switch of the tests): the next scenario starts from the application's own start.
pub fn forget_pictures_for_test() {
    blur_shadow::forget_all();
    soft_edge::forget_all();
    shape_view::forget_pattern_pictures();
    web_image::forget_all();
    web_image::set_fetcher(None);
    ibis_office_base::picture_cache::set_limit(ibis_office_base::picture_cache::DEFAULT_LIMIT);
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
}
pub mod drawn_once;
pub mod preload;
#[cfg(target_family = "wasm")]
pub(crate) mod browser_shrink;
/// The pictures read at the size they are shown at: the code is in `ibis-pixels` (the readers of XPS, OFD, DocuWorks, DICOM and the thumbnails call it too); this is the name the render crate always had.
pub mod shrink_decode {
    pub use ibis_pixels::*;
}
pub mod gradient;
pub mod line_break;
pub(crate) mod math_font;
pub mod marp_fit;
pub mod math_view;
pub mod rich_text;
pub(crate) mod rotated_text;
pub mod shape_view;
pub(crate) mod typeface_lookup;
pub(crate) mod typeface_memo;
pub use typeface_lookup::{word_name_stand_in, word_name_stand_in_over_installed};
pub mod subset_fonts;
pub mod symbol_glyph;
#[cfg(all(test, not(target_family = "wasm")))]
mod font_file_tests;
pub mod table_view;
pub mod text_reflection;
pub mod web_image;

pub use shape_view::ColorMode;

pub mod vertical_text;
pub mod wordart_vertical;
pub mod ime_text;
pub mod markup_view;
pub mod media_player;
