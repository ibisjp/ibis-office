// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Pages written as a vector PDF from what GPUI painted (its
//! `PaintRecord`s): text as text in the fonts it was drawn with (subset and
//! embedded, with the characters for copying and searching), shapes as
//! paths, pictures as images. A blurred shadow (a drop shadow, a soft edge, a glow) is a picture of its blur (as PowerPoint writes one: a bitmap
//! with an alpha mask, PDF having no blur); an inner shadow is the same picture of the blur of what is not in its hole, cut to the shape.
//!
//! The records are in logical pixels from the page's top-left corner; each
//! page is scaled to its size in points.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::{Background, BorderStyle, Bounds, Corners, FontId, Hsla, OutlineVerb, PaintRecord, Pixels, Rgba, TextSystem};
use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{Path, PathBuilder, Point, Size, Transform};
use krilla::image::Image;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use crate::export_print::PaintKind;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, LinearGradient, SpreadMethod, Stop, Stroke, StrokeDash};
use krilla::surface::Surface;
use krilla::text::{Font, GlyphId, KrillaGlyph};

/// The axis values (OpenType tag, value) a variable font is drawn at; empty for a font that is not variable.
pub type Variations = Vec<([u8; 4], f32)>;

/// How far a synthetic italic slants (x by this much of y), and the width of a synthetic bold's outline in ems: as the
/// screen draws them (the macOS text system).
const SYNTHETIC_SLANT: f32 = 0.2;
const SYNTHETIC_BOLD_STROKE: f32 = 0.035;

/// A page to write: its records, the window's width in logical pixels and
/// device pixels per logical one, and its size in points.
struct PendingPage {
    page_pt: (f32, f32),
    /// The page's number in its document (from 1; the slide's or the document page's), when the caller said: where a link to a page goes to.
    number: Option<usize>,
    /// The hyperlinks on the page (`/Subtype /Link` annotations).
    links: Vec<PageLink>,
    /// What the page is made of, in order: one window's records for a slide's page, several for a handout or notes page.
    layers: Vec<Layer>,
}

/// Where a link on a page goes.
#[derive(Clone, Debug, PartialEq)]
pub enum LinkTo {
    /// An address outside the file (`/URI`: a web page, a `mailto:`).
    Url(String),
    /// A place of the document: the page numbered `number` (the numbers given with `link_last_page`) and the point (`x`, `y`) on it, in points from its top left (the PDF
    /// has them as whole numbers, as Word's and PowerPoint's do: `x` rounded down and the height above the page's bottom rounded down).
    Page { number: usize, x: f32, y: f32 },
}

/// The point of a link's destination (`x`, `y` in points from the page's top left on a page `page_height` high) as the PDF writes it (whole numbers: `x` rounded down, the
/// height above the page's bottom rounded down), in points from the top left again.
fn link_destination(page_height: f32, x: f32, y: f32) -> (f32, f32) {
    let up = (page_height - y).floor().clamp(0.0, page_height.floor());
    (x.max(0.0).floor(), page_height - up)
}

/// A clickable stretch of a page, in points from its top left.
#[derive(Clone, Debug, PartialEq)]
pub struct PageLink {
    pub rect: (f32, f32, f32, f32),
    pub to: LinkTo,
}

/// What a window painted (`records`), put on a page: its logical pixel is `k` points, its top left is at `origin` points of the page,
/// and only what is inside `clip` (x, y, width, height in points of the page) shows.
pub struct Layer {
    pub records: Vec<PaintRecord>,
    /// Device pixels to a logical pixel of the window.
    pub scale_factor: f32,
    pub k: f32,
    pub origin: (f32, f32),
    pub clip: Option<(f32, f32, f32, f32)>,
    /// The frames (x, y, width, height in the window's logical pixels) of the shapes with a plain fill and no line: in the pure black and white print the
    /// fill of each gets the thin black edge PowerPoint draws (`HAIRLINE_PT`).
    pub hairline: Vec<(f32, f32, f32, f32)>,
    /// The frames of the charts, in the same pixels: what is painted inside one keeps its fills in grey in the pure black and white print (a chart's bars are
    /// not white as a shape's fill is: `tasks/doc/requests/2026-11-20-225-bw-hairline-result.md`).
    pub charts: Vec<(f32, f32, f32, f32)>,
    /// What is painted keeps its line widths in points when the page is put on a paper (`PdfWriter::fit_to_paper`): the frame round a slide.
    pub fixed_lines: bool,
}

/// The width of the black line PowerPoint's pure black and white print draws round a plain fill that has no line, and of any line the printer takes for one
/// pixel or less: 0.5 of the units of the print PDF (0.75 pt each), whatever the paper's scale, with round ends and joins. It is not PowerPoint's: the printer
/// driver (Microsoft Print to PDF) writes `0.5 w` for every line of a pixel (1/600 inch) or less, from any program (a .NET `PrintDocument` printing pens of 0 to
/// 0.1667 hundredths of an inch gives it too; `tasks/doc/requests/2026-11-21-225-chart-stripes-result.md`); why the driver's constant is 0.5 is not known.
/// (`tasks/doc/requests/2026-11-20-225-bw-hairline-result.md` has the plain fills' edge.)
pub const HAIRLINE_PT: f32 = 0.375;

/// A PDF being written: pages are collected, then written together, once it
/// is known which glyphs of each font are used (a font that cannot be
/// subset to them is drawn as outlines).
pub struct PdfWriter {
    pages: Vec<PendingPage>,
    document: Document,
    /// Fonts by GPUI's id, with the characters of their glyphs; `None` for
    /// one whose data is not available (its text is left out).
    fonts: HashMap<FontId, Option<PdfFont>>,
    /// Images by the address of GPUI's image.
    images: HashMap<usize, Image>,
    /// The same pictures by what they hold (size and a hash of the pixels, then the pixels themselves compared in full, so a hash that happens to match never stands in for another picture): one GPUI image rebuilt for another slide is compressed once.
    images_by_content: HashMap<(u32, u32, u64), Vec<(Vec<u8>, Image)>>,
    /// Glyphs left out for want of their font.
    pub missing_glyphs: usize,
    /// Where the fonts' data comes from (the platform's text system), asked when the pages are written.
    text_system: Arc<TextSystem>,
    /// Fonts the caller gave data for (the browser version's substitutes for what its Canvas draws), by the ids it made up.
    given_fonts: HashMap<FontId, (Arc<Vec<u8>>, u32)>,
    /// How the colours are printed (see `PRINT_COLOR`).
    print_color: crate::export_print::PrintColor,
    /// The page is put on a paper (`fit_to_paper`): every line is drawn in whole device pixels of the printer (`printed_line_width`), as PowerPoint's print does.
    round_lines: bool,
    /// Take every font's data as a copy from the text system (`font_data`, the way before K0068) instead of mapping the file an installed font comes from. For the tests that
    /// compare the two (`COPY_FONTS`).
    copy_fonts: bool,
    /// The PDF/A profile the document is written to (#378): krilla checks its conditions as it writes, and `finish` fails on what does not meet them.
    archival: Option<PdfAPart>,
}

thread_local! {
    /// The tests set it (`copy_fonts_for_tests`) before an export; a new `PdfWriter` takes it.
    static COPY_FONTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// For the tests: the PDFs written on this thread from now on take their fonts as copies (`true`) or as mappings of the font files (`false`, what the app does).
#[cfg(any(test, feature = "scenarios"))]
pub(crate) fn copy_fonts_for_tests(copy: bool) {
    COPY_FONTS.with(|c| c.set(copy));
}

/// The bytes of a font as the PDF writer holds them: a copy the text system gave, or the font file mapped (never unmapped: see `shape_view::mapped_font_file`).
enum FontBytes {
    Shared(Arc<Vec<u8>>),
    Mapped(&'static [u8]),
}

impl std::ops::Deref for FontBytes {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match self {
            FontBytes::Shared(data) => data,
            FontBytes::Mapped(data) => data,
        }
    }
}

impl FontBytes {
    fn krilla_data(&self) -> krilla::Data {
        match self {
            FontBytes::Shared(data) => data.clone().into(),
            FontBytes::Mapped(data) => (*data).into(),
        }
    }
}

/// The PDF/A profiles a vector PDF can be written to (GitHub issue #378, after masanork's sorane-dev/docs fe6c9134 and 4f14672c; CLA agreed 2026-11-13): the
/// archival PDF of ISO 19005-2 (2b) and the one that may carry the file it was made from (ISO 19005-3, 3b). Level b: the pages look the same wherever they are
/// opened (every font embedded, the colours under an output intent, no transparency group without a colour space...). krilla writes and checks the
/// conditions; its output intent is its own sRGB profile (`icc/sRGB-v4.icc` of krilla, CC0, from saucecontrol/Compact-ICC-Profiles).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfAPart {
    A2b,
    A3b,
}

impl PdfAPart {
    /// The export formats of the command line (`--export`) and of the MCP server, with their profiles.
    pub const FORMATS: [(&'static str, PdfAPart); 2] = [("pdfa-2b", PdfAPart::A2b), ("pdfa-3b", PdfAPart::A3b)];

    /// The profile of the export format `name`.
    pub fn of_format(name: &str) -> Option<Self> {
        Self::FORMATS.iter().find(|(n, _)| *n == name).map(|(_, part)| *part)
    }

    /// As the standard names it.
    pub fn label(self) -> &'static str {
        match self {
            PdfAPart::A2b => "PDF/A-2b",
            PdfAPart::A3b => "PDF/A-3b",
        }
    }

    fn archival(self) -> krilla::configure::Archival {
        match self {
            PdfAPart::A2b => krilla::configure::Archival::A2_B,
            PdfAPart::A3b => krilla::configure::Archival::A3_B,
        }
    }
}

/// What a PDF/A says of itself (its information dictionary and XMP) and carries: the document's properties, and for 3b the file it was made from.
pub struct PdfA {
    pub part: PdfAPart,
    /// The file the PDF is made from, its name and bytes, embedded as its source (`/AFRelationship /Source`): 3b only (2b may carry no file).
    pub source: Option<(String, Vec<u8>)>,
}

/// The type of a file by its name, as a PDF's embedded file says it (`/Subtype`).
pub fn mime_type_of(name: &str) -> &'static str {
    let extension = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "docm" => "application/vnd.ms-word.document.macroEnabled.12",
        "dotx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.template",
        "dotm" => "application/vnd.ms-word.template.macroEnabled.12",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "xlsm" => "application/vnd.ms-excel.sheet.macroEnabled.12",
        "xltx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.template",
        "xltm" => "application/vnd.ms-excel.template.macroEnabled.12",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "pptm" => "application/vnd.ms-powerpoint.presentation.macroEnabled.12",
        "potx" => "application/vnd.openxmlformats-officedocument.presentationml.template",
        "ppsx" => "application/vnd.openxmlformats-officedocument.presentationml.slideshow",
        "doc" | "dot" => "application/msword",
        "xls" | "xlt" => "application/vnd.ms-excel",
        "ppt" | "pps" | "pot" => "application/vnd.ms-powerpoint",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "odp" => "application/vnd.oasis.opendocument.presentation",
        "csv" => "text/csv",
        "tsv" | "tab" => "text/tab-separated-values",
        "md" | "markdown" => "text/markdown",
        "txt" => "text/plain",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

/// The date and time of an OOXML property (`2026-12-01T10:20:30Z`, W3CDTF), as a PDF's date; None for what is not one.
fn pdf_date(value: &str) -> Option<krilla::metadata::DateTime> {
    let value = value.trim();
    let number = |range: std::ops::Range<usize>| value.get(range).and_then(|s| s.parse::<u16>().ok());
    let year = number(0..4)?;
    let mut date = krilla::metadata::DateTime::new(year);
    if let Some(month) = number(5..7) {
        date = date.month(month as u8);
    }
    if let Some(day) = number(8..10) {
        date = date.day(day as u8);
    }
    if let (Some(hour), Some(minute)) = (number(11..13), number(14..16)) {
        date = date.hour(hour as u8).minute(minute as u8);
        if let Some(second) = number(17..19) {
            date = date.second(second as u8);
        }
        // The properties are written in UTC (`Z`); an offset is kept as it is.
        let zone = value.get(19..).map(|z| z.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit())).unwrap_or("");
        if zone == "Z" || zone.is_empty() {
            date = date.utc_offset_hour(0).utc_offset_minute(0);
        } else if let (Some(sign), Some(h), Some(m)) = (zone.chars().next(), zone.get(1..3).and_then(|h| h.parse::<i8>().ok()), zone.get(4..6).and_then(|m| m.parse::<u8>().ok())) {
            date = date.utc_offset_hour(if sign == '-' { -h } else { h }).utc_offset_minute(m);
        }
    }
    Some(date)
}

/// Now, as a PDF's date (UTC).
fn pdf_now() -> krilla::metadata::DateTime {
    let utc = ibis_doc_model::date_field::LocalTime::from_seconds((crate::clock::unix_millis() / 1000) as i64);
    krilla::metadata::DateTime::new(utc.year as u16).month(utc.month as u8).day(utc.day as u8).hour(utc.hour as u8).minute(utc.minute as u8).second(utc.second as u8).utc_offset_hour(0).utc_offset_minute(0)
}

impl PdfWriter {
    pub fn new(text_system: Arc<TextSystem>) -> Self {
        Self::with_document(text_system, Document::new(), None)
    }

