// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What the workbook asks of the exporter and cannot name (the exporter calls all three formats, so it is the app's): where a
//! worksheet breaks into pages, for the page break lines of the sheet and the page layout view. The app hands the function over
//! when it starts (`register`, from `ibis_office_app::register_hooks`), as for the drawing crate's `shape_view::format_hooks`
//! (tasks/doc/crate-split-plan.md, 18).

#[cfg(all(any(target_os = "macos", target_os = "linux", target_os = "windows"), feature = "export"))]
use crate::render::shape_view::Resources;
#[cfg(all(any(target_os = "macos", target_os = "linux", target_os = "windows"), feature = "export"))]
use ibis_doc_model::{EmuRect, Presentation, Slide};

/// The pages a worksheet prints on (as spans of the slide, EMU) and the scale it prints at (the app's `export.rs`, `preview_pages`).
#[cfg(all(any(target_os = "macos", target_os = "linux", target_os = "windows"), feature = "export"))]
pub(crate) type PreviewPages = fn(&Presentation, &Slide, &Resources) -> (f64, Vec<EmuRect>);

#[cfg(all(any(target_os = "macos", target_os = "linux", target_os = "windows"), feature = "export"))]
static PREVIEW_PAGES: std::sync::OnceLock<PreviewPages> = std::sync::OnceLock::new();

/// Hand over the exporter's page breaks. The first call counts; a later one is ignored.
#[cfg(all(any(target_os = "macos", target_os = "linux", target_os = "windows"), feature = "export"))]
pub fn register(preview_pages: PreviewPages) {
    let _ = PREVIEW_PAGES.set(preview_pages);
}

#[cfg(all(any(target_os = "macos", target_os = "linux", target_os = "windows"), feature = "export"))]
type Pages = std::rc::Rc<(f64, Vec<EmuRect>)>;

/// What the pages depend on: the sheets' cells (the content's id: not the sheet's allocation, which a view change as the zoom or the view's kind makes new), their columns and rows, the
/// styles and merges the text is measured by, what is printed and where (the print area, the paper, the margins, the scale and the manual breaks), the slide's size, the workbook's print
/// titles and default style, and what the text is measured with.
#[cfg(all(any(target_os = "macos", target_os = "linux", target_os = "windows"), feature = "export"))]
#[derive(PartialEq)]
struct PagesKey {
    sheets: Vec<u64>,
    slide: String,
    workbook: String,
    measure: usize,
}

/// A number that is the same for the same pages: what of a sheet decides where its pages break and what is on them.
#[cfg(all(any(target_os = "macos", target_os = "linux", target_os = "windows"), feature = "export"))]
fn sheet_fingerprint(sheet: &ibis_doc_model::Sheet) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    sheet.cells.content_id().hash(&mut h);
    sheet.cells.len().hash(&mut h);
    sheet.columns.hash(&mut h);
    sheet.rows.hash(&mut h);
    sheet.default_row.hash(&mut h);
    sheet.default_column.hash(&mut h);
    sheet.custom_rows.hash(&mut h);
    sheet.custom_columns.hash(&mut h);
    format!("{:?}{:?}{:?}{:?}{:?}", sheet.styles, sheet.merges, sheet.print, sheet.print_area, (&sheet.measured_rows, &sheet.default_row_rule, &sheet.rows_as_saved)).hash(&mut h);
    h.finish()
}

#[cfg(all(any(target_os = "macos", target_os = "linux", target_os = "windows"), feature = "export"))]
ibis_tls::thread_local! {
    /// The last pages worked out (a few: a workbook's sheets).
    static PAGES: std::cell::RefCell<Vec<(PagesKey, Pages)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The pages of the slide's sheets, worked out again only when something they depend on changed (a frame, a scroll, a zoom and a move of the cell do not change them): a sheet of
/// 600 000 cells has about a thousand pages, and the preview used to work them out twice in every frame (#104).
#[cfg(all(any(target_os = "macos", target_os = "linux", target_os = "windows"), feature = "export"))]
pub fn preview_pages(presentation: &Presentation, slide: &Slide, resources: &Resources) -> Pages {
    let f = PREVIEW_PAGES
        .get()
        .expect("ibis-office-xlsx: the exporter's page breaks are not registered (call ibis_office_app::register_hooks() first)");
    let timing = ibis_office_base::clock::debug_timing::start();
    let sheets: Vec<&std::sync::Arc<ibis_doc_model::Sheet>> = slide.shapes.iter().filter_map(|s| match &s.kind {
        ibis_doc_model::ShapeKind::Sheet(sheet) => Some(sheet),
        _ => None,
    }).collect();
    let workbook = presentation.workbook.as_ref().map(|w| format!("{:?} {:?}", w.default_style, w.names.iter().filter(|n| n.name.eq_ignore_ascii_case("_xlnm.Print_Titles")).map(|n| (n.sheet, n.formula.clone())).collect::<Vec<_>>())).unwrap_or_default();
    let key = PagesKey {
        sheets: sheets.iter().map(|s| sheet_fingerprint(s)).collect(),
        slide: format!("{:?}{:?}", slide.id, slide.size),
        workbook,
        measure: resources.layout_generation.wrapping_add((crate::render::shape_view::fonts_generation() as usize).wrapping_mul(0x9E37_79B1)),
    };
    ibis_office_base::clock::debug_timing::report("preview_pages: key", timing);
    if let Some(found) = PAGES.with(|cache| cache.borrow().iter().find(|(k, _)| *k == key).map(|(_, pages)| pages.clone())) {
        return found;
    }
    note_computed();
    let pages: Pages = std::rc::Rc::new(f(presentation, slide, resources));
    PAGES.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.len() >= 4 {
            cache.remove(0);
        }
        cache.push((key, pages.clone()));
    });
    pages
}

/// How many times the pages were worked out (a count the scenarios read: a frame, a zoom or a scroll must not work them out again, #104).
static COMPUTED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// How many times the pages were worked out so far.
pub fn preview_pages_computed() -> usize {
    COMPUTED.load(std::sync::atomic::Ordering::Relaxed)
}

pub(crate) fn note_computed() {
    COMPUTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// What the last frame of the page break preview built, for the scenarios: the number marks (the page's width and height on the screen, rounded, and the size of its text) and
/// the lines.
#[derive(Clone, Debug, Default)]
pub struct PreviewBuilt {
    pub numbers: Vec<(i32, i32, f32)>,
    pub lines: usize,
}

static LAST_BUILT: std::sync::Mutex<PreviewBuilt> = std::sync::Mutex::new(PreviewBuilt { numbers: Vec::new(), lines: 0 });

pub fn last_preview_built() -> PreviewBuilt {
    LAST_BUILT.lock().map(|b| b.clone()).unwrap_or_default()
}

pub(crate) fn note_built(built: PreviewBuilt) {
    if let Ok(mut last) = LAST_BUILT.lock() {
        *last = built;
    }
}
