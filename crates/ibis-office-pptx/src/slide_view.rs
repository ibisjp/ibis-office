// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The slide being edited, as the mock's ① works it (`tasks/doc/design/
//! toolbar.html`): a press selects the shape under it (Shift adds or takes
//! it away), a drag from nothing draws a rubber band that selects the shapes
//! wholly inside it, a drag moves the selection, the handles of one selected
//! shape resize and turn it, and the text box, shape and line tools place
//! what they make and hand back to the select tool (Esc does too). The
//! geometry is `interaction.rs`; the edits are `editing.rs`.

use gpui_kit::component::scroll::{ScrollableElement as _, ScrollbarAxis};
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use crate::shell::palette::rgb;
use ibis_doc_model::{Command, EmuPoint, EmuRect, ResizeHandle, Shape, ShapeId, TextBody};

use super::editing::{self, Tool};
pub use crate::shell::shape_state::Drag;
pub use crate::shell::find::{FindNext, FindPrevious, OpenFind};
use super::interaction::{self, P};
use crate::render::shape_view::{place, polygon, shape_element_with_positions, slide_backdrop};
use crate::shell::editor::BaseEditor;
use crate::shell::icons::Material;
use crate::ext::*;

/// #392 H2: key capturing every input that can affect the edited slide's rendered backdrop, shapes,
/// or recorded text positions (`shape_edit.positions`, `link_text_positions`, `resources.drawn_texts`).
/// When unchanged across frames (e.g. 530 ms caret blinks), `EditedSlideBody` is replayed from GPUI's
/// view cache with zero shape cloning and zero `rich_text` layout/shaping.
#[derive(Clone, PartialEq)]
struct EditedSlideKey {
    change_serial: u64,
    slide_id: ibis_doc_model::SlideId,
    holding: bool,
    scale_bits: u32,
    display_scale_bits: u32,
    origin_bits: (u32, u32),
    scroll_offset_bits: (u32, u32),
    preload_gen: u64,
    /// The videos' frames (`Resources::live_generation`).
    live_gen: u64,
    allowed_pictures_len: Option<usize>,
    fonts_gen: u64,
    editing_shape: Option<ShapeId>,
    editing_cell: Option<(usize, usize)>,
    composing: Option<(usize, String, Vec<ImeClause>)>,
    chain_select_all: bool,
    color_mode: ibis_office_render::shape_view::ColorMode,
    layout_generation: usize,
    table_gridlines: bool,
    dark_page: bool,
    soft_proof: bool,
    theme_mode: gpui_kit::component::ThemeMode,
    theme_primary: [u32; 4],
    theme_border: [u32; 4],
    gridlines: bool,
    grid_spacing: (i64, i64),
    guides_enabled: bool,
    guides_hash: u64,
    view_only: bool,
    language: ibis_office_base::i18n::Language,
}

#[derive(Default)]
pub(crate) struct EditedSlideCache {
    key: Option<EditedSlideKey>,
    view: Option<Entity<EditedSlideBody>>,
}

pub(crate) struct EditedSlideBody {
    editor: WeakEntity<BaseEditor>,
    scale: f32,
    /// Decoded pictures drawn in this cached body: kept alive so `picture_cache` does not evict them
    /// while the cached display list is replayed across caret blinks (same contract as `ThumbnailFace::held`).
    held: Vec<std::sync::Arc<RenderImage>>,
}

impl Render for EditedSlideBody {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::shell::frame_stats::count("edited_slide");
        let _frame = crate::render::picture_cache::continue_draw();
        let Some(editor_entity) = self.editor.upgrade() else {
            return div().relative().size_full().into_any_element();
        };
        let scale = self.scale;
        let (body, held) = editor_entity.update(cx, |editor, cx| {
            let holding = editor.is_holding_previous_slide();
            let view_only = editor.is_view_only_window();
            let slide = editor.displayed_slide();
            let size = editor.presentation().size_of(slide);
            let positions = editor.pptx().map(|_| &editor.shape_edit.positions);
            let layout = slide.layout.and_then(|l| editor.presentation().layout(l));
            editor.link_text_positions.borrow_mut().clear();
            editor.resources.set_wrap(slide);
            let ((backdrop, shapes), held) = editor.resources.holding_pictures(|| {
                editor.resources.with_allowed_pictures(editor.allowed_slide_pictures(), || {
                    let shapes: Vec<AnyElement> = slide
                        .shown_shapes()
                        .map(|shape| {
                            let (frame, rotation) = if holding || editor.copying_shapes_now() { (shape.frame, shape.rotation) } else { editor.preview(shape) };
                            let editing = !holding && editor.editing_display_shape() == Some(shape.id);
                            let empty_text_box = !view_only && matches!(shape.kind, ibis_doc_model::ShapeKind::TextBox(_)) && shape.text_body().is_some_and(TextBody::is_empty) && !editing;
                            let (flip_h, flip_v) = if holding { (shape.flip_h, shape.flip_v) } else { editor.preview_flips(shape) };
                            let mut drawn = if rotation != shape.rotation || (flip_h, flip_v) != (shape.flip_h, shape.flip_v) { Shape { rotation, flip_h, flip_v, ..shape.clone() } } else { shape.clone() };
                            // What is being composed shows in the shape.
                            if !holding
                                && let Some(body) = editor.composing_body(shape.id)
                                && let Some(b) = drawn.text_body_mut()
                            {
                                *b = body;
                            } else if !holding
                                && editor.chain_select_all_active()
                                && editor.text_editing().is_some_and(|e| e.shape != shape.id)
                                && editor.text_editing().is_some_and(|e| slide.chain_of(e.shape).is_some_and(|c| c.position(shape.id).is_some()))
                                && let Some(b) = drawn.text_body_mut()
                            {
                                // Select All took the text of the whole chain: the boxes round the one edited show theirs selected.
                                let on_white = |c: f32| (255.0 * (1.0 - 0.25) + 255.0 * c * 0.25) as u8;
                                let rgba = gpui_kit::Rgba::from(cx.theme().primary);
                                let len = b.text().chars().count();
                                b.format_runs(0, len, &ibis_doc_model::CharacterFormat { highlight: Some(Some(ibis_doc_model::Rgb::from_rgb(on_white(rgba.r), on_white(rgba.g), on_white(rgba.b)))), ..Default::default() });
                            }
                            // An empty placeholder (プレースホルダー) shows its prompt
                            // (案内文字) in its own text style, here only: not in viewing
                            // mode (#481), the slide show, the thumbnails, printing or
                            // exports, and not while it is typed into.
                            let placeholder = (!view_only)
                                .then(|| {
                                    slide.placeholders.get(&shape.id).filter(|_| {
                                        !editing && drawn.text_body().is_none_or(TextBody::is_empty) && !matches!(shape.kind, ibis_doc_model::ShapeKind::Picture(_) | ibis_doc_model::ShapeKind::Table(_) | ibis_doc_model::ShapeKind::Chart(_))
                                    })
                                })
                                .flatten();
                            if let Some(prompt) = placeholder.and_then(|p| layout?.prompt_for(&p.placeholder))
                                && let Some(b) = drawn.text_body_mut()
                            {
                                use ibis_doc_model::PlaceholderPrompt as Prompt;
                                match prompt {
                                    // The file's own words are the document's text: not translated, not looked up (#453).
                                    Prompt::Own(words) => b.set_text(words),
                                    Prompt::Title => b.set_text(&crate::shell::i18n::text("pptx.misc.click-add-title")),
                                    Prompt::Subtitle => b.set_text(&crate::shell::i18n::text("pptx.misc.click-add-subtitle")),
                                    Prompt::Text => b.set_text(&crate::shell::i18n::text("pptx.misc.click-add-text")),
                                }
                            }
                            // A table cell being edited: its text with the caret's positions.
                            let cell = (!holding).then(|| editor.text_editing().filter(|e| e.shape == shape.id).and_then(|e| e.cell)).flatten();
                            if let ibis_doc_model::ShapeKind::Table(table) = &drawn.kind {
                                let mut table = (**table).clone();
                                if !holding
                                    && let Some(body) = editor.composing_body(shape.id)
                                    && let Some(c) = cell.and_then(|cell|table.rows.get_mut(cell.0).and_then(|r| r.cells.get_mut(cell.1)))
                                {
                                    c.text = body;
                                }
                                let mut recorded=std::collections::HashMap::new();
                                for(r,row)in table.rows.iter().enumerate(){for(c,entry)in row.cells.iter().enumerate(){
                                    if entry.text.paragraphs.iter().any(|p|p.runs.iter().any(|r|r.style.link.is_some())){
                                        let slot=positions.filter(|_|cell==Some((r,c))).cloned().unwrap_or_default();
                                        editor.link_text_positions.borrow_mut().insert((shape.id,Some((r,c))),slot.clone());recorded.insert((r,c),slot);
                                    }
                                }}
                                let local = EmuRect { x: 0, y: 0, ..frame };
                                return place(div(), frame, scale)
                                    .child(place(div(), local, scale).child(crate::render::table_view::table_element_recording(&table, local, scale, &editor.resources, cell.zip(positions),Some(&recorded))))
                                    .into_any_element();
                            }
                            // Where its letters are painted, for a click on it (GitHub issue #366, `shape_click`): the same slot as its links'.
                            let drawn_slot=(!editing && crate::shell::shape_click::has_letters(drawn.text_body())).then(||editor.resources.drawn_texts.slot(shape.id));
                            let linked_positions=drawn.text_body().filter(|b|b.paragraphs.iter().any(|p|p.runs.iter().any(|r|r.style.link.is_some()))).map(|_|{
                                let slot=positions.filter(|_|editing).cloned().or_else(||drawn_slot.clone()).unwrap_or_default();
                                editor.link_text_positions.borrow_mut().insert((shape.id,None),slot.clone());slot
                            });
                            let mut shape_div = place(div(), frame, scale)
                                .when(empty_text_box || placeholder.is_some(), |d| d.border_1().border_dashed().border_color(cx.theme().border))
                                .child(shape_element_with_positions(&drawn, EmuRect { x: 0, y: 0, ..frame }, scale, &editor.resources, None, positions.filter(|_| editing).or(linked_positions.as_ref()).or(drawn_slot.as_ref())));

                            if let Some(ph) = placeholder {
                                let w_px = frame.width as f32 * scale;
                                let h_px = frame.height as f32 * scale;
                                if w_px >= 40.0 && h_px >= 40.0 {
                                    if let Some(actions) = BaseEditor::placeholder_quick_actions(&ph.placeholder) {
                                        shape_div = shape_div.child(editor.render_placeholder_icons(actions, scale, cx));
                                    }
                                }
                            }

                            shape_div.into_any_element()
                        })
                        .collect();
                    (slide_backdrop(slide, scale, &editor.resources), shapes)
                })
            });
            let mut body_div = div().relative().size_full().child(backdrop);
            if !view_only && editor.is_pptx_gridlines_enabled() {
                body_div = body_div.child(editor.render_gridlines(size, scale));
            }
            if !view_only && editor.is_pptx_guides_enabled() {
                body_div = body_div.child(editor.render_guides(size, scale));
            }
            (body_div.children(shapes), held)
        });
        self.held = held;
        body.into_any_element()
    }
}

/// Key context of the slide while a presentation is edited: the arrow keys
/// move the selection (or turn slides when nothing is selected).
pub const CONTEXT: &str = "PresentationWorkspace";

/// Side of a resize handle, in pixels.
const HANDLE_SIZE: f32 = 6.0;
/// A press that moves less than this is a click, in pixels.
/// A click with the line tool draws a line this long, in EMU (2 in).
const CLICK_LINE: i64 = 1_828_800;
/// A click with the shape tool draws a shape this big, in EMU (1 in).
const CLICK_SHAPE: i64 = crate::shell::shape_items::CLICK_SHAPE_SIZE;