    /// A writer of a PDF/A (`pdfa`) whose information and XMP are the document's properties (`properties`; the title is `name` when it has none).
    pub fn new_archival(text_system: Arc<TextSystem>, pdfa: &PdfA, properties: &ibis_doc_model::DocProperties, name: &str) -> Result<Self, String> {
        let label = pdfa.part.label();
        let configuration = krilla::configure::ConfigurationBuilder::new().with_archival_validator(pdfa.part.archival()).finish().map_err(|e| format!("{label}: {e:?}"))?;
        let mut document = Document::new_with(krilla::SerializeSettings { configuration, ..Default::default() });
        let created = properties.created.as_deref().and_then(pdf_date).unwrap_or_else(pdf_now);
        let text = |v: &Option<String>| v.as_deref().map(str::trim).filter(|v| !v.is_empty()).map(str::to_string);
        let mut metadata = krilla::metadata::Metadata::new()
            .title(text(&properties.title).unwrap_or_else(|| name.to_string()))
            .creator("ibisOffice".into())
            .producer(format!("ibisOffice {}", env!("CARGO_PKG_VERSION")))
            .creation_date(created);
        if let Some(author) = text(&properties.creator) {
            metadata = metadata.authors(vec![author]);
        }
        if let Some(subject) = text(&properties.subject).or_else(|| text(&properties.description)) {
            metadata = metadata.description(subject);
        }
        if let Some(keywords) = text(&properties.keywords) {
            metadata = metadata.keywords(keywords.split([',', ';']).map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect());
        }
        document.set_metadata(metadata);
        match (&pdfa.source, pdfa.part) {
            (Some((file_name, data)), PdfAPart::A3b) => {
                let embedded = krilla::embed::EmbeddedFile {
                    path: file_name.clone(),
                    mime_type: krilla::embed::MimeType::new(mime_type_of(file_name)),
                    description: Some(format!("Source document ({file_name})")),
                    association_kind: krilla::embed::AssociationKind::Source,
                    data: data.clone().into(),
                    modification_date: Some(pdf_now()),
                    compress: None,
                    location: None,
                };
                document.embed_file(embedded).ok_or_else(|| format!("{label}: {file_name} could not be embedded (another file of that name is there)"))?;
            }
            (Some(_), PdfAPart::A2b) => return Err(format!("{label} carries no file: only PDF/A-3b embeds the source")),
            (None, _) => {}
        }
        Ok(Self::with_document(text_system, document, Some(pdfa.part)))
    }

    fn with_document(text_system: Arc<TextSystem>, document: Document, archival: Option<PdfAPart>) -> Self {
        crate::render::glyph_text::set_recording(true);
        Self { pages: Vec::new(), document, fonts: HashMap::new(), images: HashMap::new(), images_by_content: HashMap::new(), missing_glyphs: 0, text_system, given_fonts: HashMap::new(), print_color: crate::export_print::PrintColor::Color, round_lines: false, copy_fonts: COPY_FONTS.with(|c| c.get()), archival }
    }

