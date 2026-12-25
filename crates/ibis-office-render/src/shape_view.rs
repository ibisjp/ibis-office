// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Drawing slide content: backgrounds, shapes, pictures and text.
//!
//! These functions only draw; `slide_view.rs` adds selection and editing on
//! top, and `thumbnails.rs` reuses them for the slide list.

use std::collections::{HashMap, HashSet};
use std::f32::consts::PI;
use std::sync::Arc;

use gpui_kit::prelude::FluentBuilder as _;
use ibis_office_base::body_picture;
use gpui_kit::*;
use ibis_doc_model::{
    AutoShape, Color as DocColor, EMU_PER_POINT, EmuRect, Fill, Geometry, LineCap, LineEnd,
    LineJoin, LineSpacing, MediaFormat, MediaId, Picture, Placeholder, Presentation, Rgb, Shape,
    ShapeKind, Slide, Stroke, TextAlign, TextBody, TextStyle, VerticalAnchor,
};

/// Line height of single spacing, as a multiple of the font size. Shared by
/// display and the text field, so text does not jump when editing starts.
pub(crate) const LINE_HEIGHT: f32 = crate::font_metrics::POWERPOINT_SINGLE;

/// Decoded pictures and the fonts available to draw with, for one presentation.
/// Identifies one rotated drawing of a picture.
type RotatedKey = (MediaId, u64);

/// Color and contrast rendering mode for presentations and accessibility (表示 > カラー/白黒).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ColorMode {
    #[default]
    Color,
    Grayscale,
    HighContrast,
}

#[cfg(any(all(windows,feature="export"),target_family="wasm"))]
type LiveFrame=Arc<RenderImage>;
#[cfg(not(any(all(windows,feature="export"),target_family="wasm")))]
type LiveFrame=crate::media_player::Frame;

/// What the formats put in the drawing and the drawing cannot name (their crate is above this one): the app hands these functions over
/// once, when it starts (`register`, called by `ibis_office_app::register_hooks`, which every entry point calls: the window, the
/// export, the browser, the scenarios). Drawing before that panics and says so.
pub mod format_hooks {
    use std::sync::{Arc, OnceLock};

    use gpui_kit::{Div, Image};
    use ibis_doc_model::{EmuRect, FlowDocument, FormControl, Sheet, UnderlineStyle, slicer::Slicer, timeline::Timeline};

    use super::Resources;

    /// The functions the formats provide.
    pub struct Hooks {
        /// A worksheet drawn as a shape (`xlsx/sheet_view.rs`).
        pub sheet_element: fn(&Arc<Sheet>, EmuRect, f32, &Resources) -> Div,
        /// A page of a document drawn as a shape (`docx/page_view.rs`).
        pub page_element: fn(&Arc<FlowDocument>, usize, EmuRect, f32, &Resources) -> Div,
        pub slicer_element: fn(&Slicer, EmuRect, f32) -> Div,
        pub timeline_element: fn(&Timeline, EmuRect, f32) -> Div,
        pub control_element: fn(&FormControl, EmuRect, f32) -> Div,
        /// The pixel size of a picture's data (`shell/shape_items.rs`: it reads the headers of the formats and the SVG's size).
        pub picture_size: fn(&[u8]) -> Option<(u32, u32)>,
        /// The images the borders of a document's pages made so far, for an export (`docx/art_border.rs`).
        pub extra_images: fn() -> Vec<Arc<Image>>,
        /// The shapes of the underline of a style under a run of text (size, x, width and baseline in points): (x, y, w, h) boxes and
        /// (x, y, x2, y2, w) strokes (`docx/flow_layout.rs`, `underline_items`), for `ime_text`.
        pub underline_shapes: fn(UnderlineStyle, f32, f32, f32, f32) -> (Vec<[f32; 4]>, Vec<[f32; 5]>),
    }

    static HOOKS: OnceLock<Hooks> = OnceLock::new();

    /// Hand over the formats' functions. The first call counts; a later one is ignored.
    pub fn register(hooks: Hooks) {
        let _ = HOOKS.set(hooks);
    }

    /// This crate's own tests have stand-ins; every other program has to register.
    #[cfg(test)]
    pub(crate) fn hooks() -> &'static Hooks {
        use gpui_kit::div;
        HOOKS.get_or_init(|| Hooks {
            sheet_element: |_, _, _, _| div(),
            page_element: |_, _, _, _, _| div(),
            slicer_element: |_, _, _| div(),
            timeline_element: |_, _, _| div(),
            control_element: |_, _, _| div(),
            picture_size: |_| None,
            extra_images: Vec::new,
            underline_shapes: |_, _, _, _, _| (Vec::new(), Vec::new()),
        })
    }
    #[cfg(not(test))]
    pub(crate) fn hooks() -> &'static Hooks {
        HOOKS.get().expect("ibis-office-render: the formats' drawing hooks are not registered (call ibis_office_app::register_hooks() first)")
    }

    pub fn sheet_element(sheet: &Arc<Sheet>, frame: EmuRect, scale: f32, res: &Resources) -> Div {
        crate::picture_cache::begin_frame_for_element();
        gpui_kit::ParentElement::child((hooks().sheet_element)(sheet, frame, scale, res), super::release_dropped_on_paint())
    }
    pub fn page_element(document: &Arc<FlowDocument>, index: usize, frame: EmuRect, scale: f32, res: &Resources) -> Div {
        crate::picture_cache::begin_frame_for_element();
        gpui_kit::ParentElement::child((hooks().page_element)(document, index, frame, scale, res), super::release_dropped_on_paint())
    }
    pub fn slicer_element(slicer: &Slicer, frame: EmuRect, scale: f32) -> Div {
        (hooks().slicer_element)(slicer, frame, scale)
    }
    pub fn timeline_element(timeline: &Timeline, frame: EmuRect, scale: f32) -> Div {
        (hooks().timeline_element)(timeline, frame, scale)
    }
    pub fn control_element(control: &FormControl, frame: EmuRect, scale: f32) -> Div {
        (hooks().control_element)(control, frame, scale)
    }
    pub fn picture_size(data: &[u8]) -> Option<(u32, u32)> {
        (hooks().picture_size)(data)
    }
    pub fn extra_images() -> Vec<Arc<Image>> {
        (hooks().extra_images)()
    }
}

/// What text wraps round on the slide being drawn (GitHub issue #132): the pictures' and videos' rectangles with how they wrap,
/// and the text boxes that ignore them.
#[derive(Default)]
pub(crate) struct SlideWrap {
    obstacles: Vec<(ibis_doc_model::ObjectWrapKind, EmuRect)>,
    ignore: std::collections::HashSet<ibis_doc_model::ShapeId>,
    /// The shapes of the slide: only their text wraps (another slide's shapes drawn meanwhile, in a morph, on the notes page or while
    /// cropping, keep to themselves).
    owners: std::collections::HashSet<ibis_doc_model::ShapeId>,
}

/// What a group's soft edge needs (`a:softEdge` of a group: its children are faded as one picture). A member's fill and line are layers of
/// polygons (`soft_edge::Layer`) laid out when the member is built; each registers a maker of them, which takes where the member is on the
/// window (exact, pixels) and the window's scale factor. The first member to be painted makes the layers of all (the others lie from it as
/// their frames do on the slide) and paints the one faded picture.
pub(crate) type LayerMaker = std::rc::Rc<dyn Fn(Point<Pixels>, f32) -> Vec<crate::soft_edge::Layer>>;

pub(crate) struct SoftGroup {
    /// The soft edge's radius, EMU.
    pub rad: i64,
    makers: std::cell::RefCell<Vec<(ibis_doc_model::ShapeId, (f32, f32), LayerMaker)>>,
}

#[derive(Default)]
pub(crate) struct SoftGroups {
    of: HashMap<ibis_doc_model::ShapeId, usize>,
    pub groups: Vec<SoftGroup>,
}

/// A paragraph whose bullet would start left of the text box (the margin plus the indent is negative) is shifted right as a whole: the bullet
/// starts at the box's edge and the text a hang (`-indent`) from it. PowerPoint's PDFs of bullets with the margin 22.25 pt and indent -27, -47.2 pt, and
/// margin 7.9 pt and indent -39.4 pt put the bullet at 0 and the text at 27.0, 47.3 and 39.4 pt; without a bullet the first line starts at 0 and
/// the margin stays (the same margins, the continuation lines at 22.2 and 7.8 pt).
fn bullet_hang_shifted(paragraph: &ibis_doc_model::text::Paragraph) -> std::borrow::Cow<'_, ibis_doc_model::text::Paragraph> {
    if paragraph.bullet.is_some() && paragraph.margin_left + paragraph.indent < 0 && paragraph.runs.iter().any(|r| !r.text.is_empty()) {
        let mut shifted = paragraph.clone();
        shifted.margin_left = -paragraph.indent;
        std::borrow::Cow::Owned(shifted)
    } else {
        std::borrow::Cow::Borrowed(paragraph)
    }
}

impl SoftGroup {
    fn register(&self, id: ibis_doc_model::ShapeId, frame: (f32, f32), maker: LayerMaker) {
        let mut makers = self.makers.borrow_mut();
        if !makers.iter().any(|(m, _, _)| *m == id) {
            makers.push((id, frame, maker));
        }
    }
}

impl SoftGroups {
    /// The groups of `slide` that have a soft edge, and the leaf shapes of each (the innermost group with a soft edge owns a shape).
    fn of_slide(slide: &Slide) -> Self {
        // limit-ok: groups nest as the reader allows: the XML of a part is read to at most ibis_ooxml::MAX_ELEMENT_NESTING (256) levels
        fn walk(group: &ibis_doc_model::ShapeGroup, out: &mut SoftGroups) {
            let mut index = None;
            if let Some(rad) = group.soft_edge.filter(|r| *r > 0) {
                out.groups.push(SoftGroup { rad, makers: Default::default() });
                index = Some(out.groups.len() - 1);
            }
            for member in &group.children {
                match member {
                    ibis_doc_model::GroupMember::Shape(id) => {
                        if let Some(i) = index {
                            out.of.insert(*id, i);
                        }
                    }
                    ibis_doc_model::GroupMember::Group(inner) => walk(inner, out),
                }
            }
        }
        let mut out = SoftGroups::default();
        for group in &slide.groups {
            walk(group, &mut out);
        }
        out
    }
}

/// The Word whose results the layout follows where the two differ (a Hangul syllable of a typeface that has none is drawn with Batang by Word 365 for Windows for some typefaces and
/// Malgun Gothic for the others, with Malgun Gothic always by Word 365 for Mac: `tasks/doc/requests/2026-12-05-297-windows-hangul-probes.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WordSystem {
    Windows,
    Mac,
}

impl Default for WordSystem {
    /// The system of the person's Word: a Mac's own is Word for Mac; every other system (Windows, Linux, the browser, a phone) follows Word for Windows, which most files come from.
    fn default() -> Self {
        if cfg!(any(target_os = "macos", target_os = "ios")) { WordSystem::Mac } else { WordSystem::Windows } // touch-ok: which Word's rules, not whether there is a finger
    }
}

/// Pictures (raster media and SVG/EMF/processed rasters) allowed to draw during a K0217 / K0254 200 ms progressive slide step.
#[derive(Clone, Debug, Default)]
pub struct AllowedPictures {
    pub media: std::collections::HashSet<MediaId>,
    pub svgs: std::collections::HashSet<u64>,
}

impl AllowedPictures {
    pub fn len(&self) -> usize {
        self.media.len() + self.svgs.len()
    }
}

/// Collector filled while [`Resources::prepare_slide_pictures`] probes a slide's backdrop and shapes (K0254).
#[derive(Default)]
struct SlideProbe {
    ready_media: std::collections::HashSet<MediaId>,
    pending_media: std::collections::HashSet<MediaId>,
    ready_svgs: std::collections::HashSet<u64>,
    pending_svgs: std::collections::HashSet<u64>,
}

pub struct Resources {
    /// Color and contrast rendering mode (Color, Grayscale, HighContrast).
    pub color_mode: ColorMode,
    // image-cache-ok: the pictures of an Office document (pptx, docx, xlsx) kept in the document's own `Resources` for as long as the document is open, not the pages of a fixed layout file: to be folded into the shared cache (#323, a follow-up).
    images: HashMap<MediaId, Arc<Image>>,
    /// Encoded data of pictures that can be wrapped in SVG to rotate them.
    sources: std::cell::RefCell<HashMap<MediaId, (crate::picture_svg::Encoding, Arc<[u8]>)>>,
    /// Rotated pictures made so far, with their bounds relative to the frame.
    rotated: std::cell::RefCell<crate::picture_cache::PictureCache<RotatedKey, (Arc<Image>, EmuRect)>>,
    /// Pictures cut to the outlines of shapes they fill, by picture and a
    /// hash of the outline.
    clipped: std::cell::RefCell<crate::picture_cache::PictureCache<(MediaId, u64), Arc<Image>>>,
    /// Pictures recoloured as duotones, by picture and colours (and with a
    /// colour made clear, by picture and that colour twice).
    duotones: std::cell::RefCell<crate::picture_cache::PictureCache<(MediaId, ibis_doc_model::Rgb, ibis_doc_model::Rgb), Arc<Image>>>,
    /// Those SVG pictures (rotated, cut and recoloured) rasterized ahead,
    /// by the image's id: see `rasterize_svg_pictures`.
    rasters: std::cell::RefCell<crate::picture_cache::PictureCache<u64, Arc<RenderImage>>>,
    /// The key in `rasters` a vector picture (by its id) was last drawn with at a size shown.
    shown_rasters: std::cell::RefCell<std::collections::HashMap<u64, u64>>,
    /// The average colour of pictures, by picture (`mean_color`).
    mean_colors: std::cell::RefCell<HashMap<MediaId, ibis_doc_model::Rgb>>,
    /// The decoded pictures `picture` gave while `holding_pictures` runs (see there).
    held_pictures: std::cell::RefCell<Option<Vec<Arc<RenderImage>>>>,
    /// While a slow slide is shown in 200 ms steps (K0217 / K0254), only pictures in this set are drawn so unrelated redraws do not reveal newly decoded/rasterized pictures between steps.
    allowed_pictures: std::cell::RefCell<Option<AllowedPictures>>,
    /// Active probe collector during [`Resources::prepare_slide_pictures`] (K0254).
    slide_probe: std::cell::RefCell<Option<SlideProbe>>,
    /// The pictures (by the id of their bytes) that could not be decoded, so that they are not tried again at each frame (`svg_picture`).
    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    broken_pictures: std::cell::RefCell<std::collections::HashSet<u64>>,
    /// Decoding the pictures and fonts, on other threads.
    pub preload: crate::preload::Preload,
    /// Formats of all media, for labelling pictures that cannot be drawn.
    formats: HashMap<MediaId, MediaFormat>,
    sizes: HashMap<MediaId, (u32, u32)>,
    fonts: Fonts,
    /// What `fonts` answered, by the typeface's name.
    typefaces: crate::typeface_memo::TypefaceMemo,
    /// The widest label of the charts' axes.
    pub(crate) widest_labels: crate::chart_view::WidestLabels,
    text_system: Arc<TextSystem>,
    /// Invalidates worksheet layouts when document fonts/resources change.
    pub layout_generation: usize,
    /// Ascent, descent and line gap of fonts, in ems.
    metrics: std::cell::RefCell<HashMap<Font, (f32, f32, f32)>>,
    row_metrics: std::cell::RefCell<HashMap<(String, bool, bool), Option<std::rc::Rc<crate::font_metrics::WinRowMetrics>>>>,
    /// Whether the installed font of a family supports the Japanese code page (`font_metrics::font_file_has_japanese`).
    japanese: std::cell::RefCell<HashMap<String, Option<bool>>>,
    /// `has_bitmaps_at`'s strikes, by typeface.
    bitmaps: std::cell::RefCell<HashMap<String, Vec<u8>>>,
    /// What Word draws an underline and a strike from, in the installed font of a typeface (and of its bold) (`font_metrics::DecorationMetrics`).
    decoration: std::cell::RefCell<HashMap<(String, bool), Option<crate::font_metrics::DecorationMetrics>>>,
    /// Shaped widths of single characters (`text_width`), by font id, explicit fallbacks, size and character: the web build's, and those of a character
    /// the font lacks. `Some(w)` means a glyph was found (including zero-width combining marks, `Some(0.0)`); `None` means no glyph was found (falls back to half an em).
    char_widths: std::cell::RefCell<HashMap<(FontId, Option<gpui_kit::FontFallbacks>, u32, char), Option<f32>>>,
    /// Box drawing and block element (`U+2500..=U+259F`) glyph coverage per resolved font family name
    /// (independent of weight, slant, and size; K0279 U11).
    box_drawing_coverage: std::cell::RefCell<HashMap<String, Arc<[bool; Self::BOX_DRAWING_COUNT]>>>,
    /// Draw as printed: sheets without their grid lines.
    pub print: bool,
    /// The slide show is drawn: an animated GIF plays (elsewhere it shows its first frame).
    pub animate_pictures: std::cell::Cell<bool>,
    /// The GIFs put in after the file was opened (not decoded ahead), decoded with all their frames when the slide
    /// show first draws them.
    live_gifs: std::cell::RefCell<crate::picture_cache::PictureCache<MediaId, Arc<RenderImage>>>,
    /// What the text of the slide being drawn wraps round (`Resources::set_wrap`).
    slide_wrap: std::cell::RefCell<std::rc::Rc<SlideWrap>>,
    /// The soft-edged groups of the slide being drawn (`Resources::set_wrap`).
    soft_groups: std::cell::RefCell<std::rc::Rc<SoftGroups>>,
    /// 印刷オプション: 背景の色とイメージを印刷する (DOCX-OPTIONS-010).
    pub print_backgrounds: bool,
    /// 印刷オプション: 隠し文字を印刷する (DOCX-OPTIONS-010).
    pub print_hidden_text: bool,
    /// 印刷オプション: 変更履歴とコメントを印刷する (DOCX-SEC-014).
    pub print_markup: bool,
    /// Word documents: hide document body text during header/footer editing (Word Header & Footer Tools > オプション > 文書内のテキストを表示).
    pub hide_document_text: bool,
    /// Word documents: the body is drawn faint while the header or footer is edited (the text is shown: `hide_document_text` off).
    pub dim_document_text: bool,
    /// Word documents: hide header and footer items on screen while Print Layout white space is collapsed (#468; ignored when `print == true`).
    pub hide_white_space: bool,
    /// A table's cells with no border drawn with a dashed grid line on the screen (Word's View Gridlines; never in print, PDF or an image; #355 R13).
    pub table_gridlines: bool,
    /// Word documents: the page is shown dark (表示 > ダークモード: a dark paper, the black of text and lines light), on the screen only.
    pub dark_page: bool,
    /// Word documents in Web Layout (K0261): effective body width in points computed from viewport width, zoom, and the
    /// global `docx.web-layout.page-width` preference (`None` falls back to the A4-equivalent standard width).
    /// Ignored when `print == true` so printing and PDF export always use the document's `w:sectPr` page setup.
    pub web_layout_width_pt: Option<f32>,
    /// Word documents: the headings (paragraph ids) shown collapsed; what is under them is
    /// not laid out (the navigation pane's 折りたたみ).
    pub collapsed_headings: Arc<std::collections::BTreeSet<u32>>,
    /// Word documents: the values the merge fields show (差し込み印刷's 結果のプレビュー); `None`: the field codes' own text.
    pub merge_values: Option<Arc<std::collections::HashMap<String, String>>>,
    /// Word documents: this window's tracked-change display, hidden-text display and reviewer filter (the window's own, not the
    /// process's: see `MarkupView`).
    pub markup_view: crate::markup_view::MarkupView,
    /// Word documents: the text being composed by the input method, as (the paragraph, the offset it starts at, the text, how each
    /// clause is underlined). It is not in the document, but the pages are laid out and drawn as if it were typed there, underlined
    /// as the input method says: the text after it is pushed on as in Word, and the page draws it, once, where it will be (GitHub #383).
    pub ime_marked: Option<(u32, usize, Arc<str>, Arc<[crate::ime_text::ImeSpan]>)>,
    /// The scale a printed sheet is drawn at on its paper (for where Excel
    /// starts its dashed borders), set by the export before each sheet.
    pub print_scale: std::cell::Cell<f64>,
    /// Worksheets: the columns and rows of the limited grid this window shows (限られたグリッド表示, #273), set when the workspace is laid out; `None`: the whole grid.
    pub grid_limit: std::cell::Cell<Option<(u32, u32)>>,
    /// Worksheets that run right to left: the width of the page the workspace scrolls (EMU), the width the columns are turned over in (`sheet_view::canvas_size`); set when the workspace is laid out (0: not known).
    pub sheet_page_width: std::cell::Cell<i64>,
    /// The zoom (pixels per EMU) and the distance of the window from the right end (column A) in EMU of a sheet that runs right to left, as of the last frame: a zoom keeps the distance, not the pixels.
    pub sheet_from_right: std::cell::Cell<(f32, f32)>,
    /// The width the row headers (at the right of a sheet that runs right to left) took in pixels when the page was last worked out: a change of it (the outline's strip comes or goes) moves the cells, not the distance of the window from the right end.
    pub sheet_margin: std::cell::Cell<f32>,
    /// The width (px) of the first pane's columns of a split sheet that runs right to left, as room at the page's right end: the pane at the left can be scrolled back to them (K0129 T58).
    pub sheet_split_room: std::cell::Cell<f32>,
    /// Where each printed page of the sheet starts (row tops and column lefts in EMU of the sheet),
    /// set by the export with the scale: a fill does not reach back over the page's edge.
    pub print_breaks: std::cell::RefCell<Arc<(Vec<i64>, Vec<i64>)>>,
    /// How far (pixels of the window) a printed page's clip reaches past the page's cells on every side, for the half of a line drawn on the page's edge (GitHub
    /// issue #189): the sheet keeps the rest of what it draws to the page.
    pub print_line_room: std::cell::Cell<f32>,
    /// Draw shapes where they are meant to be, as a PDF rasterizer draws
    /// them (the export's pictures, which the coverage tests compare with
    /// PowerPoint's PDF rasterized): level and upright edges are not moved
    /// onto whole pixels as the screen has them (crisp, as PowerPoint draws
    /// its window), and rectangles are drawn as paths (GPUI puts the
    /// quads it paints on whole pixels).
    pub exact: bool,
    /// Whose Word the layout follows where Word for Windows and Word for Mac differ: the typeface that draws a Hangul syllable of a typeface with none (#297). By the system the
    /// program runs on; the tests set it to check both.
    pub word_system: WordSystem,
    /// The document's body font set, for text with no typeface of its own.
    theme_fonts: Option<ibis_doc_model::FontSet>,
    /// The frame of each video playing now, drawn in place of its poster.
    live: std::cell::RefCell<HashMap<MediaId, LiveFrame>>,
    /// Counts the changes of `live`: a view that keeps what it drew (the edited slide's cached body) draws again when it moves (`live_generation`).
    live_changes: std::cell::Cell<u64>,
    /// K0119 M6 (a test's reference): every picture is drawn by the way before the GPU took it (an SVG of the picture turned, cut and recoloured), not from its own texture on the
    /// GPU, so a test draws the same picture both ways and compares the pixels. Off but in the tests (`force_derived`).
    forced_derived: std::cell::Cell<bool>,
    /// Worksheets in the workbook by sheet name (original and lower-case).
    pub sheets: HashMap<String, Arc<ibis_doc_model::Sheet>>,
    /// Word documents: the text box currently being edited, its recorded `TextPositions`,
    /// and, when IME marked text is active, the paragraph it is in and its composing `TextBody`.
    pub edited_box: Option<(
        ibis_doc_model::ShapeId,
        crate::rich_text::TextPositions,
        Option<(u32, ibis_doc_model::TextBody)>,
    )>,
    /// Where each shape's text was last painted on the screen (GitHub issue #366: whether a click is on its letters). The screens' views
    /// paint into its slots; the editor reads them (`shell::shape_click`). Not for the pictures of a PDF, a print or a thumbnail.
    pub drawn_texts: crate::rich_text::DrawnTexts,
}

/// Measured text-fit result for a shape on a slide, computed by [`Resources::measure_slide_text_fit`] (#390).
#[derive(Clone, Debug, PartialEq)]
pub enum RenderedTextFit {
    Checked {
        available_width: f64,
        available_height: f64,
        measured_width: f64,
        measured_height: f64,
        overflow_x: f64,
        overflow_y: f64,
        overflows: bool,
    },
    Unsupported(&'static str),
    NoText,
}

impl Resources {
    /// The slide whose shapes are drawn next: its text wraps round its pictures and videos that say so. Call it before
    /// drawing a slide's shapes (a slide with no wrap clears the last one's).
    pub fn set_wrap(&self, slide: &Slide) {
        let wrap = SlideWrap { obstacles: slide.wrap_obstacles(), ignore: slide.ibis_wrap_ignore.clone(), owners: slide.shapes.iter().map(|s| s.id).collect() };
        *self.slide_wrap.borrow_mut() = std::rc::Rc::new(wrap);
        *self.soft_groups.borrow_mut() = std::rc::Rc::new(SoftGroups::of_slide(slide));
    }

    /// The soft-edged group `id` is in (all the groups of the slide, and its index among them).
    pub(crate) fn soft_group_of(&self, id: ibis_doc_model::ShapeId) -> Option<(std::rc::Rc<SoftGroups>, usize)> {
        let groups = self.soft_groups.borrow().clone();
        let index = *groups.of.get(&id)?;
        Some((groups, index))
    }

    /// A text system to measure text with where no window is at hand.
    pub fn window_text_system(&self) -> gpui_kit::WindowTextSystem {
        gpui_kit::WindowTextSystem::new(self.text_system.clone())
    }

    /// The lines of `paragraph` set in a text box with `body`'s format (insets, font scale, direction) whose text is `width` EMU
    /// wide, at one pixel to a point, without painting anything: for the flow of linked text boxes (`flow_text`). `first` and
    /// `last` say where the paragraph is in its text (no space above the first, none below the last).
    pub fn measure_paragraph(&self, body: &TextBody, paragraph: &ibis_doc_model::text::Paragraph, width: f64, first: bool, last: bool, px_per_point: f32, among: Option<(&std::rc::Rc<crate::rich_text::LineObstacles>, f32)>, text: &gpui_kit::WindowTextSystem) -> ibis_doc_model::ibis_text::ParagraphMeasure {
        self.measure_paragraph_widest(body, paragraph, width, first, last, px_per_point, among, text).0
    }

    /// (A box that fits its text is measured by Excel on the screen: an East Asian typeface's line is 1.3 of its Windows ascent plus descent, not cut to whole pixels of the printer as the lines it prints are.)
    /// How big `body`'s text is as it is drawn, at one pixel to a point and not wrapped further than `width` EMU (a body with `wrap` off: not wrapped): the widest line and the height of all the lines with the
    /// space above and below the paragraphs, in pixels, without painting. What a text box that fits itself to its text (`a:spAutoFit`) is made of, with its insets (K0142). An empty body is one empty line high.
    pub fn body_extent(&self, body: &TextBody, width: f64, px_per_point: f32, text: &gpui_kit::WindowTextSystem) -> (f32, f32) {
        let _fit = FitLines::on();
        self.painted_body_extent(body, width, px_per_point, text)
    }

    /// `body_extent` with the lines as high as they are painted: what a document's text box is as large as while its own text is drawn in it (a box just made, edited or composed in).
    pub fn painted_body_extent(&self, body: &TextBody, width: f64, px_per_point: f32, text: &gpui_kit::WindowTextSystem) -> (f32, f32) {
        let (mut widest, mut height) = (0.0f32, 0.0f32);
        let count = body.paragraphs.len();
        for (n, paragraph) in body.paragraphs.iter().enumerate() {
            let (measure, wide) = self.measure_paragraph_widest(body, paragraph, width, n == 0, n + 1 == count, px_per_point, None, text);
            widest = widest.max(wide);
            height += measure.before + measure.lines.iter().map(|l| l.2).sum::<f32>() + measure.after;
        }
        (widest, height)
    }

    /// Measure rendered text fit for every visible shape on `slide_index` using the same real text
    /// layout engine as [`Resources::body_extent`] (`marp_fit` and slide rendering, #390).
    /// Unsupported layouts (vertical text, multi-column, text warp, table cells) are reported honestly
    /// instead of returning a false fit.
    // limit-ok: sized by the live slide's shapes already held in memory
    pub fn measure_slide_text_fit(
        &self,
        presentation: &ibis_doc_model::Presentation,
        slide_index: usize,
    ) -> Vec<(u64, RenderedTextFit)> {
        let Some(slide) = presentation.slides.get(slide_index) else {
            return Vec::new();
        };
        let text = self.window_text_system();
        let mut out = Vec::with_capacity(slide.shapes.len());
        for shape in &slide.shapes {
            if slide.hidden_shapes.contains(&shape.id) {
                continue;
            }
            let status = if matches!(shape.kind, ShapeKind::Table(_)) {
                RenderedTextFit::Unsupported("table_cells")
            } else if let Some(body) = shape.text_body() {
                self.measure_body_fit(body, shape.frame.width, shape.frame.height, &text)
            } else {
                RenderedTextFit::NoText
            };
            out.push((shape.id.0, status));
        }
        out
    }

    fn measure_body_fit(
        &self,
        body: &TextBody,
        width_emu: i64,
        height_emu: i64,
        text: &gpui_kit::WindowTextSystem,
    ) -> RenderedTextFit {
        if body.vertical {
            return RenderedTextFit::Unsupported("vertical_text");
        }
        if body.columns > 1 {
            return RenderedTextFit::Unsupported("multi_column");
        }
        if body.warp.is_some() {
            return RenderedTextFit::Unsupported("text_warp");
        }
        let inner_w_emu = (width_emu - body.insets.left - body.insets.right).max(0);
        let inner_h_emu = (height_emu - body.insets.top - body.insets.bottom).max(0);
        let avail_w = inner_w_emu as f64 / EMU_PER_POINT as f64;
        let avail_h = inner_h_emu as f64 / EMU_PER_POINT as f64;
        let has_chars = body.paragraphs.iter().any(|p| p.runs.iter().any(|r| !r.text.is_empty()));
        if !has_chars {
            return RenderedTextFit::Checked {
                available_width: avail_w,
                available_height: avail_h,
                measured_width: 0.0,
                measured_height: 0.0,
                overflow_x: 0.0,
                overflow_y: 0.0,
                overflows: false,
            };
        }
        let (widest_pt, height_pt) = self.body_extent(body, (inner_w_emu as f64).max(1.0), 1.0, text);
        let measured_w = f64::from(widest_pt);
        let measured_h = f64::from(height_pt);
        let overflow_x = (measured_w - avail_w).max(0.0);
        let overflow_y = (measured_h - avail_h).max(0.0);
        // Sub-pixel / font-metric rounding tolerance (0.5 pt).
        let overflows = overflow_x > 0.5 || overflow_y > 0.5;
        RenderedTextFit::Checked {
            available_width: avail_w,
            available_height: avail_h,
            measured_width: measured_w,
            measured_height: measured_h,
            overflow_x,
            overflow_y,
            overflows,
        }
    }

    /// `measure_paragraph`, and the width of the widest of its lines too (pixels, from the paragraph's margin: its left margin and,
    /// for the first line, its indent included).
    pub(crate) fn measure_paragraph_widest(&self, body: &TextBody, paragraph: &ibis_doc_model::text::Paragraph, width: f64, first: bool, last: bool, px_per_point: f32, among: Option<(&std::rc::Rc<crate::rich_text::LineObstacles>, f32)>, text: &gpui_kit::WindowTextSystem) -> (ibis_doc_model::ibis_text::ParagraphMeasure, f32) {
        self.measure_paragraph_in(body, paragraph, width, first, last, px_per_point, among, None, text)
    }

    /// `measure_paragraph` for a text in columns (`columns`: the height of a column, the distance from one column's left edge to the
    /// next's and their number, pixels): each line's height has the space left in the column above it added when the line starts
    /// the next one, so that the heights add up to the place in the columns laid one below the other (the flow of linked text boxes
    /// then holds a box of columns by the room of all of them). `width` is a column's.
    pub fn measure_paragraph_columns(&self, body: &TextBody, paragraph: &ibis_doc_model::text::Paragraph, width: f64, first: bool, last: bool, px_per_point: f32, among: Option<(&std::rc::Rc<crate::rich_text::LineObstacles>, f32)>, columns: (f32, f32, usize), text: &gpui_kit::WindowTextSystem) -> ibis_doc_model::ibis_text::ParagraphMeasure {
        self.measure_paragraph_in(body, paragraph, width, first, last, px_per_point, among, Some(columns), text).0
    }

    fn measure_paragraph_in(&self, body: &TextBody, paragraph: &ibis_doc_model::text::Paragraph, width: f64, first: bool, last: bool, px_per_point: f32, among: Option<(&std::rc::Rc<crate::rich_text::LineObstacles>, f32)>, columns: Option<(f32, f32, usize)>, text: &gpui_kit::WindowTextSystem) -> (ibis_doc_model::ibis_text::ParagraphMeasure, f32) {
        let (mut rich, before, after, room) = self.rich_paragraph_for(body, paragraph, width, first, last, px_per_point, among);
        rich.measure_flow = columns;
        let lines = crate::rich_text::measure_lines(&rich, body.wrap.then_some(room), among.map_or(0.0, |(_, top)| top + before as f32 / 100.0 * px_per_point), text);
        let widest = lines.iter().enumerate().map(|(i, l)| l.width + rich.margin_left + if i == 0 { rich.first_line } else { 0.0 }).fold(0.0f32, f32::max);
        let measure = ibis_doc_model::ibis_text::ParagraphMeasure {
            before: before as f32 / 100.0 * px_per_point,
            after: after as f32 / 100.0 * px_per_point,
            lines: lines.into_iter().map(|l| (l.start, l.end, l.height)).collect(),
        };
        (measure, widest)
    }

    /// Where each character of `body`'s text is, without painting it: the box (left, top, width, height) of every character of
    /// every paragraph, in pixels from the top left of the text area, `width` EMU wide, at `px_per_point` pixels to a point. Left,
    /// centre and right alignment are applied; a justified line is set as left (what the morph transition needs: where a word
    /// starts and ends, not the spread of spaces). The text is anchored at the top.
    pub fn char_boxes(&self, body: &TextBody, width: f64, px_per_point: f32, text: &gpui_kit::WindowTextSystem) -> Vec<crate::rich_text::CharBox> {
        let mut out = Vec::new();
        let mut top = 0.0f32;
        let count = body.paragraphs.len();
        for (n, paragraph) in body.paragraphs.iter().enumerate() {
            let (rich, before, after, room) = self.rich_paragraph_for(body, paragraph, width, n == 0, n + 1 == count, px_per_point, None);
            let before = before as f32 / 100.0 * px_per_point;
            let after = after as f32 / 100.0 * px_per_point;
            let boxes = crate::rich_text::paragraph_char_boxes(&rich, body.wrap.then_some(room), top + before, text);
            top += before + boxes.height + after;
            out.extend(boxes.chars.into_iter().map(|mut c| {
                c.paragraph = n;
                c
            }));
        }
        out
    }

    fn rich_paragraph_for(&self, body: &TextBody, paragraph: &ibis_doc_model::text::Paragraph, width: f64, first: bool, last: bool, px_per_point: f32, among: Option<(&std::rc::Rc<crate::rich_text::LineObstacles>, f32)>) -> (crate::rich_text::RichParagraph, u32, u32, f32) {
        let shifted = bullet_hang_shifted(paragraph);
        let paragraph = &*shifted;
        let scale = px_per_point / EMU_PER_POINT as f32;
        let mark = [ibis_doc_model::Run { text: String::new(), style: paragraph.end_style.clone() }];
        let runs = if paragraph.runs.is_empty() { &mark[..] } else { &paragraph.runs[..] };
        let pieces: Vec<crate::rich_text::Piece> = runs
            .iter()
            .map(|r| {
                let style = self.run_text_style(body, &r.style, &r.text);
                let size = ibis_doc_model::autofit_font_size_pt(style.font_size_pt(), body.font_scale) * px_per_point * if r.style.baseline != 0 { 2.0 / 3.0 } else { 1.0 };
                let font = self.font(&style);
                let (a, d) = self.metrics(&font);
                // The advances of a typeface the PC lacks, as the text is drawn with (the caret and the boxes of its characters are where the drawing puts them).
                let advance_table = style.font.as_deref().filter(|n| self.measured(n).is_none()).and_then(|n| self.fallback_advance_table(n, style.bold, style.italic));
                let sheet_line_em = if body.sheet_lines { self.sheet_line_em(&self.line_typeface(style.font.as_deref(), &font.family)).map(|(em, whole)| if whole && FIT_LINES.with(std::cell::Cell::get) { (self.sheet_fit_line_em(&self.line_typeface(style.font.as_deref(), &font.family)).unwrap_or(em), false) } else { (em, whole) }).map(|(em, whole)| crate::rich_text::SheetLine { em, whole, ascent: a * size, descent: d * size }) } else { None };
                let word_line = if body.word_lines && !body.sheet_lines { self.sheet_line_em(&self.line_typeface(style.font.as_deref(), &font.family)).map(|(em, whole)| crate::rich_text::SheetLine { em, whole, ascent: a * size, descent: d * size }) } else { None };
                crate::rich_text::Piece {
                    tate: r.style.tate_chu_yoko,
                    tate_scale: r.style.char_scale.map_or(1.0, |s| s as f32 / 100.0),
                    text: r.text.clone(),
                    font,
                    size,
                    inherits_size: false,
                    color: Hsla::default(),
                    underline: false,
                    underline_kind: r.style.underline_kind,
                    raise: 0.0,
                    spacing: r.style.spacing as f32 / 100.0 * px_per_point,
                    synthetic_bold: Default::default(),
                    highlight: None,
                    outline: None,
                    shadow: None,
                    inner_shadow: None,
                    glow: None,
                    reflection: None,
                    fill: None,
                    ascent: a * size,
                    descent: d * size,
                    strike: ibis_doc_model::Strike::None,
                    strike_size: size,
                    math: None,
                    border: None,
                    kana_widths: None,
                    advance_table,
                    proportional_alnum: false,
                    east_asian_lang: ibis_doc_model::east_asian_language(r.style.lang.as_deref(), r.style.alt_lang.as_deref()),
                    // (The size of a box that fits its text is measured with the lines it is drawn with: a worksheet shape's are the typeface's.)
                    sheet_line_em,
                    word_line,
                }
            })
            .collect();
        let first_size = pieces.first().map_or(0.0, |p| p.size);
        let line = match paragraph.line_spacing {
            Some(LineSpacing::Percent(p)) => crate::rich_text::LineRule::Multiple(LINE_HEIGHT * p as f32 / 100_000.0),
            Some(LineSpacing::Points(p)) => crate::rich_text::LineRule::Fixed(p as f32 / 100.0 * px_per_point),
            None => crate::rich_text::LineRule::Multiple(LINE_HEIGHT),
        };
        let has_text = paragraph.runs.iter().any(|r| !r.text.is_empty());
        let first_line = if let Some(b) = paragraph.bullet.as_ref().filter(|_| has_text) {
            let base = self.run_text_style(body, &runs[0].style, &runs[0].text);
            (paragraph.indent + self.bullet_advance_emu(b, &base, first_size / px_per_point * (b.size as f32 / 100_000.0))).max(0)
        } else if paragraph.bullet.is_some() {
            0
        } else {
            (paragraph.margin_left + paragraph.indent).max(0) - paragraph.margin_left
        };
        let before = if first && !body.space_first_last {
            0
        } else if paragraph.space_before_exact {
            paragraph.space_before
        } else {
            (paragraph.space_before + 50) / 100 * 100
        };
        let after = if last && !body.space_first_last { 0 } else { paragraph.space_after };
        let (margin_left, margin_right) = paragraph.page_margins();
        let room = (width as f32 - (margin_left + margin_right) as f32).max(0.0) * scale;
        let rich = crate::rich_text::RichParagraph {
            obstacles: among.map(|(o, _)| o.clone()),
            measure_flow: None,
            pieces,
            align: paragraph.align.unwrap_or(body.style.align),
            font_align: paragraph.font_align,
            line,
            grid_pitch: paragraph.grid_pitch.map(|p| p as f32 / 100.0 * px_per_point),
            wrap: body.wrap,
            count_end_spaces: !body.wrap && self.fonts.kind() == DocKind::Presentation,
            first_line: first_line as f32 * scale,
            margin_left: margin_left as f32 * scale,
            tabs: paragraph.tabs.iter().map(|t| t.position as f32 * scale).collect(),
            default_tab: paragraph.default_tab.unwrap_or(914_400).max(1) as f32 * scale,
            hanging_punct: !paragraph.no_hanging_punct,
            latin_line_break: paragraph.latin_line_break,
            keep_hangul_words: paragraph.word_wrap == Some(true),
            room: Some(room),
            px_per_point,
            text_top: None,
            bullet: None,
            positions: None,
            last,
            word_lines: body.word_lines,
            font_lines: body.font_lines,
            upright: body.vertical,
            stand_ccw: body.stand_ccw,
            mirror: false,
            rtl: paragraph.right_to_left,
            at_x: None,
            mark: None,
        };
        (rich, before, after, room)
    }

    /// The height of the text of `body` (`width` EMU wide) laid out among `obstacles` (pixels, at `scale` pixels to an EMU).
    fn wrapped_text_height(&self, body: &TextBody, width: f64, scale: f32, obstacles: &std::rc::Rc<crate::rich_text::LineObstacles>) -> f32 {
        let text = self.window_text_system();
        let px_per_point = scale * EMU_PER_POINT as f32;
        let mut y = 0.0f32;
        for (i, p) in body.paragraphs.iter().enumerate() {
            let m = self.measure_paragraph(body, p, width, i == 0, false, px_per_point, Some((obstacles, y)), &text);
            y += m.before + m.lines.iter().map(|l| l.2).sum::<f32>() + m.after;
        }
        y
    }

    /// What the text of `shape` wraps round, for the flow of linked text boxes (`measure_paragraph`'s `among`): pixels at one pixel to a
    /// point, in the text's layout frame (`LineObstacles`). `None`: nothing (no wrap on the slide, the shape ignores it, or its text is
    /// not set in a quarter turn).
    pub fn chain_obstacles(&self, shape: &Shape) -> Option<std::rc::Rc<crate::rich_text::LineObstacles>> {
        let body = shape.text_body()?;
        let (fw, fh) = (shape.frame.width as f64, shape.frame.height as f64);
        let rect = match &shape.kind {
            ShapeKind::Auto(auto) => auto.geometry.text_rect(fw, fh),
            _ => (0.0, 0.0, fw, fh),
        };
        let quarter = quarter_turn(body).rem_euclid(21_600_000);
        if !matches!(quarter, 0 | 5_400_000 | 16_200_000) {
            return None;
        }
        let i = body.insets;
        let insets = match quarter {
            5_400_000 => ibis_doc_model::Insets { left: i.top, top: i.right, right: i.bottom, bottom: i.left },
            16_200_000 => ibis_doc_model::Insets { left: i.bottom, top: i.left, right: i.top, bottom: i.right },
            _ => i,
        };
        // (A text in columns is put in them by the same lanes, with no obstacles if there are none.)
        self.wrap_rects(shape, rect, quarter, insets, 1.0 / EMU_PER_POINT as f32).or_else(|| (body.columns > 1).then(std::rc::Rc::default))
    }

    /// The rectangles the text of `shape` (its text rectangle `text_rect` = (l, t, r, b) in its frame, EMU) wraps
    /// round, in the text's layout frame (see `LineObstacles`), pixels from the text area (inside `insets`, which are those of the
    /// layout frame). `quarter` is the turn the text is laid out in (vertical writing).
    fn wrap_rects(&self, shape: &Shape, text_rect: (f64, f64, f64, f64), quarter: i32, insets: ibis_doc_model::Insets, scale: f32) -> Option<std::rc::Rc<crate::rich_text::LineObstacles>> {
        let wrap = self.slide_wrap.borrow().clone();
        if wrap.obstacles.is_empty() || wrap.ignore.contains(&shape.id) || !wrap.owners.contains(&shape.id) {
            return None;
        }
        // Text kept upright while its shape turns is laid out in the window's frame, not the shape's: not wrapped.
        if shape.text_body().is_some_and(|b| b.upright) && shape.rotation != 0 {
            return None;
        }
        let (l, t, r, b) = text_rect;
        let (tw, th) = (r - l, b - t);
        let (fx, fy) = (shape.frame.x as f64, shape.frame.y as f64);
        let (ccx, ccy) = (fx + shape.frame.width as f64 / 2.0, fy + shape.frame.height as f64 / 2.0);
        let (tcx, tcy) = (fx + (l + r) / 2.0, fy + (t + b) / 2.0);
        // A point of the slide in the shape's own (unturned) frame, in which its text is laid out: turned back about the frame's
        // middle (the text rectangle is already flipped with the shape), and the text of a shape flipped upside down is turned half a
        // turn about its area.
        let turn = (shape.rotation as f64 / 60_000.0).to_radians();
        let (sin, cos) = (-turn).sin_cos();
        let local = |x: f64, y: f64| -> (f64, f64) {
            let (dx, dy) = (x - ccx, y - ccy);
            let (mut x, mut y) = (ccx + dx * cos - dy * sin, ccy + dx * sin + dy * cos);
            if shape.flip_v {
                x = 2.0 * tcx - x;
                y = 2.0 * tcy - y;
            }
            (x, y)
        };
        let (ox, oy) = (fx + l, fy + t);
        let rects: Vec<_> = wrap
            .obstacles
            .iter()
            .filter_map(|(kind, o)| {
                let corners = [(o.x, o.y), (o.x + o.width, o.y), (o.x + o.width, o.y + o.height), (o.x, o.y + o.height)].map(|(x, y)| local(x as f64, y as f64));
                let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
                for (x, y) in corners {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                }
                let (x0, y0, x1, y1) = (x0 - ox, y0 - oy, x1 - ox, y1 - oy);
                if x1 <= 0.0 || y1 <= 0.0 || x0 >= tw || y0 >= th {
                    return None;
                }
                let (a, b, c, d) = match quarter {
                    5_400_000 => (y0, tw - x1, y1, tw - x0),
                    16_200_000 => (th - y1, x0, th - y0, x1),
                    _ => (x0, y0, x1, y1),
                };
                let (ix, iy) = (insets.left as f64, insets.top as f64);
                Some((*kind, [((a - ix) as f32) * scale, ((b - iy) as f32) * scale, ((c - ix) as f32) * scale, ((d - iy) as f32) * scale]))
            })
            .collect();
        (!rects.is_empty()).then(|| std::rc::Rc::new(crate::rich_text::LineObstacles { rects }))
    }

    pub fn new(presentation: &Presentation, cx: &App) -> Self {
        let layout_generation = next_layout_generation();
        // (The text of metafile pictures is put by the metrics of the fonts: before the pictures are made.)
        crate::metafile_fonts::install(cx);
        crate::font_metrics::install_missing_face_metrics();
        let t = ibis_office_base::clock::debug_timing::start();
        let preload = crate::preload::Preload::for_presentation(presentation);
        ibis_office_base::clock::debug_timing::report("resources: preload", t);
        let t = ibis_office_base::clock::debug_timing::start();
        let mut images = HashMap::new();
        let mut sources = HashMap::new();
        for (id, (image, source)) in preload.prepared_now() {
            // K0298: the one gate; the source of a picture over the limit is made (shrunk) when it is asked for (`source`).
            if !ibis_formats::image_limit::bytes_readable(&image.bytes) {
                continue;
            }
            images.insert(id, image);
            if let Some(source) = source
                && ibis_formats::image_limit::bytes_within(&source.1)
            {
                sources.insert(id, crate::preload::ensure_svg_compatible_source(source));
            }
        }
        ibis_office_base::clock::debug_timing::report("resources: prepared", t);
        let t = ibis_office_base::clock::debug_timing::start();
        let formats = presentation.media.iter().map(|m| (m.id, m.format)).collect();
        let sizes = presentation
            .media
            .iter()
            .filter_map(|m| format_hooks::picture_size(&m.data).map(|s| (m.id, s)))
            .collect();
        ibis_office_base::clock::debug_timing::report("resources: sizes", t);
        let t = ibis_office_base::clock::debug_timing::start();
        let mut fonts = Fonts::new(cx);
        fonts.substitutions = substitutions_of(presentation);
        // A presentation's text; Word's and Excel's draw such a typeface otherwise (`Fonts::family`).
        fonts.calibri_for_missing = presentation.flow.is_none() && presentation.workbook.is_none();
        fonts.docx_font_table = presentation.flow.as_ref().map(|f| f.font_table.clone());
        fonts.traits = presentation.typeface_traits.clone();
        ibis_office_base::clock::debug_timing::report("resources: Fonts::new", t);
        let t = ibis_office_base::clock::debug_timing::start();
        fonts.add_embedded(&presentation.fonts, &preload, cx);
        ibis_office_base::clock::debug_timing::report("resources: add_embedded", t);
        let text_system = cx.text_system().clone();
        let mut sheets = HashMap::new();
        if let Some(ref wb) = presentation.workbook {
            for ws in &wb.sheets {
                let sheet_arc = if let Some(slide_id) = ws.slide {
                    presentation.slide(slide_id).and_then(|slide| {
                        slide.shapes.iter().find_map(|sh| {
                            if let ibis_doc_model::ShapeKind::Sheet(s) = &sh.kind {
                                Some(s.clone())
                            } else {
                                None
                            }
                        })
                    })
                } else {
                    ws.hidden.clone()
                };
                if let Some(s) = sheet_arc {
                    sheets.insert(ws.name.clone(), s.clone());
                    sheets.insert(ws.name.to_lowercase(), s);
                }
            }
        }
        Self {
            color_mode: ColorMode::Color,
            images,
            sources: std::cell::RefCell::new(sources),
            preload,
            rotated: Default::default(),
            clipped: Default::default(),
            duotones: Default::default(),
            rasters: Default::default(),
            shown_rasters: Default::default(),
            mean_colors: Default::default(),
            held_pictures: Default::default(),
            allowed_pictures: Default::default(),
            slide_probe: Default::default(),
            broken_pictures: Default::default(),
            formats,
            sizes,
            fonts,
            typefaces: Default::default(),
            widest_labels: Default::default(),
            text_system,
            layout_generation,
            metrics: Default::default(),
            row_metrics: Default::default(),
            japanese: Default::default(),
            bitmaps: Default::default(),
            decoration: Default::default(),
            char_widths: Default::default(),
            box_drawing_coverage: Default::default(),
            print: false,
            animate_pictures: std::cell::Cell::new(false),
            live_gifs: Default::default(),
            slide_wrap: Default::default(),
            soft_groups: Default::default(),
            print_backgrounds: false,
            print_hidden_text: false,
            print_markup: true,
            hide_document_text: false,
            dim_document_text: false,
            hide_white_space: false,
            table_gridlines: true,
            dark_page: false,
            web_layout_width_pt: None,
            collapsed_headings: Default::default(),
            merge_values: None,
            markup_view: Default::default(),
            ime_marked: None,
            print_scale: std::cell::Cell::new(1.0),
            grid_limit: std::cell::Cell::new(None),
            sheet_page_width: std::cell::Cell::new(0),
            sheet_from_right: std::cell::Cell::new((0.0, 0.0)),
            sheet_margin: std::cell::Cell::new(0.0),
            sheet_split_room: std::cell::Cell::new(0.0),
            print_breaks: Default::default(),
            print_line_room: std::cell::Cell::new(0.0),
            exact: false,
            word_system: WordSystem::default(),
            theme_fonts: presentation.theme_fonts.as_ref().map(|t| t.minor.clone()),
            live: Default::default(),
            live_changes: Default::default(),
            forced_derived: std::cell::Cell::new(false),
            sheets,
            edited_box: None,
            drawn_texts: Default::default(),
        }
    }

    /// The typefaces `presentation` has others drawn for (書体の代替, `font_substitutions`), as they are now: nothing is done when they are those this draws with, else what was kept of a typeface by
    /// the name the document has is let go of and every layout made with this is an old one (`layout_generation`). Whether it was so (K0435: an open window went on with those of its opening).
    /// What is kept by the font that is drawn (`metrics`, `char_widths`, `box_drawing_coverage`, the shaped lines) stays right.
    pub fn follow_substitutions(&mut self, presentation: &Presentation) -> bool {
        let (now, drawn) = (&presentation.font_substitutions, &self.fonts.substitutions);
        if now.len() == drawn.len() && now.iter().all(|(name, other)| drawn.get(name) == Some(other)) {
            return false;
        }
        self.fonts.substitutions = substitutions_of(presentation);
        self.typefaces = Default::default();
        self.widest_labels.forget();
        self.row_metrics = Default::default();
        self.japanese = Default::default();
        self.bitmaps = Default::default();
        self.decoration = Default::default();
        self.forget_layouts();
        true
    }

    /// Every layout made with this is an old one. (Not one more than the number was: that is the next `Resources`' own, or this one's next.)
    pub fn forget_layouts(&mut self) {
        self.layout_generation = next_layout_generation();
    }

    /// The frame of the video of clip `media` to draw now (`None`: its poster).
    pub fn set_live_frame(&self, media: MediaId, frame: Option<crate::media_player::Frame>) {
        #[cfg(all(windows,feature="export"))]
        // picture-source-ok: the document's own picture of an image, with the compressed bytes shared with the model, or a derived one kept in a picture cache of `Resources`.
        // decode-ok: a video's live frame (BGRA from the player), not a picture of the file
        let frame=frame.and_then(|f|image::RgbaImage::from_raw(f.width,f.height,(*f.bgra).clone()).map(|bgra|Arc::new(RenderImage::new([image::Frame::new(bgra)])))); // picture-source-ok: a video's live frame, drawn once and not kept.
        let changed = match frame {
            Some(frame) => {
                self.live.borrow_mut().insert(media, frame);
                true
            }
            None => self.live.borrow_mut().remove(&media).is_some(),
        };
        if changed {
            self.live_changes.set(self.live_changes.get().wrapping_add(1));
        }
    }

    /// How many times the videos' frames changed (`set_live_frame`): a cached view keyed by it shows each new frame (GitHub issue #497: the edited slide's body was kept
    /// until an input changed its key, so a playing video stood still while the mouse did not move).
    pub fn live_generation(&self) -> u64 {
        self.live_changes.get()
    }

    /// Whether a frame of the video of clip `media` is being drawn.
    pub fn has_live_frame(&self, media: MediaId) -> bool {
        self.live.borrow().contains_key(&media)
    }

    #[cfg(any(target_os = "macos",all(windows,feature="export"),target_family="wasm"))]
    fn live_frame(&self, media: MediaId) -> Option<LiveFrame> {
        self.live.borrow().get(&media).cloned()
    }

    /// The encoded data of a picture put in after the file was opened, as `source` gives it for the pictures of the file: what
    /// wraps the picture in SVG to turn, cut or recolour it (without it a turned picture is drawn upright).
    fn add_source(&self, media: MediaId, format: ImageFormat, data: &Arc<[u8]>) {
        if !ibis_formats::image_limit::bytes_within(data) {
            return;
        }
        let Some(encoding) = Self::encoding(format) else { return };
        self.sources.borrow_mut().insert(media, (encoding, data.clone()));
    }

    /// How a picture of `format` is wrapped in SVG (`None`: it is not; a BMP, a TIFF).
    fn encoding(format: ImageFormat) -> Option<crate::picture_svg::Encoding> {
        use crate::picture_svg::Encoding;
        Some(match format {
            ImageFormat::Png => Encoding::Png,
            ImageFormat::Jpeg => Encoding::Jpeg,
            ImageFormat::Gif => Encoding::Gif,
            ImageFormat::Webp => Encoding::Webp,
            ImageFormat::Svg => Encoding::Svg,
            _ => return None,
        })
    }

    /// A picture put in the document after it was opened (inserted, pasted, replaced): the one way in, for every screen (`images` is not written to anywhere else: #450).
    pub fn add_picture(&mut self, media: MediaId, format: MediaFormat, data: &[u8]) {
        self.add_shared_picture(media, format, &Arc::from(data));
    }

    /// `add_picture` for bytes the document model already holds (`Media::data`): the one compressed copy is shared by the source of the vector picture and by
    /// GPUI's image, not copied (#323).
    pub fn add_shared_picture(&mut self, media: MediaId, format: MediaFormat, data: &Arc<[u8]>) {
        // A metafile is drawn as the SVG it makes (or the bitmap it holds), as one read from a file is.
        if matches!(format, MediaFormat::Emf | MediaFormat::Wmf) {
            let Some((image_format, bytes)) = crate::preload::metafile_picture(format, data) else { return };
            if let Some(s) = format_hooks::picture_size(&bytes) {
                self.sizes.insert(media, s);
            }
            self.add_source(media, image_format, &bytes);
            // picture-source-ok: the document's own picture of an image, with the compressed bytes shared with the model, or a derived one kept in a picture cache of `Resources`.
            self.images.insert(media, Arc::new(Image::from_shared(image_format, bytes)));
            self.formats.insert(media, format);
            return;
        }
        let image_format = match format {
            MediaFormat::Png => ImageFormat::Png,
            MediaFormat::Jpeg => ImageFormat::Jpeg,
            MediaFormat::Gif => ImageFormat::Gif,
            MediaFormat::Bmp => ImageFormat::Bmp,
            MediaFormat::Tiff => ImageFormat::Tiff,
            MediaFormat::Webp => ImageFormat::Webp,
            MediaFormat::Svg => ImageFormat::Svg,
            _ => return,
        };
        self.formats.insert(media, format);
        if let Some(s) = format_hooks::picture_size(data) {
            self.sizes.insert(media, s);
        }
        // GPUI makes plain colours of the inks of a CMYK JPEG: decoded where the pictures of the file are (#450), and wrapped in SVG as the PNG `source` makes of it.
        if format == MediaFormat::Jpeg && crate::cmyk_jpeg::is_cmyk(data) {
            self.images.remove(&media);
            self.sources.borrow_mut().remove(&media);
            self.preload.add_inserted(ibis_doc_model::Media { id: media, format, data: data.clone() });
            return;
        }
        let drawn = ibis_formats::photo::as_stored(format, data);
        self.add_source(media, image_format, &drawn);
        // picture-source-ok: the document's own picture of an image, with the compressed bytes shared with the model, or a derived one kept in a picture cache of `Resources`.
        self.images.insert(media, Arc::new(Image::from_shared(image_format, drawn)));
    }

    /// The original pixel dimensions of `media`.
    /// How many recoloured pictures (SVG, made for colors) are held: none for a duotone alone, which the GPU does (K0119).
    pub fn recoloured_count(&self) -> usize {
        self.duotones.borrow().len() + self.clipped.borrow().len()
    }

    /// How many turned pictures (SVG, made for an angle) are held: none for a plain picture, which the GPU turns from its own texture (K0119).
    pub fn rotated_count(&self) -> usize {
        self.rotated.borrow().len()
    }

    /// How many pictures are held that were made of another picture for an angle, a cut or colors (K0119: the numbers `rotated_count` and `recoloured_count` give, together).
    /// The pictures the GPU draws from the picture's own texture make none.
    pub fn derived_count(&self) -> usize {
        self.rotated_count() + self.recoloured_count()
    }

    /// K0119 M6: draw the pictures by the SVG way (`on`), the reference a test compares the GPU's drawing with. The pictures made of pictures are let go at each switch, so
    /// `derived_count` after it counts only the ones made since.
    pub fn force_derived(&self, on: bool) {
        self.forced_derived.set(on);
        self.rotated.borrow_mut().clear();
        self.clipped.borrow_mut().clear();
        self.duotones.borrow_mut().clear();
    }

    pub fn image_size(&self, media: MediaId) -> Option<(u32, u32)> {
        self.sizes.get(&media).copied()
    }

    /// Whether `media` is a picture that can be drawn or is preparing.
    pub fn has_picture(&self, media: MediaId) -> bool {
        self.images.contains_key(&media) || self.preload.is_image_supported(media)
    }

    /// The encoded SVG source of `media`, on demand.
    pub fn source(&self, media: MediaId) -> Option<(crate::picture_svg::Encoding, Arc<[u8]>)> {
        if let Some(source) = self.sources.borrow().get(&media) {
            return ibis_formats::image_limit::bytes_within(&source.1).then(|| source.clone());
        }
        if let Some((_, Some(source))) = self.preload.prepared_one(media) {
            // (The one gate is asked there: a picture over the limit is given shrunk to fit it, K0298.)
            let source = crate::preload::svg_source(source)?;
            self.sources.borrow_mut().insert(media, source.clone());
            return Some(source);
        }
        // A picture put in after the file was opened straight into `images` (as the document's screen puts in its pictures, K0119 T5b): its own bytes, so that it is
        // turned, cut and shadowed as the slide's and the sheet's are (the shadow of its opaque parts, not of its frame).
        let image = self.images.get(&media)?;
        let source = crate::preload::svg_source((Self::encoding(image.format)?, image.bytes.clone()))?;
        self.sources.borrow_mut().insert(media, source.clone());
        Some(source)
    }

    /// The average colour of the picture `media` (over a grid of about 32 by 32 of its pixels, the transparent ones left out), for choosing a colour over it (the
    /// caret's). `None` while it is still decoding or when it is not decoded here.
    pub fn mean_color(&self, media: MediaId) -> Option<ibis_doc_model::Rgb> {
        if let Some(c) = self.mean_colors.borrow().get(&media) {
            return Some(*c);
        }
        let Ok(Some(image)) = self.preload.decoded(media) else { return None };
        let (w, h) = (image.size(0).width.0.max(1) as usize, image.size(0).height.0.max(1) as usize);
        let bytes = image.pixels(0)?;
        let (step_x, step_y) = ((w / 32).max(1), (h / 32).max(1));
        let (mut sum, mut n) = ([0u64; 3], 0u64);
        for y in (0..h).step_by(step_y) {
            for x in (0..w).step_by(step_x) {
                let at = (y * w + x) * 4;
                let Some(p) = bytes.get(at..at + 4) else { continue };
                if p[3] == 0 {
                    continue;
                }
                // BGRA, premultiplied: undone for the colour.
                let a = p[3] as u64;
                for (i, c) in [p[2], p[1], p[0]].into_iter().enumerate() {
                    sum[i] += (c as u64 * 255 / a).min(255);
                }
                n += 1;
            }
        }
        if n == 0 {
            return None;
        }
        let color = ibis_doc_model::Rgb::from_rgb((sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8);
        self.mean_colors.borrow_mut().insert(media, color);
        Some(color)
    }

    /// Runs `build` and gives back what it made with the decoded pictures it asked for (`picture`). A view that GPUI draws again from its last draw (a cached view) does not hold its
    /// element tree, so nothing outside the picture cache holds its pictures and the cache would drop them for room (`picture_cache`: in use is what the frame asks for or what is held);
    /// whoever keeps these pictures as long as the view shows them keeps them in use.
    pub fn holding_pictures<R>(&self, build: impl FnOnce() -> R) -> (R, Vec<Arc<RenderImage>>) {
        let outer = self.held_pictures.borrow_mut().replace(Vec::new());
        let made = build();
        let held = std::mem::replace(&mut *self.held_pictures.borrow_mut(), outer).unwrap_or_default();
        (made, held)
    }

    /// Draws `build` restricting `picture` / `svg_picture_shown` to `allowed` (`None`: unrestricted). Used for 200 ms progressive slide steps (K0217 / K0254).
    pub fn with_allowed_pictures<R>(&self, allowed: Option<&AllowedPictures>, build: impl FnOnce() -> R) -> R {
        let outer = std::mem::replace(&mut *self.allowed_pictures.borrow_mut(), allowed.cloned());
        let made = build();
        *self.allowed_pictures.borrow_mut() = outer;
        made
    }

    /// Whether raster `media` may be drawn in the current progressive step (`true` when unrestricted).
    pub(crate) fn is_picture_allowed(&self, media: MediaId) -> bool {
        self.allowed_pictures.borrow().as_ref().is_none_or(|allowed| allowed.media.contains(&media))
    }

    /// Whether SVG raster `key` may be drawn in the current progressive step (`true` when unrestricted).
    fn is_svg_allowed(&self, key: u64) -> bool {
        self.allowed_pictures.borrow().as_ref().is_none_or(|allowed| allowed.svgs.contains(&key))
    }

    /// Discovers, prioritizes, and checks readiness of every raster picture AND every SVG/EMF/WMF/processed-image raster
    /// required by `slide` at `scale` in one unified pass (K0217 / K0254).
    pub fn prepare_slide_pictures(&self, slide: &Slide, scale: f32) -> crate::preload::SlidePictures {
        if !crate::preload::slide_has_media(slide) {
            return crate::preload::SlidePictures::default();
        }
        self.preload.prioritize(slide);
        let _probing = body_picture::probing();
        let outer_allowed = self.allowed_pictures.borrow_mut().take();
        let outer_probe = self.slide_probe.borrow_mut().replace(SlideProbe::default());
        gpui_kit::with_temporary_element_arena(|| {
            let _ = slide_backdrop(slide, scale, self);
            for shape in slide.shown_shapes() {
                let _ = shape_element(shape, shape.frame, scale, self, None);
            }
        });
        let probe = self.slide_probe.borrow_mut().take().unwrap_or_default();
        *self.slide_probe.borrow_mut() = outer_probe;
        *self.allowed_pictures.borrow_mut() = outer_allowed;
        crate::preload::SlidePictures {
            ready: probe.ready_media,
            ready_svgs: probe.ready_svgs,
            pending: probe.pending_media.len() + probe.pending_svgs.len(),
        }
    }

    /// The picture to draw for `media`: decoded, or left to GPUI to load.
    /// `None` while it is still decoding (it is drawn when it is ready) or
    /// when it cannot be drawn.
    pub fn picture(&self, media: MediaId) -> Option<ImageSource> {
        if !self.is_picture_allowed(media) {
            return None;
        }
        // An export draws each page once: a picture asked for bigger than it is held (decoded again at its own size, `Preload::note_shown`) is waited for, not drawn as
        // the grey box of a picture being read (K0119 T67: a document's picture with a negative crop was grey in its PDF).
        // `wait_all` is there only where something waits for the pictures (an export, iOS, Android's PDF made in the app, K0305 A13); a window draws the picture when it is ready.
        #[cfg(all(not(target_family = "wasm"), any(headless_export, target_os = "ios", target_os = "android")))]
        if self.print && self.preload.is_reloading(media) {
            self.preload.wait_all();
        }
        match self.preload.decoded(media) {
            Ok(Some(image)) => {
                if let Some(probe) = self.slide_probe.borrow_mut().as_mut() {
                    probe.ready_media.insert(media);
                }
                if let Some(held) = self.held_pictures.borrow_mut().as_mut() {
                    held.push(image.clone());
                }
                Some(body_picture::render(image))
            }
            // Dropped to make room and decoded again: a grey box where it is, for the little while, not a hole that blinks (a first load shows nothing, as before).
            Ok(None) => {
                if let Some(probe) = self.slide_probe.borrow_mut().as_mut() {
                    probe.pending_media.insert(media);
                }
                crate::drawn_once::waits(("media", media));
                self.preload.is_reloading(media).then(|| body_picture::render(body_picture::reading()))
            }
            Err(()) => {
                let Some(image) = self.images.get(&media).cloned().or_else(|| self.preload.prepared_one(media).map(|(img, _)| img)) else {
                    crate::drawn_once::lost(("media", media));
                    return None;
                };
                // Never hand an oversized image (> MAX_SIDE) to GPUI or fallback decoders (K0192 / I1).
                if !ibis_formats::image_limit::bytes_within(&image.bytes) {
                    crate::drawn_once::lost(("media", media));
                    return None;
                }
                // A GIF put in after the file was opened plays in the slide show as one read from the file does.
                if self.animate_pictures.get() && self.formats.get(&media) == Some(&MediaFormat::Gif) {
                    if let Some(probe) = self.slide_probe.borrow_mut().as_mut() {
                        probe.ready_media.insert(media);
                    }
                    if let Some(frames) = self.live_gifs.borrow().get(&media) {
                        return Some(body_picture::render(frames.clone()));
                    }
                    if ibis_formats::image_limit::bytes_within(&image.bytes)
                        // decode-ok: TODO (#323 T64): the frames of a GIF that plays are decoded at their own size
                        && let Ok(frames) = image.to_image_data(SvgRenderer::new(Arc::new(())))
                    {
                        self.live_gifs.borrow_mut().insert(media, frames.clone());
                        return Some(body_picture::render(frames));
                    }
                }
                // A GIF that is not playing shows its first frame, which GPUI's own loading gives (one of several frames made here would show them all in the editor).
                if self.formats.get(&media) == Some(&MediaFormat::Gif) {
                    if let Some(probe) = self.slide_probe.borrow_mut().as_mut() {
                        probe.ready_media.insert(media);
                    }
                    if crate::drawn_once::on() && !crate::preload::gif_opens(&image.bytes) {
                        crate::drawn_once::lost(("media", media));
                    }
                    return Some(body_picture::file(image));
                }
                // An SVG picture of the document's own: made at the size it is shown at. A metafile too, on the screen: its own size is in units of its own (a WMF of 19000 x 27700
                // units was a picture of 5619 x 8192 pixels, 184 MB and 0.9 s of work: the slide came in parts, K0254 S02). An export keeps the metafile's own size, as it has no window.
                let vector = match self.formats.get(&media) {
                    Some(MediaFormat::Svg) => true,
                    Some(MediaFormat::Emf | MediaFormat::Wmf) => !self.print && cfg!(not(target_family = "wasm")),
                    _ => false,
                };
                let shown = vector.then(|| self.preload.shown_of(media)).flatten();
                Some(self.svg_picture_shown(image, shown))
            }
        }
    }

    /// Sample the whole source at the density required by its visible cropped region.
    pub fn picture_at_crop_size(&self, media: MediaId, w: f32, h: f32, crop: ibis_doc_model::Crop) -> Option<ImageSource> {
        let visible_w = 1. - (crop.left as f32 + crop.right as f32) / 100_000.;
        let visible_h = 1. - (crop.top as f32 + crop.bottom as f32) / 100_000.;
        if visible_w <= 0. || visible_h <= 0. { return self.picture(media); }
        self.picture_at_size(media, w / visible_w, h / visible_h)
    }

    /// `picture(media)` for the size `(w, h)` it is drawn at (logical pixels). The picture is the image's own size, **never made for the size it is drawn at**: one
    /// texture serves every size and every zoom (#323: a picture made for each size was made again at each zoom, for much complexity and a worse picture). `w` and `h`
    /// are only kept for the callers that ask by size.
    pub fn picture_at_size(&self, media: MediaId, w: f32, h: f32) -> Option<ImageSource> {
        // What the draw asks for, in device pixels by the window's scale: kept for the pictures that are held smaller than they are when the memory is short (#323 (a)).
        let scale = ibis_office_base::picture_cache::display_scale();
        self.preload.note_shown(media, w * scale, h * scale);
        self.picture(media)
    }

    /// An SVG picture (rotated, cut or recoloured) to draw: rasterized
    /// ahead, or left to GPUI to rasterize.
    ///
    /// A picture GPUI would load itself (its asset cache keeps the decoded pixels for ever and the atlas keeps the texture: neither counted nor let go) is made
    /// here instead, as a picture that lets its pixels go, kept in the shared picture cache (`rasters`): counted, dropped for room, taken out of the atlas, made
    /// again when asked for (#323). (Not in the browser, which has no threads here and leaves it to GPUI; a picture that cannot be made is left to GPUI too.)
    pub fn svg_picture(&self, image: Arc<Image>) -> ImageSource {
        self.svg_picture_shown(image, None)
    }

    /// `svg_picture` for an SVG picture that is the document's own, shown at `shown` (device pixels): made at that size (`Preload::svg_raster`), not at its own size twice.
    pub fn svg_picture_shown(&self, image: Arc<Image>, shown: Option<(u32, u32)>) -> ImageSource {
        if !ibis_formats::image_limit::bytes_within(&image.bytes) {
            return body_picture::render(body_picture::empty());
        }
        let key = crate::preload::svg_key(image.id(), shown);
        if let Some(raster) = self.rasters.borrow().get(&key).cloned() {
            if shown.is_some() {
                self.shown_rasters.borrow_mut().insert(image.id(), key);
            }
            if let Some(probe) = self.slide_probe.borrow_mut().as_mut() {
                probe.ready_svgs.insert(key);
                return body_picture::render(raster);
            }
            if !self.is_svg_allowed(key) {
                return body_picture::render(body_picture::empty());
            }
            return body_picture::render(raster);
        }
        // An export draws each page once and cannot wait for a thread's picture: one it did not make ahead (`rasterize_svg_pictures` makes those of the slides' shapes;
        // a flowing document's pictures are its pages') is made here, now, not left the grey box of a picture being read (K0119 T67b).
        if self.print && !self.broken_pictures.borrow().contains(&image.id()) {
            match crate::preload::rasterize_svg_now(&image, shown) {
                Ok(raster) => {
                    self.rasters.borrow_mut().insert(key, raster.clone());
                    return body_picture::render(raster);
                }
                Err(err) => {
                    log::warn!("a picture made of an SVG could not be made: {err}");
                    crate::drawn_once::lost(("image", image.id()));
                    self.broken_pictures.borrow_mut().insert(image.id());
                }
            }
        }
        #[cfg(not(target_family = "wasm"))]
        if !self.broken_pictures.borrow().contains(&image.id()) {
            match self.preload.svg_raster(&image, shown) {
                crate::preload::SvgRaster::Ready(raster) => {
                    self.rasters.borrow_mut().insert(key, raster.clone());
                    if let Some(probe) = self.slide_probe.borrow_mut().as_mut() {
                        probe.ready_svgs.insert(key);
                        return body_picture::render(raster);
                    }
                    if !self.is_svg_allowed(key) {
                        return body_picture::render(body_picture::empty());
                    }
                    return body_picture::render(raster);
                }
                // Made on a thread of its own (the first draw of a big one is most of a second): hold or draw empty during progressive steps (K0254), else a grey box until ready.
                crate::preload::SvgRaster::Pending => {
                    if let Some(probe) = self.slide_probe.borrow_mut().as_mut() {
                        probe.pending_svgs.insert(key);
                        return body_picture::render(body_picture::reading());
                    }
                    // The same picture made for another size (the zoom changed) stands in until this one is made: no grey box at a zoom.
                    let other = self.shown_rasters.borrow().get(&image.id()).copied();
                    if let Some(raster) = other.and_then(|other| self.rasters.borrow().get(&other).cloned()) {
                        return body_picture::render(raster);
                    }
                    if !self.is_svg_allowed(key) {
                        return body_picture::render(body_picture::empty());
                    }
                    return body_picture::render(body_picture::reading());
                }
                // A picture that cannot be decoded is not tried again at each frame (G03): GPUI is left with it, as before, and shows its own failure.
                crate::preload::SvgRaster::Failed => {
                    self.broken_pictures.borrow_mut().insert(image.id());
                }
                crate::preload::SvgRaster::Unavailable => {}
            }
        }
        body_picture::file(image)
    }

    /// Rasterize the SVG pictures made so far, on several threads. An
    /// export does so before drawing: GPUI would rasterize them one after
    /// another (its headless executor runs on one thread), at the size of
    /// the picture itself.
    #[cfg(any(headless_export, target_family = "wasm", target_os = "ios", target_os = "android"))]
    pub fn rasterize_svg_pictures(&self, renderer: &SvgRenderer) {
        let mut images: Vec<Arc<Image>> = self.rotated.borrow().values().map(|(image, _)| image.clone()).collect();
        images.extend(self.clipped.borrow().values().cloned());
        images.extend(self.duotones.borrow().values().cloned());
        images.extend(format_hooks::extra_images());
        let done = self.rasters.borrow();
        images.retain(|image| !done.contains_key(&image.id()) && ibis_formats::image_limit::bytes_within(&image.bytes));
        drop(done);
        images.sort_by_key(|image| image.id());
        images.dedup_by_key(|image| image.id());
        if images.is_empty() {
            return;
        }
        #[cfg(target_family = "wasm")]
        let threads = 1;
        #[cfg(not(target_family = "wasm"))]
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8).min(images.len());
        if threads <= 1 {
            let rasters: Vec<(u64, Arc<RenderImage>)> = images
                .iter()
                .filter(|image| ibis_formats::image_limit::bytes_within(&image.bytes))
                // decode-ok: TODO (#323 T64): the SVG pictures rasterized before an export (made for a cut, an angle or colours: K0119)
                .filter_map(|image| image.to_image_data(renderer.clone()).ok().map(|raster| (image.id(), raster)))
                .collect();
            self.rasters.borrow_mut().extend(rasters);
            return;
        }
        let next = std::sync::atomic::AtomicUsize::new(0);
        let rasters: Vec<(u64, Arc<RenderImage>)> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..threads)
                .map(|_| {
                    scope.spawn(|| {
                        let mut done = Vec::new();
                        while let Some(image) = images.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                            if ibis_formats::image_limit::bytes_within(&image.bytes)
                                // decode-ok: TODO (#323 T64): the same, on threads
                                && let Ok(raster) = image.to_image_data(renderer.clone())
                            {
                                done.push((image.id(), raster));
                            }
                        }
                        done
                    })
                })
                .collect();
            workers.into_iter().flat_map(|w| w.join().unwrap_or_default()).collect()
        });
        self.rasters.borrow_mut().extend(rasters);
    }

    /// The ascent and descent of `font`, in ems.
    pub fn metrics(&self, font: &Font) -> (f32, f32) {
        let (a, d, _) = self.line_metrics(font);
        (a, d)
    }

    /// The typeface Word on Windows draws a character of typeface `name` with, where a Word document names one that Word's PC does not have (`Fonts::word_drawn_typeface`):
    /// a document's line heights and advances are those of the typeface drawn (K0275 §7). `None` where Word draws the typeface itself.
    pub fn word_drawn_typeface(&self, name: &str, east_asian: bool) -> Option<&'static str> {
        self.typefaces.word_drawn[usize::from(east_asian)].get(name, || self.fonts.word_drawn_typeface(name, east_asian))
    }

    /// Whether the typeface `name` is installed (or embedded), under its own name or one this system gives it.
    pub fn has_typeface(&self, name: &str) -> bool {
        self.available(name).is_some()
    }

    /// Whether `name` is a Word document's typeface this Mac lacks itself (`Fonts::mac_word_lacks_itself`): Word for Mac draws it by the font table's altName or its own copy
    /// of an Office typeface (#400). Always `false` on other systems.
    pub fn mac_word_lacks_itself(&self, name: &str) -> bool {
        self.typefaces.mac_word_lacks.get(name, || self.fonts.mac_word_lacks_itself(name))
    }

    /// The font table's altNames Word for Mac takes for a document's typeface the Mac lacks itself (`Fonts::mac_word_alt_names`); empty on other systems.
    pub fn mac_word_alt_names(&self, name: &str) -> &[String] {
        if self.mac_word_lacks_itself(name) { self.fonts.mac_alt_names_in_table(name) } else { &[] }
    }

    /// Whether the typeface `name` of a Word document is one of this Mac's own that Office does not ship (`Fonts::mac_own_typeface`): Word for Mac draws and measures it
    /// as it is (#400). Always `false` on other systems.
    pub fn mac_own_typeface(&self, name: &str) -> bool {
        self.typefaces.mac_own.get(name, || self.fonts.mac_own_typeface(name))
    }

    /// The ascent and descent of `font` in ems as the text system gives them (CoreText on a Mac: `hhea`'s ascender and descender), not the Windows ones of its file
    /// (`line_metrics`): what Word for Mac takes a line of a Mac's own typeface from (`mac_own_typeface`, #400).
    pub fn system_ascent_descent(&self, font: &Font) -> (f32, f32) {
        let id = self.text_system.resolve_font(font);
        let em = px(1000.0);
        (f32::from(self.text_system.ascent(id, em)).abs() / 1000.0, f32::from(self.text_system.descent(id, em)).abs() / 1000.0)
    }

    /// Whether the typeface `name` itself is here (installed or embedded, by any of its names), so that its file gives its measures: not where only a cross-system
    /// stand-in of another design is (K0273's Segoe UI drawn in Arial on a Mac), which `has_typeface` counts for drawing. Every measure read from a typeface's file,
    /// or taken from the tables of a typeface the PC lacks, asks this.
    pub fn has_typeface_itself(&self, name: &str) -> bool {
        self.measured(name).is_some()
    }

    /// Whether a typeface picked from a font list goes to the East Asian slot too (Word sets an East Asian typeface for both scripts, a Latin one for Latin text only; GitHub
    /// issue #387): by the code pages the installed font says it supports (`OS/2` ulCodePageRange1 bits 17 to 21: 932 Japanese, 936 Simplified Chinese, 949 Korean Wansung,
    /// 950 Traditional Chinese, 1361 Korean Johab), as Word decides it by the font's character set, so SimSun, Microsoft YaHei and Malgun Gothic, whose names are ASCII,
    /// are East Asian. A typeface that is not installed, or whose `OS/2` has no code pages, is judged by its name (`is_east_asian_typeface`).
    pub fn is_east_asian_code_page_typeface(&self, name: &str) -> bool {
        const EAST_ASIAN_CODE_PAGES: u32 = 0b1_1111 << 17;
        match self.win_row_metrics(name.trim()) {
            Some(m) if m.code_page_range_1 != 0 => m.code_page_range_1 & EAST_ASIAN_CODE_PAGES != 0,
            _ => is_east_asian_typeface(name),
        }
    }

    /// What a bullet of the symbol typeface `face` and its glyph `code` is drawn with here (GitHub issue #385): the typeface's own glyph
    /// where the typeface is here and has it, else the character that stands in for it. Every bullet of a symbol typeface asks this.
    pub fn symbol_bullet(&self, face: &str, code: char) -> crate::symbol_glyph::SymbolBullet {
        crate::symbol_glyph::symbol_bullet(face, code, |f, c| self.typeface_has_char(f, c))
    }

    /// Whether the typeface named `name`, as this PC has it, has a glyph for `c` (false where the PC lacks the typeface).
    pub fn typeface_has_char(&self, name: &str, c: char) -> bool {
        let Some((family, weight)) = self.available(name) else { return false };
        let font = Font { weight, ..font(family) };
        let id = self.text_system.resolve_font(&font);
        self.text_system.advance(id, px(12.0), c).is_ok()
    }

    /// What `s`, a bullet of a symbol typeface, is drawn with here: [`Self::symbol_bullet`] of its typeface and code (the one question).
    fn symbol_of(&self, s: &ibis_doc_model::SymbolBullet) -> Option<crate::symbol_glyph::SymbolBullet> {
        Some(self.symbol_bullet(&s.font, s.code.chars().next()?))
    }

    /// The own glyph of a slide's or a shape's bullet of a symbol typeface, where the typeface here has it (see [`Self::symbol_bullet`]).
    pub(crate) fn own_symbol(&self, s: &ibis_doc_model::SymbolBullet) -> Option<char> {
        match self.symbol_of(s)? {
            crate::symbol_glyph::SymbolBullet::Own(c) => Some(c),
            crate::symbol_glyph::SymbolBullet::StandIn(_) => None,
        }
    }

    /// The text a shape's bullet `b` is drawn with: of a symbol typeface, its code (drawn in the typeface) where the typeface here has the glyph, else the character
    /// that stands in for it (GitHub issue #385; the model's `text` is the stand-in of the file's reader, which is not always the one the tables of `symbol_glyph` give);
    /// any other bullet, its own text.
    pub(crate) fn bullet_text(&self, b: &ibis_doc_model::Bullet) -> String {
        match b.symbol.as_ref().and_then(|s| self.symbol_of(s).map(|c| (s, c))) {
            Some((s, crate::symbol_glyph::SymbolBullet::Own(_))) => s.code.clone(),
            Some((_, crate::symbol_glyph::SymbolBullet::StandIn(c))) => c.to_string(),
            None => b.text.clone(),
        }
    }

    pub fn text_system(&self) -> &Arc<TextSystem> {
        &self.text_system
    }

    /// First code point and count of the box drawing and block elements block (`U+2500..=U+259F`) cached by `box_drawing_coverage`.
    pub const BOX_DRAWING_FIRST: u32 = 0x2500;
    pub const BOX_DRAWING_COUNT: usize = 0xa0;

    /// Which box drawing characters and block elements (`U+2500..=U+259F`) the resolved font family `family`
    /// has glyphs for, independent of weight, slant, and size. Computed once per resolved family name and
    /// cached for the lifetime of `Resources` (K0279 U11).
    pub fn box_drawing_coverage(&self, family: &str) -> Arc<[bool; Self::BOX_DRAWING_COUNT]> {
        if let Some(cov) = self.box_drawing_coverage.borrow().get(family) {
            return cov.clone();
        }
        let id = self.text_system.resolve_font(&gpui_kit::font(family.to_string()));
        let mut cov = [false; Self::BOX_DRAWING_COUNT];
        for (i, slot) in cov.iter_mut().enumerate() {
            *slot = char::from_u32(Self::BOX_DRAWING_FIRST + i as u32)
                .is_some_and(|c| self.text_system.advance(id, px(16.0), c).is_ok());
        }
        let cov = Arc::new(cov);
        self.box_drawing_coverage.borrow_mut().insert(family.to_string(), cov.clone());
        cov
    }

    /// How many lists of category labels were measured for this document's charts (`chart_view::WidestLabels`, for the scenarios).
    #[cfg(any(test, feature = "scenarios"))]
    pub fn label_lists_measured(&self) -> usize {
        self.widest_labels.measured()
    }

    /// Number of resolved font families cached in `box_drawing_coverage` (K0279 U11).
    pub fn box_drawing_coverage_cache_len(&self) -> usize {
        self.box_drawing_coverage.borrow().len()
    }

    /// The unitsPerEm of the font `font` is drawn with, where its bold is synthesized (drawn by thickening the regular glyphs: the typeface has no bold face).
    pub fn synthetic_bold_units_per_em(&self, font: &Font) -> Option<u32> {
        let id = self.text_system.resolve_font(font);
        self.text_system.synthetic_style(id).0.then(|| self.text_system.units_per_em(id))
    }

    /// The width of `text` in `font` at `size` pixels, from the characters'
    /// advances (text is laid out without kerning).
    pub fn text_width(&self, text: &str, font: &Font, size: f32) -> f32 {
        let id = self.text_system.resolve_font(font);
        // A selector, a joiner and the character it joins take no room of their own: they are one glyph with the character before.
        let mut prev = None;
        let chars: Vec<char> = text.chars().collect();
        chars
            .iter()
            .enumerate()
            .map(|(i, &c)| {
                let joined = crate::rich_text::joins_previous(prev, c);
                prev = Some(c);
                if joined {
                    return 0.0;
                }
                // The web build draws half-width Latin text with the browser's installed typeface of the document's font (the
                // text system replaces the glyphs and their advances when the line is shaped, `forks/gpui-pre-web`), whereas the
                // advance of the glyph the text system finds for the character is the bundled font's. A line measured so is spaced
                // as the bundled font, not as the browser's glyphs it is drawn with: a monospaced typeface came out with its narrow
                // letters closed up and its wide ones apart (#126). The shaped width of the one character has the replaced advance.
                #[cfg(target_family = "wasm")]
                if (c as u32) < 0x2e80 && !c.is_control() {
                    let key = (id, font.fallbacks.clone(), size.to_bits(), c);
                    if let Some(&Some(w)) = self.char_widths.borrow().get(&key) {
                        return w;
                    }
                    let w = f32::from(self.text_system.layout_width(id, px(size), c));
                    self.char_widths.borrow_mut().insert(key, Some(w));
                    return w;
                }
                match self.text_system.advance(id, px(size), c) {
                    Ok(advance) => f32::from(advance.width),
                    // A colour emoji typeface is not loaded by the text system on macOS (a font without an 'm' is skipped), so the advance of an
                    // emoji is not found, but the line is drawn with the system's own colour emoji typeface; take the width the shaper gives
                    // the character (with its emoji selector, as it is drawn) and not half an em (a character of another plane is one em below) (#66: the narrow pitch overlapped the glyphs).
                    Err(_) if (c as u32) < 0x1_0000 && crate::rich_text::is_emoji_cluster(&emoji_with_selector(&chars, i)) => {
                        let s: String = emoji_with_selector(&chars, i).into_iter().collect();
                        let run = gpui_kit::TextRun { len: s.len(), font: font.clone(), color: gpui_kit::black(), background_color: None, underline: None, strikethrough: None };
                        f32::from(self.window_text_system().shape_line(s.into(), px(size), &[run], None).width)
                    }
                    Err(_) if c as u32 >= 0x2e80 => size,
                    // A character the font lacks is drawn in the typeface the text system falls back to (e.g. box drawing characters in Segoe UI, Thai/Hindi
                    // letters in Times New Roman), so it takes that glyph's advance: the width the shaper gives the one character, the same shaping that draws
                    // it (`fallback_width`). Measuring it at half an em overlapped glyphs with the next character (K0279, K0129).
                    Err(_) => self.fallback_width(id, font, size, c).unwrap_or(size * 0.5),
                }
            })
            .sum()
    }

    /// The advance of `c` where `font` lacks it: the width the text system's shaper gives the character alone, in the typeface it falls back to, which is the
    /// one the line is drawn in (`shape_line`, the drawing's own choice of the fallback: there is no second one here). `None` where the shaper finds no glyph
    /// either (the font's missing glyph); `Some(0.0)` when a zero-width combining mark is found so caching never expands it to half an em.
    fn fallback_width(&self, id: FontId, font: &Font, size: f32, c: char) -> Option<f32> {
        let key = (id, font.fallbacks.clone(), size.to_bits(), c);
        if let Some(&w) = self.char_widths.borrow().get(&key) {
            return w;
        }
        let s = c.to_string();
        let run = gpui_kit::TextRun { len: s.len(), font: font.clone(), color: gpui_kit::black(), background_color: None, underline: None, strikethrough: None };
        let line = self.window_text_system().shape_line(s.into(), px(size), &[run], None);
        let found = line.runs.iter().flat_map(|r| r.glyphs.iter()).any(|g| g.id.0 != 0);
        let w = found.then(|| f32::from(line.width));
        self.char_widths.borrow_mut().insert(key, w);
        w
    }

    /// Whether the font of typeface `name` says it supports the Japanese code page (see `font_metrics::font_file_has_japanese`); `None` when
    /// the typeface is not installed (another font would stand in for it, and its file says nothing about the typeface).
    /// A line of the typeface `name` of a worksheet's shape (Excel for Windows), in ems, and whether it is cut to whole pixels of the printer: for an East Asian typeface `(S + 2 round(0.15 S)) /
    /// unitsPerEm` (`font_metrics::cjk_extra_units`), `S` the Windows ascent plus descent in font units, whole pixels; for another one its `hhea` total, not cut; `None` where its file is not here. The ＭＳ typefaces are 332/256 whether or not they are installed; the others
    /// are read from the file or, where it is not here, from the table of the typefaces Office ships (2048 units).
    /// The typeface whose line a worksheet's text has (`sheet_line_em`): the one the text asks for where it is one of the typefaces Office ships (the table `font_metrics::office_font_face`, under
    /// its Japanese or English name) and this PC does not have it (ＭＳ 明朝 on a Mac: the line is Excel for Windows' of the typeface asked for, not that of the one that stands in for it); else the
    /// family the text is drawn in.
    pub fn line_typeface(&self, requested: Option<&str>, family: &str) -> String {
        match requested.map(str::trim) {
            Some(n) if self.measured(n).is_none() && crate::font_metrics::office_font_face(n, false, false).is_some() => n.to_string(),
            _ => family.to_string(),
        }
    }

    pub fn sheet_line_em(&self, name: &str) -> Option<(f32, bool)> {
        let n = name.trim();
        if ["ＭＳ 明朝", "ＭＳ ゴシック", "ＭＳ Ｐ明朝", "ＭＳ Ｐゴシック", "ＭＳ明朝", "ＭＳゴシック", "ＭＳＰ明朝", "ＭＳＰゴシック", "MS Mincho", "MS Gothic", "MS PMincho", "MS PGothic"].contains(&n) { // i18n-ok（フォント名の判定。訳さない）
            return Some(((256.0 + crate::font_metrics::cjk_extra_units(256.0)) / 256.0, true));
        }
        let japanese = self.is_japanese_typeface(n).unwrap_or_else(|| ["游ゴシック", "Yu Gothic", "YuGothic", "游明朝", "Yu Mincho", "YuMincho", "メイリオ", "Meiryo", "BIZ UD"].iter().any(|p| n.starts_with(p))); // i18n-ok（フォント名の判定。訳さない）
        if !japanese {
            // Another typeface: the line is the sum of the font's `hhea` ascender, descender and lineGap, in ems of the size, not cut to whole pixels (Excel 365's PDFs, 10 Latin typefaces at
            // 8 to 11 pt, the lines' mean pitch within 0.35 pixel of 600 dpi of it; only the baselines are put on whole pixels).
            return self.win_row_metrics(n).map(|m| ((m.hhea_ascent - m.hhea_descent + m.hhea_line_gap) as f32 / m.units_per_em as f32, false));
        }
        let (a, d) = crate::font_metrics::office_metrics(n).unwrap_or_else(|| {
            let font = self.font(&TextStyle { font: Some(n.into()), ..TextStyle::default() });
            let (a, d, _) = self.line_metrics(&font);
            (a, d)
        });
        let upem = self.win_row_metrics(n).map_or(2048.0, |m| m.units_per_em as f32);
        let s = ((a + d) * upem).round();
        (s > 0.0).then(|| ((s + crate::font_metrics::cjk_extra_units(s)) / upem, true))
    }

    /// The typeface Excel draws the Japanese characters of a run in when the run's typefaces are Latin ones (`a:ea` a Latin typeface): the spreadsheet's one rule for the
    /// characters a Latin typeface has no glyph for (`font_digit::excel_missing_glyph_typeface`, which `sheet_view::missing_glyph_typeface` gives the cells: ＭＳ ゴシック for a
    /// typeface GDI files as Swiss, else ＭＳ 明朝), ＭＳ ゴシック where it gives none (a typeface not installed: Excel 365's PDF of test/editing/issue372/f12-stand-in.xlsx).
    pub fn sheet_stand_in(&self, name: &str) -> &'static str {
        ibis_formats::font_digit::excel_missing_glyph_typeface(name.trim()).unwrap_or("MS Gothic") // i18n-ok（フォント名。訳さない）
    }

    /// Whether the font of typeface `name` has a strike of bitmaps of its glyphs at `ppem` (its `EBLC` table: ＭＳ Ｐゴシック, ＭＳ ゴシック from 7, Calibri from 12), which GDI
    /// draws at that size and which give a row of the font there another height than its outlines' (`xlsx::row_fit`); `false` where it is not installed.
    pub fn has_bitmaps_at(&self, name: &str, ppem: u32) -> bool {
        if let Some(v) = self.bitmaps.borrow().get(name) {
            return v.iter().any(|&p| u32::from(p) == ppem);
        }
        let v = if self.measured(name).is_some() {
            let font = self.font(&TextStyle { font: Some(name.to_string()), ..TextStyle::default() });
            let id = self.text_system.resolve_font(&font);
            self.text_system.font_tables(id, &[*b"EBLC"]).map(|(data, index)| crate::font_metrics::font_file_bitmap_ppems(&data, index)).unwrap_or_default()
        } else {
            Vec::new()
        };
        let at = v.iter().any(|&p| u32::from(p) == ppem);
        self.bitmaps.borrow_mut().insert(name.to_string(), v);
        at
    }

    /// The line of an East Asian typeface of a worksheet's shape as Excel sets a box that fits its text on the screen, in ems: 1.3 of its Windows ascent plus descent (`S` in font units; for the ＭＳ typefaces
    /// 256 x 1.3 / 256 = 1.3), not cut to whole pixels. Excel 365 (2026-12-01, `tasks/doc/test-design/K0142-office.md`): ＭＳ 明朝 11, 18 and 36 pt gave lines of 14.3, 23.4 and 46.8 pt, 游ゴシック 11, 18 and 36
    /// pt 18.41, 30.12 and 60.24 pt. `None` where the typeface is not an East Asian one or its file is not here.
    /// The 1.3 is a measured value the user allowed as an exception (2026-12-08, board d-K0142 answer A; docs/rule/measuredConstantsRule.md): only here.
    pub fn sheet_fit_line_em(&self, name: &str) -> Option<f32> {
        let n = name.trim();
        if ["ＭＳ 明朝", "ＭＳ ゴシック", "ＭＳ Ｐ明朝", "ＭＳ Ｐゴシック", "ＭＳ明朝", "ＭＳゴシック", "ＭＳＰ明朝", "ＭＳＰゴシック", "MS Mincho", "MS Gothic", "MS PMincho", "MS PGothic"].contains(&n) {
            return Some(1.3);
        }
        let (a, d) = crate::font_metrics::office_metrics(n).unwrap_or_else(|| {
            let font = self.font(&TextStyle { font: Some(n.into()), ..TextStyle::default() });
            let (a, d, _) = self.line_metrics(&font);
            (a, d)
        });
        let upem = self.win_row_metrics(n).map_or(2048.0, |m| m.units_per_em as f32);
        let s = ((a + d) * upem).round();
        (s > 0.0).then(|| s * 1.3 / upem)
    }

    pub fn is_japanese_typeface(&self, name: &str) -> Option<bool> {
        if let Some(&v) = self.japanese.borrow().get(name) {
            return v;
        }
        let v = self.measured(name).map(|_| {
            let font = self.font(&TextStyle { font: Some(name.to_string()), ..TextStyle::default() });
            let id = self.text_system.resolve_font(&font);
            self.text_system.font_tables(id, &METRIC_TABLES).is_some_and(|(data, index)| crate::font_metrics::font_file_has_japanese(&data, index))
        });
        self.japanese.borrow_mut().insert(name.to_string(), v);
        v
    }

    /// What Word draws an underline and a strike from (`font_metrics::DecorationMetrics`) in the file of typeface `name` (its bold file when `bold`): the
    /// installed font's, else the table of the typefaces Office ships (`office_decoration_metrics`), else `None`.
    /// Word for Mac draws an Office typeface the Mac lacks with Word's own copy of it (`mac_word_lacks_itself`): its values are the table's
    /// (`office_face_decoration_metrics`), not those of the stand-in's file that measures it here (Carlito for Calibri: 194/2048 em thick against Calibri's 134/2048, which
    /// is Word for Mac's 0.72 pt at 11 pt; #400 item 5).
    pub fn decoration_metrics(&self, name: &str, bold: bool) -> Option<crate::font_metrics::DecorationMetrics> {
        let key = (name.to_string(), bold);
        if let Some(&v) = self.decoration.borrow().get(&key) {
            return v;
        }
        let office = self.mac_word_lacks_itself(name).then(|| crate::font_metrics::office_face_decoration_metrics(name, bold)).flatten();
        let v = if office.is_some() {
            office
        } else if self.measured(name).is_some() {
            let font = self.font(&TextStyle { font: Some(name.to_string()), bold, ..TextStyle::default() });
            let id = self.text_system.resolve_font(&font);
            self.text_system.font_tables(id, &METRIC_TABLES).and_then(|(data, index)| crate::font_metrics::font_file_decoration_metrics(&data, index))
        } else {
            None
        }
        .or_else(|| crate::font_metrics::office_decoration_metrics(name, bold));
        self.decoration.borrow_mut().insert(key, v);
        v
    }

    /// What Microsoft Excel's row height follows (`font_metrics::WinRowMetrics`) in the file of the
    /// installed typeface `name`; `None` when it is not installed (a stand-in's file would give the stand-in's rows) or its file
    /// cannot be read.
    pub fn win_row_metrics(&self, name: &str) -> Option<std::rc::Rc<crate::font_metrics::WinRowMetrics>> {
        self.win_row_metrics_styled(name, false, false)
    }

    /// `font_metrics::WinRowMetrics` in the installed font file of typeface `name` for the requested `(bold, italic)` style;
    /// `None` when the typeface is not installed or its font file cannot be read.
    /// A Word document's Office typeface a Mac lacks itself (`mac_word_lacks_itself`), measured here by a stand-in of another design, takes the table of the typefaces
    /// Office ships (`office_font_face_or_regular`), as `decoration_metrics` does: Word for Mac draws it with its own copy (#400 (4): Century at 11 pt is 13.2 pt a line in
    /// Word for Mac, (2019 + 442) / 2048 em of Century's file; Times New Roman's file, which stands in for it here, gives 12.66).
    pub fn win_row_metrics_styled(&self, name: &str, bold: bool, italic: bool) -> Option<std::rc::Rc<crate::font_metrics::WinRowMetrics>> {
        let key = (name.to_string(), bold, italic);
        if let Some(m) = self.row_metrics.borrow().get(&key) {
            return m.clone();
        }
        let m = (|| {
            if self.mac_word_lacks_itself(name) {
                if let Some(own_copy) = self.office_font_face_or_regular(name, bold, italic) {
                    return Some(own_copy);
                }
            }
            if !self.has_typeface_itself(name) {
                return None;
            }
            let font = self.font(&TextStyle { font: Some(name.into()), bold, italic, ..TextStyle::default() });
            let id = self.text_system.resolve_font(&font);
            let (data, index) = self.text_system.font_tables(id, &METRIC_TABLES)?;
            crate::font_metrics::font_file_win_row_metrics(&data, index).map(std::rc::Rc::new)
        })();
        self.row_metrics.borrow_mut().insert(key, m.clone());
        m
    }

    /// The metrics whose average character width (`WinRowMetrics::half_avg_char_width_em`) is that of the typeface `name`: its own file's, or where the PC lacks it the table of the
    /// typefaces Office ships, or else those of the one that stands in for it. A stand-in has the widths of the typeface's characters and another average: Liberation Serif's half
    /// is 0.274 em, Times New Roman's 0.200 (K0503: on Linux the space after a Latin letter was a third wider than Word's).
    pub fn average_width_metrics(&self, name: &str, bold: bool, italic: bool) -> Option<std::rc::Rc<crate::font_metrics::WinRowMetrics>> {
        let by_file = || self.win_row_metrics_styled(name, bold, italic);
        if self.typefaces.itself.get(name, || self.fonts.itself(name).is_some()) {
            return by_file();
        }
        self.office_font_face_or_regular(name, bold, italic).filter(|m| m.half_avg_char_width_em().is_some()).or_else(by_file)
    }

    /// The values Excel for Windows' rows of the typeface `name` follow (`font_metrics::WinRowMetrics`): the installed typeface's file (`win_row_metrics`), or else the table of the typefaces
    /// Office ships, by the one rule of `font_metrics::excel_row_metrics_by` (which GDI's text metrics take too where GDI is not there). The fit of a row (`ibis-office-xlsx`'s `row_fit`) and the
    /// printed row's factor (`file_row_factor`) ask it.
    pub fn excel_row_metrics(&self, name: &str) -> Option<std::rc::Rc<crate::font_metrics::WinRowMetrics>> {
        crate::font_metrics::excel_row_metrics_by(name, || self.fonts.itself(name.trim()).is_some(), || self.win_row_metrics(name.trim()))
    }

    /// The ink of the glyph the typeface `name` has for `c`: its lowest and highest points above the baseline (`yMin`, `yMax` of the glyph's box in the font file, in ems);
    /// `None` when the typeface's file cannot be read or has no glyph for `c`. An installed typeface's own file, else the one that stands in for it.
    pub fn glyph_ink_em(&self, name: &str, c: char) -> Option<(f32, f32)> {
        let font = self.font(&TextStyle { font: Some(name.into()), ..TextStyle::default() });
        let id = self.text_system.resolve_font(&font);
        let (data, index) = self.text_system.font_data(id)?;
        let face = ttf_parser::Face::parse(&data, index).ok()?;
        let upem = f32::from(face.units_per_em());
        let r = face.glyph_bounding_box(face.glyph_index(c)?)?;
        Some((f32::from(r.y_min) / upem, f32::from(r.y_max) / upem))
    }

    /// The outline of the glyph `font` has for `c`, in ems from the glyph's origin on the baseline (y up): the commands of its contours, its advance, and whether the typeface's file is an italic one. `None` when the typeface's
    /// file cannot be read, or has no glyph (or an outline) for `c`. The shapes of Word's text effects (a gradient fill, an outline, a reflection) are drawn from it.
    pub fn glyph_outline(&self, font: &Font, c: char) -> Option<(Vec<GlyphCommand>, f32, bool)> {
        let id = self.text_system.resolve_font(font);
        let (data, index) = self.text_system.font_data(id)?;
        let face = ttf_parser::Face::parse(&data, index).ok()?;
        let upem = f32::from(face.units_per_em());
        let glyph = face.glyph_index(c)?;
        let mut builder = GlyphPath { upem, commands: Vec::new() };
        face.outline_glyph(glyph, &mut builder)?;
        let advance = face.glyph_hor_advance(glyph).map_or(1.0, |a| f32::from(a) / upem);
        Some((builder.commands, advance, face.is_italic()))
    }

    /// The ascent, descent and line gap of `font`, in ems.
    pub fn line_metrics(&self, font: &Font) -> (f32, f32, f32) {
        if let Some(&m) = self.metrics.borrow().get(font) {
            return m;
        }
        let id = self.text_system.resolve_font(font);
        let em = px(1000.0);
        let line_gap = f32::from(self.text_system.line_gap(id, em)).max(0.0) / 1000.0;
        // The ascent and descent the Office apps take (`font_metrics`): from
        // the font's file, else those of the typeface it is (macOS's
        // YuGothic stands for 游ゴシック), else the text system's.
        let (ascent, descent) = self
            .text_system
            .font_tables(id, &METRIC_TABLES)
            .and_then(|(data, index)| crate::font_metrics::font_file_metrics(&data, index))
            .filter(|_| !STAND_INS.contains(&font.family.as_ref()))
            .or_else(|| crate::font_metrics::office_metrics(&font.family))
            .unwrap_or_else(|| (f32::from(self.text_system.ascent(id, em)).abs() / 1000.0, f32::from(self.text_system.descent(id, em)).abs() / 1000.0));
        let m = (ascent, descent, line_gap);
        if std::env::var_os("IBIS_DEBUG_METRICS").is_some() {
            eprintln!("metrics {} {:?}: {m:?}", font.family, font.weight);
        }
        self.metrics.borrow_mut().insert(font.clone(), m);
        m
    }

    /// How far to move a line of `font` at `size` down from where GPUI puts
    /// it in a line box `line` high (GPUI centres the font's height in the
    /// box) to where PowerPoint does (`rich_text::baseline`).
    pub(crate) fn baseline_shift(&self, font: &Font, size: f32, line: f32) -> f32 {
        let (a, d) = self.metrics(font);
        // GPUI's baseline: the font's height centred in the line.
        let gpui = (line - (a + d) * size) / 2.0 + a * size;
        crate::font_metrics::powerpoint_baseline(line, LINE_HEIGHT * size, a, d) - gpui
    }

    /// How much smaller to draw `font`, the font standing in for the
    /// typeface `requested` when that is not installed, so that it takes
    /// the room the typeface would: the ratio of their digits' widths. 1
    /// when the typeface is installed or its widths are not known.
    pub fn substitute_scale(&self, requested: Option<&str>, font: &Font) -> f32 {
        let Some(name) = requested else { return 1.0 };
        if self.measured(name).is_some() {
            return 1.0;
        }
        // Digit widths in ems, as Office prints them. (Calibri, 0.507, is
        // left out: its substitute drawn to its width looks smaller than it,
        // and matched its PDF worse.)
        let expected = match name {
            n if n.starts_with("ＭＳ") || n.starts_with("MS ") => if ibis_formats::EXCEL_METRICS == ibis_formats::ExcelMetrics::Windows { 0.5 } else { 0.54 }, // i18n-ok（フォント名の照合（ＭＳ で始まる名前の判定）。ファイルの中の名前。i18n-ok）
            // Noto Sans JP's digits (0.555 em, from the widths in Excel's PDF of a user's workbook).
            n if n.starts_with("Noto Sans") => 0.555,
            _ => return 1.0,
        };
        let actual = self.text_width("0", font, 100.0) / 100.0;
        if actual <= 0.0 { 1.0 } else { (expected / actual).min(1.0) }
    }

    /// `substitute_scale` for a text of Japanese characters: the ratio of
    /// the widths of the text in the typeface (ＭＳ Ｐゴシック: kanji and
    /// fullwidth signs 1 em, kana 0.86, digits 0.54, other Latin 0.55, signs
    /// and spaces about 0.4; measured on Excel's PDF of a chart of titles and
    /// category names) and in the font standing in, not of their digits (which
    /// would draw kanji at 0.76 of their size).
    pub(crate) fn substitute_scale_for(&self, requested: Option<&str>, font: &Font, sample: &str) -> f32 {
        let Some(name) = requested else { return 1.0 };
        if !(name.starts_with("ＭＳ") || name.starts_with("MS ")) || sample.is_ascii() || self.measured(name).is_some() { // i18n-ok（フォント名の照合（ＭＳ で始まる名前の判定）。i18n-ok）
            return self.substitute_scale(requested, font);
        }
        let expected: f32 = sample
            .chars()
            .map(|c| match c {
                '0'..='9' => 0.54,
                'a'..='z' | 'A'..='Z' => 0.55,
                ' ' | ',' | '.' | '/' | ':' | '-' | '(' | ')' | '%' => 0.4,
                '\u{3040}'..='\u{30ff}' => 0.86,
                '（' | '）' | '「' | '」' | '、' | '。' => 0.5,
                _ => 1.0,
            })
            .sum();
        let actual = self.text_width(sample, font, 100.0) / 100.0;
        if actual <= 0.0 { 1.0 } else { (expected / actual).clamp(0.5, 1.0) }
    }

    /// `style` for `text`, a run with no typeface of its own taking the
    /// theme's body font for its script (as PowerPoint's `+mn-lt` / `+mn-ea`).
    /// A run's style in its text body: the body's, with the run's own. A run that names no typeface takes the theme's for its text
    /// (`with_theme_font`), not the body's, which is the first run's (the ribbon shows it): PowerPoint draws such a run after a run in Arial in the
    /// theme's East Asian typeface (#400 R5: Microsoft 365 for Windows' PDF of test/fixtures/issue400-ea-fallback/t/p-theme-ea-after-latin.pptx, ＭＳ 明朝).
    /// A typeface that is the body's own stays (a box made on a worksheet is in the workbook's Normal font, and its runs name none).
    pub fn run_text_style(&self, body: &TextBody, run: &ibis_doc_model::RunStyle, text: &str) -> TextStyle {
        let mut style = body.style.with_run(run);
        let first_run_s = || body.style.font.is_some() && body.paragraphs.iter().flat_map(|p| &p.runs).next().is_some_and(|r| r.style.font == body.style.font);
        if run.font.is_none() && self.theme_fonts.is_some() && first_run_s() {
            (style.font, style.fallback_font) = (None, None);
        }
        self.with_theme_font(style, text)
    }

    pub(crate) fn with_theme_font(&self, mut style: TextStyle, text: &str) -> TextStyle {
        if style.font.is_none()
            && let Some(fonts) = &self.theme_fonts
        {
            style.font = fonts.for_text(text).map(str::to_string);
            style.fallback_font = fonts.other_for_text(text).map(str::to_string);
        }
        style
    }

    /// How far `b` pushes the text of its paragraph's first line (EMU) when its characters are `size_pt` high: the advance of the
    /// characters in the bullet's own typeface (`Bullet::font`, as PowerPoint's outline sets it in Arial), else 0.55 of the size for
    /// each character. `base` is the style of the paragraph's first run.
    pub(crate) fn bullet_advance_emu(&self, b: &ibis_doc_model::Bullet, base: &TextStyle, size_pt: f32) -> i64 {
        // A symbol typeface's bullet (Wingdings) is as wide as the typeface's own glyph at the full size (092: Wingdings 'u' is 0.986 em, so
        // the text of a 28 pt line starts 27.6 pt from the bullet's left, past the hanging indent; the stand-in character is narrower).
        if let Some((sym, code)) = b.symbol.as_ref().and_then(|s| self.own_symbol(s).map(|c| (s, c))) {
            let font = self.font(&TextStyle { font: Some(sym.font.clone()), bold: false, italic: false, ..base.clone() });
            let full = size_pt * 100.0 / sym.stand_in_percent.max(1) as f32;
            return (self.text_width(&code.to_string(), &font, full) * EMU_PER_POINT as f32) as i64;
        }
        match &b.font {
            Some(name) if b.picture.is_none() && b.auto.is_none() => {
                let font = self.font(&TextStyle { font: Some(name.clone()), bold: false, italic: false, ..base.clone() });
                (self.text_width(&b.text, &font, size_pt) * EMU_PER_POINT as f32) as i64
            }
            _ => (size_pt * 0.55 * EMU_PER_POINT as f32) as i64 * b.text.chars().count().max(1) as i64,
        }
    }

    /// Excel's and PowerPoint's East Asian text where the typeface it falls to (ＭＳ ゴシック, `font`'s family) lacks one of its ideographs: the
    /// whole of it is drawn in Microsoft JhengHei, not the characters it lacks alone (#400 R4: Microsoft 365 for Windows' PDFs of
    /// test/fixtures/issue400-ea-fallback X1 to X3 and P1 to P4, a Simplified Chinese text in a typeface the PC lacks: every character in
    /// Microsoft JhengHei, `matrix.windows.tsv`). A fallback typeface measured on Office, as `fallback_typefaces.tsv` is
    /// (docs/rule/measuredConstantsRule.md). `None` where `font` has every ideograph of `text`, or the PC lacks Microsoft JhengHei.
    pub fn whole_run_east_asian(&self, font: &Font, text: &str) -> Option<Font> {
        let lacks = self.lacks_an_ideograph(font)?;
        if !lacks(text) {
            return None;
        }
        Some(Font { family: self.whole_run_family()?, fallbacks: None, ..font.clone() })
    }

    /// The family `whole_run_east_asian` draws in (Microsoft JhengHei), where the PC has it.
    pub fn whole_run_family(&self) -> Option<SharedString> {
        self.available("Microsoft JhengHei").map(|(family, _)| family)
    }

    /// Whether a text has a CJK character `font`'s own face (not its fallbacks) lacks, asked later without `self` (a sheet's cells are laid out
    /// from their fonts alone). `None` where the PC lacks Microsoft JhengHei, so that the question is not asked for nothing.
    pub fn lacks_an_ideograph(&self, font: &Font) -> Option<std::sync::Arc<dyn Fn(&str) -> bool + Send + Sync>> {
        self.available("Microsoft JhengHei")?;
        let ts = self.text_system.clone();
        let id = ts.resolve_font(&Font { fallbacks: None, ..font.clone() });
        Some(std::sync::Arc::new(move |text: &str| text.chars().any(|c| crate::rich_text::is_cjk(c) && !c.is_ascii() && ts.advance(id, px(12.0), c).is_err())))
    }

    /// The installed font to draw `style` with.
    pub fn font(&self, style: &TextStyle) -> Font {
        let Some(name) = style.font.as_deref() else { return self.fonts.font(style) };
        let (bold, italic, kerned) = (style.bold, style.italic, kerned(style));
        let made = self.typefaces.fonts.get(name, Default::default);
        if let Some(kept) = made.borrow().iter().find(|m| (m.bold, m.italic, m.kerned) == (bold, italic, kerned) && m.fallback == style.fallback_font) {
            return kept.font.clone();
        }
        let font = self.fonts.font(style);
        made.borrow_mut().push(crate::typeface_memo::StyledFont { bold, italic, kerned, fallback: style.fallback_font.clone(), font: font.clone() });
        font
    }

    /// `Fonts::available`, looked up once for each name.
    fn available(&self, name: &str) -> Option<(SharedString, FontWeight)> {
        self.typefaces.available.get(name, || self.fonts.available(name))
    }

    /// `Fonts::measured`, looked up once for each name.
    fn measured(&self, name: &str) -> Option<(SharedString, FontWeight)> {
        self.typefaces.measured.get(name, || self.fonts.measured(name))
    }

    /// Whether Office ships the typeface `name` (`font_metrics::office_ships`), looked up once for each name.
    pub fn office_ships(&self, name: &str) -> bool {
        self.typefaces.office_ships.get(name, || crate::font_metrics::office_ships(name))
    }

    /// `typeface_lookup::word_name_stand_in`, looked up once for each name.
    pub fn word_name_stand_in(&self, name: &str) -> Option<&'static str> {
        self.typefaces.name_stand_in.get(name, || crate::typeface_lookup::word_name_stand_in(name))
    }

    /// Whether `name` is a Korean typeface of Office (`fallback_widths::korean_office_table`), looked up once for each name.
    pub fn korean_office(&self, name: &str) -> bool {
        self.typefaces.korean_office.get(name, || is_korean_office_typeface(name))
    }

    /// `fallback_widths::fallback_advance_table`, looked up once for each face.
    pub fn fallback_advance_table(&self, name: &str, bold: bool, italic: bool) -> Option<&'static crate::fallback_widths::AdvanceTable> {
        self.typefaces.fallback_advances[usize::from(bold) | usize::from(italic) << 1].get(name, || crate::fallback_widths::fallback_advance_table(name, bold, italic))
    }

    /// `font_metrics::office_font_face_or_regular`, read from the table once for each face.
    pub fn office_font_face_or_regular(&self, name: &str, bold: bool, italic: bool) -> Option<std::rc::Rc<crate::font_metrics::WinRowMetrics>> {
        self.typefaces.office_faces[usize::from(bold) | usize::from(italic) << 1].get(name, || crate::font_metrics::office_font_face_or_regular(name, bold, italic).map(std::rc::Rc::new))
    }

    /// Preferred installed East Asian fallback family (macOS, Windows, then Linux), if any.
    pub(crate) fn east_asian_fallback(&self) -> Option<&str> {
        self.fonts.east_asian_fallback.as_deref()
    }

    /// `default_east_asian_font_in`'s style of a slide: `style` with the typeface its East Asian characters are drawn in (its `font`), which a caller needs for the
    /// typeface's name (the metrics of the cell of a vertical WordArt character, `vertical_text_element`).
    pub(crate) fn default_east_asian_style(&self, style: &TextStyle) -> Option<TextStyle> {
        self.default_east_asian_style_in(style, false)
    }

    /// The font East Asian characters are drawn in when their run (`style`) has no East Asian typeface: on a slide ＭＳ ゴシック, as PowerPoint draws them (measured on its
    /// PDF: runs of `lang="en-US"` with no `ea` font), when it is installed, `None` otherwise (the system's font draws them); in a worksheet's shape (`sheet`) Excel's,
    /// ＭＳ ゴシック or ＭＳ 明朝 as the Latin typeface is (`sheet_stand_in`).
    pub(crate) fn default_east_asian_font_in(&self, style: &TextStyle, sheet: bool) -> Option<Font> {
        self.default_east_asian_style_in(style, sheet).map(|s| self.font(&s))
    }

    pub(crate) fn default_east_asian_style_in(&self, style: &TextStyle, sheet: bool) -> Option<TextStyle> {
        // The run's typefaces are East Asian by the code pages of their fonts (`is_east_asian_code_page_typeface`), not by the Japanese names alone: a slide in
        // Chinese whose theme gives SimSun (the run's `font` by its `lang`) draws its ideographs in SimSun, as PowerPoint does (GitHub #491,
        // test/fixtures/issue491/pptx-zh-CN-*), not in ＭＳ ゴシック.
        if style.font.is_none() || style.font.as_deref().is_some_and(|f| self.is_east_asian_code_page_typeface(f)) {
            return None;
        }
        if let Some(ea) = style.fallback_font.as_deref().filter(|f| self.is_east_asian_code_page_typeface(f)) {
            return Some(TextStyle { font: Some(ea.into()), fallback_font: style.font.clone(), ..style.clone() });
        }
        if style.bold
            && let Some(ea) = self.fonts.east_asian_fallback.as_deref()
        {
            return Some(TextStyle { font: Some(ea.into()), fallback_font: None, ..style.clone() });
        }
        let stand_in = match (sheet, style.font.as_deref()) {
            (true, Some(latin)) => self.sheet_stand_in(latin),
            _ => "MS Gothic", // i18n-ok（フォント名。訳さない）
        };
        self.available(stand_in)?;
        Some(TextStyle { font: Some(stand_in.into()), fallback_font: None, ..style.clone() })
    }
}

/// Whether text of `style` is kerned: above the size the file says (`kern`).
fn kerned(style: &TextStyle) -> bool {
    style.kern.0.is_some_and(|k| k > 0 && style.font_size > k)
}

/// Maps the typefaces a document asks for to installed fonts.
struct Fonts {
    installed: HashSet<String>,
    /// OpenType `name` (ID 1 / ID 16 / ID 4) and `OS/2` weight index for
    /// fonts embedded in the current document.
    embedded_index: OpenTypeIndex,
    /// Used for East Asian typefaces that are not installed.
    east_asian_fallback: Option<SharedString>,
    substitutions: HashMap<String, String>,
    /// Whether a Latin typeface that is not installed is drawn with Calibri (PowerPoint's choice; see `Fonts::family`).
    calibri_for_missing: bool,
    /// What the file says about its typefaces (`Presentation::typeface_traits`).
    traits: std::collections::BTreeMap<String, ibis_doc_model::TypefaceTraits>,
    /// A Word document's font table (typeface to `w:family`), where one is read: see `family`.
    docx_font_table: Option<std::collections::BTreeMap<String, ibis_doc_model::FontTableEntry>>,
}

/// Weight words at the end of a typeface name, such as "Poppins SemiBold"
/// or GDI sub-family names like "Segoe UI Semilight".
/// Compound weight words ("ExtraLight", "SemiLight", "SemiBold", "ExtraBold"...)
/// are listed before their shorter suffixes ("Light", "Bold") so suffix
/// stripping matches the full weight word first.
pub const WEIGHT_SUFFIXES: &[(&str, FontWeight)] = &[
    ("ExtraLight", FontWeight::EXTRA_LIGHT),
    ("Extralight", FontWeight::EXTRA_LIGHT),
    ("UltraLight", FontWeight::EXTRA_LIGHT),
    ("Ultralight", FontWeight::EXTRA_LIGHT),
    ("SemiLight", FontWeight(350.0)),
    ("Semilight", FontWeight(350.0)),
    ("DemiLight", FontWeight(350.0)),
    ("Demilight", FontWeight(350.0)),
    ("Thin", FontWeight::THIN),
    ("Light", FontWeight::LIGHT),
    ("Regular", FontWeight::NORMAL),
    ("Normal", FontWeight::NORMAL),
    ("Book", FontWeight::NORMAL),
    ("Medium", FontWeight::MEDIUM),
    ("SemiBold", FontWeight::SEMIBOLD),
    ("Semibold", FontWeight::SEMIBOLD),
    ("DemiBold", FontWeight::SEMIBOLD),
    ("Demibold", FontWeight::SEMIBOLD),
    ("ExtraBold", FontWeight::EXTRA_BOLD),
    ("Extrabold", FontWeight::EXTRA_BOLD),
    ("UltraBold", FontWeight::EXTRA_BOLD),
    ("Ultrabold", FontWeight::EXTRA_BOLD),
    ("Bold", FontWeight::BOLD),
    ("Black", FontWeight::BLACK),
    ("Heavy", FontWeight::BLACK),
    // Hiragino's weights ("Hiragino Kaku Gothic Std W8"): the faces' own OS/2 usWeightClass, W x 100 and W2 250 (macOS's /System/Library/Fonts, all 36 Hiragino
    // faces, read on the Mac 2026-12-19: `mac-k0192-probe` mac-result.md section 10). Used only when the name itself is not found (`resolve_font_with_index`).
    ("W0", FontWeight(100.0)),
    ("W1", FontWeight(200.0)),
    ("W2", FontWeight(250.0)),
    ("W3", FontWeight(300.0)),
    ("W4", FontWeight(400.0)),
    ("W5", FontWeight(500.0)),
    ("W6", FontWeight(600.0)),
    ("W7", FontWeight(700.0)),
    ("W8", FontWeight(800.0)),
    ("W9", FontWeight(900.0)),
    // Ricoh HG/HGP/HGS and other Japanese typeface weight suffixes ("HGP創英角ｺﾞｼｯｸUB", "HGPｺﾞｼｯｸE").
    ("UB", FontWeight::EXTRA_BOLD),
    ("EB", FontWeight::EXTRA_BOLD),
];

/// `font` with the typeface's standard ligatures (`liga`, `clig`) on, which `Fonts::font` turns off for the Latin text of Word and PowerPoint (#461 R5).
pub fn with_standard_ligatures(mut font: Font) -> Font {
    let features = font.features.0.iter().map(|(tag, value)| if matches!(tag.as_ref(), "liga" | "clig") { (tag.clone(), 1) } else { (tag.clone(), *value) }).collect();
    font.features = FontFeatures(Arc::new(features));
    font
}

/// A letter of the Arabic script (its blocks with their presentation forms: Arabic, Arabic Supplement, Arabic Extended-A and -B, Presentation
/// Forms-A and -B).
pub fn is_arabic_script(c: char) -> bool {
    matches!(c as u32, 0x0600..=0x06FF | 0x0750..=0x077F | 0x0870..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF)
}

/// `runs` (of `text`) with the characters of the Arabic script in runs of their own whose font has the standard ligatures on
/// (`with_standard_ligatures`): Excel and PowerPoint shape the Arabic script with them, as Word does, where their Latin text has none (their PDFs
/// of `test/fixtures/issue461/x01_bismillah_calibri.xlsx` and `p02_bismillah_calibri.pptx`: U+FDFD in Calibri is the six glyphs of Calibri's
/// `liga`, 125pt wide at 18pt, #461 R5). The runs as they are when the text has no Arabic letter.
pub fn arabic_ligature_runs(text: &str, runs: &[TextRun]) -> Vec<TextRun> {
    if !text.chars().any(is_arabic_script) {
        return runs.to_vec();
    }
    let mut out: Vec<TextRun> = Vec::with_capacity(runs.len() + 2); // limit-ok: sized by the runs already held, not by a number read from a file
    let mut at = 0;
    for run in runs {
        let end = (at + run.len).min(text.len());
        let mut piece_start = at;
        let mut piece_arabic: Option<bool> = None;
        for (i, c) in text.get(at..end).unwrap_or("").char_indices() {
            let arabic = is_arabic_script(c);
            if piece_arabic.is_some_and(|a| a != arabic) {
                out.push(arabic_piece(run, at + i - piece_start, piece_arabic == Some(true)));
                piece_start = at + i;
            }
            piece_arabic = Some(arabic);
        }
        if end > piece_start || run.len == 0 {
            out.push(arabic_piece(run, end - piece_start, piece_arabic == Some(true)));
        }
        at = end;
    }
    out
}

fn arabic_piece(run: &TextRun, len: usize, arabic: bool) -> TextRun {
    let mut piece = run.clone();
    piece.len = len;
    if arabic {
        piece.font = with_standard_ligatures(piece.font);
    }
    piece
}

/// Strip a trailing weight word from `name` (either an exact suffix in
/// `WEIGHT_SUFFIXES` or a case-insensitive weight word after `' '` or `'-'`),
/// returning the base family name and its `FontWeight`.
pub(crate) fn strip_weight_suffix(name: &str) -> Option<(&str, FontWeight)> {
    let name = name.trim();
    for &(suffix, weight) in WEIGHT_SUFFIXES {
        if let Some(stem) = name.strip_suffix(suffix) {
            let base = stem.trim_end_matches([' ', '-']);
            if !base.is_empty() {
                return Some((base, weight));
            }
        }
    }
    // Single-letter Japanese typeface weight suffixes ("HGPｺﾞｼｯｸE", "HG明朝B", "HG丸ｺﾞｼｯｸM-PRO")
    // directly after a non-ASCII character.
    for &(suffix, weight) in &[("E", FontWeight::EXTRA_BOLD), ("B", FontWeight::BOLD), ("M", FontWeight::MEDIUM), ("L", FontWeight::LIGHT)] {
        if let Some(stem) = name.strip_suffix(suffix)
            && stem.chars().last().is_some_and(|c| !c.is_ascii())
        {
            return Some((stem, weight));
        }
    }
    if let Some((stem, last_word)) = name.rsplit_once([' ', '-']) {
        let base = stem.trim_end_matches([' ', '-']);
        if !base.is_empty()
            && let Some(&(_, weight)) = WEIGHT_SUFFIXES.iter().find(|(suffix, _)| last_word.eq_ignore_ascii_case(suffix))
        {
            return Some((base, weight));
        }
    }
    // Looked up only when the name itself is not found (`resolve_font_with_index` tries the name first).
    split_face_letter(name).map(|(stem, bold)| (stem, if bold { FontWeight::BOLD } else { FontWeight::NORMAL }))
}

/// A Japanese typeface's regular and bold faces named with a hyphen and one letter after the family ("UD デジタル 教科書体 NK-R", "-B": the faces' Name ID 1, which
/// Windows and Excel give; the typographic family of Name ID 16 is the name without it): the family and whether the face is the bold one. `None` for another name.
pub(crate) fn split_face_letter(name: &str) -> Option<(&str, bool)> {
    let (stem, letter) = name.trim().rsplit_once('-')?;
    if stem.trim().is_empty() || !stem.chars().any(|c| !c.is_ascii()) {
        return None;
    }
    match letter {
        "R" => Some((stem.trim_end(), false)),
        "B" => Some((stem.trim_end(), true)),
        _ => None,
    }
}

/// Installed fonts that stand for a typeface Office has in other files,
/// whose ascent and descent are the typeface's (`font_metrics`), not their
/// own: macOS's 游ゴシック and 游明朝 (0.88 / 0.12 em against Windows' 0.985 /
/// 0.302).
const STAND_INS: &[&str] = &["YuGothic", "YuMincho"];

pub(crate) use crate::typeface_lookup::{first_installed_family, resolve_font_without_aliases, typeface_aliases};
#[cfg(test)]
pub(crate) use crate::typeface_lookup::resolve_font_with_index;

/// For the web build: the typefaces the document asks for, under the names
/// browsers know them by, for the text the bundled fonts lack (Japanese),
/// which the browser draws with its own fonts. Without them it takes its
/// default Japanese font, whose widths differ from the document's
/// (a company name on a slide of a user's private presentation, sized to
/// Hiragino, wrapped).
#[cfg(target_family = "wasm")]
fn browser_fallbacks(style: &TextStyle) -> Option<FontFallbacks> {
    let names = browser_fallback_names(style);
    (!names.is_empty()).then(|| FontFallbacks::from_fonts(names))
}

/// The typeface names for `browser_fallbacks`: first the ones the document asks
/// for (the typeface, without a weight word, and what Windows or Linux calls it
/// else), which the web build draws half-width Latin text with when the browser
/// has one installed; then an empty name (the end of that list), then the
/// browser's Japanese typefaces, which stand in for East Asian text only.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub fn browser_fallback_names(style: &TextStyle) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut east_asian = false;
    let mut mincho = false;
    let mut ea_script = "jp";
    for name in [style.font.as_deref(), style.fallback_font.as_deref()].into_iter().flatten() {
        let base = WEIGHT_SUFFIXES.iter().find_map(|(suffix, _)| name.strip_suffix(suffix)).map_or(name, str::trim_end);
        for n in [name, base] {
            if !names.iter().any(|x| x == n) {
                names.push(n.to_string());
            }
            for (_, other) in typeface_aliases().filter(|(office, _)| *office == n) {
                if !names.iter().any(|x| x == other) {
                    names.push(other.to_string());
                }
            }
        }
        east_asian |= is_east_asian_typeface(name);
        mincho |= names_mincho_typeface(name);
        if name.contains("PingFang SC") || name.contains("Microsoft YaHei") || name.contains("Noto Sans SC") || name.contains("Noto Sans CJK SC") || name.contains("DengXian") {
            ea_script = "sc";
        } else if name.contains("PingFang TC") || name.contains("Microsoft JhengHei") || name.contains("Noto Sans TC") || name.contains("Noto Sans CJK TC") {
            ea_script = "tc";
        } else if name.contains("Apple SD Gothic") || name.contains("Malgun Gothic") || name.contains("Noto Sans KR") || name.contains("Noto Sans CJK KR") {
            ea_script = "kr";
        }
    }
    if east_asian {
        names.push(String::new());
        // Close in widths to Office's East Asian typefaces, of the class & script the document asked for:
        // a mincho is never drawn in a gothic (#301), and SC/TC/KR gothic stays in its script (K0273).
        let stand_ins: &[&str] = if mincho {
            &["Hiragino Mincho ProN", "Yu Mincho", "YuMincho", "MS PMincho", "MS Mincho", "Noto Serif CJK JP", "Noto Serif JP", "IPAexMincho"]
        } else {
            match ea_script {
                "sc" => &["PingFang SC", "Microsoft YaHei", "Noto Sans CJK SC", "Noto Sans SC", "Hiragino Sans", "Yu Gothic"],
                "tc" => &["PingFang TC", "Microsoft JhengHei", "Noto Sans CJK TC", "Noto Sans TC", "Hiragino Sans", "Yu Gothic"],
                "kr" => &["Apple SD Gothic Neo", "Malgun Gothic", "Noto Sans CJK KR", "Noto Sans KR", "Hiragino Sans", "Yu Gothic"],
                _ => &["Hiragino Kaku Gothic ProN", "Hiragino Sans", "Yu Gothic", "YuGothic", "Meiryo", "Noto Sans JP"],
            }
        };
        for n in stand_ins {
            if !names.iter().any(|x| x == n) {
                names.push((*n).to_string());
            }
        }
    }
    names
}

#[cfg(not(target_family = "wasm"))]
fn browser_fallbacks(_: &TextStyle) -> Option<FontFallbacks> {
    None
}

/// The fonts a character the family lacks is taken from: for a base block of a font the browser version took the blocks of (GitHub issue #157), the blocks that came
/// after it, in the order of the blocks (the text system draws each character from the first that has it); then what `browser_fallbacks` gives.
fn chain_fallbacks(family: &str, style: &TextStyle) -> Option<FontFallbacks> {
    #[allow(unused_mut)]
    let mut names = crate::subset_fonts::chain_after(family);
    if names.is_empty() {
        return browser_fallbacks(style);
    }
    #[cfg(target_family = "wasm")]
    names.extend(browser_fallback_names(style));
    Some(FontFallbacks::from_fonts(names))
}

/// Whether a typeface's name says it is a mincho (serif) face. Only for the browser's stand-in list (`browser_fallback_names`); the same words as
/// the web text system's `names_serif_family`, so the two agree on the class.
fn names_mincho_typeface(name: &str) -> bool {
    let lower = name.to_lowercase();
    (!lower.contains("sans") && !lower.contains("gothic") && ["mincho", "serif"].iter().any(|k| lower.contains(k)))
        || ["明朝", "明體", "明体"].iter().any(|k| name.contains(k)) // i18n-ok（フォント名の判定）
}

/// Typefaces made for Japanese (or other East Asian) text.
pub fn is_east_asian_typeface(name: &str) -> bool {
    names_east_asian_typeface_as_0812(name) || EAST_ASIAN_HINTS_OF_K0273.iter().any(|h| name.contains(h))
}

/// The words of `is_east_asian_typeface` that 0.8.12 had: what a workbook and a presentation draw a typeface the PC lacks by (`Fonts::family`), as 0.8.12 drew it.
const EAST_ASIAN_HINTS_OF_0812: &[&str] = &[
    "M PLUS", "Noto Sans JP", "Noto Serif JP", "Noto Sans CJK", "Noto Serif CJK", "Yu Gothic", "YuGothic", "Yu Mincho", "YuMincho",
    "Meiryo", "Hiragino", "MS Gothic", "MS Mincho", "MS PGothic", "MS PMincho", "MS UI Gothic", "BIZ UD", "GJMincho", "Kosugi",
    "Sawarabi", "IPA", "Source Han",
];

/// The words K0273 added (the Chinese and Korean typefaces of its Markdown): not for drawing a workbook's or a presentation's typeface the PC lacks.
const EAST_ASIAN_HINTS_OF_K0273: &[&str] = &["Noto Sans SC", "Noto Sans TC", "Noto Sans KR", "PingFang", "Apple SD Gothic", "DengXian", "Microsoft YaHei", "Microsoft JhengHei", "Malgun Gothic"];

/// `is_east_asian_typeface` by the words 0.8.12 had (`EAST_ASIAN_HINTS_OF_0812`).
fn names_east_asian_typeface_as_0812(name: &str) -> bool {
    name.chars().any(|c| c as u32 >= 0x2e80) || EAST_ASIAN_HINTS_OF_0812.iter().any(|h| name.contains(h))
}

/// The tables the metrics of a font are read from (`font_metrics::font_file_*`: the units per em, the ascent and descent, the Windows rows, the underline, the code pages):
/// the text system gives a font file reduced to these (`TextSystem::font_tables`) instead of the whole file, which is 25 MB for a Japanese typeface (K0068).
const METRIC_TABLES: [[u8; 4]; 5] = [*b"head", *b"hhea", *b"OS/2", *b"post", *b"VDMX"];

/// The tables the shaping of a pair of characters is made from (`Resources::pair_kerning`, through harfrust: the glyphs and their advances, the layout tables of OpenType and the
/// Apple ones, and the variation tables), not the outlines: a Japanese typeface's file is 25 MB and the outlines are most of it.
pub const SHAPING_TABLES: [[u8; 4]; 19] = [
    *b"head", *b"hhea", *b"maxp", *b"OS/2", *b"cmap", *b"hmtx", *b"GDEF", *b"GSUB", *b"GPOS", *b"kern", *b"fvar", *b"avar", *b"HVAR", *b"MVAR", *b"morx", *b"kerx", *b"ankr", *b"feat", *b"trak",
];

/// Fonts bundled with the desktop app (`fonts/carlito/`, OFL-1.1): Carlito,
/// with Calibri's widths, stands in for it. Not in the web build, whose
/// download it would add 2.7 MB to.
#[cfg(not(target_family = "wasm"))]
const BUNDLED_FONTS: &[&[u8]] = &[
    include_bytes!("../fonts/carlito/Carlito-Regular.ttf"),
    include_bytes!("../fonts/carlito/Carlito-Bold.ttf"),
    include_bytes!("../fonts/carlito/Carlito-Italic.ttf"),
    include_bytes!("../fonts/carlito/Carlito-BoldItalic.ttf"),
];
#[cfg(target_family = "wasm")]
const BUNDLED_FONTS: &[&[u8]] = &[];
/// The family of `BUNDLED_FONTS`.
const BUNDLED_FAMILY: &str = "Carlito";

/// The fonts the user downloaded with セットアップ (`ibis_office_base::app_data::fonts_dir`), as font files each (a collection is split).
/// In the browser they are read behind the first drawing (`add_fonts_now`).
#[cfg(not(target_family = "wasm"))]
fn downloaded_fonts() -> Vec<std::borrow::Cow<'static, [u8]>> {
    ibis_office_base::app_data::downloaded_font_files().iter().flat_map(|path| fonts_of_file(path)).collect()
}

/// The fonts of one font file, as the text system takes them (a collection is split into one font file each).
///
/// A single font (`.ttf`, `.otf`) is **mapped**, not read: the text system gets the mapping as a `&'static [u8]` (`Cow::Borrowed`), so the file is in memory only as far as the
/// system reads it (a downloaded font is 26 MB; reading it into the heap, and the text system's own copy of it, were 165 MB of the app's resident memory, K0068). The mapping is
/// **never unmapped** (the fonts live as long as the app does; it is kept once for each file, so a second text system gets the same one). A file that is changed in place while
/// it is mapped would fault the reader (SIGBUS): セットアップ writes `<name>.part` and renames it over the font, which leaves the mapped (old) file as it was; nothing else
/// writes into a font file. A collection is copied into one font file each (the text system reads the first font of a collection only), and its mapping is dropped at once (the copies are what stay).
#[cfg(not(target_family = "wasm"))]
pub fn fonts_of_file(path: &std::path::Path) -> Vec<std::borrow::Cow<'static, [u8]>> {
    if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("ttc")) {
        let Ok(file) = std::fs::File::open(path) else { return Vec::new() };
        // SAFETY: as in `mapped_font_file`.
        let Ok(map) = (unsafe { memmap2::Mmap::map(&file) }) else { return Vec::new() };
        return split_collection(&map).into_iter().map(std::borrow::Cow::Owned).collect();
    }
    match mapped_font_file(path) {
        Some(mapped) => vec![std::borrow::Cow::Borrowed(mapped)],
        None => Vec::new(),
    }
}

/// The browser has no font files to map: nothing (the PDF writer takes the text system's copy, `font_data`).
#[cfg(target_family = "wasm")]
pub fn mapped_font_file(_path: &std::path::Path) -> Option<&'static [u8]> {
    None
}

/// The browser has no font files to map: nothing.
#[cfg(target_family = "wasm")]
pub fn private_patched_font(_path: &std::path::Path, _patches: &[(usize, [u8; 2])]) -> Option<Arc<dyn AsRef<[u8]> + Send + Sync>> {
    None
}

/// A font file mapped for the caller alone, with the bytes of `patches` (a position and two bytes each) changed: a private (copy on write) mapping, so only the pages the patches
/// touch are copies in memory (4 KB each), not the whole file. The mapping is released when the last holder of the returned data is dropped (the PDF writer's document, when
/// the PDF is finished). `None` when the file cannot be mapped or a patch is outside it.
#[cfg(not(target_family = "wasm"))]
pub fn private_patched_font(path: &std::path::Path, patches: &[(usize, [u8; 2])]) -> Option<Arc<dyn AsRef<[u8]> + Send + Sync>> {
    let file = std::fs::File::open(path).ok()?;
    // SAFETY: as in `mapped_font_file`; the mapping is private, so what is written here is nobody else's.
    let mut map = unsafe { memmap2::MmapOptions::new().map_copy(&file) }.ok()?;
    for (at, bytes) in patches {
        map.get_mut(*at..*at + 2)?.copy_from_slice(bytes);
    }
    Some(Arc::new(map))
}

/// The file mapped for good (once for each file as it is: the same path, size and modification time give the same mapping). The mapping is never unmapped (the app's
/// lifetime), as `fonts_of_file`'s.
#[cfg(not(target_family = "wasm"))]
pub fn mapped_font_file(path: &std::path::Path) -> Option<&'static [u8]> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    type Key = (std::path::PathBuf, u64, Option<std::time::SystemTime>);
    static MAPPED: Mutex<Option<HashMap<Key, &'static [u8]>>> = Mutex::new(None);
    let file = std::fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    let key = (path.to_path_buf(), meta.len(), meta.modified().ok());
    let mut table = MAPPED.lock().unwrap_or_else(|e| e.into_inner());
    let table = table.get_or_insert_with(HashMap::new);
    if let Some(found) = table.get(&key) {
        return Some(found);
    }
    // SAFETY: the file is read-only here and is only ever replaced by a rename (see above), never written in place.
    let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
    let leaked: &'static memmap2::Mmap = Box::leak(Box::new(map));
    let bytes: &'static [u8] = leaked;
    table.insert(key, bytes);
    Some(bytes)
}

#[cfg(target_family = "wasm")]
fn downloaded_fonts() -> Vec<std::borrow::Cow<'static, [u8]>> {
    // The browser version has none at the first drawing: it reads them from IndexedDB behind it and gives each one as it comes (`add_fonts_now`, #157).
    Vec::new()
}

/// For tests only: the fonts in the folders `IBIS_EXTRA_FONT_DIRS` names
/// (separated by `:`), e.g. the ones the real Office apps ship, so the
/// coverage tests (test/coverage/) draw with the same font files as the
/// reference and compare the drawing alone. Nothing happens without the
/// variable; the fonts are only held in memory.
#[cfg(not(target_family = "wasm"))]
fn add_extra_font_dirs(cx: &App, names: &mut HashSet<String>) {
    let Some(dirs) = std::env::var_os("IBIS_EXTRA_FONT_DIRS") else { return };
    let mut fonts = Vec::new();
    for dir in std::env::split_paths(&dirs) {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
            if matches!(ext.as_deref(), Some("ttf" | "otf" | "ttc"))
                && let Ok(data) = std::fs::read(&path)
            {
                crate::math_font::offer_font(&data);
                if ext.as_deref() == Some("ttc") {
                    // The text system reads the first font of a collection only: each is given on its own (Cambria Math is
                    // the second of Cambria's).
                    fonts.extend(split_collection(&data).into_iter().map(std::borrow::Cow::Owned));
                } else {
                    fonts.push(std::borrow::Cow::Owned(data));
                }
            }
        }
    }
    if fonts.is_empty() {
        return;
    }
    match cx.text_system().add_fonts(fonts) {
        Ok(()) => names.extend(cx.text_system().all_font_names()),
        Err(err) => log::warn!("IBIS_EXTRA_FONT_DIRS: fonts could not be loaded: {err}"),
    }
}

/// The fonts of a TrueType collection (`.ttc`) as one font file each (their tables copied).
#[cfg(not(target_family = "wasm"))]
fn split_collection(data: &[u8]) -> Vec<Vec<u8>> {
    let be32 = |at: usize| data.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let be16 = |at: usize| data.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize);
    if data.get(..4) != Some(b"ttcf") {
        return Vec::new();
    }
    let mut out = Vec::new();
    for i in 0..be32(8).unwrap_or(0) {
        let Some(font) = be32(12 + 4 * i) else { break };
        let Some(count) = be16(font + 4) else { break };
        let mut head = data.get(font..font + 12).map(<[u8]>::to_vec).unwrap_or_default();
        let mut tables: Vec<u8> = Vec::new();
        let mut records: Vec<u8> = Vec::new();
        let base = 12 + 16 * count;
        let mut ok = head.len() == 12;
        for t in 0..count {
            let at = font + 12 + 16 * t;
            let (Some(offset), Some(length), Some(tag)) = (be32(at + 8), be32(at + 12), data.get(at..at + 8)) else {
                ok = false;
                break;
            };
            let Some(body) = data.get(offset..offset + length) else {
                ok = false;
                break;
            };
            records.extend_from_slice(tag);
            records.extend_from_slice(&((base + tables.len()) as u32).to_be_bytes());
            records.extend_from_slice(&(length as u32).to_be_bytes());
            tables.extend_from_slice(body);
            tables.resize(tables.len().div_ceil(4) * 4, 0);
        }
        if ok {
            head.extend(records);
            head.extend(tables);
            out.push(head);
        }
    }
    out
}

#[cfg(target_family = "wasm")]
fn add_extra_font_dirs(_: &App, _: &mut HashSet<String>) {}

/// Names and style read from the `name` and `OS/2` tables of an OpenType /
/// TrueType font face.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OpenTypeFaceInfo {
    /// Typographic family names (Name ID 16).
    pub(crate) id16_names: Vec<String>,
    /// Font family / GDI family names (Name ID 1).
    pub(crate) id1_names: Vec<String>,
    /// Full font names (Name ID 4).
    pub(crate) id4_names: Vec<String>,
    /// `OS/2` `usWeightClass` (100..=1000, default 400); of an installed face on macOS, the weight macOS's text system gives it (`system_faces`).
    pub weight: u16,
    /// `OS/2` `fsSelection` italic or oblique flag.
    pub italic: bool,
    /// For a variable font with a weight axis: the weight its family is regular at (400 kept within the axis' range), which is not
    /// the weight of the file's default instance (`usWeightClass`; Noto Sans JP's file is its Thin).
    pub(crate) family_weight: Option<u16>,
    /// `OS/2` `usWidthClass` (5 = normal, 3 = condensed: Arial Narrow).
    pub(crate) width_class: u16,
    /// The family's names by the Windows language of the `name` table's record (`(name ID, language ID, name)`, platform 3, Name IDs 1 and 16):
    /// 新宋体 under 0x0804 and NSimSun under 0x0409 (GitHub issue #387). `typeface_name_in` reads them.
    pub(crate) family_by_language: Vec<(u16, u16, String)>,
}

#[derive(Clone, Debug)]
struct OpenTypeEntry {
    /// Candidate family names as registered by the platform's text system
    /// (Name ID 16 first, then Name ID 1).
    family_candidates: Vec<String>,
    /// `OS/2` `usWeightClass`.
    weight: u16,
    /// `OS/2` italic or oblique flag.
    italic: bool,
    /// 0 for Name ID 16 / Name ID 1, 1 for Name ID 4 (full font name).
    tier: u8,
}



/// Maps OpenType GDI family names (Name ID 1), typographic family names
/// (Name ID 16), and full names (Name ID 4) across locales to the family
/// names the platform's text system registers and the face's `OS/2` weight.
#[derive(Clone, Debug, Default)]
pub(crate) struct OpenTypeIndex {
    entries: HashMap<String, OpenTypeEntry>,
    /// A family name of a face (lower case) -> the names of the same Name ID by language (`OpenTypeFaceInfo::family_by_language`).
    languages: HashMap<String, Vec<(u16, String)>>,
    /// The family names of Name ID 1 of the Windows records (GDI's, lower case; US English's where a face has them), or of the other records of a face with none: the names Word for Mac finds
    /// a typeface by (`has_win32_family`).
    win32_families: HashSet<String>,
}

impl OpenTypeIndex {
    /// Whether a face has `name` as its family name of Name ID 1, the one Word lists and finds a typeface by (of the Windows records in US English where the face has any): Word for Mac
    /// draws "Hiragino Sans W3" (ID 1) in HiraginoSans-W3 and "Hiragino Sans" (ID 16 only) as a typeface it lacks, in YuGothic (Word 16.115.3's PDFs,
    /// `test/fixtures/k0192-mac-probe/M5-cjk-line-*`, #400).
    pub(crate) fn has_win32_family(&self, name: &str) -> bool {
        self.win32_families.contains(&name.trim().to_lowercase())
    }

    // limit-ok: sized by data already in memory (the shape's, chart's or text's own lengths), not by a number read from a file
    pub(crate) fn insert_face(&mut self, face: &OpenTypeFaceInfo) {
        let mut all_families: Vec<String> = Vec::with_capacity(face.id16_names.len() + face.id1_names.len());
        for n in face.id16_names.iter().chain(face.id1_names.iter()) {
            if !all_families.iter().any(|x| x == n) {
                all_families.push(n.clone());
            }
        }
        if all_families.is_empty() {
            return;
        }
        // (The Windows records where the face has any, of US English where it has that: a Mac record of Name ID 1 is then not the name Word finds it by, Hiragino Sans W3's is the
        // typographic family "Hiragino Sans", and nor is its Japanese record "ヒラギノ角ゴシック W3", which Word for Mac draws in YuGothic as it does "Hiragino Sans" (Word 16.115.3's
        // PDFs, 15.12 pt a line at 10.5 pt). A face with no Windows record of it is found by its other records of Name ID 1: Word for Mac draws "Apple SD Gothic Neo", whose file
        // has that name in Mac records only, in its own face and line, its PDF of `test/fixtures/k0192-mac-probe/M7-cjk-line.docx`, C25.)
        const US_ENGLISH: u16 = 0x0409;
        let windows = |english: bool| -> Vec<&String> {
            face.family_by_language.iter().filter(|(id, language, _)| *id == 1 && (!english || *language == US_ENGLISH)).map(|(_, _, n)| n).collect()
        };
        let found_by = [windows(true), windows(false), face.id1_names.iter().collect()].into_iter().find(|names| !names.is_empty()).unwrap_or_default();
        for n in found_by {
            self.win32_families.insert(n.trim().to_lowercase());
        }
        for (id, _, n) in &face.family_by_language {
            let names = self.languages.entry(n.trim().to_lowercase()).or_default();
            for (_, language, name) in face.family_by_language.iter().filter(|(i, _, _)| i == id) {
                if !names.iter().any(|(l, m)| l == language && m == name) {
                    names.push((*language, name.clone()));
                }
            }
        }
        let id16_only: Vec<String> = if face.id16_names.is_empty() {
            all_families.clone()
        } else {
            face.id16_names.clone()
        };
        let family_weight = face.family_weight.unwrap_or(face.weight);
        for name16 in &face.id16_names {
            self.insert_candidate(name16, &id16_only, family_weight, face.italic, 0);
        }
        // A face of another width than normal (Arial Narrow, usWidthClass 3) is a face of its typographic family (Arial) that no
        // weight or style asks for: the text systems cannot ask for a width, so it is asked for by the name the file gives it
        // (ID 1), which they list as a family of its own, before the typographic family.
        let by_win32_name: Vec<String> = face.id1_names.iter().chain(all_families.iter()).fold(Vec::new(), |mut v, n| {
            if !v.contains(n) {
                v.push(n.clone());
            }
            v
        });
        for name1 in &face.id1_names {
            let candidates = if face.width_class != 5 && (1..=9).contains(&face.width_class) { &by_win32_name } else { &all_families };
            self.insert_candidate(name1, candidates, family_weight, face.italic, 0);
        }
        for name4 in &face.id4_names {
            self.insert_candidate(name4, &all_families, face.weight, face.italic, 1);
        }
    }

    pub(crate) fn insert_explicit(&mut self, query: &str, family: &str, weight: u16, italic: bool) {
        let query = query.trim();
        let family = family.trim();
        if query.is_empty() || family.is_empty() {
            return;
        }
        let mut cands = vec![family.to_string()];
        if !query.eq_ignore_ascii_case(family) {
            cands.push(query.to_string());
        }
        self.insert_candidate(query, &cands, weight, italic, 0);
    }

    fn insert_candidate(&mut self, key_name: &str, candidates: &[String], weight: u16, italic: bool, tier: u8) {
        let key = key_name.trim().to_lowercase();
        if key.is_empty() {
            return;
        }
        let new_score = (tier, italic, (i32::from(weight) - 400).abs());
        match self.entries.get_mut(&key) {
            Some(existing) => {
                for c in candidates {
                    if !existing.family_candidates.iter().any(|x| x == c) {
                        existing.family_candidates.push(c.clone());
                    }
                }
                let old_score = (existing.tier, existing.italic, (i32::from(existing.weight) - 400).abs());
                if new_score < old_score {
                    existing.weight = weight;
                    existing.italic = italic;
                    existing.tier = tier;
                }
            }
            None => {
                self.entries.insert(
                    key,
                    OpenTypeEntry {
                        family_candidates: candidates.to_vec(),
                        weight,
                        italic,
                        tier,
                    },
                );
            }
        }
    }

    fn get(&self, name: &str) -> Option<&OpenTypeEntry> {
        let key = name.trim().to_lowercase();
        self.entries.get(&key)
    }

    pub(crate) fn lookup_candidates(&self, name: &str) -> Option<(&[String], u16, bool)> {
        let entry = self.get(name)?;
        Some((&entry.family_candidates, entry.weight, entry.italic))
    }
}

fn parse_os2_table(os2: &[u8]) -> (u16, bool) {
    if os2.len() < 6 {
        return (400, false);
    }
    let raw_w = u16::from_be_bytes([os2[4], os2[5]]);
    let weight = if (1..=9).contains(&raw_w) {
        raw_w * 100
    } else if (100..=1000).contains(&raw_w) {
        raw_w
    } else {
        400
    };
    let italic = if os2.len() >= 64 {
        let fs_selection = u16::from_be_bytes([os2[62], os2[63]]);
        (fs_selection & 0x0201) != 0
    } else {
        false
    };
    (weight, italic)
}

/// The family names (Name IDs 1 and 16) of a `name` table by the Windows language of each record (platform 3, Unicode).
fn parse_family_languages(name: &[u8]) -> Vec<(u16, u16, String)> {
    if name.len() < 6 {
        return Vec::new();
    }
    let count = u16::from_be_bytes([name[2], name[3]]) as usize;
    let storage = u16::from_be_bytes([name[4], name[5]]) as usize;
    let mut out: Vec<(u16, u16, String)> = Vec::new();
    for i in 0..count.min(512) {
        let rec = 6 + i * 12;
        let Some(r) = name.get(rec..rec + 12) else { break };
        let (platform, encoding) = (u16::from_be_bytes([r[0], r[1]]), u16::from_be_bytes([r[2], r[3]]));
        let (language, name_id) = (u16::from_be_bytes([r[4], r[5]]), u16::from_be_bytes([r[6], r[7]]));
        if platform != 3 || !matches!(encoding, 1 | 10) || !matches!(name_id, 1 | 16) {
            continue;
        }
        let len = u16::from_be_bytes([r[8], r[9]]) as usize;
        let off = storage.saturating_add(u16::from_be_bytes([r[10], r[11]]) as usize);
        let Some(raw) = name.get(off..off.saturating_add(len)).filter(|raw| !raw.is_empty() && raw.len() % 2 == 0) else { continue };
        let u16s: Vec<u16> = raw.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect();
        let Ok(s) = String::from_utf16(&u16s) else { continue };
        let s = s.trim_matches('\0').trim();
        if s.is_empty() || s.contains(['\t', '\n', '\r', '\x1f', ':']) {
            continue;
        }
        if !out.iter().any(|(i, l, n)| *i == name_id && *l == language && n == s) {
            out.push((name_id, language, s.to_string()));
        }
    }
    out
}

/// The name of the installed typeface `name` (any of its family names) in the first of the Windows languages `languages` (exactly, then by the primary language,
/// the low 10 bits) its font's `name` table has (GitHub issue #387: SimSun's collection names its second face 新宋体 in Chinese and NSimSun in English, and a
/// list in one language and a document in another name the one typeface). `None` where no font file of the system names it so.
pub fn typeface_name_in(name: &str, languages: &[u16]) -> Option<String> {
    system_opentype_index().name_in(name, languages)
}

impl OpenTypeIndex {
    /// `typeface_name_in` over this index.
    fn name_in(&self, name: &str, languages: &[u16]) -> Option<String> {
        let names = self.languages.get(&name.trim().to_lowercase())?;
        languages.iter().find_map(|&want| {
            names.iter().find(|(l, _)| *l == want).or_else(|| names.iter().find(|(l, _)| l & 0x3ff == want & 0x3ff)).map(|(_, n)| n.clone())
        })
    }
}

fn parse_name_table(name: &[u8]) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut id16_names = Vec::new();
    let mut id1_names = Vec::new();
    let mut id4_names = Vec::new();
    if name.len() < 6 {
        return (id16_names, id1_names, id4_names);
    }
    let count = u16::from_be_bytes([name[2], name[3]]) as usize;
    let storage = u16::from_be_bytes([name[4], name[5]]) as usize;
    for i in 0..count.min(512) {
        let rec = 6 + i * 12;
        let Some(r) = name.get(rec..rec + 12) else { break };
        let platform = u16::from_be_bytes([r[0], r[1]]);
        let encoding = u16::from_be_bytes([r[2], r[3]]);
        let name_id = u16::from_be_bytes([r[6], r[7]]);
        if !matches!(name_id, 1 | 4 | 16) {
            continue;
        }
        let len = u16::from_be_bytes([r[8], r[9]]) as usize;
        let off = storage.saturating_add(u16::from_be_bytes([r[10], r[11]]) as usize);
        let Some(raw) = name.get(off..off.saturating_add(len)) else { continue };
        let decoded = if platform == 0 || (platform == 3 && matches!(encoding, 1 | 10)) {
            if raw.is_empty() || raw.len() % 2 != 0 {
                None
            } else {
                let u16s: Vec<u16> = raw.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect();
                String::from_utf16(&u16s).ok()
            }
        } else if platform == 1 && encoding == 0 && !raw.is_empty() && raw.is_ascii() {
            std::str::from_utf8(raw).ok().map(str::to_string)
        } else {
            None
        };
        let Some(s) = decoded else { continue };
        let s = s.trim_matches('\0').trim();
        if s.is_empty() || s.starts_with('.') {
            continue;
        }
        let target = match name_id {
            16 => &mut id16_names,
            1 => &mut id1_names,
            4 => &mut id4_names,
            _ => continue,
        };
        if !target.iter().any(|x| x == s) {
            target.push(s.to_string());
        }
    }
    (id16_names, id1_names, id4_names)
}

/// The weight a variable font's family is regular at: 400 kept within the range of the `wght` axis of its `fvar` table; `None` for a font with
/// no weight axis. The file's default instance is not it (Noto Sans JP's default is the Thin, its `usWeightClass` 100).
fn variable_family_weight(fvar: &[u8]) -> Option<u16> {
    let u16_at = |at: usize| fvar.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize);
    let fixed_at = |at: usize| fvar.get(at..at + 4).map(|b| i32::from_be_bytes([b[0], b[1], b[2], b[3]]) as f32 / 65536.0);
    let (axes_at, count, size) = (u16_at(4)?, u16_at(8)?, u16_at(10)?);
    for axis in 0..count {
        let at = axes_at + axis * size;
        if fvar.get(at..at + 4)? == b"wght" {
            let (min, max) = (fixed_at(at + 4)?, fixed_at(at + 12)?);
            return Some(400f32.clamp(min, max.max(min)).round() as u16);
        }
    }
    None
}

fn parse_opentype_faces<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Vec<OpenTypeFaceInfo> {
    parse_opentype_faces_named(reader).into_iter().map(|(face, _)| face).collect()
}

/// The PostScript name (Name ID 6) of a `name` table: the first record of it that decodes (Windows Unicode, Unicode, or Mac Roman ASCII).
fn parse_postscript_name(name: &[u8]) -> Option<String> {
    if name.len() < 6 {
        return None;
    }
    let count = u16::from_be_bytes([name[2], name[3]]) as usize;
    let storage = u16::from_be_bytes([name[4], name[5]]) as usize;
    (0..count.min(512)).find_map(|i| {
        let r = name.get(6 + i * 12..6 + i * 12 + 12)?;
        let (platform, encoding, name_id) = (u16::from_be_bytes([r[0], r[1]]), u16::from_be_bytes([r[2], r[3]]), u16::from_be_bytes([r[6], r[7]]));
        if name_id != 6 {
            return None;
        }
        let len = u16::from_be_bytes([r[8], r[9]]) as usize;
        let off = storage.saturating_add(u16::from_be_bytes([r[10], r[11]]) as usize);
        let raw = name.get(off..off.saturating_add(len)).filter(|raw| !raw.is_empty())?;
        let s = if platform == 0 || (platform == 3 && matches!(encoding, 1 | 10)) {
            let u16s: Vec<u16> = raw.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect();
            String::from_utf16(&u16s).ok()?
        } else if platform == 1 && raw.is_ascii() {
            std::str::from_utf8(raw).ok()?.to_string()
        } else {
            return None;
        };
        let s = s.trim_matches('\0').trim();
        (!s.is_empty()).then(|| s.to_string())
    })
}

/// [`parse_opentype_faces`] with each face's PostScript name (`parse_postscript_name`), which macOS's text system knows a face by (`mac_face_weight`).
// limit-ok: every size read from the font file is capped here: the faces of a collection 256, the tables 128, the name table 256 KiB, OS/2 64 bytes, fvar 16 KiB
fn parse_opentype_faces_named<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Vec<(OpenTypeFaceInfo, Option<String>)> {
    use std::io::SeekFrom;
    let mut hdr = [0u8; 12];
    if reader.seek(SeekFrom::Start(0)).is_err() || reader.read_exact(&mut hdr).is_err() {
        return Vec::new();
    }
    let offsets: Vec<u64> = if &hdr[0..4] == b"ttcf" {
        let count = u32::from_be_bytes([hdr[8], hdr[9], hdr[10], hdr[11]]) as usize;
        let count = count.min(256);
        let mut buf = vec![0u8; count * 4];
        if reader.read_exact(&mut buf).is_err() {
            return Vec::new();
        }
        buf.chunks_exact(4).map(|b| u64::from(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))).collect()
    } else if matches!(&hdr[0..4], b"\x00\x01\x00\x00" | b"OTTO" | b"true" | b"typ1") {
        vec![0]
    } else {
        return Vec::new();
    };

    let mut out = Vec::with_capacity(offsets.len());
    for font_off in offsets {
        let mut sfnt = [0u8; 12];
        if reader.seek(SeekFrom::Start(font_off)).is_err() || reader.read_exact(&mut sfnt).is_err() {
            continue;
        }
        let num_tables = (u16::from_be_bytes([sfnt[4], sfnt[5]]) as usize).min(128);
        let mut dir = vec![0u8; num_tables * 16];
        if reader.read_exact(&mut dir).is_err() {
            continue;
        }
        let mut name_span: Option<(u64, usize)> = None;
        let mut os2_span: Option<(u64, usize)> = None;
        let mut fvar_span: Option<(u64, usize)> = None;
        for rec in dir.chunks_exact(16) {
            let tag = &rec[0..4];
            let off = u64::from(u32::from_be_bytes([rec[8], rec[9], rec[10], rec[11]]));
            let len = u32::from_be_bytes([rec[12], rec[13], rec[14], rec[15]]) as usize;
            if tag == b"name" {
                name_span = Some((off, len));
            } else if tag == b"OS/2" {
                os2_span = Some((off, len));
            } else if tag == b"fvar" {
                fvar_span = Some((off, len));
            }
        }
        let Some((name_off, name_len)) = name_span else { continue };
        if name_len == 0 || name_len > 256 * 1024 {
            continue;
        }
        let mut name_buf = vec![0u8; name_len];
        if reader.seek(SeekFrom::Start(name_off)).is_err() || reader.read_exact(&mut name_buf).is_err() {
            continue;
        }
        let (id16_names, id1_names, id4_names) = parse_name_table(&name_buf);
        let family_by_language = parse_family_languages(&name_buf);
        if id16_names.is_empty() && id1_names.is_empty() {
            continue;
        }
        let mut width_class = 5u16;
        let (weight, italic) = match os2_span {
            Some((os2_off, os2_len)) if os2_len >= 6 => {
                let mut os2_buf = vec![0u8; os2_len.min(64)];
                if reader.seek(SeekFrom::Start(os2_off)).is_ok() && reader.read_exact(&mut os2_buf).is_ok() {
                    if os2_buf.len() >= 8 {
                        width_class = u16::from_be_bytes([os2_buf[6], os2_buf[7]]);
                    }
                    parse_os2_table(&os2_buf)
                } else {
                    (400, false)
                }
            }
            _ => (400, false),
        };
        let family_weight = fvar_span.filter(|&(_, len)| (44..=16 * 1024).contains(&len)).and_then(|(off, len)| {
            let mut fvar = vec![0u8; len];
            (reader.seek(SeekFrom::Start(off)).is_ok() && reader.read_exact(&mut fvar).is_ok()).then(|| variable_family_weight(&fvar)).flatten()
        });
        let postscript_name = parse_postscript_name(&name_buf);
        out.push((OpenTypeFaceInfo { id16_names, id1_names, id4_names, weight, italic, family_weight, width_class, family_by_language }, postscript_name));
    }
    out
}

pub(crate) fn parse_opentype_faces_from_slice(data: &[u8]) -> Vec<OpenTypeFaceInfo> {
    let mut cursor = std::io::Cursor::new(data);
    parse_opentype_faces(&mut cursor)
}

/// The faces of the installed font file `path` as the index keeps them. On macOS, a face's weight is the one macOS's text system gives it (`mac_face_weight`), the
/// weight GPUI picks a family's face by, where its PostScript name is one CoreText lists for the file (a variable font's named instances are not the file's faces:
/// its default keeps `usWeightClass`, and its family is asked for at `family_weight`). Hiragino Sans W3 is then 400, not its `usWeightClass` 300, which drew
/// "Hiragino Sans W3" in W2 (CoreText's 300) (#400 item 4, D).
#[cfg(not(target_family = "wasm"))]
fn system_faces(path: &std::path::Path, faces: Vec<(OpenTypeFaceInfo, Option<String>)>) -> Vec<OpenTypeFaceInfo> {
    #[cfg(target_os = "macos")]
    {
        let weights = crate::mac_face_weight::face_weights(path);
        faces
            .into_iter()
            .map(|(mut face, postscript_name)| {
                if let Some(&(_, weight)) = postscript_name.and_then(|n| weights.iter().find(|(m, _)| *m == n)) {
                    face.weight = weight;
                }
                face
            })
            .collect()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        faces.into_iter().map(|(face, _)| face).collect()
    }
}

#[cfg(not(target_family = "wasm"))]
/// A font file and what says it has not changed: its size and the time it was changed (seconds).
#[derive(Clone, Debug, PartialEq, Eq)]
struct FontFile {
    path: std::path::PathBuf,
    size: u64,
    changed: u64,
}

#[cfg(not(target_family = "wasm"))]
/// The font files (`ttf`, `otf`, `ttc`) under `dir`, in the order the folders list them.
fn font_files_in(dir: &std::path::Path, depth: usize, out: &mut Vec<FontFile>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            font_files_in(&path, depth + 1, out);
            continue;
        }
        let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
        if matches!(ext.as_deref(), Some("ttf" | "otf" | "ttc")) {
            let changed = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
            out.push(FontFile { path, size: meta.len(), changed });
        }
    }
}

/// Where the index of the system's fonts is kept between runs (K0114: reading the hundreds of font files of a machine took 60 to 80 ms in the first document of every run, which a
/// thumbnail, one process each, paid every time): `ibisOffice/font-index-1.tsv` in the user's cache folder.
#[cfg_attr(target_family = "wasm", allow(dead_code))] // Only the desktop build uses it.
fn font_index_cache_path() -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from)?;
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join("Library").join("Caches"))?;
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let base = std::env::var_os("XDG_CACHE_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".cache")))?;
    Some(base.join("ibisOffice").join("font-index-1.tsv"))
}

/// The cache's lines: `F <size> <changed> <faces> <path>`, then a line for each face: the names of Name ID 16, 1 and 4 (each kind joined by \x1f), the weight, italic, the
/// family weight and the width class, tab separated. Version 3: the weight of a face on macOS is CoreText's (`system_faces`, #400).
#[cfg_attr(target_family = "wasm", allow(dead_code))] // Only the desktop build uses it.
const CACHE_HEADER: &str = "ibis-font-index 3";

#[cfg_attr(target_family = "wasm", allow(dead_code))] // Only the desktop build uses it.
type CachedFiles = HashMap<std::path::PathBuf, (u64, u64, Vec<OpenTypeFaceInfo>)>;

#[cfg_attr(target_family = "wasm", allow(dead_code))] // Only the desktop build uses it.
// limit-ok: `count` is capped to 256 faces (the same cap as a font collection) below
fn read_font_index_cache(path: &std::path::Path) -> CachedFiles {
    let mut out = HashMap::new();
    let Ok(text) = std::fs::read_to_string(path) else { return out };
    let mut lines = text.lines();
    if lines.next() != Some(CACHE_HEADER) {
        return out;
    }
    while let Some(head) = lines.next() {
        let mut f = head.splitn(5, '\t');
        let (Some("F"), Some(size), Some(changed), Some(count), Some(file)) = (f.next(), f.next(), f.next(), f.next(), f.next()) else { return HashMap::new() };
        let (Ok(size), Ok(changed), Ok(count)) = (size.parse::<u64>(), changed.parse::<u64>(), count.parse::<usize>()) else { return HashMap::new() };
        if count > 256 {
            // A collection holds at most 256 faces (see `parse_opentype_faces`): a larger count is a damaged cache.
            return HashMap::new();
        }
        let mut faces = Vec::with_capacity(count);
        for _ in 0..count {
            let Some(line) = lines.next() else { return HashMap::new() };
            let mut g = line.split('\t');
            let names = |v: Option<&str>| v.map(|v| v.split('\x1f').filter(|n| !n.is_empty()).map(str::to_string).collect::<Vec<_>>());
            let (Some(id16_names), Some(id1_names), Some(id4_names)) = (names(g.next()), names(g.next()), names(g.next())) else { return HashMap::new() };
            let (Some(weight), Some(italic), Some(family_weight), Some(width_class)) = (g.next(), g.next(), g.next(), g.next()) else { return HashMap::new() };
            let (Ok(weight), Ok(width_class)) = (weight.parse::<u16>(), width_class.parse::<u16>()) else { return HashMap::new() };
            let family_weight = if family_weight.is_empty() { None } else { family_weight.parse::<u16>().ok() };
            let family_by_language = g.next().unwrap_or("").split('\x1f').filter_map(|entry| {
                let mut parts = entry.splitn(3, ':');
                Some((parts.next()?.parse::<u16>().ok()?, parts.next()?.parse::<u16>().ok()?, parts.next()?.to_string()))
            }).collect();
            faces.push(OpenTypeFaceInfo { id16_names, id1_names, id4_names, weight, italic: italic == "1", family_weight, width_class, family_by_language });
        }
        out.insert(std::path::PathBuf::from(file), (size, changed, faces));
    }
    out
}

#[cfg(not(target_family = "wasm"))]
fn write_font_index_cache(path: &std::path::Path, files: &[(FontFile, Vec<OpenTypeFaceInfo>)]) {
    let clean = |n: &String| !n.contains(['\t', '\n', '\r', '\x1f']);
    let mut text = String::from(CACHE_HEADER);
    text.push('\n');
    for (file, faces) in files {
        let Some(name) = file.path.to_str().filter(|n| !n.contains(['\n', '\r'])) else { continue };
        if faces.iter().any(|f| !f.id16_names.iter().chain(&f.id1_names).chain(&f.id4_names).all(clean)) {
            continue;
        }
        text.push_str(&format!("F\t{}\t{}\t{}\t{}\n", file.size, file.changed, faces.len(), name));
        for f in faces {
            text.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                f.id16_names.join("\x1f"),
                f.id1_names.join("\x1f"),
                f.id4_names.join("\x1f"),
                f.weight,
                f.italic as u8,
                f.family_weight.map_or(String::new(), |w| w.to_string()),
                f.width_class,
                f.family_by_language.iter().map(|(i, l, n)| format!("{i}:{l}:{n}")).collect::<Vec<_>>().join("\x1f")
            ));
        }
    }
    let Some(dir) = path.parent() else { return };
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    // Written beside and renamed over, so that a run reading it meanwhile never sees half of it.
    let temp = path.with_extension(format!("tmp{}", std::process::id()));
    if std::fs::write(&temp, text).is_ok() && std::fs::rename(&temp, path).is_err() {
        let _ = std::fs::remove_file(&temp);
    }
}

/// The faces of the font files under `dirs` into `index`, in the order of the files. The faces of a file that has not changed (the same path, size and time) are the cache's; the
/// others are read, on several threads (a machine has hundreds of files), and the cache is written again when anything differs.
#[cfg(not(target_family = "wasm"))]
fn scan_font_dirs_into(dirs: &[std::path::PathBuf], index: &mut OpenTypeIndex) {
    let mut files = Vec::new();
    for dir in dirs {
        font_files_in(dir, 0, &mut files);
    }
    let cache_path = font_index_cache_path();
    let mut cached = cache_path.as_deref().map(read_font_index_cache).unwrap_or_default();
    let mut faces_of: Vec<Option<Vec<OpenTypeFaceInfo>>> = files
        .iter()
        .map(|f| match cached.remove(&f.path) {
            Some((size, changed, faces)) if size == f.size && changed == f.changed => Some(faces),
            _ => None,
        })
        .collect();
    // What the cache had of files that are gone or changed makes it stale: it is written again.
    let stale = !cached.is_empty() || faces_of.iter().any(Option::is_none);
    let misses: Vec<usize> = (0..files.len()).filter(|&i| faces_of[i].is_none()).collect();
    if !misses.is_empty() {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8);
        let per_thread = misses.len().div_ceil(threads).max(1);
        let parsed: Vec<Vec<Vec<OpenTypeFaceInfo>>> = std::thread::scope(|scope| {
            let workers: Vec<_> = misses
                .chunks(per_thread)
                .map(|chunk| {
                    let files = &files;
                    scope.spawn(move || {
                        chunk
                            .iter()
                            .map(|&i| match std::fs::File::open(&files[i].path) {
                                Ok(mut file) => system_faces(&files[i].path, parse_opentype_faces_named(&mut file)),
                                Err(_) => Vec::new(),
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            workers.into_iter().map(|w| w.join().unwrap_or_default()).collect()
        });
        for (i, faces) in misses.iter().zip(parsed.into_iter().flatten()) {
            faces_of[*i] = Some(faces);
        }
    }
    let all: Vec<(FontFile, Vec<OpenTypeFaceInfo>)> = files.into_iter().zip(faces_of).map(|(f, faces)| (f, faces.unwrap_or_default())).collect();
    for (_, faces) in &all {
        for face in faces {
            index.insert_face(face);
        }
    }
    if stale && let Some(path) = cache_path {
        write_font_index_cache(&path, &all);
    }
}

#[cfg(not(target_family = "wasm"))]
fn system_font_directories() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    #[cfg(target_os = "windows")]
    {
        if let Some(root) = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("WINDIR")) {
            dirs.push(std::path::PathBuf::from(root).join("Fonts"));
        } else {
            dirs.push(std::path::PathBuf::from(r"C:\Windows\Fonts"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(std::path::PathBuf::from(local).join("Microsoft").join("Windows").join("Fonts"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        dirs.push(std::path::PathBuf::from("/System/Library/Fonts"));
        dirs.push(std::path::PathBuf::from("/System/Library/Fonts/Supplemental"));
        dirs.push(std::path::PathBuf::from("/Library/Fonts"));
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(std::path::PathBuf::from(home).join("Library").join("Fonts"));
        }
    }
    #[cfg(target_os = "linux")]
    {
        dirs.push(std::path::PathBuf::from("/usr/share/fonts"));
        dirs.push(std::path::PathBuf::from("/usr/local/share/fonts"));
        if let Some(home) = std::env::var_os("HOME") {
            let home = std::path::PathBuf::from(home);
            dirs.push(home.join(".local/share/fonts"));
            dirs.push(home.join(".fonts"));
        }
    }
    if let Some(extra) = std::env::var_os("IBIS_EXTRA_FONT_DIRS") {
        dirs.extend(std::env::split_paths(&extra));
    }
    dirs
}

static SYSTEM_OPENTYPE_INDEX: std::sync::OnceLock<OpenTypeIndex> = std::sync::OnceLock::new();

pub(crate) fn system_opentype_index() -> &'static OpenTypeIndex {
    SYSTEM_OPENTYPE_INDEX.get_or_init(|| {
        let mut index = OpenTypeIndex::default();
        for data in BUNDLED_FONTS {
            for face in parse_opentype_faces_from_slice(data) {
                index.insert_face(&face);
            }
        }
        #[cfg(not(target_family = "wasm"))]
        scan_font_dirs_into(&system_font_directories(), &mut index);
        index
    })
}



/// The kind of a Japanese typeface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JapaneseKind {
    Mincho,
    Gothic,
}

/// The Japanese typefaces that Windows and Office always have (MS Mincho and Gothic and their proportional forms, MS UI Gothic, Yu Mincho and Yu Gothic,
/// Meiryo, BIZ UD), by name (full-width letters, spaces and case do not matter; the Japanese and the English names), and their kind. A Mincho is a serif,
/// a Gothic a sans.
pub(crate) fn known_japanese_typeface(name: &str) -> Option<JapaneseKind> {
    let key: String = name
        .chars()
        .map(|c| if ('\u{ff01}'..='\u{ff5e}').contains(&c) { char::from_u32(c as u32 - 0xfee0).unwrap_or(c) } else { c })
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '_')
        .flat_map(char::to_lowercase)
        .collect();
    const MINCHO: [&str; 10] = ["ms\u{660e}\u{671d}", "msp\u{660e}\u{671d}", "msmincho", "mspmincho", "\u{6e38}\u{660e}\u{671d}", "yumincho", "bizud\u{660e}\u{671d}", "bizudmincho", "bizudp\u{660e}\u{671d}", "bizudpmincho"]; // i18n-ok（書体名の照合）
    const GOTHIC: [&str; 13] = [
        "ms\u{30b4}\u{30b7}\u{30c3}\u{30af}", "msp\u{30b4}\u{30b7}\u{30c3}\u{30af}", "msgothic", "mspgothic", "msuigothic", "\u{6e38}\u{30b4}\u{30b7}\u{30c3}\u{30af}", "yugothic", "\u{30e1}\u{30a4}\u{30ea}\u{30aa}", "meiryo", "bizud\u{30b4}\u{30b7}\u{30c3}\u{30af}", "bizudgothic", "bizudp\u{30b4}\u{30b7}\u{30c3}\u{30af}", "bizudpgothic", // i18n-ok（書体名の照合）
    ];
    // The weights and the UI form a typeface comes in (Yu Gothic Medium, Meiryo UI, Yu Mincho Demibold): after the name, only these.
    const SUFFIXES: [&str; 9] = ["", "ui", "light", "regular", "medium", "bold", "demibold", "semibold", "semilight"];
    let starts = |names: &[&str]| names.iter().any(|n| key.strip_prefix(n).is_some_and(|rest| SUFFIXES.contains(&rest)));
    if starts(&MINCHO) {
        Some(JapaneseKind::Mincho)
    } else if starts(&GOTHIC) {
        Some(JapaneseKind::Gothic)
    } else {
        None
    }
}

/// The East Asian typefaces a typeface the PC lacks gives way to, the first one installed (macOS, then Windows, then Linux).
const EAST_ASIAN_FALLBACKS: [&str; 7] = ["Hiragino Sans", "Hiragino Kaku Gothic ProN", "Yu Gothic", "Noto Sans CJK JP", "Noto Sans JP", "IPAexGothic", "IPAGothic"];

/// What a typeface the PC lacks that is drawn for Japanese text gives way to in Word, Excel and PowerPoint (`tasks/doc/m56-missing-font-standins.md`):
/// not by its name (a Mincho or a Gothic in it) but by what the file says about it (`ibis_doc_model::TypefaceTraits`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DocKind {
    Presentation,
    Document,
    Workbook,
}

/// The typeface that stands in for a missing one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JapaneseStandIn {
    YuGothic,
    MsGothic,
    MsMincho,
}

/// The stand-in of a missing typeface for Japanese text. `family`: Excel's font family (`fonts/font/family`, BIFF `bFamily`); `charset`: Word's
/// `w:charset` (128 is Shift-JIS) or PowerPoint's `a:ea/@charset` (-128).
/// - Excel: the family (1 Roman and 3 Modern: MS Mincho; none and 2 Swiss and the others: MS Gothic).
/// - Word: the font table's charset 0x80: Yu Gothic, none: MS Mincho.
/// - PowerPoint: `charset="-128"` (128 is not valid there): Yu Gothic, none: MS Gothic.
pub(crate) fn missing_japanese_stand_in(kind: DocKind, family: Option<u8>, charset: Option<i16>) -> JapaneseStandIn {
    match kind {
        DocKind::Workbook => match family {
            Some(1 | 3) => JapaneseStandIn::MsMincho,
            _ => JapaneseStandIn::MsGothic,
        },
        // Word: `word_missing_stand_ins`.
        DocKind::Document => JapaneseStandIn::MsMincho,
        DocKind::Presentation if charset == Some(-128) => JapaneseStandIn::YuGothic,
        DocKind::Presentation => JapaneseStandIn::MsGothic,
    }
}

/// The typefaces Word draws a missing typeface with (Windows Word 365 16.0.20527, `tasks/doc/requests/2026-11-15-font-fallback-word-conflict-result.md`,
/// the first appearance of the name in a new Word: a Word that has opened other documents keeps the stand-in it decided first for a name).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WordStandIn {
    Cambria,
    Calibri,
    TimesNewRoman,
    MsMincho,
    YuGothic,
    MalgunGothic,
    MicrosoftYaHei,
    PMingLiU,
    MicrosoftJhengHei,
}

/// The stand-ins of a missing typeface for Latin and for East Asian text. `entry`: the font table's entry of the name (matched ignoring case, not otherwise),
/// `None` if it has none. Not listed: a name with a Japanese character is Yu Gothic for both, else Cambria and MS Mincho. Listed: the name is not read.
/// `w:charset` 0x80 (Shift-JIS) or the Japanese bit of `w:sig` (csb0 bit 17): Yu Gothic for both; 0x81 Malgun Gothic; 0x86 Microsoft YaHei;
/// 0x88 (Big5, #400 Wave 3 W3-C): PMingLiU (`w:family` roman) or Microsoft JhengHei for both;
/// Arabic (`0xB2` / csb0 bit 6) and Hebrew (`0xB1` / csb0 bit 5): Times New Roman for Latin/RTL and MS Mincho for East Asian;
/// otherwise Cambria (`w:family` roman) or Calibri for Latin and MS Mincho for East Asian text, whatever the family, panose and pitch (`w:altName` is tried before).
pub(crate) fn word_missing_stand_ins(entry: Option<&ibis_doc_model::FontTableEntry>, name: &str) -> (WordStandIn, WordStandIn) {
    use WordStandIn::*;
    let Some(entry) = entry else {
        return if name.chars().any(|c| c as u32 >= 0x2e80) { (YuGothic, YuGothic) } else { (Cambria, MsMincho) };
    };
    match entry.charset {
        Some(0x81) => (MalgunGothic, MalgunGothic),
        Some(0x86) => (MicrosoftYaHei, MicrosoftYaHei),
        Some(0x88) => {
            let w = if entry.family == "roman" { PMingLiU } else { MicrosoftJhengHei };
            (w, w)
        }
        Some(0x80) => (YuGothic, YuGothic),
        Some(0xB1 | 0xB2) => (TimesNewRoman, MsMincho),
        _ if entry.csb0.is_some_and(|b| b & (1 << 17) != 0) => (YuGothic, YuGothic),
        _ if entry.csb0.is_some_and(|b| b & ((1 << 5) | (1 << 6)) != 0) => (TimesNewRoman, MsMincho),
        _ => (if entry.family == "roman" { Cambria } else { Calibri }, MsMincho),
    }
}

/// What Excel draws a missing typeface with, Latin and Japanese letters alike, when its font says charset 128 (Shift-JIS) and a family
/// (Windows Excel 365, `tasks/doc/requests/2026-11-14-fake-font-fallback-result.md`): Roman: MS PMincho; Swiss and Modern: MS Gothic.
pub(crate) fn workbook_charset128_stand_in(family: Option<u8>) -> Option<&'static [&'static str]> {
    const P_MINCHO: [&str; 8] = ["MS PMincho", "MS Mincho", "Hiragino Mincho ProN", "Yu Mincho", "YuMincho", "BIZ UDMincho", "Noto Serif CJK JP", "IPAexMincho"];
    match family {
        Some(1) => Some(&P_MINCHO),
        Some(2 | 3) => Some(&MS_GOTHIC_STAND_INS),
        _ => None,
    }
}

/// The Latin stand-in of Excel for a missing typeface: by the font's family (1 Roman: Times New Roman, 3 Modern: Courier New, none and 2: Arial).
pub(crate) fn workbook_latin_stand_in(family: Option<u8>) -> &'static [&'static str] {
    match family {
        Some(1) => &["Times New Roman", "Liberation Serif", "Tinos"],
        Some(3) => &["Courier New", "Liberation Mono", "Cousine"],
        _ => &["Arial", "Helvetica", "Liberation Sans"],
    }
}

/// The Japanese stand-ins in the order they are tried: the Windows typeface PowerPoint, Word and Excel draw, then what the other systems have.
const MS_GOTHIC_STAND_INS: [&str; 6] = ["MS Gothic", "Hiragino Sans", "Hiragino Kaku Gothic ProN", "Yu Gothic", "Noto Sans CJK JP", "IPAexGothic"];
/// The stand-ins for the Korean typefaces of Office (#297), in the order they are tried: a sans-serif (Malgun Gothic and the Gothic ones: its own and the system's Korean ones), a serif (Batang and
/// the Myeongjo ones). The names of the typefaces are what the files ask for (English and Korean names), the stand-ins what Windows, macOS and Linux have for Hangul.
const KOREAN_SANS_STAND_INS: &[&str] = &["Malgun Gothic", "Apple SD Gothic Neo", "Noto Sans CJK KR", "Noto Sans KR", "NanumGothic"];
const KOREAN_SERIF_STAND_INS: &[&str] = &["Batang", "AppleMyungjo", "Noto Serif CJK KR", "Noto Serif KR", "NanumMyeongjo"];

/// The stand-in typefaces for a Korean typeface of Office that the PC does not have (the typeface's name, in English or Korean, without a weight word): the lists to try in order, none for
/// any other name. Chosen before the generic stand-in, whatever the font table's `w:charset` says (a file that names the typeface and has no font table, or no charset for it, drew Hangul
/// with a stand-in that had none and left the layout's em for each syllable between glyphs that are narrower).
fn korean_stand_ins(name: &str) -> &'static [&'static [&'static str]] {
    match name.trim().to_lowercase().as_str() {
        "malgun gothic" | "맑은 고딕" | "맑은고딕" | "gulim" | "굴림" | "dotum" | "돋움" | "hcr dotum" | "함초롬돋움" => &[KOREAN_SANS_STAND_INS],
        "batang" | "바탕" | "hcr batang" | "함초롬바탕" => &[KOREAN_SERIF_STAND_INS, KOREAN_SANS_STAND_INS],
        "gungsuh" | "궁서" => &[KOREAN_SERIF_STAND_INS, KOREAN_SANS_STAND_INS],
        _ => &[],
    }
}

/// The stand-ins for the Chinese typefaces of Word (its own faces for Simplified and Traditional Chinese, which a Chinese document's theme language takes: SimSun and SimHei,
/// PMingLiU and MingLiU, #491 T05) that the PC does not have, as `korean_stand_ins` is for the Korean ones: a face of the same script, a sans-serif for a Hei / gothic face and a
/// serif (Song / Ming) first for the others, not the Japanese ＭＳ 明朝 the generic stand-in of a Word document gives (#491 T05b: a zh-CN and a zh-TW document drew their text in it).
/// What Word itself draws then is not measured (the Word at hand fetches the real faces from Office's cloud fonts), so the faces are those of the language Windows, macOS and Linux have.
const SIMPLIFIED_SANS_STAND_INS: &[&str] = &["Microsoft YaHei", "DengXian", "PingFang SC", "Noto Sans CJK SC", "Noto Sans SC"];
const SIMPLIFIED_SERIF_STAND_INS: &[&str] = &["SimSun", "NSimSun", "Songti SC", "Noto Serif CJK SC", "Noto Serif SC"];
const TRADITIONAL_SANS_STAND_INS: &[&str] = &["Microsoft JhengHei", "PingFang TC", "Noto Sans CJK TC", "Noto Sans TC"];
const TRADITIONAL_SERIF_STAND_INS: &[&str] = &["PMingLiU", "MingLiU", "Songti TC", "Noto Serif CJK TC", "Noto Serif TC"];
// (Microsoft YaHei and JhengHei are not names here: K0273's rows draw them in a Word document.)

fn chinese_stand_ins(name: &str) -> &'static [&'static [&'static str]] {
    match name.trim().to_lowercase().as_str() {
        "simhei" | "黑体" => &[SIMPLIFIED_SANS_STAND_INS, SIMPLIFIED_SERIF_STAND_INS], // i18n-ok（フォント名）
        "simsun" | "宋体" | "nsimsun" | "新宋体" | "fangsong" | "仿宋" | "kaiti" | "楷体" => &[SIMPLIFIED_SERIF_STAND_INS, SIMPLIFIED_SANS_STAND_INS], // i18n-ok（フォント名）
        "mingliu" | "細明體" | "pmingliu" | "新細明體" | "dfkai-sb" | "標楷體" => &[TRADITIONAL_SERIF_STAND_INS, TRADITIONAL_SANS_STAND_INS], // i18n-ok（フォント名）
        _ => &[],
    }
}

/// Whether `name` (as a document names a typeface, with or without a weight word) is a Korean typeface of Office whose Hangul is an em wide (`font_metrics::korean_office_advance_em`).
pub(crate) fn is_korean_office_typeface(name: &str) -> bool {
    let base = strip_weight_suffix(name).map_or(name, |(base, _)| base);
    !korean_stand_ins(base).is_empty()
}

/// The stand-ins of Word's own stand-ins (`WordStandIn`), in the order they are tried, each table through `first_installed_family` as the others are (K0275).
const WORD_CAMBRIA_STAND_INS: [&str; 2] = ["Cambria", "Times New Roman"];
const WORD_CALIBRI_STAND_INS: [&str; 3] = ["Calibri", BUNDLED_FAMILY, "Arial"];
const WORD_TIMES_NEW_ROMAN_STAND_INS: [&str; 3] = ["Times New Roman", "Liberation Serif", "Tinos"];
const WORD_MALGUN_GOTHIC_STAND_INS: [&str; 3] = ["Malgun Gothic", "Apple SD Gothic Neo", "Noto Sans CJK KR"];
const WORD_MICROSOFT_YAHEI_STAND_INS: [&str; 3] = ["Microsoft YaHei", "PingFang SC", "Noto Sans CJK SC"];
const WORD_PMINGLIU_STAND_INS: [&str; 6] = ["PMingLiU", "MingLiU", "SimSun", "MS Mincho", "Songti TC", "Noto Serif CJK TC"];
const WORD_MICROSOFT_JHENGHEI_STAND_INS: [&str; 4] = ["Microsoft JhengHei", "PingFang TC", "Noto Sans CJK TC", "PMingLiU"];

const MS_MINCHO_STAND_INS: [&str; 7] = ["MS Mincho", "Hiragino Mincho ProN", "Yu Mincho", "YuMincho", "BIZ UDMincho", "Noto Serif CJK JP", "IPAexMincho"];



/// Whether `name` is available for `presentation` (installed on the system,
/// aliased, weight-suffixed, mapped via OpenType `name` ID 1 ⇔ ID 16, or
/// embedded in `presentation.fonts`).
pub fn is_presentation_font_available(
    name: &str,
    presentation: &ibis_doc_model::Presentation,
) -> bool {
    let name = name.trim();
    if name.is_empty() {
        return true;
    }
    let name = presentation
        .font_substitutions
        .get(name)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(name);

    let matches_embedded = |candidate: &str| -> bool {
        presentation
            .fonts
            .iter()
            .any(|f| f.typeface.trim().eq_ignore_ascii_case(candidate))
    };
    if matches_embedded(name) {
        return true;
    }
    if let Some((base, _)) = strip_weight_suffix(name)
        && matches_embedded(base)
    {
        return true;
    }

    if let Ok(registered) = REGISTERED_FONTS.lock()
        && !registered.is_empty()
    {
        let mut embedded_installed = HashSet::new();
        let mut embedded_index = OpenTypeIndex::default();
        for (_, family, faces) in registered.iter() {
            embedded_installed.insert(family.clone());
            for face in faces {
                embedded_index.insert_face(face);
            }
        }
        for f in &presentation.fonts {
            embedded_installed.insert(f.typeface.clone());
        }
        if crate::typeface_lookup::resolve_font_for_missing_fonts(name, &embedded_installed, Some(&embedded_index), false).is_some() {
            return true;
        }
    }

    if let Some(sys) = system_font_names() {
        if name.eq_ignore_ascii_case(BUNDLED_FAMILY) {
            return true;
        }
        if crate::typeface_lookup::resolve_font_for_missing_fonts(name, sys, None, true).is_some() {
            return true;
        }
    }

    false
}

/// Embedded fonts already given to the text system, by a hash of their
/// data, with their family and OpenType `name`/`OS/2` metadata. The text
/// system cannot drop fonts, so each is added once per run of the app.
static REGISTERED_FONTS: std::sync::Mutex<Vec<(u64, String, Vec<OpenTypeFaceInfo>)>> = std::sync::Mutex::new(Vec::new());

fn data_hash(data: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    data.hash(&mut h);
    h.finish()
}

/// The system's fonts (and the bundled ones), listed once per run on the first use.
static SYSTEM_FONTS: std::sync::OnceLock<HashSet<String>> = std::sync::OnceLock::new();

/// The family names of the fonts of the system and the ones bundled with the app, once a
/// document has been drawn (the list is made then, not at start-up); `None` before that.
pub fn system_font_names() -> Option<&'static HashSet<String>> {
    if let Some(late) = *LATE_FONTS.read().unwrap_or_else(|e| e.into_inner()) {
        return Some(late);
    }
    SYSTEM_FONTS.get()
}

/// Lists the system's fonts now if no document has been drawn yet (the font lists read the list; before it is made they offer only a few stand-in families).
pub fn ensure_system_font_names(cx: &gpui_kit::App) {
    if SYSTEM_FONTS.get().is_none() {
        let _ = Fonts::new(cx);
    }
}

/// The font names once fonts were added while the app runs (セットアップ's download): the system's with them. Made anew (and kept for
/// the run) at each such addition, which is rare.
static LATE_FONTS: std::sync::RwLock<Option<&'static HashSet<String>>> = std::sync::RwLock::new(None);
/// How many times fonts were added while the app runs: the font list (font_list.rs) is made again when it changes.
static FONTS_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How many times fonts were added while the app runs (`add_fonts_now`).
pub fn fonts_generation() -> u64 {
    FONTS_GENERATION.load(std::sync::atomic::Ordering::Relaxed)
}

/// A text system other than the one the caches were made with is about to be used (a headless export makes its own for every file): the caches keyed by the text system's
/// address and `fonts_generation` (the shaped lines, the laid-out pages) must not take a line shaped with the earlier one. The address alone is no identity: the earlier
/// system is dropped and the next one is given the same address, so its lines carried the earlier system's font numbers (the Quick Look extension, which draws several files
/// in one process, panicked in `font_metrics` on the second file: GitHub K0068 / K0176 test, 2026-12-06).
pub fn text_system_replaced() {
    FONTS_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// Fonts downloaded while the app runs (セットアップ, the user's question of 2026-11-12: they were usable only after a restart): given to
/// the text system now, and the font names, the font list and the documents' font matching take them at once. A collection is split
/// as at start. In the browser `files` are what the page read from IndexedDB.
pub fn add_fonts_now(cx: &App, files: Vec<Vec<u8>>) -> bool {
    #[cfg(not(target_family = "wasm"))]
    let fonts: Vec<std::borrow::Cow<'static, [u8]>> = files
        .into_iter()
        .flat_map(|data| if data.get(..4) == Some(b"ttcf") { split_collection(&data) } else { vec![data] })
        .map(std::borrow::Cow::Owned)
        .collect();
    #[cfg(target_family = "wasm")]
    let fonts: Vec<std::borrow::Cow<'static, [u8]>> = files.into_iter().map(std::borrow::Cow::Owned).collect();
    if fonts.is_empty() {
        return false;
    }
    if let Err(err) = cx.text_system().add_fonts(fonts) {
        log::warn!("downloaded fonts could not be loaded: {err}");
        return false;
    }
    let mut names = system_font_names().cloned().unwrap_or_default();
    names.extend(cx.text_system().all_font_names());
    *LATE_FONTS.write().unwrap_or_else(|e| e.into_inner()) = Some(Box::leak(Box::new(names)));
    FONTS_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    true
}

impl Fonts {
    /// Make the presentation's embedded fonts available for drawing it.
    ///
    /// Fonts are only held in memory, never installed or written out. A
    /// typeface already installed is used as installed; a font whose
    /// licence forbids embedded use is not used. Installed means the
    /// typeface itself (by any of its names: `itself`), not a stand-in of
    /// another design: a PC with only Arial uses the embedded Segoe UI.
    fn add_embedded(&mut self, fonts: &[ibis_doc_model::EmbeddedFont], preload: &crate::preload::Preload, cx: &App) {
        let mut registered = REGISTERED_FONTS.lock().unwrap_or_else(|e| e.into_inner());
        let mut new_fonts = Vec::new();
        for font in fonts {
            let installed = self.itself(&font.typeface).is_some_and(|(family, _)| !registered.iter().any(|(_, f, _)| **f == *family));
            if installed {
                continue; // installed on this system
            }
            let hash = data_hash(&font.data);
            if let Some((_, family, faces)) = registered.iter().find(|(h, _, _)| *h == hash) {
                self.installed.insert(family.clone());
                for face in faces {
                    self.embedded_index.insert_face(face);
                }
                let weight = faces.first().map_or_else(
                    || strip_weight_suffix(&font.typeface).map_or(400, |(_, w)| w.0 as u16),
                    |f| f.weight,
                );
                let italic = faces.first().is_some_and(|f| f.italic);
                self.embedded_index.insert_explicit(&font.typeface, family, weight, italic);
                continue;
            }
            // Decoded on another thread since the file was read (none when
            // its licence forbids using it).
            match preload.font(font) {
                Some((family, ttf)) => {
                    let faces = parse_opentype_faces_from_slice(&ttf);
                    for face in &faces {
                        self.embedded_index.insert_face(face);
                    }
                    let weight = faces.first().map_or_else(
                        || strip_weight_suffix(&font.typeface).map_or(400, |(_, w)| w.0 as u16),
                        |f| f.weight,
                    );
                    let italic = faces.first().is_some_and(|f| f.italic);
                    self.embedded_index.insert_explicit(&font.typeface, &family, weight, italic);
                    registered.push((hash, family.clone(), faces));
                    self.installed.insert(family);
                    new_fonts.push(std::borrow::Cow::Owned(ttf));
                }
                None => log::warn!("embedded font {} could not be used", font.typeface),
            }
        }
        if !new_fonts.is_empty()
            && let Err(err) = cx.text_system().add_fonts(new_fonts)
        {
            log::warn!("embedded fonts could not be loaded: {err}");
        }
    }

    fn new(cx: &App) -> Self {
        // The system's fonts, listed once per run (it takes a while), with
        // the fonts bundled with the app; fonts embedded in documents are
        // added apart, by `add_embedded`.
        // Another text system than the first one (each scenario of the tests has its own)
        // is given the bundled fonts too: the list above is kept, they are not.
        let first = SYSTEM_FONTS.get().is_none();
        let installed = SYSTEM_FONTS
            .get_or_init(|| {
                let t = ibis_office_base::clock::debug_timing::start();
                let mut names: HashSet<String> = cx.text_system().all_font_names().into_iter().collect();
                ibis_office_base::clock::debug_timing::report("fonts: all_font_names", t);
                let t = ibis_office_base::clock::debug_timing::start();
                if !BUNDLED_FONTS.is_empty() && !names.contains(BUNDLED_FAMILY) {
                    let fonts = BUNDLED_FONTS.iter().map(|data| std::borrow::Cow::Borrowed(*data)).collect();
                    match cx.text_system().add_fonts(fonts) {
                        Ok(()) => {
                            names.insert(BUNDLED_FAMILY.to_string());
                        }
                        Err(err) => log::warn!("bundled fonts could not be loaded: {err}"),
                    }
                }
                ibis_office_base::clock::debug_timing::report("fonts: bundled add_fonts", t);
                let t = ibis_office_base::clock::debug_timing::start();
                add_extra_font_dirs(cx, &mut names);
                ibis_office_base::clock::debug_timing::report("fonts: extra dirs", t);
                let t = ibis_office_base::clock::debug_timing::start();
                let downloaded = downloaded_fonts();
                ibis_office_base::clock::debug_timing::report("fonts: downloaded", t);
                if !downloaded.is_empty() {
                    match cx.text_system().add_fonts(downloaded) {
                        Ok(()) => names.extend(cx.text_system().all_font_names()),
                        Err(err) => log::warn!("downloaded fonts could not be loaded: {err}"),
                    }
                }
                names
            })
            .clone();
        // Fonts downloaded while the app runs are known to the documents opened after.
        let installed = system_font_names().cloned().unwrap_or(installed);
        // Listing the fonts takes a while: once for each live text system of the platform (the app has one, which the headless app that draws the
        // clipboard's picture shares; `Weak` avoids address-reuse false hits when short-lived test `App`s are dropped).
        static CHECKED_SYSTEMS: std::sync::Mutex<Vec<std::sync::Weak<dyn gpui_kit::PlatformTextSystem>>> = std::sync::Mutex::new(Vec::new());
        let weak = Arc::downgrade(cx.text_system().platform_text_system());
        let new_system = {
            let mut checked = CHECKED_SYSTEMS.lock().unwrap_or_else(|e| e.into_inner());
            checked.retain(|w| w.strong_count() > 0);
            let already = checked.iter().any(|w| w.ptr_eq(&weak));
            if !already {
                checked.push(weak);
            }
            !first && !already
        };
        if new_system && !BUNDLED_FONTS.is_empty() {
            let fonts = BUNDLED_FONTS.iter().map(|data| std::borrow::Cow::Borrowed(*data)).collect();
            if let Err(err) = cx.text_system().add_fonts(fonts) {
                log::warn!("bundled fonts could not be loaded: {err}");
            }
        }
        if new_system {
            let downloaded = downloaded_fonts();
            if !downloaded.is_empty()
                && let Err(err) = cx.text_system().add_fonts(downloaded)
            {
                log::warn!("downloaded fonts could not be loaded: {err}");
            }
        }
        let east_asian_fallback = first_installed_family(&EAST_ASIAN_FALLBACKS, &installed, None, true);
        Self {
            installed,
            embedded_index: OpenTypeIndex::default(),
            east_asian_fallback,
            substitutions: HashMap::new(),
            calibri_for_missing: false,
            docx_font_table: None,
            traits: Default::default(),
        }
    }

    fn resolve<'a>(&'a self, name: &'a str) -> &'a str {
        self.substitutions.get(name).map(|s| s.as_str()).unwrap_or(name)
    }

    fn font(&self, style: &TextStyle) -> Font {
        let (family, mut weight) = match &style.font {
            Some(name) => self.family(name),
            None => (SharedString::from(".SystemUIFont"), FontWeight::NORMAL),
        };
        // The web build carries a few fonts only. A family the text system does not have makes GPUI resolve the font to its
        // fallback stack, which has none of the browser fallbacks below (`browser_fallbacks`): a docx's typefaces (Times New
        // Roman, Arial, Cambria stand in for the ones it names) were never drawn in the browser's own, and its Japanese came
        // out in the browser's default (#126). The system UI font takes them, as it does for a presentation's.
        #[cfg(target_family = "wasm")]
        let family = if family.starts_with('.') || self.installed.contains(family.as_ref()) || crate::subset_fonts::is_block_family(&family) { family } else { SharedString::from(".SystemUIFont") };
        // A typeface named for its weight ("Poppins SemiBold", "Segoe UI Semilight")
        // is its own family to PowerPoint, whose bold member is usually the same face,
        // so bold only applies to plain typefaces (or faces lighter than Semibold that are a family of that name). (A Light or Semilight face, bold, is the same face embolden by PowerPoint's PDF
        // (`2 Tr`; probed with Calibri Light, Segoe UI Light and Semilight, Yu Gothic Light), not the family's Bold: Calibri Bold is wider.)
        // ＭＳ 明朝 has no bold face of its own (Word uses the regular face, w5_mincho_bold_not_heavier_face).
        let resolved_name = style.font.as_deref().map(|n| self.resolve(n));
        let ms_mincho_standin = resolved_name.is_some_and(|n| {
            self.available(n).is_none() && matches!(n, "ＭＳ 明朝" | "MS Mincho" | "ＭＳ Ｐ明朝" | "MS PMincho" | "ＭＳ明朝" | "ＭＳＰ明朝") // i18n-ok（フォント名の判定）
        });
        // A typeface named for its weight that the text system has only as a weight of its base family ("Calibri Light", "UD デジタル 教科書体 NK-R", "M PLUS 1p
        // Medium") would take the base family's real Bold; PowerPoint embolden the named face itself (`2 Tr` in its PDFs, probed with Calibri Light, Segoe UI Light
        // and Semilight, Yu Gothic Light), so the weight stays. A family of that very name (HGPｺﾞｼｯｸM) is embolden by the platform as it is.
        let by_base_family = self.kind() == DocKind::Presentation && resolved_name.and_then(|n| self.available(n).map(|(family, _)| family.as_ref() != n)).unwrap_or(false);
        let named_weight = resolved_name.is_some_and(|n| strip_weight_suffix(n).is_some()) || weight != FontWeight::NORMAL;
        if style.bold && !ms_mincho_standin && (!named_weight || (weight < FontWeight::SEMIBOLD && !by_base_family)) {
            weight = FontWeight::BOLD;
        }
        // A proportional Japanese typeface (MS P Gothic, HGP, Meiryo UI) narrows its kana and punctuation; the
        // font standing in for it does so with proportional widths (`palt`), as the typeface's lines are.
        let proportional = style.font.as_deref().is_some_and(|n| {
            self.available(n).is_none() && (n.starts_with("ＭＳ Ｐ") || n.starts_with("MS P") || n.starts_with("HGP") || n.starts_with("Meiryo UI")) // i18n-ok（フォント名の判定（表示名ではなく、フォント名の接頭辞））
        });
        let mut features = vec![("kern".into(), u32::from(kerned(style)))];
        // PowerPoint sets no ligatures (Calibri's "ti" and "fi" are drawn as separate letters in its PDFs: 122 and 157, whose Calibri runs
        // were shaped with them here).
        features.push(("liga".into(), 0));
        features.push(("clig".into(), 0));
        if proportional {
            features.push(("palt".into(), 1));
            features.push(("pwid".into(), 1));
        }
        Font {
            weight,
            style: if style.italic { FontStyle::Italic } else { FontStyle::Normal },
            // Kerned above the size the file says (`kern`, inherited from the master: 1200 is 12 pt; text of exactly 12 pt is not kerned in
            // PowerPoint's PDFs, PTXT-00107); not kerned when it says nothing.
            features: FontFeatures(Arc::new(features)),
            fallbacks: self.with_administrative_fallback(self.with_word_east_asian_stand_in(style, chain_fallbacks(&family, style))),
            family,
            ..font(".SystemUIFont")
        }
    }

    /// A Word document's typeface the PC lacks: its East Asian stand-in (`word_east_asian_stand_in`, ＭＳ 明朝 where the family is Cambria or Calibri) first among the
    /// fonts a character the family lacks is taken from, so that its East Asian text is drawn as Word draws it (K0275 §7) and not with the text system's own fallback.
    fn with_word_east_asian_stand_in(&self, style: &TextStyle, fallbacks: Option<FontFallbacks>) -> Option<FontFallbacks> {
        let Some(east_asian) = style.font.as_deref().and_then(|name| self.word_east_asian_stand_in(name)) else {
            return fallbacks;
        };
        let mut names = vec![east_asian.to_string()];
        names.extend(fallbacks.as_ref().map(|f| f.fallback_list().to_vec()).unwrap_or_default().into_iter().filter(|n| *n != *east_asian));
        Some(FontFallbacks::from_fonts(names))
    }

    /// On macOS (#251, masanork's change; on by default since the user's decision of 2026-11-19, it was `IBIS_ADMIN_PUP_MODE=1` before): the Digital Agency's Add Character_GJMincho,
    /// when it is installed, added to the fonts a character is taken from, so that the macOS text system (`forks/gpui-pre-macos`, which gives the supplementary private-use
    /// characters to it directly where CoreText's cascade chose LastResort) draws the administrative variants. Nothing elsewhere, and nothing where the font is not there.
    #[allow(unused_variables)]
    fn with_administrative_fallback(&self, fallbacks: Option<FontFallbacks>) -> Option<FontFallbacks> {
        #[cfg(target_os = "macos")]
        {
            if let Some((family, _)) = ["Add Character_GJMincho", "追加文字行政事務標準明朝"].iter().find_map(|n| self.available(n)) { // i18n-ok（フォントのファミリー名）
                let mut names: Vec<String> = fallbacks.as_ref().map(|f| f.fallback_list().to_vec()).unwrap_or_default();
                if !names.iter().any(|n| n.as_str() == family.as_ref()) {
                    names.push(family.to_string());
                }
                return Some(FontFallbacks::from_fonts(names));
            }
        }
        fallbacks
    }

    /// The available family and weight for a typeface name, if any: the
    /// name itself, a GDI sub-family mapped by its OpenType `name` (ID 1
    /// to ID 16) and `OS/2` tables, or the name without a weight word
    /// ("Poppins SemiBold" is Poppins at 600, "Segoe UI Semilight" is
    /// Segoe UI at 350).
    fn available(&self, name: &str) -> Option<(SharedString, FontWeight)> {
        // Drawing: as 0.8.12 (the typeface's other names and `STAND_IN_TYPEFACES`), and in a Word document K0273's cross-system stand-ins of a typeface Office's
        // PC has (Segoe UI drawn in Arial on a Mac: `resolve_font_for_word`).
        let lookup = if self.kind() == DocKind::Document { crate::typeface_lookup::resolve_font_for_word } else { crate::typeface_lookup::resolve_font_with_stand_ins };
        self.found(name, lookup)
    }

    /// `available` by `with_aliases`, the lookup of the rows of the alias tables to follow (`available`: for drawing; `measured`: the measures, as 0.8.12; `itself`: the same typeface's names only).
    fn found(&self, name: &str, with_aliases: fn(&str, &HashSet<String>, Option<&OpenTypeIndex>, bool) -> Option<(SharedString, FontWeight, bool)>) -> Option<(SharedString, FontWeight)> {
        let name = self.resolve(name);
        // A typeface of another system that Word lacks: itself only, not the typeface its aliases give (`word_lacks`).
        let lookup = if self.word_lacks(name) { resolve_font_without_aliases } else { with_aliases };
        lookup(name, &self.installed, Some(&self.embedded_index), true)
            // A font downloaded since the document was opened (`add_fonts_now`).
            .or_else(|| (*LATE_FONTS.read().unwrap_or_else(|e| e.into_inner())).and_then(|late| lookup(name, late, None, true)))
            .map(|(family, weight, _)| (family, weight))
            // A typeface the browser version has the blocks of (GitHub issue #157): its base block, once it came.
            .or_else(|| crate::subset_fonts::base_family_for_typeface(name).map(|family| (SharedString::from(family), FontWeight::NORMAL)))
    }

    /// `available` for what the typeface measures (its rows, the rises of its scripts, its underline and strike, the widths kept for a typeface the PC lacks): the
    /// typeface itself by any of its names (`SAME_TYPEFACE_NAMES`: 游ゴシック is YuGothic) and the stand-ins 0.8.12 measured by (`STAND_IN_TYPEFACES`: Calibri's
    /// Carlito), not #446's metric aliases or K0273's cross-system stand-ins, whose files would give another typeface's measures (`resolve_font_for_measures`).
    fn measured(&self, name: &str) -> Option<(SharedString, FontWeight)> {
        self.found(name, crate::typeface_lookup::resolve_font_for_measures)
    }

    /// `available` by the typeface itself only (`SAME_TYPEFACE_NAMES`): whether an embedded font is already here (`add_embedded`).
    fn itself(&self, name: &str) -> Option<(SharedString, FontWeight)> {
        self.found(name, crate::typeface_lookup::resolve_same_typeface)
    }

    /// Whether the typeface `name` of a Word document is one of this Mac's own that Office does not ship: a face here has it as its family name of Name ID 1, the one Word
    /// finds a typeface by (`OpenTypeIndex::has_win32_family`: not a stand-in of another design, not the typographic family of Name ID 16), and Office does not ship it
    /// (`office_ships`).
    /// Word for Mac draws such a typeface itself, with its own advances and its own line (Word 16.115.3's PDFs of `test/fixtures/k0192-mac-probe/M5-cjk-line-*.docx`:
    /// Hiragino Mincho ProN W3, Hiragino Maru Gothic ProN W4, Hiragino Sans W3 and W6, Hiragino Kaku Gothic ProN W3 and Songti SC are drawn in their own faces), not with the typeface Windows Word draws for
    /// it (`word_drawn_typeface`, K0275 §7). Only on macOS: Windows and Linux are unchanged.
    fn mac_own_typeface(&self, name: &str) -> bool {
        cfg!(target_os = "macos")
            && self.kind() == DocKind::Document
            && !crate::font_metrics::office_ships(name)
            && (self.embedded_index.has_win32_family(name) || system_opentype_index().has_win32_family(name))
            // (And the face itself is found by that name, so that its file gives its measures: not Hiragino Kaku Gothic ProN W3, which macOS lists as no family.)
            && self.itself(name).is_some()
    }

    /// Whether `name` is a Word document's typeface that this Mac lacks itself (`itself`: by none of its names, a stand-in of another design aside), so that
    /// Word for Mac draws it by what it has of it (its own copy of an Office typeface: `Resources::decoration_metrics`) or by the font table (`docx_alt_over_stand_in`),
    /// not by the stand-in that draws it here. Only on macOS (#400): Windows and Linux are unchanged.
    fn mac_word_lacks_itself(&self, name: &str) -> bool {
        cfg!(target_os = "macos") && self.kind() == DocKind::Document && self.itself(name).is_none()
    }

    /// The font table's altNames Word for Mac takes for a document's typeface the Mac lacks itself (`mac_word_lacks_itself`; empty for any other): its entry's, else, for
    /// the name a run is set in from a list (`ibis_doc_model::flow::typeface_before_comma`), the entry of the whole list, which Word for Mac takes for it (#400 item 1:
    /// `"Zq400A Face 02", sans-serif` with the altName Cambria has Cambria's line, 24.84 pt at 11 pt and 1.15 lines with 10 pt after, as the plain name has). The one
    /// place the layout (`alt_typeface`) and the drawing (`family`) read them from on a Mac.
    fn mac_word_alt_names(&self, name: &str) -> &[String] {
        if self.mac_word_lacks_itself(name) { self.mac_alt_names_in_table(name) } else { &[] }
    }

    /// `mac_word_alt_names` of a typeface known to be one the Mac lacks itself.
    fn mac_alt_names_in_table(&self, name: &str) -> &[String] {
        let list_entry = || {
            let table = self.docx_font_table.as_ref()?;
            table.iter().find(|(list, _)| list.contains(',') && ibis_doc_model::flow::typeface_before_comma(list) == name.trim()).map(|(_, entry)| entry)
        };
        self.docx_entry(name).or_else(list_entry).map_or(&[], |entry| entry.alt_names.as_slice())
    }

    fn kind(&self) -> DocKind {
        if self.docx_font_table.is_some() {
            DocKind::Document
        } else if self.calibri_for_missing {
            DocKind::Presentation
        } else {
            DocKind::Workbook
        }
    }

    /// The font table's entry of `name` (a Word file): the name matched ignoring case, not otherwise (Word 365 matches `zzqx foo` to `Zzqx Foo`, not a
    /// full-width or double space).
    fn docx_entry(&self, name: &str) -> Option<&ibis_doc_model::FontTableEntry> {
        let table = self.docx_font_table.as_ref()?;
        table.get(name).or_else(|| {
            let lower = name.to_lowercase();
            table.iter().find(|(k, _)| k.to_lowercase() == lower).map(|(_, e)| e)
        })
    }

    /// Resolve the first installed typeface from a candidate table via the single
    /// two-pass lookup (`typeface_lookup::first_installed_family`).
    fn first_installed(&self, names: &[&str]) -> Option<SharedString> {
        first_installed_family(names, &self.installed, Some(&self.embedded_index), true)
    }

    /// The installed typeface for a Word stand-in (`word_missing_stand_ins`), `None` if none of its candidates is installed.
    fn word_stand_in_family(&self, which: WordStandIn) -> Option<SharedString> {
        match which {
            WordStandIn::Cambria => self.first_installed(&WORD_CAMBRIA_STAND_INS),
            WordStandIn::Calibri => self.first_installed(&WORD_CALIBRI_STAND_INS),
            WordStandIn::TimesNewRoman => self.first_installed(&WORD_TIMES_NEW_ROMAN_STAND_INS),
            WordStandIn::MsMincho => self.first_installed(&MS_MINCHO_STAND_INS),
            WordStandIn::YuGothic => self.east_asian_fallback.clone(),
            WordStandIn::MalgunGothic => self.first_installed(&WORD_MALGUN_GOTHIC_STAND_INS).or_else(|| self.east_asian_fallback.clone()),
            WordStandIn::MicrosoftYaHei => self.first_installed(&WORD_MICROSOFT_YAHEI_STAND_INS).or_else(|| self.east_asian_fallback.clone()),
            WordStandIn::PMingLiU => self.first_installed(&WORD_PMINGLIU_STAND_INS).or_else(|| self.east_asian_fallback.clone()),
            WordStandIn::MicrosoftJhengHei => self.first_installed(&WORD_MICROSOFT_JHENGHEI_STAND_INS).or_else(|| self.east_asian_fallback.clone()),
        }
    }

    /// The installed typeface that stands in for a typeface that every Windows or Office has, drawn here where it is not installed (#248): one of its own kind,
    /// a Mincho for a Mincho and a Gothic for a Gothic. Word on Windows has these typefaces, so `word_missing_stand_ins` (what it draws a typeface it lacks with,
    /// whatever the font table's charset says) is not its rule for them.
    fn known_japanese_stand_in(&self, name: &str) -> Option<SharedString> {
        match known_japanese_typeface(name)? {
            JapaneseKind::Mincho => self.first_installed(&MS_MINCHO_STAND_INS),
            JapaneseKind::Gothic => self.first_installed(&MS_GOTHIC_STAND_INS),
        }
    }

    /// The installed typeface that stands in for the missing typeface `name` of a Word file, by `word_missing_stand_ins`: the Latin one, which the family
    /// of the font is; the East Asian one, where it is another, comes first among the fonts a character the family lacks is taken from (`word_east_asian_stand_in`).
    /// Word on Japanese Windows draws "永" of a typeface it lacks with ＭＳ 明朝 and "A" with Cambria, whatever words its name has (K0275 §7: Hiragino Sans,
    /// Hiragino Mincho ProN, YuGothic, YuMincho, Foo Gothic X and Foo Mincho X alike, the typeface named in the East Asian slot, the Latin one or both).
    /// `None` for Cambria and Calibri, which the Latin arm of `family` finds.
    fn word_stand_in(&self, name: &str) -> Option<SharedString> {
        if let Some(found) = self.word_known_japanese_stand_in(name) {
            return Some(found);
        }
        let (latin, _) = word_missing_stand_ins(self.docx_entry(name), name);
        if matches!(latin, WordStandIn::Cambria | WordStandIn::Calibri) {
            return None;
        }
        self.word_stand_in_family(latin)
    }

    /// `known_japanese_stand_in` for a typeface a Word document names: only by the names Windows has it under. macOS spells 游ゴシック and 游明朝 "YuGothic" and
    /// "YuMincho" (the rows of `typeface_aliases()`), which Windows does not have: Word draws them as any typeface it lacks (K0275 §7, T14).
    fn word_known_japanese_stand_in(&self, name: &str) -> Option<SharedString> {
        let lower = name.trim().to_lowercase();
        if lower.starts_with("yugothic") || lower.starts_with("yumincho") { // typeface-ok: the name as the document spells it (macOS' spelling, which Windows lacks; K0275 §7)
            return None;
        }
        self.known_japanese_stand_in(name)
    }

    /// The East Asian stand-in of a typeface a Word document names that the PC lacks, where it is not the Latin one the font's family is (`word_stand_in`): ＭＳ 明朝
    /// (or the next of its table installed) for a typeface the font table lists without a CJK charset or does not list (K0275 §7). `None` for a typeface found itself, by
    /// a `w:altName`, as a Korean typeface of Office or as one of Windows' Japanese typefaces, which are drawn whole by what `family` gives.
    fn word_east_asian_stand_in(&self, name: &str) -> Option<SharedString> {
        if self.kind() != DocKind::Document {
            return None;
        }
        let name = self.resolve(name);
        if self.available(name).is_some() {
            return None;
        }
        let entry = self.docx_entry(name);
        if !crate::font_metrics::office_cloud_font(name) && entry.is_some_and(|e| e.alt_names.iter().any(|alt| self.available(alt).is_some())) {
            return None;
        }
        let base = strip_weight_suffix(name).map_or(name, |(base, _)| base);
        if !self.language_stand_ins(base).is_empty() || self.word_known_japanese_stand_in(name).is_some() {
            return None;
        }
        let (latin, east_asian) = word_missing_stand_ins(entry, name);
        if latin == east_asian {
            return None;
        }
        self.word_stand_in_family(east_asian)
    }

    /// Whether `name`, a typeface a Word document names, is one of another system that Word's PC (Windows with Office) does not have and that `typeface_aliases()`
    /// gives a Japanese typeface to stand in for (Hiragino Sans, Noto Sans CJK JP; ヒラギノ角ゴシック by way of Hiragino Sans). Word draws such a typeface by its font
    /// table (`word_missing_stand_ins`), not with Yu Gothic: on Japanese Windows, Hiragino Sans and Hiragino Sans W3 without an entry are ＭＳ 明朝 and Cambria
    /// (K0275 §7, T14). The rows stay for the places no document speaks for (K0275 T04) and for the other formats.
    fn word_lacks(&self, name: &str) -> bool {
        if self.kind() != DocKind::Document {
            return false;
        }
        let base = strip_weight_suffix(name).map_or(name, |(base, _)| base).trim();
        known_japanese_typeface(base).is_none() && typeface_aliases().any(|(asked, other)| asked.eq_ignore_ascii_case(base) && EAST_ASIAN_FALLBACKS.contains(other))
    }

    /// Whether a Word document's typeface is one Word's PC (Windows with Office) does not have: Apple's, whatever this PC has; another of `word_lacks` that this PC lacks too.
    /// Not one the font table gives other names for (`w:altName`: Word may have one of them).
    fn word_lacks_on_windows(&self, name: &str) -> bool {
        if self.kind() != DocKind::Document {
            return false;
        }
        // (Asked for every character a document lays out: the name is looked at before the font table, with no string made.)
        let name = name.trim();
        let begins = |prefix: &str| name.get(..prefix.len()).is_some_and(|head| head.eq_ignore_ascii_case(prefix));
        // Apple's typefaces (ヒラギノ, Hiragino Sans, Hiragino Mincho ProN ...) and macOS' spelling of 游ゴシック and 游明朝 are never on Windows; another typeface `word_lacks`
        // names (Noto Sans CJK JP ...) may be, and is Word's where this PC has it.
        let lacks = begins("hiragino") || begins("\u{30d2}\u{30e9}\u{30ae}\u{30ce}") || begins("yugothic") || begins("yumincho") // typeface-ok: the names as documents spell them (K0275 §7)
            || (self.word_lacks(name) && self.available(name).is_none());
        lacks && !self.docx_entry(name).is_some_and(|e| !e.alt_names.is_empty())
    }

    /// The Windows name of the typeface Word on Japanese Windows draws a character of the typeface `name` with (`east_asian`: a character of the East Asian slot) where Word's PC
    /// lacks it (`word_lacks_on_windows`) or this PC lacks it with no installed `w:altName` / name stand-in (#400 Wave 3 W3-C), by the font table (`word_missing_stand_ins`):
    /// ＭＳ 明朝 and Cambria (no entry) or Calibri, 游ゴシック for both (charset 0x80), Microsoft JhengHei / PMingLiU (charset 0x88), Times New Roman (Arabic/Hebrew).
    /// Word's line and advances are of that typeface (`tasks/doc/requests/2026-12-16-K0275-line-height.md`: 10.5 pt Hiragino Sans, Hiragino Mincho ProN and YuGothic alike, 13.6 pt
    /// a line of Japanese and 12.3 of Latin text without an entry, 17.6 with charset 0x80), whether or not this PC has the typeface. `None` for a typeface Word has.
    fn word_drawn_typeface(&self, name: &str, east_asian: bool) -> Option<&'static str> {
        // (Word for Mac has a Mac's own typeface: its line and advances are its own, `mac_own_typeface`.)
        if self.mac_own_typeface(name) {
            return None;
        }
        // Missing fonts with no `w:altName` take the stand-in typeface (`word_missing_stand_ins`) for Word's line
        // metrics (`lead_em` 1.3x East Asian pitch on Big5 `wc01`/`wc02` and `external_leading` on Times New Roman
        // Arabic/Hebrew `2ece4b6c84`), while skipping fonts that declare an `altName` (matching `word_lacks_on_windows`,
        // e.g. Korean CloudFont `altName` in `0b5f1f7cad`, #400 Wave 3 W3-C).
        let missing_stand_in = self.kind() == DocKind::Document
            && self.available(name).is_none()
            && !crate::font_metrics::office_ships(name)
            && !self.docx_entry(name).is_some_and(|e| !e.alt_names.is_empty())
            && {
                let base = strip_weight_suffix(name).map_or(name, |(base, _)| base);
                self.language_stand_ins(base).is_empty() && self.word_known_japanese_stand_in(name).is_none()
            }
            && crate::typeface_lookup::word_name_stand_in(name).is_none();
        if !self.word_lacks_on_windows(name) && !missing_stand_in {
            return None;
        }
        let (latin, east) = word_missing_stand_ins(self.docx_entry(name), name);
        Some(match if east_asian { east } else { latin } {
            WordStandIn::Cambria => "Cambria",
            WordStandIn::Calibri => "Calibri",
            WordStandIn::TimesNewRoman => "Times New Roman",
            WordStandIn::MsMincho => "ＭＳ 明朝", // i18n-ok（フォント名）
            WordStandIn::YuGothic => "游ゴシック", // i18n-ok（フォント名）
            WordStandIn::MalgunGothic => "Malgun Gothic",
            WordStandIn::MicrosoftYaHei => "Microsoft YaHei",
            WordStandIn::PMingLiU => {
                if self.available("PMingLiU").is_some() {
                    "PMingLiU"
                } else if self.available("SimSun").is_some() {
                    "SimSun"
                } else {
                    "ＭＳ 明朝" // i18n-ok（フォント名）
                }
            }
            WordStandIn::MicrosoftJhengHei => "Microsoft JhengHei",
        })
    }

    /// The installed typeface that stands in for the missing East Asian typeface `name`, by `missing_japanese_stand_in`.
    fn japanese_stand_in_family(&self, name: &str) -> Option<SharedString> {
        if self.kind() == DocKind::Document {
            return self.word_stand_in(name);
        }
        let (family, charset) = self.traits.get(name).map_or((None, None), |t| (t.family, t.charset));
        if self.kind() == DocKind::Workbook
            && charset == Some(128)
            && let Some(names) = workbook_charset128_stand_in(family)
            && let Some(found) = self.first_installed(names)
        {
            return Some(found);
        }
        match missing_japanese_stand_in(self.kind(), family, charset) {
            JapaneseStandIn::YuGothic => self.east_asian_fallback.clone(),
            JapaneseStandIn::MsGothic => self.first_installed(&MS_GOTHIC_STAND_INS),
            JapaneseStandIn::MsMincho => self.first_installed(&MS_MINCHO_STAND_INS),
        }
    }

    /// The stand-ins of a typeface of Office for one language that the PC lacks, by its name without a weight word: the Korean ones (`korean_stand_ins`, every kind of
    /// file, #297) and, in a Word document, the Chinese ones (`chinese_stand_ins`, #491 T05b). Empty for any other name.
    fn language_stand_ins(&self, base: &str) -> &'static [&'static [&'static str]] {
        match korean_stand_ins(base) {
            [] if self.kind() == DocKind::Document => chinese_stand_ins(base),
            korean => korean,
        }
    }

    /// The family and weight to draw a typeface with, falling back to a
    /// system font.
    fn family(&self, name: &str) -> (SharedString, FontWeight) {
        let name = self.resolve(name);
        // Word for Mac draws a typeface the Mac lacks itself and Office does not ship in the font table's altName the Mac has (`mac_word_alt_names`), before a stand-in of another design
        // (`available`, and `word_name_stand_in`, which comes after the altName: Liberation Serif and Liberation Sans in Times New Roman and Arial). Word for Mac 16.115.3's PDF (2026-12-20, #400 item 3,
        // `tasks/doc/test-design/issue-400-D.md` section 4): Caladea, Tinos, Arimo, Liberation Mono and Cousine with the altName Georgia were all Georgia; Arial with it, Arial.
        if !crate::font_metrics::office_ships(name)
            && let Some(found) = self.mac_word_alt_names(name).iter().find_map(|alt| self.available(alt))
        {
            return found;
        }
        // Word for Mac draws Courier and New York in Courier New and Times New Roman though macOS has them (`word_name_stand_in_over_installed`).
        if crate::typeface_lookup::word_name_stand_in_over_installed()
            && self.kind() == DocKind::Document
            && let Some(found) = crate::typeface_lookup::word_name_stand_in(name).and_then(|drawn| self.available(drawn))
        {
            return found;
        }
        if let Some(found) = self.available(name) {
            // A presentation's typeface named for a weight its family has no face of ("Calibri Black": Calibri has Light, Regular and Bold) is the family's regular face, as
            // a typeface the PC lacks is (PowerPoint's PDF of `test/fixtures/issue461/p01_missing_face_weight_word.pptx` has Calibri for it, not Calibri-Bold: #461 R7). A face of
            // that very name (Calibri Light, Arial Black) is itself.
            if self.kind() == DocKind::Presentation
                && found.1 != FontWeight::NORMAL
                && strip_weight_suffix(name).is_some_and(|(base, _)| found.0.as_ref().eq_ignore_ascii_case(base.trim()))
                && !self.installed.contains(name) // typeface-ok: the name as the document spells it, a face of that very name; its names in other languages go through `system_opentype_index().lookup_candidates` below (#461 R7)
                && self.embedded_index.lookup_candidates(name).is_none()
                && system_opentype_index().lookup_candidates(name).is_none()
            {
                return (found.0, FontWeight::NORMAL);
            }
            return found;
        }
        // A Word file's font table names other typefaces for this one (`w:altName`, ECMA-376 Part 1 §17.8.3.2): the first installed one,
        // except for Office 365 cloud fonts (`office_cloud_font`, e.g. Aptos / Aptos Display with `altName="Arial"`, #400 Wave 3 W3-A).
        if !crate::font_metrics::office_cloud_font(name)
            && let Some(entry) = self.docx_entry(name)
            && let Some(found) = entry.alt_names.iter().find_map(|alt| self.available(alt))
        {
            return found;
        }
        // Then the typeface Word draws for this name (`word_name_stand_in`: Myriad Pro in Segoe UI, Geneva in Arial), where the PC has it.
        if self.kind() == DocKind::Document
            && let Some(found) = crate::typeface_lookup::word_name_stand_in(name).and_then(|drawn| self.available(drawn))
        {
            return found;
        }
        let (base, weight) = strip_weight_suffix(name).unwrap_or((name, FontWeight::NORMAL));
        // A Korean typeface of Office that the PC lacks (Malgun Gothic, Gulim, Dotum, Batang, Gungsuh, HCR Dotum and HCR Batang, by their English and Korean names) is drawn with the system's
        // Korean one for all its text (Hangul, digits and Latin letters), before the generic stand-in (#297). Installed and embedded faces and the file's own alternate names came first.
        // A Chinese typeface of Word the PC lacks likewise with a face of its script (`chinese_stand_ins`, #491 T05b).
        if let Some(found) = self.language_stand_ins(base).iter().find_map(|names| self.first_installed(names)) {
            return (found, weight);
        }
        // No Korean face on the PC either: the East Asian fallback, not a Latin-only face (Arial, Calibri) the generic stand-in below would take for a name its font table says nothing about (#297 R3).
        if !self.language_stand_ins(base).is_empty()
            && let Some(fallback) = self.east_asian_fallback.clone()
        {
            return (fallback, weight);
        }
        // A typeface the PC lacks that is East Asian gives way to the stand-in Word, Excel or PowerPoint draws for it, by what the file says about
        // the typeface, not by its name (`missing_japanese_stand_in`). Found by any of its names: a Japanese PC lists MS Mincho and Yu Gothic by
        // their Japanese names (PowerPoint's PDF of 082.ppt has YuGothic-Regular, not the UI face whose kana are narrower).
        // The words of a name (ゴシック, 明朝, Sans, Serif, Mono...) are not read: Word, Excel and PowerPoint draw a missing typeface by what the file
        // says about it, not by its name (13 invented names with and without such words, all drawn alike: `tasks/doc/requests/2026-11-14-fake-font-fallback-result.md`).
        // (A Word file's: the Latin names of a typeface whose charset says CJK too, `word_stand_in`.)
        // A workbook and a presentation by the names 0.8.12 took for East Asian (K0273's metrics: a sheet's Microsoft YaHei the PC lacks is Arial, as 0.8.12 drew it).
        let stand_in = if self.kind() == DocKind::Document { self.word_stand_in(name) } else { names_east_asian_typeface_as_0812(name).then(|| self.japanese_stand_in_family(name)).flatten() };
        match stand_in {
            Some(fallback) => {
                // ＭＳ ゴシック's strokes are heavier than 游ゴシック's / Hiragino Sans W3's regular weight (c006_b2).
                let ms_gothic = matches!(name, "ＭＳ ゴシック" | "MS Gothic" | "ＭＳ Ｐゴシック" | "MS PGothic" | "ＭＳゴシック" | "ＭＳＰゴシック"); // i18n-ok（フォント名の判定）
                // A weight letter at the end of a Japanese name ("AR P丸ゴシック体E") is no weight of the typeface PowerPoint draws instead (its PDF of
                // 082.ppt has YuGothic-Regular for it, where the name's E made ibisOffice draw Bold): the stand-in comes from what the file says, not
                // from the words of the name (as for the Calibri stand-in below).
                // The HG typefaces (Ricoh's; HGP創英角ｺﾞｼｯｸUB, HGPｺﾞｼｯｸE, HGS創英角ｺﾞｼｯｸUB, HG丸ｺﾞｼｯｸM-PRO, HG明朝B...) are split off by their name, for what the name stands for: Microsoft
                // Office's Japanese fonts install them (the Windows PC that made the corpus's PDFs, Microsoft 365, has 36 of them in its font list: HG, HGP and HGS of
                // ｺﾞｼｯｸE/M, 創英角ｺﾞｼｯｸUB, 創英角ﾎﾟｯﾌﾟ体, 創英ﾌﾟﾚｾﾞﾝｽEB, 教科書体, 明朝B/E, 行書体...), so PowerPoint draws them as the real font, with its own weight: the weight letters of the
                // name (E, UB, EB, B) are their weight (heavy-named-font.pptx, `pptx-C004-b1`). A typeface that is not on that PC (the AR ones: its font list has none, and PowerPoint's PDF of 082.ppt
                // has YuGothic-Regular for "AR P丸ゴシック体E") is drawn by a stand-in that takes no weight from the name.
                let office_typeface = name.starts_with("HG") || name.starts_with("ＨＧ"); // i18n-ok（フォント名の判定）
                // Word reads no weight from the name of a typeface it lacks either: "Hiragino Sans W3" is YuGothic-Regular and Calibri in its PDF, not the Light faces
                // (`tasks/doc/requests/2026-12-16-K0275-line-height.md` 2.3).
                let weight = if (self.calibri_for_missing && !name.is_ascii() && !office_typeface) || self.word_lacks_on_windows(name) { FontWeight::NORMAL } else { weight };
                // Medium only where the stand-in is 游ゴシック, whose regular's strokes are lighter than ＭＳ ゴシック's: Word on a Mac draws the ＭＳ ゴシック it
                // has in Word.app (its PDF has MS-Gothic, regular: Mac's measurements of `M1-ms-fonts.docx`, Word 16.115.3), and Hiragino Sans' regular (W3)
                // is the weight it stands in for there (W4 made the Latin letters wider, #400 DrK on the Mac).
                let yu_gothic = crate::font_metrics::is_yu_gothic(&fallback);
                let w = if ms_gothic && yu_gothic && weight == FontWeight::NORMAL { FontWeight::MEDIUM } else { weight };
                (fallback, w)
            }
            // Excel draws a typeface the PC lacks by the family of its font (Times New Roman, Courier New, Arial).
            _ if self.kind() == DocKind::Workbook => {
                let traits = self.traits.get(name);
                let family = traits.and_then(|t| t.family);
                // charset 128 (Shift-JIS) with a family makes Excel draw Latin letters with the East Asian stand-in too (Windows measurement 2026-11-14).
                if let Some(found) = traits.filter(|t| t.charset == Some(128)).and_then(|_| workbook_charset128_stand_in(family)).and_then(|names| self.first_installed(names)) {
                    return (found, weight);
                }
                match self.first_installed(workbook_latin_stand_in(family)) {
                    Some(found) => (found, weight),
                    None => (".SystemUIFont".into(), weight),
                }
            }
            // Humanist sans-serifs whose widths match Calibri (`Carlito`) closer than Arial.
            _ if name.starts_with("Meta") && self.first_installed(&[BUNDLED_FAMILY]).is_some() => (BUNDLED_FAMILY.into(), weight),
            // PowerPoint draws every line of a presentation in a typeface that is not on the PC with Calibri (Calibri-Bold
            // for bold), whatever the theme's typefaces and the `pitchFamily` and `panose` the run names are (its PDFs of
            // `missing-font-substitute-*.pptx`, with the themes' typefaces Arial, Calibri and Franklin Gothic Book). Word
            // draws it with Cambria and Excel with Arial (their PDFs of `missing-font-substitute.docx` and `.xlsx`), so
            // only a presentation's text. The names Windows' `FontSubstitutes` maps (Helvetica to Arial, Times to Times
            // New Roman) are in `typeface_aliases()`. Carlito (bundled) has Calibri's widths where Calibri is not installed.
            _ if self.calibri_for_missing => {
                if let Some(found) = self.first_installed(&["Calibri", BUNDLED_FAMILY]) {
                    // A weight letter at the end of a Japanese name ("AR P丸ゴシック体E") is not a weight of the typeface PowerPoint draws instead: its PDF
                    // of 082.ppt has Regular where the name's E made ibisOffice draw Bold. Nor is a Latin one's ("Aileron Black", "Calibri Black"): PowerPoint's PDF
                    // has Calibri, not Calibri-Bold (#461 R7, `test/fixtures/issue461/p01_missing_face_weight_word.pptx`). The run's own bold still applies.
                    let weight = FontWeight::NORMAL;
                    (found, weight)
                } else if let Some(common) = self.first_installed(&["Arial", "Helvetica", "Liberation Sans"]) {
                    (common, weight)
                } else {
                    (".SystemUIFont".into(), weight)
                }
            }
            // Word draws a Latin typeface that the PC does not have with Cambria (Cambria-Bold for bold) if the font table of its file
            // says `w:family` `roman` or does not list it, and with Calibri if the table lists it with another family or none, whatever
            // its panose and pitch (its PDFs of `missing-font-fonttable-family.docx`: only the `roman` one is Cambria; of
            // `missing-font-ctx-*.docx`, with and without a font table and theme: four of five typefaces Cambria, "Noto Sans JP", a typeface
            // Word itself knows, Calibri: not decided here).
            _ if self.docx_font_table.is_some() => {
                let listed_other = word_missing_stand_ins(self.docx_entry(name), name).0 == WordStandIn::Calibri;
                let wanted: &[&str] = if listed_other { &["Calibri", BUNDLED_FAMILY] } else { &["Cambria"] };
                // Then Arial or Times New Roman, each by a typeface of its widths where the PC lacks it (`typeface_aliases()`), and only a typeface the PC has: a name
                // it does not have went to the text system's own fallback, a regular sans-serif, and the bold of the text was lost (#446 on Linux).
                let then: &[&str] = if listed_other { &["Arial"] } else { &["Times New Roman"] };
                // No weight from the name of a typeface of another system (Hiragino Sans W3 is Calibri, not Calibri Light, in Word's PDF: K0275 §7).
                let weight = if self.word_lacks_on_windows(name) { FontWeight::NORMAL } else { weight };
                match self.first_installed(wanted).or_else(|| self.first_installed(then)) {
                    Some(found) => (found, weight),
                    None => (".SystemUIFont".into(), weight),
                }
            }
            // A Latin typeface that is not installed gives way to a common one of about its width
            // (the system UI font is wider than most: a line takes 13% more room).
            _ => match self.first_installed(&["Arial", "Helvetica", "Liberation Sans"]) {
                Some(common) => (common, weight),
                None => (".SystemUIFont".into(), weight),
            },
        }
    }
}

/// A colour of the document as GPUI draws it. In a file with the CMYK mode on the screen is a soft proof: the colour is what the
/// press prints (the sRGB passed through CMYK and back with the converter in use; `ibis_office_base::cmyk`). The file keeps its sRGB.
pub fn hsla(c: DocColor) -> Hsla {
    plain_hsla(DocColor { rgb: ibis_office_base::cmyk::shown(c.rgb), ..c })
}

fn plain_hsla(c: DocColor) -> Hsla {
    let Rgb(v) = c.rgb;
    Rgba {
        r: ((v >> 16) & 0xff) as f32 / 255.0,
        g: ((v >> 8) & 0xff) as f32 / 255.0,
        b: (v & 0xff) as f32 / 255.0,
        a: c.alpha.fraction(),
    }
    .into()
}

/// Apply [`ColorMode`] (Color / Grayscale / HighContrast) to an RGBA color (K0265: shared by solid fills and gradient bands).
pub(crate) fn apply_color_mode(rgba: Rgba, mode: ColorMode) -> Hsla {
    match mode {
        ColorMode::Color => rgba.into(),
        ColorMode::Grayscale => {
            let r = (rgba.r * 255.0).round();
            let g = (rgba.g * 255.0).round();
            let b = (rgba.b * 255.0).round();
            let gray = (0.299 * r + 0.587 * g + 0.114 * b).round().clamp(0.0, 255.0) / 255.0;
            Rgba { r: gray, g: gray, b: gray, a: rgba.a }.into()
        }
        ColorMode::HighContrast => {
            let r = (rgba.r * 255.0).round();
            let g = (rgba.g * 255.0).round();
            let b = (rgba.b * 255.0).round();
            let luma = 0.299 * r + 0.587 * g + 0.114 * b;
            let val = if luma < 128.0 { 0.0 } else { 1.0 };
            Rgba { r: val, g: val, b: val, a: if rgba.a <= 0.0 { 0.0 } else { 1.0 } }.into()
        }
    }
}

pub(crate) fn hsla_mode(c: DocColor, mode: ColorMode) -> Hsla {
    let c = DocColor { rgb: ibis_office_base::cmyk::shown(c.rgb), ..c };
    let Rgb(v) = c.rgb;
    let rgba = Rgba {
        r: ((v >> 16) & 0xff) as f32 / 255.0,
        g: ((v >> 8) & 0xff) as f32 / 255.0,
        b: (v & 0xff) as f32 / 255.0,
        a: c.alpha.fraction(),
    };
    apply_color_mode(rgba, mode)
}

#[allow(dead_code)]
pub fn rgb_hsla(rgb: Rgb) -> Hsla {
    hsla(DocColor::opaque(rgb))
}

pub(crate) fn rgb_hsla_mode(rgb: Rgb, mode: ColorMode) -> Hsla {
    hsla_mode(DocColor::opaque(rgb), mode)
}

/// A fill as a GPUI background with color mode support.
pub(crate) fn background_with_mode(fill: &Fill, mode: ColorMode) -> Option<Background> {
    match fill {
        Fill::Solid(c) => Some(hsla_mode(*c, mode).into()),
        Fill::Linear { angle, stops, .. } => {
            let (first, last) = (stops.first()?, stops.last()?);
            // OOXML's 0° runs left to right; CSS's runs bottom to top.
            let degrees = *angle as f32 / 60_000.0 + 90.0;
            Some(linear_gradient(
                degrees,
                linear_color_stop(hsla_mode(first.color, mode), first.position as f32 / 100_000.0),
                linear_color_stop(hsla_mode(last.color, mode), last.position as f32 / 100_000.0),
            ))
        }
        // The dots of the pure black and white print's automatic series: a background of their own that the PDF writer paints as a tiling pattern (`print_dots_background`).
        Fill::Pattern { preset, .. } if print_dots_of(preset).is_some() => print_dots_of(preset).map(print_dots_background),
        // The background colour; the foreground's cells are painted over it
        // (`paint_pattern`).
        Fill::Pattern { background, .. } => Some(hsla_mode(*background, mode).into()),
        // (Painted band by band where it can be: `gradient::paint_gradient`.)
        Fill::Path { stops, .. } => Some(hsla_mode(stops.last()?.color, mode).into()),
        Fill::None | Fill::Image(_) | Fill::TileImage { .. } | Fill::Blip(_) | Fill::TileLinear { .. } => None,
    }
}

/// The preset names of the dot patterns PowerPoint's pure black and white print gives the 3rd to 19th automatic series of a chart (`printDots3` to `printDots19`, then the series repeat with period 19):
/// 1 unit (1/96 inch) squares of the paper's grid, black or white by the series' number (`tasks/doc/requests/2026-11-21-225-chart-stripes-result.md`).
pub const PRINT_DOTS_PRESET_PREFIX: &str = "printDots";

/// The series number (3 to 19) of a `printDots` preset.
pub fn print_dots_of(preset: &str) -> Option<u8> {
    preset.strip_prefix(PRINT_DOTS_PRESET_PREFIX)?.parse().ok().filter(|n| (3..=19).contains(n))
}

/// A gradient angle no gradient has: the background of the dots of series `n` is a gradient of this angle plus `n` (GPUI's background has no
/// field for a pattern of our own), which the PDF writer takes for the tiling pattern of the dots (`print_dots_series`).
const PRINT_DOTS_ANGLE: f32 = 7200.0;

/// The background of the dots of automatic series `n` (see `PRINT_DOTS_ANGLE`); its stops are the dots' black and white.
pub fn print_dots_background(n: u8) -> Background {
    linear_gradient(
        PRINT_DOTS_ANGLE + f32::from(n),
        linear_color_stop(hsla(DocColor::opaque(Rgb(0))), 0.0),
        linear_color_stop(hsla(DocColor::opaque(Rgb(0xffffff))), 1.0),
    )
}

/// The series number of a background made by `print_dots_background`, from the angle of its gradient.
pub fn print_dots_series(angle: f32) -> Option<u8> {
    let n = angle - PRINT_DOTS_ANGLE;
    ((3.0..=19.0).contains(&n) && n.fract() == 0.0).then_some(n as u8)
}

/// A fill as a GPUI background, for fills that are not pictures.
pub fn background(fill: &Fill) -> Option<Background> {
    background_with_mode(fill, ColorMode::Color)
}

/// The dashes of a stroke along a polyline (window pixels), in its dash
/// pattern (`LineDash::pattern`, in line widths).
/// The decoded picture of a picture fill and how it sits on the frame, for a soft edge (`soft_edge::ImageSample`): a stretched picture
/// (`Fill::Image`; `Fill::Blip` with its `srcRect` and `fillRect`) or a tiled one (`Fill::TileImage`, laid out as `tile_fill_element` does). `None`
/// for what this does not take (the colour effects, a picture of a vector format or not decoded yet, a picture held upright in a turned shape):
/// those are drawn as they were, without the fade.
fn soft_image_fill(fill: &Fill, shape: &Shape, frame: EmuRect, rotated: bool, res: &Resources) -> Option<(Arc<RenderImage>, crate::soft_edge::ImageKind)> {
    use crate::soft_edge::ImageKind;
    let (media, kind) = match fill {
        Fill::Image(media) => (*media, ImageKind::Stretch { rect: (0.0, 0.0, frame.width as f32, frame.height as f32), crop: (0.0, 0.0, 0.0, 0.0) }),
        Fill::Blip(blip) => {
            if blip.tile.is_some() || blip.duotone.is_some() || blip.luminance.is_some() || !blip.effects.is_none() || (!blip.rot_with_shape && rotated) {
                return None;
            }
            let frac = |v: i32| v as f32 / 100_000.0;
            let (w, h) = (frame.width as f32, frame.height as f32);
            let [fl, ft, fr, fb] = blip.fill_rect.unwrap_or([0; 4]);
            let rect = (w * frac(fl), h * frac(ft), w * (1.0 - frac(fr)), h * (1.0 - frac(fb)));
            (blip.media, ImageKind::Stretch { rect, crop: (frac(blip.crop.left), frac(blip.crop.top), frac(blip.crop.right), frac(blip.crop.bottom)) })
        }
        Fill::TileImage { media, tx, ty, sx, sy, flip, align } => {
            let (img_w, img_h) = res.image_size(*media)?;
            if img_w == 0 || img_h == 0 {
                return None;
            }
            // (A picture's own size: 1 px = 1 pt, as `tile_fill_element`.)
            let tile_w = ((img_w as i64 * ibis_doc_model::EMU_PER_POINT) as f64 * (*sx).max(1) as f64 / 100_000.0).round().max(ibis_doc_model::EMU_PER_POINT as f64);
            let tile_h = ((img_h as i64 * ibis_doc_model::EMU_PER_POINT) as f64 * (*sy).max(1) as f64 / 100_000.0).round().max(ibis_doc_model::EMU_PER_POINT as f64);
            let (dw, dh) = (frame.width as f64, frame.height as f64);
            use ibis_doc_model::TileAlign as A;
            let (bx, by) = match align {
                A::TopLeft => (0.0, 0.0),
                A::Top => ((dw - tile_w) / 2.0, 0.0),
                A::TopRight => (dw - tile_w, 0.0),
                A::Left => (0.0, (dh - tile_h) / 2.0),
                A::Center => ((dw - tile_w) / 2.0, (dh - tile_h) / 2.0),
                A::Right => (dw - tile_w, (dh - tile_h) / 2.0),
                A::BottomLeft => (0.0, dh - tile_h),
                A::Bottom => ((dw - tile_w) / 2.0, dh - tile_h),
                A::BottomRight => (dw - tile_w, dh - tile_h),
            };
            let flip_x = matches!(flip, ibis_doc_model::TileFlip::X | ibis_doc_model::TileFlip::Xy);
            let flip_y = matches!(flip, ibis_doc_model::TileFlip::Y | ibis_doc_model::TileFlip::Xy);
            (*media, ImageKind::Tile { width: tile_w as f32, height: tile_h as f32, x: (bx + *tx as f64) as f32, y: (by + *ty as f64) as f32, flip_x, flip_y })
        }
        _ => return None,
    };
    let _ = shape;
    match res.picture(media)? {
        ImageSource::Render(image) => Some((image, kind)),
        // Not decoded by the preloader (a window with none, a picture put in just now): decoded here, once for each picture.
        ImageSource::Image(picture) if !matches!(picture.format, ImageFormat::Svg) => {
            ibis_tls::thread_local! {
                static DECODED: std::cell::RefCell<crate::picture_cache::PictureCache<u64, Option<Arc<RenderImage>>>> = std::cell::RefCell::new(Default::default());
            }
            let decoded = DECODED.with(|cache| {
                cache.borrow_mut().get_or_insert_with(picture.id, || {
                    if !ibis_formats::image_limit::bytes_within(&picture.bytes) {
                        return None;
                    }
                    // A CMYK JPEG is the preloader's (`ImageSource::Render`); one left here could not be decoded there either.
                    // decode-ok: TODO (#323 T74): a picture put in a tile fill that the preloader has not decoded (export); decoded at its own size. jpeg-ok: no CMYK one (above)
                    let mut rgba = image::load_from_memory(&picture.bytes).ok()?.to_rgba8();
                    // The painter's order: blue, green, red, alpha.
                    for pixel in rgba.chunks_exact_mut(4) {
                        pixel.swap(0, 2);
                    }
                    // picture-source-ok: the document's own picture of an image, with the compressed bytes shared with the model, or a derived one kept in a picture cache of `Resources`.
                    // decode-ok: TODO (#323 T74): the same decode, kept
                    Some(Arc::new(RenderImage::new([image::Frame::new(rgba)]))) // picture-source-ok: the decoded picture is kept in the `Resources` picture cache just after.
                })
            });
            decoded.map(|image| (image, kind))
        }
        _ => None,
    }
}

/// The polygons (window pixels) of a shape's line along `points` for a soft edge: its dashes and its compound bands as the painter lays them out
/// (`dash_pieces`, `compound_lines`), each as quads of its width, its ends as its cap says.
fn soft_stroke_polygons(points: &[(f32, f32)], closed: bool, stroke: &Stroke, width: f32) -> Vec<crate::blur_shadow::Polygons> {
    let pts: Vec<Point<Pixels>> = points.iter().map(|&(x, y)| point(px(x), px(y))).collect();
    let pieces: Vec<(Vec<Point<Pixels>>, bool)> = if stroke.dashed {
        dash_pieces(&pts, closed, stroke, width).into_iter().map(|p| (p, false)).collect()
    } else {
        vec![(pts, closed)]
    };
    let cap = stroke.cap;
    let mut out = Vec::new();
    for (piece, piece_closed) in pieces {
        for (line, w) in compound_lines(&piece, piece_closed, width, stroke.compound) {
            let flat: Vec<(f32, f32)> = line.iter().map(|p| (f32::from(p.x), f32::from(p.y))).collect();
            if piece_closed {
                out.extend(crate::blur_shadow::stroke_quads(&flat, true, w));
                continue;
            }
            // An open piece (a dash, an open line): its ends are what its cap says. A flat one stops at the end point (the dash does not reach into the
            // gap), a square one reaches half a width past it, a round one has a disc there (a dot is one disc).
            let square = cap == ibis_doc_model::LineCap::Square;
            out.extend(crate::blur_shadow::stroke_quads_capped(&flat, false, w, square, square));
            if cap == ibis_doc_model::LineCap::Round {
                for end in [flat.first(), flat.last()].into_iter().flatten() {
                    out.push(crate::blur_shadow::disc(*end, w / 2.0));
                }
            }
        }
    }
    out
}

pub(crate) fn dash_pieces(points: &[Point<Pixels>], closed: bool, stroke: &Stroke, width: f32) -> Vec<Vec<Point<Pixels>>> {
    let pattern = match stroke.dash.pattern() {
        [] => &[4.0, 3.0][..],
        p => p,
    };
    let w = width;
    let step_len = |index: usize, _is_on: bool| pattern[index] * w;
    let mut pts: Vec<(f32, f32)> = points.iter().map(|p| (f32::from(p.x), f32::from(p.y))).collect();
    if closed && let Some(&first) = pts.first() {
        pts.push(first);
    }
    let mut out: Vec<Vec<Point<Pixels>>> = Vec::new();
    let mut current: Vec<Point<Pixels>> = Vec::new();
    let mut index = 0usize;
    let mut on = true;
    let mut left = step_len(index, on);
    for seg in pts.windows(2) {
        let ((x0, y0), (x1, y1)) = (seg[0], seg[1]);
        let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
        if len == 0.0 {
            continue;
        }
        let at = |t: f32| point(px(x0 + (x1 - x0) * t / len), px(y0 + (y1 - y0) * t / len));
        let mut t = 0.0;
        while t < len {
            let step = left.min(len - t);
            if on {
                if current.is_empty() {
                    current.push(at(t));
                }
                current.push(at(t + step));
            }
            t += step;
            left -= step;
            if left <= 1e-4 {
                if on && current.len() >= 2 {
                    out.push(std::mem::take(&mut current));
                }
                current.clear();
                on = !on;
                index = (index + 1) % pattern.len();
                left = step_len(index, on);
            }
        }
    }
    if on && current.len() >= 2 {
        out.push(current);
    }
    if stroke.cap == ibis_doc_model::LineCap::Round {
        for piece in &mut out {
            let n = piece.len();
            if n >= 2 {
                let (first, last) = (piece[0], piece[n - 1]);
                let (dx, dy) = (f32::from(last.x - first.x), f32::from(last.y - first.y));
                let len = (dx * dx + dy * dy).sqrt();
                if len <= w {
                    piece[0] = first;
                    piece[n - 1] = first;
                } else {
                    let (ux, uy) = (dx / len * w, dy / len * w);
                    piece[0] = first;
                    piece[n - 1] = point(last.x - px(ux), last.y - px(uy));
                }
            }
        }
    }
    out
}

/// Round caps: a disc of the line's width at each end of each piece.
pub(crate) fn paint_round_caps(window: &mut Window, pieces: &[Vec<Point<Pixels>>], width: f32, color: Hsla) {
    let r = width / 2.0;
    for piece in pieces {
        let ends: Vec<&Point<Pixels>> = match (piece.first(), piece.last()) {
            (Some(f), Some(l)) if (f32::from(f.x - l.x)).hypot(f32::from(f.y - l.y)) <= 1e-4 => vec![f],
            (Some(f), Some(l)) => vec![f, l],
            (Some(f), None) => vec![f],
            _ => vec![],
        };
        for end in ends {
            let disc: Vec<Point<Pixels>> = (0..16).map(|i| {
                let t = std::f32::consts::TAU * i as f32 / 16.0;
                point(end.x + px(r * t.cos()), end.y + px(r * t.sin()))
            }).collect();
            if let Some(p) = polygon(&disc, None, true) {
                window.paint_path(p, color);
            }
        }
    }
}

/// Round caps on a compound line: an outer semicircular arch connecting the
/// outer bands, plus discs for inner bands, so the line ends in concentric
/// arcs rather than separate tiny dots.
pub(crate) fn paint_compound_round_caps(
    window: &mut Window,
    pieces: &[Vec<Point<Pixels>>],
    width: f32,
    compound: ibis_doc_model::LineCompound,
    color: Hsla,
    head: bool,
    tail: bool,
) {
    if compound == ibis_doc_model::LineCompound::Single || width < 1.5 {
        return;
    }
    let n_pieces = pieces.len();
    for (idx, piece) in pieces.iter().enumerate() {
        if piece.len() < 2 {
            continue;
        }
        let apply_head = if idx == 0 { head } else { true };
        let apply_tail = if idx + 1 == n_pieces { tail } else { true };
        let p0 = piece[0];
        let p1 = piece[1];
        let pn = *piece.last().unwrap();
        let pn_prev = piece[piece.len() - 2];

        for (at, neighbor, apply, is_head) in [(p0, p1, apply_head, true), (pn, pn_prev, apply_tail, false)] {
            if !apply {
                continue;
            }
            let (dx, dy) = if is_head {
                (f32::from(neighbor.x - at.x), f32::from(neighbor.y - at.y))
            } else {
                (f32::from(at.x - neighbor.x), f32::from(at.y - neighbor.y))
            };
            let len = dx.hypot(dy);
            if len <= 1e-4 {
                continue;
            }
            let (dir_x, dir_y) = (dx / len, dy / len);
            let (nx, ny) = (-dir_y, dir_x);
            let (out_x, out_y) = if is_head { (-dir_x, -dir_y) } else { (dir_x, dir_y) };

            let make_arc = |window: &mut Window, radius: f32, stroke_w: f32| {
                let pts: Vec<Point<Pixels>> = (0..=16)
                    .map(|i| {
                        let theta = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / 16.0;
                        let (sin_t, cos_t) = (theta.sin(), theta.cos());
                        point(
                            at.x + px(radius * (sin_t * nx + cos_t * out_x)),
                            at.y + px(radius * (sin_t * ny + cos_t * out_y)),
                        )
                    })
                    .collect();
                for p in polygon_all(&pts, Some(px(stroke_w.max(0.5))), false) {
                    window.paint_path(p, color);
                }
            };

            let make_disc = |window: &mut Window, center: Point<Pixels>, disc_w: f32| {
                let r = disc_w / 2.0;
                let disc: Vec<Point<Pixels>> = (0..16)
                    .map(|i| {
                        let t = std::f32::consts::TAU * i as f32 / 16.0;
                        point(center.x + px(r * t.cos()), center.y + px(r * t.sin()))
                    })
                    .collect();
                if let Some(p) = polygon(&disc, None, true) {
                    window.paint_path(p, color);
                }
            };

            match compound {
                ibis_doc_model::LineCompound::Double => {
                    make_arc(window, width / 3.0, width / 3.0);
                    make_disc(window, point(at.x - px(width / 3.0 * nx), at.y - px(width / 3.0 * ny)), width / 3.0);
                    make_disc(window, point(at.x + px(width / 3.0 * nx), at.y + px(width / 3.0 * ny)), width / 3.0);
                }
                ibis_doc_model::LineCompound::Triple => {
                    make_arc(window, 5.0 / 12.0 * width, width / 6.0);
                    make_disc(window, point(at.x - px(5.0 / 12.0 * width * nx), at.y - px(5.0 / 12.0 * width * ny)), width / 6.0);
                    make_disc(window, at, width / 3.0);
                    make_disc(window, point(at.x + px(5.0 / 12.0 * width * nx), at.y + px(5.0 / 12.0 * width * ny)), width / 6.0);
                }
                ibis_doc_model::LineCompound::ThickThin => {
                    make_arc(window, 0.4 * width, 0.2 * width);
                    make_disc(window, point(at.x - px(0.2 * width * nx), at.y - px(0.2 * width * ny)), 0.6 * width);
                    make_disc(window, point(at.x + px(0.4 * width * nx), at.y + px(0.4 * width * ny)), 0.2 * width);
                }
                ibis_doc_model::LineCompound::ThinThick => {
                    make_arc(window, 0.4 * width, 0.2 * width);
                    make_disc(window, point(at.x - px(0.4 * width * nx), at.y - px(0.4 * width * ny)), 0.2 * width);
                    make_disc(window, point(at.x + px(0.2 * width * nx), at.y + px(0.2 * width * ny)), 0.6 * width);
                }
                ibis_doc_model::LineCompound::Single => {}
            }
        }
    }
}

/// The pieces of an open line with square caps: half a width longer at
/// specified ends.
pub(crate) fn square_capped(piece: &[Point<Pixels>], width: f32, head: bool, tail: bool) -> Vec<Point<Pixels>> {
    let mut out = piece.to_vec();
    let n = out.len();
    if n < 2 {
        return out;
    }
    let extend = |a: Point<Pixels>, b: Point<Pixels>| {
        let (dx, dy) = (f32::from(a.x - b.x), f32::from(a.y - b.y));
        let len = (dx * dx + dy * dy).sqrt().max(1e-4);
        point(a.x + px(dx / len * width / 2.0), a.y + px(dy / len * width / 2.0))
    };
    if head {
        out[0] = extend(piece[0], piece[1]);
    }
    if tail {
        out[n - 1] = extend(piece[n - 1], piece[n - 2]);
    }
    out
}

#[derive(Clone, Copy, Default)]
struct PatternRun {
    offset: i8,
    len: u8,
}

#[derive(Clone, Copy, Default)]
struct TileRuns {
    count: u8,
    runs: [PatternRun; 4],
}

/// Precomputed runs of 1-bits within an 8-cell tile for each byte.
const RUN_TABLE: [TileRuns; 256] = {
    let mut table = [TileRuns { count: 0, runs: [PatternRun { offset: 0, len: 0 }; 4] }; 256];
    let mut b = 0usize;
    while b < 256 {
        let bits = b as u8;
        if bits != 0 && bits != 0xff {
            // Find a zero bit to ensure runs do not wrap around the scan boundary.
            let mut zero_c = 0;
            while zero_c < 8 {
                if (bits & (0x80 >> zero_c)) == 0 {
                    break;
                }
                zero_c += 1;
            }
            let mut count = 0;
            let mut runs = [PatternRun { offset: 0, len: 0 }; 4];
            let mut i = 1;
            while i <= 8 {
                let c = (zero_c + i) % 8;
                if (bits & (0x80 >> c)) != 0 {
                    let start = (zero_c + i) % 8;
                    let mut len = 1;
                    while i + 1 <= 8 && (bits & (0x80 >> ((zero_c + i + 1) % 8))) != 0 {
                        i += 1;
                        len += 1;
                    }
                    runs[count] = PatternRun {
                        offset: start as i8,
                        len,
                    };
                    count += 1;
                }
                i += 1;
            }
            table[b] = TileRuns { count: count as u8, runs };
        }
        b += 1;
    }
    table
};

/// Check if `subpaths` represents a single axis-aligned rectangle.
/// Returns `Some((min_x, min_y, max_x, max_y))` if so.
fn as_axis_aligned_rect(subpaths: &[Vec<Point<Pixels>>]) -> Option<(f32, f32, f32, f32)> {
    if subpaths.len() != 1 {
        return None;
    }
    let pts = &subpaths[0];
    let pts = if pts.len() == 5 && pts[0] == pts[4] {
        &pts[..4]
    } else if pts.len() == 4 {
        &pts[..]
    } else {
        return None;
    };

    let xs = [f32::from(pts[0].x), f32::from(pts[1].x), f32::from(pts[2].x), f32::from(pts[3].x)];
    let ys = [f32::from(pts[0].y), f32::from(pts[1].y), f32::from(pts[2].y), f32::from(pts[3].y)];

    let min_x = xs.iter().copied().fold(f32::MAX, f32::min);
    let max_x = xs.iter().copied().fold(f32::MIN, f32::max);
    let min_y = ys.iter().copied().fold(f32::MAX, f32::min);
    let max_y = ys.iter().copied().fold(f32::MIN, f32::max);

    if max_x <= min_x || max_y <= min_y {
        return None;
    }

    for i in 0..4 {
        let (x0, y0) = (xs[i], ys[i]);
        let (x1, y1) = (xs[(i + 1) % 4], ys[(i + 1) % 4]);
        if (x0 - x1).abs() > 0.001 && (y0 - y1).abs() > 0.001 {
            return None;
        }
    }

    for i in 0..4 {
        let (x, y) = (xs[i], ys[i]);
        let at_x = (x - min_x).abs() <= 0.001 || (x - max_x).abs() <= 0.001;
        let at_y = (y - min_y).abs() <= 0.001 || (y - max_y).abs() <= 0.001;
        if !at_x || !at_y {
            return None;
        }
    }

    Some((min_x, min_y, max_x, max_y))
}

#[inline]
fn paint_pattern_span(
    window: &mut Window,
    bits: u8,
    left: f32,
    right: f32,
    top_px: f32,
    bottom_px: f32,
    ox: f32,
    cell: f32,
    color: Hsla,
) {
    if bits == 0 || right <= left || bottom_px <= top_px {
        return;
    }
    if bits == 0xff {
        window.paint_quad(gpui_kit::fill(
            Bounds::new(point(px(left), px(top_px)), size(px(right - left), px(bottom_px - top_px))),
            color,
        ));
        return;
    }
    let tile_width = 8.0 * cell;
    let first_tile = ((left - ox) / tile_width).floor() as i64 - 1;
    let last_tile = ((right - ox) / tile_width).ceil() as i64;
    let tile_runs = &RUN_TABLE[bits as usize];
    for t in first_tile..=last_tile {
        for run in &tile_runs.runs[..tile_runs.count as usize] {
            let col_start = t * 8 + run.offset as i64;
            let col_end = col_start + run.len as i64;
            let x0 = (ox + col_start as f32 * cell).max(left);
            let x1 = (ox + col_end as f32 * cell).min(right);
            if x1 > x0 {
                window.paint_quad(gpui_kit::fill(
                    Bounds::new(point(px(x0), px(top_px)), size(px(x1 - x0), px(bottom_px - top_px))),
                    color,
                ));
            }
        }
    }
}

/// A pattern's cell: a pixel of a 96 dpi screen, in points.
const PATTERN_CELL_POINTS: f32 = 72.0 / 96.0;

type PatternPictureKey = ([u8; 8], [u8; 4], u32, u32, u8, u8);

ibis_tls::thread_local! {
    /// Cached bitmaps of dense axis-aligned pattern fills (shared picture cache: #323).
    static PATTERN_PICTURES: std::cell::RefCell<crate::picture_cache::PictureCache<PatternPictureKey, Arc<RenderImage>>> =
        std::cell::RefCell::new(Default::default());
}

/// Forgets cached pattern bitmaps (at a test scenario's end, alongside `soft_edge::forget_all`).
pub(crate) fn forget_pattern_pictures() {
    PATTERN_PICTURES.with(|p| p.borrow_mut().clear());
}

/// Paint an axis-aligned rectangular pattern fill as one cached bitmap (one image quad instead of up to hundreds of thousands of cell quads).
// limit-ok: w * h is at most 16,000,000 cells by the check below
fn paint_pattern_bitmap(
    window: &mut Window,
    tile: [u8; 8],
    color: Hsla,
    (left, top, right, bottom): (f32, f32, f32, f32),
    (ox, oy): (f32, f32),
    cell: f32,
    min_cells: u64,
) -> bool {
    if color.a <= 0.0 || right <= left || bottom <= top {
        return false;
    }
    let (c0, c1) = (((left - ox) / cell).floor() as i64, ((right - ox) / cell).ceil() as i64);
    let (r0, r1) = (((top - oy) / cell).floor() as i64, ((bottom - oy) / cell).ceil() as i64);
    let (w, h) = ((c1 - c0) as u32, (r1 - r0) as u32);
    let total = (w as u64) * (h as u64);
    if w == 0 || h == 0 || total <= min_cells || total > 16_000_000 {
        return false;
    }
    let rgba: Rgba = color.into();
    let alpha = (rgba.a * 255.0).round().clamp(0.0, 255.0) as u8;
    if alpha == 0 {
        return false;
    }
    let ink = [(rgba.b * 255.0).round() as u8, (rgba.g * 255.0).round() as u8, (rgba.r * 255.0).round() as u8, alpha];
    let r_phase = r0.rem_euclid(8) as u8;
    let c_phase = c0.rem_euclid(8) as u8;
    let key: PatternPictureKey = (tile, ink, w, h, r_phase, c_phase);
    let picture = PATTERN_PICTURES.with(|cache| cache.borrow().get(&key).cloned()).or_else(|| {
        // Fill unset cells with `[ink_b, ink_g, ink_r, 0]` (same RGB, zero alpha) so GPU bilinear filtering
        // does not bleed black from `[0, 0, 0, 0]` into adjacent foreground cells (straight-alpha texture).
        let clear = [ink[0], ink[1], ink[2], 0];
        let mut bytes = clear.repeat((w * h) as usize);
        for row in 0..h as usize {
            let bits = tile[(r_phase as usize + row) & 7];
            if bits == 0 {
                continue;
            }
            let row_off = row * w as usize * 4;
            for col in 0..w as usize {
                if bits & (0x80 >> ((c_phase as usize + col) & 7)) != 0 {
                    bytes[row_off + col * 4 + 3] = alpha;
                }
            }
        }
        let buffer = image::RgbaImage::from_raw(w, h, bytes)?;
        // picture-source-ok: the document's own picture of an image, with the compressed bytes shared with the model, or a derived one kept in a picture cache of `Resources`.
        // decode-ok: a pattern fill's bitmap made from its 8 x 8 bits, not a picture of the file
        let picture = Arc::new(RenderImage::new([image::Frame::new(buffer)])); // picture-source-ok: kept in PATTERN_PICTURES (shared picture cache) just after.
        PATTERN_PICTURES.with(|cache| {
            cache.borrow_mut().insert(key, picture.clone());
        });
        Some(picture)
    });
    let Some(picture) = picture else { return false };
    let area = Bounds::new(point(px(left), px(top)), size(px(right - left), px(bottom - top)));
    let whole = Bounds::new(point(px(ox + c0 as f32 * cell), px(oy + r0 as f32 * cell)), size(px(w as f32 * cell), px(h as f32 * cell)));
    let _ = body_picture::paint(window, area, whole, Corners::default(), picture, 0, false);
    true
}

/// Paint the foreground cells of pattern `fill` inside the closed polygons
/// `subpaths` (window pixels, even–odd), its 8 × 8 tile of cells of a pixel of a 96 dpi screen
/// (`PATTERN_CELL_POINTS` = 0.75 pt: PowerPoint on Windows makes the tile a bitmap of 8 × 8 screen pixels, and its PDF tiles it at 6 pt:
/// `/Matrix [0.375 0 0 0.375 0 540]` with a 16-unit tile, in every PDF of the coverage corpus with a pattern fill) anchored at `origin` (the slide's corner, as PowerPoint anchors it),
/// `scale` pixels per EMU. Each row of cells is cut to where the row's
/// middle line crosses the polygons.
pub(crate) fn paint_pattern(window: &mut Window, fill: &Fill, subpaths: &[Vec<Point<Pixels>>], origin: Point<Pixels>, scale: f32) {
    let Fill::Pattern { preset, foreground, .. } = fill else { return };
    let Some(tile) = ibis_doc_model::pattern_tile(preset) else { return };
    let cell = PATTERN_CELL_POINTS * ibis_doc_model::EMU_PER_POINT as f32 * scale;
    if cell <= 0.0 || subpaths.is_empty() {
        return;
    }
    let color = hsla(*foreground);
    let (ox, oy) = (f32::from(origin.x), f32::from(origin.y));
    let axis_rect = as_axis_aligned_rect(subpaths);
    // For a PDF (the window only records): an axis-aligned area is one picture of the tile's cells, a pixel to a cell, which a PDF viewer averages
    // when it shows the page smaller than the cells (PowerPoint's PDF tiles a picture of the cells likewise); quads of cells smaller than a pixel come out
    // as a coarse grid there.
    #[cfg(not(target_family = "wasm"))]
    if window.is_recording_paints_only()
        && color.a >= 1.0
        && let Some(rect) = axis_rect
        && paint_pattern_bitmap(window, tile, color, rect, (ox, oy), cell, 0)
    {
        return;
    }
    // Cells smaller than a device pixel cannot be drawn as cells (a quad covers whole pixels, so a dotted line of 0.5 px cells comes out a solid line and the
    // pattern 4 times too dark). Paint the foreground's share of the tile (the set bits of 64) as one translucent fill, what a raster of the pattern averages to.
    if cell * window.scale_factor() < 1.0 {
        let share = tile.iter().map(|b| b.count_ones()).sum::<u32>() as f32 / 64.0;
        let mean = Hsla { a: color.a * share, ..color };
        let closed: Vec<(Vec<Point<Pixels>>, bool)> = subpaths.iter().map(|p| (p.clone(), true)).collect();
        if let Some((left, top, right, bottom)) = axis_rect {
            window.paint_quad(gpui_kit::fill(Bounds::new(point(px(left), px(top)), size(px(right - left), px(bottom - top))), mean));
        } else if let Some(path) = compound_path(&closed, None) {
            window.paint_path(path, mean);
        }
        return;
    }

    // Fast path: axis-aligned rectangle (covers slide background, table cells, and regular rectangular shapes).
    if let Some((left, top, right, bottom)) = axis_rect {
        if right <= left || bottom <= top {
            return;
        }

        // Fast path for vertical patterns (all 8 rows have identical bit patterns):
        // Merge the entire column into single vertical quads spanning from top to bottom.
        let is_vertical = tile.windows(2).all(|w| w[0] == w[1]);
        if is_vertical {
            paint_pattern_span(window, tile[0], left, right, top, bottom, ox, cell, color);
            return;
        }

        // Dense 2D patterns (pct25/pct50/pct75/diagCross/...) would emit tens to hundreds of thousands of tiny quads into GPUI's BoundsTree;
        // draw them through the same cached 1-bitmap path as PDF export (horizontal-only stripes stay on the few-quad fast path below).
        let is_horizontal = tile.iter().all(|&b| b == 0 || b == 0xff);
        if !is_horizontal && paint_pattern_bitmap(window, tile, color, (left, top, right, bottom), (ox, oy), cell, 512) {
            return;
        }

        let first = ((top - oy) / cell).floor() as i64;
        let last = ((bottom - oy) / cell).ceil() as i64;
        let mut row = first;
        while row < last {
            let bits = tile[row.rem_euclid(8) as usize];
            if bits == 0 {
                row += 1;
                continue;
            }
            if bits == 0xff {
                // Merge consecutive 0xff rows into a single vertical quad.
                let row_start = row;
                while row + 1 < last && tile[(row + 1).rem_euclid(8) as usize] == 0xff {
                    row += 1;
                }
                let y0 = oy + row_start as f32 * cell;
                let y1 = oy + (row + 1) as f32 * cell;
                let top_px = y0.max(top);
                let bottom_px = y1.min(bottom);
                if bottom_px > top_px {
                    window.paint_quad(gpui_kit::fill(
                        Bounds::new(point(px(left), px(top_px)), size(px(right - left), px(bottom_px - top_px))),
                        color,
                    ));
                }
                row += 1;
                continue;
            }
            let y0 = oy + row as f32 * cell;
            let top_px = y0.max(top);
            let bottom_px = (y0 + cell).min(bottom);
            paint_pattern_span(window, bits, left, right, top_px, bottom_px, ox, cell, color);
            row += 1;
        }
        return;
    }

    // General polygon path. Reuses `xs` buffer across rows to eliminate heap allocations.
    let ys = subpaths.iter().flatten().map(|p| f32::from(p.y));
    let (top, bottom) = ys.clone().fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)));
    let first = ((top - oy) / cell).floor() as i64;
    let last = ((bottom - oy) / cell).ceil() as i64;
    let mut xs: Vec<f32> = Vec::with_capacity(16);
    for row in first..last {
        let bits = tile[row.rem_euclid(8) as usize];
        if bits == 0 {
            continue;
        }
        let y0 = oy + row as f32 * cell;
        let middle = y0 + cell / 2.0;
        xs.clear();
        for points in subpaths {
            for i in 0..points.len() {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                let (ay, by) = (f32::from(a.y), f32::from(b.y));
                if (ay <= middle) != (by <= middle) {
                    let t = (middle - ay) / (by - ay);
                    xs.push(f32::from(a.x) + t * (f32::from(b.x) - f32::from(a.x)));
                }
            }
        }
        xs.sort_by(|a, b| a.total_cmp(b));
        let top_px = y0.max(top);
        let bottom_px = (y0 + cell).min(bottom);
        if bottom_px <= top_px {
            continue;
        }
        for span in xs.chunks_exact(2) {
            paint_pattern_span(window, bits, span[0], span[1], top_px, bottom_px, ox, cell, color);
        }
    }
}

/// The picture `media` cut to `outlines` (frame-relative EMU, flipped as
/// the shape is), if its format can be wrapped in SVG.
fn clipped_fill(media: MediaId, shape: &Shape, outlines: &[ibis_doc_model::Outline], frame: EmuRect, res: &Resources) -> Option<Arc<Image>> {
    let (w, h) = (frame.width as f64, frame.height as f64);
    let subpaths: Vec<Vec<(f64, f64)>> = outlines
        .iter()
        .filter(|o| o.fill != ibis_doc_model::PathFill::None)
        .flat_map(|o| &o.subpaths)
        .map(|s| {
            s.points
                .iter()
                .map(|&(x, y)| (if shape.flip_h { w - x } else { x }, if shape.flip_v { h - y } else { y }))
                .collect()
        })
        .collect();
    let key = {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (frame.width, frame.height, shape.flip_h, shape.flip_v, device_bucket(frame.width, res)).hash(&mut hasher);
        for p in subpaths.iter().flatten() {
            (p.0.to_bits(), p.1.to_bits()).hash(&mut hasher);
        }
        (media, hasher.finish())
    };
    if let Some(found) = res.clipped.borrow().get(&key) {
        return Some(found.clone());
    }
    let (encoding, data) = res.source(media)?;
    let svg = crate::picture_svg::clipped_picture(&data, encoding, frame.width, frame.height, &subpaths, shape.flip_h, shape.flip_v, device_px_per_emu(res));
    // picture-source-ok: the document's own picture of an image, with the compressed bytes shared with the model, or a derived one kept in a picture cache of `Resources`.
    let image = Arc::new(Image::from_bytes(ImageFormat::Svg, svg));
    res.clipped.borrow_mut().insert(key, image.clone());
    Some(image)
}

/// A stretched picture fill (`Fill::Image`) cut to the shape's outline and mirrored and turned with it, drawn by the GPU from the picture's own texture (K0119): one element, no picture
/// made of the picture for the outline. `None` where it cannot be (the picture is not decoded to a texture yet, or the outline has too many points): the SVG's then.
fn image_fill_sprite(media: MediaId, shape: &Shape, outlines: &[ibis_doc_model::Outline], frame: EmuRect, res: &Resources) -> Option<AnyElement> {
    let ImageSource::Render(raster) = res.picture(media)? else { return None };
    if res.formats.get(&media) == Some(&MediaFormat::Gif) {
        return None;
    }
    let outline = Arc::new(contours_of(outlines, frame, (shape.flip_h, shape.flip_v))?);
    let rotation = shape.rotation.rem_euclid(21_600_000) as f32 / 60_000.0 * std::f32::consts::PI / 180.0;
    let (flip_h, flip_v) = (shape.flip_h, shape.flip_v);
    Some(
        canvas(
            |_, _, _| {},
            move |b, _, window, _| {
                let _ = body_picture::paint_soft(window, b, b, gpui_kit::Corners::default(), false, Some(&outline), None, raster.clone(), 0, false, rotation, flip_h, flip_v, gpui_kit::ColorTransform::default());
            },
        )
        .absolute()
        .size_full()
        .into_any_element(),
    )
}

/// `fill` turned with its shape: a gradient's direction follows the shape's
/// flips and rotation (OOXML's `rotWithShape`, on by default).
fn turned_fill(fill: &Fill, shape: &Shape) -> Fill {
    match fill {
        Fill::Linear { angle, scaled, stops } => {
            let mut angle = *angle;
            if shape.flip_v {
                angle = -angle;
            }
            if shape.flip_h {
                angle = 10_800_000 - angle;
            }
            Fill::Linear { angle: (angle + shape.rotation).rem_euclid(21_600_000), scaled: *scaled, stops: stops.clone() }
        }
        Fill::TileLinear { angle, scaled, stops, tile, flip } => {
            let mut angle = *angle;
            if shape.flip_v {
                angle = -angle;
            }
            if shape.flip_h {
                angle = 10_800_000 - angle;
            }
            Fill::TileLinear { angle: (angle + shape.rotation).rem_euclid(21_600_000), scaled: *scaled, stops: stops.clone(), tile: *tile, flip: *flip }
        }
        other => other.clone(),
    }
}

/// A shadow's offset, blur radius (pixels) and colour.
fn shadow_parts(shadow: ibis_doc_model::Shadow, scale: f32) -> (f32, f32, f32, Hsla) {
    let angle = (shadow.direction as f32 / 60_000.0).to_radians();
    let distance = shadow.distance as f32 * scale;
    (distance * angle.cos(), distance * angle.sin(), shadow.blur as f32 * scale, hsla(shadow.color))
}

fn shadow_anchor(align: ibis_doc_model::TileAlign, w: f64, h: f64, stroke_half: f64) -> (f64, f64) {
    let s = stroke_half;
    let w_ext = w + 2.0 * s;
    let h_ext = h + 2.0 * s;
    let (ax, ay) = match align {
        ibis_doc_model::TileAlign::TopLeft => (0.0, 0.0),
        ibis_doc_model::TileAlign::Top => (w_ext / 2.0, 0.0),
        ibis_doc_model::TileAlign::TopRight => (w_ext, 0.0),
        ibis_doc_model::TileAlign::Left => (0.0, h_ext / 2.0),
        ibis_doc_model::TileAlign::Center => (w_ext / 2.0, h_ext / 2.0),
        ibis_doc_model::TileAlign::Right => (w_ext, h_ext / 2.0),
        ibis_doc_model::TileAlign::BottomLeft => (0.0, h_ext),
        ibis_doc_model::TileAlign::Bottom => (w_ext / 2.0, h_ext),
        ibis_doc_model::TileAlign::BottomRight => (w_ext, h_ext),
    };
    (ax - s, ay - s)
}

/// Where a point of the shape (frame-relative EMU) goes in its shadow: scaled by `sx`, `sy` and skewed by `kx`, `ky` about the alignment point `anchor`
/// (`a:outerShdw algn`), then moved by `dist` along `dir`.
fn shadow_transform(shadow: &ibis_doc_model::Shadow, anchor: (f64, f64)) -> impl Fn((f64, f64)) -> (f64, f64) {
    let (xa, ya) = anchor;
    let sx = shadow.sx as f64 / 100_000.0;
    let sy = shadow.sy as f64 / 100_000.0;
    let tan_kx = (shadow.kx as f64 / 60_000.0).to_radians().tan();
    let tan_ky = (shadow.ky as f64 / 60_000.0).to_radians().tan();
    let dir_rad = (shadow.direction as f64 / 60_000.0).to_radians();
    let dist = shadow.distance as f64;
    let (off_x, off_y) = (dist * dir_rad.cos(), dist * dir_rad.sin());
    move |p: (f64, f64)| {
        let dx_rel = p.0 - xa;
        let dy_rel = p.1 - ya;
        (xa + sx * dx_rel + dy_rel * tan_kx + off_x, ya + sy * dy_rel + dx_rel * tan_ky + off_y)
    }
}

/// The shadow of a no-fill shape's outline (PowerPoint shadows what is drawn: the line): `outlines` are the centre lines, `map` puts a point of them
/// (frame-relative EMU) into the shadow's place in window pixels, `width` is the line's width in pixels.
fn paint_stroke_shadow(window: &mut Window, outlines: &[ibis_doc_model::Outline], width: f32, map: &dyn Fn((f64, f64)) -> (f32, f32), blur: f32, color: Hsla) {
    let mut quads: Vec<Vec<Vec<(f32, f32)>>> = Vec::new();
    for outline in outlines.iter().filter(|o| o.stroke) {
        for sub in &outline.subpaths {
            let points: Vec<(f32, f32)> = sub.points.iter().map(|&p| map(p)).collect();
            quads.extend(crate::blur_shadow::stroke_quads(&points, sub.closed, width));
        }
    }
    if quads.is_empty() {
        return;
    }
    crate::blur_shadow::paint(window, &quads, blur / 3.0, color);
}

fn render_transformed_shadow(
    window: &mut Window,
    outlines: &[ibis_doc_model::Outline],
    anchor: (f64, f64),
    shadow: &ibis_doc_model::Shadow,
    blur: f32,
    color: Hsla,
    exact: Point<Pixels>,
    scale: f32,
) {
    let transform_pt = shadow_transform(shadow, anchor);
    let mapped: Vec<Vec<Vec<(f32, f32)>>> = outlines
        .iter()
        .filter(|o| o.fill != ibis_doc_model::PathFill::None)
        .map(|outline| {
            outline
                .subpaths
                .iter()
                .map(|s| {
                    s.points
                        .iter()
                        .map(|&p| {
                            let (tx, ty) = transform_pt(p);
                            (f32::from(exact.x) + (tx * scale as f64) as f32, f32::from(exact.y) + (ty * scale as f64) as f32)
                        })
                        .collect()
                })
                .collect()
        })
        .collect();
    paint_outline_shadow(window, &mapped, blur, color);
}

/// The shadow of the filled outlines `mapped` (in window pixels), blurred as PowerPoint blurs it: a hard copy when the blur is under half a pixel, otherwise
/// the outlines' coverage under a Gaussian of a third of `blur` (`blur_shadow.rs`).
fn paint_outline_shadow(window: &mut Window, mapped: &[Vec<Vec<(f32, f32)>>], blur: f32, color: Hsla) {
    if blur < 0.5 {
        for outline in mapped {
            let subpaths: Vec<(Vec<Point<Pixels>>, bool)> = outline.iter().map(|s| (s.iter().map(|&(x, y)| point(px(x), px(y))).collect(), true)).collect();
            if let Some(p) = compound_path(&subpaths, None) {
                window.paint_path(p, color);
            }
        }
    } else {
        crate::blur_shadow::paint(window, mapped, blur / 3.0, color);
    }
}

/// Where a shape `w` × `h` pixels tilted by `tilt` appears in its frame, as
/// x, y, width and height. The view is orthographic: a turn about the horizontal axis (`lat`) shortens the shape's height by the cosine of the angle
/// and a turn about the vertical axis (`lon`) its width, and the shape's lift off the slide (`sp3d/@z`) moves it by the sine of the turn: down for a positive
/// `lat`, to the left for a positive `lon`. Measured on PowerPoint for Windows (K0049: a probe of the shape of the heading's lime band, `lat` 0 to 105 degrees
/// and `lon` 75 degrees, a lift of 0 to 24 pt; its PDF's lime rows and columns against this: within one pixel at 1920 across, and no band around the shape).
/// A turn about both axes (or about the shape's own, `rev`) makes a parallelogram, which this does not draw: the product of the cosines stands for it.
fn tilted_frame(tilt: ibis_doc_model::Tilt, w: f32, h: f32, scale: f32) -> (f32, f32, f32, f32) {
    let lat = (tilt.lat as f32 / 60_000.0).to_radians();
    let lon = (tilt.lon as f32 / 60_000.0).to_radians();
    let depth = tilt.depth as f32 * scale;
    let (tw, th) = (w * lon.cos().abs(), h * lat.cos().abs());
    let x = (w - tw) / 2.0 - depth * lon.sin();
    let y = (h - th) / 2.0 + depth * lat.sin();
    (x, y, tw, th)
}

/// Place an element at `frame` on a slide drawn at `scale`.
pub fn place<E: Styled>(element: E, frame: EmuRect, scale: f32) -> E {
    let x0 = frame.x as f32 * scale;
    let y0 = frame.y as f32 * scale;
    let x1 = (frame.x + frame.width) as f32 * scale;
    let y1 = (frame.y + frame.height) as f32 * scale;
    let snap = |v: f32| {
        if (v - v.trunc()).abs() == 0.5 { v.trunc() } else { v.round() }
    };
    let w = (snap(x1) - snap(x0)).max(0.0);
    let h = (snap(y1) - snap(y0)).max(0.0);
    element
        .absolute()
        .left(px(x0))
        .top(px(y0))
        .w(px(w))
        .h(px(h))
}

/// The picture of a [`BlipFill`](ibis_doc_model::BlipFill) over a frame, with its range, place, tiling and
/// colour effects; `geometry` cuts it to an outline other than the frame.
fn blip_fill_image(blip: &ibis_doc_model::BlipFill, geometry: Option<&Geometry>, flips: (bool, bool), frame: EmuRect, res: &Resources) -> Option<Arc<Image>> {
    if !res.is_picture_allowed(blip.media) {
        return None;
    }
    let mut picture = Picture::new(blip.media);
    picture.crop = blip.crop;
    picture.fill_rect = blip.fill_rect;
    picture.tile = blip.tile;
    picture.duotone = blip.duotone;
    picture.luminance = blip.luminance;
    picture.effects = blip.effects;
    picture.geometry = geometry.filter(|g| **g != Geometry::Rect).cloned();
    styled_image(flips.0, flips.1, true, &picture, frame, res)
}

/// Background applied by [`with_fill`] for non-picture fills: gradients return `None` because
/// callers (`slide_backdrop_content`, `table_view::cell_fill_element`, `auto_shape`) paint them once
/// via `crate::gradient::paint_gradient_color_mode` (K0265).
fn with_fill_background(fill: &Fill, mode: ColorMode) -> Option<Background> {
    if crate::gradient::is_gradient(fill) {
        return None;
    }
    match fill {
        // The background colour (`slide_backdrop` / `table_view` paints the pattern cells).
        Fill::Pattern { background: bg, .. } => Some(hsla_mode(*bg, mode).into()),
        other => background_with_mode(other, mode),
    }
}

/// Paint `fill` over the whole of `element`.
pub fn with_fill(element: Div, fill: &Fill, res: &Resources) -> Div {
    match fill {
        Fill::Image(media) | Fill::TileImage { media, .. } => match res.picture(*media) {
            Some(image) => element.child(body_picture::img(image).absolute().size_full().object_fit(ObjectFit::Fill)),
            None => element,
        },
        // Where the frame is not known (a table cell): the picture as is, with its opacity.
        Fill::Blip(blip) => match res.picture(blip.media) {
            Some(image) => element.child(body_picture::img(image).absolute().size_full().object_fit(ObjectFit::Fill).opacity(blip.effects.opacity.map_or(1.0, |o| o as f32 / 100_000.0))),
            None => element,
        },
        other => match with_fill_background(other, res.color_mode) {
            Some(bg) => element.bg(bg),
            None => element,
        },
    }
}

/// Paint a tiled picture over `bounds_emu` (in EMU), at `scale` pixels per EMU.
pub(crate) fn tile_fill_element(
    media: MediaId,
    tx: i64,
    ty: i64,
    sx: i32,
    sy: i32,
    flip: ibis_doc_model::TileFlip,
    align: ibis_doc_model::TileAlign,
    bounds_emu: (i64, i64),
    scale: f32,
    res: &Resources,
) -> Div {
    let container = div().absolute().size_full().overflow_hidden();
    let Some(image) = res.picture(media) else { return container };
    let Some((img_w_px, img_h_px)) = res.image_size(media) else { return container };
    if img_w_px == 0 || img_h_px == 0 {
        return container;
    }

    // In Office, picture original dimensions are 1 px = 1 pt = 12700 EMU.
    let orig_w_emu = img_w_px as i64 * ibis_doc_model::EMU_PER_POINT;
    let orig_h_emu = img_h_px as i64 * ibis_doc_model::EMU_PER_POINT;

    let sx_f = (sx.max(1) as f64) / 100_000.0;
    let sy_f = (sy.max(1) as f64) / 100_000.0;

    let tile_w_emu = ((orig_w_emu as f64 * sx_f).round() as i64).max(ibis_doc_model::EMU_PER_POINT);
    let tile_h_emu = ((orig_h_emu as f64 * sy_f).round() as i64).max(ibis_doc_model::EMU_PER_POINT);

    let (dest_w_emu, dest_h_emu) = bounds_emu;

    let (base_x, base_y) = match align {
        ibis_doc_model::TileAlign::TopLeft => (0, 0),
        ibis_doc_model::TileAlign::Top => ((dest_w_emu - tile_w_emu) / 2, 0),
        ibis_doc_model::TileAlign::TopRight => (dest_w_emu - tile_w_emu, 0),
        ibis_doc_model::TileAlign::Left => (0, (dest_h_emu - tile_h_emu) / 2),
        ibis_doc_model::TileAlign::Center => ((dest_w_emu - tile_w_emu) / 2, (dest_h_emu - tile_h_emu) / 2),
        ibis_doc_model::TileAlign::Right => (dest_w_emu - tile_w_emu, (dest_h_emu - tile_h_emu) / 2),
        ibis_doc_model::TileAlign::BottomLeft => (0, dest_h_emu - tile_h_emu),
        ibis_doc_model::TileAlign::Bottom => ((dest_w_emu - tile_w_emu) / 2, dest_h_emu - tile_h_emu),
        ibis_doc_model::TileAlign::BottomRight => (dest_w_emu - tile_w_emu, dest_h_emu - tile_h_emu),
    };

    let anchor_x_emu = base_x + tx;
    let anchor_y_emu = base_y + ty;

    // The tiles, with the alternate ones mirrored if the fill says, as one SVG.
    if let Some((encoding, data)) = res.source(media) {
        let key = {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            (dest_w_emu, dest_h_emu, tile_w_emu, tile_h_emu, anchor_x_emu, anchor_y_emu, flip).hash(&mut hasher);
            (media, hasher.finish())
        };
        let found = res.clipped.borrow().get(&key).cloned();
        let image = found.unwrap_or_else(|| {
            let layout = crate::picture_svg::TileLayout { width: tile_w_emu as f64, height: tile_h_emu as f64, x: anchor_x_emu as f64, y: anchor_y_emu as f64, flip_x: matches!(flip, ibis_doc_model::TileFlip::X | ibis_doc_model::TileFlip::Xy), flip_y: matches!(flip, ibis_doc_model::TileFlip::Y | ibis_doc_model::TileFlip::Xy) };
            let svg = crate::picture_svg::styled_picture(&data, encoding, dest_w_emu, dest_h_emu, None, ibis_doc_model::Crop::default(), None, Some(layout), &Default::default());
            // picture-source-ok: the document's own picture of an image, with the compressed bytes shared with the model, or a derived one kept in a picture cache of `Resources`.
            let image = Arc::new(Image::from_bytes(ImageFormat::Svg, svg));
            res.clipped.borrow_mut().insert(key, image.clone());
            image
        });
        return container.child(body_picture::img(res.svg_picture(image)).absolute().size_full().object_fit(ObjectFit::Fill));
    }
    let tile_w_px = tile_w_emu as f32 * scale;
    let tile_h_px = tile_h_emu as f32 * scale;
    let anchor_x_px = anchor_x_emu as f32 * scale;
    let anchor_y_px = anchor_y_emu as f32 * scale;
    let dest_w_px = dest_w_emu as f32 * scale;
    let dest_h_px = dest_h_emu as f32 * scale;

    let first_col = ((-anchor_x_px) / tile_w_px).floor() as i32;
    let last_col = ((dest_w_px - anchor_x_px) / tile_w_px).ceil() as i32;
    let first_row = ((-anchor_y_px) / tile_h_px).floor() as i32;
    let last_row = ((dest_h_px - anchor_y_px) / tile_h_px).ceil() as i32;

    let col_count = (last_col - first_col).max(0) as usize;
    let row_count = (last_row - first_row).max(0) as usize;
    if col_count * row_count > 10_000 {
        return container;
    }

    let mut grid = div().absolute().size_full();
    for row in first_row..last_row {
        for col in first_col..last_col {
            let x = anchor_x_px + col as f32 * tile_w_px;
            let y = anchor_y_px + row as f32 * tile_h_px;
            grid = grid.child(
                body_picture::img(image.clone())
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(tile_w_px))
                    .h(px(tile_h_px))
                    .object_fit(ObjectFit::Fill),
            );
        }
    }
    container.child(grid)
}

/// The slide background and the layout's and master's shapes.
pub fn slide_backdrop(slide: &Slide, scale: f32, res: &Resources) -> Div {
    crate::picture_cache::begin_frame_for_element();
    slide_backdrop_content(slide, scale, res).child(release_dropped_on_paint())
}

/// Takes the pictures the caches dropped (a document closed, a picture made room for another) out of the window's sprite atlas. The shell's root view calls it
/// every frame, so what a closed document held leaves the graphics card at the next frame (#323 B08). The caches are the application's, so the window that draws first takes the pictures out of every
/// window's atlas; a picture that a window still draws stays in its atlas until it does not (`Window::drop_image`, K0414).
pub fn release_dropped_pictures(window: &mut Window, cx: &mut App) {
    for image in crate::picture_cache::take_dropped() {
        cx.drop_image(image, Some(&mut *window));
    }
}

/// A box with nothing to draw that, when painted, takes the pictures the caches dropped out of the window's sprite atlas (`Window::drop_image`), so a texture
/// dropped from a cache does not stay on the graphics card (#323).
pub fn release_dropped_on_paint() -> impl IntoElement {
    canvas(|_, _, _| {}, |_, _, window, cx| release_dropped_pictures(window, cx))
    .absolute()
    .size_0()
}

fn slide_backdrop_content(slide: &Slide, scale: f32, res: &Resources) -> Div {
    // (The shapes of the slide are drawn after its backdrop: their text wraps round what this slide says.)
    res.set_wrap(slide);
    let is_sheet = slide.shapes.iter().any(|s| matches!(s.kind, ShapeKind::Sheet(_)));
    if res.print && matches!(&slide.background, Fill::Solid(c) if c.alpha.is_opaque() && c.rgb == ibis_doc_model::Rgb(0xFFFFFF)) && is_sheet {
        return div().absolute().size_full().top_0().left_0();
    }
    let fill_layer = match &slide.background {
        Fill::TileImage { media, tx, ty, sx, sy, flip, align } => {
            let size = slide.size.unwrap_or(ibis_doc_model::EmuSize {
                width: 12_192_000,
                height: 6_858_000,
            });
            div().absolute().size_full().top_0().left_0().child(tile_fill_element(
                *media,
                *tx,
                *ty,
                *sx,
                *sy,
                *flip,
                *align,
                (size.width, size.height),
                scale,
                res,
            ))
        }
        Fill::Blip(blip) => {
            let size = slide.size.unwrap_or(ibis_doc_model::EmuSize { width: 12_192_000, height: 6_858_000 });
            let frame = EmuRect { x: 0, y: 0, width: size.width, height: size.height };
            let base = div().absolute().size_full().top_0().left_0().overflow_hidden();
            match blip_fill_image(blip, None, (false, false), frame, res) {
                Some(image) => base.child(body_picture::img(res.svg_picture(image)).absolute().size_full().object_fit(ObjectFit::Fill)),
                None => with_fill(base, &slide.background, res),
            }
        }
        _ => with_fill(div().absolute().size_full().top_0().left_0(), &slide.background, res),
    };
    // A pattern's cells over the whole slide, from its corner.
    let color_mode = res.color_mode;
    let fill_layer = match &slide.background {
        pattern @ Fill::Pattern { .. } => {
            let pattern = pattern.clone();
            fill_layer.child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let (o, s) = (bounds.origin, bounds.size);
                        let rect = vec![o, point(o.x + s.width, o.y), point(o.x + s.width, o.y + s.height), point(o.x, o.y + s.height)];
                        paint_pattern(window, &pattern, &[rect], o, scale);
                    },
                )
                .absolute()
                .size_full(),
            )
        }
        gradient if crate::gradient::is_gradient(gradient) => {
            let gradient = gradient.clone();
            fill_layer.child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let (o, s) = (bounds.origin, bounds.size);
                        let (w, h) = (f32::from(s.width), f32::from(s.height));
                        let rect = vec![(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
                        crate::gradient::paint_gradient_color_mode(window, &gradient, &[rect], (w, h), 1.0, color_mode, &|pts| {
                            pts.iter().map(|&(x, y)| point(o.x + px(x), o.y + px(y))).collect()
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
        }
        _ => fill_layer,
    };
    // PowerPoint composites any non-opaque slide background (semi-transparent gradient/solid/picture or Fill::None)
    // over a white slide paper base so dark workspace backgrounds never bleed through (K0265 R5 / T04 / T08).
    // Opaque solid fills already cover the whole slide; printed XLSX sheets preserve the existing white-skip contract (T14).
    let needs_white_paper = !(res.print && is_sheet) && !matches!(&slide.background, Fill::Solid(c) if c.alpha.is_opaque());
    let base = if needs_white_paper {
        div().absolute().size_full().top_0().left_0().bg(white()).child(fill_layer)
    } else {
        fill_layer
    };
    base
        .overflow_hidden()
        .children(slide.shown_backdrop().iter().map(|shape| shape_element(shape, shape.frame, scale, res, None)))
}

/// A shape drawn at `frame` (which may differ from `shape.frame` while it is
/// dragged). `text` replaces the drawn text, for the in-place text field.
pub fn shape_element(
    shape: &Shape,
    frame: EmuRect,
    scale: f32,
    res: &Resources,
    text: Option<AnyElement>,
) -> AnyElement {
    shape_element_with_positions(shape, frame, scale, res, text, None)
}

ibis_tls::thread_local! {
    /// Pixels an EMU is in the picture being made now (the `scale` of the shape being drawn): a picture whose own size is not known (a metafile) is rasterized to
    /// as many pixels as that shows (see `picture_svg::unknown_size_px`).
    static OUTPUT_PX_PER_EMU: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
    static RECORD_TABLE_CELLS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static RECORDED_TEXT_BOXES: std::cell::RefCell<Vec<(ibis_doc_model::TextBody, crate::rich_text::TextPositions)>> = const { std::cell::RefCell::new(Vec::new()) };
    static RECORDED_CELLS: std::cell::RefCell<Vec<(ibis_doc_model::ShapeId, std::collections::HashMap<(usize, usize), crate::rich_text::TextPositions>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Device pixels an EMU is for a picture drawn now: the shape's `scale` times two (the retina factor `picture_at_size` counts on; a PNG's width, a window's zoom). 0 when
/// the page is drawn for a PDF (`res.exact`): its pictures are as large as PowerPoint's PDF has them, 100 pixels an inch for a picture of unknown size.
fn device_px_per_emu(res: &Resources) -> f64 {
    if res.exact { 0.0 } else { f64::from(OUTPUT_PX_PER_EMU.with(std::cell::Cell::get)) * f64::from(ibis_office_base::picture_cache::display_scale()) }
}

/// The share of `device_px_per_emu` that matters to a picture of this frame width, in steps of 64 pixels up to the 2048 it is made at most: the cache keys of the pictures
/// made for it carry it, so a picture made for a small zoom is not taken for a large one.
fn device_bucket(frame_width: i64, res: &Resources) -> u32 {
    ((frame_width as f64 * device_px_per_emu(res)).min(2048.0) / 64.0).ceil() as u32
}

ibis_tls::thread_local! {
    /// The lines of the shapes painted from now on keep their widths (see [`exact_lines`]).
    static EXACT_LINES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the lines painted from now on keep the width they have, as a PDF printed on a paper takes them (`--print-paper`: the printer draws a line in whole pixels of its
/// own, from the width in points; `pdf_vector::printed_line_width`). Off by default: on the screen a line is at least one device pixel wide, and its width is a whole number of them.
pub fn exact_lines(on: bool) {
    EXACT_LINES.with(|r| r.set(on));
}

/// The width of a line in EMU: the Office thinnest (`Stroke::drawn_width`) when it is thinner on the screen; as the file has it when the lines are exact (a printer draws the width
/// the file states: a 0.1 pt line is a thin line there, not 0.14 pt), except `w="0"`, which is the thinnest.
fn line_emu(stroke: &Stroke) -> f32 {
    if EXACT_LINES.with(|r| r.get()) && stroke.width > 0 { stroke.width as f32 } else { stroke.drawn_width() as f32 }
}

/// The least width of a line in pixels of the window when the device has `sf` pixels to one of them: one device pixel, or none when the lines are exact.
fn line_floor(sf: f32) -> f32 {
    if EXACT_LINES.with(|r| r.get()) { 0.0 } else { 1.0 / sf }
}

/// Whether the tables painted from now on record where the text of their cells with a link is (for the links of a PDF); off by default.
pub fn record_table_cells(on: bool) {
    RECORD_TABLE_CELLS.with(|r| r.set(on));
    RECORDED_CELLS.with(|l| l.borrow_mut().clear());
    RECORDED_TEXT_BOXES.with(|l| l.borrow_mut().clear());
}

/// Whether the pages of a document painted from now on record where the text of their text boxes with a link is (the same switch as `record_table_cells`).
pub fn recording_links() -> bool {
    RECORD_TABLE_CELLS.with(|r| r.get())
}

/// A text box of a document's page painted with its text's positions (for its links in a PDF): the box's text and where it was painted.
pub fn record_text_box(body: ibis_doc_model::TextBody, positions: crate::rich_text::TextPositions) {
    RECORDED_TEXT_BOXES.with(|l| l.borrow_mut().push((body, positions)));
}

/// The text boxes recorded since the last call.
pub fn take_recorded_text_boxes() -> Vec<(ibis_doc_model::TextBody, crate::rich_text::TextPositions)> {
    RECORDED_TEXT_BOXES.with(|l| std::mem::take(&mut *l.borrow_mut()))
}

/// The cells recorded since the last call, by their table's shape: each (row, column) with the positions of its text.
pub fn take_recorded_table_cells() -> Vec<(ibis_doc_model::ShapeId, std::collections::HashMap<(usize, usize), crate::rich_text::TextPositions>)> {
    RECORDED_CELLS.with(|l| std::mem::take(&mut *l.borrow_mut()))
}

/// `shape_element`, recording where the shape's text is painted in
/// `positions` (for the caret and clicks while the text is edited).
pub fn shape_element_with_positions(
    shape: &Shape,
    frame: EmuRect,
    scale: f32,
    res: &Resources,
    text: Option<AnyElement>,
    positions: Option<&crate::rich_text::TextPositions>,
) -> AnyElement {
    OUTPUT_PX_PER_EMU.with(|c| c.set(scale));
    // A leaning shape (the slide show's ライト スピード): its fill and outline are painted as paths that lean, then its text, leaning too.
    if SHEAR.with(std::cell::Cell::get) != 0.0
        && let ShapeKind::Auto(auto) = &shape.kind
        && (auto.fill != Fill::None || auto.stroke.is_some())
    {
        return sheared_shape(shape, auto, frame, scale, res, text, positions);
    }
    let container = place(div(), frame, scale);
    // The text rectangle: the geometry's (the frame for a text box),
    // flipped with the shape.
    let (fw, fh) = (frame.width as f64, frame.height as f64);
    let (mut l, mut t, mut r, mut b) = match &shape.kind {
        ShapeKind::Auto(auto) => auto.geometry.text_rect(fw, fh),
        _ => (0.0, 0.0, fw, fh),
    };
    if shape.flip_h {
        (l, r) = (fw - r, fw - l);
    }
    if shape.flip_v {
        (t, b) = (fh - b, fh - t);
    }
    let set_as_vert;
    let body = match shape.text_body() {
        Some(b) if eavert_set_as_vert(shape, b) => {
            set_as_vert = TextBody { vertical: false, vertical_kind: Default::default(), sideways: 5_400_000, ..b.clone() };
            Some(&set_as_vert)
        }
        other => other,
    };
    // East Asian vertical writing bent to 四角: PowerPoint's PDF (a probe of `eaVert` with 四角, 40 pt) has the text level, left to right, its East Asian characters turned a quarter turn
    // counter-clockwise and the others upright, stretched over the frame: the writing's quarter turn is taken off and its characters stand up the other way (#325).
    let eavert_plain;
    let body = match body {
        Some(b) if b.vertical && b.vertical_kind == ibis_doc_model::VerticalKind::EastAsian && b.warp.as_deref() == Some("textPlain") && b.sideways == 0 => {
            eavert_plain = TextBody { vertical: false, stand_ccw: true, ..b.clone() };
            Some(&eavert_plain)
        }
        other => other,
    };
    // A text bent to 四角 does not keep the quarter turn of `vert` and `vert270`: PowerPoint's PDFs put `vert` as level text stretched over the frame, and `vert270` as
    // that text turned half a turn (the writing's quarter turn is taken off, as its glyphs are stood up).
    let plain_unturned;
    let body = match body {
        Some(b) if !b.vertical && b.sideways != 0 && b.warp.as_deref() == Some("textPlain") => {
            plain_unturned = TextBody { sideways: (b.sideways - 5_400_000).rem_euclid(21_600_000), ..b.clone() };
            Some(&plain_unturned)
        }
        other => other,
    };
    let text_turn = body.and_then(|body| text_turn(shape, body, (l, t, r, b), frame, scale));
    // Turned a quarter turn (`vert`), the text is laid out in the rectangle
    let sideways = body.is_some_and(|b| (quarter_turn(b).rem_euclid(10_800_000) == 5_400_000) != (b.upright && upright_swaps(shape.rotation)));
    let (cx, cy) = ((l + r) / 2.0, (t + b) / 2.0);
    let (w, h) = if sideways { (b - t, r - l) } else { (r - l, b - t) };
    let is_1d_line = match &shape.kind {
        ShapeKind::Auto(auto) => match &auto.geometry {
            Geometry::Formula(f) => matches!(f.preset.as_deref(), Some("line" | "lineInv" | "straightConnector1")),
            _ => false,
        },
        ShapeKind::Line(_) => true,
        _ => false,
    };
    // A text rectangle with no area on a shape that has one (`a:rect l="0" t="0" r="0" b="0"` of a custom geometry, as LibreOffice
    // and others write it) is a point: the text is not wrapped and starts there, as in PowerPoint's output. A shape with no width or
    // height of its own draws no text (xlsx).
    let degenerate_rect = !is_1d_line && fw > 0.0 && fh > 0.0 && w <= 0.0 && h <= 0.0;
    let is_point_text = (is_1d_line || degenerate_rect) && w <= 0.0 && h <= 0.0;
    let caller_text = text.is_some();
    let lay_out = |body: Option<&TextBody>, positions: Option<&crate::rich_text::TextPositions>| -> Option<AnyElement> {
        // Edited text is laid out even when empty, for its caret.
        let body = body.filter(|b| !b.is_empty() || positions.is_some())?;
        if !is_1d_line && !degenerate_rect && (w <= 0.0 || h <= 0.0) && positions.is_none() {
            return None;
        }
        let (body, max_w) = if is_point_text {
            let mut modified = body.clone();
            modified.insets = ibis_doc_model::Insets::default();
            modified.wrap = false;
            (std::borrow::Cow::Owned(modified), Some(0.0))
        } else if is_1d_line {
            let mut modified = body.clone();
            modified.wrap = false;
            (std::borrow::Cow::Owned(modified), None)
        } else {
            // Turned a quarter turn by `vert`, the insets stay on the
            // shape's sides (PowerPoint's PDF: `lIns` is still at the left
            // of the shape), so they are given to the turned layout turned
            // back.
            let quarter = quarter_turn(body).rem_euclid(21_600_000);
            let turned_insets = (quarter == 5_400_000 || quarter == 16_200_000) && !(body.upright && upright_swaps(shape.rotation));
            let turned = turned_insets.then(|| {
                let mut b = body.clone();
                let i = body.insets;
                b.insets = if quarter == 5_400_000 {
                    ibis_doc_model::Insets { left: i.top, top: i.right, right: i.bottom, bottom: i.left }
                } else {
                    ibis_doc_model::Insets { left: i.bottom, top: i.left, right: i.top, bottom: i.right }
                };
                b
            });
            let fitted = fit_insets(turned.as_ref().unwrap_or(body), w, h);
            let b = match (fitted, turned) {
                (Some(f), _) => std::borrow::Cow::Owned(f),
                (None, Some(t)) => std::borrow::Cow::Owned(t),
                (None, None) => std::borrow::Cow::Borrowed(body),
            };
            (b, Some(w))
        };
        let has_stroke = match &shape.kind {
            ShapeKind::Auto(auto) => auto.stroke.is_some(),
            ShapeKind::Line(_) => true,
            _ => false,
        };
        let origin_x = if has_stroke {
            None
        } else {
            let text_left = (cx - w / 2.0) as f32 * scale;
            Some(frame.x as f32 * scale + text_left)
        };
        // (The top of the text's rectangle, unrounded, for a worksheet shape's text: `text_body_element`.)
        let origin_y = Some(frame.y as f32 * scale + (cy - h / 2.0) as f32 * scale);
        // A shape without a fill has nothing but its line and text to throw a shadow: the shape's shadow falls on the text (the runs with none of their own).
        let shadowed;
        let body: &TextBody = match &shape.kind {
            ShapeKind::Auto(auto) if auto.fill == Fill::None && let Some(shadow) = auto.shadow && body.paragraphs.iter().any(|p| p.runs.iter().any(|r| r.style.shadow.is_none())) => {
                let mut with_shadow = body.as_ref().clone();
                for run in with_shadow.paragraphs.iter_mut().flat_map(|p| p.runs.iter_mut()) {
                    run.style.shadow.get_or_insert(shadow);
                }
                shadowed = with_shadow;
                &shadowed
            }
            _ => &body,
        };
        let quarter = quarter_turn(body).rem_euclid(21_600_000);
        let obstacles = if is_point_text || is_1d_line || !matches!(quarter, 0 | 5_400_000 | 16_200_000) { None } else { res.wrap_rects(shape, (l, t, r, b), quarter, body.insets, scale) };
        Some(text_body_element(body, max_w, Some(h), scale, res, positions, text_turn, origin_x, origin_y, obstacles).into_any_element())
    };
    let text = text.or_else(|| lay_out(body, positions));
    // The text goes in the text rectangle.
    let clip_text = body.is_some_and(|b| b.clip && b.warp.is_none());
    // Cut at the shape's edge, not the text rectangle's. The text of a turned shape is painted turned about the frame's middle, and the cut can only be
    // upright: it is the box round the turned frame (the frame itself unturned, the frame on its side at a quarter turn), so no letter inside the turned
    // shape is cut (a turned text box of the document screen had its first letters cut by the upright frame: "xt" for "Text", #365).
    let (grow_x, grow_y) = if clip_text && shape.rotation.rem_euclid(21_600_000) != 0 {
        let turn = (shape.rotation as f64 / 60_000.0).to_radians();
        let (s, c) = (turn.sin().abs(), turn.cos().abs());
        ((((fw * c + fh * s) - fw) / 2.0).max(0.0) as f32 * scale, (((fw * s + fh * c) - fh) / 2.0).max(0.0) as f32 * scale)
    } else {
        (0.0, 0.0)
    };
    // The upright cut can only be the box round the turned frame: what it lets through in that box's corners (the lines of a text box turned 45° that run out of it)
    // is cut by the turned frame itself, on the GPU (`TurnedClipped`, gpui's `with_turned_clip`; #365).
    let turned_cut = (clip_text && shape.rotation.rem_euclid(21_600_000) != 0).then(|| ((fw as f32 * scale, fh as f32 * scale), (shape.rotation as f32 / 60_000.0).to_radians()));
    let in_rectangle = |text: AnyElement| -> AnyElement {
        let cell = div()
            .absolute()
            .left(px((cx - w / 2.0) as f32 * scale + grow_x))
            .top(px((cy - h / 2.0) as f32 * scale + grow_y))
            .w(px(w.max(0.0) as f32 * scale))
            .h(px(h.max(0.0) as f32 * scale))
            .child(text);
        let clip = div().absolute().left(px(-grow_x)).top(px(-grow_y)).w(px(fw as f32 * scale + 2.0 * grow_x)).h(px(fh as f32 * scale + 2.0 * grow_y));
        match (clip_text, turned_cut) {
            (true, Some((size, radians))) => TurnedClipped { child: clip.overflow_hidden().child(cell).into_any_element(), size, radians }.into_any_element(),
            (true, None) => clip.overflow_hidden().child(cell).into_any_element(),
            _ => clip.child(cell).into_any_element(),
        }
    };
    // The shadow of a shape with a fill that is see-through is that of its whole silhouette, the text with it: Office paints the text's shadow (at the shadow's
    // own alpha, over the fill's shadow, which has the fill's alpha too) under the fill, so the letters show through the fill darker (PowerPoint's, Excel's and
    // Word's PNG of #365 T24: a 50 % red box with a 50 % black shadow, the letters' shadow (175, 47, 47) under the box's (223, 95, 95)). It is the text again in
    // the shadow's colour, moved by the shadow's offset and blurred as a run's shadow is (`rich_text::text_shadow_offsets`), painted before the shape.
    let text_shadow: Vec<Div> = match (&shape.kind, body) {
        (ShapeKind::Auto(auto), Some(body)) if !caller_text && res.color_mode != ColorMode::HighContrast && throws_letters_shadow(shape) => {
            match auto.shadow.filter(|s| !s.has_transform()) {
                Some(s) => {
                    let mut copy = body.clone();
                    for run in copy.paragraphs.iter_mut().flat_map(|p| p.runs.iter_mut()) {
                        let style = &mut run.style;
                        (style.color, style.color_theme, style.fill, style.highlight, style.outline, style.glow, style.shadow, style.border) = (Some(s.color.rgb), None, None, None, None, None, None, None);
                    }
                    let (dx, dy, blur, _) = shadow_parts(s, scale);
                    let offsets = crate::rich_text::text_shadow_offsets(blur);
                    let opacity = 1.0 - (1.0 - s.color.alpha.fraction()).powf(1.0 / offsets.len() as f32);
                    offsets
                        .into_iter()
                        .filter_map(|(ox, oy)| lay_out(Some(&copy), None).map(|t| div().absolute().left(px(dx + ox)).top(px(dy + oy)).size_full().opacity(opacity).child(in_rectangle(t))))
                        .collect()
                }
                None => Vec::new(),
            }
        }
        _ => Vec::new(),
    };
    let text = text.map(in_rectangle);
    match &shape.kind {
        ShapeKind::TextBox(_) => container.children(text).into_any_element(),
        ShapeKind::Auto(auto) if !text_shadow.is_empty() => {
            div().absolute().left_0().top_0().child(place(div(), frame, scale).children(text_shadow)).child(auto_shape(container, shape, auto, frame, scale, res).children(text)).into_any_element()
        }
        ShapeKind::Auto(auto) => auto_shape(container, shape, auto, frame, scale, res).children(text).into_any_element(),
        ShapeKind::Picture(picture) => match res.has_picture(picture.media) {
            true => picture_element(container, shape, picture, frame, scale, res).into_any_element(),
            // A picture that cannot be drawn keeps its place visible.
            false => {
                let format = res.formats.get(&picture.media).copied().unwrap_or(MediaFormat::Other);
                placeholder_element(container, &Placeholder::Picture(format), frame, scale).into_any_element()
            }
        },
        ShapeKind::Line(stroke) => line_element(shape, stroke.clone(), frame, scale, res.color_mode).into_any_element(),
        // A SmartArt graphic's shapes are drawn on their own.
        ShapeKind::Placeholder(Placeholder::Diagram) => container.into_any_element(),
        ShapeKind::Placeholder(kind) => placeholder_element(container, kind, frame, scale).into_any_element(),
        ShapeKind::Chart(chart) => container.child(crate::chart_view::chart_element(chart, frame, scale, res)).into_any_element(),
        // A table's rotation and flip are not applied (PowerPoint draws it upright, as measured by PTBL-00251 to 00255).
        ShapeKind::Table(table) => {
            // The PDF's links over the text of cells (`record_table_cells`): where the text of each cell with a link is painted.
            if RECORD_TABLE_CELLS.with(std::cell::Cell::get) {
                let mut recorded = std::collections::HashMap::new();
                for (r, row) in table.rows.iter().enumerate() {
                    for (c, cell) in row.cells.iter().enumerate() {
                        if cell.text.paragraphs.iter().any(|p| p.runs.iter().any(|run| run.style.link.is_some())) {
                            recorded.insert((r, c), crate::rich_text::TextPositions::default());
                        }
                    }
                }
                if !recorded.is_empty() {
                    let element = crate::table_view::table_element_recording(table, frame, scale, res, None, Some(&recorded));
                    RECORDED_CELLS.with(|l| l.borrow_mut().push((shape.id, recorded)));
                    return container.child(element).into_any_element();
                }
            }
            container.child(crate::table_view::table_element(table, frame, scale, res)).into_any_element()
        }
        ShapeKind::Sheet(sheet) => container.child(format_hooks::sheet_element(sheet, frame, scale, res)).into_any_element(),
        ShapeKind::Page { document, index } => container.child(format_hooks::page_element(document, *index, frame, scale, res)).into_any_element(),
        ShapeKind::Slicer(slicer) => container.child(format_hooks::slicer_element(slicer, frame, scale)).into_any_element(),
        ShapeKind::Timeline(timeline) => container.child(format_hooks::timeline_element(timeline, frame, scale)).into_any_element(),
        ShapeKind::Control(control) => container.child(format_hooks::control_element(control, frame, scale)).into_any_element(),
    }
}

/// `body` with insets that fit a `w` by `h` text rectangle, if its own do
/// not: insets wider than the rectangle keep the middle of the space between
/// them and shrink until the text has the whole rectangle, as PowerPoint
/// centres text in a box narrower than its insets (a 0.14 in box with 0.1 in
/// insets). `None` if the insets fit.
fn fit_insets(body: &TextBody, w: f64, h: f64) -> Option<TextBody> {
    let fit = |a: i64, b: i64, size: f64| -> Option<(i64, i64)> {
        if (a + b) as f64 <= size || size <= 0.0 {
            return None;
        }
        let middle = ((a as f64 + size - b as f64) / 2.0).clamp(0.0, size);
        let half = middle.min(size - middle);
        Some(((middle - half).round() as i64, (size - middle - half).round() as i64))
    };
    let i = body.insets;
    let across = fit(i.left, i.right, w);
    let down = fit(i.top, i.bottom, h);
    if across.is_none() && down.is_none() {
        return None;
    }
    let mut body = body.clone();
    if let Some((l, r)) = across {
        (body.insets.left, body.insets.right) = (l, r);
    }
    if let Some((t, b)) = down {
        (body.insets.top, body.insets.bottom) = (t, b);
    }
    Some(body)
}

/// How a shape's text is turned, as PowerPoint turns it (measured on its
/// PDF: the glyphs' angles in the shapes of the PXFM coverage tests): with
/// the shape's rotation, about the shape's middle; a shape flipped upside
/// down has its text turned half a turn more (a flip left to right does
/// not turn it), and `bodyPr/@rot` and `vert` turn it more, about the
/// middle of its rectangle (`rect`, frame EMU, already flipped). Upright
/// text (`upright`) turns with neither the shape nor its flips: its
/// rectangle's middle goes round with the shape, the text stays level
/// there (laid out in the rectangle turned a quarter turn when the shape
/// is turned nearer a quarter turn than level, `upright_swaps`). `None`
/// when it is not turned.
/// Whether upright text in a shape turned `rotation` is laid out in its
/// rectangle turned a quarter turn: when the shape is nearer upright on its
/// side (measured: 90° and 270° do, 30°, 135° and 180° do not).
fn upright_swaps(rotation: i32) -> bool {
    let a = rotation.rem_euclid(10_800_000);
    (2_700_000..8_100_000).contains(&a)
}

/// How far the text is turned as a whole for `vert`: East Asian vertical
/// writing is laid out as the text turned a quarter turn clockwise (`vert`),
/// with its East Asian characters drawn upright.
fn quarter_turn(body: &TextBody) -> i32 {
    if body.vertical && matches!(body.vertical_kind, ibis_doc_model::VerticalKind::EastAsian | ibis_doc_model::VerticalKind::Mongolian) {
        5_400_000
    } else {
        body.sideways
    }
}

/// East Asian vertical writing (`eaVert`) in a shape turned by exactly a quarter turn (90 or 270 degrees, whole 60000ths) that, with
/// the body's turn (`bodyPr@rot`) and the quarter turn of the writing, comes to a whole turn, is set as the whole text turned a quarter (`vert`):
/// its characters turn with it and so stand upright, as ordinary horizontal text. PowerPoint draws it so (the matrices 1 to 4 of
/// test/editing/pptx-text-turn-matrix*.pptx, shape rot x bodyPr rot with E = their sum): shape 270 / body 0, shape 90 / body 180: upright, lines
/// running down; 0 / 270 and 180 / 90 (shapes not a quarter turned) and every shape turned 1 to 4 degrees off a quarter (89, 91, 269, 271, 88, 92 ...,
/// with the body's turn making E=270) keep the kanji lying on their side (E=270 of the writing's own turn); E other than 270 follows the plain sum for
/// every shape. Compared in whole 60000ths, as the file says them. (Not a flipped shape, nor upright text: no measure.)
fn eavert_set_as_vert(shape: &Shape, body: &TextBody) -> bool {
    body.vertical
        && body.vertical_kind == ibis_doc_model::VerticalKind::EastAsian
        && !body.upright
        && !shape.flip_v
        && matches!(shape.rotation.rem_euclid(21_600_000), 5_400_000 | 16_200_000)
        && (shape.rotation + body.rotation + 5_400_000).rem_euclid(21_600_000) == 0
}

/// A turned text box's text, cut to the box turned (`size` in pixels, turned `radians` clockwise about the middle of the element, which is the upright box round
/// it): the glyphs painted in it are cut by gpui's `with_turned_clip` (#365: a text box turned 45° showed the lines that ran out of it in the corners of the
/// upright box round it).
struct TurnedClipped {
    child: AnyElement,
    size: (f32, f32),
    radians: f32,
}

impl IntoElement for TurnedClipped {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for TurnedClipped {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        self.child.prepaint(window, cx);
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        let center = bounds.center();
        let clip = TurnedClip::new([f32::from(center.x), f32::from(center.y)], self.size.0, self.size.1, self.radians);
        window.with_turned_clip(Some(clip), |window| self.child.paint(window, cx));
    }
}

/// Whether the shadow of this shape falls on its letters under the fill: a see-through solid fill with a shadow that is not sheared or scaled (the text again in the shadow's
/// colour, painted before the shape: `shape_element_with_positions`). A text a caller lays out and gives (a Word text box set as the body, #402) is not drawn again
/// in the shadow's colour, so the document leaves the text of such a shape to the shape's own.
pub fn throws_letters_shadow(shape: &Shape) -> bool {
    matches!(&shape.kind, ShapeKind::Auto(auto) if matches!(&auto.fill, Fill::Solid(fill) if !fill.alpha.is_opaque()) && auto.shadow.is_some_and(|s| !s.has_transform()))
}

fn text_turn(shape: &Shape, body: &TextBody, rect: (f64, f64, f64, f64), frame: EmuRect, scale: f32) -> Option<crate::rich_text::TextTurn> {
    text_turn_of(shape.rotation, shape.flip_v, body, rect, (frame.width as f64, frame.height as f64), scale)
}

fn text_turn_of(rotation: i32, flip_v: bool, body: &TextBody, (l, t, r, b): (f64, f64, f64, f64), (fw, fh): (f64, f64), scale: f32) -> Option<crate::rich_text::TextTurn> {
    let degrees = |v: i32| v.rem_euclid(21_600_000) as f32 / 60_000.0;
    let shape_turn = degrees(rotation);
    // Upright text is turned back as much as the shape turns it.
    let flip_turn = if body.upright { 360.0 - shape_turn } else if flip_v { 180.0 } else { 0.0 };
    let text = (degrees(body.rotation) + degrees(quarter_turn(body)) + flip_turn) % 360.0;
    let shear = SHEAR.with(std::cell::Cell::get);
    // East Asian vertical writing whose turns add up to a whole turn is still laid out as a column turned back: its characters stand up
    // by the turn the text is given (`upright_glyph`), which an unturned painting would not do.
    let columns = body.vertical && matches!(body.vertical_kind, ibis_doc_model::VerticalKind::EastAsian | ibis_doc_model::VerticalKind::Mongolian);
    if shape_turn == 0.0 && text == 0.0 && shear == 0.0 && !columns {
        return None;
    }
    let frame_offset = (((fw - l - r) / 2.0) as f32 * scale, ((fh - t - b) / 2.0) as f32 * scale);
    let shape_turned = (shape_turn != 0.0 || flip_v) && !body.upright;
    Some(crate::rich_text::TextTurn { text, shape: shape_turn, frame: frame_offset, shape_turned, shear, columns })
}

/// The text of a table cell (`cw` by `ch` EMU) whose text is turned (`a:tcPr@vert`): laid out as a shape's text is (its rectangle turned a
/// quarter turn when the writing is, the insets given turned back, the text turned about the cell's middle), in a box that fills the cell.
pub(crate) fn turned_cell_text(
    body: &TextBody,
    cw: f64,
    ch: f64,
    scale: f32,
    res: &Resources,
    positions: Option<&crate::rich_text::TextPositions>,
    origin_x: Option<f32>,
) -> Div {
    let turn = text_turn_of(0, false, body, (0.0, 0.0, cw, ch), (cw, ch), scale);
    let quarter = quarter_turn(body).rem_euclid(21_600_000);
    let sideways = quarter.rem_euclid(10_800_000) == 5_400_000;
    let (w, h) = if sideways { (ch, cw) } else { (cw, ch) };
    // A cell's insets stay on the cell's sides: the text is laid out turned in the cell less its insets, so along a `vert` line the top inset
    // comes first and the bottom one last (`vert270`: the bottom first), and across it the right inset is before the first line of `vert` (the
    // left before that of `vert270`). PowerPoint's PDF of K0145 X2 (`scripts/corpus/gen_k0145_pptx_vertical_cells.py`, and its cells with marT
    // 18 pt and the others 0): a `vert` line starts 18 pt down, a `vert270` one at the bottom, and a default cell's lines (marT, marB 3.6 pt)
    // are the row less 7.2 pt long.
    let mut turned = body.clone();
    let i = body.insets;
    match quarter {
        5_400_000 => turned.insets = ibis_doc_model::Insets { left: i.top, right: i.bottom, top: i.right, bottom: i.left },
        16_200_000 => turned.insets = ibis_doc_model::Insets { left: i.bottom, right: i.top, top: i.left, bottom: i.right },
        _ => {}
    }
    let b = fit_insets(&turned, w, h).unwrap_or(turned);
    let text = text_body_element(&b, Some(w), Some(h), scale, res, positions, turn, origin_x, None, None);
    div().absolute().left(px(((cw - w) / 2.0) as f32 * scale)).top(px(((ch - h) / 2.0) as f32 * scale)).w(px(w as f32 * scale)).h(px(h as f32 * scale)).child(text)
}

/// The shape is grown by half the glow's radius (fitted 0.48, read as `rad / 2`).
const GLOW_DILATE_PER_RADIUS: f32 = 0.5;
/// The Gaussian's deviation is a sixth of the glow's radius (fitted 0.17).
const GLOW_SIGMA_PER_RADIUS: f32 = 1.0 / 6.0;

/// The spread and blur, in pixels, of the box shadow drawn for a glow
/// `r` pixels wide. PowerPoint's glow of a filled shape is the shape grown by
/// `r / 2` and then blurred with a Gaussian of deviation `r / 6` (LibreOffice's
/// `GlowPrimitive2D` works the same way); fitted at once to the PDFs of 5, 10
/// and 20 pt glows (`tasks/doc/glow-measurements-20261030.md`, squared error
/// 0.021). The glow colour's alpha is applied to the finished shape.
pub fn glow_spread_blur(r: f32) -> (f32, f32) {
    (r * GLOW_DILATE_PER_RADIUS, r * GLOW_SIGMA_PER_RADIUS)
}

/// The outline of a rectangle, rounded rectangle or ellipse `w` by `h`
/// pixels: centred on its edge, half of it outside, as PowerPoint draws it.
/// A dashed rectangle's dashes are PowerPoint's "dash", four line widths
/// with gaps of three, starting at each corner (a dashed box on a slide of a
/// user's private presentation, against the PDF).
/// `at` is where the frame is meant to be on the slide (pixels, before
/// GPUI snaps the element to whole pixels).
fn outline_element(stroke: &Stroke, w: f32, h: f32, radius: Pixels, scale: f32, rect: bool, at: (f32, f32), mode: ColorMode) -> AnyElement {
    let width = f32::from(stroke_px(stroke, scale));
    let half = width / 2.0;
    let color = hsla_mode(stroke.color, mode);
    if stroke.dashed && rect {
        let (dash, gap) = ((width * 4.0).max(3.0), (width * 3.0).max(2.0));
        return canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let o = bounds.origin;
                // Each edge from its corner, a dash at a time.
                let mut edge = |x0: f32, y0: f32, len: f32, across: bool| {
                    let mut t = 0.0;
                    while t < len {
                        let l = dash.min(len - t);
                        let r = if across {
                            Bounds::new(point(o.x + px(x0 + t - half), o.y + px(y0 - half)), size(px(l + if t + l >= len { width } else { 0.0 }), px(width)))
                        } else {
                            Bounds::new(point(o.x + px(x0 - half), o.y + px(y0 + t - half)), size(px(width), px(l + if t + l >= len { width } else { 0.0 })))
                        };
                        window.paint_quad(fill(r, color));
                        t += dash + gap;
                    }
                };
                edge(0.0, 0.0, w, true);
                edge(0.0, h, w, true);
                edge(0.0, 0.0, h, false);
                edge(w, 0.0, h, false);
            },
        )
        .absolute()
        .left_0()
        .top_0()
        .w(px(w))
        .h(px(h))
        .into_any_element();
    }
    let inset = stroke.alignment == ibis_doc_model::LineAlignment::Inset;
    if rect && !stroke.dashed {
        // Each edge of the outline on the pixels nearest to where it is
        // meant to be, as PowerPoint puts it, not from the element's
        // snapped corner (a pixel off on one side or the other).
        return canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let sf = window.scale_factor();
                let dev = |v: f32| (v * sf).round() / sf;
                let exact = exact_origin(bounds.origin, at, sf);
                let (ox, oy) = (f32::from(exact.x), f32::from(exact.y));
                let (l, r) = if inset {
                    (dev(ox), dev(ox + w))
                } else {
                    (dev(ox - half), dev(ox + w + half))
                };
                let (t, b) = if inset {
                    (dev(oy), dev(oy + h))
                } else {
                    (dev(oy - half), dev(oy + h + half))
                };
                let th = (if EXACT_LINES.with(|r| r.get()) { width } else { dev(width) }).max(line_floor(sf)).min((r - l) / 2.0).min((b - t) / 2.0);
                let quad = |x: f32, y: f32, qw: f32, qh: f32| fill(Bounds::new(point(px(x), px(y)), size(px(qw), px(qh))), color);
                window.paint_quad(quad(l, t, r - l, th));
                window.paint_quad(quad(l, b - th, r - l, th));
                window.paint_quad(quad(l, t + th, th, b - t - 2.0 * th));
                window.paint_quad(quad(r - th, t + th, th, b - t - 2.0 * th));
            },
        )
        .absolute()
        .left_0()
        .top_0()
        .w(px(w))
        .h(px(h))
        .into_any_element();
    }
    if !stroke.dashed {
        let stroke_half = if inset { px(0.) } else { px(half) };
        return canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let sf = window.scale_factor();
                let dev = |v: f32| (v * sf).round() / sf;
                let exact = exact_origin(bounds.origin, at, sf);
                let (ox, oy) = (f32::from(exact.x), f32::from(exact.y));
                let (l, r) = if inset {
                    (dev(ox), dev(ox + w))
                } else {
                    (dev(ox - half), dev(ox + w + half))
                };
                let (t, b) = if inset {
                    (dev(oy), dev(oy + h))
                } else {
                    (dev(oy - half), dev(oy + h + half))
                };
                let quad_bounds = Bounds::new(point(px(l), px(t)), size(px(r - l), px(b - t)));
                let border_widths = Edges::all(px((if EXACT_LINES.with(|r| r.get()) { width } else { dev(width) }).max(line_floor(sf))));
                window.paint_quad(quad(quad_bounds, radius + stroke_half, transparent_black(), border_widths, color, BorderStyle::default()));
            },
        )
        .absolute()
        .left_0()
        .top_0()
        .w(px(w))
        .h(px(h))
        .into_any_element();
    }
    div()
        .absolute()
        .left(px(-half))
        .top(px(-half))
        .w(px(w + width))
        .h(px(h + width))
        .rounded(radius + px(half))
        .border(px(width))
        .border_color(color)
        .when(stroke.dashed, |d| d.border_dashed())
        .into_any_element()
}

/// Stroke width on screen. GPUI's path rasterizer drops paths thinner than a
/// pixel, so thin lines are drawn one pixel wide (as PowerPoint does too).
fn stroke_px(stroke: &Stroke, scale: f32) -> Pixels {
    px((line_emu(stroke) * scale).max(if EXACT_LINES.with(|r| r.get()) { 0.0 } else { 1.0 }))
}

/// Stroke width for painting: at least a pixel of the screen, so a thin line
/// on a high-density screen is one device pixel wide, as PowerPoint draws it.
fn painted_stroke_px(stroke: &Stroke, scale: f32, window: &Window) -> Pixels {
    px((line_emu(stroke) * scale).max(line_floor(window.scale_factor())))
}

/// The colour of a face a bevel is shaded from: a solid fill's, or a gradient's first stop.
fn bevel_base(fill: &Fill) -> Option<([u8; 3], bool)> {
    let rgb = match fill {
        Fill::Solid(c) => c.rgb,
        Fill::Linear { stops, .. } | Fill::TileLinear { stops, .. } => stops.first()?.color.rgb,
        _ => return None,
    };
    let ibis_doc_model::Rgb(v) = rgb;
    Some(([((v >> 16) & 0xff) as u8, ((v >> 8) & 0xff) as u8, (v & 0xff) as u8], matches!(fill, Fill::Solid(c) if c.alpha.is_opaque())))
}

/// Whether a bevelled shape's outline is drawn with the bevel (lit by its sides): a plain line round a solid face.
fn bevel_outline(auto: &AutoShape) -> bool {
    auto.bevel.is_some() && bevel_base(&auto.fill).is_some_and(|(_, solid)| solid) && auto.stroke.as_ref().is_some_and(|s| !s.dashed && s.compound == ibis_doc_model::LineCompound::Single && s.color.alpha.is_opaque())
}

/// Paint the outline of a bevelled shape, each edge lit by its side.
fn paint_bevel_stroke(window: &mut Window, pts: &[Point<Pixels>], bevel: &ibis_doc_model::Bevel, scale: f32, stroke: &Stroke) {
    let flat: Vec<(f32, f32)> = pts.iter().map(|p| (f32::from(p.x), f32::from(p.y))).collect();
    let ratio = if bevel.width > 0 { bevel.height as f32 / bevel.width as f32 } else { 1.0 };
    let ibis_doc_model::Rgb(v) = stroke.color.rgb;
    let rgb = [((v >> 16) & 0xff) as u8, ((v >> 8) & 0xff) as u8, (v & 0xff) as u8];
    let width = f32::from(painted_stroke_px(stroke, scale, window));
    for (poly, [r, g, b]) in crate::bevel::stroke_pieces(&flat, width, ratio, bevel.preset, rgb) {
        let corners: Vec<Point<Pixels>> = poly.iter().map(|&(x, y)| point(px(x), px(y))).collect();
        if let Some(path) = compound_path(&[(corners, true)], None) {
            window.paint_path(path, hsla(ibis_doc_model::Color { rgb: ibis_doc_model::Rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)), alpha: ibis_doc_model::Alpha::OPAQUE, theme: None }));
        }
    }
}

/// Paint a bevel (面取り) along the closed outline `pts` (pixels).
fn paint_bevel(window: &mut Window, pts: &[Point<Pixels>], bevel: &ibis_doc_model::Bevel, scale: f32, (base, solid): ([u8; 3], bool)) {
    let flat: Vec<(f32, f32)> = pts.iter().map(|p| (f32::from(p.x), f32::from(p.y))).collect();
    let width = bevel.width as f32 * scale;
    let ratio = if bevel.width > 0 { bevel.height as f32 / bevel.width as f32 } else { 1.0 };
    for (poly, [r, g, b]) in crate::bevel::pieces(&flat, width, ratio, bevel.preset, base, solid) {
        let corners: Vec<Point<Pixels>> = poly.iter().map(|&(x, y)| point(px(x), px(y))).collect();
        if let Some(path) = compound_path(&[(corners, true)], None) {
            window.paint_path(path, hsla(ibis_doc_model::Color { rgb: ibis_doc_model::Rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)), alpha: ibis_doc_model::Alpha::OPAQUE, theme: None }));
        }
    }
}

/// The shadow of a filled shape: its outline moved (and, with a transform, scaled and skewed) as the shadow says, blurred, put where `place` puts the
/// shape (`exact` is the frame's corner in window pixels). Painted before the fill when a picture fill is its own element (the picture covers it).
#[allow(clippy::too_many_arguments)]
fn paint_outline_shape_shadow(window: &mut Window, s: ibis_doc_model::Shadow, frame: EmuRect, stroke_half_emu: i64, shadow_outlines: &[ibis_doc_model::Outline], outlines: &[ibis_doc_model::Outline], place: Placement, exact: Point<Pixels>, scale: f32, color_mode: ColorMode) {
    if s.has_transform() {
        let (w_emu, h_emu) = (frame.width as f64, frame.height as f64);
        let anchor = shadow_anchor(s.align, w_emu, h_emu, stroke_half_emu as f64);
        let blur = s.blur as f32 * scale;
        let color = hsla_mode(s.color, color_mode);
        render_transformed_shadow(window, shadow_outlines, anchor, &s, blur, color, exact, scale);
    } else {
        let (dx, dy, blur, color) = shadow_parts(s, scale);
        let origin = point(exact.x + px(dx), exact.y + px(dy));
        let mapped: Vec<Vec<Vec<(f32, f32)>>> = outlines
            .iter()
            .filter(|o| o.fill != ibis_doc_model::PathFill::None)
            .map(|outline| {
                outline
                    .subpaths
                    .iter()
                    .map(|s| {
                        let points: Vec<(f32, f32)> = s.points.iter().map(|&(x, y)| (x as f32, y as f32)).collect();
                        place.map(&points, origin, scale).iter().map(|p| (f32::from(p.x), f32::from(p.y))).collect()
                    })
                    .collect()
            })
            .collect();
        paint_outline_shadow(window, &mapped, blur, color);
    }
}

fn auto_shape(container: Div, shape: &Shape, auto: &AutoShape, frame: EmuRect, scale: f32, res: &Resources) -> Div {
    // A shadow is the shape's silhouette with its fill's opacity (a 50 % fill throws a shadow of half the alpha: measured in PowerPoint's PNG).
    let faded;
    let auto = match (&auto.fill, auto.shadow) {
        (Fill::Solid(fill), Some(shadow)) if !fill.alpha.is_opaque() => {
            faded = AutoShape { shadow: Some(ibis_doc_model::Shadow { color: DocColor { alpha: ibis_doc_model::Alpha::from_ooxml(shadow.color.alpha.ooxml() as i64 * fill.alpha.ooxml() as i64 / 100_000), ..shadow.color }, ..shadow }), ..auto.clone() };
            &faded
        }
        _ => auto,
    };
    let rotated = shape.rotation.rem_euclid(21_600_000) != 0;
    // Soft edges (`a:softEdge`): a filled shape whose fill is one colour (and whose line, if any, is a plain one) fades out over the radius inside
    // its outline; the outline and the line go with it, the text does not (it is drawn by its own elements). Made as paths below, as a picture
    // faded by the mask `soft_edge.rs` makes from the outline: a rectangle and a rounded one too (one way for every shape). A shape with no
    // fill draws nothing at all (the line neither: measured, #M92).
    // A tiled picture in a turned or flipped shape is painted the same way with a radius of 0 (no fade): the tiles are laid as the fade lays them,
    // which is PowerPoint's way (they start at the corner the alignment names of the turned and flipped shape, and are not mirrored; #M104).
    let tiles_turned = auto.soft_edge.filter(|e| *e > 0).is_none() && matches!(auto.fill, Fill::TileImage { .. }) && (rotated || shape.flip_h || shape.flip_v);
    // A member of a group with a soft edge is faded with the group, as one picture (its own soft edge goes with it).
    let soft_group = res.soft_group_of(shape.id);
    let soft_wanted = soft_group.as_ref().map(|(g, i)| g.groups[*i].rad).or(auto.soft_edge.filter(|e| *e > 0)).or(tiles_turned.then_some(0));
    let soft_image = soft_wanted.and_then(|_| soft_image_fill(&auto.fill, shape, frame, rotated, res));
    let soft_edge = soft_wanted.filter(|_| {
        (matches!(auto.fill, Fill::Solid(_) | Fill::None | Fill::Pattern { .. }) || crate::gradient::is_gradient(&auto.fill) || soft_image.is_some()) && auto.bevel.is_none()
    });
    let soft_group = soft_group.filter(|_| soft_edge.is_some());
    // (A pattern is painted cell by cell along the outline, so as a path.)
    let simple = !rotated
        && soft_edge.is_none()
        && !matches!(auto.fill, Fill::Pattern { .. })
        && !crate::gradient::is_gradient(&auto.fill)
        && !auto.stroke.as_ref().is_some_and(|s| s.dashed || s.compound != ibis_doc_model::LineCompound::Single)
        && matches!(auto.geometry, Geometry::Rect | Geometry::RoundRect { .. })
        // Drawn exactly, as paths (the quads would be put on whole pixels),
        // but for what only the elements draw (a picture fill, shadows).
        && (!res.exact || matches!(auto.fill, Fill::Image(_)) || auto.shadow.is_some() || auto.glow.is_some_and(|(_, r)| r > 0) || auto.inner_shadow.is_some() || auto.reflection.is_some());

    // A tilted shape's body (fill and outline) is drawn as a shape of its own, as large and where `tilted_frame` puts it (an orthographic view shortens it by the
    // cosine of each turn and lifts it by the sine: measured against PowerPoint for Windows, the probe of K0049); the text, drawn by the caller, keeps the frame.
    if !rotated && let Some(tilt) = auto.tilt.filter(|t| t.lat != 0 || t.lon != 0 || t.depth != 0 || t.extrusion_h > 0) {
        let (w, h) = (frame.width as f32 * scale, frame.height as f32 * scale);
        let (x, y, tw, th) = tilted_frame(tilt, w, h, scale);
        let to_emu = |v: f32| (v / scale).round() as i64;
        let body_frame = EmuRect::new(frame.x + to_emu(x), frame.y + to_emu(y), to_emu(tw).max(0), to_emu(th).max(0));
        let body_shape = Shape { frame: body_frame, ..shape.clone() };
        let body = AutoShape { tilt: None, ..auto.clone() };
        let body_div = div().absolute().left(px(x)).top(px(y)).w(px(tw)).h(px(th));
        let mut container = container;
        if tilt.extrusion_h > 0 {
            let ext_px = (tilt.extrusion_h as f32 * scale).max(1.0);
            let ext_clr = tilt.extrusion_color.map(hsla).unwrap_or_else(|| Hsla { a: 0.75, ..hsla(DocColor::opaque(Rgb(0x404040))) });
            container = container.child(div().absolute().left(px(x)).top(px(y + 1.0)).w(px(tw)).h(px(th + ext_px)).bg(ext_clr));
        }
        return container.child(auto_shape(body_div, &body_shape, &body, body_frame, scale, res));
    }

    if simple {
        let w = frame.width as f32 * scale;
        let h = frame.height as f32 * scale;
        let radius = match auto.geometry {
            Geometry::RoundRect { radius } => px(w.min(h) * radius as f32 / 100_000.0),
            Geometry::Ellipse => px(w.max(h)),
            _ => px(0.),
        };
        let paint = |container: Div| {
            let mut container = container;
            let stroke_half = auto.stroke.as_ref().map(|s| stroke_px(s, scale) / 2.0).unwrap_or(px(0.));
            let half = f32::from(stroke_half);
            let at = (frame.x as f32 * scale, frame.y as f32 * scale);

            // 1. Hard shadows (blur < 0.5) drawn exactly onto the background via paint_quad
            if let Some(s) = auto.shadow.filter(|s| auto.fill != Fill::None && !s.has_transform()) {
                let (dx, dy, blur, color) = shadow_parts(s, scale);
                // A picture with a fill rectangle is drawn only inside it, and so is its (hard) shadow: PowerPoint throws none where there is no
                // picture (#M115). With a line, the line's shadow is part of it too and the whole frame stays as it was.
                let inset = match &auto.fill {
                    Fill::Blip(blip) if blip.tile.is_none() && auto.stroke.is_none() && auto.geometry == Geometry::Rect => {
                        let [l, t, r, b] = blip.fill_rect.unwrap_or([0; 4]);
                        let part = |v: i32, whole: f32| whole * (v.max(0) as f32 / 100_000.0);
                        (part(l, w), part(t, h), part(r, w), part(b, h))
                    }
                    _ => (0.0, 0.0, 0.0, 0.0),
                };
                if blur < 0.5 {
                    container = container.child(
                        canvas(
                            |_, _, _| {},
                            move |bounds, _, window, _| {
                                let sf = window.scale_factor();
                                let dev = |v: f32| (v * sf).round() / sf;
                                let exact = exact_origin(bounds.origin, at, sf);
                                let (ox, oy) = (f32::from(exact.x), f32::from(exact.y));
                                let frac = |v: f32| {
                                    let s = v * sf;
                                    s - s.floor()
                                };
                                let pad_l = if dx.abs() < 0.5 { 1.0 / sf } else { 0.0 };
                                let pad_r = if dx.abs() < 0.5 && frac(ox + w + half) < 0.3 { 1.0 / sf } else { 0.0 };
                                let pad_t = if dy.abs() < 0.5 && frac(oy - half) > 0.85 { 1.0 / sf } else { 0.0 };
                                let pad_b = if dy.abs() < 0.5 && frac(oy + h + half) > 0.85 { 1.0 / sf } else { 0.0 };
                                let (l, r) = (dev(ox + dx - half - pad_l + inset.0), dev(ox + dx + w + half + pad_r - inset.2));
                                let (t, b) = (dev(oy + dy - half - pad_t + inset.1), dev(oy + dy + h + half + pad_b - inset.3));
                                let quad_bounds = Bounds::new(point(px(l), px(t)), size(px(r - l), px(b - t)));
                                window.paint_quad(quad(quad_bounds, radius + stroke_half + px(pad_l.max(pad_r).max(pad_t).max(pad_b)), color, Edges::default(), transparent_black(), BorderStyle::default()));
                            },
                        )
                        .absolute()
                        .size_full(),
                    );
                }
            }

            // 1b. Transformed shadows (outerShdw with sx, sy, kx, ky, algn)
            if let Some(s) = auto.shadow.filter(|s| auto.fill != Fill::None && s.has_transform()) {
                let stroke_half_emu = auto.stroke.as_ref().map(|st| st.width / 2).unwrap_or(0);
                let (w_emu, h_emu) = (frame.width as f64, frame.height as f64);
                let s_emu = stroke_half_emu as f64;
                let anchor = shadow_anchor(s.align, w_emu, h_emu, s_emu);
                let outlines = shadow_outlines(&auto.geometry, frame, s_emu);
                let blur = s.blur as f32 * scale;
                let color = hsla(s.color);
                container = container.child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| {
                            let sf = window.scale_factor();
                            let exact = exact_origin(bounds.origin, at, sf);
                            render_transformed_shadow(
                                window,
                                &outlines,
                                anchor,
                                &s,
                                blur,
                                color,
                                exact,
                                scale,
                            );
                        },
                    )
                    .absolute()
                    .size_full(),
                );
            }

            // 1c. The shadow of an outline-only shape: of its line.
            if let (Some(s), Some(stroke), Fill::None) = (auto.shadow, auto.stroke.as_ref(), &auto.fill) {
                let stroke_half_emu = auto.stroke.as_ref().map(|st| st.width / 2).unwrap_or(0);
                let anchor = shadow_anchor(s.align, frame.width as f64, frame.height as f64, stroke_half_emu as f64);
                let centre = geometry_outlines(&auto.geometry, frame);
                let width = f32::from(stroke_px(stroke, scale));
                let blur = s.blur as f32 * scale;
                let color = hsla(s.color);
                container = container.child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| {
                            let exact = exact_origin(bounds.origin, at, window.scale_factor());
                            let transform = shadow_transform(&s, anchor);
                            let map = |p: (f64, f64)| {
                                let (x, y) = transform(p);
                                (f32::from(exact.x) + (x * scale as f64) as f32, f32::from(exact.y) + (y * scale as f64) as f32)
                            };
                            paint_stroke_shadow(window, &centre, width, &map, blur, color);
                        },
                    )
                    .absolute()
                    .size_full(),
                );
            }

            // 2. Shape body fill
            // A bevelled shape's outline is lit with it (drawn with the bevel).
            let bevel_stroked = bevel_outline(auto);
            let round_rect_exact = matches!(auto.geometry, Geometry::RoundRect { .. })
                && matches!(auto.fill, Fill::Solid(_) | Fill::None)
                && !auto.stroke.as_ref().is_some_and(|s| s.dashed)
                && !bevel_stroked;

            let mut body = div().size_full().rounded(radius);
            body = match &auto.fill {
                _ if round_rect_exact => {
                    let fill_color = match &auto.fill {
                        Fill::Solid(color) => hsla_mode(*color, res.color_mode),
                        _ => transparent_black(),
                    };
                    let stroke_info = if auto.inner_shadow.is_none() {
                        auto.stroke.as_ref().map(|s| (stroke_px(s, scale), hsla_mode(s.color, res.color_mode)))
                    } else {
                        None
                    };
                    body.child(
                        canvas(
                            |_, _, _| {},
                            move |bounds, _, window, _| {
                                let sf = window.scale_factor();
                                let dev = |v: f32| (v * sf).round() / sf;
                                let exact = exact_origin(bounds.origin, at, sf);
                                let (ox, oy) = (f32::from(exact.x), f32::from(exact.y));
                                let (l, r) = (dev(ox - half), dev(ox + w + half));
                                let (t, b) = (dev(oy - half), dev(oy + h + half));
                                let quad_bounds = Bounds::new(point(px(l), px(t)), size(px(r - l), px(b - t)));
                                let (border_widths, border_color) = match stroke_info {
                                    Some((spx, sclr)) => (Edges::all(spx), sclr),
                                    None => (Edges::default(), transparent_black()),
                                };
                                window.paint_quad(quad(quad_bounds, radius + stroke_half, fill_color, border_widths, border_color, BorderStyle::default()));
                            },
                        )
                        .absolute()
                        .size_full(),
                    )
                }
                Fill::Solid(color) if auto.geometry == Geometry::Rect => {
                    let color = hsla_mode(*color, res.color_mode);
                    body.child(
                        canvas(
                            |_, _, _| {},
                            move |bounds, _, window, _| {
                                let sf = window.scale_factor();
                                let dev = |v: f32| (v * sf).round() / sf;
                                let exact = exact_origin(bounds.origin, at, sf);
                                let (ox, oy) = (f32::from(exact.x), f32::from(exact.y));
                                let (l, r) = (dev(ox), dev(ox + w));
                                let (t, b) = (dev(oy), dev(oy + h));
                                window.paint_quad(fill(Bounds::new(point(px(l), px(t)), size(px(r - l), px(b - t))), color));
                            },
                        )
                        .absolute()
                        .size_full(),
                    )
                }
                Fill::TileImage { media, tx, ty, sx, sy, flip, align } => body.child(tile_fill_element(
                    *media,
                    *tx,
                    *ty,
                    *sx,
                    *sy,
                    *flip,
                    *align,
                    (frame.width, frame.height),
                    scale,
                    res,
                )),
                Fill::Blip(blip) => match blip_fill_image(blip, Some(&auto.geometry), (shape.flip_h, shape.flip_v), frame, res) {
                    Some(image) => body.child(body_picture::img(res.svg_picture(image)).absolute().size_full().object_fit(ObjectFit::Fill)),
                    None => with_fill(body, &auto.fill, res),
                },
                // A stretched picture is mirrored with its shape (PowerPoint, #M104).
                Fill::Image(media) if shape.flip_h || shape.flip_v => {
                    let outlines = geometry_outlines(&auto.geometry, frame);
                    match image_fill_sprite(*media, shape, &outlines, frame, res).map(Ok).or_else(|| clipped_fill(*media, shape, &outlines, frame, res).map(Err)) {
                        Some(Ok(sprite)) => body.child(sprite),
                        Some(Err(image)) => body.child(body_picture::img(res.svg_picture(image)).absolute().size_full().object_fit(ObjectFit::Fill)),
                        None => with_fill(body, &auto.fill, res),
                    }
                }
                _ => with_fill(body, &auto.fill, res),
            };
            if matches!(auto.fill, Fill::Image(_) | Fill::TileImage { .. } | Fill::Blip(_)) {
                body = body.overflow_hidden();
            }

            // 3. Blurred shadow or glow
            let mut shadows = Vec::new();
            if let Some(s) = auto.shadow.filter(|s| auto.fill != Fill::None && !s.has_transform()) {
                let (dx, dy, blur, color) = shadow_parts(s, scale);
                if blur >= 0.5 {
                    // GPUI's blur radius is the Gaussian's standard deviation;
                    // PowerPoint's shadow fades over about its blur radius
                    // either side of the edge, a deviation of a third of it
                    // (measured on its PDF: an 8 pt blur fades from 10 % to
                    // 90 % over 7 pt). PEFF 23 → 46.
                    shadows.push(BoxShadow { color, offset: point(px(dx), px(dy)), blur_radius: px(blur / 3.0), spread_radius: stroke_half, inset: false });
                }
            }
            // The glow apart, on a box grown by its spread with its corners
            // rounded as much more: PowerPoint's glow follows the outline
            // out, round at the corners (PEFF-00079), where a spread box
            // shadow keeps the shape's corners.
            let glow = auto.glow.filter(|&(_, r)| r > 0 && (auto.fill != Fill::None || auto.stroke.is_some())).map(|(color, glow_radius)| {
                let r = glow_radius as f32 * scale;
                let (spread, blur) = glow_spread_blur(r);
                div()
                    .absolute()
                    .left(px(-spread))
                    .top(px(-spread))
                    .w(px(w + 2.0 * spread))
                    .h(px(h + 2.0 * spread))
                    .rounded(radius + px(spread))
                    .shadow(vec![BoxShadow { color: hsla(color), offset: point(px(0.), px(0.)), blur_radius: px(blur), spread_radius: px(0.), inset: false }])
            });
            if !shadows.is_empty() {
                body = body.shadow(shadows);
            }
            if let Some(glow) = glow {
                container = container.child(glow);
            }
            // A reflection mirrored down under the shape (`sy` −100 %, put
            // under it, fading downwards): the shape's fill, outline
            // included in its size, fading from `stA` at `stPos` to `endA`
            // at `endPos` of its height, `dist` below the outline
            // (PEFF-00084・00085). Its blur is not drawn.
            if let (Some(r), Fill::Solid(fill_color)) = (auto.reflection, &auto.fill)
                && r.sy == -100_000
                && r.fade_direction == 5_400_000
                && (r.distance == 0 || r.direction == 5_400_000)
                && matches!(r.align, ibis_doc_model::TileAlign::Bottom | ibis_doc_model::TileAlign::BottomLeft)
            {
                let alpha = |a: i32| {
                    let mut c = hsla(*fill_color);
                    c.a *= (a as f32 / 100_000.0).clamp(0.0, 1.0);
                    c
                };
                let gap = r.distance as f32 * scale;
                container = container.child(
                    div()
                        .absolute()
                        .left(px(-half))
                        .top(px(h + half + gap))
                        .w(px(w + 2.0 * half))
                        .h(px(h + 2.0 * half))
                        .rounded(radius + stroke_half)
                        .bg(linear_gradient(
                            180.0,
                            linear_color_stop(alpha(r.start_alpha), r.start_pos as f32 / 100_000.0),
                            linear_color_stop(alpha(r.end_alpha), r.end_pos as f32 / 100_000.0),
                        )),
                );
            }

            // 4. Add body and outline
            container = container.child(body);
            // A shadow inside (`a:innerShdw`), over the fill (which the body
            // may paint in a child), blurred as the outer one.
            if let Some(s) = auto.inner_shadow.filter(|_| auto.fill != Fill::None) {
                let (dx, dy, blur, color) = shadow_parts(s, scale);
                // GPUI moves the hole by the offset, so the shadow falls on the
                // other side: PowerPoint's falls towards its direction. The blur is the outer shadow's (a third of the radius, GPUI's `blur_radius` being the
                // deviation of the Gaussian: `shaders.metal`): the same rule for the bars of a chart (`chart_view`). Of 6 inner shadows of the PEFF suite (radius 2 pt) a half
                // of it and a third pass alike (94 of 213 in all); the bars of corpus 098 (9 pt) fit a third (the shadow at the centre of a 6.1 pt bar is 0.30 in PowerPoint's PDF,
                // 0.32 for a deviation of a third, 0.78 for the whole radius).
                let inner = BoxShadow { color, offset: point(px(-dx), px(-dy)), blur_radius: px(blur / 3.0), spread_radius: px(0.), inset: true };

                container = container.child(div().absolute().top_0().left_0().size_full().rounded(radius).shadow(vec![inner]));
            }

            // 3D bevel effect (面取り): the strips along the edges, shaded by the preset's profile (render/bevel.rs).
            if let (Some(bevel), Some(base)) = (auto.bevel, bevel_base(&auto.fill)) {
                let geometry = auto.geometry.clone();
                let stroke_for_bevel = auto.stroke.clone();
                container = container.child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| {
                            for outline in geometry_outlines(&geometry, frame).iter().filter(|o| o.fill == ibis_doc_model::PathFill::Normal) {
                                for sub in outline.subpaths.iter().filter(|s| s.closed) {
                                    let pts: Vec<Point<Pixels>> = sub.points.iter().map(|&(x, y)| point(bounds.origin.x + px(x as f32 * scale), bounds.origin.y + px(y as f32 * scale))).collect();
                                    paint_bevel(window, &pts, &bevel, scale, base);
                                    if let (true, Some(stroke)) = (bevel_stroked, &stroke_for_bevel) {
                                        paint_bevel_stroke(window, &pts, &bevel, scale, stroke);
                                    }
                                }
                            }
                        },
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                );
            }

            if let Some(stroke) = auto.stroke.as_ref().filter(|_| !bevel_stroked) {
                if round_rect_exact && auto.inner_shadow.is_none() {
                    // Handled inside body canvas above
                } else {
                    container = container.child(outline_element(stroke, w, h, radius, scale, auto.geometry == Geometry::Rect, at, res.color_mode));
                }
            }
            container

        };
        return paint(container);
    }

    // Everything else is drawn as paths, which can also be rotated and flipped.
    // A picture fill is cut to the outline (photos in rounded frames); when
    // it cannot be, or the shape is rotated, it covers the frame.
    let outlines = geometry_outlines(&auto.geometry, frame);
    // A picture fill that is an element of its own covers what is painted before it, so the shadow is painted first, by a canvas of its own
    // (PowerPoint draws it under the picture; the shape's own canvas below leaves it out).
    let shadow_below_fill = soft_image.is_none() && matches!(auto.fill, Fill::Image(_) | Fill::TileImage { .. } | Fill::Blip(_)) && auto.shadow.is_some();
    let container = if shadow_below_fill && let Some(s) = auto.shadow {
        let (outlines, shadow_outlines) = (outlines.clone(), shadow_outlines(&auto.geometry, frame, auto.stroke.as_ref().map_or(0, |st| st.width / 2) as f64));
        let (stroke_half_emu, place, at_px, color_mode) = (auto.stroke.as_ref().map_or(0, |st| st.width / 2), Placement::new(shape, frame), (frame.x as f32 * scale, frame.y as f32 * scale), res.color_mode);
        container.child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let exact = exact_origin(bounds.origin, at_px, window.scale_factor());
                    paint_outline_shape_shadow(window, s, frame, stroke_half_emu, &shadow_outlines, &outlines, place, exact, scale, color_mode);
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
    } else {
        container
    };
    let container = match &auto.fill {
        // (A picture fill with a soft edge is a layer of the faded picture below: not an element of its own.)
        Fill::Image(media) if soft_image.is_none() => match image_fill_sprite(*media, shape, &outlines, frame, res).map(Ok).or_else(|| (!rotated).then(|| clipped_fill(*media, shape, &outlines, frame, res)).flatten().map(Err)) {
            Some(Ok(sprite)) => container.child(sprite),
            Some(Err(image)) => container.child(body_picture::img(res.svg_picture(image)).absolute().size_full().object_fit(ObjectFit::Fill)),
            None => match rotated
                .then(|| {
                    let mut pic = Picture::new(*media);
                    pic.geometry = Some(auto.geometry.clone());
                    rotated_image(shape, &pic, frame, false, res)
                })
                .flatten()
            {
                Some((image, bounds)) => container.child(place(body_picture::img(res.svg_picture(image)), bounds, scale).object_fit(ObjectFit::Fill)),
                None => with_fill(container.overflow_hidden(), &auto.fill, res),
            },
        },
        Fill::TileImage { media, tx, ty, sx, sy, flip, align } if soft_image.is_none() => container.child(tile_fill_element(
            *media,
            *tx,
            *ty,
            *sx,
            *sy,
            *flip,
            *align,
            (frame.width, frame.height),
            scale,
            res,
        )),
        Fill::Blip(blip) if soft_image.is_none() => match (!rotated).then(|| blip_fill_image(blip, Some(&auto.geometry), (shape.flip_h, shape.flip_v), frame, res)).flatten() {
            Some(image) => container.child(body_picture::img(res.svg_picture(image)).absolute().size_full().object_fit(ObjectFit::Fill)),
            None => match rotated
                .then(|| {
                    let mut pic = Picture::new(blip.media);
                    pic.crop = blip.crop;
                    pic.fill_rect = blip.fill_rect;
                    pic.tile = blip.tile;
                    pic.duotone = blip.duotone;
                    pic.luminance = blip.luminance;
                    pic.effects = blip.effects;
                    pic.geometry = Some(auto.geometry.clone());
                    rotated_image(shape, &pic, frame, !blip.rot_with_shape, res)
                })
                .flatten()
            {
                Some((image, bounds)) => container.child(place(body_picture::img(res.svg_picture(image)), bounds, scale).object_fit(ObjectFit::Fill)),
                None => with_fill(container.overflow_hidden(), &auto.fill, res),
            },
        },
        _ => container,
    };
    let fill = turned_fill(&auto.fill, shape);
    // A gradient is painted in the shape's own coordinates, so it turns
    // and flips with the shape (`rotWithShape`).
    let own_fill = auto.fill.clone();
    let fill_for_soft = auto.fill.clone();
    let stroke_for_soft = auto.stroke.clone();
    let bevel_spec = auto.bevel;
    let bevel_stroked_path = bevel_outline(auto);
    let box_size = (frame.width as f32, frame.height as f32);
    let stroke = auto.stroke.clone();
    let place = Placement::new(shape, frame);
    // The slide's corner, from the shape's place on it (patterns start there).
    let at = (shape.frame.x as f32 * scale, shape.frame.y as f32 * scale);
    // (Shapes are laid out on whole pixels; the slide's corner is on one too.)
    let slide_origin = move |o: Point<Pixels>| point(px((f32::from(o.x) - at.0).round()), px((f32::from(o.y) - at.1).round()));
    let stroke_half_emu = auto.stroke.as_ref().map(|st| st.width / 2).unwrap_or(0);
    let shadow_outlines = shadow_outlines(&auto.geometry, frame, stroke_half_emu as f64);
    let shadow_spec = auto.shadow.filter(|_| auto.fill != Fill::None);
    let glow_spec = auto.glow.filter(|&(_, r)| r > 0);
    // (No fill: the shadow is the line's.)
    let line_shadow = auto.shadow.zip(auto.stroke.as_ref()).filter(|_| auto.fill == Fill::None).map(|(s, st)| (s, f32::from(stroke_px(st, scale))));
    let at_px = (frame.x as f32 * scale, frame.y as f32 * scale);
    // Level and upright edges on whole pixels, as the screen has them; a
    // closed outline's of two pixels or more even when drawn exactly, as
    // poppler adjusts them (at 2 px a point: a rectangle's 1.5 pt outline
    // on whole pixels, its 0.75 pt one and open lines smoothed across them).
    let on_pixels = !res.exact;
    let color_mode = res.color_mode;
    let path_closes: Vec<bool> = match &auto.geometry {
        Geometry::Formula(f) => f.def.paths.iter().map(|p| p.ops.contains(&ibis_doc_model::PathOp::Close)).collect(),
        _ => outlines.iter().map(|o| o.subpaths.iter().any(|s| s.closed)).collect(),
    };
    // The layers of a soft-edged shape (its fill's polygons and its line's), laid out from where the shape is on the window (`exact`) and the
    // window's scale factor; also the shape before the fade (for its glow). Made apart from the painting so that a group can lay out its members.
    let soft_maker: Option<std::rc::Rc<dyn Fn(Point<Pixels>, f32) -> (Vec<crate::soft_edge::Layer>, Vec<Vec<Vec<(f32, f32)>>>)>> = (soft_edge.is_some() && outlines.iter().any(|o| o.fill == ibis_doc_model::PathFill::Normal && o.subpaths.iter().any(|s| s.closed))).then(|| {
        let (outlines, fill_for_soft, stroke_for_soft, soft_image) = (outlines.clone(), fill_for_soft.clone(), stroke_for_soft.clone(), soft_image.clone());
        std::rc::Rc::new(move |exact: Point<Pixels>, sf: f32| {
                    let mapped = |o: &ibis_doc_model::Outline, p: &ibis_doc_model::Subpath| -> Vec<(f32, f32)> {
                        let _ = o;
                        let points: Vec<(f32, f32)> = p.points.iter().map(|&(x, y)| (x as f32, y as f32)).collect();
                        place.map(&points, exact, scale).iter().map(|q| (f32::from(q.x), f32::from(q.y))).collect()
                    };
                    let mut layers: Vec<crate::soft_edge::Layer> = Vec::new();
                    let rgba_of = |h: Hsla| {
                        let c = h.to_rgb();
                        [c.r, c.g, c.b, c.a]
                    };
                    // (A shape with no fill draws nothing: the line neither.) Every fill is layers of polygons and colours laid over one another:
                    // one colour, the bands of a gradient (`gradient_pieces`, the polygons the painter fills) or a background and a pattern's cells.
                    let mut areas: Vec<Vec<Vec<(f32, f32)>>> = outlines
                        .iter()
                        .filter(|o| o.fill == ibis_doc_model::PathFill::Normal)
                        .map(|o| o.subpaths.iter().filter(|s| s.closed).map(|s| mapped(o, s)).collect())
                        .collect();
                    // A picture with a fill rectangle is drawn only inside it, and PowerPoint fades its edge where the picture ends (measured, #M104:
                    // the fade starts at the fill rectangle's edge, not at the outline of the shape): the areas are cut to the rectangle.
                    if let Fill::Blip(blip) = &fill_for_soft
                        && let Some([fl, ft, fr, fb]) = blip.fill_rect
                    {
                        let frac = |v: i32| v as f32 / 100_000.0;
                        let (w, h) = (frame.width as f32, frame.height as f32);
                        let (l, t, r, b) = (w * frac(fl).max(0.0), h * frac(ft).max(0.0), w * (1.0 - frac(fr).max(0.0)), h * (1.0 - frac(fb).max(0.0)));
                        let corners: Vec<(f32, f32)> = place.map(&[(l, t), (r, t), (r, b), (l, b)], exact, scale).iter().map(|q| (f32::from(q.x), f32::from(q.y))).collect();
                        for area in areas.iter_mut() {
                            for part in area.iter_mut() {
                                *part = crate::gradient::clip_convex(part, &corners);
                            }
                            area.retain(|part| part.len() >= 3);
                        }
                    }
                    // (The glow's shape: the fill's outlines before any cut; a picture's fill rectangle is cut from `areas` above.)
                    let areas_for_glow = areas.clone();
                    match &fill_for_soft {
                        Fill::Solid(color) => layers.push(crate::soft_edge::Layer { outlines: areas, rgba: rgba_of(hsla_mode(*color, color_mode)), pattern: None, image: None }),
                        Fill::Pattern { preset, foreground, background } => {
                            layers.push(crate::soft_edge::Layer { outlines: areas.clone(), rgba: rgba_of(hsla_mode(*background, color_mode)), pattern: None, image: None });
                            if let Some(tile) = ibis_doc_model::pattern_tile(preset) {
                                let cell = PATTERN_CELL_POINTS * ibis_doc_model::EMU_PER_POINT as f32 * scale;
                                // With a soft edge PowerPoint lays the tile from the top-left of the shape's bounding rectangle (measured on Windows, #M101: without
                                // one it is from the slide's corner), turned and flipped as the shape is.
                                let (mut left, mut top) = (f32::MAX, f32::MAX);
                                for &(x, y) in areas.iter().flatten().flatten() {
                                    left = left.min(x);
                                    top = top.min(y);
                                }
                                let pattern = crate::soft_edge::Pattern { tile, cell, origin: (left, top) };
                                layers.push(crate::soft_edge::Layer { outlines: areas, rgba: rgba_of(hsla(*foreground)), pattern: Some(pattern), image: None });
                            }
                        }
                        Fill::Image(_) | Fill::TileImage { .. } | Fill::Blip(_) => {
                            if let Some((image, kind)) = &soft_image {
                                let local = crate::soft_edge::LocalMap {
                                    origin: (f32::from(exact.x), f32::from(exact.y)),
                                    scale,
                                    width: place.width,
                                    height: place.height,
                                    // (The picture is mirrored with its shape: as PowerPoint draws it, and as `clipped_fill`, `rotated_image` and `blip_fill_image` do.)
                                    flip_h: place.flip_h,
                                    flip_v: place.flip_v,
                                    sin: place.sin,
                                    cos: place.cos,
                                    shear: place.shear,
                                };
                                layers.push(crate::soft_edge::Layer { outlines: areas, rgba: [0.0; 4], pattern: None, image: Some(crate::soft_edge::ImageSample { image: image.clone(), kind: *kind, local }) });
                            }
                        }
                        fill if crate::gradient::is_gradient(fill) => {
                            for outline in outlines.iter().filter(|o| o.fill == ibis_doc_model::PathFill::Normal) {
                                let own: Vec<Vec<(f32, f32)>> = outline.subpaths.iter().map(|s| s.points.iter().map(|&(x, y)| (x as f32, y as f32)).collect()).collect();
                                crate::gradient::gradient_pieces(fill, &own, box_size, scale, true, &mut |pieces, color| {
                                    let polygons: Vec<Vec<(f32, f32)>> = pieces
                                        .iter()
                                        .filter(|p| p.len() >= 3)
                                        .map(|p| place.map(p, exact, scale).iter().map(|q| (f32::from(q.x), f32::from(q.y))).collect())
                                        .collect();
                                    layers.push(crate::soft_edge::Layer { outlines: vec![polygons], rgba: rgba_of(color), pattern: None, image: None });
                                });
                            }
                        }
                        _ => {}
                    }
                    if !layers.is_empty()
                        && let Some(stroke) = &stroke_for_soft
                    {
                        let width = f32::from(px((line_emu(stroke) * scale).max(line_floor(sf))));
                        let mut quads: Vec<Vec<Vec<(f32, f32)>>> = Vec::new();
                        for o in outlines.iter().filter(|o| o.stroke) {
                            for sub in &o.subpaths {
                                quads.extend(soft_stroke_polygons(&mapped(o, sub), sub.closed, stroke, width));
                            }
                        }
                        layers.push(crate::soft_edge::Layer { outlines: quads, rgba: rgba_of(hsla_mode(stroke.color, color_mode)), pattern: None, image: None });
                    }
            (layers, areas_for_glow)
        }) as std::rc::Rc<dyn Fn(Point<Pixels>, f32) -> (Vec<crate::soft_edge::Layer>, Vec<Vec<Vec<(f32, f32)>>>)>
    });
    let shape_id = shape.id;
    if let (Some((groups, index)), Some(make)) = (&soft_group, &soft_maker) {
        let make = make.clone();
        groups.groups[*index].register(shape.id, (shape.frame.x as f32, shape.frame.y as f32), std::rc::Rc::new(move |exact: Point<Pixels>, sf: f32| make(exact, sf).0));
    }
    container.child(
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                // Where the frame is meant to be (GPUI put the element on
                // whole pixels): the outline is drawn there, as PowerPoint
                // draws it.
                let exact = exact_origin(bounds.origin, at_px, window.scale_factor());
                // A soft edge (a:softEdge): the fill and the line as one picture, faded (`soft_edge.rs`); the shadows above are not yet faded.
                if let Some(rad_emu) = soft_edge
                    && let Some(make) = &soft_maker
                {
                    if let Some((groups, index)) = &soft_group {
                        // A member of a soft-edged group: the first member painted makes the layers of all of them and paints the one picture.
                        let group = &groups.groups[*index];
                        let first = group.makers.borrow().first().map(|m| (m.0, m.1));
                        if let Some((first_id, (fx, fy))) = first
                            && first_id == shape_id
                        {
                            let sf = window.scale_factor();
                            // (The other members lie from this one as their frames do on the slide.)
                            let layers: Vec<crate::soft_edge::Layer> = group
                                .makers
                                .borrow()
                                .iter()
                                .flat_map(|(_, (x, y), maker)| maker(point(exact.x + px((x - fx) * scale), exact.y + px((y - fy) * scale)), sf))
                                .collect();
                            if !layers.is_empty() {
                                crate::soft_edge::paint_shape(window, &layers, group.rad as f32 * scale, sf, None);
                            }
                        }
                        return;
                    }
                    let (layers, areas_for_glow) = make(exact, window.scale_factor());
                    if !layers.is_empty() {
                        // The glow is made from the shape as it is without the fade (measured, #M92 section 5): the shape grown by the glow's spread,
                        // blurred, under everything. The shadow is made from the faded shape (`soft_edge::paint_shape`).
                        if let Some((color, radius)) = glow_spec {
                            let (spread, blur) = glow_spread_blur(radius as f32 * scale);
                            let grown: Vec<Vec<Vec<(f32, f32)>>> = areas_for_glow.iter().flatten().flat_map(|sub| crate::blur_shadow::round_grow(sub, spread)).collect();
                            crate::blur_shadow::paint(window, &grown, blur, hsla_mode(color, color_mode));
                        }
                        let shadow = shadow_spec.filter(|s| !s.has_transform()).map(|s| {
                            let (dx, dy, blur, color) = shadow_parts(s, scale);
                            crate::soft_edge::Shadow { dx, dy, sigma: if blur < 0.5 { 0.0 } else { blur / 3.0 }, color }
                        });
                        crate::soft_edge::paint_shape(window, &layers, rad_emu as f32 * scale, window.scale_factor(), shadow);
                    }
                    return;
                }
                // The shadow: the shape's outline moved by the offset, painted
                // a few times around it, faintly, in place of a blur.
                if let Some((s, width)) = line_shadow {
                    let anchor = shadow_anchor(s.align, frame.width as f64, frame.height as f64, stroke_half_emu as f64);
                    let transform = shadow_transform(&s, anchor);
                    let map = |p: (f64, f64)| {
                        let (x, y) = transform(p);
                        let q = place.map(&[(x as f32, y as f32)], exact, scale);
                        (f32::from(q[0].x), f32::from(q[0].y))
                    };
                    paint_stroke_shadow(window, &outlines, width, &map, s.blur as f32 * scale, hsla_mode(s.color, color_mode));
                }
                // The glow of a shape that is not a box (a text effect's glyphs, a freeform): its filled outlines grown by the glow's spread and blurred, under the shape
                // (as for a soft-edged one, below).
                if let Some((color, radius)) = glow_spec.filter(|_| own_fill != Fill::None || stroke.is_some()) {
                    let (spread, blur) = glow_spread_blur(radius as f32 * scale);
                    let areas: Vec<Vec<(f32, f32)>> = outlines
                        .iter()
                        .filter(|o| o.fill == ibis_doc_model::PathFill::Normal)
                        .flat_map(|o| o.subpaths.iter().filter(|sp| sp.closed))
                        .map(|sp| {
                            let points: Vec<(f32, f32)> = sp.points.iter().map(|&(x, y)| (x as f32, y as f32)).collect();
                            place.map(&points, exact, scale).iter().map(|q| (f32::from(q.x), f32::from(q.y))).collect()
                        })
                        .collect();
                    let grown: Vec<Vec<Vec<(f32, f32)>>> = areas.iter().flat_map(|sub| crate::blur_shadow::round_grow(sub, spread)).collect();
                    crate::blur_shadow::paint(window, &grown, blur, hsla_mode(color, color_mode));
                }
                if !shadow_below_fill && let Some(s) = shadow_spec {
                    paint_outline_shape_shadow(window, s, frame, stroke_half_emu, &shadow_outlines, &outlines, place, exact, scale, color_mode);
                }
                for (outline_idx, outline) in outlines.iter().enumerate() {
                    let path_has_close = path_closes.get(outline_idx).copied().unwrap_or(false);
                    let subpaths: Vec<(Vec<Point<Pixels>>, bool)> = outline
                        .subpaths
                        .iter()
                        .map(|s| {
                            let points: Vec<(f32, f32)> = s.points.iter().map(|&(x, y)| (x as f32, y as f32)).collect();
                            (place.map(&points, exact, scale), s.closed)
                        })
                        .collect();
                    if outline.fill == ibis_doc_model::PathFill::Normal && crate::gradient::is_gradient(&own_fill) {
                        let own: Vec<Vec<(f32, f32)>> = outline.subpaths.iter().map(|s| s.points.iter().map(|&(x, y)| (x as f32, y as f32)).collect()).collect();
                        let origin = exact;
                        crate::gradient::paint_gradient_color_mode(window, &own_fill, &own, box_size, scale, color_mode, &|pts| place.map(pts, origin, scale));
                    } else if let Some(bg) = shaded_background(&fill, outline.fill)
                        && let Some(p) = compound_path(&subpaths, None)
                    {
                        window.paint_path(p, bg);
                        if matches!(fill, Fill::Pattern { .. }) {
                            let closed: Vec<Vec<Point<Pixels>>> = subpaths.iter().filter(|(_, c)| *c).map(|(p, _)| p.clone()).collect();
                            paint_pattern(window, &fill, &closed, slide_origin(bounds.origin), scale);
                        }
                    }
                    // The bevel over the face (under the outline).
                    if let (Some(bevel), Some(base), true) = (bevel_spec, bevel_base(&own_fill), outline.fill == ibis_doc_model::PathFill::Normal) {
                        for (pts, closed) in subpaths.iter().filter(|(_, c)| *c) {
                            let _ = closed;
                            paint_bevel(window, pts, &bevel, scale, base);
                        }
                    }
                    if let (Some(bevel), true, true, Some(stroke)) = (bevel_spec, bevel_stroked_path, outline.stroke, &stroke) {
                        for (pts, _) in subpaths.iter().filter(|(_, c)| *c) {
                            paint_bevel_stroke(window, pts, &bevel, scale, stroke);
                        }
                    }
                    if outline.stroke
                        && !bevel_stroked_path
                        && let Some(stroke) = &stroke
                    {
                        let width = painted_stroke_px(stroke, scale, window);
                        let inset_offset = if stroke.alignment == ibis_doc_model::LineAlignment::Inset {
                            f32::from(width) / 2.0
                        } else {
                            0.0
                        };
                        let subpaths: Vec<(Vec<Point<Pixels>>, bool)> = subpaths
                            .iter()
                            .map(|(p, c)| {
                                let pts = if *c && inset_offset > 0.0 {
                                    offset_polyline(p, true, inset_offset)
                                } else {
                                    p.clone()
                                };
                                (if on_pixels || *c { stroke_adjusted(&pts, *c, f32::from(width), window.scale_factor()) } else { pts }, *c)
                            })
                            .collect();
                        // The line stops inside a filled head, so its end
                        // does not poke out past the head's point (as a
                        // straight line's, `line_element`). A preset path that
                        // contains `<close/>` (such as the accent bar of
                        // `accentCallout1..3` / `accentBorderCallout1..3`) is
                        // treated by PowerPoint as closed for line ends and
                        // receives no arrowheads.
                        let tips = subpaths.clone();
                        let mut subpaths = subpaths;
                        if !path_has_close && (stroke.head != LineEnd::None || stroke.tail != LineEnd::None) {
                            let head_base = END_BASE_POINTS * EMU_PER_POINT as f32 * scale;
                            if let Some((points, _)) = subpaths.iter_mut().find(|(p, closed)| !*closed && p.len() >= 2) {
                                let n = points.len();
                                for (i, j, end) in [(0, 1, stroke.head), (n - 1, n - 2, stroke.tail)] {
                                    let back = end_setback(end, f32::from(width), head_base);
                                    let (dx, dy) = (f32::from(points[j].x - points[i].x), f32::from(points[j].y - points[i].y));
                                    let len = (dx * dx + dy * dy).sqrt();
                                    if back > 0.0 && len > back {
                                        points[i] = point(points[i].x + px(dx / len * back), points[i].y + px(dy / len * back));
                                    }
                                }
                            }
                        }
                        if stroke.compound != ibis_doc_model::LineCompound::Single && !stroke.dashed {
                            for (points, closed) in &subpaths {
                                for (line, w) in compound_lines(points, *closed, f32::from(width), stroke.compound) {
                                    for p in polygon_pieces(&line, Some(px(w)), *closed, stroke.cap, stroke.join) {
                                        window.paint_path(p, hsla(stroke.color));
                                    }
                                }
                                if !*closed && stroke.cap == ibis_doc_model::LineCap::Round && f32::from(width) >= 1.5 {
                                    paint_compound_round_caps(window, &[points.clone()], f32::from(width), stroke.compound, hsla(stroke.color), true, true);
                                }
                            }
                        } else if stroke.dashed {
                            for (points, closed) in &subpaths {
                                let pieces = dash_pieces(points, *closed, stroke, f32::from(width));
                                let square = stroke.cap == ibis_doc_model::LineCap::Square;
                                for piece in &pieces {
                                    for (line, w) in compound_lines(piece, false, f32::from(width), stroke.compound) {
                                        let line = if square && line.len() >= 2 {
                                            square_capped(&line, w.min(1.0), true, true)
                                        } else {
                                            line
                                        };
                                        for p in polygon_pieces(&line, Some(px(w)), false, ibis_doc_model::LineCap::Flat, stroke.join) {
                                            window.paint_path(p, hsla(stroke.color));
                                        }
                                    }
                                }
                                if stroke.cap == ibis_doc_model::LineCap::Round {
                                    let w_px = f32::from(width);
                                    if stroke.compound != ibis_doc_model::LineCompound::Single && w_px >= 1.5 {
                                        let is_dot = |p: &[Point<Pixels>]| match (p.first(), p.last()) {
                                            (Some(f), Some(l)) => (f32::from(l.x - f.x)).hypot(f32::from(l.y - f.y)) <= 1e-4,
                                            _ => false,
                                        };
                                        let dot_pieces: Vec<Vec<Point<Pixels>>> = pieces.iter().filter(|p| is_dot(p)).cloned().collect();
                                        if !dot_pieces.is_empty() {
                                            paint_round_caps(window, &dot_pieces, w_px, hsla_mode(stroke.color, color_mode));
                                        }
                                        paint_compound_round_caps(window, &pieces, w_px, stroke.compound, hsla_mode(stroke.color, color_mode), true, true);
                                    } else {
                                        paint_round_caps(window, &pieces, w_px, hsla_mode(stroke.color, color_mode));
                                    }
                                }
                            }
                        } else if let Some(p) = compound_path_styled(&subpaths, Some(width), stroke.cap, stroke.join) {
                            let mut painted_gradient = false;
                            if let Some(
                                ibis_doc_model::Fill::Linear { angle, scaled, stops }
                                | ibis_doc_model::Fill::TileLinear { angle, scaled, stops, .. },
                            ) = &stroke.fill
                            {
                                if !stops.is_empty() {
                                    let all_pts: Vec<(f32, f32)> = subpaths
                                        .iter()
                                        .flat_map(|(pts, _)| pts.iter().map(|pt| (f32::from(pt.x), f32::from(pt.y))))
                                        .collect();
                                    if all_pts.len() >= 2 {
                                        let min_x = all_pts.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
                                        let max_x = all_pts.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
                                        let min_y = all_pts.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
                                        let max_y = all_pts.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
                                        let bw = (max_x - min_x).max(1.0);
                                        let bh = (max_y - min_y).max(1.0);
                                        let rad = (*angle as f32 / 60_000.0).to_radians();
                                        let (dx, dy) = if *scaled {
                                            let (s, c) = rad.sin_cos();
                                            let (vx, vy) = (c * bw, s * bh);
                                            let len = vx.hypot(vy).max(1e-6);
                                            (vx / len, vy / len)
                                        } else {
                                            (rad.cos(), rad.sin())
                                        };
                                        let corners = [(min_x, min_y), (max_x, min_y), (max_x, max_y), (min_x, max_y)];
                                        let t0 = corners.iter().map(|&(x, y)| x * dx + y * dy).fold(f32::INFINITY, f32::min);
                                        let t1 = corners.iter().map(|&(x, y)| x * dx + y * dy).fold(f32::NEG_INFINITY, f32::max);
                                        let span = (t1 - t0).max(1e-6);
                                        for (pts, closed) in &subpaths {
                                            if pts.len() >= 2 {
                                                let edges: Vec<(Point<Pixels>, Point<Pixels>)> = if *closed && pts.len() >= 3 {
                                                    let mut e: Vec<_> = pts.windows(2).map(|w| (w[0], w[1])).collect();
                                                    if let (Some(&first), Some(&last)) = (pts.first(), pts.last()) {
                                                        if (f32::from(last.x - first.x)).hypot(f32::from(last.y - first.y)) > 1e-3 {
                                                            e.push((last, first));
                                                        }
                                                    }
                                                    e
                                                } else {
                                                    pts.windows(2).map(|w| (w[0], w[1])).collect()
                                                };
                                                for (p0, p1) in edges {
                                                    let (x0, y0) = (f32::from(p0.x), f32::from(p0.y));
                                                    let (x1, y1) = (f32::from(p1.x), f32::from(p1.y));
                                                    let seg_len = (x1 - x0).hypot(y1 - y0);
                                                    let steps = ((seg_len / 4.0).ceil() as usize).clamp(1, 64);
                                                    for step in 0..steps {
                                                        let u0 = step as f32 / steps as f32;
                                                        let u1 = (step + 1) as f32 / steps as f32;
                                                        let um = (u0 + u1) * 0.5;
                                                        let (mx, my) = (x0 + (x1 - x0) * um, y0 + (y1 - y0) * um);
                                                        let t = ((mx * dx + my * dy) - t0) / span;
                                                        let seg_color = crate::gradient::color_at_mode(stops, t, false);
                                                        let q0 = point(px(x0 + (x1 - x0) * u0), px(y0 + (y1 - y0) * u0));
                                                        let q1 = point(px(x0 + (x1 - x0) * u1), px(y0 + (y1 - y0) * u1));
                                                        let cap = if steps == 1 { stroke.cap } else { LineCap::Flat };
                                                        if let Some(seg_p) = polygon_styled(&[q0, q1], Some(width), false, cap, stroke.join) {
                                                            window.paint_path(seg_p, seg_color);
                                                        }
                                                    }
                                                }
                                                painted_gradient = true;
                                            }
                                        }
                                    }
                                }
                            } else if let Some(ibis_doc_model::Fill::Path { stops, .. }) = &stroke.fill {
                                if !stops.is_empty() {
                                    for (pts, closed) in &subpaths {
                                        if pts.len() >= 2 {
                                            let edges: Vec<(Point<Pixels>, Point<Pixels>)> = if *closed && pts.len() >= 3 {
                                                let mut e: Vec<_> = pts.windows(2).map(|w| (w[0], w[1])).collect();
                                                if let (Some(&first), Some(&last)) = (pts.first(), pts.last()) {
                                                    if (f32::from(last.x - first.x)).hypot(f32::from(last.y - first.y)) > 1e-3 {
                                                        e.push((last, first));
                                                    }
                                                }
                                                e
                                            } else {
                                                pts.windows(2).map(|w| (w[0], w[1])).collect()
                                            };
                                            let total_len: f32 = edges.iter().map(|(p0, p1)| (f32::from(p1.x - p0.x)).hypot(f32::from(p1.y - p0.y))).sum();
                                            if total_len > 0.0 {
                                                let mut cum_len = 0.0f32;
                                                for (p0, p1) in edges {
                                                    let seg_len = (f32::from(p1.x - p0.x)).hypot(f32::from(p1.y - p0.y));
                                                    let t = (cum_len + seg_len * 0.5) / total_len;
                                                    let seg_color = crate::gradient::color_at_mode(stops, t, false);
                                                    if let Some(seg_p) = polygon_styled(&[p0, p1], Some(width), false, stroke.cap, stroke.join) {
                                                        window.paint_path(seg_p, seg_color);
                                                    }
                                                    cum_len += seg_len;
                                                }
                                                painted_gradient = true;
                                            }
                                        }
                                    }
                                }
                            }
                            if !painted_gradient {
                                window.paint_path(p, hsla_mode(stroke.color, color_mode));
                            }
                        }
                        // Arrowheads at the ends of an open outline (bent
                        // and curved connectors, arcs).
                        if !path_has_close && (stroke.head != LineEnd::None || stroke.tail != LineEnd::None) {
                            let head_base = END_BASE_POINTS * EMU_PER_POINT as f32 * scale;
                            if let Some((points, _)) = tips.iter().find(|(p, closed)| !*closed && p.len() >= 2) {
                                // The direction from a point a little way along, for a curve.
                                let toward = |tip: Point<Pixels>, rest: &mut dyn Iterator<Item = &Point<Pixels>>| {
                                    let mut last = tip;
                                    for &p in rest {
                                        last = p;
                                        if (f32::from(p.x - tip.x)).hypot(f32::from(p.y - tip.y)) >= f32::from(width) * 2.0 {
                                            break;
                                        }
                                    }
                                    last
                                };
                                let (first, last) = (points[0], points[points.len() - 1]);
                                let from_first = toward(first, &mut points.iter().skip(1));
                                let from_last = toward(last, &mut points.iter().rev().skip(1));
                                let color = hsla_mode(stroke.color, color_mode);
                                paint_line_end(stroke.head, first, from_first, f32::from(width), head_base, color, window);
                                paint_line_end(stroke.tail, last, from_last, f32::from(width), head_base, color, window);
                            }
                        }
                    }
                }
            },
        )
        .absolute()
        .size_full(),
    )
}

/// `points` (a polyline stroked `width` wide) with its level and upright
/// segments moved so that the stroke's edges fall on device pixels, as
/// PowerPoint's outlines are drawn (crisp, a pixel off where they are
/// meant to be at most); slanting ones are left where they are.
fn stroke_adjusted(points: &[Point<Pixels>], closed: bool, width: f32, scale_factor: f32) -> Vec<Point<Pixels>> {
    let mut out = points.to_vec();
    let n = points.len();
    if n < 2 {
        return out;
    }
    let half = width / 2.0;
    let snap = |v: f32| (((v - half) * scale_factor).round() / scale_factor + ((v + half) * scale_factor).round() / scale_factor) / 2.0;
    let segments = if closed { n } else { n - 1 };
    let level = |i: usize| {
        let (a, b) = (points[i % n], points[(i + 1) % n]);
        (f32::from(a.y - b.y)).abs() < 0.01 || (f32::from(a.x - b.x)).abs() < 0.01
    };
    for i in 0..segments {
        let j = (i + 1) % n;
        let (a, b) = (points[i], points[j]);
        // Only between level or upright segments (or the line's ends): a
        // slanting one would move with the corner.
        let before = if i == 0 && !closed { true } else { level((i + segments - 1) % segments) };
        let after = if j == n - 1 && !closed { true } else { level((i + 1) % segments) };
        if !(before && after) {
            continue;
        }
        if (f32::from(a.y - b.y)).abs() < 0.01 && (f32::from(a.x - b.x)).abs() >= 0.01 {
            let y = px(snap(f32::from(a.y)));
            out[i].y = y;
            out[j].y = y;
        } else if (f32::from(a.x - b.x)).abs() < 0.01 && (f32::from(a.y - b.y)).abs() >= 0.01 {
            let x = px(snap(f32::from(a.x)));
            out[i].x = x;
            out[j].x = x;
        }
    }
    out
}

/// Where an element meant to be at `at` (pixels) is drawn exactly, from
/// its `origin` as GPUI placed it: GPUI snaps authored positions to device
/// pixels (halves toward zero), which moves it by up to half a pixel.
pub(crate) fn exact_origin(origin: Point<Pixels>, at: (f32, f32), scale_factor: f32) -> Point<Pixels> {
    let snap = |v: f32| {
        let d = v * scale_factor;
        (if (d - d.trunc()).abs() == 0.5 { d.trunc() } else { d.round() }) / scale_factor
    };
    point(origin.x + px(at.0 - snap(at.0)), origin.y + px(at.1 - snap(at.1)))
}

/// The fill of a path with its `fill` mode: none, as is, or lightened or
/// darkened (the shading of 3-D looking presets such as `can` and `cube`).
fn shaded_background(fill: &Fill, mode: ibis_doc_model::PathFill) -> Option<Background> {
    use ibis_doc_model::PathFill;
    let factor = match mode {
        PathFill::None => return None,
        PathFill::Normal => return background(fill),
        PathFill::Lighten => 1.4,
        PathFill::LightenLess => 1.2,
        PathFill::Darken => 0.6,
        PathFill::DarkenLess => 0.8,
    };
    match fill {
        Fill::Solid(c) => {
            let mut color = hsla(*c);
            color.l = (color.l * factor).clamp(0.0, 1.0);
            Some(color.into())
        }
        other => background(other),
    }
}

/// A path of several subpaths, filled together (so inner subpaths make
/// holes) or stroked with `stroke` width.
pub(crate) fn compound_path_styled(
    subpaths: &[(Vec<Point<Pixels>>, bool)],
    stroke: Option<Pixels>,
    cap: LineCap,
    join: LineJoin,
) -> Option<Path<Pixels>> {
    let mut builder = match stroke {
        Some(width) => {
            let lyon_cap = match cap {
                LineCap::Round => lyon_tessellation::LineCap::Round,
                LineCap::Square => lyon_tessellation::LineCap::Square,
                LineCap::Flat => lyon_tessellation::LineCap::Butt,
            };
            let lyon_join = match join {
                LineJoin::Round => lyon_tessellation::LineJoin::Round,
                LineJoin::Bevel => lyon_tessellation::LineJoin::Bevel,
                LineJoin::Miter => lyon_tessellation::LineJoin::Miter,
            };
            let opts = lyon_tessellation::StrokeOptions::default()
                .with_line_width(f32::from(width))
                .with_line_cap(lyon_cap)
                .with_line_join(lyon_join);
            PathBuilder::default().with_style(gpui_kit::PathStyle::Stroke(opts))
        }
        None => PathBuilder::fill(),
    };
    let mut any = false;
    for (points, closed) in subpaths {
        let Some((first, rest)) = points.split_first() else { continue };
        builder.move_to(*first);
        for p in rest {
            builder.line_to(*p);
        }
        // Fills close every subpath; strokes only the closed ones.
        if *closed || stroke.is_none() {
            builder.close();
        }
        any = true;
    }
    if any { builder.build().ok() } else { None }
}

pub(crate) fn compound_path(subpaths: &[(Vec<Point<Pixels>>, bool)], stroke: Option<Pixels>) -> Option<Path<Pixels>> {
    compound_path_styled(subpaths, stroke, LineCap::Flat, LineJoin::Miter)
}

ibis_tls::thread_local! {
    /// The horizontal shear the shapes being built are drawn with (the slide show's ライト スピード): see [`with_shear`].
    static SHEAR: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

/// Builds with `f` the shapes that are drawn sheared by `shear` (a point moves sideways by `shear` times its distance below the
/// shape's middle; the outline and the fill shear, the text, which GPUI lays out as elements, does not).
pub fn with_shear<R>(shear: f32, f: impl FnOnce() -> R) -> R {
    let before = SHEAR.with(|c| c.replace(shear));
    let out = f();
    SHEAR.with(|c| c.set(before));
    out
}

/// An auto shape whose fill and outline lean (see [`with_shear`]): both painted as paths through the shape's placement, a gradient or a
/// pattern in its first colour, then the text over them.
fn sheared_shape(shape: &Shape, auto: &ibis_doc_model::AutoShape, frame: EmuRect, scale: f32, res: &Resources, text: Option<AnyElement>, positions: Option<&crate::rich_text::TextPositions>) -> AnyElement {
    let place_map = Placement::new(shape, frame);
    let outlines = geometry_outlines(&auto.geometry, frame);
    let fill_color = match &auto.fill {
        Fill::Solid(c) => Some(hsla_mode(*c, res.color_mode)),
        Fill::Linear { stops, .. } | Fill::Path { stops, .. } => stops.first().map(|g| hsla_mode(g.color, res.color_mode)),
        _ => None,
    };
    let stroke = auto.stroke.as_ref().map(|st| (f32::from(stroke_px(st, scale)), hsla_mode(st.color, res.color_mode)));
    let paint = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            for outline in &outlines {
                let subs: Vec<(Vec<Point<Pixels>>, bool)> = outline
                    .subpaths
                    .iter()
                    .map(|sp| (place_map.map(&sp.points.iter().map(|&(x, y)| (x as f32, y as f32)).collect::<Vec<_>>(), bounds.origin, scale), sp.closed))
                    .collect();
                if let Some(color) = fill_color
                    && let Some(path) = compound_path(&subs, None)
                {
                    window.paint_path(path, color);
                }
                if let Some((width, color)) = stroke {
                    for (points, closed) in &subs {
                        for path in polygon_all(points, Some(px(width)), *closed) {
                            window.paint_path(path, color);
                        }
                    }
                }
            }
        },
    )
    .absolute()
    .size_full();
    let mut plain = shape.clone();
    if let ShapeKind::Auto(a) = &mut plain.kind {
        (a.fill, a.stroke, a.shadow, a.glow, a.inner_shadow, a.soft_edge, a.reflection, a.bevel) = (Fill::None, None, None, None, None, None, None, None);
    }
    let text_element = shape_element_with_positions(&plain, frame, scale, res, text, positions);
    div().absolute().top_0().left_0().size_full().child(place(div(), frame, scale).child(paint)).child(text_element).into_any_element()
}

/// Rotation and flips of a shape, applied to points in its frame.
#[derive(Clone, Copy)]
struct Placement {
    width: f32,
    height: f32,
    flip_h: bool,
    flip_v: bool,
    sin: f32,
    cos: f32,
    /// Sideways shift per unit below the middle, before the turn.
    shear: f32,
}

impl Placement {
    fn new(shape: &Shape, frame: EmuRect) -> Self {
        let angle = shape.rotation as f32 / 60_000.0 * PI / 180.0;
        Self {
            width: frame.width as f32,
            height: frame.height as f32,
            flip_h: shape.flip_h,
            flip_v: shape.flip_v,
            sin: angle.sin(),
            cos: angle.cos(),
            shear: SHEAR.with(std::cell::Cell::get),
        }
    }

    /// Frame-relative EMU points to window pixels, the frame at `origin`.
    fn map(&self, points: &[(f32, f32)], origin: Point<Pixels>, scale: f32) -> Vec<Point<Pixels>> {
        let (cx, cy) = (self.width / 2.0, self.height / 2.0);
        points
            .iter()
            .map(|&(x, y)| {
                let x = if self.flip_h { self.width - x } else { x } - cx;
                let y = if self.flip_v { self.height - y } else { y } - cy;
                let x = x + self.shear * y;
                let (x, y) = (x * self.cos - y * self.sin + cx, x * self.sin + y * self.cos + cy);
                point(origin.x + px(x * scale), origin.y + px(y * scale))
            })
            .collect()
    }
}

/// `points` moved `d` pixels to the right of their direction (a negative
/// `d` to the left), each corner on the meeting of its two sides' moved
/// lines (not further than four times `d` from it).
fn offset_polyline(points: &[Point<Pixels>], closed: bool, d: f32) -> Vec<Point<Pixels>> {
    let n = points.len();
    if n < 2 || d == 0.0 {
        return points.to_vec();
    }
    let normal = |i: usize, j: usize| {
        let (a, b) = (points[i], points[j]);
        let (dx, dy) = (f32::from(b.x - a.x), f32::from(b.y - a.y));
        let len = dx.hypot(dy);
        if len == 0.0 { None } else { Some((-dy / len, dx / len)) }
    };
    (0..n)
        .map(|i| {
            let before = if i > 0 { normal(i - 1, i) } else if closed { normal(n - 1, 0) } else { None };
            let after = if i + 1 < n { normal(i, i + 1) } else if closed { normal(n - 1, 0) } else { None };
            let (nx, ny) = match (before, after) {
                (Some(a), Some(b)) => {
                    let (sx, sy) = (a.0 + b.0, a.1 + b.1);
                    let len = sx.hypot(sy);
                    if len < 1e-3 {
                        a
                    } else {
                        let (mx, my) = (sx / len, sy / len);
                        let k = (1.0 / (mx * a.0 + my * a.1)).min(4.0);
                        (mx * k, my * k)
                    }
                }
                (Some(a), None) | (None, Some(a)) => a,
                (None, None) => (0.0, 0.0),
            };
            point(points[i].x + px(nx * d), points[i].y + px(ny * d))
        })
        .collect()
}

/// The lines a compound stroke `width` wide is drawn as, along `points`:
/// each moved across and its width.
fn compound_lines(points: &[Point<Pixels>], closed: bool, width: f32, compound: ibis_doc_model::LineCompound) -> Vec<(Vec<Point<Pixels>>, f32)> {
    if compound == ibis_doc_model::LineCompound::Single || width < 1.5 {
        return vec![(points.to_vec(), width)];
    }
    compound
        .bands()
        .iter()
        .map(|&(a, b)| (offset_polyline(points, closed, ((a + b) / 2.0 - 0.5) * width), ((b - a) * width).max(0.5)))
        .collect()
}

pub fn polygon_styled(
    points: &[Point<Pixels>],
    stroke: Option<Pixels>,
    closed: bool,
    cap: LineCap,
    join: LineJoin,
) -> Option<Path<Pixels>> {
    let (first, rest) = points.split_first()?;
    let mut builder = match stroke {
        Some(width) => {
            let lyon_cap = match cap {
                LineCap::Round => lyon_tessellation::LineCap::Round,
                LineCap::Square => lyon_tessellation::LineCap::Square,
                LineCap::Flat => lyon_tessellation::LineCap::Butt,
            };
            let lyon_join = match join {
                LineJoin::Round => lyon_tessellation::LineJoin::Round,
                LineJoin::Bevel => lyon_tessellation::LineJoin::Bevel,
                LineJoin::Miter => lyon_tessellation::LineJoin::Miter,
            };
            let opts = lyon_tessellation::StrokeOptions::default()
                .with_line_width(f32::from(width))
                .with_line_cap(lyon_cap)
                .with_line_join(lyon_join);
            PathBuilder::default().with_style(gpui_kit::PathStyle::Stroke(opts))
        }
        None => PathBuilder::fill(),
    };
    builder.move_to(*first);
    for p in rest {
        builder.line_to(*p);
    }
    if closed {
        builder.close();
    }
    builder.build().ok()
}

/// A line along `points` stroked `width` wide with butt ends and dashed as `pattern` (the lengths, in pixels, of the
/// dashes and the gaps in turn) from `phase` into it, as one path: dashes on the screen, and in a PDF one line with
/// its dash pattern (`d`), however many dashes there are.
pub fn dashed_line_path(points: &[Point<Pixels>], width: Pixels, pattern: &[f32], phase: f32) -> Option<Path<Pixels>> {
    let (first, rest) = points.split_first()?;
    if rest.is_empty() || pattern.is_empty() || pattern.iter().sum::<f32>() <= 0.0 {
        return None;
    }
    let opts = lyon_tessellation::StrokeOptions::default().with_line_width(f32::from(width)).with_line_cap(lyon_tessellation::LineCap::Butt);
    let lengths: Vec<Pixels> = pattern.iter().map(|l| px(*l)).collect();
    let mut builder = PathBuilder::default().with_style(gpui_kit::PathStyle::Stroke(opts)).dash_array(&lengths).dash_offset(px(phase));
    builder.move_to(*first);
    for p in rest {
        builder.line_to(*p);
    }
    builder.build().ok()
}

/// The most points of a line stroked as one path. GPUI's tessellator numbers a path's vertices with 16 bits, so a path
/// of more than 65 535 vertices fails to build and the line was not drawn at all: a series of 15 000 to 30 000 noisy
/// points (GitHub issue #367) has a few vertices a point.
pub const MAX_STROKE_POINTS: usize = 8_000;

/// `points` stroked by `build` as one path, or, when that is more than the tessellator numbers (or fails), as the pieces
/// of at most `MAX_STROKE_POINTS` points that share their end points, halving a piece that still fails; a piece of two
/// points that fails is left out.
pub fn stroke_pieces(points: &[Point<Pixels>], build: &dyn Fn(&[Point<Pixels>]) -> Option<Path<Pixels>>) -> Vec<Path<Pixels>> {
    if points.len() <= MAX_STROKE_POINTS {
        if let Some(path) = build(points) {
            return vec![path];
        }
        if points.len() <= 2 {
            return Vec::new();
        }
        let mid = points.len() / 2;
        let mut pieces = stroke_pieces(&points[..=mid], build);
        pieces.extend(stroke_pieces(&points[mid..], build));
        return pieces;
    }
    let mut pieces = Vec::new();
    let mut start = 0;
    while start + 1 < points.len() {
        let end = (start + MAX_STROKE_POINTS).min(points.len());
        pieces.extend(stroke_pieces(&points[start..end], build));
        start = end - 1;
    }
    pieces
}

/// `polygon_styled` for a line or outline of any number of points (a freeform, ink, an SVG path, a chart's series): the
/// paths to paint, which are more than one when the line is too long for one (`stroke_pieces`), and for a fill that does
/// not build, the polygon with every second, fourth... point left out until it does (a rough shape instead of none).
pub fn polygon_pieces(points: &[Point<Pixels>], stroke: Option<Pixels>, closed: bool, cap: LineCap, join: LineJoin) -> Vec<Path<Pixels>> {
    if let Some(path) = polygon_styled(points, stroke, closed, cap, join) {
        return vec![path];
    }
    if stroke.is_none() {
        let mut step = 2;
        while points.len() / step >= 3 {
            let thinned: Vec<Point<Pixels>> = points.iter().step_by(step).copied().collect();
            if let Some(path) = polygon_styled(&thinned, None, closed, cap, join) {
                return vec![path];
            }
            step *= 2;
        }
        return Vec::new();
    }
    let mut line = points.to_vec();
    if closed && let Some(first) = points.first() {
        line.push(*first);
    }
    stroke_pieces(&line, &|piece| polygon_styled(piece, stroke, false, cap, join))
}

/// `polygon` for any number of points (`polygon_pieces`).
pub fn polygon_all(points: &[Point<Pixels>], stroke: Option<Pixels>, closed: bool) -> Vec<Path<Pixels>> {
    polygon_pieces(points, stroke, closed, LineCap::Flat, LineJoin::Miter)
}

pub fn polygon(points: &[Point<Pixels>], stroke: Option<Pixels>, closed: bool) -> Option<Path<Pixels>> {
    polygon_styled(points, stroke, closed, LineCap::Flat, LineJoin::Miter)
}

/// Outlines of a geometry for `frame`, in frame-relative EMU.
fn geometry_outlines(geometry: &Geometry, frame: EmuRect) -> Vec<ibis_doc_model::Outline> {
    use ibis_doc_model::{Outline, PathFill, Subpath};
    let (w, h) = (frame.width as f64, frame.height as f64);
    let shape = |points: Vec<(f64, f64)>| vec![Outline { subpaths: vec![Subpath { points, closed: true }], fill: PathFill::Normal, stroke: true }];
    let ellipse = |cx: f64, cy: f64, rx: f64, ry: f64, start: f64, steps: usize| {
        (0..=steps).map(move |i| {
            let t = start + std::f64::consts::FRAC_PI_2 * i as f64 / steps as f64;
            (cx + rx * t.cos(), cy + ry * t.sin())
        })
    };
    match geometry {
        Geometry::Rect => shape(vec![(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]),
        Geometry::Ellipse => shape((0..64).map(|i| {
            let t = std::f64::consts::TAU * i as f64 / 64.0;
            (w / 2.0 + w / 2.0 * t.cos(), h / 2.0 + h / 2.0 * t.sin())
        }).collect()),
        Geometry::RoundRect { radius } => {
            let r = w.min(h) * *radius as f64 / 100_000.0;
            let mut points = Vec::new();
            for (cx, cy, start) in [(w - r, r, -std::f64::consts::FRAC_PI_2), (w - r, h - r, 0.0), (r, h - r, std::f64::consts::FRAC_PI_2), (r, r, std::f64::consts::PI)] {
                // 8 steps a corner, as before cce4268e: with 32, Word's
                // rounded rectangles' straight edges came out on whole
                // pixels, where Word's PDF has them between (DSHP-00076).
                points.extend(ellipse(cx, cy, r, r, start, 8));
            }
            shape(points)
        }
        Geometry::Formula(g) => g.outline(w, h),
    }
}

/// Outlines of a geometry expanded by `stroke_half` for shadow rendering, in frame-relative EMU.
fn shadow_outlines(geometry: &Geometry, frame: EmuRect, stroke_half: f64) -> Vec<ibis_doc_model::Outline> {
    use ibis_doc_model::{Outline, PathFill, Subpath};
    let s = stroke_half;
    let (w, h) = (frame.width as f64, frame.height as f64);
    let shape = |points: Vec<(f64, f64)>| vec![Outline { subpaths: vec![Subpath { points, closed: true }], fill: PathFill::Normal, stroke: true }];
    let ellipse = |cx: f64, cy: f64, rx: f64, ry: f64, start: f64, steps: usize| {
        (0..=steps).map(move |i| {
            let t = start + std::f64::consts::FRAC_PI_2 * i as f64 / steps as f64;
            (cx + rx * t.cos(), cy + ry * t.sin())
        })
    };
    match geometry {
        Geometry::Rect => shape(vec![(-s, -s), (w + s, -s), (w + s, h + s), (-s, h + s)]),
        Geometry::Ellipse => shape((0..64).map(|i| {
            let t = std::f64::consts::TAU * i as f64 / 64.0;
            let rx = w / 2.0 + s;
            let ry = h / 2.0 + s;
            (w / 2.0 + rx * t.cos(), h / 2.0 + ry * t.sin())
        }).collect()),
        Geometry::RoundRect { radius } => {
            let r = w.min(h) * *radius as f64 / 100_000.0;
            let r_ext = r + s;
            let mut points = Vec::new();
            for (cx, cy, start) in [(w - r, r, -std::f64::consts::FRAC_PI_2), (w - r, h - r, 0.0), (r, h - r, std::f64::consts::FRAC_PI_2), (r, r, std::f64::consts::PI)] {
                points.extend(ellipse(cx, cy, r_ext, r_ext, start, 32));
            }
            shape(points)
        }
        Geometry::Formula(g) => g.outline(w, h),
    }
}

fn line_element(shape: &Shape, stroke: Stroke, frame: EmuRect, scale: f32, mode: ColorMode) -> Div {
    let place = Placement::new(shape, frame);
    let (w, h) = (frame.width as f32, frame.height as f32);

    // Horizontal and vertical lines have an empty frame, and GPUI skips
    // painting empty bounds, so the element extends past the frame on all
    // sides (by enough for the arrowheads).
    let head_base = END_BASE_POINTS * EMU_PER_POINT as f32 * scale;
    let margin = f32::from(stroke_px(&stroke, scale)).max(head_base) * 6.0 + 1.0;
    div()
        .absolute()
        .left(px(frame.x as f32 * scale - margin))
        .top(px(frame.y as f32 * scale - margin))
        .w(px(w * scale + margin * 2.0))
        .h(px(h * scale + margin * 2.0))
        .child(
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                // Where the frame is meant to be (not where GPUI snapped
                // the element to): the line is drawn there, as PowerPoint
                // draws it, smoothed across the pixels it crosses.
                let corner = exact_origin(bounds.origin, (frame.x as f32 * scale - margin, frame.y as f32 * scale - margin), window.scale_factor());
                let origin = point(corner.x + px(margin), corner.y + px(margin));
                let mut ends = place.map(&[(0.0, 0.0), (w, h)], origin, scale);
                let width = painted_stroke_px(&stroke, scale, window);
                // The line stops inside a filled head, so its square end
                // does not poke out past the head's point.
                let (tip0, tip1) = (ends[0], ends[1]);
                for (i, end, toward) in [(0, stroke.head, tip1), (1, stroke.tail, tip0)] {
                    let back = end_setback(end, f32::from(width), head_base);
                    let (dx, dy) = (f32::from(toward.x - ends[i].x), f32::from(toward.y - ends[i].y));
                    let len = (dx * dx + dy * dy).sqrt();
                    if back > 0.0 && len > back * 2.0 {
                        ends[i] = point(ends[i].x + px(dx / len * back), ends[i].y + px(dy / len * back));
                    }
                }
                let color = hsla_mode(stroke.color, mode);
                let head_plain = stroke.head == LineEnd::None;
                let tail_plain = stroke.tail == LineEnd::None;
                // Dashes in the line's pattern; the ends in its caps.
                let pieces: Vec<Vec<Point<Pixels>>> = if stroke.dashed {
                    let mut pieces = dash_pieces(&[ends[0], ends[1]], false, &stroke, f32::from(width));
                    // A head that the line is drawn short of (`end_setback`:
                    // triangle, stealth and arrow, 8cc4cb7e) starts the
                    // dash pattern at the shortened line's start, so the
                    // round-capped dashes do not reach half a width back
                    // past it as they do on a plain start: PowerPoint's are
                    // there (PARW-00221, stealth: 2 px later). Diamond and
                    // oval heads do not shorten the line, and their dashes
                    // stay where they were (PARW-00242, 00260 measured).
                    if stroke.cap == ibis_doc_model::LineCap::Round && end_setback(stroke.head, f32::from(width), head_base) > 0.0 {
                        let (dx, dy) = (f32::from(ends[1].x - ends[0].x), f32::from(ends[1].y - ends[0].y));
                        let len = (dx * dx + dy * dy).sqrt();
                        if len > 0.0 {
                            let (ux, uy) = (dx / len * f32::from(width) / 2.0, dy / len * f32::from(width) / 2.0);
                            for piece in &mut pieces {
                                for p in piece.iter_mut() {
                                    *p = point(p.x + px(ux), p.y + px(uy));
                                }
                            }
                        }
                    }
                    if stroke.cap == ibis_doc_model::LineCap::Square && !pieces.is_empty() {
                        let (dx, dy) = (f32::from(tip1.x - tip0.x), f32::from(tip1.y - tip0.y));
                        let len = (dx * dx + dy * dy).sqrt();
                        if len > 0.0 {
                            let (ux, uy) = (dx / len * f32::from(width) / 2.0, dy / len * f32::from(width) / 2.0);
                            if head_plain && let Some(first) = pieces.first_mut().and_then(|p| p.first_mut()) {
                                *first = point(first.x - px(ux), first.y - px(uy));
                            }
                            if tail_plain && let Some(last) = pieces.last_mut().and_then(|p| p.last_mut()) {
                                *last = point(last.x + px(ux), last.y + px(uy));
                            }
                        }
                    }
                    pieces
                } else if stroke.cap == ibis_doc_model::LineCap::Square && (head_plain || tail_plain) {
                    vec![square_capped(&[ends[0], ends[1]], f32::from(width), head_plain, tail_plain)]
                } else {
                    vec![vec![ends[0], ends[1]]]
                };
                let grad_stops: Option<(i32, Vec<ibis_doc_model::GradientStop>)> = match &stroke.fill {
                    Some(Fill::Linear { angle, stops, .. } | Fill::TileLinear { angle, stops, .. })
                        if !stops.is_empty() && !stroke.dashed && stroke.compound == ibis_doc_model::LineCompound::Single =>
                    {
                        Some((*angle, stops.clone()))
                    }
                    _ => None,
                };
                let color_at = |pt: Point<Pixels>| -> Hsla {
                    let Some((angle, ref stops)) = grad_stops else { return color };
                    let rad = (angle as f32 / 60_000.0).to_radians();
                    let (gx, gy) = (rad.cos(), rad.sin());
                    let p0 = f32::from(tip0.x) * gx + f32::from(tip0.y) * gy;
                    let p1 = f32::from(tip1.x) * gx + f32::from(tip1.y) * gy;
                    let span = p1 - p0;
                    let t = if span.abs() > 1e-3 {
                        let p = f32::from(pt.x) * gx + f32::from(pt.y) * gy;
                        ((p - p0.min(p1)) / span.abs()).clamp(0.0, 1.0)
                    } else {
                        let (dx, dy) = (f32::from(tip1.x - tip0.x), f32::from(tip1.y - tip0.y));
                        let len2 = dx * dx + dy * dy;
                        if len2 > 1e-3 {
                            ((f32::from(pt.x - tip0.x) * dx + f32::from(pt.y - tip0.y) * dy) / len2).clamp(0.0, 1.0)
                        } else {
                            0.0
                        }
                    };
                    let _ = mode;
                    crate::gradient::color_at(stops, t)
                };
                if stroke.cap == ibis_doc_model::LineCap::Round {
                    let w_px = f32::from(width);
                    if stroke.dashed {
                        let is_dot = |p: &[Point<Pixels>]| match (p.first(), p.last()) {
                            (Some(f), Some(l)) => (f32::from(l.x - f.x)).hypot(f32::from(l.y - f.y)) <= 1e-4,
                            _ => false,
                        };
                        let dot_pieces: Vec<Vec<Point<Pixels>>> = pieces.iter().filter(|p| is_dot(p)).cloned().collect();
                        if stroke.compound == ibis_doc_model::LineCompound::Single || w_px < 1.5 {
                            paint_round_caps(window, &pieces, w_px, color);
                        } else if !dot_pieces.is_empty() {
                            paint_round_caps(window, &dot_pieces, w_px, color);
                        }
                    } else if stroke.compound == ibis_doc_model::LineCompound::Single || w_px < 1.5 {
                        let r = w_px / 2.0;
                        for (pt, plain) in [(ends[0], head_plain), (ends[1], tail_plain)] {
                            if plain {
                                let disc: Vec<Point<Pixels>> = (0..16)
                                    .map(|i| {
                                        let t = std::f32::consts::TAU * i as f32 / 16.0;
                                        point(pt.x + px(r * t.cos()), pt.y + px(r * t.sin()))
                                    })
                                    .collect();
                                if let Some(p) = polygon(&disc, None, true) {
                                    window.paint_path(p, color_at(pt));
                                }
                            }
                        }
                    }
                }
                if grad_stops.is_some() {
                    for piece in &pieces {
                        if piece.len() >= 2 {
                            let (p0, p1) = (piece[0], piece[piece.len() - 1]);
                            let n_seg = 32usize;
                            for k in 0..n_seg {
                                let f0 = k as f32 / n_seg as f32;
                                let f1 = (k + 1) as f32 / n_seg as f32;
                                let fm = (f0 + f1) * 0.5;
                                let lerp = |f: f32| point(p0.x + px(f32::from(p1.x - p0.x) * f), p0.y + px(f32::from(p1.y - p0.y) * f));
                                let seg = [lerp(f0), lerp(f1)];
                                if let Some(p) = polygon(&seg, Some(width), false) {
                                    window.paint_path(p, color_at(lerp(fm)));
                                }
                            }
                        }
                    }
                } else {
                    for piece in &pieces {
                        for (line, w) in compound_lines(piece, false, f32::from(width), stroke.compound) {
                            if let Some(p) = polygon(&line, Some(px(w)), false) {
                                window.paint_path(p, color);
                            }
                        }
                    }
                }
                if stroke.cap == ibis_doc_model::LineCap::Round
                    && stroke.compound != ibis_doc_model::LineCompound::Single
                    && f32::from(width) >= 1.5
                {
                    paint_compound_round_caps(window, &pieces, f32::from(width), stroke.compound, color, head_plain, tail_plain);
                }
                for (at, from, end) in [(tip1, tip0, stroke.tail), (tip0, tip1, stroke.head)] {
                    paint_line_end(end, at, from, f32::from(width), head_base, color_at(at), window);
                }
            },
        )
        .absolute()
        .size_full(),
    )
}

/// The narrowest line width, in points, that line ends are sized by: a
/// thinner line has the heads of a 2 pt one (PowerPoint's small head on a
/// 1 pt line is 4 pt wide and long, measured against its PDF).
const END_BASE_POINTS: f32 = 2.0;

/// The width and length, in pixels, of the decoration `end` of a line
/// `width` pixels wide: 2, 3 or 5 times the line's width (small, medium,
/// large), but at least those of a line `base` pixels wide.
fn line_end_size(end: LineEnd, width: f32, base: f32) -> Option<(f32, f32)> {
    let size = match end {
        LineEnd::None => return None,
        LineEnd::Arrow(s) => {
            let bw = width.max(base).max(1.0);
            let fw = [3.0, 3.0, 5.0][s.width.min(2) as usize] * bw;
            let fl = [2.5, 3.5, 5.0][s.length.min(2) as usize] * bw;
            return Some((fw, fl));
        }
        LineEnd::Triangle(s) | LineEnd::Stealth(s) | LineEnd::Diamond(s) | LineEnd::Oval(s) => s,
    };
    let factor = |v: u8| [2.0, 3.0, 5.0][v.min(2) as usize] * width.max(base).max(1.0);
    Some((factor(size.width), factor(size.length)))
}

/// How far a line stops short of its end so that it ends inside the end's
/// filled head (half the head's length); 0 for the other ends.
fn end_setback(end: LineEnd, width: f32, base: f32) -> f32 {
    match (end, line_end_size(end, width, base)) {
        (LineEnd::Triangle(_) | LineEnd::Stealth(_), Some((_, long))) => long / 2.0,
        (LineEnd::Arrow(_), _) => width,
        _ => 0.0,
    }
}

/// Paint the decoration `end` of a line `width` pixels wide that ends at
/// `at`, coming from `from`, sized as [`line_end_size`] says.
fn paint_line_end(end: LineEnd, at: Point<Pixels>, from: Point<Pixels>, width: f32, base: f32, color: Hsla, window: &mut Window) {
    let Some((wide, long)) = line_end_size(end, width, base) else { return };
    let half = wide / 2.0;
    let (dx, dy) = (f32::from(at.x - from.x), f32::from(at.y - from.y));
    let len = (dx * dx + dy * dy).sqrt().max(0.001);
    let (ux, uy) = (dx / len, dy / len);
    // A point `back` behind the end along the line and `side` to its left.
    let p = |back: f32, side: f32| point(at.x - px(ux * back) - px(uy * side), at.y - px(uy * back) + px(ux * side));
    let shape: Vec<Point<Pixels>> = match end {
        LineEnd::Triangle(_) => vec![p(0.0, 0.0), p(long, half), p(long, -half)],
        LineEnd::Stealth(_) => vec![p(0.0, 0.0), p(long, half), p(long * 0.6, 0.0), p(long, -half)],
        LineEnd::Diamond(_) => vec![p(-long / 2.0, 0.0), p(0.0, half), p(long / 2.0, 0.0), p(0.0, -half)],
        LineEnd::Oval(_) => (0..24)
            .map(|i| (i as f32 / 24.0 * 2.0 * PI).sin_cos())
            .map(|(s, c)| p(c * long / 2.0, s * half))
            .collect(),
        LineEnd::Arrow(_) => {
            let stroke = px(width.max(1.0));
            for side in [half, -half] {
                if let Some(path) = polygon(&[p(long, side), p(0.0, 0.0)], Some(stroke), false) {
                    window.paint_path(path, color);
                }
            }
            return;
        }
        LineEnd::None => return,
    };
    if let Some(path) = polygon(&shape, None, true) {
        window.paint_path(path, color);
    }
}

/// Stroke a picture's preset/custom `geometry_outlines` as a `PaintRecord::Path` (shared between
/// rotated pictures and unturned pictures with non-`Rect` preset geometry, #461 B).
fn picture_geometry_stroke_element(
    outlines: Vec<ibis_doc_model::Outline>,
    place_map: Placement,
    stroke: Stroke,
    at_px: (f32, f32),
    scale: f32,
    on_pixels: bool,
    color_mode: ColorMode,
) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let exact = exact_origin(b.origin, at_px, window.scale_factor());
            let width = painted_stroke_px(&stroke, scale, window);
            let inset_offset = if stroke.alignment == ibis_doc_model::LineAlignment::Inset {
                f32::from(width) / 2.0
            } else {
                0.0
            };
            for outline in outlines.iter().filter(|o| o.stroke) {
                let subpaths: Vec<(Vec<Point<Pixels>>, bool)> = outline
                    .subpaths
                    .iter()
                    .map(|sub| {
                        let points: Vec<(f32, f32)> = sub.points.iter().map(|&(x, y)| (x as f32, y as f32)).collect();
                        let mapped = place_map.map(&points, exact, scale);
                        let pts = if sub.closed && inset_offset > 0.0 {
                            offset_polyline(&mapped, true, inset_offset)
                        } else {
                            mapped
                        };
                        (if on_pixels || sub.closed { stroke_adjusted(&pts, sub.closed, f32::from(width), window.scale_factor()) } else { pts }, sub.closed)
                    })
                    .collect();
                if stroke.compound != ibis_doc_model::LineCompound::Single && !stroke.dashed {
                    for (points, closed) in &subpaths {
                        for (line, w) in compound_lines(points, *closed, f32::from(width), stroke.compound) {
                            for p in polygon_pieces(&line, Some(px(w)), *closed, stroke.cap, stroke.join) {
                                window.paint_path(p, hsla_mode(stroke.color, color_mode));
                            }
                        }
                    }
                } else if stroke.dashed {
                    for (points, closed) in &subpaths {
                        let pieces = dash_pieces(points, *closed, &stroke, f32::from(width));
                        for piece in &pieces {
                            for (line, w) in compound_lines(piece, false, f32::from(width), stroke.compound) {
                                for p in polygon_pieces(&line, Some(px(w)), false, ibis_doc_model::LineCap::Flat, stroke.join) {
                                    window.paint_path(p, hsla_mode(stroke.color, color_mode));
                                }
                            }
                        }
                        if stroke.cap == ibis_doc_model::LineCap::Round {
                            paint_round_caps(window, &pieces, f32::from(width), hsla_mode(stroke.color, color_mode));
                        }
                    }
                } else if let Some(p) = compound_path_styled(&subpaths, Some(width), stroke.cap, stroke.join) {
                    window.paint_path(p, hsla_mode(stroke.color, color_mode));
                }
            }
        },
    )
    .absolute()
    .size_full()
    .into_any_element()
}

/// Shadow following a picture's `shadow_outlines` (shared between rotated pictures and unturned
/// pictures with non-`Rect` preset geometry, #461 B).
#[allow(clippy::too_many_arguments)]
fn picture_geometry_shadow_element(
    shadow_outlines: Vec<ibis_doc_model::Outline>,
    place_map: Placement,
    s: ibis_doc_model::Shadow,
    frame: EmuRect,
    stroke_half_emu: i64,
    at_px: (f32, f32),
    scale: f32,
    color_mode: ColorMode,
) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let exact = exact_origin(b.origin, at_px, window.scale_factor());
            if s.has_transform() {
                let (w_emu, h_emu) = (frame.width as f64, frame.height as f64);
                let anchor = shadow_anchor(s.align, w_emu, h_emu, stroke_half_emu as f64);
                let blur = s.blur as f32 * scale;
                let color = hsla_mode(s.color, color_mode);
                render_transformed_shadow(window, &shadow_outlines, anchor, &s, blur, color, exact, scale);
            } else {
                let (dx, dy, blur, color) = shadow_parts(s, scale);
                let origin = point(exact.x + px(dx), exact.y + px(dy));
                let mapped: Vec<Vec<Vec<(f32, f32)>>> = shadow_outlines
                    .iter()
                    .filter(|o| o.fill != ibis_doc_model::PathFill::None)
                    .map(|outline| {
                        outline
                            .subpaths
                            .iter()
                            .map(|sub| {
                                let points: Vec<(f32, f32)> = sub.points.iter().map(|&(x, y)| (x as f32, y as f32)).collect();
                                place_map.map(&points, origin, scale).iter().map(|p| (f32::from(p.x), f32::from(p.y))).collect()
                            })
                            .collect()
                    })
                    .collect();
                paint_outline_shadow(window, &mapped, blur, color);
            }
        },
    )
    .absolute()
    .size_full()
    .into_any_element()
}

fn picture_element(container: Div, shape: &Shape, picture: &Picture, frame: EmuRect, scale: f32, res: &Resources) -> Div {
    let (w, h) = (frame.width as f32 * scale, frame.height as f32 * scale);
    let radius = px(w.min(h) * picture.corner as f32 / 100_000.0);
    // The outline, over the picture.
    // Centred on the picture's edge, half of it outside, and dashed as the line is (as PowerPoint draws a picture's border).
    // When the picture is clipped to a non-Rect preset geometry (`round2DiagRect`, `ellipse`, `snip2DiagRect`, …),
    // stroke the geometry outline path directly instead of a sharp-cornered rectangle quad (#461 B).
    let at = (shape.frame.x as f32 * scale, shape.frame.y as f32 * scale);
    let at_px = (frame.x as f32 * scale, frame.y as f32 * scale);
    let custom_geom = picture.geometry.as_ref().filter(|g| !matches!(g, Geometry::Rect));
    let make_outline = || {
        picture.stroke.as_ref().map(|stroke| match custom_geom {
            Some(geom) => picture_geometry_stroke_element(geometry_outlines(geom, frame), Placement::new(shape, frame), stroke.clone(), at_px, scale, !res.exact, res.color_mode),
            None => outline_element(stroke, w, h, radius, scale, picture.corner == 0 && picture.geometry.is_none(), at, res.color_mode),
        })
    };

    // A video playing: its newest frame, in place of the poster, preserving corner, outline and shadow.
    #[cfg(any(target_os = "macos",all(windows,feature="export"),target_family="wasm"))]
    if let Some(ref clip) = picture.clip
        && let Some(live) = res.live_frame(clip.media)
    {
        #[cfg(target_os="macos")]
        let live=gpui::surface(live).absolute().size_full().object_fit(ObjectFit::Fill).into_any_element();
        #[cfg(any(all(windows,feature="export"),target_family="wasm"))]
        let live=body_picture::img(body_picture::render(live)).absolute().size_full().object_fit(ObjectFit::Fill).into_any_element();
        let mut el = container
            .rounded(radius)
            .overflow_hidden()
            .child(live)
            .children(make_outline());
        if let Some(s) = picture.shadow {
            let (dx, dy, blur, color) = shadow_parts(s, scale);
            el = el.shadow(vec![BoxShadow { color, offset: point(px(dx), px(dy)), blur_radius: px(blur / 3.0), spread_radius: px(0.), inset: false }]);
        }
        return el;
    }
    // A soft edge on the GPU (K0119): where the opacity is half and the spread of its rise inside the edge, in pixels, from `soft_edge.rs`'s one place for the measured numbers.
    // (Not when exporting: the PDF has the SVG's mask.)
    let soft_px: Option<(f32, f32)> = picture.soft_edge.filter(|r| *r > 0 && !res.exact).map(|r| {
        let rad = r as f32 * scale;
        (rad * crate::soft_edge::SHIFT as f32, rad * crate::soft_edge::SIGMA as f32)
    });
    let turned = shape.rotation.rem_euclid(21_600_000) != 0 || shape.flip_h || shape.flip_v;
    // A plain picture (no shape to cut to, no effects) is turned by the GPU: the one texture of the picture, drawn turned and mirrored (K0119). Else an SVG of it, turned.
    let turned_picture = if turned {
        match plain_turn_source(shape, picture, frame, res) {
            Some((raster, color, outline)) => Some(TurnedPicture::Sprite(raster, color, picture.corner, matches!(picture.geometry, Some(Geometry::Ellipse)), outline.map(Arc::new), soft_px)),
            None => rotated_image(shape, picture, frame, false, res).map(|(image, bounds)| TurnedPicture::Svg(image, bounds)),
        }
    } else {
        None
    };
    if let Some(turned_picture) = turned_picture {
        let geom = picture
            .geometry
            .clone()
            .or_else(|| (picture.corner > 0).then_some(Geometry::RoundRect { radius: picture.corner }))
            .unwrap_or(Geometry::Rect);
        let outlines = geometry_outlines(&geom, frame);
        let place_map = Placement::new(shape, frame);
        let stroke_half_emu = picture.stroke.as_ref().map(|st| st.width / 2).unwrap_or(0);
        let shadow_outlines = shadow_outlines(&geom, frame, stroke_half_emu as f64);
        let at_px = (frame.x as f32 * scale, frame.y as f32 * scale);
        let on_pixels = !res.exact;
        let color_mode = res.color_mode;
        let mut cont = container;
        // A picture casting its shape's shadow: the shadow's picture turned and mirrored as the picture is, moved by the shadow's offset, which does not turn
        // (`rotWithShape` is not applied to it, B4). The blur is the shadow picture's soft edge, as an unturned picture's without room for it to spill.
        let turned_silhouette = picture.shadow.filter(|_| picture.stroke.is_none()).and_then(|s| {
            let mut shade = silhouette_shade(picture, s, res)?;
            let k = res.image_size(picture.media).map_or(0.0, |(px_w, _)| px_w as f64 / frame.width.max(1) as f64);
            shade.soft_edge = (s.blur > 0).then(|| (s.blur as f64 / 3.0 * k * 12_700.0) as i64).filter(|v| *v > 0);
            let (image, bounds) = rotated_image(shape, &shade, frame, false, res)?;
            let angle = (s.direction as f64 / 60_000.0).to_radians();
            let moved = EmuRect { x: bounds.x + (s.distance as f64 * angle.cos()).round() as i64, y: bounds.y + (s.distance as f64 * angle.sin()).round() as i64, ..bounds };
            Some((image, moved))
        });
        if let Some((image, bounds)) = turned_silhouette {
            cont = cont.child(place(body_picture::img(res.svg_picture(image)), bounds, scale).object_fit(ObjectFit::Fill));
        } else if let Some(s) = picture.shadow {
            cont = cont.child(picture_geometry_shadow_element(shadow_outlines, place_map, s, frame, stroke_half_emu, at_px, scale, color_mode));
        }
        if let Some(bg_color) = picture.effects.background {
            let fill_outlines = outlines.clone();
            let fill_map = place_map;
            cont = cont.child(
                canvas(
                    |_, _, _| {},
                    move |b, _, window, _| {
                        let exact = exact_origin(b.origin, at_px, window.scale_factor());
                        for outline in fill_outlines.iter().filter(|o| o.fill != ibis_doc_model::PathFill::None) {
                            let subpaths: Vec<(Vec<Point<Pixels>>, bool)> = outline
                                .subpaths
                                .iter()
                                .map(|sub| {
                                    let points: Vec<(f32, f32)> = sub.points.iter().map(|&(x, y)| (x as f32, y as f32)).collect();
                                    (fill_map.map(&points, exact, scale), sub.closed)
                                })
                                .collect();
                            if let Some(p) = compound_path(&subpaths, None) {
                                window.paint_path(p, hsla_mode(bg_color, color_mode));
                            }
                        }
                    },
                )
                .absolute()
                .size_full(),
            );
        }
        // The rotated picture covers its bounding box, around the frame.
        cont = match turned_picture {
            TurnedPicture::Svg(image, bounds) => cont.child(place(body_picture::img(res.svg_picture(image)), bounds, scale).object_fit(ObjectFit::Fill)),
            TurnedPicture::Sprite(raster, color, corner, elliptical, outline, soft) => {
                let (rotation, flip_h, flip_v) = (shape.rotation.rem_euclid(21_600_000) as f32 / 60_000.0 * std::f32::consts::PI / 180.0, shape.flip_h, shape.flip_v);
                let crop = picture.crop;
                cont.child(
                    canvas(
                        |_, _, _| {},
                        move |b, _, window, _| {
                            let exact = exact_origin(b.origin, at_px, window.scale_factor());
                            let frac = |v: i32| v as f32 / 100_000.0;
                            let (visible_w, visible_h) = ((1.0 - frac(crop.left) - frac(crop.right)).max(0.01), (1.0 - frac(crop.top) - frac(crop.bottom)).max(0.01));
                            let frame_bounds = Bounds { origin: exact, size: gpui_kit::size(px(w), px(h)) };
                            let image_bounds = Bounds {
                                origin: point(exact.x - px(frac(crop.left) / visible_w * w), exact.y - px(frac(crop.top) / visible_h * h)),
                                size: gpui_kit::size(px(w / visible_w), px(h / visible_h)),
                            };
                            let radius = px(w.min(h) * corner as f32 / 100_000.0);
                            let (frame_bounds, image_bounds, corners, elliptical, outline) = margin_sprite(frame_bounds, image_bounds, rotation, (flip_h, flip_v), elliptical, radius, outline.clone());
                            let _ = body_picture::paint_soft(window, frame_bounds, image_bounds, corners, elliptical, outline.as_deref(), soft.map(|(a, b)| (px(a), px(b))), raster.clone(), 0, false, rotation, flip_h, flip_v, color);
                        },
                    )
                    .absolute()
                    .size_full(),
                )
            }
        };
        if let Some(stroke) = picture.stroke.clone() {
            cont = cont.child(picture_geometry_stroke_element(outlines, place_map, stroke, at_px, scale, on_pixels, color_mode));
        }
        return cont;
    }
    if !res.has_picture(picture.media) {
        return container;
    }
    // Cut to a shape, or given colour effects, or upscaled beyond its source pixels (where GPUI's
    // unpadded texture atlas would bleed transparent edge texels under linear filtering): one SVG
    // rasterized with edge clamping.
    let upscaled = res.image_size(picture.media).is_some_and(|(pw, ph)| {
        let frac = |v: i32| v as f32 / 100_000.0;
        let vw = (1.0 - frac(picture.crop.left) - frac(picture.crop.right)).max(0.01);
        let vh = (1.0 - frac(picture.crop.top) - frac(picture.crop.bottom)).max(0.01);
        let draw_w = (w * 2.0).max(frame.width as f32 / 9_525.0);
        let draw_h = (h * 2.0).max(frame.height as f32 / 9_525.0);
        draw_w > pw as f32 * vw + 0.5 || draw_h > ph as f32 * vh + 0.5
    });
    // (An enlarged picture is no longer an SVG for its edges' sake: the sprite samples inside its tile, K0119.)
    let _ = upscaled;
    // The color effect that is one matrix is the GPU's, from the picture's own texture (a duotone alone has its own step below): not an SVG.
    // Rounded corners (a picture cut to a rounded rectangle) are the sprite's too: its corner radii.
    let ellipse = matches!(picture.geometry, Some(Geometry::Ellipse));
    let cut_outline = picture_outline((shape.flip_h, shape.flip_v), picture, frame).map(Arc::new);
    let rounded_only = ellipse || cut_outline.is_some() || soft_px.is_some() || (picture.corner > 0 && picture.geometry.as_ref().is_none_or(|g| *g == Geometry::Rect));
    let color_sprite = gpu_color_transform(picture)
        .filter(|_| !res.forced_derived.get())
        .filter(|color| color.is_some() || rounded_only)
        .filter(|_| picture.reflection.is_none() && picture.tile.is_none() && picture.fill_rect.is_none() && (picture.soft_edge.is_none() || soft_px.is_some()) && picture.artistic_effect.is_none() && res.formats.get(&picture.media) != Some(&MediaFormat::Gif))
        .and_then(|color| match res.picture(picture.media)? {
            ImageSource::Render(raster) => Some((raster, color.unwrap_or_default())),
            _ => None,
        });
    let styled = (((!picture.effects.is_none() || picture.luminance.is_some()) && color_sprite.is_none())
        || picture.geometry.as_ref().is_some_and(|g| *g != Geometry::Rect && !((*g == Geometry::Ellipse || cut_outline.is_some()) && color_sprite.is_some()))
        || (picture.corner > 0 && color_sprite.is_none())
        || (picture.duotone.is_some() && picture.clear.is_some() && color_sprite.is_none())
        || picture.tile.is_some()
        || picture.fill_rect.is_some()
        || (picture.soft_edge.is_some() && color_sprite.is_none())
        || picture.artistic_effect.is_some())
        .then(|| styled_picture_image(shape, picture, frame, res))
        .flatten();
    // A duotone alone (no cut, no other effect, no reflection) is the GPU's: the picture's own texture with a color transform, no picture made for the colors (K0119).
    let duotone_sprite = picture
        .duotone
        .filter(|_| styled.is_none() && picture.clear.is_none() && picture.reflection.is_none() && !res.forced_derived.get())
        .and_then(|(dark, light)| match res.picture(picture.media)? {
            ImageSource::Render(raster) if res.formats.get(&picture.media) != Some(&MediaFormat::Gif) => {
                let unit = |c: ibis_doc_model::Rgb| [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0];
                Some((raster, gpui_kit::ColorTransform::duotone(unit(dark), unit(light))))
            }
            _ => None,
        });
    let duotone_sprite = duotone_sprite.or(color_sprite);
    let color_by_gpu = duotone_sprite.is_some();
    let recoloured = picture.duotone.filter(|_| styled.is_none() && duotone_sprite.is_none()).and_then(|(dark, light)| {
        let key = (picture.media, dark, light);
        if let Some(found) = res.duotones.borrow().get(&key) {
            return Some(found.clone());
        }
        let (encoding, data) = res.source(picture.media)?;
        let rgb = |c: ibis_doc_model::Rgb| (c.r(), c.g(), c.b());
        // picture-source-ok: the document's own picture of an image, with the compressed bytes shared with the model, or a derived one kept in a picture cache of `Resources`.
        let image = Arc::new(Image::from_bytes(ImageFormat::Svg, crate::picture_svg::duotone_picture(&data, encoding, rgb(dark), rgb(light))));
        res.duotones.borrow_mut().insert(key, image.clone());
        Some(image)
    });
    // A colour set transparent (not combined with a duotone).
    let cleared = picture.clear.filter(|_| recoloured.is_none() && styled.is_none() && duotone_sprite.is_none()).and_then(|clear| {
        let key = (picture.media, clear, clear);
        if let Some(found) = res.duotones.borrow().get(&key) {
            return Some(found.clone());
        }
        let (encoding, data) = res.source(picture.media)?;
        // picture-source-ok: the document's own picture of an image, with the compressed bytes shared with the model, or a derived one kept in a picture cache of `Resources`.
        let image = Arc::new(Image::from_bytes(ImageFormat::Svg, crate::picture_svg::clear_colour_picture(&data, encoding, (clear.r(), clear.g(), clear.b()))));
        res.duotones.borrow_mut().insert(key, image.clone());
        Some(image)
    });
    // Recoloured pictures are loaded by GPUI; the picture itself once decoded.
    let Some(image) = styled.clone().or(recoloured).or(cleared).map(|image| res.svg_picture(image)).or_else(|| res.picture_at_crop_size(picture.media, w, h, picture.crop)) else { return container };
    // (The crop is in the styled picture already.)
    let c = if styled.is_some() { ibis_doc_model::Crop::default() } else { picture.crop };
    let frac = |v: i32| v as f32 / 100_000.0;
    let visible_w = (1.0 - frac(c.left) - frac(c.right)).max(0.01);
    let visible_h = (1.0 - frac(c.top) - frac(c.bottom)).max(0.01);
    // A brightness overlay reflecting luminance.
    let lum_overlay = picture.luminance.filter(|_| styled.is_none() && !color_by_gpu).and_then(|(bright, _)| {
        if bright > 0 {
            let alpha = ibis_doc_model::Alpha::from_fraction((bright as f64 / 100_000.0).clamp(0.0, 0.85));
            Some(div().absolute().size_full().bg(hsla(DocColor { rgb: ibis_doc_model::Rgb(0xffffff), alpha, theme: None })))
        } else if bright < 0 {
            let alpha = ibis_doc_model::Alpha::from_fraction(((-bright) as f64 / 100_000.0).clamp(0.0, 0.85));
            Some(div().absolute().size_full().bg(hsla(DocColor { rgb: ibis_doc_model::Rgb(0x000000), alpha, theme: None })))
        } else {
            None
        }
    });

    let mut cont = container.rounded(radius);
    if let Some(s) = picture.shadow {
        let (dx, dy, blur, color) = shadow_parts(s, scale);
        // A picture that can be transparent casts a shadow of its shape (its opaque parts in the shadow's
        // colour), not of its frame; a JPEG has no transparent parts, so the frame's will do.
        let silhouette = silhouette_shade(picture, s, res)
            .and_then(|mut shade| {
                // The blur (a Gaussian of a third of its radius, as `blur_shadow`) spills past the picture: the shadow's picture is the frame
                // enlarged by three deviations, the picture in the middle (`fill_rect`); a cut picture keeps the frame (its outline is the frame's).
                let sigma = s.blur as f64 / 3.0;
                let spill = (sigma * 3.0).ceil() as i64;
                if s.blur > 0 && picture.geometry.is_none() && picture.fill_rect.is_none() && picture.corner == 0 && picture.tile.is_none() {
                    let wide = EmuRect { x: frame.x, y: frame.y, width: frame.width + 2 * spill, height: frame.height + 2 * spill };
                    let (ix, iy) = ((spill as f64 / wide.width as f64 * 100_000.0).round() as i32, (spill as f64 / wide.height as f64 * 100_000.0).round() as i32);
                    shade.fill_rect = Some([ix, iy, ix, iy]);
                    return styled_image_blurred(shape.flip_h, shape.flip_v, &shade, wide, sigma, res).map(|image| (image, spill));
                }
                let k = res.image_size(picture.media).map_or(0.0, |(px_w, _)| px_w as f64 / frame.width.max(1) as f64);
                shade.soft_edge = (s.blur > 0).then(|| (s.blur as f64 / 3.0 * k * 12_700.0) as i64).filter(|v| *v > 0);
                styled_image(shape.flip_h, shape.flip_v, false, &shade, frame, res).map(|image| (image, 0))
            });
        match silhouette {
            Some((image, spill)) => {
                let m = spill as f32 * scale;
                cont = cont.child(div().absolute().left(px(dx - m)).top(px(dy - m)).w(px(w + 2.0 * m)).h(px(h + 2.0 * m)).child(body_picture::img(res.svg_picture(image)).absolute().size_full().object_fit(ObjectFit::Fill)));
                // The line's shadow, moved as the shadow is: a band as wide as the line outside the picture's edge (PowerPoint for Windows, 2026-12-16, the disc of B3 with
                // lines of 1, 3 and 6 pt: the shadow's box reached 1.3, 3.3 and 6.3 pt beyond the frame's, the line's own width; the line itself is centred on the edge).
                if let Some(stroke) = &picture.stroke {
                    let lw = stroke.width as f32 * scale;
                    cont = cont.child(div().absolute().left(px(dx - lw)).top(px(dy - lw)).w(px(w + 2.0 * lw)).h(px(h + 2.0 * lw)).border(px(lw)).border_color(color));
                }
            }
            None => {
                if let Some(geom) = custom_geom {
                    let stroke_half_emu = picture.stroke.as_ref().map(|st| st.width / 2).unwrap_or(0);
                    let shadow_outlines = shadow_outlines(geom, frame, stroke_half_emu as f64);
                    cont = cont.child(picture_geometry_shadow_element(shadow_outlines, Placement::new(shape, frame), s, frame, stroke_half_emu, at_px, scale, res.color_mode));
                } else {
                    cont = cont.shadow(vec![BoxShadow { color, offset: point(px(dx), px(dy)), blur_radius: px(blur / 3.0), spread_radius: px(0.), inset: false }]);
                }
            }
        }
    }
    if let Some(r) = picture.reflection
        && r.sy == -100_000
        && (r.distance == 0 || r.direction == 5_400_000)
    {
        let gap = r.distance as f32 * scale;
        cont = cont.child(
            div()
                .absolute()
                .left(px(0.))
                .top(px(h + gap))
                .w(px(w))
                .h(px(h))
                .rounded(radius)
                .overflow_hidden()
                .opacity(0.35)
                .child(
                    body_picture::img(image.clone())
                        .absolute()
                        .size_full()
                        .object_fit(ObjectFit::Fill),
                ),
        );
    }

    // The whole picture, sized and offset so the cropped part fills the frame.
    let whole = body_picture::img(image.clone())
        .absolute()
        .left(relative(-frac(c.left) / visible_w))
        .top(relative(-frac(c.top) / visible_h))
        .w(relative(1.0 / visible_w))
        .h(relative(1.0 / visible_h))
        .object_fit(ObjectFit::Fill);
    // A cropped picture is the sprite's too: one rectangle put on the device pixels once, with the part of the picture that shows. (The whole picture in a clipped box puts
    // the picture and the box on the pixels apart, up to a pixel off: and the GPU mixes what is cut away into the edge; the sprite keeps to the part that shows, K0192.)
    let cropped_sprite = match &image {
        ImageSource::Render(raster) if c != ibis_doc_model::Crop::default() && raster.frame_count() <= 1 => Some((raster.clone(), gpui_kit::ColorTransform::default())),
        _ => None,
    };
    let whole_sprite = duotone_sprite.or(cropped_sprite).map(|(raster, color)| {
        let crop = c;
        let outline = cut_outline.clone();
        canvas(
            |_, _, _| {},
            move |b, _, window, _| {
                let frac = |v: i32| v as f32 / 100_000.0;
                let (visible_w, visible_h) = ((1.0 - frac(crop.left) - frac(crop.right)).max(0.01), (1.0 - frac(crop.top) - frac(crop.bottom)).max(0.01));
                let image_bounds = Bounds {
                    origin: point(b.origin.x - b.size.width * (frac(crop.left) / visible_w), b.origin.y - b.size.height * (frac(crop.top) / visible_h)),
                    size: gpui_kit::size(b.size.width / visible_w, b.size.height / visible_h),
                };
                let (b, image_bounds, corners, ellipse, outline) = margin_sprite(b, image_bounds, 0.0, (false, false), ellipse, radius, outline.clone());
                let _ = body_picture::paint_soft(window, b, image_bounds, corners, ellipse, outline.as_deref(), soft_px.map(|(a, b)| (px(a), px(b))), raster.clone(), 0, false, 0.0, false, false, color);
            },
        )
        .absolute()
        .size_full()
    });
    // An animated GIF plays in the slide show: an image with an id keeps its
    // frame (GPUI advances it by the frames' delays).
    let animated = res.animate_pictures.get() && matches!(&image, ImageSource::Render(data) if data.frame_count() > 1);
    // The picture is cut to the frame; its outline, half of it outside, is not.
    let cut = div()
        .absolute()
        .size_full()
        .rounded(radius)
        .overflow_hidden()
        .when_some(picture.effects.background, |d, c| d.bg(hsla_mode(c, res.color_mode)));
    let cut = if let Some(sprite) = whole_sprite {
        cut.child(sprite)
    } else if animated {
        cut.child(whole.id(ElementId::Name(format!("gif-{}", shape.id.0).into())))
    } else {
        cut.child(whole)
    };
    cont.child(cut.children(lum_overlay)).children(make_outline())
}

/// The picture a picture's shadow `s` is made of when the shadow has the picture's shape (its opaque parts in the shadow's colour), not its frame's; `None` when the
/// frame's box casts it. PowerPoint for Windows (Microsoft 365, 2026-12-16; `tasks/doc/test-design/odp-render-a-b-d.md` B1 to B4: a clear PNG with an opaque disc and an
/// outer shadow): a picture with no fill (`a:noFill` or none) casts the disc, turned or mirrored as the picture is; one with a fill (`a:solidFill`) casts the frame's box.
/// A line (`a:ln`) casts its own shadow besides the disc's (B3: the box of the shadow is the line's, its inside shows only the disc's), which the caller draws; a line
/// around another shape than the frame's rectangle is left to the frame's box. A JPEG has no clear parts: its box.
fn silhouette_shade(picture: &Picture, s: ibis_doc_model::Shadow, res: &Resources) -> Option<Picture> {
    let plain_frame = picture.geometry.is_none() && picture.corner == 0;
    if picture.effects.background.is_some() || (picture.stroke.is_some() && !plain_frame) {
        return None;
    }
    res.source(picture.media).filter(|(encoding, _)| !matches!(encoding, crate::picture_svg::Encoding::Jpeg))?;
    let mut shade = Picture::new(picture.media);
    shade.crop = picture.crop;
    shade.geometry = picture.geometry.clone();
    shade.effects.replace = Some(s.color.rgb);
    shade.effects.opacity = Some(s.color.alpha.ooxml() as i32);
    Some(shade)
}

/// The most points of an outline a picture is cut to on the GPU (every pixel of its cell looks at a few edges; the table holds 65 536 points): a shape with more is an SVG.
const MAX_OUTLINE_POINTS: usize = 512;

/// The outline of the shape a picture is cut to, as the GPU cuts it (K0119 B): the contours of its geometry (not a rectangle or an ellipse, which the sprite cuts itself) in 0..1 of
/// the frame, mirrored as the shape is. `None` when it has no such shape or its outline is too long.
fn picture_outline(shape_flip: (bool, bool), picture: &Picture, frame: EmuRect) -> Option<gpui_kit::ShapeOutline> {
    let geometry = picture.geometry.as_ref()?;
    if matches!(geometry, Geometry::Rect | Geometry::Ellipse) {
        return None;
    }
    let local = EmuRect { x: 0, y: 0, ..frame };
    contours_of(&geometry_outlines(geometry, local), frame, shape_flip)
}

/// The contours of `outlines` (frame-relative EMU) in 0..1 of the frame, mirrored as the shape is, for the GPU to cut a picture to; `None` when there are none or too many points.
fn contours_of(outlines: &[ibis_doc_model::Outline], frame: EmuRect, shape_flip: (bool, bool)) -> Option<gpui_kit::ShapeOutline> {
    let (w, h) = (frame.width.max(1) as f64, frame.height.max(1) as f64);
    let mut contours: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut points = 0;
    for outline in outlines.iter().filter(|o| o.fill != ibis_doc_model::PathFill::None) {
        for sub in &outline.subpaths {
            let mut contour: Vec<[f32; 2]> = sub.points.iter().map(|&(x, y)| {
                let (x, y) = (x / w, y / h);
                [(if shape_flip.0 { 1.0 - x } else { x }) as f32, (if shape_flip.1 { 1.0 - y } else { y }) as f32]
            }).collect();
            // A contour closed by repeating its first point has that point once.
            if contour.len() > 3 && contour.first() == contour.last() {
                contour.pop();
            }
            if contour.len() >= 3 {
                points += contour.len() + 1;
                contours.push(contour);
            }
        }
    }
    (!contours.is_empty() && points <= MAX_OUTLINE_POINTS).then_some(gpui_kit::ShapeOutline { contours })
}

/// The GPU's sprite of a picture with a transparent margin (a negative crop: the picture smaller than its frame, K0119 T10, T16): the sprite is the part of the frame the picture
/// covers (`paint_image_soft` draws the frame's part of the picture), so it is placed where the frame's flip and turn about the frame's centre put that part (the sprite turns and
/// mirrors about its own centre), and it is cut by the frame's shape (its outline, ellipse or rounded corners) put in the sprite's terms, not by the shape fitted to the sprite.
/// Bounds, corners, whether an ellipse and the outline to draw with; as they are when the picture covers the frame.
fn margin_sprite(
    frame: Bounds<Pixels>,
    image: Bounds<Pixels>,
    rotation: f32,
    (flip_h, flip_v): (bool, bool),
    elliptical: bool,
    radius: Pixels,
    outline: Option<Arc<gpui_kit::ShapeOutline>>,
) -> (Bounds<Pixels>, Bounds<Pixels>, gpui_kit::Corners<Pixels>, bool, Option<Arc<gpui_kit::ShapeOutline>>) {
    let visible = frame.intersect(&image);
    let (fw, fh) = (f32::from(frame.size.width), f32::from(frame.size.height));
    let (vw, vh) = (f32::from(visible.size.width), f32::from(visible.size.height));
    if visible == frame || fw <= 0.0 || fh <= 0.0 || vw <= 0.0 || vh <= 0.0 {
        return (frame, image, gpui_kit::Corners::all(radius), elliptical, outline);
    }
    // The frame's shape in 0..1 of the frame, mirrored as the shape is (as `contours_of`).
    let frame_contours: Option<Vec<Vec<[f32; 2]>>> = if let Some(o) = outline {
        Some(o.contours.clone())
    } else if elliptical {
        Some(vec![(0..96).map(|i| {
            let t = i as f32 / 96.0 * std::f32::consts::TAU;
            [0.5 + 0.5 * t.cos(), 0.5 + 0.5 * t.sin()]
        }).collect()])
    } else if f32::from(radius) > 0.0 {
        let r = f32::from(radius).min(fw / 2.0).min(fh / 2.0);
        let mut contour = Vec::new();
        for (cx, cy, start) in [(fw - r, r, -90.0f32), (fw - r, fh - r, 0.0), (r, fh - r, 90.0), (r, r, 180.0)] {
            for k in 0..=8 {
                let a = (start + k as f32 * 90.0 / 8.0).to_radians();
                contour.push([(cx + r * a.cos()) / fw, (cy + r * a.sin()) / fh]);
            }
        }
        Some(vec![contour])
    } else {
        None
    };
    // Where the part shown is in the frame, mirrored as the shape is (before the turn).
    let (ox, oy) = (f32::from(visible.origin.x - frame.origin.x), f32::from(visible.origin.y - frame.origin.y));
    let ox = if flip_h { fw - ox - vw } else { ox };
    let oy = if flip_v { fh - oy - vh } else { oy };
    let outline = frame_contours.map(|contours| {
        Arc::new(gpui_kit::ShapeOutline { contours: contours.into_iter().map(|c| c.into_iter().map(|[x, y]| [(x * fw - ox) / vw, (y * fh - oy) / vh]).collect()).collect() })
    });
    // From the frame's centre to the part's: mirrored as the shape is, turned with it.
    let d = (ox + vw / 2.0 - fw / 2.0, oy + vh / 2.0 - fh / 2.0);
    let (s, c) = rotation.sin_cos();
    let turned = (d.0 * c - d.1 * s, d.0 * s + d.1 * c);
    let now = (f32::from(visible.origin.x - frame.origin.x) + vw / 2.0 - fw / 2.0, f32::from(visible.origin.y - frame.origin.y) + vh / 2.0 - fh / 2.0);
    let shift = point(px(turned.0 - now.0), px(turned.1 - now.1));
    let moved = |b: Bounds<Pixels>| Bounds { origin: b.origin + shift, size: b.size };
    (moved(frame), moved(image), gpui_kit::Corners::default(), false, outline)
}

/// How a turned picture is drawn: the SVG of it turned (cut or recoloured pictures), or its own texture turned by the GPU.
enum TurnedPicture {
    Svg(Arc<Image>, EmuRect),
    Sprite(Arc<RenderImage>, gpui_kit::ColorTransform, u32, bool, Option<Arc<gpui_kit::ShapeOutline>>, Option<(f32, f32)>),
}

/// The color effect of `picture` as a transform the GPU puts on the picture's own texture (K0119): `Some(None)` when it has no color effect, `Some(Some(t))`
/// when it has exactly one that a matrix tells (gray, black and white at a threshold, brightness and contrast, saturation, a duotone), `None` when it needs the
/// SVG (several together, whose steps are each kept between 0 and 1, unless they are all matrices that compose). The picture's transparency is the last step of every one,
/// the transform's `transparency` (after any kind: #365, a color made clear, a matrix and a transparency together are one pass).
fn gpu_color_transform(picture: &Picture) -> Option<Option<gpui_kit::ColorTransform>> {
    use gpui_kit::ColorTransform;
    let e = &picture.effects;
    let unit_rgb = |c: ibis_doc_model::Rgb| [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0];
    let gray = [0.2126_f32, 0.7152, 0.0722];
    let mut found: Vec<ColorTransform> = Vec::new();
    if e.grayscale {
        found.push(ColorTransform::grayscale());
    }
    if let Some(t) = e.bilevel {
        // Gray, then a slope of 1000 about the threshold: a step (the SVG's `linear(1000, -1000 t)`).
        let t = t as f32 / 100_000.0;
        found.push(ColorTransform::matrix([gray.map(|w| w * 1000.0); 3], [-1000.0 * t; 3]));
    }
    if let Some((bright, contrast)) = picture.luminance {
        let (b, c) = (bright as f32 / 100_000.0, contrast as f32 / 100_000.0);
        let k = if c >= 0.0 { 1.0 / (1.0 - c).max(0.001) } else { 1.0 + c };
        found.push(ColorTransform::matrix([[k, 0.0, 0.0], [0.0, k, 0.0], [0.0, 0.0, k]], [0.5 - 0.5 * k + b; 3]));
    }
    if let Some((dark, light)) = picture.duotone {
        found.push(ColorTransform::duotone(unit_rgb(dark), unit_rgb(light)));
    }
    // Every colour replaced by one, the opacity kept (`a:clrRepl`; the SVG's flood in the picture's alpha): a matrix with no colour in it and the colour as its offset.
    if let Some(c) = e.replace {
        found.push(ColorTransform::matrix([[0.0; 3]; 3], unit_rgb(c)));
    }
    if let Some(sat) = e.saturation {
        let s = sat as f32 / 100_000.0;
        found.push(ColorTransform::matrix(
            [[0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s], [0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s], [0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s]],
            [0.0; 3],
        ));
    }
    // A color made transparent (the SVG's slope was 85) and an opacity: the pixel's opacity from its color (kind 2).
    if let Some(clear) = picture.clear {
        found.push(ColorTransform::transparent_color(unit_rgb(clear), 85.0));
    }
    // A colour changed into another (`a:clrChange`; the SVG's mask of four levels a channel, kind 4): alone only (it is not a matrix, and mixes with nothing).
    if let Some((from, to)) = e.change {
        found.push(ColorTransform::color_change(unit_rgb(from), unit_rgb(to), 255.0 / 4.0));
    }
    // The picture's transparency, the SVG's last step: the transform's transparency after it, whatever its kind (the GPU's, from the picture's own texels, so a colour made clear is
    // cleared before they are blended: #365 T25, T25b, as the SVG's, enlarged first, the cleared green next to the red was a fringe of greens).
    let opacity = e.opacity.map(|o| (o as f32 / 100_000.0).clamp(0.0, 1.0));
    let with_opacity = |t: ColorTransform| opacity.map_or(t, |o| t.with_opacity(o));
    match found.len() {
        0 => Some(opacity.map(|o| ColorTransform::default().with_opacity(o))),
        1 => Some(found.pop().map(with_opacity)),
        _ => {
            // Several effects: the matrices (gray, black and white, brightness and contrast, a duotone, a replaced colour, saturation) are one matrix when the SVG's keeping each step between
            // 0 and 1 changes nothing (see `compose_matrices`); with them at most one opacity from the colour (a transparent colour, of the colour before the matrices: the SVG's first
            // step, and the matrix leaves the alpha alone), in one pass (kind 5); the transparency after them (`with_opacity`). Anything else is the SVG's.
            let (matrices, others): (Vec<_>, Vec<_>) = found.into_iter().partition(|t| t.kind == 1);
            if others.iter().any(|t| t.kind != 2) || others.len() > 1 || matrices.is_empty() {
                return None;
            }
            let matrix = matrices.into_iter().try_fold(None::<ColorTransform>, |done, next| match done {
                None => Some(Some(next)),
                Some(first) => compose_matrices(first, next).map(Some),
            })??;
            match others.first() {
                None => Some(Some(with_opacity(matrix))),
                Some(alpha) => {
                    let (m, p) = (matrix.params, alpha.params);
                    Some(Some(with_opacity(ColorTransform::matrix_with_opacity(
                        [[m[0], m[1], m[2]], [m[3], m[4], m[5]], [m[6], m[7], m[8]]],
                        [m[9], m[10], m[11]],
                        [p[0], p[1], p[2]],
                        p[3],
                    ))))
                }
            }
        }
    }
}

/// `first` and then `second`, two color matrices, as one matrix: `second(first(x))`. The SVG keeps the colors between 0 and 1 after each step and the shader only after the last; so the two are
/// one matrix only where `first` cannot take a color out of 0..1 for any color that goes in (its rows' least and greatest values over the cube of colors are inside 0..1: a gray, a duotone,
/// a saturation that is not above one): else `None` (the effects stay the SVG's).
fn compose_matrices(first: gpui_kit::ColorTransform, second: gpui_kit::ColorTransform) -> Option<gpui_kit::ColorTransform> {
    let (a, b) = (&first.params, &second.params);
    let mut m = [[0.0_f32; 3]; 3];
    let mut offset = [0.0_f32; 3];
    for row in 0..3 {
        let coefficients = [a[row * 3], a[row * 3 + 1], a[row * 3 + 2]];
        let low: f32 = a[9 + row] + coefficients.iter().map(|c| c.min(0.0)).sum::<f32>();
        let high: f32 = a[9 + row] + coefficients.iter().map(|c| c.max(0.0)).sum::<f32>();
        const SLACK: f32 = 1.0 / 1024.0;
        if low < -SLACK || high > 1.0 + SLACK {
            return None;
        }
    }
    for row in 0..3 {
        for col in 0..3 {
            m[row][col] = (0..3).map(|k| b[row * 3 + k] * a[k * 3 + col]).sum();
        }
        offset[row] = b[9 + row] + (0..3).map(|k| b[row * 3 + k] * a[9 + k]).sum::<f32>();
    }
    Some(gpui_kit::ColorTransform::matrix(m, offset))
}

/// The picture's own decoded image, when a plain turned picture can be drawn from it by the GPU: no shape to cut to, no rounded corners, no color or edge
/// effect, no tiling or fill rectangle, not an animation (K0119: the turn, the mirroring, the crop and the margin of a negative crop are the sprite's, one texture
/// serves every angle: no derived picture is made).
fn plain_turn_source(shape: &Shape, picture: &Picture, frame: EmuRect, res: &Resources) -> Option<(Arc<RenderImage>, gpui_kit::ColorTransform, Option<gpui_kit::ShapeOutline>)> {
    if res.forced_derived.get() {
        return None;
    }
    let outline = picture_outline((shape.flip_h, shape.flip_v), picture, frame);
    let color = gpu_color_transform(picture)?;
    let plain = (outline.is_some() || picture.geometry.as_ref().is_none_or(|g| matches!(g, Geometry::Rect | Geometry::Ellipse)))
        && picture.tile.is_none()
        && picture.fill_rect.is_none()
        && (picture.soft_edge.is_none() || !res.exact)
        && picture.artistic_effect.is_none()
        && res.formats.get(&picture.media) != Some(&MediaFormat::Gif);
    if !plain {
        return None;
    }
    match res.picture(picture.media)? {
        ImageSource::Render(raster) => Some((raster, color.unwrap_or_default(), outline)),
        _ => None,
    }
}

/// The SVG of `picture` cropped, cut to its geometry and given its colour effects, if its format can be wrapped.
fn styled_picture_image(shape: &Shape, picture: &Picture, frame: EmuRect, res: &Resources) -> Option<Arc<Image>> {
    styled_image(shape.flip_h, shape.flip_v, false, picture, frame, res)
}

/// A picture wrapped as SVG for a frame, with the effects it carries (see [`styled_picture_image`]).
fn styled_image(flip_h: bool, flip_v: bool, mirror: bool, picture: &Picture, frame: EmuRect, res: &Resources) -> Option<Arc<Image>> {
    styled_image_with(flip_h, flip_v, mirror, picture, frame, None, res)
}

/// `styled_image` of a shadow's silhouette blurred by a Gaussian of `sigma` EMU (the frame is the picture's enlarged by the blur's spill).
fn styled_image_blurred(flip_h: bool, flip_v: bool, picture: &Picture, frame: EmuRect, sigma: f64, res: &Resources) -> Option<Arc<Image>> {
    styled_image_with(flip_h, flip_v, false, picture, frame, Some(sigma), res)
}

fn styled_image_with(flip_h: bool, flip_v: bool, mirror: bool, picture: &Picture, frame: EmuRect, blur: Option<f64>, res: &Resources) -> Option<Arc<Image>> {
    let (w, h) = (frame.width as f64, frame.height as f64);
    let geom = picture
        .geometry
        .clone()
        .or_else(|| (picture.corner > 0).then_some(Geometry::RoundRect { radius: picture.corner }));
    let subpaths: Option<Vec<Vec<(f64, f64)>>> = geom.as_ref().map(|g| {
        geometry_outlines(g, frame)
            .iter()
            .filter(|o| o.fill != ibis_doc_model::PathFill::None)
            .flat_map(|o| &o.subpaths)
            .map(|s| s.points.iter().map(|&(x, y)| (if flip_h { w - x } else { x }, if flip_v { h - y } else { y })).collect())
            .collect()
    });
    let key = {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (frame.width, frame.height, picture.crop, picture.clear, picture.luminance, picture.duotone, picture.effects, picture.soft_edge).hash(&mut hasher);
        (flip_h, flip_v, mirror, picture.tile, picture.fill_rect, picture.artistic_effect).hash(&mut hasher);
        (blur.map(f64::to_bits), device_bucket(frame.width, res)).hash(&mut hasher);
        for p in subpaths.iter().flatten().flatten() {
            (p.0.to_bits(), p.1.to_bits()).hash(&mut hasher);
        }
        (picture.media, hasher.finish())
    };
    if let Some(found) = res.clipped.borrow().get(&key) {
        return Some(found.clone());
    }
    let (encoding, data) = res.source(picture.media)?;
    let rgb = |c: ibis_doc_model::Rgb| (c.r(), c.g(), c.b());
    let look = crate::picture_svg::Look { clear: picture.clear.map(rgb), luminance: picture.luminance, duotone: picture.duotone.map(|(a, b)| (rgb(a), rgb(b))), effects: picture.effects, soft_edge: picture.soft_edge, artistic_effect: picture.artistic_effect, fill_rect: None, upright: false, mirror: if mirror { (flip_h, flip_v) } else { (false, false) }, blur, device_px_per_emu: device_px_per_emu(res) };
    // Tiles: a tile is the picture's pixels at one point each, scaled (`a:tile/@sx`, `@sy`); the first sits at
    // the frame's corner `align` names, moved by `tx`, `ty`.
    let tile = picture.tile.and_then(|t| {
        let (px_w, px_h) = res.image_size(picture.media)?;
        let tw = ((px_w as f64 * ibis_doc_model::EMU_PER_POINT as f64) * (t.sx.max(1) as f64 / 100_000.0)).max(ibis_doc_model::EMU_PER_POINT as f64);
        let th = ((px_h as f64 * ibis_doc_model::EMU_PER_POINT as f64) * (t.sy.max(1) as f64 / 100_000.0)).max(ibis_doc_model::EMU_PER_POINT as f64);
        use ibis_doc_model::TileAlign as A;
        let (bx, by) = match t.align {
            A::TopLeft => (0.0, 0.0),
            A::Top => ((w - tw) / 2.0, 0.0),
            A::TopRight => (w - tw, 0.0),
            A::Left => (0.0, (h - th) / 2.0),
            A::Center => ((w - tw) / 2.0, (h - th) / 2.0),
            A::Right => (w - tw, (h - th) / 2.0),
            A::BottomLeft => (0.0, h - th),
            A::Bottom => ((w - tw) / 2.0, h - th),
            A::BottomRight => (w - tw, h - th),
        };
        let flip = t.flip;
        Some(crate::picture_svg::TileLayout { width: tw, height: th, x: bx + t.tx as f64, y: by + t.ty as f64, flip_x: matches!(flip, ibis_doc_model::TileFlip::X | ibis_doc_model::TileFlip::Xy), flip_y: matches!(flip, ibis_doc_model::TileFlip::Y | ibis_doc_model::TileFlip::Xy) })
    });
    let svg = crate::picture_svg::styled_picture(&data, encoding, frame.width, frame.height, subpaths.as_deref(), picture.crop, picture.fill_rect, tile, &look);
    // picture-source-ok: the document's own picture of an image, with the compressed bytes shared with the model, or a derived one kept in a picture cache of `Resources`.
    let image = Arc::new(Image::from_bytes(ImageFormat::Svg, svg));
    res.clipped.borrow_mut().insert(key, image.clone());
    Some(image)
}

/// The picture of `shape` rotated and flipped, with its bounds relative to
/// the frame's top-left corner; `None` if its format cannot be wrapped.
fn rotated_image(shape: &Shape, picture: &Picture, frame: EmuRect, upright: bool, res: &Resources) -> Option<(Arc<Image>, EmuRect)> {
    let geom = picture
        .geometry
        .clone()
        .or_else(|| (picture.corner > 0).then_some(Geometry::RoundRect { radius: picture.corner }))
        .filter(|g| *g != Geometry::Rect);
    let subpaths: Option<Vec<Vec<(f64, f64)>>> = geom.as_ref().map(|g| {
        geometry_outlines(g, frame)
            .iter()
            .filter(|o| o.fill != ibis_doc_model::PathFill::None)
            .flat_map(|o| &o.subpaths)
            // As the frame has it, unflipped: `rotated_picture` flips the outline with the picture (its turn is flip, then rotate, about the frame's centre). Flipped here
            // as well, a shape not symmetric top to bottom or side to side (a triangle, a star) was flipped twice, back upright (K0119 T22b).
            .map(|s| s.points.clone())
            .collect()
    });
    let key = {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (shape.rotation, shape.flip_h, shape.flip_v, picture.crop, frame.width, frame.height, picture.clear, picture.luminance, picture.duotone, picture.effects, picture.soft_edge, picture.artistic_effect).hash(&mut hasher);
        (upright, picture.fill_rect, device_bucket(frame.width, res)).hash(&mut hasher);
        for p in subpaths.iter().flatten().flatten() {
            (p.0.to_bits(), p.1.to_bits()).hash(&mut hasher);
        }
        (picture.media, hasher.finish())
    };
    if let Some(found) = res.rotated.borrow().get(&key) {
        return Some(found.clone());
    }
    let (encoding, data) = res.source(picture.media)?;
    let local = EmuRect { x: 0, y: 0, ..frame };
    let rgb = |c: ibis_doc_model::Rgb| (c.r(), c.g(), c.b());
    let look = crate::picture_svg::Look { clear: picture.clear.map(rgb), luminance: picture.luminance, duotone: picture.duotone.map(|(a, b)| (rgb(a), rgb(b))), effects: picture.effects, soft_edge: picture.soft_edge, artistic_effect: picture.artistic_effect, fill_rect: picture.fill_rect, upright, mirror: (false, false), blur: None, device_px_per_emu: device_px_per_emu(res) };
    let wrapped = crate::picture_svg::rotated_picture(&data, encoding, local, shape.rotation, shape.flip_h, shape.flip_v, picture.crop, subpaths.as_deref(), &look);
    // picture-source-ok: the document's own picture of an image, with the compressed bytes shared with the model, or a derived one kept in a picture cache of `Resources`.
    let entry = (Arc::new(Image::from_bytes(ImageFormat::Svg, wrapped.svg)), wrapped.bounds);
    res.rotated.borrow_mut().insert(key, entry.clone());
    Some(entry)
}

fn placeholder_element(container: Div, kind: &Placeholder, frame: EmuRect, scale: f32) -> Div {
    let label = match kind {
        Placeholder::Chart => "_render.chart-unsupported",
        Placeholder::Table => "_render.table-unsupported",
        Placeholder::Picture(MediaFormat::Emf) => "_render.emf-image-unsupported",
        Placeholder::Picture(MediaFormat::Wmf) => "_render.wmf-image-unsupported",
        Placeholder::Picture(_) => "_render.image-unsupported",
        Placeholder::Diagram => "",
    };
    let side = frame.width.min(frame.height) as f32 * scale;
    container
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .bg(rgba(0x8080800f))
        .border_1()
        .border_dashed()
        .border_color(rgba(0x80808080))
        .text_color(rgb(0x808080))
        .text_size(px((side * 0.12).clamp(4.0, 14.0)))
        .when(side > 24.0, |d| d.child(if label.is_empty() { SharedString::default() } else { ibis_office_base::i18n::text(label) }))
}

/// Text of a body laid out inside its frame at `scale` pixels per EMU;
/// `width` is the width of the frame's text area in EMU when known (the
/// lines break at it exactly, the same at every zoom). `positions`, when
/// given, gets where each paragraph's characters and lines are painted
/// (for a caret, a selection and clicks).
// limit-ok: calls itself once: the call turns off anchor_center, which the branch it is in requires
pub(crate) fn text_body_element(
    body: &TextBody,
    width: Option<f64>,
    // The height of the box the text is in (EMU), for text in columns.
    height: Option<f64>,
    scale: f32,
    res: &Resources,
    positions: Option<&crate::rich_text::TextPositions>,
    turn: Option<crate::rich_text::TextTurn>,
    origin_x: Option<f32>,
    // The top of the text's rectangle (window pixels, unrounded by layout), for a worksheet shape's text.
    origin_y: Option<f32>,
    // What the lines wrap round (text wrap round pictures, `Resources::wrap_rects`).
    obstacles: Option<std::rc::Rc<crate::rich_text::LineObstacles>>,
) -> Div {
    if body.vertical && matches!(body.vertical_kind, ibis_doc_model::VerticalKind::WordArt | ibis_doc_model::VerticalKind::WordArtRtl) {
        return vertical_text_element(body, scale, res, turn, positions);
    }
    // `anchorCtr`: PowerPoint puts the block of the widest line's width in the middle between the insets, and then aligns each line
    // within it (issue #189: a left-aligned line of 180 pt in a 252 pt area starts 36 pt = (252 - 180) / 2 from the inset). The text is
    // set again with the insets widened by that on both sides, so its room is the widest line's.
    if body.anchor_center && !body.vertical && body.columns <= 1 && obstacles.is_none() {
        if let Some(w) = width {
            let text = res.window_text_system();
            let px_per_point = scale * EMU_PER_POINT as f32;
            let mut widest = 0.0f32;
            for (i, p) in body.paragraphs.iter().enumerate() {
                let (_, line) = res.measure_paragraph_widest(body, p, w, i == 0, i + 1 == body.paragraphs.len(), px_per_point, None, &text);
                widest = widest.max(line);
            }
            let room = (w - (body.insets.left + body.insets.right) as f64).max(0.0);
            let shift = ((room - (widest / scale) as f64) / 2.0).floor().max(0.0) as i64;
            let mut centred = body.clone();
            centred.anchor_center = false;
            centred.insets.left += shift;
            centred.insets.right += shift;
            return text_body_element(&centred, width, height, scale, res, positions, turn, origin_x, origin_y, obstacles);
        }
    }
    // Text among obstacles anchored to the middle or the bottom: it starts where the height it takes among them leaves it, so the
    // obstacles are moved up by that (two rounds: the height depends on where the text is).
    let obstacles = obstacles.map(|o| {
        let anchor = match body.anchor {
            VerticalAnchor::Top => 0.0,
            VerticalAnchor::Middle => 0.5,
            VerticalAnchor::Bottom => 1.0,
        };
        let (Some(w), Some(h)) = (width, height) else { return o };
        // (Text in columns starts at the top.)
        if anchor == 0.0 || body.columns > 1 {
            return o;
        }
        let area_w = (w - (body.insets.left + body.insets.right) as f64).max(0.0);
        let area_h = ((h - (body.insets.top + body.insets.bottom) as f64) as f32 * scale).max(0.0);
        let mut current = o.clone();
        for _ in 0..2 {
            let offset = (area_h - res.wrapped_text_height(body, area_w, scale, &current)) * anchor;
            current = std::rc::Rc::new(crate::rich_text::LineObstacles { rects: o.rects.iter().map(|(k, [x0, y0, x1, y1])| (*k, [*x0, y0 - offset, *x1, y1 - offset])).collect() });
        }
        current
    });
    let px_per_point = scale * EMU_PER_POINT as f32;
    let font_scale = body.font_scale as f32 / 100_000.0;
    let size_px = |style: &TextStyle| px(ibis_doc_model::autofit_font_size_pt(style.font_size_pt(), body.font_scale) * px_per_point);

    // The paragraphs are placed together, from their unrounded heights.
    let block = crate::rich_text::TextBlock::default();
    block.heights.borrow_mut().resize(body.paragraphs.len(), 0.0);
    // Text in columns runs down a column of the box's height, then on in the next (`TextBlock::flow`). Vertical writing is laid
    // out turned, so its columns are bands along the box's height, the first at the top, the lines of each going from right to left
    // (PowerPoint's PDF of a vertical box with `numCol`).
    if body.columns > 1 && let (Some(w), Some(h)) = (width, height) {
        let cols = body.columns.clamp(1, 16) as usize;
        let total_w = (w as f32 - (body.insets.left + body.insets.right) as f32).max(0.0);
        let col_w = ((total_w - (cols as f32 - 1.0) * body.column_spacing as f32) / cols as f32).max(1.0);
        let column_h = (h as f32 - (body.insets.top + body.insets.bottom) as f32).max(1.0);
        block.flow.set(Some((column_h * scale, (col_w + body.column_spacing as f32) * scale, cols)));
        block.balance.set(true);
    }
    // Text bent to a warp (`a:prstTxWarp`) that has two guide curves: its glyphs are collected and painted
    // bent after the paragraphs (the other warps are not drawn yet).
    // (Vertical text is laid out turned: its glyphs are not collected in the window's directions, so a warp would lay them across the box. A vertical text keeps its direction
    // and is not bent yet: GitHub issue #325.)
    if !body.vertical
        && (body.sideways == 0 || body.warp.as_deref() == Some("textPlain"))
        && let Some(geometry) = body.warp.as_deref().and_then(|name| ibis_formats::text_warp_geometry(name, &body.warp_adjust))
        && matches!(geometry.outline(100.0, 100.0).len(), 1 | 2 | 3 | 4 | 6)
    {
        *block.warp.borrow_mut() = Some(crate::rich_text::Warp::new(geometry, body.clip));
    }
    let warped = block.clone();
    // (A text on one curve is a single line.)
    let single_path = block.warp.borrow().as_ref().is_some_and(|w| matches!(w.geometry.outline(100.0, 100.0).len(), 1 | 3));
    let slots = positions.map(|p| p.slots(body.paragraphs.len()));
    let paragraphs = body.paragraphs.iter().enumerate().map(|(index, paragraph)| {
        let shifted = bullet_hang_shifted(paragraph);
        let paragraph = &*shifted;
        let align = paragraph.align.unwrap_or(body.style.align);
        // (Vertical text is not kerned: PowerPoint's PDFs of PTXT-00158 to 00162 are not.)
        let unkerned = |mut s: TextStyle| {
            if body.vertical || body.sideways != 0 {
                s.kern = ibis_doc_model::KernMin(None);
            }
            s
        };
        let styles: Vec<TextStyle> = paragraph.runs.iter().map(|r| unkerned(res.run_text_style(body, &r.style, &r.text))).collect();
        let end_style = unkerned(res.with_theme_font(body.style.with_run(&paragraph.mark_style()), ""));
        let first = styles.first().unwrap_or(&end_style);
        let line_height = match paragraph.line_spacing {
            Some(LineSpacing::Percent(p)) => relative(LINE_HEIGHT * p as f32 / 100_000.0),
            Some(LineSpacing::Points(p)) => px(p as f32 / 100.0 * px_per_point).into(),
            None => relative(LINE_HEIGHT),
        };
        let first_size = f32::from(size_px(first));
        let line_px = match paragraph.line_spacing {
            Some(LineSpacing::Percent(p)) => LINE_HEIGHT * p as f32 / 100_000.0 * first_size,
            Some(LineSpacing::Points(p)) => p as f32 / 100.0 * px_per_point,
            None => LINE_HEIGHT * first_size,
        };
        let shift = px(res.baseline_shift(&res.font(first), first_size, line_px));

        // Superscript and subscript are drawn at two thirds of the size,
        // raised or lowered by `baseline` of the full size.
        let script_scale = |r: &ibis_doc_model::Run| if r.style.baseline != 0 { 2.0 / 3.0 } else { 1.0 };
        // Without a bullet the first line starts at the indent and the others
        // at the margin; with one, the text starts at the margin unless a
        // non-hanging bullet (`indent >= 0`) pushes the first line right.
        let has_text = paragraph.runs.iter().any(|r| !r.text.is_empty());
        let first_line = if let Some(b) = paragraph.bullet.as_ref().filter(|_| has_text) {
            (paragraph.indent + res.bullet_advance_emu(b, first, first.font_size as f32 / 100.0 * font_scale * (b.size as f32 / 100_000.0))).max(0)
        } else if paragraph.bullet.is_some() {
            0
        } else {
            (paragraph.margin_left + paragraph.indent).max(0) - paragraph.margin_left
        };
        // PowerPoint puts no space above the first paragraph of a body, nor
        // below the last (measured: at the bottom of its box).
        // With `spcFirstLastPara="1"` (`TextBody::space_first_last`) it does (issue #189: PowerPoint 38.4 pt to the first baseline's
        // descent against 20.1 pt, with 18 pt before).
        let space_before = if index == 0 && !body.space_first_last {
            0
        } else if paragraph.space_before_exact {
            paragraph.space_before
        } else {
            // A space before in points is drawn rounded to a whole point (see `Paragraph::space_before_exact`; a half goes up: 5.5 is 6).
            (paragraph.space_before + 50) / 100 * 100
        };
        let space_after = if index + 1 == body.paragraphs.len() && !body.space_first_last { 0 } else { paragraph.space_after };
        // An empty paragraph still takes a line at its mark's size.
        let mark = [ibis_doc_model::Run { text: String::new(), style: paragraph.end_style.clone() }];
        let (runs, run_styles) = if paragraph.runs.is_empty() {
            (&mark[..], std::slice::from_ref(&end_style))
        } else {
            (&paragraph.runs[..], &styles[..])
        };
        // Turned text paints its (text) bullet with its lines.
        // A number or character bullet (not turned) is painted with its first line too: it is in the text's face and
        // size, so on the text's baseline, where a box of its own put it a little low.
        // A bullet of a right to left paragraph is painted with the line (it sits after the end of the first line's text: `BulletMark::rtl_hang`), whatever it is, unless it is a picture or a symbol.
        let rtl_bullet = paragraph.right_to_left && paragraph.bullet.as_ref().is_some_and(|b| b.picture.is_none() && b.symbol.is_none());
        let turned_bullet = Some(()).filter(|_| turn.is_some() || rtl_bullet || paragraph.bullet.as_ref().is_some_and(|b| b.auto.is_some() || b.text == "•")).and_then(|_| {
            let b = paragraph.bullet.as_ref().filter(|b| has_text && b.picture.is_none())?;
            let bullet_style = if let (Some(name), None) = (&b.font, &b.auto) {
                TextStyle { font: Some(name.clone()), bold: false, italic: false, ..first.clone() }
            } else if b.auto.is_none()
                && !b.text.chars().any(ibis_doc_model::is_east_asian)
                && first.font.as_deref().is_some_and(is_east_asian_typeface)
                && first.fallback_font.is_some()
            {
                TextStyle { font: first.fallback_font.clone(), bold: false, ..first.clone() }
            } else if b.auto.is_none() {
                TextStyle { bold: false, ..first.clone() }
            } else if !b.text.chars().any(ibis_doc_model::is_east_asian)
                && first.font.as_deref().is_some_and(is_east_asian_typeface)
                && first.fallback_font.is_some()
            {
                // A number is ASCII: it is in the text's Latin face, not the East Asian one the text's first run names (PowerPoint's PDF of
                // 006's "2." heading: Meiryo Bold, the run's `a:latin`, while its `a:ea` is M PLUS 1p).
                TextStyle { font: first.fallback_font.clone(), ..first.clone() }
            } else {
                first.clone()
            };
            let font = res.font(&bullet_style);
            let first_font = res.font(first);
            let size = f32::from(size_px(first)) * (b.size as f32 / 100_000.0);
            // As the unturned bullet: its font's height centred in the first
            // line, moved as the first line's text is (`baseline_shift`).
            let (ba, bd) = res.metrics(&font);
            let (fa, fd) = res.metrics(&first_font);
            let centred = |a: f32, d: f32, s: f32| (line_px - (a + d) * s) / 2.0 + a * s;
            Some(crate::rich_text::BulletMark {
                text: b.text.clone(),
                font,
                size,
                color: rgb_hsla_mode(b.color.unwrap_or(first.color), res.color_mode),
                x: paragraph.indent as f32 * scale,
                // In a right to left paragraph the bullet is at the start side, the right: its right edge is the hang (where the text starts from the bullet's start) past the right end of the first line's text
                // (PowerPoint 365's PDF of marL 54 pt, indent -27 pt, left aligned: "Hello" at 78.98 to 112.53, the bullet 4.91 wide at 134.69, which is 27.03 past the text's end).
                rtl_hang: paragraph.right_to_left.then(|| (first_line - paragraph.indent) as f32 * scale),
                drop: centred(ba, bd, size) - centred(fa, fd, first_size),
            })
        });
        let content: AnyElement = {
            // The ascent and descent Office gives typeface `name`: the
            // font's that draws it, unless another font stands in for it.
            let typeface = |name: Option<&str>, style: &TextStyle| -> (f32, f32) {
                let font = res.font(&TextStyle { font: name.map(str::to_string), ..style.clone() });
                name.filter(|name| *name != font.family.as_ref())
                    .and_then(crate::font_metrics::office_metrics)
                    .unwrap_or_else(|| res.metrics(&font))
            };
            let pieces = runs
                .iter()
                .zip(run_styles)
                .flat_map(|(r, s)| {
                    let full = f32::from(size_px(s));
                    let size = full * script_scale(r);
                    let font = res.font(s);
                    // (Drawn whole in Microsoft JhengHei where the stand-in lacks an ideograph of the run: `whole_run_east_asian`, #400 R4.)
                    let default_east_asian = res.default_east_asian_font_in(s, body.sheet_lines).map(|f| res.whole_run_east_asian(&f, &r.text).unwrap_or(f));
                    let latin_scale = res.substitute_scale(s.font.as_deref(), &font);
                    let kana_widths = s
                        .font
                        .as_deref()
                        .filter(|n| res.measured(n).is_none())
                        .and_then(crate::font_metrics::fallback_kana_widths);
                    let advance_table = s
                        .font
                        .as_deref()
                        .filter(|n| res.measured(n).is_none())
                        .and_then(|n| res.fallback_advance_table(n, s.bold, s.italic));
                    let proportional_alnum = s
                        .font
                        .as_deref()
                        .is_some_and(|n| res.measured(n).is_none() && crate::font_metrics::is_proportional_japanese_typeface(n));
                    // A run's East Asian characters are in its East Asian
                    // typeface (`s.font` when it has them) and the others in
                    // its Latin one (`s.fallback_font`). A line is as high as
                    // its highest typeface, so the run is split where the
                    // script changes. (Without an East Asian typeface,
                    // PowerPoint for Mac draws them with ＭＳ ゴシック
                    // (`default_east_asian_font_in`), and the lines are as its
                    // Latin typeface's in most cases measured, so the run's
                    // typeface's height is kept.)
                    let has_east_asian = r.text.chars().any(crate::rich_text::is_cjk);
                    let east_asian = s
                        .font
                        .as_deref()
                        .filter(|name| has_east_asian && is_east_asian_typeface(name))
                        .map(|name| typeface(Some(name), s));
                    let latin = match (has_east_asian, s.fallback_font.as_deref()) {
                        (true, Some(latin)) if s.font.as_deref().is_some_and(is_east_asian_typeface) => typeface(Some(latin), s),
                        _ => typeface(s.font.as_deref(), s),
                    };
                    // Right/left-pointing triangles (U+25B6, U+25B7, U+25C0, U+25C1) are ~0.5 em in MS Gothic / MS PGothic
                    // (which PowerPoint also uses when a Latin font like Verdana lacks them), whereas Hiragino Sans draws
                    // them at 0.93 em; Arial Unicode MS has the MS Gothic-sized ~0.5 em glyphs.
                    let msgothic_triangle_font = s
                        .font
                        .as_deref()
                        .filter(|n| res.available(n).is_none() || !is_east_asian_typeface(n))
                        .and_then(|_| res.available("Arial Unicode MS"))
                        .map(|_| res.font(&TextStyle { font: Some("Arial Unicode MS".into()), fallback_font: None, ..s.clone() }));
                    // Segments: text, ascent and descent, font override (0 = run's, 1 = default East Asian, 2 = MS Gothic symbol stand-in), and the substitute font scale.
                    let mut segments: Vec<(String, (f32, f32), u8, f32)> = Vec::new();
                    for c in r.text.chars() {
                        let cjk = crate::rich_text::is_cjk(c);
                        let m = match east_asian {
                            Some(m) if cjk => m,
                            _ => latin,
                        };
                        let other = if matches!(c, '▶' | '▷' | '◀' | '◁') && msgothic_triangle_font.is_some() {
                            2
                        } else if cjk && default_east_asian.is_some() {
                            1
                        } else {
                            0
                        };
                        let sub = if c.is_ascii() { latin_scale } else { 1.0 };
                        match segments.last_mut() {
                            Some((text, last, o, sc)) if *last == m && *o == other && *sc == sub => text.push(c),
                            _ => segments.push((c.to_string(), m, other, sub)),
                        }
                    }
                    if r.style.math.is_some() || matches!(r.style.tate_chu_yoko, Some(ibis_doc_model::TateChuYoko::Fit | ibis_doc_model::TateChuYoko::Grow)) {
                        // A formula, or text horizontal in vertical (縦中横), is one piece.
                        segments = vec![(r.text.clone(), latin, 0, 1.0)];
                    }
                    if segments.is_empty() {
                        segments.push((String::new(), latin, 0, 1.0));
                    }
                    // Capitals (`a:rPr/@cap`): each letter is drawn as its
                    // capital (one character for one, so that the caret's
                    // positions stay), small capitals smaller.
                    let segments: Vec<(String, (f32, f32), u8, f32)> = segments
                        .into_iter()
                        .flat_map(|(text, m, other, sub)| crate::rich_text::capitals(&text, r.style.caps).into_iter().map(move |(t, k)| (t, m, other, k * sub)))
                        .collect();
                    segments
                        .into_iter()
                        .map(|(text, (a, d), other, k)| {
                            let piece_font = match other {
                                2 => msgothic_triangle_font.clone().unwrap_or_else(|| font.clone()),
                                1 => default_east_asian.clone().unwrap_or_else(|| font.clone()),
                                _ => font.clone(),
                            };
                            // PowerPoint does not kern East Asian characters: 044's title, 'kern="1200"' from its master and set in Yu Gothic Light, has the
                            // kana at the font's design spacing in PowerPoint's PDF, and the shaper's pair kerning (GPOS) closes it up.
                            let piece_font = if res.fonts.kind() != DocKind::Document && text.chars().any(crate::rich_text::is_cjk) {
                                let mut f = piece_font;
                                f.features = FontFeatures(Arc::new(f.features.0.iter().map(|(t, v)| (t.clone(), if t == "kern" { 0 } else { *v })).collect()));
                                f
                            } else {
                                piece_font
                            };
                            let bold_arrow = !r.style.invisible && s.bold && !text.is_empty() && text.chars().all(|c| ('\u{2190}'..='\u{21ff}').contains(&c));
                            crate::rich_text::Piece {
                                text,
                                font: piece_font,
                                size: size * k,
                                inherits_size: r.style.size_inherited,
                                color: if r.style.invisible {
                                    Hsla::transparent_black()
                                } else {
                                    rgb_hsla_mode(s.color, res.color_mode)
                                },
                                underline: r.style.underline && !r.style.invisible,
                                underline_kind: r.style.underline_kind,
                                raise: r.style.baseline as f32 / 100_000.0 * full,
                                spacing: r.style.spacing as f32 / 100.0 * px_per_point,
                                synthetic_bold: Default::default(),
                                highlight: r.style.highlight.filter(|_| !r.style.invisible).map(|c| rgb_hsla_mode(c, res.color_mode)),
                                outline: r
                                    .style
                                    .outline
                                    .filter(|_| !r.style.invisible)
                                    .map(|(c, w)| (hsla_mode(c, res.color_mode), w as f32 * scale))
                                    .or_else(|| bold_arrow.then(|| (rgb_hsla_mode(s.color, res.color_mode), 0.035 * size * k))),
                                shadow: if res.color_mode == ColorMode::HighContrast {
                                    None
                                } else {
                                    r.style.shadow.filter(|s| !r.style.invisible && s.sx != 0).map(|s| {
                                        let rad = (s.direction as f32 / 60_000.0).to_radians();
                                        let dist = s.distance as f32 * scale;
                                        (hsla_mode(s.color, res.color_mode), dist * rad.cos(), dist * rad.sin(), s.blur as f32 * scale)
                                    })
                                },
                                inner_shadow: if res.color_mode == ColorMode::HighContrast {
                                    None
                                } else {
                                    r.style.shadow.filter(|s| !r.style.invisible && s.sx == 0).map(|s| {
                                        let rad = (s.direction as f32 / 60_000.0).to_radians();
                                        let dist = s.distance as f32 * scale;
                                        (hsla_mode(s.color, res.color_mode), dist * rad.cos(), dist * rad.sin(), s.blur as f32 * scale)
                                    })
                                },
                                glow: r.style.glow.filter(|&(_, rad)| rad > 0 && !r.style.invisible && res.color_mode != ColorMode::HighContrast).map(|(c, rad)| (hsla_mode(c, res.color_mode), rad as f32 * scale, size * k / px_per_point)),
                                reflection: r.style.reflection.filter(|_| !r.style.invisible && res.color_mode != ColorMode::HighContrast),
                                fill: r.style.fill.clone().filter(|_| !r.style.invisible),
                                ascent: a * size,
                                descent: d * size,
                                strike: if r.style.invisible { ibis_doc_model::Strike::None } else { r.style.strike },
                                strike_size: size,
                                math: r.style.math.as_deref().cloned(),
                                border: r.style.border.filter(|_| !r.style.invisible).map(|b| (rgb_hsla_mode(b.color, res.color_mode), (b.width as f32 * scale).max(0.5), b.space as f32 * scale)),
                                kana_widths,
                                advance_table,
                                proportional_alnum,
                                tate: r.style.tate_chu_yoko,
                                tate_scale: r.style.char_scale.map_or(1.0, |s| s as f32 / 100.0),
                                east_asian_lang: ibis_doc_model::east_asian_language(r.style.lang.as_deref(), r.style.alt_lang.as_deref()),
                                sheet_line_em: if body.sheet_lines {
                                    // (A Japanese character of a Latin typeface is drawn in the typeface that stands in for it, and its line is that typeface's.)
                                    let (name, (a, d)) = match (other, res.default_east_asian_style_in(s, true).and_then(|st| st.font)) {
                                        (1, Some(ea)) => { let m = typeface(Some(&ea), s); (ea, m) }
                                        _ => (res.line_typeface(s.font.as_deref(), &font.family), (a, d)),
                                    };
                                    res.sheet_line_em(&name).map(|(em, whole)| crate::rich_text::SheetLine { em, whole, ascent: a * size, descent: d * size })
                                } else {
                                    None
                                },
                                word_line: if body.word_lines && !body.sheet_lines {
                                    res.sheet_line_em(&res.line_typeface(s.font.as_deref(), &font.family)).map(|(em, whole)| crate::rich_text::SheetLine { em, whole, ascent: a * size, descent: d * size })
                                } else {
                                    None
                                },
                            }
                        })
                        .collect::<Vec<_>>()
                })
                .collect();
            let line = match paragraph.line_spacing {
                Some(LineSpacing::Percent(p)) => crate::rich_text::LineRule::Multiple(LINE_HEIGHT * p as f32 / 100_000.0),
                Some(LineSpacing::Points(p)) => crate::rich_text::LineRule::Fixed(p as f32 / 100.0 * px_per_point),
                None => crate::rich_text::LineRule::Multiple(LINE_HEIGHT),
            };
            crate::rich_text::rich_paragraph(crate::rich_text::RichParagraph {
                obstacles: obstacles.clone().filter(|_| body.wrap),
                measure_flow: None,
                pieces,
                align,
                font_align: paragraph.font_align,
                line,
                grid_pitch: paragraph.grid_pitch.map(|p| p as f32 / 100.0 * px_per_point),
                wrap: body.wrap && !single_path,
                count_end_spaces: !body.wrap && res.fonts.kind() == DocKind::Presentation,
                first_line: first_line as f32 * scale,
                margin_left: paragraph.page_margins().0 as f32 * scale,
                tabs: paragraph.tabs.iter().map(|t| t.position as f32 * scale).collect(),
                default_tab: paragraph.default_tab.unwrap_or(914_400).max(1) as f32 * scale,
                hanging_punct: !paragraph.no_hanging_punct,
                latin_line_break: paragraph.latin_line_break,
                keep_hangul_words: paragraph.word_wrap == Some(true),
                room: width.map(|w| {
                    let total_w = (w as f32 - (body.insets.left + body.insets.right) as f32).max(0.0);
                    let col_w = if body.columns > 1 {
                        let cols = body.columns.clamp(1, 16) as f32;
                        let total_spc = (cols - 1.0) * body.column_spacing as f32;
                        ((total_w - total_spc) / cols).max(0.0)
                    } else {
                        total_w
                    };
                    (col_w - (paragraph.margin_left + paragraph.margin_right) as f32).max(0.0) * scale
                }),
                px_per_point,
                text_top: Some(crate::rich_text::TextTop {
                    block: block.clone(),
                    index,
                    before: space_before as f32 / 100.0 * px_per_point,
                    after: space_after as f32 / 100.0 * px_per_point,
                    before_break: body.paragraphs.get(index + 1).is_some_and(|p| p.line_break),
                }),
                bullet: turned_bullet.clone(),
                positions: slots.as_ref().map(|s| s[index].clone()),
                last: index + 1 == body.paragraphs.len(),
                word_lines: body.word_lines,
            font_lines: body.font_lines,
                upright: body.vertical,
                stand_ccw: body.stand_ccw,
                mirror: body.vertical && body.vertical_kind == ibis_doc_model::VerticalKind::Mongolian,
                rtl: paragraph.right_to_left,
                at_x: origin_x.filter(|_| turn.is_none() && !body.vertical && paragraph.align.unwrap_or(body.style.align) == TextAlign::Left).map(|x0| {
                    x0 + (body.insets.left + paragraph.page_margins().0) as f32 * scale + crate::rich_text::at_x_offset()
                }),
                // The paragraph's mark (its end_style: the paragraph's endParaRPr, or the last run's formatting without one) is a Latin
                // character: its typeface lifts the paragraph's last line (PowerPoint's PDFs of a line in Courier New (Latin) and a Japanese
                // typeface, at 80 to 150 % line spacing). A typeface not installed and not in `office_metrics` is drawn by a stand-in whose
                // height is not PowerPoint's, so the line's own is kept. (A line ended by a line break has the break's formatting: end_style.)
                mark: Some(()).filter(|_| {
                    res.fonts.kind() == DocKind::Presentation && !paragraph.runs.is_empty()
                }).and_then(|_| {
                    let known = |n: &str| res.measured(n).is_some() || crate::font_metrics::office_metrics(n).is_some();
                    let name = end_style.font.as_deref()?;
                    (known(name) && styles.last().and_then(|s| s.font.as_deref()).is_none_or(known)).then(|| {
                        let (ascent, descent) = typeface(Some(name), &end_style);
                        (ascent, descent, f32::from(size_px(&end_style)))
                    })
                }),
            })
            .into_any_element()
        };

        let above = px(space_before as f32 / 100.0 * px_per_point);
        let bullet = paragraph.bullet.as_ref().filter(|b| has_text && (b.picture.is_some() || (turn.is_none() && !rtl_bullet && b.auto.is_none() && b.text != "•"))).map(|b| {
            let color = b.color.unwrap_or(first.color);
            // A bullet of a symbol typeface (Wingdings) is drawn with the typeface where it is installed: its own glyph, at the
            // bullet's size (the size is scaled down for the stand-in character, whose glyph is bigger than Wingdings').
            let symbol = b.symbol.as_ref().filter(|s| res.own_symbol(s).is_some());
            let size = size_px(first) * (b.size as f32 / 100_000.0) * symbol.map_or(1.0, |s| 100.0 / s.stand_in_percent.max(1) as f32);
            let left = px((paragraph.margin_left + paragraph.indent) as f32 * scale);
            match b.picture.and_then(|m| res.picture(m)) {
                // A picture bullet is a square in the middle of the first line,
                // 0.7 of the bullet's size (measured against PowerPoint's PDF:
                // a check mark at 142 % of 16 pt).
                Some(image) => {
                    let size = size * 0.7;
                    div()
                    .absolute()
                    .top(above + (px(line_px) - size) / 2.0)
                    .left(left)
                    .size(size)
                    .child(body_picture::img(image).size_full().object_fit(ObjectFit::Contain))
                }
                None => div()
                    .absolute()
                    .top(above + shift)
                    .left(left)
                    .text_size(size)
                    // A smaller bullet sits in the middle of the first line.
                    .line_height(px(line_px))
                    // A bullet takes the weight of the text's first run (bold headings have bold numbers).
                    .when(b.auto.is_some(), |d| {
                        // A number is set in the face of the text's first run (a bold Japanese heading has a bold number
                        // of the same face).
                        let latin_first;
                        let face = if !b.text.chars().any(ibis_doc_model::is_east_asian)
                            && first.font.as_deref().is_some_and(is_east_asian_typeface)
                            && first.fallback_font.is_some()
                        {
                            latin_first = TextStyle { font: first.fallback_font.clone(), ..first.clone() };
                            &latin_first
                        } else {
                            first
                        };
                        let font = res.font(face);
                        d.font_family(font.family.clone()).font_weight(font.weight)
                    })
                    .when_some(symbol, |d, s| d.font_family(SharedString::from(s.font.clone())))
                    // A character bullet is in its own typeface (`buFont`: Arial's ● is the small circle PowerPoint draws; the text's typeface,
                    // or the stand-in for a Japanese one, draws a bigger one).
                    .when(symbol.is_none() && b.auto.is_none() && b.picture.is_none(), |d| match &b.font {
                        Some(name) => {
                            let font = res.font(&TextStyle { font: Some(name.clone()), bold: false, italic: false, ..first.clone() });
                            d.font_family(font.family.clone()).font_weight(font.weight)
                        }
                        None => d,
                    })
                    .text_color(rgb_hsla_mode(color, res.color_mode))
                    .child(SharedString::from(res.bullet_text(b))),
            }
        });

        div()
            .relative()
            .w_full()
            .pl(px(paragraph.page_margins().0 as f32 * scale))
            .pr(px(paragraph.page_margins().1 as f32 * scale))
            .pt(above)
            .pb(px(space_after as f32 / 100.0 * px_per_point))
            .line_height(line_height)
            .map(|d| align_text(d, align))
            .children(bullet)
            .child(content)
    });

    div()
        .size_full()
        .flex()
        .flex_col()
        .map(|d| match body.anchor {
            VerticalAnchor::Top => d.justify_start(),
            VerticalAnchor::Middle => d.justify_center(),
            VerticalAnchor::Bottom => d.justify_end(),
        })
        .pl(px(body.insets.left as f32 * scale))
        .pr(px(body.insets.right as f32 * scale))
        .pt(px(body.insets.top as f32 * scale))
        .pb(px(body.insets.bottom as f32 * scale))
        .when(!body.wrap, |d| d.whitespace_nowrap())
        .child({
            if body.columns > 1 && width.is_some() {
                // Columns: the paragraphs run down the first column to the bottom of the box, then go on at the top of
                // the next (a wrapping column of fixed height, a paragraph at a time).
                let cols = body.columns.clamp(1, 16) as f32;
                let total_w = (width.unwrap_or(0.0) as f32 - (body.insets.left + body.insets.right) as f32).max(0.0);
                let col_w = ((total_w - (cols - 1.0) * body.column_spacing as f32) / cols).max(1.0) * scale;
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .children(paragraphs.map(|p| div().w(px(col_w)).flex_shrink_0().child(p)))
                    .into_any_element()
            } else {
                div().w_full().flex().flex_col().children(paragraphs).into_any_element()
            }
        })
        // After the paragraphs are prepainted (their heights known), the
        // text's place in the whole area (the padding is the insets).
        .child({
            let insets = (body.insets.top as f32 * scale, body.insets.bottom as f32 * scale);
            let anchor = match body.anchor {
                VerticalAnchor::Top => 0.0,
                VerticalAnchor::Middle => 0.5,
                VerticalAnchor::Bottom => 1.0,
            };
            // A worksheet shape's text starts at its rectangle's exact top, not the one GPUI's layout snapped to a device pixel: Excel puts its baselines
            // on the printer's pixels from there (Excel 365's PDFs of GitHub issue #372: 8 Latin typefaces at 8 to 24 pt in text boxes down a page, the first baseline
            // the rectangle's top, the inset and the line's part above the baseline within 0.06 pt; from the snapped top it was 0.1 to 0.35 pt off, by where the box was).
            let exact_top = origin_y.filter(|_| body.sheet_lines).map(|y| y + crate::rich_text::at_y_offset());
            canvas(
                move |bounds, _, _| {
                    let (top, height) = (f32::from(bounds.origin.y), f32::from(bounds.size.height));
                    let top = exact_top.filter(|y| (y - top).abs() <= 1.5).unwrap_or(top);
                    block.place(top + insets.0, height - insets.0 - insets.1, anchor);
                    let middle = bounds.center();
                    block.turn(f32::from(middle.x), f32::from(middle.y), turn);
                    // (The glyphs of a bent text are collected again as the paragraphs paint.)
                    if let Some(w) = block.warp.borrow_mut().as_mut() {
                        w.glyphs.clear();
                        w.outlines.clear();
                        w.lines.clear();
                    }
                },
                move |bounds, _, window, _| {
                    if let Some(w) = warped.warp.borrow_mut().as_mut() {
                        w.turn = warped.turn.get();
                        crate::rich_text::paint_warp(window, w, (f32::from(bounds.origin.x), f32::from(bounds.origin.y), f32::from(bounds.size.width), f32::from(bounds.size.height)));
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full()
        })
}

/// WordArt vertical writing (`wordArtVert`, `wordArtVertRtl`): every
/// character upright in a cell of its own, stacked down a column, the
/// columns from left to right (from right to left for `wordArtVertRtl`),
/// a paragraph starting a column and a column wrapping at the frame's
/// height. A character's cell is square, `stacked_pitch_em` of its font on a side (PowerPoint's PDFs of 10 typefaces at 20 and 40 pt, see `wordart_vertical`). The
/// anchor places the columns across the frame (top: where they start) and
/// a paragraph's alignment its characters along its column.
fn vertical_text_element(body: &TextBody, scale: f32, res: &Resources, turn: Option<crate::rich_text::TextTurn>, positions: Option<&crate::rich_text::TextPositions>) -> Div {
    let px_per_point = scale * EMU_PER_POINT as f32;
    let rtl = body.vertical_kind == ibis_doc_model::VerticalKind::WordArtRtl;
    let mut cells: Vec<crate::wordart_vertical::Cell> = Vec::new();
    for (n, paragraph) in body.paragraphs.iter().enumerate() {
        for run in &paragraph.runs {
            let style = res.run_text_style(body, &run.style, &run.text);
            let latin_font = res.font(&style);
            // A character of a Latin-only typeface that is East Asian is drawn in the typeface PowerPoint draws it in (`default_east_asian_style`: the East Asian typeface
            // of the theme, else ＭＳ ゴシック), as in horizontal text, not in the text system's fallback (#325).
            let east_asian_style = res.default_east_asian_style(&style);
            let east_asian_font = east_asian_style.as_ref().map(|s| res.font(s));
            let size = ibis_doc_model::autofit_font_size_pt(style.font_size_pt(), body.font_scale) * px_per_point;
            let color = rgb_hsla_mode(style.color, res.color_mode);
            for c in run.text.chars() {
                let (drawn_style, font) = match (&east_asian_style, &east_asian_font) {
                    (Some(s), Some(f)) if crate::rich_text::is_cjk(c) => (s, f.clone()),
                    _ => (&style, latin_font.clone()),
                };
                let (pitch, ascent_em, descent_em) = crate::wordart_vertical::stacked_cell_em(drawn_style.font.as_deref(), c, || {
                    let (a, d, _) = res.line_metrics(&font);
                    (a, d)
                });
                // A column is as wide as the run's own typeface says (7/6 of its line, as for a Latin character), whatever the characters in it are drawn in: a column of kana in an Arial run is as wide
                // as one of Arial's letters (PowerPoint's PDFs of 10 typefaces: the columns of kana only 1.302 em apart in Arial, 1.4228 in Calibri).
                let column = crate::wordart_vertical::stacked_cell_em(style.font.as_deref(), 'A', || {
                    let (a, d, _) = res.line_metrics(&latin_font);
                    (a, d)
                })
                .0 * size;
                // A character with a vertical form is a cell of one em (`has_vertical_form`), as high as it is wide.
                let vertical_form = crate::wordart_vertical::has_vertical_form(&res.text_system, &font, c);
                let sideways = !vertical_form && crate::wordart_vertical::stands_sideways(c);
                let h = if vertical_form {
                    size
                } else if sideways {
                    res.text_width(&c.to_string(), &font, size)
                } else {
                    pitch * size
                };
                cells.push(crate::wordart_vertical::Cell { c, font: font.clone(), size, color, w: column, h, vertical_form, ascent: ascent_em * size, descent: descent_em * size, paragraph: n, sideways });
            }
        }
    }
    let flow = crate::wordart_vertical::Flow {
        insets: (body.insets.left as f32 * scale, body.insets.top as f32 * scale, body.insets.right as f32 * scale, body.insets.bottom as f32 * scale),
        wrap: body.wrap,
        rtl,
        anchor: body.anchor,
        align: body.paragraphs.first().and_then(|p| p.align).unwrap_or(body.style.align),
    };
    // 四角 (`textPlain`) stretches the text over the frame; the other warps are not drawn on vertical writing yet.
    let plain = body.warp.as_deref() == Some("textPlain");
    crate::wordart_vertical::element(cells, flow, plain, turn, positions.map(|p| (p.clone(), body.paragraphs.len())))
}

pub(crate) fn align_text<E: Styled>(element: E, align: TextAlign) -> E {
    match align {
        TextAlign::Left | TextAlign::Justify | TextAlign::Distributed => element.text_left(),
        TextAlign::Center => element.text_center(),
        TextAlign::Right => element.text_right(),
    }
}

fn substitutions_of(presentation: &Presentation) -> HashMap<String, String> {
    presentation.font_substitutions.iter().map(|(name, other)| (name.clone(), other.clone())).collect()
}

/// A `Resources::layout_generation` no other `Resources` has had.
fn next_layout_generation() -> usize {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// The font of a body's style, for the text field that edits it.
pub fn body_font(style: &TextStyle, res: &Resources) -> Font {
    res.font(style)
}

ibis_tls::thread_local! {
    /// The text system (its address and `fonts_generation`) whose font numbers are in the two caches below.
    static FONT_CACHES_OF: std::cell::Cell<(usize, u64)> = const { std::cell::Cell::new((0, 0)) };
    /// Pair kerning by (font, first, second), in ems.
    static PAIR_KERNING: std::cell::RefCell<HashMap<(FontId, char, char), f32>> = std::cell::RefCell::new(HashMap::new());
    /// A font's shaping data, built once: building it (the font's tables,
    /// tens of milliseconds for a Japanese font) for every new pair made
    /// opening a 144-page Japanese document take 10 s.
    static SHAPER_DATA: std::cell::RefCell<HashMap<FontId, Option<std::rc::Rc<(std::sync::Arc<Vec<u8>>, u32, harfrust::ShaperData)>>>> = std::cell::RefCell::new(HashMap::new());
}

impl Resources {
    /// Empties the caches kept by font number (`PAIR_KERNING`, `SHAPER_DATA`) when they were filled with another text system: a `FontId` means a font only in the system that gave it.
    fn own_font_caches(&self) {
        let of = (Arc::as_ptr(&self.text_system) as usize, fonts_generation());
        if FONT_CACHES_OF.with(|c| c.replace(of)) != of {
            PAIR_KERNING.with(|c| c.borrow_mut().clear());
            SHAPER_DATA.with(|c| c.borrow_mut().clear());
        }
    }

    /// The font file's shaping data of `id`, built once (`SHAPER_DATA`); `None` when its tables cannot be read.
    fn shaper_entry(&self, id: FontId) -> Option<std::rc::Rc<(std::sync::Arc<Vec<u8>>, u32, harfrust::ShaperData)>> {
        self.own_font_caches();
        SHAPER_DATA.with(|c| {
            c.borrow_mut()
                .entry(id)
                .or_insert_with(|| {
                    let (data, index) = self.text_system.font_tables(id, &SHAPING_TABLES)?;
                    let font = harfrust::FontRef::from_index(&data, index).ok()?;
                    let shaper_data = harfrust::ShaperData::new(&font);
                    Some(std::rc::Rc::new((data, index, shaper_data)))
                })
                .clone()
        })
    }

    /// Exact shaped width (points) of `text` as drawn by `window.text_system().shape_line`
    /// (keeps Arabic/complex-script shaping, ligatures, and OS font fallback identical to `page_view`; K0192 Phase E E-D5c).
    pub fn shaped_line_width(&self, font: &Font, size: f32, text: &str) -> f32 {
        let run = gpui_kit::TextRun {
            len: text.len(),
            font: font.clone(),
            color: gpui_kit::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        f32::from(self.window_text_system().shape_line(text.to_string().into(), px(size), &[run], None).width)
    }

    /// The advance of each character of `text` in `font` at `size` (points) where the text is shaped as a whole: uses the font file's own tables (through harfrust) when it has
    /// native glyphs for every character (K0129: Arabic, whose letters are narrower joined than alone; a ligature's width on its first character and 0 on the others), and falls back
    /// to the OS text system's shaped line (`LineLayout::x_for_index`, which accounts for `bidi` order and OS fallback fonts such as Noto Sans Arabic on Linux) when the primary font
    /// lacks glyphs or font data is unavailable.
    pub fn shaped_advances(&self, font: &Font, size: f32, text: &str) -> Option<Vec<f32>> {
        if text.is_empty() {
            return None;
        }
        let id = self.text_system.resolve_font(font);
        if let Some(entry) = self.shaper_entry(id) {
            let (data, index, shaper_data) = &*entry;
            if let Ok(face) = harfrust::FontRef::from_index(data, *index) {
                let shaper = shaper_data.shaper(&face).build();
                let mut buffer = harfrust::UnicodeBuffer::new();
                buffer.push_str(text);
                buffer.guess_segment_properties();
                let shaped = shaper.shape(buffer, &[]);
                // Only use the primary font file directly when every glyph is natively covered (no `.notdef`).
                if !shaped.glyph_infos().is_empty() && shaped.glyph_infos().iter().all(|info| info.glyph_id != 0) {
                    let upem = shaper.units_per_em().max(1) as f32;
                    let starts: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
                    // limit-ok: one slot for each character of a stretch of text already in memory
                    let mut out = vec![0.0f32; starts.len()];
                    for (info, pos) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
                        let k = starts.partition_point(|&at| at <= info.cluster as usize).saturating_sub(1);
                        if let Some(slot) = out.get_mut(k) {
                            *slot += pos.x_advance as f32 / upem * size;
                        }
                    }
                    return Some(out);
                }
            }
        }
        let run = gpui_kit::TextRun {
            len: text.len(),
            font: font.clone(),
            color: gpui_kit::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = self.window_text_system().shape_line(text.to_string().into(), px(size), &[run], None);
        if f32::from(line.width) <= 0.0 {
            return None;
        }
        let out: Vec<f32> = text
            .char_indices()
            .map(|(start, c)| {
                let end = start + c.len_utf8();
                f32::from(line.x_for_index(end) - line.x_for_index(start)).max(0.0)
            })
            .collect();
        (out.iter().copied().sum::<f32>() > 0.0).then_some(out)
    }

    /// How much the pair `a` `b` is kerned in `font` at `size` (points;
    /// negative: closer), from the kerning of the font file drawn (its kern
    /// table or GPOS pair adjustments, through harfrust): the advance of the
    /// two shaped with kerning less that without. 0 when the font's data is
    /// not available. (Word's own Calibri was used only to check that
    /// kerning explains Word's line breaks: DBDY-00007.)
    pub fn pair_kerning(&self, font: &Font, size: f32, a: char, b: char) -> f32 {
        self.own_font_caches();
        let id = self.text_system.resolve_font(font);
        if let Some(em) = PAIR_KERNING.with(|c| c.borrow().get(&(id, a, b)).copied()) {
            return em * size;
        }
        let entry = self.shaper_entry(id);
        let em = entry
            .and_then(|entry| {
                let (data, index, shaper_data) = &*entry;
                let font = harfrust::FontRef::from_index(data, *index).ok()?;
                let shaper = shaper_data.shaper(&font).build();
                let advance = |kern: u32| {
                    let mut buffer = harfrust::UnicodeBuffer::new();
                    let mut text = [0u8; 8];
                    let mut s = String::new();
                    s.push_str(a.encode_utf8(&mut text));
                    s.push_str(b.encode_utf8(&mut text));
                    buffer.push_str(&s);
                    buffer.guess_segment_properties();
                    let features = [harfrust::Feature::new(harfrust::Tag::new(b"kern"), kern, ..)];
                    let shaped = shaper.shape(buffer, &features);
                    shaped.glyph_positions().iter().map(|p| p.x_advance).sum::<i32>()
                };
                let upem = shaper.units_per_em().max(1) as f32;
                Some((advance(1) - advance(0)) as f32 / upem)
            })
            .unwrap_or(0.0);
        PAIR_KERNING.with(|c| c.borrow_mut().insert((id, a, b), em));
        em * size
    }
}

#[cfg(test)]
mod dashed_line_tests {
    use super::dashed_line_path;
    use gpui_kit::{OutlineVerb, Pixels, Point, point, px};

    fn along(x0: f32, x1: f32) -> Vec<Point<Pixels>> {
        vec![point(px(x0), px(5.0)), point(px(x1), px(5.0))]
    }

    /// A dashed line is one path, on the screen (its dashes, tessellated) and in a PDF (its outline: the line whole,
    /// stroked at the line's width with butt ends and the pattern as the `d` operator has it), however many dashes.
    #[test]
    fn a_dashed_line_is_one_path_with_its_pattern_for_a_pdf() {
        let path = dashed_line_path(&along(0.0, 300.0), px(2.0), &[4.0, 3.0], 1.5).expect("a path");
        assert!(!path.vertices.is_empty(), "tessellated into dashes for the screen");
        let outline = path.outline.as_ref().expect("an outline for a PDF");
        assert_eq!(outline.verbs.len(), 2, "the line whole, not its dashes");
        assert!(matches!(outline.verbs[0], OutlineVerb::MoveTo(p) if p == point(px(0.0), px(5.0))));
        assert!(matches!(outline.verbs[1], OutlineVerb::LineTo(p) if p == point(px(300.0), px(5.0))));
        let stroke = outline.stroke.expect("stroked");
        assert_eq!(f32::from(stroke.width), 2.0);
        assert!(!stroke.round_caps, "butt ends: a dash is as long as it is said");
        let dash = stroke.dash.expect("with its dashes");
        assert_eq!(dash.pattern(), &[4.0, 3.0]);
        assert_eq!(dash.phase, 1.5);
    }

    /// The patterns of every line type fit (the longest has six lengths); a line along a bend keeps its corner.
    #[test]
    fn a_pattern_of_six_lengths_and_a_bend_are_kept() {
        let bent = vec![point(px(0.0), px(0.0)), point(px(40.0), px(0.0)), point(px(40.0), px(30.0))];
        let pattern = [4.0, 3.0, 1.0, 3.0, 1.0, 3.0];
        let path = dashed_line_path(&bent, px(1.0), &pattern, 0.0).expect("a path");
        let outline = path.outline.as_ref().expect("an outline");
        assert_eq!(outline.verbs.len(), 3, "a move and two lines");
        assert_eq!(outline.stroke.and_then(|s| s.dash).map(|d| d.pattern().to_vec()), Some(pattern.to_vec()));
    }

    /// Nothing to draw is no path: no pattern, one point, or a pattern of no length.
    #[test]
    fn nothing_to_dash_is_no_path() {
        assert!(dashed_line_path(&along(0.0, 10.0), px(1.0), &[], 0.0).is_none());
        assert!(dashed_line_path(&[point(px(1.0), px(1.0))], px(1.0), &[1.0, 1.0], 0.0).is_none());
        assert!(dashed_line_path(&along(0.0, 10.0), px(1.0), &[0.0, 0.0], 0.0).is_none());
    }

    /// Where the line starts in the pattern: a phase of the dash's length starts in the gap, so the screen's dashes begin
    /// later than the line's start (the PDF's `d` phase is the same number).
    #[test]
    fn the_phase_moves_the_dashes_along() {
        let at_start = dashed_line_path(&along(0.0, 20.0), px(1.0), &[4.0, 4.0], 0.0).expect("a path");
        let shifted = dashed_line_path(&along(0.0, 20.0), px(1.0), &[4.0, 4.0], 4.0).expect("a path");
        let left = |p: &gpui_kit::Path<Pixels>| p.vertices.iter().map(|v| f32::from(v.xy_position.x)).fold(f32::MAX, f32::min);
        assert!(left(&at_start) < 0.5, "a dash starts at the start: {}", left(&at_start));
        assert!(left(&shifted) > 3.5, "the first dash is a gap in: {}", left(&shifted));
    }
}

#[cfg(test)]
#[path = "tests/k0275_typeface_names.rs"]
mod k0275_typeface_names;

#[cfg(test)]
mod font_resolution_tests {
    #[test]
    fn the_font_index_cache_gives_the_faces_back_as_they_were_written() {
        let face = OpenTypeFaceInfo { id16_names: vec!["Yu Gothic".into()], id1_names: vec!["Yu Gothic UI".into(), "游ゴシック".into()], id4_names: vec![], weight: 700, italic: true, family_weight: Some(400), width_class: 5, family_by_language: vec![] };
        let plain = OpenTypeFaceInfo { id16_names: vec![], id1_names: vec!["Arial".into()], id4_names: vec!["Arial Bold".into()], weight: 400, italic: false, family_weight: None, width_class: 3, family_by_language: vec![] };
        let file = FontFile { path: std::env::temp_dir().join("ibis-font-index-test-fixture.ttf"), size: 123, changed: 456 };
        let dir = std::env::temp_dir().join(format!("ibis-font-index-test-{}", std::process::id()));
        let path = dir.join("font-index-1.tsv");
        write_font_index_cache(&path, &[(file.clone(), vec![face.clone(), plain.clone()])]);
        let read = read_font_index_cache(&path);
        assert_eq!(read.get(&file.path), Some(&(123, 456, vec![face, plain])));
        // A file that is not a cache of this version is nothing.
        std::fs::write(&path, "something else
").unwrap();
        assert!(read_font_index_cache(&path).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;

    /// PowerPoint draws a typeface that is not installed with Calibri; Word and Excel do not (Cambria and Arial): only a
    /// presentation's fonts say so. Windows' FontSubstitutes name (Helvetica) goes to its installed typeface first.
    #[test]
    fn a_missing_latin_typeface_is_calibri_in_a_presentation_only() {
        let installed: HashSet<String> = ["Calibri", "Arial", "Carlito"].iter().map(|s| s.to_string()).collect();
        let mut fonts = Fonts { installed, embedded_index: OpenTypeIndex::default(), east_asian_fallback: None, substitutions: HashMap::new(), calibri_for_missing: true, docx_font_table: None, traits: Default::default() };
        assert_eq!(fonts.family("Zzqx Missing Sans").0.as_ref(), "Calibri");
        assert_eq!(fonts.family("Helvetica").0.as_ref(), "Arial");
        fonts.calibri_for_missing = false;
        assert_eq!(fonts.family("Zzqx Missing Sans").0.as_ref(), "Arial");
    }
    /// ＭＳ ゴシック where it is not installed: Medium of 游ゴシック, whose regular's strokes are lighter (c006_b2), but the regular of Hiragino Sans, as Word on a
    /// Mac draws ＭＳ ゴシック's regular (Mac's measurements of `M1-ms-fonts.docx`, Word 16.115.3; #400 DrK on the Mac). Bold stays bold.
    #[test]
    fn ms_gothic_is_medium_only_where_its_stand_in_is_yu_gothic() {
        let fonts_with = |stand_in: &str| {
            let installed: HashSet<String> = ["Cambria", "Calibri", stand_in].iter().map(|s| s.to_string()).collect();
            Fonts { installed, embedded_index: OpenTypeIndex::default(), east_asian_fallback: Some(stand_in.to_string().into()), substitutions: HashMap::new(), calibri_for_missing: false, docx_font_table: Some(Default::default()), traits: Default::default() }
        };
        for name in ["ＭＳ ゴシック", "MS PGothic"] { // i18n-ok（試験のフォント名）
            let yu = fonts_with("Yu Gothic").family(name);
            assert_eq!((yu.0.as_ref(), yu.1), ("Yu Gothic", FontWeight::MEDIUM), "{name}");
            let hiragino = fonts_with("Hiragino Sans").family(name);
            assert_eq!((hiragino.0.as_ref(), hiragino.1), ("Hiragino Sans", FontWeight::NORMAL), "{name}");
        }
    }
    /// A Word file's font table names other typefaces for one that is not installed (`w:altName`): the first installed one is used,
    /// before the family of the table decides.
    #[test]
    fn a_font_table_alternate_name_is_used_when_the_typeface_is_missing() {
        let installed: HashSet<String> = ["Cambria", "Calibri", "Georgia", "Arial"].iter().map(|s| s.to_string()).collect();
        let entry = |alt: &[&str], family: &str| ibis_doc_model::FontTableEntry { alt_names: alt.iter().map(|s| s.to_string()).collect(), family: family.into(), ..Default::default() };
        let table = [("Zzqx Serif".to_string(), entry(&["Zzqx Other", "Georgia"], "swiss")), ("Zzqx Plain".to_string(), entry(&[], "swiss"))].into_iter().collect();
        let fonts = Fonts { installed, embedded_index: OpenTypeIndex::default(), east_asian_fallback: None, substitutions: HashMap::new(), calibri_for_missing: false, docx_font_table: Some(table), traits: Default::default() };
        assert_eq!(fonts.family("Zzqx Serif").0.as_ref(), "Georgia");
        assert_eq!(fonts.family("Zzqx Plain").0.as_ref(), "Calibri");
    }
    use core::prelude::v1::test;

    fn office_fonts(kind_document: bool, calibri_for_missing: bool) -> Fonts {
        let installed: HashSet<String> = ["Calibri", "Arial", "Carlito", "Cambria", "Times New Roman", "Courier New", "MS Gothic", "MS Mincho", "MS PMincho", "Yu Gothic"]
            .iter().map(|s| s.to_string()).collect();
        Fonts {
            installed, embedded_index: OpenTypeIndex::default(), east_asian_fallback: Some("Yu Gothic".into()), substitutions: HashMap::new(), calibri_for_missing,
            docx_font_table: kind_document.then(Default::default), traits: Default::default(),
        }
    }

    /// Word, Excel and PowerPoint do not read the words of a missing typeface's name (Sans, Serif, Mono, Gothic, Mincho, ゴシック, 明朝): names with
    /// and without them are drawn alike (Windows measurement of 13 invented names, `tasks/doc/requests/2026-11-14-fake-font-fallback-result.md`).
    #[test]
    fn a_missing_typeface_is_not_read_for_the_words_of_its_name() {
        for (doc, calibri) in [(true, false), (false, true), (false, false)] {
            let fonts = office_fonts(doc, calibri);
            let plain = fonts.family("Zzqx Foo").0;
            for n in ["Fake Sans", "Fake Serif", "Fake Mono", "Fake Gothic Pro", "Fake Rounded"] {
                assert_eq!(fonts.family(n).0, plain, "{n} doc={doc} ppt={calibri}");
            }
            assert_ne!(plain.as_ref(), "", "doc={doc}");
            let jp = fonts.family("架空ゴシック").0;
            for n in ["架空明朝", "架空丸ゴシック", "架空体"] {
                assert_eq!(fonts.family(n).0, jp, "{n} doc={doc} ppt={calibri}");
            }
        }
        // Word: Latin Cambria or Calibri by the font table; PowerPoint: Calibri; Excel: Arial.
        assert_eq!(office_fonts(false, true).family("Fake Serif").0.as_ref(), "Calibri");
        assert_eq!(office_fonts(false, false).family("Fake Serif").0.as_ref(), "Arial");
        assert_eq!(office_fonts(true, false).family("Fake Serif").0.as_ref(), "Cambria");
        // PowerPoint's Japanese is MS Gothic, Word's (a name with a Japanese character, not in the font table) Yu Gothic, Excel's by family.
        assert_eq!(office_fonts(false, true).family("架空明朝").0.as_ref(), "MS Gothic");
        assert_eq!(office_fonts(true, false).family("架空ゴシック").0.as_ref(), "Yu Gothic");
    }

    /// Word decides a missing typeface by its font table entry (Windows Word 365, a new Word for each document,
    /// `tasks/doc/requests/2026-11-15-font-fallback-word-conflict-result.md`): the table of that file, the Latin and the Japanese stand-in of each.
    #[test]
    fn word_decides_a_missing_typeface_by_its_font_table_entry() {
        use ibis_doc_model::FontTableEntry as E;
        let mut fonts = office_fonts(true, false);
        fonts.installed.insert("Malgun Gothic".into());
        fonts.installed.insert("Microsoft YaHei".into());
        fonts.installed.insert("PMingLiU".into());
        fonts.installed.insert("Microsoft JhengHei".into());
        let e = |f: &str, charset: Option<u8>, csb0: Option<u32>, alt: &[&str]| E { family: f.into(), charset, csb0, alt_names: alt.iter().map(|s| s.to_string()).collect(), ..Default::default() };
        let rows: Vec<(&str, E, &str, &str)> = vec![
            ("Zzqa", e("", None, None, &[]), "Calibri", "MS Mincho"),
            ("Zzqb", e("swiss", None, None, &[]), "Calibri", "MS Mincho"),
            ("Zzqc", e("modern", None, None, &[]), "Calibri", "MS Mincho"),
            ("Zzqd", e("decorative", None, None, &[]), "Calibri", "MS Mincho"),
            ("Zzqe", e("script", None, None, &[]), "Calibri", "MS Mincho"),
            ("Zzqf", e("auto", None, None, &[]), "Calibri", "MS Mincho"),
            ("Zzqg", E { pitch: "fixed".into(), ..Default::default() }, "Calibri", "MS Mincho"),
            ("Zzqh", E { panose: "02020609040205080304".into(), ..Default::default() }, "Calibri", "MS Mincho"),
            ("Zzqi", e("roman", None, None, &[]), "Cambria", "MS Mincho"),
            ("Zzqj", e("swiss", Some(0), None, &[]), "Calibri", "MS Mincho"),
            ("Zzqk", e("swiss", Some(1), None, &[]), "Calibri", "MS Mincho"),
            ("Zzql", e("roman", Some(0x80), None, &[]), "Yu Gothic", "Yu Gothic"),
            ("Zzqm", e("", None, Some(0x0002_0001), &[]), "Yu Gothic", "Yu Gothic"),
            ("Zzqn", e("swiss", Some(0x81), None, &[]), "Malgun Gothic", "Malgun Gothic"),
            ("Zzqo", e("swiss", Some(0x86), None, &[]), "Microsoft YaHei", "Microsoft YaHei"),
            ("Zzqo88r", e("roman", Some(0x88), None, &[]), "PMingLiU", "PMingLiU"),
            ("Zzqo88s", e("swiss", Some(0x88), None, &[]), "Microsoft JhengHei", "Microsoft JhengHei"),
            ("ZzqArB2", e("roman", Some(0xB2), None, &[]), "Times New Roman", "MS Mincho"),
            ("ZzqHeB1", e("roman", Some(0xB1), None, &[]), "Times New Roman", "MS Mincho"),
            ("ZzqArCsb", e("roman", Some(0x00), Some(0x0001_01FF), &[]), "Times New Roman", "MS Mincho"),
            ("ZzqHeCsb", e("roman", Some(0x00), Some(0x0000_0021), &[]), "Times New Roman", "MS Mincho"),
            ("Zzqp", e("roman", Some(0x80), None, &["MS Mincho"]), "MS Mincho", "MS Mincho"),
            ("Zzqq", e("swiss", None, None, &["Arial"]), "Arial", "Arial"),
            // A listed name is not read for its characters: Latin Calibri, Japanese MS Mincho, as `Zzqx Foo` (2026-11-15 measurement, "名前の一致").
            ("架空体", e("swiss", None, None, &[]), "Calibri", "MS Mincho"),
            ("架空体B", e("", Some(0x80), None, &[]), "Yu Gothic", "Yu Gothic"),
        ];
        for (name, entry, latin, ja) in &rows {
            fonts.docx_font_table.as_mut().unwrap().insert(name.to_string(), entry.clone());
            // The font's family is the Latin stand-in; the East Asian one, where it is another, is the first font a character the family lacks is taken from (K0275 §7).
            let font = fonts.font(&TextStyle { font: Some(name.to_string()), ..Default::default() });
            let east_asian = font.fallbacks.as_ref().and_then(|f| f.fallback_list().first().cloned()).unwrap_or_else(|| font.family.to_string());
            assert_eq!(font.family.as_ref(), *latin, "{name}: Latin");
            assert_eq!(east_asian, *ja, "{name}: East Asian");
        }
        // Not listed: ASCII Cambria (Latin) / MS Mincho (Japanese); a Japanese name Yu Gothic for both.
        assert_eq!(fonts.family("Unlisted Foo").0.as_ref(), "Cambria");
        assert_eq!(fonts.family("未登録体").0.as_ref(), "Yu Gothic");
        assert_eq!(word_missing_stand_ins(None, "Unlisted Foo"), (WordStandIn::Cambria, WordStandIn::MsMincho));
        // The name is matched ignoring case, and only that.
        for (n, listed) in [("zzqi", true), ("ZZQI", true), ("Zzqi ", false), ("Zzqi  ", false), ("Ｚｚｑｉ", false)] {
            let calibri_row = fonts.docx_entry(n).is_some();
            assert_eq!(calibri_row, listed, "{n}");
        }
    }

    /// Excel decides by the font's `family` and `charset` (Windows measurement 2026-11-14): Roman Times New Roman / MS Mincho, Modern Courier New /
    /// MS Mincho, Swiss and none Arial / MS Gothic; with charset 128 Latin and Japanese alike MS PMincho (Roman) or MS Gothic.
    #[test]
    fn excel_decides_a_missing_typeface_by_family_and_charset() {
        let mut fonts = office_fonts(false, false);
        let mut put = |n: &str, family: Option<u8>, charset: Option<i16>| {
            fonts.traits.insert(n.into(), ibis_doc_model::TypefaceTraits { family, charset });
        };
        put("Fake Roman", Some(1), None);
        put("Fake Modern", Some(3), None);
        put("Fake Swiss", Some(2), None);
        put("Fake R128", Some(1), Some(128));
        put("Fake M128", Some(3), Some(128));
        put("架空 R128", Some(1), Some(128));
        assert_eq!(fonts.family("Fake Roman").0.as_ref(), "Times New Roman");
        assert_eq!(fonts.family("Fake Modern").0.as_ref(), "Courier New");
        assert_eq!(fonts.family("Fake Swiss").0.as_ref(), "Arial");
        assert_eq!(fonts.family("Fake R128").0.as_ref(), "MS PMincho");
        assert_eq!(fonts.family("Fake M128").0.as_ref(), "MS Gothic");
        assert_eq!(fonts.family("架空 R128").0.as_ref(), "MS PMincho");
        assert_eq!(fonts.family("架空ゴシック").0.as_ref(), "MS Gothic");
    }

    /// Build a minimal valid TrueType font binary with a `name` table and an `OS/2` table.
    fn make_test_ttf(records: &[(u16, &str)], weight: u16, italic: bool) -> Vec<u8> {
        // Build `name` table (format 0) with Windows Unicode BMP (platform 3, encoding 1) records.
        let mut string_storage = Vec::new();
        let mut name_records = Vec::new();
        for &(name_id, text) in records {
            let utf16: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
            let offset = string_storage.len() as u16;
            let len = utf16.len() as u16;
            string_storage.extend_from_slice(&utf16);
            let mut rec = Vec::with_capacity(12);
            rec.extend_from_slice(&3u16.to_be_bytes()); // platformID = 3 (Windows)
            rec.extend_from_slice(&1u16.to_be_bytes()); // encodingID = 1 (Unicode BMP)
            rec.extend_from_slice(&0x0409u16.to_be_bytes()); // languageID
            rec.extend_from_slice(&name_id.to_be_bytes());
            rec.extend_from_slice(&len.to_be_bytes());
            rec.extend_from_slice(&offset.to_be_bytes());
            name_records.push(rec);
        }
        let count = name_records.len() as u16;
        let storage_offset = 6 + count * 12;
        let mut name_table = Vec::new();
        name_table.extend_from_slice(&0u16.to_be_bytes()); // format = 0
        name_table.extend_from_slice(&count.to_be_bytes());
        name_table.extend_from_slice(&storage_offset.to_be_bytes());
        for rec in name_records {
            name_table.extend_from_slice(&rec);
        }
        name_table.extend_from_slice(&string_storage);

        // Build `OS/2` table (64 bytes).
        let mut os2_table = vec![0u8; 64];
        os2_table[4..6].copy_from_slice(&weight.to_be_bytes());
        let fs_selection: u16 = if italic { 0x0001 } else { 0x0040 };
        os2_table[62..64].copy_from_slice(&fs_selection.to_be_bytes());

        // Assemble SFNT with 2 tables (`OS/2` and `name`).
        let num_tables = 2u16;
        let os2_offset = 12 + u32::from(num_tables) * 16;
        let os2_len = os2_table.len() as u32;
        let name_offset = os2_offset + os2_len;
        let name_len = name_table.len() as u32;

        let mut ttf = Vec::new();
        ttf.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        ttf.extend_from_slice(&num_tables.to_be_bytes());
        ttf.extend_from_slice(&32u16.to_be_bytes());
        ttf.extend_from_slice(&1u16.to_be_bytes());
        ttf.extend_from_slice(&0u16.to_be_bytes());

        // Record 0: OS/2
        ttf.extend_from_slice(b"OS/2");
        ttf.extend_from_slice(&0u32.to_be_bytes());
        ttf.extend_from_slice(&os2_offset.to_be_bytes());
        ttf.extend_from_slice(&os2_len.to_be_bytes());

        // Record 1: name
        ttf.extend_from_slice(b"name");
        ttf.extend_from_slice(&0u32.to_be_bytes());
        ttf.extend_from_slice(&name_offset.to_be_bytes());
        ttf.extend_from_slice(&name_len.to_be_bytes());

        ttf.extend_from_slice(&os2_table);
        ttf.extend_from_slice(&name_table);
        ttf
    }

    #[test]
    fn a_variable_font_family_is_regular_at_400_not_at_its_default_instance() {
        let fvar = |min: f32, default: f32, max: f32| {
            let mut t = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 0];
            t.extend_from_slice(b"wght");
            for v in [min, default, max] {
                t.extend_from_slice(&((v * 65536.0) as i32).to_be_bytes());
            }
            t.extend_from_slice(&[0, 0, 1, 1]);
            t
        };
        assert_eq!(variable_family_weight(&fvar(100.0, 100.0, 900.0)), Some(400)); // Noto Sans JP's file: default Thin
        assert_eq!(variable_family_weight(&fvar(500.0, 600.0, 900.0)), Some(500));
        assert_eq!(variable_family_weight(&fvar(100.0, 300.0, 300.0)), Some(300));
        let mut other = fvar(100.0, 100.0, 900.0);
        other[16..20].copy_from_slice(b"wdth");
        assert_eq!(variable_family_weight(&other), None);
    }

    /// K0136: the families the set-up list downloads for Korean (`publish/docs/font-list.txt`: Noto Sans CJK KR and Noto Serif CJK KR) are the names of the Korean stand-in lists, so a
    /// document that names Malgun Gothic or Batang on a PC with none is drawn with the downloaded family (the downloaded fonts' family names are in `installed` as the system's are).
    #[test]
    fn the_downloadable_korean_faces_are_in_the_stand_in_lists() {
        let list = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../publish/docs/font-list.txt")).expect("the published font list");
        for (name, stand_ins, sample) in [("Noto Sans CJK KR", KOREAN_SANS_STAND_INS, "Malgun Gothic"), ("Noto Serif CJK KR", KOREAN_SERIF_STAND_INS, "Batang")] {
            assert!(list.contains(&format!("\"name_en\":\"{name}\"")), "{name} is in the list");
            assert!(stand_ins.contains(&name), "{name} is a stand-in");
            let mut fonts = office_fonts(true, false);
            fonts.installed.insert(name.to_string());
            assert_eq!(fonts.family(sample).0.as_ref(), name, "{sample} on a PC with only the downloaded {name}");
        }
    }

    /// #297: a Korean typeface of Office that the PC lacks (by its English or Korean name, with no font table and no charset to say it is Korean) is drawn with the system's Korean
    /// typeface, sans-serif or serif by what it is, and a typeface that is installed stays what it is.
    #[test]
    fn korean_office_typefaces_use_the_installed_korean_stand_ins() {
        let mut fonts = office_fonts(true, false);
        fonts.installed.extend(["Apple SD Gothic Neo", "AppleMyungjo"].map(str::to_string));
        for name in ["맑은 고딕", "맑은고딕", "Malgun Gothic", "MALGUN GOTHIC", "굴림", "Gulim", "돋움", "Dotum", "함초롬돋움", "HCR Dotum"] {
            assert_eq!(fonts.family(name).0.as_ref(), "Apple SD Gothic Neo", "{name}");
        }
        for name in ["바탕", "Batang", "함초롬바탕", "HCR Batang", "궁서", "Gungsuh"] {
            assert_eq!(fonts.family(name).0.as_ref(), "AppleMyungjo", "{name}");
        }
        // Not a Korean Office typeface: the generic stand-in, as before.
        assert_ne!(fonts.family("Some Other Font").0.as_ref(), "Apple SD Gothic Neo");
        // Installed: itself.
        fonts.installed.insert("Malgun Gothic".into());
        assert_eq!(fonts.family("Malgun Gothic").0.as_ref(), "Malgun Gothic");
        assert_eq!(fonts.family("맑은 고딕").0.as_ref(), "Malgun Gothic", "its Korean name is the same typeface");
    }

    #[test]
    fn strip_weight_suffix_handles_semilight_and_compound_weights() {
        assert_eq!(strip_weight_suffix("UD デジタル 教科書体 NK-R"), Some(("UD デジタル 教科書体 NK", FontWeight::NORMAL))); // i18n-ok（フォント名の試験）
        assert_eq!(strip_weight_suffix("UD デジタル 教科書体 NK-B"), Some(("UD デジタル 教科書体 NK", FontWeight::BOLD))); // i18n-ok（フォント名の試験）
        assert_eq!(strip_weight_suffix("Foo-R"), None, "only a name with a non-ASCII (Japanese) family");
        assert_eq!(strip_weight_suffix("Segoe UI Semilight"), Some(("Segoe UI", FontWeight(350.0))));
        assert_eq!(strip_weight_suffix("Segoe UI SemiLight"), Some(("Segoe UI", FontWeight(350.0))));
        assert_eq!(strip_weight_suffix("SEGOE UI SEMILIGHT"), Some(("SEGOE UI", FontWeight(350.0))));
        assert_eq!(strip_weight_suffix("Yu Gothic UI Semilight"), Some(("Yu Gothic UI", FontWeight(350.0))));
        assert_eq!(strip_weight_suffix("Segoe UI Semibold"), Some(("Segoe UI", FontWeight::SEMIBOLD)));
        assert_eq!(strip_weight_suffix("Poppins SemiBold"), Some(("Poppins", FontWeight::SEMIBOLD)));
        assert_eq!(strip_weight_suffix("Poppins ExtraLight"), Some(("Poppins", FontWeight::EXTRA_LIGHT)));
        assert_eq!(strip_weight_suffix("Poppins Extralight"), Some(("Poppins", FontWeight::EXTRA_LIGHT)));
        assert_eq!(strip_weight_suffix("Segoe UI Light"), Some(("Segoe UI", FontWeight::LIGHT)));
        assert_eq!(strip_weight_suffix("Segoe UI Black"), Some(("Segoe UI", FontWeight::BLACK)));
        assert_eq!(strip_weight_suffix("Hiragino Kaku Gothic Std W8"), Some(("Hiragino Kaku Gothic Std", FontWeight(800.0))));
        assert_eq!(strip_weight_suffix("Segoe UI"), None);
        assert_eq!(strip_weight_suffix("Light"), None);
    }

    #[test]
    fn opentype_index_maps_id1_subfamily_to_id16_family_and_os2_weight() {
        let regular_ttf = make_test_ttf(
            &[(1, "Segoe UI"), (4, "Segoe UI"), (16, "Segoe UI")],
            400,
            false,
        );
        let bold_ttf = make_test_ttf(
            &[(1, "Segoe UI"), (4, "Segoe UI Bold"), (16, "Segoe UI")],
            700,
            false,
        );
        let semilight_ttf = make_test_ttf(
            &[(1, "Segoe UI Semilight"), (4, "Segoe UI Semilight"), (16, "Segoe UI")],
            350,
            false,
        );
        let semilight_italic_ttf = make_test_ttf(
            &[(1, "Segoe UI Semilight"), (4, "Segoe UI Semilight Italic"), (16, "Segoe UI")],
            350,
            true,
        );

        let mut index = OpenTypeIndex::default();
        for data in [&regular_ttf, &bold_ttf, &semilight_ttf, &semilight_italic_ttf] {
            let faces = parse_opentype_faces_from_slice(data);
            assert_eq!(faces.len(), 1);
            index.insert_face(&faces[0]);
        }

        let installed: HashSet<String> = ["Segoe UI".to_string()].into_iter().collect();

        // Plain family resolves to weight 400, non-italic.
        let (fam, w, it) = resolve_font_with_index("Segoe UI", &installed, Some(&index), false).expect("Segoe UI");
        assert_eq!(fam.as_ref(), "Segoe UI");
        assert_eq!(w, FontWeight(400.0));
        assert!(!it);

        // GDI subfamily "Segoe UI Semilight" resolves to typographic family "Segoe UI" at weight 350, non-italic.
        let (fam, w, it) = resolve_font_with_index("Segoe UI Semilight", &installed, Some(&index), false).expect("Segoe UI Semilight");
        assert_eq!(fam.as_ref(), "Segoe UI");
        assert_eq!(w, FontWeight(350.0));
        assert!(!it);

        // Full name "Segoe UI Semilight Italic" (ID 4) resolves to "Segoe UI" at weight 350, italic.
        let (fam, w, it) = resolve_font_with_index("Segoe UI Semilight Italic", &installed, Some(&index), false).expect("Segoe UI Semilight Italic");
        assert_eq!(fam.as_ref(), "Segoe UI");
        assert_eq!(w, FontWeight(350.0));
        assert!(it);
    }

    /// #248: the typefaces every Windows and Office has keep their kind where they are not installed (a Mincho is a Mincho though the font table says Shift-JIS);
    /// a typeface nobody has heard of is left to the file's own words.
    #[test]
    fn windows_japanese_typefaces_keep_their_kind_and_unknown_ones_follow_the_file() {
        use JapaneseKind::*;
        for (name, want) in [
            ("\u{ff2d}\u{ff33} \u{660e}\u{671d}", Mincho),
            ("\u{ff2d}\u{ff33} \u{ff30}\u{660e}\u{671d}", Mincho),
            ("MS Mincho", Mincho),
            ("MS PMincho", Mincho),
            ("\u{6e38}\u{660e}\u{671d}", Mincho),
            ("Yu Mincho", Mincho),
            ("YuMincho Demibold", Mincho),
            ("BIZ UDP\u{660e}\u{671d}", Mincho),
            ("BIZ UDPMincho", Mincho),
            ("\u{ff2d}\u{ff33} \u{30b4}\u{30b7}\u{30c3}\u{30af}", Gothic),
            ("\u{ff2d}\u{ff33} \u{ff30}\u{30b4}\u{30b7}\u{30c3}\u{30af}", Gothic),
            ("MS Gothic", Gothic),
            ("MS UI Gothic", Gothic),
            ("\u{6e38}\u{30b4}\u{30b7}\u{30c3}\u{30af}", Gothic),
            ("Yu Gothic UI", Gothic),
            ("\u{30e1}\u{30a4}\u{30ea}\u{30aa}", Gothic),
            ("Meiryo UI", Gothic),
            ("BIZ UDGothic", Gothic),
            ("BIZ UDPGothic", Gothic),
        ] {
            assert_eq!(known_japanese_typeface(name), Some(want), "{name}");
        }
        for name in ["Arial", "Calibri", "\u{4e0d}\u{660e}\u{660e}\u{671d}", "Zzqx Mincho", "Hiragino Mincho ProN", "MS Mincho Fake", "\u{ff2d}\u{ff33} \u{660e}\u{671d}\u{ff21}\u{ff22}\u{ff23}\u{3042}"] {
            assert_eq!(known_japanese_typeface(name), None, "{name}");
        }
        // The rule for a typeface that is not known is as it was: charset 0x80 is Yu Gothic.
        let entry = ibis_doc_model::FontTableEntry { charset: Some(0x80), ..Default::default() };
        assert_eq!(word_missing_stand_ins(Some(&entry), "Zzqx Mincho").1, WordStandIn::YuGothic);
    }

    /// What stands in for a missing typeface by the file's own words (`tasks/doc/m56-missing-font-standins.md`, Windows' Office 2026-11-11).
    #[test]
    fn missing_typeface_stand_in_follows_the_file_not_the_name() {
        use DocKind::*;
        use JapaneseStandIn::*;
        // Excel: the font's family.
        for (family, want) in [(None, MsGothic), (Some(2), MsGothic), (Some(1), MsMincho), (Some(3), MsMincho), (Some(4), MsGothic), (Some(5), MsGothic)] {
            assert_eq!(missing_japanese_stand_in(Workbook, family, None), want, "family {family:?}");
        }
        assert_eq!(workbook_latin_stand_in(Some(1))[0], "Times New Roman");
        assert_eq!(workbook_latin_stand_in(Some(3))[0], "Courier New");
        assert_eq!(workbook_latin_stand_in(Some(2))[0], "Arial");
        assert_eq!(workbook_latin_stand_in(None)[0], "Arial");
        // Word: the font table's charset 0x80 (128).
        // PowerPoint: the `a:ea` charset -128.
        assert_eq!(missing_japanese_stand_in(Presentation, None, Some(-128)), YuGothic);
        assert_eq!(missing_japanese_stand_in(Presentation, Some(1), None), MsGothic);
        assert_eq!(missing_japanese_stand_in(Presentation, None, Some(128)), MsGothic);
    }

    #[test]
    fn east_asian_fallback_is_found_by_its_japanese_name_too() {
        // Yu Gothic with the names of its `name` table in English and Japanese (\u{6e38}\u{30b4}\u{30b7}\u{30c3}\u{30af}).
        let ja = "\u{6e38}\u{30b4}\u{30b7}\u{30c3}\u{30af}";
        let ttf = make_test_ttf(&[(1, "Yu Gothic"), (1, ja), (16, "Yu Gothic"), (16, ja)], 400, false);
        let mut index = OpenTypeIndex::default();
        for face in parse_opentype_faces_from_slice(&ttf) {
            index.insert_face(&face);
        }
        // A Japanese PC lists the Japanese name only: it is found all the same.
        let ja_installed: HashSet<String> = [ja.to_string()].into_iter().collect();
        assert_eq!(first_installed_family(&EAST_ASIAN_FALLBACKS, &ja_installed, Some(&index), false).as_deref(), Some(ja));
        // An English PC lists the English one; macOS has Hiragino, which goes first.
        let en_installed: HashSet<String> = ["Yu Gothic".to_string()].into_iter().collect();
        assert_eq!(first_installed_family(&EAST_ASIAN_FALLBACKS, &en_installed, Some(&index), false).as_deref(), Some("Yu Gothic"));
        let mac_installed: HashSet<String> = ["Hiragino Sans".to_string(), "Yu Gothic".to_string()].into_iter().collect();
        assert_eq!(first_installed_family(&EAST_ASIAN_FALLBACKS, &mac_installed, Some(&index), false).as_deref(), Some("Hiragino Sans"));
        // MS Mincho is found by its Japanese name too, and goes before the other Minchos.
        let ms_ja = "\u{ff2d}\u{ff33} \u{660e}\u{671d}";
        let ms = make_test_ttf(&[(1, "MS Mincho"), (1, ms_ja), (16, "MS Mincho")], 400, false);
        let yu = make_test_ttf(&[(1, "Yu Mincho"), (16, "Yu Mincho")], 400, false);
        let mut mincho_index = OpenTypeIndex::default();
        for data in [&ms, &yu] {
            for face in parse_opentype_faces_from_slice(data) {
                mincho_index.insert_face(&face);
            }
        }
        let both: HashSet<String> = [ms_ja.to_string(), "Yu Mincho".to_string()].into_iter().collect();
        assert_eq!(first_installed_family(&MS_MINCHO_STAND_INS, &both, Some(&mincho_index), false).as_deref(), Some(ms_ja));
        let yu_only: HashSet<String> = ["Yu Mincho".to_string()].into_iter().collect();
        assert_eq!(first_installed_family(&MS_MINCHO_STAND_INS, &yu_only, Some(&mincho_index), false).as_deref(), Some("Yu Mincho"));
        // None of them.
        let none: HashSet<String> = ["Arial".to_string()].into_iter().collect();
        assert_eq!(first_installed_family(&EAST_ASIAN_FALLBACKS, &none, Some(&index), false), None);
    }

    #[test]
    fn opentype_index_resolves_localized_japanese_and_english_names() {
        let yugoth_m = make_test_ttf(
            &[
                (1, "Yu Gothic Medium"),
                (1, "游ゴシック Medium"),
                (16, "Yu Gothic"),
                (16, "游ゴシック"),
            ],
            500,
            false,
        );
        let mut index = OpenTypeIndex::default();
        for face in parse_opentype_faces_from_slice(&yugoth_m) {
            index.insert_face(&face);
        }

        // Japanese Windows (text_system lists "游ゴシック")
        let ja_installed: HashSet<String> = ["游ゴシック".to_string()].into_iter().collect();
        let (fam, w, _) = resolve_font_with_index("Yu Gothic Medium", &ja_installed, Some(&index), false).expect("resolved on ja-JP");
        assert_eq!(fam.as_ref(), "游ゴシック");
        assert_eq!(w, FontWeight(500.0));

        // English Windows (text_system lists "Yu Gothic")
        let en_installed: HashSet<String> = ["Yu Gothic".to_string()].into_iter().collect();
        let (fam, w, _) = resolve_font_with_index("游ゴシック Medium", &en_installed, Some(&index), false).expect("resolved on en-US");
        assert_eq!(fam.as_ref(), "Yu Gothic");
        assert_eq!(w, FontWeight(500.0));

        // macOS (text_system lists "YuGothic" via typeface_aliases())
        let mac_installed: HashSet<String> = ["YuGothic".to_string()].into_iter().collect();
        let (fam, w, _) = resolve_font_with_index("游ゴシック Medium", &mac_installed, Some(&index), false).expect("resolved on macOS");
        assert_eq!(fam.as_ref(), "YuGothic");
        assert_eq!(w, FontWeight(500.0));
    }

    #[test]
    fn issue213_japanese_biz_ud_names_resolve_to_installed_english_family() {
        let installed: HashSet<String> = ["BIZ UDPGothic".to_string(), "BIZ UDPMincho".to_string()].into_iter().collect();
        for (ja, en) in [("BIZ UDPゴシック", "BIZ UDPGothic"), ("BIZ UDP明朝", "BIZ UDPMincho"), ("BIZ UDP明朝 Medium", "BIZ UDPMincho")] { // i18n-ok（試験のフォント名）
            let (fam, _, _) = resolve_font_with_index(ja, &installed, None, false).unwrap_or_else(|| panic!("{ja} not resolved"));
            assert_eq!(fam.as_ref(), en);
        }
        // Not installed: no match (the stand-in logic takes over).
        assert!(resolve_font_with_index("BIZ UDゴシック", &installed, None, false).is_none()); // i18n-ok（試験のフォント名）
    }

    #[test]
    fn fonts_struct_resolves_weight_suffixed_typefaces_and_bold_interaction() {
        let fonts = Fonts {
            installed: ["Segoe UI".to_string(), "YuGothic".to_string()].into_iter().collect(),
            embedded_index: OpenTypeIndex::default(),
            east_asian_fallback: None,
            substitutions: HashMap::new(),
            calibri_for_missing: false,
            docx_font_table: None,
            traits: Default::default(),
        };

        assert_eq!(
            fonts.available("Segoe UI Semilight"),
            Some((SharedString::from("Segoe UI"), FontWeight(350.0)))
        );
        assert_eq!(
            fonts.available("游ゴシック Light"),
            Some((SharedString::from("YuGothic"), FontWeight::LIGHT))
        );
        assert!(fonts.available("UninstalledFont Semilight").is_none());

        // Plain Semilight run has weight 350.
        let f_plain = fonts.font(&TextStyle {
            font: Some("Segoe UI Semilight".to_string()),
            bold: false,
            ..TextStyle::default()
        });
        assert_eq!(f_plain.family.as_ref(), "Segoe UI");
        assert_eq!(f_plain.weight, FontWeight(350.0));

        // Bold on a Semilight run promotes weight to BOLD (700).
        let f_bold = fonts.font(&TextStyle {
            font: Some("Segoe UI Semilight".to_string()),
            bold: true,
            ..TextStyle::default()
        });
        assert_eq!(f_bold.family.as_ref(), "Segoe UI");
        assert_eq!(f_bold.weight, FontWeight::BOLD);

        // Bold on a Black (900) run preserves weight 900 rather than demoting to 700.
        let f_black = fonts.font(&TextStyle {
            font: Some("Segoe UI Black".to_string()),
            bold: true,
            ..TextStyle::default()
        });
        assert_eq!(f_black.family.as_ref(), "Segoe UI");
        assert_eq!(f_black.weight, FontWeight::BLACK);
    }

    #[test]
    fn presentation_font_availability_checks_embedded_base_and_substitutions() {
        let mut pres = ibis_doc_model::Presentation::default();
        pres.fonts.push(ibis_doc_model::EmbeddedFont {
            typeface: "Segoe UI".to_string(),
            bold: false,
            italic: false,
            data: vec![1, 2, 3].into(),
        });
        pres.font_substitutions.insert("CustomMissing".to_string(), "Segoe UI Semilight".to_string());

        assert!(is_presentation_font_available("Segoe UI", &pres));
        assert!(is_presentation_font_available("Segoe UI Semilight", &pres));
        assert!(is_presentation_font_available("Segoe UI Semibold", &pres));
        assert!(is_presentation_font_available("CustomMissing", &pres));
        assert!(!is_presentation_font_available("CompletelyUnknownFont Semilight", &pres));
    }
}

#[cfg(test)]
#[path = "tests/issue446_missing_latin.rs"]
mod issue446_missing_latin;
#[cfg(test)]
#[path = "tests/korean_stand_in.rs"]
mod korean_stand_in_tests;


#[cfg(test)]
mod eavert_turn_tests {
    use super::eavert_set_as_vert;
    use ibis_doc_model::{EmuRect, Shape, ShapeId, VerticalKind};

    fn set_as_vert(shape_degrees: i64, body_degrees: i64, kind: VerticalKind) -> bool {
        let mut shape = Shape::text_box(ShapeId(1), EmuRect::new(0, 0, 1_737_360, 1_188_720), "論点の");
        shape.rotation = (shape_degrees * 60_000) as i32;
        let body = shape.text_body_mut().unwrap();
        body.vertical = true;
        body.vertical_kind = kind;
        body.rotation = (body_degrees * 60_000) as i32;
        eavert_set_as_vert(&shape, shape.text_body().unwrap())
    }

    /// The cells of PowerPoint's matrices 1 to 4 (test/editing/pptx-text-turn-matrix*.pptx, eaVert): its East Asian characters are set upright as
    /// horizontal text only where the shape is turned exactly 90 or 270 degrees and the body's turn makes the turns of the shape, the body and
    /// the writing a whole turn (shape 270 / body 0, shape 90 / body 180); every other cell is the sum of the turns with the characters standing
    /// in the writing.
    #[test]
    fn only_exact_quarter_shapes_with_a_whole_turn_set_the_writing_as_vert() {
        let kind = VerticalKind::EastAsian;
        assert!(set_as_vert(270, 0, kind));
        assert!(set_as_vert(90, 180, kind));
        // Matrix 1: the 16 cells of shape x body in quarters.
        for shape in [0, 90, 180, 270] {
            for body in [0, 90, 180, 270] {
                assert_eq!(set_as_vert(shape, body, kind), matches!((shape, body), (270, 0) | (90, 180)), "shape {shape} body {body}");
            }
        }
        // Matrix 3 (E = 270 at the shape turns between the quarters) and 4 (one to a few degrees off a quarter, small body turns).
        for shape in [0, 20, 40, 44, 46, 60, 75, 105, 120, 134, 136, 150, 180, 224, 226, 300] {
            assert!(!set_as_vert(shape, (270 - shape + 360) % 360, kind), "shape {shape}");
        }
        for shape in [240, 250, 260, 268, 269, 271, 272, 280, 290, 300] {
            assert!(!set_as_vert(shape, 0, kind), "shape {shape} body 0");
        }
        for shape in [60, 70, 80, 88, 89, 91, 92, 100, 110, 120] {
            assert!(!set_as_vert(shape, 180, kind), "shape {shape} body 180");
        }
        for (shape, body) in [(269, 1), (265, 5), (260, 10), (250, 20), (290, 340), (280, 350), (275, 355), (271, 359)] {
            assert!(!set_as_vert(shape, body, kind), "shape {shape} body {body}");
        }
        // Other kinds of writing are not touched.
        assert!(!set_as_vert(270, 0, VerticalKind::Mongolian));
        assert!(!set_as_vert(270, 0, VerticalKind::WordArt));
    }
}

#[cfg(test)]
#[path = "shape_view_tilt_tests.rs"]
mod tilted_frame_tests;

/// #301: the browser's stand-ins for an East Asian typeface are of its own class.
#[cfg(test)]
mod browser_fallback_class_tests {
    use super::{TextStyle, browser_fallback_names};

    fn stand_ins(font: &str) -> Vec<String> {
        let style = TextStyle { font: Some(font.to_string()), ..TextStyle::default() };
        let names = browser_fallback_names(&style);
        let sep = names.iter().position(|n| n.is_empty()).expect("the East Asian separator");
        names[sep + 1..].to_vec()
    }

    #[test]
    fn browser_fallback_names_keeps_mincho_and_gothic_classes_separate() {
        for mincho in ["游明朝", "ＭＳ 明朝", "BIZ UD明朝", "Add Character_GJMincho", "Noto Serif CJK JP", "YuMincho"] { // i18n-ok（試験のフォント名）
            let list = stand_ins(mincho);
            assert!(list.iter().any(|n| n == "Hiragino Mincho ProN"), "{mincho}: {list:?}");
            assert!(list.iter().any(|n| n == "Noto Serif JP"), "{mincho}: {list:?}");
            assert!(!list.iter().any(|n| n.contains("Gothic") || n == "Hiragino Sans" || n == "Meiryo"), "{mincho} must not fall back to a gothic: {list:?}");
        }
        for gothic in ["游ゴシック", "ＭＳ ゴシック", "BIZ UDゴシック", "メイリオ", "YuGothic", "Noto Sans CJK JP"] { // i18n-ok（試験のフォント名）
            let list = stand_ins(gothic);
            assert!(list.iter().any(|n| n == "Hiragino Kaku Gothic ProN"), "{gothic}: {list:?}");
            assert!(!list.iter().any(|n| n.contains("Mincho") || n.contains("Serif")), "{gothic} must not fall back to a mincho: {list:?}");
        }
    }

    #[test]
    fn the_mincho_stand_ins_come_first_after_the_names_asked_for() {
        let style = TextStyle { font: Some("游明朝".into()), ..TextStyle::default() }; // i18n-ok（試験のフォント名）
        let names = browser_fallback_names(&style);
        let sep = names.iter().position(|n| n.is_empty()).unwrap();
        assert!(names[..sep].iter().any(|n| n == "Yu Mincho"), "the Windows name of the face is asked first: {names:?}");
        assert!(!names.iter().any(|n| n == "Hiragino Sans" || n == "Yu Gothic"), "{names:?}");
    }

    /// K0273 T08 (R08): every East Asian gothic typeface across all 6 OS Markdown tables is classified
    /// as East Asian (`is_east_asian_typeface == true`) and non-mincho (`names_mincho_typeface == false`),
    /// produces non-mincho script-appropriate Web `browser_fallback_names`, and resolves cross-OS aliases
    /// to sans-serif / gothic typefaces when the originating OS font is absent.
    #[test]
    fn k0273_t08_six_os_gothic_typefaces_classification_and_fallbacks() {
        use super::{is_east_asian_typeface, names_mincho_typeface, resolve_font_with_index};
        use std::collections::HashSet;

        let all_ea_gothics = [
            "游ゴシック", // i18n-ok（試験のフォント名）
            "Microsoft YaHei",
            "Microsoft JhengHei",
            "Malgun Gothic",
            "Hiragino Sans",
            "PingFang SC",
            "PingFang TC",
            "Apple SD Gothic Neo",
            "Noto Sans CJK JP",
            "Noto Sans CJK SC",
            "Noto Sans CJK TC",
            "Noto Sans CJK KR",
            "Noto Sans JP",
            "Noto Sans SC",
            "Noto Sans TC",
            "Noto Sans KR",
        ];
        for face in all_ea_gothics {
            assert!(is_east_asian_typeface(face), "K0273 T08: {face} must be East Asian");
            assert!(!names_mincho_typeface(face), "K0273 T08: {face} must NOT be mincho");
            let style = TextStyle { font: Some(face.to_string()), ..TextStyle::default() };
            let names = browser_fallback_names(&style);
            assert!(names.iter().any(|n| n.is_empty()), "K0273 T08: {face} must emit EA browser fallback separator: {names:?}");
            assert!(
                !names.iter().any(|n| n.contains("Mincho") || n.contains("Serif") || n.contains("明朝")), // i18n-ok
                "K0273 T08: {face} browser fallbacks must never include mincho/serif: {names:?}"
            );
        }

        // Script-specific CJK Web fallbacks (D4): SC/TC/KR must include their own script's OS gothics.
        for (req, expected_any) in [
            ("Noto Sans SC", &["PingFang SC", "Microsoft YaHei"][..]),
            ("Noto Sans TC", &["PingFang TC", "Microsoft JhengHei"][..]),
            ("Noto Sans KR", &["Apple SD Gothic Neo", "Malgun Gothic"][..]),
            ("Noto Sans JP", &["Hiragino Sans", "Yu Gothic"][..]),
        ] {
            let style = TextStyle {
                font: Some("IBM Plex Sans".into()),
                fallback_font: Some(req.into()),
                ..TextStyle::default()
            };
            let names = browser_fallback_names(&style);
            for want in expected_any {
                assert!(names.iter().any(|n| n == want), "K0273 T08: {req} should include {want}: {names:?}");
            }
        }

        // Cross-OS desktop alias resolution: missing originating OS sans/gothic resolves to sans/gothic, never serif.
        let linux_installed: HashSet<String> = [
            "IBM Plex Sans", "Liberation Sans", "DejaVu Sans",
            "Noto Sans CJK JP", "Noto Sans CJK SC", "Noto Sans CJK TC", "Noto Sans CJK KR",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        for (req, expect) in [
            ("Helvetica Neue", "Liberation Sans"),
            ("Segoe UI", "Liberation Sans"),
            ("Noto Sans", "IBM Plex Sans"),
            ("Roboto", "IBM Plex Sans"),
            ("Hiragino Sans", "Noto Sans CJK JP"),
            ("PingFang SC", "Noto Sans CJK SC"),
            ("PingFang TC", "Noto Sans CJK TC"),
            ("Apple SD Gothic Neo", "Noto Sans CJK KR"),
            ("Microsoft YaHei", "Noto Sans CJK SC"),
            ("Microsoft JhengHei", "Noto Sans CJK TC"),
        ] {
            let (resolved, _, _) = resolve_font_with_index(req, &linux_installed, None, false)
                .unwrap_or_else(|| panic!("K0273 T08: {req} must resolve on Linux without native font"));
            assert_eq!(resolved.as_ref(), expect, "K0273 T08: {req} -> {expect}");
        }

        let win_installed: HashSet<String> = [
            "Arial", "Yu Gothic", "Microsoft YaHei", "Microsoft JhengHei", "Malgun Gothic",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        for (req, expect) in [
            ("Helvetica Neue", "Arial"),
            ("Hiragino Sans", "Yu Gothic"),
            ("PingFang SC", "Microsoft YaHei"),
            ("PingFang TC", "Microsoft JhengHei"),
            ("Apple SD Gothic Neo", "Malgun Gothic"),
        ] {
            let (resolved, _, _) = resolve_font_with_index(req, &win_installed, None, false)
                .unwrap_or_else(|| panic!("K0273 T08: {req} must resolve on Windows without macOS font"));
            assert_eq!(resolved.as_ref(), expect, "K0273 T08: {req} -> {expect}");
        }
    }
}


/// A command of a glyph's outline (`Resources::glyph_outline`), in ems, y up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GlyphCommand {
    Move(f32, f32),
    Line(f32, f32),
    Quad(f32, f32, f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

struct GlyphPath {
    upem: f32,
    commands: Vec<GlyphCommand>,
}

impl ttf_parser::OutlineBuilder for GlyphPath {
    fn move_to(&mut self, x: f32, y: f32) {
        self.commands.push(GlyphCommand::Move(x / self.upem, y / self.upem));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.commands.push(GlyphCommand::Line(x / self.upem, y / self.upem));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let u = self.upem;
        self.commands.push(GlyphCommand::Quad(x1 / u, y1 / u, x / u, y / u));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let u = self.upem;
        self.commands.push(GlyphCommand::Cubic(x1 / u, y1 / u, x2 / u, y2 / u, x / u, y / u));
    }
    fn close(&mut self) {
        self.commands.push(GlyphCommand::Close);
    }
}

/// K0119: several color effects that are each a matrix are one matrix on the GPU when the SVG's keeping each step between 0 and 1 changes nothing.
#[cfg(test)]
mod color_chain_tests {
    use super::{compose_matrices, gpu_color_transform};
    use gpui_kit::ColorTransform;
    use ibis_doc_model::{MediaId, Picture, Rgb};

    /// The two steps one after the other, each kept between 0 and 1 (as the SVG does), on a grid of colors.
    fn steps(first: &ColorTransform, second: &ColorTransform, rgb: [f32; 3]) -> [f32; 4] {
        let once = first.apply_unit([rgb[0], rgb[1], rgb[2], 1.0]);
        second.apply_unit(once)
    }

    #[test]
    fn a_gray_then_a_saturation_is_one_matrix_that_gives_the_same_colors() {
        let gray = ColorTransform::grayscale();
        let s = 1.5_f32;
        let saturation = ColorTransform::matrix(
            [[0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s], [0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s], [0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s]],
            [0.0; 3],
        );
        let one = compose_matrices(gray, saturation).expect("a gray stays between 0 and 1");
        for r in 0..=4 {
            for g in 0..=4 {
                for b in 0..=4 {
                    let rgb = [r as f32 / 4.0, g as f32 / 4.0, b as f32 / 4.0];
                    let (want, got) = (steps(&gray, &saturation, rgb), one.apply_unit([rgb[0], rgb[1], rgb[2], 1.0]));
                    for c in 0..3 {
                        assert!((want[c] - got[c]).abs() < 1.5 / 255.0, "{rgb:?}: {want:?} against {got:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_first_step_that_can_leave_the_range_is_not_composed() {
        // A black and white at a threshold (a slope of 1000) goes far outside 0..1 before it is kept in: the next step would see the kept colors.
        let w = [0.2126_f32, 0.7152, 0.0722];
        let bilevel = ColorTransform::matrix([w.map(|x| x * 1000.0); 3], [-500.0; 3]);
        let gray = ColorTransform::grayscale();
        assert!(compose_matrices(bilevel, gray).is_none());
    }

    #[test]
    fn effects_that_are_a_matrix_each_are_one_transform_and_the_others_are_not() {
        let mut p = Picture::new(MediaId(0));
        p.effects.grayscale = true;
        p.effects.saturation = Some(150_000);
        assert!(matches!(gpu_color_transform(&p), Some(Some(_))), "a gray and a saturation");
        let mut p = Picture::new(MediaId(0));
        p.effects.grayscale = true;
        p.luminance = Some((10_000, 10_000));
        assert!(matches!(gpu_color_transform(&p), Some(Some(_))), "a gray and a luminance");
        let mut p = Picture::new(MediaId(0));
        p.duotone = Some((Rgb(0x0000ff), Rgb(0xffff00)));
        p.clear = Some(Rgb(0xdc2828));
        assert!(matches!(gpu_color_transform(&p), Some(Some(t)) if t.kind == 5), "a duotone with a transparent color is a matrix with an opacity from the color (kind 5)");
        p.effects.opacity = Some(50_000);
        assert!(matches!(gpu_color_transform(&p), Some(Some(t)) if t.kind == 5 && (t.transparency - 0.5).abs() < 1e-6), "a duotone, a transparent color and an opacity are one pass, the opacity after it (#365 T25b)");
        p.duotone = None;
        let Some(Some(t)) = gpu_color_transform(&p) else { panic!("a transparent color and an opacity are one transform") };
        assert!(t.kind == 2 && (t.transparency - 0.5).abs() < 1e-6, "a transparent color with its opacity after it (#365): {t:?}");
        assert!((t.apply_unit([0.2, 0.4, 0.6, 1.0])[3] * t.opacity_after() - 0.5).abs() < 1e-6, "a colour far from the clear one is half opaque");
        let mut p = Picture::new(MediaId(0));
        p.effects.grayscale = true;
        p.effects.opacity = Some(50_000);
        assert!(matches!(gpu_color_transform(&p), Some(Some(t)) if t.kind == 1 && (t.transparency - 0.5).abs() < 1e-6), "a gray with an opacity: the matrix, the opacity after it");
        let mut p = Picture::new(MediaId(0));
        p.effects.grayscale = true;
        p.effects.change = Some((Rgb(0xff0000), Rgb(0x0000ff)));
        assert!(gpu_color_transform(&p).is_none(), "a changed colour mixes with no matrix");
        p.effects.grayscale = false;
        p.effects.opacity = Some(25_000);
        assert!(matches!(gpu_color_transform(&p), Some(Some(t)) if t.kind == 4 && (t.transparency - 0.75).abs() < 1e-6), "a changed colour and an opacity are one pass (the opacity after it)");
    }

    /// #365 T25b: the transparent colour, the duotone and the transparency one after the other as the SVG does (the transparency last, on the alpha), against the one pass the GPU
    /// takes (kind 5 and the transparency after it, the sprite's opacity): the same colours and opacity on a grid of colours and alphas.
    #[test]
    fn a_duotone_a_transparent_colour_and_a_transparency_are_one_pass_that_gives_the_same_pixels() {
        let mut p = Picture::new(MediaId(0));
        p.duotone = Some((Rgb(0x000000), Rgb(0xffffff)));
        p.clear = Some(Rgb(0x00ff00));
        p.effects.opacity = Some(50_000);
        let Some(Some(one)) = gpu_color_transform(&p) else { panic!("one transform") };
        let clear = ColorTransform::transparent_color([0.0, 1.0, 0.0], 85.0);
        let duo = ColorTransform::duotone([0.0; 3], [1.0; 3]);
        for r in 0..=5 {
            for g in 0..=5 {
                for b in 0..=5 {
                    for a in [1.0_f32, 0.5] {
                        let rgba = [r as f32 / 5.0, g as f32 / 5.0, b as f32 / 5.0, a];
                        let mut want = duo.apply_unit(clear.apply_unit(rgba));
                        want[3] *= 0.5;
                        let mut got = one.apply_unit(rgba);
                        got[3] *= one.opacity_after();
                        for c in 0..4 {
                            assert!((want[c] - got[c]).abs() < 1.5 / 255.0, "{rgba:?}: {want:?} against {got:?}");
                        }
                    }
                }
            }
        }
    }

    /// The transparent colour first (of the colours the picture has), then the duotone (a matrix that leaves the alpha alone), one after the other as the SVG does, against the one pass
    /// (kind 5) the GPU takes: the same colours and opacity, on a grid of colours and alphas.
    #[test]
    fn a_duotone_with_a_transparent_colour_is_one_pass_that_gives_the_same_pixels() {
        let mut p = Picture::new(MediaId(0));
        p.duotone = Some((Rgb(0x0000ff), Rgb(0xffff00)));
        p.clear = Some(Rgb(0xdc2828));
        let Some(Some(one)) = gpu_color_transform(&p) else { panic!("one transform") };
        let clear = ColorTransform::transparent_color([0xdc as f32 / 255.0, 0x28 as f32 / 255.0, 0x28 as f32 / 255.0], 85.0);
        let duo = ColorTransform::duotone([0.0, 0.0, 1.0], [1.0, 1.0, 0.0]);
        for r in 0..=5 {
            for g in 0..=5 {
                for b in 0..=5 {
                    for a in [1.0_f32, 0.5] {
                        let rgba = [r as f32 / 5.0, g as f32 / 5.0, b as f32 / 5.0, a];
                        let want = duo.apply_unit(clear.apply_unit(rgba));
                        let got = one.apply_unit(rgba);
                        for c in 0..4 {
                            assert!((want[c] - got[c]).abs() < 1.5 / 255.0, "{rgba:?}: {want:?} against {got:?}");
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod limits_tests {
    use super::*;

    /// A font collection that says 4 billion faces, and a font-index cache that says so, are read as damaged without asking for the memory (GitHub issues #350, #351).
    #[::core::prelude::v1::test]
    fn a_font_file_or_cache_that_claims_billions_of_faces_is_refused() {
        let mut font = b"ttcf\x00\x01\x00\x00\xff\xff\xff\xff".to_vec();
        font.extend_from_slice(&[0; 64]);
        assert!(parse_opentype_faces_from_slice(&font).is_empty());
        let dir = std::env::temp_dir().join(format!("ibis-limits-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("fonts.cache");
        std::fs::write(&path, format!("{CACHE_HEADER}\nF\t1\t1\t4000000000\tfile.ttf\n")).unwrap();
        assert!(read_font_index_cache(&path).is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }
}

#[cfg(test)]
mod typeface_language_tests {
    use super::{OpenTypeFaceInfo, OpenTypeIndex, parse_family_languages, parse_name_table};

    /// A `name` table of the records `(name ID, language ID, name)`, platform 3 encoding 1 (UTF-16BE).
    fn name_table(records: &[(u16, u16, &str)]) -> Vec<u8> {
        let storage = 6 + 12 * records.len();
        let (mut head, mut strings) = (Vec::new(), Vec::new());
        head.extend_from_slice(&0u16.to_be_bytes());
        head.extend_from_slice(&(records.len() as u16).to_be_bytes());
        head.extend_from_slice(&(storage as u16).to_be_bytes());
        for &(id, language, name) in records {
            let bytes: Vec<u8> = name.encode_utf16().flat_map(u16::to_be_bytes).collect();
            for v in [3u16, 1, language, id, bytes.len() as u16, strings.len() as u16] {
                head.extend_from_slice(&v.to_be_bytes());
            }
            strings.extend(bytes);
        }
        head.extend(strings);
        head
    }

    /// #400: Word for Mac finds a typeface by the US English Windows record of Name ID 1 ("Hiragino Sans W3"), not by its Japanese one ("ヒラギノ角ゴシック W3", drawn in YuGothic)
    /// nor its typographic family ("Hiragino Sans"); a face with no Windows record of Name ID 1 by its other records of it ("Apple SD Gothic Neo", Mac records only).
    #[test]
    fn word_for_mac_finds_a_face_by_its_us_english_windows_family_or_else_by_its_other_records() {
        let hiragino = name_table(&[(1, 0x0409, "Hiragino Sans W3"), (16, 0x0409, "Hiragino Sans"), (1, 0x0411, "ヒラギノ角ゴシック W3"), (16, 0x0411, "ヒラギノ角ゴシック")]); // i18n-ok（フォント名。訳さない）
        let (id16_names, id1_names, id4_names) = parse_name_table(&hiragino);
        let hiragino = OpenTypeFaceInfo { id16_names, id1_names, id4_names, weight: 300, italic: false, family_weight: None, width_class: 5, family_by_language: parse_family_languages(&hiragino) };
        let apple = OpenTypeFaceInfo { id16_names: vec!["Apple SD Gothic Neo".into()], id1_names: vec!["Apple SD Gothic Neo".into()], id4_names: vec![], weight: 400, italic: false, family_weight: None, width_class: 5, family_by_language: vec![(16, 0x0409, "Apple SD Gothic Neo".into())] };
        let mut index = OpenTypeIndex::default();
        index.insert_face(&hiragino);
        index.insert_face(&apple);
        assert!(index.has_win32_family("Hiragino Sans W3") && index.has_win32_family("hiragino sans w3"));
        assert!(!index.has_win32_family("ヒラギノ角ゴシック W3"), "the Japanese record"); // i18n-ok（フォント名。訳さない）
        assert!(!index.has_win32_family("Hiragino Sans"), "the typographic family");
        assert!(index.has_win32_family("Apple SD Gothic Neo"));
    }

    /// GitHub issue #387: SimSun's second face names its family 新宋体 in Chinese and NSimSun in English; a bold face of another family keeps its
    /// own Name ID 1 name (the family of Name ID 16 is not given for it).
    #[test]
    fn a_typeface_is_named_in_the_language_asked_for_whichever_of_its_names_is_given() {
        let table = name_table(&[(1, 0x0804, "新宋体"), (1, 0x0409, "NSimSun"), (4, 0x0409, "NSimSun Regular")]); // i18n-ok（フォント名。訳さない）
        let languages = parse_family_languages(&table);
        assert_eq!(languages, vec![(1, 0x0804, "新宋体".to_string()), (1, 0x0409, "NSimSun".to_string())]); // i18n-ok（フォント名。訳さない）
        let (id16_names, id1_names, id4_names) = parse_name_table(&table);
        let face = OpenTypeFaceInfo { id16_names, id1_names, id4_names, weight: 400, italic: false, family_weight: None, width_class: 5, family_by_language: languages };
        let semibold_table = name_table(&[(1, 0x0409, "Yu Gothic UI Semibold"), (16, 0x0409, "Yu Gothic UI"), (16, 0x0411, "Yu Gothic UI")]);
        let (id16_names, id1_names, id4_names) = parse_name_table(&semibold_table);
        let semibold = OpenTypeFaceInfo { id16_names, id1_names, id4_names, weight: 600, italic: false, family_weight: None, width_class: 5, family_by_language: parse_family_languages(&semibold_table) };
        let mut index = OpenTypeIndex::default();
        index.insert_face(&face);
        index.insert_face(&semibold);
        for given in ["新宋体", "NSimSun", "nsimsun"] { // i18n-ok（フォント名。訳さない）
            assert_eq!(index.name_in(given, &[0x0409]).as_deref(), Some("NSimSun"), "{given} in English");
            assert_eq!(index.name_in(given, &[0x0804, 0x0409]).as_deref(), Some("新宋体"), "{given} in Chinese"); // i18n-ok（フォント名。訳さない）
            // No Japanese name: the next language asked for (English).
            assert_eq!(index.name_in(given, &[0x0411, 0x0409]).as_deref(), Some("NSimSun"), "{given} in Japanese");
            // Chinese of Singapore (0x1004) has the primary language of 0x0804.
            assert_eq!(index.name_in(given, &[0x1004]).as_deref(), Some("新宋体"), "{given} by the primary language"); // i18n-ok（フォント名。訳さない）
        }
        assert_eq!(index.name_in("Yu Gothic UI Semibold", &[0x0411, 0x0409]).as_deref(), Some("Yu Gothic UI Semibold"), "a weight's own family name keeps its weight");
        assert_eq!(index.name_in("Some Other Font", &[0x0409]), None);
    }
}

#[cfg(test)]
mod tests {
    use super::{BUNDLED_FONTS, browser_fallback_names, resolve_font_with_index};
    use gpui_kit::FontWeight;
    use ibis_doc_model::TextStyle;
    use std::collections::HashSet;

    /// #434 T16 (R7): without Calibri installed, both `"Calibri"` and `"Calibri Light"` resolve to
    /// bundled `"Carlito"`, and all 4 bundled Carlito faces cover Vietnamese (49 tone letters),
    /// Polish (18), Turkish (13), and Cyrillic (66) with zero `.notdef` glyphs and without Yu Mincho.
    #[test]
    fn issue434_t16_calibri_carlito_vietnamese_and_european_glyphs() {
        let installed: HashSet<String> = ["Carlito".to_string()].into_iter().collect();
        let (fam, w, _) = resolve_font_with_index("Calibri", &installed, None, false).expect("Calibri -> Carlito");
        assert_eq!(fam.as_ref(), "Carlito");
        assert_eq!(w, FontWeight::NORMAL);
        let (fam_l, w_l, _) = resolve_font_with_index("Calibri Light", &installed, None, false).expect("Calibri Light -> Carlito");
        assert_eq!(fam_l.as_ref(), "Carlito");
        assert_eq!(w_l, FontWeight::LIGHT);

        let vietnamese = "ÀÁÂÃÈÉÊÌÍÒÓÔÕÙÚÝàáâãèéêìíòóôõùúýĂăĐđĨĩŨũƠơƯưẠạẢảẤấẦầẨẩẪẫẬậẮắẰằẲẳẴẵẶặẸẹẺẻẼẽẾếỀềỂểỄễỆệỈỉỊịỌọỎỏỐốỒồỔổỖỗỘộỚớỜờỞởỠỡỢợỤụỦủỨứỪừỬửỮữỰựỲỳỴỵỶỷỸỹ";
        let polish = "ĄĆĘŁŃÓŚŹŻąćęłńóśźż";
        let turkish = "ÇĞİÖŞÜçğıöşü";
        let cyrillic = "АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдеёжзийклмнопрстуфхцчшщъыьэюя";

        #[cfg(not(target_family = "wasm"))]
        {
            assert_eq!(BUNDLED_FONTS.len(), 4, "4 bundled Carlito faces");
            for (idx, bytes) in BUNDLED_FONTS.iter().enumerate() {
                let face = ttf_parser::Face::parse(bytes, 0).expect("valid Carlito TTF");
                for (label, chars) in [
                    ("Vietnamese", vietnamese),
                    ("Polish", polish),
                    ("Turkish", turkish),
                    ("Cyrillic", cyrillic),
                ] {
                    for ch in chars.chars() {
                        let gid = face.glyph_index(ch);
                        assert!(
                            gid.is_some_and(|g| g.0 != 0),
                            "Carlito face #{idx} missing {label} glyph U+{:04X} '{ch}'",
                            ch as u32
                        );
                    }
                }
            }
        }
    }

    /// #434 T25 (R11, R7): `browser_fallback_names` returns `["Calibri", "Carlito"]` for a non-CJK
    /// Calibri style without injecting Japanese stand-in fonts (`Hiragino` / `Yu Mincho`).
    #[test]
    fn issue434_t25_web_fallback_calibri_no_ja_standin() {
        let style = TextStyle {
            font: Some("Calibri".into()),
            fallback_font: None,
            ..TextStyle::default()
        };
        let names = browser_fallback_names(&style);
        assert_eq!(names, vec!["Calibri".to_string(), "Carlito".to_string()]);
        assert!(!names.iter().any(|n| n.contains("Hiragino") || n.contains("Yu Mincho") || n.contains("游明朝"))); // i18n-ok

        let light = TextStyle {
            font: Some("Calibri Light".into()),
            fallback_font: None,
            ..TextStyle::default()
        };
        let light_names = browser_fallback_names(&light);
        assert_eq!(light_names, vec!["Calibri Light".to_string(), "Calibri".to_string(), "Carlito".to_string()]);
        assert!(!light_names.iter().any(|n| n.contains("Hiragino") || n.contains("Yu Mincho")));
    }

    /// K0265 T03 (R2, R3, R4): `with_fill_background` (used by `with_fill` in `slide_backdrop` and
    /// `table_view::cell_fill_element`) must return `None` for any gradient fill (`Fill::Linear`,
    /// `Fill::Path`, `Fill::TileLinear`) so gradients are painted once via `paint_gradient_color_mode`
    /// without double compositing, and semi-transparent `Fill::Path` emits non-overlapping annular rings.
    #[test]
    fn k0265_t03_slide_backdrop_no_double_gradient_paint() {
        use ibis_doc_model::{Alpha, Color as DocColor, Fill, GradientPath, GradientStop, Rgb, TileFlip};

        let linear = Fill::Linear {
            angle: 5_400_000,
            scaled: true,
            stops: vec![
                GradientStop { position: 0, color: DocColor::opaque(Rgb(0x8488C4)).with_alpha(Alpha::from_ooxml(31_000)) },
                GradientStop { position: 100_000, color: DocColor::opaque(Rgb(0x9EA8E2)).with_alpha(Alpha::from_ooxml(0)) },
            ],
        };
        let path = Fill::Path {
            path: GradientPath::Circle,
            focus: [50_000, 50_000, 50_000, 50_000],
            stops: vec![
                GradientStop { position: 0, color: DocColor::opaque(Rgb(0x8488C4)).with_alpha(Alpha::from_ooxml(0)) },
                GradientStop { position: 100_000, color: DocColor::opaque(Rgb(0x8488C4)).with_alpha(Alpha::from_ooxml(31_000)) },
            ],
        };
        let tile = Fill::TileLinear {
            angle: 0,
            scaled: false,
            stops: vec![
                GradientStop { position: 0, color: DocColor::opaque(Rgb(0x8488C4)).with_alpha(Alpha::from_ooxml(31_000)) },
                GradientStop { position: 100_000, color: DocColor::opaque(Rgb(0x9EA8E2)).with_alpha(Alpha::from_ooxml(0)) },
            ],
            tile: [0, 0, 50_000, 50_000],
            flip: TileFlip::None,
        };

        for mode in [super::ColorMode::Color, super::ColorMode::Grayscale, super::ColorMode::HighContrast] {
            for (label, fill) in [("linear", &linear), ("path", &path), ("tile_linear", &tile)] {
                assert!(
                    super::with_fill_background(fill, mode).is_none(),
                    "K0265 T03: with_fill_background must return None for {label} gradient under {mode:?} (prevents double paint with paint_gradient)"
                );
            }
        }

        // Solid and pattern fills still return their single GPUI background via with_fill_background.
        let solid = Fill::Solid(DocColor::opaque(Rgb(0x8488C4)).with_alpha(Alpha::from_ooxml(31_000)));
        assert!(super::with_fill_background(&solid, super::ColorMode::Color).is_some(), "K0265 T03: solid fill keeps its single background");
        let pat = Fill::Pattern {
            preset: "pct50".into(),
            foreground: DocColor::opaque(Rgb(0x000000)),
            background: DocColor::opaque(Rgb(0xFFFFFF)),
        };
        assert!(super::with_fill_background(&pat, super::ColorMode::Color).is_some(), "K0265 T03: pattern fill keeps its single background");

        // Semi-transparent Fill::Path emits non-overlapping annular rings (outer CW + inner CCW cutout for i > 0)
        // and skips fully transparent bands so pixels are never over-composited.
        let rect = vec![(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)];
        let mut bands = Vec::new();
        crate::gradient::gradient_pieces(&path, &[rect], (100.0, 100.0), 1.0, true, &mut |pieces, color| {
            bands.push((pieces, color));
        });
        assert!(!bands.is_empty(), "semi-transparent path gradient must produce annular bands");
        assert!(
            bands.last().is_some_and(|(pieces, _)| pieces.len() >= 2),
            "semi-transparent path gradient outer ring must punch out inner contour to prevent over-compositing"
        );

        // Donut shape (outer square + inner hole) with semi-transparent Fill::Path keeps net NonZero winding 0 inside the hole.
        let donut = vec![
            vec![(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)],
            vec![(35.0, 35.0), (65.0, 35.0), (65.0, 65.0), (35.0, 65.0)],
        ];
        let signed_area = |p: &[(f32, f32)]| -> f32 {
            p.iter().enumerate().map(|(i, a)| {
                let b = p[(i + 1) % p.len()];
                a.0 * b.1 - b.0 * a.1
            }).sum::<f32>() / 2.0
        };
        let mut donut_bands = Vec::new();
        crate::gradient::gradient_pieces(&path, &donut, (100.0, 100.0), 1.0, true, &mut |pieces, color| {
            donut_bands.push((pieces, color));
        });
        let (outermost, _) = donut_bands.last().expect("donut outermost band");
        let pos_count = outermost.iter().filter(|p| signed_area(p) > 0.0).count();
        let neg_count = outermost.iter().filter(|p| signed_area(p) < 0.0).count();
        assert_eq!(pos_count, neg_count, "donut annular ring must balance positive and negative contours so the center hole stays empty");
    }
}

/// The character `chars[i]` and the emoji selector (U+FE0F) right after it, when there is one.
fn emoji_with_selector(chars: &[char], i: usize) -> Vec<char> {
    let mut v = vec![chars[i]];
    if chars.get(i + 1) == Some(&'\u{fe0f}') {
        v.push('\u{fe0f}');
    }
    v
}

ibis_tls::thread_local! {
    /// Set while the size of a box that fits its text is measured (`Resources::body_extent`): the lines of a worksheet's East Asian typefaces are Excel's on the screen, not the printer's.
    static FIT_LINES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `FIT_LINES` on for the life of the value.
struct FitLines(bool);

impl FitLines {
    fn on() -> Self {
        Self(FIT_LINES.with(|f| f.replace(true)))
    }
}

impl Drop for FitLines {
    fn drop(&mut self) {
        FIT_LINES.with(|f| f.set(self.0));
    }
}