actions!(
    pptx,
    [
        GroupShapes,
        UngroupShapes,
        /// 最前面・前面へ・背面へ・最背面へ（⌥⇧⌘↑・⌥⌘↑・⌥⌘↓・⌥⇧⌘↓）.
        BringToFront,
        /// 上付き・下付き（⇧⌘+・⌘=）.
        ToggleSuperscript,
        ToggleSubscript,
        BringForward,
        SendBackward,
        SendToBack,
        DeleteForward,
        ClearFormatting,
        ToggleGridlines,
        ToggleGuides,
        ToggleSnapToGrid,
        ToggleSnapToShape,
        /// The next cell of the table whose cell is edited (Tab).
        NextTableCell,
        /// フォント サイズを大きく・小さく（⌘⇧> ・⌘⇧<）.
        IncreaseFontSize,
        DecreaseFontSize,
        /// 左揃え・中央揃え・右揃え・両端揃え（⌘L・⌘E・⌘R・⌘J）.
        AlignTextLeft,
        AlignTextCenter,
        AlignTextRight,
        AlignTextJustify,
        /// 書式のコピー・貼り付け（⌥⌘C・⌥⌘V）.
        CopyTextFormat,
        PasteTextFormat,
        /// The previous cell (Shift+Tab).
        PreviousTableCell,
        /// 高コントラスト表示の切り替え（⌥⌘H）.
        ToggleHighContrast,
    ]
);

use crate::shell::shape_gesture::{Gesture, ShapeDrag, moved};


#[ibis_office_macros::editor_ext(SlideView)]
impl BaseEditor {
    /// The selected shape whose frame band (`on_border`, where the cursor is a hand) holds `p` (slide units), on the one test the cursor, the press and the right-click share (K0015).
    /// Whether a shape drawn above `id` (later on the slide) covers `position` itself, without slop: a press there is that shape's, not the frame band of `id` beneath it (K0142 T10).
    fn covered_above(&self, id: ibis_doc_model::ShapeId, position: Point<Pixels>) -> bool {
        let Some(layout) = self.slide_layout() else { return false };
        let p = P::of(layout.to_emu(position));
        let shapes = &self.slide().shapes;
        shapes.iter().position(|s| s.id == id).is_some_and(|at| shapes[at + 1..].iter().any(|s| interaction::hits(s, p, 0.0)))
    }

    pub(crate) fn frame_band_shape_at(&self, selected: &[ibis_doc_model::ShapeId], p: (f32, f32), scale: f32) -> Option<ibis_doc_model::ShapeId> {
        self.slide().shapes.iter().rev().find(|s| selected.contains(&s.id)
            && crate::shell::selection_handles::on_border((s.frame.x as f32, s.frame.y as f32, s.frame.width as f32, s.frame.height as f32), s.rotation, p, crate::shell::selection_handles::BORDER_SLOP_PX / scale)).map(|s| s.id)
    }
    fn pptx_drag(&self) -> Option<&Drag> {
        self.shape_edit.drag.as_ref()
    }

    fn shift_held(&self) -> bool {
        self.shape_edit.shift
    }

    /// A shape's flips as drawn now (a line's end dragged past the other end turns it over, #478).
    pub(crate) fn preview_flips(&self, shape: &Shape) -> (bool, bool) {
        let (Some(Drag::Shape(drag)), Some(layout)) = (self.pptx_drag(), self.slide_layout()) else { return (shape.flip_h, shape.flip_v) };
        self.gesture_preview_flips(drag, shape, &|d| layout.to_emu_len(d), self.shift_held()).2
    }

    /// A shape as drawn now: its frame and rotation with a drag in progress.
    pub(crate) fn preview(&self, shape: &Shape) -> (EmuRect, i32) {
        let (Some(Drag::Shape(drag)), Some(layout)) = (self.pptx_drag(), self.slide_layout()) else { return (shape.frame, shape.rotation) };
        self.gesture_preview(drag, shape, &|d| layout.to_emu_len(d), self.shift_held())
    }

    pub(crate) fn render_slide_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::shell::frame_stats::count("slide_workspace");
        let entity = cx.entity();
        let theme = cx.theme();
        let layout = self.slide_layout();
        let content = self.workspace_content();
        let placing = self.pptx_tool() != Tool::Select;
        let bounce_scroll = self.workspace_scroll.clone();
        let (overscroll_x, overscroll_y) = (self.overscroll_x.clone(), self.overscroll_y.clone());