    /// Add a page `page_pt` points large from `records`, painted in a window
    /// `width_px` logical pixels wide at `scale_factor` device pixels each.
    /// `font_data` gives a font's data by its id.
    /// The pages added so far.
    /// Print the colours of the pages as `mode` (the print settings' グレースケール / 白黒), when they are written.
    pub fn set_print_color(&mut self, mode: crate::export_print::PrintColor) {
        self.print_color = mode;
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    pub fn add_page(&mut self, records: Vec<PaintRecord>, width_px: f32, page_pt: (f32, f32), scale_factor: f32) {
        self.add_page_shifted(records, width_px, page_pt, scale_factor, (0.0, 0.0));
    }

    /// [`Self::add_page`], with everything on the page moved by `shift`
    /// points (to put what the window drew on whole pixels where the paper
    /// wants it between them).
    pub fn add_page_shifted(&mut self, records: Vec<PaintRecord>, width_px: f32, page_pt: (f32, f32), scale_factor: f32, shift: (f32, f32)) {
        let layer = Layer { records, scale_factor, k: page_pt.0 / width_px.max(1.0), origin: shift, clip: None, hairline: Vec::new(), charts: Vec::new(), fixed_lines: false };
        self.pages.push(PendingPage { page_pt, number: None, links: Vec::new(), layers: vec![layer] });
    }

    /// Draw every line in whole device pixels of the printer, as PowerPoint's print does (the pages are on a paper).
    pub fn print_lines_in_device_pixels(&mut self) {
        self.round_lines = true;
    }

    /// Put every page on `paper` (`--print-paper`): the page's drawing scaled and moved as `Paper::fit` says, its layers' scale and place, clip and links with it. What the
    /// layers hold in window pixels (`hairline`, `charts`) stays, as they go with `k`.
    pub fn fit_to_paper(&mut self, paper: crate::export_print::Paper, fit: bool) {
        self.print_lines_in_device_pixels();
        for page in &mut self.pages {
            let f = paper.fit(page.page_pt, fit);
            let (s, (dx, dy)) = (f.scale, f.shift);
            for layer in &mut page.layers {
                layer.k *= s;
                layer.origin = (layer.origin.0 * s + dx, layer.origin.1 * s + dy);
                layer.clip = layer.clip.map(|(x, y, w, h)| (x * s + dx, y * s + dy, w * s, h * s));
                if layer.fixed_lines {
                    for record in &mut layer.records {
                        if let PaintRecord::Quad { border_widths, .. } = record {
                            let narrow = |w: Pixels| gpui_kit::px(f32::from(w) / s);
                            *border_widths = gpui_kit::Edges { top: narrow(border_widths.top), right: narrow(border_widths.right), bottom: narrow(border_widths.bottom), left: narrow(border_widths.left) };
                        }
                    }
                }
            }
            for link in &mut page.links {
                let (x, y, w, h) = link.rect;
                link.rect = (x * s + dx, y * s + dy, w * s, h * s);
                if let LinkTo::Page { x, y, .. } = &mut link.to {
                    // (A destination is a place on its own page, which is scaled and moved the same way when the pages are alike.)
                    *x = *x * s + dx;
                    *y = *y * s + dy;
                }
            }
            page.page_pt = f.page_pt;
        }
    }

    /// The page added last has its first layer's plain filled shapes at `frames` (see [`Layer::hairline`]).
    pub fn hairline_last_page(&mut self, frames: Vec<(f32, f32, f32, f32)>, charts: Vec<(f32, f32, f32, f32)>) {
        if let Some(layer) = self.pages.last_mut().and_then(|page| page.layers.first_mut()) {
            layer.hairline = frames;
            layer.charts = charts;
        }
    }

    /// The page added last is numbered `number` (from 1) in its document and has `links` (`/Link` annotations; those that go to a page that is not in the file are left out).
    pub fn link_last_page(&mut self, number: usize, links: Vec<PageLink>) {
        if let Some(page) = self.pages.last_mut() {
            page.number = Some(number);
            page.links = links;
        }
    }

    /// A page `page_pt` points large made of `layers` (a handout page: the slides' records each put in its place, and the text).
    pub fn add_page_layers(&mut self, page_pt: (f32, f32), layers: Vec<Layer>) {
        self.pages.push(PendingPage { page_pt, number: None, links: Vec::new(), layers });
    }

    /// The glyphs the platform drew itself, with what they drew and the font asked for (the browser version's Canvas text): each
    /// distinct (font, glyph) once. Their fonts have no file; `substitute_drawn` gives them one.
    #[cfg(target_family = "wasm")]
    pub fn drawn_glyphs(&self) -> Vec<(FontId, gpui_kit::GlyphId, gpui_kit::DrawnGlyph)> {
        let mut seen = std::collections::HashSet::new();
        let mut found = Vec::new();
        for record in self.pages.iter().flat_map(|page| page.layers.iter().flat_map(|layer| &layer.records)) {
            if let PaintRecord::Glyph { font_id, glyph_id, emoji: false, .. } = record
                && seen.insert((*font_id, *glyph_id))
                && let Some(drawn) = self.text_system.drawn_glyph(*font_id, *glyph_id)
            {
                found.push((*font_id, *glyph_id, drawn));
            }
        }
        found
    }

    /// The font files the text system holds (the UI font, the scripts' Noto, what the document or セットアップ added), a face of each family: the one at
    /// `weight` and `italic` where the family has it, else its regular face (a bold or italic the family has not is drawn by the browser, which gives
    /// no file). The UI font's family first. Each face once.
    #[cfg(target_family = "wasm")]
    pub fn held_fonts(&self, weight: u32, italic: bool) -> Vec<(Arc<Vec<u8>>, u32)> {
        let mut families = self.text_system.all_font_names();
        families.retain(|family| !family.starts_with('.'));
        if let Some(at) = families.iter().position(|family| family == "IBM Plex Sans") {
            let ui = families.remove(at);
            families.insert(0, ui);
        }
        let mut found: Vec<(Arc<Vec<u8>>, u32)> = Vec::new();
        for family in families {
            let mut asked = gpui_kit::font(family);
            let regular = asked.clone();
            asked.weight = gpui_kit::FontWeight(weight as f32);
            asked.style = if italic { gpui_kit::FontStyle::Italic } else { gpui_kit::FontStyle::Normal };
            let data = self.text_system.font_data(self.text_system.resolve_font(&asked)).or_else(|| self.text_system.font_data(self.text_system.resolve_font(&regular)));
            if let Some((data, index)) = data
                && !found.iter().any(|(d, i)| Arc::ptr_eq(d, &data) && *i == index)
            {
                found.push((data, index));
            }
        }
        found
    }

    /// Give the font file `data` (face `index`) for the id `font_id`, which the caller made up.
    #[cfg(target_family = "wasm")]
    pub fn give_font(&mut self, font_id: FontId, data: Arc<Vec<u8>>, index: u32) {
        self.given_fonts.insert(font_id, (data, index));
    }

    /// Replace the font and glyph of the drawn glyphs `replace` has an answer for (a font given with `give_font` and the glyph of its
    /// own that draws the same text).
    #[cfg(target_family = "wasm")]
    pub fn substitute_drawn(&mut self, replace: &mut dyn FnMut(FontId, gpui_kit::GlyphId) -> Option<(FontId, gpui_kit::GlyphId)>) {
        for record in self.pages.iter_mut().flat_map(|page| page.layers.iter_mut().flat_map(|layer| &mut layer.records)) {
            if let PaintRecord::Glyph { font_id, glyph_id, emoji: false, .. } = record
                && let Some((font, glyph)) = replace(*font_id, *glyph_id)
            {
                (*font_id, *glyph_id) = (font, glyph);
            }
        }
    }

    /// Register the fonts the pages draw with, and the glyphs they use of each.
    fn register_fonts(&mut self) {
        let mut used = Vec::new();
        for record in self.pages.iter().flat_map(|page| page.layers.iter().flat_map(|layer| &layer.records)) {
            if let PaintRecord::Glyph { font_id, glyph_id, .. } = record {
                used.push((*font_id, *glyph_id));
            }
        }
        for (font_id, glyph_id) in used {
            let font = self.fonts.entry(font_id).or_insert_with(|| {
                let (source, synthetic, variations) = match self.given_fonts.get(&font_id) {
                    Some((data, index)) => (Some((FontBytes::Shared(data.clone()), *index, None)), (false, false), Vec::new()),
                    None => {
                        // An installed font's file is mapped, not copied (K0068: a copy of a 25 MB file, and the copy krilla patches, were 50 MB and more of the app's memory).
                        let mapped = (!self.copy_fonts)
                            .then(|| self.text_system.font_file(font_id))
                            .flatten()
                            .and_then(|(path, index)| Some((FontBytes::Mapped(crate::render::shape_view::mapped_font_file(&path)?), index, Some(path))));
                        let source = mapped.or_else(|| self.text_system.font_data(font_id).map(|(data, index)| (FontBytes::Shared(data), index, None)));
                        (source, self.text_system.synthetic_style(font_id), self.text_system.font_variations(font_id))
                    }
                };
                source.and_then(|(data, index, path)| {
                    let characters = Arc::new(glyph_characters(&data, index));
                    let glyph_count = glyph_count(&data, index);
                    let extent = vertical_extent(&data, index);
                    let advances = glyph_advances(&data, index, &variations);
                    let coords: Vec<(krilla::text::Tag, f32)> = variations.iter().map(|(tag, value)| (krilla::text::Tag::new(tag), *value)).collect();
                    let mut metrics_patches = descriptor_metrics_patches(&data, index).unwrap_or_default();
                    metrics_patches.extend(hangul_advance_patches(&data, index, &characters));
                    let font = match (!metrics_patches.is_empty()).then_some(metrics_patches) {
                        // The two fields of the descriptor patched: in a private mapping of the file (only its two pages are copies), else in a copy of the data.
                        Some(patches) => {
                            let patched: krilla::Data = match path.as_deref().and_then(|p| crate::render::shape_view::private_patched_font(p, &patches)) {
                                Some(mapped) => mapped.into(),
                                None => {
                                    let mut copy = data.to_vec();
                                    apply_patches(&mut copy, &patches);
                                    Arc::new(copy).into()
                                }
                            };
                            Font::new_variable(patched, index, &coords)?
                        }
                        None => Font::new_variable(data.krilla_data(), index, &coords)?,
                    };
                    Some(PdfFont { font, characters, data, index, glyph_count, extent, advances, glyphs: Vec::new(), outlined: false, synthetic })
                })
            });
            if let Some(font) = font
                && glyph_id.0 < font.glyph_count
            {
                font.glyphs.push(glyph_id.0 as u16);
            }
        }
    }

    // limit-ok: the buffer is as long as the picture bytes in memory
    fn write_page(&mut self, pending: &PendingPage, index_of: &HashMap<usize, usize>) {
        let page_pt = pending.page_pt;
        let Some(settings) = PageSettings::from_wh(page_pt.0, page_pt.1) else { return };
        let mut page = self.document.start_page_with(settings);
        let mut surface = page.surface();
        for layer in &pending.layers {
        let (records, scale_factor, k, shift) = (layer.records.as_slice(), layer.scale_factor, layer.k, layer.origin);
        let hairline = print_color() == crate::export_print::PrintColor::BlackWhite;
        PAGE_MAP.with(|m| m.set((k, shift)));
        ROUND_LINES.with(|r| r.set(self.round_lines));
        let in_chart = |bounds: &Bounds<Pixels>| layer.charts.iter().any(|f| f32::from(bounds.left()) >= f.0 - 1.5 && f32::from(bounds.top()) >= f.1 - 1.5 && f32::from(bounds.right()) <= f.0 + f.2 + 1.5 && f32::from(bounds.bottom()) <= f.1 + f.3 + 1.5);
        let edge = |bounds: &Bounds<Pixels>| hairline && layer.hairline.iter().any(|f| (f.0 - f32::from(bounds.left())).abs() < 1.5 && (f.1 - f32::from(bounds.top())).abs() < 1.5 && (f.2 - f32::from(bounds.size.width)).abs() < 1.5 && (f.3 - f32::from(bounds.size.height)).abs() < 1.5);
        let clipped = match layer.clip {
            Some((x, y, w, h)) => match rect_path(x, y, x + w, y + h) {
                Some(path) => {
                    surface.push_clip_path(&path, &FillRule::NonZero);
                    true
                }
                None => continue,
            },
            None => false,
        };
        surface.push_transform(&Transform::from_translate(shift.0, shift.1));
        surface.push_transform(&Transform::from_scale(k, k));
        let mut next = 0;
        while let Some(record) = records.get(next) {
            next += 1;
            // What lies outside its clip is not drawn (a page of a sheet
            // records the charts beside it too).
            if !shows(record) {
                continue;
            }
            match record {
                PaintRecord::Quad { bounds, clip, background, border_color, border_widths, corner_radii, border_style } => {
                    IN_CHART.with(|c| c.set(in_chart(bounds)));
                    with_clip(&mut surface, clip, within(bounds, clip), |s| {
                        let outer = rounded_rect(bounds, corner_radii);
                        if let (Some(path), Some(fill)) = (&outer, fill_of(s, background, bounds, PaintKind::Fill)) {
                            s.set_stroke(None);
                            s.set_fill(Some(fill));
                            s.draw_path(path);
                            if background.as_solid().is_some() && edge(bounds) {
                                draw_hairline(s, path, k);
                            }
                        }
                        let rounded = ROUND_LINES.with(|r| r.get()) && !layer.fixed_lines;
                        let widths = [border_widths.top, border_widths.right, border_widths.bottom, border_widths.left].map(f32::from).map(|w| if rounded && w > 0.0 { printed_line_width(w, k) } else { w });
                        if widths.iter().all(|w| *w <= 0.0) || border_color.a <= 0.0 {
                            return;
                        }
                        if widths.iter().all(|w| (*w - widths[0]).abs() < 0.01) {
                            // An even border: a line along the middle of it.
                            let w = widths[0];
                            let inset = Bounds::from_corners(
                                gpui_kit::point(bounds.left() + gpui_kit::px(w / 2.0), bounds.top() + gpui_kit::px(w / 2.0)),
                                gpui_kit::point(bounds.right() - gpui_kit::px(w / 2.0), bounds.bottom() - gpui_kit::px(w / 2.0)),
                            );
                            let radii = shrink(corner_radii, w / 2.0);
                            if let Some(path) = rounded_rect(&inset, &radii) {
                                s.set_fill(None);
                                let (paint, opacity) = color(*border_color, PaintKind::Line);
                                let dash = (*border_style == BorderStyle::Dashed).then(|| StrokeDash { array: vec![w * 3.0, w * 3.0], offset: 0.0 });
                                s.set_stroke(Some(Stroke { paint: paint.into(), width: w, opacity, dash, ..Stroke::default() }));
                                s.draw_path(&path);
                                s.set_stroke(None);
                            }
                        } else {
                            // Uneven: each side as a band.
                            let (l, t, r, b) = (f32::from(bounds.left()), f32::from(bounds.top()), f32::from(bounds.right()), f32::from(bounds.bottom()));
                            let bands = [(l, t, r, t + widths[0]), (r - widths[1], t, r, b), (l, b - widths[2], r, b), (l, t, l + widths[3], b)];
                            let (paint, opacity) = color(*border_color, PaintKind::Line);
                            s.set_fill(Some(Fill { paint: paint.into(), opacity, rule: FillRule::NonZero }));
                            for (x0, y0, x1, y1) in bands {
                                if let Some(path) = rect_path(x0, y0, x1, y1) {
                                    s.draw_path(&path);
                                }
                            }
                        }
                    });
                }
                PaintRecord::Path { outline, triangles, color: background, clip } => {
                    let points: Vec<gpui_kit::Point<Pixels>> = match outline {
                        Some(outline) => outline.verbs.iter().flat_map(verb_points).collect(),
                        None => triangles.iter().flatten().copied().collect(),
                    };
                    let Some(bounds) = bounds_of(&points) else { continue };
                    IN_CHART.with(|c| c.set(in_chart(&bounds)));
                    let reach = outline.as_ref().and_then(|o| o.stroke).map_or(Pixels::ZERO, |s| s.width);
                    with_clip(&mut surface, clip, within(&bounds.dilate(reach), clip), |s| {
                        let path = match outline {
                            Some(outline) => outline_path(&outline.verbs),
                            None => triangles_path(triangles),
                        };
                        let Some(path) = path else { return };
                        let stroked = outline.as_ref().and_then(|o| o.stroke);
                        // A line is a line (black in grey, grey in black and white inside a chart), not an area.
                        let Some(fill) = fill_of(s, background, &bounds, if stroked.is_some() { PaintKind::Line } else { PaintKind::Fill }) else { return };
                        match stroked {
                            Some(stroke) => {
                                s.set_fill(None);
                                s.set_stroke(Some(Stroke {
                                    paint: fill.paint,
                                    width: if IN_CHART.with(|c| c.get()) || ROUND_LINES.with(|r| r.get()) { printed_line_width(f32::from(stroke.width), k) } else { f32::from(stroke.width) },
                                    opacity: fill.opacity,
                                    line_cap: if stroke.round_caps { LineCap::Round } else { LineCap::Butt },
                                    line_join: if stroke.round_joins { LineJoin::Round } else { LineJoin::Miter },
                                    // A dashed line is one line with its pattern (`d`: [on off ...] phase), not a path of dashes.
                                    dash: stroke.dash.map(|d| StrokeDash { array: d.pattern().to_vec(), offset: d.phase }),
                                    ..Stroke::default()
                                }));
                                s.draw_path(&path);
                                s.set_stroke(None);
                            }
                            None => {
                                s.set_stroke(None);
                                s.set_fill(Some(fill));
                                s.draw_path(&path);
                                if background.as_solid().is_some() && edge(&bounds) {
                                    draw_hairline(s, &path, k);
                                }
                            }
                        }
                    });
                }
                PaintRecord::Glyph { origin, font_id, glyph_id, font_size, color: glyph_color, transformation, clip, emoji, turned_clip } => {
                    let Some(Some(pdf_font)) = self.fonts.get(font_id) else {
                        self.missing_glyphs += 1;
                        continue;
                    };
                    // Not a glyph of the font: CoreText leaves 0xFFFF where
                    // a ligature took the characters, and it draws nothing.
                    if glyph_id.0 >= pdf_font.glyph_count {
                        continue;
                    }
                    let (font, characters, outlined, glyph_count, (ascent, descent), (bold, italic)) =
                        (pdf_font.font.clone(), pdf_font.characters.clone(), pdf_font.outlined, pdf_font.glyph_count, pdf_font.extent, pdf_font.synthetic);
                    // The glyphs after it on the same line, in the same
                    // font, size, color and clip, go in one run: each
                    // advances to where the next one is.
                    let size = f32::from(*font_size);
                    let mut run = vec![(*glyph_id, origin.x)];
                    if transformation.is_none() && !emoji {
                        while let Some(PaintRecord::Glyph { origin: o, font_id: f, glyph_id: g, font_size: z, color: c, transformation: None, clip: k, emoji: false, turned_clip: t }) = records.get(next)
                            && f == font_id && z == font_size && c == glyph_color && k == clip && t == turned_clip && o.y == origin.y
                            && o.x > run.last().map_or(o.x, |(_, x)| *x)
                            && g.0 < glyph_count
                        {
                            run.push((*g, o.x));
                            next += 1;
                        }
                    }
                    // Where the run's glyphs reach: from the first glyph's
                    // origin (half a pixel before) to past the last one's
                    // advance, over the font's ascent and descent.
                    let (last_id, last_x) = run.last().copied().unwrap_or((*glyph_id, origin.x));
                    let last_advance = pdf_font.advances.get(last_id.0 as usize).copied().unwrap_or(1.2);
                    let reach = Bounds::from_corners(
                        gpui_kit::point(origin.x - gpui_kit::px(0.5), origin.y - *font_size * ascent),
                        gpui_kit::point(last_x + *font_size * last_advance + gpui_kit::px(0.5), origin.y + *font_size * descent),
                    );
                    let inside = transformation.is_none() && !italic && within(&reach.dilate(*font_size * 0.05), clip);
                    with_clip(&mut surface, clip, inside, |s| {
                        // The turned rectangle the glyph is cut to (a turned text box's text, #365), as a path in the page's pixels.
                        let turned = turned_clip.and_then(|t| turned_clip_path(&t));
                        if let Some(path) = &turned {
                            s.push_clip_path(path, &FillRule::NonZero);
                        }
                        if let Some(m) = transformation {
                            // In scaled pixels about the window's origin.
                            let [[a, b], [c, d]] = m.rotation_scale;
                            s.push_transform(&Transform::from_row(a, c, b, d, m.translation[0] / scale_factor, m.translation[1] / scale_factor));
                        }
                        let (paint, opacity) = color(*glyph_color, PaintKind::Text);
                        // Slanted about the baseline: x moves left by a fifth of the height below it (y grows down).
                        if italic {
                            let y0 = f32::from(origin.y);
                            s.push_transform(&Transform::from_row(1.0, 0.0, -SYNTHETIC_SLANT, 1.0, SYNTHETIC_SLANT * y0, 0.0));
                        }
                        // Emboldened: outlined too, in the same colour.
                        let stroke = bold.then(|| Stroke { paint: paint.clone().into(), width: size * SYNTHETIC_BOLD_STROKE, opacity, line_join: LineJoin::Round, ..Stroke::default() });
                        s.set_stroke(stroke);
                        s.set_fill(Some(Fill { paint: paint.into(), opacity, rule: FillRule::NonZero }));
                        let mut text = String::new();
                        let mut glyphs = Vec::new();
                        for (i, (id, x)) in run.iter().enumerate() {
                            let start = text.len();
                            // The character the painting code noted for this glyph (a proportional typeface's stand-in draws オ, （ and １ with the glyphs of
                            // ｵ, ( and 1, which the glyph id alone copies as): unless the glyph is several characters (a ligature, か + U+309A).
                            let noted = gpui_kit::point(*x, origin.y);
                            match (characters.get(&id.0), crate::render::glyph_text::noted(*font_id, *id, noted)) {
                                (Some(c), Some(n)) if c.chars().count() == 1 && c.chars().next() != Some(n) => text.push(n),
                                (Some(c), _) => text.push_str(c),
                                (None, _) => {}
                            }
                            let advance = run.get(i + 1).map_or(0.0, |(_, next_x)| f32::from(*next_x - *x) / size.max(0.001));
                            glyphs.push(KrillaGlyph::new(GlyphId::new(id.0), advance, 0.0, 0.0, 0.0, start..text.len(), None));
                        }
                        s.draw_glyphs(Point::from_xy(f32::from(origin.x), f32::from(origin.y)), &glyphs, font, &text, size, outlined);
                        s.set_stroke(None);
                        if italic {
                            s.pop();
                        }
                        if transformation.is_some() {
                            s.pop();
                        }
                        if turned.is_some() {
                            s.pop();
                        }
                    });
                }
                PaintRecord::Image { bounds, clip, crop, rotation, flip_h, flip_v, color, elliptical, outline, grayscale, corner_radii, image, frame_index, opacity, .. } => {
                    // The color transform (the GPU's, K0119) is put on the pixels of the embedded picture: one picture for each transform it is drawn with.
                    let color = if *grayscale && color.kind == 0 { gpui_kit::ColorTransform::grayscale() } else { *color };
                    let color_key = color_hash(&color);
                    let key = (Arc::as_ptr(image) as *const u8 as usize).wrapping_add(color_key as usize);
                    let pdf_image = match self.images.get(&key) {
                        Some(i) => i.clone(),
                        None => {
                            let Some(pixel_bytes) = image.pixels(*frame_index) else { continue };
                            let bytes: &[u8] = &pixel_bytes;
                            let size = image.size(*frame_index);
                            let (w, h) = (size.width.0.max(1) as u32, size.height.0.max(1) as u32);
                            let content = (w, h, pixel_hash(bytes) ^ color_key);
                            let same = self.images_by_content.get(&content).and_then(|v| v.iter().find(|(held, _)| held.as_slice() == bytes).map(|(_, i)| i.clone()));
                            let i = match same {
                                Some(i) => i,
                                None => {
                                    // BGRA to RGBA, into one buffer of the right size.
                                    let mut rgba = vec![0u8; bytes.len()];
                                    let mode = print_color();
                                    for (to, from) in rgba.chunks_exact_mut(4).zip(bytes.chunks_exact(4)) {
                                        let (r, g, b) = mode.map((from[2], from[1], from[0]));
                                        to[0] = r;
                                        to[1] = g;
                                        to[2] = b;
                                        to[3] = from[3];
                                    }
                                    apply_color_transform(&mut rgba, &color);
                                    let i = Image::from_rgba8(rgba, w, h);
                                    self.images_by_content.entry(content).or_default().push((bytes.to_vec(), i.clone()));
                                    i
                                }
                            };
                            self.images.insert(key, i.clone());
                            i
                        }
                    };
                    // A turned or mirrored picture: the same turn is put on the page (a matrix and the crop as a clip), as the GPU turns the sprite
                    // about the middle of the part that shows. The picture itself is embedded once, as it is.
                    let turn = if *rotation != 0.0 || *flip_h || *flip_v { Some(turn_about(crop, *rotation, *flip_h, *flip_v)) } else { None };
                    let (clip_to, inside) = if turn.is_some() { (clip, false) } else { (clip, within(bounds, clip)) };
                    with_clip(&mut surface, clip_to, inside, |s| {
                        if let Some(turn) = turn {
                            s.push_transform(&turn);
                            if let Some(path) = rect_path(f32::from(crop.left()), f32::from(crop.top()), f32::from(crop.right()), f32::from(crop.bottom())) {
                                s.push_clip_path(&path, &FillRule::NonZero);
                            }
                        }
                        let rounded = corner_radii.top_left > Pixels::ZERO || corner_radii.top_right > Pixels::ZERO || corner_radii.bottom_left > Pixels::ZERO || corner_radii.bottom_right > Pixels::ZERO;
                        let shape_area = if turn.is_some() { crop } else { bounds };
                        let clip_path = if let Some(outline) = outline { cut_outline_path(outline, shape_area) } else if *elliptical { ellipse_path(shape_area) } else if rounded { rounded_rect(shape_area, corner_radii) } else { None };
                        let clipped = clip_path.is_some();
                        if let Some(path) = clip_path {
                            // (An outline is by the even-odd rule: a contour inside another is a hole.)
                            s.push_clip_path(&path, if outline.is_some() { &FillRule::EvenOdd } else { &FillRule::NonZero });
                        }
                        let faded = *opacity < 1.0;
                        if faded {
                            s.push_opacity(NormalizedF32::new(opacity.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE));
                        }
                        s.push_transform(&Transform::from_translate(f32::from(bounds.left()), f32::from(bounds.top())));
                        if let Some(size) = Size::from_wh(f32::from(bounds.size.width), f32::from(bounds.size.height)) {
                            s.draw_image(pdf_image.clone(), size);
                        }
                        s.pop();
                        if faded {
                            s.pop();
                        }
                        if clipped {
                            s.pop();
                        }
                        if turn.is_some() {
                            s.pop();
                            s.pop();
                        }
                    });
                }
                PaintRecord::Line { bounds, color: line_color, clip, .. } => {
                    with_clip(&mut surface, clip, within(bounds, clip), |s| {
                        let (paint, opacity) = color(*line_color, PaintKind::Line);
                        if let Some(path) = rect_path(f32::from(bounds.left()), f32::from(bounds.top()), f32::from(bounds.right()), f32::from(bounds.bottom())) {
                            s.set_stroke(None);
                            s.set_fill(Some(Fill { paint: paint.into(), opacity, rule: FillRule::NonZero }));
                            s.draw_path(&path);
                        }
                    });
                }
                PaintRecord::Shadow { bounds, corner_radii, color: shadow_color, blur_radius, inset, element, element_radii, clip } => {
                    let sigma = f32::from(*blur_radius);
                    let made = if *inset { inner_shadow_image(element, element_radii, bounds, corner_radii, *shadow_color, sigma) } else { shadow_image(bounds, corner_radii, *shadow_color, sigma) };
                    let Some((image, rect)) = made else { continue };
                    with_clip(&mut surface, clip, within(&rect, clip), |s| {
                        s.push_transform(&Transform::from_translate(f32::from(rect.left()), f32::from(rect.top())));
                        if let Some(size) = Size::from_wh(f32::from(rect.size.width), f32::from(rect.size.height)) {
                            s.draw_image(image, size);
                        }
                        s.pop();
                    });
                }
            }
        }
        surface.pop();
        surface.pop();
        if clipped {
            surface.pop();
        }
        }
        surface.finish();
        for link in &pending.links {
            let (x, y, w, h) = link.rect;
            let Some(rect) = krilla::geom::Rect::from_xywh(x, y, w.max(0.1), h.max(0.1)) else { continue };
            let target = match &link.to {
                LinkTo::Url(url) => krilla::annotation::Target::Action(krilla::action::Action::Link(krilla::action::LinkAction::new(url.clone()))),
                LinkTo::Page { number, x, y } => {
                    let Some(&index) = index_of.get(number) else { continue };
                    let (dest_x, dest_y) = link_destination(pending.page_pt.1, *x, *y);
                    krilla::annotation::Target::Destination(krilla::destination::Destination::Xyz(krilla::destination::XyzDestination::new(index, krilla::geom::Point::from_xy(dest_x, dest_y))))
                }
            };
            page.add_annotation(krilla::annotation::LinkAnnotation::new(rect, target).into());
        }
        page.finish();
    }

    /// Write the pages; the PDF's bytes, the (PostScript) names of the
    /// fonts that went in as outlines, and the glyphs left out for want of their font.
    pub fn finish(mut self) -> Result<(Vec<u8>, Vec<String>, usize), String> {
        self.register_fonts();
        // A font that cannot be subset to the glyphs it draws goes in as
        // outlines (its text cannot be copied, but it shows).
        for font in self.fonts.values_mut().flatten() {
            font.glyphs.sort_unstable();
            font.glyphs.dedup();
            let remapper = subsetter::GlyphRemapper::new_from_glyphs_sorted(&font.glyphs);
            if subsetter::subset(&font.data, font.index, &remapper).is_err() {
                font.outlined = true;
            }
        }
        let pages = std::mem::take(&mut self.pages);
        let index_of: HashMap<usize, usize> = pages.iter().enumerate().filter_map(|(i, p)| p.number.map(|n| (n, i))).collect();
        PRINT_COLOR.with(|c| c.set(self.print_color));
        for page in &pages {
            self.write_page(page, &index_of);
        }
        PRINT_COLOR.with(|c| c.set(crate::export_print::PrintColor::Color));
        let mut outlined: Vec<String> = self.fonts.values().flatten().filter(|f| f.outlined).map(|f| font_name(&f.data, f.index)).collect();
        outlined.sort();
        outlined.dedup();
        // A PDF/A has every character it draws: one left out for want of its font is a page that does not look as the document does.
        if let Some(part) = self.archival
            && self.missing_glyphs > 0
        {
            crate::render::glyph_text::set_recording(false);
            return Err(format!("{}: {} characters have no font data to embed", part.label(), self.missing_glyphs));
        }
        let fonts: Vec<(Font, String)> = self.fonts.values().flatten().map(|f| (f.font.clone(), font_name(&f.data, f.index))).collect();
        let archival = self.archival;
        let pdf = self.document.finish();
        crate::render::glyph_text::set_recording(false);
        let pdf = pdf.map_err(|e| match (archival, e) {
            (Some(part), krilla::error::KrillaError::Validation(errors)) => archival_errors(part, &errors, &fonts),
            (_, e) => crate::shell::i18n::format("_app.cannot-write-the-pdf-error", &[("error", &format!("{e:?}"))]),
        })?;
        Ok((pdf, outlined, self.missing_glyphs))
    }
}

/// A font as embedded: krilla's font, the characters of its glyphs, its
/// data (for trying the subset), and the glyphs drawn with it.
struct PdfFont {
    font: Font,
    characters: Arc<HashMap<u32, String>>,
    data: FontBytes,
    index: u32,
    glyph_count: u32,
    /// How far the glyphs reach above and below the baseline, in ems (the
    /// font's bounding box).
    extent: (f32, f32),
    /// Each glyph's advance, in ems.
    advances: Vec<f32>,
    glyphs: Vec<u16>,
    outlined: bool,
    /// Drawn emboldened (filled and outlined) and slanted, as the screen draws a font without a bold or italic face.
    synthetic: (bool, bool),
}

/// Draw `f` inside `clip` (a rectangle in pixels).
/// Whether `record` reaches into its clip.
fn shows(record: &PaintRecord) -> bool {
    let (bounds, clip) = match record {
        PaintRecord::Quad { bounds, clip, .. } | PaintRecord::Image { bounds, clip, .. } | PaintRecord::Line { bounds, clip, .. } => (*bounds, clip),
        PaintRecord::Shadow { .. } => return true,
        PaintRecord::Glyph { origin, font_size, transformation, clip, .. } => {
            if transformation.is_some() {
                return true;
            }
            // Generously: a glyph can reach past its em square.
            let size = *font_size * 2.0;
            (Bounds::new(gpui_kit::point(origin.x - size, origin.y - size), gpui_kit::size(size * 2.0, size * 2.0)), clip)
        }
        PaintRecord::Path { outline, triangles, clip, .. } => {
            let points: Vec<gpui_kit::Point<Pixels>> = match outline {
                Some(outline) => outline.verbs.iter().flat_map(verb_points).collect(),
                None => triangles.iter().flatten().copied().collect(),
            };
            let Some(bounds) = bounds_of(&points) else { return false };
            let reach = outline.as_ref().and_then(|o| o.stroke).map_or(Pixels::ZERO, |s| s.width);
            (bounds.dilate(reach), clip)
        }
    };
    bounds.intersects(clip)
}

/// The outline a picture is cut to (contours in 0..1 of `area`) as a path.
fn cut_outline_path(outline: &gpui_kit::ShapeOutline, area: &Bounds<Pixels>) -> Option<Path> {
    let (x0, y0, w, h) = (f32::from(area.left()), f32::from(area.top()), f32::from(area.size.width), f32::from(area.size.height));
    let mut pb = PathBuilder::new();
    let mut any = false;
    for contour in outline.contours.iter().filter(|c| c.len() >= 3) {
        for (i, p) in contour.iter().enumerate() {
            let (x, y) = (x0 + p[0] * w, y0 + p[1] * h);
            if i == 0 {
                pb.move_to(x, y);
            } else {
                pb.line_to(x, y);
            }
        }
        pb.close();
        any = true;
    }
    if any { pb.finish() } else { None }
}

/// The ellipse inscribed in `area`, as four cubic curves.
fn ellipse_path(area: &Bounds<Pixels>) -> Option<Path> {
    let (x0, y0, x1, y1) = (f32::from(area.left()), f32::from(area.top()), f32::from(area.right()), f32::from(area.bottom()));
    let (cx, cy, rx, ry) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0) / 2.0, (y1 - y0) / 2.0);
    if rx <= 0.0 || ry <= 0.0 {
        return None;
    }
    // The control points' distance for a quarter of an ellipse: 4 (sqrt 2 - 1) / 3 of the radius.
    let k = 0.552_284_75_f32;
    let mut pb = PathBuilder::new();
    pb.move_to(cx + rx, cy);
    pb.cubic_to(cx + rx, cy + k * ry, cx + k * rx, cy + ry, cx, cy + ry);
    pb.cubic_to(cx - k * rx, cy + ry, cx - rx, cy + k * ry, cx - rx, cy);
    pb.cubic_to(cx - rx, cy - k * ry, cx - k * rx, cy - ry, cx, cy - ry);
    pb.cubic_to(cx + k * rx, cy - ry, cx + rx, cy - k * ry, cx + rx, cy);
    pb.close();
    pb.finish()
}

