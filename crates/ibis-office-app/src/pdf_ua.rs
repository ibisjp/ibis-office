// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Tagged PDF / PDF/UA-1 (ISO 14289-1) & PDF/A-2a export support (#417 Stage 3 / P2–P7 / D11–D13 / T30–T38).
//!
//! Separated from `pdf_vector.rs` to keep the vector PDF font/shaping pipeline clean and conflict-free.
//! Provides:
//! 1. [`preflight_pdf_ua`]: Pre-export accessibility gate backed by the single shared `ibis_formats::accessibility`
//!    engine (fails before creating any file if title, language, or required alt text is missing; D12 / T33).
//! 2. [`DocumentStructurePlan`]: Semantic structure tree & outline plan built in exact reading order from
//!    DOCX (`FlowDocument`), XLSX (`Workbook`), or PPTX (`Presentation`), carrying expected leaf text and
//!    ordered image slots (non-decorative `Figure` vs decorative `Artifact`).
//! 3. [`TaggedPdfBuilder`]: Wraps page content streams with `Artifact` / tagged `Identifier` boundaries,
//!    binds every painted text run and body image 1-to-1 to its semantic structure node (attaching `/Layout /BBox`
//!    and `/Placement /Block` to `/Figure`, nesting `/Link` inside its enclosing block, and tagging decorative
//!    images as `/Artifact`), and attaches `TagTree` + `Outline` on finish.

use std::collections::HashMap;
use std::num::NonZeroU16;

use ibis_doc_model::{
    Block, Fill, FlowCell, FlowDocument, FlowParagraph, FlowRunKind, Presentation, Shape,
    ShapeKind, Slide, TextBody,
};
use ibis_formats::accessibility::{
    AccessibilityIssue, AccessibilityRuleId, IssueLocation, check_docx_accessibility,
    check_pptx_accessibility, check_xlsx_accessibility, slide_title,
};
use krilla::destination::XyzDestination;
use krilla::geom::{Point, Rect};
use krilla::outline::{Outline, OutlineNode};
use krilla::surface::Surface;
use krilla::tagging::{
    Artifact, ArtifactType, BBox, ContentTag, Identifier, ListNumbering, Placement,
    TableHeaderScope, Tag, TagGroup, TagTree,
};

/// Maximum table rows serialized into the PDF/UA structure tree per sheet/table so huge workbooks stay bounded.
const MAX_TAGGED_TABLE_ROWS: usize = 500;
/// Maximum table columns serialized into the PDF/UA structure tree per sheet/table row.
const MAX_TAGGED_TABLE_COLS: usize = 64;
/// Maximum semantic nodes collected in a single document structure plan.
const MAX_STRUCTURE_NODES: usize = 20_000;
/// Maximum preflight diagnostic lines reported in a single error message.
const MAX_PREFLIGHT_LINES: usize = 25;
/// Maximum nesting depth when extracting text/pictures from nested DOCX table cells.
const MAX_CELL_DEPTH: usize = 4;
/// Bounded lookahead window for re-syncing painted text spans with semantic leaves.
const MATCH_LOOKAHEAD: usize = 6;

/// Replace Private Use Area (PUA) characters in `text[start..]` with standard Unicode equivalents
/// when writing tagged PDF/UA-1 or PDF/A-2a (ISO 19005-2 §6.2.11.7.2 forbids PUA code points in
/// `/ToUnicode`, and screen readers read standard Unicode bullets instead of Wingdings U+F06C).
pub fn sanitize_pua_text_for_tagged(text: &mut String, start: usize) {
    let slice = &text[start..];
    if !slice.chars().any(is_pua_char) {
        return;
    }
    let replaced: String = slice
        .chars()
        .map(|ch| {
            if !is_pua_char(ch) {
                return ch;
            }
            if ('\u{F000}'..='\u{F0FF}').contains(&ch) {
                ibis_formats::symbol_font::stand_in("Wingdings", ch)
                    .or_else(|| ibis_formats::symbol_font::stand_in("Symbol", ch))
                    .unwrap_or('•')
            } else {
                ' '
            }
        })
        .collect();
    text.truncate(start);
    text.push_str(&replaced);
}

fn is_pua_char(ch: char) -> bool {
    matches!(ch, '\u{E000}'..='\u{F8FF}' | '\u{F0000}'..='\u{FFFFD}' | '\u{100000}'..='\u{10FFFD}')
}

/// Pre-export PDF/UA-1 gate (D12 / P4 / T33).
///
/// Runs the single shared `ibis_formats::accessibility` engine and rejects export before writing any PDF
/// if any mandatory PDF/UA-1 prerequisite (`a11y.missing-document-title`, `a11y.missing-document-language`,
/// or `a11y.missing-alt-text`) is violated. Returns unified rule IDs, locations, and English reasons.
pub fn preflight_pdf_ua(presentation: &Presentation, standard_label: &str) -> Result<(), String> {
    let report = if let Some(flow) = presentation.flow.as_deref() {
        check_docx_accessibility(flow)
    } else if presentation.workbook.is_some() {
        check_xlsx_accessibility(presentation)
    } else {
        check_pptx_accessibility(presentation)
    };

    let blocking: Vec<&AccessibilityIssue> = report
        .issues
        .iter()
        .filter(|issue| {
            matches!(
                issue.rule,
                AccessibilityRuleId::MissingDocumentTitle
                    | AccessibilityRuleId::MissingDocumentLanguage
                    | AccessibilityRuleId::MissingAltText
            )
        })
        .collect();

    if blocking.is_empty() {
        return Ok(());
    }

    let mut lines = Vec::with_capacity(blocking.len().min(MAX_PREFLIGHT_LINES) + 2);
    lines.push(format!(
        "{standard_label}: cannot export PDF/UA because {} required accessibility condition(s) are not met:",
        blocking.len()
    ));
    for issue in blocking.iter().take(MAX_PREFLIGHT_LINES) {
        let loc = format_issue_location(&issue.location);
        lines.push(format!(
            "  - [{}] ({loc}) {}: {}",
            issue.rule.id(),
            issue.target_name,
            issue.detail_en
        ));
    }
    if blocking.len() > MAX_PREFLIGHT_LINES {
        lines.push(format!("  ... and {} more", blocking.len() - MAX_PREFLIGHT_LINES));
    }
    Err(lines.join("\n"))
}

fn format_issue_location(loc: &IssueLocation) -> String {
    match loc {
        IssueLocation::Docx { part, pos } => {
            format!("docx/{} paragraph {}", part.as_str(), pos.para)
        }
        IssueLocation::Xlsx { sheet_name, cell, shape_id, .. } => {
            if let Some((r, c)) = cell {
                format!("xlsx/{sheet_name} R{}C{}", r + 1, c + 1)
            } else if let Some(sid) = shape_id {
                format!("xlsx/{sheet_name} shape {}", sid.0)
            } else {
                format!("xlsx/{sheet_name}")
            }
        }
        IssueLocation::Pptx { slide_index, shape_id, .. } => {
            if let Some(sid) = shape_id {
                format!("pptx/slide {} shape {}", slide_index + 1, sid.0)
            } else {
                format!("pptx/slide {}", slide_index + 1)
            }
        }
        IssueLocation::DocumentMetadata => "document properties".to_string(),
    }
}