        div()
            .id("workspace")
            .key_context(CONTEXT)
            .track_focus(&self.focus_handle)
            .on_scroll_wheel(cx.listener(Self::on_workspace_scroll))
            .on_key_down(cx.listener(Self::on_slide_key))
            .capture_key_down(cx.listener(Self::on_text_key))
            // In a table, Tab and Shift+Tab go to the next and previous cell
            // (bound here: GPUI gives Tab to the focus order otherwise).
            .on_action(cx.listener(|this, _: &NextTableCell, window, cx| {
                if this.is_outline_editing() {
                    this.outline_indent(true, window, cx);
                } else if this.text_editing().is_some_and(|e| e.cell.is_some()) {
                    this.next_table_cell(true, window, cx);
                } else if this.focus_handle.is_focused(window) && this.text_editing().is_none() && this.select_next_shape(true, cx) {
                    // Tab with no text edited: the next shape (as PowerPoint).
                } else {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|this, _: &PreviousTableCell, window, cx| {
                if this.is_outline_editing() {
                    this.outline_indent(false, window, cx);
                } else if this.text_editing().is_some_and(|e| e.cell.is_some()) {
                    this.next_table_cell(false, window, cx);
                } else if this.focus_handle.is_focused(window) && this.text_editing().is_none() && this.select_next_shape(false, cx) {
                } else {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|this, _: &IncreaseFontSize, window, cx| {
                cx.stop_propagation();
                this.step_font_size_of_text(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &DecreaseFontSize, window, cx| {
                cx.stop_propagation();
                this.step_font_size_of_text(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &AlignTextLeft, window, cx| {
                cx.stop_propagation();
                this.format_paragraphs(window, cx, ibis_doc_model::ParagraphFormat { align: Some(ibis_doc_model::TextAlign::Left), ..Default::default() });
            }))
            .on_action(cx.listener(|this, _: &AlignTextCenter, window, cx| {
                cx.stop_propagation();
                this.format_paragraphs(window, cx, ibis_doc_model::ParagraphFormat { align: Some(ibis_doc_model::TextAlign::Center), ..Default::default() });
            }))
            .on_action(cx.listener(|this, _: &AlignTextRight, window, cx| {
                cx.stop_propagation();
                this.format_paragraphs(window, cx, ibis_doc_model::ParagraphFormat { align: Some(ibis_doc_model::TextAlign::Right), ..Default::default() });
            }))
            .on_action(cx.listener(|this, _: &AlignTextJustify, window, cx| {
                cx.stop_propagation();
                this.format_paragraphs(window, cx, ibis_doc_model::ParagraphFormat { align: Some(ibis_doc_model::TextAlign::Justify), ..Default::default() });
            }))
            .on_action(cx.listener(|this, _: &CopyTextFormat, window, cx| {
                cx.stop_propagation();
                this.copy_character_format(window, cx);
            }))
            .on_action(cx.listener(|this, _: &PasteTextFormat, window, cx| {
                cx.stop_propagation();
                this.paste_character_format(window, cx);
            }))
            .on_action(cx.listener(|this, _: &GroupShapes, _, cx| {
                cx.stop_propagation();
                this.group_selected(cx);
            }))
            .on_action(cx.listener(|this, _: &UngroupShapes, _, cx| {
                cx.stop_propagation();
                this.ungroup_selected(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSuperscript, window, cx| {
                // While text is edited: 上付き; else ⌘+ is the zoom's. The numeric keypad's + is always the zoom's (#470: Windows names it "ctrl-+" too).
                if this.text_editing().is_some() && !crate::shell::text_keys::numpad_plus_down() {
                    cx.stop_propagation();
                    this.toggle_baseline(30_000, window, cx);
                } else {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleSubscript, window, cx| {
                if this.text_editing().is_some() {
                    cx.stop_propagation();
                    this.toggle_baseline(-25_000, window, cx);
                } else {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|this, _: &BringToFront, _, cx| {
                cx.stop_propagation();
                if this.text_editing().is_none() {
                    this.order_selected(editing::Order::Front, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &BringForward, _, cx| {
                cx.stop_propagation();
                if this.text_editing().is_none() {
                    this.order_selected(editing::Order::Forward, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SendBackward, _, cx| {
                cx.stop_propagation();
                if this.text_editing().is_none() {
                    this.order_selected(editing::Order::Backward, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SendToBack, _, cx| {
                cx.stop_propagation();
                if this.text_editing().is_none() {
                    this.order_selected(editing::Order::Back, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenFind, window, cx| {
                cx.stop_propagation();
                this.open_pptx_find(window, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::shell::find::OpenReplace, window, cx| {
                cx.stop_propagation();
                this.open_pptx_find_as(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FindNext, window, cx| {
                cx.stop_propagation();
                this.pptx_find_shortcut(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FindPrevious, window, cx| {
                cx.stop_propagation();
                this.pptx_find_shortcut(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleGridlines, _, cx| {
                cx.stop_propagation();
                this.toggle_pptx_gridlines(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleGuides, _, cx| {
                cx.stop_propagation();
                this.toggle_pptx_guides(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSnapToGrid, _, cx| {
                cx.stop_propagation();
                this.toggle_pptx_snap_to_grid(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSnapToShape, _, cx| {
                cx.stop_propagation();
                this.toggle_pptx_snap_to_shape(cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleHighContrast, _, cx| {
                cx.stop_propagation();
                this.toggle_high_contrast(cx);
            }))
            .on_action(cx.listener(|this, _: &ClearFormatting, window, cx| {
                cx.stop_propagation();
                this.clear_formats(window, cx);
            }))
            .on_action(cx.listener(|this, _: &DeleteForward, _, cx| {
                cx.stop_propagation();
                if this.is_outline_editing() {
                    this.outline_delete(true, cx);
                } else if this.text_editing().is_some() {
                    this.delete_text(true, cx);
                } else {
                    this.delete_selected(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &crate::shell::actions::DeleteSelection, _, cx| {
                cx.stop_propagation();
                if this.is_outline_editing() {
                    this.outline_delete(false, cx);
                } else if this.text_editing().is_some() {
                    this.delete_text(false, cx);
                } else {
                    this.delete_selected(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &crate::shell::actions::CancelTool, window, cx| {
                cx.stop_propagation();
                // A drag in progress is dropped first, as the window's own Esc does (`pptx_cancel_tool_late`): the shape stays, the band lets the selection be.
                if this.cancel_pptx_drag(cx) || this.cancel_pointer_drag(cx) {
                    return;
                }
                if this.is_outline_editing() {
                    this.end_outline_edit(cx);
                } else if this.is_drawing_path() {
                    this.cancel_path_draw(cx);
                } else if this.is_editing_points() {
                    this.end_edit_points(cx);
                } else if this.text_editing().is_some() {
                    this.end_text_edit(window, cx);
                } else if this.pptx_tool() != Tool::Select {
                    this.set_pptx_tool(Tool::Select, window, cx);
                } else {
                    this.set_selection(Vec::new());
                }
                cx.notify();
            }))
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(theme.muted)
            .when(self.link_hover,|d|d.cursor_pointer()).when_some(self.pptx().and_then(|p| p.table_border_hover),|d,axis|d.cursor(axis.cursor())).on_mouse_move(cx.listener(|e,event:&MouseMoveEvent,_,cx|{e.update_link_hover(event,cx);e.update_clip_hover(event,cx);e.update_table_border_hover(event,cx)})).when(placing || self.shape_edit.link_mode.is_some(), |d| d.cursor(crate::shell::insert_band::insert_cursor()))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_slide_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_slide_right_down))
            // The pointer left the workspace: no clip has its control bar for the pointer.
            .on_hover(cx.listener(|e, hovered: &bool, _, cx| {
                if !*hovered && e.clear_clip_hover() {
                    cx.notify();
                }
            }))
            // The slide stretches past an end of the scroll and springs back, as `UIScrollView` does (K0065, `gpui-base`'s `ScrollBounce`, one for each axis).
            .child(
                crate::shell::editor::BaseEditor::body_bounce(
                    "workspace-bounce",
                    &bounce_scroll,
                    (&overscroll_x, &overscroll_y),
                    div()
                        .id("workspace-scroll")
                        .size_full()
                        .overflow_scroll()
                        .no_bounce()
                        .track_scroll(&bounce_scroll)
                        .when_some(layout.zip(content), |d, (layout, content)| {
                            let slide = self.render_edited_slide(layout.scale, content.slide_origin, window, cx);
                            d.child(div().relative().flex_none().w(content.size.width).h(content.size.height).child(slide))
                        }),
                ),
            )
            .children(self.render_loading(cx))
            .child(crate::shell::editor::wheel_zoom_listener(cx))
            .child(crate::shell::editor::bounds_observer(move |bounds, window, cx| {
                let changed = entity.update(cx, |this, cx| {
                    if this.workspace_bounds != Some(bounds) {
                        this.workspace_bounds = Some(bounds);
                        cx.notify();
                        true
                    } else {
                        false
                    }
                });
                if changed {
                    crate::shell::frame_stats::count("bounds_changed");
                    window.on_next_frame(move |window, _| window.refresh());
                }
            }))
            .child(drag_tracker(cx))
            .when(self.dialog_is_modal(), |d| d.child(crate::shell::dialog::viewport_shield()))
            .scrollbar(&self.workspace_scroll, ScrollbarAxis::Both)
    }

    /// The slide's comments' marks (コメント), here only: their author's
    /// initials, yellow (grey once resolved); a click shows the comments.
    fn render_comment_marks(&self, scale: f32, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let slide = self.slide();
        slide
            .comments
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let at = super::comments::mark_place(slide, c);
                div()
                    .id(("comment-mark", i))
                    .absolute()
                    .left(px(at.x as f32 * scale))
                    .top(px(at.y as f32 * scale))
                    .min_w(px(24.))
                    .h(px(24.))
                    .px(px(4.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(rgb(0x9aa0a6))
                    .bg(if c.resolved { rgb(0xe8eaed) } else { rgb(0xfde293) })
                    .text_size(px(11.))
                    .text_color(rgb(0x202124))
                    .cursor_pointer()
                    .child(if c.author.initials.is_empty() { "…".to_string() } else { c.author.initials.clone() })
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.open_slide_comments(window, cx);
                    }))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.open_comment_context_menu(i, event.position, window, cx);
                    }))
                    .into_any_element()
            })
            .collect()
    }

    fn edited_slide_key(&self, scale: f32, origin: Point<Pixels>, window: &Window, cx: &Context<Self>) -> EditedSlideKey {
        use std::hash::{Hash, Hasher};
        let holding = self.is_holding_previous_slide();
        let slide = self.displayed_slide();
        let scroll = self.workspace_scroll.offset();
        let theme = cx.theme();
        let hsla_bits = |c: Hsla| [c.h.to_bits(), c.s.to_bits(), c.l.to_bits(), c.a.to_bits()];
        let spacing = self.grid_spacing();
        let view_only = self.is_view_only_window();
        let guides_enabled = !view_only && self.is_pptx_guides_enabled();
        let guides_hash = if guides_enabled {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            let vp = window.viewport_size();
            f32::from(vp.width).to_bits().hash(&mut h);
            f32::from(vp.height).to_bits().hash(&mut h);
            for (i, g) in self.guide_list().iter().enumerate() {
                g.horizontal.hash(&mut h);
                self.guide_drawn_at(i, g).hash(&mut h);
                Self::guide_color(g).hash(&mut h);
            }
            for g in self.inherited_guides() {
                g.horizontal.hash(&mut h);
                g.emu().hash(&mut h);
                Self::guide_color(&g).hash(&mut h);
            }
            h.finish()
        } else {
            0
        };
        let composing = (!holding)
            .then(|| {
                self.text_editing().and_then(|e| {
                    e.marked.as_ref().map(|m| (e.caret, m.clone(), e.marked_clauses.clone()))
                })
            })
            .flatten();
        EditedSlideKey {
            change_serial: self.document.change_serial(),
            slide_id: slide.id,
            holding,
            scale_bits: scale.to_bits(),
            display_scale_bits: window.scale_factor().to_bits(),
            origin_bits: (f32::from(origin.x).to_bits(), f32::from(origin.y).to_bits()),
            scroll_offset_bits: (f32::from(scroll.x).to_bits(), f32::from(scroll.y).to_bits()),
            preload_gen: self.resources.preload.generation(),
            live_gen: self.resources.live_generation(),
            allowed_pictures_len: self.allowed_slide_pictures().map(|s| s.len()),
            fonts_gen: ibis_office_render::shape_view::fonts_generation(),
            editing_shape: (!holding).then(|| self.editing_display_shape()).flatten(),
            editing_cell: (!holding).then(|| self.text_editing().and_then(|e| e.cell)).flatten(),
            composing,
            chain_select_all: !holding && self.chain_select_all_active(),
            color_mode: self.resources.color_mode,
            layout_generation: self.resources.layout_generation,
            table_gridlines: self.resources.table_gridlines,
            dark_page: self.resources.dark_page,
            soft_proof: self.soft_proof(),
            theme_mode: theme.mode,
            theme_primary: hsla_bits(theme.primary),
            theme_border: hsla_bits(theme.border),
            gridlines: !view_only && self.is_pptx_gridlines_enabled(),
            grid_spacing: (spacing.width, spacing.height),
            guides_enabled,
            guides_hash,
            view_only,
            language: crate::shell::i18n::language(),
        }
    }

    fn render_edited_slide(&self, scale: f32, origin: Point<Pixels>, window: &Window, cx: &mut Context<Self>) -> Div {
        self.note_slide_scale(scale);
        let holding = self.is_holding_previous_slide();
        let slide = self.displayed_slide();
        let size = self.presentation().size_of(slide);
        let dragging = self.pptx_drag().is_some();
        let key = self.edited_slide_key(scale, origin, window, cx);
        let body_view: Entity<EditedSlideBody> = if let Some(state) = self.pptx() {
            let mut cache = state.edited_slide_cache.borrow_mut();
            if !dragging && cache.key.as_ref() == Some(&key)
                && let Some(existing) = cache.view.clone()
            {
                existing
            } else {
                let editor = cx.entity().downgrade();
                let view = cx.new(|_| EditedSlideBody { editor, scale, held: Vec::new() });
                cache.key = (!dragging).then_some(key);
                cache.view = Some(view.clone());
                view
            }
        } else {
            let editor = cx.entity().downgrade();
            cx.new(|_| EditedSlideBody { editor, scale, held: Vec::new() })
        };
        let slide_div = div()
            .absolute()
            .left(origin.x)
            .top(origin.y)
            .w(px(size.width as f32 * scale))
            .h(px(size.height as f32 * scale))
            .shadow_md()
            .when(self.is_high_contrast(), |d| d.border_2().border_color(rgb(0x000000)))
            .child(body_view.cached(StyleRefinement::default().size_full()));
        if holding {
            return slide_div;
        }
        slide_div
            .children(self.render_comment_marks(scale, cx))
            .child(self.render_selection_overlay(scale, cx))
            .children(self.render_guide_label(cx))
            .children(self.render_clip_bars(cx))
    }

    fn render_gridlines(&self, size: ibis_doc_model::EmuSize, scale: f32) -> impl IntoElement {
        let w = size.width as f32 * scale;
        let h = size.height as f32 * scale;
        let spacing = self.grid_spacing();
        // Lines closer than 4 px would be a grey wash: every n-th line is drawn then.
        let thin = |emu: i64| { let one = (emu.max(1) as f32 * scale).max(0.01); one * (4.0 / one).ceil().max(1.0) };
        let (step_x, step_y) = (thin(spacing.width), thin(spacing.height));
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let color = hsla(0.0, 0.0, 0.5, 0.18);
                let mut x = step_x;
                while x < w {
                    let p1 = bounds.origin + point(px(x), px(0.));
                    let p2 = bounds.origin + point(px(x), px(h));
                    if let Some(path) = polygon(&[p1, p2], Some(px(0.8)), false) {
                        window.paint_path(path, color);
                    }
                    x += step_x;
                }
                let mut y = step_y;
                while y < h {
                    let p1 = bounds.origin + point(px(0.), px(y));
                    let p2 = bounds.origin + point(px(w), px(y));
                    if let Some(path) = polygon(&[p1, p2], Some(px(0.8)), false) {
                        window.paint_path(path, color);
                    }
                    y += step_y;
                }
            },
        )
        .absolute()
        .size_full()
    }

    fn render_guides(&self, size: ibis_doc_model::EmuSize, scale: f32) -> impl IntoElement {
        let _ = size;
        // Each guide: its line, where it is drawn (a guide dragged off the slide is not). The guides the page
        // shows from its layout and master come with them (not draggable, so not asked where they are drawn).
        let mut lines: Vec<(bool, f32, u32)> = self
            .guide_list()
            .iter()
            .enumerate()
            .filter_map(|(i, g)| self.guide_drawn_at(i, g).map(|at| (g.horizontal, at as f32 * scale, Self::guide_color(g))))
            .collect();
        lines.extend(self.inherited_guides().iter().map(|g| (g.horizontal, g.emu() as f32 * scale, Self::guide_color(g))));
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                // Dotted, and running out past the slide to the edges of the window (the workspace clips them).
                const DASH: f32 = 3.0;
                const GAP: f32 = 3.0;
                let view = window.viewport_size();
                let (ox, oy) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
                for (horizontal, at, color) in &lines {
                    let (from, to) = if *horizontal { (-ox, f32::from(view.width) - ox) } else { (-oy, f32::from(view.height) - oy) };
                    let mut t = (from / (DASH + GAP)).floor() * (DASH + GAP);
                    while t < to {
                        let end = t + DASH;
                        let (p1, p2) = if *horizontal {
                            (bounds.origin + point(px(t), px(*at)), bounds.origin + point(px(end), px(*at)))
                        } else {
                            (bounds.origin + point(px(*at), px(t)), bounds.origin + point(px(*at), px(end)))
                        };
                        if let Some(path) = polygon(&[p1, p2], Some(px(1.0)), false) {
                            window.paint_path(path, crate::shell::palette::doc(*color));
                        }
                        t += DASH + GAP;
                    }
                }
            },
        )
        .absolute()
        .size_full()
    }

    /// The number beside the pointer while a guide is dragged (its distance from the middle of the slide): a small box
    /// at the pointer's lower left, the arrow of the side before or after the number (above or below it for a horizontal guide).
    fn render_guide_label(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let (text, icon) = self.guide_drag_label()?;
        let (Some(Drag::Guide { current, index, .. }), Some(layout)) = (self.pptx_drag(), self.slide_layout()) else { return None };
        let horizontal = self.guide_list().get(*index)?.horizontal;
        let theme = cx.theme();
        let at = *current - layout.origin;
        let slide_w = self.presentation().size_of(self.slide()).width as f32 * layout.scale;
        // (No up-pointing triangle among the icons: the down one turned over.)
        let arrow = |name: &'static str| {
            let up = name == "arrow_drop_up";
            let icon = gpui_kit::component::Icon::new(crate::shell::icons::Material(if up { "arrow_drop_down" } else { name })).size(px(12.));
            if up { icon.rotate(percentage(0.5)) } else { icon }
        };
        let before = matches!(icon, "arrow_left" | "arrow_drop_up");
        let mut label = h_flex().when(horizontal, |d| d.flex_col())
            .id("guide-drag-label")
            .absolute()
            .right(px(slide_w) - at.x + px(14.))
            .top(at.y + px(14.))
            .gap_0p5()
            .px_1()
            .py_0p5()
            .items_center()
            .rounded(px(3.))
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_size(px(12.));
        if before {
            label = label.child(arrow(icon)).child(text);
        } else {
            label = label.child(text).child(arrow(icon));
        }
        Some(label.into_any_element())
    }

    fn placeholder_quick_actions(ph: &ibis_doc_model::PlaceholderRef) -> Option<&'static [&'static str]> {
        let kind = ph.kind.as_deref().unwrap_or("");
        let norm = ph.normalized();
        if matches!(kind, "title" | "ctrTitle" | "subTitle" | "dt" | "ftr" | "sldNum") {
            return None;
        }
        match kind {
            "tbl" => Some(&["table"]),
            "chart" => Some(&["chart"]),
            "pic" => Some(&["pic"]),
            "media" => Some(&["media"]),
            _ if norm == "body" => Some(&["table", "chart", "pic", "media"]),
            _ => None,
        }
    }

    fn render_placeholder_icons(&self, actions: &[&'static str], _scale: f32, cx: &mut Context<Self>) -> impl IntoElement {
        // The buttons are the toolbar's size (not scaled with the slide).
        let mut row = h_flex().items_center().justify_center().gap(px(8.));
        let btn_size = crate::shell::chrome::button_height();
        let icon_size = crate::shell::chrome::toolbar_icon_size();

        for &action in actions {
            let (id_name, icon_name, tooltip_text) = match action {
                "table" => ("btn-ph-table", "table_chart", "_pptx.insert-table"),
                "chart" => ("btn-ph-chart", "bar_chart", "_pptx.insert-chart"),
                "pic" => ("btn-ph-picture", "image", "_pptx.insert-picture"),
                "media" => ("btn-ph-media", "movie", "_pptx.insert-video"),
                _ => continue,
            };

            let mut btn = div()
                .id(id_name)
                .w(px(btn_size))
                .h(px(btn_size))
                .rounded(px(4.))
                .border_1()
                .border_color(rgb(0xd0d5dd))
                .bg(rgb(0xf8f9fa))
                .hover(|h| h.bg(rgb(0xe8eaed)).border_color(rgb(0x9aa0a6)))
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(Material(icon_name)).size(px(icon_size)).text_color(rgb(0x5f6368)))
                .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(crate::shell::i18n::text(tooltip_text)).build(window, cx));

            btn = match action {
                "table" => btn.on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.insert_slide_table(2, 5, window, cx);
                })),
                "chart" => btn.on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.insert_slide_chart(window, cx);
                })),
                "pic" => btn.on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.pick_picture(window, cx);
                })),
                "media" => btn.on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.pick_clip(false, window, cx);
                })),
                _ => btn,
            };

            row = row.child(btn);
        }

        div()
            .absolute()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(row)
    }

    pub(crate) fn active_alignment_guides(&self) -> Vec<interaction::AlignmentGuide> {
        let (Some(drag), Some(layout)) = (self.pptx_drag(), self.slide_layout()) else { return Vec::new() };
        if !self.is_pptx_snap_to_shape_enabled() || self.is_pptx_snap_to_grid_enabled() || !self.is_pptx_smart_guides_enabled() {
            return Vec::new();
        }
        let emu = |d: Pixels| layout.to_emu_len(d);
        match drag {
            Drag::Shape(ShapeDrag { gesture: Gesture::Move { origins }, start, current, .. }) if moved(*start, *current) => {
                let slide = self.slide();
                let (mut dx, mut dy) = (emu(current.x - start.x), emu(current.y - start.y));
                if self.shift_held() {
                    if dx.abs() > dy.abs() { dy = 0 } else { dx = 0 }
                }
                let Some((_, first_frame)) = origins.first() else { return Vec::new() };
                let rect = first_frame.translated(dx, dy);
                let others: Vec<EmuRect> = slide.shapes.iter().filter(|s| !origins.iter().any(|(o, _)| *o == s.id)).map(|s| s.frame).collect();
                let size = self.presentation().size_of(slide);
                let slop = emu(px(8.0));
                let (_, _, guides) = interaction::snap_to_shapes(rect, &others, size.width, size.height, slop);
                guides
            }
            _ => Vec::new(),
        }
    }

    /// The outlines of the selected shapes, the handles of a single one,
    /// the rubber band and the outline of what is being placed.
    fn render_selection_overlay(&self, scale: f32, cx: &mut Context<Self>) -> Div {
        // トリミング on the slide (`shell/crop_mode.rs`) takes the place of the selection.
        if let Some(crop) = self.render_crop_mode(scale, cx) {
            return crop;
        }
        let theme = cx.theme();
        let (primary, background) = (theme.primary, theme.background);
        let slide = self.slide();
        let selected = self.selected_shapes();
        let editing = self.text_editing().map(|e| e.shape);
        if editing.is_some() {
            crate::shell::frame_stats::count("editing_overlay");
        }
        // Outlines as drawn (rotated), in slide pixels.
        let mut outlines: Vec<(Vec<Point<Pixels>>, bool)> = Vec::new();
        // A group whose shapes are all selected is one box (K0142, `group_box`): its frame, its handles, the band that moves it; its shapes have none of their own.
        let groups: Vec<crate::shell::group_box::GroupBox> = crate::shell::group_box::slide_groups(slide, &selected.iter().map(|s| s.id).collect::<Vec<_>>())
            .into_iter()
            .filter_map(|g| crate::shell::group_box::box_of(g.leaves.iter().filter_map(|id| slide.shape(*id)).map(|s| self.preview(s).0)).map(|frame| crate::shell::group_box::GroupBox { frame, ..g }))
            .collect();
        let grouped = |id: ShapeId| groups.iter().any(|g| g.leaves.contains(&id));
        for g in &groups {
            let pts = interaction::corners(g.frame, 0).map(|p| point(px(p.x as f32 * scale), px(p.y as f32 * scale)));
            outlines.push((pts.to_vec(), false));
        }
        for shape in selected.iter().filter(|s| !grouped(s.id)) {
            let (frame, rotation) = self.preview(shape);
            let pts = interaction::corners(frame, rotation).map(|p| point(px(p.x as f32 * scale), px(p.y as f32 * scale)));
            outlines.push((pts.to_vec(), editing == Some(shape.id)));
        }
        let mut dashed: Vec<Vec<Point<Pixels>>> = Vec::new();
        // The caret is in a box of a linked chain: the other boxes of the chain have a dashed blue frame (the box with the caret has the solid one).
        let chain_dashed: Vec<Vec<Point<Pixels>>> = self
            .chain_frame_styles()
            .into_iter()
            .filter(|(_, solid)| !*solid)
            .filter_map(|(id, _)| slide.shape(id))
            .map(|shape| {
                let (frame, rotation) = self.preview(shape);
                interaction::corners(frame, rotation).map(|p| point(px(p.x as f32 * scale), px(p.y as f32 * scale))).to_vec()
            })
            .collect();
        // 頂点の編集: the outline (the vertex dragged where the pointer is) in place of the frame.
        let editing_points = self.is_editing_points();
        if editing_points {
            outlines.clear();
            let dragged = match (self.pptx_drag(), self.slide_layout()) {
                (Some(Drag::Vertex { part, index, handle, start, current }), Some(layout)) if moved(*start, *current) => {
                    let to = layout.to_emu(*current);
                    Some((*part, *index, *handle, (to.x as f64, to.y as f64)))
                }
                _ => None,
            };
            let nodes = self.edit_point_nodes_dragged(dragged);
            for polygon in ibis_doc_model::shape_merge::nodes_polylines(&nodes) {
                let pts: Vec<Point<Pixels>> = polygon.iter().map(|v| point(px(v.0 as f32 * scale), px(v.1 as f32 * scale))).collect();
                outlines.push((pts, false));
            }
            // The handles of the vertex selected, with a line to each.
            if let Some((l, i)) = self.edit_point_selected()
                && let Some(n) = nodes.get(l).and_then(|f| f.get(i))
            {
                for h in [n.cin, n.cout].into_iter().flatten() {
                    let line = [n.p, h].map(|v| point(px(v.0 as f32 * scale), px(v.1 as f32 * scale)));
                    outlines.push((line.to_vec(), false));
                }
            }
        }
        // カスタム軌跡: the lines between the points clicked, from the shape's middle.
        if let Some(from) = self.path_draw_start() {
            let pts: Vec<Point<Pixels>> = std::iter::once(from).chain(self.path_draw_points()).map(|v| point(px(v.0 as f32 * scale), px(v.1 as f32 * scale))).collect();
            if pts.len() >= 2 {
                dashed.push(pts);
            }
        }
        if let (Some(drag), Some(layout)) = (self.pptx_drag(), self.slide_layout()) {
            let (start, current) = drag.start_current();
            let to = |q: Point<Pixels>| layout.to_emu(q);
            let rect_pts = |r: EmuRect| {
                vec![
                    point(px(r.x as f32 * scale), px(r.y as f32 * scale)),
                    point(px(r.right() as f32 * scale), px(r.y as f32 * scale)),
                    point(px(r.right() as f32 * scale), px(r.bottom() as f32 * scale)),
                    point(px(r.x as f32 * scale), px(r.bottom() as f32 * scale)),
                ]
            };
            match drag {
                Drag::Band { .. } if moved(start, current) => dashed.push(rect_pts(EmuRect::from_corners(to(start), to(current)))),
                // Where the table's border goes.
                Drag::TableBorder { shape, column, row, .. } => {
                    if let (Some(sh), Some(line)) = (slide.shape(*shape), self.table_border_drag(*shape, *column, *row, start, current)) {
                        let f = sh.frame;
                        let at = line.current as i64;
                        let pts = if column.is_some() { [(at, f.y), (at, f.bottom())] } else { [(f.x, at), (f.right(), at)] };
                        dashed.push(pts.iter().map(|&(x, y)| point(px(x as f32 * scale), px(y as f32 * scale))).collect());
                    }
                }
                Drag::Place { tool: Tool::Line { kind, .. }, start, current, points } => {
                    let (mut a, mut b) = (to(*start), to(*current));
                    if self.is_pptx_snap_to_grid_enabled() {
                        a = self.grid_snap_point(a);
                        b = self.grid_snap_point(b);
                    }
                    match kind {
                        editing::LineKind::Freehand => {
                            if points.len() >= 2 {
                                let pts: Vec<Point<Pixels>> = points.iter().map(|&p| {
                                    let emu = to(p);
                                    point(px(emu.x as f32 * scale), px(emu.y as f32 * scale))
                                }).collect();
                                dashed.push(pts);
                            }
                        }
                        editing::LineKind::Straight => {
                            dashed.push(vec![point(px(a.x as f32 * scale), px(a.y as f32 * scale)), point(px(b.x as f32 * scale), px(b.y as f32 * scale))]);
                        }
                        editing::LineKind::Bent => {
                            let mid_x = (a.x + b.x) / 2;
                            dashed.push(vec![
                                point(px(a.x as f32 * scale), px(a.y as f32 * scale)),
                                point(px(mid_x as f32 * scale), px(a.y as f32 * scale)),
                                point(px(mid_x as f32 * scale), px(b.y as f32 * scale)),
                                point(px(b.x as f32 * scale), px(b.y as f32 * scale)),
                            ]);
                        }
                        editing::LineKind::Curved => {
                            let mut pts = Vec::with_capacity(17);
                            let mid_x = (a.x + b.x) as f64 / 2.0;
                            let p0 = (a.x as f64, a.y as f64);
                            let p1 = (mid_x, a.y as f64);
                            let p2 = (mid_x, b.y as f64);
                            let p3 = (b.x as f64, b.y as f64);
                            for i in 0..=16 {
                                let t = i as f64 / 16.0;
                                let mt = 1.0 - t;
                                let x = mt * mt * mt * p0.0 + 3.0 * mt * mt * t * p1.0 + 3.0 * mt * t * t * p2.0 + t * t * t * p3.0;
                                let y = mt * mt * mt * p0.1 + 3.0 * mt * mt * t * p1.1 + 3.0 * mt * t * t * p2.1 + t * t * t * p3.1;
                                pts.push(point(px(x as f32 * scale), px(y as f32 * scale)));
                            }
                            dashed.push(pts);
                        }
                    }
                }
                Drag::Place { .. } if moved(start, current) => {
                    let (mut a, mut b) = (to(start), to(current));
                    if self.is_pptx_snap_to_grid_enabled() {
                        a = self.grid_snap_point(a);
                        b = self.grid_snap_point(b);
                    }
                    dashed.push(rect_pts(interaction::drawn_frame(a, b, self.shift_held())));
                }
                _ => {}
            }
        }
        let band_color = primary;
        let alignment_guides = self.active_alignment_guides();
        let paths = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let at = |p: &Point<Pixels>| bounds.origin + *p;
                for (pts, edit) in &outlines {
                    let pts: Vec<Point<Pixels>> = pts.iter().map(at).collect();
                    // Solid while the shape is only selected, dashed while its text is edited (the same on the three screens).
                    crate::shell::selection_handles::stroke_polygon(window, &pts, crate::shell::selection_handles::frame_blue(), *edit);
                }
                for pts in &chain_dashed {
                    for i in 0..pts.len() {
                        let (a, b) = (at(&pts[i]), at(&pts[(i + 1) % pts.len()]));
                        crate::ibis_text::paint_dashed_line(window, point(px(0.0), px(0.0)), (f32::from(a.x), f32::from(a.y)), (f32::from(b.x), f32::from(b.y)), primary);
                    }
                }
                for pts in &dashed {
                    let pts: Vec<Point<Pixels>> = pts.iter().map(at).collect();
                    // The box of an insert drag (and the selection band): the one look of the three screens (`shell::insert_band`).
                    crate::shell::insert_band::paint_band(window, &pts, band_color);
                }
                for guide in &alignment_guides {
                    let path = match guide {
                        interaction::AlignmentGuide::Vertical { x, y1, y2 } => {
                            let p1 = bounds.origin + point(px(*x as f32 * scale), px(*y1 as f32 * scale));
                            let p2 = bounds.origin + point(px(*x as f32 * scale), px(*y2 as f32 * scale));
                            polygon(&[p1, p2], Some(px(1.5)), false)
                        }
                        interaction::AlignmentGuide::Horizontal { y, x1, x2 } => {
                            let p1 = bounds.origin + point(px(*x1 as f32 * scale), px(*y as f32 * scale));
                            let p2 = bounds.origin + point(px(*x2 as f32 * scale), px(*y as f32 * scale));
                            polygon(&[p1, p2], Some(px(1.5)), false)
                        }
                    };
                    if let Some(path) = path {
                        window.paint_path(path, crate::shell::palette::doc(0xe05638));
                    }
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        // Handles: one selected shape, not while its text is edited or it is
        // part of another.
        let mut handles: Vec<AnyElement> = Vec::new();
        if editing_points {
            let selected_vertex = self.edit_point_selected();
            let dragged = match (self.pptx_drag(), self.slide_layout()) {
                (Some(Drag::Vertex { part, index, handle, start, current }), Some(layout)) if moved(*start, *current) => {
                    let to = layout.to_emu(*current);
                    Some((*part, *index, *handle, (to.x as f64, to.y as f64)))
                }
                _ => None,
            };
            let nodes = self.edit_point_nodes_dragged(dragged);
            for (l, figure) in nodes.iter().enumerate() {
                for (i, n) in figure.iter().enumerate() {
                    let v = n.p;
                    let chosen = selected_vertex == Some((l, i));
                    handles.push(
                        div()
                            .absolute()
                            .left(px(v.0 as f32 * scale - HANDLE_SIZE / 2.0))
                            .top(px(v.1 as f32 * scale - HANDLE_SIZE / 2.0))
                            .size(px(HANDLE_SIZE))
                            .border_1()
                            .border_color(primary)
                            .bg(if chosen { primary } else { background })
                            .into_any_element(),
                    );
                }
            }
            // The curve's handles of the vertex selected: round.
            for (_, h) in self.edit_point_handles(dragged) {
                handles.push(
                    div()
                        .absolute()
                        .left(px(h.0 as f32 * scale - HANDLE_SIZE / 2.0))
                        .top(px(h.1 as f32 * scale - HANDLE_SIZE / 2.0))
                        .size(px(HANDLE_SIZE))
                        .rounded_full()
                        .border_1()
                        .border_color(primary)
                        .bg(background)
                        .into_any_element(),
                );
            }
        } else {
          // The frames of the shapes not selected take the move cursor, and a press there selects the shape and moves it (K0142 T10).
          for (id, f, rotation, outline) in self.unselected_frames() {
            let bounds = Bounds::new(point(px(f.x as f32 * scale), px(f.y as f32 * scale)), size(px(f.width as f32 * scale), px(f.height as f32 * scale)));
            handles.push(crate::shell::selection_handles::border_region(format!("pptx-hover-frame-{}", id.0), bounds, rotation, outline, cx.listener(move |e, event: &MouseDownEvent, w, cx| {
                // Where a shape drawn above covers the press (a table over a placeholder's edge), the press is that shape's, as it is in PowerPoint: it goes on as it came, its
                // clicks counted (two clicks in a table's cell edit the cell).
                if e.covered_above(id, event.position) {
                    return e.on_slide_down(event, w, cx);
                }
                e.end_text_edit(w, cx);
                // A handle of what is selected over this frame keeps its press (the frames take presses before the handles, K0142 T17b).
                if !e.selected_handle_at(event.position) {
                    e.set_selection(vec![id]);
                }
                let mut event = event.clone();
                event.click_count = 1;
                e.on_slide_down(&event, w, cx);
            })).into_any_element());
            // PowerPoint shows the I beam over a shape not selected where one click edits its text (T26, K0142 T27 P01 P02, #366 T24).
            if let Some(s) = self.slide().shapes.iter().find(|s| s.id == id && s.text_body().is_some()) {
                let edits_at = crate::shell::shape_click::body_edits_predicate(s, slide.placeholders.contains_key(&id), self.resources.drawn_texts.clone());
                handles.push(crate::shell::selection_handles::text_region_where(format!("pptx-hover-text-{}", id.0), bounds, rotation, edits_at).into_any_element());
            }
          }
          for g in &groups {
            let f = g.frame;
            let key = g.leaves.first().map_or(0, |id| id.0);
            handles.push(crate::shell::selection_handles::selected_region(format!("pptx-group-frame-{key}"),Bounds::new(point(px(f.x as f32*scale),px(f.y as f32*scale)),size(px(f.width as f32*scale),px(f.height as f32*scale))),0,crate::shell::selection_handles::Outline::Rect,true,cx.listener(|e,event:&MouseDownEvent,w,cx|{e.end_text_edit(w,cx);let mut event=event.clone();event.click_count=1;e.on_slide_down(&event,w,cx);}),None::<fn(&MouseDownEvent,&mut Window,&mut App)>).into_any_element());
            let points=ResizeHandle::ALL.into_iter().map(|handle|{let p=interaction::handle_point(f,0,handle);(handle,point(px(p.x as f32*scale),px(p.y as f32*scale)))});
            let turns=crate::shell::group_box::turns(slide,g);
            let rotate=turns.then(||{let p=interaction::rotation_handle_point(f,0,interaction::ROTATE_HANDLE_PX as f64/scale as f64);point(px(p.x as f32*scale),px(p.y as f32*scale))});
            handles.extend(crate::shell::selection_handles::shape_handles(format!("pptx-group-handles-{key}").into(),points,rotate,crate::shell::selection_handles::Options{rotation:turns,angle:0},false).into_iter().map(|(_,element)|element.on_mouse_down(MouseButton::Left,cx.listener(|e,event:&MouseDownEvent,w,cx|{cx.stop_propagation();e.end_text_edit(w,cx);let mut event=event.clone();event.click_count=1;e.on_slide_down(&event,w,cx);})).into_any_element()));
          }
          for shape in selected.iter().filter(|s| !grouped(s.id)) {
            let (frame, rotation) = self.preview(shape);
            if editing == Some(shape.id) {
                handles.push(crate::shell::selection_handles::text_region(format!("pptx-text-{}",shape.id.0),Bounds::new(point(px(frame.x as f32*scale),px(frame.y as f32*scale)),size(px(frame.width as f32*scale),px(frame.height as f32*scale))),rotation).into_any_element());
            }
            let edits_at = (editing != Some(shape.id)).then(|| crate::shell::shape_click::body_edits_predicate(shape, slide.placeholders.contains_key(&shape.id), self.resources.drawn_texts.clone()));
            handles.push(crate::shell::selection_handles::selected_shape_region(format!("pptx-frame-{}",shape.id.0),Bounds::new(point(px(frame.x as f32*scale),px(frame.y as f32*scale)),size(px(frame.width as f32*scale),px(frame.height as f32*scale))),rotation,crate::shell::selection_handles::Outline::of(shape),editing!=Some(shape.id),edits_at,cx.listener(|e,event:&MouseDownEvent,w,cx|{if let Some(edit)=e.text_editing_mut(){edit.is_new=false;}e.end_text_edit(w,cx);let mut event=event.clone();event.click_count=1;e.on_slide_down(&event,w,cx);}),None::<fn(&MouseDownEvent,&mut Window,&mut App)>).into_any_element());
            if !slide.is_attached(shape.id) {
                let is_line = matches!(shape.kind, ibis_doc_model::ShapeKind::Line(_))
                    || matches!(shape.kind, ibis_doc_model::ShapeKind::Auto(ref a) if editing::is_connector_geometry(&a.geometry));
                let points=ResizeHandle::ALL.into_iter().filter(|h|!is_line||line_end_handle(shape,*h)).map(|handle|{let p=interaction::handle_point(frame,rotation,handle);(handle,point(px(p.x as f32*scale),px(p.y as f32*scale)))});
                let rotate=crate::shell::shape_items::can_turn(&shape.kind).then(||{let p=interaction::rotation_handle_point(frame,rotation,interaction::ROTATE_HANDLE_PX as f64/scale as f64);point(px(p.x as f32*scale),px(p.y as f32*scale))});
                handles.extend(crate::shell::selection_handles::shape_handles(format!("pptx-selection-handles-{}",shape.id.0).into(),points,rotate,crate::shell::selection_handles::Options{rotation:true,angle:rotation},editing==Some(shape.id)).into_iter().map(|(_,element)|element.into_any_element()));
            }
        }
        }
        // The caret (blinking is left out) and the selected text, painted
        // after the text so that they are where it was just painted.
        let mut selected = primary;
        selected.a = 0.25;
        let caret_color = self.text_caret_color();
        let marks = self.caret_marks();
        // #392 H3: only compute the expensive fallback `caret_geometry(scale)` when `marks` has no
        // painted polygons yet (e.g. the very first frame entering edit mode); on subsequent frames
        // and caret blinks `marks.polygons(false)` is already `Some`, so skip `caret_geometry`.
        let fallback = if marks.as_ref().and_then(|m| m.polygons(false)).is_none() {
            self.caret_geometry(scale).map(|g| {
                let shows_caret = self.text_editing().is_some_and(|e| e.anchor == e.caret || e.marked.is_some());
                (shows_caret.then_some(g.caret), g.selection)
            })
        } else {
            None
        };
        let pending = self.pptx().is_some_and(|_| self.shape_edit.pending_click.is_some());
        // The words the spell checker does not know: a red wavy line under them (while the text is edited).
        let misspelled = self.misspelled_ranges();
        let entity = cx.entity();
        let text_marks = (marks.is_some() || fallback.is_some()).then(|| {
            canvas(
                |_, _, _| {},
                move |bounds, _, window, cx| {
                    if pending {
                        let entity = entity.clone();
                        cx.defer(move |cx| entity.update(cx, |this, cx| this.place_caret_at_pending_click(cx)));
                    }
                    let corners = |b: Bounds<Pixels>| {
                        let (x, y, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
                        [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
                    };
                    let (caret, selection) = match marks.as_ref().and_then(|m| m.polygons(false)) {
                        Some(r) => r,
                        None => {
                            let Some((caret, selection)) = fallback.clone() else { return };
                            let shift = |b: Bounds<Pixels>| corners(Bounds::new(bounds.origin + b.origin, b.size));
                            (caret.map(shift), selection.into_iter().map(shift).collect())
                        }
                    };
                    // Turned with the text when it is turned.
                    let show_caret = entity.read(cx).is_caret_blink_visible(window);
                    let mut paint = |q: [(f32, f32); 4], color: Hsla| {
                        let points: Vec<Point<Pixels>> = q.iter().map(|&(x, y)| point(px(x), px(y))).collect();
                        if let Some(p) = polygon(&points, None, true) {
                            window.paint_path(p, color);
                        }
                    };
                    for q in selection {
                        paint(q, selected);
                    }
                    if let Some(c) = caret.filter(|_| show_caret) {
                        paint(c, caret_color);
                    }
                    // 赤い波線: under each word (a word on two lines has a line under each part).
                    if let Some(marks) = marks.as_ref() {
                        for range in &misspelled {
                            let Some((_, quads)) = marks.with_selection(range.clone()).polygons(false) else { continue };
                            for q in quads {
                                // The underside of the rectangle (turned with the text when it is).
                                let (a, b) = (q[3], q[2]);
                                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                                let length = dx.hypot(dy);
                                if length < 1.0 {
                                    continue;
                                }
                                let (ux, uy) = (dx / length, dy / length);
                                let (nx, ny) = (-uy, ux);
                                let steps = (length / 2.5).ceil() as usize;
                                let wave = |i: usize, lift: f32| {
                                    let t = (i as f32 * 2.5).min(length);
                                    let up = if i % 2 == 0 { 0.0 } else { 1.6 };
                                    point(px(a.0 + ux * t - nx * (up + lift)), px(a.1 + uy * t - ny * (up + lift)))
                                };
                                let mut ribbon: Vec<Point<Pixels>> = (0..=steps).map(|i| wave(i, 1.0)).collect();
                                ribbon.extend((0..=steps).rev().map(|i| wave(i, 0.0)));
                                if let Some(p) = polygon(&ribbon, None, true) {
                                    window.paint_path(p, crate::shell::palette::doc(0xd93025));
                                }
                            }
                        }
                    }
                },
            )
            .absolute()
            .size_full()
        });
        // Cells selected for merging: shaded.
        let cell_range = self.text_editing().and_then(|e| Some((e.shape, e.cell?, e.cell_anchor?))).and_then(|(id, a, b)| {
            let sh = slide.shape(id)?;
            let ibis_doc_model::ShapeKind::Table(t) = &sh.kind else { return None };
            let heights = t.row_heights(sh.frame.height);
            let (r0, r1, c0, c1) = (a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1));
            let x0 = sh.frame.x + t.columns[..c0].iter().sum::<i64>();
            let x1 = sh.frame.x + t.columns[..=c1.min(t.columns.len() - 1)].iter().sum::<i64>();
            let y0 = sh.frame.y + heights[..r0].iter().sum::<i64>();
            let y1 = sh.frame.y + heights[..=r1.min(heights.len() - 1)].iter().sum::<i64>();
            let mut shade = primary;
            shade.a = 0.2;
            Some(div().absolute().left(px(x0 as f32 * scale)).top(px(y0 as f32 * scale)).w(px((x1 - x0) as f32 * scale)).h(px((y1 - y0) as f32 * scale)).bg(shade))
        });
        div().absolute().top_0().left_0().size_full().child(paths).children(handles).children(text_marks).children(cell_range).children(self.render_pptx_ink_preview(scale)).children(self.render_chain_marks(scale, cx))
    }

    /// The border between two columns or two rows of the one selected
    /// table under `p` (window pixels), within PowerPoint's grip
    /// (`border_drag::SLIDE_COLUMN_GRIP_PX`): (table, the column left of it,
    /// the row above it). Not for a turned table.
    pub(crate) fn table_border_under(&self, p: Point<Pixels>) -> Option<(ShapeId, Option<usize>, Option<usize>)> {
        use crate::shell::border_drag::{within, SLIDE_COLUMN_GRIP_PX, SLIDE_ROW_GRIP_PX};
        let layout = self.slide_layout()?;
        let [shape] = self.selected_shapes()[..] else { return None };
        let ibis_doc_model::ShapeKind::Table(table) = &shape.kind else { return None };
        if shape.rotation.rem_euclid(21_600_000) != 0 {
            return None;
        }
        let f = shape.frame;
        let (px, py) = (f32::from(p.x - layout.origin.x), f32::from(p.y - layout.origin.y));
        let (left, top, right, bottom) = (f.x as f32 * layout.scale, f.y as f32 * layout.scale, f.right() as f32 * layout.scale, f.bottom() as f32 * layout.scale);
        if px < left - SLIDE_COLUMN_GRIP_PX.0 || px > right + SLIDE_COLUMN_GRIP_PX.1 || py < top - SLIDE_ROW_GRIP_PX.0 || py > bottom + SLIDE_ROW_GRIP_PX.1 {
            return None;
        }
        let mut x = f.x;
        for (i, w) in table.columns.iter().enumerate().take(table.columns.len().saturating_sub(1)) {
            x += w;
            if within(x as f32 * layout.scale, px, SLIDE_COLUMN_GRIP_PX) {
                return Some((shape.id, Some(i), None));
            }
        }
        let mut y = f.y;
        let heights = table.row_heights(f.height);
        for (i, h) in heights.iter().enumerate().take(heights.len().saturating_sub(1)) {
            y += h;
            if within(y as f32 * layout.scale, py, SLIDE_ROW_GRIP_PX) {
                return Some((shape.id, None, Some(i)));
            }
        }
        None
    }

    /// The border of a table being dragged (`border_drag::BorderDrag`, in EMU): PowerPoint's line goes to where the pointer is once it
    /// has moved `SLIDE_DRAG_START_PX`, and stays where the cells keep their least size (a column 16.4 pt, a row its text's height;
    /// measured, P2/P3). Shift, Ctrl and Alt change nothing.
    pub(crate) fn table_border_drag(&self, shape: ShapeId, column: Option<usize>, row: Option<usize>, start: Point<Pixels>, current: Point<Pixels>) -> Option<crate::shell::border_drag::BorderDrag> {
        use crate::shell::border_drag::{BorderAxis, BorderDrag};
        let layout = self.slide_layout()?;
        let sh = self.slide().shape(shape)?;
        let ibis_doc_model::ShapeKind::Table(table) = &sh.kind else { return None };
        let f = sh.frame;
        let to = layout.to_emu(current);
        let travelled = ((f32::from(current.x - start.x)).powi(2) + (f32::from(current.y - start.y)).powi(2)).sqrt();
        let (mut drag, pointer) = if let Some(c) = column {
            let before: i64 = table.columns[..c].iter().sum();
            let line = (f.x + before + table.columns[c]) as f32;
            let max = (f.x + before + table.columns[c] + table.columns.get(c + 1).copied()? - crate::editing::MIN_COLUMN_EMU) as f32;
            (BorderDrag::new(BorderAxis::Column, c, line, line, (f.x + before + crate::editing::MIN_COLUMN_EMU) as f32, max), to.x as f32)
        } else {
            let r = row?;
            let heights = table.row_heights(f.height);
            let above: i64 = heights[..r].iter().sum();
            let line = (f.y + above + heights.get(r).copied()?) as f32;
            let least = table.rows.get(r).map_or(0, |row| table.row_text_height(row));
            (BorderDrag::new(BorderAxis::Row, r, line, line, (f.y + above + least) as f32, f32::MAX), to.y as f32)
        };
        if travelled >= crate::shell::border_drag::SLIDE_DRAG_START_PX {
            drag.move_to(pointer, false);
        }
        Some(drag)
    }

    /// The handle under `p` (window pixels) of the one selected shape.
    /// Whether a handle of the selection (a shape's, or a selected group's box's) is under window point `position`.
    fn selected_handle_at(&self, position: Point<Pixels>) -> bool {
        let Some(layout) = self.slide_layout() else { return false };
        let p = P::of(layout.to_emu(position));
        self.handle_under(position).is_some()
            || crate::shell::group_box::slide_groups(self.slide(), &self.selected_ids()).iter().any(|g| crate::shell::group_box::handle_at(g.frame, crate::shell::group_box::turns(self.slide(), g), p, layout.scale as f64).is_some())
    }

    fn handle_under(&self, p: Point<Pixels>) -> Option<(ShapeId, Option<ResizeHandle>)> {
        let layout = self.slide_layout()?;
        let [shape] = self.selected_shapes()[..] else { return None };
        if self.slide().is_attached(shape.id) {
            return None;
        }
        let q = P::new((f32::from(p.x - layout.origin.x) / layout.scale) as f64, (f32::from(p.y - layout.origin.y) / layout.scale) as f64);
        let near = |h: P| ((h.x - q.x).powi(2) + (h.y - q.y).powi(2)).sqrt() * layout.scale as f64 <= interaction::HANDLE_HIT_PX as f64;
        let is_line = matches!(shape.kind, ibis_doc_model::ShapeKind::Line(_))
            || matches!(shape.kind, ibis_doc_model::ShapeKind::Auto(ref a) if editing::is_connector_geometry(&a.geometry));
        if crate::shell::shape_items::can_turn(&shape.kind) {
            let above = interaction::ROTATE_HANDLE_PX as f64 / layout.scale as f64;
            if near(interaction::rotation_handle_point(shape.frame, shape.rotation, above)) {
                return Some((shape.id, None));
            }
        }
        ResizeHandle::ALL
            .into_iter()
            .filter(|h| !is_line || line_end_handle(shape, *h))
            .find(|h| near(interaction::handle_point(shape.frame, shape.rotation, *h)))
            .map(|h| (shape.id, Some(h)))
    }

    pub(crate) fn set_drag(&mut self, drag: Option<Drag>) {
        if self.pptx().is_some() {
            self.shape_edit.drag = drag;
        }
    }

    fn on_slide_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_is_modal() { cx.stop_propagation(); return; }
        // The answer of the last press is for its own release only.
        self.shape_edit.click = None;
        // A press outside the crop on the slide keeps it (the press then acts as usual).
        self.finish_crop_mode(true, cx);
        // The control bar of a video or audio clip (動画・音声): its own press.
        if self.clip_bar_down(event, window, cx) {
            return;
        }
        // A finger has no hover: a press on a clip shows its bar, a press elsewhere takes it away.
        self.press_clip_hover(event.position, cx);
        let Some(layout) = self.slide_layout() else { return };
        let position = event.position;
        let tool = self.pptx_tool();
        if self.pptx().is_some() {
            self.shape_edit.shift = event.modifiers.shift;
        }
        // 描画: the pen, the highlighter and the eraser take the press.
        if self.pptx_ink_press(position, cx) {
            self.end_text_edit(window, cx);
            self.focus_handle.focus(window, cx);
            return;
        }
        // カスタム軌跡: a click is a point, two end the path.
        if self.is_drawing_path() {
            self.end_text_edit(window, cx);
            self.focus_handle.focus(window, cx);
            let emu = layout.to_emu(position);
            self.path_draw_click((emu.x as f64, emu.y as f64), event.click_count >= 2, cx);
            return;
        }
        if tool != Tool::Select {
            self.end_text_edit(window, cx);
            self.focus_handle.focus(window, cx);
            self.set_drag(Some(Drag::Place { tool, start: position, current: position, points: vec![position] }));
            return cx.notify();
        }
        // 頂点の編集: a vertex is dragged, an edge gets one, elsewhere ends it.
        if self.is_editing_points() {
            self.end_text_edit(window, cx);
            self.focus_handle.focus(window, cx);
            if let Some((part, index, handle)) = self.edit_points_down(position, cx) {
                self.set_drag(Some(Drag::Vertex { part, index, handle, start: position, current: position }));
                return cx.notify();
            }
            if self.is_editing_points() {
                return cx.notify();
            }
        }
        // ガイド線: a guide under the pointer is taken (shown guides come before the shapes).
        if let Some(index) = self.guide_at(position) {
            self.end_text_edit(window, cx);
            self.focus_handle.focus(window, cx);
            self.set_drag(Some(Drag::Guide { index, start: position, current: position, alt: event.modifiers.alt }));
            return cx.notify();
        }
        // A border inside the selected table (also while its cell's text is edited): its columns' widths or rows' heights.
        if let Some((shape, column, row)) = self.table_border_under(position) {
            self.end_text_edit(window, cx);
            self.focus_handle.focus(window, cx);
            self.set_drag(Some(Drag::TableBorder { shape, column, row, start: position, current: position }));
            return cx.notify();
        }
        let p = P::of(layout.to_emu(position));
        let slop = interaction::LINE_SLOP_PX as f64 / layout.scale as f64;
        // ⌘ and a click on a link follows it (as PowerPoint's Ctrl+click).
        if event.click_count==1 && !event.modifiers.shift
            && let Some(link) = self.slide_link_at(layout.to_emu(position))
        {
            self.end_text_edit(window, cx);
            return self.slide_follow_link(&link, window, cx);
        }
        // A press in the text being edited places the caret (or extends
        // the selection with shift); two select a word, three a paragraph.
        // In a table being edited, Shift and a press in another cell select
        // the cells between (セルの結合); a press alone edits that cell.
        if let Some((shape, Some(current))) = self.text_editing().map(|e| (e.shape, e.cell))
            && let Some(cell) = self.slide().shape(shape).and_then(|s| interaction::table_cell_at(s, p))
            && cell != current
            && event.modifiers.shift
        {
            if let Some(e) = self.shape_edit.edit.as_mut() {
                e.cell_anchor = Some(cell);
            }
            return cx.notify();
        }
        if let Some((shape, Some(current))) = self.text_editing().map(|e| (e.shape, e.cell))
            && let Some(cell) = self.slide().shape(shape).and_then(|s| interaction::table_cell_at(s, p))
            && cell != current
        {
            self.begin_table_cell_edit(shape, cell, window, cx);
            if self.pptx().is_some() {
                self.shape_edit.pending_click = Some(position);
            }
            return cx.notify();
        }
        // A handle of a selected group's box: the group is resized or turned as one (K0142, `group_box`).
        if let Some((group, handle)) = crate::shell::group_box::slide_groups(self.slide(), &self.selected_ids()).into_iter().find_map(|g| crate::shell::group_box::handle_at(g.frame, crate::shell::group_box::turns(self.slide(), &g), p, layout.scale as f64).map(|h| (g, h))) {
            self.end_text_edit(window, cx);
            self.focus_handle.focus(window, cx);
            let f = group.frame;
            let center = layout.origin + point(px((f.x as f64 + f.width as f64 / 2.0) as f32 * layout.scale), px((f.y as f64 + f.height as f64 / 2.0) as f32 * layout.scale));
            self.set_drag(Some(Drag::Shape(crate::shell::group_box::gesture(self.slide(), &group, handle, center, position).at_scroll(self.workspace_scroll.offset()))));
            return cx.notify();
        }
        if let Some((shape, handle)) = self.handle_under(position) {
            if self.text_editing().is_none_or(|e| e.shape != shape || handle.is_none()) {
                self.end_text_edit(window, cx);
                self.focus_handle.focus(window, cx);
            }
            let Some(s) = self.slide().shape(shape) else { return };
            let keep_aspect_on_corners = matches!(s.kind, ibis_doc_model::ShapeKind::Picture(_)) || self.slide().aspect_locked.contains(&shape);
            let drag = match handle {
                Some(handle) => Drag::Shape(ShapeDrag::resize(shape, handle, s.frame, s.rotation, keep_aspect_on_corners, position).of_shape(s).at_scroll(self.workspace_scroll.offset())),
                None => {
                    let c = P::new(s.frame.x as f64 + s.frame.width as f64 / 2.0, s.frame.y as f64 + s.frame.height as f64 / 2.0);
                    let center = layout.origin + point(px(c.x as f32 * layout.scale), px(c.y as f32 * layout.scale));
                    Drag::Shape(ShapeDrag::turn(shape, s.rotation, center, position).at_scroll(self.workspace_scroll.offset()))
                }
            };
            self.set_drag(Some(drag));
            return cx.notify();
        }
        if let Some(edit) = self.text_editing().map(|e| e.shape)
            && let Some(s) = self.slide().shape(edit)
        {
            let f = s.frame;
            let band = (6.0 / layout.scale).max(1.0) as i64;
            let px_emu = p.x as i64;
            let py_emu = p.y as i64;
            let in_outer = px_emu >= f.x - band && px_emu <= f.right() + band && py_emu >= f.y - band && py_emu <= f.bottom() + band;
            let in_inner = px_emu > f.x + band && px_emu < f.right() - band && py_emu > f.y + band && py_emu < f.bottom() - band;
            if in_outer && !in_inner {
                // A click there (no drag) is a click on the shape like any other: on its frame's line it goes white, inside it the one decision says (#366).
                self.shape_edit.click = Some((edit, self.slide_shape_click(edit, position, 1, crate::shell::selection_handles::additive(event.modifiers))));
                self.set_drag(Some(Drag::Shape(ShapeDrag::carry(vec![(edit, f)], position).at_scroll(self.workspace_scroll.offset()))));
                return cx.notify();
            }
        }
        if let Some(edit) = self.text_editing().map(|e| e.shape)
            && self.slide().shape(edit).is_some_and(|s| interaction::hits(s, p, slop))
        {
            if !event.modifiers.shift {
                if let Some(e) = self.shape_edit.edit.as_mut() {
                    e.cell_anchor = None;
                }
            }
            if let Some(i) = self.text_index_at(position) {
                match event.click_count {
                    1 => {
                        self.shape_move_caret(i, event.modifiers.shift, cx);
                        self.set_drag(Some(Drag::Text { start: position, current: position }));
                    }
                    n => {
                        let (a, b) = self.text_unit_around(i, n >= 3);
                        self.shape_move_caret(a, false, cx);
                        self.shape_move_caret(b, true, cx);
                    }
                }
            }
            return cx.notify();
        }
        self.end_text_edit(window, cx);
        self.focus_handle.focus(window, cx);
        // The frame of a selected shape takes a press first, on the same test the hand cursor of `border_region` uses (K0015): a press
        // 1 px outside the rectangle, where the cursor is a hand, drags the shape, as one inside it does.
        let selected = self.selected_ids();
        let border = self.frame_band_shape_at(&selected, (p.x as f32, p.y as f32), layout.scale);
        let hit = border.or_else(|| interaction::hit_test(self.slide(), p, slop));
        // 連結を作成: the click on a text box says where the text goes on (any other click gives it up).
        if let Some(from) = self.pptx().and_then(|_| self.shape_edit.link_mode) {
            if self.pptx().is_some() {
                self.shape_edit.link_mode = None;
            }
            if let Some(to) = hit {
                self.link_text_boxes(from, to, cx);
            }
            return cx.notify();
        }
        let shift = crate::shell::selection_handles::additive(event.modifiers);
        match hit {
            Some(id) => {
                // Two clicks on a table: its cell's text (セルの文字の編集).
                if event.click_count >= 2
                    && let Some(cell) = self.slide().shape(id).and_then(|s| interaction::table_cell_at(s, p))
                {
                    self.set_selection(vec![id]);
                    self.begin_table_cell_edit(id, cell, window, cx);
                    if self.pptx().is_some() {
                        self.shape_edit.pending_click = Some(position);
                    }
                    return;
                }
                // A double click's second press: the one decision of a click on a shape (#366: an empty shape, beside its letters).
                if event.click_count >= 2 && self.slide_shape_click(id, position, event.click_count, shift) == crate::shell::shape_click::ClickAnswer::EditText {
                    self.set_selection(vec![id]);
                    self.begin_text_edit(id, false, false, window, cx);
                    // The caret goes where it was clicked, once the text is
                    // painted with its positions.
                    if self.pptx().is_some() {
                        self.shape_edit.pending_click = Some(position);
                    }
                    return;
                }
                // What the click does if the mouse goes up without moving, asked before the press selects (#366).
                let answer = self.slide_shape_click(id, position, 1, shift);
                self.shape_edit.click = Some((id, answer));
                let mut target_ids = vec![id];
                for g in &self.slide().groups {
                    let mut leaves = Vec::new();
                    Self::collect_group_leaves(g, &mut leaves);
                    if leaves.contains(&id) {
                        target_ids = leaves;
                        break;
                    }
                }
                let mut selection = self.selected_ids();
                // The copy key may begin a copy's drag (#478): a selected shape stays selected, and is taken off when the mouse goes up without moving.
                let copy_key = crate::shell::shape_gesture::is_copy_key(&event.modifiers);
                self.shape_edit.unselect_on_click = None;
                if shift && copy_key && target_ids.iter().all(|x| selection.contains(x)) {
                    self.shape_edit.unselect_on_click = Some(id);
                } else if shift {
                    let all_in = target_ids.iter().all(|x| selection.contains(x));
                    if all_in {
                        selection.retain(|x| !target_ids.contains(x));
                    } else {
                        for &tid in &target_ids {
                            if !selection.contains(&tid) {
                                selection.push(tid);
                            }
                        }
                    }
                    self.set_selection(selection.clone());
                    if !copy_key {
                        return cx.notify();
                    }
                }
                let already_selected = target_ids.iter().all(|x| selection.contains(x));
                if !already_selected {
                    self.set_selection(target_ids.clone());
                    selection = target_ids;
                }
                // The copy key is read again when the mouse goes up (PowerPoint and Excel, #478): the copies are made then.
                self.shape_edit.copy_at_press = copy_key;
                let origins = self.slide().shapes.iter().filter(|s| selection.contains(&s.id)).map(|s| (s.id, s.frame)).collect();
                self.set_drag(Some(Drag::Shape(ShapeDrag::carry(origins, position).at_scroll(self.workspace_scroll.offset()))));
            }
            None => {
                let before = if shift { self.selected_ids() } else { Vec::new() };
                if !shift {
                    self.set_selection(Vec::new());
                }
                self.set_drag(Some(Drag::Band { start: position, current: position, before }));
            }
        }
        cx.notify();
    }

    pub(crate) fn on_drag_move(&mut self, position: Point<Pixels>, shift: bool, alt: bool, copy_key: bool, cx: &mut Context<Self>) {
        if self.clip_seek_move(position, cx) {
            return;
        }
        if self.pptx_ink_move(position, cx) {
            return;
        }
        if self.pptx().is_none() { return; }
        if self.shape_edit.drag.is_none() {
            return;
        }
        self.shape_edit.shift = shift;
        // The copy key as the move has it (a key pressed or let go with no change of keys reported, #478).
        self.shape_edit.copy_key = copy_key;
        let text = matches!(self.shape_edit.drag, Some(Drag::Text { .. }));
        if let Some(drag) = self.shape_edit.drag.as_mut() {
            *drag.current_mut() = position;
            // Alt held: the guide being dragged goes by the finer step, with no snap.
            if let Drag::Guide { alt: held, .. } = drag {
                *held = alt;
            }
            if let Drag::Place { points, .. } = drag {
                if points.last().map_or(true, |last| {
                    let dx = f32::from(last.x - position.x);
                    let dy = f32::from(last.y - position.y);
                    (dx * dx + dy * dy).sqrt() >= 2.0
                }) {
                    points.push(position);
                }
            }
            cx.notify();
        }
        // Keep the preview selection in sync during a rubber-band drag, using
        // the original selection so shrinking the band also removes targets.
        let band = match (self.pptx_drag(), self.slide_layout()) {
            (Some(Drag::Band { start, current, before }), Some(layout)) if moved(*start, *current) => {
                Some((EmuRect::from_corners(layout.to_emu(*start), layout.to_emu(*current)), before.clone()))
            }
            _ => None,
        };
        if let Some((band, mut selection)) = band {
            for id in interaction::in_band(self.slide(), band) {
                if !selection.contains(&id) { selection.push(id); }
            }
            self.set_selection(selection);
        }
        if text && let Some(i) = self.text_index_at(position) {
            self.shape_move_caret(i, true, cx);
        }
    }

    pub(crate) fn on_drag_end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.clip_seek_end() {
            return cx.notify();
        }
        if self.pptx_ink_release(cx) {
            return;
        }
        let Some(drag) = self.shape_edit.drag.clone() else { return };
        let Some(layout) = self.slide_layout() else { return self.set_drag(None) };
        let slide = self.current_slide;
        let shift = self.shift_held();
        let (start, current) = drag.start_current();
        match &drag {
            Drag::Text { .. } => self.set_drag(None),
            Drag::Guide { index, alt, .. } => {
                self.set_drag(None);
                if moved(start, current) {
                    self.drop_guide(*index, current, *alt, cx);
                }
            }
            Drag::Vertex { part, index, handle, .. } => {
                self.set_drag(None);
                if moved(start, current) {
                    let to = layout.to_emu(current);
                    self.move_vertex(*part, *index, *handle, (to.x as f64, to.y as f64), cx);
                }
            }
            Drag::TableBorder { shape, column, row, .. } => {
                self.set_drag(None);
                if let Some(line) = self.table_border_drag(*shape, *column, *row, start, current) {
                    let delta = line.delta() as i64;
                    self.move_table_border(*shape, *column, *row, delta, delta, cx);
                }
            }
            Drag::Shape(group @ ShapeDrag { gesture: Gesture::ResizeGroup { .. } | Gesture::RotateGroup { .. }, .. }) => {
                let commands = self.group_gesture_commands(group, slide, &|d| layout.to_emu_len(d), self.shift_held());
                self.set_drag(None);
                if !commands.is_empty() {
                    self.run(commands, cx);
                }
            }
            Drag::Shape(ShapeDrag { gesture: Gesture::Move { origins }, .. }) => {
                // Carried with the copy key, read as the mouse goes up (PowerPoint, #478): copies where the drag shows them; the originals stay.
                if moved(start, current) && crate::shell::shape_gesture::drags_a_copy(crate::shell::shape_gesture::CopyKeyRead::AtRelease, self.shape_edit.copy_at_press, self.shape_edit.copy_key) {
                    let frames: Vec<(ShapeId, EmuRect)> = origins.iter().filter_map(|(id, _)| self.slide().shape(*id).map(|s| (*id, self.preview(s).0))).collect();
                    self.set_drag(None);
                    self.shape_edit.unselect_on_click = None;
                    self.drop_copies(&frames, cx);
                    return cx.notify();
                }
                if !moved(start, current) && let Some(id) = self.shape_edit.unselect_on_click.take() {
                    self.set_drag(None);
                    let mut ids = self.selected_ids();
                    ids.retain(|x| *x != id);
                    self.set_selection(ids);
                    return cx.notify();
                }
                if moved(start, current) {
                    let mut commands: Vec<Command> = origins
                        .iter()
                        .filter_map(|(id, _)| self.slide().shape(*id).map(|s| (s, self.preview(s).0)))
                        .filter(|(s, frame)| *frame != s.frame)
                        .map(|(s, frame)| Command::SetFrame { slide, frames: vec![(s.id, frame)], with_attached: true })
                        .collect();
                    let current_slide = self.slide();
                    let updated_shapes: Vec<Shape> = current_slide.shapes.iter().map(|s| {
                        if let Some((_, frame)) = origins.iter().filter_map(|(id, _)| self.slide().shape(*id).map(|orig| (orig, self.preview(orig).0))).find(|(orig, _)| orig.id == s.id) {
                            Shape { frame, ..s.clone() }
                        } else {
                            s.clone()
                        }
                    }).collect();
                    let rerouted = ibis_doc_model::connector::rerouted_on_slide(&updated_shapes, &current_slide.shape_glues);
                    for (cid, frame, flip_h, flip_v) in rerouted {
                        commands.push(Command::SetConnectorFrame { slide, shape: cid, frame, flip_h, flip_v });
                    }
                    self.set_drag(None);
                    self.run(commands, cx);
                } else {
                    self.set_drag(None);
                    // A click (the mouse went up where it went down): what the press asked of the one decision (#366, `shape_click`).
                    if let Some((id, answer)) = self.shape_edit.click.take() {
                        use crate::shell::shape_click::ClickAnswer;
                        match answer {
                            ClickAnswer::SelectGroup => self.set_selection(crate::shell::group_box::selected_by_click(&self.slide().groups, id)),
                            ClickAnswer::Select | ClickAnswer::SelectMember => {
                                self.end_text_edit(window, cx);
                                self.set_selection(vec![id]);
                            }
                            ClickAnswer::ToggleSelection => {}
                            ClickAnswer::EditText => {
                                self.set_selection(vec![id]);
                                self.begin_text_edit(id, false, false, window, cx);
                                if self.pptx().is_some() {
                                    self.shape_edit.pending_click = Some(current);
                                }
                            }
                        }
                    }
                }
            }
            Drag::Shape(ShapeDrag { gesture: Gesture::Resize { shape, .. }, .. }) => {
                let frame = self.slide().shape(*shape).map(|s| (s.frame, self.preview(s).0, (s.flip_h, s.flip_v), self.preview_flips(s)));
                self.set_drag(None);
                if let Some((old, new, old_flips, flips)) = frame
                    && (old != new || old_flips != flips)
                    && moved(start, current)
                {
                    // A line's end gone past the other turns it over (#478): its frame and flips in one step.
                    let mut commands = if old_flips != flips {
                        vec![Command::SetConnectorFrame { slide, shape: *shape, frame: new, flip_h: flips.0, flip_v: flips.1 }]
                    } else {
                        vec![Command::SetFrame { slide, frames: vec![(*shape, new)], with_attached: true }]
                    };
                    let current_slide = self.slide();
                    let updated_shapes: Vec<Shape> = current_slide.shapes.iter().map(|s| {
                        if s.id == *shape {
                            Shape { frame: new, ..s.clone() }
                        } else {
                            s.clone()
                        }
                    }).collect();
                    let rerouted = ibis_doc_model::connector::rerouted_on_slide(&updated_shapes, &current_slide.shape_glues);
                    for (cid, frame, flip_h, flip_v) in rerouted {
                        commands.push(Command::SetConnectorFrame { slide, shape: cid, frame, flip_h, flip_v });
                    }
                    self.run(commands, cx);
                } else if !moved(start, current) && self.text_editing().is_some_and(|e| e.shape == *shape) {
                    if let Some(e) = self.text_editing_mut() {
                        e.is_new = false;
                    }
                    self.end_text_edit(window, cx);
                    self.focus_handle.focus(window, cx);
                }
            }
            Drag::Shape(ShapeDrag { gesture: Gesture::Rotate { shape, .. }, .. }) => {
                let turn = self.slide().shape(*shape).map(|s| (s.clone(), self.preview(s).1));
                self.set_drag(None);
                if let Some((s, rotation)) = turn
                    && rotation != s.rotation
                {
                    self.run(vec![Command::SetTransform { slide, shape: *shape, rotation, flip_h: s.flip_h, flip_v: s.flip_v }], cx);
                }
            }
            Drag::Band { before, .. } => {
                let mut selection = before.clone();
                if moved(start, current) {
                    let band = EmuRect::from_corners(layout.to_emu(start), layout.to_emu(current));
                    for id in interaction::in_band(self.slide(), band) {
                        if !selection.contains(&id) {
                            selection.push(id);
                        }
                    }
                }
                self.set_selection(selection);
            }
            Drag::Place { tool, points, .. } => {
                let (mut a, mut b) = (layout.to_emu(start), layout.to_emu(current));
                if self.is_pptx_snap_to_grid_enabled() {
                    a = self.grid_snap_point(a);
                    b = self.grid_snap_point(b);
                }
                let dragged = moved(start, current);
                let id = self.document.ids().new_shape_id();
                let shape = match *tool {
                    Tool::TextBox => {
                        if dragged {
                            self.presentation().object_defaults.apply_to_text_box(Shape::text_box(id, interaction::drawn_frame(a, b, false), ""))
                        } else {
                            self.click_text_box(id, a)
                        }
                    }
                    Tool::Shape(preset) => {
                        let frame = if dragged { interaction::drawn_frame(a, b, shift) } else { EmuRect::new(a.x, a.y, CLICK_SHAPE, CLICK_SHAPE) };
                        self.with_defaults(editing::new_shape(id, preset, frame, &crate::shell::format::theme_ten(self)))
                    }
                    Tool::Line { kind: editing::LineKind::Freehand, .. } => {
                        let emu_points: Vec<EmuPoint> = points.iter().map(|&p| layout.to_emu(p)).collect();
                        let (frame, local_pts) = if emu_points.len() >= 2 && dragged {
                            let mut min_x = i64::MAX;
                            let mut min_y = i64::MAX;
                            let mut max_x = i64::MIN;
                            let mut max_y = i64::MIN;
                            for p in &emu_points {
                                min_x = min_x.min(p.x);
                                min_y = min_y.min(p.y);
                                max_x = max_x.max(p.x);
                                max_y = max_y.max(p.y);
                            }
                            let w = (max_x - min_x).max(100);
                            let h = (max_y - min_y).max(100);
                            let frame = EmuRect::new(min_x, min_y, w, h);
                            let local = emu_points.iter().map(|p| (p.x - min_x, p.y - min_y)).collect();
                            (frame, local)
                        } else {
                            let w = CLICK_LINE;
                            let h = CLICK_LINE;
                            let frame = EmuRect::new(a.x, a.y, w, h);
                            let local = vec![(0, 0), (w, h)];
                            (frame, local)
                        };
                        self.with_defaults(editing::new_freehand_shape(id, frame, &local_pts, None))
                    }
                    Tool::Line { kind, arrow } => {
                        let end = if dragged { b } else { crate::shell::shape_items::click_line_end(a) };
                        let snap_radius = 127_000;
                        let slide_ref = self.slide();
                        let (start_pt, start_cxn) = if let Some((target_id, site_idx, pt)) = ibis_doc_model::connector::nearest_site_on_slide(&slide_ref.shapes, a.x, a.y, snap_radius) {
                            (EmuPoint::new(pt.0, pt.1), Some((target_id, site_idx)))
                        } else {
                            (a, None)
                        };
                        let (end_pt, end_cxn) = if let Some((target_id, site_idx, pt)) = ibis_doc_model::connector::nearest_site_on_slide(&slide_ref.shapes, end.x, end.y, snap_radius) {
                            (EmuPoint::new(pt.0, pt.1), Some((target_id, site_idx)))
                        } else {
                            (end, None)
                        };
                        let (frame, flip_h, flip_v) = interaction::line_frame(start_pt, end_pt, shift && kind == editing::LineKind::Straight);
                        let shape = self.with_defaults(editing::new_connector(id, frame, flip_h, flip_v, kind, arrow));
                        if start_cxn.is_some() || end_cxn.is_some() {
                            let glue = ibis_doc_model::Glue { start: start_cxn, end: end_cxn };
                            let slide = self.current_slide;
                            self.set_drag(None);
                            if self.pptx().is_some() {
                                self.tool = Tool::Select;
                            }
                            self.insert_shape(shape, cx);
                            self.run(vec![ibis_doc_model::Command::SetShapeGlue { slide, shape: id, glue: Some(glue) }], cx);
                            cx.notify();
                            return;
                        }
                        shape
                    }
                    Tool::Select => return self.set_drag(None),
                };
                self.set_drag(None);
                if self.pptx().is_some() {
                    self.tool = Tool::Select;
                }
                self.insert_shape(shape, cx);
                // An action button that goes somewhere is a link to it.
                if let Tool::Shape(preset) = *tool
                    && let Some(link) = editing::action_link(preset)
                {
                    let slide = self.current_slide;
                    self.run(vec![ibis_doc_model::Command::SetShapeLink { slide, shape: id, link: Some(link) }], cx);
                }
                if *tool == Tool::TextBox {
                    self.begin_text_edit(id, true, false, window, cx);
                }
            }
        }
        self.set_drag(None);
        cx.notify();
    }

    fn on_slide_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.text_editing().is_some() {
            return;
        }
        let k = &event.keystroke;
        let command = k.modifiers.platform || (k.modifiers.control && !cfg!(target_os = "macos"));
        let has_selection = !self.selected_ids().is_empty();
        let arrow = match k.key.as_str() {
            "left" => Some((-1, 0)),
            "right" => Some((1, 0)),
            "up" => Some((0, -1)),
            "down" => Some((0, 1)),
            _ => None,
        };
        // Ctrl (the Mac's ⌘) and an arrow with shapes selected moves them a pixel too, as PowerPoint does; with none selected it is not a slide change.
        if let Some((dx, dy)) = arrow
            && (!command || has_selection)
        {
            cx.stop_propagation();
            if has_selection {
                self.nudge_selected(crate::shell::shape_nudge::Screen::Presentation, dx, dy, crate::shell::shape_nudge::ArrowKeys { ctrl: command, shift: k.modifiers.shift, alt: k.modifiers.alt }, Some(crate::shell::shape_nudge::slide_grid(self.presentation().slide_size.width, self.presentation().slide_size.height)), cx);
            } else if dx + dy > 0 {
                self.next_slide(&crate::shell::actions::NextSlide, window, cx);
            } else {
                self.previous_slide(&crate::shell::actions::PreviousSlide, window, cx);
            }
            return;
        }
        match (command, k.modifiers.shift, k.key.as_str()) {
            (false, false, "enter") => {
                if let [shape] = self.selected_ids()[..]
                    && self.slide().shape(shape).is_some_and(|s| s.text_body().is_some())
                {
                    cx.stop_propagation();
                    self.begin_text_edit(shape, false, true, window, cx);
                }
            }
            (true, false, "a") => {
                cx.stop_propagation();
                self.select_all_shapes(window, cx);
            }
            (true, false, "d") => {
                cx.stop_propagation();
                self.duplicate_selected(cx);
            }
            (true, false, "c") if has_selection => {
                cx.stop_propagation();
                self.copy_selected();
                self.write_shapes_to_system_clipboard(cx);
                self.stamp_shape_clipboard(cx);
            }
            (true, false, "x") if has_selection => {
                cx.stop_propagation();
                self.cut_selected(cx);
            }
            (true, false, "v") => {
                if self.paste_from_clipboards(window, cx) {
                    cx.stop_propagation();
                }
            }
            _ => {
                if self.run_menu_shortcut(k, window, cx) {
                    cx.stop_propagation();
                }
            }
        }
    }
}

/// Whether `handle` is at an end of a line (a line has only those two).
fn line_end_handle(shape: &Shape, handle: ResizeHandle) -> bool {
    let ends = match (shape.flip_h, shape.flip_v) {
        (false, false) | (true, true) => [ResizeHandle::TopLeft, ResizeHandle::BottomRight],
        _ => [ResizeHandle::TopRight, ResizeHandle::BottomLeft],
    };
    ends.contains(&handle)
}

/// The pointer's moves and release anywhere in the window reach the editor
/// while a drag goes on (the drag continues past the slide). Always in the
/// tree, so a drag begun since the last frame is followed too.
fn drag_tracker(cx: &Context<BaseEditor>) -> impl IntoElement {
    let editor = cx.entity().downgrade();
    canvas(
        |_, _, _| (),
        move |_, _, window, _| {
            let moving = editor.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble {
                    let _ = moving.update(cx, |this, cx| this.on_drag_move(event.position, event.modifiers.shift, event.modifiers.alt, crate::shell::shape_gesture::is_copy_key(&event.modifiers), cx));
                }
            });
            let ending = editor.clone();
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                    let _ = ending.update(cx, |this, cx| this.on_drag_end(window, cx));
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_0()
}