/// A number that tells color transforms apart (0 for none).
fn color_hash(color: &gpui_kit::ColorTransform) -> u64 {
    if color.kind == 0 {
        return 0;
    }
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    color.kind.hash(&mut hasher);
    for v in color.params {
        v.to_bits().hash(&mut hasher);
    }
    hasher.finish() | 1
}

/// Put a color transform on RGBA pixels as the GPU's shader does (`ColorTransform::apply_rgba`, the reference of the shaders).
fn apply_color_transform(rgba: &mut [u8], color: &gpui_kit::ColorTransform) {
    color.apply_rgba(rgba);
}

/// The matrix that mirrors (left-right, top-bottom) and then turns clockwise by `rotation` radians, about the middle of `area` (as the GPU does a sprite).
fn turn_about(area: &Bounds<Pixels>, rotation: f32, flip_h: bool, flip_v: bool) -> Transform {
    let (cx, cy) = (f32::from(area.left() + area.right()) / 2.0, f32::from(area.top() + area.bottom()) / 2.0);
    let (sx, sy) = (if flip_h { -1.0 } else { 1.0 }, if flip_v { -1.0 } else { 1.0 });
    let (s, c) = rotation.sin_cos();
    let (a, b, cc, d) = (c * sx, s * sx, -s * sy, c * sy);
    // x' = a x + cc y + tx, y' = b x + d y + ty, fixing the middle.
    Transform::from_row(a, b, cc, d, cx - (a * cx + cc * cy), cy - (b * cx + d * cy))
}