/// Ordered classification of each body `PaintRecord::Image` in document paint order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ImageSlot {
    /// Non-decorative content image bound to `FigurePlan::id`.
    Figure(usize),
    /// Decorative image — tagged as `/Artifact` (0 MCIDs, hidden from assistive technologies).
    Decorative,
}

/// Metadata for one non-decorative `/Figure` structure element.
#[derive(Clone, Debug)]
struct FigurePlan {
    id: usize,
    alt: String,
}

/// One semantic list item (`LI` -> `Lbl` + `LBody`).
#[derive(Clone, Debug)]
struct ListItemNode {
    has_label: bool,
    body_text: String,
    figures: Vec<FigurePlan>,
}

/// One semantic table cell (`TH` or `TD`) with expected text and any nested inline figures.
#[derive(Clone, Debug)]
struct TableCellPlan {
    text: String,
    figures: Vec<FigurePlan>,
}

/// One semantic node in the logical structure tree plan (exact reading order; T31).
#[derive(Clone, Debug)]
enum StructNode {
    Section(Vec<StructNode>),
    Heading { level: u16, title: String },
    Paragraph { text: String },
    List { ordered: bool, items: Vec<ListItemNode> },
    Table { header_rows: Vec<Vec<TableCellPlan>>, body_rows: Vec<Vec<TableCellPlan>> },
    Figure(FigurePlan),
    Note { text: String },
}

/// One entry in the PDF `/Outlines` navigation tree.
#[derive(Clone, Debug)]
struct OutlineEntry {
    level: u16,
    title: String,
    page_index: usize,
}

/// Logical document structure & outline plan built from a [`Presentation`] before writing PDF pages.
#[derive(Clone, Debug)]
pub struct DocumentStructurePlan {
    doc_title: String,
    nodes: Vec<StructNode>,
    outline: Vec<OutlineEntry>,
    /// Ordered body image classifications matching paint order (Figure vs Decorative Artifact).
    image_slots: Vec<ImageSlot>,
    /// DOCX top margin (points): painted content entirely above this is tagged as `Artifact(Header)`.
    header_margin_pt: Option<f32>,
    /// DOCX bottom margin (points): painted content entirely below `(page_h - footer_margin_pt)` is `Artifact(Footer)`.
    footer_margin_pt: Option<f32>,
}

impl DocumentStructurePlan {
    /// Build a semantic structure plan in logical reading order for DOCX, XLSX, or PPTX.
    pub fn from_presentation(presentation: &Presentation, doc_title: &str) -> Self {
        let title = if doc_title.trim().is_empty() {
            "Document".to_string()
        } else {
            doc_title.trim().to_string()
        };
        let mut plan = if let Some(flow) = presentation.flow.as_deref() {
            Self::from_docx(flow, &title)
        } else if presentation.workbook.is_some() {
            Self::from_xlsx(presentation, &title)
        } else {
            Self::from_pptx(presentation, &title)
        };
        if plan.nodes.is_empty() {
            plan.nodes.push(StructNode::Paragraph { text: String::new() });
        }
        if plan.outline.is_empty() {
            plan.outline.push(OutlineEntry {
                level: 1,
                title: plan.doc_title.clone(),
                page_index: 0,
            });
        }
        plan
    }

    fn from_docx(flow: &FlowDocument, doc_title: &str) -> Self {
        let mut nodes = Vec::new();
        let mut outline = Vec::new();
        let mut image_slots = Vec::new();
        let mut next_fig_id = 0usize;

        let header_margin_pt = {
            let top = flow.page.top as f32 / 12_700.0;
            (top > 12.0).then_some(top)
        };
        let footer_margin_pt = {
            let bot = flow.page.bottom as f32 / 12_700.0;
            (bot > 12.0).then_some(bot)
        };

        let mut pending_list: Option<(bool, Vec<ListItemNode>)> = None;
        let flush_list = |pending: &mut Option<(bool, Vec<ListItemNode>)>, nodes: &mut Vec<StructNode>| {
            if let Some((ordered, items)) = pending.take()
                && !items.is_empty()
            {
                nodes.push(StructNode::List { ordered, items });
            }
        };

        for block in &flow.body {
            if nodes.len() >= MAX_STRUCTURE_NODES {
                break;
            }
            match block {
                Block::Paragraph(p) => {
                    let figures = collect_docx_paragraph_figures(p, &mut image_slots, &mut next_fig_id);
                    let heading_lvl = ibis_doc_model::flow_command::heading_level(&flow.styles, p);
                    let visible = visible_flow_text(&p.text());
                    let trimmed = visible.trim();

                    if let Some(lvl) = heading_lvl {
                        flush_list(&mut pending_list, &mut nodes);
                        let clamped = (lvl as u16).clamp(1, 6);
                        let heading_title = if trimmed.is_empty() {
                            doc_title.to_string()
                        } else {
                            trimmed.to_string()
                        };
                        outline.push(OutlineEntry {
                            level: clamped,
                            title: heading_title.clone(),
                            page_index: 0,
                        });
                        nodes.push(StructNode::Heading {
                            level: clamped,
                            title: heading_title,
                        });
                        for fig in figures {
                            nodes.push(StructNode::Figure(fig));
                        }
                    } else if let Some(list_ref) = &p.list {
                        let ordered = is_ordered_list(flow, list_ref.num_id, list_ref.level);
                        let item = ListItemNode {
                            has_label: true,
                            body_text: trimmed.to_string(),
                            figures,
                        };
                        match &mut pending_list {
                            Some((cur_ordered, items)) if *cur_ordered == ordered => {
                                items.push(item);
                            }
                            _ => {
                                flush_list(&mut pending_list, &mut nodes);
                                pending_list = Some((ordered, vec![item]));
                            }
                        }
                    } else {
                        flush_list(&mut pending_list, &mut nodes);
                        if !trimmed.is_empty() {
                            nodes.push(StructNode::Paragraph {
                                text: trimmed.to_string(),
                            });
                        }
                        for fig in figures {
                            nodes.push(StructNode::Figure(fig));
                        }
                    }
                }
                Block::Table(tbl) => {
                    flush_list(&mut pending_list, &mut nodes);
                    let mut header_rows = Vec::new();
                    let mut body_rows = Vec::new();
                    for row in tbl.rows.iter().take(MAX_TAGGED_TABLE_ROWS) {
                        let mut cells = Vec::with_capacity(row.cells.len().max(1));
                        for cell in &row.cells {
                            let mut cell_text = String::new();
                            let mut cell_figures = Vec::new();
                            collect_flow_cell_content(
                                cell,
                                0,
                                &mut cell_text,
                                &mut cell_figures,
                                &mut image_slots,
                                &mut next_fig_id,
                            );
                            cells.push(TableCellPlan {
                                text: cell_text.trim().to_string(),
                                figures: cell_figures,
                            });
                        }
                        if cells.is_empty() {
                            cells.push(TableCellPlan {
                                text: String::new(),
                                figures: Vec::new(),
                            });
                        }
                        if row.header {
                            header_rows.push(cells);
                        } else {
                            body_rows.push(cells);
                        }
                    }
                    if !header_rows.is_empty() || !body_rows.is_empty() {
                        nodes.push(StructNode::Table { header_rows, body_rows });
                    }
                }
            }
        }
        flush_list(&mut pending_list, &mut nodes);

        // Footnotes & endnotes -> Tag::Note
        for note in flow.footnotes.iter().chain(flow.endnotes.iter()) {
            if nodes.len() >= MAX_STRUCTURE_NODES {
                break;
            }
            let mut note_text = String::new();
            let mut note_figures = Vec::new();
            for b in &note.blocks {
                collect_block_content(b, 0, &mut note_text, &mut note_figures, &mut image_slots, &mut next_fig_id);
            }
            let trimmed = note_text.trim();
            if !trimmed.is_empty() {
                nodes.push(StructNode::Note {
                    text: trimmed.to_string(),
                });
            }
            for fig in note_figures {
                nodes.push(StructNode::Figure(fig));
            }
        }

        Self {
            doc_title: doc_title.to_string(),
            nodes,
            outline,
            image_slots,
            header_margin_pt,
            footer_margin_pt,
        }
    }

