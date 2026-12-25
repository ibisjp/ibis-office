// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Writing changes to a document (`.docx`) — the document担当's file.
//!
//! The reader (`crate::docx`) gives every paragraph and table an id and
//! records, in a [`SourceMap`], the part and element path it came from, and
//! for each position of a paragraph's runs (a character, a tab, a break, a
//! picture, a field) the `w:r` and the child element that made it.
//!
//! A save compares the paragraphs of the baseline and the current model by
//! id (see `write_changes`). The viewer adds page slides to the model as it
//! lays the document out, so only `flow` is compared, not the slides.

use std::collections::{HashMap, HashSet};

use ibis_doc_model::{
    Block, DropCapLocation, FlowAlign, FlowCell, FlowDocument, FlowParagraph, FlowRow, FlowRunKind, FlowTable, LineHeight, MediaId, ParaFormat,
    PartKind, Presentation, Revision, RevisionKind, Rgb, RunFormat, Shape, ShapeKind, VerticalMerge, VerticalPosition, Link,
};
use ibis_ooxml::{NodeId, Package, XmlDocument};

use super::unsupported;
use crate::Error;

/// Where one position of a paragraph came from. Paths are below the
/// paragraph's `w:p`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AtomSource {
    /// A character, tab, break or picture: made by the child `node` of the
    /// run `run`.
    InRun { run: Vec<u32>, node: Vec<u32> },
    /// A field shown as one position (a page number, a file name): the
    /// elements it takes (its runs, or its `w:fldSimple`).
    Field { nodes: Vec<Vec<u32>> },
}

/// Where a paragraph came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParaSource {
    /// `word/document.xml`, or a header's or footer's part.
    pub part: String,
    /// Element path of the `w:p` in the part.
    pub path: Vec<u32>,
    /// For each position of the paragraph's runs.
    pub atoms: Vec<AtomSource>,
}

/// Where a table came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableSource {
    pub part: String,
    pub path: Vec<u32>,
}

/// Where the things of a document's model came from.
#[derive(Clone, Debug, Default)]
pub struct SourceMap {
    pub paragraphs: HashMap<u32, ParaSource>,
    pub tables: HashMap<u32, TableSource>,
    /// The main part and the path of its `w:body`.
    pub body_part: String,
    pub body_path: Vec<u32>,
    /// The parts of the default header and footer read.
    pub header_part: Option<String>,
    pub footer_part: Option<String>,
    /// The parts of the sections' own headers and footers: by the paragraph
    /// ending the section (0 for the last section) and [`PartKind::index`].
    pub section_parts: HashMap<(u32, usize), String>,
    /// The footnotes' and the endnotes' parts.
    pub note_parts: [Option<String>; 2],
    /// The comments' parts.
    pub comments_part: Option<String>,
    pub comments_extended_part: Option<String>,
    /// Word 2013 and later (`compatibilityMode` 15): `w:tblInd` is to a
    /// table's left edge (the model's [`FlowTable::indent`]); before, to the
    /// first cell's text.
    pub table_indent_to_edge: bool,
    /// Which of the shapes of its `w:pict` (in the order of `vml_shapes_in`, those that are not read too) each shape read from VML is.
    pub vml_elements: HashMap<u64, usize>,
    /// The runs the file has in a paragraph that shows the property its content control is bound to instead (they are older, K0434).
    pub older_words: HashMap<u32, Vec<ibis_doc_model::FlowRun>>,
}

// ----- Comparing the models ---------------------------------------------

/// Whether two documents have the same content (the file name, which the
/// viewer sets, aside).
///
/// Every field of [`FlowDocument`] is named here: compared, or listed as one the file does not hold (a view setting, a cache). A field
/// added to the model does not compile until it is put in one of the two, so a change to it cannot be left out of the saving.
fn same_document(a: &FlowDocument, b: &FlowDocument) -> bool {
    let FlowDocument {
        // Compared: what the file holds.
        page,
        page_revision,
        header,
        footer,
        body,
        header_first,
        footer_first,
        header_even,
        footer_even,
        title_page,
        even_and_odd,
        page_number_format,
        page_chapter,
        restart_numbering,
        linked,
        footnotes,
        endnotes,
        comments,
        track_changes,
        styles,
        watermark,
        genko,
        section_watermarks,
        page_color,
        page_background_hidden,
        properties,
        bound,
        mark_as_final,
        no_line_start,
        no_line_end,
        strict_first_and_last_chars,
        theme_font_lang,
        read_only_recommended,
        update_fields,
        note_separators,
        note_separator_blocks: _,
        // What the .odt writer leaves out of a note read from an .odt; a .docx keeps the paragraph, as Word saves a note of an .odt.
        odt_reader_note_paragraphs: _,
        mail_merge_type,
        mail_merge_field_map,
        lock_tracking,
        doc_variables,
        attached_template,
        link_styles,
        view_mode: _,
        view_mode_explicit: _,
        protection,
        formatting_protection,
        interaction_mode,
        do_not_compress_images,
        default_image_dpi,
        discard_image_editing_data,
        save_frequency,
        embed_true_type_fonts,
        embed_system_fonts,
        save_subset_fonts,
        compatibility_mode,
        use_fe_layout,
        do_not_expand_shift_return,
        shape_groups,
        // Not written by the saving: the viewer's own state, what layout reads, or numbering of the session.
        file_name: _,
        file_size: _,
        default_tab_stop: _,
        id_floor: _,
        paragraph_spacing_preset: _,
        style_set_preset: _,
        show_field_codes: _,
        form_design_mode: _,
        compress_punctuation: _,
        compress_kana: _,
        // Not a .docx setting: the baseline rule of a document read from Ichitaro's files (Word places its own exact lines).
        exact_line_baseline_em: _,
        exact_line_grow_mode: _,
        font_table: _,
        balance_single_double_byte_width: _,
        wp_justification: _,
        ul_trail_space: _,
        adjust_line_height_in_table: _,
        do_not_use_html_paragraph_auto_spacing: _,
        split_pg_break_and_para_mark: _,
        no_tab_hang_ind: _,
        decimal_symbol: _,
        compat_mode: _,
        do_not_shade_form_data: _,
        do_not_display_page_boundaries: _,
        theme_fonts: _,
        inline_group_extents: _,
        floating_group_wrap: _,
        empty_shape_text: _,
    } = a;
    *page == b.page
        && *page_revision == b.page_revision
        && *header == b.header
        && *footer == b.footer
        && *body == b.body
        && *header_first == b.header_first
        && *footer_first == b.footer_first
        && *header_even == b.header_even
        && *footer_even == b.footer_even
        && *title_page == b.title_page
        && *even_and_odd == b.even_and_odd
        && *page_number_format == b.page_number_format
        && *page_chapter == b.page_chapter
        && *restart_numbering == b.restart_numbering
        && *linked == b.linked
        && *footnotes == b.footnotes
        && *endnotes == b.endnotes
        && *comments == b.comments
        && *track_changes == b.track_changes
        && *styles == b.styles
        && *watermark == b.watermark
        && *genko == b.genko
        && *section_watermarks == b.section_watermarks
        && *page_color == b.page_color
        && *page_background_hidden == b.page_background_hidden
        && *properties == b.properties
        && bound.values == b.bound.values
        && *mark_as_final == b.mark_as_final
        && *no_line_start == b.no_line_start
        && *no_line_end == b.no_line_end
        && *strict_first_and_last_chars == b.strict_first_and_last_chars
        && *theme_font_lang == b.theme_font_lang
        && *read_only_recommended == b.read_only_recommended
        && *update_fields == b.update_fields
        && *note_separators == b.note_separators
        && *mail_merge_type == b.mail_merge_type
        && *mail_merge_field_map == b.mail_merge_field_map
        && *lock_tracking == b.lock_tracking
        && *doc_variables == b.doc_variables
        && *attached_template == b.attached_template
        && *link_styles == b.link_styles
        && a.effective_saved_view_mode() == b.effective_saved_view_mode()
        && *protection == b.protection
        && *formatting_protection == b.formatting_protection
        && *interaction_mode == b.interaction_mode
        && *do_not_compress_images == b.do_not_compress_images
        && *default_image_dpi == b.default_image_dpi
        && *discard_image_editing_data == b.discard_image_editing_data
        && *save_frequency == b.save_frequency
        && *embed_true_type_fonts == b.embed_true_type_fonts
        && *embed_system_fonts == b.embed_system_fonts
        && *save_subset_fonts == b.save_subset_fonts
        && *compatibility_mode == b.compatibility_mode
        && *use_fe_layout == b.use_fe_layout
        && *do_not_expand_shift_return == b.do_not_expand_shift_return
        && *shape_groups == b.shape_groups
}

/// A section's settings its `w:sectPr` holds (besides its headers').
#[derive(Clone, Debug, PartialEq)]
struct SectView {
    page: ibis_doc_model::PageSetup,
    restart: bool,
    format: Option<String>,
    chapter: Option<(u32, String)>,
    title_page: bool,
    /// The page setup changed as a tracked change (`w:sectPrChange`, #396 S6).
    revision: Option<ibis_doc_model::PageRevision>,
}

fn last_view(d: &FlowDocument) -> SectView {
    SectView { page: d.page, restart: d.restart_numbering, format: d.page_number_format.clone(), chapter: d.page_chapter.clone(), title_page: d.title_page, revision: d.page_revision.clone() }
}

fn section_view(s: &ibis_doc_model::SectionSetup) -> SectView {
    SectView { page: s.page, restart: s.restart_numbering, format: s.page_number_format.clone(), chapter: s.page_chapter.clone(), title_page: s.title_page, revision: s.page_revision.clone() }
}

/// `cur` with an empty header of each kind the first section has none of, where a watermark or a 原稿用紙 set since `base` is to be drawn in them; the later sections
/// take them over. Word makes all three (every page's, the first page's and the even pages') whether or not the document tells the pages apart, in the paragraph
/// style "header" (measured with the dialog of Word 16.0.20625: scripts/corpus/k0347_word_watermark_win.ps1).
fn with_page_headers(base: &FlowDocument, cur: &FlowDocument) -> Option<FlowDocument> {
    let marked = cur.watermark.is_some() && (base.watermark != cur.watermark || base.section_watermarks != cur.section_watermarks);
    let ruled = cur.genko.is_some() && base.genko != cur.genko;
    if !marked && !ruled {
        return None;
    }
    let first = cur.body.iter().position(|b| matches!(b, Block::Paragraph(p) if p.section.is_some()));
    let has = |kind: PartKind| match first.map(|i| &cur.body[i]) {
        Some(Block::Paragraph(p)) => p.section.as_ref().is_some_and(|s| s.parts[kind.index()].is_some()),
        _ => !cur.linked[kind.index()],
    };
    let missing: Vec<PartKind> = PartKind::ALL.into_iter().filter(|&k| !k.is_footer() && !has(k)).collect();
    // (The 原稿用紙 command makes the header itself: only a document left without any gets them for it.)
    if missing.is_empty() || (!marked && missing.len() < 3) {
        return None;
    }
    let mut doc = cur.clone();
    let style = doc.styles.paragraph_style_named("header").map(str::to_string);
    let from = doc.new_id();
    for (id, kind) in (from..).zip(missing) {
        let mut p = FlowParagraph { id, style: style.clone(), ..FlowParagraph::default() };
        p.resolve(&doc.styles);
        let blocks = vec![Block::Paragraph(p)];
        if let Some(i) = first {
            if let Block::Paragraph(p) = &mut doc.body[i]
                && let Some(section) = &mut p.section
            {
                std::sync::Arc::make_mut(section).parts[kind.index()] = Some(blocks);
            }
            continue;
        }
        doc.linked[kind.index()] = false;
        match kind {
            PartKind::HeaderFirst => doc.header_first = blocks,
            PartKind::HeaderEven => doc.header_even = blocks,
            _ => doc.header = blocks,
        }
    }
    Some(doc)
}

/// The headers and footers sections have of their own: by the paragraph
/// ending the section (0 for the last) and the kind, in order.
fn own_parts(doc: &FlowDocument) -> Vec<((u32, PartKind), &[Block])> {
    let mut out = Vec::new();
    for b in &doc.body {
        if let Block::Paragraph(p) = b
            && let Some(section) = &p.section
        {
            for kind in PartKind::ALL {
                if let Some(content) = &section.parts[kind.index()] {
                    out.push(((p.id, kind), content.as_slice()));
                }
            }
        }
    }
    let last = [&doc.header, &doc.footer, &doc.header_first, &doc.footer_first, &doc.header_even, &doc.footer_even];
    for kind in PartKind::ALL {
        if !doc.linked[kind.index()] {
            out.push(((0, kind), last[kind.index()].as_slice()));
        }
    }
    out
}

/// The prefixes of DrawingML as a new shape's XML writes them (`a:`).
/// Takes `blip`'s effect `name` (the local name of one the writer writes) out and puts `colour`'s element of that name (if it has the effect) in, before the blip's `a:extLst`: the element as
/// the one writer of the effects writes it (`blip_effects`).
fn set_blip_effect(doc: &mut XmlDocument, blip: NodeId, name: &str, colour: &crate::save::blip_effects::PictureColour) {
    if let Some(e) = doc.child(blip, name) {
        doc.detach(e);
    }
    let Some(xml) = crate::save::blip_effects::element(&drawing_prefixes(), colour, name) else { return };
    let wrapped = format!(r#"<x xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{xml}</x>"#);
    let Ok(parsed) = XmlDocument::parse(wrapped.as_bytes()) else { return };
    let Some(element) = parsed.root_element().and_then(|r| parsed.children(r).iter().copied().find(|&n| parsed.is_element(n))) else { return };
    let node = doc.import(&parsed, element);
    let at = doc.children(blip).iter().position(|&n| doc.is_element(n) && doc.local_name(n) == "extLst").unwrap_or_else(|| doc.children(blip).len());
    doc.insert(blip, at, node);
}

fn drawing_prefixes() -> crate::save::pptx_new::Prefixes {
    let dummy = XmlDocument::parse(br#"<a:x xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"/>"#).expect("a dummy element");
    let root = dummy.root_element().expect("the root");
    crate::save::pptx_new::Prefixes::at(&dummy, root)
}

/// The text of a shape that is a text box (or any shape with text).
fn shape_body(shape: &Shape) -> Option<&ibis_doc_model::TextBody> {
    match &shape.kind {
        ShapeKind::Auto(a) => a.text.as_ref(),
        ShapeKind::TextBox(body) => Some(body),
        _ => None,
    }
}

/// The text of a `w:txbxContent`, paragraphs joined by `\n`.
/// What a text body's runs look like, paragraph by paragraph: the text of each run of the same look, with its look (bold, italic,
/// underline, underline kind, size in half points, colour).
type RunLook = (String, bool, bool, bool, ibis_doc_model::Underline, u32, u32, TextEffectsLook);
/// A run's outline, shadow and glow (the `w14:` text effects a text box's run has).
type TextEffectsLook = (Option<(ibis_doc_model::Color, i64)>, Option<ibis_doc_model::Shadow>, Option<(ibis_doc_model::Color, i64)>);
fn text_effects_look(style: &ibis_doc_model::RunStyle) -> TextEffectsLook {
    (style.outline, style.shadow.clone(), style.glow)
}

/// The `w14:` text effects of a run as the XML of a new text box's `w:rPr` (each element declares its namespace).
fn w14_effects_xml(fx: &TextEffectsLook) -> String {
    let ns = format!(r#"xmlns:w14="{W14_NS}""#);
    let colour = |c: &ibis_doc_model::Color| {
        let alpha = if !c.alpha.is_opaque() { format!(r#"<w14:alpha w14:val="{}"/>"#, c.alpha.ooxml()) } else { String::new() };
        format!(r#"<w14:srgbClr w14:val="{:06X}">{alpha}</w14:srgbClr>"#, c.rgb.0 & 0xffffff)
    };
    let mut out = String::new();
    if let Some((c, radius)) = &fx.2 {
        out += &format!(r#"<w14:glow {ns} w14:rad="{radius}">{}</w14:glow>"#, colour(c));
    }
    if let Some(sh) = &fx.1 {
        out += &format!(
            r#"<w14:shadow {ns} w14:blurRad="{}" w14:dist="{}" w14:dir="{}" w14:sx="{}" w14:sy="{}" w14:kx="{}" w14:ky="{}" w14:algn="tl">{}</w14:shadow>"#,
            sh.blur, sh.distance, sh.direction, sh.sx, sh.sy, sh.kx, sh.ky, colour(&sh.color)
        );
    }
    if let Some((c, width)) = &fx.0 {
        out += &format!(r#"<w14:textOutline {ns} w14:w="{width}" w14:cap="flat" w14:cmpd="sng" w14:algn="ctr"><w14:solidFill>{}</w14:solidFill><w14:prstDash w14:val="solid"/><w14:round/></w14:textOutline>"#, colour(c));
    }
    out
}

/// How a box's text looks, of what is written in its runs.
#[derive(Clone, PartialEq)]
struct TextLook {
    bold: bool,
    italic: bool,
    underline: Option<ibis_doc_model::Underline>,
    half_points: u32,
    color: u32,
    scale: Option<u32>,
    upright: ibis_doc_model::TateChuYoko,
    effects: TextEffectsLook,
}

impl TextLook {
    fn of(style: &ibis_doc_model::RunStyle, body: &ibis_doc_model::TextBody) -> Self {
        Self {
            bold: style.bold.unwrap_or(body.style.bold),
            italic: style.italic.unwrap_or(body.style.italic),
            underline: style.underline.then_some(style.underline_kind),
            half_points: (style.font_size.unwrap_or(body.style.font_size) + 25) / 50,
            color: style.color.unwrap_or(body.style.color).0 & 0xffffff,
            scale: style.char_scale.filter(|s| *s != 100),
            upright: style.tate_chu_yoko.unwrap_or_default(),
            effects: text_effects_look(style),
        }
    }
}

/// A character of a box's model: how it looks (`None`: a line's end), and whether the line it ends goes on in its paragraph.
type BodyChar<'a> = (char, Option<(&'a ibis_doc_model::RunStyle, TextLook)>, bool);

/// The characters of [`TextBody::text`](ibis_doc_model::TextBody::text).
fn body_chars(body: &ibis_doc_model::TextBody) -> Vec<BodyChar<'_>> {
    let mut out = Vec::new();
    for (i, p) in body.paragraphs.iter().enumerate() {
        if i > 0 {
            out.push(('\n', None, p.line_break));
        }
        for run in &p.runs {
            let look = TextLook::of(&run.style, body);
            out.extend(run.text.chars().map(|c| (c, Some((&run.style, look.clone())), false)));
        }
    }
    out
}

/// What a character of a box's text is in its file.
#[derive(Clone, Copy, PartialEq)]
enum BoxPlaceAt {
    /// One of a `w:t`.
    Text(NodeId),
    /// A `w:tab`, a `w:br`, a `w:sym`, a `w:noBreakHyphen`.
    Mark(NodeId),
    /// The start of a paragraph after another.
    Paragraph,
    /// What stands for a table's cells and rows.
    Table,
}

struct BoxPlace {
    /// `None`: a symbol, whose character is the reader's.
    c: Option<char>,
    at: BoxPlaceAt,
    /// Its paragraph (of a start: the one that starts).
    p: NodeId,
}

/// What is written in the place of a character.
enum BoxPiece {
    Text(String),
    Tab,
    /// A line's end in the paragraph.
    Line,
    /// The paragraph's end.
    Paragraph,
    /// The mark that is there.
    Same,
}

impl BoxPiece {
    /// What a new character is written as.
    fn new(c: &BodyChar) -> Self {
        match c {
            ('\n', _, true) => Self::Line,
            ('\n', ..) => Self::Paragraph,
            ('\t', ..) => Self::Tab,
            (c, ..) => Self::Text(c.to_string()),
        }
    }
}

/// The characters of a `w:txbxContent` as the reader gives them (`Reader::txbx_paragraphs`): a table is a line for each row. With them the paragraphs that are lines of their own, in their order (none of a
/// table). `None`: it has no paragraph.
fn box_places(doc: &XmlDocument, content: NodeId) -> Option<(Vec<BoxPlace>, Vec<NodeId>)> {
    /// A line: how it begins, its paragraph, and its characters.
    type Line = (BoxPlaceAt, NodeId, Vec<BoxPlace>);
    // limit-ok: the part's element nesting past MAX_ELEMENT_NESTING is refused when the package is read (package.rs)
    fn runs(doc: &XmlDocument, node: NodeId, out: &mut Vec<NodeId>) {
        for c in doc.elements(node) {
            match doc.local_name(c) {
                "r" => out.push(c),
                "hyperlink" | "fldSimple" | "sdt" | "sdtContent" | "ins" | "smartTag" | "customXml" | "moveTo" => runs(doc, c, out),
                _ => {}
            }
        }
    }
    // limit-ok: as above
    fn lines(doc: &XmlDocument, container: NodeId, out: &mut Vec<Line>) {
        for block in doc.elements(container) {
            match doc.local_name(block) {
                "p" => {
                    let p = block;
                    out.push((BoxPlaceAt::Paragraph, p, Vec::new()));
                    let mut all = Vec::new();
                    runs(doc, p, &mut all);
                    for c in all.into_iter().flat_map(|r| doc.elements(r)) {
                        let line = &mut out.last_mut().expect("the paragraph's line").2;
                        match doc.local_name(c) {
                            "t" => line.extend(doc.text(c).chars().map(|ch| BoxPlace { c: Some(ch), at: BoxPlaceAt::Text(c), p })),
                            "tab" => line.push(BoxPlace { c: Some('\t'), at: BoxPlaceAt::Mark(c), p }),
                            "noBreakHyphen" => line.push(BoxPlace { c: Some('-'), at: BoxPlaceAt::Mark(c), p }),
                            "sym" if doc.attr_local(c, "char").and_then(|v| u32::from_str_radix(v, 16).ok()).and_then(char::from_u32).is_some() => line.push(BoxPlace { c: None, at: BoxPlaceAt::Mark(c), p }),
                            "br" if doc.attr_local(c, "type").is_none_or(|t| t == "textWrapping") => out.push((BoxPlaceAt::Mark(c), p, Vec::new())),
                            _ => {}
                        }
                    }
                }
                "tbl" => {
                    for row in doc.children_named(block, "tr") {
                        let mut whole: Option<Line> = None;
                        for (i, cell) in doc.children_named(row, "tc").enumerate() {
                            let mut inside = Vec::new();
                            lines(doc, cell, &mut inside);
                            let Some(p) = inside.first().map(|l| l.1).or(whole.as_ref().map(|w| w.1)) else { continue };
                            let line = whole.get_or_insert((BoxPlaceAt::Table, p, Vec::new()));
                            if i > 0 {
                                line.2.extend([0, 1].map(|_| BoxPlace { c: Some(' '), at: BoxPlaceAt::Table, p }));
                            }
                            line.2.extend(inside.into_iter().flat_map(|l| l.2));
                        }
                        out.extend(whole);
                    }
                }
                "sdt" => {
                    if let Some(content) = doc.child(block, "sdtContent") {
                        lines(doc, content, out);
                    }
                }
                _ => {}
            }
        }
    }
    let mut all = Vec::new();
    lines(doc, content, &mut all);
    all.first()?;
    let own = all.iter().filter(|l| l.0 == BoxPlaceAt::Paragraph).map(|l| l.1).collect();
    let mut out = Vec::new();
    for (i, (begins, p, line)) in all.into_iter().enumerate() {
        if i > 0 {
            out.push(BoxPlace { c: Some('\n'), at: begins, p });
        }
        out.extend(line);
    }
    Some((out, own))
}

/// What the model has of the formatting of a paragraph of a box, whose lines (`Paragraph::line_break`) share it.
#[derive(Clone, PartialEq)]
struct BoxParagraph {
    align: ibis_doc_model::TextAlign,
    right_to_left: bool,
    line: Option<ibis_doc_model::LineSpacing>,
    /// Hundredths of a point.
    before: u32,
    after: u32,
    left: i64,
    first: i64,
    bullet: Option<ibis_doc_model::text::Bullet>,
}

impl BoxParagraph {
    fn of(lines: &[ibis_doc_model::Paragraph], body: &ibis_doc_model::TextBody) -> Self {
        let (first, last) = (&lines[0], &lines[lines.len() - 1]);
        Self {
            align: last.align.unwrap_or(body.style.align),
            right_to_left: last.right_to_left,
            line: first.line_spacing,
            before: first.space_before,
            // (An edit puts it on the last line, `TextBody::unify_lines`; the reader on each.)
            after: lines.iter().map(|l| l.space_after).max().unwrap_or(0),
            left: first.margin_left,
            first: first.indent,
            bullet: first.bullet.clone(),
        }
    }

    /// One with nothing set but how it runs.
    fn plain(&self) -> Self {
        Self { align: self.align, right_to_left: self.right_to_left, line: None, before: 0, after: 0, left: 0, first: 0, bullet: None }
    }
}

/// The paragraphs of a box, and the rows of its tables.
fn box_paragraphs(body: &ibis_doc_model::TextBody) -> (Vec<BoxParagraph>, Vec<BoxParagraph>) {
    let (rows, paragraphs): (Vec<_>, Vec<_>) = body.paragraphs.chunk_by(|_, next| next.line_break).partition(|lines| lines[0].table_row);
    let looks = |list: Vec<&[ibis_doc_model::Paragraph]>| list.into_iter().map(|lines| BoxParagraph::of(lines, body)).collect();
    (looks(paragraphs), looks(rows))
}

/// Where a paragraph of a box goes among the lists of the document.
#[derive(Clone, Copy, PartialEq)]
enum BoxList {
    /// Where the file has it.
    Kept,
    Out,
    In(ibis_doc_model::ListRef),
}

/// The number before in a box, and its list.
type LastNumber = Option<(ibis_doc_model::text::Bullet, ibis_doc_model::ListRef)>;

/// The lists the paragraphs of a box were put in, by their place (whether among the rows of its tables, and the how manieth): the copies of the box in the file (today's and the old one beside it) are in
/// the same lists.
type BoxListsMade = HashMap<(bool, usize), ibis_doc_model::ListRef>;

/// The paragraphs of each row of the tables of a box, a row being one line of the model (`Paragraph::table_row`).
fn box_rows(doc: &XmlDocument, content: NodeId) -> Vec<Vec<NodeId>> {
    // What the node is in, up to the box: nothing of a box in this one.
    let within = |n: NodeId, name: &str| std::iter::successors(doc.parent(n), |&q| doc.parent(q)).take_while(|&q| q != content).any(|q| doc.is_element(q) && doc.local_name(q) == name);
    let named = |top: NodeId, name: &str| doc.descendants(top).into_iter().filter(|&n| doc.is_element(n) && doc.local_name(n) == name && !within(n, "txbxContent")).collect::<Vec<_>>();
    // (A table in a cell is of the row it is in.)
    named(content, "tr").into_iter().filter(|&row| !within(row, "tc")).map(|row| named(row, "p")).collect()
}

/// `w:jc` of an alignment of a box's text, in a paragraph that runs right to left or not.
fn jc_name(align: ibis_doc_model::TextAlign, right_to_left: bool) -> &'static str {
    use ibis_doc_model::TextAlign;
    match align.of_paragraph(right_to_left) {
        TextAlign::Left => "left",
        TextAlign::Center => "center",
        TextAlign::Right => "right",
        TextAlign::Justify => "both",
        TextAlign::Distributed => "distribute",
    }
}

/// Whether a `w:txbxContent` has something its paragraphs written from the text alone would not: a picture, a link, a field, a recorded change, a table, a content control…
fn holds_more_than_text(doc: &XmlDocument, content: NodeId) -> bool {
    // What is in the properties (`w:pPr`, `w:rPr`) is no content of its own.
    let in_properties = |n: NodeId| std::iter::successors(Some(n), |&q| doc.parent(q)).take_while(|&q| q != content).any(|q| matches!(doc.local_name(q), "pPr" | "rPr"));
    doc.descendants(content).into_iter().filter(|&n| n != content && doc.is_element(n)).any(|n| {
        !matches!(doc.local_name(n), "p" | "r" | "t" | "tab" | "br" | "noBreakHyphen" | "softHyphen" | "proofErr" | "lastRenderedPageBreak" | "bookmarkStart" | "bookmarkEnd") && !in_properties(n)
    })
}

fn run_looks(body: &ibis_doc_model::TextBody) -> Vec<Vec<RunLook>> {
    body.paragraphs
        .iter()
        .map(|p| {
            let mut out: Vec<RunLook> = Vec::new();
            for r in p.runs.iter().filter(|r| !r.text.is_empty()) {
                let look = (
                    r.style.bold.unwrap_or(body.style.bold),
                    r.style.italic.unwrap_or(body.style.italic),
                    r.style.underline,
                    r.style.underline_kind,
                    (r.style.font_size.unwrap_or(body.style.font_size) + 25) / 50,
                    r.style.color.unwrap_or(body.style.color).0 & 0xffffff,
                    text_effects_look(&r.style),
                );
                match out.last_mut() {
                    Some(last) if (last.1, last.2, last.3, last.4, last.5, last.6, &last.7) == (look.0, look.1, look.2, look.3, look.4, look.5, &look.6) => last.0.push_str(&r.text),
                    _ => out.push((r.text.clone(), look.0, look.1, look.2, look.3, look.4, look.5, look.6)),
                }
            }
            out
        })
        .collect()
}

/// The `w:pPr` of a paragraph of a new box, in the list `list`. `rtl_by_default`: a paragraph with no style of its own runs right to left in this document; `off`: what
/// such a paragraph says for its lengths to count (`ParaFormat::counts_off`).
fn new_box_ppr_xml(body: &ibis_doc_model::TextBody, para: &ibis_doc_model::Paragraph, list: Option<ibis_doc_model::ListRef>, rtl_by_default: bool, off: &ParaFormat) -> String {
    use ibis_doc_model::LineSpacing;
    use std::fmt::Write as _;
    let align = jc_name(para.align.unwrap_or(body.style.align), para.right_to_left);
    let line = match para.line_spacing {
        Some(LineSpacing::Percent(p)) => format!(r#" w:line="{}" w:lineRule="auto""#, (u64::from(p) * 240 + 50_000) / 100_000),
        Some(LineSpacing::Points(p)) => format!(r#" w:line="{}" w:lineRule="exact""#, (u64::from(p) + 2) / 5),
        None => String::new(),
    };
    let count = |name: &str, n: Option<i32>| n.map_or(String::new(), |n| format!(r#" w:{name}="{n}""#));
    let chars = count("leftChars", off.left_chars) + &count("firstLineChars", off.first_line_chars);
    let lines = count("beforeLines", off.before_lines) + &count("afterLines", off.after_lines);
    let first = if para.indent < 0 { "hanging" } else { "firstLine" };
    let indent = format!(r#"<w:ind w:left="{}" w:{first}="{}"{chars}/>"#, para.margin_left / 635, para.indent.saturating_abs() / 635);
    let mut out = "<w:pPr>".to_string();
    if let Some(at) = list {
        let _ = write!(out, r#"<w:numPr><w:ilvl w:val="{}"/><w:numId w:val="{}"/></w:numPr>"#, at.level, at.num_id);
    }
    if let Some(wrap) = para.word_wrap {
        let _ = write!(out, r#"<w:wordWrap w:val="{}"/>"#, u8::from(wrap));
    }
    if para.right_to_left != rtl_by_default {
        out.push_str(if para.right_to_left { "<w:bidi/>" } else { r#"<w:bidi w:val="0"/>"# });
    }
    let _ = write!(out, r#"<w:spacing w:before="{}" w:after="{}"{lines}{line}/>{indent}<w:jc w:val="{align}"/></w:pPr>"#, para.space_before / 5, para.space_after / 5);
    out
}

/// The paragraphs of a new box; `ppr` gives the `w:pPr` of each by its place.
fn new_shape_paragraphs_xml(body: &ibis_doc_model::TextBody, ppr: &dyn Fn(usize) -> String) -> String {
    use std::fmt::Write as _;
    let underline_xml = |on: bool, kind: ibis_doc_model::Underline| {
        if on {
            format!(r#"<w:u w:val="{}"/>"#, ibis_doc_model::UnderlineStyle::from_drawing_underline(kind).name())
        } else {
            String::new()
        }
    };
    if let Some(xml) = tcy_paragraph_xml(body, &xml_escape, &underline_xml, ppr) {
        return xml;
    }
    let mut out = String::new();
    let mut open = false;
    for (i, para) in body.paragraphs.iter().enumerate() {
        if !open || !para.line_break {
            if open {
                out.push_str("</w:p>");
            }
            open = true;
            out.push_str("<w:p>");
            out.push_str(&ppr(i));
        } else {
            out.push_str("<w:r><w:br/></w:r>");
        }
        for run in &para.runs {
            let style = &run.style;
            let half = (style.font_size.unwrap_or(body.style.font_size).saturating_add(25) / 50).max(2);
            let bold = if style.bold.unwrap_or(body.style.bold) { "<w:b/><w:bCs/>" } else { "" };
            let italic = if style.italic.unwrap_or(body.style.italic) { "<w:i/><w:iCs/>" } else { "" };
            let underline = underline_xml(style.underline, style.underline_kind);
            // Word's automatic colour is none in the file (K0409: a black written there stays black on a dark fill).
            let color = if body.color_is_automatic(style) { String::new() } else { format!(r#"<w:color w:val="{:06X}"/>"#, style.color.unwrap_or(body.style.color).0 & 0xff_ffff) };
            let (font, other) = if style.font.is_some() { (&style.font, &style.fallback_font) } else { (&body.style.font, &body.style.fallback_font) };
            let fonts = font.as_deref().map_or_else(String::new, |font| {
                // `font` is the typeface of the script of the run's text, the other one's is `fallback_font` (K0399: a Latin text was written in its East Asian typeface).
                let (latin, east) = crate::save::pptx_new::typefaces(Some(font), other.as_deref(), &run.text);
                let (latin, east) = (xml_escape(latin.as_deref().unwrap_or(font)), xml_escape(east.as_deref().unwrap_or(font)));
                format!(r#"<w:rFonts w:ascii="{latin}" w:hAnsi="{latin}" w:eastAsia="{east}"/>"#)
            });
            let lang = style.lang.as_ref().map_or_else(String::new, |lang| format!(r#"<w:lang w:eastAsia="{}"/>"#, xml_escape(lang)));
            let spacing = if style.spacing != 0 {
                format!(r#"<w:spacing w:val="{}"/>"#, style.spacing / 5)
            } else { String::new() };
            let scale = style.char_scale.map_or_else(String::new, |s| format!(r#"<w:w w:val="{s}"/>"#));
            let effects = w14_effects_xml(&text_effects_look(style));
            let _ = write!(out, r#"<w:r><w:rPr>{fonts}{bold}{italic}{color}{spacing}{scale}<w:sz w:val="{half}"/><w:szCs w:val="{half}"/>{underline}{lang}{effects}</w:rPr>"#);
            for (i, line) in run.text.split('\n').enumerate() {
                if i != 0 { out.push_str("<w:br/>"); }
                for (j, text) in line.split('\t').enumerate() {
                    if j != 0 { out.push_str("<w:tab/>"); }
                    if !text.is_empty() {
                        let _ = write!(out, r#"<w:t xml:space="preserve">{}</w:t>"#, xml_escape(text));
                    }
                }
            }
            out.push_str("</w:r>");
        }
    }
    if open { out.push_str("</w:p>"); }
    if out.is_empty() { out.push_str("<w:p/>"); }
    out
}

/// Which characters of a text body are 縦中横 (and how), paragraph by paragraph: (the run's text, its `TateChuYoko`).
fn tcy_marks(body: &ibis_doc_model::TextBody) -> Vec<Vec<(String, ibis_doc_model::TateChuYoko)>> {
    body.paragraphs
        .iter()
        .map(|p| p.runs.iter().filter(|r| !r.text.is_empty()).map(|r| (r.text.clone(), r.style.tate_chu_yoko.unwrap_or_default())).collect())
        .collect()
}

/// The paragraphs of a new text box when some of its text is 縦中横 (`w:eastAsianLayout`, after the size in CT_RPr's order), run by run.
fn tcy_paragraph_xml(body: &ibis_doc_model::TextBody, esc: &dyn Fn(&str) -> String, u_xml: &dyn Fn(bool, ibis_doc_model::Underline) -> String, ppr: &dyn Fn(usize) -> String) -> Option<String> {
    use ibis_doc_model::TateChuYoko;
    let on = |r: &ibis_doc_model::Run| matches!(r.style.tate_chu_yoko, Some(TateChuYoko::Fit | TateChuYoko::Grow));
    if !body.paragraphs.iter().flat_map(|p| &p.runs).any(on) {
        return None;
    }
    Some(
        body.paragraphs
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let runs: String = p
                    .runs
                    .iter()
                    .filter(|r| !r.text.is_empty())
                    .map(|r| {
                        let half = (r.style.font_size.unwrap_or(body.style.font_size) + 25) / 50;
                        let color = r.style.color.unwrap_or(body.style.color).0 & 0xffffff;
                        let scale = r.style.char_scale.filter(|s| *s != 100).map(|s| format!("<w:w w:val=\"{s}\"/>")).unwrap_or_default();
                        let layout = match r.style.tate_chu_yoko {
                            Some(TateChuYoko::Fit) => r#"<w:eastAsianLayout w:vert="1" w:vertCompress="1"/>"#,
                            Some(TateChuYoko::Grow) => r#"<w:eastAsianLayout w:vert="1"/>"#,
                            _ => "",
                        };
                        let rpr = format!(
                            "{}{}{}{}{scale}<w:sz w:val=\"{half}\"/><w:szCs w:val=\"{half}\"/>{layout}",
                            if r.style.bold.unwrap_or(body.style.bold) { "<w:b/><w:bCs/>" } else { "" },
                            if r.style.italic.unwrap_or(body.style.italic) { "<w:i/><w:iCs/>" } else { "" },
                            u_xml(r.style.underline, r.style.underline_kind),
                            if color != ibis_doc_model::TextStyle::default().color.0 & 0xffffff { format!("<w:color w:val=\"{color:06X}\"/>") } else { String::new() },
                        );
                        format!(r#"<w:r><w:rPr>{rpr}</w:rPr><w:t xml:space="preserve">{}</w:t></w:r>"#, esc(&r.text))
                    })
                    .collect();
                format!("<w:p>{}{runs}</w:p>", ppr(i))
            })
            .collect(),
    )
}

fn txbx_text(doc: &XmlDocument, content: NodeId) -> String {
    doc.children_named(content, "p")
        .map(|p| doc.descendants(p).into_iter().filter(|&n| doc.is_element(n) && doc.local_name(n) == "t").map(|n| doc.text(n)).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// One position of a paragraph, compared by what it is.
#[derive(Clone, Debug, PartialEq, Eq)]
enum AtomKey {
    Char(char),
    Tab,
    PositionalTab(ibis_doc_model::TabAlign, bool, bool),
    LineBreak(ibis_doc_model::BreakClear),
    PageBreak,
    ColumnBreak,
    Picture(MediaId, i64, i64, ibis_doc_model::PictureLook),
    Shape(Box<Shape>),
    PageNumber(bool),
    FileName(String, bool),
    PageRef(String, String, bool),
    Field(String, String, bool),
    Ruby(String, String, u32, u32, ibis_doc_model::RubyAlign, Option<ibis_doc_model::RubyFonts>),
    NoteRef(bool, u32),
    NoteMark,
    CommentStart(u32),
    CommentEnd(u32),
    CommentRef(u32),
    CheckBox(bool, char, char, Option<Box<ibis_doc_model::ControlInfo>>),
    DropDownList(Vec<(String, String)>, usize, bool, Option<Box<ibis_doc_model::ControlInfo>>),
    DatePicker(String, String, String, Option<Box<ibis_doc_model::ControlInfo>>),
    RichText(String, bool, Option<Box<ibis_doc_model::ControlInfo>>),
    Math(ibis_doc_model::math::Math, bool, Option<Box<ibis_doc_model::MathOle>>),
    PlainText(String, bool, Option<Box<ibis_doc_model::ControlInfo>>),
    PictureControl(MediaId, i64, i64, ibis_doc_model::PictureLook, bool, Option<Box<ibis_doc_model::ControlInfo>>),
    BuildingBlockGallery(String, String, String, bool, Option<Box<ibis_doc_model::ControlInfo>>),
    RepeatingSection(String, Vec<String>, usize, bool, Option<Box<ibis_doc_model::ControlInfo>>),
    Group(String, bool, Option<Box<ibis_doc_model::ControlInfo>>),
    FormField(ibis_doc_model::FormFieldData),
}

/// The positions of a paragraph: what each is, its run's formatting and
/// the link it is part of.
type Atom<'a> = (AtomKey, &'a RunFormat, &'a Option<String>, &'a Option<Link>, &'a Option<Revision>);

/// What a content control says of itself; `None`: `key` is no content control.
fn control_of(key: &AtomKey) -> Option<&Option<Box<ibis_doc_model::ControlInfo>>> {
    match key {
        AtomKey::CheckBox(.., c)
        | AtomKey::DropDownList(.., c)
        | AtomKey::DatePicker(.., c)
        | AtomKey::RichText(.., c)
        | AtomKey::PlainText(.., c)
        | AtomKey::PictureControl(.., c)
        | AtomKey::BuildingBlockGallery(.., c)
        | AtomKey::RepeatingSection(.., c)
        | AtomKey::Group(.., c) => Some(c),
        _ => None,
    }
}

/// How many positions the save tells apart in `p` (what the reader keeps a source node for each of).
pub(crate) fn atom_count(p: &FlowParagraph) -> usize {
    atoms(p).len()
}

fn atoms(p: &FlowParagraph) -> Vec<Atom<'_>> {
    let mut out = Vec::new();
    for run in &p.runs {
        let f = (&run.format, &run.char_style, &run.link, &run.revision);
        match &run.kind {
            FlowRunKind::Text(t) => out.extend(t.chars().map(|c| (AtomKey::Char(c), f.0, f.1, f.2, f.3))),
            FlowRunKind::Tab => out.push((AtomKey::Tab, f.0, f.1, f.2, f.3)),
            FlowRunKind::PositionalTab { align, relative_to_margin, leader } => out.push((AtomKey::PositionalTab(*align, *relative_to_margin, *leader), f.0, f.1, f.2, f.3)),
            FlowRunKind::LineBreak => out.push((AtomKey::LineBreak(ibis_doc_model::BreakClear::None), f.0, f.1, f.2, f.3)),
            FlowRunKind::ClearBreak(clear) => out.push((AtomKey::LineBreak(*clear), f.0, f.1, f.2, f.3)),
            FlowRunKind::PageBreak => out.push((AtomKey::PageBreak, f.0, f.1, f.2, f.3)),
            FlowRunKind::ColumnBreak => out.push((AtomKey::ColumnBreak, f.0, f.1, f.2, f.3)),
            FlowRunKind::Picture { media, size, look } => out.push((AtomKey::Picture(*media, size.width, size.height, look.clone()), f.0, f.1, f.2, f.3)),
            FlowRunKind::PictureControl { media, size, look, placeholder } => out.push((AtomKey::PictureControl(*media, size.width, size.height, look.clone(), *placeholder, run.control.clone()), f.0, f.1, f.2, f.3)),
            FlowRunKind::BuildingBlockGallery { gallery, category, text, placeholder } => out.push((AtomKey::BuildingBlockGallery(gallery.clone(), category.clone(), text.clone(), *placeholder, run.control.clone()), f.0, f.1, f.2, f.3)),
            FlowRunKind::RepeatingSection { section_title, items, selected, do_not_allow_insert_delete } => out.push((AtomKey::RepeatingSection(section_title.clone(), items.clone(), *selected, *do_not_allow_insert_delete, run.control.clone()), f.0, f.1, f.2, f.3)),
            FlowRunKind::Group { text, placeholder } => out.push((AtomKey::Group(text.clone(), *placeholder, run.control.clone()), f.0, f.1, f.2, f.3)),
            FlowRunKind::FormField(ff) => out.push((AtomKey::FormField(ff.clone()), f.0, f.1, f.2, f.3)),
            FlowRunKind::Shape(s) => out.push((AtomKey::Shape(s.clone()), f.0, f.1, f.2, f.3)),
            FlowRunKind::PageNumber => out.push((AtomKey::PageNumber(run.field_locked), f.0, f.1, f.2, f.3)),
            FlowRunKind::FileName(t) => out.push((AtomKey::FileName(t.clone(), run.field_locked), f.0, f.1, f.2, f.3)),
            FlowRunKind::Field { instruction, shown } => out.push((AtomKey::Field(instruction.clone(), shown.clone(), run.field_locked), f.0, f.1, f.2, f.3)),
            FlowRunKind::PageRef { bookmark, shown } => out.push((AtomKey::PageRef(bookmark.clone(), shown.clone(), run.field_locked), f.0, f.1, f.2, f.3)),
            FlowRunKind::NoteRef { endnote, id } => out.push((AtomKey::NoteRef(*endnote, *id), f.0, f.1, f.2, f.3)),
            // Only in a separator's paragraphs, which are written by their kind (`write_note_separator`).
            FlowRunKind::NoteSeparatorLine { .. } => {}
            FlowRunKind::NoteMark => out.push((AtomKey::NoteMark, f.0, f.1, f.2, f.3)),
            FlowRunKind::Ruby { base, text, size, raise, align, font } => out.push((AtomKey::Ruby(base.clone(), text.clone(), *size, *raise, *align, font.clone()), f.0, f.1, f.2, f.3)),
            FlowRunKind::CommentStart(id) => out.push((AtomKey::CommentStart(*id), f.0, f.1, f.2, f.3)),
            FlowRunKind::CommentEnd(id) => out.push((AtomKey::CommentEnd(*id), f.0, f.1, f.2, f.3)),
            FlowRunKind::CommentRef(id) => out.push((AtomKey::CommentRef(*id), f.0, f.1, f.2, f.3)),
            FlowRunKind::CheckBox { checked, checked_char, unchecked_char } => out.push((AtomKey::CheckBox(*checked, *checked_char, *unchecked_char, run.control.clone()), f.0, f.1, f.2, f.3)),
            FlowRunKind::DropDownList { items, selected, combo } => out.push((AtomKey::DropDownList(items.clone(), *selected, *combo, run.control.clone()), f.0, f.1, f.2, f.3)),
            FlowRunKind::DatePicker { full_date, date_format, text } => out.push((AtomKey::DatePicker(full_date.clone(), date_format.clone(), text.clone(), run.control.clone()), f.0, f.1, f.2, f.3)),
            FlowRunKind::RichText { text, placeholder } => out.push((AtomKey::RichText(text.clone(), *placeholder, run.control.clone()), f.0, f.1, f.2, f.3)),
            FlowRunKind::Math { math, display, ole } => out.push((AtomKey::Math(math.clone(), *display, ole.clone()), f.0, f.1, f.2, f.3)),
            FlowRunKind::PlainText { text, placeholder } => out.push((AtomKey::PlainText(text.clone(), *placeholder, run.control.clone()), f.0, f.1, f.2, f.3)),
        }
    }
    out
}

/// The change whose element is around the text's run (`w:ins`, `w:del`, a move): the insertion, for text both inserted and deleted.
fn scope_change(r: &Option<Revision>) -> Option<Revision> {
    let r = r.as_ref()?;
    r.insertion().or_else(|| r.deletion()).map(|r| Revision::new(r.kind.clone(), &r.author, &r.date))
}

/// The deletion inside an insertion (`w:del` in `w:ins`, K0345).
fn nested_change(r: &Option<Revision>) -> Option<Revision> {
    let r = r.as_ref()?;
    r.insertion()?;
    r.deletion().map(|r| Revision::new(r.kind.clone(), &r.author, &r.date))
}

fn deletion_of(r: &Option<Revision>) -> Option<Revision> {
    r.as_ref()?.deletion().map(|r| Revision::new(r.kind.clone(), &r.author, &r.date))
}

const SCOPES: [&str; 4] = ["ins", "del", "moveFrom", "moveTo"];

/// For each item of `new`, the item of `old` it is kept from (a longest
/// common subsequence; beyond a size, only the common start and end).
fn matching<T: PartialEq>(old: &[T], new: &[T]) -> Vec<Option<usize>> {
    // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
    let mut out = vec![None; new.len()];
    let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    for (i, slot) in out.iter_mut().enumerate().take(prefix) {
        *slot = Some(i);
    }
    let max_suffix = old.len().min(new.len()) - prefix;
    let suffix = old.iter().rev().zip(new.iter().rev()).take(max_suffix).take_while(|(a, b)| a == b).count();
    for k in 0..suffix {
        out[new.len() - 1 - k] = Some(old.len() - 1 - k);
    }
    let a = &old[prefix..old.len() - suffix];
    let b = &new[prefix..new.len() - suffix];
    if a.is_empty() || b.is_empty() || a.len() * b.len() > 4_000_000 {
        return out;
    }
    // lengths[i][j]: the longest common subsequence of a[i..] and b[j..].
    let w = b.len() + 1;
    // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
    let mut lengths = vec![0u32; (a.len() + 1) * w];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            lengths[i * w + j] = if a[i] == b[j] { lengths[(i + 1) * w + j + 1] + 1 } else { lengths[(i + 1) * w + j].max(lengths[i * w + j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            out[prefix + j] = Some(prefix + i);
            i += 1;
            j += 1;
        } else if lengths[(i + 1) * w + j] >= lengths[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

// ----- Writing -----------------------------------------------------------


/// Every paragraph and table of a list of blocks, cells' too, by id.
// limit-ok: walks the document model, whose tables nest at most `MAX_TABLE_NESTING` (readers and commands keep to it)
fn index_blocks<'a>(blocks: &'a [Block], out: &mut HashMap<u32, &'a Block>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                out.insert(p.id, b);
            }
            Block::Table(t) => {
                out.insert(t.id, b);
                for row in &t.rows {
                    for cell in &row.cells {
                        index_blocks(&cell.blocks, out);
                    }
                }
            }
        }
    }
}

fn block_id(b: &Block) -> u32 {
    match b {
        Block::Paragraph(p) => p.id,
        Block::Table(t) => t.id,
    }
}

/// Write theme colors, fonts, and effects to the document's theme part (`word/theme/theme1.xml`).
fn write_theme(package: &mut Package, main: &str, colors: &[(String, ibis_doc_model::Rgb)], fonts: Option<&ibis_doc_model::ThemeFonts>, effects: Option<&str>, script: &str) -> Result<(), Error> {
    let mut parts = Vec::new();
    if let Ok(rels) = package.relationships(main) {
        for rel in rels.into_iter().filter(|r| !r.external && (r.kind == crate::package::REL_THEME || r.kind.ends_with("/theme"))) {
            if let Some(target) = rel.target_part(main) {
                if package.contains(&target) && !parts.contains(&target) {
                    parts.push(target);
                }
            }
        }
    }
    if parts.is_empty() && package.contains("word/theme/theme1.xml") {
        parts.push("word/theme/theme1.xml".to_string());
    }
    for part in parts {
        let doc = package.xml_mut(&part)?;
        super::pptx_theme::write_theme_elements(doc, colors, fonts, script);
        if let Some(effects) = effects {
            let _ = super::pptx_theme::write_theme_effects(doc, effects);
        }
    }
    Ok(())
}

pub(crate) fn write_changes(package: &mut Package, map: &SourceMap, baseline: &Presentation, current: &Presentation, new_charts: &HashMap<ibis_doc_model::ShapeId, super::NewChartEntry>, chart_data: &super::pptx_chart_data::ChartDataEdits) -> Result<(), Error> {
    // The tree the paths of `map` were read from: each setting once (#451).
    package.set_xml_reader(crate::docx_repeats::once);
    let (base, cur) = match (&baseline.flow, &current.flow) {
        (Some(a), Some(b)) => (a, b),
        (None, None) => return Ok(()),
        _ => return Err(unsupported("文書の変更")),
    };
    let theme_changed = baseline.theme_colors != current.theme_colors
        || baseline.theme_fonts != current.theme_fonts
        || baseline.theme_effects != current.theme_effects;
    if theme_changed {
        // The East Asian font is the one of the document's East Asian theme font language, else the UI's (`Theme::fonts`, GitHub #491).
        let script = cur.theme_font_lang.as_ref().and_then(|l| l.east_asia.as_deref()).and_then(crate::theme::east_asian_script).unwrap_or_else(crate::ui_east_asian_script);
        write_theme(package, &map.body_part, &current.theme_colors, current.theme_fonts.as_ref(), current.theme_effects.as_deref(), script)?;
    }
    if baseline.cmyk != current.cmyk {
        write_cmyk_setting(package, map, &current.cmyk)?;
    }
    // The zoom of the window (GitHub issue #237: the file keeps it, as Word's does).
    if baseline.view_zoom != current.view_zoom && (current.view_zoom.is_some() || baseline.view_zoom.is_some()) {
        write_zoom(package, map, current.view_zoom)?;
    }
    let rethemed_base;
    let base = if baseline.theme_colors != current.theme_colors || baseline.theme_fonts != current.theme_fonts {
        let mut cloned = (**base).clone();
        if baseline.theme_colors != current.theme_colors {
            cloned.retheme(&current.theme_colors);
        }
        if baseline.theme_fonts != current.theme_fonts {
            cloned.retheme_fonts(current.theme_fonts.as_ref());
        }
        rethemed_base = std::sync::Arc::new(cloned);
        &rethemed_base
    } else {
        base
    };
    if std::sync::Arc::ptr_eq(base, cur) || same_document(base, cur) {
        // (Unchanged, a file of ibisOffice 0.8.12 is still written in Word's form of 「常に読み取り専用で開く」: #460, `write_read_only_recommended`.)
        if cur.read_only_recommended && has_old_read_only_recommended(package, map)? {
            write_read_only_recommended(package, map, true)?;
        }
        return Ok(());
    }
    if base.styles != cur.styles {
        let without = |s: &ibis_doc_model::FlowStyles| ibis_doc_model::FlowStyles { numbering: Default::default(), styles: Default::default(), defaults_run: Default::default(), ..s.clone() };
        if without(&base.styles) != without(&cur.styles) {
            return Err(unsupported("文書の既定の書式の変更"));
        }
        if base.styles.styles != cur.styles.styles || base.styles.defaults_run != cur.styles.defaults_run {
            write_styles(package, map, &base.styles, &cur.styles)?;
        }
        if base.styles.numbering != cur.styles.numbering {
            write_numbering(package, map, &base.styles.numbering, &cur.styles.numbering, current)?;
        }
    }
    if base.properties != cur.properties || base.mark_as_final != cur.mark_as_final {
        write_core_properties(package, &cur.properties)?;
        // (The part has more than these two: it is written again for them only.)
        if (&base.properties.company, &base.properties.manager) != (&cur.properties.company, &cur.properties.manager) {
            write_app_properties(package, &cur.properties)?;
        }
        write_custom_properties(package, &cur.properties.custom, cur.mark_as_final)?;
    }
    for (was, now) in base.bound.values.iter().zip(&cur.bound.values).filter(|(was, now)| was != now) {
        if package.contains(&now.part) {
            crate::data_binding::set_text(package.xml_mut(&now.part)?, &was.xpath, &was.prefixes, &now.text);
        }
    }
    // A paragraph that shows its control's property is as it was read: the words the file has, where the edits are measured from.
    let (base_as_filed, cur_as_filed);
    let (base, cur) = if map.older_words.is_empty() {
        (base, cur)
    } else {
        let (mut b, mut c) = ((**base).clone(), (**cur).clone());
        let mut shown = HashMap::new();
        ibis_doc_model::bound_controls::change_paragraphs(&mut b, &mut |p| {
            if let Some(runs) = map.older_words.get(&p.id) {
                shown.insert(p.id, std::mem::replace(&mut p.runs, runs.clone()));
                p.resolve(&base.styles);
            }
        });
        ibis_doc_model::bound_controls::change_paragraphs(&mut c, &mut |p| {
            if shown.get(&p.id) == Some(&p.runs) {
                p.runs = map.older_words[&p.id].clone();
                p.resolve(&cur.styles);
            }
        });
        (base_as_filed, cur_as_filed) = (std::sync::Arc::new(b), std::sync::Arc::new(c));
        (&base_as_filed, &cur_as_filed)
    };
    // Word draws the watermark and the 原稿用紙 in the headers: a document without them gets them (K0347).
    let with_headers;
    let cur = match with_page_headers(base, cur) {
        Some(doc) => {
            with_headers = std::sync::Arc::new(doc);
            &with_headers
        }
        None => cur,
    };
    let box_lists = std::cell::RefCell::new(cur.styles.numbering.clone());
    let old_owns = own_parts(base);
    let new_owns = own_parts(cur);
    let mut old_blocks = HashMap::new();
    index_blocks(&base.body, &mut old_blocks);
    for (_, blocks) in &old_owns {
        index_blocks(blocks, &mut old_blocks);
    }
    let mut new_blocks = HashMap::new();
    index_blocks(&cur.body, &mut new_blocks);
    for (_, blocks) in &new_owns {
        index_blocks(blocks, &mut new_blocks);
    }
    // Pictures of the file, to copy one pasted elsewhere: every place of each, in the order they were read (a map's own order is another every time, and so was the
    // file saved, where a picture is in it twice).
    let mut pictures: PicturePlaces = HashMap::new();
    let mut in_order: Vec<(u32, &Block)> = old_blocks.iter().map(|(&id, &block)| (id, block)).collect();
    in_order.sort_by_key(|(id, _)| *id);
    for (id, block) in in_order {
        if let Block::Paragraph(p) = block {
            for (i, (key, _, _, _, _)) in atoms(p).into_iter().enumerate() {
                match key {
                    AtomKey::Picture(media, ..) | AtomKey::PictureControl(media, ..) => {
                        pictures.entry(media).or_default().push((id, i));
                    }
                    AtomKey::Shape(shape) => {
                        if let ShapeKind::Picture(pic) = &shape.kind {
                            pictures.entry(pic.media).or_default().push((id, i));
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    // The part each header and footer is in: the one its paragraphs were
    // read from, else a new one.
    let part_of_blocks = |blocks: &[Block]| -> Option<String> {
        blocks.iter().find_map(|b| match b {
            Block::Paragraph(p) => map.paragraphs.get(&p.id).map(|s| s.part.clone()),
            Block::Table(t) => map.tables.get(&t.id).map(|s| s.part.clone()),
        })
        .filter(|p| *p != map.body_part)
    };
    let mut old_by_part: HashMap<String, &[Block]> = HashMap::new();
    for ((section, kind), blocks) in &old_owns {
        if let Some(part) = map.section_parts.get(&(*section, kind.index())).cloned().or_else(|| part_of_blocks(blocks)) {
            old_by_part.insert(part, blocks);
        }
    }
    let mut part_of: HashMap<(u32, PartKind), String> = HashMap::new();
    let mut created: HashSet<String> = HashSet::new();
    let mut used: HashSet<String> = HashSet::new();
    for ((section, kind), blocks) in &new_owns {
        let part = match part_of_blocks(blocks).filter(|p| old_by_part.contains_key(p) && !used.contains(p)) {
            Some(part) => part,
            None => {
                let part = new_part(package, map, kind.is_footer())?;
                created.insert(part.clone());
                part
            }
        };
        used.insert(part.clone());
        part_of.insert((*section, *kind), part);
    }
    let body_rels = package.relationships(&map.body_part)?;
    let rid_of = |part: &str| -> Option<String> { body_rels.iter().find(|r| !r.external && r.target_part(&map.body_part).as_deref() == Some(part)).map(|r| r.id.clone()) };
    // Each section's references, in order: its own parts' relationships,
    // or none (the previous section's).
    let mut wanted: Vec<(u32, [Option<String>; 6])> = Vec::new();
    for id in ibis_doc_model::flow_command::section_paragraphs(cur).into_iter().chain([0]) {
        let refs: [Option<String>; 6] = std::array::from_fn(|k| part_of.get(&(id, PartKind::ALL[k])).and_then(|p| rid_of(p)));
        wanted.push((id, refs));
    }

    let mut lists: Vec<(String, &[Block], &[Block], bool)> = vec![(map.body_part.clone(), base.body.as_slice(), cur.body.as_slice(), false)];
    for (key, blocks) in &new_owns {
        let part = &part_of[key];
        let old: &[Block] = old_by_part.get(part).copied().unwrap_or(&[]);
        lists.push((part.clone(), old, blocks, created.contains(part)));
    }
    let sections_changed = last_view(base) != last_view(cur) || base.linked != cur.linked || base.even_and_odd != cur.even_and_odd || !created.is_empty();
    let shape_groups_changed = base.shape_groups != cur.shape_groups;
    for (part, old, new, fresh) in lists {
        let body = part == map.body_part;
        if old == new && !(body && (sections_changed || shape_groups_changed)) {
            continue;
        }
        // Pictures new to this part: their media parts and relationships.
        let mut in_old = std::collections::BTreeSet::new();
        pictures_in(old, &mut in_old);
        let mut in_new = std::collections::BTreeSet::new();
        pictures_in(new, &mut in_new);
        let mut added: HashMap<MediaId, String> = HashMap::new();
        let mut svg_media: HashSet<MediaId> = HashSet::new();
        for media in in_new.difference(&in_old) {
            if pictures.get(media).is_some_and(|places| places.iter().any(|(para, _)| map.paragraphs.get(para).is_some_and(|s| s.part == part))) {
                continue; // a copy of a picture of this part: its element is copied
            }
            let m = current.media.iter().chain(&baseline.media).find(|m| m.id == *media).ok_or_else(|| unsupported("元の無い画像"))?;
            let rid = add_media(package, &part, m)?;
            if m.format == ibis_doc_model::MediaFormat::Svg {
                svg_media.insert(*media);
            }
            added.insert(*media, rid);
        }
        // The pictures that fill the shapes that are written anew (one put in from another file, or of a SmartArt graphic made shapes: its drawing part has a relationship
        // of its own to the picture). Those that turn out not to be named are taken out again below.
        let changed: HashSet<ibis_doc_model::ShapeId> = {
            let (mut was, mut now) = (Vec::new(), Vec::new());
            shapes_in(old, &mut was);
            shapes_in(new, &mut now);
            let was: HashMap<_, _> = was.into_iter().map(|s| (s.id, s)).collect();
            let now: HashMap<_, _> = now.into_iter().map(|s| (s.id, s)).collect();
            let mut changed: HashSet<_> = now.iter().filter(|(id, s)| was.get(*id) != Some(*s)).map(|(id, _)| *id).chain(was.keys().filter(|id| !now.contains_key(*id)).copied()).collect();
            for ids in base.shape_groups.iter().chain(&cur.shape_groups).map(|g| g.leaf_shape_ids()) {
                if ids.iter().any(|id| changed.contains(id)) {
                    changed.extend(ids);
                }
            }
            changed
        };
        let mut fills = std::collections::BTreeSet::new();
        let mut filled = Vec::new();
        shapes_in(new, &mut filled);
        for shape in filled.iter().filter(|s| changed.contains(&s.id)) {
            if let ShapeKind::Auto(auto) = &shape.kind {
                match &auto.fill {
                    ibis_doc_model::Fill::Image(media) | ibis_doc_model::Fill::TileImage { media, .. } => fills.insert(*media),
                    ibis_doc_model::Fill::Blip(blip) => fills.insert(blip.media),
                    _ => false,
                };
            }
        }
        let mut fill_rels: HashMap<MediaId, String> = HashMap::new();
        for media in fills {
            let m = current.media.iter().chain(&baseline.media).find(|m| m.id == media).ok_or_else(|| unsupported("元の無い画像"))?;
            if m.format == ibis_doc_model::MediaFormat::Svg {
                svg_media.insert(media);
            }
            fill_rels.insert(media, add_media(package, &part, m)?);
        }
        super::pptx_new::set_svg_media(svg_media.clone());
        super::pptx_new::set_media_rels(fill_rels.clone());
        // The links' addresses: the part's relationship to each (made for
        // an address it has none to).
        let mut urls = std::collections::BTreeSet::new();
        links_in(new, &mut urls);
        let mut link_rels: HashMap<String, String> = HashMap::new();
        if !urls.is_empty() {
            let rels = package.relationships(&part)?;
            for url in urls {
                let rid = match rels.iter().find(|r| r.external && crate::package::rel_kind_eq(&r.kind, HYPERLINK_REL) && r.target == url) {
                    Some(r) => r.id.clone(),
                    None => package.add_relationship(&part, HYPERLINK_REL, &url, true)?,
                };
                link_rels.insert(url, rid);
            }
        }
        let mut subdoc_targets = std::collections::BTreeSet::new();
        subdocs_in(new, &mut subdoc_targets);
        if !subdoc_targets.is_empty() {
            let rels = package.relationships(&part)?;
            for target in subdoc_targets {
                let rid = match rels.iter().find(|r| r.external && crate::package::rel_kind_eq(&r.kind, SUBDOC_REL) && r.target == target) {
                    Some(r) => r.id.clone(),
                    None => package.add_relationship(&part, SUBDOC_REL, &target, true)?,
                };
                link_rels.insert(format!("subdoc:{target}"), rid);
            }
        }
        // New charts (挿入 > グラフ): their parts from the template, then the changes made to them since.
        let mut old_charts = Vec::new();
        charts_in(old, &mut old_charts);
        let mut new_chart_shapes = Vec::new();
        charts_in(new, &mut new_chart_shapes);
        let mut chart_rels: HashMap<u64, String> = HashMap::new();
        for (id, after) in new_chart_shapes.iter().filter(|(id, _)| !old_charts.iter().any(|(o, _)| o == id)) {
            let entry = new_charts.get(id).ok_or_else(|| unsupported("グラフの複製・貼り付け"))?;
            if let Some(foreign) = &entry.foreign {
                // A chart of another file (GitHub issue #367): its part copied from there, with the changes made to the copy since.
                let chart_part = super::pptx_foreign::foreign_chart_part(package, foreign, "word")?;
                if foreign.chart != **after {
                    super::pptx_shapes::write_chart_changes(package, &chart_part, &foreign.chart, after, None)?;
                }
                let rel = package.add_relationship(&part, super::pptx_new_chart::REL_CHART, &super::pptx::relative(&part, &chart_part), false)?;
                chart_rels.insert(id.0, rel);
                continue;
            }
            if let Some(original) = entry.copy_of {
                // A copy of a chart of this document (K0252): copy its chart part (and owned style/colors/workbook parts).
                let src_part = existing_chart_part(package, map, old, original).map_err(|_| unsupported("グラフの複製・貼り付け"))?;
                let kind = package
                    .relationships(&part)?
                    .into_iter()
                    .find(|r| !r.external && r.target_part(&part).as_deref() == Some(src_part.as_str()))
                    .map(|r| r.kind)
                    .unwrap_or_else(|| super::pptx_new_chart::REL_CHART.to_string());
                let chart_part = super::pptx::copy_owned_part(package, &src_part)?;
                if let Some((_, before)) = old_charts.iter().find(|(o, _)| *o == original)
                    && before != after
                {
                    super::pptx_shapes::write_chart_changes(package, &chart_part, before, after, None)?;
                }
                let rel = package.add_relationship(&part, &kind, &super::pptx::relative(&part, &chart_part), false)?;
                chart_rels.insert(id.0, rel);
                continue;
            }
            let (rel, chart_part) = super::pptx_new_chart::add_chart_part_at(package, &part, entry.kind, "word/charts/chart1.xml", "word/embeddings/Microsoft_Excel_Worksheet1.xlsx")?;
            if let Some(template) = &entry.template {
                super::pptx_shapes::write_chart_changes(package, &chart_part, template, after, super::pptx_chart_data::matching(chart_data, *id, after))?;
            }
            chart_rels.insert(id.0, rel);
        }
        // The file's own charts, changed (データの編集, a look or a kind changed): their chart part and workbook.
        for (id, after) in &new_chart_shapes {
            if let Some((_, before)) = old_charts.iter().find(|(o, _)| o == id) && before != after {
                let chart_part = existing_chart_part(package, map, old, *id)?;
                super::pptx_shapes::write_chart_changes(package, &chart_part, before, after, super::pptx_chart_data::matching(chart_data, *id, after))?;
            }
        }
        NEW_CHART_RELS.with(|r| *r.borrow_mut() = chart_rels);
        let pristine = package.xml(&part)?;
        let ole_updates = {
            let doc = package.xml_mut(&part)?;
            let root = doc.root_element();
            let mut writer = Writer { doc, pristine: &pristine, map, part: &part, old_blocks: &old_blocks, new_blocks: &new_blocks, pictures: &pictures, nodes: HashMap::new(), added: &added, svg_media: &svg_media, empty_parent: if fresh { root } else { None }, link_rels: &link_rels, written: HashMap::new(), shape_nodes: HashMap::new(), shape_olds: HashMap::new(), shape_ranks: HashMap::new(), changed_picts: HashMap::new(), picture_twins: HashMap::new(), math_ole_twins: HashMap::new(), gone_controls: None, moved_controls: HashMap::new(), ole_edits: Vec::new(), ole_error: None, old_shape_groups: &base.shape_groups, new_shape_groups: &cur.shape_groups, ids: ParaIds::default(), rtl_by_default: cur.styles.paragraph_base(None, None).0.bidi == Some(true), styles: &cur.styles, box_lists: &box_lists };
            writer.resolve_nodes();
            writer.list(old, new)?;
            if body {
                writer.sections(base, cur, &wanted)?;
            }
            writer.take_ole_updates()?
        };
        apply_ole_math_updates(package, &part, ole_updates)?;
        super::pptx_new::set_media_rels(Default::default());
        super::pptx_new::set_svg_media(Default::default());
        if !fill_rels.is_empty() {
            let named: HashSet<String> = {
                let doc = package.xml(&part)?;
                let blips = doc.root_element().map(|root| doc.descendants(root)).unwrap_or_default().into_iter().filter(|&n| doc.is_element(n) && doc.local_name(n) == "blip");
                blips.flat_map(|n| doc.attributes(n).iter().map(|a| a.value.to_string()).collect::<Vec<_>>()).collect()
            };
            for rid in fill_rels.values().filter(|rid| !named.contains(*rid)) {
                let target = package.relationships(&part)?.iter().find(|r| r.id == *rid).and_then(|r| r.target_part(&part));
                package.remove_relationship(&part, rid)?;
                if let Some(target) = target {
                    package.remove_override(&target)?;
                    package.remove(&target);
                }
            }
        }
    }
    if base.watermark != cur.watermark || base.section_watermarks != cur.section_watermarks {
        let mut parts: Vec<&String> = part_of.iter().filter(|((_, k), _)| !k.is_footer()).map(|(_, p)| p).collect();
        parts.sort();
        parts.dedup();
        let page = &cur.page;
        let pt = |e: i64| e as f32 / 12_700.0;
        let area = (pt(page.size.width - page.left - page.right - page.gutter), pt(page.size.height - page.top - page.bottom));
        for (i, part) in parts.into_iter().enumerate() {
            write_watermark(package, part, cur.watermark.as_ref(), area, i)?;
        }
    }
    // The drawing follows the text area, so it is written again when the page moved.
    let text_area = |p: &ibis_doc_model::PageSetup| (p.left, p.right, p.top, p.bottom, p.gutter, p.gutter_at_top, p.size, p.direction);
    if base.genko != cur.genko || (cur.genko.is_some() && text_area(&base.page) != text_area(&cur.page)) {
        let mut parts: Vec<&String> = part_of.iter().filter(|((_, k), _)| !k.is_footer()).map(|(_, p)| p).collect();
        parts.sort();
        parts.dedup();
        for (i, part) in parts.into_iter().enumerate() {
            write_genko(package, part, cur.genko.as_ref(), &cur.page, i)?;
        }
    }
    if base.even_and_odd != cur.even_and_odd {
        write_setting(package, map, "evenAndOddHeaders", cur.even_and_odd)?;
    }
    if base.track_changes != cur.track_changes {
        write_setting(package, map, "trackRevisions", cur.track_changes)?;
    }
    if base.protection != cur.protection || base.lock_tracking != cur.lock_tracking || base.formatting_protection != cur.formatting_protection {
        write_document_protection(package, map, cur.protection, cur.formatting_protection)?;
        if cur.protection == ibis_doc_model::DocumentProtection::TrackedChanges && !cur.track_changes {
            write_setting(package, map, "trackRevisions", true)?;
        }
    }
    if base.page.multiple_pages != cur.page.multiple_pages
        || base.page.mirror_margins != cur.page.mirror_margins
        || base.page.book_fold_sheets != cur.page.book_fold_sheets
    {
        use ibis_doc_model::MultiplePages;
        let mp = if cur.page.multiple_pages != base.page.multiple_pages {
            cur.page.multiple_pages
        } else if cur.page.mirror_margins {
            MultiplePages::MirrorMargins
        } else {
            MultiplePages::Normal
        };
        write_setting(package, map, "mirrorMargins", mp == MultiplePages::MirrorMargins)?;
        write_setting(package, map, "bookFoldPrinting", mp == MultiplePages::BookFold)?;
        write_setting(package, map, "bookFoldRevPrinting", mp == MultiplePages::ReverseBookFold)?;
        write_setting(package, map, "printTwoOnOne", mp == MultiplePages::TwoOnOne)?;
        let sheets = cur.page.book_fold_sheets.filter(|_| mp.is_book_fold());
        write_setting_decimal(package, map, "bookFoldPrintingSheets", sheets)?;
    }
    if base.page.gutter_at_top != cur.page.gutter_at_top {
        write_setting(package, map, "gutterAtTop", cur.page.gutter_at_top)?;
    }
    // (A file of ibisOffice 0.8.12 has it as `w:readOnlyRecommended`, which Word does not read: it is written again in Word's form.)
    if base.read_only_recommended != cur.read_only_recommended || (cur.read_only_recommended && has_old_read_only_recommended(package, map)?) {
        write_read_only_recommended(package, map, cur.read_only_recommended)?;
    }
    if base.update_fields != cur.update_fields {
        write_setting(package, map, "updateFields", cur.update_fields)?;
    }
    for (i, endnote) in [false, true].into_iter().enumerate() {
        if base.note_separators[i] != cur.note_separators[i] {
            write_note_separator(package, map, endnote, cur.note_separators[i])?;
        }
    }
    if base.mail_merge_type != cur.mail_merge_type {
        write_mail_merge_type(package, map, cur.mail_merge_type.as_deref())?;
    }
    if base.mail_merge_field_map != cur.mail_merge_field_map {
        write_mail_merge_field_map(package, map, &cur.mail_merge_field_map)?;
    }
    if base.strict_first_and_last_chars != cur.strict_first_and_last_chars {
        write_setting(package, map, "strictFirstAndLastChars", cur.strict_first_and_last_chars)?;
    }
    if base.theme_font_lang != cur.theme_font_lang {
        write_theme_font_lang(package, map, &cur.theme_font_lang)?;
    }
    if base.no_line_start != cur.no_line_start {
        write_kinsoku_setting(package, map, "noLineBreaksBefore", cur.no_line_start.as_deref())?;
    }
    if base.no_line_end != cur.no_line_end {
        write_kinsoku_setting(package, map, "noLineBreaksAfter", cur.no_line_end.as_deref())?;
    }
    if base.effective_saved_view_mode() != cur.effective_saved_view_mode() {
        write_view_setting(package, map, cur.effective_saved_view_mode())?;
    }
    if base.doc_variables != cur.doc_variables {
        write_doc_variables(package, map, &cur.doc_variables)?;
    }
    // A page colour set in the session takes the place of a `w:background` the settings did not show (`SetPageColor` clears `page_background_hidden`).
    if base.page_color != cur.page_color || base.page_background_hidden != cur.page_background_hidden {
        write_page_color(package, map, cur.page_color)?;
    }
    if base.do_not_compress_images != cur.do_not_compress_images {
        write_setting(package, map, "doNotAutoCompressPictures", cur.do_not_compress_images)?;
    }
    if base.default_image_dpi != cur.default_image_dpi || base.discard_image_editing_data != cur.discard_image_editing_data {
        write_image_quality_settings(package, map, cur.default_image_dpi, cur.discard_image_editing_data)?;
    }
    if base.save_frequency != cur.save_frequency {
        write_save_frequency(package, map, cur.save_frequency)?;
    }
    if base.embed_true_type_fonts != cur.embed_true_type_fonts {
        write_setting(package, map, "embedTrueTypeFonts", cur.embed_true_type_fonts)?;
    }
    if base.embed_system_fonts != cur.embed_system_fonts {
        write_setting(package, map, "embedSystemFonts", cur.embed_system_fonts)?;
    }
    if base.save_subset_fonts != cur.save_subset_fonts {
        write_setting(package, map, "saveSubsetFonts", cur.save_subset_fonts)?;
    }
    if base.compatibility_mode != cur.compatibility_mode || base.use_fe_layout != cur.use_fe_layout || base.do_not_expand_shift_return != cur.do_not_expand_shift_return {
        write_compatibility(package, map, cur.compatibility_mode, cur.use_fe_layout, cur.do_not_expand_shift_return)?;
    }
    if base.attached_template != cur.attached_template {
        write_attached_template(package, map, cur.attached_template.as_deref())?;
    }
    if base.link_styles != cur.link_styles {
        write_setting(package, map, "linkStyles", cur.link_styles)?;
    }
    // The footnotes and endnotes.
    for (i, (old, new)) in [(&base.footnotes, &cur.footnotes), (&base.endnotes, &cur.endnotes)].into_iter().enumerate() {
        if old == new {
            continue;
        }
        let endnote = i == 1;
        let part = match &map.note_parts[i] {
            Some(p) => p.clone(),
            None => new_notes_part(package, map, endnote)?,
        };
        let mut old_notes = HashMap::new();
        for n in old {
            index_blocks(&n.blocks, &mut old_notes);
        }
        let mut new_notes = HashMap::new();
        for n in new {
            index_blocks(&n.blocks, &mut new_notes);
        }
        let added = HashMap::new();
        let svg_media = HashSet::new();
        let mut urls = std::collections::BTreeSet::new();
        for note in new { links_in(&note.blocks, &mut urls); }
        let mut link_rels = HashMap::new();
        if !urls.is_empty() {
            let rels = package.relationships(&part)?;
            for url in urls {
                let rid = match rels.iter().find(|r| r.external && crate::package::rel_kind_eq(&r.kind, HYPERLINK_REL) && r.target == url) {
                    Some(r) => r.id.clone(),
                    None => package.add_relationship(&part, HYPERLINK_REL, &url, true)?,
                };
                link_rels.insert(url, rid);
            }
        }
        let pristine = package.xml(&part)?;
        let ole_updates = {
            let doc = package.xml_mut(&part)?;
            let root = doc.root_element().ok_or_else(|| unsupported("空の脚注のパーツ"))?;
            let element = if endnote { "endnote" } else { "footnote" };
            let mut writer = Writer { doc, pristine: &pristine, map, part: &part, old_blocks: &old_notes, new_blocks: &new_notes, pictures: &pictures, nodes: HashMap::new(), added: &added, svg_media: &svg_media, empty_parent: None, link_rels: &link_rels, written: HashMap::new(), shape_nodes: HashMap::new(), shape_olds: HashMap::new(), shape_ranks: HashMap::new(), changed_picts: HashMap::new(), picture_twins: HashMap::new(), math_ole_twins: HashMap::new(), gone_controls: None, moved_controls: HashMap::new(), ole_edits: Vec::new(), ole_error: None, old_shape_groups: &base.shape_groups, new_shape_groups: &cur.shape_groups, ids: ParaIds::default(), rtl_by_default: cur.styles.paragraph_base(None, None).0.bidi == Some(true), styles: &cur.styles, box_lists: &box_lists };
            writer.resolve_nodes();
            let find = |w: &Writer, id: u32| {
                w.doc.elements(root).find(|&e| {
                    w.doc.namespace(e) == Some(W_NS)
                        && w.doc.local_name(e) == element
                        && word_attr_name(w.doc, e, "id").and_then(|a| w.doc.attr(e, a)) == Some(id.to_string().as_str())
                })
            };
            for note in old {
                if !new.iter().any(|n| n.id == note.id)
                    && let Some(e) = find(&writer, note.id)
                {
                    writer.doc.detach(e);
                }
            }
            for note in new {
                let was = old.iter().find(|n| n.id == note.id);
                if was == Some(note) {
                    continue;
                }
                let e = match find(&writer, note.id) {
                    Some(e) if was.is_some() => e,
                    _ => {
                        let e = writer.doc.append_element(root, &format!("w:{element}"));
                        writer.doc.set_attr(e, "w:id", &note.id.to_string());
                        e
                    }
                };
                writer.empty_parent = Some(e);
                writer.list(was.map_or(&[][..], |w| w.blocks.as_slice()), &note.blocks)?;
            }
            writer.take_ole_updates()?
        };
        apply_ole_math_updates(package, &part, ole_updates)?;
    }
    if base.comments != cur.comments {
        write_comments(package, map, &base.comments, &cur.comments, &pictures, &cur.styles, &box_lists)?;
    }
    let box_lists = box_lists.into_inner();
    if box_lists != cur.styles.numbering {
        write_numbering(package, map, &cur.styles.numbering, &box_lists, current)?;
    }
    Ok(())
}

const W14_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const MC_NS: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const W15_NS: &str = "http://schemas.microsoft.com/office/word/2012/wordml";

/// The comments (`comments.xml`, made if missing) and which answers which
/// and which are resolved (`commentsExtended.xml`, written again).
fn write_comments(package: &mut Package, map: &SourceMap, old: &[ibis_doc_model::Comment], new: &[ibis_doc_model::Comment], pictures: &PicturePlaces, styles: &ibis_doc_model::FlowStyles, box_lists: &std::cell::RefCell<ibis_doc_model::Numbering>) -> Result<(), Error> {
    let dir = map.body_part.rsplit_once('/').map_or("", |(d, _)| d);
    let in_dir = |name: &str| if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") };
    let part = match &map.comments_part {
        Some(p) => p.clone(),
        None => {
            let part = in_dir("comments.xml");
            let mut doc = XmlDocument::new_with_declaration();
            let root = doc.append_element(XmlDocument::ROOT, "w:comments");
            doc.set_attr(root, "xmlns:w", W_NS);
            doc.set_attr(root, "xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships");
            doc.set_attr(root, "xmlns:w14", W14_NS);
            package.set_xml(&part, doc);
            package.set_override(&part, "application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml")?;
            package.add_relationship(&map.body_part, "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments", "comments.xml", false)?;
            part
        }
    };
    let mut old_blocks = HashMap::new();
    for c in old {
        index_blocks(&c.blocks, &mut old_blocks);
    }
    let mut new_blocks = HashMap::new();
    for c in new {
        index_blocks(&c.blocks, &mut new_blocks);
    }
    let mut effective: HashMap<u32, String> = HashMap::new();
    let comment_ole_updates = {
        let added = HashMap::new();
        let svg_media = HashSet::new();
        let link_rels = HashMap::new();
        let pristine = package.xml(&part)?;
        let doc = package.xml_mut(&part)?;
        let root = doc.root_element().ok_or_else(|| unsupported("空の comments.xml"))?;
        if doc.lookup_prefix(root, W14_NS).is_none() {
            doc.set_attr(root, "xmlns:w14", W14_NS);
        }
        let w14 = doc.lookup_prefix(root, W14_NS).unwrap_or_else(|| "w14".into());
        let mut writer = Writer { doc, pristine: &pristine, map, part: &part, old_blocks: &old_blocks, new_blocks: &new_blocks, pictures, nodes: HashMap::new(), added: &added, svg_media: &svg_media, empty_parent: None, link_rels: &link_rels, written: HashMap::new(), shape_nodes: HashMap::new(), shape_olds: HashMap::new(), shape_ranks: HashMap::new(), changed_picts: HashMap::new(), picture_twins: HashMap::new(), math_ole_twins: HashMap::new(), gone_controls: None, moved_controls: HashMap::new(), ole_edits: Vec::new(), ole_error: None, old_shape_groups: &[], new_shape_groups: &[], ids: ParaIds::default(), rtl_by_default: false, styles, box_lists };
        writer.resolve_nodes();
        let find = |w: &Writer, id: u32| w.doc.elements(root).find(|&e| w.doc.local_name(e) == "comment" && w.doc.attr_local(e, "id") == Some(id.to_string().as_str()));
        for c in old {
            if !new.iter().any(|n| n.id == c.id)
                && let Some(e) = find(&writer, c.id)
            {
                writer.doc.detach(e);
            }
        }
        for c in new {
            let was = old.iter().find(|o| o.id == c.id);
            if was == Some(c) {
                continue;
            }
            let e = match find(&writer, c.id) {
                Some(e) if was.is_some() => e,
                _ => {
                    let e = writer.doc.append_element(root, "w:comment");
                    writer.doc.set_attr(e, "w:id", &c.id.to_string());
                    writer.doc.set_attr(e, "w:author", &c.author);
                    writer.doc.set_attr(e, "w:date", &c.date);
                    writer.doc.set_attr(e, "w:initials", &c.initials);
                    e
                }
            };
            writer.empty_parent = Some(e);
            writer.list(was.map_or(&[][..], |w| w.blocks.as_slice()), &c.blocks)?;
            // Its last paragraph's id, which commentsExtended.xml names.
            // The id must be on that paragraph and nowhere else in the comments part: a comment's paragraph split in two leaves
            // the id on the first one, so the new last paragraph's own id is what commentsExtended.xml gets.
            if let Some(id) = &c.para_id
                && let Some(last) = writer.doc.elements(e).filter(|&n| writer.doc.local_name(n) == "p").last()
                && writer.doc.attr_local(last, "paraId") != Some(id.as_str())
            {
                let taken = writer.doc.descendants(root).into_iter().any(|n| n != last && writer.doc.is_element(n) && writer.doc.local_name(n) == "p" && writer.doc.attr_local(n, "paraId") == Some(id.as_str()));
                if !taken {
                    writer.doc.set_attr(last, &format!("{w14}:paraId"), id);
                } else if let Some(own) = writer.doc.attr_local(last, "paraId").map(str::to_string) {
                    effective.insert(c.id, own);
                } else {
                    let fresh = format!("{:08X}", writer.fresh_para_id());
                    writer.doc.set_attr(last, &format!("{w14}:paraId"), &fresh);
                    effective.insert(c.id, fresh);
                }
            }
        }
        writer.take_ole_updates()?
    };
    apply_ole_math_updates(package, &part, comment_ole_updates)?;
    // commentsExtended.xml, from the comments now.
    let ext = |cs: &[ibis_doc_model::Comment], eff: &HashMap<u32, String>| -> Vec<(Option<String>, Option<String>, bool)> {
        let para = |c: &ibis_doc_model::Comment| eff.get(&c.id).cloned().or_else(|| c.para_id.clone());
        cs.iter().map(|c| (para(c), c.parent.and_then(|p| cs.iter().find(|x| x.id == p)).and_then(para), c.done)).collect()
    };
    if ext(old, &HashMap::new()) != ext(new, &effective) {
        let part = match &map.comments_extended_part {
            Some(p) => p.clone(),
            None => {
                let part = in_dir("commentsExtended.xml");
                package.set_override(&part, "application/vnd.openxmlformats-officedocument.wordprocessingml.commentsExtended+xml")?;
                package.add_relationship(&map.body_part, "http://schemas.microsoft.com/office/2011/relationships/commentsExtended", "commentsExtended.xml", false)?;
                part
            }
        };
        let mut doc = XmlDocument::new_with_declaration();
        let root = doc.append_element(XmlDocument::ROOT, "w15:commentsEx");
        doc.set_attr(root, "xmlns:w15", W15_NS);
        for (para, parent, done) in ext(new, &effective) {
            let Some(para) = para else { continue };
            let e = doc.append_element(root, "w15:commentEx");
            doc.set_attr(e, "w15:paraId", &para);
            if let Some(p) = parent {
                doc.set_attr(e, "w15:paraIdParent", &p);
            }
            doc.set_attr(e, "w15:done", if done { "1" } else { "0" });
        }
        package.set_xml(&part, doc);
    }
    Ok(())
}

/// A new footnotes (endnotes) part with Word's separators, its content
/// type, the body's relationship to it, and the settings' reference to the
/// separators.
fn new_notes_part(package: &mut Package, map: &SourceMap, endnote: bool) -> Result<String, Error> {
    let (kind, element) = if endnote { ("endnotes", "endnote") } else { ("footnotes", "footnote") };
    let dir = map.body_part.rsplit_once('/').map_or("", |(d, _)| d);
    let part = if dir.is_empty() { format!("{kind}.xml") } else { format!("{dir}/{kind}.xml") };
    let mut doc = XmlDocument::new_with_declaration();
    let root = doc.append_element(XmlDocument::ROOT, &format!("w:{kind}"));
    doc.set_attr(root, "xmlns:w", W_NS);
    doc.set_attr(root, "xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships");
    for (id, kind_attr, mark) in [("-1", "separator", "separator"), ("0", "continuationSeparator", "continuationSeparator")] {
        let e = doc.append_element(root, &format!("w:{element}"));
        doc.set_attr(e, "w:type", kind_attr);
        doc.set_attr(e, "w:id", id);
        let p = doc.append_element(e, "w:p");
        let ppr = doc.append_element(p, "w:pPr");
        let sp = doc.append_element(ppr, "w:spacing");
        doc.set_attr(sp, "w:after", "0");
        doc.set_attr(sp, "w:line", "240");
        doc.set_attr(sp, "w:lineRule", "auto");
        let r = doc.append_element(p, "w:r");
        doc.append_element(r, &format!("w:{mark}"));
    }
    package.set_xml(&part, doc);
    package.set_override(&part, &format!("application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml"))?;
    package.add_relationship(&map.body_part, &format!("http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}"), &format!("{kind}.xml"), false)?;
    name_separators(package, map, endnote, &["-1", "0"])?;
    Ok(part)
}

/// Name the separators of the ids `ids` in `settings.xml` (`w:footnotePr/w:footnote`, `w:endnotePr/w:endnote`): Word uses no other ones.
fn name_separators(package: &mut Package, map: &SourceMap, endnote: bool, ids: &[&str]) -> Result<(), Error> {
    const SETTINGS_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings";
    let (element, pr_name) = if endnote { ("endnote", "endnotePr") } else { ("footnote", "footnotePr") };
    let main = map.body_part.clone();
    let Some(settings) = package.relationships(&main)?.into_iter().find(|r| crate::package::rel_kind_eq(&r.kind, SETTINGS_REL) && !r.external).and_then(|r| r.target_part(&main)) else { return Ok(()) };
    let doc = package.xml_mut(&settings)?;
    let Some(root) = doc.root_element() else { return Ok(()) };
    let found = doc.elements(root).find(|&c| doc.local_name(c) == pr_name);
    let pr = match found {
        Some(pr) => pr,
        None => {
            const AFTER: &[&str] = &["endnotePr", "compat", "docVars", "rsids", "mathPr", "attachedSchema", "themeFontLang", "clrSchemeMapping", "doNotIncludeSubdocsInStats", "doNotAutoCompressPictures", "forceUpgrade", "captions", "readModeInkLockDown", "smartTagType", "schemaLibrary", "shapeDefaults", "doNotEmbedSmartTags", "decimalSymbol", "listSeparator"];
            let after: &[&str] = if endnote { &AFTER[1..] } else { AFTER };
            let before = doc.elements(root).find(|&c| after.contains(&doc.local_name(c)));
            let pr = doc.append_element(root, &format!("w:{pr_name}"));
            if let Some(b) = before {
                doc.detach(pr);
                doc.insert_before(b, pr);
            }
            pr
        }
    };
    for id in ids {
        if !doc.elements(pr).any(|c| doc.local_name(c) == element && doc.attr(c, "w:id").is_some_and(|had| had.trim() == *id)) {
            let e = doc.append_element(pr, &format!("w:{element}"));
            doc.set_attr(e, "w:id", id);
        }
    }
    Ok(())
}

/// A new header or footer part (empty, its paragraphs written later), with
/// its content type and the body's relationship to it.
fn new_part(package: &mut Package, map: &SourceMap, footer: bool) -> Result<String, Error> {
    let (kind, root_name) = if footer { ("footer", "w:ftr") } else { ("header", "w:hdr") };
    let dir = map.body_part.rsplit_once('/').map_or("", |(d, _)| d);
    let prefix = if dir.is_empty() { String::new() } else { format!("{dir}/") };
    let n = (1..).find(|n| !package.contains(&format!("{prefix}{kind}{n}.xml"))).expect("a free name");
    let file = format!("{kind}{n}.xml");
    let part = format!("{prefix}{file}");
    let mut doc = XmlDocument::new_with_declaration();
    let root = doc.append_element(XmlDocument::ROOT, root_name);
    doc.set_attr(root, "xmlns:w", W_NS);
    doc.set_attr(root, "xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships");
    package.set_xml(&part, doc);
    package.set_override(&part, &format!("application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml"))?;
    package.add_relationship(&map.body_part, &format!("http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}"), &file, false)?;
    Ok(part)
}

/// The file's CMYK mode (ibisOffice's own) in `settings.xml`: `ibis:cmyk`, ignorable for Word (`save/pptx_cmyk.rs`).
fn write_cmyk_setting(package: &mut Package, map: &SourceMap, mode: &ibis_doc_model::CmykMode) -> Result<(), Error> {
    let main = map.body_part.clone();
    let part = settings_part(package, &main)?;
    let doc = package.xml_mut(&part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空の settings.xml"))?;
    super::pptx_cmyk::write_cmyk_in_settings(doc, root, mode);
    Ok(())
}

/// Set an on/off setting of `settings.xml` (`w:evenAndOddHeaders`).
/// 「常に読み取り専用で開く」 (#460) where Word writes and reads it: `<w:writeProtection w:recommended="1"/>` (ECMA-376 Part 1, 17.15.1.93; measured with
/// `Document.ReadOnlyRecommended`, Microsoft 365, 2026-12-19: Word does not read `w:readOnlyRecommended`, the form ibisOffice 0.8.12 wrote, which goes).
/// Off, the attribute goes, and `w:writeProtection` with it when it holds nothing else: a password to modify (its hash) stays. (Word asks for a password
/// to modify for a `w:writeProtection` with no hash, `w:recommended="0"` too: the element is not left empty.)
/// Whether the settings have ibisOffice 0.8.12's `w:readOnlyRecommended` (read as the setting, written in Word's form: `write_read_only_recommended`).
fn has_old_read_only_recommended(package: &mut Package, map: &SourceMap) -> Result<bool, Error> {
    let main = map.body_part.clone();
    let part = settings_part(package, &main)?;
    Ok(package.read(&part).is_ok_and(|bytes| bytes.windows(b":readOnlyRecommended".len()).any(|w| w == b":readOnlyRecommended")))
}

fn write_read_only_recommended(package: &mut Package, map: &SourceMap, on: bool) -> Result<(), Error> {
    let main = map.body_part.clone();
    let part = settings_part(package, &main)?;
    let doc = package.xml_mut(&part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空の settings.xml"))?;
    let old = doc.elements(root).find(|&c| doc.local_name(c) == "readOnlyRecommended");
    if let Some(old) = old {
        doc.detach(old);
    }
    let existing = doc.elements(root).find(|&c| doc.local_name(c) == "writeProtection");
    match existing {
        Some(e) if on => doc.set_attr(e, "w:recommended", "1"),
        Some(e) => {
            doc.remove_attr(e, "w:recommended");
            if doc.attributes(e).is_empty() {
                doc.detach(e);
            }
        }
        None if on => {
            // The first of CT_Settings.
            let e = doc.append_element(root, "w:writeProtection");
            doc.detach(e);
            doc.set_attr(e, "w:recommended", "1");
            doc.insert(root, 0, e);
        }
        None => {}
    }
    Ok(())
}

fn write_setting(package: &mut Package, map: &SourceMap, name: &str, on: bool) -> Result<(), Error> {
    let main = map.body_part.clone();
    let part = settings_part(package, &main)?;
    let doc = package.xml_mut(&part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空の settings.xml"))?;
    // In CT_Settings, evenAndOddHeaders comes after these.
    const BEFORE: &[&str] = &[
        "writeProtection", "readOnlyRecommended", "view", "zoom", "removePersonalInformation", "removeDateAndTime", "doNotDisplayPageBoundaries", "displayBackgroundShape", "printPostScriptOverText", "printFractionalCharacterWidth", "printFormsData", "embedTrueTypeFonts", "embedSystemFonts", "saveSubsetFonts", "saveFormsData", "saveFrequency", "mirrorMargins", "alignBordersAndEdges", "bordersDoNotSurroundHeader", "bordersDoNotSurroundFooter", "gutterAtTop", "hideSpellingErrors", "hideGrammaticalErrors", "activeWritingStyle", "proofState", "formsDesign", "attachedTemplate", "linkStyles", "stylePaneFormatFilter", "stylePaneSortMethod", "documentType", "mailMerge", "revisionView", "trackRevisions", "doNotTrackMoves", "doNotTrackFormatting", "documentProtection", "autoFormatOverride", "styleLockTheme", "styleLockQFSet", "defaultTabStop", "autoHyphenation", "consecutiveHyphenLimit", "hyphenationZone", "doNotHyphenateCaps", "showEnvelope", "summaryLength", "clickAndTypeStyle", "defaultTableStyle", "evenAndOddHeaders", "bookFoldRevPrinting", "bookFoldPrinting", "bookFoldPrintingSheets", "drawingGridHorizontalSpacing", "drawingGridVerticalSpacing", "displayHorizontalDrawingGridEvery", "displayVerticalDrawingGridEvery", "doNotUseMarginsForDrawingGridOrigin", "drawingGridHorizontalOrigin", "drawingGridVerticalOrigin", "doNotShadeFormData", "noPunctuationKerning", "characterSpacingControl", "printTwoOnOne", "strictFirstAndLastChars", "noLineBreaksAfter", "noLineBreaksBefore", "saveThroughXslt", "showXMLTags", "alwaysShowPlaceholderText", "doNotAutoCompressPictures", "updateFields",
        "footnotePr", "endnotePr", "compat", "docVars", "rsids", "mathPr", "attachedSchema", "themeFontLang", "clrSchemeMapping", "doNotIncludeSubdocsInStats",
    ];
    // What comes before the setting in CT_Settings.
    let before: &[&str] = match BEFORE.iter().position(|n| *n == name) {
        Some(i) => &BEFORE[..i],
        None => BEFORE,
    };
    let existing = doc.elements(root).find(|&c| doc.local_name(c) == name);
    match (existing, on) {
        (Some(e), false) => doc.detach(e),
        (Some(e), true) => doc.remove_attr(e, "w:val"),
        (None, true) => {
            let e = doc.append_element(root, &format!("w:{name}"));
            doc.detach(e);
            let after = doc.elements(root).filter(|&c| before.contains(&doc.local_name(c))).last();
            match after {
                Some(a) => doc.insert_after(a, e),
                None => doc.insert(root, 0, e),
            }
        }
        (None, false) => {}
    }
    Ok(())
}

/// Set the zoom of `settings.xml`: `w:zoom` with `w:percent` (the element is among the first of the settings, after `w:view`).
fn write_zoom(package: &mut Package, map: &SourceMap, percent: Option<u16>) -> Result<(), Error> {
    let main = map.body_part.clone();
    let part = settings_part(package, &main)?;
    let doc = package.xml_mut(&part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空の settings.xml"))?;
    let existing = doc.elements(root).find(|&c| doc.local_name(c) == "zoom");
    // A zoom the user put the window at is `w:percent` (and no `w:val`); the window fitted again is `w:val="bestFit"` (the percent stays).
    let set = |doc: &mut ibis_ooxml::XmlDocument, e| match percent {
        Some(p) => {
            doc.set_attr(e, "w:percent", &p.to_string());
            doc.remove_attr(e, "w:val");
        }
        None => {
            doc.set_attr(e, "w:val", "bestFit");
            if doc.attr(e, "w:percent").is_none() {
                doc.set_attr(e, "w:percent", "100");
            }
        }
    };
    match existing {
        Some(e) => set(doc, e),
        None => {
            let e = doc.append_element(root, "w:zoom");
            set(doc, e);
            doc.detach(e);
            // After writeProtection, readOnlyRecommended and view, before the rest.
            let after = doc.elements(root).filter(|&c| matches!(doc.local_name(c), "writeProtection" | "readOnlyRecommended" | "view")).last();
            match after {
                Some(a) => doc.insert_after(a, e),
                None => doc.insert(root, 0, e),
            }
        }
    }
    Ok(())
}

/// Set a decimal number setting of `settings.xml` (`w:bookFoldPrintingSheets`).
fn write_setting_decimal(package: &mut Package, map: &SourceMap, name: &str, val: Option<u32>) -> Result<(), Error> {
    let main = map.body_part.clone();
    let part = settings_part(package, &main)?;
    let doc = package.xml_mut(&part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空の settings.xml"))?;
    const BEFORE: &[&str] = &[
        "writeProtection", "readOnlyRecommended", "view", "zoom", "removePersonalInformation", "removeDateAndTime", "doNotDisplayPageBoundaries", "displayBackgroundShape", "printPostScriptOverText", "printFractionalCharacterWidth", "printFormsData", "embedTrueTypeFonts", "embedSystemFonts", "saveSubsetFonts", "saveFormsData", "saveFrequency", "mirrorMargins", "alignBordersAndEdges", "bordersDoNotSurroundHeader", "bordersDoNotSurroundFooter", "gutterAtTop", "hideSpellingErrors", "hideGrammaticalErrors", "activeWritingStyle", "proofState", "formsDesign", "attachedTemplate", "linkStyles", "stylePaneFormatFilter", "stylePaneSortMethod", "documentType", "mailMerge", "revisionView", "trackRevisions", "doNotTrackMoves", "doNotTrackFormatting", "documentProtection", "autoFormatOverride", "styleLockTheme", "styleLockQFSet", "defaultTabStop", "autoHyphenation", "consecutiveHyphenLimit", "hyphenationZone", "doNotHyphenateCaps", "showEnvelope", "summaryLength", "clickAndTypeStyle", "defaultTableStyle", "evenAndOddHeaders", "bookFoldRevPrinting", "bookFoldPrinting", "bookFoldPrintingSheets", "drawingGridHorizontalSpacing", "drawingGridVerticalSpacing", "displayHorizontalDrawingGridEvery", "displayVerticalDrawingGridEvery", "doNotUseMarginsForDrawingGridOrigin", "drawingGridHorizontalOrigin", "drawingGridVerticalOrigin", "doNotShadeFormData", "noPunctuationKerning", "characterSpacingControl", "printTwoOnOne", "strictFirstAndLastChars", "noLineBreaksAfter", "noLineBreaksBefore", "saveThroughXslt", "showXMLTags", "alwaysShowPlaceholderText", "doNotAutoCompressPictures", "updateFields",
        "footnotePr", "endnotePr", "compat", "docVars", "rsids", "mathPr", "attachedSchema", "themeFontLang", "clrSchemeMapping", "doNotIncludeSubdocsInStats",
    ];
    let before: &[&str] = match BEFORE.iter().position(|n| *n == name) {
        Some(i) => &BEFORE[..i],
        None => BEFORE,
    };
    let existing = doc.elements(root).find(|&c| doc.local_name(c) == name);
    match (existing, val) {
        (Some(e), None) => doc.detach(e),
        (Some(e), Some(v)) => doc.set_attr(e, "w:val", &v.to_string()),
        (None, Some(v)) => {
            let e = doc.append_element(root, &format!("w:{name}"));
            doc.set_attr(e, "w:val", &v.to_string());
            doc.detach(e);
            let after = doc.elements(root).filter(|&c| before.contains(&doc.local_name(c))).last();
            match after {
                Some(a) => doc.insert_after(a, e),
                None => doc.insert(root, 0, e),
            }
        }
        (None, None) => {}
    }
    Ok(())
}

/// The line above the footnotes (or the endnotes) as `kind` says: the content of the note of the type `separator` (a mark of the short line,
/// one of the line across the text, or none).
fn write_note_separator(package: &mut Package, map: &SourceMap, endnote: bool, kind: ibis_doc_model::NoteSeparator) -> Result<(), Error> {
    let part = match &map.note_parts[usize::from(endnote)] {
        Some(p) => p.clone(),
        None => new_notes_part(package, map, endnote)?,
    };
    let element = if endnote { "endnote" } else { "footnote" };
    let doc = package.xml_mut(&part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空の脚注のパート"))?;
    let note = doc.elements(root).find(|&n| doc.local_name(n) == element && doc.attr(n, "w:type") == Some("separator")).ok_or_else(|| unsupported("注の区切り線の無い脚注のパート"))?;
    let found = doc.elements(note).find(|&c| doc.local_name(c) == "p");
    let paragraph = match found {
        Some(p) => p,
        None => doc.append_element(note, "w:p"),
    };
    // Everything in the paragraph but its properties goes; the mark of the line is put in a run.
    for child in doc.children(paragraph).to_vec() {
        if !(doc.is_element(child) && doc.local_name(child) == "pPr") {
            doc.detach(child);
        }
    }
    let mark = match kind {
        ibis_doc_model::NoteSeparator::Standard => Some("w:separator"),
        ibis_doc_model::NoteSeparator::Full => Some("w:continuationSeparator"),
        ibis_doc_model::NoteSeparator::Hidden => None,
    };
    if let Some(mark) = mark {
        let r = doc.append_element(paragraph, "w:r");
        doc.append_element(r, mark);
    }
    // Word takes the line only from a separator the settings name.
    match doc.attr(note, "w:id").map(|id| id.trim().to_string()) {
        Some(id) => {
            settings_part(package, &map.body_part)?;
            name_separators(package, map, endnote, &[&id])
        }
        None => Ok(()),
    }
}

/// Set (`Some`) or take away (`None`) the kind of the mail merge's main document in `settings.xml`
/// (`w:mailMerge/w:mainDocumentType`, ECMA-376 Part 1 §17.15.1.51, §17.15.1.52). The merge's other settings stay as they are.
fn write_mail_merge_type(package: &mut Package, map: &SourceMap, kind: Option<&str>) -> Result<(), Error> {
    let main = map.body_part.clone();
    let part = settings_part(package, &main)?;
    let doc = package.xml_mut(&part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空の settings.xml"))?;
    // What comes before `mailMerge` in CT_Settings.
    const BEFORE: &[&str] = &["writeProtection", "readOnlyRecommended", "view", "zoom", "removePersonalInformation", "removeDateAndTime", "doNotDisplayPageBoundaries", "displayBackgroundShape", "printPostScriptOverText", "printFractionalCharacterWidth", "printFormsData", "embedTrueTypeFonts", "embedSystemFonts", "saveSubsetFonts", "saveFormsData", "mirrorMargins", "alignBordersAndEdges", "bordersDoNotSurroundHeader", "bordersDoNotSurroundFooter", "gutterAtTop", "hideSpellingErrors", "hideGrammaticalErrors", "activeWritingStyle", "proofState", "formsDesign", "attachedTemplate", "linkStyles", "stylePaneFormatFilter", "stylePaneSortMethod", "documentType"];
    let existing = doc.elements(root).find(|&c| doc.local_name(c) == "mailMerge");
    match (existing, kind) {
        (Some(e), None) => {
            let found = doc.elements(e).find(|&c| doc.local_name(c) == "mainDocumentType");
            if let Some(t) = found {
                doc.detach(t);
            }
            if doc.elements(e).next().is_none() {
                doc.detach(e);
            }
        }
        (Some(e), Some(k)) => {
            let found = doc.elements(e).find(|&c| doc.local_name(c) == "mainDocumentType");
            match found {
            Some(t) => doc.set_attr(t, "w:val", k),
            None => {
                let t = doc.append_element(e, "w:mainDocumentType");
                doc.set_attr(t, "w:val", k);
                doc.detach(t);
                doc.insert(e, 0, t);
            }
            }
        }
        (None, Some(k)) => {
            let after = doc.elements(root).filter(|&c| BEFORE.contains(&doc.local_name(c))).last();
            let e = doc.append_element(root, "w:mailMerge");
            let t = doc.append_element(e, "w:mainDocumentType");
            doc.set_attr(t, "w:val", k);
            doc.detach(e);
            match after {
                Some(a) => doc.insert_after(a, e),
                None => doc.insert(root, 0, e),
            }
        }
        (None, None) => {}
    }
    Ok(())
}

/// Write or remove external data source field mappings in `settings.xml`
/// (`w:mailMerge/w:odso/w:fieldMapData`, ECMA-376 Part 1 §17.14.15).
fn write_mail_merge_field_map(package: &mut Package, map: &SourceMap, field_map: &[ibis_doc_model::merge::FieldMapData]) -> Result<(), Error> {
    let main = map.body_part.clone();
    let part = settings_part(package, &main)?;
    let doc = package.xml_mut(&part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空の settings.xml"))?;
    const BEFORE: &[&str] = &["writeProtection", "readOnlyRecommended", "view", "zoom", "removePersonalInformation", "removeDateAndTime", "doNotDisplayPageBoundaries", "displayBackgroundShape", "printPostScriptOverText", "printFractionalCharacterWidth", "printFormsData", "embedTrueTypeFonts", "embedSystemFonts", "saveSubsetFonts", "saveFormsData", "mirrorMargins", "alignBordersAndEdges", "bordersDoNotSurroundHeader", "bordersDoNotSurroundFooter", "gutterAtTop", "hideSpellingErrors", "hideGrammaticalErrors", "activeWritingStyle", "proofState", "formsDesign", "attachedTemplate", "linkStyles", "stylePaneFormatFilter", "stylePaneSortMethod", "documentType"];
    let existing_mm = doc.elements(root).find(|&c| doc.local_name(c) == "mailMerge");
    let mail_merge = match existing_mm {
        Some(e) => e,
        None if field_map.is_empty() => return Ok(()),
        None => {
            let after = doc.elements(root).filter(|&c| BEFORE.contains(&doc.local_name(c))).last();
            let e = doc.append_element(root, "w:mailMerge");
            doc.detach(e);
            match after {
                Some(a) => doc.insert_after(a, e),
                None => doc.insert(root, 0, e),
            }
            e
        }
    };
    let existing_odso = doc.elements(mail_merge).find(|&c| doc.local_name(c) == "odso");
    let odso = match existing_odso {
        Some(o) => o,
        None if field_map.is_empty() => return Ok(()),
        None => doc.append_element(mail_merge, "w:odso"),
    };
    // Detach existing fieldMapData children
    for child in doc.elements(odso).collect::<Vec<_>>() {
        if doc.local_name(child) == "fieldMapData" {
            doc.detach(child);
        }
    }
    if field_map.is_empty() {
        if doc.elements(odso).next().is_none() {
            doc.detach(odso);
        }
        if doc.elements(mail_merge).next().is_none() {
            doc.detach(mail_merge);
        }
        return Ok(());
    }
    for item in field_map {
        let fmd = doc.append_element(odso, "w:fieldMapData");
        let t = doc.append_element(fmd, "w:type");
        doc.set_attr(t, "w:val", "dbColumn");
        let name = doc.append_element(fmd, "w:name");
        doc.set_attr(name, "w:val", &item.name);
        let mapped = doc.append_element(fmd, "w:mappedName");
        doc.set_attr(mapped, "w:val", &item.mapped_name);
        let col = doc.append_element(fmd, "w:column");
        doc.set_attr(col, "w:val", &item.column.to_string());
    }
    Ok(())
}

/// Set (`Some`) or take away (`None`) the Japanese list of characters a line may not start (`noLineBreaksBefore`) or end
/// (`noLineBreaksAfter`) with in `settings.xml` (ECMA-376 Part 1 §17.15.1.58, §17.15.1.57).
fn write_kinsoku_setting(package: &mut Package, map: &SourceMap, name: &str, list: Option<&str>) -> Result<(), Error> {
    let main = map.body_part.clone();
    let part = settings_part(package, &main)?;
    let doc = package.xml_mut(&part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空の settings.xml"))?;
    // What comes before them in CT_Settings.
    const BEFORE: &[&str] = &["writeProtection", "readOnlyRecommended", "view", "zoom", "removePersonalInformation", "removeDateAndTime", "doNotDisplayPageBoundaries", "displayBackgroundShape", "printPostScriptOverText", "printFractionalCharacterWidth", "printFormsData", "embedTrueTypeFonts", "embedSystemFonts", "saveSubsetFonts", "saveFormsData", "mirrorMargins", "alignBordersAndEdges", "bordersDoNotSurroundHeader", "bordersDoNotSurroundFooter", "gutterAtTop", "hideSpellingErrors", "hideGrammaticalErrors", "activeWritingStyle", "proofState", "formsDesign", "attachedTemplate", "linkStyles", "stylePaneFormatFilter", "stylePaneSortMethod", "documentType", "mailMerge", "revisionView", "trackRevisions", "doNotTrackMoves", "doNotTrackFormatting", "documentProtection", "autoFormatOverride", "styleLockTheme", "styleLockQFSet", "defaultTabStop", "autoHyphenation", "consecutiveHyphenLimit", "hyphenationZone", "doNotHyphenateCaps", "showEnvelope", "summaryLength", "clickAndTypeStyle", "defaultTableStyle", "evenAndOddHeaders", "bookFoldRevPrinting", "bookFoldPrinting", "bookFoldPrintingSheets", "drawingGridHorizontalSpacing", "drawingGridVerticalSpacing", "displayHorizontalDrawingGridEvery", "displayVerticalDrawingGridEvery", "doNotUseMarginsForDrawingGridOrigin", "drawingGridHorizontalOrigin", "drawingGridVerticalOrigin", "doNotShadeFormData", "noPunctuationKerning", "characterSpacingControl", "printTwoOnOne", "strictFirstAndLastChars", "noLineBreaksAfter", "noLineBreaksBefore"];
    let before: &[&str] = &BEFORE[..BEFORE.iter().position(|n| *n == name).unwrap_or(BEFORE.len())];
    let ja = |d: &XmlDocument, e: NodeId| d.local_name(e) == name && d.attr(e, "w:lang").is_some_and(|l| l.starts_with("ja"));
    let existing = doc.elements(root).find(|&c| ja(doc, c));
    match (existing, list) {
        (Some(e), None) => doc.detach(e),
        (Some(e), Some(l)) => doc.set_attr(e, "w:val", l),
        (None, Some(l)) => {
            let e = doc.append_element(root, &format!("w:{name}"));
            doc.set_attr(e, "w:lang", "ja-JP");
            doc.set_attr(e, "w:val", l);
            doc.detach(e);
            let after = doc.elements(root).filter(|&c| before.contains(&doc.local_name(c))).last();
            match after {
                Some(a) => doc.insert_after(a, e),
                None => doc.insert(root, 0, e),
            }
        }
        (None, None) => {}
    }
    Ok(())
}

/// Write or remove `w:themeFontLang` in `settings.xml` (ECMA-376 Part 1 §17.15.1.88, DOCX-JA-019).
fn write_theme_font_lang(package: &mut Package, map: &SourceMap, theme_lang: &Option<ibis_doc_model::ThemeFontLang>) -> Result<(), Error> {
    let main = map.body_part.clone();
    let part = settings_part(package, &main)?;
    let doc = package.xml_mut(&part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空の settings.xml"))?;
    const BEFORE: &[&str] = &[
        "writeProtection", "readOnlyRecommended", "view", "zoom", "removePersonalInformation", "removeDateAndTime", "doNotDisplayPageBoundaries", "displayBackgroundShape", "printPostScriptOverText", "printFractionalCharacterWidth", "printFormsData", "embedTrueTypeFonts", "embedSystemFonts", "saveSubsetFonts", "saveFormsData", "saveFrequency", "mirrorMargins", "alignBordersAndEdges", "bordersDoNotSurroundHeader", "bordersDoNotSurroundFooter", "gutterAtTop", "hideSpellingErrors", "hideGrammaticalErrors", "activeWritingStyle", "proofState", "formsDesign", "attachedTemplate", "linkStyles", "stylePaneFormatFilter", "stylePaneSortMethod", "documentType", "mailMerge", "revisionView", "trackRevisions", "doNotTrackMoves", "doNotTrackFormatting", "documentProtection", "autoFormatOverride", "styleLockTheme", "styleLockQFSet", "defaultTabStop", "autoHyphenation", "consecutiveHyphenLimit", "hyphenationZone", "doNotHyphenateCaps", "showEnvelope", "summaryLength", "clickAndTypeStyle", "defaultTableStyle", "evenAndOddHeaders", "bookFoldRevPrinting", "bookFoldPrinting", "bookFoldPrintingSheets", "drawingGridHorizontalSpacing", "drawingGridVerticalSpacing", "displayHorizontalDrawingGridEvery", "displayVerticalDrawingGridEvery", "doNotUseMarginsForDrawingGridOrigin", "drawingGridHorizontalOrigin", "drawingGridVerticalOrigin", "doNotShadeFormData", "noPunctuationKerning", "characterSpacingControl", "printTwoOnOne", "strictFirstAndLastChars", "noLineBreaksAfter", "noLineBreaksBefore", "saveThroughXslt", "showXMLTags", "alwaysShowPlaceholderText", "doNotAutoCompressPictures", "updateFields",
        "footnotePr", "endnotePr", "compat", "docVars", "rsids", "mathPr", "attachedSchema",
    ];
    let existing = doc.elements(root).find(|&c| doc.local_name(c) == "themeFontLang");
    match (existing, theme_lang) {
        (Some(e), None) => doc.detach(e),
        (Some(e), Some(tfl)) => {
            if let Some(val) = &tfl.val {
                doc.set_attr(e, "w:val", val);
            } else {
                doc.remove_attr(e, "w:val");
            }
            if let Some(ea) = &tfl.east_asia {
                doc.set_attr(e, "w:eastAsia", ea);
            } else {
                doc.remove_attr(e, "w:eastAsia");
            }
            if let Some(bidi) = &tfl.bidi {
                doc.set_attr(e, "w:bidi", bidi);
            } else {
                doc.remove_attr(e, "w:bidi");
            }
        }
        (None, Some(tfl)) => {
            let e = doc.append_element(root, "w:themeFontLang");
            if let Some(val) = &tfl.val {
                doc.set_attr(e, "w:val", val);
            }
            if let Some(ea) = &tfl.east_asia {
                doc.set_attr(e, "w:eastAsia", ea);
            }
            if let Some(bidi) = &tfl.bidi {
                doc.set_attr(e, "w:bidi", bidi);
            }
            doc.detach(e);
            let after = doc.elements(root).filter(|&c| BEFORE.contains(&doc.local_name(c))).last();
            match after {
                Some(a) => doc.insert_after(a, e),
                None => doc.insert(root, 0, e),
            }
        }
        (None, None) => {}
    }
    Ok(())
}

/// Set the document view mode (`w:view`) in `settings.xml` (ECMA-376 Part 1 §17.15.1.92).
fn write_view_setting(package: &mut Package, map: &SourceMap, mode: ibis_doc_model::DocumentViewMode) -> Result<(), Error> {
    let main = map.body_part.clone();
    let part = settings_part(package, &main)?;
    let doc = package.xml_mut(&part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空の settings.xml"))?;
    const BEFORE: &[&str] = &["writeProtection", "readOnlyRecommended"];
    let existing = doc.elements(root).find(|&c| doc.local_name(c) == "view");
    match existing {
        Some(e) => {
            doc.set_attr(e, "w:val", mode.as_wval());
        }
        None => {
            let e = doc.append_element(root, "w:view");
            doc.set_attr(e, "w:val", mode.as_wval());
            doc.detach(e);
            let after = doc.elements(root).filter(|&c| BEFORE.contains(&doc.local_name(c))).last();
            match after {
                Some(a) => doc.insert_after(a, e),
                None => doc.insert(root, 0, e),
            }
        }
    }
    Ok(())
}

/// Set or clear documentProtection in `settings.xml` (ECMA-376 Part 1 §17.15.1.29).
fn write_document_protection(
    package: &mut Package,
    map: &SourceMap,
    protection: ibis_doc_model::DocumentProtection,
    formatting_protection: bool,
) -> Result<(), Error> {
    let main = map.body_part.clone();
    let part = settings_part(package, &main)?;
    let doc = package.xml_mut(&part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空の settings.xml"))?;
    const BEFORE: &[&str] = &["writeProtection", "readOnlyRecommended", "view", "zoom", "removePersonalInformation", "removeDateAndTime", "doNotDisplayPageBoundaries", "displayBackgroundShape", "printPostScriptOverText", "printFractionalCharacterWidth", "printFormsData", "embedTrueTypeFonts", "embedSystemFonts", "saveSubsetFonts", "saveFormsData", "mirrorMargins", "alignBordersAndEdges", "bordersDoNotSurroundHeader", "bordersDoNotSurroundFooter", "gutterAtTop", "hideSpellingErrors", "hideGrammaticalErrors", "activeWritingStyle", "proofState", "formsDesign", "attachedTemplate", "linkStyles", "stylePaneFormatFilter", "stylePaneSortMethod", "documentType", "mailMerge", "revisionView", "trackRevisions", "doNotTrackMoves", "doNotTrackFormatting"];
    let existing = doc.elements(root).find(|&c| doc.local_name(c) == "documentProtection");
    let has_protection = protection != ibis_doc_model::DocumentProtection::None;
    if !has_protection && !formatting_protection {
        if let Some(e) = existing {
            doc.detach(e);
        }
        return Ok(());
    }

    let node = match existing {
        Some(e) => e,
        None => {
            let e = doc.append_element(root, "w:documentProtection");
            doc.detach(e);
            let after = doc.elements(root).filter(|&c| BEFORE.contains(&doc.local_name(c))).last();
            match after {
                Some(a) => doc.insert_after(a, e),
                None => doc.insert(root, 0, e),
            }
            e
        }
    };

    doc.set_attr(node, "w:enforcement", "1");
    if let Some(edit_val) = protection.as_wedit() {
        doc.set_attr(node, "w:edit", edit_val);
    } else {
        doc.remove_attr(node, "w:edit");
    }
    if formatting_protection {
        doc.set_attr(node, "w:formatting", "1");
    } else {
        doc.remove_attr(node, "w:formatting");
    }
    Ok(())
}

/// The settings part of the document whose main part is `main` (`word/settings.xml`), made when the file has none, so that a setting written to it is kept
/// (K0211: a `w:docVar`, the zoom... written to a file Word did not write, such as #54's, were dropped or refused). It is made empty: a `w:settings` with no
/// child means what no part means, every setting's default being its absence (ECMA-376 Part 1 §17.15.1). Its relationship from the main part and its content
/// type are added with it. Every writer of a setting takes the part here.
fn settings_part(package: &mut Package, main: &str) -> Result<String, Error> {
    const SETTINGS_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings";
    if let Some(part) = package.relationships(main)?.into_iter().find(|r| crate::package::rel_kind_eq(&r.kind, SETTINGS_REL) && !r.external).and_then(|r| r.target_part(main)) {
        return Ok(part);
    }
    let dir = main.rsplit_once('/').map_or("", |(dir, _)| dir);
    let name = (1..).map(|n| if n == 1 { "settings.xml".to_string() } else { format!("settings{n}.xml") }).find(|name| !package.contains(&if dir.is_empty() { name.clone() } else { format!("{dir}/{name}") })).expect("an unused name");
    let part = if dir.is_empty() { name.clone() } else { format!("{dir}/{name}") };
    package.set_bytes(&part, br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#.to_vec());
    package.set_override(&part, "application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml")?;
    package.add_relationship(main, SETTINGS_REL, &name, false)?;
    Ok(part)
}

/// Write document variables (`w:docVars` / `w:docVar`) to `settings.xml` (ECMA-376 Part 1 §17.15.1.30-31).
fn write_doc_variables(package: &mut Package, map: &SourceMap, vars: &std::collections::BTreeMap<String, String>) -> Result<(), Error> {
    let main = map.body_part.clone();
    let part = settings_part(package, &main)?;
    let doc = package.xml_mut(&part)?;
    let Some(root) = doc.root_element() else {
        return Ok(());
    };
    let existing = doc.elements(root).find(|&c| doc.local_name(c) == "docVars");
    if vars.is_empty() {
        if let Some(e) = existing {
            doc.detach(e);
        }
        return Ok(());
    }
    let target = match existing {
        Some(e) => {
            let ch: Vec<_> = doc.elements(e).collect();
            for c in ch {
                doc.detach(c);
            }
            e
        }
        None => {
            const AFTER: &[&str] = &["rsids", "mathPr", "attachedSchema", "themeFontLang", "clrSchemeMapping", "doNotIncludeSubdocsInStats", "doNotAutoCompressPictures", "forceUpgrade", "captions", "readModeInkLockDown", "smartTagType", "schemaLibrary", "shapeDefaults", "doNotEmbedSmartTags", "decimalSymbol", "listSeparator"];
            let before = doc.elements(root).find(|&c| AFTER.contains(&doc.local_name(c)));
            let e = doc.append_element(root, "w:docVars");
            doc.detach(e);
            match before {
                Some(b) => doc.insert_before(b, e),
                None => {
                    let end = doc.children(root).len();
                    doc.insert(root, end, e);
                }
            }
            e
        }
    };
    for (name, val) in vars {
        let var = doc.append_element(target, "w:docVar");
        doc.set_attr(var, "w:name", name);
        doc.set_attr(var, "w:val", val);
    }
    Ok(())
}

/// Write a document's page colour (`w:background` in `document.xml` and `displayBackgroundShape` in `settings.xml`).
fn write_page_color(package: &mut Package, map: &SourceMap, color: Option<Rgb>) -> Result<(), Error> {
    let main = map.body_part.clone();
    let doc = package.xml_mut(&main)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空の document.xml"))?;
    let existing = doc.elements(root).find(|&c| doc.namespace(c) == Some(W_NS) && doc.local_name(c) == "background");
    match (existing, color) {
        (Some(e), Some(rgb)) => {
            doc.set_attr(e, "w:color", &format!("{:06X}", rgb.0));
            doc.remove_attr(e, "w:themeColor");
            doc.remove_attr(e, "w:themeTint");
            doc.remove_attr(e, "w:themeShade");
        }
        (None, Some(rgb)) => {
            let e = doc.append_element(root, "w:background");
            doc.detach(e);
            doc.set_attr(e, "w:color", &format!("{:06X}", rgb.0));
            let body = doc.elements(root).find(|&c| doc.namespace(c) == Some(W_NS) && doc.local_name(c) == "body");
            match body {
                Some(b) => doc.insert_before(b, e),
                None => doc.insert(root, 0, e),
            }
        }
        (Some(e), None) => {
            doc.detach(e);
        }
        (None, None) => {}
    }
    write_setting(package, map, "displayBackgroundShape", color.is_some())?;
    Ok(())
}

/// Write image quality extension settings (`w14:defaultImageDpi`, `w14:discardImageEditingData`) to `settings.xml` (DOCX-OPTIONS-011).
fn write_image_quality_settings(
    package: &mut Package,
    map: &SourceMap,
    default_dpi: Option<u32>,
    discard_crop: bool,
) -> Result<(), Error> {
    let main = map.body_part.clone();
    let part = settings_part(package, &main)?;
    let doc = package.xml_mut(&part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空の settings.xml"))?;

    if doc.lookup_prefix(root, W14_NS).is_none() {
        doc.set_attr(root, "xmlns:w14", W14_NS);
    }

    // w14:defaultImageDpi
    let existing_dpi = doc.elements(root).find(|&c| doc.local_name(c) == "defaultImageDpi");
    match (existing_dpi, default_dpi) {
        (Some(e), None) => doc.detach(e),
        (Some(e), Some(dpi)) => {
            doc.set_attr(e, "w14:val", &dpi.to_string());
        }
        (None, Some(dpi)) => {
            let e = doc.append_element(root, "w14:defaultImageDpi");
            doc.set_attr(e, "w14:val", &dpi.to_string());
        }
        (None, None) => {}
    }

    // w14:discardImageEditingData
    let existing_discard = doc.elements(root).find(|&c| doc.local_name(c) == "discardImageEditingData");
    match (existing_discard, discard_crop) {
        (Some(e), false) => doc.detach(e),
        (Some(_e), true) => {}
        (None, true) => {
            doc.append_element(root, "w14:discardImageEditingData");
        }
        (None, false) => {}
    }

    Ok(())
}

/// Write auto-recover save frequency (`w:saveFrequency`) to `settings.xml` (DOCX-OPTIONS-012, ECMA-376 Part 1 §17.15.1.72).
fn write_save_frequency(package: &mut Package, map: &SourceMap, frequency: Option<u32>) -> Result<(), Error> {
    let main = map.body_part.clone();
    let part = settings_part(package, &main)?;
    let doc = package.xml_mut(&part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空の settings.xml"))?;

    const BEFORE: &[&str] = &[
        "writeProtection", "readOnlyRecommended", "view", "zoom", "removePersonalInformation", "removeDateAndTime", "doNotDisplayPageBoundaries", "displayBackgroundShape", "printPostScriptOverText", "printFractionalCharacterWidth", "printFormsData", "embedTrueTypeFonts", "embedSystemFonts", "saveSubsetFonts", "saveFormsData",
    ];

    let existing = doc.elements(root).find(|&c| doc.local_name(c) == "saveFrequency");
    match (existing, frequency) {
        (Some(e), None) => doc.detach(e),
        (Some(e), Some(val)) => {
            doc.set_attr(e, "w:val", &val.to_string());
        }
        (None, Some(val)) => {
            let e = doc.append_element(root, "w:saveFrequency");
            doc.detach(e);
            doc.set_attr(e, "w:val", &val.to_string());
            let after = doc.elements(root).filter(|&c| BEFORE.contains(&doc.local_name(c))).last();
            match after {
                Some(a) => doc.insert_after(a, e),
                None => doc.insert(root, 0, e),
            }
        }
        (None, None) => {}
    }
    Ok(())
}

/// Write attached template (`w:attachedTemplate`) to `settings.xml` and its relationship in `settings.xml.rels` (ECMA-376 Part 1 §17.15.1.13, DOCX-STYLE-017, DOCX-FILE-009).
fn write_attached_template(package: &mut Package, map: &SourceMap, attached_template: Option<&str>) -> Result<(), Error> {
    const ATTACHED_TEMPLATE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/attachedTemplate";
    const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let main = map.body_part.clone();
    let part = settings_part(package, &main)?;

    // 1. settings.xml から既存の attachedTemplate の有無と r:id を調べる
    let existing_rid = {
        let doc = package.xml_mut(&part)?;
        let root = doc.root_element().ok_or_else(|| unsupported("空の settings.xml"))?;
        let existing = doc.elements(root).find(|&c| doc.local_name(c) == "attachedTemplate");
        existing.map(|e| (true, doc.attr(e, "r:id").map(str::to_string)))
    };

    // 2. リレーションシップの更新または作成 (attachedTemplate は外部テンプレートのため external: true)
    let target_rid = match (existing_rid, attached_template) {
        (Some((_, Some(rid))), None) => {
            let _ = package.remove_relationship(&part, &rid);
            None
        }
        (Some((_, None)), None) => None,
        (Some((_, Some(rid))), Some(target)) => {
            let rels_name = ibis_ooxml::package::relationships_part(&part);
            if let Ok(rels_doc) = package.xml_mut(&rels_name) {
                if let Some(r_root) = rels_doc.root_element() {
                    let r_node = rels_doc.children_named(r_root, "Relationship").find(|&r| rels_doc.attr(r, "Id") == Some(&rid));
                    if let Some(r) = r_node {
                        rels_doc.set_attr(r, "Target", target);
                    }
                }
            }
            Some(rid)
        }
        (Some((_, None)), Some(target)) => {
            let rid = package.add_relationship(&part, ATTACHED_TEMPLATE_REL, target, true)?;
            Some(rid)
        }
        (None, Some(target)) => {
            let rid = package.add_relationship(&part, ATTACHED_TEMPLATE_REL, target, true)?;
            Some(rid)
        }
        (None, None) => None,
    };

    // 3. settings.xml のノードを更新
    const BEFORE: &[&str] = &[
        "writeProtection", "readOnlyRecommended", "trackRevisions", "doNotTrackMoves", "doNotTrackFormatting", "documentProtection", "autoFormatOverride", "styleLockTheme", "styleLockQFSet", "defaultTabStop", "autoHyphenation", "consecutiveHyphenLimit", "hyphenationZone", "doNotHyphenateCaps", "showEnvelope", "summaryLength", "clickAndTypeStyle", "defaultTableStyle", "evenAndOddHeaders", "bookFoldRevPrinting", "bookFoldPrinting", "bookFoldPrintingSheets", "drawingGridHorizontalSpacing", "drawingGridVerticalSpacing", "displayHorizontalDrawingGridEvery", "displayVerticalDrawingGridEvery", "doNotUseMarginsForDrawingGridOrigin", "drawingGridHorizontalOrigin", "drawingGridVerticalOrigin", "doNotShadeFormData", "noPunctuationKerning", "characterSpacingControl", "printTwoOnOne", "strictFirstAndLastChars", "noLineBreaksAfter", "noLineBreaksBefore", "saveFormsData", "mirrorMargins", "alignBordersAndEdges", "bordersDoNotSurroundHeader", "bordersDoNotSurroundFooter", "gutterAtTop", "hideSpellingErrors", "hideGrammaticalErrors", "activeWritingStyle", "proofState", "formsDesign",
    ];

    let doc = package.xml_mut(&part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空の settings.xml"))?;
    if doc.lookup_prefix(root, R_NS).is_none() {
        doc.set_attr(root, "xmlns:r", R_NS);
    }
    let existing_node = doc.elements(root).find(|&c| doc.local_name(c) == "attachedTemplate");

    match (existing_node, target_rid) {
        (Some(e), None) => {
            doc.detach(e);
        }
        (Some(e), Some(rid)) => {
            doc.set_attr(e, "r:id", &rid);
        }
        (None, Some(rid)) => {
            let e = doc.append_element(root, "w:attachedTemplate");
            doc.detach(e);
            doc.set_attr(e, "r:id", &rid);
            let after = doc.elements(root).filter(|&c| BEFORE.contains(&doc.local_name(c))).last();
            match after {
                Some(a) => doc.insert_after(a, e),
                None => doc.insert(root, 0, e),
            }
        }
        (None, None) => {}
    }

    Ok(())
}

/// Set or update `<w:compat>` in `settings.xml` (ECMA-376 Part 1 §17.15.1.21, DOCX-OPTIONS-013).
fn write_compatibility(
    package: &mut Package,
    map: &SourceMap,
    compatibility_mode: Option<u32>,
    use_fe_layout: bool,
    do_not_expand_shift_return: bool,
) -> Result<(), Error> {
    let main = map.body_part.clone();
    let part = settings_part(package, &main)?;
    let doc = package.xml_mut(&part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空の settings.xml"))?;
    const BEFORE: &[&str] = &[
        "writeProtection", "readOnlyRecommended", "view", "zoom", "removePersonalInformation", "removeDateAndTime", "doNotDisplayPageBoundaries", "displayBackgroundShape", "printPostScriptOverText", "printFractionalCharacterWidth", "printFormsData", "embedTrueTypeFonts", "embedSystemFonts", "saveSubsetFonts", "saveFormsData", "saveFrequency", "mirrorMargins", "alignBordersAndEdges", "bordersDoNotSurroundHeader", "bordersDoNotSurroundFooter", "gutterAtTop", "hideSpellingErrors", "hideGrammaticalErrors", "activeWritingStyle", "proofState", "formsDesign", "attachedTemplate", "linkStyles", "stylePaneFormatFilter", "stylePaneSortMethod", "documentType", "mailMerge", "revisionView", "trackRevisions", "doNotTrackMoves", "doNotTrackFormatting", "documentProtection", "autoFormatOverride", "styleLockTheme", "styleLockQFSet", "defaultTabStop", "autoHyphenation", "consecutiveHyphenLimit", "hyphenationZone", "doNotHyphenateCaps", "showEnvelope", "summaryLength", "clickAndTypeStyle", "defaultTableStyle", "evenAndOddHeaders", "updateFields", "footnotePr", "endnotePr",
    ];

    let existing = doc.elements(root).find(|&c| doc.local_name(c) == "compat");
    let has_any = compatibility_mode.is_some() || use_fe_layout || do_not_expand_shift_return;
    let compat_node = match (existing, has_any) {
        (Some(e), _) => e,
        (None, false) => return Ok(()),
        (None, true) => {
            let e = doc.append_element(root, "w:compat");
            doc.detach(e);
            let after = doc.elements(root).filter(|&c| BEFORE.contains(&doc.local_name(c))).last();
            match after {
                Some(a) => doc.insert_after(a, e),
                None => doc.insert(root, 0, e),
            }
            e
        }
    };

    // useFELayout
    let fe_node = doc.elements(compat_node).find(|&c| doc.local_name(c) == "useFELayout");
    match (fe_node, use_fe_layout) {
        (Some(n), false) => doc.detach(n),
        (Some(_), true) => {}
        (None, true) => {
            let setting = doc.elements(compat_node).find(|&c| doc.local_name(c) == "compatSetting");
            let n = doc.append_element(compat_node, "w:useFELayout");
            if let Some(s) = setting {
                doc.detach(n);
                doc.insert_before(s, n);
            }
        }
        (None, false) => {}
    }

    // doNotExpandShiftReturn
    let shift_node = doc.elements(compat_node).find(|&c| doc.local_name(c) == "doNotExpandShiftReturn");
    match (shift_node, do_not_expand_shift_return) {
        (Some(n), false) => doc.detach(n),
        (Some(_), true) => {}
        (None, true) => {
            let setting = doc.elements(compat_node).find(|&c| doc.local_name(c) == "compatSetting");
            let n = doc.append_element(compat_node, "w:doNotExpandShiftReturn");
            if let Some(s) = setting {
                doc.detach(n);
                doc.insert_before(s, n);
            }
        }
        (None, false) => {}
    }

    // compatSetting for compatibilityMode
    let mode_node = doc.elements(compat_node).find(|&c| doc.local_name(c) == "compatSetting" && doc.attr(c, "w:name") == Some("compatibilityMode"));
    match (mode_node, compatibility_mode) {
        (Some(n), None) => doc.detach(n),
        (Some(n), Some(val)) => {
            doc.set_attr(n, "w:val", &val.to_string());
        }
        (None, Some(val)) => {
            let n = doc.append_element(compat_node, "w:compatSetting");
            doc.set_attr(n, "w:name", "compatibilityMode");
            doc.set_attr(n, "w:uri", "http://schemas.microsoft.com/office/word");
            doc.set_attr(n, "w:val", &val.to_string());
        }
        (None, None) => {}
    }

    if doc.elements(compat_node).next().is_none() {
        doc.detach(compat_node);
    }

    Ok(())
}

/// The places (paragraph and position in it) of each picture of the file, in the order they were read.
type PicturePlaces = HashMap<MediaId, Vec<(u32, usize)>>;

struct Writer<'a> {
    doc: &'a mut XmlDocument,
    pristine: &'a XmlDocument,
    map: &'a SourceMap,
    part: &'a str,
    old_blocks: &'a HashMap<u32, &'a Block>,
    new_blocks: &'a HashMap<u32, &'a Block>,
    pictures: &'a PicturePlaces,
    /// The elements of the part's paragraphs and tables, by id, found
    /// before anything changed.
    nodes: HashMap<u32, NodeId>,
    /// Pictures new to the part: the relationship to their media part.
    added: &'a HashMap<MediaId, String>,
    /// Pictures new to the part that are SVGs.
    svg_media: &'a HashSet<MediaId>,
    /// The element new paragraphs go into when there are none to copy (a
    /// new header's root).
    empty_parent: Option<NodeId>,
    /// The part's relationships to the links' addresses.
    link_rels: &'a HashMap<String, String>,
    /// The elements of the blocks written, by id (new ones too).
    written: HashMap<u32, NodeId>,
    /// The elements of the shapes of the paragraph being written, by shape
    /// id (the old ones, to write an edited text box from).
    shape_nodes: HashMap<u64, NodeId>,
    /// The old shapes of those, by shape id (to see what was changed).
    shape_olds: HashMap<u64, Box<Shape>>,
    /// The place of an old shape among those of its element (`shape_nodes`): the members of a group are read from one element, in order.
    shape_ranks: HashMap<u64, usize>,
    /// The old drawings (`w:pict`) of the paragraph that are written, as they are now.
    changed_picts: HashMap<NodeId, ChangedPict>,
    /// The paragraph's pictures changed in place (made bigger, turned…): the old element of each, by the new atom's index. Its own element is written
    /// again (a `w:object` stays an OLE object, #402), not the first picture of the file with the same media. With its rank among the shapes read from the element.
    picture_twins: HashMap<usize, (NodeId, usize)>,
    /// MathType OLE equations (`w:object`, #403) edited in place within the paragraph: maps new atom index to its original `<w:object>` node.
    math_ole_twins: HashMap<usize, NodeId>,
    /// The content controls of the part that are not in their paragraph any more (found when one is looked for), each with its paragraph and its place in it.
    gone_controls: Option<Vec<(AtomKey, u32, usize)>>,
    /// The controls that came to the paragraph being written from another (joined, divided, cut and pasted): a copy of the element of each, by the new atom's index.
    moved_controls: HashMap<usize, NodeId>,
    /// Pending MathType OLE part updates (`oleObject*.bin` + preview PNG) collected while writing this XML part, applied to the package afterward.
    ole_edits: Vec<OleMathEdit>,
    /// Deferred error from a shape's or a text box's edit (a MathType OLE's, its text's) where the caller returns `()`.
    ole_error: Option<Error>,
    /// The group hierarchies (`wpg:wgp`) in the baseline and current documents.
    old_shape_groups: &'a [ibis_doc_model::ShapeGroup],
    new_shape_groups: &'a [ibis_doc_model::ShapeGroup],
    /// The `w14:paraId` values in use in the part (for the ones new paragraphs get).
    ids: ParaIds,
    /// Whether a paragraph with no style of its own runs right to left in the document (`w:bidi` of its defaults or of its default style).
    rtl_by_default: bool,
    /// The styles and the lists of the document.
    styles: &'a ibis_doc_model::FlowStyles,
    /// The lists of the document with those its boxes' paragraphs are put in (K0473): the model has the marks of these, no list.
    box_lists: &'a std::cell::RefCell<ibis_doc_model::Numbering>,
}

/// Cached per-part unique IDs (`w14:paraId` and `w:bookmarkStart/@w:id`), loaded lazily once.
#[derive(Default)]
struct ParaIds {
    used: Option<HashSet<u32>>,
    next: u32,
    next_bookmark: Option<u64>,
}

/// The `w14:textId` Word gives what it makes new (an empty new paragraph, a cell of a new row).
const NEW_TEXT_ID: &str = "77777777";

/// `w14:paraId` / `w14:textId` of an element: the attribute's name as written and its value.
fn para_id_attr(doc: &XmlDocument, n: NodeId, local: &str) -> Option<(String, String)> {
    doc.attributes(n).iter().find(|a| a.name.rsplit(':').next() == Some(local) && a.name.contains(':') && !a.name.starts_with("xmlns")).map(|a| (a.name.clone(), a.value.clone()))
}

/// A `w14:paraId` is valid when it is greater than 0 and less than 0x80000000 (MS-DOCX, paraId).
fn parse_para_id(v: &str) -> Option<u32> {
    u32::from_str_radix(v, 16).ok().filter(|&n| n > 0 && n < 0x8000_0000)
}

impl Writer<'_> {
    /// The paragraphs and rows (`w:p`, `w:tr`) of a copy (`node`, detached or not) get new `w14:paraId`s, unique in the part
    /// (MS-DOCX: unique within the document part), and lose `w14:textId`. An element that had no paraId gets none (the document
    /// does not use them). Elements of the copy that shared one value (the choice and fallback of an `mc:AlternateContent`,
    /// which the specification allows) still share one new value.
    fn renew_para_ids(&mut self, node: NodeId) {
        let targets: Vec<NodeId> = self
            .doc
            .descendants(node)
            .into_iter()
            .filter(|&n| self.doc.is_element(n) && matches!(self.doc.local_name(n), "p" | "tr"))
            .collect();
        // (A copy not attached yet cannot resolve its prefixes: a `w14:` attribute is what marks a paragraph or row of WordprocessingML.)
        if targets.is_empty() {
            return;
        }
        self.load_para_ids();
        let mut renamed: HashMap<String, String> = HashMap::new();
        for t in targets {
            let Some((name, old)) = para_id_attr(self.doc, t, "paraId") else {
                if let Some((name, _)) = para_id_attr(self.doc, t, "textId") {
                    self.doc.remove_attr(t, &name);
                }
                continue;
            };
            // A new paragraph's textId is 77777777, which Word writes for what it makes new (#221).
            self.set_para_attr(t, "textId", NEW_TEXT_ID);
            let fresh = match renamed.get(&old) {
                Some(f) => f.clone(),
                None => {
                    let f = format!("{:08X}", self.fresh_para_id());
                    renamed.insert(old, f.clone());
                    f
                }
            };
            self.doc.set_attr(t, &name, &fresh);
        }
    }

    /// Loads the paraIds in use in the part (once).
    fn load_para_ids(&mut self) {
        if self.ids.used.is_some() {
            return;
        }
        let mut used = HashSet::new();
        if let Some(root) = self.doc.root_element() {
            for n in self.doc.descendants(root) {
                if self.doc.is_element(n)
                    && let Some((_, v)) = para_id_attr(self.doc, n, "paraId")
                    && let Some(v) = parse_para_id(&v)
                {
                    used.insert(v);
                }
            }
        }
        self.ids.next = 0x2F4A_7C15 ^ used.len() as u32;
        self.ids.used = Some(used);
    }

    /// Sets `w14:paraId` / `w14:textId` of an element, with the prefix the element's other id attribute is written with.
    fn set_para_attr(&mut self, n: NodeId, local: &str, value: &str) {
        let name = para_id_attr(self.doc, n, local)
            .map(|(name, _)| name)
            .or_else(|| {
                let other = if local == "paraId" { "textId" } else { "paraId" };
                para_id_attr(self.doc, n, other).map(|(name, _)| format!("{}{local}", &name[..name.len() - other.len()]))
            })
            .unwrap_or_else(|| format!("w14:{local}"));
        self.doc.set_attr(n, &name, value);
    }

    /// A new `w14:textId` for a paragraph whose text Word has changed (a split's second part, the paragraph a join leaves).
    fn fresh_text_id(&mut self) -> String {
        self.load_para_ids();
        loop {
            let f = format!("{:08X}", self.fresh_para_id());
            if f != NEW_TEXT_ID {
                return f;
            }
        }
    }

    /// The paragraph's `w14:paraId` and `w14:textId` after a split (#221, Word's measured rule): the id stays with the part that
    /// keeps the text: the second part when the text is cut in the middle, the first when the cut is at the end (the new
    /// paragraph is empty); the other part gets a new id. `holder` has the id now (the first part, or an earlier copy of it),
    /// `copy` is the new paragraph (renew_para_ids gave it a new paraId and textId 77777777). When the new paragraph is empty, or
    /// the first part is as it was (a paragraph inserted after it), no text is cut and the holder keeps the id. A first part with
    /// no text (the cut at the start; not measured) is the new paragraph. Returns the node that has the original id afterwards.
    fn split_para_ids(&mut self, holder: NodeId, copy: NodeId, copy_empty: bool, holder_empty: bool, holder_unchanged: bool) -> NodeId {
        if copy_empty || holder_unchanged {
            return holder;
        }
        let Some((_, original)) = para_id_attr(self.doc, holder, "paraId") else { return holder };
        let Some((_, copy_new)) = para_id_attr(self.doc, copy, "paraId") else { return holder };
        self.set_para_attr(holder, "paraId", &copy_new);
        self.set_para_attr(copy, "paraId", &original);
        if holder_empty {
            self.set_para_attr(holder, "textId", NEW_TEXT_ID);
        }
        let fresh = self.fresh_text_id();
        self.set_para_attr(copy, "textId", &fresh);
        copy
    }

    /// A `w14:paraId` value not used in the part yet.
    fn fresh_para_id(&mut self) -> u32 {
        let used = self.ids.used.get_or_insert_with(HashSet::new);
        loop {
            self.ids.next = self.ids.next.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let v = (self.ids.next ^ (self.ids.next >> 7)) & 0x7FFF_FFFF;
            if v > 0 && used.insert(v) {
                return v;
            }
        }
    }
}

/// CT_RPr's children in order.
const RPR_ORDER: &[&str] = &[
    "ins", "del", "moveFrom", "moveTo", "rStyle", "rFonts", "b", "bCs", "i", "iCs", "caps", "smallCaps", "strike", "dstrike", "outline",
    "shadow", "emboss", "imprint", "noProof", "snapToGrid", "vanish", "webHidden", "color", "spacing", "w", "kern", "position", "sz", "szCs",
    "highlight", "u", "effect", "bdr", "shd", "fitText", "vertAlign", "rtl", "cs", "em", "lang", "eastAsianLayout", "specVanish", "oMath",
    "rPrChange",
];

/// CT_PPr's children in order.
/// Copies of a table's properties as they were read, for its formatting change (`table_format_sources`, #396 S4).
struct TableSources {
    table: Option<NodeId>,
    grid: Option<NodeId>,
    rows: Vec<(Option<NodeId>, Vec<Option<NodeId>>)>,
}

const TC_PR_ORDER: &[&str] = &["cnfStyle", "tcW", "gridSpan", "hMerge", "vMerge", "tcBorders", "shd", "noWrap", "tcMar", "textDirection", "tcFitText", "vAlign", "hideMark", "headers", "cellIns", "cellDel", "cellMerge", "tcPrChange"];

const PPR_ORDER: &[&str] = &[
    "pStyle", "keepNext", "keepLines", "pageBreakBefore", "framePr", "widowControl", "numPr", "suppressLineNumbers", "pBdr", "shd", "tabs",
    "suppressAutoHyphens", "kinsoku", "wordWrap", "overflowPunct", "topLinePunct", "autoSpaceDE", "autoSpaceDN", "bidi", "adjustRightInd",
    "snapToGrid", "spacing", "ind", "contextualSpacing", "mirrorIndents", "suppressOverlap", "jc", "textDirection", "textAlignment",
    "textboxTightWrap", "outlineLvl", "divId", "cnfStyle", "rPr", "sectPr", "pPrChange",
];

/// Where a position of the new paragraph goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Host {
    /// Into (a copy of) this run of the paragraph.
    Run(NodeId),
    /// A field kept as it is (the index of its position in the old paragraph).
    Field(usize),
    /// A new run formatted from the paragraph mark.
    Mark,
}

impl Writer<'_> {
    /// The title, tag and lock of a content control (`sdt`, a copy of the
    /// original or new), in `w:sdtPr`'s order: `w:alias`, `w:tag`, `w:id`,
    /// `w:lock`.
    fn apply_control(&mut self, sdt: NodeId, control: &Option<Box<ibis_doc_model::ControlInfo>>) {
        let Some(pr) = self.doc.child(sdt, "sdtPr") else { return };
        for name in ["alias", "tag", "lock"] {
            if let Some(old) = self.doc.child(pr, name) {
                self.doc.detach(old);
            }
        }
        let Some(info) = control else { return };
        let put = |this: &mut Self, name: &str, value: &str, after: &[&str]| {
            let at = this.doc.children(pr).iter().rposition(|&c| this.doc.is_element(c) && after.contains(&this.doc.local_name(c))).map_or(0, |i| i + 1);
            let element = this.doc.append_element(pr, &this.w(name));
            this.doc.detach(element);
            this.doc.set_attr(element, "w:val", value);
            this.doc.insert(pr, at, element);
        };
        if !info.title.is_empty() {
            put(self, "alias", &info.title, &["rPr"]);
        }
        if !info.tag.is_empty() {
            put(self, "tag", &info.tag, &["rPr", "alias"]);
        }
        if let Some(lock) = info.lock.name() {
            put(self, "lock", lock, &["rPr", "alias", "tag", "id"]);
        }
    }

    /// A text content control's text (`sdt`, a copy of the original): the
    /// first run of its content has it, the others go; `w:showingPlcHdr`
    /// says whether it is the prompt.
    fn set_control_text(&mut self, sdt: NodeId, text: &str, showing: bool) {
        if let Some(content) = self.doc.child(sdt, "sdtContent") {
            let runs: Vec<_> = self.doc.children_named(content, "r").collect();
            for (i, r) in runs.into_iter().enumerate() {
                if i > 0 {
                    self.doc.detach(r);
                } else if let Some(t) = self.doc.child(r, "t") {
                    self.doc.set_text(t, text);
                }
            }
        }
        let Some(pr) = self.doc.child(sdt, "sdtPr") else { return };
        if let Some(old) = self.doc.child(pr, "showingPlcHdr") {
            self.doc.detach(old);
        }
        if showing {
            let at = self.doc.children(pr).iter().rposition(|&c| self.doc.is_element(c) && matches!(self.doc.local_name(c), "rPr" | "alias" | "tag" | "id" | "lock" | "placeholder" | "temporary")).map_or(0, |i| i + 1);
            let element = self.doc.append_element(pr, &self.w("showingPlcHdr"));
            self.doc.detach(element);
            self.doc.insert(pr, at, element);
        }
    }

    fn w(&self, name: &str) -> String {
        format!("w:{name}")
    }

    fn wp(&self, name: &str) -> String {
        format!("wp:{name}")
    }

    /// Configure a `<w:drawing>`'s inner container as inline (`<wp:inline>`)
    /// or anchored (`<wp:anchor>`) with the specified floating properties.
    fn configure_drawing_anchor(&mut self, drawing: NodeId, anchor: Option<&ibis_doc_model::FloatingAnchor>) {
        let holder = match self.doc.children(drawing).iter().copied().find(|&n| self.doc.is_element(n) && matches!(self.doc.local_name(n), "inline" | "anchor")) {
            Some(h) => h,
            None => return,
        };

        if let Some(f) = anchor {
            // Convert or update to wp:anchor
            self.doc.rename(holder, &self.wp("anchor"));
            self.doc.set_attr(holder, "distT", &f.dist_t.to_string());
            self.doc.set_attr(holder, "distB", &f.dist_b.to_string());
            self.doc.set_attr(holder, "distL", &f.dist_l.to_string());
            self.doc.set_attr(holder, "distR", &f.dist_r.to_string());
            self.doc.set_attr(holder, "simplePos", "0");
            self.doc.set_attr(holder, "relativeHeight", &f.relative_height.to_string());
            self.doc.set_attr(holder, "behindDoc", if f.behind_doc { "1" } else { "0" });
            self.doc.set_attr(holder, "locked", if f.locked { "1" } else { "0" });
            self.doc.set_attr(holder, "layoutInCell", if f.layout_in_cell { "1" } else { "0" });
            self.doc.set_attr(holder, "allowOverlap", if f.allow_overlap { "1" } else { "0" });

            // CT_Anchor starts with simplePos, positionH and positionV: Word does not open a file with them in another order, or with one twice.
            let simple_pos = match self.doc.child(holder, "simplePos") {
                Some(n) => n,
                None => {
                    let name = self.wp("simplePos");
                    self.doc.append_element(holder, &name)
                }
            };
            self.doc.detach(simple_pos);
            self.doc.insert(holder, 0, simple_pos);
            self.doc.set_attr(simple_pos, "x", "0");
            self.doc.set_attr(simple_pos, "y", "0");
            let across = AnchorPlace { relative: if f.relative_h.is_empty() { "column".to_string() } else { f.relative_h.clone() }, align: f.align_h.clone(), offset: f.offset_x };
            let down = AnchorPlace { relative: if f.relative_v.is_empty() { "paragraph".to_string() } else { f.relative_v.clone() }, align: f.align_v.clone(), offset: f.offset_y };
            let places = [("positionH", across), ("positionV", down)];
            // Moved on one axis, both are written as they are drawn: a place in percent, which is not drawn, would take the other elsewhere.
            let moved = places.iter().any(|(name, place)| Self::anchor_place_slot(self.doc, holder, name).is_some_and(|slot| AnchorPlace::of(self.doc, slot, name) != *place));
            let mut after = simple_pos;
            for (name, place) in &places {
                after = self.set_anchor_place(holder, name, after, place, !moved);
            }

            // 4. wrap element
            // Detach any existing wrap elements
            for child in self.doc.children(holder).to_vec() {
                if self.doc.is_element(child) && matches!(self.doc.local_name(child), "wrapSquare" | "wrapTight" | "wrapThrough" | "wrapTopAndBottom" | "wrapNone") {
                    self.doc.detach(child);
                }
            }
            // Construct new wrap element
            let wrap_text = f.wrap_text.as_deref().unwrap_or("bothSides");
            let wrap_elem = match f.wrap.as_str() {
                "tight" => {
                    let name = self.wp("wrapTight");
                    let w = self.doc.append_element(holder, &name);
                    self.doc.detach(w);
                    self.doc.set_attr(w, "wrapText", wrap_text);
                    self.append_wrap_polygon(w, f.wrap_polygon.as_ref());
                    w
                }
                "through" => {
                    let name = self.wp("wrapThrough");
                    let w = self.doc.append_element(holder, &name);
                    self.doc.detach(w);
                    self.doc.set_attr(w, "wrapText", wrap_text);
                    self.append_wrap_polygon(w, f.wrap_polygon.as_ref());
                    w
                }
                "topAndBottom" => {
                    let name = self.wp("wrapTopAndBottom");
                    let w = self.doc.append_element(holder, &name);
                    self.doc.detach(w);
                    w
                }
                "none" => {
                    let name = self.wp("wrapNone");
                    let w = self.doc.append_element(holder, &name);
                    self.doc.detach(w);
                    w
                }
                _ => {
                    // "square" or default
                    let name = self.wp("wrapSquare");
                    let w = self.doc.append_element(holder, &name);
                    self.doc.detach(w);
                    self.doc.set_attr(w, "wrapText", wrap_text);
                    w
                }
            };
            // Place wrap element before docPr (or after effectExtent/extent)
            let doc_pr = self.doc.children(holder).iter().copied().find(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "docPr");
            if let Some(dp) = doc_pr {
                self.doc.insert_before(dp, wrap_elem);
            } else {
                let end = self.doc.children(holder).len();
                self.doc.insert(holder, end, wrap_elem);
            }
        } else {
            // Convert to wp:inline
            self.doc.rename(holder, &self.wp("inline"));
            self.doc.set_attr(holder, "distT", "0");
            self.doc.set_attr(holder, "distB", "0");
            self.doc.set_attr(holder, "distL", "0");
            self.doc.set_attr(holder, "distR", "0");
            for attr in ["simplePos", "relativeHeight", "behindDoc", "locked", "layoutInCell", "allowOverlap"] {
                self.doc.remove_attr(holder, attr);
            }
            // Detach anchor-specific children
            for name in ["positionH", "positionV"] {
                if let Some(slot) = Self::anchor_place_slot(self.doc, holder, name) {
                    self.doc.detach(slot);
                }
            }
            for child in self.doc.children(holder).to_vec() {
                if self.doc.is_element(child) && matches!(self.doc.local_name(child), "simplePos" | "wrapSquare" | "wrapTight" | "wrapThrough" | "wrapTopAndBottom" | "wrapNone" | "sizeRelH" | "sizeRelV") {
                    self.doc.detach(child);
                }
            }
        }
    }

    /// The child of an anchor its `name` (`wp:positionH`, `wp:positionV`) is in: the element itself, or the `mc:AlternateContent` Word puts a place in percent
    /// (`wp14:pctPosHOffset`) in.
    fn anchor_place_slot(doc: &XmlDocument, holder: NodeId, name: &str) -> Option<NodeId> {
        doc.child(holder, name).or_else(|| doc.children_named(holder, "AlternateContent").find(|&n| doc.elements(n).any(|branch| doc.child(branch, name).is_some())))
    }

    /// Whether `slot` (`anchor_place_slot`) is a place in percent, in an `mc:AlternateContent` or not.
    fn is_percent_place(&self, slot: NodeId) -> bool {
        self.doc.descendants(slot).into_iter().any(|n| self.doc.is_element(n) && matches!(self.doc.local_name(n), "pctPosHOffset" | "pctPosVOffset"))
    }

    /// `place` written as the `name` (`positionH`, `positionV`) of an anchor, after its child `after`; the child it is in is returned. One that says `place` already is
    /// kept as it is; any other is replaced, and with `keep_percent` off one in percent too.
    fn set_anchor_place(&mut self, holder: NodeId, name: &str, after: NodeId, place: &AnchorPlace, keep_percent: bool) -> NodeId {
        let slot = match Self::anchor_place_slot(self.doc, holder, name) {
            Some(slot) if AnchorPlace::of(self.doc, slot, name) == *place && (keep_percent || !self.is_percent_place(slot)) => slot,
            old => {
                if let Some(slot) = old {
                    self.doc.detach(slot);
                }
                let position = self.wp(name);
                let position = self.doc.append_element(holder, &position);
                self.doc.set_attr(position, "relativeFrom", &place.relative);
                let (child, text) = match &place.align {
                    Some(align) => ("align", align.clone()),
                    None => ("posOffset", place.offset.to_string()),
                };
                let child = self.wp(child);
                let child = self.doc.append_element(position, &child);
                self.doc.set_text(child, &text);
                position
            }
        };
        self.doc.detach(slot);
        self.doc.insert_after(after, slot);
        slot
    }

    fn append_wrap_polygon(&mut self, wrap_elem: NodeId, polygon: Option<&ibis_doc_model::WrapPolygon>) {
        let default_poly = ibis_doc_model::WrapPolygon::default_rect_21600();
        let poly = polygon.unwrap_or(&default_poly);
        let poly_name = self.wp("wrapPolygon");
        let poly_node = self.doc.append_element(wrap_elem, &poly_name);
        self.doc.set_attr(poly_node, "edited", if poly.edited { "1" } else { "0" });
        let start_name = self.wp("start");
        let start_node = self.doc.append_element(poly_node, &start_name);
        self.doc.set_attr(start_node, "x", &poly.start.x.to_string());
        self.doc.set_attr(start_node, "y", &poly.start.y.to_string());
        let line_name = self.wp("lineTo");
        for pt in &poly.line_to {
            let line_node = self.doc.append_element(poly_node, &line_name);
            self.doc.set_attr(line_node, "x", &pt.x.to_string());
            self.doc.set_attr(line_node, "y", &pt.y.to_string());
        }
    }

    fn resolve_nodes(&mut self) {
        let Some(root) = self.doc.root_element() else { return };
        let mut elem_children: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
        let mut lookup = |path: &[u32]| -> Option<NodeId> {
            let mut at = root;
            for &index in path {
                let list = elem_children.entry(at).or_insert_with(|| self.doc.elements(at).collect());
                at = *list.get(index as usize)?;
            }
            Some(at)
        };
        for (id, source) in &self.map.paragraphs {
            if source.part == self.part
                && let Some(node) = lookup(&source.path)
            {
                self.nodes.insert(*id, node);
            }
        }
        for (id, source) in &self.map.tables {
            if source.part == self.part
                && let Some(node) = lookup(&source.path)
            {
                self.nodes.insert(*id, node);
            }
        }
    }

    fn shape_group_of(
        groups: &[ibis_doc_model::ShapeGroup],
        id: ibis_doc_model::ShapeId,
    ) -> Option<&ibis_doc_model::ShapeGroup> {
        groups.iter().find(|g| g.contains_shape(id))
    }

    fn paragraph_group_changed(&self, old: &FlowParagraph, new: &FlowParagraph) -> bool {
        if self.old_shape_groups == self.new_shape_groups {
            return false;
        }
        let check = |p: &FlowParagraph| {
            p.runs.iter().any(|r| {
                if let FlowRunKind::Shape(s) = &r.kind {
                    Self::shape_group_of(self.old_shape_groups, s.id)
                        != Self::shape_group_of(self.new_shape_groups, s.id)
                } else {
                    false
                }
            })
        };
        check(old) || check(new)
    }

    /// Write the changes of a list of blocks.
    // limit-ok: walks the document model, whose tables nest at most `MAX_TABLE_NESTING` (readers and commands keep to it)
    fn list(&mut self, old: &[Block], new: &[Block]) -> Result<(), Error> {
        // Blocks gone.
        let mut new_by_id: HashMap<u32, &Block> = HashMap::with_capacity(new.len());
        for b in new {
            new_by_id.entry(block_id(b)).or_insert(b);
        }
        for (j, b) in old.iter().enumerate() {
            let id = block_id(b);
            if !new_by_id.contains_key(&id) {
                if self.new_blocks.contains_key(&id) {
                    return Err(unsupported("段落の移動"));
                }
                let node = *self.nodes.get(&id).ok_or_else(|| unsupported("元の場所が分からない段落の削除"))?;
                // A join (#221, Word's measured rule): the paragraph before is kept with the text of this one after its own, and the
                // paragraph left has this one's paraId (the one before is gone) and a new textId. A paragraph with no text is deleted,
                // not joined (not measured).
                if let (Block::Paragraph(gone), Some(Block::Paragraph(before))) = (b, j.checked_sub(1).map(|j| &old[j]))
                    && !gone.runs.is_empty()
                    && let Some(Block::Paragraph(after)) = new_by_id.get(&before.id).copied()
                    && after.text() == before.text() + &gone.text()
                    && let Some(&kept) = self.nodes.get(&before.id)
                    && let Some((_, gone_id)) = para_id_attr(self.doc, node, "paraId")
                    && para_id_attr(self.doc, kept, "paraId").is_some()
                {
                    self.set_para_attr(kept, "paraId", &gone_id);
                    let fresh = self.fresh_text_id();
                    self.set_para_attr(kept, "textId", &fresh);
                }
                self.doc.detach(node);
            }
        }
        // The blocks kept are in their order.
        let old_order: HashMap<u32, usize> = old.iter().enumerate().map(|(i, b)| (block_id(b), i)).collect();
        let kept: Vec<usize> = new.iter().filter_map(|b| old_order.get(&block_id(b)).copied()).collect();
        // Moved blocks (a heading and what is under it moved): their elements are put in
        // the new order once all are written.
        let reordered = kept.windows(2).any(|w| w[0] >= w[1]);
        if kept.is_empty() && !new.is_empty() && self.empty_parent.is_none() {
            return Err(unsupported("段落をすべて置き換える変更"));
        }
        let first_old_para: Option<&FlowParagraph> = new.iter().find_map(|b| match self.old_blocks.get(&block_id(b)) {
            Some(Block::Paragraph(t)) if old_order.contains_key(&t.id) => Some(t),
            _ => None,
        });
        let mut last_old_para: Option<&FlowParagraph> = None;
        let mut previous: Option<NodeId> = None;
        let mut holders: HashMap<u32, NodeId> = HashMap::new();
        for (i, block) in new.iter().enumerate() {
            let id = block_id(block);
            let node = match (self.old_blocks.get(&id).copied().filter(|_| old_order.contains_key(&id)), block) {
                (Some(Block::Paragraph(was)), Block::Paragraph(p)) => {
                    last_old_para = Some(was);
                    let node = *self.nodes.get(&id).ok_or_else(|| unsupported("元の場所が分からない段落の変更"))?;
                    if was != p || self.paragraph_group_changed(was, p) {
                        let source = &self.map.paragraphs[&id];
                        self.paragraph(node, was, p, &source.atoms)?;
                    }
                    node
                }
                (Some(Block::Table(was)), Block::Table(t)) => {
                    let node = *self.nodes.get(&id).ok_or_else(|| unsupported("元の場所が分からない表の変更"))?;
                    if was != t {
                        self.table(node, was, t)?;
                    }
                    node
                }
                (None, Block::Table(t)) => {
                    // A new table: its cells' paragraphs are written from the
                    // nearest paragraph of the list (their formatting then
                    // set to the new paragraphs').
                    let template = last_old_para.or(first_old_para);
                    // No paragraph to copy (a new header): the cells' paragraphs are
                    // written from nothing.
                    if template.is_none() && self.empty_parent.is_none() {
                        return Err(unsupported("段落の無い場所への表の追加"));
                    }
                    let node = self.new_table(t, template)?;
                    match previous {
                        Some(prev) => self.doc.insert_after(prev, node),
                        None => match new[i + 1..].iter().find_map(|b| self.nodes.get(&block_id(b)).copied().filter(|_| old_order.contains_key(&block_id(b)))) {
                            Some(next) => self.doc.insert_before(next, node),
                            None => {
                                let parent = self.empty_parent.ok_or_else(|| unsupported("表の追加"))?;
                                let end = self.doc.children(parent).len();
                                self.doc.insert(parent, end, node);
                            }
                        },
                    }
                    node
                }
                (None, Block::Paragraph(p)) => {
                    // A new paragraph: a copy of its neighbour's element
                    // (the paragraph it was split from), written over.
                    let template = last_old_para.or(first_old_para);
                    let Some(template) = template else {
                        // No paragraph to copy (a new header): a new element,
                        // written from nothing.
                        let Some(parent) = self.empty_parent else { return Err(unsupported("表の隣への段落の追加")) };
                        let name = self.w("p");
                        let node = self.doc.append_element(parent, &name);
                        self.doc.detach(node);
                        match previous {
                            Some(prev) => self.doc.insert_after(prev, node),
                            None => {
                                let end = self.doc.children(parent).len();
                                self.doc.insert(parent, end, node);
                            }
                        }
                        let blank = FlowParagraph { id: p.id, ..FlowParagraph::default() };
                        self.paragraph(node, &blank, p, &[])?;
                        self.written.insert(id, node);
                        previous = Some(node);
                        continue;
                    };
                    let source = &self.map.paragraphs[&template.id];
                    let original = self.pristine.by_path(&source.path).ok_or_else(|| unsupported("段落の追加"))?;
                    if let Some(Block::Paragraph(was))=self.old_blocks.get(&p.id).copied() {
                        // Horizontal cell merge: the source cell was removed,
                        // but its original paragraph XML must move intact.
                        let node=*self.nodes.get(&p.id).ok_or_else(||unsupported("セル内段落の移動"))?;
                        let source_map=&self.map.paragraphs[&p.id];
                        let source_original=self.pristine.by_path(&source_map.path).ok_or_else(||unsupported("セル内段落の移動"))?;
                        let source_cell=self.doc.parent(node).filter(|&n|self.doc.local_name(n)=="tc");
                        let original_cell=self.pristine.parent(source_original).filter(|&n|self.pristine.local_name(n)=="tc");
                        let target_cell=self.pristine.parent(original).filter(|&n|self.pristine.local_name(n)=="tc");
                        let same_row=original_cell.zip(target_cell).is_some_and(|(a,b)|self.pristine.parent(a)==self.pristine.parent(b));
                        if same_row && source_cell.is_some_and(|c|self.doc.parent(c).is_none()) {
                            let prev=previous.ok_or_else(||unsupported("先頭へのセル内段落の移動"))?;
                            self.doc.detach(node);
                            if was!=p {self.paragraph(node,was,p,&source_map.atoms)?;}
                            self.doc.insert_after(prev,node);
                            previous=Some(node);
                            continue;
                        }
                        return Err(unsupported("複雑なセル内段落の移動"));
                    }
                    let node = self.doc.import(self.pristine, original);
                    self.renew_para_ids(node);
                    // A split (#221): which of the parts keeps the paragraph's paraId. `holders` has, for each paragraph copied from,
                    // the element that has its paraId now (a paragraph split into several).
                    if let Some(&first) = self.nodes.get(&template.id)
                        && let Some(Block::Paragraph(first_now)) = new_by_id.get(&template.id).copied()
                    {
                        let holder = holders.get(&template.id).copied().unwrap_or(first);
                        let holder_text_empty = if holder == first { first_now.text().is_empty() } else { false };
                        let kept = self.split_para_ids(holder, node, p.text().is_empty(), holder_text_empty, first_now.text() == template.text());
                        holders.insert(template.id, kept);
                    }
                    match previous {
                        Some(prev) => self.doc.insert_after(prev, node),
                        None => {
                            let next = new[i + 1..].iter().find_map(|b| self.nodes.get(&block_id(b)).copied().filter(|_| old_order.contains_key(&block_id(b))));
                            let next = next.ok_or_else(|| unsupported("段落の追加"))?;
                            self.doc.insert_before(next, node);
                        }
                    }
                    self.write_copy(node, template, p, &source.atoms)?;
                    node
                }
                _ => return Err(unsupported("段落と表の入れ替え")),
            };
            self.written.insert(id, node);
            previous = Some(node);
        }
        if reordered {
            // The elements of the blocks, in the new order, one after the other where the first
            // of them was; refused when something else sits between them.
            let nodes: Vec<NodeId> = new.iter().filter_map(|b| self.written.get(&block_id(b)).copied()).collect();
            let parent = nodes.first().and_then(|&n| self.doc.parent(n)).ok_or_else(|| unsupported("段落の並べ替え"))?;
            let children = self.doc.children(parent).to_vec();
            let positions: Vec<usize> = nodes.iter().filter_map(|n| children.iter().position(|c| c == n)).collect();
            if positions.len() != nodes.len() || nodes.iter().any(|&n| self.doc.parent(n) != Some(parent)) {
                return Err(unsupported("段落の並べ替え"));
            }
            let (low, high) = (*positions.iter().min().unwrap(), *positions.iter().max().unwrap());
            if high - low + 1 != nodes.len() {
                return Err(unsupported("段落の並べ替え"));
            }
            for &n in &nodes {
                self.doc.detach(n);
            }
            for (k, &n) in nodes.iter().enumerate() {
                self.doc.insert(parent, low + k, n);
            }
        }
        Ok(())
    }

    /// The sections' `w:sectPr` after the body was written: what changed in
    /// each (its page, page numbers, first page) and the references to its
    /// headers and footers (`wanted`, in order: a relationship, or none).
    fn sections(&mut self, base: &FlowDocument, cur: &FlowDocument, wanted: &[(u32, [Option<String>; 6])]) -> Result<(), Error> {
        let old_sections: HashMap<u32, (ibis_doc_model::SectionBreak, Option<std::sync::Arc<ibis_doc_model::SectionSetup>>)> =
            base.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some((p.id, (p.section_break, p.section.clone()))) } else { None }).collect();
        let mut cur_paras: HashMap<u32, &FlowParagraph> = HashMap::with_capacity(cur.body.len());
        for b in &cur.body {
            if let Block::Paragraph(p) = b {
                cur_paras.entry(p.id).or_insert(p);
            }
        }
        // The relationship each kind resolves to before each section.
        let mut resolved: [Option<String>; 6] = Default::default();
        for (id, refs) in wanted {
            let (sect, old, new, changed) = if *id == 0 {
                let body = self.doc.by_path(&self.map.body_path).ok_or_else(|| unsupported("セクションの変更"))?;
                let sect = match self.doc.child(body, "sectPr") {
                    Some(s) => s,
                    None => self.doc.append_element(body, "w:sectPr"),
                };
                let changed = last_view(base) != last_view(cur) || base.linked != cur.linked || PartKind::ALL.iter().any(|k| !cur.linked[k.index()] && self.map.section_parts.get(&(0, k.index())).is_none());
                (sect, last_view(base), last_view(cur), changed)
            } else {
                let Some(&p) = cur_paras.get(id) else { continue };
                let Some(setup) = &p.section else { continue };
                let node = self.written.get(id).or_else(|| self.nodes.get(id)).copied().ok_or_else(|| unsupported("セクションの変更"))?;
                let Some(sect) = self.doc.child(node, "pPr").and_then(|ppr| self.doc.child(ppr, "sectPr")) else { return Err(unsupported("セクションの変更")) };
                // A new break's sectPr is a copy of the last section's.
                let (old, changed) = match old_sections.get(id) {
                    Some((_, Some(was))) => (section_view(was), **was != **setup),
                    _ => (last_view(base), true),
                };
                (sect, old, section_view(setup), changed)
            };
            if changed {
                self.write_sect(sect, &old, &new)?;
                for kind in PartKind::ALL {
                    let k = kind.index();
                    let existing = self.reference(sect, kind);
                    match &refs[k] {
                        Some(rid) if existing.as_ref() != Some(rid) => self.set_reference(sect, kind, Some(rid)),
                        None if existing.is_some() && existing != resolved[k] => self.set_reference(sect, kind, None),
                        _ => {}
                    }
                }
            }
            for k in 0..6 {
                if refs[k].is_some() {
                    resolved[k].clone_from(&refs[k]);
                }
            }
        }
        // The breaks: how each section starts (its w:type) is the break
        // after the section before (the model's, on that one's last
        // paragraph), written where that changed or either is new.
        let ids = ibis_doc_model::flow_command::sections(cur);
        for k in 1..ids.len() {
            let (prev, id) = (ids[k - 1], ids[k]);
            let want = cur_paras.get(&prev).filter(|p| p.section.is_some()).map(|p| p.section_break).unwrap_or_default();
            let was = old_sections.get(&prev).filter(|(_, s)| s.is_some()).map(|(b, _)| *b);
            let existed = id == 0 || old_sections.get(&id).is_some_and(|(_, s)| s.is_some());
            if was == Some(want) && existed {
                continue;
            }
            let sect = if id == 0 {
                self.doc.by_path(&self.map.body_path).and_then(|body| self.doc.child(body, "sectPr"))
            } else {
                self.written.get(&id).or_else(|| self.nodes.get(&id)).copied().and_then(|node| self.doc.child(node, "pPr")).and_then(|ppr| self.doc.child(ppr, "sectPr"))
            };
            let Some(sect) = sect else { continue };
            use ibis_doc_model::SectionBreak;
            let value = match want {
                SectionBreak::Continuous => Some("continuous"),
                SectionBreak::OddPage => Some("oddPage"),
                SectionBreak::EvenPage => Some("evenPage"),
                SectionBreak::NextColumn => Some("nextColumn"),
                _ => None,
            };
            const SECT_ORDER: &[&str] = &["headerReference", "footerReference", "footnotePr", "endnotePr", "type", "pgSz", "pgMar", "paperSrc", "pgBorders", "lnNumType", "pgNumType", "cols", "formProt", "vAlign", "noEndnote", "titlePg", "textDirection", "bidi", "rtlGutter", "docGrid", "printerSettings", "sectPrChange"];
            self.val(sect, "type", value, SECT_ORDER);
        }
        Ok(())
    }

    /// The relationship a section's reference of `kind` names.
    fn reference(&self, sect: NodeId, kind: PartKind) -> Option<String> {
        let name = if kind.is_footer() { "footerReference" } else { "headerReference" };
        let wanted = kind.reference_type();
        self.doc
            .elements(sect)
            .find(|&e| self.doc.namespace(e) == Some(W_NS) && self.doc.local_name(e) == name && word_attr_name(self.doc, e, "type").and_then(|a| self.doc.attr(e, a)).unwrap_or("default") == wanted)
            .and_then(|e| namespace_attr_name(self.doc, e, "http://schemas.openxmlformats.org/officeDocument/2006/relationships", "id").and_then(|a| self.doc.attr(e, a)).map(str::to_string))
    }

    /// Point a section's reference of `kind` at relationship `rid`, or
    /// remove it.
    fn set_reference(&mut self, sect: NodeId, kind: PartKind, rid: Option<&str>) {
        let name = if kind.is_footer() { "footerReference" } else { "headerReference" };
        let wanted = kind.reference_type();
        let existing: Vec<NodeId> = self.doc.elements(sect).filter(|&e| self.doc.local_name(e) == name && self.doc.attr_local(e, "type").unwrap_or("default") == wanted).collect();
        for e in existing {
            self.doc.detach(e);
        }
        if let Some(rid) = rid {
            // References come first.
            let at = self.doc.children(sect).iter().position(|&c| self.doc.is_element(c) && !matches!(self.doc.local_name(c), "headerReference" | "footerReference")).unwrap_or(self.doc.children(sect).len());
            let e = self.doc.insert_element(sect, at, &format!("w:{name}"));
            self.doc.set_attr(e, "w:type", wanted);
            // A file of another program may not declare the relationships' namespace anywhere above: the reference declares it (an undeclared `r:` is not XML, and Word cannot open the file).
            let r = match self.doc.lookup_prefix(sect, "http://schemas.openxmlformats.org/officeDocument/2006/relationships") {
                Some(r) => r,
                None => {
                    self.doc.set_attr(e, "xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships");
                    "r".into()
                }
            };
            self.doc.set_attr(e, &format!("{r}:id"), rid);
        }
    }

    /// Write what differs between two settings of a section into its
    /// `w:sectPr`: the paper, the margins, the page numbers and the first
    /// page's own header.
    // limit-ok: it calls itself once, for the setup before a tracked change, whose own change is the same as the old one's (not written)
    fn write_sect(&mut self, sect: NodeId, old: &SectView, new: &SectView) -> Result<(), Error> {
        const SECT_ORDER: &[&str] = &["headerReference", "footerReference", "footnotePr", "endnotePr", "type", "pgSz", "pgMar", "paperSrc", "pgBorders", "lnNumType", "pgNumType", "cols", "formProt", "vAlign", "noEndnote", "titlePg", "textDirection", "bidi", "rtlGutter", "docGrid", "printerSettings", "sectPrChange"];
        // The section as it was, for the page setup before a tracked change (#396 S6).
        let was = (old.revision != new.revision && new.revision.is_some()).then(|| self.doc.deep_clone(sect));
        let (a, b) = (&old.page, &new.page);
        // (見開きページ and とじしろの位置 are the settings', written apart.)
        let same_rest = ibis_doc_model::PageSetup { size: a.size, top: a.top, right: a.right, bottom: a.bottom, left: a.left, top_exact: a.top_exact, bottom_exact: a.bottom_exact, header: a.header, footer: a.footer, first_page: a.first_page, gutter: a.gutter, v_align: a.v_align, mirror_margins: a.mirror_margins, gutter_at_top: a.gutter_at_top, multiple_pages: a.multiple_pages, book_fold_sheets: a.book_fold_sheets, footnotes: a.footnotes, endnotes: a.endnotes, direction: a.direction, line_numbers: a.line_numbers, columns: a.columns, borders: a.borders, borders_from_text: a.borders_from_text, line_pitch: a.line_pitch, char_space: a.char_space, doc_grid_type: a.doc_grid_type, drawing_grid: a.drawing_grid, ..*b } == *a;
        if !same_rest {
            return Err(unsupported("ページ設定の変更"));
        }
        let tw = |v: i64| (v / 635).to_string();
        if a.size != b.size {
            let e = self.ensure(sect, "pgSz", SECT_ORDER);
            self.doc.set_attr(e, "w:w", &tw(b.size.width));
            self.doc.set_attr(e, "w:h", &tw(b.size.height));
            if b.size.width > b.size.height {
                self.doc.set_attr(e, "w:orient", "landscape");
            } else {
                self.doc.remove_attr(e, "w:orient");
            }
        }
        let signed = |v: i64, exact: bool| if exact { -v } else { v };
        let margins = [
            (signed(a.top, a.top_exact), signed(b.top, b.top_exact), "w:top"),
            (a.right, b.right, "w:right"),
            (signed(a.bottom, a.bottom_exact), signed(b.bottom, b.bottom_exact), "w:bottom"),
            (a.left, b.left, "w:left"),
            (a.header, b.header, "w:header"),
            (a.footer, b.footer, "w:footer"),
            (a.gutter, b.gutter, "w:gutter"),
        ];
        if margins.iter().any(|(x, y, _)| x != y) {
            let e = self.ensure(sect, "pgMar", SECT_ORDER);
            for (x, y, name) in margins {
                if x != y || self.doc.attr(e, name).is_none() {
                    self.doc.set_attr(e, name, &tw(y));
                }
            }
            if self.doc.attr(e, "w:gutter").is_none() {
                self.doc.set_attr(e, "w:gutter", "0");
            }
        }
        if old.restart != new.restart || old.format != new.format || old.chapter != new.chapter || (new.restart && a.first_page != b.first_page) {
            let e = self.ensure(sect, "pgNumType", SECT_ORDER);
            if new.restart {
                self.doc.set_attr(e, "w:start", &b.first_page.to_string());
            } else {
                self.doc.remove_attr(e, "w:start");
            }
            match &new.format {
                Some(f) => self.doc.set_attr(e, "w:fmt", f),
                None => self.doc.remove_attr(e, "w:fmt"),
            }
            match &new.chapter {
                Some((level, sep)) => {
                    self.doc.set_attr(e, "w:chapStyle", &level.to_string());
                    self.doc.set_attr(e, "w:chapSep", sep);
                }
                None => {
                    self.doc.remove_attr(e, "w:chapStyle");
                    self.doc.remove_attr(e, "w:chapSep");
                }
            }
            if self.doc.attributes(e).is_empty() {
                self.doc.detach(e);
            }
        }
        if old.title_page != new.title_page {
            self.toggle(sect, &["titlePg"], new.title_page.then_some(true), SECT_ORDER);
        }
        for (name, x, y) in [("footnotePr", a.footnotes, b.footnotes), ("endnotePr", a.endnotes, b.endnotes)] {
            if x == y {
                continue;
            }
            // pos, numFmt, numStart, numRestart (CT_FtnProps / CT_EdnProps).
            let e = self.ensure(sect, name, SECT_ORDER);
            for child in ["pos", "numFmt", "numStart", "numRestart"] {
                let found: Vec<_> = self.doc.children_named(e, child).collect();
                for c in found {
                    self.doc.detach(c);
                }
            }
            // A format written by a pattern stays while the format is not the change, and goes with it: one left would be what Word shows (K0360).
            let mut alternates = number_format_alternates(self.doc, e);
            if x.format != y.format {
                for a in alternates.drain(..) {
                    self.doc.detach(a);
                }
            }
            let pos = match y.position {
                ibis_doc_model::NotePosition::PageBottom => "pageBottom",
                ibis_doc_model::NotePosition::BeneathText => "beneathText",
                ibis_doc_model::NotePosition::SectionEnd => "sectEnd",
                ibis_doc_model::NotePosition::DocumentEnd => "docEnd",
            };
            let restart = match y.restart {
                ibis_doc_model::NoteRestart::Continuous => "continuous",
                ibis_doc_model::NoteRestart::EachSection => "eachSect",
                ibis_doc_model::NoteRestart::EachPage => "eachPage",
            };
            let values = [("pos", pos.to_string()), ("numFmt", y.format.ooxml().to_string()), ("numStart", y.start.to_string()), ("numRestart", restart.to_string())];
            for (i, (child, value)) in values.iter().enumerate() {
                if *child == "numFmt" && !alternates.is_empty() {
                    continue;
                }
                let c = self.doc.insert_element(e, i, &format!("w:{child}"));
                self.doc.set_attr(c, "w:val", value);
            }
        }
        if a.direction != b.direction {
            let value = match b.direction {
                ibis_doc_model::CellDirection::TbRl => Some("tbRl"),
                ibis_doc_model::CellDirection::TbRlV => Some("tbRlV"),
                ibis_doc_model::CellDirection::BtLr => Some("btLr"),
                ibis_doc_model::CellDirection::TbLrV => Some("tbLrV"),
                ibis_doc_model::CellDirection::LrTbV => Some("lrTbV"),
                ibis_doc_model::CellDirection::LrTb => None,
            };
            match value {
                Some(v) => {
                    let e = self.ensure(sect, "textDirection", SECT_ORDER);
                    self.doc.set_attr(e, "w:val", v);
                }
                None => {
                    let found = self.doc.children_named(sect, "textDirection").next();
                    if let Some(e) = found {
                        self.doc.detach(e);
                    }
                }
            }
        }
        if a.v_align != b.v_align {
            let value = match b.v_align {
                ibis_doc_model::PageVAlign::Top => None,
                ibis_doc_model::PageVAlign::Center => Some("center"),
                ibis_doc_model::PageVAlign::Bottom => Some("bottom"),
                ibis_doc_model::PageVAlign::Both => Some("both"),
            };
            match value {
                Some(v) => {
                    let e = self.ensure(sect, "vAlign", SECT_ORDER);
                    self.doc.set_attr(e, "w:val", v);
                }
                None => {
                    let found = self.doc.children_named(sect, "vAlign").next();
                    if let Some(e) = found {
                        self.doc.detach(e);
                    }
                }
            }
        }
        if a.line_numbers != b.line_numbers {
            match b.line_numbers {
                Some(ln) => {
                    let e = self.ensure(sect, "lnNumType", SECT_ORDER);
                    // Always written: a missing w:countBy is 0, no numbering at all (Word; #140), so one of 1 must say so.
                    self.doc.set_attr(e, "w:countBy", &ln.count_by.max(1).to_string());
                    if ln.start != 1 {
                        self.doc.set_attr(e, "w:start", &(ln.start - 1).to_string());
                    } else {
                        self.doc.remove_attr(e, "w:start");
                    }
                    if ln.distance > 0 {
                        // Whole twips (1 twip = 635 EMU), to the nearest.
                        self.doc.set_attr(e, "w:distance", &((ln.distance + 317) / 635).to_string());
                    } else {
                        self.doc.remove_attr(e, "w:distance");
                    }
                    match ln.restart {
                        ibis_doc_model::LineNumberRestart::NewSection => {
                            self.doc.set_attr(e, "w:restart", "newSection");
                        }
                        ibis_doc_model::LineNumberRestart::Continuous => {
                            self.doc.set_attr(e, "w:restart", "continuous");
                        }
                        ibis_doc_model::LineNumberRestart::NewPage => {
                            self.doc.remove_attr(e, "w:restart");
                        }
                    }
                }
                None => {
                    let found = self.doc.children_named(sect, "lnNumType").next();
                    if let Some(e) = found {
                        self.doc.detach(e);
                    }
                }
            }
        }
        if a.columns != b.columns {
            let e = self.ensure(sect, "cols", SECT_ORDER);
            if b.columns.count > 1 {
                self.doc.set_attr(e, "w:num", &b.columns.count.to_string());
            } else {
                self.doc.remove_attr(e, "w:num");
            }
            if b.columns.space > 0 {
                self.doc.set_attr(e, "w:space", &tw(b.columns.space));
            } else {
                self.doc.remove_attr(e, "w:space");
            }
            if b.columns.separator && b.columns.count > 1 {
                self.doc.set_attr(e, "w:sep", "1");
            } else {
                self.doc.remove_attr(e, "w:sep");
            }
            let col_children: Vec<NodeId> = self.doc.children_named(e, "col").collect();
            for c in col_children {
                self.doc.detach(c);
            }
            if let Some(widths) = &b.columns.widths {
                if b.columns.count > 1 {
                    self.doc.set_attr(e, "w:equalWidth", "0");
                    let n = (b.columns.count as usize).clamp(1, ibis_doc_model::PageColumns::MAX);
                    for (i, &(w, sp)) in widths[..n].iter().enumerate() {
                        let col = self.doc.insert_element(e, i, "w:col");
                        self.doc.set_attr(col, "w:w", &tw(w));
                        if sp > 0 {
                            self.doc.set_attr(col, "w:space", &tw(sp));
                        }
                    }
                } else {
                    self.doc.remove_attr(e, "w:equalWidth");
                }
            } else {
                self.doc.remove_attr(e, "w:equalWidth");
            }
            if self.doc.attributes(e).is_empty() && self.doc.children(e).is_empty() {
                self.doc.detach(e);
            }
        }
        if a.borders != b.borders || a.borders_from_text != b.borders_from_text {
            const EDGES: &[&str] = &["top", "left", "bottom", "right"];
            if b.borders.iter().any(Option::is_some) {
                let e = self.ensure(sect, "pgBorders", SECT_ORDER);
                if b.borders_from_text {
                    self.doc.set_attr(e, "w:offsetFrom", "text");
                } else {
                    self.doc.remove_attr(e, "w:offsetFrom");
                }
                for (idx, edge_name) in [(0, "top"), (3, "left"), (2, "bottom"), (1, "right")] {
                    match &b.borders[idx] {
                        Some(border) => {
                            let edge = self.ensure(e, edge_name, EDGES);
                            if let Some(art) = border.art {
                                self.doc.set_attr(edge, "w:val", art.as_str());
                                self.doc.set_attr(edge, "w:sz", &(border.width / 12_700).to_string());
                                self.doc.set_attr(edge, "w:space", &(border.space / 12_700).to_string());
                                self.doc.set_attr(edge, "w:color", &format!("{:06X}", border.color.0));
                            } else {
                                self.doc.set_attr(edge, "w:val", paragraph_border_name(border.style));
                                self.doc.set_attr(edge, "w:sz", &((border.width * 8 + 6350) / 12_700).to_string());
                                self.doc.set_attr(edge, "w:space", &((border.space + 6350) / 12_700).to_string());
                                self.doc.set_attr(edge, "w:color", &format!("{:06X}", border.color.0));
                            }
                        }
                        None => {
                            self.remove_child(e, edge_name);
                        }
                    }
                }
            } else {
                let found = self.doc.children_named(sect, "pgBorders").next();
                if let Some(e) = found {
                    self.doc.detach(e);
                }
            }
        }
        if a.line_pitch != b.line_pitch || a.char_space != b.char_space || a.doc_grid_type != b.doc_grid_type {
            let is_default = b.doc_grid_type == ibis_doc_model::DocGridType::Default || (b.line_pitch.is_none() && b.char_space.is_none());
            if is_default {
                let found = self.doc.children_named(sect, "docGrid").next();
                if let Some(e) = found {
                    self.doc.set_attr(e, "w:type", "default");
                    self.doc.remove_attr(e, "w:linePitch");
                    self.doc.remove_attr(e, "w:charSpace");
                }
            } else {
                let e = self.ensure(sect, "docGrid", SECT_ORDER);
                let type_str = match b.doc_grid_type {
                    ibis_doc_model::DocGridType::Lines => "lines",
                    ibis_doc_model::DocGridType::LinesAndChars => "linesAndChars",
                    ibis_doc_model::DocGridType::SnapToChars => "snapToChars",
                    ibis_doc_model::DocGridType::Default => {
                        if b.char_space.is_some() {
                            "linesAndChars"
                        } else {
                            "lines"
                        }
                    }
                };
                self.doc.set_attr(e, "w:type", type_str);
                if let Some(pitch) = b.line_pitch {
                    self.doc.set_attr(e, "w:linePitch", &tw(pitch));
                } else {
                    self.doc.remove_attr(e, "w:linePitch");
                }
                if let Some(space) = b.char_space {
                    // ECMA-376 §17.6.5: charSpace is in 4096ths of a point
                    // (the reader in docx.rs converts it the same way).
                    let v = (space as f64 * 4096.0 / 12_700.0).round() as i64;
                    self.doc.set_attr(e, "w:charSpace", &v.to_string());
                } else {
                    self.doc.remove_attr(e, "w:charSpace");
                }
            }
        }
        if old.revision != new.revision {
            self.remove_child(sect, "sectPrChange");
            if let (Some(r), Some(inner)) = (&new.revision, was) {
                // The setup before written over the section as it was, its own change and headers left out.
                for name in ["headerReference", "footerReference", "sectPrChange"] {
                    self.remove_child(inner, name);
                }
                let before = SectView { page: r.before, revision: old.revision.clone(), ..old.clone() };
                self.write_sect(inner, old, &before)?;
                // The orientation before said outright, as Word writes it: a `w:pgSz` without it keeps the landscape when Word rejects the
                // change (Word 16.0.20625: the size went back, the orientation stayed).
                let orient = if r.before.size.width > r.before.size.height { "landscape" } else { "portrait" };
                let size = self.ensure(inner, "pgSz", SECT_ORDER);
                self.doc.set_attr(size, "w:orient", orient);
                let change = self.ensure(sect, "sectPrChange", SECT_ORDER);
                let id = self.next_revision_id();
                self.doc.set_attr(change, "w:id", &id.to_string());
                self.doc.set_attr(change, "w:author", &r.author);
                self.doc.set_attr(change, "w:date", &r.date);
                self.doc.insert(change, 0, inner);
            }
        }
        Ok(())
    }

    /// The `w:tr` of a table element, and each row's cells (`w:tc`), as the
    /// reader listed them.
    fn rows_of(doc: &XmlDocument, tbl: NodeId) -> Vec<(NodeId, Vec<NodeId>)> {
        doc.children_named(tbl, "tr")
            .map(|tr| {
                let mut cells = Vec::new();
                for n in doc.elements(tr) {
                    match doc.local_name(n) {
                        "tc" => cells.push(n),
                        "sdt" => {
                            if let Some(c) = doc.child(n, "sdtContent") {
                                cells.extend(doc.children_named(c, "tc"));
                            }
                        }
                        _ => {}
                    }
                }
                (tr, cells)
            })
            .collect()
    }

    /// Write a changed table into its element: rows and cells added (copies
    /// of their neighbours') and removed, the grid, the cells' properties,
    /// and their contents.
    fn table(&mut self, node: NodeId, was: &FlowTable, t: &FlowTable) -> Result<(), Error> {
        // The table's borders (K0151's 線種と網かけ, 表): the edges that changed are written in its own `w:tblBorders` (Word writes
        // the table's, over its style's: `val="nil"` or `none` for no line).
        // (The formatting before, for a recorded change, is read first: the borders written now are the change.)
        let sources = (was.format_revision != t.format_revision && t.format_revision.is_some()).then(|| self.table_format_sources(node));
        if was.borders != t.borders {
            self.table_borders(node, was, t);
        }
        self.table_props(node, was, t);
        let source = self.map.tables.get(&t.id).ok_or_else(|| unsupported("元の場所が分からない表の変更"))?;
        let pristine_tbl = self.pristine.by_path(&source.path).ok_or_else(|| unsupported("表の変更"))?;
        let pristine_rows = Self::rows_of(self.pristine, pristine_tbl);
        let rows = Self::rows_of(self.doc, node);
        if rows.len() != was.rows.len() || rows.iter().zip(&was.rows).any(|((_, c), r)| c.len() != r.cells.len()) {
            return Err(unsupported("読み込みと形の合わない表の変更"));
        }
        if was.columns != t.columns {
            self.grid(node, &t.columns);
            // A column added (Word's Columns.Add): the table's width is its columns' (K0158 D6).
            if let Some(ibis_doc_model::PreferredWidth::Fixed(_)) = t.autofit.as_ref().map(|f| f.width)
                && was.autofit.as_ref().map(|f| f.width) != t.autofit.as_ref().map(|f| f.width)
                && let Some(pr) = self.doc.child(node, "tblPr")
            {
                const TBL_PR_ORDER: &[&str] = &["tblStyle", "tblpPr", "tblOverlap", "bidiVisual", "tblStyleRowBandSize", "tblStyleColBandSize", "tblW", "jc", "tblCellSpacing", "tblInd", "tblBorders", "shd", "tblLayout", "tblCellMar", "tblLook", "tblCaption", "tblDescription", "tblPrChange"];
                let width = self.ensure(pr, "tblW", TBL_PR_ORDER);
                Self::set_table_width(&mut self.doc, width, t);
            }
            // A fixed table's width in twips (`w:tblW`) stretches or shrinks the columns when the file is read (#178): the columns' new
            // total is its width, or the columns read back at the old one.
            if t.autofit.is_none()
                && let Some(width) = self.doc.child(node, "tblPr").and_then(|pr| self.doc.child(pr, "tblW"))
                && matches!(self.doc.attr(width, "w:type"), None | Some("dxa"))
                && self.doc.attr(width, "w:w").and_then(|v| v.parse::<i64>().ok()).is_some_and(|w| w > 0)
            {
                let total: i64 = t.columns.iter().sum();
                self.doc.set_attr(width, "w:w", &(total / 635).to_string());
            }
        }
        let old_rows: HashMap<u32, usize> = was.rows.iter().enumerate().map(|(i, r)| (r.id, i)).collect();
        let new_rows: HashSet<u32> = t.rows.iter().map(|r| r.id).collect();
        for (i, r) in was.rows.iter().enumerate() {
            if !new_rows.contains(&r.id) {
                self.doc.detach(rows[i].0);
            }
        }
        let kept: Vec<usize> = t.rows.iter().filter_map(|r| old_rows.get(&r.id).copied()).collect();
        if kept.windows(2).any(|w| w[0] >= w[1]) {
            // The rows in another order (K0423): each `w:tr` goes, as it is, to a place a kept row was in; what stands between the rows (`w:bookmarkStart` ...) stays there.
            let mut places = kept.clone();
            places.sort_unstable();
            if places.windows(2).any(|w| w[0] == w[1]) {
                return Err(unsupported("表の行の複製"));
            }
            let marks: Vec<NodeId> = places
                .iter()
                .map(|&r| {
                    let index = self.doc.children(node).iter().position(|&n| n == rows[r].0).unwrap_or_default();
                    self.doc.insert_element(node, index, "w:tr")
                })
                .collect();
            for &r in &kept {
                self.doc.detach(rows[r].0);
            }
            for (&mark, &r) in marks.iter().zip(&kept) {
                self.doc.insert_before(mark, rows[r].0);
                self.doc.detach(mark);
            }
        }
        let mut previous: Option<NodeId> = None;
        for (i, row) in t.rows.iter().enumerate() {
            let tr = match old_rows.get(&row.id) {
                Some(&r) => {
                    self.row_cells(rows[r].0, &was.rows[r], row, was, t, &rows[r].1, &pristine_rows[r].1)?;
                    self.row_props(rows[r].0, &was.rows[r], row);
                    self.skipped_widths(rows[r].0, was, &was.rows[r], t, row);
                    rows[r].0
                }
                None => {
                    // A copy of the nearest old row, its cells written over.
                    let template = t.rows[..i].iter().rev().chain(t.rows[i + 1..].iter()).find_map(|r| old_rows.get(&r.id).copied());
                    let Some(template) = template else { return Err(unsupported("行をすべて置き換える表の変更")) };
                    let tr = self.doc.import(self.pristine, pristine_rows[template].0);
                    self.renew_para_ids(tr);
                    for attr in ["w14:paraId", "w14:textId"] {
                        self.doc.remove_attr(tr, attr);
                    }
                    match previous {
                        Some(prev) => self.doc.insert_after(prev, tr),
                        None => {
                            let first = kept.first().map(|&r| rows[r].0).ok_or_else(|| unsupported("表の行の追加"))?;
                            self.doc.insert_before(first, tr);
                        }
                    }
                    let clone_cells = Self::rows_of(self.doc, node).into_iter().find(|(n, _)| *n == tr).map(|(_, c)| c).unwrap_or_default();
                    let template_row = &was.rows[template];
                    for (j, cell) in row.cells.iter().enumerate() {
                        let k = j.min(template_row.cells.len() - 1);
                        let tc = match clone_cells.get(j) {
                            Some(&tc) => tc,
                            None => {
                                let last = *clone_cells.last().ok_or_else(|| unsupported("表の行の追加"))?;
                                let tc = self.doc.deep_clone(last);
                                self.renew_para_ids(tc);
                                self.doc.insert_after(last, tc);
                                tc
                            }
                        };
                        self.new_cell(tc, &template_row.cells[k], was, cell, t, &pristine_rows[template].1[k])?;
                    }
                    for &extra in clone_cells.iter().skip(row.cells.len()) {
                        self.doc.detach(extra);
                    }
                    self.row_props(tr, template_row, row);
                    self.skipped_widths(tr, was, template_row, t, row);
                    tr
                }
            };
            previous = Some(tr);
        }
        if was.format_revision != t.format_revision {
            self.table_format_change(node, was, t, sources)?;
        }
        Ok(())
    }

    /// The table's own properties (`w:tblPr`) from `was`'s: its alignment, indent, style and its options, cell spacing, floating.
    /// The edges of `t.borders` that differ from `was`'s, in the table's own `w:tblBorders` (model order: top, right, bottom, left,
    /// inside horizontal, inside vertical).
    fn table_borders(&mut self, node: NodeId, was: &FlowTable, t: &FlowTable) {
        const TBL_PR_ORDER: &[&str] = &["tblStyle", "tblpPr", "tblOverlap", "bidiVisual", "tblStyleRowBandSize", "tblStyleColBandSize", "tblW", "jc", "tblCellSpacing", "tblInd", "tblBorders", "shd", "tblLayout", "tblCellMar", "tblLook", "tblCaption", "tblDescription", "tblPrChange"];
        const EDGES: &[&str] = &["top", "start", "left", "bottom", "end", "right", "insideH", "insideV"];
        let pr = match self.doc.child(node, "tblPr") {
            Some(p) => p,
            None => self.doc.insert_element(node, 0, &self.w("tblPr")),
        };
        let borders = self.ensure(pr, "tblBorders", TBL_PR_ORDER);
        for (i, name) in ["top", "right", "bottom", "left", "insideH", "insideV"].into_iter().enumerate() {
            if was.borders[i] != t.borders[i] {
                // (A file may name the sides start and end: the edge is written once, under its left-to-right name.)
                if let Some(other) = ["", "end", "", "start", "", ""].get(i).filter(|n| !n.is_empty()) {
                    self.remove_child(borders, other);
                }
                // No line where nothing (neither the table nor its style) gave one: nothing is written, as Word writes it (its COM reads a
                // `w:val="nil"` there as an undefined edge of each cell, K0151 T23).
                if was.borders[i].is_none() && t.borders[i] == Some(None) {
                    self.remove_child(borders, name);
                    continue;
                }
                self.border_property(borders, name, t.borders[i], EDGES);
            }
        }
        if self.doc.elements(borders).next().is_none() {
            self.remove_child(pr, "tblBorders");
        }
    }

    fn table_props(&mut self, node: NodeId, was: &FlowTable, t: &FlowTable) {
        const TBL_PR_ORDER: &[&str] = &["tblStyle", "tblpPr", "tblOverlap", "bidiVisual", "tblStyleRowBandSize", "tblStyleColBandSize", "tblW", "jc", "tblCellSpacing", "tblInd", "tblBorders", "shd", "tblLayout", "tblCellMar", "tblLook", "tblCaption", "tblDescription", "tblPrChange"];
        if was.bidi_visual != t.bidi_visual {
            let pr = match self.doc.child(node, "tblPr") {
                Some(p) => p,
                None => self.doc.insert_element(node, 0, &self.w("tblPr")),
            };
            if t.bidi_visual {
                let e = self.ensure(pr, "bidiVisual", TBL_PR_ORDER);
                self.doc.remove_attr(e, "w:val");
            } else {
                self.remove_child(pr, "bidiVisual");
            }
        }
        if was.align != t.align {
            let pr = match self.doc.child(node, "tblPr") {
                Some(p) => p,
                None => self.doc.insert_element(node, 0, &self.w("tblPr")),
            };
            let jc = self.ensure(pr, "jc", TBL_PR_ORDER);
            let val = match t.align {
                ibis_doc_model::FlowAlign::Center => "center",
                ibis_doc_model::FlowAlign::Right => "right",
                _ => "left",
            };
            self.doc.set_attr(jc, "w:val", val);
        }
        // 表スタイル (w:tblStyle)
        let was_style_id = was.style.as_ref().map(|s| s.id.as_str());
        let new_style_id = t.style.as_ref().map(|s| s.id.as_str());
        if was_style_id != new_style_id {
            let pr = match self.doc.child(node, "tblPr") {
                Some(p) => p,
                None => self.doc.insert_element(node, 0, &self.w("tblPr")),
            };
            if let Some(id) = new_style_id {
                let s = self.ensure(pr, "tblStyle", TBL_PR_ORDER);
                self.doc.set_attr(s, "w:val", id);
            } else if let Some(s) = self.doc.child(pr, "tblStyle") {
                self.doc.detach(s);
            }
        }
        // 表スタイルのオプション (w:tblLook): its attributes and the bits
        // of w:val (Word 2007's).
        // A table without a style has them too (Word writes them there, K0151).
        if was.look != t.look {
            let l = t.look;
            let pr = match self.doc.child(node, "tblPr") {
                Some(p) => p,
                None => {
                    let p = self.doc.insert_element(node, 0, &self.w("tblPr"));
                    p
                }
            };
            let look = self.ensure(pr, "tblLook", TBL_PR_ORDER);
            let bits = [(l.first_row, 0x20, "w:firstRow"), (l.last_row, 0x40, "w:lastRow"), (l.first_column, 0x80, "w:firstColumn"), (l.last_column, 0x100, "w:lastColumn"), (l.no_hband, 0x200, "w:noHBand"), (l.no_vband, 0x400, "w:noVBand")];
            let val: u32 = bits.iter().filter(|b| b.0).map(|b| b.1).sum();
            self.doc.set_attr(look, "w:val", &format!("{val:04X}"));
            for (on, _, name) in bits {
                self.doc.set_attr(look, name, if on { "1" } else { "0" });
            }
        }
        // 表の配置 (w:jc)
        if was.align != t.align {
            const TBL_PR_ORDER: &[&str] = &["tblStyle", "tblpPr", "tblOverlap", "bidiVisual", "tblStyleRowBandSize", "tblStyleColBandSize", "tblW", "jc", "tblCellSpacing", "tblInd", "tblBorders", "shd", "tblLayout", "tblCellMar", "tblLook", "tblCaption", "tblDescription", "tblPrChange"];
            let pr = match self.doc.child(node, "tblPr") {
                Some(p) => p,
                None => self.doc.insert_element(node, 0, &self.w("tblPr")),
            };
            match t.align {
                ibis_doc_model::FlowAlign::Center => {
                    let jc = self.ensure(pr, "jc", TBL_PR_ORDER);
                    self.doc.set_attr(jc, "w:val", "center");
                }
                ibis_doc_model::FlowAlign::Right => {
                    let jc = self.ensure(pr, "jc", TBL_PR_ORDER);
                    self.doc.set_attr(jc, "w:val", "right");
                }
                _ => {
                    self.remove_child(pr, "jc");
                }
            }
        }
        // セル間隔 (w:tblCellSpacing)
        if was.cell_spacing != t.cell_spacing {
            const TBL_PR_ORDER: &[&str] = &["tblStyle", "tblpPr", "tblOverlap", "bidiVisual", "tblStyleRowBandSize", "tblStyleColBandSize", "tblW", "jc", "tblCellSpacing", "tblInd", "tblBorders", "shd", "tblLayout", "tblCellMar", "tblLook", "tblCaption", "tblDescription", "tblPrChange"];
            let pr = match self.doc.child(node, "tblPr") {
                Some(p) => p,
                None => self.doc.insert_element(node, 0, &self.w("tblPr")),
            };
            match t.cell_spacing {
                Some(sp) if sp > 0 => {
                    let e = self.ensure(pr, "tblCellSpacing", TBL_PR_ORDER);
                    self.doc.set_attr(e, "w:w", &(sp / 635).to_string());
                    self.doc.set_attr(e, "w:type", "dxa");
                }
                _ => {
                    self.remove_child(pr, "tblCellSpacing");
                }
            }
        }
        // 表の字下げ (w:tblInd). Before Word 2013 it is to the first cell's text, which the table's edge is `text_inset` out of (a table in a cell: to its edge): where that changed (the
        // spacing between the cells, the cell's left border or margin) the number changes for the edge to stay where it is shown.
        let nested = self.doc.parent(node).is_some_and(|p| self.doc.local_name(p) == "tc");
        let to_text = !self.map.table_indent_to_edge && !nested;
        let inset = |t: &FlowTable| if to_text { t.text_inset() } else { 0 };
        if was.indent != t.indent || inset(was) != inset(t) {
            const TBL_PR_ORDER: &[&str] = &["tblStyle", "tblpPr", "tblOverlap", "bidiVisual", "tblStyleRowBandSize", "tblStyleColBandSize", "tblW", "jc", "tblCellSpacing", "tblInd", "tblBorders", "shd", "tblLayout", "tblCellMar", "tblLook", "tblCaption", "tblDescription", "tblPrChange"];
            let pr = match self.doc.child(node, "tblPr") {
                Some(p) => p,
                None => self.doc.insert_element(node, 0, &self.w("tblPr")),
            };
            let ind = t.indent + inset(t);
            // (Without a `w:tblInd` the table's edge is at the text's, not its first cell's text: 0 is said.)
            if ind == 0 && !to_text {
                self.remove_child(pr, "tblInd");
            } else {
                let e = self.ensure(pr, "tblInd", TBL_PR_ORDER);
                self.doc.set_attr(e, "w:w", &(ind as f64 / 635.0).round().to_string());
                self.doc.set_attr(e, "w:type", "dxa");
            }
        }
        // 浮動の表 (w:tblpPr)
        if was.floating != t.floating {
            const TBL_PR_ORDER: &[&str] = &["tblStyle", "tblpPr", "tblOverlap", "bidiVisual", "tblStyleRowBandSize", "tblStyleColBandSize", "tblW", "jc", "tblCellSpacing", "tblInd", "tblBorders", "shd", "tblLayout", "tblCellMar", "tblLook", "tblCaption", "tblDescription", "tblPrChange"];
            let pr = match self.doc.child(node, "tblPr") {
                Some(p) => p,
                None => self.doc.insert_element(node, 0, &self.w("tblPr")),
            };
            match &t.floating {
                Some(f) => {
                    let tblp = self.ensure(pr, "tblpPr", TBL_PR_ORDER);
                    Self::apply_table_float(&mut self.doc, tblp, f);
                    match f.overlap {
                        ibis_doc_model::TableOverlap::Never => {
                            let ov = self.ensure(pr, "tblOverlap", TBL_PR_ORDER);
                            self.doc.set_attr(ov, "w:val", "never");
                        }
                        ibis_doc_model::TableOverlap::Overlap => {
                            if was.floating.is_some_and(|w| w.overlap == ibis_doc_model::TableOverlap::Never) {
                                self.remove_child(pr, "tblOverlap");
                            }
                        }
                    }
                }
                None => {
                    self.remove_child(pr, "tblpPr");
                    self.remove_child(pr, "tblOverlap");
                }
            }
        }
    }

    /// The properties of the table, its rows and cells as they are before the table is written, for its formatting change (#396 S4): copies
    /// of `w:tblPr`, `w:tblGrid`, and each row's `w:trPr` and each cell's `w:tcPr` (by the row's and the cell's place).
    fn table_format_sources(&mut self, node: NodeId) -> TableSources {
        let copy = |this: &mut Self, parent: NodeId, name: &str| this.doc.child(parent, name).map(|e| this.doc.deep_clone(e));
        let table = copy(self, node, "tblPr");
        let grid = copy(self, node, "tblGrid");
        let rows = Self::rows_of(self.doc, node).into_iter().map(|(tr, cells)| (copy(self, tr, "trPr"), cells.into_iter().map(|tc| copy(self, tc, "tcPr")).collect())).collect();
        TableSources { table, grid, rows }
    }

    /// The table's formatting change (#396 S4): `w:tblPrChange`, `w:tblGridChange`, `w:trPrChange` and `w:tcPrChange` written with the
    /// formatting before, where it differs from the formatting now; none when the change is gone. `sources` are the elements as they were
    /// read (`was`'s), the formatting before written over them.
    fn table_format_change(&mut self, node: NodeId, was: &FlowTable, t: &FlowTable, sources: Option<TableSources>) -> Result<(), Error> {
        const TR_ORDER: &[&str] = &["tblPrEx", "trPr", "tc", "customXml", "sdt", "bookmarkStart"];
        const TR_PR_ORDER: &[&str] = &["cnfStyle", "divId", "gridBefore", "gridAfter", "wBefore", "wAfter", "cantSplit", "trHeight", "tblHeader", "tblCellSpacing", "jc", "hidden", "ins", "del", "trPrChange"];
        const TBL_PR_ORDER: &[&str] = &["tblStyle", "tblpPr", "tblOverlap", "bidiVisual", "tblStyleRowBandSize", "tblStyleColBandSize", "tblW", "jc", "tblCellSpacing", "tblInd", "tblBorders", "shd", "tblLayout", "tblCellMar", "tblLook", "tblCaption", "tblDescription", "tblPrChange"];
        let rows = Self::rows_of(self.doc, node);
        if let Some(pr) = self.doc.child(node, "tblPr") {
            self.remove_child(pr, "tblPrChange");
        }
        if let Some(grid) = self.doc.child(node, "tblGrid") {
            self.remove_child(grid, "tblGridChange");
        }
        for (tr, cells) in &rows {
            if let Some(pr) = self.doc.child(*tr, "trPr") {
                self.remove_child(pr, "trPrChange");
            }
            for &tc in cells {
                if let Some(pr) = self.doc.child(tc, "tcPr") {
                    self.remove_child(pr, "tcPrChange");
                }
            }
        }
        let (Some(r), Some(sources)) = (&t.format_revision, sources) else { return Ok(()) };
        let before = &*r.before;
        // A temporary element the properties before are written in, taken out again.
        let temp = |this: &mut Self, name: &str, pr: Option<NodeId>| {
            let qualified = this.w(name);
            let e = this.doc.append_element(node, &qualified);
            this.doc.detach(e);
            if let Some(pr) = pr {
                this.doc.insert(e, 0, pr);
            }
            e
        };
        let marked = |this: &mut Self, change: NodeId, with_author: bool| {
            let id = this.next_revision_id();
            this.doc.set_attr(change, "w:id", &id.to_string());
            if with_author {
                this.doc.set_attr(change, "w:author", &r.author);
                this.doc.set_attr(change, "w:date", &r.date);
            }
        };
        let table_only = |x: &FlowTable| FlowTable { id: 0, rows: Vec::new(), columns: Vec::new(), format_revision: None, ..x.clone() };
        if table_only(before) != table_only(t) {
            let e = temp(self, "tbl", sources.table);
            self.table_props(e, was, before);
            let inner = match self.doc.child(e, "tblPr") {
                Some(p) => p,
                None => self.doc.append_element(e, &self.w("tblPr")),
            };
            self.remove_child(inner, "tblPrChange");
            self.doc.detach(inner);
            let pr = match self.doc.child(node, "tblPr") {
                Some(p) => p,
                None => self.doc.insert_element(node, 0, &self.w("tblPr")),
            };
            let change = self.ensure(pr, "tblPrChange", TBL_PR_ORDER);
            marked(self, change, true);
            self.doc.insert(change, 0, inner);
        }
        if before.columns != t.columns && let Some(grid) = self.doc.child(node, "tblGrid") {
            let e = temp(self, "tbl", sources.grid);
            self.grid(e, &before.columns);
            if let Some(inner) = self.doc.child(e, "tblGrid") {
                self.remove_child(inner, "tblGridChange");
                self.doc.detach(inner);
                let change = self.doc.append_element(grid, &self.w("tblGridChange"));
                marked(self, change, false);
                self.doc.insert(change, 0, inner);
            }
        }
        let mut sources_rows = sources.rows.into_iter();
        let mut by_was: HashMap<u32, (Option<NodeId>, Vec<Option<NodeId>>)> = HashMap::new();
        for row in &was.rows {
            if let Some(source) = sources_rows.next() {
                by_was.insert(row.id, source);
            }
        }
        for (row, (tr, cells)) in t.rows.iter().zip(&rows) {
            let (Some(b), Some(w)) = (before.rows.iter().find(|r| r.id == row.id), was.rows.iter().find(|r| r.id == row.id)) else { continue };
            let Some((row_pr, cell_prs)) = by_was.remove(&row.id) else { continue };
            if (b.height, b.header, b.cant_split) != (row.height, row.header, row.cant_split) {
                let e = temp(self, "tr", row_pr);
                let as_before = FlowRow { revision: w.revision.clone(), ..b.clone() };
                self.row_props(e, w, &as_before);
                let inner = match self.doc.child(e, "trPr") {
                    Some(p) => p,
                    None => self.doc.append_element(e, &self.w("trPr")),
                };
                for name in ["ins", "del", "trPrChange"] {
                    self.remove_child(inner, name);
                }
                self.doc.detach(inner);
                let pr = self.ensure(*tr, "trPr", TR_ORDER);
                let change = self.ensure(pr, "trPrChange", TR_PR_ORDER);
                marked(self, change, true);
                self.doc.insert(change, 0, inner);
            }
            let mut cell_prs = cell_prs.into_iter();
            let cell_sources: HashMap<u32, Option<NodeId>> = w.cells.iter().map(|c| (c.id, cell_prs.next().flatten())).collect();
            for (cell, &tc) in row.cells.iter().zip(cells) {
                let (Some(bc), Some(wc)) = (b.cells.iter().find(|c| c.id == cell.id), w.cells.iter().find(|c| c.id == cell.id)) else { continue };
                let format = |c: &FlowCell| FlowCell { id: 0, blocks: Vec::new(), ..c.clone() };
                // A cell's width is its grid columns' (a column's width changed: every cell of it changed, as Word records it).
                let width = |table: &FlowTable, row: &FlowRow, cell: &FlowCell| {
                    row.cells.iter().position(|c| c.id == cell.id).and_then(|place| Self::cells_widths(table, row).nth(place))
                };
                if format(bc) == format(cell) && width(before, b, bc) == width(t, row, cell) {
                    continue;
                }
                let e = temp(self, "tc", cell_sources.get(&cell.id).copied().flatten());
                let as_before = FlowCell { span: wc.span, merge: wc.merge, ..bc.clone() };
                self.cell_props(e, wc, was, &as_before, before);
                let inner = match self.doc.child(e, "tcPr") {
                    Some(p) => p,
                    None => self.doc.append_element(e, &self.w("tcPr")),
                };
                for name in ["tcPrChange", "cellIns", "cellDel", "cellMerge"] {
                    self.remove_child(inner, name);
                }
                self.doc.detach(inner);
                let pr = match self.doc.child(tc, "tcPr") {
                    Some(p) => p,
                    None => self.doc.insert_element(tc, 0, &self.w("tcPr")),
                };
                let change = self.ensure(pr, "tcPrChange", TC_PR_ORDER);
                marked(self, change, true);
                self.doc.insert(change, 0, inner);
            }
        }
        Ok(())
    }

    /// The table's grid (`w:tblGrid`) set to `columns`.
    fn grid(&mut self, tbl: NodeId, columns: &[i64]) {
        let grid = match self.doc.child(tbl, "tblGrid") {
            Some(g) => g,
            None => {
                let after = self.doc.child(tbl, "tblPr");
                let name = self.w("tblGrid");
                let g = self.doc.append_element(tbl, &name);
                self.doc.detach(g);
                match after {
                    Some(a) => self.doc.insert_after(a, g),
                    None => self.doc.insert(tbl, 0, g),
                }
                g
            }
        };
        for c in self.doc.children_named(grid, "gridCol").collect::<Vec<_>>() {
            self.doc.detach(c);
        }
        let name = self.w("gridCol");
        for &w in columns {
            let c = self.doc.append_element(grid, &name);
            self.doc.set_attr(c, "w:w", &(w / 635).to_string());
        }
    }

    /// The cells of a row kept: cells removed, added (copies of a
    /// neighbour), their properties and contents.
    #[allow(clippy::too_many_arguments)]
    fn row_cells(&mut self, tr: NodeId, was_row: &FlowRow, row: &FlowRow, was: &FlowTable, t: &FlowTable, cells: &[NodeId], pristine_cells: &[NodeId]) -> Result<(), Error> {
        let old_cells: HashMap<u32, usize> = was_row.cells.iter().enumerate().map(|(i, c)| (c.id, i)).collect();
        let new_cells: HashSet<u32> = row.cells.iter().map(|c| c.id).collect();
        for (i, c) in was_row.cells.iter().enumerate() {
            if !new_cells.contains(&c.id) {
                self.doc.detach(cells[i]);
            }
        }
        let mut previous: Option<NodeId> = None;
        for (j, cell) in row.cells.iter().enumerate() {
            let tc = match old_cells.get(&cell.id) {
                Some(&c) => {
                    let old = &was_row.cells[c];
                    self.cell_props(cells[c], old, was, cell, t);
                    if old.blocks != cell.blocks {
                        self.list(&old.blocks, &cell.blocks)?;
                    }
                    cells[c]
                }
                None => {
                    let template = row.cells[..j].iter().rev().chain(row.cells[j + 1..].iter()).find_map(|c| old_cells.get(&c.id).copied());
                    let Some(template) = template else { return Err(unsupported("セルをすべて置き換える行の変更")) };
                    let tc = self.doc.import(self.pristine, pristine_cells[template]);
                    self.renew_para_ids(tc);
                    match previous {
                        Some(prev) => self.doc.insert_after(prev, tc),
                        None => {
                            let first = cells.iter().copied().find(|n| self.doc.parent(*n).is_some()).ok_or_else(|| unsupported("セルの追加"))?;
                            self.doc.insert_before(first, tc);
                        }
                    }
                    self.new_cell(tc, &was_row.cells[template], was, cell, t, &pristine_cells[template])?;
                    tc
                }
            };
            previous = Some(tc);
        }
        let _ = tr;
        Ok(())
    }

    /// The widths a row says its skipped grid columns have (`w:wBefore`, `w:wAfter`, ECMA-376 Part 1 §17.4.86, §17.4.85) follow the grid, as a cell's `w:tcW` does: Word places
    /// the row's first cell by them.
    fn skipped_widths(&mut self, tr: NodeId, was: &FlowTable, was_row: &FlowRow, t: &FlowTable, row: &FlowRow) {
        if was.columns == t.columns && (was_row.grid_before, was_row.grid_after) == (row.grid_before, row.grid_after) {
            return;
        }
        let Some(pr) = self.doc.child(tr, "trPr") else { return };
        let total = t.columns.len();
        let before = (row.grid_before as usize).min(total);
        let after = (row.grid_after as usize).min(total - before);
        for (name, columns) in [("wBefore", &t.columns[..before]), ("wAfter", &t.columns[total - after..])] {
            let Some(e) = self.doc.child(pr, name) else { continue };
            if columns.is_empty() {
                self.remove_child(pr, name);
            } else {
                self.doc.set_attr(e, "w:w", &(columns.iter().sum::<i64>() / 635).to_string());
                self.doc.set_attr(e, "w:type", "dxa");
            }
        }
    }

    /// The row's repeating as a header and its splitting (`w:trPr`), from
    /// `was`'s (the row's element is `was`'s or a copy of it).
    fn row_props(&mut self, tr: NodeId, was: &FlowRow, row: &FlowRow) {
        if was.header == row.header
            && was.cant_split == row.cant_split
            && was.height == row.height
            && was.revision == row.revision
            && was.grid_before == row.grid_before
            && was.grid_after == row.grid_after
        {
            return;
        }
        const TR_ORDER: &[&str] = &["tblPrEx", "trPr", "tc", "customXml", "sdt", "bookmarkStart"];
        const TR_PR_ORDER: &[&str] = &["cnfStyle", "divId", "gridBefore", "gridAfter", "wBefore", "wAfter", "cantSplit", "trHeight", "tblHeader", "tblCellSpacing", "jc", "hidden", "ins", "del", "trPrChange"];
        let pr = self.ensure(tr, "trPr", TR_ORDER);
        if was.grid_before != row.grid_before {
            if row.grid_before == 0 {
                self.remove_child(pr, "gridBefore");
            } else {
                let e = self.ensure(pr, "gridBefore", TR_PR_ORDER);
                self.doc.set_attr(e, "w:val", &row.grid_before.to_string());
            }
        }
        if was.grid_after != row.grid_after {
            if row.grid_after == 0 {
                self.remove_child(pr, "gridAfter");
            } else {
                let e = self.ensure(pr, "gridAfter", TR_PR_ORDER);
                self.doc.set_attr(e, "w:val", &row.grid_after.to_string());
            }
        }
        if was.height != row.height {
            match row.height {
                ibis_doc_model::RowHeight::Auto => self.remove_child(pr,"trHeight"),
                ibis_doc_model::RowHeight::AtLeast(height) | ibis_doc_model::RowHeight::Exact(height) => {
                    let e=self.ensure(pr,"trHeight",TR_PR_ORDER);
                    self.doc.set_attr(e,"w:val",&(height/635).to_string());
                    self.doc.set_attr(e,"w:hRule",if matches!(row.height,ibis_doc_model::RowHeight::Exact(_)) {"exact"} else {"atLeast"});
                }
            }
        }
        if was.cant_split != row.cant_split {
            self.toggle(pr, &["cantSplit"], row.cant_split.then_some(true), TR_PR_ORDER);
        }
        if was.header != row.header {
            self.toggle(pr, &["tblHeader"], row.header.then_some(true), TR_PR_ORDER);
        }
        // The row inserted or deleted as a tracked change (`w:ins`, `w:del`, #393): the element the row had stays as it was (its id) while the
        // revision is the same; otherwise it goes, and a new one is written with a fresh id.
        if was.revision != row.revision {
            self.remove_child(pr, "ins");
            self.remove_child(pr, "del");
            if let Some(r) = &row.revision {
                let name = if r.kind.is_delete() { "del" } else { "ins" };
                let e = self.ensure(pr, name, TR_PR_ORDER);
                let id = self.next_revision_id();
                self.doc.set_attr(e, "w:id", &id.to_string());
                self.doc.set_attr(e, "w:author", &r.author);
                self.doc.set_attr(e, "w:date", &r.date);
            }
        }
        if !self.doc.elements(pr).any(|_| true) && self.doc.attributes(pr).is_empty() {
            self.doc.detach(pr);
        }
    }

    /// A copied cell (`tc`, a copy of `template`'s element) written over
    /// with `cell`: its properties and new paragraphs.
    fn new_cell(&mut self, tc: NodeId, template: &FlowCell, was: &FlowTable, cell: &FlowCell, t: &FlowTable, _pristine: &NodeId) -> Result<(), Error> {
        self.cell_props(tc, template, was, cell, t);
        let template_para = template.blocks.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).ok_or_else(|| unsupported("段落の無いセルの写し"))?;
        let source = self.map.paragraphs.get(&template_para.id).ok_or_else(|| unsupported("セルの写し"))?;
        let original = self.pristine.by_path(&source.path).ok_or_else(|| unsupported("セルの写し"))?;
        for c in self.doc.children(tc).to_vec() {
            if self.doc.is_element(c) && self.doc.local_name(c) != "tcPr" {
                self.doc.detach(c);
            }
        }
        for block in &cell.blocks {
            match block {
                Block::Paragraph(p) => {
                    let node = self.doc.import(self.pristine, original);
                    self.renew_para_ids(node);
                    let end = self.doc.children(tc).len();
                    self.doc.insert(tc, end, node);
                    self.write_copy(node, template_para, p, &source.atoms)?;
                }
                Block::Table(inner) => {
                    let node = self.new_table(inner, Some(template_para))?;
                    let end = self.doc.children(tc).len();
                    self.doc.insert(tc, end, node);
                }
            }
        }
        Ok(())
    }

    /// Write paragraph `new` into `node`, a copy of `template`'s element:
    /// its runs that hold none of the new text removed, and what must be
    /// unique taken away.
    fn write_copy(&mut self, node: NodeId, template: &FlowParagraph, new: &FlowParagraph, atoms: &[AtomSource]) -> Result<(), Error> {
        // The runs of the copy that hold none of the new paragraph's text (a
        // floating shape, a field's result…) stay with the original.
        let runs_before: Vec<NodeId> = self.doc.descendants(node).into_iter().filter(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "r").collect();
        // Template comment markers cloned from `template`: only those preserved by `paragraph_runs`
        // and still present in `new` stay on the copy; newly inserted comment markers are untouched (#419).
        let comment_marks_before: Vec<NodeId> = self
            .doc
            .descendants(node)
            .into_iter()
            .filter(|&n| self.doc.is_element(n) && matches!(self.doc.local_name(n), "commentRangeStart" | "commentRangeEnd" | "commentReference"))
            .collect();
        let used = self.paragraph_runs(node, template, new, atoms)?;
        for r in runs_before {
            if !used.contains(&r) && self.doc.parent(r).is_some() {
                self.doc.detach(r);
            }
        }
        let new_has_comment_mark = |kind: &str, id: Option<u32>| {
            let Some(id) = id else { return false };
            new.runs.iter().any(|r| match (kind, &r.kind) {
                ("commentRangeStart", ibis_doc_model::FlowRunKind::CommentStart(i))
                | ("commentRangeEnd", ibis_doc_model::FlowRunKind::CommentEnd(i))
                | ("commentReference", ibis_doc_model::FlowRunKind::CommentRef(i)) => *i == id,
                _ => false,
            })
        };
        for m in comment_marks_before {
            if self.doc.parent(m).is_none() {
                continue;
            }
            let kind = self.doc.local_name(m);
            let is_ref = kind == "commentReference";
            let id = self.doc.attr_local(m, "id").and_then(|v| v.parse::<u32>().ok());
            let parent = self.doc.parent(m);
            let kept_in_used = used.contains(&m) || (is_ref && parent.is_some_and(|p| used.contains(&p)));
            let in_new = new_has_comment_mark(kind, id);
            if !kept_in_used || !in_new {
                self.doc.detach(m);
                if is_ref
                    && let Some(r) = parent
                    && self.doc.local_name(r) == "r"
                    && !self.doc.children(r).iter().any(|&c| self.doc.is_element(c) && self.doc.local_name(c) != "rPr")
                {
                    self.doc.detach(r);
                }
            }
        }
        // What the copy must not keep goes before the new paragraph's own
        // marks (bookmarks, a field's start) are written.
        self.clean_copy(node);
        let template = FlowParagraph { bookmarks: Vec::new(), field_start: None, field_end: false, section_break: ibis_doc_model::SectionBreak::None, section: None, subdoc: None, ..template.clone() };
        self.paragraph_props(node, &template, new)?;
        Ok(())
    }

    /// Update one direct border, keeping unmodeled attributes on that edge.
    fn border_property(&mut self,parent:NodeId,name:&str,border:Option<Option<ibis_doc_model::FlowBorder>>,order:&[&str]) {
        let Some(border)=border else {self.remove_child(parent,name);return};
        let e=self.ensure(parent,name,order);
        for attr in ["w:themeColor","w:themeTint","w:themeShade"] {self.doc.remove_attr(e,attr);}
        if let Some(b)=border {
            self.doc.set_attr(e,"w:val",paragraph_border_name(b.style));
            self.doc.set_attr(e,"w:sz",&((b.width*8+6350)/12700).to_string());
            self.border_color(e,&b);
            self.doc.set_attr(e,"w:space",&((b.space+6350)/12700).to_string());
        } else {
            self.doc.set_attr(e,"w:val","nil");
            for attr in ["w:sz","w:color","w:space"] {self.doc.remove_attr(e,attr);}
        }
    }

    /// A border's colour as Word writes it (K0151 T14): `auto`, or the RGB it works out to with the theme colour it refers to.
    fn border_color(&mut self,e:NodeId,b:&ibis_doc_model::FlowBorder) {
        for attr in ["w:themeColor","w:themeTint","w:themeShade"] {self.doc.remove_attr(e,attr);}
        if b.auto && b.theme.is_none() {
            self.doc.set_attr(e,"w:color","auto");
            return;
        }
        self.doc.set_attr(e,"w:color",&format!("{:06X}",b.color.0));
        if let Some((name,tint,shade))=b.theme.and_then(|t|t.word_attrs()) {
            self.doc.set_attr(e,"w:themeColor",name);
            if let Some(t)=tint {self.doc.set_attr(e,"w:themeTint",&t);}
            if let Some(s)=shade {self.doc.set_attr(e,"w:themeShade",&s);}
        }
    }

    /// Write a cell's properties (`w:tcPr`) that differ from `old`'s.
    /// A cell's `w:vMerge` as `merge` says (`restart` for the one that starts, none for the one that continues): the same for a cell of an old table and of a new one.
    fn vertical_merge(&mut self, pr: NodeId, merge: VerticalMerge) {
        const ORDER: &[&str] = TC_PR_ORDER;
        match merge {
            VerticalMerge::None => self.remove_child(pr, "vMerge"),
            VerticalMerge::Start => self.val(pr, "vMerge", Some("restart"), ORDER),
            VerticalMerge::Continue => {
                let e = self.ensure(pr, "vMerge", ORDER);
                self.doc.remove_attr(e, "w:val");
            }
        }
    }

    fn cell_props(&mut self, tc: NodeId, old: &FlowCell, was: &FlowTable, new: &FlowCell, t: &FlowTable) {
        const ORDER: &[&str] = TC_PR_ORDER;
        let width = |table: &FlowTable, row_cell: &FlowCell| -> i64 {
            // The cell's grid columns: found by its span only (the start
            // column is not kept), so the width is written when it changed.
            let _ = table;
            row_cell.span as i64
        };
        let _ = width;
        let pr = match self.doc.child(tc, "tcPr") {
            Some(p) => p,
            None => {
                let name = self.w("tcPr");
                self.doc.insert_element(tc, 0, &name)
            }
        };
        if old.span != new.span {
            let v = (new.span > 1).then(|| new.span.to_string());
            self.val(pr, "gridSpan", v.as_deref(), ORDER);
        }
        if old.merge != new.merge {
            self.vertical_merge(pr, new.merge);
        }
        if old.shading != new.shading {
            match new.shading {
                Some(c) => {
                    let e = self.ensure(pr, "shd", ORDER);
                    for a in ["w:themeFill", "w:themeFillTint", "w:themeFillShade"] {
                        self.doc.remove_attr(e, a);
                    }
                    self.doc.set_attr(e, "w:val", "clear");
                    self.doc.set_attr(e, "w:color", "auto");
                    self.doc.set_attr(e, "w:fill", &format!("{:06X}", c.0));
                }
                None => self.remove_child(pr, "shd"),
            }
        }
        if old.own_borders!=new.own_borders || old.diagonals!=new.diagonals {
            let borders=self.ensure(pr,"tcBorders",ORDER);
            const EDGES:&[&str]=&["top","start","left","bottom","end","right","insideH","insideV","tl2br","tr2bl"];
            for (i,name) in ["top","right","bottom","left"].into_iter().enumerate() {
                if old.own_borders[i]!=new.own_borders[i] {self.border_property(borders,name,new.own_borders[i],EDGES);}
            }
            for (i,name) in ["tl2br","tr2bl"].into_iter().enumerate() {
                if old.diagonals[i]!=new.diagonals[i] {self.border_property(borders,name,Some(new.diagonals[i]),EDGES);}
            }
            if !self.doc.elements(borders).any(|_|true) && self.doc.attributes(borders).is_empty() {self.doc.detach(borders);}
        }
        if old.anchor != new.anchor {
            let v = match new.anchor {
                ibis_doc_model::CellAnchor::Top => None,
                ibis_doc_model::CellAnchor::Center => Some("center"),
                ibis_doc_model::CellAnchor::Bottom => Some("bottom"),
            };
            self.val(pr, "vAlign", v, ORDER);
        }
        if old.direction != new.direction {
            let v = (new.direction != ibis_doc_model::CellDirection::LrTb).then(|| new.direction.name());
            self.val(pr, "textDirection", v, ORDER);
        }
        if old.margins != new.margins {
            if new.margins == [0, 108 * 635, 0, 108 * 635] {
                self.remove_child(pr, "tcMar");
            } else {
                let mar = self.ensure(pr, "tcMar", ORDER);
                for c in self.doc.children(mar).to_vec() {
                    self.doc.detach(c);
                }
                for (name, val) in [("top", new.margins[0]), ("left", new.margins[3]), ("bottom", new.margins[2]), ("right", new.margins[1])] {
                    let e = self.doc.append_element(mar, &self.w(name));
                    self.doc.set_attr(e, "w:w", &(val / 635).to_string());
                    self.doc.set_attr(e, "w:type", "dxa");
                }
            }
        }
        if old.no_wrap != new.no_wrap {
            if new.no_wrap {
                self.ensure(pr, "noWrap", ORDER);
            } else {
                self.remove_child(pr, "noWrap");
            }
        }
        if old.hide_mark != new.hide_mark {
            if new.hide_mark {
                self.ensure(pr, "hideMark", ORDER);
            } else {
                self.remove_child(pr, "hideMark");
            }
        }
        // The cell's width follows the grid.
        if was.columns != t.columns || old.span != new.span || old.id != new.id {
            let row_width: i64 = t.columns.iter().sum();
            let _ = row_width;
            if let Some(w) = self.cell_width(t, new) {
                let e = self.ensure(pr, "tcW", ORDER);
                self.doc.set_attr(e, "w:w", &(w / 635).to_string());
                self.doc.set_attr(e, "w:type", "dxa");
            }
        }
    }

    /// `w:tblW` from the table's preferred width: twips for a width of its own (a column added as Word's Columns.Add does, K0158 D6), else
    /// `auto` (a new table, Word's Tables.Add).
    fn set_table_width(doc: &mut XmlDocument, width: NodeId, t: &FlowTable) {
        // A fixed table of a width in percent of the text's (fiftieths of one; #178): its `w:tblLayout` fixed is written with the borders.
        if let (None, Some(percent)) = (&t.autofit, t.fixed_percent) {
            doc.set_attr(width, "w:w", &percent.to_string());
            doc.set_attr(width, "w:type", "pct");
            return;
        }
        match t.autofit.as_ref().map(|f| f.width) {
            Some(ibis_doc_model::PreferredWidth::Fixed(emu)) => {
                doc.set_attr(width, "w:w", &(emu / 635).to_string());
                doc.set_attr(width, "w:type", "dxa");
            }
            _ => {
                doc.set_attr(width, "w:w", "0");
                doc.set_attr(width, "w:type", "auto");
            }
        }
    }

    /// A cell's width: the grid columns it covers in its row.
    fn cell_width(&self, t: &FlowTable, cell: &FlowCell) -> Option<i64> {
        let row = t.rows.iter().find(|r| r.cells.iter().any(|c| c.id == cell.id))?;
        let place = row.cells.iter().position(|c| c.id == cell.id)?;
        Self::cells_widths(t, row).nth(place)
    }

    /// The widths of `row`'s cells, in order: the grid columns each covers, by its place in the row (after the row's skipped columns).
    fn cells_widths<'t>(t: &'t FlowTable, row: &'t FlowRow) -> impl Iterator<Item = i64> + 't {
        row.cells.iter().scan(row.grid_before as usize, move |at, c| {
            let span = c.span.max(1) as usize;
            let width = t.columns.iter().skip(*at).take(span).sum();
            *at += span;
            Some(width)
        })
    }

    /// The element of a new table, its cells' paragraphs written from
    /// `template`'s element.
    // limit-ok: walks the document model, whose tables nest at most `MAX_TABLE_NESTING` (readers and commands keep to it)
    fn new_table(&mut self, t: &FlowTable, template: Option<&FlowParagraph>) -> Result<NodeId, Error> {
        // The paragraph the cells' are copied from (none in a new header).
        let copied = match template {
            Some(template) => {
                let source = self.map.paragraphs.get(&template.id).ok_or_else(|| unsupported("表の追加"))?;
                Some((template, source.atoms.clone(), self.pristine.by_path(&source.path).ok_or_else(|| unsupported("表の追加"))?))
            }
            None => None,
        };
        let w = |l: &str| format!("w:{l}");
        let tbl = self.doc.append_element(XmlDocument::ROOT, &w("tbl"));
        self.doc.detach(tbl);
        let pr = self.doc.append_element(tbl, &w("tblPr"));
        if let Some(ref st) = t.style {
            let s = self.doc.append_element(pr, &w("tblStyle"));
            self.doc.set_attr(s, "w:val", &st.id);
        }
        if let Some(f) = &t.floating {
            let tblp = self.doc.append_element(pr, &w("tblpPr"));
            Self::apply_table_float(&mut self.doc, tblp, f);
            if f.overlap == ibis_doc_model::TableOverlap::Never {
                let ov = self.doc.append_element(pr, &w("tblOverlap"));
                self.doc.set_attr(ov, "w:val", "never");
            }
        }
        if t.bidi_visual {
            self.doc.append_element(pr, &w("bidiVisual"));
        }
        let width = self.doc.append_element(pr, &w("tblW"));
        Self::set_table_width(&mut self.doc, width, t);
        if t.align != ibis_doc_model::FlowAlign::Left {
            let val = match t.align {
                ibis_doc_model::FlowAlign::Center => "center",
                ibis_doc_model::FlowAlign::Right => "right",
                _ => "left",
            };
            let jc = self.doc.append_element(pr, &w("jc"));
            self.doc.set_attr(jc, "w:val", val);
        }
        if let Some(sp) = t.cell_spacing.filter(|&s| s > 0) {
            let e = self.doc.append_element(pr, &w("tblCellSpacing"));
            self.doc.set_attr(e, "w:w", &(sp / 635).to_string());
            self.doc.set_attr(e, "w:type", "dxa");
        }
        // Before Word 2013, the indent is to the first cell's text.
        let ind = if self.map.table_indent_to_edge { t.indent } else { t.indent + t.text_inset() };
        if ind != 0 {
            let e = self.doc.append_element(pr, &w("tblInd"));
            self.doc.set_attr(e, "w:w", &(ind / 635).to_string());
            self.doc.set_attr(e, "w:type", "dxa");
        }
        let borders = self.doc.append_element(pr, &w("tblBorders"));
        for (i, name) in ["top", "left", "bottom", "right", "insideH", "insideV"].into_iter().enumerate() {
            // Model order: top, right, bottom, left, insideH, insideV.
            let b = t.borders[[0, 3, 2, 1, 4, 5][i]].flatten();
            let e = self.doc.append_element(borders, &w(name));
            match b {
                Some(b) => {
                    self.doc.set_attr(e, "w:val", "single");
                    self.doc.set_attr(e, "w:sz", &(b.width * 8 / 12_700).to_string());
                    self.doc.set_attr(e, "w:space", "0");
                    self.doc.set_attr(e, "w:color", &format!("{:06X}", b.color.0));
                }
                None => self.doc.set_attr(e, "w:val", "nil"),
            }
        }
        // A fixed table in percent of the text's width (above, `w:tblW`): its grid is cut or stretched to it, not fitted to its content (#178).
        if t.autofit.is_none() && t.fixed_percent.is_some() {
            let layout = self.doc.append_element(pr, &w("tblLayout"));
            self.doc.set_attr(layout, "w:type", "fixed");
        }
        // The cell margins at the sides the table's cells have (Word's 108 twips): written in the table, so that a file whose styles have no default table style (or none of the
        // named one), which would give none, reads them back (#227).
        if let Some(first) = t.rows.first().and_then(|r| r.cells.first()).filter(|c| c.margins == [0, 108 * 635, 0, 108 * 635]) {
            let mar = self.doc.append_element(pr, &w("tblCellMar"));
            for (name, val) in [("left", first.margins[3]), ("right", first.margins[1])] {
                let e = self.doc.append_element(mar, &w(name));
                self.doc.set_attr(e, "w:w", &(val / 635).to_string());
                self.doc.set_attr(e, "w:type", "dxa");
            }
        }
        // The last child of tblPr (the schema's order): the look of the table style.
        // With a style or without (Word writes them on a table without a style too, K0151).
        let look = self.doc.append_element(pr, &w("tblLook"));
        let l = t.look;
        let bits = [(l.first_row, 0x20, "w:firstRow"), (l.last_row, 0x40, "w:lastRow"), (l.first_column, 0x80, "w:firstColumn"), (l.last_column, 0x100, "w:lastColumn"), (l.no_hband, 0x200, "w:noHBand"), (l.no_vband, 0x400, "w:noVBand")];
        let val: u32 = bits.iter().filter(|b| b.0).map(|b| b.1).sum();
        self.doc.set_attr(look, "w:val", &format!("{val:04X}"));
        for (on, _, name) in bits {
            self.doc.set_attr(look, name, if on { "1" } else { "0" });
        }
        self.grid(tbl, &t.columns);
        for row in &t.rows {
            let tr = self.doc.append_element(tbl, &w("tr"));
            self.row_props(tr, &FlowRow::default(), row);
            // Each cell's width is that of the grid columns it covers, by its place in the row (a table made by an import may not have
            // numbered its cells: found by its id, every cell was the first's width, `.eml`'s header table).
            let widths: Vec<i64> = Self::cells_widths(t, row).collect();
            for (cell, width) in row.cells.iter().zip(widths) {
                let tc = self.doc.append_element(tr, &w("tc"));
                let tc_pr = self.doc.append_element(tc, &w("tcPr"));
                let tw = self.doc.append_element(tc_pr, &w("tcW"));
                self.doc.set_attr(tw, "w:w", &(width / 635).to_string());
                self.doc.set_attr(tw, "w:type", "dxa");
                if cell.span > 1 {
                    let e = self.doc.append_element(tc_pr, &w("gridSpan"));
                    self.doc.set_attr(e, "w:val", &cell.span.to_string());
                }
                self.vertical_merge(tc_pr, cell.merge);
                // A newly constructed table may have per-cell rules even
                // when its table-level grid is absent (for example, an
                // imported document with different borders on each row).
                // And its diagonals (K0157: docx_set_table_borders on a table made in this session).
                if cell.own_borders.iter().any(Option::is_some) || cell.diagonals.iter().any(Option::is_some) {
                    let borders = self.doc.append_element(tc_pr, &w("tcBorders"));
                    const EDGES: &[&str] = &["top", "start", "left", "bottom", "end", "right", "insideH", "insideV", "tl2br", "tr2bl"];
                    for (i, name) in ["top", "right", "bottom", "left"].into_iter().enumerate() {
                        self.border_property(borders, name, cell.own_borders[i], EDGES);
                    }
                    for (i, name) in ["tl2br", "tr2bl"].into_iter().enumerate() {
                        if cell.diagonals[i].is_some() {
                            self.border_property(borders, name, Some(cell.diagonals[i]), EDGES);
                        }
                    }
                }
                if cell.direction != ibis_doc_model::CellDirection::LrTb {
                    let e = self.doc.append_element(tc_pr, &w("textDirection"));
                    self.doc.set_attr(e, "w:val", cell.direction.name());
                }
                if cell.no_wrap {
                    self.doc.append_element(tc_pr, &w("noWrap"));
                }
                if cell.margins != [0, 108 * 635, 0, 108 * 635] {
                    let tc_mar = self.doc.append_element(tc_pr, &w("tcMar"));
                    for (name, val) in [("top", cell.margins[0]), ("left", cell.margins[3]), ("bottom", cell.margins[2]), ("right", cell.margins[1])] {
                        let e = self.doc.append_element(tc_mar, &w(name));
                        self.doc.set_attr(e, "w:w", &(val / 635).to_string());
                        self.doc.set_attr(e, "w:type", "dxa");
                    }
                }
                // The cell's fill: a table made in this session writes it as an edited one does (it was lost on saving).
                if let Some(c) = cell.shading {
                    let e = self.ensure(tc_pr, "shd", TC_PR_ORDER);
                    self.doc.set_attr(e, "w:val", "clear");
                    self.doc.set_attr(e, "w:color", "auto");
                    self.doc.set_attr(e, "w:fill", &format!("{:06X}", c.0));
                }
                // The cell's vertical alignment (an imported Hangul table's cells are centred or bottom-aligned).
                if cell.anchor != ibis_doc_model::CellAnchor::Top {
                    let e = self.ensure(tc_pr, "vAlign", TC_PR_ORDER);
                    let value = if cell.anchor == ibis_doc_model::CellAnchor::Center { "center" } else { "bottom" };
                    self.doc.set_attr(e, "w:val", value);
                }
                if cell.hide_mark {
                    self.ensure(tc_pr, "hideMark", TC_PR_ORDER);
                }
                for block in &cell.blocks {
                    match block {
                        Block::Paragraph(p) => match &copied {
                            Some((template, atoms, original)) => {
                                let node = self.doc.import(self.pristine, *original);
                                self.renew_para_ids(node);
                                let end = self.doc.children(tc).len();
                                self.doc.insert(tc, end, node);
                                self.write_copy(node, template, p, atoms)?;
                            }
                            None => {
                                let node = self.doc.append_element(tc, &w("p"));
                                let blank = FlowParagraph { id: p.id, ..FlowParagraph::default() };
                                self.paragraph(node, &blank, p, &[])?;
                            }
                        },
                        Block::Table(inner) => {
                            let node = self.new_table(inner, template)?;
                            let end = self.doc.children(tc).len();
                            self.doc.insert(tc, end, node);
                        }
                    }
                }
            }
        }
        Ok(tbl)
    }

    fn apply_table_float(doc: &mut XmlDocument, tblp: NodeId, f: &ibis_doc_model::TableFloat) {
        let horz = match f.horz_anchor {
            ibis_doc_model::TableAnchor::Margin => "margin",
            ibis_doc_model::TableAnchor::Page => "page",
            ibis_doc_model::TableAnchor::Text => "text",
        };
        let vert = match f.vert_anchor {
            ibis_doc_model::TableAnchor::Margin => "margin",
            ibis_doc_model::TableAnchor::Page => "page",
            ibis_doc_model::TableAnchor::Text => "text",
        };
        doc.set_attr(tblp, "w:horzAnchor", horz);
        doc.set_attr(tblp, "w:vertAnchor", vert);

        if let Some(spec) = f.x_align {
            let val = match spec {
                ibis_doc_model::TableAlign::Start => "left",
                ibis_doc_model::TableAlign::Center => "center",
                ibis_doc_model::TableAlign::End => "right",
                ibis_doc_model::TableAlign::Inside => "inside",
                ibis_doc_model::TableAlign::Outside => "outside",
                ibis_doc_model::TableAlign::Inline => "left",
            };
            doc.set_attr(tblp, "w:tblpXSpec", val);
            doc.remove_attr(tblp, "w:tblpX");
        } else {
            doc.set_attr(tblp, "w:tblpX", &(f.x / 635).to_string());
            doc.remove_attr(tblp, "w:tblpXSpec");
        }

        if let Some(spec) = f.y_align {
            let val = match spec {
                ibis_doc_model::TableAlign::Start => "top",
                ibis_doc_model::TableAlign::Center => "center",
                ibis_doc_model::TableAlign::End => "bottom",
                ibis_doc_model::TableAlign::Inside => "inside",
                ibis_doc_model::TableAlign::Outside => "outside",
                ibis_doc_model::TableAlign::Inline => "inline",
            };
            doc.set_attr(tblp, "w:tblpYSpec", val);
            doc.remove_attr(tblp, "w:tblpY");
        } else {
            doc.set_attr(tblp, "w:tblpY", &(f.y / 635).to_string());
            doc.remove_attr(tblp, "w:tblpYSpec");
        }

        doc.set_attr(tblp, "w:leftFromText", &(f.distance[0] / 635).to_string());
        doc.set_attr(tblp, "w:rightFromText", &(f.distance[1] / 635).to_string());
        doc.set_attr(tblp, "w:topFromText", &(f.distance[2] / 635).to_string());
        doc.set_attr(tblp, "w:bottomFromText", &(f.distance[3] / 635).to_string());
    }

    /// A size in percent of the page (`wp14:sizeRelH`, `wp14:sizeRelV`) is what Word draws, whatever `wp:extent` says: a side that gets another length loses it.
    fn drop_percent_size(&mut self, drawing: NodeId, cx: i64, cy: i64) {
        let Some(anchor) = self.doc.child(drawing, "anchor") else { return };
        let Some(extent) = self.doc.child(anchor, "extent") else { return };
        // A side of no length is read from the shape's own (`Reader::shape`).
        let own = self.doc.descendants(anchor).into_iter().find(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "ext" && self.doc.parent(n).is_some_and(|p| self.doc.local_name(p) == "xfrm"));
        for (side, length, name) in [("cx", cx, "sizeRelH"), ("cy", cy, "sizeRelV")] {
            let read = |n: NodeId| self.doc.attr(n, side).and_then(|v| v.parse::<i64>().ok()).filter(|&v| v != 0);
            if read(extent).or_else(|| own.and_then(read)).unwrap_or(0) != length {
                self.remove_child(anchor, name);
            }
        }
    }

    /// The elements of `drawing` but those in the drawing: the shapes of a canvas or a group, and the text of a box with the pictures in it, have sizes of their own.
    fn own_elements(&self, drawing: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut stack = vec![drawing];
        while let Some(n) = stack.pop() {
            out.push(n);
            if !matches!(self.doc.local_name(n), "wpc" | "wgp" | "txbxContent") {
                stack.extend(self.doc.elements(n).collect::<Vec<_>>().into_iter().rev());
            }
        }
        out
    }

    /// A picture's size set in its drawing (`wp:extent`, and the picture's
    /// `a:ext`), when it is not that already.
    fn set_picture_size(&mut self, drawing: NodeId, cx: i64, cy: i64) {
        let emu = (cx, cy);
        self.drop_percent_size(drawing, cx, cy);
        let (cx, cy) = (cx.to_string(), cy.to_string());
        for n in self.own_elements(drawing) {
            let local = self.doc.local_name(n).to_string();
            // A VML picture (`w:pict`) or an embedded object's preview (`w:object`, #402): the shape's `style` width and height, in points, where they changed.
            if local == "shape"
                && let Some(style) = self.doc.attr(n, "style").map(str::to_string)
                && let Some(new) = vml_style_with_size(&style, emu.0, emu.1)
            {
                self.doc.set_attr(n, "style", &new);
            }
            let is_ext = local == "extent" || (local == "ext" && self.doc.parent(n).is_some_and(|p| self.doc.local_name(p) == "xfrm"));
            if is_ext && (self.doc.attr(n, "cx") != Some(cx.as_str()) || self.doc.attr(n, "cy") != Some(cy.as_str())) {
                self.doc.set_attr(n, "cx", &cx);
                self.doc.set_attr(n, "cy", &cy);
            }
        }
    }

    /// The picture's turn, flips, cut and outline: `a:xfrm`'s rot, flipH and flipV,
    /// `pic:blipFill/a:srcRect` and `pic:spPr/a:ln`, as `look` says (left out when nothing is
    /// changed, as Word writes them). What `look` already says is not touched.
    fn set_picture_look(&mut self, drawing: NodeId, look: &ibis_doc_model::PictureLook) {
        if let Some(doc_pr) = self.doc.descendants(drawing).into_iter().find(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "docPr") {
            const DEC_URI: &str = "{C183D7F6-B498-43B3-948B-1728B52AA6E4}";
            if look.decorative {
                self.doc.remove_attr(doc_pr, "descr");
                self.doc.remove_attr(doc_pr, "title");
                let ext_lst = self.doc.child(doc_pr, "extLst").unwrap_or_else(|| {
                    self.doc.append_element(doc_pr, "a:extLst")
                });
                if self.doc.resolve_prefix(ext_lst, Some("a")).is_none() {
                    self.doc.set_attr(ext_lst, "xmlns:a", "http://schemas.openxmlformats.org/drawingml/2006/main");
                }
                let ext = self.doc.children(ext_lst).to_vec().into_iter().find(|&c| {
                    self.doc.is_element(c) && self.doc.local_name(c) == "ext" && self.doc.attr(c, "uri") == Some(DEC_URI)
                }).unwrap_or_else(|| {
                    let e = self.doc.append_element(ext_lst, "a:ext");
                    self.doc.set_attr(e, "uri", DEC_URI);
                    e
                });
                let dec = self.doc.children(ext).to_vec().into_iter().find(|&c| {
                    self.doc.is_element(c) && self.doc.local_name(c) == "decorative"
                }).unwrap_or_else(|| {
                    let d = self.doc.append_element(ext, "a1611:decorative");
                    self.doc.set_attr(d, "xmlns:a1611", "http://schemas.microsoft.com/office/drawing/2016/11/main");
                    d
                });
                self.doc.set_attr(dec, "val", "1");
            } else {
                if look.alt_text.description.is_empty() {
                    self.doc.remove_attr(doc_pr, "descr");
                } else {
                    self.doc.set_attr(doc_pr, "descr", &look.alt_text.description);
                }
                if look.alt_text.title.is_empty() {
                    self.doc.remove_attr(doc_pr, "title");
                } else {
                    self.doc.set_attr(doc_pr, "title", &look.alt_text.title);
                }
                if let Some(ext_lst) = self.doc.child(doc_pr, "extLst") {
                    let to_remove: Vec<_> = self.doc.children(ext_lst).to_vec().into_iter().filter(|&c| {
                        self.doc.is_element(c) && self.doc.local_name(c) == "ext" && (
                            self.doc.attr(c, "uri") == Some(DEC_URI) ||
                            self.doc.descendants(c).into_iter().any(|d| self.doc.is_element(d) && self.doc.local_name(d) == "decorative")
                        )
                    }).collect();
                    for ext in to_remove {
                        self.doc.detach(ext);
                    }
                    if self.doc.elements(ext_lst).next().is_none() {
                        self.doc.detach(ext_lst);
                    }
                }
            }
            if !look.name.is_empty() {
                self.doc.set_attr(doc_pr, "name", &look.name);
            }
        }
        let Some(pic) = self.doc.descendants(drawing).into_iter().find(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "pic") else { return };
        if let Some(xfrm) = self.doc.child(pic, "spPr").and_then(|p| self.doc.child(p, "xfrm")) {
            let set = |doc: &mut XmlDocument, name: &str, value: Option<&str>| match value {
                Some(v) => {
                    if doc.attr(xfrm, name) != Some(v) {
                        doc.set_attr(xfrm, name, v)
                    }
                }
                None => {
                    if doc.attr(xfrm, name).is_some() {
                        doc.remove_attr(xfrm, name)
                    }
                }
            };
            // The old value counts as no change when it says the same.
            let old_rot = self.doc.attr(xfrm, "rot").and_then(|v| v.parse::<i64>().ok()).map_or(0, |v| v.rem_euclid(21_600_000) as i32);
            let rot = look.rotation.to_string();
            if old_rot != look.rotation {
                set(&mut self.doc, "rot", (look.rotation != 0).then_some(rot.as_str()));
            }
            for (name, on) in [("flipH", look.flip_h), ("flipV", look.flip_v)] {
                let was = self.doc.attr(xfrm, name).is_some_and(|v| v == "1" || v == "true");
                if was != on {
                    set(&mut self.doc, name, on.then_some("1"));
                }
            }
        }
        if let Some(fill) = self.doc.child(pic, "blipFill") {
            let c = look.crop;
            let existing = self.doc.child(fill, "srcRect");
            let old = existing.map(|n| {
                let side = |doc: &XmlDocument, name: &str| doc.attr(n, name).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
                ibis_doc_model::Crop { left: side(&self.doc, "l"), top: side(&self.doc, "t"), right: side(&self.doc, "r"), bottom: side(&self.doc, "b") }
            });
            if old.unwrap_or_default() != c {
                let rect = match existing {
                    Some(n) => n,
                    None => {
                        let at = self.doc.children(fill).iter().position(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "blip").map_or(0, |i| i + 1);
                        self.doc.insert_element(fill, at, "a:srcRect")
                    }
                };
                if c == ibis_doc_model::Crop::default() {
                    self.doc.detach(rect);
                } else {
                    for (name, v) in [("l", c.left), ("t", c.top), ("r", c.right), ("b", c.bottom)] {
                        if v != 0 {
                            self.doc.set_attr(rect, name, &v.to_string());
                        } else if self.doc.attr(rect, name).is_some() {
                            self.doc.remove_attr(rect, name);
                        }
                    }
                }
            }
        }
        // 明るさ・コントラスト (a:lum) and 色 (a:duotone) in the blip, before its extension list. Each effect that changed is taken out and written again by the one writer of
        // them (`blip_effects`, `set_blip_effect`); the others are left as they are (a duotone in theme colours stays one).
        if let Some(blip) = self.doc.child(pic, "blipFill").and_then(|f| self.doc.child(f, "blip")) {
            let colour = crate::save::blip_effects::PictureColour { effects: look.effects, clear: look.clear, duotone: look.duotone, luminance: look.luminance };
            let read_lum = |doc: &XmlDocument, e: NodeId| {
                let v = |n: &str| doc.attr(e, n).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
                (v("bright"), v("contrast"))
            };
            let old_lum = self.doc.child(blip, "lum").map(|e| read_lum(self.doc, e)).filter(|l| *l != (0, 0));
            if old_lum != look.luminance {
                set_blip_effect(self.doc, blip, "lum", &colour);
            }
            let srgb_pair = |doc: &XmlDocument, e: NodeId| -> Option<(ibis_doc_model::Rgb, ibis_doc_model::Rgb)> {
                let colors: Vec<ibis_doc_model::Rgb> = doc.children(e).iter().filter(|&&c| doc.is_element(c) && doc.local_name(c) == "srgbClr").filter_map(|&c| doc.attr(c, "val").and_then(|v| u32::from_str_radix(v, 16).ok()).map(ibis_doc_model::Rgb)).collect();
                Some((*colors.first()?, *colors.get(1)?))
            };
            let existing = self.doc.child(blip, "duotone");
            // A duotone in other colours than sRGB ones (theme colours) is left as it is unless the
            // picture's changed to another.
            let old_duotone = existing.and_then(|e| srgb_pair(self.doc, e)).or(existing.map(|_| look.duotone).flatten());
            if existing.is_some() != look.duotone.is_some() || old_duotone != look.duotone {
                set_blip_effect(self.doc, blip, "duotone", &colour);
            }
            // 透明色・色の変更 (a:clrChange): the colour made clear (to the same colour with no alpha), else a colour changed into another, written as the new picture's writer
            // (`picture_look_xml`) writes it (#365 T25: a picture given a clear colour and changed in place lost it). One in other colours than sRGB ones is left as it is.
            let wanted_change = match (look.clear, look.effects.change) {
                (Some(rgb), _) => Some((rgb, None)),
                (None, Some((from, to))) => Some((from, Some(to))),
                (None, None) => None,
            };
            let existing_change = self.doc.child(blip, "clrChange");
            let srgb_of = |doc: &XmlDocument, e: NodeId, side: &str| -> Option<(ibis_doc_model::Rgb, bool)> {
                let c = doc.child(doc.child(e, side)?, "srgbClr")?;
                let rgb = ibis_doc_model::Rgb(u32::from_str_radix(doc.attr(c, "val")?, 16).ok()?);
                Some((rgb, doc.child(c, "alpha").and_then(|a| doc.attr(a, "val")) == Some("0")))
            };
            let old_change = existing_change.and_then(|e| {
                let (from, _) = srgb_of(self.doc, e, "clrFrom")?;
                let (to, clear) = srgb_of(self.doc, e, "clrTo")?;
                Some((from, (!(clear && to == from)).then_some(to)))
            });
            if old_change != wanted_change && (existing_change.is_none() || old_change.is_some() || wanted_change.is_some()) {
                set_blip_effect(self.doc, blip, "clrChange", &colour);
            }
            // 1 色で塗る (a:clrRepl; #365 T25c: a picture put in and given it lost it). One in other colours than sRGB ones is left as it is.
            let existing_repl = self.doc.child(blip, "clrRepl");
            let old_repl = existing_repl.and_then(|e| self.doc.child(e, "srgbClr")).and_then(|c| self.doc.attr(c, "val")).and_then(|v| u32::from_str_radix(v, 16).ok()).map(ibis_doc_model::Rgb);
            if old_repl != look.effects.replace && (existing_repl.is_none() || old_repl.is_some() || look.effects.replace.is_some()) {
                set_blip_effect(self.doc, blip, "clrRepl", &colour);
            }
            // 透明度 (a:alphaModFix)
            let existing_alpha = self.doc.child(blip, "alphaModFix");
            let old_alpha = existing_alpha.and_then(|e| self.doc.attr(e, "amt")).and_then(|v| v.parse::<i32>().ok());
            if old_alpha != look.effects.opacity {
                set_blip_effect(self.doc, blip, "alphaModFix", &colour);
            }
            // 彩度 (a:satMod)
            let existing_sat = self.doc.child(blip, "satMod");
            let old_sat = existing_sat.and_then(|e| self.doc.attr(e, "amt")).and_then(|v| v.parse::<i32>().ok());
            if old_sat != look.effects.saturation {
                set_blip_effect(self.doc, blip, "satMod", &colour);
            }
            // 白黒 (a:biLevel)
            let existing_bilevel = self.doc.child(blip, "biLevel");
            let old_bilevel = existing_bilevel.and_then(|e| self.doc.attr(e, "thresh")).and_then(|v| v.parse::<i32>().ok());
            if old_bilevel != look.effects.bilevel {
                set_blip_effect(self.doc, blip, "biLevel", &colour);
            }
            // グレースケール (a:grayscl)
            let existing_grayscl = self.doc.child(blip, "grayscl");
            let old_grayscl = existing_grayscl.is_some();
            if old_grayscl != look.effects.grayscale {
                set_blip_effect(self.doc, blip, "grayscl", &colour);
            }
        }
        if let Some(sp_pr) = self.doc.child(pic, "spPr") {
            let existing_ln = self.doc.child(sp_pr, "ln");
            match &look.stroke {
                None => {
                    if let Some(ln) = existing_ln {
                        self.doc.detach(ln);
                    }
                }
                Some(stroke) => {
                    let ln = match existing_ln {
                        Some(ln) => ln,
                        None => {
                            let at = self.doc.children(sp_pr).iter().position(|&n| {
                                self.doc.is_element(n) && matches!(self.doc.local_name(n), "effectLst" | "effectDag" | "scene3d" | "sp3d" | "extLst")
                            }).unwrap_or_else(|| self.doc.children(sp_pr).len());
                            self.doc.insert_element(sp_pr, at, "a:ln")
                        }
                    };
                    self.doc.set_attr(ln, "w", &stroke.width.to_string());
                    let rgb_hex = format!("{:06X}", stroke.color.rgb.0);
                    let fill = self.doc.children(ln).iter().copied().find(|&n| self.doc.is_element(n) && matches!(self.doc.local_name(n), "solidFill" | "noFill" | "gradFill"));
                    let solid_fill = match fill {
                        Some(f) if self.doc.local_name(f) == "solidFill" => f,
                        Some(f) => {
                            let at = self.doc.children(ln).iter().position(|&c| c == f).unwrap_or(0);
                            self.doc.detach(f);
                            self.doc.insert_element(ln, at, "a:solidFill")
                        }
                        None => self.doc.insert_element(ln, 0, "a:solidFill"),
                    };
                    let srgb = self.doc.child(solid_fill, "srgbClr");
                    match srgb {
                        Some(s) => self.doc.set_attr(s, "val", &rgb_hex),
                        None => {
                            for c in self.doc.children(solid_fill).to_vec() {
                                self.doc.detach(c);
                            }
                            let s = self.doc.append_element(solid_fill, "a:srgbClr");
                            self.doc.set_attr(s, "val", &rgb_hex);
                        }
                    }
                    let existing_dash = self.doc.child(ln, "prstDash");
                    if stroke.dash == ibis_doc_model::LineDash::Solid {
                        if let Some(d) = existing_dash {
                            self.doc.detach(d);
                        }
                    } else {
                        let dash_val = stroke.dash.name();
                        match existing_dash {
                            Some(d) => self.doc.set_attr(d, "val", dash_val),
                            None => {
                                let d = self.doc.append_element(ln, "a:prstDash");
                                self.doc.set_attr(d, "val", dash_val);
                            }
                        }
                    }
                }
            }
            // ぼかし・ソフトエッジ (a:softEdge in a:effectLst)
            let existing_effect_lst = self.doc.child(sp_pr, "effectLst");
            match look.soft_edge {
                None => {
                    if let Some(effect_lst) = existing_effect_lst {
                        if let Some(se) = self.doc.child(effect_lst, "softEdge") {
                            self.doc.detach(se);
                        }
                        if self.doc.elements(effect_lst).next().is_none() {
                            self.doc.detach(effect_lst);
                        }
                    }
                }
                Some(rad) => {
                    let effect_lst = match existing_effect_lst {
                        Some(e) => e,
                        None => {
                            let at = self.doc.children(sp_pr).iter().position(|&n| {
                                self.doc.is_element(n) && matches!(self.doc.local_name(n), "effectDag" | "scene3d" | "sp3d" | "extLst")
                            }).unwrap_or_else(|| self.doc.children(sp_pr).len());
                            self.doc.insert_element(sp_pr, at, "a:effectLst")
                        }
                    };
                    let se = match self.doc.child(effect_lst, "softEdge") {
                        Some(se) => se,
                        None => self.doc.append_element(effect_lst, "a:softEdge"),
                    };
                    self.doc.set_attr(se, "rad", &rad.to_string());
                }
            }
            // 図形に合わせてトリミング: the shape it is cut to. The file's own stays when it says the same (its adjust values, and what is not read of a drawn shape).
            let was = self.doc.elements(sp_pr).find(|&n| matches!(self.doc.local_name(n), "prstGeom" | "custGeom"));
            let new = look.geometry.clone().unwrap_or(ibis_doc_model::Geometry::Rect);
            if was.is_none_or(|n| Self::geometry_of(self.doc, n) != new) {
                self.set_picture_geometry(sp_pr, &new);
            }
        }
    }

    /// The shape a `prstGeom` or a `custGeom` of the file says, as the reader reads it.
    fn geometry_of(doc: &XmlDocument, node: NodeId) -> ibis_doc_model::Geometry {
        let declared = match doc.prefix(node) {
            Some(prefix) => format!("xmlns:{prefix}"),
            None => "xmlns".to_string(),
        };
        let holder = format!(r#"<holder {declared}="http://schemas.openxmlformats.org/drawingml/2006/main"/>"#);
        let mut alone = XmlDocument::parse(holder.as_bytes()).expect("the holder's XML");
        let root = alone.root_element().expect("the holder");
        let copy = alone.import(doc, node);
        alone.insert(root, 0, copy);
        let bytes = alone.to_bytes();
        let text = String::from_utf8_lossy(&bytes);
        let read = roxmltree::Document::parse(&text).ok();
        crate::geometry::geometry(read.as_ref().and_then(|d| d.root_element().first_element_child()))
    }

    /// The shape a picture is cut to, in place of the one `sp_pr` has: as a picture of the file says it, if one says the same (a picture put in another's place is an element of its own, and the
    /// model does not have all the file says: the list of the adjust values of a drawn shape, a value past its limit).
    fn set_picture_geometry(&mut self, sp_pr: NodeId, geometry: &ibis_doc_model::Geometry) {
        let old = self.pristine;
        let said = old
            .descendants(XmlDocument::ROOT)
            .into_iter()
            .filter(|&n| old.is_element(n) && matches!(old.local_name(n), "prstGeom" | "custGeom"))
            .filter(|&n| old.parent(n).and_then(|p| old.parent(p)).is_some_and(|p| old.local_name(p) == "pic"))
            .find(|&n| Self::geometry_of(old, n) == *geometry);
        self.set_geometry(sp_pr, geometry);
        let written = self.doc.elements(sp_pr).find(|&n| matches!(self.doc.local_name(n), "prstGeom" | "custGeom"));
        // (Its prefix has to mean the same here.)
        if let (Some(said), Some(written)) = (said, written)
            && old.prefix(said) == self.doc.prefix(written)
        {
            let copy = self.doc.import(old, said);
            self.doc.insert_before(written, copy);
            self.doc.detach(written);
        }
    }

    /// `geometry` in place of the one `sp_pr` has.
    fn set_geometry(&mut self, sp_pr: NodeId, geometry: &ibis_doc_model::Geometry) {
        let Ok(xml) = crate::save::pptx_new::geometry_xml(&drawing_prefixes(), geometry) else { return };
        for c in self.doc.children(sp_pr).to_vec() {
            if self.doc.is_element(c) && matches!(self.doc.local_name(c), "custGeom" | "prstGeom") {
                self.doc.detach(c);
            }
        }
        let element = self.drawing_fragment(&xml);
        let at = self.doc.children(sp_pr).iter().rposition(|&c| self.doc.is_element(c) && self.doc.local_name(c) == "xfrm").map_or(0, |i| i + 1);
        self.doc.insert(sp_pr, at, element);
    }

    /// The element of `xml` (of the prefix `a`), to be put in the document.
    fn drawing_fragment(&mut self, xml: &str) -> NodeId {
        let xml = format!(r#"<w:holder xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{xml}</w:holder>"#);
        let parsed = XmlDocument::parse(xml.as_bytes()).expect("the element's XML");
        let holder = parsed.root_element().expect("the holder");
        let imported = self.doc.import(&parsed, holder);
        let inner = self.doc.children(imported).iter().copied().find(|&c| self.doc.is_element(c)).expect("the element");
        self.doc.detach(inner);
        inner
    }

    /// A new inline picture (`w:drawing`) of the media related as `rid`.
    /// A new text box: an anchored `wps:wsp` in a `w:drawing` (inside
    /// `mc:AlternateContent`, as Word writes it), the frame, fill and line of
    /// `shape` and `body`'s text.
    fn new_shape(&mut self, shape: &Shape, text: Option<&ibis_doc_model::TextBody>) -> NodeId {
        let default_body = ibis_doc_model::TextBody::default();
        let body = text.unwrap_or(&default_body);
        let px = drawing_prefixes();
        let geometry = match &shape.kind {
            ShapeKind::Auto(a) => crate::save::pptx_new::geometry_xml(&px, &a.geometry)
                .unwrap_or_else(|_| r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#.to_string()),
            ShapeKind::Line(_) => r#"<a:prstGeom prst="line"><a:avLst/></a:prstGeom>"#.to_string(),
            _ => r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#.to_string(),
        };
        let is_ink = text.is_none()
            && matches!(&shape.kind, ShapeKind::Auto(a) if matches!(&a.geometry, ibis_doc_model::Geometry::Formula(f) if f.preset.is_none()));
        // A line, or a shape of an elbow or curved connector's geometry, is a connector (`wps:cNvCnPr`, with what it is glued to).
        let is_line = matches!(shape.kind, ShapeKind::Line(_)) || matches!(&shape.kind, ShapeKind::Auto(a) if a.geometry.preset_name().is_some_and(|n| n.contains("Connector")));
        let connector_pr = {
            let glue = shape.floating.as_ref().map(|f| f.glue).unwrap_or_default();
            let end = |tag: &str, e: Option<(u64, u32)>| e.map(|(id, idx)| format!(r#"<a:{tag} id="{id}" idx="{idx}"/>"#)).unwrap_or_default();
            format!("<wps:cNvCnPr>{}{}</wps:cNvCnPr>", end("stCxn", glue.start), end("endCxn", glue.end))
        };
        let flips = format!(
            "{}{}{}",
            if shape.rotation != 0 { format!(r#" rot="{}""#, shape.rotation) } else { String::new() },
            if shape.flip_h { r#" flipH="1""# } else { "" },
            if shape.flip_v { r#" flipV="1""# } else { "" },
        );
        let root = self.doc.root_element().unwrap_or(XmlDocument::ROOT);
        let used_ids: std::collections::HashSet<u64> = self.doc.descendants(root).into_iter().filter(|&n| self.doc.is_element(n) && matches!(self.doc.local_name(n), "docPr" | "cNvPr")).filter_map(|n| self.doc.attr(n, "id").and_then(|v| v.parse::<u64>().ok())).collect();
        // The shape's own number when it is free (connectors name the shapes they are glued to by it), else the next one.
        let id = if shape.id.0 > 0 && !used_ids.contains(&shape.id.0) { shape.id.0 } else { used_ids.iter().max().copied().unwrap_or(0) + 1 };
        let (cx, cy) = (shape.frame.width, shape.frame.height);
        let (fill, line) = match &shape.kind {
            ShapeKind::Auto(a) => (
                crate::save::pptx_new::fill_xml(&px, &a.fill).unwrap_or_else(|_| "<a:noFill/>".to_string()),
                crate::save::pptx_new::line_xml(&px, a.stroke.as_ref()) + &crate::save::pptx_new::auto_effects_xml(&px, a).unwrap_or_default(),
            ),
            ShapeKind::Line(stroke) => (String::new(), crate::save::pptx_new::line_xml(&px, Some(stroke))),
            _ => ("<a:noFill/>".to_string(), "<a:ln><a:noFill/></a:ln>".to_string()),
        };
        if body.paragraphs.iter().flat_map(|p| &p.runs).any(|r| text_effects_look(&r.style) != TextEffectsLook::default()) {
            self.ensure_w14_ignorable();
        }
        let lists = self.new_box_lists(body);
        let off = self.styles.paragraph_base(None, None).0.counts_off();
        let paragraphs = new_shape_paragraphs_xml(body, &|i| new_box_ppr_xml(body, &body.paragraphs[i], lists[i], self.rtl_by_default, &off));
        let wrap = if body.wrap { "square" } else { "none" };
        let vertical = body_vertical(body);
        let i = body.insets;
        let anchor_val = match text.map(|b| b.anchor).unwrap_or(ibis_doc_model::VerticalAnchor::Top) {
            ibis_doc_model::VerticalAnchor::Top => "t",
            ibis_doc_model::VerticalAnchor::Middle => "ctr",
            ibis_doc_model::VerticalAnchor::Bottom => "b",
        };
        let xml = format!(
            concat!(
                r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><mc:Choice Requires="wps">"#,
                r#"<w:drawing xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
                r#"<wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:docPr id="{id}" name="{name} {id}"/><wp:cNvGraphicFramePr/>"#,
                r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp>{csp}"#,
                r#"<wps:spPr><a:xfrm{flips}><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>{geometry}{fill}{line}</wps:spPr>"#,
                "{txbx}",
                r#"<wps:bodyPr rot="0" vert="{vertical}" wrap="{wrap}" lIns="{l}" tIns="{t}" rIns="{r}" bIns="{b}" anchor="{anchor}" anchorCtr="0"><a:noAutofit/></wps:bodyPr>"#,
                r#"</wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></mc:Choice></mc:AlternateContent>"#
            ),
            cx = cx, cy = cy, id = id, fill = fill, line = line, geometry = geometry, flips = flips, l = i.left, t = i.top, r = i.right, b = i.bottom, anchor = anchor_val, wrap = wrap, vertical = vertical,
            // As Word names them, in the UI's language.
            name = match (crate::english_names(), text.is_some(), is_line, is_ink) {
                (false, true, _, _) => "テキスト ボックス", // i18n-ok（文書に保存する名前。ibis-formats は表を持たない）
                (false, false, true, _) => "直線", // i18n-ok（同上）
                (false, false, false, true) => "インク", // i18n-ok（同上）
                (false, false, false, false) => "図形", // i18n-ok（同上）
                (true, true, _, _) => "Text Box",
                (true, false, true, _) => "Straight Connector",
                (true, false, false, true) => "Ink",
                (true, false, false, false) => "Shape",
            },
            csp = if matches!(&shape.kind, ShapeKind::Auto(a) if a.text_box) || matches!(shape.kind, ShapeKind::TextBox(_)) { r#"<wps:cNvSpPr txBox="1"/>"# } else if is_line { connector_pr.as_str() } else { r#"<wps:cNvSpPr/>"# },
            txbx = if text.is_some() { format!("<wps:txbx><w:txbxContent>{paragraphs}</w:txbxContent></wps:txbx>") } else { String::new() },
        );
        let parsed = XmlDocument::parse(xml.as_bytes()).expect("the shape's XML");
        let alt = parsed.root_element().expect("the text box");
        let node = self.doc.import(&parsed, alt);
        // The prefixes the part declares already need no declaration here.
        for (holder, prefix, ns) in [(node, "mc", "http://schemas.openxmlformats.org/markup-compatibility/2006")] {
            if self.doc.lookup_prefix(root, ns).as_deref() == Some(prefix) {
                self.doc.remove_attr(holder, &format!("xmlns:{prefix}"));
            }
        }
        if let Some(drawing) = self.doc.descendants(node).into_iter().find(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "drawing") {
            for (prefix, ns) in [("w", "http://schemas.openxmlformats.org/wordprocessingml/2006/main"), ("wp", "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing")] {
                if self.doc.lookup_prefix(root, ns).as_deref() == Some(prefix) {
                    self.doc.remove_attr(drawing, &format!("xmlns:{prefix}"));
                }
            }
            self.configure_drawing_anchor(drawing, shape.floating.as_ref());
        }
        node
    }

    fn wsp_xml(&mut self, shape: &Shape, text: Option<&ibis_doc_model::TextBody>, id: u64, off_x: i64, off_y: i64, include_cnvpr: bool) -> String {
        let default_body = ibis_doc_model::TextBody::default();
        let body = text.unwrap_or(&default_body);
        let px = drawing_prefixes();
        let geometry = match &shape.kind {
            ShapeKind::Auto(a) => crate::save::pptx_new::geometry_xml(&px, &a.geometry)
                .unwrap_or_else(|_| r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#.to_string()),
            ShapeKind::Line(_) => r#"<a:prstGeom prst="line"><a:avLst/></a:prstGeom>"#.to_string(),
            _ => r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#.to_string(),
        };
        let is_ink = text.is_none()
            && matches!(&shape.kind, ShapeKind::Auto(a) if matches!(&a.geometry, ibis_doc_model::Geometry::Formula(f) if f.preset.is_none()));
        let is_line = matches!(shape.kind, ShapeKind::Line(_)) || matches!(&shape.kind, ShapeKind::Auto(a) if a.geometry.preset_name().is_some_and(|n| n.contains("Connector")));
        let connector_pr = {
            let glue = shape.floating.as_ref().map(|f| f.glue).unwrap_or_default();
            let end = |tag: &str, e: Option<(u64, u32)>| e.map(|(id, idx)| format!(r#"<a:{tag} id="{id}" idx="{idx}"/>"#)).unwrap_or_default();
            format!("<wps:cNvCnPr>{}{}</wps:cNvCnPr>", end("stCxn", glue.start), end("endCxn", glue.end))
        };
        let flips = format!(
            "{}{}{}",
            if shape.rotation != 0 { format!(r#" rot="{}""#, shape.rotation) } else { String::new() },
            if shape.flip_h { r#" flipH="1""# } else { "" },
            if shape.flip_v { r#" flipV="1""# } else { "" },
        );
        let (cx, cy) = (shape.frame.width, shape.frame.height);
        let (fill, line) = match &shape.kind {
            ShapeKind::Auto(a) => (
                crate::save::pptx_new::fill_xml(&px, &a.fill).unwrap_or_else(|_| "<a:noFill/>".to_string()),
                crate::save::pptx_new::line_xml(&px, a.stroke.as_ref()) + &crate::save::pptx_new::auto_effects_xml(&px, a).unwrap_or_default(),
            ),
            ShapeKind::Line(stroke) => (String::new(), crate::save::pptx_new::line_xml(&px, Some(stroke))),
            _ => ("<a:noFill/>".to_string(), "<a:ln><a:noFill/></a:ln>".to_string()),
        };
        if body.paragraphs.iter().flat_map(|p| &p.runs).any(|r| text_effects_look(&r.style) != TextEffectsLook::default()) {
            self.ensure_w14_ignorable();
        }
        let lists = self.new_box_lists(body);
        let off = self.styles.paragraph_base(None, None).0.counts_off();
        let paragraphs = new_shape_paragraphs_xml(body, &|i| new_box_ppr_xml(body, &body.paragraphs[i], lists[i], self.rtl_by_default, &off));
        let wrap = if body.wrap { "square" } else { "none" };
        let vertical = body_vertical(body);
        let i = body.insets;
        let anchor_val = match text.map(|b| b.anchor).unwrap_or(ibis_doc_model::VerticalAnchor::Top) {
            ibis_doc_model::VerticalAnchor::Top => "t",
            ibis_doc_model::VerticalAnchor::Middle => "ctr",
            ibis_doc_model::VerticalAnchor::Bottom => "b",
        };
        let name = match (crate::english_names(), text.is_some(), is_line, is_ink) {
            (false, true, _, _) => "テキスト ボックス", // i18n-ok（文書に保存する名前。ibis-formats は表を持たない）
            (false, false, true, _) => "直線", // i18n-ok（同上）
            (false, false, false, true) => "インク", // i18n-ok（同上）
            (false, false, false, false) => "図形", // i18n-ok（同上）
            (true, true, _, _) => "Text Box",
            (true, false, true, _) => "Straight Connector",
            (true, false, false, true) => "Ink",
            (true, false, false, false) => "Shape",
        };
        let cnvpr = if include_cnvpr {
            format!(r#"<wps:cNvPr id="{id}" name="{name} {id}"/>"#)
        } else {
            String::new()
        };
        // A text box made as one (GitHub issue #366: `AutoShape::text_box`); a shape with text typed into it is a shape.
        let csp = if matches!(&shape.kind, ShapeKind::Auto(a) if a.text_box) || matches!(shape.kind, ShapeKind::TextBox(_)) { r#"<wps:cNvSpPr txBox="1"/>"# } else if is_line { connector_pr.as_str() } else { r#"<wps:cNvSpPr/>"# };
        let txbx = if text.is_some() { format!("<wps:txbx><w:txbxContent>{paragraphs}</w:txbxContent></wps:txbx>") } else { String::new() };
        format!(
            concat!(
                "<wps:wsp>{cnvpr}{csp}",
                r#"<wps:spPr><a:xfrm{flips}><a:off x="{off_x}" y="{off_y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>{geometry}{fill}{line}</wps:spPr>"#,
                "{txbx}",
                r#"<wps:bodyPr rot="0" vert="{vertical}" wrap="{wrap}" lIns="{l}" tIns="{t}" rIns="{r}" bIns="{b}" anchor="{anchor}" anchorCtr="0"><a:noAutofit/></wps:bodyPr>"#,
                "</wps:wsp>"
            ),
            cnvpr = cnvpr, csp = csp, flips = flips, off_x = off_x, off_y = off_y, cx = cx, cy = cy,
            geometry = geometry, fill = fill, line = line, txbx = txbx,
            l = i.left, t = i.top, r = i.right, b = i.bottom, anchor = anchor_val, wrap = wrap, vertical = vertical,
        )
    }

    /// A new group shape (`<wpg:wgp>` inside `<mc:AlternateContent>`), containing `shapes`. One with a member that cannot be written is refused, not saved without it.
    fn new_group_shape(&mut self, group: &ibis_doc_model::ShapeGroup, shapes: &[&Shape]) -> Result<NodeId, Error> {
        let root = self.doc.root_element().unwrap_or(XmlDocument::ROOT);
        let mut used_ids: std::collections::HashSet<u64> = self
            .doc
            .descendants(root)
            .into_iter()
            .filter(|&n| self.doc.is_element(n) && matches!(self.doc.local_name(n), "docPr" | "cNvPr"))
            .filter_map(|n| self.doc.attr(n, "id").and_then(|v| v.parse::<u64>().ok()))
            .collect();

        let pos_of = |s: &Shape| -> (i64, i64) {
            s.floating.as_ref().map_or((s.frame.x, s.frame.y), |f| (f.offset_x, f.offset_y))
        };
        let min_x = shapes.iter().map(|s| pos_of(s).0).min().unwrap_or(0);
        let min_y = shapes.iter().map(|s| pos_of(s).1).min().unwrap_or(0);
        let max_x = shapes.iter().map(|s| pos_of(s).0 + s.frame.width).max().unwrap_or(min_x + 1);
        let max_y = shapes.iter().map(|s| pos_of(s).1 + s.frame.height).max().unwrap_or(min_y + 1);
        let group_cx = (max_x - min_x).max(1);
        let group_cy = (max_y - min_y).max(1);

        let group_id = group
            .native_id
            .parse::<u64>()
            .ok()
            .filter(|&id| id > 0 && !used_ids.contains(&id))
            .unwrap_or_else(|| used_ids.iter().max().copied().unwrap_or(0) + 1);
        used_ids.insert(group_id);
        let group_name = if !group.name.is_empty() {
            group.name.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
        } else if crate::english_names() {
            format!("Group {group_id}")
        } else {
            format!("グループ {group_id}") // i18n-ok（文書に保存する名前。ibis-formats は表を持たない）
        };

        let mut leaves = std::collections::HashMap::new();
        let mut copied: Vec<NodeId> = Vec::new();
        for s in shapes {
            let child_id = if s.id.0 > 0 && !used_ids.contains(&s.id.0) {
                s.id.0
            } else {
                used_ids.iter().max().copied().unwrap_or(0) + 1
            };
            used_ids.insert(child_id);
            let (sx, sy) = pos_of(s);
            let off_x = sx - min_x;
            let off_y = sy - min_y;
            let xml = match &s.kind {
                ShapeKind::Picture(pic) => {
                    // The place of the element, which is put in below.
                    let picture = self.picture_element(s, pic)?;
                    self.set_member_frame(picture, Some((off_x, off_y)), Some((s.frame.width, s.frame.height)));
                    self.set_picture_look(picture, &picture_shape_look(s, pic));
                    if let Some(nv) = self.doc.path(picture, &["nvPicPr", "cNvPr"]) {
                        self.doc.set_attr(nv, "id", &child_id.to_string());
                    }
                    copied.push(picture);
                    format!(r#"<wpg:copied at="{}"/>"#, copied.len() - 1)
                }
                ShapeKind::Chart(_) => return Err(unsupported("グラフのグループ化")),
                _ if let Some(member) = self.copied_shape(s)? => {
                    self.set_member_frame(member, Some((off_x, off_y)), Some((s.frame.width, s.frame.height)));
                    match self.doc.child(member, "cNvPr") {
                        Some(nv) => self.doc.set_attr(nv, "id", &child_id.to_string()),
                        None => {
                            let name = self.doc.name(member).replace(self.doc.local_name(member), "cNvPr");
                            let nv = self.doc.insert_element(member, 0, &name);
                            self.doc.set_attr(nv, "id", &child_id.to_string());
                            self.doc.set_attr(nv, "name", &format!("Shape {child_id}"));
                        }
                    }
                    copied.push(member);
                    format!(r#"<wpg:copied at="{}"/>"#, copied.len() - 1)
                }
                _ => self.wsp_xml(s, shape_body(s), child_id, off_x, off_y, true),
            };
            leaves.insert(s.id, xml);
        }

        // Imported leaves are already in document coordinates. The nested
        // groups use identity transforms in the outer group's coordinate space.
        // limit-ok: walks the document model, whose tables nest at most `MAX_TABLE_NESTING` (readers and commands keep to it)
        fn members_xml(
            group: &ibis_doc_model::ShapeGroup,
            leaves: &std::collections::HashMap<ibis_doc_model::ShapeId, String>,
            cx: i64,
            cy: i64,
            used_ids: &mut std::collections::HashSet<u64>,
            out: &mut String,
        ) {
            for member in &group.children {
                match member {
                    ibis_doc_model::GroupMember::Shape(id) => {
                        if let Some(xml) = leaves.get(id) {
                            out.push_str(xml);
                        }
                    }
                    ibis_doc_model::GroupMember::Group(group) => {
                        use std::fmt::Write as _;
                        let mut children = String::new();
                        members_xml(group, leaves, cx, cy, used_ids, &mut children);
                        if !children.is_empty() {
                            let id = group.native_id.parse::<u64>().ok()
                                .filter(|id| *id > 0 && !used_ids.contains(id))
                                .unwrap_or_else(|| used_ids.iter().max().copied().unwrap_or(0) + 1);
                            used_ids.insert(id);
                            let name = group.name.replace('&', "&amp;").replace('<', "&lt;")
                                .replace('>', "&gt;").replace('"', "&quot;");
                            let _ = write!(out, concat!(
                                r#"<wpg:grpSp><wpg:cNvPr id="{0}" name="{1}"/><wpg:cNvGrpSpPr/>"#,
                                r#"<wpg:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{2}" cy="{3}"/>"#,
                                r#"<a:chOff x="0" y="0"/><a:chExt cx="{2}" cy="{3}"/></a:xfrm></wpg:grpSpPr>"#,
                                "{4}</wpg:grpSp>"
                            ), id, name, cx, cy, children);
                        }
                    }
                }
            }
        }
        let mut children_xml = String::new();
        members_xml(group, &leaves, group_cx, group_cy, &mut used_ids, &mut children_xml);

        let xml = format!(
            concat!(
                r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><mc:Choice Requires="wpg">"#,
                r#"<w:drawing xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
                r#"<wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:docPr id="{id}" name="{name}"/><wp:cNvGraphicFramePr/>"#,
                r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup"><wpg:wgp><wpg:cNvGrpSpPr/>"#,
                r#"<wpg:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/><a:chOff x="0" y="0"/><a:chExt cx="{cx}" cy="{cy}"/></a:xfrm></wpg:grpSpPr>"#,
                "{children}",
                r#"</wpg:wgp></a:graphicData></a:graphic></wp:inline></w:drawing></mc:Choice></mc:AlternateContent>"#
            ),
            cx = group_cx,
            cy = group_cy,
            id = group_id,
            name = group_name,
            children = children_xml,
        );
        let parsed = XmlDocument::parse(xml.as_bytes()).expect("the group shape's XML");
        let alt = parsed.root_element().expect("the group shape");
        let node = self.doc.import(&parsed, alt);
        for place in self.doc.descendants(node) {
            if self.doc.is_element(place)
                && self.doc.name(place) == "wpg:copied"
                && let Some(&member) = self.doc.attr(place, "at").and_then(|v| v.parse::<usize>().ok()).and_then(|i| copied.get(i))
            {
                self.doc.insert_before(place, member);
                self.doc.detach(place);
            }
        }
        for (holder, prefix, ns) in [(node, "mc", "http://schemas.openxmlformats.org/markup-compatibility/2006")] {
            if self.doc.lookup_prefix(root, ns).as_deref() == Some(prefix) {
                self.doc.remove_attr(holder, &format!("xmlns:{prefix}"));
            }
        }
        let mut group_anchor = shapes
            .first()
            .and_then(|s| s.floating.clone())
            .unwrap_or_else(|| ibis_doc_model::FloatingAnchor {
                relative_h: "column".to_string(),
                relative_v: "paragraph".to_string(),
                wrap: "none".to_string(),
                allow_overlap: true,
                layout_in_cell: true,
                relative_height: ibis_doc_model::FloatingAnchor::DEFAULT_RELATIVE_HEIGHT,
                ..Default::default()
            });
        group_anchor.offset_x = min_x;
        group_anchor.offset_y = min_y;
        group_anchor.align_h = None;
        group_anchor.align_v = None;
        if let Some(drawing) = self.doc.descendants(node).into_iter().find(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "drawing") {
            for (prefix, ns) in [("w", "http://schemas.openxmlformats.org/wordprocessingml/2006/main"), ("wp", "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing")] {
                if self.doc.lookup_prefix(root, ns).as_deref() == Some(prefix) {
                    self.doc.remove_attr(drawing, &format!("xmlns:{prefix}"));
                }
            }
            self.configure_drawing_anchor(drawing, Some(&group_anchor));
        }
        Ok(node)
    }

    /// An old drawing (`w:pict`) after its paragraph's edit: as the file has it, with what changed in its shapes written in their own elements. A shape with a change VML does not say
    /// here (effects, a gradient, one made to float) is taken out of it, to be a drawing of its own.
    fn changed_pict(&mut self, pict: NodeId, para: &FlowParagraph) -> ChangedPict {
        let mut read: Vec<(usize, Box<Shape>)> = self.shape_nodes.iter().filter(|&(_, &n)| n == pict).filter_map(|(id, _)| Some((*self.shape_ranks.get(id)?, self.shape_olds.get(id)?.clone()))).collect();
        read.sort_by_key(|(rank, _)| *rank);
        let left: HashMap<u64, &Shape> = para.runs.iter().filter_map(|r| if let FlowRunKind::Shape(s) = &r.kind { Some((s.id.0, s.as_ref())) } else { None }).collect();
        let node = self.doc.deep_clone(pict);
        let mut plan = ChangedPict { node, first: None, apart: HashMap::new(), rest: false };
        let members = vml_shapes_in(self.doc, node);
        for (_, old) in read {
            let new = left.get(&old.id.0).copied();
            if let Some(member) = self.map.vml_elements.get(&old.id.0).and_then(|&n| members.get(n)) {
                if new.is_some_and(|new| *new == *old) {
                    plan.first.get_or_insert(old.id);
                    continue;
                }
                let copy = VmlShapeAt { node: self.doc.deep_clone(member.node), scale: member.scale };
                if new.is_some_and(|new| self.update_vml(&copy, new, &old).is_some()) {
                    self.doc.insert_before(member.node, copy.node);
                    self.doc.detach(member.node);
                    plan.first.get_or_insert(old.id);
                    continue;
                }
                if new.is_some() {
                    plan.apart.insert(old.id, Some(self.doc.deep_clone(member.node)));
                }
                self.take_out_vml(member.node, node);
            } else if new.is_some() {
                plan.apart.insert(old.id, None);
            }
        }
        plan.rest = plan.first.is_none() && !vml_shapes_in(self.doc, node).is_empty();
        plan
    }

    /// Takes a shape out of an old drawing, with the groups it leaves empty.
    fn take_out_vml(&mut self, member: NodeId, pict: NodeId) {
        let mut gone = member;
        while let Some(parent) = self.doc.parent(gone) {
            self.doc.detach(gone);
            if parent == pict || self.doc.local_name(parent) != "group" || self.doc.elements(parent).any(|n| matches!(self.doc.local_name(n), "group" | "rect" | "roundrect" | "oval" | "line" | "polyline" | "shape")) {
                break;
            }
            gone = parent;
        }
    }

    /// A shape of an old drawing (`own`: its element) as a drawing of its own of today's kind, with all it has in its box, or its picture.
    fn vml_as_drawing(&mut self, shape: &Shape, own: Option<NodeId>) -> Result<NodeId, Error> {
        if let ShapeKind::Picture(pic) = &shape.kind {
            let data = own.and_then(|n| self.doc.child(n, "imagedata"));
            let rid = data.and_then(|n| self.doc.attributes(n).iter().find(|a| matches!(a.name.rsplit(':').next(), Some("id" | "relid"))).map(|a| a.value.clone()));
            let rid = rid.or_else(|| self.added.get(&pic.media).cloned()).ok_or_else(|| unsupported("画像の挿入"))?;
            let (cx, cy) = (shape.frame.width, shape.frame.height);
            let node = self.new_picture(&rid, cx, cy, self.svg_media.contains(&pic.media));
            self.configure_drawing_anchor(node, shape.floating.as_ref());
            self.set_picture_size(node, cx, cy);
            self.set_picture_look(node, &picture_shape_look(shape, pic));
            return Ok(node);
        }
        let node = self.new_shape(shape, shape_body(shape));
        let content = |doc: &XmlDocument, node: NodeId| doc.descendants(node).into_iter().find(|&n| doc.is_element(n) && doc.local_name(n) == "txbxContent");
        // What its box holds is moved as it is: a table or a picture in it is not in the text of the model.
        if let (Some(from), Some(to)) = (own.and_then(|n| content(self.doc, n)), content(self.doc, node)) {
            let from = self.doc.deep_clone(from);
            self.doc.insert_before(to, from);
            self.doc.detach(to);
            let old = self.shape_olds.get(&shape.id.0).cloned();
            if let (Some(now), Some(was)) = (shape_body(shape), old.as_deref().and_then(shape_body)) && now.paragraphs != was.paragraphs {
                self.update_box_text(node, now, Some(was));
            }
        }
        Ok(node)
    }

    /// What changed in a shape of an old drawing, written in its element.
    /// `None` where VML does not say it here (`member` may then have some of it).
    fn update_vml(&mut self, member: &VmlShapeAt, shape: &Shape, old: &Shape) -> Option<()> {
        if shape == old {
            return Some(());
        }
        let node = member.node;
        // What is written here, put in the old shape: with anything else changed it is not all written, so not here.
        let mut written = old.clone();
        (written.frame, written.rotation, written.flip_h, written.flip_v) = (shape.frame, shape.rotation, shape.flip_h, shape.flip_v);
        match (&mut written.floating, &shape.floating) {
            (Some(was), Some(now)) => {
                (was.offset_x, was.offset_y) = (now.offset_x, now.offset_y);
                if now.align_h.is_none() && now.align_v.is_none() {
                    (was.align_h, was.align_v) = (None, None);
                }
                if member.scale.is_none() {
                    (was.wrap, was.behind_doc) = (now.wrap.clone(), now.behind_doc);
                }
            }
            (None, None) => {}
            _ => return None,
        }
        let stroke_written = |now: &Option<ibis_doc_model::Stroke>, was: &Option<ibis_doc_model::Stroke>| match (now, was) {
            (Some(now), Some(was)) => *now == ibis_doc_model::Stroke { color: now.color, width: now.width, ..was.clone() } && now.color.alpha == was.color.alpha,
            (None, _) => true,
            // Written as a plain line.
            (Some(now), None) => now.dash == ibis_doc_model::LineDash::Solid && now.head == Default::default() && now.tail == Default::default() && now.compound == Default::default() && now.fill.is_none(),
        };
        match (&mut written.kind, &shape.kind) {
            (ShapeKind::Auto(was), ShapeKind::Auto(now)) => {
                if now.fill != was.fill && !matches!(now.fill, ibis_doc_model::Fill::None | ibis_doc_model::Fill::Solid(_)) || !stroke_written(&now.stroke, &was.stroke) {
                    return None;
                }
                (was.fill, was.stroke) = (now.fill.clone(), now.stroke.clone());
                if let (Some(was), Some(now)) = (&mut was.text, &now.text) {
                    was.paragraphs = now.paragraphs.clone();
                }
            }
            (ShapeKind::Line(was), ShapeKind::Line(now)) => {
                if !stroke_written(&Some(now.clone()), &Some(was.clone())) || (shape.frame.width, shape.frame.height) != (old.frame.width, old.frame.height) || shape.frame != old.frame {
                    return None;
                }
                *was = now.clone();
            }
            _ => {}
        }
        if written != *shape {
            return None;
        }
        let hex = |c: ibis_doc_model::Color| format!("#{:06x}", c.rgb.0);
        if let (ShapeKind::Auto(now), ShapeKind::Auto(was)) = (&shape.kind, &old.kind)
            && now.fill != was.fill
        {
            // What the shape's `v:fill` says of its colours (a gradient, a picture) goes with the old fill.
            if let Some(fill) = self.doc.child(node, "fill") {
                self.doc.detach(fill);
            }
            if let ibis_doc_model::Fill::Solid(color) = now.fill {
                self.doc.set_attr(node, "fillcolor", &hex(color));
                self.doc.set_attr(node, "filled", "t");
                if color.alpha != ibis_doc_model::Alpha::OPAQUE {
                    let name = self.doc.name(node).replace(self.doc.local_name(node), "fill");
                    let fill = self.doc.insert_element(node, 0, &name);
                    self.doc.set_attr(fill, "opacity", &format!("{}f", (i64::from(color.alpha.ooxml()) * 65_536 + 50_000) / 100_000));
                }
            } else {
                self.doc.set_attr(node, "filled", "f");
            }
        }
        let stroke = |kind: &ShapeKind| match kind {
            ShapeKind::Auto(a) => a.stroke.clone(),
            ShapeKind::Line(s) => Some(s.clone()),
            _ => None,
        };
        let (now, was) = (stroke(&shape.kind), stroke(&old.kind));
        if now != was {
            let element = self.doc.child(node, "stroke");
            if let Some(stroke) = element {
                for name in ["on", "color", "weight"] {
                    self.doc.remove_attr(stroke, name);
                }
            }
            match now {
                Some(s) => {
                    self.doc.set_attr(node, "stroked", "t");
                    self.doc.set_attr(node, "strokecolor", &hex(s.color));
                    self.doc.set_attr(node, "strokeweight", &vml_points(s.width));
                }
                None => self.doc.set_attr(node, "stroked", "f"),
            }
        }
        if let (Some(now), Some(was)) = (shape_body(shape), shape_body(old))
            && now.paragraphs != was.paragraphs
        {
            self.update_box_text(node, now, Some(was));
        }
        self.update_vml_place(member, shape, old)
    }

    /// The size, the place, the turn and the wrap of a shape of an old drawing, in its `style`. `None` where they are not said there.
    fn update_vml_place(&mut self, member: &VmlShapeAt, shape: &Shape, old: &Shape) -> Option<()> {
        let node = member.node;
        let mut style: Vec<(String, String)> = self.doc.attr(node, "style").unwrap_or("").split(';').filter_map(|p| p.split_once(':')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect();
        let before = style.clone();
        fn at<'a>(style: &'a mut [(String, String)], key: &str) -> Option<&'a mut String> {
            style.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
        }
        fn set(style: &mut Vec<(String, String)>, key: &str, value: Option<String>) {
            match (at(style, key), value) {
                (Some(old), Some(value)) => *old = value,
                (None, Some(value)) => style.push((key.to_string(), value)),
                (_, None) => style.retain(|(k, _)| !k.eq_ignore_ascii_case(key)),
            }
        }
        let unitless = |v: &str| v.trim().parse::<f64>().is_ok();
        // A length in its group's units, or in points.
        let length = |emu: i64, scale: Option<f64>, was: Option<&str>| match scale {
            Some(scale) if was.is_none_or(unitless) => ((emu as f64 / scale).round() as i64).to_string(),
            _ => vml_points(emu),
        };
        for (key, now, was, scale) in [("width", shape.frame.width, old.frame.width, member.scale.map(|s| s.0)), ("height", shape.frame.height, old.frame.height, member.scale.map(|s| s.1))] {
            if now != was {
                let value = at(&mut style, key)?;
                *value = length(now, scale, Some(value));
            }
        }
        if let (Some(now), Some(was)) = (&shape.floating, &old.floating) {
            let aligned = (was.align_h.is_some() || was.align_v.is_some()) && now.align_h.is_none() && now.align_v.is_none();
            for (keys, align, now, was, scale) in [
                (["margin-left", "left"], "mso-position-horizontal", now.offset_x, was.offset_x, member.scale.map(|s| s.0)),
                (["margin-top", "top"], "mso-position-vertical", now.offset_y, was.offset_y, member.scale.map(|s| s.1)),
            ] {
                if aligned {
                    set(&mut style, align, None);
                }
                if now == was {
                    continue;
                }
                // As it is read: `left` first in a group, `margin-left` first by itself.
                let keys = if scale.is_some() { [keys[1], keys[0]] } else { keys };
                let key = if at(&mut style, keys[0]).is_none() && at(&mut style, keys[1]).is_some() { keys[1] } else { keys[0] };
                let value = at(&mut style, key).map(|v| v.clone()).unwrap_or_else(|| "0".to_string());
                let value = match scale {
                    Some(scale) if unitless(&value) => ((value.trim().parse::<f64>().ok()? + (now - was) as f64 / scale).round() as i64).to_string(),
                    _ => vml_points(crate::docx::vml_length(&value)? + now - was),
                };
                set(&mut style, key, Some(value));
            }
            if now.behind_doc != was.behind_doc {
                let index = at(&mut style, "z-index").and_then(|v| v.trim().parse::<i64>().ok()).unwrap_or(1).abs().max(1);
                set(&mut style, "z-index", Some(if now.behind_doc { -index } else { index }.to_string()));
            }
            if now.wrap != was.wrap {
                let kind = match now.wrap.as_str() {
                    "square" => Some("square"),
                    "tight" => Some("tight"),
                    "through" => Some("through"),
                    "topAndBottom" => Some("topAndBottom"),
                    "none" => None,
                    _ => return None,
                };
                match (self.doc.child(node, "wrap"), kind) {
                    (Some(wrap), Some(kind)) => self.doc.set_attr(wrap, "type", kind),
                    (None, Some(kind)) => {
                        let wrap = self.doc.append_element(node, "w10:wrap");
                        self.doc.set_attr(wrap, "xmlns:w10", "urn:schemas-microsoft-com:office:word");
                        self.doc.set_attr(wrap, "type", kind);
                    }
                    (Some(wrap), None) => self.doc.remove_attr(wrap, "type"),
                    (None, None) => {}
                }
            }
        }
        if shape.rotation != old.rotation {
            let turned = shape.rotation.rem_euclid(21_600_000);
            set(&mut style, "rotation", (turned != 0).then(|| (turned as f64 / 60_000.0).to_string()));
        }
        if (shape.flip_h, shape.flip_v) != (old.flip_h, old.flip_v) {
            let flips = format!("{}{}", if shape.flip_h { "x" } else { "" }, if shape.flip_v { "y" } else { "" });
            set(&mut style, "flip", (!flips.is_empty()).then_some(flips));
        }
        if style != before {
            self.doc.set_attr(node, "style", &style.iter().map(|(k, v)| format!("{k}:{v}")).collect::<Vec<_>>().join(";"));
        }
        Some(())
    }

    /// The place of a picture (floating, or in the line of text) put in the element it is written as. In an `mc:AlternateContent` (a drawing canvas of ink
    /// alone, read as the picture of it: K0391) only that of one that `changed`, with everything in the drawing kept; the old form in it, which says the place it had, goes.
    fn place_picture(&mut self, node: NodeId, anchor: Option<&ibis_doc_model::FloatingAnchor>, changed: bool) {
        if self.doc.local_name(node) == "drawing" {
            self.configure_drawing_anchor(node, anchor);
        } else if changed && let Some((drawing, holder)) = Self::drawing_holder(self.doc, node) {
            self.configure_drawing_anchor(drawing, anchor);
            self.drop_stale_fallback(holder);
        }
    }

    /// The drawing in `node` and its `wp:inline` or `wp:anchor`.
    fn drawing_holder(doc: &XmlDocument, node: NodeId) -> Option<(NodeId, NodeId)> {
        let drawing = doc.descendants(node).into_iter().find(|&n| doc.is_element(n) && doc.local_name(n) == "drawing")?;
        let holder = doc.elements(drawing).find(|&n| matches!(doc.local_name(n), "inline" | "anchor"))?;
        Some((drawing, holder))
    }

    /// The group (`wpg:wgp`), the drawing canvas (`wpc:wpc`) or the SmartArt graphic (`dgm:relIds`) the drawing in `node` is read as (`Reader::drawings`).
    fn group_in(doc: &XmlDocument, node: NodeId) -> Option<NodeId> {
        let (_, holder) = Self::drawing_holder(doc, node)?;
        let group = doc.descendants(holder).into_iter().find(|&n| doc.is_element(n) && matches!(doc.local_name(n), "wgp" | "wpc" | "relIds"))?;
        // A canvas with nothing in it that is read is not read as a group.
        let mut members = Vec::new();
        if doc.local_name(group) == "wpc" {
            Self::walk_members(doc, group, crate::docx::GroupSpace { dest: [0; 4], child: [0; 4] }, 0, &mut members);
        }
        (doc.local_name(group) != "wpc" || !members.is_empty()).then_some(group)
    }

    /// The members of `group`, and of the groups in it, as `Reader::group_members` reads them.
    // limit-ok: groups nest at most 16 deep, as they are read
    fn walk_members(doc: &XmlDocument, group: NodeId, space: crate::docx::GroupSpace, depth: u32, out: &mut Vec<GroupMemberAt>) {
        let number = |n: Option<NodeId>, name: &str| n.and_then(|n| doc.attr(n, name)).and_then(|v| v.parse::<i64>().ok());
        for node in doc.elements(group) {
            match doc.local_name(node) {
                "wsp" | "sp" | "cxnSp" => out.push(GroupMemberAt { node, space }),
                // One whose picture is not in the file is not read.
                "pic" => {
                    if doc.path(node, &["blipFill", "blip"]).is_some_and(|blip| doc.descendants(blip).into_iter().any(|n| doc.attr_local(n, "embed").is_some())) {
                        out.push(GroupMemberAt { node, space });
                    }
                }
                "grpSp" | "wgp" if depth < 16 => {
                    let part = |name: &str| doc.path(node, &["grpSpPr", "xfrm", name]);
                    let (off, ext, ch_off, ch_ext) = (part("off"), part("ext"), part("chOff"), part("chExt"));
                    let off = [number(off, "x").unwrap_or(space.child[0]), number(off, "y").unwrap_or(space.child[1])];
                    let ext = [number(ext, "cx").unwrap_or(0), number(ext, "cy").unwrap_or(0)];
                    let child = [
                        number(ch_off, "x").unwrap_or(off[0]),
                        number(ch_off, "y").unwrap_or(off[1]),
                        number(ch_ext, "cx").unwrap_or(ext[0]),
                        number(ch_ext, "cy").unwrap_or(ext[1]),
                    ];
                    Self::walk_members(doc, node, crate::docx::GroupSpace { dest: space.place([off[0], off[1], ext[0], ext[1]]), child }, depth + 1, out);
                }
                _ => {}
            }
        }
    }

    /// The members of the group (`wpg:wgp`) or the canvas (`wpc:wpc`) in `node`, in the order they are read in (`Reader::group_members`), and the space of the group itself.
    fn group_members_in(doc: &XmlDocument, node: NodeId) -> Option<(NodeId, crate::docx::GroupSpace, Vec<GroupMemberAt>)> {
        let group = Self::group_in(doc, node).filter(|&n| doc.local_name(n) != "relIds")?;
        let (_, holder) = Self::drawing_holder(doc, node)?;
        let number = |n: Option<NodeId>, name: &str| n.and_then(|n| doc.attr(n, name)).and_then(|v| v.parse::<i64>().ok());
        let extent = doc.child(holder, "extent");
        let xfrm = doc.path(group, &["grpSpPr", "xfrm"]);
        let part = |name: &str| xfrm.and_then(|x| doc.child(x, name));
        let side = |name: &str| number(extent, name).filter(|&v| v > 0).or_else(|| number(part("ext"), name)).unwrap_or(0);
        let (cx, cy) = (side("cx"), side("cy"));
        let at = |name: &str| Self::anchor_place_slot(doc, holder, name).map_or(0, |slot| AnchorPlace::of(doc, slot, name).offset);
        let space = crate::docx::GroupSpace {
            dest: [at("positionH"), at("positionV"), cx, cy],
            child: [
                number(part("chOff"), "x").unwrap_or(0),
                number(part("chOff"), "y").unwrap_or(0),
                number(part("chExt"), "cx").unwrap_or(cx),
                number(part("chExt"), "cy").unwrap_or(cy),
            ],
        };
        let mut members = Vec::new();
        Self::walk_members(doc, group, space, 0, &mut members);
        Some((group, space, members))
    }

    /// `node` of the file (`pristine`: as it was read), copied for another place: the prefixes it uses are declared on the copy, as they may be above `node` only.
    fn copied_out(&mut self, node: NodeId, pristine: bool) -> NodeId {
        let source: &XmlDocument = if pristine { self.pristine } else { self.doc };
        let mut declared: Vec<(String, String)> = Vec::new();
        let mut add = |name: &str| {
            if let Some((prefix, _)) = name.split_once(':')
                && prefix != "xmlns"
                && prefix != "xml"
                && !declared.iter().any(|(p, _)| p == prefix)
                && let Some(namespace) = source.resolve_prefix(node, Some(prefix))
            {
                declared.push((prefix.to_string(), namespace.to_string()));
            }
        };
        add("a:");
        for n in source.descendants(node) {
            if source.is_element(n) {
                add(source.name(n));
                source.attributes(n).iter().for_each(|a| add(&a.name));
            }
        }
        let copy = if pristine { self.doc.import(self.pristine, node) } else { self.doc.deep_clone(node) };
        for (prefix, namespace) in declared {
            self.doc.set_attr(copy, &format!("xmlns:{prefix}"), &namespace);
        }
        copy
    }

    /// The `pic:pic` of the `rank`th of the `read` shapes read from `node`: a picture's drawing, or a group with one in it. `None` where the group has more or fewer
    /// members than were read from it, so which is which is not known.
    fn picture_in(doc: &XmlDocument, node: NodeId, rank: usize, read: usize) -> Option<NodeId> {
        if Self::group_in(doc, node).is_some() {
            let (_, _, members) = Self::group_members_in(doc, node).filter(|(_, _, members)| members.len() == read)?;
            return members.get(rank).map(|m| m.node).filter(|&n| doc.local_name(n) == "pic");
        }
        doc.descendants(node).into_iter().find(|&n| doc.is_element(n) && doc.local_name(n) == "pic")
    }

    /// The element (in `pristine`) the picture `media` of the file is read from, its rank among the shapes read from it, and how many they are.
    fn picture_source(&self, media: MediaId) -> Result<(NodeId, usize, usize), Error> {
        let missing = || unsupported("画像の挿入");
        let places = self.pictures.get(&media).ok_or_else(missing)?;
        // Those of this part: one with a drawing of its own before one of a group.
        let mut found = None;
        for &(para, index) in places {
            let Some(source) = self.map.paragraphs.get(&para).filter(|source| source.part == self.part) else { continue };
            let Some(AtomSource::InRun { run, node }) = source.atoms.get(index) else { continue };
            let Some(at) = self.pristine.by_path(&source.path).and_then(|p| node.iter().try_fold(p, |at, &i| self.pristine.elements(at).nth(i as usize))) else { continue };
            let grouped = Self::group_in(self.pristine, at).is_some();
            if !grouped || found.is_none() {
                found = Some((source, index, run, node, at));
            }
            if !grouped {
                break;
            }
        }
        let Some((source, index, run, node, at)) = found else { return Err(unsupported("ほかのパーツからの画像の貼り付け")) };
        let of_it = |atoms: &[AtomSource]| atoms.iter().filter(|a| matches!(a, AtomSource::InRun { run: r, node: n } if r == run && n == node)).count();
        Ok((at, of_it(&source.atoms[..index]), of_it(&source.atoms)))
    }

    /// The drawing of a picture of the file, copied: its `own` (the element it was read from and its rank in it), else, for one put here from elsewhere, the first the
    /// part has of the picture. A picture of a group gets a drawing around its element.
    fn copied_picture(&mut self, media: MediaId, cx: i64, cy: i64, own: Option<(NodeId, usize)>) -> Result<NodeId, Error> {
        let picture = match own {
            Some((node, _)) if Self::group_in(self.doc, node).is_none() => return Ok(self.doc.deep_clone(node)),
            Some((node, rank)) => {
                let picture = Self::picture_in(self.doc, node, rank, self.read_from(node)).ok_or_else(|| unsupported("画像の挿入"))?;
                self.copied_out(picture, false)
            }
            None => {
                let (at, rank, read) = self.picture_source(media)?;
                if Self::group_in(self.pristine, at).is_none() {
                    return Ok(self.doc.import(self.pristine, at));
                }
                let picture = Self::picture_in(self.pristine, at, rank, read).ok_or_else(|| unsupported("画像の挿入"))?;
                self.copied_out(picture, true)
            }
        };
        let node = self.new_picture("", cx, cy, false);
        if let Some(place) = Self::picture_in(self.doc, node, 0, 1) {
            self.doc.insert_before(place, picture);
            self.doc.detach(place);
        }
        self.set_member_frame(picture, Some((0, 0)), Some((cx, cy)));
        Ok(node)
    }

    /// How many shapes of the old paragraph were read from `node`.
    fn read_from(&self, node: NodeId) -> usize {
        self.shape_nodes.values().filter(|&&n| n == node).count()
    }

    /// The old element of the shape `id` and its rank in it, when it was a picture of `media`.
    fn own_picture(&self, id: ibis_doc_model::ShapeId, media: MediaId) -> Option<(NodeId, usize)> {
        let old = self.shape_olds.get(&id.0)?;
        matches!(&old.kind, ShapeKind::Picture(p) if p.media == media).then_some(())?;
        Some((*self.shape_nodes.get(&id.0)?, *self.shape_ranks.get(&id.0)?))
    }

    /// The `pic:pic` of `shape`, for a group: a copy of its own, a new one of a picture put in, or a copy of the one the file has of the picture.
    fn picture_element(&mut self, shape: &Shape, pic: &ibis_doc_model::Picture) -> Result<NodeId, Error> {
        if let Some(own) = self.own_picture(shape.id, pic.media).and_then(|(node, rank)| Self::picture_in(self.doc, node, rank, self.read_from(node))) {
            return Ok(self.copied_out(own, false));
        }
        if let Some(rid) = self.added.get(&pic.media).cloned() {
            let drawing = self.new_picture(&rid, shape.frame.width, shape.frame.height, self.svg_media.contains(&pic.media));
            let picture = Self::picture_in(self.doc, drawing, 0, 1).ok_or_else(|| unsupported("画像の挿入"))?;
            self.doc.detach(picture);
            return Ok(picture);
        }
        let (at, rank, read) = self.picture_source(pic.media)?;
        let picture = Self::picture_in(self.pristine, at, rank, read).ok_or_else(|| unsupported("画像の挿入"))?;
        Ok(self.copied_out(picture, true))
    }

    /// The element (`wps:wsp`) of a shape of the file, copied, with what changed in it. `None` for a new shape.
    fn copied_shape(&mut self, shape: &Shape) -> Result<Option<NodeId>, Error> {
        let (Some(old), Some(&node), Some(&rank)) = (self.shape_olds.get(&shape.id.0).cloned(), self.shape_nodes.get(&shape.id.0), self.shape_ranks.get(&shape.id.0)) else { return Ok(None) };
        let is_shape = |doc: &XmlDocument, n: NodeId| doc.is_element(n) && matches!(doc.local_name(n), "wsp" | "sp" | "cxnSp");
        let own = if Self::group_in(self.doc, node).is_some() {
            Self::group_members_in(self.doc, node).filter(|(_, _, members)| members.len() == self.read_from(node)).and_then(|(_, _, members)| members.get(rank).map(|m| m.node))
        } else {
            Self::drawing_holder(self.doc, node).and_then(|(_, holder)| self.doc.path(holder, &["graphic", "graphicData"])).and_then(|data| self.doc.elements(data).next())
        };
        let Some(own) = own.filter(|&n| is_shape(self.doc, n)) else { return Ok(None) };
        let member = self.copied_out(own, false);
        let space = crate::docx::GroupSpace { dest: [0; 4], child: [0; 4] };
        self.update_member(&GroupMemberAt { node: member, space }, shape, &old, false)?;
        Ok(Some(member))
    }

    /// The `a:off` and `a:ext` of a member of a group (`wps:wsp`, `pic:pic`), those given.
    fn set_member_frame(&mut self, member: NodeId, off: Option<(i64, i64)>, ext: Option<(i64, i64)>) {
        let Some(sp_pr) = self.doc.child(member, "spPr") else { return };
        let xfrm = self.doc.child(sp_pr, "xfrm").unwrap_or_else(|| self.doc.insert_element(sp_pr, 0, "a:xfrm"));
        for (name, names, values, at) in [("off", ["x", "y"], off, 0), ("ext", ["cx", "cy"], ext, 1)] {
            let Some((a, b)) = values else { continue };
            let element = match self.doc.child(xfrm, name) {
                Some(n) => n,
                None => {
                    let at = at.min(self.doc.children(xfrm).len());
                    self.doc.insert_element(xfrm, at, &format!("a:{name}"))
                }
            };
            self.doc.set_attr(element, names[0], &a.to_string());
            self.doc.set_attr(element, names[1], &b.to_string());
        }
    }

    /// `group` as the file has it, with what changed in `members` (those left) written in their own elements: the rest of the group, its place and its size stay. `None`
    /// where the group is not the one that was read (made, or grouped otherwise): it is written anew.
    fn changed_group(&mut self, group: &ibis_doc_model::ShapeGroup, members: &[&Shape]) -> Result<Option<NodeId>, Error> {
        let ids = group.leaf_shape_ids();
        let Some(&first) = members.first() else { return Ok(None) };
        let Some(&source) = self.shape_nodes.get(&first.id.0) else { return Ok(None) };
        if Self::shape_group_of(self.old_shape_groups, first.id) != Some(group) || ids.iter().any(|id| self.shape_nodes.get(&id.0) != Some(&source)) {
            return Ok(None);
        }
        let pairs: Vec<(Box<Shape>, Option<&Shape>)> = ids.iter().filter_map(|id| Some((self.shape_olds.get(&id.0)?.clone(), members.iter().copied().find(|s| s.id == *id)))).collect();
        if pairs.len() == ids.len() && Self::group_in(self.doc, source).is_some_and(|n| self.doc.local_name(n) == "relIds") {
            return self.changed_diagram(source, group, &pairs).map(Some);
        }
        if pairs.len() != ids.len() {
            return Ok(None);
        }
        let node = self.doc.deep_clone(source);
        let Some((drawing, holder)) = Self::drawing_holder(self.doc, node) else { return Ok(None) };
        let Some((wgp, space, places)) = Self::group_members_in(self.doc, node) else { return Ok(None) };
        if places.len() != pairs.len() {
            return Ok(None);
        }
        let place_of = |s: &Shape| {
            let (x, y) = s.floating.as_ref().map_or((s.frame.x, s.frame.y), |f| (f.offset_x, f.offset_y));
            [x, y, s.frame.width, s.frame.height]
        };
        // A group in the line of text made to float, or the other way (one member is told so): it is the group that does, its members where they are in it.
        if let Some(&(_, Some(told))) = pairs.iter().find(|(old, new)| new.is_some_and(|new| old.floating.is_some() != new.floating.is_some())) {
            self.drop_stale_fallback(holder);
            for ((old, new), place) in pairs.iter().zip(&places) {
                match new {
                    None => self.take_out_member(place.node, wgp),
                    Some(new) => self.update_member(place, new, old, false)?,
                }
            }
            self.configure_drawing_anchor(drawing, told.floating.as_ref());
            return Ok(Some(node));
        }
        // Moved as a whole: only the anchor says so.
        let moves: Vec<Option<(i64, i64)>> = pairs
            .iter()
            .map(|(old, new)| {
                let (old, new) = (place_of(old), place_of((*new)?));
                (old[2..] == new[2..]).then_some((new[0] - old[0], new[1] - old[1]))
            })
            .collect();
        let whole = moves[0].filter(|_| moves.iter().all(|m| *m == moves[0]));
        let mut by = whole.unwrap_or_default();
        if whole.is_none() {
            // The group's box grows and shrinks with what is in it (not a canvas: that has a size of its own).
            let in_canvas = std::iter::successors(Some(wgp), |&n| self.doc.parent(n)).any(|n| self.doc.is_element(n) && self.doc.local_name(n) == "wpc");
            let bounds = |all: &mut dyn Iterator<Item = [i64; 4]>| all.map(|[x, y, w, h]| [x, y, x + w, y + h]).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
            let was = bounds(&mut pairs.iter().map(|(old, _)| place_of(old)));
            let now = bounds(&mut pairs.iter().filter_map(|(_, new)| new.map(place_of)));
            if let (Some(was), Some(now)) = (was, now)
                && was != now
                && !in_canvas
            {
                by = (now[0] - was[0], now[1] - was[1]);
                let size = [(space.dest[2] + now[2] - was[2] - by.0).max(1), (space.dest[3] + now[3] - was[3] - by.1).max(1)];
                let child = space.unplace([space.dest[0] + by.0, space.dest[1] + by.1, size[0], size[1]]);
                if !self.set_group_box(drawing, holder, wgp, size, child) {
                    return Ok(None);
                }
            }
        }
        self.drop_stale_fallback(holder);
        for ((old, new), place) in pairs.iter().zip(&places) {
            match new {
                None => self.take_out_member(place.node, wgp),
                Some(new) => self.update_member(place, new, old, whole.is_none() && place_of(old) != place_of(new))?,
            }
        }
        self.move_group(drawing, holder, &pairs, by);
        Ok(Some(node))
    }

    /// A SmartArt graphic (`source`) after `pairs`: its frame, and the shapes of its drawing. Moved, or its frame given another size or wrap, it is still one; with one of
    /// its shapes changed it is a group of them (as 図形に変換 makes) in the same place.
    fn changed_diagram(&mut self, source: NodeId, group: &ibis_doc_model::ShapeGroup, pairs: &[(Box<Shape>, Option<&Shape>)]) -> Result<NodeId, Error> {
        let place_of = |s: &Shape| s.floating.as_ref().map_or((s.frame.x, s.frame.y), |f| (f.offset_x, f.offset_y));
        let moved = |(old, new): &(Box<Shape>, Option<&Shape>)| new.map(|new| (place_of(new).0 - place_of(old).0, place_of(new).1 - place_of(old).1));
        let (frame, shapes) = pairs.split_first().ok_or_else(|| unsupported("SmartArt の変更"))?;
        let by = moved(frame).filter(|by| *by != (0, 0));
        let shapes_moved = shapes.first().and_then(moved);
        let still = shapes.iter().all(|pair| {
            let (old, Some(new)) = pair else { return false };
            let placed = Shape { frame: ibis_doc_model::EmuRect::new(old.frame.x, old.frame.y, new.frame.width, new.frame.height), floating: old.floating.clone(), ..(*new).clone() };
            placed == **old && moved(pair) == shapes_moved
        });
        let node = self.doc.deep_clone(source);
        let (drawing, holder) = Self::drawing_holder(self.doc, node).ok_or_else(|| unsupported("SmartArt の変更"))?;
        let kept = still && frame.1.is_some();
        let by = by.or(shapes_moved.filter(|_| kept)).unwrap_or_default();
        let now = frame.1.unwrap_or(&frame.0);
        let (cx, cy) = (now.frame.width, now.frame.height);
        if (cx, cy) != (frame.0.frame.width, frame.0.frame.height)
            && let Some(extent) = self.doc.child(holder, "extent")
        {
            self.drop_percent_size(drawing, cx, cy);
            self.doc.set_attr(extent, "cx", &cx.to_string());
            self.doc.set_attr(extent, "cy", &cy.to_string());
        }
        self.drop_stale_fallback(holder);
        match (&frame.0.floating, now.floating.as_ref()) {
            // Taken out of the line of text, or put in it.
            (old, new) if old.is_some() != new.is_some() => self.configure_drawing_anchor(drawing, new),
            _ => self.move_group(drawing, holder, pairs, by),
        }
        let left: Vec<&Shape> = shapes.iter().filter_map(|(_, new)| *new).collect();
        if kept || left.is_empty() {
            return Ok(node);
        }
        // The group is made of the shapes left, its space from their corner; its box is the graphic's.
        let made = self.new_group_shape(group, &left)?;
        let corner = left.iter().map(|s| place_of(s)).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1))).unwrap_or_default();
        let base = place_of(now);
        let wgp = Self::group_in(self.doc, made).ok_or_else(|| unsupported("SmartArt の変更"))?;
        if let Some(xfrm) = self.doc.path(wgp, &["grpSpPr", "xfrm"]) {
            for (name, names, values) in [("ext", ["cx", "cy"], (cx, cy)), ("chOff", ["x", "y"], (base.0 - corner.0, base.1 - corner.1)), ("chExt", ["cx", "cy"], (cx, cy))] {
                if let Some(n) = self.doc.child(xfrm, name) {
                    self.doc.set_attr(n, names[0], &values.0.to_string());
                    self.doc.set_attr(n, names[1], &values.1.to_string());
                }
            }
        }
        let graphic_of = |doc: &XmlDocument, node: NodeId| Self::drawing_holder(doc, node).and_then(|(_, holder)| doc.child(holder, "graphic"));
        let (Some(from), Some(to)) = (graphic_of(self.doc, made), graphic_of(self.doc, node)) else { return Err(unsupported("SmartArt の変更")) };
        let graphic = self.copied_out(from, false);
        self.doc.insert_before(to, graphic);
        self.doc.detach(to);
        // In the `mc:AlternateContent` of the new group, whose choice asks for groups.
        let (Some((made_drawing, _)), Some((drawing, _))) = (Self::drawing_holder(self.doc, made), Self::drawing_holder(self.doc, node)) else { return Err(unsupported("SmartArt の変更")) };
        let drawing = if node == drawing { drawing } else { self.copied_out(drawing, false) };
        self.doc.insert_before(made_drawing, drawing);
        self.doc.detach(made_drawing);
        Ok(made)
    }

    /// The size of a group in its anchor's space (`wp:extent`) and its child space (`a:chOff`, `a:chExt`). `false` where the group has no such box of its own.
    fn set_group_box(&mut self, drawing: NodeId, holder: NodeId, wgp: NodeId, size: [i64; 2], child: [i64; 4]) -> bool {
        let Some(extent) = self.doc.child(holder, "extent") else { return false };
        let Some(xfrm) = self.doc.path(wgp, &["grpSpPr", "xfrm"]) else { return false };
        let (Some(ch_off), Some(ch_ext)) = (self.doc.child(xfrm, "chOff"), self.doc.child(xfrm, "chExt")) else { return false };
        self.drop_percent_size(drawing, size[0], size[1]);
        let own = self.doc.child(xfrm, "ext");
        for (node, names, values) in [(Some(extent), ["cx", "cy"], size), (own, ["cx", "cy"], size), (Some(ch_off), ["x", "y"], [child[0], child[1]]), (Some(ch_ext), ["cx", "cy"], [child[2].max(1), child[3].max(1)])] {
            let Some(node) = node else { continue };
            for (name, value) in names.into_iter().zip(values) {
                self.doc.set_attr(node, name, &value.to_string());
            }
        }
        true
    }

    /// A member of a group deleted, and the groups in the group (up to `wgp`) it leaves empty.
    fn take_out_member(&mut self, member: NodeId, wgp: NodeId) {
        let mut gone = member;
        loop {
            let parent = self.doc.parent(gone);
            self.doc.detach(gone);
            match parent {
                Some(p) if p != wgp && matches!(self.doc.local_name(p), "grpSp" | "wgp") && self.doc.elements(p).all(|n| matches!(self.doc.local_name(n), "cNvPr" | "cNvGrpSpPr" | "grpSpPr" | "extLst")) => gone = p,
                _ => return,
            }
        }
    }

    /// What changed in a member of a group, written in its own element; its place too when it was `reframed`.
    fn update_member(&mut self, place: &GroupMemberAt, shape: &Shape, old: &Shape, reframed: bool) -> Result<(), Error> {
        if shape == old {
            return Ok(());
        }
        let mut node = place.node;
        if let ShapeKind::Picture(pic) = &shape.kind {
            // Another picture in its place.
            if !matches!(&old.kind, ShapeKind::Picture(was) if was.media == pic.media) {
                let picture = self.picture_element(shape, pic)?;
                if let (Some(from), Some(to)) = (self.doc.child(node, "nvPicPr"), self.doc.child(picture, "nvPicPr")) {
                    let own = self.doc.deep_clone(from);
                    self.doc.insert_before(to, own);
                    self.doc.detach(to);
                }
                if let (Some(from), Some(to)) = (self.doc.path(node, &["spPr", "xfrm"]), self.doc.path(picture, &["spPr", "xfrm"])) {
                    let own = self.doc.deep_clone(from);
                    self.doc.insert_before(to, own);
                    self.doc.detach(to);
                }
                self.doc.insert_before(node, picture);
                self.doc.detach(node);
                node = picture;
            }
        }
        if reframed {
            let (x, y) = shape.floating.as_ref().map_or((shape.frame.x, shape.frame.y), |f| (f.offset_x, f.offset_y));
            let [x, y, cx, cy] = place.space.unplace([x, y, shape.frame.width, shape.frame.height]);
            let resized = (shape.frame.width, shape.frame.height) != (old.frame.width, old.frame.height);
            self.set_member_frame(node, Some((x, y)), resized.then_some((cx, cy)));
        }
        if let ShapeKind::Picture(pic) = &shape.kind {
            self.set_picture_look(node, &picture_shape_look(shape, pic));
            if let (Some(nv), ShapeKind::Picture(was)) = (self.doc.path(node, &["nvPicPr", "cNvPr"]), &old.kind) {
                for (name, value, was) in [("name", &pic.name, &was.name), ("title", &pic.alt_text.title, &was.alt_text.title), ("descr", &pic.alt_text.description, &was.alt_text.description)] {
                    if value != was {
                        self.doc.set_attr(nv, name, value);
                    }
                }
            }
            return Ok(());
        }
        self.update_shape_rotation(node, shape, Some(old));
        self.update_shape_look(node, shape, Some(old));
        if let Some(xfrm) = self.doc.path(node, &["spPr", "xfrm"]) {
            for (name, on, was) in [("flipH", shape.flip_h, old.flip_h), ("flipV", shape.flip_v, old.flip_v)] {
                if on && !was {
                    self.doc.set_attr(xfrm, name, "1");
                } else if was && !on {
                    self.doc.remove_attr(xfrm, name);
                }
            }
        }
        if let Some(body) = shape_body(shape) {
            self.update_txbx_ole_math(node, body);
            self.update_box_text(node, body, shape_body(old));
        }
        self.sync_connector(node, shape);
        Ok(())
    }

    /// The anchor of a group of the file moved by `by`: its place, unless nothing of it changed, and how the text goes round it, as the first of the members given
    /// another says.
    fn move_group(&mut self, drawing: NodeId, holder: NodeId, pairs: &[(Box<Shape>, Option<&Shape>)], by: (i64, i64)) {
        if self.doc.local_name(holder) != "anchor" {
            return;
        }
        let anchors: Vec<(&ibis_doc_model::FloatingAnchor, &ibis_doc_model::FloatingAnchor)> = pairs.iter().filter_map(|(old, new)| Some((old.floating.as_ref()?, (*new)?.floating.as_ref()?))).collect();
        // All but the place and what the anchor does not say.
        let rest = |f: &ibis_doc_model::FloatingAnchor| ibis_doc_model::FloatingAnchor { offset_x: 0, offset_y: 0, align_h: None, align_v: None, glue: Default::default(), frame_size: None, ..f.clone() };
        let given = |(old, new): &(&ibis_doc_model::FloatingAnchor, &ibis_doc_model::FloatingAnchor)| {
            rest(old) != rest(new) || (new.align_h.is_some() && old.align_h != new.align_h) || (new.align_v.is_some() && old.align_v != new.align_v)
        };
        let lost = anchors.iter().all(|(old, new)| (old.align_h.is_some() || old.align_v.is_some()) && new.align_h.is_none() && new.align_v.is_none());
        let changed = anchors.iter().find(|pair| given(pair));
        let Some(&(old, new)) = changed.or(anchors.first()) else { return };
        if changed.is_none() && by == (0, 0) && !lost {
            return;
        }
        let mut anchor = new.clone();
        for (name, by, align, was, offset) in [("positionH", by.0, &mut anchor.align_h, &old.align_h, &mut anchor.offset_x), ("positionV", by.1, &mut anchor.align_v, &old.align_v, &mut anchor.offset_y)] {
            let Some(place) = Self::anchor_place_slot(self.doc, holder, name).map(|slot| AnchorPlace::of(self.doc, slot, name)) else { continue };
            *offset = place.offset + by;
            if lost {
                *align = None;
            } else if align.is_none() || *align == *was {
                *align = place.align;
            }
        }
        self.configure_drawing_anchor(drawing, Some(&anchor));
    }

    /// An edited text box: `node` (a copy of its old element) gets the size
    /// and anchor of `shape` and the text of `body`, the formatting of its
    /// paragraphs and runs kept as far as they go.
    fn update_shape(&mut self, node: NodeId, shape: &Shape, body: Option<&ibis_doc_model::TextBody>, old: Option<&Shape>) {
        let old_body = old.and_then(shape_body);
        self.update_shape_rotation(node, shape, old);
        self.update_shape_look(node, shape, old);
        if let Some(body) = body {
            self.update_txbx_ole_math(node, body);
            self.update_text_box(node, shape, body, old_body);
        } else {
            self.update_shape_frame(node, shape);
        }
    }

    /// A shape's rotation (`a:xfrm rot`, 60000ths of a degree) of its `wps:spPr`, when it differs from the old shape's (図形の書式 > 回転).
    fn update_shape_rotation(&mut self, node: NodeId, shape: &Shape, old: Option<&Shape>) {
        let Some(old) = old else { return };
        if old.rotation == shape.rotation || matches!(shape.kind, ShapeKind::Picture(_)) {
            return;
        }
        let Some(xfrm) = self.doc.descendants(node).into_iter().find(|&n| {
            self.doc.is_element(n) && self.doc.local_name(n) == "xfrm" && self.doc.parent(n).is_some_and(|p| self.doc.local_name(p) == "spPr" && self.doc.parent(p).is_some_and(|g| matches!(self.doc.local_name(g), "wsp" | "sp" | "cxnSp")))
        }) else { return };
        if shape.rotation == 0 {
            self.doc.remove_attr(xfrm, "rot");
        } else {
            self.doc.set_attr(xfrm, "rot", &shape.rotation.to_string());
        }
    }

    /// The size and anchor of a shape's old element.
    fn update_shape_frame(&mut self, node: NodeId, shape: &Shape) {
        let drawing = if self.doc.local_name(node) == "drawing" { Some(node) } else { self.doc.descendants(node).into_iter().find(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "drawing") };
        if let Some(drawing) = drawing {
            self.set_picture_size(drawing, shape.frame.width, shape.frame.height);
            if shape.floating.is_some() {
                self.configure_drawing_anchor(drawing, shape.floating.as_ref());
            }
        }
        self.sync_connector(node, shape);
    }

    /// A connector's flips and what its ends are glued to (`a:stCxn`, `a:endCxn`), as the shape says.
    fn sync_connector(&mut self, node: NodeId, shape: &Shape) {
        let Some(cnv) = self.doc.descendants(node).into_iter().find(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "cNvCnPr") else { return };
        if let Some(xfrm) = self.doc.descendants(node).into_iter().find(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "xfrm") {
            for (name, on) in [("flipH", shape.flip_h), ("flipV", shape.flip_v)] {
                if on {
                    self.doc.set_attr(xfrm, name, "1");
                } else {
                    self.doc.remove_attr(xfrm, name);
                }
            }
        }
        let glue = shape.floating.as_ref().map(|f| f.glue).unwrap_or_default();
        for (tag, end) in [("stCxn", glue.start), ("endCxn", glue.end)] {
            if let Some(old) = self.doc.child(cnv, tag) {
                self.doc.detach(old);
            }
            if let Some((id, idx)) = end {
                let e = self.doc.append_element(cnv, &format!("a:{tag}"));
                self.doc.set_attr(e, "id", &id.to_string());
                self.doc.set_attr(e, "idx", &idx.to_string());
            }
        }
    }

    /// The paragraphs of the text box in `node` written run by run as `body` has its runs (the paragraph properties and the first
    /// run's properties of each paragraph are kept). Nothing happens when the paragraphs are not the same in number.
    fn write_runs_by_look(&mut self, node: NodeId, body: &ibis_doc_model::TextBody) -> bool {
        let contents: Vec<NodeId> = self.doc.descendants(node).into_iter().filter(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "txbxContent").collect();
        // A box with a table or a content control among its paragraphs is left to the caller.
        if contents.is_empty() || contents.iter().any(|&c| self.doc.children(c).iter().any(|&b| self.doc.is_element(b) && self.doc.local_name(b) != "p")) {
            return false;
        }
        for content in contents {
            self.write_content_from_model(content, body);
        }
        true
    }

    /// The paragraphs of one `w:txbxContent`, written run by run from the model: a model paragraph that continues the line before
    /// (`line_break`) is a `w:br` of the paragraph before it, and a paragraph keeps its properties.
    fn write_content_from_model(&mut self, content: NodeId, body: &ibis_doc_model::TextBody) {
        let mut groups: Vec<Vec<&ibis_doc_model::Paragraph>> = Vec::new();
        for model in &body.paragraphs {
            match groups.last_mut() {
                Some(group) if model.line_break => group.push(model),
                _ => groups.push(vec![model]),
            }
        }
        let mut old: Vec<NodeId> = self.doc.children_named(content, "p").collect();
        let Some(&last) = old.last() else { return };
        // Paragraphs there are no more of are removed; those that are new are copies of the last one.
        for extra in old.split_off(groups.len().min(old.len())) {
            self.doc.detach(extra);
        }
        while old.len() < groups.len() {
            let copy = self.doc.deep_clone(last);
            self.renew_para_ids(copy);
            self.forget_mark_revision(copy);
            let end = self.doc.children(content).len();
            self.doc.insert(content, end, copy);
            old.push(copy);
        }
        for (p, group) in old.into_iter().zip(groups) {
            let first_run = self.doc.children_named(p, "r").next();
            let old_pr = first_run.and_then(|r| self.doc.child(r, "rPr"));
            let template = old_pr.map(|n| self.doc.deep_clone(n));
            for c in self.doc.children(p).to_vec() {
                if !(self.doc.is_element(c) && self.doc.local_name(c) == "pPr") {
                    self.doc.detach(c);
                }
            }
            for (line, model) in group.into_iter().enumerate() {
                if line > 0 {
                    let r = self.doc.append_element(p, &self.w("r"));
                    self.doc.append_element(r, &self.w("br"));
                }
                self.write_model_runs(p, model, body, template);
            }
        }
    }

    /// A copy of `mark`, the properties of a paragraph's mark, for a run of letters: how it looks, without its tracked changes, which are the mark's own (letters typed in a paragraph
    /// whose mark is recorded as deleted are not deleted, K0438). Whatever gives a run the look of a mark copies it here.
    fn look_of_mark(&mut self, mark: NodeId) -> NodeId {
        let rpr = self.doc.deep_clone(mark);
        for name in SCOPES.iter().chain(&["rPrChange"]) {
            self.remove_child(rpr, name);
        }
        rpr
    }

    /// The mark of the paragraph `p` is a new one: no tracked change is recorded of it.
    fn forget_mark_revision(&mut self, p: NodeId) {
        if let Some(rpr) = self.doc.child(p, "pPr").and_then(|ppr| self.doc.child(ppr, "rPr")) {
            for name in SCOPES {
                self.remove_child(rpr, name);
            }
        }
    }

    fn write_model_runs(&mut self, p: NodeId, model: &ibis_doc_model::Paragraph, body: &ibis_doc_model::TextBody, template: Option<NodeId>) {
        {
            for run in model.runs.iter().filter(|r| !r.text.is_empty()) {
                let r = self.doc.append_element(p, &self.w("r"));
                let rpr = match &template {
                    Some(t) => {
                        let copy = self.doc.deep_clone(*t);
                        self.doc.insert(r, 0, copy);
                        copy
                    }
                    None => self.doc.append_element(r, &self.w("rPr")),
                };
                self.write_text_look(rpr, &TextLook::of(&run.style, body), &run.style, None);
                let t = self.doc.append_element(r, &self.w("t"));
                if needs_space_preserve(&run.text) {
                    self.doc.set_attr(t, "xml:space", "preserve");
                }
                self.doc.set_text(t, &run.text);
            }
        }
    }

    /// A run's `w:rPr` with the look a box's model gives its text. `was`: the look the properties have now, of which only what is another is written; `None`: all of it.
    fn write_text_look(&mut self, rpr: NodeId, look: &TextLook, style: &ibis_doc_model::RunStyle, was: Option<&TextLook>) {
        let o = RPR_ORDER;
        if was.is_none_or(|w| w.bold != look.bold) {
            self.toggle(rpr, &["b", "bCs"], Some(look.bold), o);
        }
        if was.is_none_or(|w| w.italic != look.italic) {
            self.toggle(rpr, &["i", "iCs"], Some(look.italic), o);
        }
        if was.is_none_or(|w| w.underline != look.underline) {
            if let Some(kind) = look.underline {
                self.val(rpr, "u", Some(ibis_doc_model::UnderlineStyle::from_drawing_underline(kind).name()), o);
            } else if was.is_some() || self.doc.child(rpr, "u").is_some() {
                self.val(rpr, "u", Some("none"), o);
            }
        }
        if was.is_none_or(|w| w.half_points != look.half_points) {
            let half = look.half_points.to_string();
            self.val(rpr, "sz", Some(&half), o);
            self.val(rpr, "szCs", Some(&half), o);
        }
        // (A black of the run's own is written: without a colour it would be the automatic one, white on a dark fill, K0409.)
        if was.map_or_else(|| look.color != ibis_doc_model::TextStyle::default().color.0 & 0xffffff || style.color.is_some() || self.doc.child(rpr, "color").is_some(), |w| w.color != look.color) {
            self.val(rpr, "color", Some(&format!("{:06X}", look.color)), o);
            // (The theme's colour goes before the one written.)
            if was.is_some() && let Some(color) = self.doc.child(rpr, "color") {
                let theme: Vec<String> = self.doc.attributes(color).iter().filter(|a| a.name.rsplit(':').next().is_some_and(|n| n.starts_with("theme"))).map(|a| a.name.clone()).collect();
                for name in theme {
                    self.doc.remove_attr(color, &name);
                }
            }
        }
        // 文字の拡大縮小 (`w:w`): what 縦中横's 行の幅に合わせる shrinks the run by (`w:vertCompress` shrinks nothing of itself).
        if was.is_none_or(|w| w.scale != look.scale) {
            self.val(rpr, "w", look.scale.map(|s| s.to_string()).as_deref(), o);
        }
        // 縦中横 (`w:eastAsianLayout`): 行の幅に合わせる is `w:vertCompress`.
        if was.is_none_or(|w| w.upright != look.upright) {
            match look.upright {
                mode @ (ibis_doc_model::TateChuYoko::Fit | ibis_doc_model::TateChuYoko::Grow) => {
                    let e = self.ensure(rpr, "eastAsianLayout", o);
                    self.doc.set_attr(e, "w:vert", "1");
                    if mode == ibis_doc_model::TateChuYoko::Fit {
                        self.doc.set_attr(e, "w:vertCompress", "1");
                    } else {
                        self.doc.remove_attr(e, "w:vertCompress");
                    }
                }
                _ => {
                    if let Some(e) = self.doc.child(rpr, "eastAsianLayout") {
                        self.doc.remove_attr(e, "w:vert");
                        self.doc.remove_attr(e, "w:vertCompress");
                    }
                }
            }
        }
        if was.is_none_or(|w| w.effects != look.effects) {
            self.write_w14_text_effects(rpr, style);
        }
    }

    /// The text of one `w:txbxContent` made that of `body` (it is `old`'s) where it is: only the characters that are others are changed, so the pictures, the links, the fields and
    /// the tables of the box stay, and so do the properties of the runs that the model does not have. `false`, with nothing changed: the text of the file is not that of `old`.
    fn patch_box_text(&mut self, content: NodeId, body: &ibis_doc_model::TextBody, old: &ibis_doc_model::TextBody, made: &mut BoxListsMade) -> bool {
        let was = body_chars(old);
        let Some((places, own)) = box_places(self.doc, content) else { return false };
        // (A symbol is what the reader made of its number: taken as the character the model has there.)
        if places.len() != was.len() || places.iter().zip(&was).any(|(place, (c, ..))| place.c.is_some_and(|p| p != *c)) {
            return false;
        }
        let own_before = own.clone();
        let now = body_chars(body);
        let keys = |chars: &[BodyChar]| chars.iter().map(|(c, ..)| *c).collect::<Vec<char>>();
        let kept = matching(&keys(&was), &keys(&now));
        // limit-ok: sized by what is already in memory (the text of the box)
        let mut kept_as: Vec<Option<usize>> = vec![None; was.len()];
        for (j, i) in kept.iter().enumerate() {
            if let Some(i) = i {
                kept_as[*i] = Some(j);
            }
        }
        // Where what is new goes: before or after a character of the file, or into a paragraph with none.
        let in_run = |i: usize| matches!(places[i].at, BoxPlaceAt::Text(_) | BoxPlaceAt::Mark(_));
        let mut before: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut after: HashMap<usize, Vec<usize>> = HashMap::new();
        // (The paragraph, what is new, and whether it goes before what the paragraph has: typed inside the space between two cells, at the start of the second.)
        let mut alone: Vec<(NodeId, Vec<usize>, bool)> = Vec::new();
        let mut j = 0;
        while j < now.len() {
            if kept[j].is_some() {
                j += 1;
                continue;
            }
            let end = (j..now.len()).find(|&k| kept[k].is_some()).unwrap_or(now.len());
            let new: Vec<usize> = (j..end).collect();
            let next = j.checked_sub(1).and_then(|k| kept[k]).map_or(0, |i| i + 1);
            // In the place of what is taken away; else after the character before it, in its paragraph; else before the one after it.
            if next < was.len() && kept_as[next].is_none() && in_run(next) {
                before.entry(next).or_default().extend(new);
            } else if next > 0 && in_run(next - 1) {
                after.entry(next - 1).or_default().extend(new);
            } else if next < was.len() && in_run(next) {
                before.entry(next).or_default().extend(new);
            } else {
                let p = if next > 0 { places[next - 1].p } else { self.doc.descendants(content).into_iter().find(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "p").expect("a box has a paragraph") };
                alone.push((p, new, next > 0 && places[next - 1].at == BoxPlaceAt::Table));
            }
            j = end;
        }
        let mut touched: Vec<NodeId> = Vec::new();
        let mut breaks: Vec<NodeId> = Vec::new();
        let mut i = 0;
        while i < places.len() {
            let node = match places[i].at {
                BoxPlaceAt::Text(node) | BoxPlaceAt::Mark(node) => node,
                _ => {
                    i += 1;
                    continue;
                }
            };
            let end = (i..places.len()).find(|&k| !matches!(places[k].at, BoxPlaceAt::Text(n) | BoxPlaceAt::Mark(n) if n == node)).unwrap_or(places.len());
            let look = was[i].1.as_ref().map(|l| &l.1);
            // What is in the node's place now, in pieces of one look (`None`: the run's own).
            let mut pieces: Vec<(Option<usize>, Vec<BoxPiece>)> = Vec::new();
            let mut changed = false;
            let mut put = |j: usize, piece: BoxPiece, changed: &mut bool| {
                let own = now[j].1.as_ref().is_none_or(|l| Some(&l.1) == look);
                *changed |= !own;
                let style = (!own).then_some(j);
                let same = |k: Option<usize>| match (k, style) {
                    (None, None) => true,
                    (Some(k), Some(j)) => now[k].1.as_ref().map(|l| &l.1) == now[j].1.as_ref().map(|l| &l.1),
                    _ => false,
                };
                if !pieces.last().is_some_and(|(k, _)| same(*k)) {
                    pieces.push((style, Vec::new()));
                }
                let list = &mut pieces.last_mut().expect("a piece").1;
                match (list.last_mut(), piece) {
                    (Some(BoxPiece::Text(text)), BoxPiece::Text(more)) => text.push_str(&more),
                    (_, piece) => list.push(piece),
                }
            };
            for k in i..end {
                for &j in before.get(&k).into_iter().flatten() {
                    put(j, BoxPiece::new(&now[j]), &mut changed);
                    changed = true;
                }
                match kept_as[k] {
                    Some(j) if matches!(places[k].at, BoxPlaceAt::Mark(_)) => put(j, BoxPiece::Same, &mut changed),
                    Some(j) => put(j, BoxPiece::Text(was[k].0.to_string()), &mut changed),
                    None => changed = true,
                }
                for &j in after.get(&k).into_iter().flatten() {
                    put(j, BoxPiece::new(&now[j]), &mut changed);
                    changed = true;
                }
            }
            if changed {
                touched.push(places[i].p);
                self.write_box_pieces(node, pieces, look, &now, &mut breaks);
            }
            i = end;
        }
        // Text where there was none: a run at the paragraph's end (or its start), as its first run or its mark looks.
        for (p, new, at_start) in alone {
            let head = if at_start { self.doc.elements(p).find(|&c| self.doc.local_name(c) != "pPr") } else { None };
            let first = self.doc.descendants(p).into_iter().find(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "r").and_then(|r| self.doc.child(r, "rPr"));
            let template = first.or_else(|| self.doc.child(p, "pPr").and_then(|q| self.doc.child(q, "rPr"))).map(|n| self.look_of_mark(n));
            let mut list: Vec<(usize, BoxPiece)> = Vec::new();
            for j in new {
                match (list.last_mut(), BoxPiece::new(&now[j])) {
                    (Some((k, BoxPiece::Text(text))), BoxPiece::Text(more)) if now[*k].1.as_ref().map(|l| &l.1) == now[j].1.as_ref().map(|l| &l.1) => text.push_str(&more),
                    (_, piece) => list.push((j, piece)),
                }
            }
            for (j, piece) in list {
                let r = self.doc.append_element(p, &self.w("r"));
                if let Some(head) = head {
                    self.doc.detach(r);
                    self.doc.insert_before(head, r);
                }
                if let Some(template) = template {
                    let copy = self.doc.deep_clone(template);
                    self.doc.insert(r, 0, copy);
                }
                if let Some((style, look)) = &now[j].1 {
                    let rpr = self.run_properties(r);
                    self.write_text_look(rpr, look, style, None);
                }
                for node in self.box_piece_nodes(r, piece, None, &mut breaks) {
                    let end = self.doc.children(r).len();
                    self.doc.insert(r, end, node);
                }
            }
        }
        // The paragraphs whose mark is taken away go on in the one before them.
        for (i, place) in places.iter().enumerate().rev() {
            if kept_as[i].is_none() && place.at == BoxPlaceAt::Paragraph && let Some(parent) = self.doc.parent(place.p) {
                // (The paragraph before it may be in a content control, or this one the last in its own.)
                let Some(before) = own.iter().position(|&n| n == place.p).and_then(|k| k.checked_sub(1)).map(|k| own[k]) else { continue };
                for c in self.doc.children(place.p).to_vec() {
                    if !(self.doc.is_element(c) && self.doc.local_name(c) == "pPr") {
                        let end = self.doc.children(before).len();
                        self.doc.insert(before, end, c);
                    }
                }
                self.doc.detach(place.p);
                if self.doc.local_name(parent) == "sdtContent" && self.doc.elements(parent).next().is_none() && let Some(control) = self.doc.parent(parent) {
                    self.doc.detach(control);
                }
            }
        }
        for mark in breaks {
            self.split_box_paragraph(mark);
        }
        for p in touched {
            if self.doc.parent(p).is_some() {
                self.prune_wrappers(p);
            }
        }
        self.write_box_paragraphs(content, body, &own_before, old, made);
        true
    }

    /// The formatting of a box's paragraphs written where it is not the one the file gives them. `before`: the paragraphs the box had, which were read as those of `old`.
    fn write_box_paragraphs(&mut self, content: NodeId, body: &ibis_doc_model::TextBody, before: &[NodeId], old: &ibis_doc_model::TextBody, made: &mut BoxListsMade) {
        let Some((_, own)) = box_places(self.doc, content) else { return };
        let ((lines, now), (old_lines, was)) = (box_paragraphs(body), box_paragraphs(old));
        let rows = box_rows(self.doc, content);
        if rows.len() == now.len() && rows.len() == was.len() {
            let mut last: LastNumber = None;
            for (n, ((row, now), was)) in rows.into_iter().zip(now).zip(was).enumerate() {
                // The row is one line on the screen: all its cells, but for its bullet and its indents, which are those of its first paragraph.
                for (i, p) in row.into_iter().enumerate() {
                    // (The row was read as its first paragraph; another may say its own direction.)
                    let direction = self.doc.child(p, "pPr").and_then(|ppr| self.doc.child(ppr, "bidi")).map(|n| !matches!(self.doc.attr_local(n, "val"), Some("0" | "false" | "off")));
                    let right_to_left = direction.unwrap_or(was.right_to_left);
                    if i == 0 {
                        let list = self.box_list(p, was.bullet.as_ref(), &now, true, &mut last, made, (true, n));
                        self.write_box_format(p, &was, &now, right_to_left, list);
                    } else {
                        let now = BoxParagraph { left: was.left, first: was.first, ..now.clone() };
                        self.write_box_format(p, &was, &now, right_to_left, BoxList::Kept);
                    }
                }
            }
        }
        if own.len() != lines.len() || before.len() != old_lines.len() {
            return;
        }
        // The line the paragraph was read as; a paragraph split off has the properties of the one before it.
        let mut read_as: Option<usize> = None;
        let mut last: LastNumber = None;
        for (n, (p, now)) in own.into_iter().zip(lines).enumerate() {
            let itself = before.iter().position(|&n| n == p);
            read_as = itself.or(read_as);
            let Some(was) = read_as.map(|i| &old_lines[i]) else { continue };
            let list = self.box_list(p, was.bullet.as_ref(), &now, itself.is_some(), &mut last, made, (false, n));
            self.write_box_format(p, was, &now, was.right_to_left, list);
        }
    }

    /// What `now` has otherwise than `was` written in the paragraph `p` of a box, as a paragraph of the document's is written.
    fn write_box_format(&mut self, p: NodeId, was: &BoxParagraph, now: &BoxParagraph, right_to_left: bool, list: BoxList) {
        use ibis_doc_model::LineSpacing;
        let style = self.doc.child(p, "pPr").and_then(|ppr| self.doc.child(ppr, "pStyle")).and_then(|n| self.doc.attr_local(n, "val").map(str::to_string));
        let base = self.styles.paragraph_base(style.as_deref(), None).0;
        let (mut a, mut b) = (ParaFormat::default(), ParaFormat::default());
        let emu = |hundredths: u32| Some(i64::from(hundredths) * 127);
        if was.align != now.align {
            b.align = Some(now.align.of_paragraph(right_to_left).into());
        }
        // (A space its style leaves to Word is Word's until the paragraph says it is not.)
        if was.before != now.before {
            (b.before, b.auto_before) = (emu(now.before), (base.auto_before == Some(true)).then_some(false));
        }
        if was.after != now.after {
            (b.after, b.auto_after) = (emu(now.after), (base.auto_after == Some(true)).then_some(false));
        }
        if was.line != now.line {
            b.line = Some(match now.line {
                Some(LineSpacing::Percent(p)) => LineHeight::Auto(((u64::from(p) * 240 + 50_000) / 100_000) as u32),
                Some(LineSpacing::Points(p)) => LineHeight::Exact(i64::from(p) * 127),
                None => LineHeight::Auto(240),
            });
        }
        // Out of its list, the paragraph has not its indents either.
        if was.left != now.left || list != BoxList::Kept {
            b.left = Some(now.left);
        }
        if was.first != now.first || list != BoxList::Kept {
            b.first_line = Some(now.first);
        }
        match list {
            BoxList::Kept => {}
            BoxList::In(at) => (b.num_id, b.level) = (Some(at.num_id), Some(at.level)),
            // One its style puts in a list is taken out by the list 0, as in the document.
            BoxList::Out if base.num_id.is_some_and(|n| n != 0) => b.num_id = Some(0),
            BoxList::Out => a.num_id = Some(0),
        }
        if a != b {
            // A length given is over the characters and the lines its style or its list counts in, as in the document (`ParaChange`).
            let listed = match list {
                BoxList::Kept => self.box_list_in_file(p),
                BoxList::Out => None,
                BoxList::In(at) => Some(at),
            };
            let mut inherited = base;
            if let Some(level) = listed.and_then(|at| self.box_lists.borrow().level(at.num_id, at.level).map(|l| l.para.clone())) {
                inherited.overlay(&level);
            }
            // (The two indents together where Word reckons them so.)
            let ind = self.doc.child(p, "pPr").and_then(|ppr| self.doc.child(ppr, "ind"));
            let own = |name: &str| ind.and_then(|n| self.doc.attr_local(n, name)).and_then(|v| v.trim().parse::<i32>().ok());
            let before = ParaFormat {
                left: Some(was.left),
                first_line: Some(was.first),
                left_chars: own("startChars").or_else(|| own("leftChars")).or(inherited.left_chars),
                first_line_chars: own("hangingChars").map(|n| -n).or_else(|| own("firstLineChars")).or(inherited.first_line_chars),
                ..ParaFormat::default()
            };
            (b.left, b.first_line) = before.indents_as_lengths(b.left, b.first_line);
            let off = inherited.counts_off();
            b.left_chars = b.left.and(off.left_chars);
            b.first_line_chars = b.first_line.and(off.first_line_chars);
            b.before_lines = b.before.and(off.before_lines);
            b.after_lines = b.after.and(off.after_lines);
            let ppr = self.box_paragraph_properties(p);
            self.write_para_format(ppr, &a, &b);
        }
    }

    /// Where the paragraph `p` of a box goes among the lists. `was`: the mark it was read with, or the paragraph it is split off (then it is not `itself` in the file); `last`: the number before it; `made`: the
    /// lists of this box's paragraphs so far, this one's `place` among them.
    #[allow(clippy::too_many_arguments)]
    fn box_list(&self, p: NodeId, was: Option<&ibis_doc_model::text::Bullet>, now: &BoxParagraph, itself: bool, last: &mut LastNumber, made: &mut BoxListsMade, place: (bool, usize)) -> BoxList {
        let Some(bullet) = &now.bullet else {
            return if was.is_some() { BoxList::Out } else { BoxList::Kept };
        };
        // In the list the file has it in, with the number it has there.
        let same = was.is_some_and(|w| crate::docx_box::same_kind(w, bullet) && (!itself || w.text == bullet.text));
        let in_file = self.box_list_in_file(p);
        let at = match in_file.filter(|_| same).or_else(|| made.get(&place).copied()) {
            Some(at) => {
                if bullet.auto.is_some() {
                    *last = Some((bullet.clone(), at));
                }
                at
            }
            None => self.new_box_list(bullet, now.left, now.first, last, !itself),
        };
        made.insert(place, at);
        // (One that goes on from the number before may be in that list already, one before it being gone.)
        if in_file == Some(at) { BoxList::Kept } else { BoxList::In(at) }
    }

    /// The list the file has the paragraph `p` of a box in, by itself or by its style.
    fn box_list_in_file(&self, p: NodeId) -> Option<ibis_doc_model::ListRef> {
        let val = |parent: NodeId, name: &str| self.doc.child(parent, name).and_then(|n| self.doc.attr_local(n, "val"));
        let ppr = self.doc.child(p, "pPr");
        let base = self.styles.paragraph_base(ppr.and_then(|q| val(q, "pStyle")), None).0;
        let num = ppr.and_then(|q| self.doc.child(q, "numPr"));
        let own = |name: &str| num.and_then(|n| val(n, name)).and_then(|v| v.trim().parse().ok());
        let direct = ParaFormat { num_id: own("numId"), level: own("ilvl"), ..ParaFormat::default() };
        self.styles.numbering.level_of(&direct, &base).map(|(at, _)| at)
    }

    /// The list of a paragraph of a box given the mark `bullet`, `left` and `first` being its indents: that of the number before it where it goes on from there (`docx_box::goes_on`, `divided`), one that has
    /// the bullet, else a new one, which goes into the numbering part when the parts are written (`write_changes`).
    fn new_box_list(&self, bullet: &ibis_doc_model::text::Bullet, left: i64, first: i64, last: &mut LastNumber, divided: bool) -> ibis_doc_model::ListRef {
        let level = crate::docx_box::level(bullet, left, first);
        let mut lists = self.box_lists.borrow_mut();
        let found = if bullet.auto.is_some() {
            last.as_ref().filter(|(before, _)| crate::docx_box::goes_on(before, bullet, divided)).map(|(_, at)| *at)
        } else {
            let has = |own: &ibis_doc_model::ListLevel| match bullet.picture {
                Some(media) => own.para == level.para && own.pic_bullet.and_then(|id| lists.pic_bullets.get(&id)).is_some_and(|(picture, _)| *picture == media),
                None => *own == level,
            };
            lists.nums.keys().find(|&&num_id| lists.level(num_id, 0).is_some_and(has)).map(|&num_id| ibis_doc_model::ListRef { num_id, level: 0 })
        };
        let at = found.unwrap_or_else(|| {
            let (mut with, num_id) = match bullet.picture {
                Some(media) if bullet.auto.is_none() => lists.with_new_picture_list(media, None),
                _ => lists.with_new_list(bullet.auto.is_none()),
            };
            let abstract_id = with.nums[&num_id].abstract_id;
            if let Some(own) = with.abstracts.get_mut(&abstract_id).and_then(|a| a.levels.first_mut()) {
                if own.pic_bullet.is_some() {
                    own.para = level.para;
                } else {
                    *own = level;
                }
            }
            *lists = with;
            ibis_doc_model::ListRef { num_id, level: 0 }
        });
        if bullet.auto.is_some() {
            *last = Some((bullet.clone(), at));
        }
        at
    }

    /// The list of each paragraph of a new box.
    fn new_box_lists(&self, body: &ibis_doc_model::TextBody) -> Vec<Option<ibis_doc_model::ListRef>> {
        let mut last: LastNumber = None;
        // Whether the paragraph before is a number: only one next to it may be its other half.
        let mut next_to = false;
        let list = |p: &ibis_doc_model::Paragraph| {
            if p.line_break {
                return None;
            }
            let at = p.bullet.as_ref().map(|bullet| self.new_box_list(bullet, p.margin_left, p.indent, &mut last, next_to));
            next_to = p.bullet.as_ref().is_some_and(|b| b.auto.is_some());
            at
        };
        body.paragraphs.iter().map(list).collect()
    }

    /// The paragraphs of `body` in a box that had none, with their formatting; their text is written after.
    fn new_box_paragraphs(&mut self, content: NodeId, body: &ibis_doc_model::TextBody) {
        let mut last: LastNumber = None;
        let mut next_to = false;
        for line in box_paragraphs(body).0 {
            let p = self.doc.append_element(content, &self.w("p"));
            let ppr = self.box_paragraph_properties(p);
            if line.right_to_left != self.rtl_by_default {
                self.toggle(ppr, &["bidi"], Some(line.right_to_left), PPR_ORDER);
            }
            self.val(ppr, "jc", Some(jc_name(line.align, line.right_to_left)), PPR_ORDER);
            let list = line.bullet.as_ref().map_or(BoxList::Kept, |bullet| BoxList::In(self.new_box_list(bullet, line.left, line.first, &mut last, next_to)));
            next_to = line.bullet.as_ref().is_some_and(|b| b.auto.is_some());
            self.write_box_format(p, &line.plain(), &line, line.right_to_left, list);
        }
    }

    /// A paragraph's `w:pPr`, made where it has none.
    fn box_paragraph_properties(&mut self, p: NodeId) -> NodeId {
        match self.doc.child(p, "pPr") {
            Some(ppr) => ppr,
            None => {
                let name = self.w("pPr");
                self.doc.insert_element(p, 0, &name)
            }
        }
    }

    /// `pieces` in the place of `node`, a `w:t` or a mark (`w:tab`, `w:br`…) of a run whose look is `look`: in its run, or in runs of their own where one looks otherwise.
    fn write_box_pieces(&mut self, node: NodeId, pieces: Vec<(Option<usize>, Vec<BoxPiece>)>, look: Option<&TextLook>, now: &[BodyChar], breaks: &mut Vec<NodeId>) {
        let Some(run) = self.doc.parent(node) else { return };
        if pieces.iter().all(|(style, _)| style.is_none()) {
            for (_, list) in pieces {
                for piece in list {
                    for made in self.box_piece_nodes(run, piece, Some(node), breaks) {
                        self.doc.insert_before(node, made);
                    }
                }
            }
            self.doc.detach(node);
        } else {
            // The run is cut before and after the node.
            let tail = self.run_cut(run, node);
            for (style, list) in pieces {
                let r = self.run_shell(run);
                self.doc.insert_before(tail, r);
                if let Some((style, new)) = style.and_then(|j| now[j].1.as_ref()) {
                    let rpr = self.run_properties(r);
                    self.write_text_look(rpr, new, style, look);
                }
                for piece in list {
                    for made in self.box_piece_nodes(r, piece, Some(node), breaks) {
                        let end = self.doc.children(r).len();
                        self.doc.insert(r, end, made);
                    }
                }
            }
            self.doc.detach(node);
            self.drop_empty_run(tail);
        }
        self.drop_empty_run(run);
    }

    /// A run's `w:rPr`, made where it has none.
    fn run_properties(&mut self, run: NodeId) -> NodeId {
        match self.doc.child(run, "rPr") {
            Some(rpr) => rpr,
            None => {
                let name = self.w("rPr");
                self.doc.insert_element(run, 0, &name)
            }
        }
    }

    /// A run with the attributes and the properties of `run` and nothing in it, detached.
    fn run_shell(&mut self, run: NodeId) -> NodeId {
        let shell = self.element_shell(run);
        if let Some(rpr) = self.doc.child(run, "rPr") {
            let copy = self.doc.deep_clone(rpr);
            self.doc.insert(shell, 0, copy);
        }
        shell
    }

    /// An element of the name and the attributes of `node`, detached.
    fn element_shell(&mut self, node: NodeId) -> NodeId {
        let name = self.doc.name(node).to_string();
        let attributes: Vec<(String, String)> = self.doc.attributes(node).iter().map(|a| (a.name.to_string(), a.value.to_string())).collect();
        let parent = self.doc.parent(node).unwrap_or(node);
        let shell = self.doc.append_element(parent, &name);
        self.doc.detach(shell);
        for (name, value) in attributes {
            self.doc.set_attr(shell, &name, &value);
        }
        shell
    }

    /// What comes after `node` in `run` put in a run after it (with `node`).
    fn run_cut(&mut self, run: NodeId, node: NodeId) -> NodeId {
        let tail = self.run_shell(run);
        self.doc.insert_after(run, tail);
        let at = self.doc.children(run).iter().position(|&c| c == node).unwrap_or(0);
        for c in self.doc.children(run)[at..].to_vec() {
            let end = self.doc.children(tail).len();
            self.doc.insert(tail, end, c);
        }
        tail
    }

    fn drop_empty_run(&mut self, run: NodeId) {
        if !self.doc.elements(run).any(|c| self.doc.local_name(c) != "rPr") {
            self.doc.detach(run);
        }
    }

    /// The elements of a piece, detached. A paragraph's end is a mark put in `breaks`, for [`split_box_paragraph`](Self::split_box_paragraph).
    fn box_piece_nodes(&mut self, run: NodeId, piece: BoxPiece, same: Option<NodeId>, breaks: &mut Vec<NodeId>) -> Vec<NodeId> {
        let element = |w: &mut Self, name: &str| {
            let e = w.doc.append_element(run, &w.w(name));
            w.doc.detach(e);
            e
        };
        match piece {
            BoxPiece::Same => same.map(|n| self.doc.deep_clone(n)).into_iter().collect(),
            BoxPiece::Tab => vec![element(self, "tab")],
            BoxPiece::Line => vec![element(self, "br")],
            BoxPiece::Paragraph => {
                let mark = element(self, "br");
                breaks.push(mark);
                vec![mark]
            }
            BoxPiece::Text(text) => {
                let t = element(self, "t");
                if needs_space_preserve(&text) {
                    self.doc.set_attr(t, "xml:space", "preserve");
                }
                self.doc.set_text(t, &text);
                vec![t]
            }
        }
    }

    /// The paragraph of `mark` cut in two at it, and the mark taken away: the second has the properties of the first. A field or a content control is not cut: the paragraph is, after it.
    fn split_box_paragraph(&mut self, mark: NodeId) {
        let (mut at, mut left) = (mark, None);
        while let Some(parent) = self.doc.parent(at) {
            let name = self.doc.local_name(parent).to_string();
            if matches!(name.as_str(), "fldSimple" | "sdtContent" | "sdt" | "smartTag" | "customXml") {
                (at, left) = (parent, None);
                continue;
            }
            let shell = if name == "r" { self.run_shell(parent) } else { self.element_shell(parent) };
            if name == "p" {
                self.renew_para_ids(shell);
                if let Some(ppr) = self.doc.child(parent, "pPr") {
                    let copy = self.doc.deep_clone(ppr);
                    self.doc.insert(shell, 0, copy);
                }
                // The mark there was is the second's; the first's is new.
                self.forget_mark_revision(parent);
            } else if matches!(name.as_str(), "ins" | "del" | "moveFrom" | "moveTo") {
                let id = self.next_revision_id().to_string();
                self.doc.set_attr(shell, "w:id", &id);
            }
            let next = self.doc.children(parent).iter().position(|&c| c == at).map_or(0, |i| i + 1);
            let rest = self.doc.children(parent)[next..].to_vec();
            for c in left.into_iter().chain(rest) {
                let end = self.doc.children(shell).len();
                self.doc.insert(shell, end, c);
            }
            if name == "p" {
                self.doc.insert_after(parent, shell);
                break;
            }
            left = self.doc.elements(shell).any(|c| self.doc.local_name(c) != "rPr").then_some(shell);
            at = parent;
        }
        let run = self.doc.parent(mark);
        self.doc.detach(mark);
        if let Some(run) = run {
            self.drop_empty_run(run);
        }
    }

    /// The fill, the line and the effects (a shadow, a glow…) of a shape's old element, when the shape's differ from the old one's.
    fn update_shape_look(&mut self, node: NodeId, shape: &Shape, old: Option<&Shape>) {
        let (new_fill, new_stroke, old_fill, old_stroke, new_auto, old_auto) = match (&shape.kind, old.map(|o| &o.kind)) {
            (ShapeKind::Auto(n), Some(ShapeKind::Auto(o))) => (Some(&n.fill), n.stroke.as_ref(), Some(&o.fill), o.stroke.as_ref(), Some(n), Some(o)),
            (ShapeKind::Line(n), Some(ShapeKind::Line(o))) => (None, Some(n), None, Some(o), None, None),
            _ => return,
        };
        let geometry_changed = match (new_auto, old_auto) {
            (Some(n), Some(o)) => n.geometry != o.geometry,
            _ => false,
        };
        let effects_changed = match (new_auto, old_auto) {
            (Some(n), Some(o)) => (&n.shadow, &n.glow, &n.inner_shadow, &n.soft_edge, &n.reflection) != (&o.shadow, &o.glow, &o.inner_shadow, &o.soft_edge, &o.reflection),
            _ => false,
        };
        if new_fill == old_fill && new_stroke == old_stroke && !effects_changed && !geometry_changed {
            return;
        }
        let Some(sp_pr) = self.doc.descendants(node).into_iter().find(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "spPr" && self.doc.parent(n).is_some_and(|p| matches!(self.doc.local_name(p), "wsp" | "sp" | "cxnSp"))) else { return };
        self.drop_stale_fallback(sp_pr);
        // After the geometry: the fill, then the line, then the effects (CT_ShapeProperties).
        let position = |w: &Self, anchors: &[&str]| w.doc.children(sp_pr).iter().rposition(|&c| w.doc.is_element(c) && anchors.contains(&w.doc.local_name(c))).map_or(0, |i| i + 1);
        if geometry_changed && let Some(auto) = new_auto {
            self.set_geometry(sp_pr, &auto.geometry);
        }
        if new_fill != old_fill {
            for c in self.doc.children(sp_pr).to_vec() {
                if self.doc.is_element(c) && matches!(self.doc.local_name(c), "noFill" | "solidFill" | "gradFill" | "blipFill" | "pattFill" | "grpFill") {
                    self.doc.detach(c);
                }
            }
            let xml = match new_fill {
                Some(fill) => crate::save::pptx_new::fill_xml(&drawing_prefixes(), fill).unwrap_or_else(|_| "<a:noFill/>".to_string()),
                None => "<a:noFill/>".to_string(),
            };
            let element = self.drawing_fragment(&xml);
            let at = position(self, &["xfrm", "custGeom", "prstGeom"]);
            self.doc.insert(sp_pr, at, element);
        }
        if new_stroke != old_stroke {
            for c in self.doc.children(sp_pr).to_vec() {
                if self.doc.is_element(c) && self.doc.local_name(c) == "ln" {
                    self.doc.detach(c);
                }
            }
            let xml = crate::save::pptx_new::line_xml(&drawing_prefixes(), new_stroke);
            let element = self.drawing_fragment(&xml);
            let at = position(self, &["xfrm", "custGeom", "prstGeom", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"]);
            self.doc.insert(sp_pr, at, element);
        }
        if effects_changed && let Some(auto) = new_auto {
            for c in self.doc.children(sp_pr).to_vec() {
                if self.doc.is_element(c) && matches!(self.doc.local_name(c), "effectLst" | "effectDag") {
                    self.doc.detach(c);
                }
            }
            if let Ok(xml) = crate::save::pptx_new::auto_effects_xml(&drawing_prefixes(), auto)
                && !xml.is_empty()
            {
                let element = self.drawing_fragment(&xml);
                let at = position(self, &["xfrm", "custGeom", "prstGeom", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "ln"]);
                self.doc.insert(sp_pr, at, element);
            }
        }
    }

    /// #365 T18: a shape whose look changed in the `mc:Choice` of an `mc:AlternateContent` loses the `mc:Fallback` (Word's VML
    /// copy, with its own `fillcolor`, `o:opacity` and an `o:gfxdata` copy of the old DrawingML). A reader that takes the
    /// fallback would show the old fill or transparency; the fallback is optional (ECMA-376 Part 3, 10.2.1), and Word reads
    /// the choice.
    fn drop_stale_fallback(&mut self, inside: NodeId) {
        let mut at = Some(inside);
        while let Some(n) = at {
            if self.doc.is_element(n) && self.doc.local_name(n) == "Choice"
                && let Some(alternate) = self.doc.parent(n).filter(|&p| self.doc.local_name(p) == "AlternateContent")
            {
                for c in self.doc.children(alternate).to_vec() {
                    if self.doc.is_element(c) && self.doc.local_name(c) == "Fallback" {
                        self.doc.detach(c);
                    }
                }
                return;
            }
            at = self.doc.parent(n);
        }
    }

    fn update_text_box(&mut self, node: NodeId, shape: &Shape, body: &ibis_doc_model::TextBody, old_body: Option<&ibis_doc_model::TextBody>) {
        let drawing = if self.doc.local_name(node) == "drawing" { Some(node) } else { self.doc.descendants(node).into_iter().find(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "drawing") };
        if let Some(drawing) = drawing {
            self.set_picture_size(drawing, shape.frame.width, shape.frame.height);
            if shape.floating.is_some() {
                self.configure_drawing_anchor(drawing, shape.floating.as_ref());
            }
        }
        self.update_box_text(node, body, old_body);
    }

    /// The text of the shape in `node`: `body`, where it is not `old_body`.
    fn update_box_text(&mut self, node: NodeId, body: &ibis_doc_model::TextBody, old_body: Option<&ibis_doc_model::TextBody>) {
        if let Some(body_pr) = self.doc.descendants(node).into_iter().find(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "bodyPr") {
            let anchor_val = match body.anchor {
                ibis_doc_model::VerticalAnchor::Top => "t",
                ibis_doc_model::VerticalAnchor::Middle => "ctr",
                ibis_doc_model::VerticalAnchor::Bottom => "b",
            };
            // (Only where it is another: `just` and `dist` are read as the top.)
            if old_body.is_none_or(|old| old.anchor != body.anchor) {
                self.doc.set_attr(body_pr, "anchor", anchor_val);
            }
            if let Some(old) = old_body {
                let (i, was) = (body.insets, old.insets);
                for (name, value, was) in [("lIns", i.left, was.left), ("tIns", i.top, was.top), ("rIns", i.right, was.right), ("bIns", i.bottom, was.bottom)] {
                    if value != was {
                        self.doc.set_attr(body_pr, name, &value.to_string());
                    }
                }
                if body.wrap != old.wrap {
                    self.doc.set_attr(body_pr, "wrap", if body.wrap { "square" } else { "none" });
                }
                if body_vertical(body) != body_vertical(old) {
                    self.doc.set_attr(body_pr, "vert", body_vertical(body));
                }
            }
        }
        let text = body.text();
        // In its place, in each of the box's contents (today's and the old one beside it; not those of a box in this one).
        if let Some(old) = old_body
            && {
                let looks = |b: &ibis_doc_model::TextBody| body_chars(b).into_iter().map(|(c, look, _)| (c, look.map(|l| l.1))).collect::<Vec<_>>();
                looks(old) != looks(body) || box_paragraphs(old) != box_paragraphs(body)
            }
        {
            let contents: Vec<NodeId> = self
                .doc
                .descendants(node)
                .into_iter()
                .filter(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "txbxContent")
                .filter(|&n| std::iter::successors(self.doc.parent(n), |&q| self.doc.parent(q)).take_while(|&q| q != node).all(|q| self.doc.local_name(q) != "txbxContent"))
                .collect();
            let mut done = false;
            let mut made = BoxListsMade::new();
            for content in contents {
                if self.patch_box_text(content, body, old, &mut made) {
                    done = true;
                } else if !done {
                    // Today's content is not as the model was read: neither is the old one written.
                    break;
                } else {
                    // The old copy beside it says something else: a reader that takes it would show the old text.
                    let fallback = std::iter::successors(self.doc.parent(content), |&q| self.doc.parent(q)).take_while(|&q| q != node).find(|&q| self.doc.local_name(q) == "Fallback");
                    if let Some(fallback) = fallback {
                        self.doc.detach(fallback);
                    }
                }
            }
            // A box with no text has the formatting of its paragraph now; what else is changed of it (its letters, for what is typed next) is written below.
            let empty = old.is_empty() && old.text() == text;
            if done && !empty {
                return;
            }
            // The file's text is not what the model was read as (no file known is so: the two take the same elements). Written from the text alone, what else the box has would be
            // gone without a word: that is not done.
            let lost = !empty && self.doc.descendants(node).into_iter().filter(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "txbxContent").any(|n| holds_more_than_text(self.doc, n));
            if lost {
                // Which box, by how its text begins, and the way out.
                let whole = old.text();
                let first = whole.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
                let mut begins: String = first.chars().take(20).collect();
                if first.chars().count() > 20 {
                    begins.push('…');
                }
                self.ole_error.get_or_insert_with(|| {
                    Error::refusal(format!("テキスト ボックス「{begins}」の文字の変更は、中の画像やリンクなどが失われるため保存できません。この変更を元に戻すと、保存できます"))
                });
                return;
            }
        }
        // Whether the text is the one the box was read with: the model is compared with the model (not with the XML's `w:t`
        // texts, which leave out a `w:br`, a table or a content control, so the same text would look changed and the paragraphs
        // be written again, losing their runs).
        let text_unchanged = old_body.is_some_and(|old| old.text() == text);
        // The text's formatting (bold, italic, size, colour) of the first run, from the
        // model and from the old element: a change goes to every run of the box.
        // The values a body's first run is drawn with.
        let looks = |b: &ibis_doc_model::TextBody| {
            let first = b.paragraphs.iter().flat_map(|p| &p.runs).find(|r| !r.text.is_empty());
            (
                first.and_then(|r| r.style.bold).unwrap_or(b.style.bold),
                first.and_then(|r| r.style.italic).unwrap_or(b.style.italic),
                first.is_some_and(|r| r.style.underline),
                first.map_or(ibis_doc_model::Underline::Single, |r| r.style.underline_kind),
                (first.and_then(|r| r.style.font_size).unwrap_or(b.style.font_size) + 25) / 50 * 50,
                first.and_then(|r| r.style.color).unwrap_or(b.style.color),
            )
        };
        let (model_bold, model_italic, model_u, model_uk, model_size, model_color) = looks(body);
        let (old_bold, old_italic, old_u, old_uk, old_size, old_color) =
            old_body.map_or((model_bold, model_italic, model_u, model_uk, model_size, model_color), looks);
        let format_changed = (old_bold, old_italic, old_u, old_uk, old_size, old_color)
            != (model_bold, model_italic, model_u, model_uk, model_size, model_color);
        if format_changed {
            for run in self.doc.descendants(node).into_iter().filter(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "r" && self.doc.parent(n).is_some_and(|p| self.doc.local_name(p) == "p")).collect::<Vec<_>>() {
                let in_content = std::iter::successors(self.doc.parent(run), |&n| self.doc.parent(n)).any(|n| self.doc.is_element(n) && self.doc.local_name(n) == "txbxContent");
                if !in_content {
                    continue;
                }
                let rpr = match self.doc.child(run, "rPr") {
                    Some(r) => r,
                    None => {
                        let r = self.doc.append_element(run, &self.w("rPr"));
                        self.doc.detach(r);
                        self.doc.insert(run, 0, r);
                        r
                    }
                };
                let o = RPR_ORDER;
                if old_bold != model_bold {
                    self.toggle(rpr, &["b", "bCs"], Some(model_bold), o);
                }
                if old_italic != model_italic {
                    self.toggle(rpr, &["i", "iCs"], Some(model_italic), o);
                }
                if (old_u, old_uk) != (model_u, model_uk) {
                    let u_val = if model_u {
                        ibis_doc_model::UnderlineStyle::from_drawing_underline(model_uk).name()
                    } else {
                        "none"
                    };
                    self.val(rpr, "u", Some(u_val), o);
                }
                if old_size != model_size {
                    let half = (model_size / 50).to_string();
                    self.val(rpr, "sz", Some(&half), o);
                    self.val(rpr, "szCs", Some(&half), o);
                }
                if old_color != model_color {
                    self.val(rpr, "color", Some(&format!("{:06X}", model_color.0 & 0xffffff)), o);
                }
            }
        }
        // A shape drawn without text that got some (DOCX-IMAGE-011): its `wps:txbx` is made before `wps:bodyPr`.
        // One with no text whose alignment (or the spacing, the indents, a bullet) was chosen has it too, for what is typed in it next (K0455, K0473).
        let look = |b: &ibis_doc_model::TextBody| box_paragraphs(b).0.into_iter().next();
        let chosen = look(body) != old_body.map_or_else(|| look(&ibis_doc_model::TextBody::in_a_shape()), look);
        if (!text.is_empty() || chosen) && !self.doc.descendants(node).into_iter().any(|n| self.doc.is_element(n) && self.doc.local_name(n) == "txbxContent") {
            let wsp = self.doc.descendants(node).into_iter().find(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "wsp");
            if let Some(wsp) = wsp {
                let at = self.doc.children(wsp).iter().position(|&c| self.doc.is_element(c) && self.doc.local_name(c) == "bodyPr").unwrap_or(self.doc.children(wsp).len());
                // By the prefix the shape has: a Strict document has no `wps`.
                let name = self.doc.name(wsp).replace("wsp", "txbx");
                let txbx = self.doc.append_element(wsp, &name);
                self.doc.detach(txbx);
                self.doc.insert(wsp, at, txbx);
                let content = self.doc.append_element(txbx, &self.w("txbxContent"));
                self.new_box_paragraphs(content, body);
            }
            // An old shape's `v:textbox` with nothing in it, but its margins (K0392). (One with no `v:textbox` is written as a shape of today's kind, `update_vml`.)
            let empty: Vec<NodeId> = self.doc.descendants(node).into_iter().filter(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "textbox" && self.doc.elements(n).next().is_none()).collect();
            for textbox in empty {
                let content = self.doc.append_element(textbox, &self.w("txbxContent"));
                self.new_box_paragraphs(content, body);
            }
        }
        // The text is the same but a part of it is formatted differently (bold words, another size…): the paragraphs are written
        // run by run, each with the formatting the model gives it.
        if let Some(old_body) = old_body
            && (text_unchanged || txbx_text(self.doc, self.doc.descendants(node).into_iter().find(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "txbxContent").unwrap_or(node)) == text)
            && (run_looks(body) != run_looks(old_body) || tcy_marks(body) != tcy_marks(old_body))
        {
            if self.write_runs_by_look(node, body) {
                return;
            }
        }
        // The text changed: the paragraphs are written again from the model, run by run, so the words that were bold, coloured or
        // italic still are, and a line break is still one.
        if !text_unchanged && self.write_runs_by_look(node, body) {
            return;
        }
        for content in self.doc.descendants(node).into_iter().filter(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "txbxContent").collect::<Vec<_>>() {
            if text_unchanged || txbx_text(self.doc, content) == text {
                continue;
            }
            let old: Vec<NodeId> = self.doc.children_named(content, "p").collect();
            let lines: Vec<&str> = text.split('\n').collect();
            let mut made = Vec::new();
            for (i, line) in lines.iter().enumerate() {
                let template = old.get(i).or_else(|| old.last()).copied();
                let p = match template {
                    Some(t) => self.doc.deep_clone(t),
                    None => {
                        let p = self.doc.append_element(content, &self.w("p"));
                        self.doc.detach(p);
                        p
                    }
                };
                // Keep the paragraph's properties and the first run's formatting.
                let first_run = self.doc.children_named(p, "r").next();
                let rpr = first_run.and_then(|r| self.doc.child(r, "rPr")).map(|n| self.doc.deep_clone(n));
                for c in self.doc.children(p).to_vec() {
                    if !(self.doc.is_element(c) && self.doc.local_name(c) == "pPr") {
                        self.doc.detach(c);
                    }
                }
                let r = self.doc.append_element(p, &self.w("r"));
                if let Some(rpr) = rpr {
                    self.doc.insert(r, 0, rpr);
                }
                let t = self.doc.append_element(r, &self.w("t"));
                if needs_space_preserve(line) {
                    self.doc.set_attr(t, "xml:space", "preserve");
                }
                self.doc.set_text(t, line);
                made.push(p);
            }
            for p in old {
                self.doc.detach(p);
            }
            for p in made {
                let end = self.doc.children(content).len();
                self.doc.insert(content, end, p);
            }
        }
    }

    /// A new inline chart (`w:drawing`) showing the chart part related as `rid`.
    fn new_chart_drawing(&mut self, rid: &str, cx: i64, cy: i64) -> NodeId {
        let root = self.doc.root_element().unwrap_or(XmlDocument::ROOT);
        let used = self.doc.descendants(root).into_iter().filter(|&n| self.doc.is_element(n) && matches!(self.doc.local_name(n), "docPr" | "cNvPr")).filter_map(|n| self.doc.attr(n, "id").and_then(|v| v.parse::<u64>().ok())).max().unwrap_or(0);
        let id = used + 1;
        let xml = format!(
            concat!(
                r#"<w:drawing xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
                r#"<wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:docPr id="{id}" name="{chart_name}"/><wp:cNvGraphicFramePr/>"#,
                r#"<a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart">"#,
                r#"<c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="{rid}"/>"#,
                r#"</a:graphicData></a:graphic></wp:inline></w:drawing>"#
            ),
            cx = cx,
            cy = cy,
            id = id,
            rid = rid,
            chart_name = crate::chart_name(id)
        );
        let parsed = XmlDocument::parse(xml.as_bytes()).expect("the chart's XML");
        let drawing = parsed.root_element().expect("the drawing");
        let node = self.doc.import(&parsed, drawing);
        for (prefix, ns) in [("w", "http://schemas.openxmlformats.org/wordprocessingml/2006/main"), ("wp", "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"), ("r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships")] {
            if self.doc.lookup_prefix(root, ns).as_deref() == Some(prefix) {
                self.doc.remove_attr(node, &format!("xmlns:{prefix}"));
            }
        }
        node
    }

    fn new_picture(&mut self, rid: &str, cx: i64, cy: i64, is_svg: bool) -> NodeId {
        // An id for its drawing objects, above those of the part.
        let root = self.doc.root_element().unwrap_or(XmlDocument::ROOT);
        let used = self.doc.descendants(root).into_iter().filter(|&n| self.doc.is_element(n) && matches!(self.doc.local_name(n), "docPr" | "cNvPr")).filter_map(|n| self.doc.attr(n, "id").and_then(|v| v.parse::<u64>().ok())).max().unwrap_or(0);
        let id = (used + 1).to_string();
        let blip_fill = if is_svg {
            format!(
                r#"<pic:blipFill><a:blip r:embed="{rid}"><a:extLst><a:ext uri="{{96DAC542-7B81-4868-9F9E-1EA1F31DC1F3}}"><asvg:svgBlip xmlns:asvg="http://schemas.microsoft.com/office/drawing/2016/SVG/main" r:embed="{rid}"/></a:ext></a:extLst></a:blip><a:stretch><a:fillRect/></a:stretch></pic:blipFill>"#,
                rid = rid
            )
        } else {
            format!(
                r#"<pic:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>"#,
                rid = rid
            )
        };
        let picture_name = crate::picture_name(&id);
        let xml = format!(
            concat!(
                r#"<w:drawing xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
                r#"<wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:docPr id="{id}" name="{picture_name}"/>"#,
                r#"<wp:cNvGraphicFramePr><a:graphicFrameLocks xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" noChangeAspect="1"/></wp:cNvGraphicFramePr>"#,
                r#"<a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">"#,
                r#"<pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="{id}" name="{picture_name}"/><pic:cNvPicPr/></pic:nvPicPr>"#,
                "{blip_fill}",
                r#"<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>"#,
                r#"</a:graphicData></a:graphic></wp:inline></w:drawing>"#
            ),
            cx = cx,
            cy = cy,
            id = id,
            blip_fill = blip_fill,
            picture_name = picture_name
        );
        let parsed = XmlDocument::parse(xml.as_bytes()).expect("the picture's XML");
        let drawing = parsed.root_element().expect("the drawing");
        let node = self.doc.import(&parsed, drawing);
        // The prefixes the part declares already need no declaration here.
        for (prefix, ns) in [("w", "http://schemas.openxmlformats.org/wordprocessingml/2006/main"), ("wp", "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"), ("r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships")] {
            if self.doc.lookup_prefix(root, ns).as_deref() == Some(prefix) {
                self.doc.remove_attr(node, &format!("xmlns:{prefix}"));
            }
        }
        node
    }

    /// A paragraph's bookmarks (added at its start and end) and the start
    /// or end of a field spanning paragraphs.
    fn paragraph_marks(&mut self, p: NodeId, old: &FlowParagraph, new: &FlowParagraph) -> Result<(), Error> {
        let w = |l: &str| format!("w:{l}");
        // After the paragraph's properties: where new first children go.
        let first_index = |doc: &XmlDocument| doc.children(p).iter().position(|&c| doc.is_element(c) && doc.local_name(c) == "pPr").map_or(0, |i| i + 1);
        for name in old.bookmarks.iter().filter(|b| !new.bookmarks.contains(b)) {
            let starts: Vec<NodeId> = self.doc.descendants(p).into_iter().filter(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "bookmarkStart" && self.doc.attr_local(n, "name") == Some(name.as_str())).collect();
            for start in starts {
                let id = self.doc.attr_local(start, "id").map(str::to_string);
                self.doc.detach(start);
                let root = self.doc.root_element().unwrap_or(XmlDocument::ROOT);
                if let Some(id) = id
                    && let Some(end) = self.doc.descendants(root).into_iter().find(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "bookmarkEnd" && self.doc.attr_local(n, "id") == Some(id.as_str()))
                {
                    self.doc.detach(end);
                }
            }
        }
        let added: Vec<&String> = new.bookmarks.iter().filter(|b| !old.bookmarks.contains(b)).collect();
        if !added.is_empty() {
            let mut next = match self.ids.next_bookmark {
                Some(n) => n,
                None => {
                    let root = self.doc.root_element().unwrap_or(XmlDocument::ROOT);
                    self.doc
                        .descendants(root)
                        .into_iter()
                        .filter(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "bookmarkStart")
                        .filter_map(|n| self.doc.attr_local(n, "id").and_then(|v| v.parse::<u64>().ok()))
                        .max()
                        .map_or(0, |m| m + 1)
                }
            };
            for name in added {
                let at = first_index(self.doc);
                let start = self.doc.insert_element(p, at, &w("bookmarkStart"));
                self.doc.set_attr(start, "w:id", &next.to_string());
                self.doc.set_attr(start, "w:name", name);
                let end = self.doc.append_element(p, &w("bookmarkEnd"));
                self.doc.set_attr(end, "w:id", &next.to_string());
                // A caption's bookmark for cross-references ends after its
                // number (Word's 番号とラベルのみ).
                if name.starts_with("_Ref")
                    && let Some(after) = self.seq_end(p)
                {
                    self.doc.detach(end);
                    self.doc.insert_after(after, end);
                }
                next += 1;
            }
            self.ids.next_bookmark = Some(next);
        }
        if old.field_start != new.field_start {
            let Some(instr) = &new.field_start else { return Err(unsupported("目次のフィールドの始まりの削除")) };
            if old.field_start.is_some() {
                return Err(unsupported("目次のフィールドの書き換え"));
            }
            // begin, instruction, separate: at the start (after the
            // bookmarks just added, before the text).
            let mut at = first_index(self.doc);
            while self.doc.children(p).get(at).is_some_and(|&c| !self.doc.is_element(c) || self.doc.local_name(c) == "bookmarkStart") {
                at += 1;
            }
            for (kind, value) in [("begin", None), ("instr", Some(instr.as_str())), ("separate", None)] {
                let r = self.doc.insert_element(p, at, &w("r"));
                at += 1;
                match value {
                    Some(v) => {
                        let e = self.doc.append_element(r, &w("instrText"));
                        self.doc.set_attr(e, "xml:space", "preserve");
                        self.doc.set_text(e, &format!(" {v} "));
                    }
                    None => {
                        let e = self.doc.append_element(r, &w("fldChar"));
                        self.doc.set_attr(e, "w:fldCharType", kind);
                    }
                }
            }
        }
        if old.field_end != new.field_end {
            if !new.field_end {
                return Err(unsupported("目次のフィールドの終わりの削除"));
            }
            let r = self.doc.append_element(p, &w("r"));
            let e = self.doc.append_element(r, &w("fldChar"));
            self.doc.set_attr(e, "w:fldCharType", "end");
        }
        Ok(())
    }

    /// The run ending the paragraph's first `SEQ` field.
    fn seq_end(&self, p: NodeId) -> Option<NodeId> {
        let runs: Vec<NodeId> = self.doc.elements(p).filter(|&r| self.doc.local_name(r) == "r").collect();
        let at = runs.iter().position(|&r| self.doc.elements(r).any(|c| self.doc.local_name(c) == "instrText" && self.doc.text(c).trim_start().starts_with("SEQ")))?;
        runs[at..].iter().copied().find(|&r| self.doc.elements(r).any(|c| self.doc.local_name(c) == "fldChar" && self.doc.attr_local(c, "fldCharType") == Some("end")))
    }

    /// Remove from a copied paragraph what must be unique or belongs to the
    /// original (bookmarks, permissions, sub-documents, ids, a section break).
    /// Comment markers are reconciled in `write_copy` so markers belonging to `new`
    /// stay while unreferenced template markers are dropped (#419).
    fn clean_copy(&mut self, p: NodeId) {
        // (`w14:paraId` and `w14:textId` stay: `renew_para_ids` gave the copy its own when it was made.)
        if para_id_attr(self.doc, p, "paraId").is_none()
            && let Some((name, _)) = para_id_attr(self.doc, p, "textId")
        {
            self.doc.remove_attr(p, &name);
        }
        for attr in ["w:rsidR", "w:rsidRPr", "w:rsidRDefault", "w:rsidP"] {
            self.doc.remove_attr(p, attr);
        }
        for node in self.doc.descendants(p) {
            if matches!(self.doc.local_name(node), "bookmarkStart" | "bookmarkEnd" | "permStart" | "permEnd" | "subDoc") {
                self.doc.detach(node);
            }
        }
        if let Some(ppr) = self.doc.child(p, "pPr")
            && let Some(sect) = self.doc.child(ppr, "sectPr")
        {
            self.doc.detach(sect);
        }
        self.prune_wrappers(p);
    }

    /// Remove what wraps runs (a tracked change, a simple field, a link…)
    /// and is left with no run after the runs were written.
    fn prune_wrappers(&mut self, p: NodeId) {
        let mut nodes = self.doc.descendants(p);
        nodes.reverse();
        for node in nodes {
            if self.doc.is_element(node)
                && matches!(self.doc.local_name(node), "ins" | "del" | "moveFrom" | "moveTo" | "fldSimple" | "hyperlink" | "smartTag" | "customXml")
                && self.doc.parent(node).is_some_and(|parent| self.doc.local_name(parent) != "rPr" && self.doc.local_name(parent) != "pPr" && self.doc.local_name(parent) != "trPr")
                && !self.doc.elements(node).any(|c| !matches!(self.doc.local_name(c), "rPr" | "customXmlPr" | "smartTagPr"))
            {
                // An emptied link can still own unknown source comments
                // moved out of a removed revision. Retain them at paragraph
                // level rather than dropping them with the empty wrapper.
                if self.doc.local_name(node) == "hyperlink" {
                    for child in self.doc.children(node).to_vec() {
                        if !self.doc.is_element(child) { self.doc.insert_before(node, child); }
                    }
                }
                self.doc.detach(node);
            }
        }
    }

    /// The element at `path` below `from`.
    fn below(&self, from: NodeId, path: &[u32]) -> Option<NodeId> {
        let mut at = from;
        for &i in path {
            at = self.doc.elements(at).nth(i as usize)?;
        }
        Some(at)
    }

    /// Write paragraph `new` into the element `p`, which holds `old` (whose
    /// positions came from `sources`).
    /// Returns the runs of the old paragraph that still hold its positions
    /// (and a kept field's runs).
    fn paragraph(&mut self, p: NodeId, old: &FlowParagraph, new: &FlowParagraph, sources: &[AtomSource]) -> Result<HashSet<NodeId>, Error> {
        // The paragraph's properties last: a new `w:pPr` would move the
        // runs' paths.
        let used = self.paragraph_runs(p, old, new, sources)?;
        if old.runs != new.runs || self.paragraph_group_changed(old, new) {
            self.prune_wrappers(p);
        }
        self.paragraph_props(p, old, new)?;
        Ok(used)
    }

    /// Fast path for writing newly-created simple runs (`Text`, `Tab`, `LineBreak`, `ClearBreak`
    /// without links, revisions, or controls) into an empty paragraph without expanding every UTF-8
    /// character into an individual `AtomKey` (#376 R06). Produces XML identical to the general path.
    fn try_write_fresh_simple_runs(&mut self, p: NodeId, old: &FlowParagraph, new: &FlowParagraph, sources: &[AtomSource]) -> Option<HashSet<NodeId>> {
        if !sources.is_empty() || !old.runs.is_empty() || self.paragraph_group_changed(old, new) {
            return None;
        }
        if self.doc.children(p).iter().any(|&c| self.doc.is_element(c) && self.doc.local_name(c) != "pPr") {
            return None;
        }
        if !new.runs.iter().all(|r| {
            r.link.is_none()
                && r.revision.is_none()
                && r.control.is_none()
                && matches!(r.kind, FlowRunKind::Text(_) | FlowRunKind::Tab | FlowRunKind::LineBreak | FlowRunKind::ClearBreak(_))
        }) {
            return None;
        }
        let mark_rpr = self.doc.child(p, "pPr").and_then(|ppr| self.doc.child(ppr, "rPr"));
        let r_tag = self.w("r");
        let t_tag = self.w("t");
        let tab_tag = self.w("tab");
        let br_tag = self.w("br");
        let sh_tag = self.w("softHyphen");

        let flush_text = |doc: &mut XmlDocument, run: NodeId, text: &mut String| {
            if !text.is_empty() {
                let t = doc.append_element(run, &t_tag);
                if needs_space_preserve(text) {
                    doc.set_attr(t, "xml:space", "preserve");
                }
                doc.set_text(t, text);
                text.clear();
            }
        };

        let mut text = String::new();
        let mut active: Option<(NodeId, &RunFormat, &Option<String>, bool)> = None;

        let finish_run = |doc: &mut XmlDocument, active: &mut Option<(NodeId, &RunFormat, &Option<String>, bool)>, text: &mut String| {
            if let Some((run, _, _, has_content)) = active.take() {
                let wrote_text = !text.is_empty();
                flush_text(doc, run, text);
                if has_content || wrote_text {
                    let end = doc.children(p).len();
                    doc.insert(p, end, run);
                }
            }
        };

        for r in &new.runs {
            if let FlowRunKind::Text(s) = &r.kind
                && s.is_empty()
            {
                continue;
            }
            let same_group = active.as_ref().is_some_and(|(_, f, c, _)| *f == &r.format && *c == &r.char_style);
            if !same_group {
                finish_run(self.doc, &mut active, &mut text);
                let run = self.doc.append_element(p, &r_tag);
                self.doc.detach(run);
                if let Some(mark) = mark_rpr {
                    let rpr = self.look_of_mark(mark);
                    self.doc.insert(run, 0, rpr);
                }
                self.run_props(run, &old.mark_format, &None, &r.format, &r.char_style, false);
                active = Some((run, &r.format, &r.char_style, false));
            }
            let (run, _, _, has_content) = active.as_mut().expect("active run initialized");
            match &r.kind {
                FlowRunKind::Text(s) => {
                    if !s.contains(ibis_doc_model::OPTIONAL_HYPHEN) {
                        text.push_str(s);
                    } else {
                        for (idx, part) in s.split(ibis_doc_model::OPTIONAL_HYPHEN).enumerate() {
                            if idx > 0 {
                                if !text.is_empty() {
                                    flush_text(self.doc, *run, &mut text);
                                    *has_content = true;
                                }
                                self.doc.append_element(*run, &sh_tag);
                                *has_content = true;
                            }
                            text.push_str(part);
                        }
                    }
                }
                FlowRunKind::Tab => {
                    if !text.is_empty() {
                        flush_text(self.doc, *run, &mut text);
                    }
                    self.doc.append_element(*run, &tab_tag);
                    *has_content = true;
                }
                FlowRunKind::LineBreak => {
                    if !text.is_empty() {
                        flush_text(self.doc, *run, &mut text);
                    }
                    self.doc.append_element(*run, &br_tag);
                    *has_content = true;
                }
                FlowRunKind::ClearBreak(clear) => {
                    if !text.is_empty() {
                        flush_text(self.doc, *run, &mut text);
                    }
                    let br = self.doc.append_element(*run, &br_tag);
                    if let Some(val) = clear.to_xml() {
                        self.doc.set_attr(br, "w:type", "textWrapping");
                        self.doc.set_attr(br, "w:clear", val);
                    }
                    *has_content = true;
                }
                _ => unreachable!("filtered above"),
            }
        }
        finish_run(self.doc, &mut active, &mut text);
        Some(HashSet::new())
    }

    fn paragraph_runs(&mut self, p: NodeId, old: &FlowParagraph, new: &FlowParagraph, sources: &[AtomSource]) -> Result<HashSet<NodeId>, Error> {
        if let Some(used) = self.try_write_fresh_simple_runs(p, old, new, sources) {
            return Ok(used);
        }
        let old_atoms = atoms(old);
        let new_atoms = atoms(new);
        let mut used: HashSet<NodeId> = HashSet::new();
        if old_atoms == new_atoms && !self.paragraph_group_changed(old, new) {
            for s in sources {
                match s {
                    AtomSource::InRun { run, .. } => used.extend(self.below(p, run)),
                    AtomSource::Field { nodes } => {
                        for path in nodes {
                            if let Some(n) = self.below(p, path) {
                                used.insert(n);
                                used.extend(self.doc.descendants(n));
                            }
                        }
                    }
                }
            }
            return Ok(used);
        }
        if sources.len() != old_atoms.len() {
            return Err(unsupported("読み込みで位置が合わない段落の変更"));
        }
        let keys_old: Vec<&AtomKey> = old_atoms.iter().map(|a| &a.0).collect();
        let keys_new: Vec<&AtomKey> = new_atoms.iter().map(|a| &a.0).collect();
        let mut kept = matching(&keys_old, &keys_new);
        if !self.old_shape_groups.is_empty() || !self.new_shape_groups.is_empty() {
            let mut unkept_group_shapes = Vec::new();
            for j in 0..new_atoms.len() {
                if let AtomKey::Shape(shape) = &new_atoms[j].0 {
                    let old_grp = Self::shape_group_of(self.old_shape_groups, shape.id);
                    let new_grp = Self::shape_group_of(self.new_shape_groups, shape.id);
                    let group_intact = old_grp == new_grp
                        && new_grp.is_none_or(|g| {
                            g.leaf_shape_ids().into_iter().all(|member_id| {
                                new_atoms
                                    .iter()
                                    .enumerate()
                                    .find(|(_, a)| matches!(&a.0, AtomKey::Shape(s) if s.id == member_id))
                                    .is_some_and(|(mj, _)| kept[mj].is_some())
                            })
                        });
                    if !group_intact {
                        unkept_group_shapes.push(j);
                    }
                }
            }
            for j in unkept_group_shapes {
                kept[j] = None;
            }
        }

        // The runs and nodes of the old positions (found before changing).
        // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
        let mut run_of: Vec<Option<NodeId>> = Vec::with_capacity(sources.len());
        // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
        let mut node_of: Vec<Option<NodeId>> = Vec::with_capacity(sources.len());
        for s in sources {
            match s {
                AtomSource::InRun { run, node } => {
                    run_of.push(self.below(p, run));
                    node_of.push(self.below(p, node));
                }
                AtomSource::Field { nodes } => {
                    run_of.push(None);
                    node_of.push(nodes.first().and_then(|path| self.below(p, path)));
                }
            }
        }
        if sources.iter().zip(&run_of).any(|(s, r)| matches!(s, AtomSource::InRun { .. }) && r.is_none()) {
            return Err(unsupported("読み込みで位置が合わない段落の変更"));
        }
        self.shape_nodes.clear();
        self.shape_olds.clear();
        self.shape_ranks.clear();
        self.changed_picts.clear();
        for (i, a) in old_atoms.iter().enumerate() {
            if let (AtomKey::Shape(shape), Some(n)) = (&a.0, node_of[i]) {
                self.shape_nodes.insert(shape.id.0, n);
                self.shape_olds.insert(shape.id.0, shape.clone());
                self.shape_ranks.insert(shape.id.0, node_of[..i].iter().filter(|&&o| o == Some(n)).count());
            }
        }
        let old_kept: HashSet<usize> = kept.iter().flatten().copied().collect();
        // A picture not kept as it was, with an old one of the same media not kept either: in order, each is the other changed.
        self.picture_twins.clear();
        let picture_media = |key: &AtomKey| match key {
            AtomKey::Picture(media, ..) => Some((*media, None)),
            AtomKey::Shape(shape) => if let ShapeKind::Picture(pic) = &shape.kind { Some((pic.media, Some(shape.id))) } else { None },
            _ => None,
        };
        // A floating picture is known by its number: one that is there still is no other's old self (one put in the line of text, or made to float, is another atom).
        let still_there: HashSet<ibis_doc_model::ShapeId> = new_atoms.iter().filter_map(|a| if let AtomKey::Shape(shape) = &a.0 { Some(shape.id) } else { None }).collect();
        let mut twin_taken: HashSet<usize> = HashSet::new();
        for (j, (key, ..)) in new_atoms.iter().enumerate() {
            let Some((media, _)) = picture_media(key).filter(|(media, id)| kept[j].is_none() && !id.is_some_and(|id| self.own_picture(id, *media).is_some())) else { continue };
            let twin = old_atoms.iter().enumerate().position(|(i, (old, ..))| {
                !old_kept.contains(&i) && !twin_taken.contains(&i) && picture_media(old).is_some_and(|(was, id)| was == media && !id.is_some_and(|id| still_there.contains(&id))) && node_of[i].is_some()
            });
            if let Some(i) = twin
                && let Some(node) = node_of[i]
            {
                twin_taken.insert(i);
                self.picture_twins.insert(j, (node, node_of[..i].iter().filter(|&&o| o == Some(node)).count()));
            }
        }
        // MathType OLE equations edited in place (#403): match each edited Math run to its original `<w:object>` by `source_key`.
        self.find_moved_controls(&kept, &new_atoms);
        self.math_ole_twins.clear();
        fn math_ole_key(key: &AtomKey) -> Option<&str> {
            match key {
                AtomKey::Math(_, _, Some(ole)) => ole.source_key.as_deref(),
                _ => None,
            }
        }
        let mut math_twin_taken: HashSet<usize> = HashSet::new();
        for (j, (key, ..)) in new_atoms.iter().enumerate() {
            let Some(skey) = math_ole_key(key).filter(|_| kept[j].is_none()) else { continue };
            let twin = old_atoms.iter().enumerate().position(|(i, (old, ..))| {
                !old_kept.contains(&i) && !math_twin_taken.contains(&i) && math_ole_key(old) == Some(skey) && node_of[i].is_some()
            });
            if let Some(i) = twin
                && let Some(node) = node_of[i]
            {
                math_twin_taken.insert(i);
                self.math_ole_twins.insert(j, node);
            }
        }
        // Fields (their elements found before any is taken out, as paths
        // move then).
        let field_elements: Vec<Vec<NodeId>> = sources.iter().map(|s| match s {
            AtomSource::Field { nodes } => nodes.iter().filter_map(|path| self.below(p, path)).collect(),
            _ => Vec::new(),
        }).collect();
        // Links changed: the paragraph's links are taken apart here and made
        // again from the new paragraph's at the end.
        // A new character borrows a run host, which can already be inside an
        // owned hyperlink. Compare with that actual host's link rather than
        // assuming every new character starts outside a link. This retains
        // source parent attributes for typing within the same URL, and still
        // rebuilds when explicit formatting clears or changes that URL.
        let mut link_owners = HashMap::new();
        for run in run_of.iter().flatten().copied().collect::<HashSet<_>>() {
            let mut node = run;
            while let Some(parent) = self.doc.parent(node) {
                if parent == p { break; }
                if self.doc.local_name(parent) == "hyperlink" { link_owners.insert(run,parent); break; }
                node = parent;
            }
        }
        // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
        let mut following_runs = vec![None; kept.len()];
        let mut following = None;
        for j in (0..kept.len()).rev() {
            following_runs[j] = following;
            if let Some(i) = kept[j] && run_of[i].is_some() { following = Some(i); }
        }
        let mut host_source = None;
        let source_hosts: Vec<_> = kept.iter().enumerate().map(|(j,k)| {
            host_source = match *k {
                Some(i) => run_of[i].map(|_| i),
                None => host_source.or(following_runs[j]),
            };
            host_source
        }).collect();
        let links_changed = kept.iter().enumerate().any(|(j, k)| {
            let actual_link = match *k {
                Some(i) => old_atoms[i].3,
                None => source_hosts[j].filter(|&i| run_of[i].is_some_and(|r| link_owners.contains_key(&r))).map_or(&None, |i| old_atoms[i].3),
            };
            new_atoms[j].3 != actual_link
        });
        // If a link must be rebuilt, retain attributes only for supported
        // direct source links whose surviving atoms still have that same link.
        // Separate ownership prevents merging equal URLs with different frames.
        let simple_run = |r| self.doc.children(r).iter().all(|&c| self.doc.is_element(c) && matches!(self.doc.local_name(c),"rPr"|"t"|"delText"));
        let supported_links: HashSet<_> = link_owners.values().copied().collect::<HashSet<_>>().into_iter().filter(|&h| {
            self.doc.parent(h)==Some(p) && self.doc.elements(h).all(|n| match self.doc.local_name(n) {
                "r" => simple_run(n),
                "ins" | "del" | "moveFrom" | "moveTo" => self.doc.elements(n).all(|r| self.doc.local_name(r)=="r" && simple_run(r)),
                _ => false,
            })
        }).collect();
        let original_link_at: Vec<_> = source_hosts.iter().enumerate().map(|(j,i)| {
            let i = (*i)?;
            if new_atoms[j].3.is_none() || new_atoms[j].3 != old_atoms[i].3 { return None; }
            let h = *link_owners.get(&run_of[i]?)?;
            supported_links.contains(&h).then_some(h)
        }).collect();
        // The tracked changes with a link inside them: a link made again is another element than the one they had.
        let holds_links: HashSet<NodeId> = if links_changed {
            self.doc.descendants(p).into_iter().filter(|&h| {
                self.doc.is_element(h) && matches!(self.doc.local_name(h), "ins" | "del" | "moveFrom" | "moveTo") && self.doc.descendants(h).into_iter().any(|n| self.doc.is_element(n) && self.doc.local_name(n) == "hyperlink")
            }).collect()
        } else {
            HashSet::new()
        };
        if links_changed {
            for h in self.doc.descendants(p) {
                if self.doc.is_element(h) && self.doc.local_name(h) == "hyperlink" && self.doc.parent(h).is_some() {
                    for c in self.doc.children(h).to_vec() {
                        self.doc.insert_before(h, c);
                    }
                    self.doc.detach(h);
                }
            }
        }
        // Tracked changes changed: the paragraph's `w:ins` and `w:del` are
        // taken apart here and made again from the new paragraph's at the end.
        // New ordinary text can borrow a deleted run as its host even when
        // its revision is None. Rebuild container placement whenever editing
        // a paragraph with old insertion/deletion scopes, so that borrowed
        // runs cannot leave ordinary text inside an old w:del/w:ins.
        let revisions_changed = old_atoms.iter().any(|a| a.4.as_ref().is_some_and(|r| matches!(r.kind, RevisionKind::Insert | RevisionKind::Delete | RevisionKind::MoveFrom | RevisionKind::MoveTo)))
            || kept.iter().enumerate().any(|(j, k)| new_atoms[j].4 != k.map_or(&None, |i| old_atoms[i].4));
        // Keep an unchanged original revision as an XML unit. Model revisions
        // carry no container ID or unknown attributes; rebuilding this unit
        // would silently merge it with a new change by the same author/date.
        // Complete, contiguous paragraph containers, including those under a
        // single direct hyperlink, qualify when content,
        // links and revisions are unchanged. Format-only edits can retain
        // wrapper metadata while using newly formatted simple runs; partial
        // removal of a simple insertion can retain its surviving identity.
        // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
        let mut original_revision_at = vec![None; new_atoms.len()];
        let mut original_revisions: HashMap<NodeId, (NodeId, Vec<NodeId>, bool)> = HashMap::new();
        // The runs of a scope that hold something without a position (a field's characters and code...), by what becomes of them (K0333): they are never
        // lost, and a scope they cannot be put back into refuses the save.
        let mut unseen_kept: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
        let mut unseen_dropped: Vec<NodeId> = Vec::new();
        let mut emptied: Vec<NodeId> = Vec::new();
        let mut unseen_changed: Vec<(NodeId, Option<Revision>)> = Vec::new();
        let mut unseen_before_a_position: HashSet<NodeId> = HashSet::new();
        // The elements inside a scope that hold its runs (a simple field, a content control, a smart tag...), and the scope.
        let mut holders: HashMap<NodeId, NodeId> = HashMap::new();
        // The changes nested in a scope (`w:del` in `w:ins`), and the scope of each; the positions still in one; what of it has no position.
        let mut nest_parent: HashMap<NodeId, NodeId> = HashMap::new();
        let mut inner_at: Vec<Option<NodeId>> = vec![None; new_atoms.len()];
        let mut nested_unseen: HashMap<NodeId, NodeId> = HashMap::new();
        let mut nested_holders: HashMap<NodeId, NodeId> = HashMap::new();
        // The runs of a field's characters and code that go into a deletion with the field's result (K0337).
        let code_deletions = if revisions_changed { self.code_deletions(p, &run_of, &field_elements, &kept, &old_atoms, &new_atoms) } else { Vec::new() };
        let mut code_deleted: Vec<(NodeId, Revision)> = Vec::new();
        // A link edit elsewhere in this paragraph does not invalidate a
        // direct run-only scope: complete atoms (including links) must still
        // match below before its original XML can be restored.
        if revisions_changed {
            for h in self.doc.descendants(p) {
                if !self.doc.is_element(h) || !matches!(self.doc.local_name(h), "ins" | "del" | "moveFrom" | "moveTo") { continue; }
                // Keep only a direct paragraph scope or a scope owned by one
                // direct hyperlink. Other nested wrappers remain unsupported.
                let Some(parent) = self.doc.parent(h) else { continue };
                if parent != p && !(self.doc.local_name(parent) == "hyperlink" && self.doc.parent(parent) == Some(p)) { continue; }
                let descendants = self.doc.descendants(h);
                let is_scope = |n: NodeId| self.doc.is_element(n) && SCOPES.contains(&self.doc.local_name(n)) && self.doc.parent(n).is_some_and(|q| !self.doc.local_name(q).ends_with("Pr"));
                let nested: Vec<NodeId> = descendants.iter().copied().filter(|&n| n != h && is_scope(n)).collect();
                // Only a deletion inside an insertion is a pair the model has; another is written by its own revision, below.
                if !nested.is_empty()
                    && (!matches!(self.doc.local_name(h), "ins" | "moveTo") || nested.iter().any(|&n| !matches!(self.doc.local_name(n), "del" | "moveFrom") || self.doc.descendants(n).into_iter().any(|m| m != n && is_scope(m))))
                {
                    continue;
                }
                let field_scope = descendants.iter().any(|&n| matches!(self.doc.local_name(n), "fldChar" | "instrText"));
                let indices: Vec<_> = run_of.iter().enumerate().filter_map(|(i,r)| {
                    (r.is_some_and(|r| descendants.contains(&r)) || field_elements[i].iter().any(|n| descendants.contains(n))).then_some(i)
                }).collect();
                // What no position stands for: runs with a field's characters or code, whole elements, and marks (a bookmark's, a checker's), which mean nothing by
                // themselves; and the elements that hold runs.
                let (mut unseen, mut marks, mut inside): (Vec<NodeId>, Vec<NodeId>, Vec<NodeId>) = Default::default();
                let mut to_read = vec![(h, None)];
                while let Some((holder, nest)) = to_read.pop() {
                    for e in self.doc.elements(holder).collect::<Vec<_>>() {
                        let name = self.doc.local_name(e);
                        if name.ends_with("Pr") || field_elements.iter().flatten().any(|&n| n == e) { continue; }
                        if nested.contains(&e) {
                            to_read.push((e, Some(e)));
                            continue;
                        }
                        if let Some(n) = nest { nested_unseen.insert(e, n); }
                        if name == "r" {
                            let (mut found, mut before) = (false, false);
                            for c in self.doc.elements(e) {
                                if node_of.contains(&Some(c)) {
                                    before |= found;
                                } else {
                                    found |= match self.doc.local_name(c) {
                                        "rPr" | "lastRenderedPageBreak" => false,
                                        "t" | "delText" => !self.doc.text(c).is_empty(),
                                        _ => true,
                                    };
                                }
                            }
                            if found { unseen.push(e); }
                            if before { unseen_before_a_position.insert(e); }
                            continue;
                        }
                        let below = self.doc.descendants(e);
                        if run_of.iter().flatten().chain(field_elements.iter().flatten()).any(|n| below.contains(n)) {
                            inside.push(e);
                            to_read.push((e, nest));
                        } else if below.iter().any(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "r") {
                            unseen.push(e);
                        } else {
                            marks.push(e);
                        }
                    }
                }
                let plain = unseen.is_empty() && marks.is_empty() && inside.is_empty() && nested.is_empty();
                // A field's characters and code that go into a deletion with its result: out of the deletion they are in, or inside the insertion.
                for (run, deletion) in &code_deletions {
                    let Some(at) = unseen.iter().position(|n| n == run).filter(|_| !nested_unseen.contains_key(run)) else { continue };
                    if matches!(self.doc.local_name(h), "del" | "moveFrom") {
                        unseen.remove(at);
                        unseen_changed.push((*run, Some(deletion.clone())));
                    } else {
                        code_deleted.push((*run, deletion.clone()));
                    }
                }
                if indices.is_empty() {
                    // Nothing of it can have changed: a scope around a part of a field stays around it.
                    if !unseen.is_empty() || !marks.is_empty() {
                        let copy = self.doc.deep_clone(h);
                        original_revisions.insert(h, (copy, self.doc.children(h).to_vec(), false));
                        unseen.extend(marks);
                        unseen_kept.insert(h, unseen);
                    }
                    continue;
                }
                if links_changed && !unseen.is_empty() && descendants.iter().any(|run| link_owners.contains_key(run)) {
                    return Err(unsupported("元の変更履歴内の複雑なフィールドを含む編集"));
                }
                let mut positions: Vec<_> = kept.iter().enumerate()
                    .filter_map(|(j, i)| i.filter(|i| indices.contains(i)).map(|i| (j, i))).collect();
                let complete = positions.len() == indices.len();
                let same = |&(j, i): &(usize, usize)| new_atoms[j].0 == old_atoms[i].0 && new_atoms[j].3 == old_atoms[i].3 && scope_change(new_atoms[j].4) == scope_change(old_atoms[i].4);
                // What becomes of each deletion inside the insertion.
                for &n in &nested {
                    let below = self.doc.descendants(n);
                    let of = |i: usize| run_of[i].is_some_and(|r| below.contains(&r)) || field_elements[i].iter().any(|e| below.contains(e));
                    nest_parent.insert(n, h);
                    let still: Vec<(usize, usize)> = positions.iter().copied().filter(|&(_, i)| of(i)).collect();
                    let deleted = |&(j, i): &(usize, usize)| nested_change(new_atoms[j].4) == nested_change(old_atoms[i].4) && nested_change(new_atoms[j].4).is_some();
                    for &(j, _) in still.iter().filter(|at| deleted(at) && same(at)) { inner_at[j] = Some(n); }
                    let codes: Vec<NodeId> = unseen.iter().copied().filter(|e| nested_unseen.get(e) == Some(&n)).collect();
                    if codes.is_empty() || !still.is_empty() && still.iter().all(deleted) { continue; }
                    let whole = {
                        let ends = |kind: &str| codes.iter().flat_map(|&run| self.doc.elements(run)).filter(|&c| self.doc.local_name(c) == "fldChar" && self.doc.attr_local(c, "fldCharType") == Some(kind)).count();
                        ends("begin") == ends("end") && codes.iter().all(|&run| self.doc.elements(run).all(|c| matches!(self.doc.local_name(c), "rPr" | "lastRenderedPageBreak" | "t" | "delText" | "fldChar" | "instrText" | "delInstrText")))
                    };
                    if still.is_empty() && whole {
                        unseen.retain(|e| !codes.contains(e));
                        unseen_dropped.extend(codes);
                    } else if !still.is_empty() && still.iter().all(|&(j, _)| nested_change(new_atoms[j].4).is_none()) {
                        for run in codes {
                            nested_unseen.remove(&run);
                            self.field_code_in(run, false);
                        }
                    } else {
                        return Err(unsupported("元の変更履歴内の複雑なフィールドを含む編集"));
                    }
                }
                let same = |&(j, i): &(usize, usize)| new_atoms[j].0 == old_atoms[i].0 && new_atoms[j].3 == old_atoms[i].3 && scope_change(new_atoms[j].4) == scope_change(old_atoms[i].4);
                if plain {
                    if positions.is_empty() || !positions.iter().all(same) { continue; }
                } else if !positions.iter().any(same) {
                    // None of its positions is as it was: what has none goes with them, when they all went the same way.
                    if positions.is_empty() { emptied.extend(inside); }
                    if unseen.is_empty() { continue; }
                    let codes_only = unseen.iter().all(|&run| self.doc.elements(run).all(|c| node_of.contains(&Some(c)) || matches!(self.doc.local_name(c), "rPr" | "lastRenderedPageBreak" | "t" | "delText" | "fldChar" | "instrText" | "delInstrText")));
                    let ends = |kind: &str| unseen.iter().flat_map(|&run| self.doc.elements(run)).filter(|&c| self.doc.local_name(c) == "fldChar" && self.doc.attr_local(c, "fldCharType") == Some(kind)).count();
                    match positions.first() {
                        // All taken out: a whole field goes too.
                        None if codes_only && ends("begin") == ends("end") => unseen_dropped.extend(unseen),
                        Some(&(first, _)) if positions.iter().all(|&(j, _)| scope_change(new_atoms[j].4) == scope_change(new_atoms[first].4) && nested_change(new_atoms[j].4).is_none()) => {
                            unseen_changed.extend(unseen.into_iter().map(|run| (run, scope_change(new_atoms[first].4))));
                        }
                        _ => return Err(unsupported("元の変更履歴内の複雑なフィールドを含む編集")),
                    }
                    continue;
                } else {
                    positions.retain(same);
                }
                let contiguous = positions.windows(2).all(|pair| pair[1].0 == pair[0].0 + 1);
                // A simple source insertion can survive in several pieces
                // around replacement text. Each piece keeps source attributes;
                // only the first uses its original ID. New text never inherits
                // that source identity. Other revision kinds remain excluded.
                if plain && (!complete || !contiguous) && !matches!(self.doc.local_name(h), "ins" | "moveTo") { continue; }
                let exact = !holds_links.contains(&h) && positions.len() == indices.len() && complete && contiguous && positions.iter().all(|&(j,i)| new_atoms[j] == old_atoms[i]);
                // A field that is one position is one unit of the scope: not one that only a part of is inside it.
                if field_scope && (indices.iter().any(|&i| field_elements[i].iter().any(|n| !descendants.contains(n)))) {
                    return Err(unsupported("元の変更履歴内の複雑なフィールドを含む編集"));
                }
                // The rest is put back in its place inside the scope's own element at the end: the positions are written from their own elements
                // (`content`), and `unseen` stays where it is.
                if !exact {
                    nested_holders.extend(inside.iter().filter_map(|e| nested_unseen.get(e).map(|&n| (*e, n))));
                    holders.extend(inside.into_iter().map(|e| (e, h)));
                    unseen.extend(marks);
                    unseen_kept.insert(h, unseen);
                }
                let copy = self.doc.deep_clone(h);
                let children: Vec<NodeId> = self.doc.children(h).iter().copied().chain(nested.iter().flat_map(|&n| self.doc.children(n).iter().copied())).collect();
                original_revisions.insert(h, (copy, children, exact));
                for (j, _) in positions { original_revision_at[j] = Some(h); }
            }
            for (run, deletion) in code_deletions {
                if !code_deleted.iter().any(|(n, _)| *n == run) && !unseen_changed.iter().any(|(n, _)| *n == run) { code_deleted.push((run, deletion)); }
            }
        }
        if revisions_changed {
            for h in self.doc.descendants(p) {
                if self.doc.is_element(h)
                    && matches!(self.doc.local_name(h), "ins" | "del" | "moveFrom" | "moveTo")
                    && self.doc.parent(h).is_some_and(|q| !matches!(self.doc.local_name(q), "rPr" | "pPr" | "trPr" | "tcPr"))
                    // (Not those of the paragraphs of a box in this one: only this paragraph's are written again.)
                    && std::iter::successors(self.doc.parent(h), |&q| self.doc.parent(q)).take_while(|&q| q != p).all(|q| self.doc.local_name(q) != "txbxContent")
                {
                    for c in self.doc.children(h).to_vec() {
                        self.doc.insert_before(h, c);
                    }
                    self.doc.detach(h);
                }
            }
        }
        let mut segment_nodes: HashMap<usize, Vec<NodeId>> = HashMap::new();

        // Hosts.
        // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
        let mut hosts: Vec<Host> = Vec::with_capacity(new_atoms.len());
        for (j, k) in kept.iter().enumerate() {
            let host = match k {
                Some(i) => match run_of[*i] {
                    Some(r) => Host::Run(r),
                    None => Host::Field(*i),
                },
                None => {
                    let before = hosts.last().copied().filter(|h| matches!(h, Host::Run(_)));
                    let after = || following_runs[j].and_then(|i| run_of[i]).map(Host::Run);
                    before.or_else(after).unwrap_or(Host::Mark)
                }
            };
            hosts.push(host);
        }
        for (i, s) in sources.iter().enumerate() {
            let AtomSource::Field { .. } = s else { continue };
            let elements = field_elements[i].clone();
            if !old_kept.contains(&i) {
                for e in elements {
                    self.doc.detach(e);
                }
            } else {
                for &e in &elements {
                    used.insert(e);
                    used.extend(self.doc.descendants(e));
                }
                let j = kept.iter().position(|k| *k == Some(i)).unwrap();
                let (_, f0, c0, _, _) = old_atoms[i];
                let (_, f1, c1, _, _) = new_atoms[j];
                let is_locked = match &new_atoms[j].0 {
                    AtomKey::PageNumber(l) | AtomKey::FileName(_, l) | AtomKey::PageRef(_, _, l) | AtomKey::Field(_, _, l) => *l,
                    _ => false,
                };
                for &e in &elements {
                    if self.doc.local_name(e) == "fldSimple" {
                        if is_locked {
                            self.doc.set_attr(e, "w:fldLock", "1");
                        } else {
                            self.doc.remove_attr(e, "w:fldLock");
                        }
                    } else {
                        for c in self.doc.descendants(e) {
                            if self.doc.local_name(c) == "fldChar" && self.doc.attr_local(c, "fldCharType") == Some("begin") {
                                if is_locked {
                                    self.doc.set_attr(c, "w:fldLock", "1");
                                } else {
                                    self.doc.remove_attr(c, "w:fldLock");
                                }
                            }
                        }
                    }
                }
                if (f0, c0) != (f1, c1) {
                    let mut runs = Vec::new();
                    for e in elements {
                        // A simple field's result keeps its formatting only
                        // with \* MERGEFORMAT (Word writes it again in the
                        // paragraph's otherwise).
                        if self.doc.local_name(e) == "fldSimple"
                            && let Some(name) = word_attr_name(self.doc, e, "instr").map(str::to_string)
                            && let Some(instr) = self.doc.attr(e, &name).map(str::to_string)
                            && !instr.to_ascii_uppercase().contains("MERGEFORMAT")
                        {
                            self.doc.set_attr(e, &name, &format!(" {} \\* MERGEFORMAT ", instr.trim()));
                        }
                        if self.doc.local_name(e) == "r" {
                            runs.push(e);
                        } else {
                            // A formula (`m:oMath`) kept as it is: its runs, and the control properties (`m:ctrlPr`) of its structures (a fraction bar, brackets...: their
                            // colour is theirs, GitHub issue #197) take the formatting as well.
                            runs.extend(self.doc.descendants(e).into_iter().filter(|&n| matches!(self.doc.local_name(n), "r" | "ctrlPr")));
                        }
                    }
                    for r in runs {
                        self.run_props(r, f0, c0, f1, c1, false);
                        if self.doc.local_name(r) == "r" && old_atoms[i].4.as_ref().and_then(|r| r.formatting()) != new_atoms[j].4.as_ref().and_then(|r| r.formatting()) {
                            self.revision_format(r, new_atoms[j].4);
                        }
                    }
                }
            }
        }

        // Runs to write again: a position of theirs deleted, or one
        // inserted into them or formatted differently.
        let mut dirty: HashSet<NodeId> = HashSet::new();
        for (i, r) in run_of.iter().enumerate() {
            if let Some(r) = r
                && !old_kept.contains(&i)
            {
                dirty.insert(*r);
            }
        }
        for (j, host) in hosts.iter().enumerate() {
            if let Host::Run(r) = host {
                match kept[j] {
                    Some(i) if run_of[i] == Some(*r) && (old_atoms[i].1, old_atoms[i].2, old_atoms[i].3, old_atoms[i].4) == (new_atoms[j].1, new_atoms[j].2, new_atoms[j].3, new_atoms[j].4) => {}
                    _ => {
                        dirty.insert(*r);
                    }
                }
            }
        }
        // What such a run holds without a position stays after its text, which is only its place when it came last.
        if dirty.iter().any(|r| unseen_before_a_position.contains(r)) {
            return Err(unsupported("元の変更履歴内の未対応内容を含む書式変更"));
        }
        // The old formatting of each run.
        let mut run_format: HashMap<NodeId, (&RunFormat, &Option<String>)> = HashMap::new();
        for (i, r) in run_of.iter().enumerate() {
            if let Some(r) = r {
                run_format.entry(*r).or_insert((old_atoms[i].1, old_atoms[i].2));
            }
        }

        // Segments: consecutive positions of one host and one formatting.
        let mut segments: Vec<(Host, Vec<usize>)> = Vec::new();
        for (j, host) in hosts.iter().enumerate() {
            match segments.last_mut() {
                Some((h, list)) if h == host && !matches!(host, Host::Field(_)) && original_revision_at[list[0]] == original_revision_at[j] && inner_at[list[0]] == inner_at[j] && original_link_at[list[0]] == original_link_at[j] && (new_atoms[list[0]].1, new_atoms[list[0]].2, new_atoms[list[0]].3, new_atoms[list[0]].4) == (new_atoms[j].1, new_atoms[j].2, new_atoms[j].3, new_atoms[j].4) => list.push(j),
                _ => segments.push((*host, vec![j])),
            }
        }

        // Each dirty run: its copies with the new content go before it, and
        // the run keeps only what is not a position (field characters…).
        let templates: HashMap<NodeId, NodeId> = dirty.iter().map(|&r| (r, self.doc.deep_clone(r))).collect();
        let mut first_of: HashMap<NodeId, NodeId> = HashMap::new();
        let mut last_of: HashMap<NodeId, NodeId> = HashMap::new();
        for (s_index, (host, list)) in segments.iter().enumerate() {
            if let Host::Field(i) = host {
                // A field, a control...: in the tracked change and the link of its position like a run, so that it is deleted (K0346) and stays between
                // the runs beside it (K0341) with them.
                let (was, is) = (deletion_of(old_atoms[*i].4).is_some(), deletion_of(new_atoms[list[0]].4).is_some());
                let nodes = if was == is { field_elements[*i].clone() } else { self.field_deleted(&field_elements[*i], is) };
                used.extend(nodes.iter().flat_map(|&n| self.doc.descendants(n)));
                segment_nodes.insert(s_index, nodes);
                continue;
            }
            let Host::Run(r) = host else { continue };
            if !dirty.contains(r) {
                segment_nodes.insert(s_index, vec![*r]);
                continue;
            }
            let (f0, c0) = run_format[r];
            let (_, f1, c1, _, _) = new_atoms[list[0]];
            let copy = self.doc.deep_clone(templates[r]);
            for child in self.doc.children(copy).to_vec() {
                if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                    self.doc.detach(child);
                }
            }
            self.run_props(copy, f0, c0, f1, c1, false);
            self.revision_format(copy, new_atoms[list[0]].4);
            let made = self.content(copy, list, &kept, &node_of, &new_atoms, new)?;
            if !self.doc.children(copy).iter().any(|&c| self.doc.is_element(c) && self.doc.local_name(c) != "rPr") && made.is_empty() {
                continue;
            }
            self.doc.insert_before(*r, copy);
            let mut last = copy;
            let mut nodes = vec![copy];
            for extra in made {
                self.doc.insert_after(last, extra);
                self.own_change_ids(extra);
                last = extra;
                nodes.push(extra);
            }
            segment_nodes.insert(s_index, nodes);
            first_of.entry(*r).or_insert(copy);
            last_of.insert(*r, last);
        }
        for &r in &dirty {
            for (i, rr) in run_of.iter().enumerate() {
                if *rr == Some(r)
                    && let Some(n) = node_of[i]
                    && self.doc.parent(n) == Some(r)
                {
                    self.doc.detach(n);
                }
            }
            for child in self.doc.children(r).to_vec() {
                if self.doc.is_element(child) && self.doc.local_name(child) == "lastRenderedPageBreak" {
                    self.doc.detach(child);
                }
            }
            let rest = self.doc.children(r).iter().any(|&c| self.doc.is_element(c) && self.doc.local_name(c) != "rPr");
            if !rest {
                self.doc.detach(r);
            }
        }
        for (i, r) in run_of.iter().enumerate() {
            if let Some(r) = r
                && old_kept.contains(&i)
                && self.doc.parent(*r).is_some()
            {
                used.insert(*r);
            }
        }
        // New runs formatted from the paragraph mark: before the next run
        // written, else after the last one, else at the end.
        // limit-ok: sized by what is already in memory (segments of the paragraph)
        let mut next_run_after = vec![None; segments.len()];
        let mut upcoming_run: Option<NodeId> = None;
        for s in (0..segments.len()).rev() {
            next_run_after[s] = upcoming_run;
            if let Host::Run(r) = segments[s].0
                && let Some(n) = first_of.get(&r).copied().or(Some(r)).filter(|n| self.doc.parent(*n).is_some())
            {
                upcoming_run = Some(n);
            }
        }
        let mut prev_run: Option<NodeId> = None;
        for (s, (host, list)) in segments.iter().enumerate() {
            if let Host::Run(r) = host {
                if let Some(n) = last_of.get(r).copied().or(Some(*r)).filter(|n| self.doc.parent(*n).is_some()) {
                    prev_run = Some(n);
                }
                continue;
            }
            if *host != Host::Mark {
                continue;
            }
            let run = self.doc.append_element(p, &self.w("r"));
            self.doc.detach(run);
            if let Some(ppr) = self.doc.child(p, "pPr")
                && let Some(mark) = self.doc.child(ppr, "rPr")
            {
                let rpr = self.look_of_mark(mark);
                self.doc.insert(run, 0, rpr);
            }
            let (_, f1, c1, _, _) = new_atoms[list[0]];
            self.run_props(run, &old.mark_format, &None, f1, c1, false);
            self.revision_format(run, new_atoms[list[0]].4);
            let made = self.content(run, list, &kept, &node_of, &new_atoms, new)?;
            if !self.doc.children(run).iter().any(|&c| self.doc.is_element(c) && self.doc.local_name(c) != "rPr") && made.is_empty() {
                continue;
            }
            let next = next_run_after[s];
            let prev = prev_run;
            let mut all = vec![run];
            all.extend(made);
            segment_nodes.insert(s, all.clone());
            let written = all.clone();
            match (next, prev) {
                (Some(next), _) => {
                    for n in all {
                        self.doc.insert_before(next, n);
                    }
                }
                (None, Some(prev)) => {
                    let mut last = prev;
                    for n in all {
                        self.doc.insert_after(last, n);
                        last = n;
                    }
                }
                (None, None) => {
                    for n in all {
                        let end = self.doc.children(p).len();
                        self.doc.insert(p, end, n);
                    }
                }
            }
            for n in written.into_iter().skip(1) { self.own_change_ids(n); }
        }
        // What new text borrowed a run of may be behind a field that is between them now: in the paragraph's order (K0342).
        // (Compared inside the nearest element that holds both: a content control or a link may be around one of them.)
        let mut before: Option<NodeId> = None;
        for s in 0..segments.len() {
            for &n in segment_nodes.get(&s).into_iter().flatten() {
                if self.doc.parent(n).is_none() { continue; }
                if let Some(b) = before && self.doc.element_path(n) < self.doc.element_path(b) {
                    // Beside what holds the one before, when it is not in the same element.
                    let parent = self.doc.parent(n);
                    let mut at = b;
                    while let Some(q) = self.doc.parent(at).filter(|&q| Some(q) != parent && at != p) {
                        at = q;
                    }
                    if at != p {
                        self.doc.detach(n);
                        self.doc.insert_after(at, n);
                    }
                }
                before = Some(n);
            }
        }
        if links_changed {
            // Consecutive runs of one link go into one `w:hyperlink`.
            let mut groups: Vec<(Link, Option<NodeId>, Vec<NodeId>)> = Vec::new();
            for (s_index, (_, list)) in segments.iter().enumerate() {
                let link = new_atoms[list[0]].3.clone();
                let nodes = segment_nodes.get(&s_index).cloned().unwrap_or_default();
                let original = original_link_at[list[0]];
                match (link, groups.last_mut()) {
                    (Some(l), Some((g, owner, ns))) if *g == l && *owner == original => ns.extend(nodes),
                    (Some(l), _) => groups.push((l, original, nodes)),
                    (None, _) => groups.push((Link::Anchor(String::new()), None, Vec::new())),
                }
            }
            for (link, original, nodes) in groups {
                let Some(&first) = nodes.first() else { continue };
                let Some(parent) = self.doc.parent(first) else { continue };
                let h = if let Some(original) = original {
                    // The source was unwrapped, so this copies only its attrs.
                    self.doc.deep_clone(original)
                } else {
                    let name = self.w("hyperlink");
                    let h = self.doc.append_element(parent,&name);
                    self.doc.detach(h);
                    h
                };
                self.doc.insert_before(first, h);
                if original.is_none() { match &link {
                    Link::Url(url) => {
                        let Some(rid) = self.link_rels.get(url) else { return Err(unsupported("リンク")) };
                        let r = lookup_rel_prefix(self.doc, parent).unwrap_or_else(|| "r".into());
                        self.doc.set_attr(h, &format!("{r}:id"), rid);
                    }
                    Link::Anchor(a) => self.doc.set_attr(h, "w:anchor", a),
                }
                self.doc.set_attr(h, "w:history", "1"); }
                for n in nodes {
                    if self.doc.parent(n) == Some(parent) {
                        let end = self.doc.children(h).len();
                        self.doc.insert(h, end, n);
                    }
                }
            }
        }
        if revisions_changed {
            // The scopes that changed inside but are still there (K0333): their runs are in the paragraph's order where the scope was taken apart, and each
            // row of them goes back into the scope's element, the first with its id and the ones new text cut off with one of their own.
            let mut scope_of: HashMap<NodeId, NodeId> = HashMap::new();
            // First the deletions inside insertions (K0345): new ones, a row of one deletion in one element.
            let mut open: Option<(Revision, Option<NodeId>, NodeId)> = None;
            let mut nested: HashSet<NodeId> = HashSet::new();
            for (s_index, (_, list)) in segments.iter().enumerate() {
                let j = list[0];
                let exact = original_revision_at[j].is_some_and(|h| original_revisions[&h].2);
                let Some(deletion) = nested_change(new_atoms[j].4).filter(|_| !exact && inner_at[j].is_none()) else { open = None; continue };
                let nodes = segment_nodes.get(&s_index).cloned().unwrap_or_default();
                let Some(&first) = nodes.first() else { continue };
                let element = match &open {
                    Some((d, h, element)) if *d == deletion && *h == original_revision_at[j] && self.beside(*element, first) => *element,
                    _ => {
                        let Some(element) = self.change_before(first, &deletion) else { continue };
                        segment_nodes.insert(s_index, vec![element]);
                        open = Some((deletion, original_revision_at[j], element));
                        element
                    }
                };
                if segment_nodes.get(&s_index) != Some(&vec![element]) { segment_nodes.insert(s_index, Vec::new()); }
                for n in nodes {
                    self.doc.detach(n);
                    let end = self.doc.children(element).len();
                    self.doc.insert(element, end, n);
                    nested.insert(n);
                }
                used.extend(self.doc.descendants(element));
            }
            for (run, deletion) in code_deleted {
                self.field_code_in(run, true);
                let Some(element) = self.change_before(run, &deletion) else { continue };
                self.doc.detach(run);
                self.doc.insert(element, 0, run);
                nested.insert(run);
                used.extend(self.doc.descendants(element));
                for runs in unseen_kept.values_mut() {
                    for n in runs.iter_mut().filter(|n| **n == run) { *n = element; }
                }
            }
            for (s_index, (_, list)) in segments.iter().enumerate() {
                if let Some(h) = original_revision_at[list[0]].filter(|h| !original_revisions[h].2) {
                    scope_of.extend(segment_nodes.get(&s_index).into_iter().flatten().map(|&n| (n, h)));
                }
            }
            for (h, runs) in &unseen_kept {
                scope_of.extend(runs.iter().map(|&n| (n, *h)));
            }
            // Then those that were there, each in its own element.
            let mut nest_of: HashMap<NodeId, NodeId> = HashMap::new();
            for (s_index, (_, list)) in segments.iter().enumerate() {
                if let Some(n) = inner_at[list[0]] {
                    nest_of.extend(segment_nodes.get(&s_index).into_iter().flatten().filter(|n| scope_of.contains_key(n)).map(|&node| (node, n)));
                }
            }
            nest_of.extend(nested_unseen.iter().filter(|(n, _)| scope_of.contains_key(n)).map(|(&e, &n)| (e, n)));
            let written: HashSet<NodeId> = segment_nodes.values().flatten().copied().collect();
            for (_, children, exact) in original_revisions.values() {
                for &c in children {
                    if !exact && !scope_of.contains_key(&c) && !holders.contains_key(&c) && !written.contains(&c) && !nested.contains(&c) { self.doc.detach(c); }
                }
            }
            let nest_elements: HashMap<NodeId, NodeId> = nest_parent.keys().map(|&n| (n, self.doc.deep_clone(n))).collect();
            for node in nest_of.keys() {
                scope_of.remove(node);
                holders.remove(node);
            }
            let in_nest: HashSet<NodeId> = nested_holders.keys().copied().collect();
            for (e, n) in self.into_scopes(nest_of, &mut nested_holders, &nest_elements, &mut used) {
                scope_of.insert(e, nest_parent[&n]);
            }
            holders.retain(|e, _| !in_nest.contains(e) || nested_holders.contains_key(e));
            let elements: HashMap<NodeId, NodeId> = original_revisions.iter().map(|(&h, (copy, _, _))| (h, *copy)).collect();
            self.into_scopes(scope_of, &mut holders, &elements, &mut used);
            for run in unseen_dropped { self.doc.detach(run); }
            for e in emptied {
                // (Not where new text went into it.)
                if !self.doc.descendants(e).iter().any(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "r") { self.doc.detach(e); }
            }
            for (run, revision) in unseen_changed {
                if self.doc.parent(run).is_none() { continue; }
                let tag = match revision.as_ref().map(|r| &r.kind) {
                    Some(RevisionKind::Insert) => Some("ins"),
                    Some(RevisionKind::Delete) => Some("del"),
                    Some(RevisionKind::MoveTo) => Some("moveTo"),
                    Some(RevisionKind::MoveFrom) => Some("moveFrom"),
                    _ => None,
                };
                self.field_code_in(run, tag == Some("del"));
                if let (Some(tag), Some(revision)) = (tag, revision) {
                    let name = self.w(tag);
                    let element = self.doc.append_element(p, &name);
                    self.doc.detach(element);
                    self.doc.insert_before(run, element);
                    let id = self.next_revision_id();
                    self.doc.set_attr(element, "w:id", &id.to_string());
                    self.doc.set_attr(element, "w:author", &revision.author);
                    self.doc.set_attr(element, "w:date", &revision.date);
                    self.doc.detach(run);
                    self.doc.insert(element, 0, run);
                    used.insert(element);
                }
                used.extend(self.doc.descendants(run));
            }
            // Consecutive runs of one insertion or deletion (by one author,
            // at one time) go into one `w:ins` or `w:del`.
            let mut groups: Vec<(Option<Revision>, Option<NodeId>, Vec<NodeId>)> = Vec::new();
            for (s_index, (_, list)) in segments.iter().enumerate() {
                let revision = scope_change(new_atoms[list[0]].4);
                let nodes = segment_nodes.get(&s_index).cloned().unwrap_or_default();
                match groups.last_mut() {
                    Some((g, original, ns)) if revision.is_some() && *g == revision && *original == original_revision_at[list[0]] && ns.last().and_then(|&n| self.doc.parent(n)) == nodes.first().and_then(|&n| self.doc.parent(n)) => ns.extend(nodes),
                    _ => groups.push((revision, original_revision_at[list[0]], nodes)),
                }
            }
            let mut restored: HashSet<NodeId> = HashSet::new();
            for (revision, original, nodes) in groups {
                let (Some(revision), Some(&first)) = (revision, nodes.first()) else { continue };
                if let Some(original) = original {
                    // One that did not change: its element as it was. (The others are back already, above.)
                    let (template, children, exact) = &original_revisions[&original];
                    // (Its positions may be in more than one group: some in a link, in a control.)
                    if *exact && restored.insert(original) {
                        // Beside its own first child: its first position may be deeper, in a content control.
                        let place = children.iter().copied().find(|&c| self.doc.parent(c).is_some() && self.doc.is_element(c)).unwrap_or(first);
                        self.doc.insert_before(place, *template);
                        for &node in nodes.iter().chain(children) { self.doc.detach(node); }
                        used.extend(self.doc.descendants(*template));
                    }
                    continue;
                }
                let Some(parent) = self.doc.parent(first) else { continue };
                let tag = match revision.kind {
                    RevisionKind::Insert => "ins",
                    RevisionKind::Delete => "del",
                    RevisionKind::MoveTo => "moveTo",
                    RevisionKind::MoveFrom => "moveFrom",
                    _ => "ins",
                };
                let name = self.w(tag);
                let w = self.doc.append_element(parent, &name);
                self.doc.detach(w);
                self.doc.insert_before(first, w);
                let id = self.next_revision_id();
                self.doc.set_attr(w, "w:id", &id.to_string());
                self.doc.set_attr(w, "w:author", &revision.author);
                self.doc.set_attr(w, "w:date", &revision.date);
                for n in nodes {
                    if self.doc.parent(n) == Some(parent) {
                        let end = self.doc.children(w).len();
                        self.doc.insert(w, end, n);
                    }
                }
            }
        }
        Ok(used)
    }

    /// The runs of `scope_of` (the scope each is of) put into their scopes' own elements, where they are: the first of a scope with the element
    /// of `elements`, a further one, that new text cut off, with an id of its own. An element that holds only what is a scope's goes into the scope
    /// whole (`holders`); one with new text of its own in it has the scope's element inside it. The elements made, and the scope of each.
    fn into_scopes(&mut self, mut scope_of: HashMap<NodeId, NodeId>, holders: &mut HashMap<NodeId, NodeId>, elements: &HashMap<NodeId, NodeId>, used: &mut HashSet<NodeId>) -> Vec<(NodeId, NodeId)> {
        loop {
            let whole: Vec<(NodeId, NodeId)> = holders.iter().map(|(&e, &h)| (e, h)).filter(|&(e, h)| {
                let mut content = self.doc.elements(e).filter(|&c| !self.doc.local_name(c).ends_with("Pr")).peekable();
                self.doc.parent(e).is_some() && content.peek().is_some() && content.all(|c| scope_of.get(&c) == Some(&h))
            }).collect();
            if whole.is_empty() { break; }
            for (e, h) in whole {
                holders.remove(&e);
                for c in self.doc.elements(e).collect::<Vec<_>>() { scope_of.remove(&c); }
                scope_of.insert(e, h);
            }
        }
        let mut parents: Vec<NodeId> = Vec::new();
        for &n in scope_of.keys() {
            if let Some(parent) = self.doc.parent(n) && !parents.contains(&parent) { parents.push(parent); }
        }
        // In the document's order, so that the ids do not depend on the map's.
        parents.sort_by_key(|&n| self.doc.element_path(n));
        let mut begun: HashSet<NodeId> = HashSet::new();
        let mut made = Vec::new();
        for parent in parents {
            let mut open: Option<(NodeId, NodeId)> = None;
            for n in self.doc.children(parent).to_vec() {
                if !self.doc.is_element(n) { continue; }
                let Some(&h) = scope_of.get(&n) else { open = None; continue };
                let element = match open {
                    Some((scope, element)) if scope == h => element,
                    _ => {
                        let first = begun.insert(h);
                        let element = if first { elements[&h] } else { self.doc.deep_clone(h) };
                        for r in self.doc.elements(element).collect::<Vec<_>>() { self.doc.detach(r); }
                        self.doc.insert_before(n, element);
                        if !first {
                            let id = self.next_revision_id();
                            let name = word_attr_name(self.doc, element, "id").unwrap_or("w:id").to_string();
                            self.doc.set_attr(element, &name, &id.to_string());
                        }
                        open = Some((h, element));
                        made.push((element, h));
                        element
                    }
                };
                self.doc.detach(n);
                let end = self.doc.children(element).len();
                self.doc.insert(element, end, n);
                used.extend(self.doc.descendants(element));
            }
        }
        made
    }

    /// The formatting changes in `n`, a run made as a copy of another, each with an id of its own.
    fn own_change_ids(&mut self, n: NodeId) {
        for c in self.doc.descendants(n) {
            if self.doc.is_element(c) && self.doc.local_name(c) == "rPrChange" {
                let id = self.next_revision_id();
                let name = word_attr_name(self.doc, c, "id").unwrap_or("w:id").to_string();
                self.doc.set_attr(c, &name, &id.to_string());
            }
        }
    }

    /// Whether `n` is the element right after `before`.
    fn beside(&self, before: NodeId, n: NodeId) -> bool {
        let Some(parent) = self.doc.parent(n).filter(|&q| self.doc.parent(before) == Some(q)) else { return false };
        let row: Vec<NodeId> = self.doc.elements(parent).collect();
        row.windows(2).any(|w| w == [before, n])
    }

    /// A new, empty element of the tracked change before `n`.
    fn change_before(&mut self, n: NodeId, change: &Revision) -> Option<NodeId> {
        let parent = self.doc.parent(n)?;
        let name = self.w(match change.kind {
            RevisionKind::Delete => "del",
            RevisionKind::MoveFrom => "moveFrom",
            RevisionKind::MoveTo => "moveTo",
            _ => "ins",
        });
        let element = self.doc.append_element(parent, &name);
        self.doc.detach(element);
        self.doc.insert_before(n, element);
        let id = self.next_revision_id();
        self.doc.set_attr(element, "w:id", &id.to_string());
        self.doc.set_attr(element, "w:author", &change.author);
        self.doc.set_attr(element, "w:date", &change.date);
        Some(element)
    }

    /// The code of a field in `n` (a run, or what holds runs) as it is in a deletion (`w:delInstrText`), or outside one.
    fn field_code_in(&mut self, n: NodeId, deleted: bool) {
        let (from, to) = if deleted { ("instrText", "delInstrText") } else { ("delInstrText", "instrText") };
        for c in self.doc.descendants(n) {
            if self.doc.is_element(c) && self.doc.local_name(c) == from {
                let name = self.w(to);
                self.doc.rename(c, &name);
            }
        }
    }

    /// The elements of a field, a control or another one of a position's own, as they are in a deletion or outside one. A simple field cannot be in
    /// a deletion (`w:del` holds runs): it becomes the runs it stands for, as Word writes it.
    fn field_deleted(&mut self, elements: &[NodeId], deleted: bool) -> Vec<NodeId> {
        let mut out = Vec::new();
        for &e in elements {
            if self.doc.local_name(e) != "fldSimple" || !deleted {
                out.push(e);
                continue;
            }
            let Some(parent) = self.doc.parent(e) else { continue };
            let code = word_attr_name(self.doc, e, "instr").and_then(|name| self.doc.attr(e, name)).unwrap_or("").to_string();
            let locked = self.doc.attr_local(e, "fldLock").map(str::to_string);
            let results: Vec<NodeId> = self.doc.elements(e).collect();
            let rpr = results.iter().copied().find(|&r| self.doc.local_name(r) == "r").and_then(|r| self.doc.child(r, "rPr"));
            let mut part = |this: &mut Self, name: &str, kind: Option<&str>| {
                let tag = this.w("r");
                let run = this.doc.append_element(parent, &tag);
                this.doc.detach(run);
                if let Some(rpr) = rpr {
                    let copy = this.doc.deep_clone(rpr);
                    this.doc.insert(run, 0, copy);
                }
                let tag = this.w(name);
                let c = this.doc.append_element(run, &tag);
                match kind {
                    Some(kind) => {
                        this.doc.set_attr(c, "w:fldCharType", kind);
                        if let Some(locked) = locked.as_deref().filter(|_| kind == "begin") { this.doc.set_attr(c, "w:fldLock", locked); }
                    }
                    None => {
                        this.doc.set_attr(c, "xml:space", "preserve");
                        this.doc.set_text(c, &code);
                    }
                }
                this.doc.insert_before(e, run);
                out.push(run);
            };
            part(self, "fldChar", Some("begin"));
            part(self, "delInstrText", None);
            part(self, "fldChar", Some("separate"));
            for r in results {
                self.doc.detach(r);
                self.doc.insert_before(e, r);
                out.push(r);
            }
            let tag = self.w("r");
            let run = self.doc.append_element(parent, &tag);
            self.doc.detach(run);
            let tag = self.w("fldChar");
            let c = self.doc.append_element(run, &tag);
            self.doc.set_attr(c, "w:fldCharType", "end");
            self.doc.insert_before(e, run);
            out.push(run);
            self.doc.detach(e);
        }
        for &e in &out {
            self.field_code_in(e, deleted);
            let (from, to) = if deleted { ("t", "delText") } else { ("delText", "t") };
            for c in self.doc.descendants(e) {
                if self.doc.is_element(c) && self.doc.local_name(c) == from && self.doc.namespace(c) == Some(W_NS) {
                    let name = self.w(to);
                    self.doc.rename(c, &name);
                }
            }
        }
        out
    }

    /// The runs that hold a field's characters or code without a position, where the field's whole result became deleted: the deletion they go into
    /// with it, as in Word. (A field with no position of its own goes with the text on both sides.)
    fn code_deletions(&self, p: NodeId, run_of: &[Option<NodeId>], field_elements: &[Vec<NodeId>], kept: &[Option<usize>], old_atoms: &[Atom], new_atoms: &[Atom]) -> Vec<(NodeId, Revision)> {
        let mut new_of: Vec<Option<usize>> = vec![None; old_atoms.len()];
        for (j, k) in kept.iter().enumerate() {
            if let Some(i) = k { new_of[*i] = Some(j); }
        }
        // What the text of an old position is deleted by now, when it was not (or not by that).
        let deleted = |i: usize| new_of[i].and_then(|j| deletion_of(new_atoms[j].4)).filter(|d| deletion_of(old_atoms[i].4).as_ref() != Some(d));
        let owned: HashSet<NodeId> = field_elements.iter().flatten().flat_map(|&e| self.doc.descendants(e)).collect();
        let runs: Vec<NodeId> = self.doc.descendants(p).into_iter().filter(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "r" && self.doc.namespace(n) == Some(W_NS) && !owned.contains(&n)).collect();
        // (The run each position is in, in the paragraph's order; the positions come in it too.)
        let place: HashMap<NodeId, usize> = runs.iter().enumerate().map(|(at, &r)| (r, at)).collect();
        let positions: Vec<(usize, usize)> = run_of.iter().enumerate().filter_map(|(i, r)| Some((*place.get(&(*r)?)?, i))).collect();
        let mut out = Vec::new();
        let (mut depth, mut start) = (0usize, 0usize);
        for (at, &run) in runs.iter().enumerate() {
            for c in self.doc.elements(run) {
                if self.doc.local_name(c) != "fldChar" { continue; }
                match self.doc.attr_local(c, "fldCharType") {
                    Some("begin") => {
                        if depth == 0 { start = at; }
                        depth += 1;
                    }
                    Some("end") if depth > 0 => {
                        depth -= 1;
                        if depth > 0 { continue; }
                        let inside: Vec<usize> = positions.iter().filter(|(q, _)| *q > start && *q < at).map(|(_, i)| *i).collect();
                        let judged = if inside.is_empty() {
                            [positions.iter().rfind(|(q, _)| *q <= start), positions.iter().find(|(q, _)| *q >= at)].into_iter().flatten().map(|(_, i)| *i).collect()
                        } else {
                            inside
                        };
                        let Some(d) = judged.first().and_then(|&i| deleted(i)) else { continue };
                        if !judged.iter().all(|&i| deleted(i).as_ref() == Some(&d)) { continue; }
                        // (A run that holds a position too is written again with it.)
                        out.extend(runs[start..=at].iter().filter(|&&r| !positions.iter().any(|(q, _)| runs[*q] == r)).map(|&r| (r, d.clone())));
                    }
                    _ => {}
                }
            }
        }
        out
    }

    /// An id for a new tracked change: after the largest in the part.
    fn next_revision_id(&self) -> u64 {
        [ &*self.doc, self.pristine ].into_iter()
            .flat_map(|doc| {
                doc.descendants(doc.root_element().unwrap_or(XmlDocument::ROOT)).into_iter()
                    .filter(|&n| doc.is_element(n) && doc.namespace(n) == Some(W_NS) && matches!(doc.local_name(n), "ins" | "del" | "rPrChange" | "pPrChange" | "moveFrom" | "moveTo" | "sectPrChange" | "tblPrChange" | "tblGridChange" | "tblPrExChange" | "trPrChange" | "tcPrChange" | "cellIns" | "cellDel" | "cellMerge" | "numberingChange"))
                    .filter_map(|n| word_attr_name(doc, n, "id").and_then(|name| doc.attr(n, name)).and_then(|v| v.parse::<u64>().ok()))
                    .collect::<Vec<_>>()
            })
            .max()
            .map_or(1, |m| m + 1)
    }

    /// A run's formatting change (`w:rPrChange`, with the formatting before)
    /// as its revision says, or none.
    fn revision_format(&mut self, run: NodeId, revision: &Option<Revision>) {
        let existing = self.doc.child(run, "rPr").and_then(|rpr| self.doc.child(rpr, "rPrChange"));
        match revision.as_ref().and_then(|r| r.formatting()) {
            Some(Revision { kind: RevisionKind::Format(old), author, date, .. }) => {
                if let Some(e) = existing {
                    self.doc.detach(e);
                }
                let rpr = match self.doc.child(run, "rPr") {
                    Some(r) => r,
                    None => {
                        let name = self.w("rPr");
                        self.doc.insert_element(run, 0, &name)
                    }
                };
                // The formatting before, written as a run's would be.
                let temp_name = self.w("r");
                let temp = self.doc.append_element(rpr, &temp_name);
                self.run_props(temp, &RunFormat::default(), &None, old, &None, false);
                let change = self.doc.append_element(rpr, &self.w("rPrChange"));
                let id = self.next_revision_id();
                self.doc.set_attr(change, "w:id", &id.to_string());
                self.doc.set_attr(change, "w:author", author);
                self.doc.set_attr(change, "w:date", date);
                let inner = match self.doc.child(temp, "rPr") {
                    Some(r) => r,
                    None => {
                        let name = self.w("rPr");
                        self.doc.append_element(temp, &name)
                    }
                };
                self.doc.detach(inner);
                let end = self.doc.children(change).len();
                self.doc.insert(change, end, inner);
                self.doc.detach(temp);
            }
            _ => {
                if let Some(e) = existing {
                    self.doc.detach(e);
                }
            }
        }
    }

    /// Fill `moved_controls` for the paragraph of `new_atoms`: a control that left its paragraph for this one is the same control, with its number, its binding and all that the model does not have.
    fn find_moved_controls(&mut self, kept: &[Option<usize>], new_atoms: &[Atom<'_>]) {
        self.moved_controls.clear();
        for j in (0..new_atoms.len()).filter(|&j| kept[j].is_none()) {
            let key = &new_atoms[j].0;
            let Some(info) = control_of(key) else { continue };
            let (map, part, old_blocks, new_blocks) = (self.map, self.part, self.old_blocks, self.new_blocks);
            let gone = self.gone_controls.get_or_insert_with(|| {
                let mut gone = Vec::new();
                for (id, block) in old_blocks {
                    let Block::Paragraph(old) = block else { continue };
                    if !old.runs.iter().any(|r| r.is_content_control()) || map.paragraphs.get(id).is_none_or(|s| s.part != part) {
                        continue;
                    }
                    let mut still: Vec<AtomKey> = match new_blocks.get(id) {
                        Some(Block::Paragraph(new)) => atoms(new).into_iter().map(|a| a.0).filter(|k| control_of(k).is_some()).collect(),
                        _ => Vec::new(),
                    };
                    for (i, (key, ..)) in atoms(old).into_iter().enumerate().filter(|(_, a)| control_of(&a.0).is_some()) {
                        match still.iter().position(|k| *k == key) {
                            Some(at) => {
                                still.remove(at);
                            }
                            None => gone.push((key, *id, i)),
                        }
                    }
                }
                gone.sort_by_key(|(_, id, i)| (*id, *i));
                gone
            });
            let same = gone.iter().position(|(k, ..)| k == key);
            // (Its words changed too: known by its title, its tag, its binding.)
            let same = same.or_else(|| gone.iter().position(|(k, ..)| info.is_some() && std::mem::discriminant(k) == std::mem::discriminant(key) && control_of(k) == Some(info)));
            let Some((_, para, index)) = same.map(|at| gone.remove(at)) else { continue };
            let Some(source) = map.paragraphs.get(&para) else { continue };
            let Some(AtomSource::Field { nodes }) = source.atoms.get(index) else { continue };
            let pristine = self.pristine;
            let element = pristine.by_path(&source.path).zip(nodes.first()).and_then(|(p, path)| path.iter().try_fold(p, |at, &i| pristine.elements(at).nth(i as usize)));
            if let Some(element) = element {
                let copy = self.doc.import(pristine, element);
                self.moved_controls.insert(j, copy);
            }
        }
    }

    /// The control of the file which the one at `j` is another state of (checked, another item chosen, another text): the first that stands nowhere now, the second for the
    /// second... One that is still there is not borrowed: a new control beside it would have its format, its list and its number.
    fn other_self(&self, j: usize, kept: &[Option<usize>], node_of: &[Option<NodeId>], new_atoms: &[Atom<'_>], fits: impl Fn(NodeId) -> bool) -> Option<NodeId> {
        let kind = std::mem::discriminant(&new_atoms[j].0);
        let rank = new_atoms[..j].iter().zip(kept).filter(|(a, k)| k.is_none() && std::mem::discriminant(&a.0) == kind).count();
        node_of.iter().enumerate().filter(|(i, _)| !kept.contains(&Some(*i))).filter_map(|(_, n)| *n).filter(|&n| fits(n)).nth(rank).or_else(|| self.moved_controls.get(&j).copied().filter(|&n| fits(n)))
    }

    /// Fill `run` with the positions `list` of the new paragraph. Returns
    /// further runs made after it (a new field's).
    fn content(&mut self, first_run: NodeId, list: &[usize], kept: &[Option<usize>], node_of: &[Option<NodeId>], new_atoms: &[Atom<'_>], para: &FlowParagraph) -> Result<Vec<NodeId>, Error> {
        let mut text = String::new();
        let mut extra = Vec::new();
        // The run content goes into: the host, then after a new field a
        // copy of it (so that what follows the field comes after it).
        let mut run = first_run;
        // Deleted text (a tracked deletion) is `w:delText`.
        let deleted = list.first().is_some_and(|&j| matches!(new_atoms[j].4, Some(Revision { kind: RevisionKind::Delete, .. })));
        let flush = |w: &mut Self, run: NodeId, text: &mut String| {
            if !text.is_empty() {
                let t = w.doc.append_element(run, &w.w(if deleted { "delText" } else { "t" }));
                if needs_space_preserve(text) {
                    w.doc.set_attr(t, "xml:space", "preserve");
                }
                w.doc.set_text(t, text);
                text.clear();
            }
        };
        for &j in list {
            let original = kept[j].and_then(|i| node_of[i]);
            match &new_atoms[j].0 {
                // The model's mark of an optional hyphen is the `w:softHyphen` element in the file, never a character of `w:t`.
                AtomKey::Char(ibis_doc_model::OPTIONAL_HYPHEN) => {
                    flush(self, run, &mut text);
                    self.doc.append_element(run, &self.w("softHyphen"));
                }
                // A symbol or a hyphen that does not break kept: its own element, not the character it is shown as (K0333).
                AtomKey::Char(_) if original.is_some_and(|n| match self.doc.local_name(n) {
                    "noBreakHyphen" => true,
                    // (Not when it was given another typeface: the element names its own.)
                    "sym" => self.doc.attr_local(n, "font").is_none_or(|f| new_atoms[j].1.font.as_deref().is_none_or(|new| new == f.trim())),
                    _ => false,
                }) => {
                    flush(self, run, &mut text);
                    if let Some(n) = original {
                        let c = self.doc.deep_clone(n);
                        let end = self.doc.children(run).len();
                        self.doc.insert(run, end, c);
                    }
                }
                AtomKey::Char(c) => text.push(*c),
                AtomKey::Tab => {
                    flush(self, run, &mut text);
                    self.doc.append_element(run, &self.w("tab"));
                }
                AtomKey::PositionalTab(align, relative_to_margin, leader) => {
                    flush(self, run, &mut text);
                    match original.filter(|&n| self.doc.local_name(n) == "ptab") {
                        Some(n) => {
                            let c = self.doc.deep_clone(n);
                            let end = self.doc.children(run).len();
                            self.doc.insert(run, end, c);
                        }
                        None => {
                            let ptab = self.doc.append_element(run, &self.w("ptab"));
                            self.doc.set_attr(ptab, "w:alignment", match align {
                                ibis_doc_model::TabAlign::Right => "right",
                                ibis_doc_model::TabAlign::Center => "center",
                                _ => "left",
                            });
                            self.doc.set_attr(ptab, "w:relativeTo", if *relative_to_margin { "margin" } else { "indent" });
                            self.doc.set_attr(ptab, "w:leader", if *leader { "dot" } else { "none" });
                        }
                    }
                }
                AtomKey::LineBreak(clear) => {
                    flush(self, run, &mut text);
                    match original.filter(|&n| matches!(self.doc.local_name(n), "br" | "cr")) {
                        Some(n) => {
                            let c = self.doc.deep_clone(n);
                            let end = self.doc.children(run).len();
                            self.doc.insert(run, end, c);
                        }
                        None => {
                            let br = self.doc.append_element(run, &self.w("br"));
                            if let Some(val) = clear.to_xml() {
                                self.doc.set_attr(br, "w:type", "textWrapping");
                                self.doc.set_attr(br, "w:clear", val);
                            }
                        }
                    }
                }
                AtomKey::PageBreak | AtomKey::ColumnBreak => {
                    flush(self, run, &mut text);
                    match original.filter(|&n| matches!(self.doc.local_name(n), "br" | "cr")) {
                        Some(n) => {
                            let c = self.doc.deep_clone(n);
                            let end = self.doc.children(run).len();
                            self.doc.insert(run, end, c);
                        }
                        None => {
                            let br = self.doc.append_element(run, &self.w("br"));
                            if new_atoms[j].0 == AtomKey::PageBreak {
                                self.doc.set_attr(br, "w:type", "page");
                            } else if new_atoms[j].0 == AtomKey::ColumnBreak {
                                self.doc.set_attr(br, "w:type", "column");
                            }
                        }
                    }
                }
                AtomKey::Ruby(base, ruby, size, raise, align, font) => {
                    flush(self, run, &mut text);
                    let node = match original.filter(|&n| self.doc.local_name(n) == "ruby") {
                        Some(n) => self.doc.deep_clone(n),
                        None => {
                            // A new ルビ: its base in the run's formatting.
                            let e = self.doc.append_element(run, &self.w("ruby"));
                            self.doc.detach(e);
                            let pr = self.doc.append_element(e, &self.w("rubyPr"));
                            let half = |v: u32| ((v + 25) / 50).to_string();
                            // The base's size (w:hpsBaseText, which Word needs).
                            let base_size = new_atoms[j].1.size.unwrap_or(raise + 100);
                            for (name, value) in [("rubyAlign", align.name().to_string()), ("hps", half(*size)), ("hpsRaise", half(*raise)), ("hpsBaseText", half(base_size)), ("lid", "ja-JP".to_string())] {
                                let v = self.doc.append_element(pr, &self.w(name));
                                self.doc.set_attr(v, "w:val", &value);
                            }
                            let rpr = self.doc.child(run, "rPr");
                            for (part, content, small) in [("rt", ruby, true), ("rubyBase", base, false)] {
                                let holder = self.doc.append_element(e, &self.w(part));
                                let r = self.doc.append_element(holder, &self.w("r"));
                                if let Some(rpr) = rpr {
                                    let copy = self.doc.deep_clone(rpr);
                                    self.doc.insert(r, 0, copy);
                                }
                                if small {
                                    let props = match self.doc.child(r, "rPr") {
                                        Some(p) => p,
                                        None => {
                                            let p = self.doc.append_element(r, &self.w("rPr"));
                                            p
                                        }
                                    };
                                    let o = RPR_ORDER;
                                    self.val(props, "sz", Some(&half(*size)), o);
                                    // The ruby's own typefaces (GitHub issue #380), as Word writes the font of its ルビ dialog (`RubyFonts`).
                                    if let Some(font) = font {
                                        let fonts = self.ensure(props, "rFonts", o);
                                        for (name, attrs) in [(&font.latin, ["w:ascii", "w:hAnsi"].as_slice()), (&font.east_asian, ["w:eastAsia"].as_slice())] {
                                            let Some(name) = name else { continue };
                                            for attr in attrs {
                                                self.doc.set_attr(fonts, attr, name);
                                                self.doc.remove_attr(fonts, &format!("{attr}Theme"));
                                            }
                                        }
                                    }
                                }
                                let t = self.doc.append_element(r, &self.w(if deleted { "delText" } else { "t" }));
                                self.doc.set_text(t, content);
                            }
                            e
                        }
                    };
                    // A ruby is in a run of its own with the base's formatting, as Word writes it (GitHub issue #380 T58: Word reads `w:hpsBaseText` again
                    // from that run's size when it saves; a `w:ruby` straight in the paragraph is not one OOXML has).
                    let holder = self.doc.deep_clone(first_run);
                    for child in self.doc.children(holder).to_vec() {
                        if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                            self.doc.detach(child);
                        }
                    }
                    if let Some(base) = self.doc.child(node, "rubyPr").and_then(|pr| self.doc.child(pr, "hpsBaseText")).and_then(|e| self.doc.attr_local(e, "val")).map(str::to_string) {
                        let props = self.ensure(holder, "rPr", &[]);
                        self.val(props, "sz", Some(&base), RPR_ORDER);
                    }
                    let end = self.doc.children(holder).len();
                    self.doc.insert(holder, end, node);
                    extra.push(holder);
                    let next = self.doc.deep_clone(first_run);
                    for child in self.doc.children(next).to_vec() {
                        if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                            self.doc.detach(child);
                        }
                    }
                    extra.push(next);
                    run = next;
                }
                AtomKey::CheckBox(checked, checked_char, unchecked_char, control) => {
                    flush(self, run, &mut text);
                    let char_to_show = if *checked { *checked_char } else { *unchecked_char };
                    let root = self.doc.root_element().unwrap_or(XmlDocument::ROOT);
                    if self.doc.lookup_prefix(root, W14_NS).is_none() {
                        self.doc.set_attr(root, "xmlns:w14", W14_NS);
                    }
                    let w14 = self.doc.lookup_prefix(root, W14_NS).unwrap_or_else(|| "w14".into());

                    let candidate = original.filter(|&n| {
                        self.doc.local_name(n) == "sdt" && self.doc.child(n, "sdtPr").and_then(|pr| self.doc.child(pr, "checkbox")).is_some()
                    }).or_else(|| {
                        self.other_self(j, kept, node_of, new_atoms, |n| {
                            self.doc.local_name(n) == "sdt" && self.doc.child(n, "sdtPr").and_then(|pr| self.doc.child(pr, "checkbox")).is_some()
                        })
                    });

                    let node = match candidate {
                        Some(n) => {
                            let sdt = self.doc.deep_clone(n);
                            if let Some(pr) = self.doc.child(sdt, "sdtPr") {
                                if let Some(cb) = self.doc.child(pr, "checkbox") {
                                    let checked_el = match self.doc.child(cb, "checked") {
                                        Some(c) => c,
                                        None => self.doc.append_element(cb, &format!("{w14}:checked")),
                                    };
                                    self.doc.set_attr(checked_el, &format!("{w14}:val"), if *checked { "1" } else { "0" });
                                }
                            }
                            if let Some(content) = self.doc.child(sdt, "sdtContent") {
                                for r in self.doc.children_named(content, "r").collect::<Vec<_>>() {
                                    if let Some(t) = self.doc.child(r, "t") {
                                        self.doc.set_text(t, &char_to_show.to_string());
                                    }
                                }
                            }
                            sdt
                        }
                        None => {
                            let sdt = self.doc.append_element(first_run, &self.w("sdt"));
                            self.doc.detach(sdt);
                            let pr = self.doc.append_element(sdt, &self.w("sdtPr"));
                            let id = self.doc.append_element(pr, &self.w("id"));
                            let next_id = (new_atoms.len() as u64) * 1000 + (j as u64) + 100000;
                            self.doc.set_attr(id, "w:val", &next_id.to_string());
                            let cb = self.doc.append_element(pr, &format!("{w14}:checkbox"));
                            let chk = self.doc.append_element(cb, &format!("{w14}:checked"));
                            self.doc.set_attr(chk, &format!("{w14}:val"), if *checked { "1" } else { "0" });
                            let cs = self.doc.append_element(cb, &format!("{w14}:checkedState"));
                            self.doc.set_attr(cs, &format!("{w14}:val"), &format!("{:04X}", *checked_char as u32));
                            self.doc.set_attr(cs, &format!("{w14}:font"), "MS Gothic");
                            let ucs = self.doc.append_element(cb, &format!("{w14}:uncheckedState"));
                            self.doc.set_attr(ucs, &format!("{w14}:val"), &format!("{:04X}", *unchecked_char as u32));
                            self.doc.set_attr(ucs, &format!("{w14}:font"), "MS Gothic");

                            let content = self.doc.append_element(sdt, &self.w("sdtContent"));
                            let r = self.doc.append_element(content, &self.w("r"));
                            if let Some(rpr) = self.doc.child(run, "rPr") {
                                let copy = self.doc.deep_clone(rpr);
                                self.doc.insert(r, 0, copy);
                            }
                            let t = self.doc.append_element(r, &self.w("t"));
                            self.doc.set_text(t, &char_to_show.to_string());
                            sdt
                        }
                    };
                    self.apply_control(node, control);
                    extra.push(node);
                    let next = self.doc.deep_clone(first_run);
                    for child in self.doc.children(next).to_vec() {
                        if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                            self.doc.detach(child);
                        }
                    }
                    extra.push(next);
                    run = next;
                }
                AtomKey::DropDownList(items, selected, combo, control) => {
                    flush(self, run, &mut text);
                    let text_to_show = items.get(*selected).map(|(d, _)| d.as_str()).unwrap_or("");
                    let tag_name = if *combo { "comboBox" } else { "dropDownList" };

                    let candidate = original.filter(|&n| {
                        self.doc.local_name(n) == "sdt" && self.doc.child(n, "sdtPr").map(|pr| {
                            self.doc.child(pr, "dropDownList").is_some() || self.doc.child(pr, "comboBox").is_some()
                        }).unwrap_or(false)
                    }).or_else(|| {
                        self.other_self(j, kept, node_of, new_atoms, |n| {
                            self.doc.local_name(n) == "sdt" && self.doc.child(n, "sdtPr").map(|pr| {
                                self.doc.child(pr, "dropDownList").is_some() || self.doc.child(pr, "comboBox").is_some()
                            }).unwrap_or(false)
                        })
                    });

                    let node = match candidate {
                        Some(n) => {
                            let sdt = self.doc.deep_clone(n);
                            if let Some(pr) = self.doc.child(sdt, "sdtPr") {
                                let cur_dd = self.doc.child(pr, "dropDownList");
                                let cur_cb = self.doc.child(pr, "comboBox");
                                if *combo && cur_dd.is_some() {
                                    if let Some(d) = cur_dd {
                                        let items_children = self.doc.children(d).to_vec();
                                        self.doc.detach(d);
                                        let cb = self.doc.append_element(pr, &self.w("comboBox"));
                                        for item in items_children {
                                            let end = self.doc.children(cb).len();
                                            self.doc.insert(cb, end, item);
                                        }
                                    }
                                } else if !*combo && cur_cb.is_some() {
                                    if let Some(c) = cur_cb {
                                        let items_children = self.doc.children(c).to_vec();
                                        self.doc.detach(c);
                                        let dd = self.doc.append_element(pr, &self.w("dropDownList"));
                                        for item in items_children {
                                            let end = self.doc.children(dd).len();
                                            self.doc.insert(dd, end, item);
                                        }
                                    }
                                }
                            }
                            if let Some(content) = self.doc.child(sdt, "sdtContent") {
                                for r in self.doc.children_named(content, "r").collect::<Vec<_>>() {
                                    if let Some(t) = self.doc.child(r, "t") {
                                        self.doc.set_text(t, text_to_show);
                                    }
                                }
                            }
                            sdt
                        }
                        None => {
                            let sdt = self.doc.append_element(first_run, &self.w("sdt"));
                            self.doc.detach(sdt);
                            let pr = self.doc.append_element(sdt, &self.w("sdtPr"));
                            let id = self.doc.append_element(pr, &self.w("id"));
                            let next_id = (new_atoms.len() as u64) * 1000 + (j as u64) + 100000;
                            self.doc.set_attr(id, "w:val", &next_id.to_string());
                            let dd = self.doc.append_element(pr, &self.w(tag_name));
                            for (display, value) in items {
                                let item = self.doc.append_element(dd, &self.w("listItem"));
                                self.doc.set_attr(item, "w:displayText", display);
                                self.doc.set_attr(item, "w:value", value);
                            }

                            let content = self.doc.append_element(sdt, &self.w("sdtContent"));
                            let r = self.doc.append_element(content, &self.w("r"));
                            if let Some(rpr) = self.doc.child(run, "rPr") {
                                let copy = self.doc.deep_clone(rpr);
                                self.doc.insert(r, 0, copy);
                            }
                            let t = self.doc.append_element(r, &self.w("t"));
                            self.doc.set_text(t, text_to_show);
                            sdt
                        }
                    };
                    self.apply_control(node, control);
                    extra.push(node);
                    let next = self.doc.deep_clone(first_run);
                    for child in self.doc.children(next).to_vec() {
                        if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                            self.doc.detach(child);
                        }
                    }
                    extra.push(next);
                    run = next;
                }
                AtomKey::DatePicker(full_date, date_format, text_to_show, control) => {
                    flush(self, run, &mut text);
                    let candidate = original.filter(|&n| {
                        self.doc.local_name(n) == "sdt" && self.doc.child(n, "sdtPr").map(|pr| {
                            self.doc.child(pr, "date").is_some()
                        }).unwrap_or(false)
                    }).or_else(|| {
                        self.other_self(j, kept, node_of, new_atoms, |n| {
                            self.doc.local_name(n) == "sdt" && self.doc.child(n, "sdtPr").map(|pr| {
                                self.doc.child(pr, "date").is_some()
                            }).unwrap_or(false)
                        })
                    });

                    let node = match candidate {
                        Some(n) => {
                            let sdt = self.doc.deep_clone(n);
                            if let Some(pr) = self.doc.child(sdt, "sdtPr") {
                                if let Some(d) = self.doc.child(pr, "date") {
                                    self.doc.set_attr(d, "w:fullDate", full_date);
                                    if let Some(df) = self.doc.child(d, "dateFormat") {
                                        self.doc.set_attr(df, "w:val", date_format);
                                    }
                                }
                            }
                            if let Some(content) = self.doc.child(sdt, "sdtContent") {
                                for r in self.doc.children_named(content, "r").collect::<Vec<_>>() {
                                    if let Some(t) = self.doc.child(r, "t") {
                                        self.doc.set_text(t, text_to_show);
                                    }
                                }
                            }
                            sdt
                        }
                        None => {
                            let sdt = self.doc.append_element(first_run, &self.w("sdt"));
                            self.doc.detach(sdt);
                            let pr = self.doc.append_element(sdt, &self.w("sdtPr"));
                            let id = self.doc.append_element(pr, &self.w("id"));
                            let next_id = (new_atoms.len() as u64) * 1000 + (j as u64) + 100000;
                            self.doc.set_attr(id, "w:val", &next_id.to_string());
                            let date_el = self.doc.append_element(pr, &self.w("date"));
                            self.doc.set_attr(date_el, "w:fullDate", full_date);
                            let df = self.doc.append_element(date_el, &self.w("dateFormat"));
                            self.doc.set_attr(df, "w:val", date_format);
                            let lid = self.doc.append_element(date_el, &self.w("lid"));
                            self.doc.set_attr(lid, "w:val", "ja-JP");
                            let store = self.doc.append_element(date_el, &self.w("storeMappedDataAs"));
                            self.doc.set_attr(store, "w:val", "dateTime");
                            let cal = self.doc.append_element(date_el, &self.w("calendar"));
                            self.doc.set_attr(cal, "w:val", "gregorian");

                            let content = self.doc.append_element(sdt, &self.w("sdtContent"));
                            let r = self.doc.append_element(content, &self.w("r"));
                            if let Some(rpr) = self.doc.child(run, "rPr") {
                                let copy = self.doc.deep_clone(rpr);
                                self.doc.insert(r, 0, copy);
                            }
                            let t = self.doc.append_element(r, &self.w("t"));
                            self.doc.set_text(t, text_to_show);
                            sdt
                        }
                    };
                    self.apply_control(node, control);
                    extra.push(node);
                    let next = self.doc.deep_clone(first_run);
                    for child in self.doc.children(next).to_vec() {
                        if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                            self.doc.detach(child);
                        }
                    }
                    extra.push(next);
                    run = next;
                }
                AtomKey::RichText(text_to_show, showing, control) => {
                    flush(self, run, &mut text);
                    let candidate = original.filter(|&n| {
                        self.doc.local_name(n) == "sdt" && self.doc.child(n, "sdtPr").map(|pr| {
                            self.doc.child(pr, "checkbox").is_none()
                                && self.doc.child(pr, "dropDownList").is_none()
                                && self.doc.child(pr, "comboBox").is_none()
                                && self.doc.child(pr, "date").is_none()
                                && self.doc.child(pr, "text").is_none()
                                && self.doc.child(pr, "group").is_none()
                        }).unwrap_or(false)
                    }).or_else(|| {
                        self.other_self(j, kept, node_of, new_atoms, |n| {
                            self.doc.local_name(n) == "sdt" && self.doc.child(n, "sdtPr").map(|pr| {
                                self.doc.child(pr, "checkbox").is_none()
                                    && self.doc.child(pr, "dropDownList").is_none()
                                    && self.doc.child(pr, "comboBox").is_none()
                                    && self.doc.child(pr, "date").is_none()
                                    && self.doc.child(pr, "text").is_none()
                                    && self.doc.child(pr, "group").is_none()
                            }).unwrap_or(false)
                        })
                    });

                    let node = match candidate {
                        Some(n) => {
                            let sdt = self.doc.deep_clone(n);
                            self.set_control_text(sdt, text_to_show, *showing);
                            sdt
                        }
                        None => {
                            let sdt = self.doc.append_element(first_run, &self.w("sdt"));
                            self.doc.detach(sdt);
                            let pr = self.doc.append_element(sdt, &self.w("sdtPr"));
                            let id = self.doc.append_element(pr, &self.w("id"));
                            let next_id = (new_atoms.len() as u64) * 1000 + (j as u64) + 100000;
                            self.doc.set_attr(id, "w:val", &next_id.to_string());
                            let placeholder = self.doc.append_element(pr, &self.w("placeholder"));
                            let doc_part = self.doc.append_element(placeholder, &self.w("docPart"));
                            self.doc.set_attr(doc_part, "w:val", "DefaultPlaceholder");
                            if *showing {
                                self.doc.append_element(pr, &self.w("showingPlcHdr"));
                            }

                            let content = self.doc.append_element(sdt, &self.w("sdtContent"));
                            let r = self.doc.append_element(content, &self.w("r"));
                            if let Some(rpr) = self.doc.child(run, "rPr") {
                                let copy = self.doc.deep_clone(rpr);
                                self.doc.insert(r, 0, copy);
                            }
                            let t = self.doc.append_element(r, &self.w("t"));
                            self.doc.set_text(t, text_to_show);
                            sdt
                        }
                    };
                    self.apply_control(node, control);
                    extra.push(node);
                    let next = self.doc.deep_clone(first_run);
                    for child in self.doc.children(next).to_vec() {
                        if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                            self.doc.detach(child);
                        }
                    }
                    extra.push(next);
                    run = next;
                }
                AtomKey::PlainText(text_to_show, showing, control) => {
                    flush(self, run, &mut text);
                    let candidate = original.filter(|&n| {
                        self.doc.local_name(n) == "sdt" && self.doc.child(n, "sdtPr").map(|pr| {
                            self.doc.child(pr, "text").is_some()
                        }).unwrap_or(false)
                    }).or_else(|| {
                        self.other_self(j, kept, node_of, new_atoms, |n| {
                            self.doc.local_name(n) == "sdt" && self.doc.child(n, "sdtPr").map(|pr| {
                                self.doc.child(pr, "text").is_some()
                            }).unwrap_or(false)
                        })
                    });

                    let node = match candidate {
                        Some(n) => {
                            let sdt = self.doc.deep_clone(n);
                            self.set_control_text(sdt, text_to_show, *showing);
                            sdt
                        }
                        None => {
                            let sdt = self.doc.append_element(first_run, &self.w("sdt"));
                            self.doc.detach(sdt);
                            let pr = self.doc.append_element(sdt, &self.w("sdtPr"));
                            let id = self.doc.append_element(pr, &self.w("id"));
                            let next_id = (new_atoms.len() as u64) * 1000 + (j as u64) + 100000;
                            self.doc.set_attr(id, "w:val", &next_id.to_string());
                            let placeholder = self.doc.append_element(pr, &self.w("placeholder"));
                            let doc_part = self.doc.append_element(placeholder, &self.w("docPart"));
                            self.doc.set_attr(doc_part, "w:val", "DefaultPlaceholder");
                            if *showing {
                                self.doc.append_element(pr, &self.w("showingPlcHdr"));
                            }
                            let text_el = self.doc.append_element(pr, &self.w("text"));
                            if control.as_ref().is_some_and(|c| c.multi_line) {
                                self.doc.set_attr(text_el, "w:multiLine", "1");
                            }

                            let content = self.doc.append_element(sdt, &self.w("sdtContent"));
                            let r = self.doc.append_element(content, &self.w("r"));
                            if let Some(rpr) = self.doc.child(run, "rPr") {
                                let copy = self.doc.deep_clone(rpr);
                                self.doc.insert(r, 0, copy);
                            }
                            let t = self.doc.append_element(r, &self.w("t"));
                            self.doc.set_text(t, text_to_show);
                            sdt
                        }
                    };
                    self.apply_control(node, control);
                    extra.push(node);
                    let next = self.doc.deep_clone(first_run);
                    for child in self.doc.children(next).to_vec() {
                        if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                            self.doc.detach(child);
                        }
                    }
                    extra.push(next);
                    run = next;
                }
                AtomKey::PictureControl(media, cx, cy, look, showing, control) => {
                    flush(self, run, &mut text);
                    let w14 = self.w14_prefix();
                    let candidate = original.filter(|&n| {
                        self.doc.local_name(n) == "sdt" && self.doc.child(n, "sdtPr").map(|pr| {
                            self.doc.child(pr, "picture").is_some()
                        }).unwrap_or(false)
                    }).or_else(|| {
                        self.other_self(j, kept, node_of, new_atoms, |n| {
                            self.doc.local_name(n) == "sdt" && self.doc.child(n, "sdtPr").map(|pr| {
                                self.doc.child(pr, "picture").is_some()
                            }).unwrap_or(false)
                        })
                    });

                    let node = match candidate {
                        Some(n) => {
                            let sdt = self.doc.deep_clone(n);
                            if let Some(pr) = self.doc.child(sdt, "sdtPr") {
                                if self.doc.child(pr, "picture").is_none() {
                                    self.doc.append_element(pr, &format!("{w14}:picture"));
                                }
                                let existing_plc = self.doc.child(pr, "showingPlcHdr");
                                if *showing {
                                    if existing_plc.is_none() {
                                        self.doc.append_element(pr, &self.w("showingPlcHdr"));
                                    }
                                } else if let Some(plc) = existing_plc {
                                    self.doc.detach(plc);
                                }
                            }
                            let content = self.doc.child(sdt, "sdtContent").unwrap_or_else(|| {
                                self.doc.append_element(sdt, &self.w("sdtContent"))
                            });
                            let existing_drawing = self.doc.descendants(content).into_iter().find(|&d| self.doc.is_element(d) && self.doc.local_name(d) == "drawing");
                            let drawing = if let Some(drawing) = existing_drawing && !self.added.contains_key(media) {
                                drawing
                            } else {
                                if let Some(old_d) = existing_drawing {
                                    self.doc.detach(old_d);
                                }
                                let d = if let Some(rid) = self.added.get(media) {
                                    self.new_picture(rid, *cx, *cy, self.svg_media.contains(media))
                                } else {
                                    self.copied_picture(*media, *cx, *cy, None)?
                                };
                                let r = match self.doc.child(content, "r") {
                                    Some(r) => r,
                                    None => {
                                        let name = self.w("r");
                                        self.doc.append_element(content, &name)
                                    }
                                };
                                let end = self.doc.children(r).len();
                                self.doc.insert(r, end, d);
                                d
                            };
                            self.configure_drawing_anchor(drawing, None);
                            self.set_picture_size(drawing, *cx, *cy);
                            self.set_picture_look(drawing, look);
                            sdt
                        }
                        None => {
                            let sdt = self.doc.append_element(first_run, &self.w("sdt"));
                            self.doc.detach(sdt);
                            let pr = self.doc.append_element(sdt, &self.w("sdtPr"));
                            let id = self.doc.append_element(pr, &self.w("id"));
                            let next_id = (new_atoms.len() as u64) * 1000 + (j as u64) + 100000;
                            self.doc.set_attr(id, "w:val", &next_id.to_string());
                            let placeholder = self.doc.append_element(pr, &self.w("placeholder"));
                            let doc_part = self.doc.append_element(placeholder, &self.w("docPart"));
                            self.doc.set_attr(doc_part, "w:val", "DefaultPlaceholder");
                            if *showing {
                                self.doc.append_element(pr, &self.w("showingPlcHdr"));
                            }
                            self.doc.append_element(pr, &format!("{w14}:picture"));

                            let content = self.doc.append_element(sdt, &self.w("sdtContent"));
                            let r = self.doc.append_element(content, &self.w("r"));
                            if let Some(rpr) = self.doc.child(run, "rPr") {
                                let copy = self.doc.deep_clone(rpr);
                                self.doc.insert(r, 0, copy);
                            }
                            let drawing = if let Some(rid) = self.added.get(media) {
                                self.new_picture(rid, *cx, *cy, self.svg_media.contains(media))
                            } else {
                                self.copied_picture(*media, *cx, *cy, None)?
                            };
                            self.configure_drawing_anchor(drawing, None);
                            self.set_picture_size(drawing, *cx, *cy);
                            self.set_picture_look(drawing, look);
                            let end = self.doc.children(r).len();
                            self.doc.insert(r, end, drawing);
                            sdt
                        }
                    };
                    self.apply_control(node, control);
                    extra.push(node);
                    let next = self.doc.deep_clone(first_run);
                    for child in self.doc.children(next).to_vec() {
                        if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                            self.doc.detach(child);
                        }
                    }
                    extra.push(next);
                    run = next;
                }
                AtomKey::BuildingBlockGallery(gallery, category, text_to_show, showing, control) => {
                    flush(self, run, &mut text);
                    let candidate = original.filter(|&n| {
                        self.doc.local_name(n) == "sdt" && self.doc.child(n, "sdtPr").map(|pr| {
                            self.doc.child(pr, "docPartList").is_some() || self.doc.child(pr, "docPartObj").is_some()
                        }).unwrap_or(false)
                    }).or_else(|| {
                        self.other_self(j, kept, node_of, new_atoms, |n| {
                            self.doc.local_name(n) == "sdt" && self.doc.child(n, "sdtPr").map(|pr| {
                                self.doc.child(pr, "docPartList").is_some() || self.doc.child(pr, "docPartObj").is_some()
                            }).unwrap_or(false)
                        })
                    });

                    let node = match candidate {
                        Some(n) => {
                            let sdt = self.doc.deep_clone(n);
                            self.set_control_text(sdt, text_to_show, *showing);
                            if let Some(pr) = self.doc.child(sdt, "sdtPr") {
                                let dp = self.doc.child(pr, "docPartList").or_else(|| self.doc.child(pr, "docPartObj")).unwrap_or_else(|| {
                                    self.doc.append_element(pr, &self.w("docPartList"))
                                });
                                let dpg = self.doc.child(dp, "docPartGallery").unwrap_or_else(|| {
                                    self.doc.append_element(dp, &self.w("docPartGallery"))
                                });
                                self.doc.set_attr(dpg, "w:val", gallery);
                                let dpc = self.doc.child(dp, "docPartCategory").unwrap_or_else(|| {
                                    self.doc.append_element(dp, &self.w("docPartCategory"))
                                });
                                self.doc.set_attr(dpc, "w:val", category);
                            }
                            sdt
                        }
                        None => {
                            let sdt = self.doc.append_element(first_run, &self.w("sdt"));
                            self.doc.detach(sdt);
                            let pr = self.doc.append_element(sdt, &self.w("sdtPr"));
                            let id = self.doc.append_element(pr, &self.w("id"));
                            let next_id = (new_atoms.len() as u64) * 1000 + (j as u64) + 100000;
                            self.doc.set_attr(id, "w:val", &next_id.to_string());
                            let placeholder = self.doc.append_element(pr, &self.w("placeholder"));
                            let doc_part = self.doc.append_element(placeholder, &self.w("docPart"));
                            self.doc.set_attr(doc_part, "w:val", "DefaultPlaceholder");
                            if *showing {
                                self.doc.append_element(pr, &self.w("showingPlcHdr"));
                            }
                            let dp = self.doc.append_element(pr, &self.w("docPartList"));
                            let dpg = self.doc.append_element(dp, &self.w("docPartGallery"));
                            self.doc.set_attr(dpg, "w:val", gallery);
                            let dpc = self.doc.append_element(dp, &self.w("docPartCategory"));
                            self.doc.set_attr(dpc, "w:val", category);

                            let content = self.doc.append_element(sdt, &self.w("sdtContent"));
                            let r = self.doc.append_element(content, &self.w("r"));
                            if let Some(rpr) = self.doc.child(run, "rPr") {
                                let copy = self.doc.deep_clone(rpr);
                                self.doc.insert(r, 0, copy);
                            }
                            let t = self.doc.append_element(r, &self.w("t"));
                            self.doc.set_text(t, text_to_show);
                            sdt
                        }
                    };
                    self.apply_control(node, control);
                    extra.push(node);
                    let next = self.doc.deep_clone(first_run);
                    for child in self.doc.children(next).to_vec() {
                        if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                            self.doc.detach(child);
                        }
                    }
                    extra.push(next);
                    run = next;
                }
                AtomKey::RepeatingSection(section_title, items, _selected, no_edit, control) => {
                    flush(self, run, &mut text);
                    let w15 = self.w15_prefix();
                    let rep_elem = format!("{w15}:repeatingSection");
                    let title_elem = format!("{w15}:sectionTitle");
                    let dna_elem = format!("{w15}:doNotAllowInsertDelete");
                    let item_elem = format!("{w15}:repeatingSectionItem");

                    let candidate = original.filter(|&n| {
                        self.doc.local_name(n) == "sdt" && self.doc.child(n, "sdtPr").map(|pr| {
                            self.doc.child(pr, "repeatingSection").is_some()
                        }).unwrap_or(false)
                    }).or_else(|| {
                        self.other_self(j, kept, node_of, new_atoms, |n| {
                            self.doc.local_name(n) == "sdt" && self.doc.child(n, "sdtPr").map(|pr| {
                                self.doc.child(pr, "repeatingSection").is_some()
                            }).unwrap_or(false)
                        })
                    });

                    let node = match candidate {
                        Some(n) => {
                            let sdt = self.doc.deep_clone(n);
                            if let Some(pr) = self.doc.child(sdt, "sdtPr") {
                                let rep = self.doc.child(pr, "repeatingSection").unwrap_or_else(|| {
                                    self.doc.append_element(pr, &rep_elem)
                                });
                                let st = self.doc.child(rep, "sectionTitle").unwrap_or_else(|| {
                                    self.doc.append_element(rep, &title_elem)
                                });
                                self.doc.set_attr(st, "w:val", section_title);
                                if *no_edit {
                                    if self.doc.child(rep, "doNotAllowInsertDelete").is_none() {
                                        self.doc.append_element(rep, &dna_elem);
                                    }
                                } else if let Some(dna) = self.doc.child(rep, "doNotAllowInsertDelete") {
                                    self.doc.detach(dna);
                                }
                            }
                            if let Some(content) = self.doc.child(sdt, "sdtContent") {
                                for ch in self.doc.children(content).to_vec() {
                                    self.doc.detach(ch);
                                }
                                for (idx, item_text) in items.iter().enumerate() {
                                    let item_sdt = self.doc.append_element(content, &self.w("sdt"));
                                    let item_pr = self.doc.append_element(item_sdt, &self.w("sdtPr"));
                                    let item_id = self.doc.append_element(item_pr, &self.w("id"));
                                    let next_id = (new_atoms.len() as u64) * 1000 + (j as u64) + (idx as u64) + 200000;
                                    self.doc.set_attr(item_id, "w:val", &next_id.to_string());
                                    self.doc.append_element(item_pr, &item_elem);
                                    let item_content = self.doc.append_element(item_sdt, &self.w("sdtContent"));
                                    let r = self.doc.append_element(item_content, &self.w("r"));
                                    if let Some(rpr) = self.doc.child(run, "rPr") {
                                        let copy = self.doc.deep_clone(rpr);
                                        self.doc.insert(r, 0, copy);
                                    }
                                    let t = self.doc.append_element(r, &self.w("t"));
                                    self.doc.set_text(t, item_text);
                                }
                            }
                            sdt
                        }
                        None => {
                            let sdt = self.doc.append_element(first_run, &self.w("sdt"));
                            self.doc.detach(sdt);
                            let pr = self.doc.append_element(sdt, &self.w("sdtPr"));
                            let id = self.doc.append_element(pr, &self.w("id"));
                            let next_id = (new_atoms.len() as u64) * 1000 + (j as u64) + 100000;
                            self.doc.set_attr(id, "w:val", &next_id.to_string());
                            let rep = self.doc.append_element(pr, &rep_elem);
                            let st = self.doc.append_element(rep, &title_elem);
                            self.doc.set_attr(st, "w:val", section_title);
                            if *no_edit {
                                self.doc.append_element(rep, &dna_elem);
                            }
                            let content = self.doc.append_element(sdt, &self.w("sdtContent"));
                            for (idx, item_text) in items.iter().enumerate() {
                                let item_sdt = self.doc.append_element(content, &self.w("sdt"));
                                let item_pr = self.doc.append_element(item_sdt, &self.w("sdtPr"));
                                let item_id = self.doc.append_element(item_pr, &self.w("id"));
                                let next_id = (new_atoms.len() as u64) * 1000 + (j as u64) + (idx as u64) + 200000;
                                self.doc.set_attr(item_id, "w:val", &next_id.to_string());
                                self.doc.append_element(item_pr, &item_elem);
                                let item_content = self.doc.append_element(item_sdt, &self.w("sdtContent"));
                                let r = self.doc.append_element(item_content, &self.w("r"));
                                if let Some(rpr) = self.doc.child(run, "rPr") {
                                    let copy = self.doc.deep_clone(rpr);
                                    self.doc.insert(r, 0, copy);
                                }
                                let t = self.doc.append_element(r, &self.w("t"));
                                self.doc.set_text(t, item_text);
                            }
                            sdt
                        }
                    };
                    self.apply_control(node, control);
                    extra.push(node);
                    let next = self.doc.deep_clone(first_run);
                    for child in self.doc.children(next).to_vec() {
                        if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                            self.doc.detach(child);
                        }
                    }
                    extra.push(next);
                    run = next;
                }
                AtomKey::Group(text_to_show, showing, control) => {
                    flush(self, run, &mut text);
                    let candidate = original.filter(|&n| {
                        self.doc.local_name(n) == "sdt" && self.doc.child(n, "sdtPr").map(|pr| {
                            self.doc.child(pr, "group").is_some()
                        }).unwrap_or(false)
                    }).or_else(|| {
                        self.other_self(j, kept, node_of, new_atoms, |n| {
                            self.doc.local_name(n) == "sdt" && self.doc.child(n, "sdtPr").map(|pr| {
                                self.doc.child(pr, "group").is_some()
                            }).unwrap_or(false)
                        })
                    });

                    let node = match candidate {
                        Some(n) => {
                            let sdt = self.doc.deep_clone(n);
                            self.set_control_text(sdt, text_to_show, *showing);
                            sdt
                        }
                        None => {
                            let sdt = self.doc.append_element(first_run, &self.w("sdt"));
                            self.doc.detach(sdt);
                            let pr = self.doc.append_element(sdt, &self.w("sdtPr"));
                            let id = self.doc.append_element(pr, &self.w("id"));
                            let next_id = (new_atoms.len() as u64) * 1000 + (j as u64) + 100000;
                            self.doc.set_attr(id, "w:val", &next_id.to_string());
                            let placeholder = self.doc.append_element(pr, &self.w("placeholder"));
                            let doc_part = self.doc.append_element(placeholder, &self.w("docPart"));
                            self.doc.set_attr(doc_part, "w:val", "DefaultPlaceholder");
                            if *showing {
                                self.doc.append_element(pr, &self.w("showingPlcHdr"));
                            }
                            self.doc.append_element(pr, &self.w("group"));

                            let content = self.doc.append_element(sdt, &self.w("sdtContent"));
                            let r = self.doc.append_element(content, &self.w("r"));
                            if let Some(rpr) = self.doc.child(run, "rPr") {
                                let copy = self.doc.deep_clone(rpr);
                                self.doc.insert(r, 0, copy);
                            }
                            let t = self.doc.append_element(r, &self.w("t"));
                            self.doc.set_text(t, text_to_show);
                            sdt
                        }
                    };
                    self.apply_control(node, control);
                    extra.push(node);
                    let next = self.doc.deep_clone(first_run);
                    for child in self.doc.children(next).to_vec() {
                        if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                            self.doc.detach(child);
                        }
                    }
                    extra.push(next);
                    run = next;
                }
                AtomKey::Picture(media, cx, cy, look) => {
                    flush(self, run, &mut text);
                    let own = self.picture_twins.get(&j).copied();
                    let node = match original {
                        Some(n) => self.doc.deep_clone(n),
                        None if own.is_none() && self.added.contains_key(media) => self.new_picture(&self.added[media].clone(), *cx, *cy, self.svg_media.contains(media)),
                        None => self.copied_picture(*media, *cx, *cy, own)?,
                    };
                    self.place_picture(node, None, original.is_none());
                    self.set_picture_size(node, *cx, *cy);
                    self.set_picture_look(node, look);
                    let end = self.doc.children(run).len();
                    self.doc.insert(run, end, node);
                }
                AtomKey::Shape(shape) => {
                    flush(self, run, &mut text);
                    if let Some(pict) = self.shape_nodes.get(&shape.id.0).copied().filter(|&n| self.doc.local_name(n) == "pict") {
                        // An old drawing (VML): written once, where the first of its shapes left is.
                        if !self.changed_picts.contains_key(&pict) {
                            let plan = self.changed_pict(pict, para);
                            self.changed_picts.insert(pict, plan);
                        }
                        if let Some(plan) = self.changed_picts.get_mut(&pict) && std::mem::take(&mut plan.rest) {
                            let (node, end) = (plan.node, self.doc.children(run).len());
                            self.doc.insert(run, end, node);
                        }
                        let plan = &self.changed_picts[&pict];
                        let (node, own) = (plan.node, plan.apart.get(&shape.id).copied());
                        let node = match own {
                            Some(own) => Some(self.vml_as_drawing(shape, own)?),
                            None => (plan.first == Some(shape.id)).then_some(node),
                        };
                        if let Some(node) = node {
                            let end = self.doc.children(run).len();
                            self.doc.insert(run, end, node);
                        }
                    } else if let Some(group) = Self::shape_group_of(self.new_shape_groups, shape.id) {
                        let members: Vec<&Shape> = group
                            .leaf_shape_ids()
                            .iter()
                            .filter_map(|&id| {
                                para.runs.iter().find_map(|r| match &r.kind {
                                    FlowRunKind::Shape(s) if s.id == id => Some(s.as_ref()),
                                    _ => None,
                                })
                            })
                            .collect();
                        // The group is written once, where the first of its members left is.
                        if members.first().is_some_and(|s| s.id == shape.id) {
                            let node = match original.filter(|&n| Self::group_in(self.doc, n).is_some()) {
                                Some(n) => self.doc.deep_clone(n),
                                None => match self.changed_group(group, &members)? {
                                    Some(node) => node,
                                    None => self.new_group_shape(group, &members)?,
                                },
                            };
                            let end = self.doc.children(run).len();
                            self.doc.insert(run, end, node);
                        }
                    } else if let ShapeKind::Picture(pic) = &shape.kind {
                        let media = &pic.media;
                        let cx = shape.frame.width;
                        let cy = shape.frame.height;
                        let look = picture_shape_look(shape, pic);
                        let own = self.own_picture(shape.id, *media).or_else(|| self.picture_twins.get(&j).copied());
                        let node = match original {
                            Some(n) => self.doc.deep_clone(n),
                            None if own.is_none() && self.added.contains_key(media) => self.new_picture(&self.added[media].clone(), cx, cy, self.svg_media.contains(media)),
                            None => self.copied_picture(*media, cx, cy, own)?,
                        };
                        self.place_picture(node, shape.floating.as_ref(), original.is_none());
                        self.set_picture_size(node, cx, cy);
                        self.set_picture_look(node, &look);
                        let end = self.doc.children(run).len();
                        self.doc.insert(run, end, node);
                    } else if let Some(n) = original {
                        let node = self.doc.deep_clone(n);
                        let end = self.doc.children(run).len();
                        self.doc.insert(run, end, node);
                    } else if let (ShapeKind::Chart(_), Some(n)) = (&shape.kind, self.shape_nodes.get(&shape.id.0).copied()) {
                        // A chart of the file, changed: its drawing with the chart's size and place (the chart part is written apart).
                        let node = self.doc.deep_clone(n);
                        self.update_shape_frame(node, shape);
                        let end = self.doc.children(run).len();
                        self.doc.insert(run, end, node);
                    } else if let ShapeKind::Chart(_) = &shape.kind {
                        // A new chart (an old one was copied above): an inline drawing of its part.
                        let rel = NEW_CHART_RELS.with(|r| r.borrow().get(&shape.id.0).cloned()).ok_or_else(|| unsupported("グラフの挿入"))?;
                        let node = self.new_chart_drawing(&rel, shape.frame.width, shape.frame.height);
                        let end = self.doc.children(run).len();
                        self.doc.insert(run, end, node);
                    } else if matches!(shape.kind, ShapeKind::Auto(_) | ShapeKind::TextBox(_) | ShapeKind::Line(_)) {
                        // A shape (a text box, a drawn shape): an edited one (found by its id) is its
                        // old element with the new text, size, place, fill and line; a new one is
                        // written whole.
                        let body = shape_body(shape);
                        let existing_wsp = self.shape_nodes.get(&shape.id.0).copied().filter(|&n| {
                            !self.doc.descendants(n).into_iter().any(|d| self.doc.is_element(d) && matches!(self.doc.local_name(d), "wgp" | "wpc"))
                        });
                        let node = match existing_wsp {
                            Some(n) => {
                                let node = self.doc.deep_clone(n);
                                let old = self.shape_olds.get(&shape.id.0).cloned();
                                self.update_shape(node, shape, body, old.as_deref());
                                node
                            }
                            // One taken out of a group: its own element in a drawing of its own.
                            None => {
                                let node = self.new_shape(shape, body);
                                if let Some(own) = self.copied_shape(shape)?
                                    && let Some(place) = self.doc.descendants(node).into_iter().find(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "wsp")
                                {
                                    self.set_member_frame(own, Some((0, 0)), Some((shape.frame.width, shape.frame.height)));
                                    self.doc.insert_before(place, own);
                                    self.doc.detach(place);
                                }
                                node
                            }
                        };
                        let end = self.doc.children(run).len();
                        self.doc.insert(run, end, node);
                    }
                }
                AtomKey::Math(math, display, ole) => {
                    flush(self, run, &mut text);
                    // MathType OLE equation backed by an original `<w:object>` inside `<w:r>` (#403):
                    // untouched keeps the exact `<w:object>` and its OLE/preview parts byte-for-byte (R3);
                    // edited rewrites `Equation Native` and regenerates the preview PNG + VML size (R4/R5).
                    let ole_node = original
                        .or_else(|| self.math_ole_twins.get(&j).copied())
                        .filter(|&n| self.doc.local_name(n) == "object");
                    if let (Some(ole_meta), Some(orig_obj)) = (ole.as_deref(), ole_node) {
                        let obj = self.doc.deep_clone(orig_obj);
                        if !ole_meta.is_untouched(math) {
                            let font_size_pt = new_atoms[j].1.size.map(|s| s as f32 / 100.0).unwrap_or(11.0);
                            let color = new_atoms[j].1.color;
                            self.queue_ole_math_edit(obj, math, font_size_pt, color)?;
                        }
                        let end = self.doc.children(run).len();
                        self.doc.insert(run, end, obj);
                    } else {
                        let node = if let Some(n) = original.filter(|&n| matches!(self.doc.local_name(n), "oMath" | "oMathPara")) {
                            self.doc.deep_clone(n)
                        } else {
                            // The colour the run has (the whole formula's) goes on the runs that have none of their own.
                            let coloured;
                            let math = match new_atoms[j].1.color {
                                Some(color) => {
                                    coloured = math.with_default_color(color);
                                    &coloured
                                }
                                None => math,
                            };
                            let xml = if *display {
                                crate::math_xml::write_math(math)
                            } else {
                                crate::math_xml::write_math_inline(math)
                            };
                            let temp_doc = ibis_ooxml::XmlDocument::parse(xml.as_bytes()).map_err(|_| unsupported("数式の挿入"))?;
                            let root = temp_doc.root_element().ok_or_else(|| unsupported("数式の挿入"))?;
                            self.doc.import(&temp_doc, root)
                        };
                        extra.push(node);
                        let next = self.doc.deep_clone(first_run);
                        for child in self.doc.children(next).to_vec() {
                            if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                                self.doc.detach(child);
                            }
                        }
                        extra.push(next);
                        run = next;
                    }
                }
                AtomKey::CommentStart(id) | AtomKey::CommentEnd(id) => {
                    // Between runs: what follows goes into a new run after it.
                    flush(self, run, &mut text);
                    let name = if matches!(new_atoms[j].0, AtomKey::CommentStart(_)) { "commentRangeStart" } else { "commentRangeEnd" };
                    let e = self.doc.append_element(run, &self.w(name));
                    self.doc.detach(e);
                    self.doc.set_attr(e, "w:id", &id.to_string());
                    extra.push(e);
                    let next = self.doc.deep_clone(first_run);
                    for child in self.doc.children(next).to_vec() {
                        if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                            self.doc.detach(child);
                        }
                    }
                    extra.push(next);
                    run = next;
                }
                AtomKey::CommentRef(id) => {
                    flush(self, run, &mut text);
                    let node = match original.filter(|&n| self.doc.local_name(n) == "commentReference") {
                        Some(n) => self.doc.deep_clone(n),
                        None => {
                            let e = self.doc.append_element(run, &self.w("commentReference"));
                            self.doc.detach(e);
                            self.doc.set_attr(e, "w:id", &id.to_string());
                            e
                        }
                    };
                    let end = self.doc.children(run).len();
                    self.doc.insert(run, end, node);
                }
                AtomKey::NoteRef(..) | AtomKey::NoteMark => {
                    flush(self, run, &mut text);
                    let node = match original.filter(|&n| matches!(self.doc.local_name(n), "footnoteReference" | "endnoteReference" | "footnoteRef" | "endnoteRef")) {
                        Some(n) if matches!((&new_atoms[j].0, self.doc.local_name(n)), (AtomKey::NoteRef(false, _), "footnoteReference") | (AtomKey::NoteRef(true, _), "endnoteReference") | (AtomKey::NoteMark, _)) => self.doc.deep_clone(n),
                        _ => {
                            let (name, id) = match &new_atoms[j].0 {
                                AtomKey::NoteRef(endnote, id) => (if *endnote { "endnoteReference" } else { "footnoteReference" }, Some(*id)),
                                _ => (if self.part.contains("endnote") { "endnoteRef" } else { "footnoteRef" }, None),
                            };
                            let e = self.doc.append_element(run, &self.w(name));
                            self.doc.detach(e);
                            if let Some(id) = id {
                                self.doc.set_attr(e, "w:id", &id.to_string());
                            }
                            e
                        }
                    };
                    let end = self.doc.children(run).len();
                    self.doc.insert(run, end, node);
                }
                AtomKey::FormField(ff) => {
                    flush(self, run, &mut text);
                    let instr = match &ff.kind {
                        ibis_doc_model::FormFieldKind::TextInput { .. } => " FORMTEXT ".to_string(),
                        ibis_doc_model::FormFieldKind::CheckBox { .. } => " FORMCHECKBOX ".to_string(),
                        ibis_doc_model::FormFieldKind::DropDown { .. } => " FORMDROPDOWN ".to_string(),
                    };
                    let shown = ff.kind.shown_text();

                    // 1. begin run with ffData
                    let r_begin = self.doc.deep_clone(run);
                    for child in self.doc.children(r_begin).to_vec() {
                        if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                            self.doc.detach(child);
                        }
                    }
                    let fld_begin = self.doc.append_element(r_begin, &self.w("fldChar"));
                    self.doc.set_attr(fld_begin, "w:fldCharType", "begin");
                    let ff_data = self.doc.append_element(fld_begin, &self.w("ffData"));
                    if !ff.name.is_empty() {
                        let n = self.doc.append_element(ff_data, &self.w("name"));
                        self.doc.set_attr(n, "w:val", &ff.name);
                    }
                    let en = self.doc.append_element(ff_data, &self.w("enabled"));
                    if !ff.enabled {
                        self.doc.set_attr(en, "w:val", "0");
                    }
                    let calc = self.doc.append_element(ff_data, &self.w("calcOnExit"));
                    self.doc.set_attr(calc, "w:val", if ff.calc_on_exit { "1" } else { "0" });
                    match &ff.kind {
                        ibis_doc_model::FormFieldKind::TextInput { default, max_length, .. } => {
                            let ti = self.doc.append_element(ff_data, &self.w("textInput"));
                            if !default.is_empty() {
                                let d = self.doc.append_element(ti, &self.w("default"));
                                self.doc.set_attr(d, "w:val", default);
                            }
                            if *max_length > 0 {
                                let m = self.doc.append_element(ti, &self.w("maxLength"));
                                self.doc.set_attr(m, "w:val", &max_length.to_string());
                            }
                        }
                        ibis_doc_model::FormFieldKind::CheckBox { checked, default, size_auto, size } => {
                            let cb = self.doc.append_element(ff_data, &self.w("checkBox"));
                            if *size_auto {
                                self.doc.append_element(cb, &self.w("sizeAuto"));
                            } else if let Some(sz) = size {
                                let s = self.doc.append_element(cb, &self.w("size"));
                                self.doc.set_attr(s, "w:val", &sz.to_string());
                            }
                            let def = self.doc.append_element(cb, &self.w("default"));
                            self.doc.set_attr(def, "w:val", if *default { "1" } else { "0" });
                            let chk = self.doc.append_element(cb, &self.w("checked"));
                            self.doc.set_attr(chk, "w:val", if *checked { "1" } else { "0" });
                        }
                        ibis_doc_model::FormFieldKind::DropDown { items, selected, default } => {
                            let dd = self.doc.append_element(ff_data, &self.w("ddList"));
                            let res = self.doc.append_element(dd, &self.w("result"));
                            self.doc.set_attr(res, "w:val", &selected.to_string());
                            let def = self.doc.append_element(dd, &self.w("default"));
                            self.doc.set_attr(def, "w:val", &default.to_string());
                            for item in items {
                                let le = self.doc.append_element(dd, &self.w("listEntry"));
                                self.doc.set_attr(le, "w:val", item);
                            }
                        }
                    }
                    extra.push(r_begin);

                    // 2. instrText run
                    let r_instr = self.doc.deep_clone(run);
                    for child in self.doc.children(r_instr).to_vec() {
                        if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                            self.doc.detach(child);
                        }
                    }
                    let it = self.doc.append_element(r_instr, &self.w("instrText"));
                    self.doc.set_attr(it, "xml:space", "preserve");
                    self.doc.set_text(it, &instr);
                    extra.push(r_instr);

                    // 3. separate run
                    let r_sep = self.doc.deep_clone(run);
                    for child in self.doc.children(r_sep).to_vec() {
                        if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                            self.doc.detach(child);
                        }
                    }
                    let fld_sep = self.doc.append_element(r_sep, &self.w("fldChar"));
                    self.doc.set_attr(fld_sep, "w:fldCharType", "separate");
                    extra.push(r_sep);

                    // 4. result run (if non-empty shown)
                    if !shown.is_empty() {
                        let r_res = self.doc.deep_clone(run);
                        for child in self.doc.children(r_res).to_vec() {
                            if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                                self.doc.detach(child);
                            }
                        }
                        let t = self.doc.append_element(r_res, &self.w("t"));
                        self.doc.set_attr(t, "xml:space", "preserve");
                        self.doc.set_text(t, &shown);
                        extra.push(r_res);
                    }

                    // 5. end run
                    let r_end = self.doc.deep_clone(run);
                    for child in self.doc.children(r_end).to_vec() {
                        if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                            self.doc.detach(child);
                        }
                    }
                    let fld_end = self.doc.append_element(r_end, &self.w("fldChar"));
                    self.doc.set_attr(fld_end, "w:fldCharType", "end");
                    extra.push(r_end);

                    let next = self.doc.deep_clone(first_run);
                    for child in self.doc.children(next).to_vec() {
                        if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                            self.doc.detach(child);
                        }
                    }
                    extra.push(next);
                    run = next;
                }
                AtomKey::PageNumber(_) | AtomKey::FileName(..) | AtomKey::PageRef(..) | AtomKey::Field(..) => {
                    // A new field: begin, instruction, separate, result, end.
                    flush(self, run, &mut text);
                    let (instr, shown, locked) = match &new_atoms[j].0 {
                        AtomKey::FileName(name, l) => (" FILENAME ".to_string(), name.clone(), *l),
                        AtomKey::PageRef(bookmark, shown, l) => (format!(" PAGEREF {bookmark} \\h "), shown.clone(), *l),
                        AtomKey::Field(instruction, shown, l) => (format!(" {instruction} "), shown.clone(), *l),
                        AtomKey::PageNumber(l) => (" PAGE ".to_string(), "1".to_string(), *l),
                        _ => unreachable!(),
                    };
                    let parts: [(&str, Option<&str>); 5] = [("begin", None), ("instr", Some(&instr)), ("separate", None), ("result", Some(&shown)), ("end", None)];
                    for (kind, value) in parts {
                        let r = self.doc.deep_clone(run);
                        for child in self.doc.children(r).to_vec() {
                            if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                                self.doc.detach(child);
                            }
                        }
                        match kind {
                            "instr" => {
                                let e = self.doc.append_element(r, &self.w("instrText"));
                                self.doc.set_attr(e, "xml:space", "preserve");
                                self.doc.set_text(e, value.unwrap_or(""));
                            }
                            "result" => {
                                let e = self.doc.append_element(r, &self.w("t"));
                                self.doc.set_text(e, value.unwrap_or(""));
                            }
                            _ => {
                                let e = self.doc.append_element(r, &self.w("fldChar"));
                                self.doc.set_attr(e, "w:fldCharType", kind);
                                if kind == "begin" && locked {
                                    self.doc.set_attr(e, "w:fldLock", "1");
                                }
                            }
                        }
                        extra.push(r);
                    }
                    // What follows the field: a new run like the host.
                    let next = self.doc.deep_clone(first_run);
                    for child in self.doc.children(next).to_vec() {
                        if !(self.doc.is_element(child) && self.doc.local_name(child) == "rPr") {
                            self.doc.detach(child);
                        }
                    }
                    extra.push(next);
                    run = next;
                }
            }
        }
        flush(self, run, &mut text);
        // A trailing copy left empty is not kept.
        while let Some(&last) = extra.last() {
            if self.doc.local_name(last) == "r" && self.doc.elements(last).all(|c| self.doc.local_name(c) == "rPr") {
                extra.pop();
            } else {
                break;
            }
        }
        Ok(extra)
    }

    /// The child `local` of `parent`, made in its place in `order` if missing.
    fn ensure(&mut self, parent: NodeId, local: &str, order: &[&str]) -> NodeId {
        if let Some(c) = self.doc.child(parent, local) {
            return c;
        }
        let rank = order.iter().position(|n| *n == local).unwrap_or(order.len());
        let children = self.doc.children(parent).to_vec();
        let mut index = children.len();
        for (i, &c) in children.iter().enumerate() {
            if self.doc.is_element(c) {
                let r = order.iter().position(|n| *n == self.doc.local_name(c)).unwrap_or(usize::MAX);
                if r != usize::MAX && r > rank {
                    index = i;
                    break;
                }
            }
        }
        let name = self.w(local);
        self.doc.insert_element(parent, index, &name)
    }

    fn remove_child(&mut self, parent: NodeId, local: &str) {
        while let Some(c) = self.doc.child(parent, local) {
            self.doc.detach(c);
        }
    }

    /// Set an on/off property: `<w:b/>`, `<w:b w:val="0"/>`, or none.
    fn toggle(&mut self, rpr: NodeId, names: &[&str], value: Option<bool>, order: &[&str]) {
        for name in names {
            match value {
                None => self.remove_child(rpr, name),
                Some(v) => {
                    let e = self.ensure(rpr, name, order);
                    if v {
                        self.doc.remove_attr(e, "w:val");
                    } else {
                        self.doc.set_attr(e, "w:val", "0");
                    }
                }
            }
        }
    }

    fn val(&mut self, parent: NodeId, local: &str, value: Option<&str>, order: &[&str]) {
        match value {
            None => self.remove_child(parent, local),
            Some(v) => {
                let e = self.ensure(parent, local, order);
                self.doc.set_attr(e, "w:val", v);
            }
        }
    }

    fn w14_prefix(&mut self) -> String {
        let root = self.doc.root_element().unwrap_or(XmlDocument::ROOT);
        if self.doc.lookup_prefix(root, W14_NS).is_none() {
            self.doc.set_attr(root, "xmlns:w14", W14_NS);
        }
        self.doc.lookup_prefix(root, W14_NS).unwrap_or_else(|| "w14".into())
    }

    /// Make `w14` an ignorable namespace of the part (`mc:Ignorable`), so a reader that does not know Word 2010's extensions skips them.
    fn ensure_w14_ignorable(&mut self) {
        let w14 = self.w14_prefix();
        let root = self.doc.root_element().unwrap_or(XmlDocument::ROOT);
        if self.doc.lookup_prefix(root, MC_NS).is_none() {
            self.doc.set_attr(root, "xmlns:mc", MC_NS);
        }
        let mc = self.doc.lookup_prefix(root, MC_NS).unwrap_or_else(|| "mc".into());
        let name = format!("{mc}:Ignorable");
        let current = self.doc.attr(root, &name).unwrap_or("").to_string();
        if !current.split_whitespace().any(|p| p == w14) {
            let value = if current.is_empty() { w14 } else { format!("{current} {w14}") };
            self.doc.set_attr(root, &name, &value);
        }
    }

    /// A run's outline, shadow and glow as Word 2010's text effects (`w14:textOutline`, `w14:shadow`, `w14:glow` of its `w:rPr`, after
    /// the `w:` properties, in the schema's order of the `w14:` ones). The run's old ones are replaced; the others (`w14:textFill`,
    /// ligatures…) stay.
    fn write_w14_text_effects(&mut self, rpr: NodeId, style: &ibis_doc_model::RunStyle) {
        const ORDER: &[&str] = &["glow", "shadow", "reflection", "textOutline", "textFill", "scene3d", "props3d", "ligatures", "numForm", "numSpacing", "stylisticSets", "cntxtAlts"];
        for c in self.doc.children(rpr).to_vec() {
            if self.doc.is_element(c) && self.doc.namespace(c) == Some(W14_NS) && matches!(self.doc.local_name(c), "glow" | "shadow" | "textOutline") {
                self.doc.detach(c);
            }
        }
        if style.outline.is_none() && style.shadow.is_none() && style.glow.is_none() {
            return;
        }
        let w14 = self.w14_prefix();
        self.ensure_w14_ignorable();
        let colour = |w: &mut Self, parent: NodeId, c: ibis_doc_model::Color| {
            let e = w.doc.append_element(parent, &format!("{w14}:srgbClr"));
            w.doc.set_attr(e, &format!("{w14}:val"), &format!("{:06X}", c.rgb.0 & 0xffffff));
            if !c.alpha.is_opaque() {
                let a = w.doc.append_element(e, &format!("{w14}:alpha"));
                w.doc.set_attr(a, &format!("{w14}:val"), &c.alpha.ooxml().to_string());
            }
        };
        let mut made: Vec<(&str, NodeId)> = Vec::new();
        if let Some((c, radius)) = style.glow {
            let e = self.doc.append_element(rpr, &format!("{w14}:glow"));
            self.doc.set_attr(e, &format!("{w14}:rad"), &radius.to_string());
            colour(self, e, c);
            made.push(("glow", e));
        }
        if let Some(sh) = &style.shadow {
            let e = self.doc.append_element(rpr, &format!("{w14}:shadow"));
            for (k, v) in [("blurRad", sh.blur.to_string()), ("dist", sh.distance.to_string()), ("dir", sh.direction.to_string()), ("sx", sh.sx.to_string()), ("sy", sh.sy.to_string()), ("kx", sh.kx.to_string()), ("ky", sh.ky.to_string())] {
                self.doc.set_attr(e, &format!("{w14}:{k}"), &v);
            }
            self.doc.set_attr(e, &format!("{w14}:algn"), "tl");
            colour(self, e, sh.color);
            made.push(("shadow", e));
        }
        if let Some((c, width)) = style.outline {
            let e = self.doc.append_element(rpr, &format!("{w14}:textOutline"));
            for (k, v) in [("w", width.to_string()), ("cap", "flat".into()), ("cmpd", "sng".into()), ("algn", "ctr".into())] {
                self.doc.set_attr(e, &format!("{w14}:{k}"), &v);
            }
            let fill = self.doc.append_element(e, &format!("{w14}:solidFill"));
            colour(self, fill, c);
            let dash = self.doc.append_element(e, &format!("{w14}:prstDash"));
            self.doc.set_attr(dash, &format!("{w14}:val"), "solid");
            self.doc.append_element(e, &format!("{w14}:round"));
            made.push(("textOutline", e));
        }
        for (local, e) in made {
            let rank = ORDER.iter().position(|n| *n == local).unwrap_or(0);
            self.doc.detach(e);
            let children = self.doc.children(rpr).to_vec();
            let index = children
                .iter()
                .position(|&c| {
                    self.doc.is_element(c)
                        && ((self.doc.namespace(c) == Some(W14_NS) && ORDER.iter().position(|n| *n == self.doc.local_name(c)).is_some_and(|r| r > rank)) || self.doc.local_name(c) == "rPrChange")
                })
                .unwrap_or(children.len());
            self.doc.insert(rpr, index, e);
        }
    }

    fn w15_prefix(&mut self) -> String {
        let root = self.doc.root_element().unwrap_or(XmlDocument::ROOT);
        if self.doc.lookup_prefix(root, W15_NS).is_none() {
            self.doc.set_attr(root, "xmlns:w15", W15_NS);
        }
        self.doc.lookup_prefix(root, W15_NS).unwrap_or_else(|| "w15".into())
    }

    /// Change the run properties of `run` (a `w:r`, or a `w:pPr` when
    /// `mark`) from `(f0, c0)` to `(f1, c1)`: only what differs is written.
    fn run_props(&mut self, run: NodeId, f0: &RunFormat, c0: &Option<String>, f1: &RunFormat, c1: &Option<String>, mark: bool) {
        if f0 == f1 && c0 == c1 {
            return;
        }
        let rpr = match (mark, self.doc.child(run, "rPr")) {
            (true, _) => self.ensure(run, "rPr", PPR_ORDER),
            (false, Some(rpr)) => rpr,
            (false, None) => {
                let name = self.w("rPr");
                self.doc.insert_element(run, 0, &name)
            }
        };
        let o = RPR_ORDER;
        if c0 != c1 {
            self.val(rpr, "rStyle", c1.as_deref(), o);
        }
        let fonts_differ = |a: &RunFormat, b: &RunFormat| {
            a.font != b.font || a.h_ansi_font != b.h_ansi_font || a.east_asian_font != b.east_asian_font || a.cs_font != b.cs_font
                || a.font_theme != b.font_theme || a.h_ansi_font_theme != b.h_ansi_font_theme || a.east_asian_font_theme != b.east_asian_font_theme || a.cs_font_theme != b.cs_font_theme
                || a.east_asia_hint != b.east_asia_hint
        };
        if fonts_differ(f0, f1) {
            let fonts = self.ensure(rpr, "rFonts", o);
            if f0.east_asia_hint != f1.east_asia_hint {
                // `w:hint` is the run's own: a copy of another run's takes the model's (the reader reads `eastAsia` as true, else false).
                match f1.east_asia_hint {
                    Some(true) => self.doc.set_attr(fonts, "w:hint", "eastAsia"),
                    Some(false) => self.doc.set_attr(fonts, "w:hint", "default"),
                    None => self.doc.remove_attr(fonts, "w:hint"),
                }
            }
            // One typeface: a theme reference newly set is written as the reference alone (`w:asciiTheme`, no `w:ascii`: K0086); any other
            // change writes the typeface and drops the reference. `w:hAnsi` is written as the model has it: a run with a font and no hAnsi
            // typeface leaves hAnsi to the styles (Word's inheritance, per attribute).
            let slots: [(&str, &str, &Option<String>, &Option<String>, &Option<String>, &Option<String>); 4] = [
                ("w:ascii", "w:asciiTheme", &f0.font, &f1.font, &f0.font_theme, &f1.font_theme),
                ("w:hAnsi", "w:hAnsiTheme", &f0.h_ansi_font, &f1.h_ansi_font, &f0.h_ansi_font_theme, &f1.h_ansi_font_theme),
                ("w:eastAsia", "w:eastAsiaTheme", &f0.east_asian_font, &f1.east_asian_font, &f0.east_asian_font_theme, &f1.east_asian_font_theme),
                ("w:cs", "w:cstheme", &f0.cs_font, &f1.cs_font, &f0.cs_font_theme, &f1.cs_font_theme),
            ];
            for (plain, themed, font0, font1, theme0, theme1) in slots {
                if font0 == font1 && theme0 == theme1 {
                    continue;
                }
                if theme0 != theme1 && theme1.is_some() {
                    self.doc.remove_attr(fonts, plain);
                    self.doc.set_attr(fonts, themed, theme1.as_deref().unwrap_or_default());
                    continue;
                }
                self.doc.remove_attr(fonts, themed);
                match font1 {
                    Some(f) => self.doc.set_attr(fonts, plain, f),
                    None => self.doc.remove_attr(fonts, plain),
                }
            }
            if self.doc.attributes(fonts).is_empty() {
                self.doc.detach(fonts);
            }
        }
        if f0.lang != f1.lang || f0.lang_east_asia != f1.lang_east_asia || f0.lang_bidi != f1.lang_bidi {
            let e = self.ensure(rpr, "lang", o);
            for (attr, now, was) in [("w:val", &f1.lang, &f0.lang), ("w:eastAsia", &f1.lang_east_asia, &f0.lang_east_asia), ("w:bidi", &f1.lang_bidi, &f0.lang_bidi)] {
                if now != was {
                    match now {
                        Some(v) => self.doc.set_attr(e, attr, v),
                        None => self.doc.remove_attr(e, attr),
                    }
                }
            }
            if self.doc.attributes(e).is_empty() {
                self.doc.detach(e);
            }
        }
        if f0.bold != f1.bold {
            self.toggle(rpr, &["b"], f1.bold, o);
        }
        if f0.cs_bold != f1.cs_bold {
            self.toggle(rpr, &["bCs"], f1.cs_bold, o);
        }
        if f0.italic != f1.italic {
            self.toggle(rpr, &["i"], f1.italic, o);
        }
        if f0.cs_italic != f1.cs_italic {
            self.toggle(rpr, &["iCs"], f1.cs_italic, o);
        }
        if f0.rtl != f1.rtl {
            self.toggle(rpr, &["rtl"], f1.rtl, o);
        }
        if f0.complex_script != f1.complex_script {
            self.toggle(rpr, &["cs"], f1.complex_script, o);
        }
        if f0.strike != f1.strike {
            self.toggle(rpr, &["strike"], f1.strike, o);
        }
        if f0.double_strike != f1.double_strike {
            self.toggle(rpr, &["dstrike"], f1.double_strike, o);
        }
        if f0.caps != f1.caps {
            self.toggle(rpr, &["caps"], f1.caps, o);
        }
        if f0.small_caps != f1.small_caps {
            self.toggle(rpr, &["smallCaps"], f1.small_caps, o);
        }
        if f0.hidden != f1.hidden {
            self.toggle(rpr, &["vanish"], f1.hidden, o);
        }
        if f0.spec_vanish != f1.spec_vanish {
            self.toggle(rpr, &["specVanish"], f1.spec_vanish, o);
        }
        if f0.web_hidden != f1.web_hidden {
            self.toggle(rpr, &["webHidden"], f1.web_hidden, o);
        }
        if f0.outline != f1.outline {
            self.toggle(rpr, &["outline"], f1.outline, o);
        }
        if f0.shadow != f1.shadow {
            self.toggle(rpr, &["shadow"], f1.shadow, o);
        }
        if f0.emboss != f1.emboss {
            self.toggle(rpr, &["emboss"], f1.emboss, o);
        }
        if f0.no_proof != f1.no_proof {
            self.toggle(rpr, &["noProof"], f1.no_proof, o);
        }
        if f0.imprint != f1.imprint {
            self.toggle(rpr, &["imprint"], f1.imprint, o);
        }
        if f0.color != f1.color || f0.color_auto != f1.color_auto || f0.theme_color != f1.theme_color {
            match f1.color {
                Some(c) => {
                    let e = self.ensure(rpr, "color", o);
                    // Word's automatic colour is written as `auto` (GitHub #473), not as the black it is on a light page.
                    let val = if f1.color_auto && f1.theme_color.is_none() { "auto".to_string() } else { format!("{:06X}", c.0) };
                    self.doc.set_attr(e, "w:val", &val);
                    if let Some(tc) = &f1.theme_color {
                        self.doc.set_attr(e, "w:themeColor", &tc.name);
                        if let Some(tint) = &tc.tint {
                            self.doc.set_attr(e, "w:themeTint", tint);
                        } else {
                            self.doc.remove_attr(e, "w:themeTint");
                        }
                        if let Some(shade) = &tc.shade {
                            self.doc.set_attr(e, "w:themeShade", shade);
                        } else {
                            self.doc.remove_attr(e, "w:themeShade");
                        }
                    } else {
                        for a in ["w:themeColor", "w:themeTint", "w:themeShade"] {
                            self.doc.remove_attr(e, a);
                        }
                    }
                }
                None => self.remove_child(rpr, "color"),
            }
        }
        if f0.spacing != f1.spacing {
            let v = f1.spacing.map(|s| (s / 635).to_string());
            self.val(rpr, "spacing", v.as_deref(), o);
        }
        if f0.scale != f1.scale {
            let v = f1.scale.map(|s| s.to_string());
            self.val(rpr, "w", v.as_deref(), o);
        }
        if f0.fit_text != f1.fit_text {
            match f1.fit_text.flatten() {
                Some((width, id)) => {
                    let e = self.ensure(rpr, "fitText", o);
                    self.doc.set_attr(e, "w:val", &width.to_string());
                    self.doc.set_attr(e, "w:id", &id.to_string());
                }
                None => self.remove_child(rpr, "fitText"),
            }
        }
        if f0.kern != f1.kern {
            let v = f1.kern.map(|k| k.to_string());
            self.val(rpr, "kern", v.as_deref(), o);
        }
        if f0.emphasis != f1.emphasis {
            self.val(rpr, "em", f1.emphasis.map(|e| e.name()), o);
        }
        if f0.combine != f1.combine {
            use ibis_doc_model::Combine;
            match f1.combine.flatten() {
                Some(c) => {
                    let e = self.ensure(rpr, "eastAsianLayout", o);
                    self.doc.set_attr(e, "w:combine", "1");
                    match c {
                        Combine::Plain => self.doc.remove_attr(e, "w:combineBrackets"),
                        Combine::Round => self.doc.set_attr(e, "w:combineBrackets", "round"),
                        Combine::Square => self.doc.set_attr(e, "w:combineBrackets", "square"),
                        Combine::Angle => self.doc.set_attr(e, "w:combineBrackets", "angle"),
                        Combine::Curly => self.doc.set_attr(e, "w:combineBrackets", "curly"),
                    }
                }
                None => {
                    if let Some(e) = self.doc.child(rpr, "eastAsianLayout") {
                        self.doc.remove_attr(e, "w:combine");
                        self.doc.remove_attr(e, "w:combineBrackets");
                    }
                }
            }
        }
        if f0.tate_chu_yoko != f1.tate_chu_yoko || f0.tate_chu_yoko_fit != f1.tate_chu_yoko_fit {
            match f1.tate_chu_yoko {
                Some(true) => {
                    let e = self.ensure(rpr, "eastAsianLayout", o);
                    self.doc.set_attr(e, "w:vert", "1");
                    // 行の幅に合わせる: `w:vertCompress` (Word writes it only when on).
                    if f1.tate_chu_yoko_fit == Some(true) {
                        self.doc.set_attr(e, "w:vertCompress", "1");
                    } else {
                        self.doc.remove_attr(e, "w:vertCompress");
                    }
                }
                Some(false) => {
                    if let Some(e) = self.doc.child(rpr, "eastAsianLayout") {
                        self.doc.remove_attr(e, "w:vert");
                        self.doc.remove_attr(e, "w:vertCompress");
                    }
                }
                None => {}
            }
        }
        if f0.size != f1.size || f0.cs_size != f1.cs_size {
            if f0.size != f1.size {
                let v = f1.size.map(|s| ((s + 25) / 50).to_string());
                self.val(rpr, "sz", v.as_deref(), o);
            }
            // w:szCs only when the complex scripts' size itself changed (a
            // size change sets both in the model, as Word does).
            if f0.cs_size != f1.cs_size {
                let cs_v = f1.cs_size.map(|s| ((s + 25) / 50).to_string());
                self.val(rpr, "szCs", cs_v.as_deref(), o);
            }
        }
        if f0.highlight != f1.highlight {
            match f1.highlight {
                None => {
                    self.remove_child(rpr, "highlight");
                    self.remove_child(rpr, "shd");
                }
                Some(None) => {
                    self.remove_child(rpr, "shd");
                    self.val(rpr, "highlight", Some("none"), o);
                }
                Some(Some(rgb)) => match highlight_name(rgb) {
                    Some(name) => {
                        self.remove_child(rpr, "shd");
                        self.val(rpr, "highlight", Some(name), o);
                    }
                    None => {
                        self.remove_child(rpr, "highlight");
                        let e = self.ensure(rpr, "shd", o);
                        self.doc.set_attr(e, "w:val", "clear");
                        self.doc.set_attr(e, "w:color", "auto");
                        self.doc.set_attr(e, "w:fill", &format!("{:06X}", rgb.0));
                    }
                },
            }
        }
        if f0.underline != f1.underline || f0.underline_style != f1.underline_style || f0.underline_color != f1.underline_color {
            match f1.underline {
                None => {
                    if let Some(Some(c)) = f1.underline_color {
                        let e = self.ensure(rpr, "u", o);
                        self.doc.remove_attr(e, "w:val");
                        self.doc.set_attr(e, "w:color", &format!("{:06X}", c.0));
                    } else {
                        self.remove_child(rpr, "u");
                    }
                }
                Some(false) => self.val(rpr, "u", Some("none"), o),
                Some(true) => {
                    let e = self.ensure(rpr, "u", o);
                    let name = f1.underline_style.map_or("single", |s| s.name());
                    if self.doc.attr(e, "w:val") != Some(name) {
                        self.doc.set_attr(e, "w:val", name);
                    }
                    if f0.underline_color != f1.underline_color {
                        match f1.underline_color.flatten() {
                            Some(c) => self.doc.set_attr(e, "w:color", &format!("{:06X}", c.0)),
                            None => self.doc.remove_attr(e, "w:color"),
                        }
                    }
                }
            }
        }
        if f0.position != f1.position {
            let v = f1.position.map(|p| match p {
                VerticalPosition::Superscript => "superscript",
                VerticalPosition::Subscript => "subscript",
                VerticalPosition::Baseline => "baseline",
            });
            self.val(rpr, "vertAlign", v, o);
        }
        if f0.raise != f1.raise {
            let v = f1.raise.map(|r| r.to_string());
            self.val(rpr, "position", v.as_deref(), o);
        }
        if f0.border != f1.border {
            self.border_property(rpr, "bdr", f1.border, o);
        }
        if f0.ligatures != f1.ligatures {
            match f1.ligatures {
                Some(lig) => {
                    let w14 = self.w14_prefix();
                    let e = match self.doc.child(rpr, "ligatures") {
                        Some(e) => e,
                        None => self.doc.append_element(rpr, &format!("{w14}:ligatures")),
                    };
                    self.doc.remove_attr(e, "val");
                    self.doc.set_attr(e, &format!("{w14}:val"), lig.to_ooxml());
                }
                None => self.remove_child(rpr, "ligatures"),
            }
        }
        if f0.num_form != f1.num_form {
            match f1.num_form {
                Some(nf) => {
                    let w14 = self.w14_prefix();
                    let e = match self.doc.child(rpr, "numForm") {
                        Some(e) => e,
                        None => self.doc.append_element(rpr, &format!("{w14}:numForm")),
                    };
                    self.doc.remove_attr(e, "val");
                    self.doc.set_attr(e, &format!("{w14}:val"), nf.to_ooxml());
                }
                None => self.remove_child(rpr, "numForm"),
            }
        }
        if f0.num_spacing != f1.num_spacing {
            match f1.num_spacing {
                Some(ns) => {
                    let w14 = self.w14_prefix();
                    let e = match self.doc.child(rpr, "numSpacing") {
                        Some(e) => e,
                        None => self.doc.append_element(rpr, &format!("{w14}:numSpacing")),
                    };
                    self.doc.remove_attr(e, "val");
                    self.doc.set_attr(e, &format!("{w14}:val"), ns.to_ooxml());
                }
                None => self.remove_child(rpr, "numSpacing"),
            }
        }
        if f0.contextual_alternates != f1.contextual_alternates {
            match f1.contextual_alternates {
                Some(true) => {
                    let w14 = self.w14_prefix();
                    let e = match self.doc.child(rpr, "cntxtAlts") {
                        Some(e) => e,
                        None => self.doc.append_element(rpr, &format!("{w14}:cntxtAlts")),
                    };
                    self.doc.remove_attr(e, "val");
                    self.doc.remove_attr(e, "w:val");
                    self.doc.remove_attr(e, &format!("{w14}:val"));
                }
                Some(false) => {
                    let w14 = self.w14_prefix();
                    let e = match self.doc.child(rpr, "cntxtAlts") {
                        Some(e) => e,
                        None => self.doc.append_element(rpr, &format!("{w14}:cntxtAlts")),
                    };
                    self.doc.remove_attr(e, "val");
                    self.doc.remove_attr(e, "w:val");
                    self.doc.set_attr(e, &format!("{w14}:val"), "0");
                }
                None => self.remove_child(rpr, "cntxtAlts"),
            }
        }
        if !self.doc.elements(rpr).any(|_| true) && self.doc.attributes(rpr).is_empty() {
            self.doc.detach(rpr);
        }
    }

    /// What `b` says otherwise than `a` of a paragraph's formatting, written in its `w:pPr`: the one way for a paragraph of the document and one of a text box (K0473).
    fn write_para_format(&mut self, ppr: NodeId, a: &ParaFormat, b: &ParaFormat) {
        let o = PPR_ORDER;
        if a.shading != b.shading {
            match b.shading {
                None => self.remove_child(ppr,"shd"),
                Some(color) => {
                    let e=self.ensure(ppr,"shd",o);
                    for attr in ["w:themeFill","w:themeFillTint","w:themeFillShade","w:themeColor","w:themeTint","w:themeShade"] { self.doc.remove_attr(e,attr); }
                    self.doc.set_attr(e,"w:val",if color.is_some() {"clear"} else {"nil"});
                    self.doc.set_attr(e,"w:color","auto");
                    self.doc.set_attr(e,"w:fill",&color.map_or_else(||"auto".to_string(),|c|format!("{:06X}",c.0)));
                }
            }
        }
        // The four sides and the line between paragraphs of the same borders (K0151: Word's 線種と網かけ writes `w:between` for 段落's すべて).
        if a.borders != b.borders || a.border_between != b.border_between {
            let group=self.ensure(ppr,"pBdr",o);
            const EDGES:&[&str]=&["top","left","bottom","right","between","bar"];
            let (was,now)=([a.borders[0],a.borders[1],a.borders[2],a.borders[3],a.border_between],[b.borders[0],b.borders[1],b.borders[2],b.borders[3],b.border_between]);
            for (i,name) in ["top","right","bottom","left","between"].into_iter().enumerate() {
                if was[i]==now[i] {continue;}
                match now[i] {
                    None=>self.remove_child(group,name),
                    Some(border)=>{
                        let e=self.ensure(group,name,EDGES);
                        for attr in ["w:themeColor","w:themeTint","w:themeShade"] {self.doc.remove_attr(e,attr);}
                        if let Some(border)=border {
                            self.doc.set_attr(e,"w:val",paragraph_border_name(border.style));
                            self.doc.set_attr(e,"w:sz",&((border.width*8+6350)/12700).to_string());
                            self.border_color(e,&border);
                            self.doc.set_attr(e,"w:space",&((border.space+6350)/12700).to_string());
                        } else {
                            self.doc.set_attr(e,"w:val","nil");
                            for attr in ["w:sz","w:color","w:space"] {self.doc.remove_attr(e,attr);}
                        }
                    }
                }
            }
            if !self.doc.elements(group).any(|_|true) && self.doc.attributes(group).is_empty() {self.doc.detach(group);}
        }
        if a.tabs != b.tabs {
            // The tab stops written again from the new list.
            self.remove_child(ppr, "tabs");
            if !b.tabs.is_empty() {
                let tabs = self.ensure(ppr, "tabs", o);
                let name = self.w("tab");
                for change in &b.tabs {
                    let e = self.doc.append_element(tabs, &name);
                    let (val, leader) = match change.stop {
                        None => ("clear", None),
                        Some(t) => (t.align.xml_name(), t.leader.xml_name()),
                    };
                    self.doc.set_attr(e, "w:val", val);
                    if let Some(leader) = leader {
                        self.doc.set_attr(e, "w:leader", leader);
                    }
                    self.doc.set_attr(e, "w:pos", &(change.position / 635).to_string());
                }
            }
        }
        if a.num_id != b.num_id || a.level != b.level {
            if b.num_id.is_none() && b.level.is_none() {
                self.remove_child(ppr, "numPr");
            } else {
                let num = self.ensure(ppr, "numPr", o);
                let order = &["ilvl", "numId", "numberingChange", "ins"];
                let level = b.level.map(|l| l.to_string());
                self.val(num, "ilvl", level.as_deref(), order);
                let id = b.num_id.map(|n| n.to_string());
                self.val(num, "numId", id.as_deref(), order);
            }
        }
        if a.align != b.align {
            let v = b.align.map(|al| match al {
                FlowAlign::Left => "left",
                FlowAlign::Center => "center",
                FlowAlign::Right => "right",
                FlowAlign::Justify => "both",
                FlowAlign::Distribute => "distribute",
            });
            self.val(ppr, "jc", v, o);
        }
        if a.text_alignment != b.text_alignment {
            let v = b.text_alignment.map(|ta| match ta {
                ibis_doc_model::FontAlign::Top => "top",
                ibis_doc_model::FontAlign::Center => "center",
                ibis_doc_model::FontAlign::Bottom => "bottom",
                ibis_doc_model::FontAlign::Baseline => "baseline",
                ibis_doc_model::FontAlign::Auto => "auto",
            });
            self.val(ppr, "textAlignment", v, o);
        }
        for (name, x, y) in [
            ("keepNext", a.keep_next, b.keep_next),
            ("keepLines", a.keep_lines, b.keep_lines),
            ("pageBreakBefore", a.page_break_before, b.page_break_before),
            ("snapToGrid", a.snap, b.snap),
            ("kinsoku", a.kinsoku, b.kinsoku),
            ("wordWrap", a.word_wrap, b.word_wrap),
            ("overflowPunct", a.overflow_punct, b.overflow_punct),
            ("autoSpaceDE", a.auto_space_letters, b.auto_space_letters),
            ("autoSpaceDN", a.auto_space_digits, b.auto_space_digits),
            ("bidi", a.bidi, b.bidi),
            ("contextualSpacing", a.contextual_spacing, b.contextual_spacing),
            ("suppressLineNumbers", a.suppress_line_numbers, b.suppress_line_numbers),
            ("suppressAutoHyphens", a.suppress_auto_hyphens, b.suppress_auto_hyphens),
            ("widowControl", a.widow_control, b.widow_control),
        ] {
            if x != y {
                self.toggle(ppr, &[name], y, o);
            }
        }
        if a.collapsed != b.collapsed {
            let w15 = self.w15_prefix();
            match b.collapsed {
                Some(true) => {
                    let e = match self.doc.child(ppr, "collapsed") {
                        Some(e) => e,
                        None => self.doc.append_element(ppr, &format!("{w15}:collapsed")),
                    };
                    self.doc.remove_attr(e, "w:val");
                    self.doc.remove_attr(e, &format!("{w15}:val"));
                }
                _ => {
                    while let Some(e) = self.doc.child(ppr, "collapsed") {
                        self.doc.detach(e);
                    }
                }
            }
        }
        if a.drop_cap != b.drop_cap {
            match b.drop_cap {
                Some(Some(dc)) if dc.location != DropCapLocation::None => {
                    let frame = self.ensure(ppr, "framePr", o);
                    let val = match dc.location {
                        DropCapLocation::Drop => "drop",
                        DropCapLocation::Margin => "margin",
                        DropCapLocation::None => "none",
                    };
                    self.doc.set_attr(frame, "w:dropCap", val);
                    self.doc.set_attr(frame, "w:lines", &dc.lines.to_string());
                    self.doc.set_attr(frame, "w:wrap", "around");
                    self.doc.set_attr(frame, "w:vAnchor", "text");
                    self.doc.set_attr(frame, "w:hAnchor", if dc.location == DropCapLocation::Margin { "margin" } else { "text" });
                    if dc.space > 0 {
                        self.doc.set_attr(frame, "w:hSpace", &(dc.space / 635).to_string());
                    } else {
                        self.doc.remove_attr(frame, "w:hSpace");
                    }
                }
                _ => {
                    if b.frame.is_none() && b.frame_patch.is_none() && !b.framed.unwrap_or(false) {
                        self.remove_child(ppr, "framePr");
                    }
                }
            }
        }
        if a.before != b.before || a.after != b.after || a.before_lines != b.before_lines || a.after_lines != b.after_lines || a.auto_before != b.auto_before || a.auto_after != b.auto_after || a.line != b.line {
            let sp = self.ensure(ppr, "spacing", o);
            if a.before != b.before || a.before_lines != b.before_lines {
                match b.before_lines {
                    Some(n) => self.doc.set_attr(sp, "w:beforeLines", &n.to_string()),
                    None => self.doc.remove_attr(sp, "w:beforeLines"),
                }
                match b.before {
                    Some(v) => self.doc.set_attr(sp, "w:before", &(v / 635).to_string()),
                    None => self.doc.remove_attr(sp, "w:before"),
                }
            }
            if a.auto_before != b.auto_before || a.before != b.before {
                match b.auto_before {
                    Some(true) => self.doc.set_attr(sp, "w:beforeAutospacing", "1"),
                    Some(false) => self.doc.set_attr(sp, "w:beforeAutospacing", "0"),
                    None => self.doc.remove_attr(sp, "w:beforeAutospacing"),
                }
            }
            if a.after != b.after || a.after_lines != b.after_lines {
                match b.after_lines {
                    Some(n) => self.doc.set_attr(sp, "w:afterLines", &n.to_string()),
                    None => self.doc.remove_attr(sp, "w:afterLines"),
                }
                match b.after {
                    Some(v) => self.doc.set_attr(sp, "w:after", &(v / 635).to_string()),
                    None => self.doc.remove_attr(sp, "w:after"),
                }
            }
            if a.auto_after != b.auto_after || a.after != b.after {
                match b.auto_after {
                    Some(true) => self.doc.set_attr(sp, "w:afterAutospacing", "1"),
                    Some(false) => self.doc.set_attr(sp, "w:afterAutospacing", "0"),
                    None => self.doc.remove_attr(sp, "w:afterAutospacing"),
                }
            }
            if a.line != b.line {
                match b.line {
                    Some(LineHeight::Auto(m)) => {
                        self.doc.set_attr(sp, "w:line", &m.to_string());
                        self.doc.set_attr(sp, "w:lineRule", "auto");
                    }
                    Some(LineHeight::Exact(v)) => {
                        self.doc.set_attr(sp, "w:line", &(v / 635).to_string());
                        self.doc.set_attr(sp, "w:lineRule", "exact");
                    }
                    Some(LineHeight::AtLeast(v)) => {
                        self.doc.set_attr(sp, "w:line", &(v / 635).to_string());
                        self.doc.set_attr(sp, "w:lineRule", "atLeast");
                    }
                    None => {
                        self.doc.remove_attr(sp, "w:line");
                        self.doc.remove_attr(sp, "w:lineRule");
                    }
                }
            }
            if self.doc.attributes(sp).is_empty() {
                self.doc.detach(sp);
            }
        }
        if a.left != b.left || a.right != b.right || a.first_line != b.first_line
            || a.left_chars != b.left_chars || a.right_chars != b.right_chars || a.first_line_chars != b.first_line_chars {
            let ind = self.ensure(ppr, "ind", o);
            if a.left != b.left || a.left_chars != b.left_chars {
                for x in ["w:start", "w:leftChars", "w:startChars"] {
                    self.doc.remove_attr(ind, x);
                }
                match b.left {
                    Some(v) => self.doc.set_attr(ind, "w:left", &(v / 635).to_string()),
                    None => self.doc.remove_attr(ind, "w:left"),
                }
                if let Some(chars) = b.left_chars {
                    self.doc.set_attr(ind, "w:leftChars", &chars.to_string());
                }
            }
            if a.right != b.right || a.right_chars != b.right_chars {
                for x in ["w:end", "w:rightChars", "w:endChars"] {
                    self.doc.remove_attr(ind, x);
                }
                match b.right {
                    Some(v) => self.doc.set_attr(ind, "w:right", &(v / 635).to_string()),
                    None => self.doc.remove_attr(ind, "w:right"),
                }
                if let Some(chars) = b.right_chars {
                    self.doc.set_attr(ind, "w:rightChars", &chars.to_string());
                }
            }
            if a.first_line != b.first_line || a.first_line_chars != b.first_line_chars {
                for x in ["w:firstLine", "w:hanging", "w:firstLineChars", "w:hangingChars"] {
                    self.doc.remove_attr(ind, x);
                }
                match b.first_line {
                    Some(v) if v < 0 => self.doc.set_attr(ind, "w:hanging", &(-v / 635).to_string()),
                    // (0 too: its style or its list may have another.)
                    Some(v) => self.doc.set_attr(ind, "w:firstLine", &(v / 635).to_string()),
                    None => {}
                }
                match b.first_line_chars {
                    Some(v) if v < 0 => self.doc.set_attr(ind, "w:hangingChars", &(-v).to_string()),
                    Some(v) => self.doc.set_attr(ind, "w:firstLineChars", &v.to_string()),
                    None => {}
                }
            }
            if self.doc.attributes(ind).is_empty() {
                self.doc.detach(ind);
            }
        }
    }

    /// Write the paragraph's own formatting (`w:pPr`).
    fn paragraph_props(&mut self, p: NodeId, old: &FlowParagraph, new: &FlowParagraph) -> Result<(), Error> {
        if old.bookmarks != new.bookmarks || old.field_start != new.field_start || old.field_end != new.field_end {
            self.paragraph_marks(p, old, new)?;
        }
        if old.subdoc != new.subdoc {
            self.remove_child(p, "subDoc");
            if let Some(sub) = &new.subdoc && !sub.target.is_empty() {
                if let Some(rid) = self.link_rels.get(&format!("subdoc:{}", sub.target)) {
                    let name = self.w("subDoc");
                    let sd = self.doc.append_element(p, &name);
                    let r = match lookup_rel_prefix(self.doc, p) {
                        Some(prefix) => prefix,
                        None => {
                            if let Some(root) = self.doc.root_element() {
                                self.doc.set_attr(root, "xmlns:r", R_NS);
                            }
                            "r".into()
                        }
                    };
                    self.doc.set_attr(sd, &format!("{r}:id"), rid);
                    if !sub.title.is_empty() && sub.title != sub.target {
                        self.doc.set_attr(sd, "w:title", &sub.title);
                    }
                    if sub.locked {
                        self.doc.set_attr(sd, "w:locked", "1");
                    }
                    if sub.expanded {
                        self.doc.set_attr(sd, "w:expanded", "1");
                    }
                    for (idx, line) in sub.content_paragraphs.iter().take(64).enumerate() {
                        self.doc.set_attr(sd, &format!("w:subPara{idx}"), line);
                    }
                }
            }
        }
        if old.style == new.style && old.direct == new.direct && old.mark_format == new.mark_format && old.mark_char_style == new.mark_char_style && old.mark_revision == new.mark_revision && old.section_break == new.section_break && old.format_revision == new.format_revision {
            return Ok(());
        }
        let o = PPR_ORDER;
        let ppr = match self.doc.child(p, "pPr") {
            Some(ppr) => ppr,
            None => {
                let name = self.w("pPr");
                self.doc.insert_element(p, 0, &name)
            }
        };
        if old.style != new.style {
            self.val(ppr, "pStyle", new.style.as_deref(), o);
        }
        self.write_para_format(ppr, &old.direct, &new.direct);
        if old.mark_format != new.mark_format || old.mark_char_style != new.mark_char_style {
            self.run_props(ppr, &old.mark_format, &old.mark_char_style, &new.mark_format, &new.mark_char_style, true);
        }
        // A paragraph mark deleted, inserted or moved (`w:pPr/w:rPr/w:del`, `w:ins`, `w:moveFrom`, `w:moveTo`: the first child of the mark's
        // properties; #123, #396 S2).
        if old.mark_revision != new.mark_revision {
            let rpr = self.ensure(ppr, "rPr", PPR_ORDER);
            for name in ["ins", "del", "moveFrom", "moveTo"] {
                self.remove_child(rpr, name);
            }
            if let Some(r) = &new.mark_revision {
                let name = self.w(match r.kind {
                    RevisionKind::Insert => "ins",
                    RevisionKind::MoveFrom => "moveFrom",
                    RevisionKind::MoveTo => "moveTo",
                    _ => "del",
                });
                let del = self.doc.insert_element(rpr, 0, &name);
                let id = self.next_revision_id();
                self.doc.set_attr(del, "w:id", &id.to_string());
                self.doc.set_attr(del, "w:author", &r.author);
                self.doc.set_attr(del, "w:date", &r.date);
            }
            if self.doc.children(rpr).is_empty() {
                self.doc.detach(rpr);
            }
        }
        if old.section_break != new.section_break {
            use ibis_doc_model::SectionBreak;
            match new.section_break {
                SectionBreak::None => self.remove_child(ppr, "sectPr"),
                kind => {
                    // A copy of the document's last section (its page, its
                    // headers and footers), with the break's kind.
                    let sect = match self.doc.child(ppr, "sectPr") {
                        Some(s) => s,
                        None => {
                            let body = self.pristine.by_path(&self.map.body_path).and_then(|b| self.pristine.child(b, "sectPr"));
                            let s = match body {
                                Some(b) if self.part == self.map.body_part => self.doc.import(self.pristine, b),
                                _ => {
                                    let name = self.w("sectPr");
                                    let s = self.doc.append_element(ppr, &name);
                                    self.doc.detach(s);
                                    s
                                }
                            };
                            for attr in ["w:rsidR", "w:rsidSect", "w:rsidRPr", "w:rsidDel"] {
                                self.doc.remove_attr(s, attr);
                            }
                            let rank = PPR_ORDER.iter().position(|n| *n == "sectPr").unwrap();
                            let before = self.doc.elements(ppr).find(|&c| PPR_ORDER.iter().position(|n| *n == self.doc.local_name(c)).is_some_and(|r| r > rank));
                            match before {
                                Some(b) => self.doc.insert_before(b, s),
                                None => {
                                    let end = self.doc.children(ppr).len();
                                    self.doc.insert(ppr, end, s);
                                }
                            }
                            s
                        }
                    };
                    // Its kind is written into the next section's w:type
                    // (how that one starts), with the sections.
                    let _ = (kind, sect);
                }
            }
        }
        if old.format_revision != new.format_revision {
            self.remove_child(ppr, "pPrChange");
            if let Some(r) = &new.format_revision {
                self.paragraph_format_change(ppr, r)?;
            }
        }
        if !self.doc.elements(ppr).any(|_| true) && self.doc.attributes(ppr).is_empty() {
            self.doc.detach(ppr);
        }
        Ok(())
    }

    /// A paragraph's formatting change (`w:pPrChange`, last in `ppr`): the style and formatting before, written as a paragraph's
    /// would be (#396 S3).
    fn paragraph_format_change(&mut self, ppr: NodeId, r: &ibis_doc_model::ParaRevision) -> Result<(), Error> {
        let change = self.ensure(ppr, "pPrChange", PPR_ORDER);
        let id = self.next_revision_id();
        self.doc.set_attr(change, "w:id", &id.to_string());
        self.doc.set_attr(change, "w:author", &r.author);
        self.doc.set_attr(change, "w:date", &r.date);
        let temp_name = self.w("p");
        let temp = self.doc.append_element(change, &temp_name);
        let before = FlowParagraph { style: r.style.clone(), direct: r.direct.clone(), ..FlowParagraph::default() };
        self.paragraph_props(temp, &FlowParagraph::default(), &before)?;
        let inner = match self.doc.child(temp, "pPr") {
            Some(e) => e,
            None => {
                let name = self.w("pPr");
                self.doc.append_element(temp, &name)
            }
        };
        self.doc.detach(inner);
        self.doc.detach(temp);
        let end = self.doc.children(change).len();
        self.doc.insert(change, end, inner);
        Ok(())
    }
}

/// The name of one of the 16 highlight colours (`ST_HighlightColor`).
fn highlight_name(rgb: Rgb) -> Option<&'static str> {
    Some(match rgb.0 {
        0xffff00 => "yellow",
        0x00ff00 => "green",
        0x00ffff => "cyan",
        0xff00ff => "magenta",
        0x0000ff => "blue",
        0xff0000 => "red",
        0x00008b | 0x000080 => "darkBlue",
        0x008b8b | 0x008080 => "darkCyan",
        0x006400 | 0x008000 => "darkGreen",
        0x8b008b | 0x800080 => "darkMagenta",
        0x8b0000 | 0x800000 => "darkRed",
        0x808000 => "darkYellow",
        0xa9a9a9 | 0x808080 => "darkGray",
        0xd3d3d3 | 0xc0c0c0 => "lightGray",
        0x000000 => "black",
        0xffffff => "white",
        _ => return None,
    })
}

const NUMBERING_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering";
const NUMBERING_TYPE: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml";
/// Attribute prefixes are aliases; unqualified attributes have no Word namespace.
fn word_attr_name<'a>(doc: &'a XmlDocument, node: NodeId, local: &str) -> Option<&'a str> {
    namespace_attr_name(doc, node, W_NS, local)
}

fn namespace_attr_name<'a>(doc: &'a XmlDocument, node: NodeId, namespace: &str, local: &str) -> Option<&'a str> {
    doc.attributes(node).iter().find_map(|a| {
        let (prefix, name) = a.name.split_once(':')?;
        (name == local && doc.resolve_prefix(node, Some(prefix)) == Some(namespace)).then_some(a.name.as_str())
    })
}

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const W_STRICT_NS: &str = "http://purl.oclc.org/ooxml/wordprocessingml/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const R_STRICT_NS: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships";

fn lookup_word_prefix(doc: &XmlDocument, node: NodeId) -> Option<String> {
    doc.lookup_prefix(node, W_NS).or_else(|| doc.lookup_prefix(node, W_STRICT_NS))
}

fn lookup_rel_prefix(doc: &XmlDocument, node: NodeId) -> Option<String> {
    doc.lookup_prefix(node, R_NS).or_else(|| doc.lookup_prefix(node, R_STRICT_NS))
}

/// Lists added to the document, written into `numbering.xml` (made if the
/// document has none). Lists changed or removed are not saved yet.
const STYLES_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles";
const STYLES_TYPE: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml";

/// The order of a `w:style`'s children (`CT_Style`).
const STYLE_ORDER: &[&str] = &["name", "aliases", "basedOn", "next", "link", "autoRedefine", "hidden", "uiPriority", "semiHidden", "unhideWhenUsed", "qFormat", "locked", "personal", "personalCompose", "personalReply", "rsid", "pPr", "rPr", "tblPr", "trPr", "tcPr", "tblStylePr"];

/// Write the styles that changed (their paragraph and run properties) and
/// the new ones (after the last style) to `styles.xml`.
fn write_styles(package: &mut Package, map: &SourceMap, old: &ibis_doc_model::FlowStyles, new: &ibis_doc_model::FlowStyles) -> Result<(), Error> {
    use ibis_doc_model::StyleKind;
    if old.styles.keys().any(|id| !new.styles.contains_key(id)) {
        return Err(unsupported("スタイルの削除"));
    }
    let main = map.body_part.clone();
    let existing = package.relationships(&main)?.into_iter().find(|r| crate::package::rel_kind_eq(&r.kind, STYLES_REL) && !r.external).and_then(|r| r.target_part(&main));
    // A document with no styles part (one that never had a style) gets one, as numbering.xml is made: a built-in style written into it (K0144) is saved.
    let created = existing.is_none();
    let part = match existing {
        Some(part) => part,
        None => {
            let dir = main.rsplit_once('/').map_or("", |(d, _)| d);
            let part = if dir.is_empty() { "styles.xml".to_string() } else { format!("{dir}/styles.xml") };
            let mut doc = XmlDocument::new_with_declaration();
            let root = doc.append_element(XmlDocument::ROOT, "w:styles");
            doc.set_attr(root, "xmlns:w", W_NS);
            package.set_xml(&part, doc);
            package.set_override(&part, STYLES_TYPE)?;
            package.add_relationship(&main, STYLES_REL, "styles.xml", false)?;
            part
        }
    };
    // The defaults a document without a styles part has (Word's own, `read`) are written into the part made for it, so that reading it again gives the same.
    let old_defaults_run = if created { ibis_doc_model::RunFormat::default() } else { old.defaults_run.clone() };
    let pristine = package.xml(&part)?;
    let doc = package.xml_mut(&part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空の styles.xml"))?;
    let none_blocks = HashMap::new();
    let none_pictures = HashMap::new();
    let none_added = HashMap::new();
    let none_svg = HashSet::new();
    let none_links = HashMap::new();
    let mut writer = Writer { doc, pristine: &pristine, map, part: &part, old_blocks: &none_blocks, new_blocks: &none_blocks, pictures: &none_pictures, nodes: HashMap::new(), added: &none_added, svg_media: &none_svg, empty_parent: None, link_rels: &none_links, written: HashMap::new(), shape_nodes: HashMap::new(), shape_olds: HashMap::new(), shape_ranks: HashMap::new(), changed_picts: HashMap::new(), picture_twins: HashMap::new(), math_ole_twins: HashMap::new(), gone_controls: None, moved_controls: HashMap::new(), ole_edits: Vec::new(), ole_error: None, old_shape_groups: &[], new_shape_groups: &[], ids: ParaIds::default(), rtl_by_default: false, styles: new, box_lists: &std::cell::RefCell::default() };
    if old_defaults_run != new.defaults_run {
        let defaults = writer.ensure(root, "docDefaults", &["docDefaults", "latentStyles", "style"]);
        let run_default = writer.ensure(defaults, "rPrDefault", &["rPrDefault", "pPrDefault"]);
        writer.run_props(run_default, &old_defaults_run, &None, &new.defaults_run, &None, false);
    }
    // With a `w:docDefaults` that has no `w:pPrDefault`, the paragraphs' defaults are the Word's that opens it: the ones shown are written, an empty one where they are the specification's.
    if created {
        let defaults = writer.ensure(root, "docDefaults", &["docDefaults", "latentStyles", "style"]);
        let paragraph_default = writer.ensure(defaults, "pPrDefault", &["rPrDefault", "pPrDefault"]);
        if new.defaults_para != ibis_doc_model::ParaFormat::default() {
            writer.ensure(paragraph_default, "pPr", &["pPr"]);
            let shown = FlowParagraph { direct: new.defaults_para.clone(), ..FlowParagraph::default() };
            writer.paragraph_props(paragraph_default, &FlowParagraph::default(), &shown)?;
        }
    }
    let element_of = |doc: &XmlDocument, id: &str| doc.children_named(root, "style").find(|&e| doc.attr(e, "w:styleId") == Some(id));
    // A part made here has none of the styles yet: each is written, the ones the document had as read too (Word's own Normal of a document without a styles part, `read`).
    let empty_styles = std::collections::BTreeMap::new();
    let old_styles = if created { &empty_styles } else { &old.styles };
    for (id, style) in &new.styles {
        let was = old_styles.get(id);
        if was == Some(style) {
            continue;
        }
        let node = match was {
            Some(was) => {
                if was.kind != style.kind || was.name != style.name {
                    return Err(unsupported("スタイルの種類・名前の変更"));
                }
                let e = element_of(writer.doc, id).ok_or_else(|| unsupported("元の場所が分からないスタイルの変更"))?;
                // 基準のスタイル・次の段落のスタイル (fix).
                if was.based_on != style.based_on {
                    writer.val(e, "basedOn", style.based_on.as_deref(), STYLE_ORDER);
                }
                if was.next != style.next {
                    writer.val(e, "next", style.next.as_deref(), STYLE_ORDER);
                }
                if was.auto_update != style.auto_update {
                    writer.toggle(e, &["autoRedefine"], style.auto_update.then_some(true), STYLE_ORDER);
                }
                e
            }
            None => {
                let e = writer.doc.append_element(root, "w:style");
                writer.doc.detach(e);
                match writer.doc.children_named(root, "style").last() {
                    Some(last) => writer.doc.insert_after(last, e),
                    None => {
                        let end = writer.doc.children(root).len();
                        writer.doc.insert(root, end, e);
                    }
                }
                let kind = match style.kind {
                    StyleKind::Paragraph => "paragraph",
                    StyleKind::Character => "character",
                    StyleKind::Table => "table",
                    StyleKind::Numbering => "numbering",
                };
                writer.doc.set_attr(e, "w:type", kind);
                // The default paragraph style (Normal): without one Word turns widow control off for the whole document (`widow_control_default_off`).
                if style.kind == StyleKind::Paragraph && new.default_paragraph.as_deref() == Some(id.as_str()) {
                    writer.doc.set_attr(e, "w:default", "1");
                }
                writer.doc.set_attr(e, "w:styleId", id);
                writer.val(e, "name", Some(&style.name), STYLE_ORDER);
                writer.val(e, "basedOn", style.based_on.as_deref(), STYLE_ORDER);
                writer.val(e, "next", style.next.as_deref(), STYLE_ORDER);
                if style.auto_update {
                    writer.toggle(e, &["autoRedefine"], Some(true), STYLE_ORDER);
                }
                if let Some(priority) = style.ui_priority {
                    writer.val(e, "uiPriority", Some(&priority.to_string()), STYLE_ORDER);
                }
                if style.name.starts_with("toc ") || style.name == "caption" {
                    writer.toggle(e, &["unhideWhenUsed"], Some(true), STYLE_ORDER);
                }
                if style.quick {
                    writer.toggle(e, &["qFormat"], Some(true), STYLE_ORDER);
                }
                e
            }
        };
        let empty = ibis_doc_model::FlowStyle::default();
        let was = was.unwrap_or(&empty);
        if let Some(num_id) = style.num_id {
            let ppr = writer.ensure(node, "pPr", STYLE_ORDER);
            let numpr = writer.ensure(ppr, "numPr", &["pStyle", "keepNext", "keepLines", "pageBreakBefore", "framePr", "widowControl", "numPr"]);
            let numid_el = writer.ensure(numpr, "numId", &["ilvl", "numId"]);
            writer.doc.set_attr(numid_el, "w:val", &num_id.to_string());
        }
        if was.para != style.para {
            writer.ensure(node, "pPr", STYLE_ORDER);
            let a = FlowParagraph { direct: was.para.clone(), ..FlowParagraph::default() };
            let b = FlowParagraph { direct: style.para.clone(), ..FlowParagraph::default() };
            writer.paragraph_props(node, &a, &b)?;
        }
        if was.run != style.run {
            let rpr = writer.ensure(node, "rPr", STYLE_ORDER);
            writer.run_props(node, &was.run, &None, &style.run, &None, false);
            if !writer.doc.elements(rpr).any(|_| true) {
                writer.doc.detach(rpr);
            }
        }
    }
    Ok(())
}

/// The `mc:AlternateContent`s in `parent` (a list level, a section's notes) with a `w:numFmt` in them: a format Word writes by a pattern (001, 002…).
fn number_format_alternates(doc: &XmlDocument, parent: NodeId) -> Vec<NodeId> {
    doc.children_named(parent, "AlternateContent")
        .filter(|&a| doc.descendants(a).into_iter().any(|n| doc.is_element(n) && doc.local_name(n) == "numFmt"))
        .collect()
}

/// A list level's `w:numFmt`, in its place (after `w:start`). A custom format (`001, 002…`) is written as Word writes it: in an `mc:AlternateContent` with a plain number
/// beside it. What the level had, in one or not, goes: one left would be what Word shows (K0360).
fn write_number_format(doc: &mut XmlDocument, lvl: NodeId, format: &str) {
    let pattern = format.strip_prefix(ibis_doc_model::flow::CUSTOM_NUMBER_FORMAT);
    for old in number_format_alternates(doc, lvl) {
        doc.detach(old);
    }
    let own = doc.children_named(lvl, "numFmt").next();
    if let (Some(own), None) = (own, pattern) {
        doc.remove_attr(own, "w:format");
        doc.set_attr(own, "w:val", format);
        return;
    }
    if let Some(own) = own {
        doc.detach(own);
    }
    let new = if let Some(pattern) = pattern {
        let new = doc.append_element(lvl, "mc:AlternateContent");
        doc.set_attr(new, "xmlns:mc", MC_NS);
        let choice = doc.append_element(new, "mc:Choice");
        // `Requires` names a prefix, which is declared where it is used.
        doc.set_attr(choice, "xmlns:w14", W14_NS);
        doc.set_attr(choice, "Requires", "w14");
        let custom = doc.append_element(choice, "w:numFmt");
        doc.set_attr(custom, "w:val", "custom");
        doc.set_attr(custom, "w:format", pattern);
        let fallback = doc.append_element(new, "mc:Fallback");
        let plain = doc.append_element(fallback, "w:numFmt");
        doc.set_attr(plain, "w:val", "decimal");
        new
    } else {
        let new = doc.append_element(lvl, "w:numFmt");
        doc.set_attr(new, "w:val", format);
        new
    };
    doc.detach(new);
    let start = doc.children_named(lvl, "start").last();
    match start {
        Some(start) => doc.insert_after(start, new),
        None => doc.insert(lvl, 0, new),
    }
}

fn write_numbering(package: &mut Package, map: &SourceMap, old: &ibis_doc_model::Numbering, new: &ibis_doc_model::Numbering, current: &Presentation) -> Result<(), Error> {
    // A list definition changed: only its levels' number format, number
    // text and what follows the number (番号の書式・番号の後) are written
    // into the existing definition; anything else is not saved yet.
    let only_formats = |a: &ibis_doc_model::AbstractList, b: &ibis_doc_model::AbstractList| {
        a.levels.len() == b.levels.len()
            && a.levels.iter().zip(&b.levels).all(|(x, y)| ibis_doc_model::ListLevel { format: y.format.clone(), text: y.text.clone(), suffix: y.suffix, run: y.run.clone(), ..x.clone() } == *y)
            && (a.num_style_link == b.num_style_link || a.num_style_link.is_none() || b.num_style_link.is_none())
    };
    let mut patched: Vec<(u32, &ibis_doc_model::AbstractList, &ibis_doc_model::AbstractList)> = Vec::new();
    for (id, a) in &old.abstracts {
        match new.abstracts.get(id) {
            Some(b) if b == a => {}
            Some(b) if only_formats(a, b) => patched.push((*id, a, b)),
            _ => return Err(unsupported("リストの定義の変更")),
        }
    }
    if old.nums.iter().any(|(id, n)| new.nums.get(id) != Some(n)) {
        return Err(unsupported("リストの定義の変更"));
    }
    let main = map.body_part.clone();
    let existing = package.relationships(&main)?.into_iter().find(|r| crate::package::rel_kind_eq(&r.kind, NUMBERING_REL) && !r.external).and_then(|r| r.target_part(&main));
    let part = match existing {
        Some(part) => part,
        None => {
            let dir = main.rsplit_once('/').map_or("", |(d, _)| d);
            let part = if dir.is_empty() { "numbering.xml".to_string() } else { format!("{dir}/numbering.xml") };
            let mut doc = XmlDocument::new_with_declaration();
            let root = doc.append_element(XmlDocument::ROOT, "w:numbering");
            doc.set_attr(root, "xmlns:w", W_NS);
            package.set_xml(&part, doc);
            package.set_override(&part, NUMBERING_TYPE)?;
            package.add_relationship(&main, NUMBERING_REL, "numbering.xml", false)?;
            part
        }
    };
    // The pictures of new picture bullets: their media parts, related from the numbering part.
    let mut new_pictures: Vec<(u32, String, Option<ibis_doc_model::EmuSize>)> = Vec::new();
    for (id, (media_id, size)) in new.pic_bullets.iter().filter(|(id, _)| !old.pic_bullets.contains_key(id)) {
        let media = current.media(*media_id).ok_or_else(|| unsupported("図の箇条書きの画像"))?;
        let rid = add_media(package, &part, media)?;
        new_pictures.push((*id, rid, *size));
    }
    let doc = package.xml_mut(&part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空の numbering.xml への追加"))?;
    let w = |local: &str| format!("w:{local}");
    // The picture bullets come before the list definitions.
    for (id, rid, size) in new_pictures {
        let bullet = doc.append_element(root, &w("numPicBullet"));
        doc.detach(bullet);
        let first = doc.children_named(root, "abstractNum").next();
        let anchor = doc.children_named(root, "numPicBullet").last();
        match (anchor, first) {
            (Some(l), _) => doc.insert_after(l, bullet),
            (None, Some(f)) => doc.insert_before(f, bullet),
            (None, None) => {
                let end = doc.children(root).len();
                doc.insert(root, end, bullet);
            }
        }
        doc.set_attr(bullet, "w:numPicBulletId", &id.to_string());
        let pict = doc.append_element(bullet, &w("pict"));
        let shape = doc.append_element(pict, "v:shape");
        doc.set_attr(shape, "xmlns:v", "urn:schemas-microsoft-com:vml");
        doc.set_attr(shape, "xmlns:o", "urn:schemas-microsoft-com:office:office");
        doc.set_attr(shape, "xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships");
        doc.set_attr(shape, "id", &format!("_x0000_i{}", 1025 + id));
        doc.set_attr(shape, "type", "#_x0000_t75");
        doc.set_attr(shape, "o:bullet", "t");
        let (cx, cy) = size.map_or((9.0, 9.0), |s| (s.width as f64 / 12_700.0, s.height as f64 / 12_700.0));
        doc.set_attr(shape, "style", &format!("width:{cx}pt;height:{cy}pt"));
        let image = doc.append_element(shape, "v:imagedata");
        doc.set_attr(image, "r:id", &rid);
        doc.set_attr(image, "o:title", "");
    }
    for (id, a, b) in patched {
        let id_text = id.to_string();
        let Some(node) = doc.children_named(root, "abstractNum").find(|&n| doc.attr(n, "w:abstractNumId") == Some(id_text.as_str())) else {
            return Err(unsupported("リストの定義の変更"));
        };
        if a.num_style_link != b.num_style_link {
            let found = doc.children_named(node, "numStyleLink").next();
            match (&b.num_style_link, found) {
                (Some(link), Some(e)) => doc.set_attr(e, "w:val", link),
                (Some(link), None) => {
                    let first_lvl = doc.children_named(node, "lvl").next();
                    let e = doc.append_element(node, &w("numStyleLink"));
                    doc.detach(e);
                    doc.set_attr(e, "w:val", link);
                    match first_lvl {
                        Some(first) => doc.insert_before(first, e),
                        None => {
                            let end = doc.children(node).len();
                            doc.insert(node, end, e);
                        }
                    }
                }
                (None, Some(e)) => doc.detach(e),
                (None, None) => {}
            }
        }
        for (l, (x, y)) in a.levels.iter().zip(&b.levels).enumerate() {
            if x == y {
                continue;
            }
            let l_text = l.to_string();
            let Some(lvl) = doc.children_named(node, "lvl").find(|&n| doc.attr(n, "w:ilvl") == Some(l_text.as_str())) else {
                return Err(unsupported("リストの定義の変更"));
            };
            // CT_Lvl: start, numFmt, lvlRestart, pStyle, isLgl, suff, lvlText, …
            let set = |doc: &mut XmlDocument, name: &str, value: Option<&str>, after: &[&str]| {
                let found = doc.children_named(lvl, name).next();
                match (found, value) {
                    (Some(e), Some(v)) => doc.set_attr(e, "w:val", v),
                    (Some(e), None) => doc.detach(e),
                    (None, Some(v)) => {
                        let e = doc.append_element(lvl, &format!("w:{name}"));
                        doc.detach(e);
                        doc.set_attr(e, "w:val", v);
                        match doc.elements(lvl).filter(|&c| after.contains(&doc.local_name(c))).last() {
                            Some(prev) => doc.insert_after(prev, e),
                            None => doc.insert(lvl, 0, e),
                        }
                    }
                    (None, None) => {}
                }
            };
            if x.format != y.format {
                write_number_format(doc, lvl, &y.format);
            }
            if x.lvl_restart != y.lvl_restart {
                let v = y.lvl_restart.map(|n| n.to_string());
                set(doc, "lvlRestart", v.as_deref(), &["start", "numFmt"]);
            }
            if x.is_lgl != y.is_lgl {
                set(doc, "isLgl", y.is_lgl.then_some("1"), &["start", "numFmt", "lvlRestart", "pStyle"]);
            }
            if x.suffix != y.suffix {
                let v = match y.suffix {
                    ibis_doc_model::ListSuffix::Tab => None,
                    ibis_doc_model::ListSuffix::Space => Some("space"),
                    ibis_doc_model::ListSuffix::Nothing => Some("nothing"),
                };
                set(doc, "suff", v, &["start", "numFmt", "lvlRestart", "pStyle", "isLgl"]);
            }
            // A bullet of a symbol typeface (Word's bullets: Wingdings' code, U+F0A7 and the like) is written as the code in that typeface;
            // the level's text is the Unicode character that stands in for it where the typeface is missing (#142).
            let written = |l: &ibis_doc_model::ListLevel| -> (String, Option<String>) {
                match &l.symbol {
                    Some((face, code)) if l.format == "bullet" => (code.to_string(), Some(face.clone())),
                    _ => (l.text.clone(), l.run.font.clone()),
                }
            };
            let ((x_text, x_font), (y_text, y_font)) = (written(x), written(y));
            if x_text != y_text {
                set(doc, "lvlText", Some(&y_text), &["start", "numFmt", "lvlRestart", "pStyle", "isLgl", "suff"]);
            }
            let y = &ibis_doc_model::ListLevel { run: ibis_doc_model::RunFormat { font: y_font.clone(), ..y.run.clone() }, ..y.clone() };
            let x = &ibis_doc_model::ListLevel { run: ibis_doc_model::RunFormat { font: x_font, ..x.run.clone() }, ..x.clone() };
            if x.run.font != y.run.font {
                let existing_rpr = doc.children_named(lvl, "rPr").next();
                match (&y.run.font, existing_rpr) {
                    (Some(f), Some(rpr)) => {
                        let existing_rf = doc.children_named(rpr, "rFonts").next();
                        let rfonts = match existing_rf {
                            Some(rf) => rf,
                            None => doc.append_element(rpr, &w("rFonts")),
                        };
                        doc.set_attr(rfonts, "w:ascii", f);
                        doc.set_attr(rfonts, "w:hAnsi", f);
                        doc.set_attr(rfonts, "w:hint", "default");
                    }
                    (Some(f), None) => {
                        let rpr = doc.append_element(lvl, &w("rPr"));
                        let rfonts = doc.append_element(rpr, &w("rFonts"));
                        doc.set_attr(rfonts, "w:ascii", f);
                        doc.set_attr(rfonts, "w:hAnsi", f);
                        doc.set_attr(rfonts, "w:hint", "default");
                    }
                    (None, Some(rpr)) => {
                        let existing_rf = doc.children_named(rpr, "rFonts").next();
                        if let Some(rf) = existing_rf {
                            doc.detach(rf);
                        }
                    }
                    (None, None) => {}
                }
            }
        }
    }
    let write_lvl = |doc: &mut XmlDocument, parent: NodeId, ilvl: u32, level: &ibis_doc_model::ListLevel| {
        let lvl = doc.append_element(parent, &w("lvl"));
        doc.set_attr(lvl, "w:ilvl", &ilvl.to_string());
        let start = doc.append_element(lvl, &w("start"));
        doc.set_attr(start, "w:val", &level.start.to_string());
        write_number_format(doc, lvl, &level.format);
        if let Some(restart) = level.lvl_restart {
            let e = doc.append_element(lvl, &w("lvlRestart"));
            doc.set_attr(e, "w:val", &restart.to_string());
        }
        if level.is_lgl {
            doc.append_element(lvl, &w("isLgl"));
        }
        if level.suffix != ibis_doc_model::ListSuffix::Tab {
            let e = doc.append_element(lvl, &w("suff"));
            doc.set_attr(e, "w:val", if level.suffix == ibis_doc_model::ListSuffix::Space { "space" } else { "nothing" });
        }
        let text = doc.append_element(lvl, &w("lvlText"));
        // A symbol typeface's bullet: its code (see the changed levels above, #142).
        match &level.symbol {
            Some((_, code)) if level.format == "bullet" => doc.set_attr(text, "w:val", &code.to_string()),
            _ => doc.set_attr(text, "w:val", &level.text),
        }
        if let Some(picture) = level.pic_bullet {
            let e = doc.append_element(lvl, &w("lvlPicBulletId"));
            doc.set_attr(e, "w:val", &picture.to_string());
        }
        let jc = doc.append_element(lvl, &w("lvlJc"));
        doc.set_attr(jc, "w:val", match level.align {
            ibis_doc_model::FlowAlign::Center => "center",
            ibis_doc_model::FlowAlign::Right => "right",
            _ => "left",
        });
        let ppr = doc.append_element(lvl, &w("pPr"));
        let ind = doc.append_element(ppr, &w("ind"));
        if let Some(left) = level.para.left {
            doc.set_attr(ind, "w:left", &(left / 635).to_string());
        }
        match level.para.first_line {
            Some(v) if v < 0 => doc.set_attr(ind, "w:hanging", &(-v / 635).to_string()),
            Some(v) => doc.set_attr(ind, "w:firstLine", &(v / 635).to_string()),
            None => {}
        }
        let symbol_face = level.symbol.as_ref().filter(|_| level.format == "bullet").map(|(face, _)| face);
        if let Some(font) = symbol_face.or(level.run.font.as_ref()) {
            let rpr = doc.append_element(lvl, &w("rPr"));
            let rfonts = doc.append_element(rpr, &w("rFonts"));
            doc.set_attr(rfonts, "w:ascii", font);
            doc.set_attr(rfonts, "w:hAnsi", font);
            doc.set_attr(rfonts, "w:hint", "default");
        }
    };
    for (id, list) in new.abstracts.iter().filter(|(id, _)| !old.abstracts.contains_key(id)) {
        // After the last list definition (they come before the lists).
        let last = doc.children_named(root, "abstractNum").last();
        let first_num = doc.children_named(root, "num").next();
        let a = doc.append_element(root, &w("abstractNum"));
        doc.detach(a);
        match (last, first_num) {
            (Some(l), _) => doc.insert_after(l, a),
            (None, Some(n)) => doc.insert_before(n, a),
            (None, None) => {
                let end = doc.children(root).len();
                doc.insert(root, end, a);
            }
        }
        doc.set_attr(a, "w:abstractNumId", &id.to_string());
        let t = doc.append_element(a, &w("multiLevelType"));
        doc.set_attr(t, "w:val", "hybridMultilevel");
        if let Some(link) = &list.style_link {
            let sl = doc.append_element(a, &w("styleLink"));
            doc.set_attr(sl, "w:val", link);
        }
        if let Some(link) = &list.num_style_link {
            let nsl = doc.append_element(a, &w("numStyleLink"));
            doc.set_attr(nsl, "w:val", link);
        }
        for (l, level) in list.levels.iter().enumerate() {
            write_lvl(doc, a, l as u32, level);
        }
    }
    for (id, num) in new.nums.iter().filter(|(id, _)| !old.nums.contains_key(id)) {
        let last = doc.children_named(root, "num").last();
        let n = doc.append_element(root, &w("num"));
        doc.detach(n);
        match last.or_else(|| doc.children_named(root, "abstractNum").last()) {
            Some(l) => doc.insert_after(l, n),
            None => {
                let end = doc.children(root).len();
                doc.insert(root, end, n);
            }
        }
        doc.set_attr(n, "w:numId", &id.to_string());
        let a = doc.append_element(n, &w("abstractNumId"));
        doc.set_attr(a, "w:val", &num.abstract_id.to_string());
        // 番号の振り直し・開始番号・レベル上書き: where the list starts again or overrides a level.
        let mut override_levels: std::collections::BTreeSet<u32> = num.start_overrides.keys().copied().collect();
        override_levels.extend(num.level_overrides.keys().copied());
        for level in override_levels {
            let o = doc.append_element(n, &w("lvlOverride"));
            doc.set_attr(o, "w:ilvl", &level.to_string());
            if let Some(start) = num.start_overrides.get(&level) {
                let v = doc.append_element(o, &w("startOverride"));
                doc.set_attr(v, "w:val", &start.to_string());
            }
            if let Some(lvl) = num.level_overrides.get(&level) {
                write_lvl(doc, o, level, lvl);
            }
        }
    }
    Ok(())
}

ibis_tls::thread_local! {
    /// The relationships of the new charts' parts (by shape id), for the part being written.
    static NEW_CHART_RELS: std::cell::RefCell<HashMap<u64, String>> = std::cell::RefCell::new(HashMap::new());
}

/// The charts (shape ids and charts) in `blocks` (tables' too).
// limit-ok: walks the document model, whose tables nest at most `MAX_TABLE_NESTING` (readers and commands keep to it)
pub(crate) fn charts_in<'a>(blocks: &'a [Block], out: &mut Vec<(ibis_doc_model::ShapeId, &'a ibis_doc_model::Chart)>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                for r in &p.runs {
                    if let FlowRunKind::Shape(shape) = &r.kind && let ShapeKind::Chart(chart) = &shape.kind {
                        out.push((shape.id, chart));
                    }
                }
            }
            Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).for_each(|c| charts_in(&c.blocks, out)),
        }
    }
}

/// The chart part the file's chart `id` (in `old`, the blocks as read) shows: found from the `c:chart` of its drawing.
pub(crate) fn existing_chart_part(package: &Package, map: &SourceMap, old: &[Block], id: ibis_doc_model::ShapeId) -> Result<String, Error> {
    // limit-ok: walks the document model, whose tables nest at most `MAX_TABLE_NESTING` (readers and commands keep to it)
    fn find(blocks: &[Block], id: ibis_doc_model::ShapeId) -> Option<(u32, usize)> {
        for b in blocks {
            match b {
                Block::Paragraph(p) => {
                    if let Some(i) = atoms(p).iter().position(|a| matches!(&a.0, AtomKey::Shape(s) if s.id == id && matches!(s.kind, ShapeKind::Chart(_)))) {
                        return Some((p.id, i));
                    }
                }
                Block::Table(t) => {
                    if let Some(found) = t.rows.iter().flat_map(|r| &r.cells).find_map(|c| find(&c.blocks, id)) {
                        return Some(found);
                    }
                }
            }
        }
        None
    }
    let fail = || unsupported("このグラフの変更");
    let (para, index) = find(old, id).ok_or_else(fail)?;
    let source = map.paragraphs.get(&para).ok_or_else(fail)?;
    let AtomSource::InRun { node, .. } = source.atoms.get(index).ok_or_else(fail)? else { return Err(fail()) };
    let doc = package.xml(&source.part)?;
    let mut at = doc.by_path(&source.path).ok_or_else(fail)?;
    for &i in node {
        at = doc.elements(at).nth(i as usize).ok_or_else(fail)?;
    }
    let reference = doc.descendants(at).into_iter().find(|&n| doc.is_element(n) && doc.local_name(n) == "chart").ok_or_else(fail)?;
    let rid = doc.attributes(reference).iter().find(|a| a.name.ends_with(":id") && !a.name.starts_with("xmlns")).map(|a| a.value.clone()).ok_or_else(fail)?;
    package.relationships(&source.part)?.into_iter().find(|r| r.id == rid).and_then(|r| r.target_part(&source.part)).ok_or_else(fail)
}

/// The chart part of the `ordinal`th chart (in document order) of the document `package` was read as (`flow`).
pub(crate) fn chart_part_by_ordinal(package: &Package, map: &SourceMap, flow: &ibis_doc_model::FlowDocument, ordinal: usize) -> Result<String, Error> {
    let mut charts = Vec::new();
    charts_in(&flow.body, &mut charts);
    let (id, _) = charts.get(ordinal).ok_or_else(|| unsupported("このグラフの変更"))?;
    existing_chart_part(package, map, &flow.body, *id)
}

/// The media of the pictures in `blocks` (tables' too).
// limit-ok: walks the document model, whose tables nest at most `MAX_TABLE_NESTING` (readers and commands keep to it)
fn pictures_in(blocks: &[Block], out: &mut std::collections::BTreeSet<MediaId>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                for r in &p.runs {
                    match &r.kind {
                        FlowRunKind::Picture { media, .. } | FlowRunKind::PictureControl { media, .. } => {
                            out.insert(*media);
                        }
                        FlowRunKind::Math { ole: Some(ole), .. } => {
                            if let Some((media, _)) = ole.preview {
                                out.insert(media);
                            }
                        }
                        FlowRunKind::Shape(shape) => {
                            if let ShapeKind::Picture(pic) = &shape.kind {
                                out.insert(pic.media);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Block::Table(t) => {
                for row in &t.rows {
                    for cell in &row.cells {
                        pictures_in(&cell.blocks, out);
                    }
                }
            }
        }
    }
}

/// Every shape in `blocks` (tables' too).
// limit-ok: walks the document model, whose tables nest at most `MAX_TABLE_NESTING` (readers and commands keep to it)
fn shapes_in<'a>(blocks: &'a [Block], out: &mut Vec<&'a Shape>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => out.extend(p.runs.iter().filter_map(|r| if let FlowRunKind::Shape(shape) = &r.kind { Some(shape.as_ref()) } else { None })),
            Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).for_each(|c| shapes_in(&c.blocks, out)),
        }
    }
}

const IMAGE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

/// A new media part (`word/media/imageN.ext`) with `media`'s bytes, related
/// from `part`; its relationship's id. A WebP picture is written as PNG (Office reads no WebP); one of a kind that is not known, as the bytes it is: a document with one
/// can be saved, and loses nothing.
fn add_media(package: &mut Package, part: &str, media: &ibis_doc_model::Media) -> Result<String, Error> {
    use ibis_doc_model::MediaFormat::*;
    let png = (media.format == Webp).then(|| crate::epub::webp_as_png(&media.data)).flatten();
    let (ext, content_type) = match media.format {
        _ if png.is_some() => ("png", "image/png"),
        Png => ("png", "image/png"),
        Jpeg => ("jpeg", "image/jpeg"),
        Gif => ("gif", "image/gif"),
        Bmp => ("bmp", "image/bmp"),
        Tiff => ("tiff", "image/tiff"),
        Emf => ("emf", "image/x-emf"),
        Wmf => ("wmf", "image/x-wmf"),
        Svg => ("svg", "image/svg+xml"),
        Webp => ("webp", "image/webp"),
        _ => ("bin", "application/octet-stream"),
    };
    let dir = part.rsplit_once('/').map_or("", |(d, _)| d);
    let prefix = if dir.is_empty() { String::new() } else { format!("{dir}/") };
    let n = (1..).find(|n| !package.contains(&format!("{prefix}media/image{n}.{ext}"))).expect("a free name");
    let name = format!("{prefix}media/image{n}.{ext}");
    match png {
        Some(png) => package.set_bytes(&name, png),
        None => package.set_bytes(&name, media.data.clone()),
    }
    package.set_override(&name, content_type)?;
    Ok(package.add_relationship(part, IMAGE_REL, &format!("media/image{n}.{ext}"), false)?)
}

const HYPERLINK_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";
const SUBDOC_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/subDocument";

/// The targets of the subdocuments (`w:subDoc`) in `blocks`.
// limit-ok: walks the document model, whose tables nest at most `MAX_TABLE_NESTING` (readers and commands keep to it)
fn subdocs_in(blocks: &[Block], out: &mut std::collections::BTreeSet<String>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                if let Some(sub) = &p.subdoc && !sub.target.is_empty() {
                    out.insert(sub.target.clone());
                }
            }
            Block::Table(t) => {
                for row in &t.rows {
                    for cell in &row.cells {
                        subdocs_in(&cell.blocks, out);
                    }
                }
            }
        }
    }
}

/// The addresses of the links in `blocks` (tables' too).
// limit-ok: walks the document model, whose tables nest at most `MAX_TABLE_NESTING` (readers and commands keep to it)
fn links_in(blocks: &[Block], out: &mut std::collections::BTreeSet<String>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                for r in &p.runs {
                    if let Some(Link::Url(u)) = &r.link {
                        out.insert(u.clone());
                    }
                }
            }
            Block::Table(t) => {
                for row in &t.rows {
                    for cell in &row.cells {
                        links_in(&cell.blocks, out);
                    }
                }
            }
        }
    }
}

fn paragraph_border_name(style: ibis_doc_model::BorderStyle) -> &'static str {
    style.ooxml()
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// 原稿用紙設定 in header `part`: Word's own (a run with a `Genko:…` drawing) taken out, `genko` (if any) put at the end of the
/// header's first paragraph as Word writes it (one drawing anchored to the page at the text area's corner: a group of rectangles
/// and lines, or for 外枠付き a single rectangle).
fn write_genko(package: &mut Package, part: &str, genko: Option<&ibis_doc_model::GenkoPaper>, page: &ibis_doc_model::PageSetup, index: usize) -> Result<(), Error> {
    let doc = package.xml_mut(part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空のヘッダーのパーツ"))?;
    let old: Vec<NodeId> = doc
        .descendants(root)
        .into_iter()
        .filter(|&n| doc.is_element(n) && doc.local_name(n) == "docPr" && doc.attr(n, "name").is_some_and(|name| name.starts_with("Genko:")))
        .collect();
    for pr in old {
        let mut run = doc.parent(pr);
        while let Some(r) = run {
            if doc.is_element(r) && doc.local_name(r) == "r" && crate::package::is_word_ns(doc.namespace(r)) {
                break;
            }
            run = doc.parent(r);
        }
        if let Some(r) = run {
            doc.detach(r);
        }
    }
    let Some(g) = genko else { return Ok(()) };
    let para = doc.descendants(root).into_iter().find(|&n| doc.is_element(n) && doc.local_name(n) == "p" && crate::package::is_word_ns(doc.namespace(n)));
    let para = match para {
        Some(p) => p,
        None => {
            let prefix = lookup_word_prefix(doc, root).unwrap_or_else(|| "w".into());
            doc.append_element(root, &format!("{prefix}:p"))
        }
    };
    let xml = genko_xml(g, page, 0x0A00_0000 + index as u64 * 1000);
    let fragment = XmlDocument::parse(xml.as_bytes()).map_err(|_| unsupported("原稿用紙の XML"))?;
    let run = fragment.root_element().ok_or_else(|| unsupported("原稿用紙の XML"))?;
    let node = doc.import(&fragment, run);
    let at = doc.children(para).len();
    doc.insert(para, at, node);
    Ok(())
}

/// The run of a 原稿用紙 (see [`write_genko`]); `id` is the first of the numbers the drawing and its parts use. The .odt reader writes the same run into the headers of the .docx it makes (K0135 T22).
pub fn genko_xml(g: &ibis_doc_model::GenkoPaper, page: &ibis_doc_model::PageSetup, id: u64) -> String {
    use ibis_doc_model::GenkoPart;
    let vertical = page.direction == ibis_doc_model::CellDirection::TbRl;
    let left = page.left + if page.gutter_at_top { 0 } else { page.gutter };
    let top = page.top + if page.gutter_at_top { page.gutter } else { 0 };
    let width = (page.size.width - left - page.right).max(1);
    let height = (page.size.height - top - page.bottom).max(1);
    let color = format!("{:06X}", g.color.0 & 0xFF_FF_FF);
    let shape = |n: u64, part: &GenkoPart| -> String {
        let (geometry, x, y, w, h, line_w, fill_gap) = match *part {
            GenkoPart::Rect { x, y, w, h, thick, fill_gap } => ("rect", x, y, w, h, if thick { 12_700 } else { 6_350 }, fill_gap),
            GenkoPart::Line { x, y, w, h } => ("line", x, y, w, h, 6_350, false),
        };
        // Word 365 fills the `m + 1` inter-line gap strips with opaque white (`FFFFFF`, no `a:alpha`) so they
        // mask the underlying character dividers, while character strips and the outer frame stay transparent (#326).
        let fill = if geometry != "rect" {
            ""
        } else if fill_gap {
            r#"<a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill>"#
        } else {
            r#"<a:solidFill><a:srgbClr val="FFFFFF"><a:alpha val="0"/></a:srgbClr></a:solidFill>"#
        };
        format!(
            r#"<wps:wsp><wps:cNvPr id="{n}" name="{name} {n}"/><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="{geometry}"><a:avLst/></a:prstGeom>{fill}<a:ln w="{line_w}"><a:solidFill><a:srgbClr val="{color}"/></a:solidFill></a:ln></wps:spPr><wps:bodyPr/></wps:wsp>"#,
            name = if geometry == "rect" { "Rectangle" } else { "Line" },
        )
    };
    let parts = g.parts(width, height, vertical);
    let single = g.style == ibis_doc_model::GenkoStyle::Frame;
    let (requires, uri, content) = if single {
        ("wps", "http://schemas.microsoft.com/office/word/2010/wordprocessingShape", shape(id + 1, &parts[0]))
    } else {
        let shapes: String = parts.iter().enumerate().map(|(i, p)| shape(id + 1 + i as u64, p)).collect();
        (
            "wpg",
            "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup",
            format!(r#"<wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{width}" cy="{height}"/><a:chOff x="0" y="0"/><a:chExt cx="{width}" cy="{height}"/></a:xfrm></wpg:grpSpPr>{shapes}</wpg:wgp>"#),
        )
    };
    format!(
        r#"<w:r xmlns:w="{W_NS}" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup"><w:rPr><w:noProof/></w:rPr><mc:AlternateContent><mc:Choice Requires="{requires}"><w:drawing><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="251659264" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>{left}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>{top}</wp:posOffset></wp:positionV><wp:extent cx="{width}" cy="{height}"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/><wp:docPr id="{id}" name="{name}"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="{uri}">{content}</a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice></mc:AlternateContent></w:r>"#,
        name = xml_escape(&g.name(vertical)),
    )
}

/// The way the text of a shape runs (`wps:bodyPr/@vert`).
fn body_vertical(body: &ibis_doc_model::TextBody) -> &'static str {
    match body.sideways.rem_euclid(21_600_000) {
        5_400_000 => "vert",
        16_200_000 => "vert270",
        _ if body.vertical => body.vertical_kind.ooxml(),
        _ => "horz",
    }
}

/// The look of a floating picture, or of one in a group.
fn picture_shape_look(shape: &Shape, pic: &ibis_doc_model::Picture) -> ibis_doc_model::PictureLook {
    ibis_doc_model::PictureLook {
        rotation: shape.rotation,
        flip_h: shape.flip_h,
        flip_v: shape.flip_v,
        crop: pic.crop,
        stroke: pic.stroke.clone(),
        luminance: pic.luminance,
        duotone: pic.duotone,
        alt_text: pic.alt_text.clone(),
        decorative: pic.decorative,
        name: pic.name.clone(),
        linked_file: None,
        soft_edge: pic.soft_edge,
        shadow: pic.shadow,
        reflection: pic.reflection.clone(),
        clear: pic.clear,
        effects: pic.effects,
        geometry: pic.cut_to(),
        effect_extent: [0; 4],
    }
}

/// A length in points, as Word writes them in VML.
fn vml_points(emu: i64) -> String {
    let v = format!("{:.2}", emu as f64 / 12_700.0);
    format!("{}pt", v.trim_end_matches('0').trim_end_matches('.'))
}

/// What an old drawing (`w:pict`) is after an edit (`Writer::changed_pict`).
struct ChangedPict {
    node: NodeId,
    /// The first of its shapes that is still in it, where it is written; `None`: nothing of it is.
    first: Option<ibis_doc_model::ShapeId>,
    /// None of the shapes read is in it, but some that are not read are: it is written before the first that is a drawing of its own.
    rest: bool,
    /// The shapes that are drawings of their own now, with their old elements.
    apart: HashMap<ibis_doc_model::ShapeId, Option<NodeId>>,
}

/// A shape of an old drawing (`w:pict`): its element, and how many EMU a unit of the group it is in is (across, down).
struct VmlShapeAt {
    node: NodeId,
    scale: Option<(f64, f64)>,
}

/// The shapes of an old drawing in the order they are read in (`Reader::vml_collect_elements`).
fn vml_shapes_in(doc: &XmlDocument, pict: NodeId) -> Vec<VmlShapeAt> {
    // limit-ok: groups nest at most 16 deep, as they are read
    fn walk(doc: &XmlDocument, container: NodeId, scale: Option<(f64, f64)>, depth: usize, out: &mut Vec<VmlShapeAt>) {
        if depth >= 16 {
            return;
        }
        for node in doc.elements(container) {
            match doc.local_name(node) {
                "group" => {
                    let style = crate::docx::vml_style(doc.attr(node, "style").unwrap_or(""));
                    let side = |key: &str, scale: Option<f64>| match scale {
                        Some(scale) => crate::docx::vml_group_extent(style.get(key).map(String::as_str), scale),
                        None => style.get(key).and_then(|v| crate::docx::vml_length(v)).map(|v| v as f64),
                    };
                    let (Some(width), Some(height)) = (side("width", scale.map(|s| s.0)).filter(|&v| v > 0.0), side("height", scale.map(|s| s.1)).filter(|&v| v > 0.0)) else { continue };
                    let (across, down) = match doc.attr(node, "coordsize") {
                        Some(raw) => match crate::docx::vml_pair_f64(Some(raw)) {
                            Some((x, y)) if x > 0.0 && y > 0.0 => (x, y),
                            _ => continue,
                        },
                        None => (1000.0, 1000.0),
                    };
                    walk(doc, node, Some((width / across, height / down)), depth + 1, out);
                }
                "rect" | "roundrect" | "oval" | "line" | "polyline" | "shape" => out.push(VmlShapeAt { node, scale }),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(doc, pict, None, 0, &mut out);
    out
}

/// A member of a group of the file (`wpg:wgp`): its element, and the space its `a:xfrm` is in.
struct GroupMemberAt {
    node: NodeId,
    space: crate::docx::GroupSpace,
}

/// Where an anchor puts a drawing on one axis, as the reader reads it (`parse_floating_anchor`).
#[derive(PartialEq)]
struct AnchorPlace {
    relative: String,
    align: Option<String>,
    offset: i64,
}

impl AnchorPlace {
    /// The place `slot` (`Writer::anchor_place_slot` of `name`) says. The reader does not read one in an `mc:AlternateContent`: the start of the column or of the paragraph.
    fn of(doc: &XmlDocument, slot: NodeId, name: &str) -> Self {
        let position = Some(slot).filter(|&n| doc.local_name(n) == name);
        let text = |child: &str| position.and_then(|p| doc.child(p, child)).map(|c| doc.text(c).trim().to_string());
        Self {
            relative: position.and_then(|p| doc.attr(p, "relativeFrom")).unwrap_or(if name == "positionH" { "column" } else { "paragraph" }).to_string(),
            align: text("align"),
            offset: text("posOffset").and_then(|t| t.parse().ok()).unwrap_or(0),
        }
    }
}

/// The watermark in header `part`: Word's own (a run of a `v:shape`
/// `PowerPlusWaterMarkObject…`) taken out, `watermark` (if any) put at the
/// end of the header's first paragraph, as Word writes one (a WordArt
/// text path, centred on the margins, behind the text). Its type is Word's
/// own `#_x0000_t136`, which Word draws by its built-in definition (no
/// `v:shapetype` written; the test owner checked in Word).
fn write_watermark(package: &mut Package, part: &str, watermark: Option<&ibis_doc_model::Watermark>, area: (f32, f32), index: usize) -> Result<(), Error> {
    let doc = package.xml_mut(part)?;
    let root = doc.root_element().ok_or_else(|| unsupported("空のヘッダーのパーツ"))?;
    let old: Vec<NodeId> = doc
        .descendants(root)
        .into_iter()
        .filter(|&n| doc.is_element(n) && doc.local_name(n) == "shape" && doc.attr(n, "id").is_some_and(|id| id.starts_with("PowerPlusWaterMarkObject")))
        .collect();
    for shape in old {
        let mut run = doc.parent(shape);
        while let Some(r) = run {
            if doc.is_element(r) && doc.local_name(r) == "r" && crate::package::is_word_ns(doc.namespace(r)) {
                break;
            }
            run = doc.parent(r);
        }
        if let Some(r) = run {
            doc.detach(r);
        }
    }
    let Some(w) = watermark else { return Ok(()) };
    let para = doc.descendants(root).into_iter().find(|&n| doc.is_element(n) && doc.local_name(n) == "p" && crate::package::is_word_ns(doc.namespace(n)));
    let para = match para {
        Some(p) => p,
        None => {
            let prefix = lookup_word_prefix(doc, root).unwrap_or_else(|| "w".into());
            doc.append_element(root, &format!("{prefix}:p"))
        }
    };
    let xml = watermark_xml(w, area, index);
    let fragment = XmlDocument::parse(xml.as_bytes()).map_err(|_| unsupported("透かしの XML"))?;
    let run = fragment.root_element().ok_or_else(|| unsupported("透かしの XML"))?;
    let node = doc.import(&fragment, run);
    let at = doc.children(para).len();
    doc.insert(para, at, node);
    Ok(())
}

/// The run of a watermark (see [`write_watermark`]) for a text area of `area` points; `index` numbers the shape among the headers. The .odt reader writes the same run into the
/// headers of the .docx it makes (K0135 T21).
pub fn watermark_xml(w: &ibis_doc_model::Watermark, area: (f32, f32), index: usize) -> String {
    let (width, height) = w.size_in(area.0, area.1);
    let color = format!("#{:06x}", w.color.0 & 0xFF_FF_FF);
    let rotation = if w.rotation.rem_euclid(360) != 0 { format!("rotation:{};", w.rotation.rem_euclid(360)) } else { String::new() };
    let fill = if w.semitransparent { r#"<v:fill opacity=".5"/>"# } else { "" };
    format!(
        r##"<w:r xmlns:w="{W_NS}" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:w10="urn:schemas-microsoft-com:office:word"><w:rPr><w:noProof/></w:rPr><w:pict><v:shape id="PowerPlusWaterMarkObject{id}" o:spid="_x0000_s{spid}" type="#_x0000_t136" style="position:absolute;margin-left:0;margin-top:0;width:{width:.2}pt;height:{height:.2}pt;{rotation}z-index:-251657216;mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin" o:allowincell="f" fillcolor="{color}" stroked="f">{fill}<v:path textpathok="t"/><v:textpath on="t" fitshape="t" style="font-family:&quot;{font}&quot;;font-size:1pt" string="{text}"/><w10:wrap anchorx="margin" anchory="margin"/></v:shape></w:pict></w:r>"##,
        id = 357_831 + index,
        spid = 2_049 + index,
        font = xml_escape(&w.font),
        text = xml_escape(&w.text),
    )
}

pub(crate) fn write_core_properties(package: &mut Package, props: &ibis_doc_model::DocProperties) -> Result<(), Error> {
    const CORE_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";
    const CORE_TYPE: &str = "application/vnd.openxmlformats-package.core-properties+xml";
    let rels = package.relationships("")?;
    let core_part = rels
        .iter()
        .find(|r| !r.external && r.kind.ends_with("/metadata/core-properties"))
        .map(|r| r.target.clone())
        .unwrap_or_else(|| "docProps/core.xml".to_string());

    if !package.contains(&core_part) {
        package.set_override(&core_part, CORE_TYPE)?;
        let _ = package.add_relationship("", CORE_REL, &core_part, false);
    }

    let mut xml = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#);
    xml.push('\n');
    xml.push_str(r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:dcmitype="http://purl.org/dc/dcmitype/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">"#);
    if let Some(t) = &props.title {
        xml.push_str(&format!("<dc:title>{}</dc:title>", xml_escape(t)));
    }
    if let Some(s) = &props.subject {
        xml.push_str(&format!("<dc:subject>{}</dc:subject>", xml_escape(s)));
    }
    if let Some(c) = &props.creator {
        xml.push_str(&format!("<dc:creator>{}</dc:creator>", xml_escape(c)));
    }
    if let Some(k) = &props.keywords {
        xml.push_str(&format!("<cp:keywords>{}</cp:keywords>", xml_escape(k)));
    }
    if let Some(d) = &props.description {
        xml.push_str(&format!("<dc:description>{}</dc:description>", xml_escape(d)));
    }
    if let Some(l) = &props.language {
        xml.push_str(&format!("<dc:language>{}</dc:language>", xml_escape(l)));
    }
    if let Some(m) = &props.last_modified_by {
        xml.push_str(&format!("<cp:lastModifiedBy>{}</cp:lastModifiedBy>", xml_escape(m)));
    }
    if let Some(r) = &props.revision {
        xml.push_str(&format!("<cp:revision>{}</cp:revision>", xml_escape(r)));
    }
    if let Some(c) = &props.category {
        xml.push_str(&format!("<cp:category>{}</cp:category>", xml_escape(c)));
    }
    if let Some(s) = &props.content_status {
        xml.push_str(&format!("<cp:contentStatus>{}</cp:contentStatus>", xml_escape(s)));
    }
    if let Some(created) = &props.created {
        xml.push_str(&format!(r#"<dcterms:created xsi:type="dcterms:W3CDTF">{}</dcterms:created>"#, xml_escape(created)));
    }
    if let Some(modified) = &props.modified {
        xml.push_str(&format!(r#"<dcterms:modified xsi:type="dcterms:W3CDTF">{}</dcterms:modified>"#, xml_escape(modified)));
    }
    if let Some(lp) = &props.last_printed {
        xml.push_str(&format!(r#"<cp:lastPrinted>{}</cp:lastPrinted>"#, xml_escape(lp)));
    }
    xml.push_str("</cp:coreProperties>");

    package.set_bytes(&core_part, xml.into_bytes());
    Ok(())
}

pub(crate) fn write_app_properties(package: &mut Package, props: &ibis_doc_model::DocProperties) -> Result<(), Error> {
    const APP_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties";
    const APP_TYPE: &str = "application/vnd.openxmlformats-officedocument.extended-properties+xml";
    let rels = package.relationships("")?;
    let app_part = rels
        .iter()
        .find(|r| !r.external && r.kind.ends_with("/extended-properties"))
        .map(|r| r.target.clone())
        .unwrap_or_else(|| "docProps/app.xml".to_string());

    if !package.contains(&app_part) {
        package.set_override(&app_part, APP_TYPE)?;
        let _ = package.add_relationship("", APP_REL, &app_part, false);
    }

    let mut xml = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#);
    xml.push('\n');
    xml.push_str(r#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes">"#);
    if let Some(c) = &props.company {
        xml.push_str(&format!("<Company>{}</Company>", xml_escape(c)));
    }
    if let Some(m) = &props.manager {
        xml.push_str(&format!("<Manager>{}</Manager>", xml_escape(m)));
    }
    xml.push_str("</Properties>");

    package.set_bytes(&app_part, xml.into_bytes());
    Ok(())
}

pub(crate) fn write_custom_properties(
    package: &mut Package,
    custom_props: &[ibis_doc_model::CustomProperty],
    mark_as_final: bool,
) -> Result<(), Error> {
    const CUSTOM_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/custom-properties";
    const CUSTOM_TYPE: &str = "application/vnd.openxmlformats-officedocument.custom-properties+xml";
    let rels = package.relationships("")?;
    let custom_part = rels
        .iter()
        .find(|r| !r.external && r.kind.ends_with("/custom-properties"))
        .map(|r| r.target.clone())
        .unwrap_or_else(|| "docProps/custom.xml".to_string());

    if custom_props.is_empty() && !mark_as_final {
        if package.contains(&custom_part) {
            package.remove(&custom_part);
            let _ = package.remove_override(&custom_part);
            let rel_id = package.relationships("")?.into_iter().find(|r| !r.external && r.kind.ends_with("/custom-properties")).map(|r| r.id);
            if let Some(id) = rel_id {
                let _ = package.remove_relationship("", &id);
            }
        }
        return Ok(());
    }

    if !package.contains(&custom_part) {
        package.set_override(&custom_part, CUSTOM_TYPE)?;
        let _ = package.add_relationship("", CUSTOM_REL, &custom_part, false);
    }

    let mut xml = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#);
    xml.push('\n');
    xml.push_str(r#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/custom-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes">"#);

    let mut pid = 2u32;
    for prop in custom_props {
        xml.push_str(&format!(r#"<property fmtid="{{D5CDD505-2E9C-101B-9397-08002B2CF9AE}}" pid="{}" name="{}">"#, pid, xml_escape(&prop.name)));
        match &prop.value {
            ibis_doc_model::CustomPropertyValue::Text(s) => {
                xml.push_str("<vt:lpwstr>");
                xml.push_str(&xml_escape(s));
                xml.push_str("</vt:lpwstr>");
            }
            ibis_doc_model::CustomPropertyValue::Number(s) => {
                xml.push_str("<vt:r8>");
                xml.push_str(&xml_escape(s));
                xml.push_str("</vt:r8>");
            }
            ibis_doc_model::CustomPropertyValue::Bool(b) => {
                xml.push_str("<vt:bool>");
                xml.push_str(if *b { "true" } else { "false" });
                xml.push_str("</vt:bool>");
            }
            ibis_doc_model::CustomPropertyValue::DateTime(s) => {
                xml.push_str("<vt:filetime>");
                xml.push_str(&xml_escape(s));
                xml.push_str("</vt:filetime>");
            }
        }
        xml.push_str("</property>");
        pid += 1;
    }

    if mark_as_final && !custom_props.iter().any(|p| p.name == "_MarkAsFinal") {
        xml.push_str(&format!(r#"<property fmtid="{{D5CDD505-2E9C-101B-9397-08002B2CF9AE}}" pid="{}" name="_MarkAsFinal"><vt:bool>true</vt:bool></property>"#, pid));
    }

    xml.push_str("</Properties>");
    package.set_bytes(&custom_part, xml.into_bytes());
    Ok(())
}




/// Whether a `w:t` needs `xml:space="preserve"`: Word drops a space at the start or end of the text, and runs of spaces.
fn needs_space_preserve(text: &str) -> bool {
    text.starts_with(char::is_whitespace) || text.ends_with(char::is_whitespace) || text.contains("  ")
}

#[cfg(test)]
mod space_tests {
    use super::needs_space_preserve;

    #[test]
    fn spaces_that_word_would_drop_are_preserved() {
        assert!(needs_space_preserve(" a"));
        assert!(needs_space_preserve("a "));
        assert!(needs_space_preserve("a  b"));
        assert!(!needs_space_preserve("a b"));
        assert!(!needs_space_preserve("abc"));
    }
}

/// A picture's look as the DrawingML of a `pic:pic` (`a:` prefixed): what `a:xfrm` says of the turn and the flips, the crop (`a:srcRect`), the `a:blip`'s colour effects
/// (brightness and contrast, recolouring, the colour made clear, greys, black and white, one colour for all, the saturation; the opacity is the caller's), and what `pic:spPr`
/// has after its `a:xfrm` (the geometry, the outline and the effects: shadow, reflection, soft edge). The `.odt` keeps it so (K0135 E2), and the reader of a `.docx` reads it back.
pub struct PictureLookXml {
    pub xfrm_attrs: String,
    pub src_rect: String,
    pub blip: String,
    pub sp_pr: String,
}

pub fn picture_look_xml(look: &ibis_doc_model::PictureLook) -> Result<PictureLookXml, Error> {
    use crate::save::pptx_new::{geometry_xml, line_xml};
    use std::fmt::Write as _;
    let x = drawing_prefixes();
    let a = x.a.clone();
    let mut xfrm_attrs = String::new();
    if look.rotation != 0 {
        let _ = write!(xfrm_attrs, r#" rot="{}""#, look.rotation);
    }
    if look.flip_h {
        xfrm_attrs.push_str(r#" flipH="1""#);
    }
    if look.flip_v {
        xfrm_attrs.push_str(r#" flipV="1""#);
    }
    let c = look.crop;
    let src_rect = if c == ibis_doc_model::Crop::default() {
        String::new()
    } else {
        format!(r#"<{a}srcRect l="{}" t="{}" r="{}" b="{}"/>"#, c.left, c.top, c.right, c.bottom)
    };
    // The colour effects (the one writer of them, `blip_effects`); the opacity is the caller's.
    let blip = crate::save::blip_effects::xml(&x, &crate::save::blip_effects::PictureColour { effects: ibis_doc_model::BlipEffects { opacity: None, ..look.effects }, clear: look.clear, duotone: look.duotone, luminance: look.luminance });
    let mut sp_pr = match &look.geometry {
        Some(g) => geometry_xml(&x, g)?,
        None => format!(r#"<{a}prstGeom prst="rect"><{a}avLst/></{a}prstGeom>"#),
    };
    if let Some(s) = &look.stroke {
        sp_pr.push_str(&line_xml(&x, Some(s)));
    }
    let mut picture = ibis_doc_model::Picture::new(ibis_doc_model::MediaId(0));
    (picture.shadow, picture.reflection, picture.soft_edge) = (look.shadow, look.reflection.clone(), look.soft_edge);
    sp_pr.push_str(&crate::save::pptx_new::picture_effects_xml(&x, &picture)?);
    Ok(PictureLookXml { xfrm_attrs, src_rect, blip, sp_pr })
}

/// A VML `style` with its `width` and `height` set to `cx` x `cy` EMU (in points, as Word writes them), or None when they are already that size (the style is
/// kept as it was, byte for byte) or the style has no size of its own.
fn vml_style_with_size(style: &str, cx: i64, cy: i64) -> Option<String> {
    let parts: Vec<&str> = style.split(';').collect();
    let value = |key: &str| parts.iter().find_map(|p| p.split_once(':').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim()));
    let (width, height) = (value("width")?, value("height")?);
    if crate::docx::vml_length(width) == Some(cx) && crate::docx::vml_length(height) == Some(cy) {
        return None;
    }
    Some(
        parts
            .iter()
            .map(|p| match p.split_once(':') {
                Some((k, _)) if k.trim() == "width" => format!("{}:{}", k, vml_points(cx)),
                Some((k, _)) if k.trim() == "height" => format!("{}:{}", k, vml_points(cy)),
                _ => p.to_string(),
            })
            .collect::<Vec<_>>()
            .join(";"),
    )
}

/// Pending MathType OLE edit captured while writing a WordprocessingML part (#403).
struct OleMathEdit {
    object_node: NodeId,
    ole_rid: String,
    img_rid: Option<String>,
    math: ibis_doc_model::math::Math,
    png: Vec<u8>,
}

/// Resolved MathType OLE part update applied to the ZIP package after the part's XML writer finishes (#403).
#[cfg_attr(not(feature = "mathtype"), allow(dead_code))]
struct OleMathPartUpdate {
    object_path: Vec<u32>,
    ole_rid: String,
    img_rid: Option<String>,
    math: ibis_doc_model::math::Math,
    png: Vec<u8>,
}

impl<'a> Writer<'a> {
    /// Update an edited `<w:object>`'s VML size (`style`, `w:dxaOrig`, `w:dyaOrig`) from a freshly
    /// rendered preview PNG and queue the OLE compound-file + image-part writes (R4/R5, #403).
    fn queue_ole_math_edit(
        &mut self,
        obj: NodeId,
        math: &ibis_doc_model::math::Math,
        font_size_pt: f32,
        color: Option<ibis_doc_model::Rgb>,
    ) -> Result<(), Error> {
        #[cfg(not(feature = "mathtype"))]
        {
            let _ = (obj, math, font_size_pt, color);
            return Err(unsupported("MathType 数式の保存"));
        }
        #[cfg(feature = "mathtype")]
        {
            let rendered = crate::mathtype_preview::render_math_preview(math, font_size_pt, color)?;
            let cx_emu = (rendered.width_pt * 12_700.0).round().max(12_700.0) as i64;
            let cy_emu = (rendered.height_pt * 12_700.0).round().max(12_700.0) as i64;
            let dxa = (rendered.width_pt * 20.0).round().max(1.0) as i64;
            let dya = (rendered.height_pt * 20.0).round().max(1.0) as i64;

            // Update `w:dxaOrig` / `w:dyaOrig` on `<w:object>`.
            let dxa_attr = word_attr_name(self.doc, obj, "dxaOrig").map(str::to_string).unwrap_or_else(|| self.w("dxaOrig"));
            let dya_attr = word_attr_name(self.doc, obj, "dyaOrig").map(str::to_string).unwrap_or_else(|| self.w("dyaOrig"));
            self.doc.set_attr(obj, &dxa_attr, &dxa.to_string());
            self.doc.set_attr(obj, &dya_attr, &dya.to_string());

            let mut ole_rid: Option<String> = None;
            let mut img_rid: Option<String> = None;
            for n in self.doc.descendants(obj) {
                if !self.doc.is_element(n) {
                    continue;
                }
                match self.doc.local_name(n) {
                    "shape" => {
                        let style = self.doc.attr(n, "style").map(str::to_string).unwrap_or_default();
                        let updated = vml_style_with_size(&style, cx_emu, cy_emu).unwrap_or_else(|| {
                            let pt = |v: f64| {
                                let s = format!("{v:.2}");
                                format!("{}pt", s.trim_end_matches('0').trim_end_matches('.'))
                            };
                            if style.trim().is_empty() {
                                format!("width:{};height:{}", pt(rendered.width_pt), pt(rendered.height_pt))
                            } else if !style.contains("width:") && !style.contains("height:") {
                                format!("{};width:{};height:{}", style.trim_end_matches(';'), pt(rendered.width_pt), pt(rendered.height_pt))
                            } else {
                                style
                            }
                        });
                        self.doc.set_attr(n, "style", &updated);
                    }
                    "OLEObject" => {
                        if let Some(id) = self.doc.attr_local(n, "id").map(str::to_string) {
                            ole_rid = Some(id);
                        }
                    }
                    "imagedata" => {
                        if let Some(id) = self.doc.attr_local(n, "id").or_else(|| self.doc.attr(n, "relid")).map(str::to_string) {
                            img_rid = Some(id);
                        }
                    }
                    _ => {}
                }
            }
            let ole_rid = ole_rid.ok_or_else(|| Error::new("MathType OLEObject に r:id がありません"))?;
            self.ole_edits.push(OleMathEdit {
                object_node: obj,
                ole_rid,
                img_rid,
                math: math.clone(),
                png: rendered.png,
            });
            Ok(())
        }
    }

    /// Update any edited MathType OLE equations inside a text box's `FlowText` blocks (R13, T17).
    fn update_txbx_ole_math(&mut self, node: NodeId, body: &ibis_doc_model::TextBody) {
        let Some(flow_text) = body.flow.as_ref() else { return };
        // limit-ok: walks the document model, whose tables nest at most ibis_doc_model::MAX_TABLE_NESTING (64)
        fn collect_edited<'b>(
            blocks: &'b [Block],
            depth: usize,
            out: &mut Vec<(&'b str, &'b ibis_doc_model::math::Math, f32, Option<ibis_doc_model::Rgb>)>,
        ) {
            if depth > ibis_doc_model::MAX_TABLE_NESTING {
                return;
            }
            for b in blocks {
                match b {
                    Block::Paragraph(p) => {
                        for r in &p.runs {
                            if let FlowRunKind::Math { math, ole: Some(ole), .. } = &r.kind
                                && !ole.is_untouched(math)
                                && let Some(key) = ole.source_key.as_deref()
                            {
                                let size_pt = r.format.size.map(|s| s as f32 / 100.0).unwrap_or(11.0);
                                out.push((key, math, size_pt, r.format.color));
                            }
                        }
                    }
                    Block::Table(t) => {
                        for row in &t.rows {
                            for cell in &row.cells {
                                collect_edited(&cell.blocks, depth + 1, out);
                            }
                        }
                    }
                }
            }
        }
        let mut edited = Vec::new();
        collect_edited(&flow_text.blocks, 0, &mut edited);
        if edited.is_empty() {
            return;
        }
        let objects: Vec<NodeId> = self
            .doc
            .descendants(node)
            .into_iter()
            .filter(|&n| self.doc.is_element(n) && self.doc.local_name(n) == "object")
            .collect();
        for (source_key, math, size_pt, color) in edited {
            let matching = objects.iter().copied().find(|&obj| {
                self.doc.descendants(obj).into_iter().any(|d| {
                    if !self.doc.is_element(d) || self.doc.local_name(d) != "OLEObject" {
                        return false;
                    }
                    let rid = self.doc.attr_local(d, "id").unwrap_or("");
                    let sid = self.doc.attr(d, "ShapeID").unwrap_or("");
                    let oid = self.doc.attr(d, "ObjectID").unwrap_or("");
                    format!("{}#{}#{}#{}", self.part, rid, sid, oid) == source_key
                })
            });
            if let Some(obj) = matching
                && let Err(err) = self.queue_ole_math_edit(obj, math, size_pt, color)
                && self.ole_error.is_none()
            {
                self.ole_error = Some(err);
            }
        }
    }

    /// Resolve every queued [`OleMathEdit`]'s XML node to its final element path before dropping `self`.
    fn take_ole_updates(&mut self) -> Result<Vec<OleMathPartUpdate>, Error> {
        if let Some(err) = self.ole_error.take() {
            return Err(err);
        }
        let edits = std::mem::take(&mut self.ole_edits);
        let mut out = Vec::new();
        for edit in edits {
            let path = self.doc.element_path(edit.object_node);
            if !path.is_empty() {
                out.push(OleMathPartUpdate {
                    object_path: path,
                    ole_rid: edit.ole_rid,
                    img_rid: edit.img_rid,
                    math: edit.math,
                    png: edit.png,
                });
            }
        }
        Ok(out)
    }
}

/// Apply queued MathType OLE updates to the package (`oleObject*.bin` MTEF rewrite + preview PNG rewrite,
/// cloning shared parts so untouched equations remain byte-for-byte identical, #403 R3/R4/R5).
fn apply_ole_math_updates(package: &mut Package, part: &str, updates: Vec<OleMathPartUpdate>) -> Result<(), Error> {
    if updates.is_empty() {
        return Ok(());
    }
    #[cfg(not(feature = "mathtype"))]
    {
        let _ = (package, part, updates);
        return Err(unsupported("MathType 数式の保存"));
    }
    #[cfg(feature = "mathtype")]
    {
        // Count how many elements inside `part` reference each rId so shared parts are forked instead of clobbered.
        let mut ole_ref_counts: HashMap<String, usize> = HashMap::new();
        let mut img_ref_counts: HashMap<String, usize> = HashMap::new();
        {
            let doc = package.xml(part)?;
            for n in doc.descendants(XmlDocument::ROOT) {
                if !doc.is_element(n) {
                    continue;
                }
                match doc.local_name(n) {
                    "OLEObject" => {
                        if let Some(id) = doc.attr_local(n, "id") {
                            *ole_ref_counts.entry(id.to_string()).or_insert(0) += 1;
                        }
                    }
                    "imagedata" => {
                        if let Some(id) = doc.attr_local(n, "id").or_else(|| doc.attr(n, "relid")) {
                            *img_ref_counts.entry(id.to_string()).or_insert(0) += 1;
                        }
                    }
                    _ => {}
                }
            }
        }

        let dir = part.rsplit_once('/').map_or("", |(d, _)| d);
        let next_free = |pkg: &Package, prefix: &str, ext: &str| -> String {
            let mut n = 1usize;
            loop {
                let candidate = if dir.is_empty() {
                    format!("{prefix}{n}.{ext}")
                } else {
                    format!("{dir}/{prefix}{n}.{ext}")
                };
                if pkg.read(&candidate).is_err() {
                    return candidate;
                }
                n += 1;
            }
        };

        for u in updates {
            let rels = package.relationships(part)?;
            let ole_rel = rels
                .iter()
                .find(|r| r.id == u.ole_rid && !r.external)
                .ok_or_else(|| Error::new("MathType OLE のリレーションが見つかりません"))?;
            let ole_target = ole_rel
                .target_part(part)
                .ok_or_else(|| Error::new("MathType OLE のターゲットが解決できません"))?;
            let orig_ole = package.read(&ole_target)?;
            let new_ole = crate::mathtype::write_mathtype_ole(&orig_ole, &u.math)?;

            let mut new_ole_rid: Option<String> = None;
            if ole_ref_counts.get(&u.ole_rid).copied().unwrap_or(0) > 1 {
                let fresh_part = next_free(package, "embeddings/oleObject", "bin");
                package.set_bytes(&fresh_part, new_ole);
                if package.content_type(&fresh_part)?.is_none() {
                    package.set_override(&fresh_part, "application/vnd.openxmlformats-officedocument.oleObject")?;
                }
                let rel_target = super::pptx::relative(part, &fresh_part);
                let rid = package.add_relationship(part, &ole_rel.kind, &rel_target, false)?;
                new_ole_rid = Some(rid);
            } else {
                package.set_bytes(&ole_target, new_ole);
            }

            let mut new_img_rid: Option<String> = None;
            if let Some(ref img_rid) = u.img_rid
                && let Some(img_rel) = rels.iter().find(|r| r.id == *img_rid && !r.external)
                && let Some(img_target) = img_rel.target_part(part)
            {
                let shared = img_ref_counts.get(img_rid).copied().unwrap_or(0) > 1;
                let is_png = img_target.to_ascii_lowercase().ends_with(".png");
                if !shared && is_png {
                    package.set_bytes(&img_target, u.png);
                } else {
                    let fresh_part = next_free(package, "media/image", "png");
                    package.set_bytes(&fresh_part, u.png);
                    if package.content_type(&fresh_part)?.is_none() {
                        package.set_override(&fresh_part, "image/png")?;
                    }
                    let rel_target = super::pptx::relative(part, &fresh_part);
                    let rid = package.add_relationship(part, &img_rel.kind, &rel_target, false)?;
                    new_img_rid = Some(rid);
                }
            }

            if new_ole_rid.is_some() || new_img_rid.is_some() {
                let doc = package.xml_mut(part)?;
                if let Some(obj) = doc.by_path(&u.object_path) {
                    for n in doc.descendants(obj) {
                        if !doc.is_element(n) {
                            continue;
                        }
                        if doc.local_name(n) == "OLEObject"
                            && let Some(ref rid) = new_ole_rid
                        {
                            let attr_name = doc
                                .attributes(n)
                                .iter()
                                .find(|a| a.name.rsplit(':').next() == Some("id"))
                                .map(|a| a.name.clone())
                                .unwrap_or_else(|| "r:id".to_string());
                            doc.set_attr(n, &attr_name, rid);
                        } else if doc.local_name(n) == "imagedata"
                            && let Some(ref rid) = new_img_rid
                        {
                            let attr_name = doc
                                .attributes(n)
                                .iter()
                                .find(|a| matches!(a.name.rsplit(':').next(), Some("id" | "relid")))
                                .map(|a| a.name.clone())
                                .unwrap_or_else(|| "r:id".to_string());
                            doc.set_attr(n, &attr_name, rid);
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