/// Whether `bounds` lie within `clip` (then drawn without it).
fn within(bounds: &Bounds<Pixels>, clip: &Bounds<Pixels>) -> bool {
    let e = gpui_kit::px(0.01);
    bounds.left() >= clip.left() - e && bounds.top() >= clip.top() - e && bounds.right() <= clip.right() + e && bounds.bottom() <= clip.bottom() + e
}

/// Draw `f` within `clip`; drawn as it is when it lies `inside` it (a
/// clip for every cell's text would make a large sheet's PDF much bigger).
/// The path of a turned rectangle a glyph is cut to (`TurnedClip`, in pixels); `None` for no cut.
fn turned_clip_path(t: &gpui_kit::TurnedClip) -> Option<krilla::geom::Path> {
    if t.is_none() {
        return None;
    }
    let ([cx, cy], [hw, hh], [cos, sin]) = (t.center, t.half_size, t.turn);
    let corner = |u: f32, v: f32| (cx + cos * u - sin * v, cy + sin * u + cos * v);
    let mut builder = krilla::geom::PathBuilder::new();
    let (x, y) = corner(-hw, -hh);
    builder.move_to(x, y);
    for (u, v) in [(hw, -hh), (hw, hh), (-hw, hh)] {
        let (x, y) = corner(u, v);
        builder.line_to(x, y);
    }
    builder.close();
    builder.finish()
}

fn with_clip(s: &mut Surface, clip: &Bounds<Pixels>, inside: bool, f: impl FnOnce(&mut Surface)) {
    if inside {
        return f(s);
    }
    match rect_path(f32::from(clip.left()), f32::from(clip.top()), f32::from(clip.right()), f32::from(clip.bottom())) {
        Some(path) => {
            s.push_clip_path(&path, &FillRule::NonZero);
            f(s);
            s.pop();
        }
        None => {}
    }
}

/// The raster a shadow is made on: `cols` × `rows` cells of `pitch` logical pixels from (`left`, `top`).
struct Grid {
    cols: usize,
    rows: usize,
    left: f32,
    top: f32,
    pitch: f32,
}

impl Grid {
    /// A grid over the rectangle (`left`, `top`, `width`, `height`) with the pixel pitch a blur of deviation `sigma` calls for: as PowerPoint writes a
    /// shadow, the picture's pixels are as coarse as keeps the blur at about 2.2 of them (`sigma / 2.2` logical pixels, at least half a pixel;
    /// PowerPoint 16.0.20527.20088's PDFs of blurRad 1.5pt to 24pt: the deviation is 2.2 to 2.5 pixels of the shadow's bitmap, whose resolution goes
    /// from 200 dpi down to 29 dpi), at most 1500 across.
    fn over(left: f32, top: f32, width: f32, height: f32, sigma: f32) -> Grid {
        let pitch = (sigma / 2.2).max(0.5).max(width / 1500.0).max(height / 1500.0);
        Grid { cols: (width / pitch).ceil() as usize + 1, rows: (height / pitch).ceil() as usize + 1, left, top, pitch }
    }

    /// The coverage (0 to 1, anti-aliased by a pixel) of the rounded rectangle `bounds` at each cell.
    // limit-ok: the grid is made by `Grid::over`, at most 1500 cells across and down
    fn coverage(&self, bounds: &Bounds<Pixels>, radii: &Corners<Pixels>) -> Vec<f32> {
        let (bw, bh) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let (cx, cy) = (f32::from(bounds.left()) + bw / 2.0, f32::from(bounds.top()) + bh / 2.0);
        let (hx, hy) = (bw / 2.0, bh / 2.0);
        let radius = |right: bool, bottom: bool| {
            let r = match (right, bottom) {
                (false, false) => radii.top_left,
                (true, false) => radii.top_right,
                (false, true) => radii.bottom_left,
                (true, true) => radii.bottom_right,
            };
            f32::from(r).min(hx).min(hy).max(0.0)
        };
        let mut coverage = vec![0f32; self.cols * self.rows];
        for j in 0..self.rows {
            let y = self.top + (j as f32 + 0.5) * self.pitch;
            for i in 0..self.cols {
                let x = self.left + (i as f32 + 0.5) * self.pitch;
                let r = radius(x > cx, y > cy);
                let (qx, qy) = ((x - cx).abs() - hx + r, (y - cy).abs() - hy + r);
                let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
                coverage[j * self.cols + i] = (0.5 - d / self.pitch).clamp(0.0, 1.0);
            }
        }
        coverage
    }

    /// `coverage` blurred by a Gaussian of deviation `sigma` (pixels).
    // limit-ok: the grid is made by `Grid::over`, at most 1500 cells across and down
    fn blur(&self, coverage: &mut [f32], sigma: f32) {
        let (cols, rows) = (self.cols, self.rows);
        let deviation = sigma / self.pitch;
        if deviation <= 0.3 {
            return;
        }
        let reach = (3.0 * deviation).ceil() as isize;
        let kernel: Vec<f32> = (-reach..=reach).map(|k| (-((k * k) as f32) / (2.0 * deviation * deviation)).exp()).collect();
        let total: f32 = kernel.iter().sum();
        let kernel: Vec<f32> = kernel.iter().map(|k| k / total).collect();
        let mut across = vec![0f32; cols * rows];
        for j in 0..rows {
            for i in 0..cols as isize {
                let mut sum = 0.0;
                for (n, w) in kernel.iter().enumerate() {
                    let at = i + n as isize - reach;
                    if at >= 0 && at < cols as isize {
                        sum += w * coverage[j * cols + at as usize];
                    }
                }
                across[j * cols + i as usize] = sum;
            }
        }
        for j in 0..rows as isize {
            for i in 0..cols {
                let mut sum = 0.0;
                for (n, w) in kernel.iter().enumerate() {
                    let at = j + n as isize - reach;
                    if at >= 0 && at < rows as isize {
                        sum += w * across[at as usize * cols + i];
                    }
                }
                coverage[j as usize * cols + i] = sum;
            }
        }
    }

    /// The picture of `alpha` (0 to 1 at each cell) in `rgba`'s colour, and the rectangle it covers.
    fn image(&self, alpha: &[f32], rgba: Rgba) -> (Image, Bounds<Pixels>) {
        let (r, g, b) = print_color().map_for(crate::export_print::PaintKind::Fill, ((rgba.r * 255.0).round() as u8, (rgba.g * 255.0).round() as u8, (rgba.b * 255.0).round() as u8));
        let pixels: Vec<u8> = alpha.iter().flat_map(|c| [r, g, b, (c * rgba.a * 255.0).round().clamp(0.0, 255.0) as u8]).collect();
        let image = Image::from_rgba8(pixels, self.cols as u32, self.rows as u32);
        let rect = Bounds::new(gpui_kit::point(gpui_kit::px(self.left), gpui_kit::px(self.top)), gpui_kit::size(gpui_kit::px(self.cols as f32 * self.pitch), gpui_kit::px(self.rows as f32 * self.pitch)));
        (image, rect)
    }
}

/// The picture of a blurred shadow: the rounded rectangle `bounds` (the shadow before it is blurred), its coverage blurred by a Gaussian of deviation
/// `sigma` (pixels) and coloured, as straight RGBA with the shadow's alpha where the rectangle is whole. The rectangle the picture covers goes with it.
fn shadow_image(bounds: &Bounds<Pixels>, radii: &Corners<Pixels>, shadow_color: Hsla, sigma: f32) -> Option<(Image, Bounds<Pixels>)> {
    let rgba = shadow_color.to_rgb();
    let (bw, bh) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    if rgba.a <= 0.0 || bw <= 0.0 || bh <= 0.0 {
        return None;
    }
    let sigma = sigma.max(0.0);
    let margin = 3.0 * sigma;
    let grid = Grid::over(f32::from(bounds.left()) - margin, f32::from(bounds.top()) - margin, bw + 2.0 * margin, bh + 2.0 * margin, sigma);
    let mut coverage = grid.coverage(bounds, radii);
    grid.blur(&mut coverage, sigma);
    Some(grid.image(&coverage, rgba))
}

/// The shadow inside a shape (`a:innerShdw`) as a coverage over a grid: it falls where the `hole` (the shape moved by the shadow's offset, with the
/// same corners) does not cover, its edge blurred by `sigma`, and only inside the shape `element`. The grid covers the shape's rectangle and the
/// reach of the blur round it (the hole is blurred where it goes past the shape too).
fn inner_shadow_alpha(element: &Bounds<Pixels>, element_radii: &Corners<Pixels>, hole: &Bounds<Pixels>, hole_radii: &Corners<Pixels>, sigma: f32) -> Option<(Grid, Vec<f32>)> {
    let (ew, eh) = (f32::from(element.size.width), f32::from(element.size.height));
    if ew <= 0.0 || eh <= 0.0 {
        return None;
    }
    let sigma = sigma.max(0.0);
    let margin = 3.0 * sigma;
    let grid = Grid::over(f32::from(element.left()) - margin, f32::from(element.top()) - margin, ew + 2.0 * margin, eh + 2.0 * margin, sigma);
    let mut covered = grid.coverage(hole, hole_radii);
    grid.blur(&mut covered, sigma);
    let inside = grid.coverage(element, element_radii);
    let alpha = covered.iter().zip(&inside).map(|(c, i)| (1.0 - c) * i).collect();
    Some((grid, alpha))
}

/// The picture of a shadow inside a shape (`a:innerShdw`, see `inner_shadow_alpha`), and the rectangle it covers.
fn inner_shadow_image(element: &Bounds<Pixels>, element_radii: &Corners<Pixels>, hole: &Bounds<Pixels>, hole_radii: &Corners<Pixels>, shadow_color: Hsla, sigma: f32) -> Option<(Image, Bounds<Pixels>)> {
    let rgba = shadow_color.to_rgb();
    if rgba.a <= 0.0 {
        return None;
    }
    let (grid, alpha) = inner_shadow_alpha(element, element_radii, hole, hole_radii, sigma)?;
    Some(grid.image(&alpha, rgba))
}

/// A hash of all the bytes of a picture (8 at a time, multiplied and folded in), to tell pictures by what they hold.
fn pixel_hash(bytes: &[u8]) -> u64 {
    const K: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut h = bytes.len() as u64;
    let mut chunks = bytes.chunks_exact(8);
    for c in &mut chunks {
        let v = u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
        h = (h.rotate_left(5) ^ v).wrapping_mul(K);
    }
    for b in chunks.remainder() {
        h = (h.rotate_left(5) ^ *b as u64).wrapping_mul(K);
    }
    h
}

/// The thin black line of the pure black and white print over `path` (a fill's own path): [`HAIRLINE_PT`] wide on the page, so `1 / k` of it in the
/// window's pixels; round ends and joins, a miter limit of 10.
fn draw_hairline(s: &mut Surface, path: &Path, k: f32) {
    s.set_fill(None);
    s.set_stroke(Some(Stroke {
        paint: rgb::Color::new(0, 0, 0).into(),
        width: HAIRLINE_PT / k.max(1e-6),
        opacity: NormalizedF32::ONE,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        miter_limit: 10.0,
        ..Stroke::default()
    }));
    s.draw_path(path);
    s.set_stroke(None);
}

fn rect_path(x0: f32, y0: f32, x1: f32, y1: f32) -> Option<Path> {
    let rect = krilla::geom::Rect::from_ltrb(x0, y0, x1.max(x0 + 0.001), y1.max(y0 + 0.001))?;
    let mut pb = PathBuilder::new();
    pb.push_rect(rect);
    pb.finish()
}

fn shrink(radii: &Corners<Pixels>, by: f32) -> Corners<Pixels> {
    let s = |r: Pixels| gpui_kit::px((f32::from(r) - by).max(0.0));
    Corners { top_left: s(radii.top_left), top_right: s(radii.top_right), bottom_right: s(radii.bottom_right), bottom_left: s(radii.bottom_left) }
}