    fn from_xlsx(presentation: &Presentation, doc_title: &str) -> Self {
        let mut nodes = Vec::new();
        let mut outline = Vec::new();
        let mut image_slots = Vec::new();
        let mut next_fig_id = 0usize;

        for (sheet_idx, slide) in presentation.slides.iter().enumerate() {
            if nodes.len() >= MAX_STRUCTURE_NODES {
                break;
            }
            let sheet_name = slide
                .name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("Sheet {}", sheet_idx + 1));
            outline.push(OutlineEntry {
                level: 1,
                title: sheet_name,
                page_index: sheet_idx,
            });

            // Sheet name is not painted on the worksheet canvas, so keep it in /Outlines
            // and place the sheet's actual Table/Figure content directly in its Section.
            let mut section_children = Vec::new();

            for shape in &slide.shapes {
                match &shape.kind {
                    ShapeKind::Sheet(sheet) => {
                        let cell_map: HashMap<(u32, u32), &str> = sheet
                            .cells
                            .iter()
                            .map(|c| ((c.row, c.column), c.text.as_str()))
                            .collect();
                        if !sheet.tables.is_empty() {
                            for tbl in &sheet.tables {
                                let r0 = tbl.range.first_row;
                                let r1 = tbl.range.last_row;
                                let c0 = tbl.range.first_column;
                                let c1 = tbl.range.last_column;
                                let total_rows = (r1.saturating_sub(r0) + 1) as usize;
                                let hdr_cnt = (tbl.header_rows as usize).min(total_rows);
                                let body_count = total_rows.saturating_sub(hdr_cnt).min(MAX_TAGGED_TABLE_ROWS);
                                let mut header_rows = Vec::with_capacity(hdr_cnt);
                                let mut body_rows = Vec::with_capacity(body_count);
                                for dr in 0..hdr_cnt {
                                    header_rows.push(xlsx_row_cells(&cell_map, r0 + dr as u32, c0, c1));
                                }
                                for dr in 0..body_count {
                                    body_rows.push(xlsx_row_cells(&cell_map, r0 + (hdr_cnt + dr) as u32, c0, c1));
                                }
                                if !header_rows.is_empty() || !body_rows.is_empty() {
                                    section_children.push(StructNode::Table { header_rows, body_rows });
                                }
                            }
                        } else if !sheet.cells.is_empty() {
                            let min_r = sheet.cells.iter().map(|c| c.row).min().unwrap_or(0);
                            let max_r = sheet.cells.iter().map(|c| c.row).max().unwrap_or(0);
                            let min_c = sheet.cells.iter().map(|c| c.column).min().unwrap_or(0);
                            let max_c = sheet.cells.iter().map(|c| c.column).max().unwrap_or(0).min(min_c + 63);
                            let row_count = (max_r.saturating_sub(min_r) + 1).min(MAX_TAGGED_TABLE_ROWS as u32);
                            let mut header_rows = Vec::new();
                            let mut body_rows = Vec::new();
                            for dr in 0..row_count {
                                let row_cells = xlsx_row_cells(&cell_map, min_r + dr, min_c, max_c);
                                if dr == 0 {
                                    header_rows.push(row_cells);
                                } else {
                                    body_rows.push(row_cells);
                                }
                            }
                            if !header_rows.is_empty() || !body_rows.is_empty() {
                                section_children.push(StructNode::Table { header_rows, body_rows });
                            }
                        }
                    }
                    ShapeKind::Picture(_) => {
                        if is_shape_decorative(slide, shape) {
                            image_slots.push(ImageSlot::Decorative);
                        } else if let Some(alt) = slide_shape_alt(slide, shape) {
                            let fig_id = next_fig_id;
                            next_fig_id += 1;
                            image_slots.push(ImageSlot::Figure(fig_id));
                            section_children.push(StructNode::Figure(FigurePlan {
                                id: fig_id,
                                alt,
                            }));
                        } else {
                            image_slots.push(ImageSlot::Decorative);
                        }
                    }
                    ShapeKind::Chart(_) | ShapeKind::Auto(_) | ShapeKind::Placeholder(_) => {
                        if !is_shape_decorative(slide, shape)
                            && let Some(alt) = slide_shape_alt(slide, shape)
                        {
                            let fig_id = next_fig_id;
                            next_fig_id += 1;
                            section_children.push(StructNode::Figure(FigurePlan {
                                id: fig_id,
                                alt,
                            }));
                        }
                    }
                    _ => {}
                }
            }
            if !section_children.is_empty() {
                nodes.push(StructNode::Section(section_children));
            }
        }

