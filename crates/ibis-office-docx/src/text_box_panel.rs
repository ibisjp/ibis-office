// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! テキスト ボックス (Word's 挿入 > テキスト ボックス): inserting a text box
//! at the caret, and the sidebar panel that edits the text of the text box
//! at the caret.

use crate::shell::chrome::TypedNumber as _;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use crate::shell::palette::rgb;
use ibis_doc_model::{FlowCommand, FlowPos, FlowRunKind, Rgb, ShapeKind};

use crate::shell::chrome::{ShownNumber, SidebarPanel, SpinnerSpec, Typed};
use crate::shell::editor::BaseEditor;
use crate::ext::*;

/// A rotation in 60000ths of a degree as the panel's field shows it (degrees, without a trailing `.0`).
fn degrees(rotation: i32) -> String {
    let d = f64::from(rotation) / 60_000.0;
    crate::shell::chrome::number_text(if (d - d.round()).abs() < 1e-6 { format!("{}", d.round() as i64) } else { format!("{d:.2}") })
}

/// What the panel shows of a text box: where it is, its text, size, place and text format.
#[derive(Clone, Debug, PartialEq)]
pub struct TextBoxInfo {
    pub at: FlowPos,
    pub(crate) text: String,
    /// Width, height and offset (points) and the rotation (degrees), as the panel's fields hold them.
    pub geometry: [String; 5],
    /// The rotation as the shape keeps it (60000ths of a degree), for the rotation field's `ShownNumber`.
    pub(crate) rotation: i32,
    pub(crate) font_size: String,
    pub color: String,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) floating: bool,
    /// Whether it holds text (a text box); a drawn shape does not.
    pub(crate) has_text: bool,
    /// The fill and the line's colours (`RRGGBB`, empty for none) and the line's width (points).
    pub fill: String,
    pub line: String,
    pub(crate) line_width: String,
    /// The transparency in percent of the fill and of the outline (empty where the shape has none; GitHub issue #365).
    pub fill_transparency: String,
    pub line_transparency: String,
    /// A straight line (it has arrow ends, no fill).
    pub(crate) is_line: bool,
    /// The outline as it is (the line's, or the shape's), for a change to start from.
    pub stroke: Option<ibis_doc_model::Stroke>,
    /// The dash pattern of the outline, whether the fill is a gradient, whether the shape has a shadow.
    pub dash: ibis_doc_model::LineDash,
    pub(crate) gradient: bool,
    pub(crate) shadow: bool,
    /// A glow, soft edges, a reflection.
    pub(crate) glow: bool,
    pub(crate) soft_edge: bool,
    pub(crate) reflection: bool,
    /// Vertical anchor of the text (top, middle, bottom).
    pub anchor: ibis_doc_model::VerticalAnchor,
    pub effects:super::text_box_effects::EffectModel,
}

/// The panel's fields, and the text box they edit.
pub struct TextBoxState {
    pub text: Entity<TextareaState>,
    /// Width, height, left and top (points) and the rotation (degrees).
    pub geometry: [Entity<InputState>; 5],
    pub(crate) font_size: Entity<InputState>,
    pub color: Entity<InputState>,
    pub fill: Entity<InputState>,
    pub line: Entity<InputState>,
    pub line_width: Entity<InputState>,
    pub fill_transparency: Entity<InputState>,
    pub line_transparency: Entity<InputState>,
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    /// A line's arrows at its start and its end.
    pub(crate) head: bool,
    pub(crate) tail: bool,
    /// The outline's dash pattern, a gradient fill, a shadow.
    pub dash_ui: crate::shell::shape_format_pane::DashUi,
    pub(crate) gradient: bool,
    pub(crate) shadow: bool,
    pub(crate) glow: bool,
    pub(crate) soft_edge: bool,
    pub(crate) reflection: bool,
    pub effects:super::text_box_effects::EffectEditor,
    /// Whether the text's outline, shadow and glow are on (the text tab's checkboxes).
    pub text_enabled: [bool; 3],
    pub(crate) anchor: ibis_doc_model::VerticalAnchor,
    /// What was shown when the panel opened or last applied: the changes are those from it.
    pub(crate) initial: TextBoxInfo,
    pub(crate) _subscriptions: Vec<Subscription>,
}

/// A text box's text being edited in place (a double click on it): the caret and selection
/// painted over the box on the page, using the same `TextEditing` + `CaretMarks` component as PowerPoint and Excel.
pub struct BoxEdit {
    pub at: FlowPos,
    pub page: usize,
    /// The box on its page (points).
    pub frame: (f32, f32, f32, f32),
    pub(crate) edit: crate::shell::text_edit::TextEditing,
    /// Where the box's text was painted on the page (for caret/selection and mouse hit-testing).
    pub positions: crate::render::rich_text::TextPositions,
    pub(crate) goal_x: Option<(usize, f32)>,
    /// Page point `(x, y)` from a double-click that opened `BoxEdit`, to place the caret once painted.
    pub(crate) pending_page_click: Option<(f32, f32)>,
    /// Character anchor when dragging a selection inside the box.
    pub(crate) drag_anchor: Option<usize>,
}

/// Points as the fields show them (a whole number without the decimals).
fn points(emu: i64) -> String {
    let v = emu as f64 / 12_700.0;
    crate::shell::chrome::number_text(if (v - v.round()).abs() < 0.005 { format!("{}", v.round() as i64) } else { format!("{v:.1}") })
}

fn emu(text: &str) -> Option<i64> {
    text.parse_typed::<f64>().ok().filter(|v| v.is_finite() && v.abs() < 10_000.0).map(|v| (v * 12_700.0).round() as i64)
}

/// The wrapping a floating shape's panel offers.
const WRAPS: [(&str, &str, ibis_doc_model::PictureWrapType); 5] = [
    ("shape-wrap-square", "docx.picture.wrap.square", ibis_doc_model::PictureWrapType::Square),
    ("shape-wrap-tight", "docx.picture.wrap.tight", ibis_doc_model::PictureWrapType::Tight),
    ("shape-wrap-top-bottom", "docx.picture.wrap.top-and-bottom", ibis_doc_model::PictureWrapType::TopAndBottom),
    ("shape-wrap-behind", "docx.picture.wrap.behind-text", ibis_doc_model::PictureWrapType::BehindText),
    ("shape-wrap-front", "docx.picture.wrap.in-front-of-text", ibis_doc_model::PictureWrapType::InFrontOfText),
];

/// A drag moving, resizing or turning a floating text box or picture: the page and the box it is of, and the gesture (`shell::shape_gesture`, the same one the sheet and the slide use), whose
/// pointer is in points of the page.
#[derive(Clone, Debug)]
pub struct BoxDrag {
    pub(crate) at: FlowPos,
    pub(crate) page: usize,
    /// Where the box was on its page when the drag began (points).
    pub(crate) frame: (f32, f32, f32, f32),
    /// The box's offset from its anchor when it began (EMU).
    pub(crate) offset: (i64, i64),
    /// Whether the dragged target is an inline picture (`FlowRunKind::Picture` / `PictureControl` or non-floating `ShapeKind::Picture`).
    pub(crate) is_inline_picture: bool,
    pub(crate) drag: crate::shell::shape_gesture::ShapeDrag,
}

/// Points of a page as the gesture's pointer (its pixels are the page's points).
fn at_point(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn emu_rect(frame: (f32, f32, f32, f32)) -> ibis_doc_model::EmuRect {
    let emu = |v: f32| (v * 12_700.0) as i64;
    ibis_doc_model::EmuRect::new(emu(frame.0), emu(frame.1), emu(frame.2), emu(frame.3))
}

fn handle_of(hx: i8, hy: i8) -> ibis_doc_model::ResizeHandle {
    ibis_doc_model::ResizeHandle::ALL.into_iter().find(|h| h.anchor() == ((hx + 1) as u8, (hy + 1) as u8)).unwrap_or(ibis_doc_model::ResizeHandle::BottomRight)
}

impl BoxDrag {
    /// The box carried from where the press was.
    pub(crate) fn carry(at: FlowPos, page: usize, frame: (f32, f32, f32, f32), offset: (i64, i64), is_inline_picture: bool, start: (f32, f32)) -> Self {
        let drag = crate::shell::shape_gesture::ShapeDrag::carry(vec![(ibis_doc_model::ShapeId(0), emu_rect(frame))], at_point(start.0, start.1));
        Self { at, page, frame, offset, is_inline_picture, drag }
    }

    /// A handle of the box taken (each axis -1 the left / top, 0 or 1 the right / bottom); a picture's corners keep its aspect.
    pub(crate) fn resize(at: FlowPos, page: usize, frame: (f32, f32, f32, f32), offset: (i64, i64), is_inline_picture: bool, handle: (i8, i8), keep_aspect: bool, rotation: i32, start: (f32, f32)) -> Self {
        let drag = crate::shell::shape_gesture::ShapeDrag::resize(ibis_doc_model::ShapeId(0), handle_of(handle.0, handle.1), emu_rect(frame), rotation, keep_aspect, at_point(start.0, start.1));
        Self { at, page, frame, offset, is_inline_picture, drag }
    }

    /// The rotation handle taken, the box having `rotation`.
    pub(crate) fn turn(at: FlowPos, page: usize, frame: (f32, f32, f32, f32), offset: (i64, i64), rotation: i32, start: (f32, f32)) -> Self {
        let (x, y, w, h) = frame;
        let drag = crate::shell::shape_gesture::ShapeDrag::turn(ibis_doc_model::ShapeId(0), rotation, at_point(x + w / 2.0, y + h / 2.0), at_point(start.0, start.1));
        Self { at, page, frame, offset, is_inline_picture: false, drag }
    }

    /// How far the pointer has gone from where the press was (points).
    pub fn delta(&self) -> (f32, f32) {
        (f32::from(self.drag.current.x - self.drag.start.x), f32::from(self.drag.current.y - self.drag.start.y))
    }

    /// The pointer at `delta` from where the press was (points).
    pub fn set_delta(&mut self, delta: (f32, f32)) {
        let (x, y) = self.start();
        self.drag.current = at_point(x + delta.0, y + delta.1);
    }

    /// Where the press was (points of the page).
    pub fn start(&self) -> (f32, f32) {
        (f32::from(self.drag.start.x), f32::from(self.drag.start.y))
    }

    /// The pointer has not gone 2 points: a click.
    pub fn still(&self) -> bool {
        let (dx, dy) = self.delta();
        dx.abs() < 2.0 && dy.abs() < 2.0
    }

    /// The drag carries the box (not a resize or a turn).
    pub fn is_move(&self) -> bool {
        matches!(self.drag.gesture, crate::shell::shape_gesture::Gesture::Move { .. })
    }
}

/// Whether `shape` is how the layout draws the inline picture of `media` that is cut, outlined or recoloured (a shape of its
/// own, with no id and no anchor).
/// The laid-out frame of the SmartArt graphic shape `id` is a shape of (the first of its group in `shape_groups`), on the page of `items`.
fn diagram_frame_of<'a>(doc: &ibis_doc_model::FlowDocument, items: &'a [super::flow_layout::Item], id: ibis_doc_model::ShapeId) -> Option<&'a super::flow_layout::Item> {
    doc.shape_groups.iter().find_map(|g| match g.children.first() {
        Some(ibis_doc_model::GroupMember::Shape(frame)) if g.children.iter().skip(1).any(|m| matches!(m, ibis_doc_model::GroupMember::Shape(s) if *s == id)) => {
            items.iter().find(|i| matches!(i, super::flow_layout::Item::Shape { shape, .. } if shape.id == *frame && is_diagram(shape)))
        }
        _ => None,
    })
}

/// Whether shape `id` is a shape of a SmartArt graphic laid out on the page of `items`.
fn diagram_member(doc: &ibis_doc_model::FlowDocument, items: &[super::flow_layout::Item], id: ibis_doc_model::ShapeId) -> bool {
    diagram_frame_of(doc, items, id).is_some()
}

/// A SmartArt graphic's frame (its shapes are attached to it).
fn is_diagram(shape: &ibis_doc_model::Shape) -> bool {
    matches!(shape.kind, ShapeKind::Placeholder(ibis_doc_model::Placeholder::Diagram))
}

/// The objects that stand in a line of text as one character and are selected whole: a picture, a chart, a SmartArt graphic (K0142 T16).
fn is_inline_object(shape: &ibis_doc_model::Shape) -> bool {
    matches!(shape.kind, ShapeKind::Picture(_) | ShapeKind::Chart(_)) || is_diagram(shape)
}

fn is_laid_out_inline_picture(shape: &ibis_doc_model::Shape, media: ibis_doc_model::MediaId) -> bool {
    shape.id == ibis_doc_model::ShapeId(0) && shape.floating.is_none() && matches!(&shape.kind, ShapeKind::Picture(p) if p.media == media)
}