/// A rectangle with rounded corners (quarter circles as cubic curves).
fn rounded_rect(bounds: &Bounds<Pixels>, radii: &Corners<Pixels>) -> Option<Path> {
    let (l, t, r, b) = (f32::from(bounds.left()), f32::from(bounds.top()), f32::from(bounds.right()), f32::from(bounds.bottom()));
    let (w, h) = (r - l, b - t);
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let cap = |v: Pixels| f32::from(v).clamp(0.0, w.min(h) / 2.0);
    let (tl, tr, br, bl) = (cap(radii.top_left), cap(radii.top_right), cap(radii.bottom_right), cap(radii.bottom_left));
    if tl + tr + br + bl <= 0.0 {
        return rect_path(l, t, r, b);
    }
    // The control distance of a quarter circle.
    const K: f32 = 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(l + tl, t);
    pb.line_to(r - tr, t);
    pb.cubic_to(r - tr + tr * K, t, r, t + tr - tr * K, r, t + tr);
    pb.line_to(r, b - br);
    pb.cubic_to(r, b - br + br * K, r - br + br * K, b, r - br, b);
    pb.line_to(l + bl, b);
    pb.cubic_to(l + bl - bl * K, b, l, b - bl + bl * K, l, b - bl);
    pb.line_to(l, t + tl);
    pb.cubic_to(l, t + tl - tl * K, l + tl - tl * K, t, l + tl, t);
    pb.close();
    pb.finish()
}

fn outline_path(verbs: &[OutlineVerb]) -> Option<Path> {
    let f = f32::from;
    let mut pb = PathBuilder::new();
    for verb in verbs {
        match *verb {
            OutlineVerb::MoveTo(p) => pb.move_to(f(p.x), f(p.y)),
            OutlineVerb::LineTo(p) => pb.line_to(f(p.x), f(p.y)),
            OutlineVerb::QuadTo(c, p) => pb.quad_to(f(c.x), f(c.y), f(p.x), f(p.y)),
            OutlineVerb::CubicTo(c1, c2, p) => pb.cubic_to(f(c1.x), f(c1.y), f(c2.x), f(c2.y), f(p.x), f(p.y)),
            OutlineVerb::Close => pb.close(),
        }
    }
    pb.finish()
}

fn verb_points(verb: &OutlineVerb) -> Vec<gpui_kit::Point<Pixels>> {
    match *verb {
        OutlineVerb::MoveTo(p) | OutlineVerb::LineTo(p) => vec![p],
        OutlineVerb::QuadTo(c, p) => vec![c, p],
        OutlineVerb::CubicTo(c1, c2, p) => vec![c1, c2, p],
        OutlineVerb::Close => Vec::new(),
    }
}

/// The box around `points`.
fn bounds_of(points: &[gpui_kit::Point<Pixels>]) -> Option<Bounds<Pixels>> {
    let (first, rest) = points.split_first()?;
    let (mut lo, mut hi) = (*first, *first);
    for p in rest {
        lo = gpui_kit::point(lo.x.min(p.x), lo.y.min(p.y));
        hi = gpui_kit::point(hi.x.max(p.x), hi.y.max(p.y));
    }
    Some(Bounds::from_corners(lo, hi))
}

fn triangles_path(triangles: &[[gpui_kit::Point<Pixels>; 3]]) -> Option<Path> {
    let f = f32::from;
    let mut pb = PathBuilder::new();
    for [a, b, c] in triangles {
        pb.move_to(f(a.x), f(a.y));
        pb.line_to(f(b.x), f(b.y));
        pb.line_to(f(c.x), f(c.y));
        pb.close();
    }
    pb.finish()
}

thread_local! {
    /// How the pages being written print their colours (the print settings' グレースケール / 白黒, #225): every colour, picture and shadow
    /// of the vector PDF goes through `PrintColor::map`, as the picture route's pixels do.
    static PRINT_COLOR: std::cell::Cell<crate::export_print::PrintColor> = const { std::cell::Cell::new(crate::export_print::PrintColor::Color) };
}

thread_local! {
    /// The layer being written: its pixels to the page's points (`k`, and the page point of its pixel (0, 0)), for what is fixed to the paper (`dots_fill`).
    static PAGE_MAP: std::cell::Cell<(f32, (f32, f32))> = const { std::cell::Cell::new((1.0, (0.0, 0.0))) };
}

thread_local! {
    /// The page is on a paper: all lines are drawn in whole device pixels (`PdfWriter::fit_to_paper`).
    static ROUND_LINES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

thread_local! {
    /// What is being drawn is inside a chart (the pure black and white print keeps a chart's fills in grey).
    static IN_CHART: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A device pixel of the printer PowerPoint prints to (Microsoft Print to PDF, 600 dpi) in points: 0.12 pt, 0.16 of the units of its PDF (0.75 pt).
const DEVICE_PIXEL_PT: f32 = 72.0 / 600.0;

/// The width a line of a chart is drawn at on the page, in the window's pixels (`k` points of the page to a pixel): PowerPoint draws it in whole device pixels,
/// `n = round(width in points / DEVICE_PIXEL_PT)` of them, and a line of one pixel or less as the driver's thin line of `HAIRLINE_PT` (the same rule as the shapes':
/// `n = round(pt x s x 6.25)` with `s` the units of its PDF per point of the slide; `tasks/doc/requests/2026-11-20-225-chart-print-result.md`).
pub(crate) fn printed_line_width(width_px: f32, k: f32) -> f32 {
    let k = k.max(1e-6);
    // A half is rounded down: the lines of exactly n + 0.5 pixels (3 pt at 2/3 of the PDF's units to a point, 1.5 pt at 4/3, 3 pt at 22/15) are all n pixels in
    // Microsoft 365's PDFs on 5 papers; `TIE` takes the arithmetic's noise (an f32's, about 1e-5) for the tie it is.
    const TIE: f32 = 1e-3;
    let n = (width_px * k / DEVICE_PIXEL_PT - 0.5 - TIE).ceil();
    (if n >= 2.0 { n * DEVICE_PIXEL_PT } else { HAIRLINE_PT }) / k
}

fn print_color() -> crate::export_print::PrintColor {
    PRINT_COLOR.with(|c| c.get())
}

/// A colour and its opacity. The PDF is always sRGB: the CMYK conversion of a print is the printer driver's (a file with the CMYK
/// mode on shows its colours as the press would print them on the screen only).
fn color(c: Hsla, kind: crate::export_print::PaintKind) -> (krilla::color::Color, NormalizedF32) {
    let Rgba { r, g, b, a } = Rgba::from(c);
    let u = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let opacity = NormalizedF32::new(a.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE);
    // Inside a chart the pure black and white print keeps the grey of the colours (Rec.709): of the fills, and of the lines (in grey the lines are black).
    let in_chart_bw = print_color() == crate::export_print::PrintColor::BlackWhite && IN_CHART.with(|c| c.get());
    let (r, g, b) = match kind {
        PaintKind::Fill | PaintKind::Line if in_chart_bw => crate::export_print::PrintColor::Gray.map_for(PaintKind::Fill, (u(r), u(g), u(b))),
        _ => print_color().map_for(kind, (u(r), u(g), u(b))),
    };
    (rgb::Color::new(r, g, b).into(), opacity)
}

/// The tiles of the automatic series' patterns of the pure black and white print, series 3 to 19 (the series numbered `((n - 1) mod 19) + 1`; 1 is black and 2 white, both
/// plain fills): rows of the tile (`|` between them) from the top, `#` black. A cell is a unit (1/96 inch) square; the tile's row 0 is the cell row `j = 0`, which is the
/// one above the first row of the slide (the cells are numbered `i = floor(x - Ox)`, `j = floor(y - Oy) + 1` from the slide's top left corner `(Ox, Oy)` on the page: Microsoft
/// 365's PDFs of bars, areas and pies of 6, 12 and 24 series on slides, notes and 1 to 10 slides a page, `tasks/doc/requests/2026-11-23-225-patterns-7plus-result.md`;
/// the same table is `tasks/doc/requests/2026-11-23-225-patterns-7plus-tiles.tsv`).
const DOT_TILES: [&str; 17] = [
    ".#|#.", // 3: 2 x 2, 50%
    "####|.###|####|##.#", // 4: 4 x 4, 87.5%
    "..#.|#...", // 5: 4 x 2, 25%
    "........|#.......|........|....#...", // 6: 8 x 4, 6.25%
    ".|#|#|.", // 7: 1 x 4, 50%
    "##..", // 8: 4 x 1, 50%
    "#..#|##..|.##.|..##", // 9: 4 x 4, 50%
    "#..#|..##|.##.|##..", // 10: 4 x 4, 50%
    "#..#|#..#|.##.|.##.", // 11: 4 x 4, 50%
    "#..#|####|.##.|####", // 12: 4 x 4, 75%
    ".|#|.|.", // 13: 1 x 4, 25%
    "#...", // 14: 4 x 1, 25%
    "...#|#...|.#..|..#.", // 15: 4 x 4, 25%
    "#...|...#|..#.|.#..", // 16: 4 x 4, 25%
    "#...|####|#...|#...", // 17: 4 x 4, 43.75%
    "#......#|#......#|.#....#.|..#..#..|...##...|...##...|..#..#..|.#....#.", // 18: 8 x 8, 25%
    "........|#.......|........|........|........|....#...|........|........", // 19: 8 x 8, 3.125%
];

/// The black or white of the cell (`x`, `y`) of the pattern of automatic series `n` (3 to 19), in units of 1/96 inch counted from the slide's top left corner (see `DOT_TILES`
/// for the rows).
pub(crate) fn dot_is_black(n: u8, x: u32, y: u32) -> bool {
    let Some(tile) = DOT_TILES.get(usize::from(n).wrapping_sub(3)) else { return false };
    let rows: Vec<&str> = tile.split('|').collect();
    let row = rows[y as usize % rows.len()].as_bytes();
    row[x as usize % row.len()] == b'#'
}

/// The pattern as a tiling pattern fixed to the slide's top left corner: its cells are 1/96 inch (0.75 pt) squares, whatever the slide's scale (PowerPoint prints them so:
/// the cells keep their size on a handout, and move with the slide). The pattern's space is the page in points; its transform takes that to the layer's pixels
/// (the page's point `p` is `origin + k * pixel`, and the layer's origin is the slide's top left corner).
fn dots_fill(s: &mut Surface, n: u8) -> Fill {
    const UNIT_PT: f32 = 0.75;
    // The tile is 8 by 8 cells, whatever its own period (1, 2, 4 or 8 across and down).
    const SIDE: u32 = 8;
    let (k, _) = PAGE_MAP.with(|m| m.get());
    let mut builder = s.stream_builder();
    {
        let mut tile = builder.surface();
        let paint = |v: u8| Fill { paint: rgb::Color::new(v, v, v).into(), opacity: NormalizedF32::ONE, rule: FillRule::NonZero };
        if let Some(path) = rect_path(0.0, 0.0, SIDE as f32 * UNIT_PT, SIDE as f32 * UNIT_PT) {
            tile.set_fill(Some(paint(255)));
            tile.draw_path(&path);
        }
        tile.set_fill(Some(paint(0)));
        for y in 0..SIDE {
            for x in 0..SIDE {
                if dot_is_black(n, x, y)
                    && let Some(path) = rect_path(x as f32 * UNIT_PT, y as f32 * UNIT_PT, (x + 1) as f32 * UNIT_PT, (y + 1) as f32 * UNIT_PT)
                {
                    tile.draw_path(&path);
                }
            }
        }
        tile.finish();
    }
    let k = k.max(1e-6);
    // The tile's row 0 is the cell row 0, a unit above the slide's top.
    let pattern = krilla::paint::Pattern { stream: builder.finish(), transform: Transform::from_row(1.0 / k, 0.0, 0.0, 1.0 / k, 0.0, -UNIT_PT / k), width: SIDE as f32 * UNIT_PT, height: SIDE as f32 * UNIT_PT };
    Fill { paint: pattern.into(), opacity: NormalizedF32::ONE, rule: FillRule::NonZero }
}

/// The fill for a background over `bounds`: a color, or a linear gradient
/// (at the CSS angle GPUI's gradients have); `None` when transparent.
fn fill_of(s: &mut Surface, background: &Background, bounds: &Bounds<Pixels>, kind: PaintKind) -> Option<Fill> {
    // The dots of the pure black and white print's automatic series (`shape_view::print_dots_background`).
    if let Some((angle, _)) = background.as_linear_gradient()
        && let Some(n) = crate::render::shape_view::print_dots_series(angle)
    {
        return Some(dots_fill(s, n));
    }
    if let Some(c) = background.as_solid() {
        if c.a <= 0.0 {
            return None;
        }
        let (paint, opacity) = color(c, kind);
        return Some(Fill { paint: paint.into(), opacity, rule: FillRule::NonZero });
    }
    let (angle, stops) = background.as_linear_gradient()?;
    let (cx, cy) = (f32::from(bounds.center().x), f32::from(bounds.center().y));
    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let a = angle.to_radians();
    let (dx, dy) = (a.sin(), -a.cos());
    let half = ((w * a.sin()).abs() + (h * a.cos()).abs()) / 2.0;
    let stops = stops
        .iter()
        .map(|s| {
            let (paint, opacity) = color(s.color, PaintKind::Fill);
            Stop { offset: NormalizedF32::new(s.percentage.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ZERO), color: paint.into(), opacity }
        })
        .collect();
    let gradient = LinearGradient {
        x1: cx - dx * half,
        y1: cy - dy * half,
        x2: cx + dx * half,
        y2: cy + dy * half,
        transform: Transform::default(),
        spread_method: SpreadMethod::Pad,
        stops,
        anti_alias: false,
    };
    Some(Fill { paint: gradient.into(), opacity: NormalizedF32::ONE, rule: FillRule::NonZero })
}

/// The character each glyph of a font stands for (the first one mapped to
/// it), for the text of the PDF.
/// How far a font's glyphs reach above and below the baseline, in ems:
/// Windows' clipping ascent and descent (`OS/2`, meant to hold the glyphs),
/// else the bounding box (`head`), else generously.
fn vertical_extent(data: &[u8], index: u32) -> (f32, f32) {
    use skrifa::raw::TableProvider as _;
    let Ok(font) = skrifa::FontRef::from_index(data, index) else { return (1.5, 1.0) };
    let Ok(head) = font.head() else { return (1.5, 1.0) };
    let em = f32::from(head.units_per_em()).max(1.0);
    let windows = font.os2().ok().map(|os2| (f32::from(os2.us_win_ascent()) / em, f32::from(os2.us_win_descent()) / em));
    let bounds = (f32::from(head.y_max()) / em, -f32::from(head.y_min()) / em);
    windows.filter(|(a, _)| *a > 0.0).or(Some(bounds)).filter(|(a, d)| *a > 0.0 && *d >= 0.0).unwrap_or((1.5, 1.0))
}

/// A copy of the font whose `OS/2` values make krilla write the `/FontDescriptor` numbers Word writes (GitHub issue #188), or `None` when the
/// font already gives them (or has no `OS/2` version 2 table). krilla reads the descriptor's `/Ascent` from `sTypoAscender` and `/CapHeight` from
/// `sCapHeight`; Word writes `/Ascent` = `hhea.ascender`, `/Descent` = `OS/2.sTypoDescender` (krilla does the same) and `/CapHeight` =
/// `OS/2.sTypoAscender` (not `sCapHeight`). Word's and PowerPoint's PDFs (tasks/doc/issue54-check-20261109/m29-heading/word-issue54-symbols.pdf, tasks/doc/m64-images/powerpoint-turn-matrix5.pdf, the Windows result of #188) show it for Meiryo
/// (1060 / -122 / 878: hhea 2171, typo 1798 and -250 of 2048), MS Mincho and MS Gothic (859 / -141 / 859), Yu Mincho and Yu Gothic (880 / -120 /
/// 880) and Arial (905 / -210 / 728). So the copy gets `sTypoAscender` := `hhea.ascender` and `sCapHeight` := the old `sTypoAscender`; nothing
/// but the descriptor reads those two fields of the copy (the glyphs, the advances and the subset come from the tables that are the same).
/// `/FontBBox` (Word: head xMin, sTypoDescender, head xMax, sTypoAscender) is the union of the used glyphs' outlines in krilla and cannot be
/// reached from the font's bytes.
pub(crate) fn descriptor_metrics_font(data: &[u8], index: u32) -> Option<Vec<u8>> {
    let patches = descriptor_metrics_patches(data, index)?;
    let mut copy = data.to_vec();
    apply_patches(&mut copy, &patches);
    Some(copy)
}

/// What `descriptor_metrics_font` changes in the copy, as a position and two bytes each (`OS/2.sTypoAscender` and `sCapHeight`), so that a mapped font file can be patched in a
/// private mapping (`shape_view::private_patched_font`) without a copy of the whole. `None` when the font is left as it is.
pub(crate) fn descriptor_metrics_patches(data: &[u8], index: u32) -> Option<Vec<(usize, [u8; 2])>> {
    let u16_at = |at: usize| data.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize);
    let u32_at = |at: usize| data.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
    // A collection's directory starts at the face's offset.
    let start = if data.get(0..4) == Some(b"ttcf") { u32_at(12 + 4 * index as usize)? } else { 0 };
    let tables = u16_at(start + 4)?;
    let table = |tag: &[u8; 4]| (0..tables).find_map(|i| (data.get(start + 12 + 16 * i..start + 16 + 16 * i)? == tag).then(|| u32_at(start + 20 + 16 * i)).flatten());
    let hhea = table(b"hhea")?;
    let os2 = table(b"OS/2")?;
    // sCapHeight is in OS/2 version 2 and later.
    if u16_at(os2)? < 2 || u16_at(os2 + 88).is_none() {
        return None;
    }
    let hhea_ascender = u16_at(hhea + 4)?;
    let typo_ascender = u16_at(os2 + 68)?;
    let cap_height = u16_at(os2 + 88)?;
    if hhea_ascender == typo_ascender && cap_height == typo_ascender {
        return None;
    }
    Some(vec![(os2 + 68, (hhea_ascender as u16).to_be_bytes()), (os2 + 88, (typo_ascender as u16).to_be_bytes())])
}

/// The positions and bytes that make the PDF's width (`W`) of each Hangul syllable of a font its whole em, in a copy of the font's `hmtx` (#297): the layout puts the syllables an em apart (Word's
/// layout of Hangul is by the em, and the stand-in typeface's own advance, Apple SD Gothic Neo's 0.865 em, is narrower), and a PDF whose widths are narrower than the distance between the
/// glyphs reads as a gap, a space, to the program that extracts its text (`종 이 상 자`). With the width the em the gap is part of the glyph, and the word is one. Only the glyphs of the
/// syllables (U+AC00 to U+D7A3) that a font has in its long metrics and whose advance is under the em are patched; a variable font keeps its advances (its `HVAR` would not follow
/// the table). `characters` maps a glyph to the characters it draws.
pub(crate) fn hangul_advance_patches(data: &[u8], index: u32, characters: &HashMap<u32, String>) -> Vec<(usize, [u8; 2])> {
    let u16_at = |at: usize| data.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize);
    let u32_at = |at: usize| data.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let patches = || -> Option<Vec<(usize, [u8; 2])>> {
        let start = if data.get(0..4) == Some(b"ttcf") { u32_at(12 + 4 * index as usize)? } else { 0 };
        let tables = u16_at(start + 4)?;
        let table = |tag: &[u8; 4]| (0..tables).find_map(|i| (data.get(start + 12 + 16 * i..start + 16 + 16 * i)? == tag).then(|| u32_at(start + 20 + 16 * i)).flatten());
        if table(b"fvar").is_some() {
            return None;
        }
        let (head, hhea, hmtx) = (table(b"head")?, table(b"hhea")?, table(b"hmtx")?);
        let em = u16_at(head + 18)?;
        let long_metrics = u16_at(hhea + 34)?;
        let mut out = Vec::new();
        for (glyph, text) in characters {
            let glyph = *glyph as usize;
            let mut chars = text.chars();
            let (Some(c), None) = (chars.next(), chars.next()) else { continue };
            if !('\u{AC00}'..='\u{D7A3}').contains(&c) || glyph >= long_metrics {
                continue;
            }
            let at = hmtx + 4 * glyph;
            if u16_at(at)? < em {
                out.push((at, (em as u16).to_be_bytes()));
            }
        }
        Some(out)
    };
    patches().unwrap_or_default()
}