        Self {
            doc_title: doc_title.to_string(),
            nodes,
            outline,
            image_slots,
            header_margin_pt: None,
            footer_margin_pt: None,
        }
    }

    fn from_pptx(presentation: &Presentation, doc_title: &str) -> Self {
        let mut nodes = Vec::new();
        let mut outline = Vec::new();
        let mut image_slots = Vec::new();
        let mut next_fig_id = 0usize;

        for (slide_idx, slide) in presentation.slides.iter().enumerate() {
            if nodes.len() >= MAX_STRUCTURE_NODES {
                break;
            }
            let title_str = slide_title(slide)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("Slide {}", slide_idx + 1));
            outline.push(OutlineEntry {
                level: 1,
                title: title_str,
                page_index: slide_idx,
            });

            // Account for backdrop/master images painted behind slide.shapes so they become Artifacts.
            if matches!(slide.background, Fill::Image(_) | Fill::TileImage { .. } | Fill::Blip(_)) {
                image_slots.push(ImageSlot::Decorative);
            }
            for bg_shape in &slide.backdrop {
                if matches!(bg_shape.kind, ShapeKind::Picture(_)) {
                    image_slots.push(ImageSlot::Decorative);
                }
            }

            // Walk shapes in exact slide reading order (slide.shapes order matches the Reading Order pane).
            let mut section_children = Vec::new();
            let mut emitted_heading = false;
            for shape in &slide.shapes {
                let is_dec = is_shape_decorative(slide, shape);
                let is_title_ph = slide
                    .placeholders
                    .get(&shape.id)
                    .is_some_and(|ph| ph.placeholder.normalized() == "title");
                match &shape.kind {
                    ShapeKind::Table(tbl) => {
                        let mut header_rows = Vec::new();
                        let mut body_rows = Vec::new();
                        for (ri, row) in tbl.rows.iter().take(MAX_TAGGED_TABLE_ROWS).enumerate() {
                            let mut cells = Vec::with_capacity(row.cells.len().max(1));
                            for cell in &row.cells {
                                if cell.merged {
                                    continue;
                                }
                                cells.push(TableCellPlan {
                                    text: cell.text.text().trim().to_string(),
                                    figures: Vec::new(),
                                });
                            }
                            if cells.is_empty() {
                                cells.push(TableCellPlan {
                                    text: String::new(),
                                    figures: Vec::new(),
                                });
                            }
                            if ri == 0 && tbl.style_options.first_row {
                                header_rows.push(cells);
                            } else {
                                body_rows.push(cells);
                            }
                        }
                        if !header_rows.is_empty() || !body_rows.is_empty() {
                            section_children.push(StructNode::Table { header_rows, body_rows });
                        }
                    }
                    ShapeKind::Picture(_) => {
                        if is_dec {
                            image_slots.push(ImageSlot::Decorative);
                        } else if let Some(alt) = slide_shape_alt(slide, shape) {
                            let fig_id = next_fig_id;
                            next_fig_id += 1;
                            image_slots.push(ImageSlot::Figure(fig_id));
                            section_children.push(StructNode::Figure(FigurePlan {
                                id: fig_id,
                                alt,
                            }));
                        } else {
                            image_slots.push(ImageSlot::Decorative);
                        }
                    }
                    ShapeKind::Chart(_) | ShapeKind::Placeholder(_) => {
                        if !is_dec
                            && let Some(alt) = slide_shape_alt(slide, shape)
                        {
                            let fig_id = next_fig_id;
                            next_fig_id += 1;
                            section_children.push(StructNode::Figure(FigurePlan {
                                id: fig_id,
                                alt,
                            }));
                        }
                    }
                    ShapeKind::Auto(auto) => {
                        if let Some(tb) = &auto.text {
                            push_text_body_nodes(
                                tb,
                                is_title_ph,
                                &mut emitted_heading,
                                is_dec,
                                slide,
                                shape,
                                &mut next_fig_id,
                                &mut section_children,
                            );
                        } else if !is_dec
                            && let Some(alt) = slide_shape_alt(slide, shape)
                        {
                            let fig_id = next_fig_id;
                            next_fig_id += 1;
                            section_children.push(StructNode::Figure(FigurePlan {
                                id: fig_id,
                                alt,
                            }));
                        }
                    }
                    ShapeKind::TextBox(tb) => {
                        push_text_body_nodes(
                            tb,
                            is_title_ph,
                            &mut emitted_heading,
                            is_dec,
                            slide,
                            shape,
                            &mut next_fig_id,
                            &mut section_children,
                        );
                    }
                    _ => {}
                }
            }

            if !section_children.is_empty() {
                nodes.push(StructNode::Section(section_children));
            }
        }

        Self {
            doc_title: doc_title.to_string(),
            nodes,
            outline,
            image_slots,
            header_margin_pt: None,
            footer_margin_pt: None,
        }
    }
}

fn visible_flow_text(raw: &str) -> String {
    raw.chars()
        .filter(|&ch| !matches!(ch, '\u{FFFC}' | '\u{000B}' | '\u{000C}' | '\u{000E}' | '\u{00AD}'))
        .collect()
}