/// The handles of a selected text box: the corners and the middles of the sides.
const HANDLES: &[(i8, i8)] = &[(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

/// The size of a text box put by a click: Word's, 23.95 x 72 pt (measured in Word 365, 2026-12-01, `tasks/doc/test-design/K0142-office.md`; the box is empty, does not wrap and fits itself to its text, so what
/// is typed widens it). The same for the document's text in Calibri, Arial and MS Mincho at 11, 24 and 36 pt (five measures): not made of the font as PowerPoint's and Excel's are, but a fixed size Word gives
/// the box it draws by a click (72 pt is one inch).
const NEW_SIZE: (i64, i64) = (304_165, 914_400);

/// The swatches of 図形のスタイル (DOCX-IMAGE-024) as they are shown and applied: fill, line and the line's width (pt), made from the document's theme by
/// `ibis_doc_model::shape_styles` (Office's shape styles, GitHub issue #389: they change with the colour scheme, and a shape given one follows it).
pub(crate) fn shape_style_swatches(editor: &BaseEditor) -> Vec<(Option<ibis_doc_model::Color>, Option<ibis_doc_model::Color>, ibis_doc_model::Emu)> {
    ibis_doc_model::shape_styles(&ibis_formats::document_theme_colors(&editor.presentation().theme_colors)).iter().map(|&(f, l, w)| (Some(f), Some(l), w)).collect()
}

#[ibis_office_macros::editor_ext(TextBoxPanel)]
impl BaseEditor {
    /// The text box (a shape with text) at the caret, or just before it.
    pub fn text_box_at_caret(&self) -> Option<TextBoxInfo> {
        // K0141: while a shape is selected (white handles) it is the one the selection was made on (the primary of `shape_edit.selection`), whatever the caret is next to: what is drawn and what is acted on are the same shape.
        // A picture named is no text box: the shape before it (`text_box_near`'s fallback for a caret after a shape) is not what was selected (K0180 T9).
        if let Some(named) = self.doc_state().filter(|s| s.box_edit.is_none()).and_then(|_| self.primary_selected_shape())
            && let Some(info) = self.text_box_near(named).filter(|info| info.at == named)
        {
            return Some(info);
        }
        // The box whose text is edited (light blue).
        if let Some(at) = self.doc_state().and_then(|s| s.box_edit.as_ref().map(|b| b.at)) {
            return self.text_box_near(at);
        }
        // K0141: a caret in the text names no shape: the one beside it has no handles, so no key, menu or panel acts on it (the menu's 文字の配置 changed the shape beside the caret after
        // Esc, Esc). A range of the text that is one object is a selection of it.
        let (start, end) = self.ordered_selection()?;
        if start == end {
            return None;
        }
        self.text_box_near(start)
    }

    /// The text box at `start` (or just before it).
    pub fn text_box_near(&self, start: FlowPos) -> Option<TextBoxInfo> {
        let p = self.paragraph_of(start.para)?;
        let mut offset = 0;
        let mut previous = None;
        for run in &p.runs {
            if let FlowRunKind::Shape(shape) = &run.kind {
                let body = match &shape.kind {
                    ShapeKind::Auto(a) => a.text.as_ref(),
                    ShapeKind::TextBox(body) => Some(body),
                    _ => None,
                };
                if matches!(shape.kind, ShapeKind::Auto(_) | ShapeKind::TextBox(_) | ShapeKind::Line(_)) {
                    let default_body = ibis_doc_model::TextBody::default();
                    let text_body = body.unwrap_or(&default_body);
                    let first = text_body.paragraphs.iter().flat_map(|p| &p.runs).find(|r| !r.text.is_empty());
                    let bold = first.and_then(|r| r.style.bold).unwrap_or(text_body.style.bold);
                    let italic = first.and_then(|r| r.style.italic).unwrap_or(text_body.style.italic);
                    let size = first.and_then(|r| r.style.font_size).unwrap_or(text_body.style.font_size);
                    let color = first.and_then(|r| r.style.color).unwrap_or(text_body.style.color);
                    let (x, y) = shape.floating.as_ref().map_or((0, 0), |f| (f.offset_x, f.offset_y));
                    let (fill, line, line_width) = match &shape.kind {
                        ShapeKind::Auto(a) => (
                            match &a.fill {
                                ibis_doc_model::Fill::Solid(c) => format!("{:06X}", c.rgb.0 & 0xffffff),
                                _ => String::new(),
                            },
                            a.stroke.as_ref().map_or(String::new(), |s| format!("{:06X}", s.color.rgb.0 & 0xffffff)),
                            a.stroke.as_ref().map_or("1".to_string(), |s| points(s.width)),
                        ),
                        ShapeKind::Line(s) => (String::new(), format!("{:06X}", s.color.rgb.0 & 0xffffff), points(s.width)),
                        _ => (String::new(), String::new(), "1".to_string()),
                    };
                    let stroke = match &shape.kind {
                        ShapeKind::Auto(a) => a.stroke.clone(),
                        ShapeKind::Line(s) => Some(s.clone()),
                        _ => None,
                    };
                    let (gradient, shadow, glow, soft_edge, reflection) = match &shape.kind {
                        ShapeKind::Auto(a) => (matches!(a.fill, ibis_doc_model::Fill::Linear { .. }), a.shadow.is_some(), a.glow.is_some(), a.soft_edge.is_some(), a.reflection.is_some()),
                        _ => (false, false, false, false, false),
                    };
                    let dash = stroke.as_ref().map_or(ibis_doc_model::LineDash::Solid, |s| s.dash);
                    let found = Some(TextBoxInfo {
                        at: FlowPos::new(p.id, offset),
                        text: text_body.text(),
                        geometry: [points(shape.frame.width), points(shape.frame.height), points(x), points(y), degrees(shape.rotation)],
                        rotation: shape.rotation,
                        font_size: crate::shell::chrome::number_text(format!("{}", size as f32 / 100.0)),
                        color: format!("{:06X}", color.0 & 0xffffff),
                        bold,
                        italic,
                        floating: shape.floating.is_some(),
                        has_text: matches!(shape.kind, ShapeKind::Auto(_) | ShapeKind::TextBox(_)),
                        fill,
                        line,
                        line_width,
                        fill_transparency: ibis_doc_model::transparency::shape_percent(&shape.kind, ibis_doc_model::transparency::Target::Fill).map(|p| p.to_string()).unwrap_or_default(),
                        line_transparency: ibis_doc_model::transparency::shape_percent(&shape.kind, ibis_doc_model::transparency::Target::Line).map(|p| p.to_string()).unwrap_or_default(),
                        is_line: matches!(shape.kind, ShapeKind::Line(_)),
                        stroke,
                        dash,
                        gradient,
                        shadow,
                        glow,
                        soft_edge,
                        reflection,
                        effects:{
                            let mut model=match &shape.kind{ShapeKind::Auto(a)=>super::text_box_effects::EffectModel{fill:a.fill.clone(),shadow:a.shadow.clone(),glow:a.glow,soft:a.soft_edge,reflection:a.reflection.clone(),..Default::default()},_=>Default::default()};
                            if let Some(run)=first {model.text_outline=run.style.outline;model.text_shadow=run.style.shadow.clone();model.text_glow=run.style.glow;}
                            model
                        },
                        anchor: text_body.anchor,
                    });
                    if offset == start.offset {
                        return found;
                    }
                    if offset + 1 == start.offset {
                        previous = found;
                    }
                }
            }
            offset += run.len();
        }
        previous
    }

    /// The floating text box, shape, or picture under the point (`x`, `y` points) of page `page`, in front of the
    /// text: where it is anchored and its offset.
    pub(crate) fn floating_text_box_at(&self, page: usize, x: f32, y: f32) -> Option<(FlowPos, (i64, i64), (f32, f32, f32, f32))> {
        let doc = self.flow()?;
        let laid = super::flow_layout::pages(doc, &self.resources);
        let page = laid.pages.get(page)?;
        // limit-ok: tables nest at most ibis_doc_model::MAX_TABLE_NESTING (64) levels in a document that is read or made, so this walk of cells inside cells is at most that deep
        fn find_in_blocks<F>(blocks: &[ibis_doc_model::Block], f: &mut F) -> Option<(FlowPos, (i64, i64))>
        where
            F: FnMut(u32, usize, &ibis_doc_model::FlowRun) -> Option<(FlowPos, (i64, i64))>,
        {
            for block in blocks {
                match block {
                    ibis_doc_model::Block::Paragraph(p) => {
                        let mut offset = 0;
                        for run in &p.runs {
                            if let Some(found) = f(p.id, offset, run) {
                                return Some(found);
                            }
                            offset += run.len();
                        }
                    }
                    ibis_doc_model::Block::Table(t) => {
                        for row in &t.rows {
                            for cell in &row.cells {
                                if let Some(found) = find_in_blocks(&cell.blocks, f) {
                                    return Some(found);
                                }
                            }
                        }
                    }
                }
            }
            None
        }
        // K0142 T16: a shape of a SmartArt graphic is pressed as its graphic (its frame, the first of its group), as on the sheet and the slide; the inside is not edited here.
        let diagram_of = |id: ibis_doc_model::ShapeId| diagram_frame_of(doc, &page.items, id);
        for item in page.items.iter().rev() {
            match item {
                super::flow_layout::Item::Shape { shape, x: sx, y: sy, w, h } => {
                    // K0142 T16: a chart and a SmartArt graphic are selected by a press as a picture is (white, the whole rectangle).
                    let selectable = matches!(shape.kind, ShapeKind::Auto(_) | ShapeKind::TextBox(_) | ShapeKind::Line(_) | ShapeKind::Picture(_) | ShapeKind::Chart(_)) || is_diagram(shape);
                    // A line or ink stroke has little thickness: 4 points about it are on it.
                    let slack = if matches!(shape.kind, ShapeKind::Line(_)) || super::ink::is_docx_ink_shape(shape) { 4.0 } else { 0.0 };
                    if !selectable || x < *sx - slack || x > sx + w + slack || y < *sy - slack || y > sy + h + slack {
                        continue;
                    }
                    let (shape, sx, sy, w, h) = match diagram_of(shape.id) {
                        Some(super::flow_layout::Item::Shape { shape, x, y, w, h }) => (shape, x, y, w, h),
                        _ => (shape, sx, sy, w, h),
                    };
                    let mut check = |para_id: u32, offset: usize, run: &ibis_doc_model::FlowRun| {
                        if let FlowRunKind::Shape(own) = &run.kind
                            && own.id == shape.id
                        {
                            if let Some(anchor) = own.floating.as_ref() {
                                return Some((FlowPos::new(para_id, offset), (anchor.offset_x, anchor.offset_y)));
                            } else if own.floating.is_none() && is_inline_object(own) {
                                return Some((FlowPos::new(para_id, offset), (0, 0)));
                            }
                        }
                        // An inline picture that is cut, outlined or recoloured is laid out as a shape without an id of its own.
                        if let FlowRunKind::Picture { media, .. } | FlowRunKind::PictureControl { media, .. } = &run.kind
                            && is_laid_out_inline_picture(shape, *media)
                        {
                            return Some((FlowPos::new(para_id, offset), (0, 0)));
                        }
                        None
                    };
                    if let Some((pos, off)) = find_in_blocks(&doc.body, &mut check)
                        .or_else(|| find_in_blocks(&doc.header, &mut check))
                        .or_else(|| find_in_blocks(&doc.footer, &mut check))
                    {
                        return Some((pos, off, (*sx, *sy, *w, *h)));
                    }
                }
                super::flow_layout::Item::Picture { media, x: sx, y: sy, w, h } => {
                    if x < *sx || x > sx + w || y < *sy || y > sy + h {
                        continue;
                    }
                    let mut check = |para_id: u32, offset: usize, run: &ibis_doc_model::FlowRun| {
                        if let FlowRunKind::Picture { media: m, .. } | FlowRunKind::PictureControl { media: m, .. } = &run.kind
                            && m == media
                        {
                            return Some((FlowPos::new(para_id, offset), (0, 0)));
                        }
                        None
                    };
                    if let Some((pos, off)) = find_in_blocks(&doc.body, &mut check)
                        .or_else(|| find_in_blocks(&doc.header, &mut check))
                        .or_else(|| find_in_blocks(&doc.footer, &mut check))
                    {
                        return Some((pos, off, (*sx, *sy, *w, *h)));
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// The floating text box, shape, or picture at `at`: its page, frame (points), and anchor offset (EMU).
    pub fn floating_text_box_frame_of(&self, at: FlowPos) -> Option<(usize, (f32, f32, f32, f32), (i64, i64))> {
        let doc = self.flow()?;
        let paragraph = self.paragraph_of(at.para)?;
        let mut offset = 0;
        enum Target {
            Shape(ibis_doc_model::ShapeId, (i64, i64)),
            Picture(ibis_doc_model::MediaId),
        }
        let mut found = None;
        for run in &paragraph.runs {
            if offset == at.offset {
                match &run.kind {
                    FlowRunKind::Shape(shape) => {
                        if let Some(anchor) = shape.floating.as_ref() {
                            found = Some(Target::Shape(shape.id, (anchor.offset_x, anchor.offset_y)));
                        } else if shape.floating.is_none() && is_inline_object(shape) {
                            found = Some(Target::Shape(shape.id, (0, 0)));
                        }
                    }
                    FlowRunKind::Picture { media, .. } | FlowRunKind::PictureControl { media, .. } => {
                        found = Some(Target::Picture(*media));
                    }
                    _ => {}
                }
            }
            offset += run.len();
        }
        let target = found?;
        let laid = super::flow_layout::pages(doc, &self.resources);
        for (page, pg) in laid.pages.iter().enumerate() {
            for item in &pg.items {
                match (&target, item) {
                    (Target::Shape(id, anchor_offset), super::flow_layout::Item::Shape { shape, x, y, w, h }) if shape.id == *id => {
                        return Some((page, (*x, *y, *w, *h), *anchor_offset));
                    }
                    (Target::Picture(media), super::flow_layout::Item::Picture { media: m, x, y, w, h }) if m == media => {
                        return Some((page, (*x, *y, *w, *h), (0, 0)));
                    }
                    (Target::Picture(media), super::flow_layout::Item::Shape { shape, x, y, w, h }) if is_laid_out_inline_picture(shape, *media) => {
                        return Some((page, (*x, *y, *w, *h), (0, 0)));
                    }
                    _ => {}
                }
            }
        }
        None
    }

    /// Returns `(is_picture, is_inline_picture)` for the run at `at`.
    pub fn is_picture_at(&self, at: FlowPos) -> (bool, bool) {
        let Some(p) = self.paragraph_of(at.para) else { return (false, false) };
        let mut off = 0;
        for run in &p.runs {
            if off == at.offset {
                return match &run.kind {
                    FlowRunKind::Picture { .. } | FlowRunKind::PictureControl { .. } => (true, true),
                    FlowRunKind::Shape(s) if matches!(s.kind, ShapeKind::Picture(_)) => (true, s.floating.is_none()),
                    // An inline chart or SmartArt graphic is sized and moved as an inline picture is (in the text, `SetPictureSize`).
                    FlowRunKind::Shape(s) if s.floating.is_none() && is_inline_object(s) => (false, true),
                    _ => (false, false),
                };
            }
            off += run.len();
        }
        (false, false)
    }

    /// The text box or picture at the caret (the one selected): its page, frame (points), where it is anchored
    /// and its offset.
    pub fn selected_text_box_frame(&self) -> Option<(usize, (f32, f32, f32, f32), FlowPos, (i64, i64))> {
        // K0141: a selection (white handles) is on the shape it was made on, not on whatever the caret is next to now.
        let named = self.doc_state().filter(|s| s.box_edit.is_none()).and_then(|_| self.primary_selected_shape()).filter(|&p| self.floating_text_box_frame_of(p).is_some());
        // K0141: the shape selected, else the one whose text is edited, else a range of the text that is one object; never the shape beside a caret (nothing is drawn on it).
        let at = named
            .or_else(|| self.doc_state().and_then(|s| s.box_edit.as_ref().map(|b| b.at)))
            .or_else(|| self.ordered_selection().filter(|(a, b)| a != b).and_then(|_| self.caret_shape()))?;
        let (page, frame, anchor_offset) = self.floating_text_box_frame_of(at)?;
        Some((page, frame, at, anchor_offset))
    }

    /// All currently selected shapes/pictures (the primary one at the caret plus any Shift+clicked shapes).
    pub fn all_selected_shapes(&self) -> Vec<(usize, (f32, f32, f32, f32), FlowPos, (i64, i64))> {
        let mut out = Vec::new();
        if let Some(primary) = self.selected_text_box_frame() {
            out.push(primary);
        }
        for at in self.selected_flow_shapes() {
            if out.iter().any(|(_, _, a, _)| *a == at) {
                continue;
            }
            if let Some((page, frame, offset)) = self.floating_text_box_frame_of(at) {
                out.push((page, frame, at, offset));
            }
        }
        out
    }

    /// The picture, chart or shape that is selected in a document (the caret on exactly one object, or a floating
    /// shape with its handles).
    pub(crate) fn selected_document_objects(&self) -> Vec<crate::shell::menu_context::ObjectKind> {
        use crate::shell::menu_context::ObjectKind;
        let mut out = Vec::new();
        if self.selected_doc_chart().is_some() {
            out.push(ObjectKind::Chart);
        } else if self.ordered_selection().is_some_and(|(a, b)| a.para == b.para && b.offset == a.offset + 1) && self.picture_at_caret().is_some() {
            out.push(ObjectKind::Picture);
        }
        if out.is_empty() && self.shape_is_selected() {
            let n = self.selected_shape_positions().len().max(1);
            out.extend(std::iter::repeat_n(ObjectKind::Shape, n));
        }
        out
    }

    /// All currently selected shape/text-box `FlowPos` positions (primary at caret + `selected_shapes`).
    pub(crate) fn selected_shape_positions(&self) -> Vec<FlowPos> {
        let mut out = Vec::new();
        if let Some(edit) = self.doc_state().and_then(|s| s.box_edit.as_ref()) {
            out.push(edit.at);
            return out;
        }
        if let Some(info) = self.text_box_at_caret() {
            out.push(info.at);
        } else if let Some((_, _, at, _)) = self.selected_text_box_frame() {
            out.push(at);
        }
        for at in self.selected_flow_shapes() {
            if !out.contains(&at) {
                out.push(at);
            }
        }
        out
    }

    /// Apply fill color (`Some(rgb)` or `None` for no fill) to all currently selected shapes.
    pub(crate) fn apply_selected_shapes_fill(&mut self, fill: Option<Rgb>, window: &mut Window, cx: &mut Context<Self>) {
        let targets = self.selected_shape_positions();
        let mut commands = Vec::new();
        // A square of the theme's rows keeps its reference: the fill follows the colour scheme (GitHub issue #389).
        let fill = fill.map(|c| self.picked_color(c));
        for at in targets {
            if let Some(info) = self.text_box_near(at)
                && !info.is_line
            {
                commands.push(FlowCommand::SetShapeStyle { at: info.at, fill: Some(fill), line: None });
            }
        }
        if commands.is_empty() {
            return;
        }
        let keep = self.text_selection();
        let keep_multi = self.selected_flow_shapes();
        if crate::document_values::APPLY_SHAPES_LINE.run(self, commands, cx) {
            if let (Some((a, c)), Some(state)) = (keep, self.doc_state_mut()) {
                state.anchor = Some(a);
                state.caret = Some(c);
            }
            self.select_flow_shapes(&keep_multi);
            self.sync_text_box_panel(window, cx);
        }
    }

    /// Apply outline color (`Some(rgb)` or `None` for no outline) to all currently selected shapes.
    pub(crate) fn apply_selected_shapes_line_color(&mut self, line_color: Option<Rgb>, window: &mut Window, cx: &mut Context<Self>) {
        let targets = self.selected_shape_positions();
        let mut commands = Vec::new();
        let line_color = line_color.map(|c| self.picked_color(c));
        for at in targets {
            let Some(info) = self.text_box_near(at) else { continue };
            let line_w = info.stroke.as_ref().map_or(12_700, |s| s.width);
            if info.is_line {
                let stroke = line_color.map(|c| {
                    let mut s = info.stroke.clone().unwrap_or_else(|| ibis_doc_model::Stroke::solid(c, line_w));
                    s.color = c;
                    s
                });
                commands.push(FlowCommand::SetShapeStroke { at: info.at, stroke });
            } else {
                commands.push(FlowCommand::SetShapeStyle {
                    at: info.at,
                    fill: None,
                    line: Some(line_color.map(|c| (c, line_w))),
                });
            }
        }
        if commands.is_empty() {
            return;
        }
        let keep = self.text_selection();
        let keep_multi = self.selected_flow_shapes();
        if crate::document_values::APPLY_SHAPES_FILL.run(self, commands, cx) {
            if let (Some((a, c)), Some(state)) = (keep, self.doc_state_mut()) {
                state.anchor = Some(a);
                state.caret = Some(c);
            }
            self.select_flow_shapes(&keep_multi);
            self.sync_text_box_panel(window, cx);
        }
    }

    /// Shift+click on a floating shape/text box/picture to add or toggle it in the multi-selection.
    pub fn shift_click_shape(&mut self, page: usize, x: f32, y: f32, cx: &mut Context<Self>) -> bool {
        let Some((at, _, _)) = self.floating_text_box_at(page, x, y) else { return false };
        let current_primary = self.selected_text_box_frame().map(|(_, _, a, _)| a);
        if !self.shape_is_selected() || current_primary.is_none() {
            self.set_caret(at, false, cx);
            self.select_shape(at, &[]);
            cx.notify();
            return true;
        }
        if let Some(primary) = current_primary {
            let mut chosen = self.selected_flow_shapes();
            if !chosen.contains(&primary) {
                chosen.insert(0, primary);
            }
            if let Some(idx) = chosen.iter().position(|&p| p == at) {
                if chosen.len() > 1 {
                    chosen.remove(idx);
                    if primary == at {
                        self.set_caret(chosen[0], false, cx);
                    }
                }
            } else {
                chosen.push(at);
            }
            self.select_flow_shapes(&chosen);
        }
        cx.notify();
        true
    }

    pub fn shape_at(&self, at: FlowPos) -> Option<&ibis_doc_model::Shape> {
        let p = self.paragraph_of(at.para)?;
        let mut off = 0;
        for run in &p.runs {
            if off == at.offset
                && let FlowRunKind::Shape(shape) = &run.kind
            {
                return Some(shape);
            }
            off += run.len();
        }
        None
    }

    pub fn shape_text_body_at(&self, at: FlowPos) -> Option<&ibis_doc_model::TextBody> {
        let shape = self.shape_at(at)?;
        match &shape.kind {
            ShapeKind::Auto(a) => a.text.as_ref(),
            ShapeKind::TextBox(body) => Some(body),
            _ => None,
        }
    }

    /// Synchronize `self.resources.edited_box` with the active `box_edit` state (and any IME composing body).
    pub(crate) fn sync_docx_edited_box_resource(&mut self) {
        let next = self.doc_state().and_then(|s| s.box_edit.as_ref()).map(|b| {
            let id = b.edit.shape;
            let positions = b.positions.clone();
            let composing = self.composing_body_as(id, true).map(|body| (b.at.para, body));
            (id, positions, composing)
        });
        self.resources.edited_box = next;
    }

    /// The character formatting at the current selection (or caret) inside `box_edit` (or the selected shape).
    pub(crate) fn box_edit_current_format(&self) -> Option<(ibis_doc_model::RunFormat, ibis_doc_model::FlowRunStyle)> {
        let state = self.doc_state()?;
        let (at, range) = if let Some(edit) = state.box_edit.as_ref() {
            (edit.at, edit.edit.range())
        } else if self.shape_is_selected() {
            let info = self
                .text_box_at_caret()
                .filter(|i| i.has_text)
                .or_else(|| self.selected_flow_shapes().iter().find_map(|&at| self.text_box_near(at).filter(|i| i.has_text)))?;
            (info.at, 0..0)
        } else {
            return None;
        };
        let body = self.shape_text_body_at(at)?;
        let char_off = range.start;
        let is_caret = range.is_empty();
        let mut pos = 0;
        let mut found_run = None;
        'outer: for para in &body.paragraphs {
            for r in &para.runs {
                let n = r.text.chars().count();
                if char_off < pos + n || (is_caret && n > 0 && char_off == pos + n) {
                    found_run = Some(&r.style);
                    break 'outer;
                }
                pos += n;
            }
            pos += 1;
        }
        let bold = found_run.and_then(|s| s.bold).unwrap_or(body.style.bold);
        let italic = found_run.and_then(|s| s.italic).unwrap_or(body.style.italic);
        let underline = found_run.is_some_and(|s| s.underline);
        let underline_style = found_run
            .map(|s| ibis_doc_model::UnderlineStyle::from_drawing_underline(s.underline_kind))
            .unwrap_or(ibis_doc_model::UnderlineStyle::Single);
        let size = found_run.and_then(|s| s.font_size).unwrap_or(body.style.font_size);
        let color = found_run.and_then(|s| s.color).unwrap_or(body.style.color);
        let highlight = found_run.and_then(|s| s.highlight);
        let strike = found_run.is_some_and(|s| s.strike != ibis_doc_model::Strike::None);
        let double_strike = found_run.is_some_and(|s| s.strike == ibis_doc_model::Strike::Double);
        let spacing_hundredths = found_run.map_or(0, |s| s.spacing);
        let spacing = spacing_hundredths as i64 * 127;
        let font = found_run.and_then(|s| s.font.clone()).or_else(|| body.style.font.clone());
        let format = ibis_doc_model::RunFormat {
            font: font.clone(),
            size: Some(size),
            bold: Some(bold),
            italic: Some(italic),
            underline: Some(underline),
            underline_style: underline.then_some(underline_style),
            color: Some(color),
            highlight: Some(highlight),
            strike: Some(strike),
            double_strike: Some(double_strike),
            spacing: (spacing != 0).then_some(spacing),
            ..Default::default()
        };
        let style = ibis_doc_model::FlowRunStyle {
            font,
            size,
            bold,
            italic,
            underline,
            underline_style,
            color,
            highlight,
            strike,
            double_strike,
            spacing,
            ..Default::default()
        };
        Some((format, style))
    }

    /// Whether `position` (window pixels) is on a selected floating shape or picture, or within `reach` pixels of it: a finger there moves or resizes it (GitHub issue #330).
    pub(crate) fn touch_on_selected_shape(&self, position: Point<Pixels>, reach: f32) -> bool {
        if !self.shape_is_selected() {
            return false;
        }
        let tops: &[bool] = if self.doc_split().is_some() { &[false, true] } else { &[false] };
        self.all_selected_shapes().iter().any(|(page, (fx, fy, fw, fh), _, _)| {
            tops.iter().any(|&top| {
                let Some((origin, k)) = self.page_origin_pane(*page, top) else { return false };
                let (left, top_px) = (f32::from(origin.x) + fx * k, f32::from(origin.y) + fy * k);
                let (x, y) = (f32::from(position.x), f32::from(position.y));
                x >= left - reach && x <= left + fw * k + reach && y >= top_px - reach && y <= top_px + fh * k + reach
            })
        })
    }

    /// The handle of the selected text box under the point (`x`, `y` points) of page `page`.
    pub(crate) fn text_box_handle_at(&self, page: usize, x: f32, y: f32) -> Option<(i8, i8)> {
        if !self.shape_is_selected() {
            return None;
        }
        let (p, (fx, fy, fw, fh), at, _) = self.selected_text_box_frame()?;
        if p != page {
            return None;
        }
        let rotation = self.shape_at(at).map_or(0, |s| s.rotation);
        let emu = |v: f32| (v * 12_700.0) as i64;
        let frame = ibis_doc_model::EmuRect::new(emu(fx), emu(fy), emu(fw), emu(fh));
        HANDLES.iter().copied().find(|&(hx, hy)| {
            let anchor = |a: i8| (a + 1) as u8;
            let handle = ibis_doc_model::ResizeHandle::ALL.into_iter().find(|h| h.anchor() == (anchor(hx), anchor(hy)));
            let (cx, cy) = match handle {
                Some(h) => { let q = crate::shell::interaction::handle_point(frame, rotation, h); (q.x as f32 / 12_700.0, q.y as f32 / 12_700.0) }
                None => (fx + (hx + 1) as f32 * fw / 2.0, fy + (hy + 1) as f32 * fh / 2.0),
            };
            (x - cx).abs() <= 5.0 && (y - cy).abs() <= 5.0
        })
    }

    /// A move dragged with the copy key (#478): a copy of every shape carried, at the place the drag shows, in front, each anchored right after its original;
    /// the originals stay; one step of undo; the copies are selected.
    fn drop_doc_copies(&mut self, drag: &BoxDrag, cx: &mut Context<Self>) {
        let (nx, ny, _, _) = self.drag_frame_now(drag);
        let (ox, oy, _, _) = drag.frame;
        let emu = |v: f32| (v * 12_700.0) as i64;
        let (dx, dy) = (emu(nx - ox), emu(ny - oy));
        let mut carried = self.selected_flow_shapes();
        if !carried.contains(&drag.at) {
            carried = vec![drag.at];
        }
        carried.retain(|at| self.shape_at(*at).is_some_and(|s| s.floating.is_some()));
        carried.sort_by_key(|at| (at.para, at.offset));
        let Some(doc) = self.flow() else { return };
        let (first_id, first_height) = (doc.new_shape_id(), ibis_doc_model::flow_command::next_floating_relative_height(doc));
        let mut commands = Vec::new();
        let mut copies_at = Vec::new();
        for (i, at) in carried.iter().enumerate() {
            let Some(mut shape) = self.shape_at(*at).cloned() else { continue };
            shape.id = ibis_doc_model::ShapeId(first_id + i as u64);
            if let Some(f) = shape.floating.as_mut() {
                f.offset_x += dx;
                f.offset_y += dy;
                f.relative_height = first_height + i as u32;
            }
            // Each copy right after its original: the ones before it in the same paragraph have put theirs in front of it.
            let before = carried[..i].iter().filter(|b| b.para == at.para).count();
            let place = FlowPos::new(at.para, at.offset + before + 1);
            copies_at.push(place);
            commands.push(FlowCommand::InsertField { at: place, kind: ibis_doc_model::FlowRunKind::Shape(Box::new(shape)) });
        }
        if commands.is_empty() {
            return;
        }
        commands.push(FlowCommand::RerouteConnectors);
        if crate::document_values::MOVE_SHAPES.run(self, commands, cx) {
            self.set_caret(copies_at[0], false, cx);
            self.select_shape(copies_at[0], &copies_at);
        }
        self.sync_docx_edited_box_resource();
        cx.notify();
    }

    /// The resize begun on the shape at `at`: a straight line's end goes where the pointer is, past the other end too (the three screens' `ShapeDrag::of_shape`, #478).
    fn drag_line_ends(&mut self, at: FlowPos) {
        let Some(shape) = self.shape_at(at).cloned() else { return };
        if let Some(d) = self.doc_state_mut().and_then(|s| s.shape_drag.as_mut()) {
            d.drag = d.drag.clone().of_shape(&shape);
            // The line's own size (the box shown for a flat or upright line has a height or a width of its own to be pressed).
            if let crate::shell::shape_gesture::Gesture::Resize { origin, line: Some(_), .. } = &mut d.drag.gesture {
                origin.width = shape.frame.width;
                origin.height = shape.frame.height;
            }
        }
    }

    /// A line's flips as the drag now has them (None: not a line's end being dragged).
    pub(crate) fn drag_line_flips_now(&self, drag: &BoxDrag) -> Option<(bool, bool)> {
        let emu = |d: Pixels| (f32::from(d) * 12_700.0) as i64;
        drag.drag.line_end_now(&emu, &emu, self.shape_edit.shift).map(|(_, h, v)| (h, v))
    }

    /// The box as the drag now has it (points): moved, resized (to the grid, the guides: `gesture_preview`) or as it was.
    pub fn drag_frame_now(&self, drag: &BoxDrag) -> (f32, f32, f32, f32) {
        if !drag.drag.group_leaves().is_empty() {
            return self.doc_group_box_now(drag);
        }
        if drag.is_move() && drag.is_inline_picture {
            return drag.frame;
        }
        let rotation = self.shape_at(drag.at).map_or(0, |s| s.rotation);
        let shape = ibis_doc_model::Shape { rotation, ..ibis_doc_model::Shape::text_box(ibis_doc_model::ShapeId(0), emu_rect(drag.frame), "") };
        let (frame, _) = self.gesture_preview(&drag.drag, &shape, &|d| (f32::from(d) * 12_700.0) as i64, self.shape_edit.shift);
        (frame.x as f32 / 12_700.0, frame.y as f32 / 12_700.0, frame.width as f32 / 12_700.0, frame.height as f32 / 12_700.0)
    }

    /// Whether page point (`x`, `y`) is on the rotation handle of the selected shape (22 pixels over the middle of its top edge, as on the other screens): the rotation it has.
    fn rotation_handle_hit(&self, page: usize, x: f32, y: f32) -> Option<i32> {
        if !(self.shape_is_selected() || self.doc_state().is_some_and(|s| s.box_edit.is_some())) {
            return None;
        }
        let (p, (fx, fy, fw, fh), at, _) = self.rotation_frame()?;
        if p != page || !self.shape_turns(at) {
            return None;
        }
        let (_, k) = self.page_origin(page)?;
        let rotation = self.shape_at(at).map_or(0, |s| s.rotation);
        let emu = |v: f32| (v * 12_700.0) as i64;
        let frame = ibis_doc_model::EmuRect::new(emu(fx), emu(fy), emu(fw), emu(fh));
        let h = crate::shell::interaction::rotation_handle_point(frame, rotation, crate::shell::interaction::ROTATE_HANDLE_PX as f64 / k as f64 * 12_700.0);
        let (hx, hy) = (h.x as f32 / 12_700.0, h.y as f32 / 12_700.0);
        ((x - hx).abs() <= 6.0 / k && (y - hy).abs() <= 6.0 / k).then_some(rotation)
    }

    /// The frame the rotation handle is on: the shape whose text is edited, else the selected one (K0142: both show it).
    fn rotation_frame(&self) -> Option<(usize, (f32, f32, f32, f32), FlowPos, (i64, i64))> {
        if let Some(at) = self.doc_state().and_then(|s| s.box_edit.as_ref()).map(|e| e.at) {
            let (page, frame, offset) = self.floating_text_box_frame_of(at)?;
            return Some((page, frame, at, offset));
        }
        self.selected_text_box_frame()
    }

    /// Whether the shape at `at` can be turned with the handle: a floating shape that is not a line or a connector.
    fn shape_turns(&self, at: FlowPos) -> bool {
        self.shape_at(at).is_some_and(|s| s.floating.is_some() && crate::shell::shape_items::can_turn(&s.kind))
    }

    /// A press on a floating text box or picture: on a handle of the selected one it begins resizing, else it selects the box
    /// (the caret goes before it) and starts moving it. Whether the press was on one.
    pub fn begin_shape_drag(&mut self, page: usize, x: f32, y: f32, cx: &mut Context<Self>) -> bool {
        // A selected group is one box (K0142, `group_selection`): a press inside it carries the group; its shapes' own handles are not there.
        let in_group = !self.selected_doc_groups().is_empty();
        if let Some(g) = self.selected_doc_group_at(page, x, y)
            && let Some(&(_, at)) = g.at.first()
            && let Some((_, frame, offset)) = self.floating_text_box_frame_of(at)
        {
            // (A click on one of its shapes then selects that shape alone: the release does what `shape_click` answered, #366 D5.)
            if let Some(state) = self.doc_state_mut() {
                state.shape_drag = Some(BoxDrag::carry(at, page, frame, offset, false, (x, y)));
            }
            cx.notify();
            return true;
        }
        if !in_group
            && let Some(origin) = self.rotation_handle_hit(page, x, y)
            && let Some((_, frame, at, offset)) = self.rotation_frame()
        {
            if self.doc_state().is_some_and(|s| s.box_edit.is_none()) {
                self.select_shape_at_caret();
            }
            if let Some(state) = self.doc_state_mut() {
                state.shape_drag = Some(BoxDrag::turn(at, page, frame, offset, origin, (x, y)));
            }
            cx.notify();
            return true;
        }
        if !in_group
            && let Some((hx, hy)) = self.text_box_handle_at(page, x, y)
            && let Some((_, frame, at, offset)) = self.selected_text_box_frame()
        {
            let (is_picture, is_inline_picture) = self.is_picture_at(at);
            let rotation = self.shape_at(at).map_or(0, |s| s.rotation);
            self.select_shape_at_caret();
            if let Some(state) = self.doc_state_mut() {
                state.shape_drag = Some(BoxDrag::resize(at, page, frame, offset, is_inline_picture, (hx, hy), is_picture, rotation, (x, y)));
            }
            self.drag_line_ends(at);
            cx.notify();
            return true;
        }
        let Some((at, offset, frame)) = self.floating_text_box_at(page, x, y) else { return false };
        let (_, is_inline_picture) = self.is_picture_at(at);
        // A shape of a group: the whole group is selected (K0142, as on the sheet and the slide).
        let mates = if self.selected_flow_shapes().contains(&at) { Vec::new() } else { self.shape_at(at).map(|s| self.group_mates(s.id)).unwrap_or_default() };
        let keep_multi = if mates.is_empty() { Some(self.selected_flow_shapes()).filter(|v| v.contains(&at)).unwrap_or_default() } else { mates };
        self.set_caret(at, false, cx);
        self.select_shape(at, &keep_multi);
        if let Some(state) = self.doc_state_mut() {
            state.shape_drag = Some(BoxDrag::carry(at, page, frame, offset, is_inline_picture, (x, y)));
        }
        cx.notify();
        true
    }

    /// A click on the floating shape at the page's point (`x`, `y`) of `page` (the window's point `at`), as it stands before the press
    /// selects (`clicks`: 1 for a click, 2 for a double click's second press; `additive`: Shift, Ctrl or ⌘): the shape and the one
    /// decision's answer (GitHub issue #366, `shape_click`).
    pub(crate) fn doc_shape_click(&self, page: usize, x: f32, y: f32, at: Point<Pixels>, clicks: usize, additive: bool) -> Option<(FlowPos, crate::shell::shape_click::ClickAnswer)> {
        use crate::shell::shape_click::{ClickKind, InGroup, ShapeClick, click_kind, decide_shape_click, letters_at};
        let (pos, _, frame) = self.floating_text_box_at(page, x, y)?;
        let shape = self.shape_at(pos)?;
        let selected = self.selected_flow_shapes();
        let mates = self.group_mates(shape.id);
        let group = if mates.is_empty() { InGroup::No } else { crate::shell::shape_click::in_group(&mates, &selected, &pos) };
        let k = self.page_origin_pane(page, self.doc_split_active()).map_or(1.0, |(_, k)| k);
        let answer = decide_shape_click(ShapeClick {
            kind: if is_inline_object(shape) { ClickKind::NoText } else { click_kind(shape, false) },
            letters: letters_at(shape, self.resources.drawn_texts.get(shape.id).as_ref(), (f32::from(at.x), f32::from(at.y))),
            on_border: crate::shell::selection_handles::on_border(frame, shape.rotation, (x, y), crate::shell::selection_handles::BORDER_SLOP_PX / k),
            additive,
            clicks,
            group,
        });
        Some((pos, answer))
    }

    /// A double click on a floating text box (including near its handle/border): its text is edited in place.
    pub(crate) fn begin_box_edit_or_handle(&mut self, page: usize, x: f32, y: f32, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(state) = self.doc_state_mut() {
            state.shape_drag = None;
        }
        self.begin_box_edit(page, x, y, window, cx)
    }

    /// Start editing the floating text box at `at` in place; `clicked` is the point of its page that was clicked, where the caret goes.
    pub(crate) fn start_box_edit_at(&mut self, at: FlowPos, clicked: Option<(f32, f32)>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((page, frame, _)) = self.floating_text_box_frame_of(at) else { return false };
        let Some(info) = self.text_box_near(at).filter(|i| i.has_text) else { return false };
        let Some(shape_id) = self.shape_at(at).map(|s| s.id) else { return false };
        // A picture, a chart and a SmartArt graphic have no text of their own (K0142 T16: their click selects them).
        if self.shape_at(at).is_some_and(is_inline_object) {
            return false;
        }
        self.commit_box_edit_keep_focus(window, cx);
        self.set_caret(at, false, cx);
        let len = info.text.chars().count();
        let positions = crate::render::rich_text::TextPositions::default();
        self.clear_shape_selection();
        if let Some(state) = self.doc_state_mut() {
            state.box_edit = Some(BoxEdit {
                at,
                page,
                frame,
                edit: crate::shell::text_edit::TextEditing {
                    shape: shape_id,
                    anchor: len,
                    caret: len,
                    marked: None,
                    marked_clauses: Vec::new(),
                    is_new: false,
                    typing: false,
                    cell: None,
                    cell_anchor: None,
            added_body: None,
                },
                positions,
                goal_x: None,
                pending_page_click: clicked,
                drag_anchor: None,
            });
        }
        // A box on a page that is not on the screen (a search, the Tab key, a tool reached it) is shown: the text's positions (the caret, the handles, a click) are made when it is painted.
        // One clicked where it is on the screen stays there: the caret goes to the point clicked, which is in sight, though the box may run on past the window's edge.
        if !clicked.is_some_and(|(_, y)| self.page_point_in_view(page, y)) {
            self.scroll_into_view(page, frame.1, frame.3, cx);
        }
        self.sync_docx_edited_box_resource();
        self.restart_caret_blink(cx);
        self.focus_handle.focus(window, cx);
        cx.notify();
        true
    }

    pub(crate) fn place_box_edit_caret_at_pending_click(&mut self, cx: &mut Context<Self>) {
        let Some((page, (click_x, click_y))) = self.doc_state_mut().and_then(|s| {
            let edit = s.box_edit.as_mut()?;
            let click = edit.pending_page_click.take()?;
            Some((edit.page, click))
        }) else { return };
        let is_top = self.doc_split_active();
        let Some((origin, k)) = self.page_origin_pane(page, is_top) else { return };
        let win_pos = point(origin.x + px(click_x * k), origin.y + px(click_y * k));
        if let Some(char_idx) = self.text_index_at(win_pos) {
            self.shape_move_caret(char_idx, false, cx);
        }
    }

    /// A double click on a floating text box: its text is edited in place.
    pub(crate) fn begin_box_edit(&mut self, page: usize, x: f32, y: f32, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((at, _, _)) = self.floating_text_box_at(page, x, y) else { return false };
        self.start_box_edit_at(at, Some((x, y)), window, cx)
    }

    /// The in-place edit ends (Esc or click outside): the page has the focus.
    pub fn commit_box_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.commit_box_edit_keep_focus(window, cx) {
            self.focus_handle.focus(window, cx);
        }
    }

    /// End `box_edit` without changing focus. Whether there was an edit.
    fn commit_box_edit_keep_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.doc_state().and_then(|s| s.box_edit.as_ref()).is_some_and(|e| e.edit.marked.is_some()) {
            self.end_composing(cx);
        }
        let Some(edit) = self.doc_state_mut().and_then(|s| s.box_edit.take()) else { return false };
        self.select_shape(edit.at, &[]);
        self.resources.edited_box = None;
        self.sync_text_box_panel(window, cx);
        cx.notify();
        true
    }

    fn shape_range_bold_italic(&self, at: FlowPos, char_offset: usize) -> (bool, bool, bool) {
        let Some(body) = self.shape_text_body_at(at) else { return (false, false, false) };
        let mut pos = 0;
        for para in &body.paragraphs {
            for r in &para.runs {
                let n = r.text.chars().count();
                if char_offset < pos + n || (n > 0 && char_offset == pos && pos == 0) {
                    return (
                        r.style.bold.unwrap_or(body.style.bold),
                        r.style.italic.unwrap_or(body.style.italic),
                        r.style.underline,
                    );
                }
                pos += n;
            }
            pos += 1;
        }
        (body.style.bold, body.style.italic, false)
    }

    /// ⌘B ⌘I ⌘U while a text box is edited in place (the shell's `on_text_key`, through `toggle_text_characters`).
    pub(crate) fn toggle_box_edit_characters(&mut self, toggle: crate::shell::text_keys::CharacterToggle, cx: &mut Context<Self>) {
        use crate::shell::text_keys::CharacterToggle;
        let change = match toggle {
            CharacterToggle::Bold => ibis_doc_model::RunChange::Bold(true),
            CharacterToggle::Italic => ibis_doc_model::RunChange::Italic(true),
            CharacterToggle::Underline => {
                let cur_u = self.box_edit_current_format().and_then(|(f, _)| f.underline).unwrap_or(false);
                ibis_doc_model::RunChange::Underline(!cur_u)
            }
        };
        self.apply_box_edit_run_change(&change, cx);
    }

    /// Character formatting (`Bold`, `Italic`, `Underline`, `Size`, `Color`, `Font`, `Highlight`, `Strike`)
    /// applied while editing a text box in place (`box_edit`), while a shape is selected (`shape_selected`),
    /// or to a selection inside the text box sidebar panel (`text_box`).
    /// The text a character change goes to: the box edited in place, a selection in the panel's text, or the selected shape (its whole text);
    /// and the panel's text when it is not in the document yet.
    fn box_edit_target(&mut self, cx: &mut Context<Self>) -> (Option<(FlowPos, usize, usize, bool)>, Option<String>) {
        let mut sync_panel_text = None;
        let target = if let Some(edit) = self.doc_state().and_then(|s| s.box_edit.as_ref()) {
            let r = edit.edit.range();
            Some((edit.at, r.start, r.end, true))
        } else if let Some(tb) = self.doc_state().and_then(|s| s.text_box.as_ref()) {
            let text = tb.text.read(cx).value().to_string();
            let range = tb.text.read(cx).selected_range();
            let from = text[..range.start.min(text.len())].chars().count();
            let to = text[..range.end.min(text.len())].chars().count();
            if from < to {
                if text != tb.initial.text {
                    sync_panel_text = Some(text);
                }
                Some((tb.initial.at, from, to, false))
            } else if self.shape_is_selected() {
                self.text_box_at_caret()
                    .filter(|i| i.has_text)
                    .or_else(|| self.selected_flow_shapes().iter().find_map(|&at| self.text_box_near(at).filter(|i| i.has_text)))
                    .map(|i| (i.at, 0, 0, false))
            } else {
                None
            }
        } else if self.shape_is_selected() {
            self.text_box_at_caret()
                .filter(|i| i.has_text)
                .or_else(|| self.selected_flow_shapes().iter().find_map(|&at| self.text_box_near(at).filter(|i| i.has_text)))
                .map(|i| (i.at, 0, 0, false))
        } else {
            None
        };
        (target, sync_panel_text)
    }

    pub fn apply_box_edit_run_change(&mut self, change: &ibis_doc_model::RunChange, cx: &mut Context<Self>) -> bool {
        let (target, sync_panel_text) = self.box_edit_target(cx);
        let Some((at, from, to, is_box_edit)) = target else { return false };
        if matches!(change, ibis_doc_model::RunChange::Clear) {
            return self.mutate_active_shape_text(
                |body, range| {
                    let (s, e) = range.unwrap_or_else(|| (0, body.text().chars().count()));
                    body.clear_run_formats(s, e);
                    let touched = body.paragraphs_in(s, e);
                    for i in touched {
                        let p = &mut body.paragraphs[i];
                        p.align = None;
                        p.bullet = None;
                        p.margin_left = 0;
                        p.indent = 0;
                        p.line_spacing = None;
                        p.space_before = 0;
                        p.space_after = 0;
                        p.level = 0;
                    }
                    if range.is_none() {
                        body.style = ibis_doc_model::TextStyle {
                            font_size: 1050,
                            ..Default::default()
                        };
                    }
                },
                cx,
            );
        }
        let (cur_bold, cur_italic, _cur_underline) = self.shape_range_bold_italic(at, if from < to { from } else { 0 });
        let mut format = ibis_doc_model::CharacterFormat::default();
        match change {
            ibis_doc_model::RunChange::Bold(_) => format.bold = Some(!cur_bold),
            ibis_doc_model::RunChange::Italic(_) => format.italic = Some(!cur_italic),
            ibis_doc_model::RunChange::Underline(v) => {
                format.underline = Some(*v);
                if *v {
                    format.underline_kind = Some(ibis_doc_model::Underline::Single);
                }
            }
            ibis_doc_model::RunChange::Strikethrough(v) => {
                format.strike = Some(if *v { ibis_doc_model::Strike::Single } else { ibis_doc_model::Strike::None });
            }
            ibis_doc_model::RunChange::DoubleStrikethrough(v) => {
                format.strike = Some(if *v { ibis_doc_model::Strike::Double } else { ibis_doc_model::Strike::None });
            }
            ibis_doc_model::RunChange::Position(pos) => {
                format.baseline = Some(match pos {
                    ibis_doc_model::VerticalPosition::Baseline => 0,
                    ibis_doc_model::VerticalPosition::Superscript => 30_000,
                    ibis_doc_model::VerticalPosition::Subscript => -25_000,
                });
            }
            ibis_doc_model::RunChange::Size(s) | ibis_doc_model::RunChange::ComplexScriptSize(s) => format.font_size = Some(*s),
            ibis_doc_model::RunChange::Color(c) | ibis_doc_model::RunChange::ThemeColor { color: c, .. } => format.color = Some(*c),
            ibis_doc_model::RunChange::Highlight(c) => format.highlight = Some(*c),
            // The slots of the font box's change (GitHub issue #387): a Latin typeface for the Latin text only, an East Asian one for both.
            ibis_doc_model::RunChange::Font(f) => format.latin_font = Some(f.clone()),
            ibis_doc_model::RunChange::AllFonts(f) => format.script_fonts = Some((Some(f.clone()), Some(f.clone()))),
            ibis_doc_model::RunChange::EastAsianFont(f) | ibis_doc_model::RunChange::ComplexScriptFont(f) => {
                format.font = Some(Some(f.clone()));
            }
            ibis_doc_model::RunChange::Spacing(s) => {
                format.spacing = Some(s.map_or(0, |emu| (emu as f64 / 127.0).round() as i32));
            }
            _ => return false,
        }
        self.run_box_edit_format(at, from, to, is_box_edit, sync_panel_text, format, cx)
    }

    fn run_box_edit_format(&mut self, at: FlowPos, from: usize, to: usize, is_box_edit: bool, sync_panel_text: Option<String>, format: ibis_doc_model::CharacterFormat, cx: &mut Context<Self>) -> bool {
        let mut commands = Vec::new();
        if let Some(text) = sync_panel_text {
            commands.push(FlowCommand::SetShapeText { at, text });
        }
        if !is_box_edit && from >= to {
            let mut targets = self.selected_shape_positions();
            if !targets.contains(&at) {
                targets.insert(0, at);
            }
            for target_at in targets {
                if self.shape_text_body_at(target_at).is_some() {
                    commands.push(FlowCommand::SetShapeCharacterFormat {
                        at: target_at,
                        range: None,
                        format: format.clone(),
                    });
                }
            }
        } else {
            commands.push(FlowCommand::SetShapeCharacterFormat {
                at,
                range: (from < to).then_some((from, to)),
                format,
            });
        }
        let keep = self.text_selection();
        let keep_multi = self.selected_flow_shapes();
        if crate::document_values::FORMAT_SHAPE_TEXT.run(self, commands, cx) {
            if let (Some((a, c)), Some(state)) = (keep, self.doc_state_mut()) {
                state.anchor = Some(a);
                state.caret = Some(c);
            }
            self.select_flow_shapes(&keep_multi);
            if is_box_edit
                && let Some(edit) = self.doc_state_mut().and_then(|s| s.box_edit.as_mut())
            {
                edit.edit.typing = false;
                edit.edit.is_new = false;
            }
            if let Some(info) = self.text_box_near(at)
                && let Some(tb) = self.doc_state_mut().and_then(|s| s.text_box.as_mut())
                && tb.initial.at == at
            {
                tb.initial = info;
            }
        }
        self.sync_docx_edited_box_resource();
        cx.notify();
        true
    }

    /// Returns `(at, Some((from, to)))` if a shape's text is being edited in place (`box_edit`),
    /// or `(at, None)` if a shape with text is selected (`shape_selected`).
    pub(crate) fn active_shape_text_target(&self) -> Option<(FlowPos, Option<(usize, usize)>, bool)> {
        let state = self.doc_state()?;
        if let Some(edit) = state.box_edit.as_ref() {
            let r = edit.edit.range();
            Some((edit.at, (r.start < r.end).then_some((r.start, r.end)), true))
        } else if self.shape_is_selected() {
            let info = self
                .text_box_at_caret()
                .filter(|i| i.has_text)
                .or_else(|| self.selected_flow_shapes().iter().find_map(|&at| self.text_box_near(at).filter(|i| i.has_text)))?;
            Some((info.at, None, false))
        } else {
            None
        }
    }

    /// Mutates the [`ibis_doc_model::TextBody`] of the active shape (either in `box_edit` or all selected shapes in `shape_selected`)
    /// as an undoable `FlowCommand`.
    pub(crate) fn mutate_active_shape_text<F>(&mut self, mut f: F, cx: &mut Context<Self>) -> bool
    where
        F: FnMut(&mut ibis_doc_model::TextBody, Option<(usize, usize)>),
    {
        let Some((at, range, is_box_edit)) = self.active_shape_text_target() else { return false };
        let Some(doc) = self.flow() else { return false };
        let commands: Vec<FlowCommand> = if is_box_edit || range.is_some() {
            ibis_doc_model::flow_command::mutate_shape_text_body(doc, at, |body| f(body, range)).into_iter().collect()
        } else {
            let mut targets = self.selected_shape_positions();
            if !targets.contains(&at) {
                targets.insert(0, at);
            }
            ibis_doc_model::flow_command::mutate_shapes_text_bodies(doc, &targets, |body| f(body, None))
        };
        if commands.is_empty() {
            return false;
        }
        let keep = self.text_selection();
        let keep_multi = self.selected_flow_shapes();
        if crate::document_values::CHANGE_SHAPE_TEXT_BODY.run(self, commands, cx) {
            if let (Some((a, c)), Some(state)) = (keep, self.doc_state_mut()) {
                state.anchor = Some(a);
                state.caret = Some(c);
            }
            self.select_flow_shapes(&keep_multi);
            if is_box_edit
                && let Some(edit) = self.doc_state_mut().and_then(|s| s.box_edit.as_mut())
            {
                edit.edit.typing = false;
                edit.edit.is_new = false;
            }
            if let Some(info) = self.text_box_near(at)
                && let Some(tb) = self.doc_state_mut().and_then(|s| s.text_box.as_mut())
                && tb.initial.at == at
            {
                tb.initial = info;
            }
        }
        self.sync_docx_edited_box_resource();
        cx.notify();
        true
    }

    /// `mutate_active_shape_text` of a paragraph command: `f` is given the body, the characters whose paragraphs it is for, and whether that is the whole text.
    pub(crate) fn mutate_active_shape_paragraphs(&mut self, mut f: impl FnMut(&mut ibis_doc_model::TextBody, usize, usize, bool), cx: &mut Context<Self>) -> bool {
        let typed_in = self.doc_state().and_then(|s| s.box_edit.as_ref()).map(|b| b.edit.range());
        self.mutate_active_shape_text(
            move |body, _| match &typed_in {
                // (A box with no letters has no paragraph of its own yet: it is all of it.)
                Some(r) => f(body, r.start, r.end, body.is_empty() && body.paragraphs.len() < 2),
                None => {
                    let end = body.text().chars().count();
                    f(body, 0, end, true)
                }
            },
            cx,
        )
    }

    /// The alignment the commands show, `w:jc`'s (the start and the end of a paragraph): of the active shape's text (the first paragraph a command would change), or of the body's paragraph with the caret.
    pub(crate) fn current_paragraph_align(&self) -> Option<ibis_doc_model::FlowAlign> {
        match self.active_shape_first_paragraph() {
            Some((body, i)) => {
                let paragraph = body.paragraphs.get(i);
                let edge = paragraph.and_then(|p| p.align).unwrap_or(body.style.align);
                Some(edge.of_paragraph(paragraph.is_some_and(|p| p.right_to_left)).into())
            }
            None => self.ordered_selection().and_then(|(s, _)| self.paragraph_of(s.para)).map(|p| p.align),
        }
    }

    /// The text of the active shape and the first of its paragraphs a paragraph command would change.
    pub(crate) fn active_shape_first_paragraph(&self) -> Option<(&ibis_doc_model::TextBody, usize)> {
        let (at, _, _) = self.active_shape_text_target()?;
        let body = self.shape_text_body_at(at)?;
        let from = self.doc_state().and_then(|s| s.box_edit.as_ref()).map_or(0, |b| b.edit.range().start);
        Some((body, *body.paragraphs_in(from, from).start()))
    }

    /// The in-place editing overlay over the box being edited on page `index`.
    fn box_edit_overlay(&self, index: usize, k: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let edit = self.doc_state()?.box_edit.as_ref().filter(|e| e.page == index)?;
        let edit_at = edit.at;
        let pending = edit.pending_page_click.is_some();
        let live_frame = self.floating_text_box_frame_of(edit_at).map(|(_, f, _)| f).unwrap_or(edit.frame);
        let active_drag = self.doc_state().and_then(|s| s.shape_drag.clone()).filter(|d| d.page == index && d.at == edit_at);
        let (x, y, w, h) = active_drag.map_or(live_frame, |d| self.drag_frame_now(&d));
        let marks = self.caret_marks();
        let theme = cx.theme();
        let mut selected_color = theme.primary;
        selected_color.a = 0.25;
        let box_caret = edit.edit.caret;
        let caret_color = crate::shell::caret::color_over(self.shape_at(edit_at).and_then(|s| s.text_body().and_then(|b| b.highlight_at(box_caret)).or_else(|| s.backdrop_rgb())).map(|c| crate::page_view::fill_as_drawn(c, self.resources.dark_page)).or_else(|| self.flow().map(|d| crate::caret_backdrop::paper(d.page_color, self.resources.dark_page))), ibis_doc_model::Rgb::WHITE);
        let entity = cx.entity();

        let blue = rgb(0x1a73e8);
        // K0142 T17: a turned shape's handles, rotation handle and frame band are turned with it while its text is edited, as when it is selected (white).
        let rotation = self.shape_at(edit_at).map_or(0, |s| s.rotation);
        let (sin, cos) = (rotation as f32 / 60_000.0).to_radians().sin_cos();
        let turned = move |x: f32, y: f32| {
            let (dx, dy) = (x - w * k / 2., y - h * k / 2.);
            point(px(w * k / 2. + dx * cos - dy * sin), px(h * k / 2. + dx * sin + dy * cos))
        };
        let points=ibis_doc_model::ResizeHandle::ALL.map(|handle|{let (ax,ay)=handle.anchor();(handle,turned(ax as f32*w*k/2.,ay as f32*h*k/2.))});
        // K0142: the rotation handle shows while the text is edited as it does when the shape is selected (the same condition, `shape_turns`).
        let turns = self.shape_turns(edit_at);
        let rotate = turns.then(|| turned(w * k / 2., -(crate::shell::interaction::ROTATE_HANDLE_PX as f32)));
        let handles:Vec<AnyElement>=crate::shell::selection_handles::shape_handles("docx-edit-handles".into(),points,rotate,crate::shell::selection_handles::Options{rotation:turns,angle:rotation},true).into_iter().map(|(handle,element)|{
            // The rotation handle (no resize handle): a press on it is found by `rotation_handle_hit` on the page, as with the white state.
            let Some(handle)=handle else { return element.into_any_element() };
            let (ax,ay)=handle.anchor();let (hx,hy)=(ax as i8-1,ay as i8-1);
            element                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            let is_top = this.doc_split_active();
                            let Some((px_pt, py_pt)) = this.page_point_pane(index, event.position, is_top) else { return };
                            let Some((_, frame, offset)) = this.floating_text_box_frame_of(edit_at) else { return };
                            let (is_picture, is_inline_picture) = this.is_picture_at(edit_at);
                            if let Some(state) = this.doc_state_mut() {
                                state.shape_drag = Some(BoxDrag::resize(edit_at, index, frame, offset, is_inline_picture, (hx, hy), is_picture, rotation, (px_pt, py_pt)));
                            }
                            this.drag_line_ends(edit_at);
                            cx.notify();
                        }),
                    )
                    .into_any_element()
            })
            .collect();

        Some(
            div()
                .absolute()
                .left(px(x * k))
                .top(px(y * k))
                .w(px(w * k))
                .h(px(h * k))
                .border_1()
                .border_dashed()
                .border_color(blue)
                .cursor_text()
                .child(
                    canvas(
                        |_, _, _| {},
                        move |_, _, window, cx| {
                            if pending {
                                let entity = entity.clone();
                                cx.defer(move |cx| entity.update(cx, |this, cx| this.place_box_edit_caret_at_pending_click(cx)));
                            }
                            let Some(marks) = marks.as_ref() else { return };
                            let Some((caret, selection)) = marks.polygons(false) else { return };
                            let show_caret = entity.read(cx).is_caret_blink_visible(window);
                            let mut paint = |q: [(f32, f32); 4], color: Hsla| {
                                let points: Vec<Point<Pixels>> = q.iter().map(|&(px_x, px_y)| point(px(px_x), px(px_y))).collect();
                                if let Some(p) = crate::render::shape_view::polygon(&points, None, true) {
                                    window.paint_path(p, color);
                                }
                            };
                            for q in selection {
                                paint(q, selected_color);
                            }
                            if let Some(q) = caret.filter(|_| show_caret) {
                                paint(q, caret_color);
                            }
                        },
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.focus_handle.focus(window, cx);
                        if let Some(char_idx) = this.text_index_at(event.position) {
                            match event.click_count {
                                1 => {
                                    this.shape_move_caret(char_idx, event.modifiers.shift, cx);
                                    if let Some(edit) = this.doc_state_mut().and_then(|s| s.box_edit.as_mut()) {
                                        edit.drag_anchor = Some(edit.edit.anchor);
                                    }
                                }
                                n => {
                                    let (a, b) = this.text_unit_around(char_idx, n >= 3);
                                    this.shape_move_caret(a, false, cx);
                                    this.shape_move_caret(b, true, cx);
                                    if let Some(edit) = this.doc_state_mut().and_then(|s| s.box_edit.as_mut()) {
                                        edit.drag_anchor = None;
                                    }
                                }
                            }
                        }
                        cx.notify();
                    }),
                )
                .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _window, cx| {
                    if this.doc_state().is_some_and(|s| s.shape_drag.is_some()) {
                        if event.pressed_button == Some(MouseButton::Left) {
                            let is_top = this.doc_split_active();
                            if let Some((px_pt, py_pt)) = this.page_point_pane(index, event.position, is_top) {
                                this.drag_shape(px_pt, py_pt, cx);
                            }
                        } else if let Some(state) = this.doc_state_mut() {
                            state.shape_drag = None;
                        }
                        return;
                    }
                    if event.pressed_button != Some(MouseButton::Left) {
                        return;
                    }
                    if this.doc_state().and_then(|s| s.box_edit.as_ref()).is_some_and(|e| e.drag_anchor.is_some())
                        && let Some(char_idx) = this.text_index_at(event.position)
                    {
                        this.shape_move_caret(char_idx, true, cx);
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        let border_click_exit = this
                            .doc_state()
                            .and_then(|s| s.shape_drag.clone())
                            .is_some_and(|d| d.is_move() && d.still());
                        if this.doc_state().is_some_and(|s| s.shape_drag.is_some()) {
                            this.end_shape_drag(cx);
                            this.sync_text_box_panel(window, cx);
                        }
                        if border_click_exit {
                            this.commit_box_edit(window, cx);
                            return;
                        }
                        if let Some(edit) = this.doc_state_mut().and_then(|s| s.box_edit.as_mut()) {
                            edit.drag_anchor = None;
                        }
                        cx.notify();
                    }),
                )
                .child(crate::shell::selection_handles::border_region("docx-edit-frame",Bounds::new(point(px(0.),px(0.)),size(px(w*k),px(h*k))),rotation,crate::shell::selection_handles::Outline::Rect,cx.listener(move|this,event:&MouseDownEvent,_window,cx|{
                    // Dragging the border moves the box while its text stays in edit (a plain click on it ends the edit: the mouse-up).
                    cx.stop_propagation();
                    let is_top=this.doc_split_active();
                    let Some((px_pt,py_pt))=this.page_point_pane(index,event.position,is_top) else { return };
                    let Some((_,frame,offset))=this.floating_text_box_frame_of(edit_at) else { return };
                    let (_,is_inline_picture)=this.is_picture_at(edit_at);
                    if let Some(state)=this.doc_state_mut() {
                        if let Some(edit)=state.box_edit.as_mut(){edit.edit.is_new=false;}
                        state.shape_drag=Some(BoxDrag::carry(edit_at,index,frame,offset,is_inline_picture,(px_pt,py_pt)));
                    }
                    cx.notify();
                })))
                .children(handles)
                .into_any_element(),
        )
    }

    /// The mouse moved to (`x`, `y`) points of the page with the box held.
    pub(crate) fn drag_shape(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        if let Some(drag) = self.doc_state_mut().and_then(|s| s.shape_drag.as_mut()) {
            drag.drag.current = at_point(x, y);
            cx.notify();
        }
    }

    /// The mouse went up: the box moves or changes size by what it was dragged (a click that moved less than
    /// 2 points only selects).
    pub fn end_shape_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.doc_state_mut().and_then(|s| s.shape_drag.take()) else { return };
        let unselect = self.doc_state_mut().and_then(|s| s.unselect_on_click.take());
        if drag.still() {
            // A click with the copy key on a selected shape takes it off the selection (#478: the press only began a drag).
            if let Some((page, x, y)) = unselect {
                self.shift_click_shape(page, x, y, cx);
            }
            cx.notify();
            return;
        }
        // Moved with the copy key held when the shape was pressed (Word, #478): copies where the drag shows them; the originals stay.
        if drag.is_move()
            && !drag.is_inline_picture
            && crate::shell::shape_gesture::drags_a_copy(crate::shell::shape_gesture::CopyKeyRead::AtPress, self.shape_edit.copy_at_press, self.shape_edit.copy_key)
        {
            return self.drop_doc_copies(&drag, cx);
        }
        if !drag.drag.group_leaves().is_empty() {
            return self.end_doc_group_drag(&drag, cx);
        }
        if let Some(rotation) = drag.drag.rotation_now(false) {
            let keep = self.text_selection();
            if self.shape_at(drag.at).is_some_and(|s| s.rotation != rotation)
                && crate::document_values::ROTATE_SHAPE.run(self, vec![FlowCommand::SetShapeRotation { at: drag.at, rotation }], cx)
                && let (Some((a, c)), Some(state)) = (keep, self.doc_state_mut())
            {
                state.anchor = Some(a);
                state.caret = Some(c);
            }
            cx.notify();
            return;
        }
        let (nx, ny, nw, nh) = self.drag_frame_now(&drag);
        let (ox, oy, _, _) = drag.frame;
        let emu = |v: f32| (v * 12_700.0) as i64;
        let dx_emu = emu(nx - ox);
        let dy_emu = emu(ny - oy);
        let offset = (drag.offset.0 + dx_emu, drag.offset.1 + dy_emu);
        let size = (!drag.is_move()).then(|| ibis_doc_model::EmuSize::new(emu(nw), emu(nh)));
        let keep = self.text_selection();
        let keep_multi = self.selected_flow_shapes();
        let mut commands = Vec::new();
        if drag.is_inline_picture {
            if let Some(size) = size {
                commands.push(FlowCommand::SetPictureSize { at: drag.at, size });
            }
        } else {
            commands.push(FlowCommand::SetShapeGeometry { at: drag.at, size, offset: Some(offset) });
            // A line's end gone past the other turns it over (#478), in the same step.
            if let Some((flip_h, flip_v)) = self.drag_line_flips_now(&drag)
                && let Some(shape) = self.shape_at(drag.at)
                && (flip_h, flip_v) != (shape.flip_h, shape.flip_v)
            {
                commands.push(FlowCommand::SetPictureLook { at: drag.at, look: ibis_doc_model::PictureLook { rotation: shape.rotation, flip_h, flip_v, ..Default::default() } });
            }
            if drag.is_move() && keep_multi.len() > 1 {
                for &other_at in &keep_multi {
                    if other_at == drag.at {
                        continue;
                    }
                    let (_, is_inline) = self.is_picture_at(other_at);
                    if !is_inline
                        && let Some((_, _, other_off)) = self.floating_text_box_frame_of(other_at)
                    {
                        commands.push(FlowCommand::SetShapeGeometry {
                            at: other_at,
                            size: None,
                            offset: Some((other_off.0 + dx_emu, other_off.1 + dy_emu)),
                        });
                    }
                }
            }
            commands.push(FlowCommand::RerouteConnectors);
        }
        if !commands.is_empty()
            && crate::document_values::MOVE_SHAPES.run(self, commands, cx)
            && let (Some((a, c)), Some(state)) = (keep, self.doc_state_mut())
        {
            state.anchor = Some(a);
            state.caret = Some(c);
        }
        self.select_flow_shapes(&keep_multi);
        if let Some(edit) = self.doc_state_mut().and_then(|s| s.box_edit.as_mut())
            && edit.at == drag.at
        {
            edit.frame = (nx, ny, nw, nh);
            edit.edit.is_new = false;
            edit.edit.typing = false;
        }
        self.sync_docx_edited_box_resource();
        cx.notify();
    }

    /// K0142: the frame of every floating shape that is not selected (nor edited) takes the hand cursor on the same test as the frame of a selected one (`selection_handles::border_region`, K0015), and a press on
    /// it is the press on the page (it selects the shape and begins moving it).
    fn shape_hover_bands(&self, index: usize, k: f32, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(doc) = self.flow() else { return Vec::new() };
        // The insert mode's cross wins over the frames (K0142 T15): no move cursor, and a press there places the shape.
        if self.armed_kind().is_some() || self.doc_state().is_some_and(|s| s.draw_table_mode) {
            return Vec::new();
        }
        let mut skip: Vec<FlowPos> = self.all_selected_shapes().into_iter().map(|(_, _, at, _)| at).collect();
        if let Some(e) = self.doc_state().and_then(|s| s.box_edit.as_ref()) {
            skip.push(e.at);
        }
        let laid = super::flow_layout::pages(doc, &self.resources);
        let Some(page) = laid.pages.get(index) else { return Vec::new() };
        let mut out = Vec::new();
        for item in &page.items {
            let super::flow_layout::Item::Shape { shape, x, y, w, h } = item else { continue };
            // A shape of a SmartArt graphic has no band of its own: the graphic's frame is pressed (K0142 T16, as `floating_text_box_at`).
            if shape.floating.is_none() || skip.iter().any(|at| self.shape_at(*at).is_some_and(|sh| sh.id == shape.id)) || diagram_member(doc, &page.items, shape.id) {
                continue;
            }
            out.push(crate::shell::selection_handles::border_region(
                format!("docx-hover-frame-{}", shape.id.0),
                Bounds::new(point(px(*x * k), px(*y * k)), size(px(*w * k), px(*h * k))),
                shape.rotation,
                crate::shell::selection_handles::Outline::of(shape),
                cx.listener(move |e, event: &MouseDownEvent, w, cx| {
                    let mut event = event.clone();
                    event.click_count = 1;
                    e.on_page_down(index, &event, w, e.doc_split_active(), cx);
                }),
            ).into_any_element());
        }
        out
    }

    /// The selected text box's handles, and the outline of the box while it is dragged, on page `index`
    /// (`k` pixels to the point).
    pub(crate) fn text_box_overlay(&self, index: usize, k: f32, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        // トリミング on the page (`shell/crop_mode.rs`) takes the place of the selection.
        if let Some(crop) = self.render_flow_crop_mode(index, k, cx) {
            out.push(crop.into_any_element());
            return out;
        }
        out.extend(self.draw_table_overlay(index, k, cx.theme().primary));
        out.extend(self.wrap_points_overlay(index, k));
        out.extend(self.docx_ink_overlay(index, k));
        out.extend(self.shape_hover_bands(index, k, cx));
        if let Some(editing) = self.box_edit_overlay(index, k, cx) {
            out.push(editing);
            return out;
        }
        let blue = rgb(0x1a73e8);
        if let Some(drag) = self.doc_state().and_then(|s| s.shape_drag.clone()).filter(|d| d.page == index && d.delta() != (0.0, 0.0)) {
            // Shapes carried: the + while the drag will leave copies (Word reads the copy key at the press, #478).
            if drag.is_move() {
                self.drag_cursor.set(crate::shell::shape_gesture::move_cursor(crate::shell::shape_gesture::CopyKeyRead::AtPress, self.shape_edit.copy_at_press, self.shape_edit.copy_key));
            }
            let (x, y, w, h) = self.drag_frame_now(&drag);
            if let Some(rotation) = drag.drag.rotation_now(false) {
                let emu = |v: f32| (v * 12_700.0) as i64;
                let corners = crate::shell::interaction::corners(ibis_doc_model::EmuRect::new(emu(x), emu(y), emu(w), emu(h)), rotation).map(|c| point(px(c.x as f32 / 12_700.0 * k), px(c.y as f32 / 12_700.0 * k)));
                out.push(crate::shell::selection_handles::outline_polygon(corners, crate::shell::selection_handles::frame_blue(), false).into_any_element());
                return out;
            }
            // A line's end being dragged shows the line as it will be (its two ends), not a box (#478).
            if let Some((flip_h, flip_v)) = self.drag_line_flips_now(&drag) {
                let a = point(px((if flip_h { x + w } else { x }) * k), px((if flip_v { y + h } else { y }) * k));
                let b = point(px((if flip_h { x } else { x + w }) * k), px((if flip_v { y } else { y + h }) * k));
                out.push(crate::shell::selection_handles::outline_polygon([a, b, b, a], crate::shell::selection_handles::frame_blue(), false).into_any_element());
                return out;
            }
            out.push(div().absolute().left(px(x * k)).top(px(y * k)).w(px(w * k)).h(px(h * k)).border_1().border_color(blue).bg(hsla(0.6, 0.8, 0.5, 0.12)).into_any_element());
            if drag.is_move() {
                let (ox, oy, _, _) = drag.frame;
                let (dx, dy) = (x - ox, y - oy);
                for (page, (sx, sy, sw, sh), at, _) in self.all_selected_shapes() {
                    if page == index && at != drag.at {
                        out.push(
                            div()
                                .absolute()
                                .left(px((sx + dx) * k))
                                .top(px((sy + dy) * k))
                                .w(px(sw * k))
                                .h(px(sh * k))
                                .border_1()
                                .border_color(blue)
                                .bg(hsla(0.6, 0.8, 0.5, 0.12))
                                .into_any_element(),
                        );
                    }
                }
            }
            return out;
        }
        if !self.shape_is_selected() {
            return out;
        }
        // A group whose shapes are all selected: one box (K0142, `group_selection`), its shapes without frames or handles of their own.
        let groups = self.selected_doc_groups();
        for g in groups.iter().filter(|g| g.page == index) {
            let (x, y, w, h) = g.points();
            let Some(&(first, _)) = g.at.first() else { continue };
            let bounds = Bounds::new(point(px(x * k), px(y * k)), size(px(w * k), px(h * k)));
            out.push(crate::shell::selection_handles::outline(bounds, crate::shell::selection_handles::frame_blue(), false).into_any_element());
            out.push(crate::shell::selection_handles::selected_region(format!("docx-group-frame-{}", first.0), bounds, 0, crate::shell::selection_handles::Outline::Rect, true, cx.listener(move |e, event: &MouseDownEvent, w, cx| { let mut event = event.clone(); event.click_count = 1; e.on_page_down(index, &event, w, e.doc_split_active(), cx); }), None::<fn(&MouseDownEvent, &mut Window, &mut App)>).into_any_element());
            let f = g.group.frame;
            let to_px = |p: crate::shell::interaction::P| point(px(p.x as f32 / 12_700.0 * k), px(p.y as f32 / 12_700.0 * k));
            let points = ibis_doc_model::ResizeHandle::ALL.map(|handle| (handle, to_px(crate::shell::interaction::handle_point(f, 0, handle))));
            let leaves: Vec<ibis_doc_model::Shape> = g.at.iter().filter_map(|(_, at)| self.shape_at(*at).cloned()).collect();
            let turns = crate::shell::shape_items::group_can_turn(leaves.iter().map(|s| &s.kind).collect::<Vec<_>>());
            let rotate = turns.then(|| to_px(crate::shell::interaction::rotation_handle_point(f, 0, crate::shell::interaction::ROTATE_HANDLE_PX as f64 / k as f64 * 12_700.0)));
            let all = crate::shell::selection_handles::shape_handles(format!("docx-group-handles-{}", first.0).into(), points, rotate, crate::shell::selection_handles::Options { rotation: turns, angle: 0 }, false);
            let last = all.len().saturating_sub(1);
            out.extend(all.into_iter().enumerate().map(|(position, (handle, element))| {
                let handle = match handle { Some(h) => Some(Some(h)), None if position == last && turns => Some(None), None => None };
                match handle {
                    Some(handle) => element.on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, _w, cx| {
                        cx.stop_propagation();
                        let is_top = this.doc_split_active();
                        if let Some(p) = this.page_point_pane(index, event.position, is_top) {
                            this.begin_doc_group_drag(index, first, handle, p, cx);
                        }
                    })).into_any_element(),
                    None => element.into_any_element(),
                }
            }));
        }
        let grouped: Vec<ibis_doc_model::FlowPos> = groups.iter().flat_map(|g| g.at.iter().map(|(_, at)| *at)).collect();
        for (page, (x, y, w, h), at, _) in self.all_selected_shapes() {
            if page != index || grouped.contains(&at) {
                continue;
            }
            let rotation = self.shape_at(at).map_or(0, |s| s.rotation);
            let outline = self.shape_at(at).map_or(crate::shell::selection_handles::Outline::Rect, crate::shell::selection_handles::Outline::of);
            let emu = |v: f32| (v * 12_700.0) as i64;
            let frame = ibis_doc_model::EmuRect::new(emu(x), emu(y), emu(w), emu(h));
            let to_px = |p: crate::shell::interaction::P| point(px(p.x as f32 / 12_700.0 * k), px(p.y as f32 / 12_700.0 * k));
            out.push(if rotation == 0 {
                crate::shell::selection_handles::outline(Bounds::new(point(px(x*k),px(y*k)),size(px(w*k),px(h*k))),crate::shell::selection_handles::frame_blue(),false).into_any_element()
            } else {
                crate::shell::selection_handles::outline_polygon(crate::shell::interaction::corners(frame, rotation).map(to_px), crate::shell::selection_handles::frame_blue(), false).into_any_element()
            });
            let edits_at = self.shape_at(at).map(|shape| crate::shell::shape_click::body_edits_predicate(shape, false, self.resources.drawn_texts.clone()));
            out.push(crate::shell::selection_handles::selected_shape_region(format!("docx-frame-{x}-{y}"),Bounds::new(point(px(x*k),px(y*k)),size(px(w*k),px(h*k))),rotation,outline,true,edits_at,cx.listener(move|e,event:&MouseDownEvent,w,cx|{if let Some(edit)=e.doc_state_mut().and_then(|s|s.box_edit.as_mut()){edit.edit.is_new=false;}let mut event=event.clone();event.click_count=1;e.on_page_down(index,&event,w,e.doc_split_active(),cx);}),None::<fn(&MouseDownEvent,&mut Window,&mut App)>).into_any_element());
            let points=ibis_doc_model::ResizeHandle::ALL.map(|handle|(handle,to_px(crate::shell::interaction::handle_point(frame,rotation,handle))));
            let turns = self.shape_turns(at);
            let rotate = turns.then(|| to_px(crate::shell::interaction::rotation_handle_point(frame, rotation, crate::shell::interaction::ROTATE_HANDLE_PX as f64 / k as f64 * 12_700.0)));
            out.extend(crate::shell::selection_handles::shape_handles(format!("docx-shape-handles-{x}-{y}").into(),points,rotate,crate::shell::selection_handles::Options{rotation:turns,angle:rotation},false).into_iter().map(|(_,element)|element.into_any_element()));
        }
        out
    }

    /// 挿入 > テキスト ボックス: an empty text box at the caret, immediately entering in-place `TextArea` mode.
    pub fn doc_insert_text_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.insert_text_box_at_caret(None, Some(window), cx);
    }

    /// A text box at the caret at its usual size, or (`placed`) of the size dragged out and put at page point (`x`, `y`) in EMU; its text is edited once it is there (the window is there to do it).
    pub(crate) fn insert_text_box_at_caret(&mut self, placed: Option<(ibis_doc_model::EmuSize, i64, i64)>, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let Some((_, caret)) = self.text_selection() else { return };
        let size = placed.map_or(ibis_doc_model::EmuSize::new(NEW_SIZE.0, NEW_SIZE.1), |(s, _, _)| s);
        let mut commands = vec![FlowCommand::InsertTextBox { at: caret, size, text: String::new() }];
        if let Some((size, x, y)) = placed {
            commands.push(FlowCommand::SetShapePagePosition { at: caret, size, x, y });
        } else {
            commands.push(FlowCommand::SetShapeTextFit { at: caret });
        }
        if crate::document_values::INSERT_TEXT_BOX.run(self, commands, cx) {
            let Some(window) = window else { self.set_caret(FlowPos::new(caret.para, caret.offset + 1), false, cx); return };
            self.set_caret(FlowPos::new(caret.para, caret.offset + 1), false, cx);
            // The panel is for the box just inserted, not another one next to the caret (#14).
            if let Some(info) = self.text_box_near(caret) {
                self.open_text_box_for(info, false, window, cx);
            }
            self.start_box_edit_at(caret, None, window, cx);
        }
    }

    /// 挿入 > 図形: a floating shape of preset `preset` at the caret, selected.
    /// The command that inserts a preset shape (`size` in EMU) at `caret`, in Word's colours of the document's theme `colors` (accent 1 and its darker line, which follow the theme: GitHub issue #389).
    pub(crate) fn shape_command(preset: &str, caret: FlowPos, size: ibis_doc_model::EmuSize, colors: &[Rgb; 10]) -> Option<FlowCommand> {
        let geometry = ibis_formats::preset_geometry(preset)?;
        let (fill, line) = ibis_doc_model::new_shape_colors(colors);
        Some(FlowCommand::InsertShape { at: caret, size, geometry, fill: Some(fill), line: Some((line, 12_700)) })
    }
    pub fn doc_insert_shape(&mut self, preset: &str, cx: &mut Context<Self>) {
        let Some((_, caret)) = self.text_selection() else { return };
        let colors = ibis_formats::document_theme_colors(&self.presentation().theme_colors);
        let Some(command) = Self::shape_command(preset, caret, ibis_doc_model::EmuSize::new(crate::shell::shape_items::CLICK_SHAPE_SIZE, crate::shell::shape_items::CLICK_SHAPE_SIZE), &colors) else { return };
        if crate::document_values::INSERT_SHAPE.run(self, vec![command], cx) {
            self.set_caret(FlowPos::new(caret.para, caret.offset + 1), false, cx);
            if let Some(state) = self.doc_state_mut() {
                state.box_edit = None;
            }
            self.select_shape(caret, &[]);
            cx.notify();
        }
    }
    /// The command that inserts a connector (a line when `geometry` is `None`) at `caret`.
    pub(crate) fn connector_command(geometry: Option<ibis_doc_model::Geometry>, arrow: bool, caret: FlowPos, size: ibis_doc_model::EmuSize, flip_h: bool, flip_v: bool, glue: ibis_doc_model::Glue) -> FlowCommand {
        let mut stroke = ibis_doc_model::Stroke::solid(ibis_doc_model::Color::opaque(Rgb(0x2F528F)), 19_050);
        if arrow {
            stroke.tail = ibis_doc_model::LineEnd::parse(Some("triangle"), None, None);
        }
        FlowCommand::InsertConnector { at: caret, size, stroke, geometry, flip_h, flip_v, glue }
    }
    /// 挿入 > 図形 > 直線・コネクタ clicked on the page: at the usual size, at the caret.
    pub(crate) fn doc_insert_connector(&mut self, preset: Option<&str>, arrow: bool, cx: &mut Context<Self>) {
        let Some((_, caret)) = self.text_selection() else { return };
        let geometry = preset.and_then(ibis_formats::preset_geometry);
        // 72 x 72 pt, a line as a connector (measured in Word, Excel and PowerPoint 365, 2026-12-01).
        let size = ibis_doc_model::EmuSize::new(crate::shell::shape_items::CLICK_SHAPE_SIZE, crate::shell::shape_items::CLICK_SHAPE_SIZE);
        let command = Self::connector_command(geometry, arrow, caret, size, false, false, Default::default());
        if crate::document_values::INSERT_CONNECTOR.run(self, vec![command], cx) {
            self.set_caret(FlowPos::new(caret.para, caret.offset + 1), false, cx);
            if let Some(state) = self.doc_state_mut() {
                state.box_edit = None;
            }
            self.select_shape(caret, &[]);
            cx.notify();
        }
    }

    /// Replace the text of the text box at `at`.
    pub(crate) fn set_text_box_text(&mut self, at: FlowPos, text: &str, cx: &mut Context<Self>) {
        crate::document_values::SET_TEXT_BOX_TEXT.run(self, vec![FlowCommand::SetShapeText { at, text: text.to_string() }], cx);
        cx.notify();
    }

    /// 挿入 > テキスト ボックスの文字…: the panel, with the text box at the caret.
    pub fn open_text_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s)=self.doc_state_mut(){s.tab_edit=None;}
        let Some(info) = self.text_box_at_caret() else {
            self.status = Some(crate::shell::i18n::text("docx.text-box-panel.place-cursor-before-after-text"));
            cx.notify();
            return;
        };
        self.open_text_box_for(info, true, window, cx);
    }

    /// The panel open (`focus` promotes it to the front of the right pane; `state.text` is not rendered in the shape-format pane, so never focus it: K0247 R11), already for `info`'s text box.
    pub(crate) fn open_text_box_for(&mut self, info: TextBoxInfo, focus: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.end_typed();
        if let Some(s)=self.doc_state_mut(){s.tab_edit=None;}
        let text = cx.new(|cx| TextareaState::new(window, cx));
        text.update(cx, |a, cx| {
            a.set_value(info.text.clone(), window, cx);
        });
        let field = |value: &str, window: &mut Window, cx: &mut Context<Self>| {
            let value = value.to_string();
            cx.new(|cx| {
                let mut s = InputState::new(window, cx);
                s.set_value(value, window, cx);
                s
            })
        };
        let geometry = [field(&info.geometry[0], window, cx), field(&info.geometry[1], window, cx), field(&info.geometry[2], window, cx), field(&info.geometry[3], window, cx), field(&info.geometry[4], window, cx)];
        let font_size = field(&info.font_size, window, cx);
        let color = field(&info.color, window, cx);
        let fill = field(&info.fill, window, cx);
        let line = field(&info.line, window, cx);
        let line_width = field(&info.line_width, window, cx);
        let fill_transparency = field(&info.fill_transparency, window, cx);
        let line_transparency = field(&info.line_transparency, window, cx);
        // Every field applies as it changes (no 適用 button); the same field's following changes join one step of undo.
        let mut subscriptions = vec![{
            let id = text.entity_id();
            cx.subscribe_in(&text, window, move |this, _, event: &InputEvent, _, cx| this.text_box_field_event(id, event, cx))
        }];
        for input in geometry.iter().chain([&font_size, &color, &fill, &line, &line_width, &fill_transparency, &line_transparency]) {
            let id = input.entity_id();
            subscriptions.push(cx.subscribe_in(input, window, move |this, _, event: &InputEvent, _, cx| this.text_box_field_event(id, event, cx)));
        }
        let(effects,effect_subscriptions)=super::text_box_effects::new_editor(&info.effects,window,cx);
        subscriptions.extend(effect_subscriptions);
        if let Some(state) = self.doc_state_mut() {
            state.find = None;
            state.link = None;
            state.style_edit = None;
            state.font_edit = None;
            state.color_edit = None;
            state.paragraph_edit = None;
            state.picture_edit = None;
            state.table_size = None;
            state.comments = None;
            state.ruby = None;
            state.helper = Default::default();
            state.text_box = Some(TextBoxState {
                effects,
                text_enabled: [info.effects.text_outline.is_some(), info.effects.text_shadow.is_some(), info.effects.text_glow.is_some()],
                text,
                geometry,
                font_size,
                color,
                fill,
                line,
                line_width,
                fill_transparency,
                line_transparency,
                bold: info.bold,
                italic: info.italic,
                head: info.stroke.as_ref().is_some_and(|s| s.head != ibis_doc_model::LineEnd::None),
                tail: info.stroke.as_ref().is_some_and(|s| s.tail != ibis_doc_model::LineEnd::None),
                dash_ui: crate::shell::shape_format_pane::DashUi::new(info.dash),
                gradient: info.gradient,
                shadow: info.shadow,
                glow: info.glow,
                soft_edge: info.soft_edge,
                reflection: info.reflection,
                anchor: info.anchor,
                initial: info,
                _subscriptions: subscriptions,
            });
        }
        if focus {
            self.promote_right_pane("text_box_panel");
        } else {
            self.sidebar_open = true;
        }
        cx.notify();
    }

    /// The open panel follows the box: after a drag, a theme change or an undo its fields are the box's now; with
    /// another box selected (a click on it), it is that box's (GitHub issue #14, #389).
    pub(crate) fn sync_text_box_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state().and_then(|s| s.text_box.as_ref()) else { return };
        let (shown, fields, text_input, scalars) = (
            state.initial.clone(),
            state.geometry.clone(),
            state.text.clone(),
            [
                state.fill.clone(),
                state.line.clone(),
                state.color.clone(),
                state.line_width.clone(),
                state.font_size.clone(),
                state.fill_transparency.clone(),
                state.line_transparency.clone(),
            ],
        );
        let Some(info) = self.text_box_at_caret() else { return };
        if info.at != shown.at {
            self.open_text_box_for(info, false, window, cx);
            cx.notify();
            return;
        }
        let effects_changed = shown.effects != info.effects;
        let scalar_pairs = [
            (&scalars[0], &info.fill, &shown.fill),
            (&scalars[1], &info.line, &shown.line),
            (&scalars[2], &info.color, &shown.color),
            (&scalars[3], &info.line_width, &shown.line_width),
            (&scalars[4], &info.font_size, &shown.font_size),
            (&scalars[5], &info.fill_transparency, &shown.fill_transparency),
            (&scalars[6], &info.line_transparency, &shown.line_transparency),
        ];
        let scalars_changed = scalar_pairs.iter().any(|(_, new, old)| new != old);
        let flags_changed = (info.bold, info.italic, info.dash, info.gradient, info.shadow, info.glow, info.soft_edge, info.reflection, info.anchor)
            != (shown.bold, shown.italic, shown.dash, shown.gradient, shown.shadow, shown.glow, shown.soft_edge, shown.reflection, shown.anchor);
        if !effects_changed && !scalars_changed && !flags_changed && info.geometry == shown.geometry && info.text == shown.text {
            return;
        }
        if effects_changed {
            // Update the existing EffectEditor inputs in place so focus and subscriptions stay intact across renders (K0180 N6).
            if let Some(s) = self.doc_state().and_then(|s| s.text_box.as_ref()) {
                s.effects.show(&info.effects, super::text_box_effects::hooks(), window, cx);
            }
            if let Some(s) = self.doc_state_mut().and_then(|s| s.text_box.as_mut()) {
                s.text_enabled = [info.effects.text_outline.is_some(), info.effects.text_shadow.is_some(), info.effects.text_glow.is_some()];
            }
        }
        if let Some(state) = self.doc_state_mut().and_then(|s| s.text_box.as_mut()) {
            state.bold = info.bold;
            state.italic = info.italic;
            state.dash_ui.dash = info.dash;
            state.gradient = info.gradient;
            state.shadow = info.shadow;
            state.glow = info.glow;
            state.soft_edge = info.soft_edge;
            state.reflection = info.reflection;
            state.anchor = info.anchor;
            state.initial = info.clone();
        }
        if info.geometry != shown.geometry {
            for (field, (new, old)) in fields.iter().zip(info.geometry.iter().zip(shown.geometry.iter())) {
                if new != old {
                    crate::shell::chrome::sync_numeric_input(field, new.clone(), window, cx);
                }
            }
        }
        if info.text != shown.text {
            text_input.update(cx, |i, cx| i.set_value(info.text.clone(), window, cx));
        }
        for (field, new, old) in scalar_pairs {
            if new != old {
                crate::shell::chrome::sync_numeric_input(field, new.clone(), window, cx);
            }
        }
        cx.notify();
    }

    /// Selects effect tab `tab` and expands effect section `section` in the text-box pane (for scenarios).
    pub fn open_text_box_effect_tab(&mut self, tab: usize, section: usize) {
        if let Some(s) = self.doc_state_mut().and_then(|s| s.text_box.as_mut()) {
            s.effects.tab = tab;
            if section < s.effects.open.len() {
                s.effects.open[section] = true;
            }
        }
    }

    /// An input of the text-box / shape pane by name, for scenarios.
    pub fn text_box_pane_input(&self, name: &str) -> Option<Entity<InputState>> {
        let state = self.doc_state()?.text_box.as_ref()?;
        if let Some(key) = name.strip_prefix("effect:") {
            return state.effects.fields.get(key).cloned();
        }
        Some(match name {
            "width" => state.geometry[0].clone(),
            "height" => state.geometry[1].clone(),
            "left" => state.geometry[2].clone(),
            "top" => state.geometry[3].clone(),
            "rotation" => state.geometry[4].clone(),
            "line-width" => state.line_width.clone(),
            "font-size" => state.font_size.clone(),
            "fill-transparency" => state.fill_transparency.clone(),
            "line-transparency" => state.line_transparency.clone(),
            _ => return None,
        })
    }

    /// A change in one of the panel's fields applies through the shared `typed_step` undo mechanism; leaving the field or pressing Enter ends the step (K0180 U6).
    fn text_box_field_event(&mut self, field: EntityId, event: &InputEvent, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => {
                let at = self.doc_state().and_then(|s| s.text_box.as_ref()).map(|s| s.initial.at);
                self.typed_step(&format!("docx-text-box|{at:?}|{field:?}"), |e| e.apply_text_box_step(cx));
            }
            InputEvent::PressEnter { .. } => {
                let at = self.doc_state().and_then(|s| s.text_box.as_ref()).map(|s| s.initial.at);
                self.typed_step(&format!("docx-text-box|{at:?}|{field:?}"), |e| e.apply_text_box_step(cx));
                self.end_typed();
            }
            InputEvent::Blur => self.end_typed(),
            _ => {}
        }
    }

    /// The panel's changes made to its text box, as one step: the text, the size and place, the
    /// text's size, colour, bold and italic.
    pub fn apply_text_box(&mut self, cx: &mut Context<Self>) {
        self.apply_text_box_step(cx);
    }

    fn apply_text_box_step(&mut self, cx: &mut Context<Self>) {
        // A square of the theme's rows just picked in a colour field: the colour keeps its reference (GitHub issue #389). It serves one pick.
        let theme_pick = self.theme_pick.take();
        let themed = |c: Rgb| {
            let mut color = ibis_doc_model::Color::opaque(c);
            color.theme = theme_pick.filter(|t| t.resolved_rgb == c);
            color
        };
        let Some(state) = self.doc_state().and_then(|s| s.text_box.as_ref()) else { return };
        let value = |e: &Entity<InputState>| e.read(cx).value().trim().to_string();
        let text = state.text.read(cx).value().to_string();
        let geometry = [value(&state.geometry[0]), value(&state.geometry[1]), value(&state.geometry[2]), value(&state.geometry[3]), value(&state.geometry[4])];
        let (font_size, color) = (value(&state.font_size), value(&state.color));
        let (bold, italic) = (state.bold, state.italic);
        let initial = state.initial.clone();
        let at = initial.at;
        let mut commands = Vec::new();
        if text != initial.text {
            commands.push(FlowCommand::SetShapeText { at, text: text.clone() });
        }
        let size = (geometry[0] != initial.geometry[0] || geometry[1] != initial.geometry[1])
            .then(|| emu(&geometry[0]).zip(emu(&geometry[1])).filter(|(w, h)| *w > 0 && *h > 0).map(|(w, h)| ibis_doc_model::EmuSize::new(w, h)))
            .flatten();
        let offset = (initial.floating && (geometry[2] != initial.geometry[2] || geometry[3] != initial.geometry[3]))
            .then(|| emu(&geometry[2]).zip(emu(&geometry[3])))
            .flatten();
        if size.is_some() || offset.is_some() {
            commands.push(FlowCommand::SetShapeGeometry { at, size, offset });
            commands.push(FlowCommand::RerouteConnectors);
        }
        // 回転 (degrees; the shape keeps it in 60000ths of a degree, 0 to 360 degrees).
        let rotation_field = ShownNumber::one(i64::from(initial.rotation), 60_000., SpinnerSpec::new(1.0, 6).decimals(2));
        if geometry[4] != initial.geometry[4] && let Typed::Value(raw) = rotation_field.resolve(&geometry[4]) {
            commands.push(FlowCommand::SetShapeRotation { at, rotation: raw.rem_euclid(21_600_000.0) as i32 });
        }
        let new_size = (font_size != initial.font_size).then(|| font_size.parse_typed::<f32>().ok().filter(|v| (1.0..=1638.0).contains(v)).map(|v| (v * 2.0).round() as u32 * 50)).flatten();
        let new_color = (color != initial.color).then(|| u32::from_str_radix(color.trim_start_matches('#'), 16).ok().filter(|_| color.trim_start_matches('#').len() == 6).map(Rgb)).flatten();
        let (new_bold, new_italic) = ((bold != initial.bold).then_some(bold), (italic != initial.italic).then_some(italic));
        // The fill and the line (an empty colour: none).
        let hex = |t: &str| (t.trim_start_matches('#').len() == 6).then(|| u32::from_str_radix(t.trim_start_matches('#'), 16).ok()).flatten().map(Rgb);
        let (fill_now, line_now, width_now) = (value(&state.fill), value(&state.line), value(&state.line_width));
        // The transparency of the fill and of the outline (GitHub issue #365): the alpha each has after this step. A colour chosen keeps the transparency the shape has.
        let (fill_t, line_t) = (value(&state.fill_transparency), value(&state.line_transparency));
        let (fill_t_changed, line_t_changed) = (fill_t != initial.fill_transparency, line_t != initial.line_transparency);
        let initial_fill_alpha = match &initial.effects.fill { ibis_doc_model::Fill::Solid(c) => c.alpha, _ => ibis_doc_model::Alpha::OPAQUE };
        let initial_line_alpha = initial.stroke.as_ref().map_or(ibis_doc_model::Alpha::OPAQUE, |s| s.color.alpha);
        let alpha_of = |changed: bool, text: &str, initial: ibis_doc_model::Alpha| if changed { ibis_doc_model::transparency::percent_of_text(text).and_then(ibis_doc_model::transparency::alpha_of_percent).unwrap_or(initial) } else { initial };
        let (fill_alpha, line_alpha) = (alpha_of(fill_t_changed, &fill_t, initial_fill_alpha), alpha_of(line_t_changed, &line_t, initial_line_alpha));
        let new_fill = (!state.gradient && fill_now != initial.fill).then(|| if fill_now.is_empty() { Some(None) } else { hex(&fill_now).map(|c| Some(themed(c))) }).flatten();
        let width = emu(&width_now).filter(|w| *w > 0).unwrap_or(12_700);
        let new_line = (line_now != initial.line || width_now != initial.line_width).then(|| if line_now.is_empty() { Some(None) } else { hex(&line_now).map(|c| Some((themed(c), width))) }).flatten();
        let (head_now, tail_now) = (state.head, state.tail);
        let ends_before = (initial.stroke.as_ref().is_some_and(|s| s.head != ibis_doc_model::LineEnd::None), initial.stroke.as_ref().is_some_and(|s| s.tail != ibis_doc_model::LineEnd::None));
        if initial.is_line {
            // A line: its whole outline, with the colour, width and arrows the panel says.
            if let Some(mut stroke) = initial.stroke.clone() {
                let changed = line_now != initial.line || width_now != initial.line_width || (head_now, tail_now) != ends_before || line_t_changed;
                if changed {
                    if let Some(c) = hex(&line_now) {
                        stroke.color = ibis_doc_model::Color::opaque(c).with_alpha(line_alpha);
                    }
                    stroke.width = width;
                    let arrow = |on: bool, was: ibis_doc_model::LineEnd| if !on { ibis_doc_model::LineEnd::None } else if was != ibis_doc_model::LineEnd::None { was } else { ibis_doc_model::LineEnd::parse(Some("triangle"), None, None) };
                    stroke.head = arrow(head_now, stroke.head);
                    stroke.tail = arrow(tail_now, stroke.tail);
                    commands.push(FlowCommand::SetShapeStroke { at, stroke: Some(stroke) });
                }
            }
        } else if new_fill.is_some() || new_line.is_some() {
            commands.push(FlowCommand::SetShapeStyle { at, fill: new_fill, line: new_line });
        }
        // The dash pattern of the outline, a gradient fill, a shadow (after the fill and the line, which start them again).
        let line_alpha_to_write = !initial.is_line && (line_t_changed || (new_line.is_some() && !initial_line_alpha.is_opaque()));
        if (state.dash_ui.dash != initial.dash || line_alpha_to_write) && let Some(base) = initial.stroke.clone().or_else(|| hex(&line_now).map(|c| ibis_doc_model::Stroke::solid(ibis_doc_model::Color::opaque(c), width))) {
            let mut stroke = base;
            if let Some(c) = hex(&line_now) {
                stroke.color = ibis_doc_model::Color::opaque(c).with_alpha(line_alpha);
            }
            stroke.width = width;
            commands.push(FlowCommand::SetShapeStroke { at, stroke: Some(stroke.with_dash(state.dash_ui.dash)) });
        }
        // The fill with its transparency: the fill the shape has (or the colour just chosen), after the colour (which starts it opaque again).
        if !initial.is_line && (fill_t_changed || (new_fill.is_some() && !initial_fill_alpha.is_opaque())) {
            let base = match &new_fill {
                Some(Some(color)) => ibis_doc_model::Fill::Solid(*color),
                Some(None) => ibis_doc_model::Fill::None,
                None => initial.effects.fill.clone(),
            };
            let fill = base.with_alpha(fill_alpha);
            if fill != initial.effects.fill {
                commands.push(FlowCommand::SetShapeEffects { at, fill: Some(fill), shadow: None, glow: None, soft_edge: None, reflection: None });
            }
        }
        let mut text_effects = ibis_doc_model::CharacterFormat::default();
        if !initial.is_line && let Some(effects)=super::text_box_effects::model(state,cx) {
            let (a,b)=(&effects,&initial.effects);
            if (&a.fill,&a.shadow,&a.glow,&a.soft,&a.reflection)!=(&b.fill,&b.shadow,&b.glow,&b.soft,&b.reflection) {commands.push(FlowCommand::SetShapeEffects{at,
                fill:(effects.fill!=initial.effects.fill).then_some(effects.fill.clone()),
                shadow:(effects.shadow!=initial.effects.shadow).then_some(effects.shadow.clone()),
                glow:(effects.glow!=initial.effects.glow).then_some(effects.glow),
                soft_edge:(effects.soft!=initial.effects.soft).then_some(effects.soft),
                reflection:(effects.reflection!=initial.effects.reflection).then_some(effects.reflection.clone())});}
            // The text's outline, shadow and glow go to the selected characters (or the whole text), below.
            text_effects.outline=(a.text_outline!=b.text_outline).then_some(a.text_outline);
            text_effects.shadow=(a.text_shadow!=b.text_shadow).then(||a.text_shadow.clone());
            text_effects.glow=(a.text_glow!=b.text_glow).then_some(a.text_glow);
        }
        if new_size.is_some() || new_color.is_some() || new_bold.is_some() || new_italic.is_some() {
            commands.push(FlowCommand::SetShapeTextBasicFormat { at, bold: new_bold, italic: new_italic, size: new_size, color: new_color });
        }
        if state.anchor != initial.anchor {
            commands.push(FlowCommand::SetShapeAnchor { at, anchor: state.anchor });
        }
        if text_effects != ibis_doc_model::CharacterFormat::default() && self.shape_text_body_at(at).is_some() {
            let range = self.box_edit_target(cx).0.and_then(|(target, from, to, _)| (target == at && from < to).then_some((from, to)));
            commands.push(FlowCommand::SetShapeCharacterFormat { at, range, format: text_effects });
        }
        if commands.is_empty() {
            return;
        }
        let keep = self.text_selection();
        let done = crate::document_values::APPLY_SHAPE_FORMAT.run(self, commands, cx);
        if done {
            if let (Some((a, c)), Some(state)) = (keep, self.doc_state_mut()) {
                state.anchor = Some(a);
                state.caret = Some(c);
            }
            if let Some(info) = self.text_box_at_caret() {
                let updated_frame = self.floating_text_box_frame_of(info.at);
                if let Some(state) = self.doc_state_mut().and_then(|s| s.text_box.as_mut()) {
                    state.initial = info.clone();
                }
                if let Some(edit) = self.doc_state_mut().and_then(|s| s.box_edit.as_mut())
                    && edit.at == info.at
                {
                    if let Some((page, frame, _)) = updated_frame {
                        edit.page = page;
                        edit.frame = frame;
                    }
                    let len = info.text.chars().count();
                    edit.edit.anchor = edit.edit.anchor.min(len);
                    edit.edit.caret = edit.edit.caret.min(len);
                    edit.edit.typing = false;
                    edit.edit.is_new = false;
                }
            }
            self.sync_docx_edited_box_resource();
        }
        cx.notify();
    }

    /// The panel's font size, colour, bold and italic given to the characters selected in its text only (DOCX-IMAGE-015); the
    /// rest of the text keeps its formatting. One step of undo.
    #[allow(dead_code)]
    pub(crate) fn apply_text_box_selection(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.doc_state().and_then(|s| s.text_box.as_ref()) else { return };
        let text = state.text.read(cx).value().to_string();
        let range = state.text.read(cx).selected_range();
        let (from, to) = (text[..range.start.min(text.len())].chars().count(), text[..range.end.min(text.len())].chars().count());
        if from >= to {
            return;
        }
        let value = |e: &Entity<InputState>| e.read(cx).value().trim().to_string();
        let (font_size, color) = (value(&state.font_size), value(&state.color));
        let (bold, italic) = (state.bold, state.italic);
        let initial = state.initial.clone();
        let at = initial.at;
        let size = font_size.parse_typed::<f32>().ok().filter(|v| (1.0..=1638.0).contains(v)).map(|v| (v * 2.0).round() as u32 * 50);
        let color = (color.trim_start_matches('#').len() == 6).then(|| u32::from_str_radix(color.trim_start_matches('#'), 16).ok().map(Rgb)).flatten();
        let mut commands = Vec::new();
        if text != initial.text {
            commands.push(FlowCommand::SetShapeText { at, text: text.clone() });
        }
        commands.push(FlowCommand::SetShapeTextRangeBasicFormat { at, from, to, bold: Some(bold), italic: Some(italic), size, color });
        let keep = self.text_selection();
        if crate::document_values::APPLY_TEXT_BOX_FORMAT.run(self, commands, cx) {
            if let (Some((a, c)), Some(state)) = (keep, self.doc_state_mut()) {
                state.anchor = Some(a);
                state.caret = Some(c);
            }
            if let Some(info) = self.text_box_at_caret()
                && let Some(state) = self.doc_state_mut().and_then(|s| s.text_box.as_mut())
            {
                state.initial = info;
            }
        }
        cx.notify();
    }

    /// 文字列の折り返し of the text box or shape at the caret (it floats: not inline).
    pub(crate) fn set_shape_wrap(&mut self, wrap: ibis_doc_model::PictureWrapType, cx: &mut Context<Self>) {
        let Some(info) = self.text_box_at_caret() else { return };
        if crate::document_values::SET_SHAPE_WRAP.run(self, vec![FlowCommand::SetPictureWrap { at: info.at, wrap }], cx) {
            cx.notify();
        }
    }

    /// 図形のスタイル (DOCX-IMAGE-024): a choice of fill, line colour and line width; given to the panel's fields and applied in
    /// one step.
    pub(crate) fn apply_shape_style(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((fill, line, width)) = shape_style_swatches(self).get(index).copied() else { return };
        let Some(info) = self.text_box_at_caret() else { return };
        let command = FlowCommand::SetShapeStyle { at: info.at, fill: Some(fill), line: Some(line.map(|c| (c, width))) };
        if crate::document_values::APPLY_SHAPE_FORMAT.run(self, vec![command], cx) {
            self.sync_text_box_panel(window, cx);
        }
    }

    /// A right press at page point (`x`, `y`) of page `index`: when it is on a shape, a picture or a text box (the box's body, the hand
    /// band of a selected one, or the text of the box being edited), that object is the selection (a selected one stays, with the
    /// others of a multi-selection) and this returns true. The menu's 図形の書式設定… then has a shape to show (K0027).
    pub fn select_shape_for_menu(&mut self, index: usize, x: f32, y: f32, is_top: bool, cx: &mut Context<Self>) -> bool {
        // The text of the box being edited: the box stays as it is.
        if let Some(edit) = self.doc_state().and_then(|s| s.box_edit.as_ref())
            && edit.page == index
        {
            let (fx, fy, fw, fh) = edit.frame;
            if x >= fx && x <= fx + fw && y >= fy && y <= fy + fh {
                return true;
            }
        }
        let k = self.page_origin_pane(index, is_top).map_or(1.0, |(_, k)| k);
        let slop = crate::shell::selection_handles::BORDER_SLOP_PX / k;
        // The hand band of a selected shape keeps the selection (the same test as the hand cursor).
        if self.shape_is_selected()
            && self.all_selected_shapes().iter().any(|(page, f, _, _)| *page == index && crate::shell::selection_handles::on_border(*f, 0, (x, y), slop))
        {
            return true;
        }
        let Some((at, _, _)) = self.floating_text_box_at(index, x, y) else { return false };
        let already = self.selected_flow_shapes().contains(&at);
        if !already {
            self.set_caret(at, false, cx);
            self.select_shape(at, &[]);
        }
        true
    }

    /// 図形の書式設定… of the context menu: the 図形の書式 pane for the shape or text box at the caret (its text box panel), or for the
    /// selected picture the picture's pane.
    pub fn open_doc_shape_format(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // K0180 T9: a picture selected with shapes opens the picture's pane (its 画像 tab, and 図形 for them all), whichever was selected first.
        let selected = self.selected_flow_shapes();
        if selected.len() > 1
            && let Some(picture) = selected.iter().copied().find(|&at| self.picture_look_of(at).is_some())
        {
            let mut order = vec![picture];
            order.extend(selected.into_iter().filter(|&at| at != picture));
            self.set_caret(picture, false, cx);
            self.set_caret(FlowPos::new(picture.para, picture.offset + 1), true, cx);
            self.select_flow_shapes(&order);
            self.open_picture_edit(window, cx);
            return;
        }
        if self.text_box_at_caret().is_some() {
            self.open_text_box(window, cx);
        } else if self.picture_at_caret().is_some() {
            self.open_picture_edit(window, cx);
        }
    }

    pub fn text_box_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        use crate::shell::shape_format_pane as pane;
        let state = self.doc_state()?.text_box.as_ref()?;
        let (floating, has_text, is_line) = (state.initial.floating, state.initial.has_text, state.initial.is_line);
        let (head, tail_arrow) = (state.head, state.tail);
        let fields = pane::ShapeFormatFields {
            unit: pane::SizeUnit::Point,
            width: state.geometry[0].clone(),
            height: state.geometry[1].clone(),
            rotation: Some(state.geometry[4].clone()),
            rotation_enabled: true, // a text box or a shape of a document: both turn
            left: floating.then(|| state.geometry[2].clone()),
            top: floating.then(|| state.geometry[3].clone()),
            fill: (!is_line).then(|| state.fill.clone()),
            line: Some(state.line.clone()),
            line_width: Some(state.line_width.clone()),
            font_size: has_text.then(|| state.font_size.clone()),
            text_color: has_text.then(|| state.color.clone()),
            fill_transparency: (!is_line && !state.initial.fill_transparency.is_empty()).then(|| state.fill_transparency.clone()),
            line_transparency: (!state.initial.line_transparency.is_empty()).then(|| state.line_transparency.clone()),
            picture_transparency: None,
        };
        let dash_ui = state.dash_ui;
        let tab = state.effects.tab;
        let enabled = super::text_box_effects::enabled_flags(state);
        let mut lead: Vec<AnyElement> = Vec::new();
        if !is_line {
            lead.push(v_flex().gap_1().child(div().text_sm().child(crate::shell::i18n::text("docx.text-box-panel.shape-styles"))).child(h_flex().gap_1().flex_wrap().children(shape_style_swatches(self).into_iter().enumerate().map(|(i, (f, l, _))| {
                let hex = |c: Option<ibis_doc_model::Color>| c.map_or(0xffffff, |c| c.rgb.0);
                div().id(("shape-style", i)).w(px(26.)).h(px(20.)).rounded_sm().border_2().border_color(rgb(hex(l))).bg(rgb(hex(f))).cursor_pointer().on_click(cx.listener(move |this, _, window, cx| this.apply_shape_style(i, window, cx)))
            }))).into_any_element());
        }
        let mut after_place: Vec<AnyElement> = Vec::new();
        if floating {
            after_place.push(h_flex().flex_wrap().gap_1().children(WRAPS.iter().map(|&(id, label, wrap)| crate::shell::chrome::action_button(id).small().label(crate::shell::i18n::text(label)).on_click(cx.listener(move |this, _, _, cx| this.set_shape_wrap(wrap, cx))))).into_any_element());
        }
        let toggle = |id: &'static str, label: &'static str, on: bool, f: fn(&mut TextBoxState)| {
            crate::shell::chrome::checkbox_button(id,crate::shell::i18n::text(label),on,false,cx.listener(move |this, _, _, cx| {
                if let Some(state) = this.doc_state_mut().and_then(|s| s.text_box.as_mut()) {
                    f(state);
                }
                this.apply_text_box(cx);
            }))
        };
        let after_line: Vec<AnyElement> = is_line.then(|| crate::shell::chrome::checkbox_row("", [toggle("line-head", "docx.text-box-panel.arrow-start", head, |s| s.head = !s.head), toggle("line-tail", "docx.text-box-panel.arrow-end", tail_arrow, |s| s.tail = !s.tail)]).into_any_element()).into_iter().collect();
        let hooks = pane::ShapeFormatHooks {
            set_tab: |e, index| { if let Some(s) = e.doc_state_mut().and_then(|d| d.text_box.as_mut()) { s.effects.tab = index; } },
            dash_ui: |e| e.doc_state_mut().and_then(|d| d.text_box.as_mut()).map(|s| &mut s.dash_ui),
            apply: |e, _, cx| e.apply_text_box(cx),
        };
        let state = self.doc_state()?.text_box.as_ref()?;
        let spec = pane::ShapeFormatSpec {
            id: "docx",
            plain_title_key: "shape.effects.panel-title",
            tab,
            fields,
            hooks,
            dash: Some(dash_ui),
            effects: Some(pane::ShapeFormatEffects { editor: &state.effects, enabled, hooks: super::text_box_effects::hooks(), scroll: self.sidebar_scroll.clone() }),
            lead,
            after_place,
            after_line,
            tail: Vec::new(),
            picture: None,
        };
        Some(pane::shape_format_panel(spec, cx))
    }
}