fn apply_patches(data: &mut [u8], patches: &[(usize, [u8; 2])]) {
    for (at, bytes) in patches {
        data[*at..*at + 2].copy_from_slice(bytes);
    }
}

/// The advances of a font's glyphs, in ems (`hmtx`); empty when they
/// cannot be read.
fn glyph_advances(data: &[u8], index: u32, variations: &Variations) -> Vec<f32> {
    use skrifa::MetadataProvider as _;
    let Ok(font) = skrifa::FontRef::from_index(data, index) else { return Vec::new() };
    // At the variable font's axis values (the default instance when it is not variable).
    let location = font.axes().location(variations.iter().map(|(tag, value)| (skrifa::Tag::new(tag), *value)));
    let metrics = font.glyph_metrics(skrifa::instance::Size::unscaled(), &location);
    let em = font.metrics(skrifa::instance::Size::unscaled(), skrifa::instance::LocationRef::default()).units_per_em.max(1) as f32;
    (0..glyph_count(data, index)).map(|g| metrics.advance_width(skrifa::GlyphId::new(g)).unwrap_or(em) / em).collect()
}

/// How many glyphs a font has.
fn glyph_count(data: &[u8], index: u32) -> u32 {
    use skrifa::raw::TableProvider as _;
    skrifa::FontRef::from_index(data, index).ok().and_then(|font| font.maxp().ok()).map_or(0, |maxp| u32::from(maxp.num_glyphs()))
}

/// A font's PostScript name, for messages.
pub(crate) fn font_name(data: &[u8], index: u32) -> String {
    use skrifa::MetadataProvider as _;
    skrifa::FontRef::from_index(data, index)
        .ok()
        .and_then(|font| font.localized_strings(skrifa::string::StringId::POSTSCRIPT_NAME).english_or_first())
        .map_or_else(|| "?".to_string(), |name| name.to_string())
}