fn collect_docx_paragraph_figures(
    p: &FlowParagraph,
    image_slots: &mut Vec<ImageSlot>,
    next_fig_id: &mut usize,
) -> Vec<FigurePlan> {
    let mut figures = Vec::new();
    for run in &p.runs {
        match &run.kind {
            FlowRunKind::Picture { look, .. } => {
                if look.decorative {
                    image_slots.push(ImageSlot::Decorative);
                } else {
                    let alt = best_alt(&look.alt_text.title, &look.alt_text.description);
                    if !alt.is_empty() {
                        let id = *next_fig_id;
                        *next_fig_id += 1;
                        image_slots.push(ImageSlot::Figure(id));
                        figures.push(FigurePlan { id, alt });
                    } else {
                        image_slots.push(ImageSlot::Decorative);
                    }
                }
            }
            FlowRunKind::Shape(shape) => {
                if let ShapeKind::Picture(pic) = &shape.kind {
                    if pic.decorative {
                        image_slots.push(ImageSlot::Decorative);
                    } else {
                        let alt = best_alt(&pic.alt_text.title, &pic.alt_text.description);
                        if !alt.is_empty() {
                            let id = *next_fig_id;
                            *next_fig_id += 1;
                            image_slots.push(ImageSlot::Figure(id));
                            figures.push(FigurePlan { id, alt });
                        } else {
                            image_slots.push(ImageSlot::Decorative);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    figures
}

fn collect_flow_cell_content(
    cell: &FlowCell,
    depth: usize,
    out_text: &mut String,
    out_figures: &mut Vec<FigurePlan>,
    image_slots: &mut Vec<ImageSlot>,
    next_fig_id: &mut usize,
) {
    if depth >= MAX_CELL_DEPTH {
        return;
    }
    for block in &cell.blocks {
        collect_block_content(block, depth + 1, out_text, out_figures, image_slots, next_fig_id);
    }
}

fn collect_block_content(
    block: &Block,
    depth: usize,
    out_text: &mut String,
    out_figures: &mut Vec<FigurePlan>,
    image_slots: &mut Vec<ImageSlot>,
    next_fig_id: &mut usize,
) {
    if depth > MAX_CELL_DEPTH {
        return;
    }
    match block {
        Block::Paragraph(p) => {
            let figs = collect_docx_paragraph_figures(p, image_slots, next_fig_id);
            out_figures.extend(figs);
            let vis = visible_flow_text(&p.text());
            let trimmed = vis.trim();
            if !trimmed.is_empty() {
                if !out_text.is_empty() {
                    out_text.push(' ');
                }
                out_text.push_str(trimmed);
            }
        }
        Block::Table(tbl) => {
            for row in tbl.rows.iter().take(MAX_TAGGED_TABLE_ROWS) {
                for cell in &row.cells {
                    collect_flow_cell_content(cell, depth + 1, out_text, out_figures, image_slots, next_fig_id);
                }
            }
        }
    }
}

fn xlsx_row_cells(cell_map: &HashMap<(u32, u32), &str>, row: u32, c0: u32, c1: u32) -> Vec<TableCellPlan> {
    let count = ((c1.saturating_sub(c0) as usize) + 1).min(MAX_TAGGED_TABLE_COLS);
    let mut cells = Vec::with_capacity(count);
    for dc in 0..count {
        let col = c0 + dc as u32;
        let txt = cell_map.get(&(row, col)).copied().unwrap_or("").trim().to_string();
        cells.push(TableCellPlan {
            text: txt,
            figures: Vec::new(),
        });
    }
    cells
}

#[allow(clippy::too_many_arguments)]
fn push_text_body_nodes(
    tb: &TextBody,
    is_title_ph: bool,
    emitted_heading: &mut bool,
    is_dec: bool,
    slide: &Slide,
    shape: &Shape,
    next_fig_id: &mut usize,
    out: &mut Vec<StructNode>,
) {
    let text = tb.text();
    let trimmed = text.trim();
    if !trimmed.is_empty() {
        if is_title_ph && !*emitted_heading {
            out.push(StructNode::Heading {
                level: 1,
                title: trimmed.to_string(),
            });
            *emitted_heading = true;
        } else {
            let mut list_items = Vec::new();
            let mut list_ordered = false;
            for p in &tb.paragraphs {
                let p_text: String = p.runs.iter().map(|r| r.text.as_str()).collect();
                let p_trimmed = p_text.trim();
                if p_trimmed.is_empty() {
                    continue;
                }
                if let Some(bullet) = &p.bullet {
                    let ord = bullet.auto.is_some();
                    if !list_items.is_empty() && list_ordered != ord {
                        out.push(StructNode::List {
                            ordered: list_ordered,
                            items: std::mem::take(&mut list_items),
                        });
                    }
                    list_ordered = ord;
                    list_items.push(ListItemNode {
                        has_label: true,
                        body_text: p_trimmed.to_string(),
                        figures: Vec::new(),
                    });
                } else {
                    if !list_items.is_empty() {
                        out.push(StructNode::List {
                            ordered: list_ordered,
                            items: std::mem::take(&mut list_items),
                        });
                    }
                    out.push(StructNode::Paragraph {
                        text: p_trimmed.to_string(),
                    });
                }
            }
            if !list_items.is_empty() {
                out.push(StructNode::List {
                    ordered: list_ordered,
                    items: list_items,
                });
            }
        }
    } else if !is_dec
        && let Some(alt) = slide_shape_alt(slide, shape)
    {
        let fig_id = *next_fig_id;
        *next_fig_id += 1;
        out.push(StructNode::Figure(FigurePlan { id: fig_id, alt }));
    }
}

fn is_shape_decorative(slide: &Slide, shape: &Shape) -> bool {
    slide.decorative_shapes.contains(&shape.id)
        || matches!(&shape.kind, ShapeKind::Picture(p) if p.decorative)
}

fn slide_shape_alt(slide: &Slide, shape: &Shape) -> Option<String> {
    let alt_entry = slide.shape_alt_texts.get(&shape.id).or_else(|| match &shape.kind {
        ShapeKind::Picture(p) => Some(&p.alt_text),
        _ => None,
    });
    alt_entry.and_then(|a| {
        let s = best_alt(&a.title, &a.description);
        (!s.is_empty()).then_some(s)
    })
}

fn best_alt(title: &str, desc: &str) -> String {
    let d = desc.trim();
    if !d.is_empty() {
        return d.to_string();
    }
    title.trim().to_string()
}

fn is_ordered_list(flow: &FlowDocument, num_id: u32, level: u32) -> bool {
    flow.styles
        .numbering
        .level(num_id, level)
        .is_some_and(|lv| !matches!(lv.format.as_str(), "bullet" | "none" | ""))
}

fn normalize_match_text(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && !c.is_control() && *c != '\u{FFFC}' && *c != '\u{00AD}')
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_short_list_marker(norm: &str) -> bool {
    let count = norm.chars().count();
    if count == 0 || count > 5 {
        return false;
    }
    if count == 1 {
        let ch = norm.chars().next().unwrap();
        if !ch.is_alphanumeric() {
            return true;
        }
    }
    norm.ends_with('.') || norm.ends_with(')') || norm.starts_with('(')
}

/// One painted body text run recorded during `PdfWriter::write_page`.
#[derive(Clone, Debug)]
struct PaintedTextSpan {
    id: Identifier,
    page_idx: usize,
    rect: Rect,
    norm: String,
}

/// One painted non-decorative body image recorded during `PdfWriter::write_page`.
#[derive(Clone, Debug)]
struct PaintedImageSpan {
    id: Identifier,
    page_idx: usize,
    rect: Rect,
}

/// One tagged `/Link` annotation recorded during `PdfWriter::write_page`.
#[derive(Clone, Debug)]
struct TaggedLinkAnnot {
    id: Identifier,
    page_idx: usize,
    rect: Rect,
}

/// Runtime builder active during `PdfWriter::write_page` and `PdfWriter::finish` for PDF/UA-1 & PDF/A-2a.
pub struct TaggedPdfBuilder {
    plan: DocumentStructurePlan,
    text_spans: Vec<PaintedTextSpan>,
    figure_bindings: HashMap<usize, PaintedImageSpan>,
    image_slot_cursor: usize,
    link_annots: Vec<TaggedLinkAnnot>,
    page_count: usize,
}

impl TaggedPdfBuilder {
    pub fn new(plan: DocumentStructurePlan) -> Self {
        Self {
            plan,
            text_spans: Vec::new(),
            figure_bindings: HashMap::new(),
            image_slot_cursor: 0,
            link_annots: Vec::new(),
            page_count: 0,
        }
    }

    fn header_or_footer_kind(&self, page_pt: (f32, f32), y_pt: (f32, f32)) -> Option<ArtifactType> {
        if let Some(top_margin) = self.plan.header_margin_pt
            && y_pt.1 <= top_margin + 1.0
        {
            return Some(ArtifactType::Header);
        }
        if let Some(bot_margin) = self.plan.footer_margin_pt
            && y_pt.0 >= (page_pt.1 - bot_margin - 1.0)
        {
            return Some(ArtifactType::Footer);
        }
        None
    }

    /// Start an `/Artifact` marked-content sequence for non-semantic geometry (quads, paths, borders, shadows).
    pub fn begin_artifact(
        &self,
        page_pt: (f32, f32),
        record_y_pt: Option<(f32, f32)>,
        surface: &mut Surface<'_>,
    ) {
        let kind = record_y_pt
            .and_then(|y| self.header_or_footer_kind(page_pt, y))
            .unwrap_or(ArtifactType::Layout);
        let _ = surface.start_tagged(ContentTag::Artifact(Artifact::new(kind, None)));
    }

    /// Start a marked-content sequence for a painted glyph run (`Artifact` if in header/footer margin,
    /// otherwise tagged `Identifier` recorded with its page rect and Unicode text for exact 1:1 matching).
    pub fn begin_text_span(
        &mut self,
        page_idx: usize,
        page_pt: (f32, f32),
        rect_pt: Rect,
        text: String,
        surface: &mut Surface<'_>,
    ) {
        if let Some(kind) = self.header_or_footer_kind(page_pt, (rect_pt.top(), rect_pt.bottom())) {
            let _ = surface.start_tagged(ContentTag::Artifact(Artifact::new(kind, None)));
            return;
        }
        let id = surface.start_tagged(ContentTag::Other);
        let norm = normalize_match_text(&text);
        self.text_spans.push(PaintedTextSpan {
            id,
            page_idx,
            rect: rect_pt,
            norm,
        });
    }

    /// Start a marked-content sequence for a painted `PaintRecord::Image`.
    /// Header/footer and decorative images are emitted as `/Artifact` (0 MCIDs); non-decorative
    /// body images are bound directly to their `StructNode::Figure` with exact `page_idx` and `BBox`.
    pub fn begin_image_span(
        &mut self,
        page_idx: usize,
        page_pt: (f32, f32),
        rect_pt: Rect,
        surface: &mut Surface<'_>,
    ) {
        if let Some(kind) = self.header_or_footer_kind(page_pt, (rect_pt.top(), rect_pt.bottom())) {
            let _ = surface.start_tagged(ContentTag::Artifact(Artifact::new(kind, Some(rect_pt))));
            return;
        }
        let slot = self.plan.image_slots.get(self.image_slot_cursor).copied();
        if slot.is_some() {
            self.image_slot_cursor += 1;
        }
        match slot {
            Some(ImageSlot::Figure(fig_id)) => {
                let id = surface.start_tagged(ContentTag::Other);
                self.figure_bindings.insert(
                    fig_id,
                    PaintedImageSpan {
                        id,
                        page_idx,
                        rect: rect_pt,
                    },
                );
            }
            Some(ImageSlot::Decorative) | None => {
                let _ = surface.start_tagged(ContentTag::Artifact(Artifact::new(
                    ArtifactType::Layout,
                    Some(rect_pt),
                )));
            }
        }
    }

    /// Record a tagged link annotation `Identifier` obtained from `page.add_tagged_annotation`.
    pub fn push_link_annotation(&mut self, id: Identifier, page_idx: usize, rect_pt: Rect) {
        self.link_annots.push(TaggedLinkAnnot {
            id,
            page_idx,
            rect: rect_pt,
        });
    }

    /// Record completion of one written page (no synthetic empty MCIDs minted).
    pub fn finish_page(&mut self) {
        self.page_count += 1;
    }

    /// Attach the completed `TagTree` and `Outline` to `document` immediately before `document.finish()`.
    pub fn finalize(self, document: &mut krilla::Document) {
        // 1. Collect all expected text leaves in exact reading order.
        let mut leaf_specs = Vec::new();
        for node in &self.plan.nodes {
            collect_leaf_specs(node, &mut leaf_specs);
        }

        // 2. Match painted text spans 1-to-1 against expected text leaves.
        let match_result = match_text_spans(&leaf_specs, &self.text_spans);

        let mut build_ctx = TreeBuildCtx {
            spans: &self.text_spans,
            assigned: &match_result.assigned,
            extra_before: &match_result.extra_before,
            leaf_cursor: 0,
            figure_bindings: &self.figure_bindings,
            link_annots: &self.link_annots,
            link_used: vec![false; self.link_annots.len()],
        };

        let mut tree = TagTree::new();
        for node in &self.plan.nodes {
            if let Some(group) = build_tag_group(node, &mut build_ctx) {
                tree.push(group);
            }
        }

        // Attach any leftover unmatched text spans inside a trailing P so zero MCIDs are orphaned.
        if !match_result.trailing_spans.is_empty() {
            let mut trailing = TagGroup::new(Tag::P);
            build_ctx.push_spans_with_links(&mut trailing, &match_result.trailing_spans);
            tree.push(trailing);
        }

        // Any remaining link annotations (e.g. non-text link) MUST be nested inside a block P,
        // never placed directly under /Document (PDF/UA-1 inline-element nesting rule).
        let mut unused_links = Vec::new();
        for (idx, annot) in self.link_annots.iter().enumerate() {
            if !build_ctx.link_used[idx] {
                unused_links.push(annot.id);
            }
        }
        if !unused_links.is_empty() {
            let mut p = TagGroup::new(Tag::P);
            for annot_id in unused_links {
                let mut link_group = TagGroup::new(Tag::Link);
                link_group.push(annot_id);
                p.push(link_group);
            }
            tree.push(p);
        }

        document.set_tag_tree(tree);

        // Build nested /Outlines tree clamped to valid page indices (Matterhorn 14-001).
        let max_page = self.page_count.saturating_sub(1);
        let outline = build_outline(&self.plan.outline, max_page);
        document.set_outline(outline);
    }
}

#[derive(Clone, Debug)]
enum LeafSpec {
    Text { expected_norm: String },
    ListLabel { next_body_norm: String },
}

// limit-ok: nesting depth is strictly bounded (Section -> Table/List -> leaf, <= 3 levels)
fn collect_leaf_specs(node: &StructNode, out: &mut Vec<LeafSpec>) {
    match node {
        StructNode::Section(children) => {
            for child in children {
                collect_leaf_specs(child, out);
            }
        }
        StructNode::Heading { title, .. } => {
            out.push(LeafSpec::Text {
                expected_norm: normalize_match_text(title),
            });
        }
        StructNode::Paragraph { text } | StructNode::Note { text } => {
            out.push(LeafSpec::Text {
                expected_norm: normalize_match_text(text),
            });
        }
        StructNode::List { items, .. } => {
            for item in items {
                let body_norm = normalize_match_text(&item.body_text);
                if item.has_label {
                    out.push(LeafSpec::ListLabel {
                        next_body_norm: body_norm.clone(),
                    });
                }
                out.push(LeafSpec::Text {
                    expected_norm: body_norm,
                });
            }
        }
        StructNode::Table { header_rows, body_rows } => {
            for row in header_rows.iter().chain(body_rows.iter()) {
                for cell in row {
                    out.push(LeafSpec::Text {
                        expected_norm: normalize_match_text(&cell.text),
                    });
                }
            }
        }
        StructNode::Figure(_) => {}
    }
}

struct MatchResult {
    assigned: Vec<Vec<usize>>,
    extra_before: Vec<Vec<usize>>,
    trailing_spans: Vec<usize>,
}

fn span_starts_leaf(span_norm: &str, leaf: &LeafSpec) -> bool {
    if span_norm.is_empty() {
        return false;
    }
    match leaf {
        LeafSpec::Text { expected_norm } => {
            !expected_norm.is_empty()
                && (expected_norm.starts_with(span_norm) || span_norm.starts_with(expected_norm.as_str()))
        }
        LeafSpec::ListLabel { next_body_norm } => {
            is_short_list_marker(span_norm) && !next_body_norm.starts_with(span_norm)
        }
    }
}

fn match_text_spans(leaves: &[LeafSpec], spans: &[PaintedTextSpan]) -> MatchResult {
    // limit-ok: leaves.len() is bounded by MAX_STRUCTURE_NODES and MAX_TAGGED_TABLE_ROWS * MAX_TAGGED_TABLE_COLS
    let mut assigned = vec![Vec::new(); leaves.len()];
    // limit-ok: leaves.len() is bounded by MAX_STRUCTURE_NODES and MAX_TAGGED_TABLE_ROWS * MAX_TAGGED_TABLE_COLS
    let mut extra_before = vec![Vec::new(); leaves.len()];
    let mut pos = 0usize;

    for (i, leaf) in leaves.iter().enumerate() {
        if pos >= spans.len() {
            break;
        }
        match leaf {
            LeafSpec::ListLabel { next_body_norm } => {
                let cur = &spans[pos].norm;
                // If the very next span starts the LBody text, then `spans[pos]` is definitely the label
                // (even when the body text also happens to begin with digits like "1.5%").
                let next_matches_body = spans
                    .get(pos + 1)
                    .is_some_and(|nx| !next_body_norm.is_empty() && !nx.norm.is_empty() && next_body_norm.starts_with(&nx.norm));
                let cur_is_body_start = !next_body_norm.is_empty()
                    && !cur.is_empty()
                    && next_body_norm.starts_with(cur)
                    && !next_matches_body;
                if !cur_is_body_start {
                    assigned[i].push(pos);
                    pos += 1;
                }
            }
            LeafSpec::Text { expected_norm } => {
                if expected_norm.is_empty() {
                    continue;
                }
                // Try direct match; if mismatched, use bounded lookahead to distinguish a skipped
                // empty/unrendered leaf vs extra painted spans (e.g. repeated table header rows).
                if !span_starts_leaf(&spans[pos].norm, leaf) {
                    let upcoming_leaf_matches = leaves
                        .iter()
                        .skip(i + 1)
                        .take(MATCH_LOOKAHEAD)
                        .any(|later| span_starts_leaf(&spans[pos].norm, later));
                    if upcoming_leaf_matches {
                        continue;
                    }
                    if let Some(rel) = spans[pos + 1..]
                        .iter()
                        .take(MATCH_LOOKAHEAD)
                        .position(|sp| span_starts_leaf(&sp.norm, leaf))
                    {
                        for k in pos..(pos + 1 + rel) {
                            extra_before[i].push(k);
                        }
                        pos += 1 + rel;
                    } else {
                        // Fallback for dynamic fields (DATE / SEQ / etc.) whose painted text differs.
                        assigned[i].push(pos);
                        pos += 1;
                        continue;
                    }
                }

                // Prefix-accumulate all runs belonging to this leaf (inline styles, links, wrapped lines).
                let mut matched_bytes = 0usize;
                while pos < spans.len() {
                    let sn = &spans[pos].norm;
                    if sn.is_empty() {
                        assigned[i].push(pos);
                        pos += 1;
                        continue;
                    }
                    let rem = &expected_norm[matched_bytes..];
                    if rem.starts_with(sn) {
                        matched_bytes += sn.len();
                        assigned[i].push(pos);
                        pos += 1;
                        if matched_bytes >= expected_norm.len() {
                            break;
                        }
                    } else if matched_bytes == 0 && sn.starts_with(expected_norm.as_str()) {
                        assigned[i].push(pos);
                        pos += 1;
                        break;
                    } else if matched_bytes > 0 {
                        // Stop if this span begins the next leaf.
                        let next_leaf_hit = leaves
                            .iter()
                            .skip(i + 1)
                            .take(2)
                            .any(|later| span_starts_leaf(sn, later));
                        if next_leaf_hit {
                            break;
                        }
                        if let Some(found) = rem.find(sn.as_str()) {
                            matched_bytes += found + sn.len();
                            assigned[i].push(pos);
                            pos += 1;
                            if matched_bytes >= expected_norm.len() {
                                break;
                            }
                        } else {
                            break;
                        }
                    } else {
                        break;
                    }
                }
            }
        }
    }

    let trailing_spans = (pos..spans.len()).collect();
    MatchResult {
        assigned,
        extra_before,
        trailing_spans,
    }
}

struct TreeBuildCtx<'a> {
    spans: &'a [PaintedTextSpan],
    assigned: &'a [Vec<usize>],
    extra_before: &'a [Vec<usize>],
    leaf_cursor: usize,
    figure_bindings: &'a HashMap<usize, PaintedImageSpan>,
    link_annots: &'a [TaggedLinkAnnot],
    link_used: Vec<bool>,
}

impl<'a> TreeBuildCtx<'a> {
    fn take_leaf_spans(&mut self) -> (&'a [usize], &'a [usize]) {
        let idx = self.leaf_cursor;
        self.leaf_cursor += 1;
        let main = self.assigned.get(idx).map(Vec::as_slice).unwrap_or(&[]);
        let extra = self.extra_before.get(idx).map(Vec::as_slice).unwrap_or(&[]);
        (extra, main)
    }

    fn find_link_for_span(&self, span: &PaintedTextSpan) -> Option<usize> {
        self.link_annots.iter().enumerate().find_map(|(idx, annot)| {
            (!self.link_used[idx]
                && annot.page_idx == span.page_idx
                && span_overlaps_link(span.rect, annot.rect))
            .then_some(idx)
        })
    }

    /// Push span identifiers into `group`, wrapping any spans that overlap a tagged `/Link`
    /// annotation together with that annotation's `OBJR` inside a child `Tag::Link` group.
    fn push_spans_with_links(&mut self, group: &mut TagGroup, span_indices: &[usize]) -> bool {
        let mut any = false;
        let mut i = 0usize;
        while i < span_indices.len() {
            let sp = &self.spans[span_indices[i]];
            if let Some(link_idx) = self.find_link_for_span(sp) {
                let annot = &self.link_annots[link_idx];
                self.link_used[link_idx] = true;
                let mut link_group = TagGroup::new(Tag::Link);
                link_group.push(sp.id);
                i += 1;
                while i < span_indices.len() {
                    let next_sp = &self.spans[span_indices[i]];
                    if next_sp.page_idx == annot.page_idx && span_overlaps_link(next_sp.rect, annot.rect) {
                        link_group.push(next_sp.id);
                        i += 1;
                    } else {
                        break;
                    }
                }
                link_group.push(annot.id);
                group.push(link_group);
                any = true;
            } else {
                group.push(sp.id);
                any = true;
                i += 1;
            }
        }
        any
    }

    fn build_figure(&self, fig: &FigurePlan) -> Option<TagGroup> {
        let span = self.figure_bindings.get(&fig.id)?;
        let tag = Tag::Figure(Some(fig.alt.clone()))
            .with_placement(Some(Placement::Block))
            .with_bbox(Some(BBox::new(span.page_idx, span.rect)));
        let mut g = TagGroup::new(tag);
        g.push(span.id);
        Some(g)
    }
}

/// Whether a painted text run's bounding box belongs to a hyperlink annotation rectangle.
/// `flow_layout` pads link annotation boxes by ~2 pt horizontally; insetting wide links by 1.5 pt
/// prevents adjacent trailing punctuation (e.g. `.`) immediately outside the link from being swallowed.
fn span_overlaps_link(span: Rect, link: Rect) -> bool {
    let sx0 = span.left();
    let sy0 = span.top();
    let sx1 = span.right();
    let sy1 = span.bottom();
    let lw = (link.right() - link.left()).max(0.1);
    let inset = if lw > 6.0 { 1.5 } else { 0.0 };
    let lx0 = link.left() + inset;
    let ly0 = link.top() - 2.0;
    let lx1 = link.right() - inset;
    let ly1 = link.bottom() + 2.0;
    let oy = sy1.min(ly1) - sy0.max(ly0);
    if oy <= 0.0 {
        return false;
    }
    let ox = sx1.min(lx1) - sx0.max(lx0);
    if ox <= 0.0 {
        return false;
    }
    let sw = (sx1 - sx0).max(0.1);
    let cx = (sx0 + sx1) * 0.5;
    (cx >= lx0 && cx <= lx1) || (ox / sw >= 0.65)
}

// limit-ok: nesting depth is strictly bounded (Section -> Table/List -> leaf, <= 3 levels)
fn build_tag_group(node: &StructNode, ctx: &mut TreeBuildCtx<'_>) -> Option<TagGroup> {
    match node {
        StructNode::Section(children) => {
            let mut sect = TagGroup::new(Tag::Section);
            let mut any = false;
            for child in children {
                if let Some(g) = build_tag_group(child, ctx) {
                    sect.push(g);
                    any = true;
                }
            }
            any.then_some(sect)
        }
        StructNode::Heading { level, title } => {
            let (extra, main) = ctx.take_leaf_spans();
            let nz = NonZeroU16::new((*level).clamp(1, 6)).unwrap_or(NonZeroU16::MIN);
            let mut g = TagGroup::new(Tag::Hn(nz, Some(title.clone())));
            let mut any = false;
            if !extra.is_empty() {
                any |= ctx.push_spans_with_links(&mut g, extra);
            }
            any |= ctx.push_spans_with_links(&mut g, main);
            any.then_some(g)
        }
        StructNode::Paragraph { .. } => {
            let (extra, main) = ctx.take_leaf_spans();
            let mut g = TagGroup::new(Tag::P);
            let mut any = false;
            if !extra.is_empty() {
                any |= ctx.push_spans_with_links(&mut g, extra);
            }
            any |= ctx.push_spans_with_links(&mut g, main);
            any.then_some(g)
        }
        StructNode::Figure(fig) => ctx.build_figure(fig),
        StructNode::Note { .. } => {
            let (extra, main) = ctx.take_leaf_spans();
            let mut g = TagGroup::new(Tag::Note);
            let mut any = false;
            if !extra.is_empty() {
                any |= ctx.push_spans_with_links(&mut g, extra);
            }
            any |= ctx.push_spans_with_links(&mut g, main);
            any.then_some(g)
        }
        StructNode::List { ordered, items } => {
            let numbering = if *ordered {
                ListNumbering::Decimal
            } else {
                ListNumbering::Disc
            };
            let mut list = TagGroup::new(Tag::L(numbering));
            let mut any_li = false;
            for item in items {
                let mut li = TagGroup::new(Tag::LI);
                let mut any_part = false;
                if item.has_label {
                    let (extra, main) = ctx.take_leaf_spans();
                    let mut lbl = TagGroup::new(Tag::Lbl);
                    let mut has_lbl = false;
                    if !extra.is_empty() {
                        has_lbl |= ctx.push_spans_with_links(&mut lbl, extra);
                    }
                    has_lbl |= ctx.push_spans_with_links(&mut lbl, main);
                    if has_lbl {
                        li.push(lbl);
                        any_part = true;
                    }
                }
                let (extra, main) = ctx.take_leaf_spans();
                let mut body = TagGroup::new(Tag::LBody);
                let mut has_body = false;
                if !extra.is_empty() {
                    has_body |= ctx.push_spans_with_links(&mut body, extra);
                }
                has_body |= ctx.push_spans_with_links(&mut body, main);
                for fig in &item.figures {
                    if let Some(fg) = ctx.build_figure(fig) {
                        body.push(fg);
                        has_body = true;
                    }
                }
                if has_body {
                    li.push(body);
                    any_part = true;
                }
                if any_part {
                    list.push(li);
                    any_li = true;
                }
            }
            any_li.then_some(list)
        }
        StructNode::Table { header_rows, body_rows } => {
            let mut table = TagGroup::new(Tag::Table);
            let mut any_section = false;
            if !header_rows.is_empty() {
                let mut thead = TagGroup::new(Tag::THead);
                let mut any_tr = false;
                for row in header_rows {
                    let mut tr = TagGroup::new(Tag::TR);
                    for cell in row {
                        let (extra, main) = ctx.take_leaf_spans();
                        let mut th = TagGroup::new(Tag::TH(TableHeaderScope::Column));
                        if !extra.is_empty() {
                            ctx.push_spans_with_links(&mut th, extra);
                        }
                        ctx.push_spans_with_links(&mut th, main);
                        for fig in &cell.figures {
                            if let Some(fg) = ctx.build_figure(fig) {
                                th.push(fg);
                            }
                        }
                        tr.push(th);
                    }
                    thead.push(tr);
                    any_tr = true;
                }
                if any_tr {
                    table.push(thead);
                    any_section = true;
                }
            }
            if !body_rows.is_empty() {
                let mut tbody = TagGroup::new(Tag::TBody);
                let mut any_tr = false;
                for row in body_rows {
                    let mut tr = TagGroup::new(Tag::TR);
                    for cell in row {
                        let (extra, main) = ctx.take_leaf_spans();
                        let mut td = TagGroup::new(Tag::TD);
                        if !extra.is_empty() {
                            ctx.push_spans_with_links(&mut td, extra);
                        }
                        ctx.push_spans_with_links(&mut td, main);
                        for fig in &cell.figures {
                            if let Some(fg) = ctx.build_figure(fig) {
                                td.push(fg);
                            }
                        }
                        tr.push(td);
                    }
                    tbody.push(tr);
                    any_tr = true;
                }
                if any_tr {
                    table.push(tbody);
                    any_section = true;
                }
            }
            any_section.then_some(table)
        }
    }
}

fn build_outline(entries: &[OutlineEntry], max_page: usize) -> Outline {
    let mut outline = Outline::new();
    let mut stack: Vec<(u16, OutlineNode)> = Vec::new();

    for entry in entries {
        let dest = XyzDestination::new(entry.page_index.min(max_page), Point::from_xy(0.0, 0.0));
        let node = OutlineNode::new(entry.title.clone(), dest);
        while let Some((top_lvl, _)) = stack.last() {
            if *top_lvl >= entry.level {
                if let Some((_, finished)) = stack.pop() {
                    if let Some((_, parent)) = stack.last_mut() {
                        parent.push_child(finished);
                    } else {
                        outline.push_child(finished);
                    }
                }
            } else {
                break;
            }
        }
        stack.push((entry.level, node));
    }
    while let Some((_, finished)) = stack.pop() {
        if let Some((_, parent)) = stack.last_mut() {
            parent.push_child(finished);
        } else {
            outline.push_child(finished);
        }
    }
    outline
}