/// The character a glyph is copied as. Several characters often share a
/// glyph (the em dash U+2014 is also U+0336's in some fonts, the en dash
/// U+2013 is the figure dash U+2012's): the one a person typed is the plain
/// one, so combining marks, private use, odd spaces and the figure dash
/// lose to the rest, and the lowest code wins among equals. (Found by
/// pdftotext on the exported coverage files docx-DREF-04 and 05.)
fn glyph_characters(data: &[u8], index: u32) -> HashMap<u32, String> {
    use skrifa::MetadataProvider as _;
    let mut out: HashMap<u32, (u32, char)> = HashMap::new();
    let Ok(font) = skrifa::FontRef::from_index(data, index) else { return HashMap::new() };
    let penalty = |code: u32| -> u32 {
        match code {
            // The control characters (U+0000, U+0009, U+000D ...): a CFF font (Yu Gothic, Hiragino) maps them to the space's glyph as well, and the smallest code won, so a space was copied as U+0000 (GitHub issue #363).
            0x0000..=0x001F | 0x007F..=0x009F => 4,
            0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F => 3,
            0xE000..=0xF8FF => 3,
            // Kangxi radicals and the radicals supplement (⼤ for 大, ⻄ for 西:
            // a Japanese font maps them to the ideograph's glyph), and the
            // compatibility ideographs.
            0x2E80..=0x2FDF | 0xF900..=0xFAFF | 0x2F800..=0x2FA1F => 3,
            0x02BC | 0x2012 | 0x00A0 | 0x00AD | 0x2000..=0x200B | 0x202F | 0x205F => 2,
            _ => 0,
        }
    };
    for (code, glyph) in font.charmap().mappings() {
        let Some(c) = char::from_u32(code) else { continue };
        let candidate = (penalty(code), c);
        out.entry(glyph.to_u32())
            .and_modify(|best| {
                if (candidate.0, candidate.1 as u32) < (best.0, best.1 as u32) {
                    *best = candidate;
                }
            })
            .or_insert(candidate);
    }
    use skrifa::raw::{TableProvider as _, tables::gsub::{SingleSubst, SubstitutionSubtables}};
    if let Ok(gsub) = font.gsub()
        && let Ok(lookups) = gsub.lookup_list()
    {
        for lookup in lookups.lookups().iter().flatten() {
            if let Ok(SubstitutionSubtables::Single(subs)) = lookup.subtables() {
                for sub in subs.iter().flatten() {
                    match sub {
                        SingleSubst::Format1(f1) => {
                            let delta = f1.delta_glyph_id() as i32;
                            if let Ok(cov) = f1.coverage() {
                                for src in cov.iter() {
                                    let dst = (src.to_u32() as i32 + delta).rem_euclid(65536) as u32;
                                    if let Some(&cand) = out.get(&src.to_u32()) {
                                        out.entry(dst).or_insert(cand);
                                    }
                                }
                            }
                        }
                        SingleSubst::Format2(f2) => {
                            if let Ok(cov) = f2.coverage() {
                                for (src, dst) in cov.iter().zip(f2.substitute_glyph_ids()) {
                                    if let Some(&cand) = out.get(&src.to_u32()) {
                                        out.entry(dst.get().to_u32()).or_insert(cand);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let mut out: HashMap<u32, String> = out.into_iter().map(|(g, (_, c))| (g, c.to_string())).collect();
    // A glyph only a variation sequence reaches (an IVS of the cmap's format 14: 葛 + U+E0100) is copied as the base and its selector, so that
    // the text copied from the PDF is the pair, not the plain kanji or nothing (GitHub issue #158). A glyph that a plain character also reaches
    // keeps that character unless it is one of the odd ones (compatibility ideographs, private use).
    {
        use skrifa::charmap::MapVariant;
        for (base, selector, variant) in font.charmap().variant_mappings() {
            let MapVariant::Variant(glyph) = variant else { continue };
            let (Some(base), Some(selector)) = (char::from_u32(base), char::from_u32(selector)) else { continue };
            let odd = out.get(&glyph.to_u32()).is_none_or(|t| t.chars().next().is_none_or(|c| penalty(c as u32) > 0));
            if odd {
                out.insert(glyph.to_u32(), format!("{base}{selector}"));
            }
        }
    }
    // A glyph the font's GSUB makes of several (a ligature, or か + U+309A as か゚: no character of the font's cmap is that glyph) is copied as
    // the characters of the glyphs it replaces, in order (GitHub issue #163: the PDF's text for か゚ and the like was empty).
    if let Ok(gsub) = font.gsub()
        && let Ok(lookups) = gsub.lookup_list()
    {
        for lookup in lookups.lookups().iter().flatten() {
            if let Ok(SubstitutionSubtables::Ligature(subs)) = lookup.subtables() {
                for sub in subs.iter().flatten() {
                    let Ok(cov) = sub.coverage() else { continue };
                    for (first, set) in cov.iter().zip(sub.ligature_sets().iter()) {
                        let Ok(set) = set else { continue };
                        for lig in set.ligatures().iter().flatten() {
                            let target = lig.ligature_glyph().to_u32();
                            if out.contains_key(&target) {
                                continue;
                            }
                            let mut text = String::new();
                            let known = std::iter::once(first.to_u32()).chain(lig.component_glyph_ids().iter().map(|g| g.get().to_u32())).all(|g| match out.get(&g) {
                                Some(c) => {
                                    text.push_str(c);
                                    true
                                }
                                None => false,
                            });
                            if known {
                                out.insert(target, text);
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A blur over a rectangle a trillion points wide is held to a grid of at most 1500 cells a side (GitHub issues #350, #351).
    #[test]
    fn a_grid_over_a_huge_rectangle_is_held_to_1500_cells() {
        let grid = Grid::over(0.0, 0.0, 1e12, 1e12, 1.0);
        assert!(grid.cols <= 1502 && grid.rows <= 1502, "{} x {}", grid.cols, grid.rows);
    }
    use gpui_kit::{point, px, size};

    /// A glyph that the font's GSUB ligature lookup makes of several characters is copied as all of them, not as nothing (GitHub issue #163, か゚
    /// as Yu Gothic makes it of か and U+309A): Carlito's `ch` and `ffb` ligatures, which no cmap entry reaches.
    #[test]
    fn a_glyph_made_of_several_characters_is_copied_as_them() {
    if !["github-issue"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
        let path = ["fonts/carlito/Carlito-Regular.ttf", "../ibis-office-render/fonts/carlito/Carlito-Regular.ttf"].into_iter().map(|p| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(p)).find(|p| p.exists()).expect("Carlito");
        let data = std::fs::read(path).unwrap();
        let characters = glyph_characters(&data, 0);
        let copied: std::collections::HashSet<&str> = characters.values().map(|s| s.as_str()).collect();
        assert!(copied.contains("ch") && copied.contains("ffb"), "ligatures that no cmap entry reaches (Carlito's lookups 36 and 37) are copied as their letters");
        assert!(characters.values().any(|s| s.chars().count() > 1), "some glyph is copied as several characters");
        assert!(copied.contains("a") && copied.contains("A"), "single glyphs stay as they were");
    }

    /// GitHub issue #158: a glyph an IVS reaches (IPAmj Mincho's 葛 + U+E0100 and the like) is copied as the base and the selector. Reads the font the
    /// Setup dialog downloaded (or the one under test/github-issue/158) and does nothing when this machine has none.
    #[test]
    fn a_glyph_an_ivs_reaches_is_copied_as_the_pair() {
    if !["github-issue"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let candidates = [root.join("test/github-issue/158/ipamj-00601/ipamjm.ttf")];
        let Some(path) = candidates.iter().find(|p| p.exists()) else { return };
        let data = std::fs::read(path).unwrap();
        let characters = glyph_characters(&data, 0);
        use skrifa::MetadataProvider as _;
        let font = skrifa::FontRef::from_index(&data, 0).unwrap();
        let mut pairs = 0;
        for (base, selector, variant) in font.charmap().variant_mappings() {
            if let skrifa::charmap::MapVariant::Variant(glyph) = variant {
                let text = characters.get(&glyph.to_u32()).expect("the glyph has a copied text");
                let want = format!("{}{}", char::from_u32(base).unwrap(), char::from_u32(selector).unwrap());
                if text == &want {
                    pairs += 1;
                }
            }
        }
        assert!(pairs > 1000, "the IVS glyphs are copied as base + selector ({pairs} of them)");
    }

    fn bounds(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    /// An inner shadow (`a:innerShdw`) is no longer left out of the PDF: with the shape moved 6 px right and down as the hole, the shadow is
    /// along the shape's top and left edges inside it, and nowhere else (not in the middle, not along the bottom and right edges, not outside).
    #[test]
    fn an_inner_shadow_falls_inside_the_shape_along_the_edges_the_offset_uncovers() {
    if !["github-issue"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
        let element = bounds(10.0, 10.0, 60.0, 60.0);
        let hole = bounds(16.0, 16.0, 60.0, 60.0);
        let (grid, alpha) = inner_shadow_alpha(&element, &Corners::default(), &hole, &Corners::default(), 0.1).expect("a shadow");
        let at = |x: f32, y: f32| {
            let (i, j) = (((x - grid.left) / grid.pitch).floor() as usize, ((y - grid.top) / grid.pitch).floor() as usize);
            alpha[j * grid.cols + i]
        };
        assert!(at(12.0, 40.0) > 0.9, "left edge strip: {}", at(12.0, 40.0));
        assert!(at(40.0, 12.0) > 0.9, "top edge strip: {}", at(40.0, 12.0));
        assert!(at(40.0, 40.0) < 0.05, "the middle: {}", at(40.0, 40.0));
        assert!(at(68.0, 40.0) < 0.05, "right edge, covered by the hole: {}", at(68.0, 40.0));
        assert!(at(40.0, 68.0) < 0.05, "bottom edge, covered by the hole: {}", at(40.0, 68.0));
        // Blurred (3 px), the shadow is still nowhere outside the shape: no cell whose centre is a pitch past its edge.
        let (grid, alpha) = inner_shadow_alpha(&element, &Corners::default(), &hole, &Corners::default(), 3.0).expect("a shadow");
        assert!(alpha.iter().any(|a| *a > 0.2), "a blurred shadow is still there");
        for j in 0..grid.rows {
            for i in 0..grid.cols {
                let (x, y) = (grid.left + (i as f32 + 0.5) * grid.pitch, grid.top + (j as f32 + 0.5) * grid.pitch);
                if x < 10.0 - grid.pitch || x > 70.0 + grid.pitch || y < 10.0 - grid.pitch || y > 70.0 + grid.pitch {
                    assert!(alpha[j * grid.cols + i] < 0.05, "outside the shape at ({x}, {y}): {}", alpha[j * grid.cols + i]);
                }
            }
        }
        // The picture is made, and covers the shape.
        let (_, rect) = inner_shadow_image(&element, &Corners::default(), &hole, &Corners::default(), gpui_kit::rgba(0x000000ff).into(), 0.1).expect("a picture");
        assert!(rect.left() <= element.left() && rect.right() >= element.right());
    }
}

#[cfg(test)]
mod turn_tests {
    use super::*;

    fn map(t: &Transform, x: f32, y: f32) -> (f32, f32) {
        (t.sx() * x + t.kx() * y + t.tx(), t.ky() * x + t.sy() * y + t.ty())
    }

    /// The turn put on a page is the one the GPU does: mirrored first, then clockwise (y down) about the middle of the part that shows.
    #[test]
    fn a_picture_is_turned_on_the_page_as_the_gpu_turns_it() {
    if !["github-issue"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
        let area = Bounds::new(gpui_kit::point(gpui_kit::px(100.), gpui_kit::px(100.)), gpui_kit::size(gpui_kit::px(80.), gpui_kit::px(60.)));
        let quarter = turn_about(&area, std::f32::consts::FRAC_PI_2, false, false);
        let (x, y) = map(&quarter, 140.0, 130.0);
        assert!((x - 140.0).abs() < 1e-3 && (y - 130.0).abs() < 1e-3);
        // The left of the middle goes up.
        let (x, y) = map(&quarter, 120.0, 130.0);
        assert!((x - 140.0).abs() < 1e-3 && (y - 110.0).abs() < 1e-3, "{x} {y}");
        let mirrored = turn_about(&area, 0.0, true, false);
        let (x, y) = map(&mirrored, 110.0, 120.0);
        assert!((x - 170.0).abs() < 1e-3 && (y - 120.0).abs() < 1e-3, "{x} {y}");
        let both = turn_about(&area, std::f32::consts::PI, true, false);
        let (x, y) = map(&both, 110.0, 120.0);
        // Mirrored to (170, 120), then half a turn about (140, 130): (110, 140).
        assert!((x - 110.0).abs() < 1e-3 && (y - 140.0).abs() < 1e-3, "{x} {y}");
    }

    /// The color transform of the picture embedded in a PDF is the shader's: gray is the luminance, a duotone maps it between two colors, the alpha is kept (K0119).
    #[test]
    fn a_picture_embedded_in_a_pdf_has_the_color_transform_of_the_gpu() {
    if !["github-issue"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
        let mut pixels = vec![255, 0, 0, 255, 0, 255, 0, 255, 255, 0, 0, 128];
        apply_color_transform(&mut pixels, &gpui_kit::ColorTransform::grayscale());
        assert_eq!(&pixels[0..4], &[54, 54, 54, 255]);
        assert_eq!(&pixels[4..8], &[182, 182, 182, 255]);
        assert_eq!(pixels[11], 128, "the alpha is kept");
        let mut duo = vec![255, 0, 0, 255];
        apply_color_transform(&mut duo, &gpui_kit::ColorTransform::duotone([0.0, 0.0, 1.0], [1.0, 1.0, 0.0]));
        assert_eq!(&duo, &[54, 54, 201, 255]);
        // A color made transparent (white, slope 85): white goes, black stays, and a color halfway is half; an opacity multiplies every channel.
        let mut clear = vec![255, 255, 255, 255, 0, 0, 0, 255];
        apply_color_transform(&mut clear, &gpui_kit::ColorTransform::transparent_color([1.0, 1.0, 1.0], 85.0));
        assert_eq!(&clear, &[255, 255, 255, 0, 0, 0, 0, 255]);
        let mut half = vec![200, 100, 50, 255];
        apply_color_transform(&mut half, &gpui_kit::ColorTransform::opacity(0.5));
        assert_eq!(&half, &[200, 100, 50, 128]);
        // A changed colour (red to blue): the red pixel is blue, a green one stays, a red one that is half transparent keeps its half (K0119 kind 4).
        let mut change = vec![255, 0, 0, 255, 0, 255, 0, 255, 255, 0, 0, 128];
        apply_color_transform(&mut change, &gpui_kit::ColorTransform::color_change([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 255.0 / 4.0));
        assert_eq!(&change[0..4], &[0, 0, 255, 255]);
        assert_eq!(&change[4..8], &[0, 255, 0, 255]);
        assert_eq!(&change[8..12], &[0, 0, 255, 128]);
        // A matrix with an opacity from the colour (kind 5): a gray at half opacity.
        let mut gray_half = vec![255, 0, 0, 255];
        apply_color_transform(&mut gray_half, &gpui_kit::ColorTransform::matrix_with_opacity([[0.2126, 0.7152, 0.0722]; 3], [0.0; 3], [0.0; 3], 0.5));
        assert_eq!(&gray_half, &[54, 54, 54, 128]);
        assert_ne!(color_hash(&gpui_kit::ColorTransform::color_change([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 63.75)), color_hash(&gpui_kit::ColorTransform::color_change([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], 63.75)));
        assert_ne!(color_hash(&gpui_kit::ColorTransform::matrix_with_opacity([[0.0; 3]; 3], [0.0; 3], [0.0; 3], 0.5)), color_hash(&gpui_kit::ColorTransform::matrix_with_opacity([[0.0; 3]; 3], [0.0; 3], [0.0; 3], 0.6)));
        let mut none = vec![10, 20, 30, 255];
        apply_color_transform(&mut none, &gpui_kit::ColorTransform::default());
        assert_eq!(&none, &[10, 20, 30, 255]);
        assert_eq!(color_hash(&gpui_kit::ColorTransform::default()), 0);
        assert_ne!(color_hash(&gpui_kit::ColorTransform::grayscale()), color_hash(&gpui_kit::ColorTransform::duotone([0.0, 0.0, 1.0], [1.0, 1.0, 0.0])));
    }
}

/// What of a PDF/A's conditions the document did not meet, one line each (the same ones once), with the names of the fonts concerned.
fn archival_errors(part: PdfAPart, errors: &[(krilla::configure::ValidationError, krilla::configure::Validators)], fonts: &[(Font, String)]) -> String {
    use krilla::configure::ValidationError as E;
    let name = |font: &Font| fonts.iter().find(|(f, _)| f == font).map_or("?", |(_, n)| n.as_str()).to_string();
    let mut lines: Vec<String> = errors
        .iter()
        .map(|(error, _)| match error {
            E::RestrictedLicense(font) => format!("the font {} does not allow embedding", name(font)),
            E::ContainsNotDefGlyph(font, _, text) => format!("the font {} has no glyph for {text:?}", name(font)),
            E::NoCodepointMapping(font, glyph, _) => format!("a glyph ({}) of the font {} has no character", glyph.to_u32(), name(font)),
            E::InvalidCodepointMapping(font, glyph, c, _) | E::UnicodePrivateArea(font, glyph, c, _) => format!("a glyph ({}) of the font {} is the character U+{:04X}, which may not be used", glyph.to_u32(), name(font), *c as u32),
            E::Transparency(_) => "transparency the profile does not allow".to_string(),
            E::MissingCMYKProfile => "CMYK colours with no CMYK profile".to_string(),
            E::EmbeddedFile(kind, _) => format!("an embedded file ({kind:?})"),
            other => format!("{other:?}"),
        })
        .collect();
    lines.sort();
    lines.dedup();
    format!("{} conditions not met: {}", part.label(), lines.join("; "))
}
