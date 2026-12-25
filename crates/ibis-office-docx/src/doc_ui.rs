// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The Word-like parts of the window for a flowing document (.docx): the
//! pages stacked in one scrolling column (Word's print layout), the ruler
//! above them, and scrolling by lines and pages.
//!
//! They are drawn in the editor only; a page itself (and what is exported)
//! is drawn by `page_view.rs`.

use crate::shell::cursor_place::CursorPlace;
use gpui_kit::component::scroll::{ScrollableElement as _, ScrollbarAxis};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use crate::shell::palette::rgb;
use ibis_doc_model::{Block, EMU_PER_POINT, EmuRect, EmuSize, FlowAlign, FlowDocument, ShapeKind};

use crate::editing::{self as ed, Move};
use crate::shell::editor::{BaseEditor, WorkspaceContent};
use crate::ext::*;

/// Space between two pages, and above the first and below the last, in pixels.
pub(crate) const PAGE_GAP: f32 = 20.0;
/// Collapsed space between two pages when white space is hidden, in pixels (DOCX-VIEW-017).
pub(crate) const COLLAPSED_PAGE_GAP: f32 = 4.0;
/// Space kept at least on each side of the pages, in pixels.
pub(crate) const SIDE_MARGIN: f32 = 20.0;
/// One press of ↑ / ↓ scrolls this far, in pixels.
const LINE_SCROLL: f32 = 48.0;
/// Height of the ruler above the pages, in pixels.
const RULER_HEIGHT: f32 = 22.0;
/// Width of the vertical ruler beside the pages, in pixels (DOCX-VIEW-012).
const RULER_WIDTH: f32 = 22.0;
/// Size of the ruler's numbers, in pixels.
const RULER_FONT_SIZE: f32 = 10.0;
/// The ruler's colours: its background, the margins, the text area, ticks.
const RULER_BACKGROUND: u32 = 0xf3f3f3;
const RULER_MARGIN: u32 = 0xc8c8c8;
const RULER_TEXT_AREA: u32 = 0xffffff;
const RULER_TICK: u32 = 0x666666;

/// The scrolled content for `count` pages of `page` size in a workspace of
/// `view` size: at `scale` (pixels per EMU), or fitted with `None`.
pub(crate) fn flow_content(view: Size<Pixels>, pages: &[EmuSize], scale: Option<f32>, gap: f32, side_to_side: bool) -> WorkspaceContent {
    let (view_w, view_h) = (f32::from(view.width), f32::from(view.height));
    if side_to_side {
        let tallest = pages.iter().map(|p| p.height).max().unwrap_or(1).max(1);
        let scale = scale.unwrap_or_else(|| (view_h - 2.0 * gap).max(40.0) / tallest as f32);
        let page_h = tallest as f32 * scale;
        let total_pages_w: f32 = pages.iter().map(|p| p.width as f32 * scale + gap).sum();
        let content_w = view_w.max(gap + total_pages_w);
        let content_h = view_h.max(page_h + 2.0 * gap);
        WorkspaceContent {
            size: size(px(content_w), px(content_h)),
            slide_origin: point(px(gap), px((content_h - page_h) / 2.0)),
            scale,
        }
    } else {
        let widest = pages.iter().map(|p| p.width).max().unwrap_or(1).max(1);
        let scale = scale.unwrap_or_else(|| (view_w - 2.0 * SIDE_MARGIN).max(40.0) / widest as f32);
        let page_w = widest as f32 * scale;
        let content_w = view_w.max(page_w + 2.0 * SIDE_MARGIN);
        let content_h = view_h.max(gap + pages.iter().map(|p| p.height as f32 * scale + gap).sum::<f32>());
        WorkspaceContent {
            size: size(px(content_w), px(content_h)),
            slide_origin: point(px((content_w - page_w) / 2.0), px(gap)),
            scale,
        }
    }
}

/// Where page `index` is in the content (pixels): its left and top, the
/// pages being of `pages`' sizes.
fn page_place(content: &WorkspaceContent, pages: &[EmuSize], index: usize, side_to_side: bool) -> (f32, f32) {
    if side_to_side {
        let gap = f32::from(content.slide_origin.x);
        let tallest = pages.iter().map(|p| p.height).max().unwrap_or(1);
        let left: f32 = pages.iter().take(index).map(|p| p.width as f32 * content.scale + gap).sum();
        let height = pages.get(index).map_or(tallest, |p| p.height);
        (gap + left, f32::from(content.slide_origin.y) + (tallest - height) as f32 * content.scale / 2.0)
    } else {
        let gap = f32::from(content.slide_origin.y);
        let widest = pages.iter().map(|p| p.width).max().unwrap_or(1);
        let top: f32 = pages.iter().take(index).map(|p| p.height as f32 * content.scale + gap).sum();
        let width = pages.get(index).map_or(widest, |p| p.width);
        (f32::from(content.slide_origin.x) + (widest - width) as f32 * content.scale / 2.0, gap + top)
    }
}

/// The page at `offset` in the content (pixels) and how far through it.
fn page_at(content: &WorkspaceContent, pages: &[EmuSize], offset: f32, side_to_side: bool) -> (usize, f32) {
    if side_to_side {
        let gap = f32::from(content.slide_origin.x);
        let mut left = gap;
        for (i, p) in pages.iter().enumerate() {
            let w = p.width as f32 * content.scale + gap;
            if offset < left + w || i + 1 == pages.len() {
                return (i, ((offset - left) / w).max(0.0));
            }
            left += w;
        }
        (0, 0.0)
    } else {
        let gap = f32::from(content.slide_origin.y);
        let mut top = gap;
        for (i, p) in pages.iter().enumerate() {
            let h = p.height as f32 * content.scale + gap;
            if offset < top + h || i + 1 == pages.len() {
                return (i, ((offset - top) / h).max(0.0));
            }
            top += h;
        }
        (0, 0.0)
    }
}

/// The characters of the text, not counting white space (Word's 文字数 in the status bar): what the 文字カウント panel counts with its box checked.
pub(crate) fn count_characters(document: &FlowDocument) -> usize {
    crate::help_panels::characters_no_spaces(document)
}

#[ibis_office_macros::editor_ext(DocUi)]
impl BaseEditor {
    /// The sizes of the pages, in order.
    pub(crate) fn page_sizes(&self) -> Vec<EmuSize> {
        let p = self.presentation();
        p.slides.iter().map(|s| p.size_of(s)).collect()
    }

    /// Visible top trim (in points) for page `index` (#468): `Page::body_y[0]` when Print Layout hides white space, else `0.0`.
    fn page_top_trim_pt(&self, index: usize) -> f32 {
        if !self.is_white_space_hidden() {
            return 0.0;
        }
        let Some(doc) = self.flow() else { return 0.0 };
        let pagination = crate::flow_layout::pages(doc, &self.resources);
        pagination.pages.get(index).map_or(0.0, |p| p.body_y[0].clamp(0.0, (p.height - 1.0).max(0.0)))
    }

    /// Display sizes (EMU) and top trims (points) of all pages in a single pass (#468).
    /// When Print Layout hides white space, each page is trimmed to its own `Page::body_y`; otherwise full page sizes with `0.0` trims.
    pub(crate) fn display_page_sizes_and_trims(&self) -> (Vec<EmuSize>, Vec<f32>) {
        let full = self.page_sizes();
        if !self.is_white_space_hidden() {
            return (full, Vec::new());
        }
        let Some(doc) = self.flow() else {
            return (full, Vec::new());
        };
        let pagination = crate::flow_layout::pages(doc, &self.resources);
        // limit-ok: bounded by already-laid-out presentation.slides.len()
        let mut sizes = Vec::with_capacity(full.len());
        // limit-ok: bounded by already-laid-out presentation.slides.len()
        let mut trims = Vec::with_capacity(full.len());
        for (i, s) in full.into_iter().enumerate() {
            if let Some(p) = pagination.pages.get(i) {
                let top = p.body_y[0].clamp(0.0, (p.height - 1.0).max(0.0));
                let bot = p.body_y[1].clamp(top + 1.0, p.height.max(top + 1.0));
                let vis_h = ((bot - top).max(1.0) * EMU_PER_POINT as f32).round() as i64;
                sizes.push(EmuSize { width: s.width, height: vis_h.max(1) });
                trims.push(top);
            } else {
                sizes.push(s);
                trims.push(0.0);
            }
        }
        (sizes, trims)
    }

    /// Display sizes of the pages in EMU: trimmed to each page's body height when Print Layout hides white space (#468),
    /// otherwise equal to [`Self::page_sizes`].
    pub(crate) fn display_page_sizes(&self) -> Vec<EmuSize> {
        if !self.is_white_space_hidden() {
            return self.page_sizes();
        }
        self.display_page_sizes_and_trims().0
    }

    /// The index of the page in the middle of the workspace.
    pub(crate) fn visible_page(&self) -> usize {
        let count = self.presentation().slides.len();
        let (Some(content), Some(ws)) = (self.workspace_content(), self.workspace_bounds) else {
            return self.presentation().slide_index(self.current_slide).unwrap_or(0);
        };
        let active_scroll = self.doc_pane_scroll();
        if self.is_page_movement_side_to_side() {
            let view_w = f32::from(ws.size.width);
            let middle = -f32::from(active_scroll.offset().x) + view_w / 2.0;
            let (at, _) = page_at(&content, &self.display_page_sizes(), middle, true);
            at.min(count.saturating_sub(1))
        } else {
            let view_h = if self.doc_split().is_some() {
                f32::from(ws.size.height) / 2.0
            } else {
                f32::from(ws.size.height)
            };
            let middle = -f32::from(active_scroll.offset().y) + view_h / 2.0;
            let (at, _) = page_at(&content, &self.display_page_sizes(), middle, false);
            at.min(count.saturating_sub(1))
        }
    }

    /// Scroll the pages so `top` (in the content) is at the top of the workspace.
    fn scroll_flow_to(&self, top: f32) {
        let (Some(content), Some(ws)) = (self.workspace_content(), self.workspace_bounds) else { return };
        let view_h = if self.doc_split().is_some() {
            f32::from(ws.size.height) / 2.0
        } else {
            f32::from(ws.size.height)
        };
        let max = (f32::from(content.size.height) - view_h).max(0.0);
        let target_scroll = self.doc_pane_scroll();
        let offset = target_scroll.offset();
        target_scroll.set_offset(point(offset.x, px(-top.clamp(0.0, max))));
    }

    /// Scroll the pages so `left` (in the content) is at the left of the workspace (DOCX-VIEW-008).
    fn scroll_flow_horizontal_to(&self, left: f32) {
        let (Some(content), Some(ws)) = (self.workspace_content(), self.workspace_bounds) else { return };
        let view_w = f32::from(ws.size.width);
        let max = (f32::from(content.size.width) - view_w).max(0.0);
        let target_scroll = self.doc_pane_scroll();
        let offset = target_scroll.offset();
        target_scroll.set_offset(point(px(-left.clamp(0.0, max)), offset.y));
    }

    /// Scroll so page `index` starts at the top (or left if side-to-side) of the workspace.
    pub(crate) fn scroll_to_page(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(content) = self.workspace_content().filter(|_| self.workspace_bounds.is_some()) else {
            if let Some(state) = self.doc_state_mut() {
                state.pending_page = Some(index);
            }
            return;
        };
        if self.is_page_movement_side_to_side() {
            let gap = f32::from(content.slide_origin.x);
            let (left, _) = page_place(&content, &self.display_page_sizes(), index, true);
            self.scroll_flow_horizontal_to(left - gap);
        } else {
            let gap = f32::from(content.slide_origin.y);
            let (_, top) = page_place(&content, &self.display_page_sizes(), index, false);
            self.scroll_flow_to(top - gap);
        }
        cx.notify();
    }

    /// PageDown / PageUp: scroll by a screen, forward or backward.
    pub(crate) fn step_page(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(ws) = self.workspace_bounds else { return };
        if self.is_page_movement_side_to_side() {
            let page_step = f32::from(ws.size.width) * 0.9;
            let target_scroll = self.doc_pane_scroll();
            let left = -f32::from(target_scroll.offset().x);
            self.scroll_flow_horizontal_to(left + if forward { page_step } else { -page_step });
        } else {
            let page = (f32::from(ws.size.height) - LINE_SCROLL).max(LINE_SCROLL);
            let top = -f32::from(self.workspace_scroll.offset().y);
            self.scroll_flow_to(top + if forward { page } else { -page });
        }
        cx.notify();
    }

    /// ↑ / ↓: scroll by a few lines, up if `lines` is negative.
    pub(crate) fn scroll_lines(&mut self, lines: f32, cx: &mut Context<Self>) {
        if self.is_page_movement_side_to_side() {
            let left = -f32::from(self.workspace_scroll.offset().x);
            self.scroll_flow_horizontal_to(left + lines * LINE_SCROLL);
        } else {
            let top = -f32::from(self.workspace_scroll.offset().y);
            self.scroll_flow_to(top + lines * LINE_SCROLL);
        }
        cx.notify();
    }

    /// Home / End: to the start or the end of the document.
    pub(crate) fn scroll_to_end(&mut self, end: bool, cx: &mut Context<Self>) {
        if self.is_page_movement_side_to_side() {
            self.scroll_flow_horizontal_to(if end { f32::INFINITY } else { 0.0 });
        } else {
            self.scroll_flow_to(if end { f32::INFINITY } else { 0.0 });
        }
        cx.notify();
    }

    /// Workspace-relative caret point when the document caret is currently visible inside `ws`
    /// (`#470`, Word 365 W1/WH/WO). Returns `None` when there is no caret or the caret is
    /// scrolled off-screen so `set_zoom_at` keeps the current viewport center.
    pub(crate) fn doc_zoom_anchor(&self, ws: Bounds<Pixels>) -> Option<Point<Pixels>> {
        let (_, caret) = self.text_selection()?;
        let lines = self.flow_lines_arc();
        let (page, x_pt, y_pt, h_pt) = self.caret_box(&lines, caret)?;
        let (origin, k) = self.page_origin(page)?;
        let rx = f32::from(origin.x) + x_pt * k - f32::from(ws.origin.x);
        let ry = f32::from(origin.y) + (y_pt + h_pt * 0.5) * k - f32::from(ws.origin.y);
        let (w, h) = (f32::from(ws.size.width), f32::from(ws.size.height));
        (rx >= 0.0 && rx <= w && ry >= 0.0 && ry <= h).then_some(point(px(rx), px(ry)))
    }

    /// 2D scrolling that keeps the document point under `anchor` (from the workspace's top-left
    /// corner) fixed on both axes when the zoom changes (`#470`). Scales page-interior offsets by
    /// `after.scale / before.scale` without mixing the fixed inter-page gap into page height.
    pub(crate) fn flow_zoom_offset(
        &self,
        before: &WorkspaceContent,
        after: &WorkspaceContent,
        old: Point<Pixels>,
        ws: Bounds<Pixels>,
        anchor: Point<Pixels>,
    ) -> Point<Pixels> {
        let pages = self.display_page_sizes();
        let side_to_side = self.is_page_movement_side_to_side();
        let (view_x, view_y) = (f32::from(ws.size.width), f32::from(ws.size.height));
        let (ax, ay) = (f32::from(anchor.x), f32::from(anchor.y));
        let (old_x, old_y) = (f32::from(old.x), f32::from(old.y));
        let ratio = if before.scale > 0.0 { after.scale / before.scale } else { 1.0 };

        let (primary_place, before_gap, after_gap) = if side_to_side {
            (-old_x + ax, f32::from(before.slide_origin.x), f32::from(after.slide_origin.x))
        } else {
            (-old_y + ay, f32::from(before.slide_origin.y), f32::from(after.slide_origin.y))
        };
        let (at, _) = page_at(before, &pages, primary_place, side_to_side);
        let (before_left, before_top) = page_place(before, &pages, at, side_to_side);
        let (after_left, after_top) = page_place(after, &pages, at, side_to_side);

        let map_primary = |before_start: f32, after_start: f32, page_emu: i64| -> f32 {
            let local = primary_place - before_start;
            let before_len = (page_emu as f32 * before.scale).max(0.0);
            let after_len = (page_emu as f32 * after.scale).max(0.0);
            if local <= 0.0 {
                let frac = if before_gap > 0.0 { (primary_place / before_gap).clamp(0.0, 1.0) } else { 0.0 };
                frac * after_gap
            } else if local <= before_len || before_gap <= 0.0 {
                after_start + local * ratio
            } else {
                let gap_frac = ((local - before_len) / before_gap).clamp(0.0, 1.0);
                after_start + after_len + gap_frac * after_gap
            }
        };

        if side_to_side {
            let page_w = pages.get(at).map_or(0, |p| p.width);
            let after_x = map_primary(before_left, after_left, page_w);
            let x = -(after_x - ax).clamp(0.0, (f32::from(after.size.width) - view_x).max(0.0));
            let y = crate::shell::editor::zoom_axis_offset(
                ay, view_y, old_y, before_top, after_top, ratio, f32::from(after.size.height),
            );
            point(px(x), px(y))
        } else {
            let page_h = pages.get(at).map_or(0, |p| p.height);
            let after_y = map_primary(before_top, after_top, page_h);
            let y = -(after_y - ay).clamp(0.0, (f32::from(after.size.height) - view_y).max(0.0));
            let x = crate::shell::editor::zoom_axis_offset(
                ax, view_x, old_x, before_left, after_left, ratio, f32::from(after.size.width),
            );
            point(px(x), px(y))
        }
    }

    /// The workspace of a document: the pages near the view (the others
    /// are not built, so a long document scrolls fast), each with a shadow.
    pub(crate) fn render_document_workspace(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_web_layout_width();
        self.sync_docx_edited_box_resource();
        let entity = cx.entity();
        let content = self.workspace_content();
        let muted = cx.theme().muted;

        let split = self.doc_state().and_then(|s| s.split.map(|ratio| (ratio, s.split_scroll.clone())));
        let content_view = if let Some((ratio, split_scroll)) = split {
            let top_offset = if self.is_page_movement_side_to_side() {
                -f32::from(split_scroll.offset().x)
            } else {
                -f32::from(split_scroll.offset().y)
            };
            let bottom_offset = if self.is_page_movement_side_to_side() {
                -f32::from(self.workspace_scroll.offset().x)
            } else {
                -f32::from(self.workspace_scroll.offset().y)
            };
            let top_pages = content.map(|c| self.render_pages_at(c, top_offset, true, cx)).unwrap_or_default();
            let bottom_pages = content.map(|c| self.render_pages_at(c, bottom_offset, false, cx)).unwrap_or_default();
            let theme = cx.theme().clone();

            let top_container = if let Some(ws) = self.workspace_bounds {
                let available_h = (f32::from(ws.size.height) - 6.0).max(80.0);
                let top_h = (available_h * ratio).clamp(40.0, available_h - 40.0);
                div().h(px(top_h)).flex_none()
            } else {
                div().flex_1()
            };

            div()
                .flex()
                .flex_col()
                .size_full()
                .child(
                    top_container
                        .relative()
                        .w_full()
                        .min_h_0()
                        .overflow_hidden()
                        .child(
                            div()
                                .id("workspace-scroll-top")
                                .size_full()
                                .overflow_scroll()
                                .track_scroll(&split_scroll)
                                .when_some(content, |d, content| {
                                    d.child(
                                        div()
                                            .relative()
                                            .flex_none()
                                            .w(content.size.width)
                                            .h(content.size.height)
                                            .children(top_pages),
                                    )
                                }),
                        )
                        .when(self.dialog_is_modal(), |d| d.child(crate::shell::dialog::viewport_shield()))
                        .scrollbar(&split_scroll, ScrollbarAxis::Both),
                )
                .child(
                    div()
                        .id("doc-split-divider")
                        .flex_none()
                        .h(px(6.0))
                        .w_full()
                        .bg(rgb(0xe0e0e0))
                        .border_t_1()
                        .border_b_1()
                        .border_color(theme.border)
                        .cursor(crate::shell::cursor_place::CursorPlace::DividerUpDown.cursor())
                        .hover(|s| s.bg(rgb(0xd0d0d0)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, event: &MouseDownEvent, window, cx| {
                                cx.stop_propagation();
                                if event.click_count == 2 {
                                    this.toggle_document_split(cx);
                                    window.refresh();
                                } else {
                                    if let Some(state) = this.doc_state_mut() {
                                        state.split_dragging = true;
                                    }
                                }
                            }),
                        ),
                )
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .w_full()
                        .min_h_0()
                        .overflow_hidden()
                        .child(
                            BaseEditor::body_bounce("docx-body-bounce-0", &self.workspace_scroll, (&self.overscroll_x, &self.overscroll_y), div()
                                .id("workspace-scroll")
                                .size_full()
                                .overflow_scroll()
                                .no_bounce()
                                .track_scroll(&self.workspace_scroll)
                                .when_some(content, |d, content| {
                                    d.child(
                                        div()
                                            .relative()
                                            .flex_none()
                                            .w(content.size.width)
                                            .h(content.size.height)
                                            .children(bottom_pages),
                                    )
                                })),
                        )
                        .when(self.dialog_is_modal(), |d| d.child(crate::shell::dialog::viewport_shield()))
                        .scrollbar(&self.workspace_scroll, ScrollbarAxis::Both),
                )
        } else {
            let offset = if self.is_page_movement_side_to_side() {
                -f32::from(self.workspace_scroll.offset().x)
            } else {
                -f32::from(self.workspace_scroll.offset().y)
            };
            let pages = content.map(|content| self.render_pages_at(content, offset, false, cx)).unwrap_or_default();
            div()
                .relative()
                .size_full()
                .overflow_hidden()
                .child(
                    BaseEditor::body_bounce("docx-body-bounce-1", &self.workspace_scroll, (&self.overscroll_x, &self.overscroll_y), div()
                        .id("workspace-scroll")
                        .size_full()
                        .overflow_scroll()
                        .no_bounce()
                        .track_scroll(&self.workspace_scroll)
                        .when_some(content, |d, content| {
                            d.child(
                                div()
                                    .relative()
                                    .flex_none()
                                    .w(content.size.width)
                                    .h(content.size.height)
                                    .children(pages),
                            )
                        })),
                )
                .when(self.dialog_is_modal(), |d| d.child(crate::shell::dialog::viewport_shield()))
                .scrollbar(&self.workspace_scroll, ScrollbarAxis::Both)
        };

        div()
            .id("workspace")
            .key_context(if self.doc_state().is_some_and(|s| s.box_edit.is_some()) { ed::BOX_CONTEXT } else { ed::TEXT_CONTEXT })
            .track_focus(&self.focus_handle)
            .capture_key_down(cx.listener(Self::on_text_key))
            .map(|d| Self::text_actions(d, &mut *cx))

            // The wheel scrolls the pages; it turns none.
            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, window, cx| {
                if this.is_page_movement_side_to_side() {
                    let delta = match event.delta {
                        ScrollDelta::Lines(d) => -d.y * 120.0,
                        ScrollDelta::Pixels(d) => -f32::from(d.y),
                    };
                    let target_scroll = this.doc_pane_scroll();
                    let cur = -f32::from(target_scroll.offset().x);
                    this.scroll_flow_horizontal_to(cur + delta);
                    cx.notify();
                    window.refresh();
                    cx.stop_propagation();
                    return;
                }
                Self::on_workspace_scroll(this, event, window, cx);
            }))
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .bg(muted)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_docx_workspace_down))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.update_web_width_drag(f32::from(event.position.x), cx) {
                    return;
                }
                if this.doc_state().is_some_and(|s| s.split_dragging) {
                    if let Some(ws) = this.workspace_bounds {
                        let rel_y = (f32::from(event.position.y - ws.origin.y) / f32::from(ws.size.height)).clamp(0.1, 0.9);
                        if let Some(state) = this.doc_state_mut() {
                            state.split = Some(rel_y);
                        }
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, cx| {
                if this.end_web_width_drag(cx) {
                    return;
                }
                if this.doc_state().is_some_and(|s| s.split_dragging) {
                    if let Some(state) = this.doc_state_mut() {
                        state.split_dragging = false;
                    }
                    cx.notify();
                }
            }))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, cx| {
                this.end_web_width_drag(cx);
            }))
            .child(content_view)
            .children(self.render_loading(cx))
            .child(crate::shell::editor::wheel_zoom_listener(cx))
            .child(crate::shell::editor::bounds_observer(move |bounds, window, cx| {
                let changed = entity.update(cx, |this, cx| {
                    let mut changed = false;
                    if this.workspace_bounds != Some(bounds) {
                        this.workspace_bounds = Some(bounds);
                        this.sync_web_layout_width();
                        cx.notify();
                        changed = true;
                    }
                    if let Some(index) = this.doc_state_mut().and_then(|s| s.pending_page.take()) {
                        this.scroll_to_page(index, cx);
                        changed = true;
                    }
                    changed
                });
                if changed {
                    window.on_next_frame(move |window, _| window.refresh());
                }
            }))
    }

    /// Workspace background mouse down: click outside page on comment bubble focuses comment.
    fn on_docx_workspace_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.click_count == 1 {
            for index in 0..self.presentation().slides.len() {
                if let Some((x, y)) = self.page_point_pane(index, event.position, false) {
                    if let Some(comment_id) = self.comment_at_point(index, x, y) {
                        self.open_comments(window, cx);
                        self.focus_comment(comment_id, cx);
                        return;
                    }
                }
            }
        }
        self.on_workspace_down(event, window, cx);
    }

    /// The pages that are in view or next to it, placed in the content.
    #[allow(dead_code)]
    pub(crate) fn render_pages(&self, content: WorkspaceContent, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.render_pages_at(content, -f32::from(self.workspace_scroll.offset().y), false, cx)
    }

    fn render_pages_at(&self, content: WorkspaceContent, scroll_pos: f32, is_top: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let full_pages = self.page_sizes();
        let (pages, trims) = self.display_page_sizes_and_trims();
        let side_to_side = self.is_page_movement_side_to_side();
        let (first, to) = if side_to_side {
            let view_w = self.workspace_bounds.map_or(0.0, |ws| f32::from(ws.size.width));
            let from = scroll_pos - view_w / 2.0;
            let to = scroll_pos + view_w * 1.5;
            let (first, _) = page_at(&content, &pages, from, true);
            (first, to)
        } else {
            let view_h = self.workspace_bounds.map_or(0.0, |ws| f32::from(ws.size.height));
            let pane_view_h = if self.doc_split().is_some() { view_h / 2.0 } else { view_h };
            let from = scroll_pos - pane_view_h / 2.0;
            let to = scroll_pos + pane_view_h * 1.5;
            let (first, _) = page_at(&content, &pages, from, false);
            (first, to)
        };
        let scale = content.scale;
        let k = scale * EMU_PER_POINT as f32;
        let lines = self.flow_lines_arc();
        let selection = self.ordered_selection();
        let caret = self.text_selection().map(|(_, c)| c);
        // The caret while text is being composed: at its end, as Word shows it (the page has the composing text typed in and draws
        // it: `flow_layout::with_ime_text`).
        let caret = caret.map(|c| match &self.resources.ime_marked {
            Some((para, offset, text, _)) if *para == c.para && *offset == c.offset => ibis_doc_model::FlowPos::new(c.para, c.offset + text.chars().count()),
            _ => c,
        });
        let gridlines = self.gridlines_open;
        let (formatting_marks, formatting_marks_options) = self.marks_state();
        let web_layout = self.is_web_layout_mode();
        let can_hide_ws = self.can_hide_white_space();
        let hide_ws = self.is_white_space_hidden();
        let show_white_space = !hide_ws && !web_layout && !self.is_draft_mode();
        let flow_doc = self.flow().cloned();
        let flow_setup = self.presentation().flow.as_ref().map(|doc| doc.page);
        let gap = if side_to_side {
            f32::from(content.slide_origin.x)
        } else {
            f32::from(content.slide_origin.y)
        };
        let tip_key = if hide_ws { "docx.white-space.show-tooltip" } else { "docx.white-space.hide-tooltip" };
        let rule_color = crate::shell::palette::doc(if self.resources.dark_page { 0x555555 } else { 0xc6c6c6 });
        self.presentation()
            .slides
            .iter()
            .enumerate()
            .skip(first)
            .take_while(|(index, _)| {
                let (left, page_top) = page_place(&content, &pages, *index, side_to_side);
                if side_to_side { left < to } else { page_top < to }
            })
            .flat_map(|(index, slide)| {
                let (left, page_top) = page_place(&content, &pages, index, side_to_side);
                let size = pages[index];
                let full_size = full_pages.get(index).copied().unwrap_or(size);
                let (w, h) = (size.width as f32 * scale, size.height as f32 * scale);
                let full_h = full_size.height as f32 * scale;
                let top_trim_px = trims.get(index).copied().unwrap_or(0.0) * k;
                let shapes = slide.shapes.iter().map(|shape| {
                    // The page is drawn, not handled: it cannot be selected,
                    // moved or removed.
                    let frame = if matches!(shape.kind, ShapeKind::Page { .. }) {
                        EmuRect { x: 0, y: 0, ..shape.frame }
                    } else {
                        shape.frame
                    };
                    crate::render::shape_view::shape_element(shape, frame, scale, &self.resources, None)
                });
                let gridlines_element = gridlines.then(|| {
                    Self::render_page_gridlines(w, full_h, scale, flow_setup)
                });
                let formatting_marks_element = formatting_marks_options.any_visible(formatting_marks).then(|| {
                    Self::render_page_formatting_marks(&lines, index, flow_doc.as_deref(), formatting_marks, formatting_marks_options, w, full_h, k, &self.resources)
                });
                let insert_mode = self.doc_state().is_some_and(|s| s.draw_table_mode) || self.armed_kind().is_some();
                let selection_bar = if web_layout {
                    (crate::flow_layout::WEB_INNER_PAD_PT * k - 3.0).max(0.0)
                } else {
                    flow_setup.map_or(0.0, |p| (p.left + p.gutter) as f32 * scale)
                };
                let selection_bar_left = if web_layout { 3.0 } else { 0.0 };
                let caret_element = caret.filter(|_| !(self.shape_is_selected() || self.doc_state().is_some_and(|s| s.box_edit.is_some()))).and_then(|c| {
                    let line = Self::line_of(&lines, c)?;
                    let b = self.caret_box(&lines, c)?;
                    Some((line.vertical, b))
                }).filter(|(_, b)| b.0 == index).map(|(vertical, (_, x, y, h))| {
                    let caret_color = crate::shell::caret::color_over(self.flow().map(|d| crate::caret_backdrop::under_caret(d, caret.map_or(0, |c| c.para), caret.map_or(0, |c| c.offset), self.resources.dark_page)), ibis_doc_model::Rgb::WHITE);
                    let bar = if vertical { caret.and_then(|c| self.tate_chu_yoko_caret(&lines, c)).filter(|b| b.0 == index) } else { None };
                    let caret = if let Some((_, bx, by, bh)) = bar {
                        div().absolute().left(px(bx * k - 0.5)).top(px(by * k)).w(px(1.5)).h(px(bh * k)).bg(caret_color)
                    } else if vertical {
                        div().absolute().left(px(x * k)).top(px(y * k - 0.5)).w(px(h * k)).h(px(1.5)).bg(caret_color)
                    } else {
                        div().absolute().left(px(x * k - 0.5)).top(px(y * k)).w(px(1.5)).h(px(h * k)).bg(caret_color)
                    };
                    crate::shell::caret::element(caret,format!("doc:{index}:{x}:{y}:{h}"),self.focus_handle.clone()).into_any_element()
                });
                let extra_sel = self.doc_state().map(|s| s.extra_selections.clone()).unwrap_or_default().into_iter().flat_map(|r| self.selection_rects(&lines, index, Some(r), k)).collect::<Vec<_>>();
                let page_base = div()
                    .id(("page", index))
                    .absolute()
                    .left(px(left))
                    .top(px(page_top))
                    .w(px(w))
                    .h(px(h))
                    .when(hide_ws, |d| d.overflow_hidden())
                    .bg(crate::shell::palette::doc(if self.resources.dark_page { 0x262626 } else { 0xffffff }))
                    .when(show_white_space, |d| d.shadow_md())
                    .when(hide_ws, |d| d.border_l_1().border_r_1().border_color(crate::shell::palette::doc(if self.resources.dark_page { 0x444444 } else { 0xd0d0d0 })))
                    .when(!show_white_space && !hide_ws && !web_layout, |d| d.border_1().border_color(crate::shell::palette::doc(0xd0d0d0)))
                    .when(web_layout, |d| d.border_l_1().border_r_1().border_color(crate::shell::palette::doc(if self.resources.dark_page { 0x3a3a3a } else { 0xe2e4e8 })))
                    // The page is text to click into (Word's I beam over the body and the margins, K0142 T27); the left margin is the bar that
                    // selects lines. Shapes, links, a table's borders and the insert mode put their own place over it.
                    .cursor(CursorPlace::Text.cursor())
                    .when(!insert_mode, |d| d.child(div().id(("page-selection-bar", index)).absolute().left(px(selection_bar_left)).top_0().h_full().w(px(selection_bar)).cursor(CursorPlace::SelectionBar.cursor())));
                let page_element = if hide_ws {
                    page_base.child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px(-top_trim_px))
                            .w(px(w))
                            .h(px(full_h))
                            .children(shapes)
                            .children(gridlines_element)
                            .children(formatting_marks_element)
                            .children(self.table_border_guide(index, k, crate::shell::palette::doc(0x2b6cb0).into()))
                            .children(self.selection_rects(&lines, index, selection, k))
                            .children(self.touch_handle_elements(index, k))
                            .children(self.fit_text_indicator(&lines,index,k))
                            .children(self.text_box_overlay(index, k, cx))
                            .children(extra_sel)
                            .children(caret_element),
                    )
                } else {
                    page_base
                        .children(shapes)
                        .children(gridlines_element)
                        .children(formatting_marks_element)
                        .children(self.table_border_guide(index, k, crate::shell::palette::doc(0x2b6cb0).into()))
                        .children(self.selection_rects(&lines, index, selection, k))
                        .children(self.touch_handle_elements(index, k))
                        .children(self.fit_text_indicator(&lines,index,k))
                        .children(self.text_box_overlay(index, k, cx))
                        .children(extra_sel)
                        .children(caret_element)
                };
                let page_element = page_element
                    .when(self.link_hover,|d|d.cursor(CursorPlace::Link.cursor()))
                    .when_some(self.table_border_cursor(), |d, cursor| d.cursor(cursor))
                    // The insert mode of a shape or a table (the one cursor of the three screens).
                    .when(insert_mode, |d| d.cursor(crate::shell::insert_band::insert_cursor()))
                    .on_mouse_down(MouseButton::Right,cx.listener(move|e,event:&MouseDownEvent,w,cx|{
                        if let Some(pos)=e.page_point_pane(index,event.position,is_top).and_then(|(x,y)|e.doc_link_position_at_point(index,x,y)){
                            if let Some((a,b,_))=e.doc_link_range(pos){e.set_caret(a,false,cx);e.set_caret(b,true,cx);let entries=e.doc_hyperlink_menu();e.open_hyperlink_context(event.position,entries,w,cx);cx.stop_propagation();return;}
                        }
                        e.open_doc_body_popup(index,event.position,is_top,w,cx);
                        cx.stop_propagation();
                    }))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, window, cx| this.on_page_down(index, event, window, is_top, cx)))
                    .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| this.on_page_move(index, event, is_top, cx)))
                    .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, window, cx| {
                        if this.end_web_width_drag(cx) {
                            return;
                        }
                        if this.crop_pointer_up(cx) {
                            return;
                        }
                        if this.end_table_border_drag(true, cx) {
                            return;
                        }
                        if let Some(state) = this.doc_state_mut() {
                            state.dragging = false;
                        }
                        this.end_docx_ink(cx);
                        // A click (the mouse went up where it went down): what the press asked of the one decision (#366, `shape_click`).
                        let still=this.doc_state().and_then(|s|s.shape_drag.clone()).is_some_and(|d|d.still());
                        let clicked=this.doc_state_mut().and_then(|s|s.shape_click.take()).filter(|_|still);
                        // A plain click on the border of the box being edited ends the edit (a drag moves the box, text still in edit).
                        let border_click_exit=this.doc_state().and_then(|s|s.shape_drag.clone().filter(|d|d.is_move()&&d.still()&&s.box_edit.as_ref().is_some_and(|b|b.at==d.at))).is_some();
                        this.end_shape_drag(cx);
                        if border_click_exit {this.commit_box_edit(window,cx);}
                        if let Some((at,answer,point))=clicked {
                            use crate::shell::shape_click::ClickAnswer;
                            match answer {
                                ClickAnswer::Select|ClickAnswer::SelectMember=>{this.set_caret(at,false,cx);this.select_shape(at,&[]);}
                                ClickAnswer::SelectGroup|ClickAnswer::ToggleSelection=>{}
                                ClickAnswer::EditText=>{
                                    this.start_box_edit_at(at,Some(point),window,cx);
                                }
                            }
                        }
                        this.sync_text_box_panel(window, cx);
                        this.end_draw_table_with(Some(window), cx);
                        this.finish_doc_format_brush(cx);
                    }))
                    .into_any_element();

                let top_gap = (can_hide_ws && index == 0).then(|| {
                    div()
                        .id(if is_top { "page-gap-top-split" } else { "page-gap-top" })
                        .absolute()
                        .left(px(left))
                        .top(px(0.0))
                        .w(px(w))
                        .h(px(gap))
                        .flex()
                        .items_center()
                        .cursor(crate::shell::cursor_place::CursorPlace::DividerUpDown.cursor())
                        .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(crate::shell::i18n::text(tip_key)).build(window, cx))
                        .when(hide_ws, |d| d.child(div().w_full().h(px(1.0)).bg(rule_color)))
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            if event.click_count == 2 {
                                this.toggle_white_space(cx);
                            }
                        }))
                        .into_any_element()
                });

                let bottom_gap = (can_hide_ws && index + 1 < pages.len()).then(|| {
                    div()
                        .id((if is_top { "page-gap-split" } else { "page-gap" }, index))
                        .absolute()
                        .left(px(left))
                        .top(px(page_top + h))
                        .w(px(w))
                        .h(px(gap))
                        .flex()
                        .items_center()
                        .cursor(crate::shell::cursor_place::CursorPlace::DividerUpDown.cursor())
                        .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(crate::shell::i18n::text(tip_key)).build(window, cx))
                        .when(hide_ws, |d| d.child(div().w_full().h(px(1.0)).bg(rule_color)))
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            if event.click_count == 2 {
                                this.toggle_white_space(cx);
                            }
                        }))
                        .into_any_element()
                });

                // K0261 (R16–R19, D7, D8): left & right edge drag handles for continuous Web Layout width adjustment.
                // Placed outside the body text and selection bar (8 px outside, 2 px inside) and absent in Print/other layouts.
                let make_web_edge = |side: crate::view_mode::WebResizeSide, id: &'static str, edge_x: f32, cx: &mut Context<Self>| {
                    let dragging_this = self.doc_state().and_then(|s| s.web_width_drag).is_some_and(|d| d.side == side);
                    let d = div()
                        .id(id)
                        .absolute()
                        .left(px(edge_x))
                        .top(px(page_top))
                        .w(px(10.0))
                        .h(px(h))
                        .cursor(CursorPlace::DividerLeftRight.cursor())
                        .when(dragging_this, |el| el.bg(crate::shell::palette::doc(0x3b82f6).opacity(0.28)))
                        .hover(|s| s.bg(crate::shell::palette::doc(0x3b82f6).opacity(0.22)))
                        .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            if event.click_count == 2 {
                                this.set_web_layout_width_preset(crate::shell::settings::WebLayoutWidth::Standard, window, cx);
                            } else {
                                this.begin_web_width_drag(side, f32::from(event.position.x), cx);
                            }
                        }));
                    #[cfg(all(feature = "scenarios", any(target_os = "macos", target_os = "linux", windows)))]
                    let d = d.child(crate::shell::scenario::button_probe::probe_child(id));
                    d.into_any_element()
                };
                let web_left_id = if is_top { "web-layout-resize-left-top" } else { "web-layout-resize-left" };
                let web_right_id = if is_top { "web-layout-resize-right-top" } else { "web-layout-resize-right" };
                let web_left_handle = (web_layout && !insert_mode && index == 0).then(|| {
                    make_web_edge(crate::view_mode::WebResizeSide::Left, web_left_id, (left - 8.0).max(0.0), cx)
                });
                let web_right_handle = (web_layout && !insert_mode && index == 0).then(|| {
                    make_web_edge(crate::view_mode::WebResizeSide::Right, web_right_id, (left + w - 2.0).min((f32::from(content.size.width) - 10.0).max(0.0)), cx)
                });

                top_gap
                    .into_iter()
                    .chain(std::iter::once(page_element))
                    .chain(bottom_gap)
                    .chain(web_left_handle)
                    .chain(web_right_handle)
            })
            .collect()
    }

    fn page_origin_from(&self, content: &WorkspaceContent, ws: Bounds<Pixels>, sizes: &[EmuSize], top_trim_pt: f32, index: usize, is_top: bool) -> (Point<Pixels>, f32) {
        let (left, top) = page_place(content, sizes, index, self.is_page_movement_side_to_side());
        let k = content.scale * EMU_PER_POINT as f32;
        let top_trim_px = top_trim_pt * k;
        if let Some(ratio) = self.doc_split() {
            let available_h = (f32::from(ws.size.height) - 6.0).max(80.0);
            let top_h = (available_h * ratio).clamp(40.0, available_h - 40.0);
            let (pane_origin, scroll_offset) = if is_top {
                (ws.origin, self.doc_state().map(|s| s.split_scroll.offset()).unwrap_or_default())
            } else {
                (point(ws.origin.x, ws.origin.y + px(top_h + 6.0)), self.workspace_scroll.offset())
            };
            (pane_origin + scroll_offset + point(px(left), px(top - top_trim_px)), k)
        } else {
            (ws.origin + self.workspace_scroll.offset() + point(px(left), px(top - top_trim_px)), k)
        }
    }

    /// The top-left corner of page `index` in the window for a pane, and pixels per point (DOCX-VIEW-019).
    /// When Print Layout hides white space (#468), shifts the origin up by the page's trimmed top margin so full-page
    /// point coordinates `(x_pt, y_pt)` map directly to the visible clipped content.
    pub(crate) fn page_origin_pane(&self, index: usize, is_top: bool) -> Option<(Point<Pixels>, f32)> {
        let content = self.workspace_content()?;
        let ws = self.workspace_bounds?;
        let (sizes, trims) = self.display_page_sizes_and_trims();
        let top_trim_pt = trims.get(index).copied().unwrap_or(0.0);
        Some(self.page_origin_from(&content, ws, &sizes, top_trim_pt, index, is_top))
    }

    /// The top-left corner of page `index` in the window, and pixels per point.
    /// Whether `point` (the window's) is on one of the pages, not on the grey around them (K0091).
    pub(crate) fn doc_tap_on_page(&self, point: Point<Pixels>) -> bool {
        let (Some(content), Some(ws)) = (self.workspace_content(), self.workspace_bounds) else { return false };
        let points_per_emu = 72.0 / ibis_doc_model::EMU_PER_INCH as f32;
        let (sizes, trims) = self.display_page_sizes_and_trims();
        sizes.iter().enumerate().any(|(index, size)| {
            let top_trim_pt = trims.get(index).copied().unwrap_or(0.0);
            let (origin, k) = self.page_origin_from(&content, ws, &sizes, top_trim_pt, index, false);
            let top_trim = top_trim_pt * k;
            let (w, h) = (size.width as f32 * points_per_emu * k, size.height as f32 * points_per_emu * k);
            let (x, y) = (f32::from(point.x) - f32::from(origin.x), f32::from(point.y) - f32::from(origin.y) - top_trim);
            x >= 0.0 && y >= 0.0 && x <= w && y <= h
        })
    }

    pub fn page_origin(&self, index: usize) -> Option<(Point<Pixels>, f32)> {
        self.page_origin_pane(index, false)
    }

    /// Nearest text position in the document for a window drop coordinate (including margins,
    /// inter-page gaps, and points outside/below the pages, K0230 R2 / T1-T2).
    pub fn doc_drop_pos_at(&self, position: Point<Pixels>) -> Option<ibis_doc_model::FlowPos> {
        let (sizes, trims) = self.display_page_sizes_and_trims();
        let is_top = self.doc_split().zip(self.workspace_bounds).is_some_and(|(ratio, ws)| {
            let available_h = (f32::from(ws.size.height) - 6.0).max(80.0);
            let top_h = (available_h * ratio).clamp(40.0, available_h - 40.0);
            f32::from(position.y - ws.origin.y) < top_h
        });
        let points_per_emu = 72.0 / ibis_doc_model::EMU_PER_INCH as f32;
        let (px_x, px_y) = (f32::from(position.x), f32::from(position.y));
        let mut best: Option<(f32, usize, f32, f32)> = None;
        if let (Some(content), Some(ws)) = (self.workspace_content(), self.workspace_bounds) {
            for (index, size) in sizes.iter().enumerate() {
                let top_trim_pt = trims.get(index).copied().unwrap_or(0.0);
                let (origin, k) = self.page_origin_from(&content, ws, &sizes, top_trim_pt, index, is_top);
                let k = k.max(1e-6);
                let (ox, oy) = (f32::from(origin.x), f32::from(origin.y));
                let vis_oy = oy + top_trim_pt * k;
                let (pw, ph) = (size.width as f32 * points_per_emu * k, size.height as f32 * points_per_emu * k);
                let dx = if px_x < ox { ox - px_x } else if px_x > ox + pw { px_x - (ox + pw) } else { 0.0 };
                let dy = if px_y < vis_oy { vis_oy - px_y } else if px_y > vis_oy + ph { px_y - (vis_oy + ph) } else { 0.0 };
                let dist2 = dx * dx + dy * dy;
                if best.is_none_or(|b| dist2 < b.0) {
                    best = Some((dist2, index, (px_x - ox) / k, (px_y - oy) / k));
                }
            }
        }
        if let Some((_, page, x_pt, y_pt)) = best
            && let Some(pos) = if self.is_header_footer_editing() {
                self.position_at(page, x_pt, y_pt)
            } else {
                self.position_at_body(page, x_pt, y_pt)
            }
        {
            return Some(pos);
        }
        self.text_selection().map(|(_, caret)| caret).or_else(|| {
            self.flow().and_then(|d| {
                d.body.iter().find_map(|b| match b {
                    ibis_doc_model::Block::Paragraph(p) => Some(ibis_doc_model::FlowPos::new(p.id, 0)),
                    _ => None,
                })
            })
        })
    }

    /// Visible viewport size in EMU for capping dropped inline pictures (K0230 §2 / R4 / T5).
    pub fn doc_visible_emu_size(&self) -> Option<(i64, i64)> {
        let ws = self.workspace_bounds?;
        let content = self.workspace_content()?;
        let scale = content.scale.max(1e-9);
        Some(((f32::from(ws.size.width) / scale) as i64, (f32::from(ws.size.height) / scale) as i64))
    }

    /// Scroll so the band `y`..`y + h` (points) of page `index` is in view.
    pub fn scroll_into_view(&mut self, index: usize, y: f32, h: f32, cx: &mut Context<Self>) {
        let (Some(content), Some(ws)) = (self.workspace_content(), self.workspace_bounds) else { return };
        let k = content.scale * EMU_PER_POINT as f32;
        if self.is_page_movement_side_to_side() {
            let pages = self.display_page_sizes();
            let (left, _) = page_place(&content, &pages, index, true);
            let page_w = pages.get(index).map_or(0.0, |p| p.width as f32 * content.scale);
            let target_scroll = self.doc_pane_scroll();
            let view_left = -f32::from(target_scroll.offset().x);
            let view_w = f32::from(ws.size.width);
            if left < view_left {
                self.scroll_flow_horizontal_to(left - SIDE_MARGIN);
            } else if left + page_w > view_left + view_w {
                self.scroll_flow_horizontal_to(left + page_w - view_w + SIDE_MARGIN);
            }
            return;
        }
        let top_trim = self.page_top_trim_pt(index);
        let top = page_place(&content, &self.display_page_sizes(), index, false).1 + (y - top_trim) * k;
        let bottom = top + h * k;
        let target_scroll = self.doc_pane_scroll();
        let view_top = -f32::from(target_scroll.offset().y);
        let view_h = self.scroll_view_height(ws);
        // The room left beside what is shown, less where the view is not high enough for both (else the scroll that brings one end in takes the other out).
        let room = if h * k <= view_h { LINE_SCROLL.min(view_h - h * k) } else { LINE_SCROLL };
        if top < view_top {
            self.scroll_flow_to(top - room);
        } else if bottom > view_top + view_h {
            self.scroll_flow_to(bottom - view_h + room);
        }
        cx.notify();
    }

    /// The height a scroll brings things into, in pixels: the document's area, half of it when it is split.
    fn scroll_view_height(&self, ws: Bounds<Pixels>) -> f32 {
        let height = f32::from(ws.size.height);
        if self.doc_split().is_some() { height / 2.0 } else { height }
    }

    /// The same in the points of a page as it is drawn now.
    pub(crate) fn scroll_view_height_pt(&self) -> Option<f32> {
        let (content, ws) = (self.workspace_content()?, self.workspace_bounds?);
        Some(self.scroll_view_height(ws) / (content.scale * EMU_PER_POINT as f32))
    }

    /// Whether the height `y` (points) of page `index` is on the screen now, in the pane being edited.
    pub(crate) fn page_point_in_view(&self, index: usize, y: f32) -> bool {
        let is_top = self.doc_split_active();
        let (Some((origin, k)), Some(ws)) = (self.page_origin_pane(index, is_top), self.workspace_bounds) else { return false };
        let (top, bottom) = (f32::from(ws.origin.y), f32::from(ws.origin.y + ws.size.height));
        (top..=bottom).contains(&(f32::from(origin.y) + y * k))
    }

    /// Where on page `index` a window point is, in points.
    pub(crate) fn page_point_pane(&self, index: usize, position: Point<Pixels>, is_top: bool) -> Option<(f32, f32)> {
        let (origin, k) = self.page_origin_pane(index, is_top)?;
        Some((f32::from(position.x - origin.x) / k, f32::from(position.y - origin.y) / k))
    }

    #[allow(dead_code)]
    fn page_point(&self, index: usize, position: Point<Pixels>) -> Option<(f32, f32)> {
        self.page_point_pane(index, position, false)
    }

    /// A click or drag of the mouse; with ⌘ it adds a range to the selection (Word's
    /// 離れた範囲の選択) instead of replacing it.
    /// The menu of a right click in the body: Word's body menu, and for a shape, a picture or a text box that is selected (or whose text is
    /// being edited) 図形の書式設定… first (K0027), which opens the 図形の書式 pane.
    pub fn doc_popup_entries(&self) -> Vec<crate::shell::chrome::MenuEntry> {
        let mut entries = self.doc_body_popup_entries();
        if self.selected_doc_chart().is_some() {
            entries.insert(0, crate::shell::chrome::MenuEntry::Separator);
            entries.insert(
                0,
                crate::shell::chrome::MenuItem::tr("pptx.chart.data")
                    .icon("edit_note")
                    .disabled(!self.can_edit_doc_chart())
                    .on(|e, w, cx| e.open_doc_chart_panel(w, cx))
                    .into(),
            );
        }
        let on_shape = self.doc_state().is_some_and(|s| s.box_edit.is_some())
            || self.selected_document_objects().iter().any(|o| matches!(o, crate::shell::menu_context::ObjectKind::Shape | crate::shell::menu_context::ObjectKind::Picture));
        if on_shape {
            entries.insert(0, crate::shell::chrome::MenuEntry::Separator);
            entries.insert(0, crate::shell::shape_format_pane::shape_format_menu_item(|e, w, cx| e.open_doc_shape_format(w, cx)));
        }
        entries
    }

    /// A right click in the text of page `index` (the window's `position`): the caret goes where it was clicked unless
    /// that is inside the selection, and Word's menu (cut, copy, paste, font, paragraph, bullets, link, comment) opens there.
    pub(crate) fn open_doc_body_popup(&mut self, index: usize, position: Point<Pixels>, is_top: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.set_doc_split_active(is_top);
        self.focus_handle.focus(window, cx);
        // K0027: a right click on a shape, a picture or a text box (on it, on the hand band of a selected one, or in the text of the box
        // being edited) keeps or makes it the selection, and its menu has 図形の書式設定… first.
        let point = self.page_point_pane(index, position, is_top);
        let on_shape = point.is_some_and(|(x, y)| self.select_shape_for_menu(index, x, y, is_top, cx));
        if !on_shape
            && let Some((x, y)) = point
            && let Some(pos) = self.position_at(index, x, y)
            && !self.selection_contains(pos)
        {
            self.set_caret(pos, false, cx);
            // K0116: a long press on a touch screen with nothing selected selects the word under the finger (its knobs come with it) and opens the menu as it does.
            if self.right_click_is_a_finger() {
                let (a, b) = self.word_at(pos);
                if a != b {
                    self.set_caret(a, false, cx);
                    self.set_caret(b, true, cx);
                }
            }
        }
        let entries = self.doc_popup_entries();
        if !entries.is_empty() {
            self.open_hyperlink_context(position, entries, window, cx);
        }
    }

    pub(super) fn on_page_down(&mut self, index: usize, event: &MouseDownEvent, window: &mut Window, is_top: bool, cx: &mut Context<Self>) {
        let adding = crate::shell::selection_handles::toggles_selection(event.modifiers) && !event.modifiers.shift;
        let kept = if adding { self.selection_ranges() } else { Vec::new() };
        let following = event.click_count == 1 && self.page_point_pane(index, event.position, is_top).and_then(|(x, y)| self.doc_link_position_at_point(index, x, y)).is_some();
        self.on_page_down_one(index, event, window, is_top, cx);
        // (A press that follows a link goes there. One that left the selection where it was, on a table's border or a comment, adds nothing to it, and one that took a shape leaves the text.)
        if !kept.is_empty() && !following && !self.shape_is_selected() && self.selection_ranges() != kept {
            if let Some(state) = self.doc_state_mut() {
                state.extra_selections = kept;
            }
        }
    }

    fn on_page_down_one(&mut self, index: usize, event: &MouseDownEvent, window: &mut Window, is_top: bool, cx: &mut Context<Self>) {
        cx.stop_propagation();
        // A press outside the picture's crop frame keeps the crop (the handles and the picture take their own presses).
        if self.is_crop_mode() {
            self.finish_crop_mode(true, cx);
            self.sync_picture_crop_fields(window, cx);
        }
        self.set_doc_split_active(is_top);
        if self.doc_state().is_some_and(|s| s.box_edit.is_some()) {
            self.commit_box_edit(window, cx);
        }
        self.focus_handle.focus(window, cx);
        let Some((x, y)) = self.page_point_pane(index, event.position, is_top) else { return };
        if event.click_count == 1 {
            if let Some(comment_id) = self.comment_at_point(index, x, y) {
                self.open_comments(window, cx);
                self.focus_comment(comment_id, cx);
                return;
            }
        }
        if event.click_count == 1 && self.begin_docx_ink(index, x, y, cx) {
            return;
        }
        // A press on a table's column or row border drags the border (#355); the press is not a selection. With Ctrl it does on Windows and Linux as well (the columns after it share the change,
        // `BorderDragMode`); on a Mac ⌘ and ⌃ are not the drag's.
        if event.click_count == 1 && !event.modifiers.platform && !(cfg!(target_os = "macos") && event.modifiers.control) && self.begin_table_border_drag(index, is_top, x, y, crate::table_border::BorderDragMode::of(event.modifiers.shift, event.modifiers.control), cx) {
            return;
        }
        if event.click_count == 1 && self.begin_draw_table_at(index, x, y, Some(event.position), cx) {
            return;
        }
        let additive = crate::shell::selection_handles::additive(event.modifiers);
        if let Some(state) = self.doc_state_mut() {
            state.shape_click = None;
        }
        // A double click's second press on a floating shape: the one decision of a click on a shape (#366, `shape_click`).
        if event.click_count >= 2
            && self.doc_shape_click(index, x, y, event.position, event.click_count, additive).is_some_and(|(_, a)| a == crate::shell::shape_click::ClickAnswer::EditText)
            && self.begin_box_edit_or_handle(index, x, y, window, cx)
        {
            self.sync_text_box_panel(window, cx);
            return;
        }
        // The copy key may begin a copy's drag (Word reads it at the press, #478): an unselected shape is added to the selection now, a selected one
        // is taken off only if the mouse goes up without moving.
        let copy_key = crate::shell::shape_gesture::is_copy_key(&event.modifiers);
        // A handle of the selected shape takes the press with Shift too (Shift keeps a line's angle, a shape's proportions, #478).
        let on_handle = event.click_count == 1 && self.text_box_handle_at(index, x, y).is_some();
        if let Some(state) = self.doc_state_mut() {
            state.unselect_on_click = None;
        }
        if event.click_count == 1 && additive && copy_key && let Some((at, _, _)) = self.floating_text_box_at(index, x, y) {
            let selected = self.selected_flow_shapes().contains(&at) || self.selected_text_box_frame().is_some_and(|(_, _, a, _)| a == at);
            if selected {
                if let Some(state) = self.doc_state_mut() {
                    state.unselect_on_click = Some((index, x, y));
                }
            } else {
                self.shift_click_shape(index, x, y, cx);
            }
        } else if event.click_count == 1 && additive && !on_handle && self.shift_click_shape(index, x, y, cx) {
            // Shift-click on a shape adds/toggles it in the multi-shape selection.
            self.sync_text_box_panel(window, cx);
            return;
        }
        self.shape_edit.copy_at_press = copy_key;
        // A press on a floating text box selects it and moves it with the mouse.
        if event.click_count == 1 && (!additive || copy_key || on_handle) {
            // The frame of a selected shape takes a press on the test its hand cursor uses (`border_region`, K0015): a press 1 px
            // outside the rectangle drags it as one inside does; the drag keeps the point really pressed.
            let k = self.page_origin_pane(index, is_top).map_or(1.0, |(_, k)| k);
            let slop = crate::shell::selection_handles::BORDER_SLOP_PX / k;
            let inside = (self.floating_text_box_at(index, x, y).is_none() && self.shape_is_selected())
                .then(|| self.all_selected_shapes().into_iter().find(|(page, f, _, _)| *page == index && crate::shell::selection_handles::on_border(*f, 0, (x, y), slop)))
                .flatten()
                .map(|(_, (fx, fy, fw, fh), _, _)| (x.clamp(fx, fx + fw), y.clamp(fy, fy + fh)));
            let (hx, hy) = inside.unwrap_or((x, y));
            // What the click does if the mouse goes up without moving, asked before the press selects (#366, `shape_click`).
            // (With the copy key or Shift it only changes the selection: the release does not go into the text, #478.)
            let answer = self.doc_shape_click(index, x, y, event.position, 1, additive);
            if self.begin_shape_drag(index, hx, hy, cx) {
                if let (Some((at, answer)), Some(state)) = (answer, self.doc_state_mut()) {
                    state.shape_click = Some((at, answer, (x, y)));
                }
                if inside.is_some()
                    && let Some(drag) = self.doc_state_mut().and_then(|s| s.shape_drag.as_mut())
                {
                    drag.drag.start = point(px(x), px(y));
                }
                self.sync_text_box_panel(window, cx);
                return;
            }
        }
        if self.shape_is_selected() {
            self.clear_shape_selection();
            cx.notify();
        }
        let Some(pos) = self.position_at(index, x, y) else { return };
        // ⌘-click follows a link to its bookmark (a table of contents' entry).
        if event.click_count==1 && !event.modifiers.shift {
            if let Some(link_pos)=self.doc_link_position_at_point(index,x,y){if self.follow_link(link_pos,cx){return;}}
        }
        if event.click_count == 1 {
            if self.toggle_checkbox_at(pos, cx) || self.cycle_dropdown_item_at(pos, cx) || self.step_date_picker_at(pos, 1, cx) {
                self.set_caret(pos, false, cx);
                return;
            }
            if self.is_picture_control_at(pos) {
                self.set_caret(pos, false, cx);
                return;
            }
            if pos.offset > 0 && self.is_picture_control_at(ibis_doc_model::FlowPos::new(pos.para, pos.offset - 1)) {
                self.set_caret(ibis_doc_model::FlowPos::new(pos.para, pos.offset - 1), false, cx);
                return;
            }
        }
        if event.click_count == 2 && !event.modifiers.shift && self.double_click_header_footer(pos, y, cx) {
            return;
        }
        if event.click_count == 2 {
            let (a, b) = self.word_at(pos);
            self.set_caret(a, false, cx);
            self.set_caret(b, true, cx);
            return;
        }
        if event.click_count >= 3 {
            let len = ibis_doc_model::flow_command::paragraph(self.flow().map(|d| d.as_ref()).unwrap_or(&FlowDocument::default()), pos.para).map_or(0, |p| p.len());
            self.set_caret(ibis_doc_model::FlowPos::new(pos.para, 0), false, cx);
            self.set_caret(ibis_doc_model::FlowPos::new(pos.para, len), true, cx);
            return;
        }
        self.set_caret(pos, event.modifiers.shift, cx);
        if event.click_count == 1 && !event.modifiers.shift {
            if let Some(doc) = self.flow() {
                if let Some(c_id) = ibis_doc_model::flow_command::comment_at_pos(doc, pos) {
                    let parent_id = doc.comments.iter().find(|c| c.id == c_id).and_then(|c| c.parent).unwrap_or(c_id);
                    if !self.sidebar_open || self.doc_state().is_some_and(|s| s.comments.is_none()) {
                        self.open_comments(window, cx);
                    }
                    if let Some(c) = self.doc_state_mut().and_then(|s| s.comments.as_mut()) {
                        c.active = Some(parent_id.to_string());
                    }
                }
            }
        }
        if let Some(state) = self.doc_state_mut() {
            state.dragging = true;
            state.goal_x = None;
            state.cell_end = None;
        }
        self.note_cell_end(index, x, true);
    }

    fn on_page_move(&mut self, index: usize, event: &MouseMoveEvent, is_top: bool, cx: &mut Context<Self>) {
        if self.update_web_width_drag(f32::from(event.position.x), cx) {
            return;
        }
        self.update_link_hover(event,cx);
        if let Some((x, y)) = self.page_point_pane(index, event.position, is_top)
            && self.table_border_moved(index, is_top, x, y, event.pressed_button == Some(MouseButton::Left), event.modifiers.alt, crate::table_border::BorderDragMode::of(event.modifiers.shift, event.modifiers.control), cx)
        {
            return;
        }
        if self.crop_pointer_move(event.position, event.pressed_button == Some(MouseButton::Left), cx) {
            return;
        }
        if self.doc_state().and_then(|s| s.docx_ink.as_ref()).is_some_and(|i| i.active_stroke.is_some() || i.lasso_rect.is_some()) {
            if event.pressed_button == Some(MouseButton::Left) {
                if let Some((x, y)) = self.page_point_pane(index, event.position, is_top) {
                    self.drag_docx_ink(index, x, y, cx);
                }
            } else {
                self.end_docx_ink(cx);
            }
            return;
        }
        if self.doc_state().is_some_and(|s| s.draw_box.is_some()) {
            if event.pressed_button == Some(MouseButton::Left) {
                if let Some((x, y)) = self.page_point_pane(index, event.position, is_top) {
                    self.drag_draw_table_at(x, y, Some(event.position), cx);
                }
            } else if let Some(state) = self.doc_state_mut() {
                state.draw_box = None;
            }
            return;
        }
        if self.doc_state().is_some_and(|s| s.shape_drag.is_some()) {
            if event.pressed_button == Some(MouseButton::Left) {
                if let Some((x, y)) = self.page_point_pane(index, event.position, is_top) {
                    self.drag_shape(x, y, cx);
                }
            } else if let Some(state) = self.doc_state_mut() {
                state.shape_drag = None;
            }
            return;
        }
        if !self.doc_state().is_some_and(|s| s.dragging) {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            if let Some(state) = self.doc_state_mut() {
                state.dragging = false;
            }
            return;
        }
        let Some((x, y)) = self.page_point_pane(index, event.position, is_top) else { return };
        if let Some(pos) = self.position_at(index, x, y) {
            self.set_caret(pos, true, cx);
            self.note_cell_end(index, x, false);
        }
    }

    /// The selection's boxes on page `index` (pixels in the page).
    fn selection_rects(&self, lines: &[ed::LineGeom], index: usize, selection: Option<(ibis_doc_model::FlowPos, ibis_doc_model::FlowPos)>, k: f32) -> Vec<AnyElement> {
        self.selection_boxes(lines, index, selection)
            .into_iter()
            .map(|(x, y, w, h)| div().absolute().left(px(x * k)).top(px(y * k)).w(px(w * k)).h(px(h * k)).bg(hsla(0.6, 0.8, 0.5, 0.25)).into_any_element())
            .collect()
    }

    /// The selection's boxes on page `index`: x, y, width and height in points from the page's top left.
    pub(crate) fn selection_boxes(&self, lines: &[ed::LineGeom], index: usize, selection: Option<(ibis_doc_model::FlowPos, ibis_doc_model::FlowPos)>) -> Vec<(f32, f32, f32, f32)> {
        // K0224: the cells the selection covers are painted whole (`selection_cell_boxes`, the one place that makes them), their text is not painted again.
        let (mut out, in_cells) = if selection.is_some() && selection == self.ordered_selection() {
            let (open, options) = self.marks_state();
            self.selection_cell_boxes(index, options.is_paragraph_marks_visible(open)).unwrap_or_default()
        } else {
            (Vec::new(), Vec::new())
        };
        let Some((start, end)) = selection.filter(|(a, b)| a != b) else { return out };
        let Some(doc) = self.flow() else { return out };
        // Paragraphs from the start's to the end's, in reading order.
        let mut ids: Vec<u32> = Vec::new();
        // limit-ok: tables nest at most ibis_doc_model::MAX_TABLE_NESTING (64) levels in a document that is read or made, so this walk of cells inside cells is at most that deep
        fn walk(blocks: &[Block], out: &mut Vec<u32>) {
            for b in blocks {
                match b {
                    Block::Paragraph(p) => out.push(p.id),
                    Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).for_each(|c| walk(&c.blocks, out)),
                }
            }
        }
        walk(&doc.body, &mut ids);
        walk(&doc.header, &mut ids);
        walk(&doc.footer, &mut ids);
        let (Some(i), Some(j)) = (ids.iter().position(|&p| p == start.para), ids.iter().position(|&p| p == end.para)) else { return out };
        let span = &ids[i.min(j)..=i.max(j)];
        for line in lines.iter().filter(|l| l.page == index && span.contains(&l.para) && !in_cells.contains(&l.para)) {
            let lo = if line.para == start.para { start.offset } else { 0 };
            let hi = if line.para == end.para { end.offset } else { usize::MAX };
            // A line laid out in another order than the text's (K0129: a right to left paragraph, a line of mixed directions): the characters selected may be apart on it, so
            // the selection is a box over each stretch of them that touch (as Word), not one box from the leftmost stop to the rightmost.
            if let Some(boxes) = line.boxes.as_ref().filter(|_| !line.vertical) {
                for (a, b) in selected_stretches(boxes, lo, hi, line.stops.last().map(|s| s.1)) {
                    out.push((line.x + a, line.y, b - a, line.h));
                }
                continue;
            }
            let inside: Vec<f32> = line.stops.iter().filter(|(o, _)| *o >= lo && *o <= hi).map(|(_, x)| *x).collect();
            let (Some(a), Some(b)) = (inside.iter().copied().reduce(f32::min), inside.iter().copied().reduce(f32::max)) else { continue };
            // A paragraph mark selected shows as a little extra.
            let b = if hi == usize::MAX || line.para != end.para && line.stops.last().is_some_and(|s| s.1 == b) { b + ed::CELL_END_MARK } else { b };
            if b - a < 0.1 {
                continue;
            }
            if line.vertical {
                out.push((line.x, line.y + a, line.h, b - a));
            } else {
                out.push((line.x + a, line.y, b - a, line.h));
            }
        }
        out
    }

    /// The document's keys (see `editing::key_bindings`).
    fn text_actions(d: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        macro_rules! mv {
            ($d:expr, $action:ty, $how:expr, $extend:expr) => {
                $d.on_action(cx.listener(|this, _: &$action, _, cx| this.move_caret($how, $extend, cx)))
            };
        }
        let d = mv!(d, ed::MoveLeft, Move::Left, false);
        let d = mv!(d, ed::MoveRight, Move::Right, false);
        let d = mv!(d, ed::MoveUp, Move::Up, false);
        let d = mv!(d, ed::MoveDown, Move::Down, false);
        let d = mv!(d, ed::SelectLeft, Move::Left, true);
        let d = mv!(d, ed::SelectRight, Move::Right, true);
        let d = mv!(d, ed::SelectUp, Move::Up, true);
        let d = mv!(d, ed::SelectDown, Move::Down, true);
        let d = mv!(d, ed::WordLeft, Move::WordLeft, false);
        let d = mv!(d, ed::WordRight, Move::WordRight, false);
        let d = mv!(d, ed::SelectWordLeft, Move::WordLeft, true);
        let d = mv!(d, ed::SelectWordRight, Move::WordRight, true);
        let d = mv!(d, ed::LineStart, Move::LineStart, false);
        let d = mv!(d, ed::LineEnd, Move::LineEnd, false);
        let d = mv!(d, ed::SelectLineStart, Move::LineStart, true);
        let d = mv!(d, ed::SelectLineEnd, Move::LineEnd, true);
        let d = mv!(d, ed::DocumentStart, Move::DocumentStart, false);
        let d = mv!(d, ed::DocumentEnd, Move::DocumentEnd, false);
        let d = mv!(d, ed::SelectDocumentStart, Move::DocumentStart, true);
        let d = mv!(d, ed::SelectDocumentEnd, Move::DocumentEnd, true);
        macro_rules! page {
            ($d:expr, $action:ty, $sign:expr, $extend:expr) => {
                $d.on_action(cx.listener(|this, _: &$action, window, cx| {
                    // The lines of a screen: the window's height over a line of the zoom's size.
                    let lines = ((f32::from(window.viewport_size().height) / (16.0 * this.zoom.unwrap_or(1.0).max(0.25))).max(5.0) as i32 - 2).max(3);
                    this.move_caret(Move::Page($sign * lines), $extend, cx)
                }))
            };
        }
        let d = page!(d, ed::PageUp, -1, false);
        let d = page!(d, ed::PageDown, 1, false);
        let d = page!(d, ed::SelectPageUp, -1, true);
        let d = page!(d, ed::SelectPageDown, 1, true);
        d.on_action(cx.listener(|this, _: &ed::DeleteWordBackward, _, cx| this.delete_word(false, cx)))
            .on_action(cx.listener(|this, _: &ed::DeleteWordForward, _, cx| this.delete_word(true, cx)))
            .on_action(cx.listener(|this, _: &ed::LineSpacingSingle, _, cx| this.set_line_spacing_multiple(240, cx)))
            .on_action(cx.listener(|this, _: &ed::LineSpacingOneAndHalf, _, cx| this.set_line_spacing_multiple(360, cx)))
            .on_action(cx.listener(|this, _: &ed::LineSpacingDouble, _, cx| this.set_line_spacing_multiple(480, cx)))
            .on_action(cx.listener(|this, _: &ed::ApplyHeading1, _, cx| this.apply_named_style(Some("heading 1"), cx)))
            .on_action(cx.listener(|this, _: &ed::ApplyHeading2, _, cx| this.apply_named_style(Some("heading 2"), cx)))
            .on_action(cx.listener(|this, _: &ed::ApplyHeading3, _, cx| this.apply_named_style(Some("heading 3"), cx)))
            .on_action(cx.listener(|this, _: &ed::ApplyNormalStyle, _, cx| this.apply_named_style(None, cx)))
            .on_action(cx.listener(|this, _: &ed::ToggleOvertype, _, cx| this.toggle_overtype(cx)))
            .on_action(cx.listener(|this, _: &ed::ChangeUserName, window, cx| this.open_user_info_panel(window, cx)))
            .on_action(cx.listener(|this, _: &ed::DeleteBackward, _, cx| this.delete_char(false, cx)))
            .on_action(cx.listener(|this, _: &ed::DeleteForward, _, cx| this.delete_char(true, cx)))
            .on_action(cx.listener(|this, _: &ed::NewParagraph, _window, cx| this.enter_key(cx)))
            .on_action(cx.listener(|this, _: &ed::OutdentList, _, cx| this.outdent_list(cx)))
            .on_action(cx.listener(|this, _: &ed::InsertLineBreak, _, cx| this.type_text("\u{b}", cx)))
            .on_action(cx.listener(|this, _: &ed::InsertTab, _, cx| this.tab_key(cx)))
            .on_action(cx.listener(|this, _: &ed::InsertPageBreak, _, cx| this.insert_page_break(cx)))
            .on_action(cx.listener(|this, _: &ed::InsertColumnBreak, _, cx| {
                if this.can_split_table() {
                    this.split_table(cx);
                } else {
                    this.type_text("\u{e}", cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ed::SelectAll, _, cx| this.select_all(cx)))
            .on_action(cx.listener(|this, _: &ed::Copy, _, cx| this.copy_text(cx)))
            .on_action(cx.listener(|this, _: &ed::Cut, _, cx| this.cut_text(cx)))
            .on_action(cx.listener(|this, _: &ed::Paste, _, cx| this.paste_text(cx)))
            .on_action(cx.listener(|this, _: &ed::PasteKeepSource, _, cx| this.paste_keep_source(cx)))
            .on_action(cx.listener(|this, _: &ed::PastePlain, _, cx| this.paste_plain_text(cx)))
            .on_action(cx.listener(|this, _: &ed::PasteMatchFormat, _, cx| this.paste_match_format(cx)))
            .on_action(cx.listener(|this, _: &ed::ToggleBold, _, cx| this.toggle_bold(cx)))
            .on_action(cx.listener(|this, _: &ed::ToggleItalic, _, cx| this.toggle_italic(cx)))
            .on_action(cx.listener(|this, _: &ed::ToggleUnderline, _, cx| this.toggle_underline(cx)))
            .on_action(cx.listener(|this, _: &ed::ToggleDoubleUnderline, _, cx| this.toggle_underline_kind(ibis_doc_model::UnderlineStyle::Double, cx)))
            .on_action(cx.listener(|this, _: &ed::ToggleWordUnderline, _, cx| this.toggle_underline_kind(ibis_doc_model::UnderlineStyle::Words, cx)))
            .on_action(cx.listener(|this, _: &ed::InsertFootnote, _, cx| this.insert_note(false, cx)))
            .on_action(cx.listener(|this, _: &ed::InsertEndnote, _, cx| this.insert_note(true, cx)))
            .on_action(cx.listener(|this, _: &ed::ToggleBulletList, _, cx| this.toggle_list(true, cx)))
            .on_action(cx.listener(|this, _: &ed::ToggleStrike, _, cx| this.toggle_strike(cx)))
            .on_action(cx.listener(|this, _: &ed::ToggleCaps, _, cx| this.toggle_caps(cx)))
            .on_action(cx.listener(|this, _: &ed::ToggleSmallCaps, _, cx| this.toggle_small_caps(cx)))
            .on_action(cx.listener(|this, _: &ed::ToggleHidden, _, cx| this.toggle_hidden(cx)))
            .on_action(cx.listener(|this, _: &ed::ToggleSuperscript, _, cx| {
                // The numeric keypad's + ("ctrl-+" too on Windows) is the zoom's (#470, K0297): passed on to the window's ViewZoomIn.
                if crate::shell::text_keys::numpad_plus_down() {
                    cx.propagate();
                } else {
                    this.toggle_text_position(ibis_doc_model::VerticalPosition::Superscript, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ed::ToggleSubscript, _, cx| this.toggle_text_position(ibis_doc_model::VerticalPosition::Subscript, cx)))
            .on_action(cx.listener(|this, _: &ed::AlignLeft, _, cx| this.set_alignment(FlowAlign::Left, cx)))
            .on_action(cx.listener(|this, _: &ed::AlignCenter, _, cx| this.set_alignment(FlowAlign::Center, cx)))
            .on_action(cx.listener(|this, _: &ed::AlignRight, _, cx| this.set_alignment(FlowAlign::Right, cx)))
            .on_action(cx.listener(|this, _: &ed::AlignJustify, _, cx| this.set_alignment(FlowAlign::Justify, cx)))
            .on_action(cx.listener(|this, _: &ed::AlignDistribute, _, cx| this.set_alignment(FlowAlign::Distribute, cx)))
            .on_action(cx.listener(|this, _: &ed::GrowFont, _, cx| this.step_text_size(true, cx)))
            .on_action(cx.listener(|this, _: &ed::ShrinkFont, _, cx| this.step_text_size(false, cx)))
            .on_action(cx.listener(|this, _: &ed::ClearFormatting, _, cx| this.clear_formatting(cx)))
            .on_action(cx.listener(|this, _: &ed::ToggleCharacterBorder, _, cx| this.toggle_character_border(cx)))
            .on_action(cx.listener(|this, _: &ed::ToggleCharacterShading, _, cx| this.toggle_character_shading(cx)))
            .on_action(cx.listener(|this, _: &ed::ConvertCaseSentence, _, cx| this.convert_case(ibis_doc_model::CaseConversion::Sentence, cx)))
            .on_action(cx.listener(|this, _: &ed::ConvertCaseLower, _, cx| this.convert_case(ibis_doc_model::CaseConversion::Lower, cx)))
            .on_action(cx.listener(|this, _: &ed::ConvertCaseUpper, _, cx| this.convert_case(ibis_doc_model::CaseConversion::Upper, cx)))
            .on_action(cx.listener(|this, _: &ed::ConvertCaseTitle, _, cx| this.convert_case(ibis_doc_model::CaseConversion::Title, cx)))
            .on_action(cx.listener(|this, _: &ed::ConvertCaseToggle, _, cx| this.convert_case(ibis_doc_model::CaseConversion::Toggle, cx)))
            .on_action(cx.listener(|this, _: &ed::ConvertCaseHalfWidth, _, cx| this.convert_case(ibis_doc_model::CaseConversion::HalfWidth, cx)))
            .on_action(cx.listener(|this, _: &ed::ConvertCaseFullWidth, _, cx| this.convert_case(ibis_doc_model::CaseConversion::FullWidth, cx)))
            .on_action(cx.listener(|this, _: &ed::ConvertCaseKatakana, _, cx| this.convert_case(ibis_doc_model::CaseConversion::Katakana, cx)))
            .on_action(cx.listener(|this, _: &ed::ConvertCaseHiragana, _, cx| this.convert_case(ibis_doc_model::CaseConversion::Hiragana, cx)))
            .on_action(cx.listener(|this, _: &ed::OpenFind, window, cx| this.open_find(window, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::find::OpenReplace, window, cx| this.open_find_as(true, window, cx)))
            .on_action(cx.listener(|this, _: &ed::FindNext, window, cx| this.find_shortcut(true, window, cx)))
            .on_action(cx.listener(|this, _: &ed::FindPrevious, window, cx| this.find_shortcut(false, window, cx)))
            .on_action(cx.listener(|this, _: &ed::OpenGoTo, window, cx| this.open_go_to_panel(window, cx)))
            .on_action(cx.listener(|this, _: &ed::OpenThesaurus, window, cx| this.open_thesaurus_panel(window, cx)))
            .on_action(cx.listener(|this, _: &ed::OpenLink, window, cx| this.open_link(window, cx)))
            .on_action(cx.listener(|this, _: &ed::CopyFormat, _, cx| this.copy_format(cx)))
            .on_action(cx.listener(|this, _: &ed::PasteFormat, _, cx| this.paste_format(cx)))
            .on_action(cx.listener(|this, _: &ed::CancelFormatBrush, window, cx| this.handle_escape(window, cx)))
            .on_action(cx.listener(|this, _: &ed::ToggleFormattingMarks, _, cx| this.toggle_formatting_marks(cx)))
            .on_action(cx.listener(|this, _: &ed::UpdateFields, _, cx| this.update_fields(false, cx)))
            .on_action(cx.listener(|this, _: &ed::UnlinkFields, _, cx| this.unlink_fields(cx)))
            .on_action(cx.listener(|this, _: &ed::ToggleFieldCodes, _, cx| this.toggle_field_codes(cx)))
            .on_action(cx.listener(|this, _: &ed::ToggleAllFieldCodes, _, cx| this.toggle_all_field_codes(cx)))
            .on_action(cx.listener(|this, _: &ed::LockField, _, cx| this.lock_fields(true, cx)))
            .on_action(cx.listener(|this, _: &ed::UnlockField, _, cx| this.lock_fields(false, cx)))
            .on_action(cx.listener(|this, _: &ed::InsertField, _, cx| this.insert_field(cx)))
            .on_action(cx.listener(|this, _: &ed::EditField, window, cx| this.open_field_panel(window, cx)))
            .on_action(cx.listener(|this, _: &ed::ToggleSplit, _, cx| this.toggle_document_split(cx)))
            .on_action(cx.listener(|this, _: &ed::OutlinePromote, _, cx| { this.change_heading_level(-1, cx); }))
            .on_action(cx.listener(|this, _: &ed::OutlineDemote, _, cx| { this.change_heading_level(1, cx); }))
            .on_action(cx.listener(|this, _: &ed::OutlineMoveUp, _, cx| { this.move_heading(true, cx); }))
            .on_action(cx.listener(|this, _: &ed::OutlineMoveDown, _, cx| { this.move_heading(false, cx); }))
    }

    /// The horizontal ruler's text area, left and right (EMU from the page's left): the first page's text area, the corners of its text
    /// boundary marks (#381); and the spaces between its columns (段組み), shaded as Word shades them (across text only: down text's
    /// columns run down the page).
    pub(crate) fn ruler_margins(&self) -> ((f32, f32), Vec<(f32, f32)>) {
        let Some(doc) = self.flow() else { return ((0.0, 0.0), Vec::new()) };
        let Some(([l, _, r, _], s)) = crate::flow_layout::pages(doc, &self.resources).pages.first().map(|p| (p.text_area, p.section)) else {
            return ((0.0, 0.0), Vec::new());
        };
        use ibis_doc_model::flow_command;
        let setup = flow_command::sections(doc).get(s).and_then(|id| flow_command::section_setup(doc, *id)).map_or(doc.page, |x| x.page);
        let (l, r) = (l * 12_700.0, r * 12_700.0);
        let cols = if setup.direction == ibis_doc_model::CellDirection::LrTb { setup.columns.layout((r - l).round() as i64) } else { Vec::new() };
        let gaps = cols.windows(2).map(|w| (l + (w[0].0 + w[0].1) as f32, l + w[1].0 as f32)).collect();
        ((l, r), gaps)
    }

    /// Each page's top and bottom margins on the vertical ruler (EMU): its text area, the corners of its text boundary marks (#381).
    pub(crate) fn vertical_ruler_margins(&self) -> Vec<(f32, f32)> {
        self.flow().map_or_else(Vec::new, |doc| crate::flow_layout::pages(doc, &self.resources).pages.iter().map(|p| (p.text_area[1] * 12_700.0, (p.height - p.text_area[3]) * 12_700.0)).collect())
    }

    /// Word's horizontal ruler over the pages: the page's width with its
    /// left and right margins shaded, according to ruler_unit (DOCX-VIEW-011, DOCX-VIEW-013).
    /// It follows the pages as they scroll sideways.
    pub(crate) fn render_ruler(&self, border: Hsla, font_family: SharedString) -> impl IntoElement + 'static {
        let font = font(font_family);
        let setup = self.presentation().flow.as_ref().map(|doc| doc.page);
        let first_page_w = self.page_sizes().first().map(|p| p.width as f32);
        let (margins, gaps) = self.ruler_margins();
        let content = self.workspace_content();
        let scroll = self.workspace_scroll.clone();
        let unit = self.ruler_unit;
        // While a column border is dragged with Alt the ruler shows each stretch's width (Word, #355 W4), in the ruler's unit.
        let figures: Vec<(f32, f32, SharedString)> = self
            .alt_drag_ruler_figures()
            .map(|v| {
                v.into_iter()
                    .map(|(from, to, w)| {
                        let n = format!("{:.2}", w * 12_700.0 / unit.emu_per_unit());
                        (from * 12_700.0, to * 12_700.0, SharedString::from(crate::shell::chrome::number_text(n.trim_end_matches('0').trim_end_matches('.'))))
                    })
                    .collect()
            })
            .unwrap_or_default();

        let painter = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            window.paint_quad(fill(bounds, rgb(RULER_BACKGROUND)));
            let (Some(setup), Some(content)) = (setup, content) else { return };
            let scale = content.scale;
            let o = bounds.origin;
            let left = o.x + scroll.offset().x + content.slide_origin.x;
            let x = |emu: f32| left + px(emu * scale);
            let (top, height) = (o.y + px(4.0), px(RULER_HEIGHT - 8.0));
            let width = first_page_w.unwrap_or(setup.size.width as f32);
            let (margin_l, margin_r) = margins;
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                let bar = |window: &mut Window, from: f32, to: f32, color: u32| {
                    if to > from {
                        window.paint_quad(fill(Bounds::new(point(x(from), top), size(px((to - from) * scale), height)), rgb(color)));
                    }
                };
                bar(window, 0.0, margin_l, RULER_MARGIN);
                bar(window, margin_l, margin_r, RULER_TEXT_AREA);
                bar(window, margin_r, width, RULER_MARGIN);
                for &(from, to) in &gaps {
                    bar(window, from, to, RULER_MARGIN);
                }
                if !figures.is_empty() {
                    let tick = rgb(RULER_TICK);
                    let mid = top + height / 2.0;
                    for (from, to, label) in &figures {
                        let (a, b) = (x(*from), x(*to));
                        window.paint_quad(fill(Bounds::new(point(a, top), size(px(1.0), height)), tick));
                        window.paint_quad(fill(Bounds::new(point(a, mid), size(b - a, px(1.0))), tick));
                        let run = TextRun { len: label.len(), font: font.clone(), color: tick.into(), background_color: None, underline: None, strikethrough: None };
                        let shaped = window.text_system().shape_line(label.clone(), px(RULER_FONT_SIZE), &[run], None);
                        if shaped.width + px(6.0) < b - a {
                            let origin = point((a + b) / 2.0 - shaped.width / 2.0, mid - px(RULER_FONT_SIZE * 0.65));
                            window.paint_quad(fill(Bounds::new(point(origin.x - px(2.0), top), size(shaped.width + px(4.0), height)), rgb(RULER_TEXT_AREA)));
                            shaped.paint(origin, px(RULER_FONT_SIZE * 1.3), TextAlign::Left, None, window, cx).ok();
                        }
                    }
                    return;
                }

                let step_emu = unit.tick_step_emu();
                let px_per_unit = unit.emu_per_unit() * scale;
                let candidates = unit.label_candidates();
                let every = candidates.iter().copied().find(|&n| n as f32 * px_per_unit >= 22.0).unwrap_or(*candidates.last().unwrap_or(&20));
                let tick = rgb(RULER_TICK);
                let first = -(margin_l / step_emu).floor() as i32;
                let last = ((width - margin_l) / step_emu).floor() as i32;
                for idx in first..=last {
                    let at = margin_l + idx as f32 * step_emu;
                    if idx == 0 || at < 0.0 || at > width {
                        continue;
                    }
                    let (is_major, is_medium, val) = unit.tick_info(idx);
                    let mid = top + height / 2.0;
                    if is_major {
                        if val % every == 0 {
                            let label: SharedString = val.to_string().into();
                            let run = TextRun {
                                len: label.len(),
                                font: font.clone(),
                                color: tick.into(),
                                background_color: None,
                                underline: None,
                                strikethrough: None,
                            };
                            let shaped = window.text_system().shape_line(label, px(RULER_FONT_SIZE), &[run], None);
                            let origin = point(x(at) - shaped.width / 2.0, mid - px(RULER_FONT_SIZE * 0.65));
                            shaped.paint(origin, px(RULER_FONT_SIZE * 1.3), TextAlign::Left, None, window, cx).ok();
                        } else {
                            window.paint_quad(fill(Bounds::new(point(x(at), mid - px(1.0)), size(px(1.0), px(2.0))), tick));
                        }
                    } else if is_medium {
                        window.paint_quad(fill(Bounds::new(point(x(at), mid - px(2.0)), size(px(1.0), px(4.0))), tick));
                    } else {
                        let px_per_step = step_emu * scale;
                        if px_per_step >= 3.0 {
                            window.paint_quad(fill(Bounds::new(point(x(at), mid - px(1.0)), size(px(1.0), px(2.0))), tick));
                        }
                    }
                }
            });
        };

        div()
            .id("ruler")
            .flex_shrink_0()
            .w_full()
            .h(px(RULER_HEIGHT))
            .border_b_1()
            .border_color(border)
            .child(canvas(|_, _, _| {}, move |bounds, _, window, cx| painter(bounds, window, cx)).size_full())
    }

    /// Word's vertical ruler along the left of the pages (DOCX-VIEW-012, DOCX-VIEW-013):
    /// the page's height with its top and bottom margins shaded, according to ruler_unit
    /// from the top margin. It follows the pages as they scroll vertically.
    pub(crate) fn render_vertical_ruler(&self, border: Hsla, font_family: SharedString) -> impl IntoElement + 'static {
        let font = font(font_family);
        let setup = self.presentation().flow.as_ref().map(|doc| doc.page);
        let content = self.workspace_content();
        let scroll = self.workspace_scroll.clone();
        let pages = self.display_page_sizes();
        let hide_ws = self.is_white_space_hidden();
        let areas = if hide_ws { Vec::new() } else { self.vertical_ruler_margins() };
        let unit = self.ruler_unit;
        let side_to_side = self.is_page_movement_side_to_side();

        let painter = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            window.paint_quad(fill(bounds, rgb(RULER_BACKGROUND)));
            let (Some(setup), Some(content)) = (setup, content) else { return };
            let scale = content.scale;
            let o = bounds.origin;
            let (left, width) = (o.x + px(4.0), px(RULER_WIDTH - 8.0));
            let step_emu = unit.tick_step_emu();
            let px_per_unit = unit.emu_per_unit() * scale;
            let candidates = unit.label_candidates();
            let every = candidates.iter().copied().find(|&n| n as f32 * px_per_unit >= 22.0).unwrap_or(*candidates.last().unwrap_or(&20));
            let tick = rgb(RULER_TICK);

            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                // Right border line of vertical ruler
                let right_edge = o.x + bounds.size.width - px(1.0);
                window.paint_quad(fill(Bounds::new(point(right_edge, o.y), size(px(1.0), bounds.size.height)), border));

                for (index, page_size) in pages.iter().enumerate() {
                    let (_, page_y) = page_place(&content, &pages, index, side_to_side);
                    let page_top = o.y + scroll.offset().y + px(page_y);
                    let page_height = page_size.height as f32;
                    let page_height_px = px(page_height * scale);
                    let page_bottom = page_top + page_height_px;

                    // Skip pages outside visible bounds
                    if page_bottom < bounds.origin.y || page_top > bounds.origin.y + bounds.size.height {
                        continue;
                    }

                    let (margin_t, margin_b) = if hide_ws { (0.0, 0.0) } else { areas.get(index).copied().unwrap_or((setup.top as f32, setup.bottom as f32)) };
                    let text_top = page_top + px(margin_t * scale);
                    let text_bottom = page_bottom - px(margin_b * scale);

                    let bar = |window: &mut Window, from_y: Pixels, to_y: Pixels, color: u32| {
                        if to_y > from_y {
                            window.paint_quad(fill(Bounds::new(point(left, from_y), size(width, to_y - from_y)), rgb(color)));
                        }
                    };

                    // Top margin shaded
                    bar(window, page_top, text_top, RULER_MARGIN);
                    // Text area white
                    bar(window, text_top, text_bottom, RULER_TEXT_AREA);
                    // Bottom margin shaded
                    bar(window, text_bottom, page_bottom, RULER_MARGIN);

                    // Ticks and numbers: 0 is at text_top (top margin)
                    let first = -(margin_t / step_emu).floor() as i32;
                    let last = ((page_height - margin_t) / step_emu).floor() as i32;
                    for idx in first..=last {
                        let emu_from_margin = idx as f32 * step_emu;
                        let emu_from_page_top = margin_t + emu_from_margin;
                        if idx == 0 || emu_from_page_top < 0.0 || emu_from_page_top > page_height {
                            continue;
                        }
                        let at_y = page_top + px(emu_from_page_top * scale);
                        if at_y < bounds.origin.y - px(10.0) || at_y > bounds.origin.y + bounds.size.height + px(10.0) {
                            continue;
                        }
                        let (is_major, is_medium, val) = unit.tick_info(idx);
                        let bar_right = left + width;
                        if is_major {
                            if val % every == 0 {
                                let label: SharedString = val.to_string().into();
                                let run = TextRun {
                                    len: label.len(),
                                    font: font.clone(),
                                    color: tick.into(),
                                    background_color: None,
                                    underline: None,
                                    strikethrough: None,
                                };
                                let shaped = window.text_system().shape_line(label, px(RULER_FONT_SIZE), &[run], None);
                                let origin = point(left + (width - shaped.width) / 2.0, at_y - px(RULER_FONT_SIZE * 0.5));
                                shaped.paint(origin, px(RULER_FONT_SIZE * 1.3), TextAlign::Left, None, window, cx).ok();
                            } else {
                                window.paint_quad(fill(Bounds::new(point(bar_right - px(2.0), at_y), size(px(2.0), px(1.0))), tick));
                            }
                        } else if is_medium {
                            window.paint_quad(fill(Bounds::new(point(bar_right - px(4.0), at_y), size(px(4.0), px(1.0))), tick));
                        } else {
                            let px_per_step = step_emu * scale;
                            if px_per_step >= 3.0 {
                                window.paint_quad(fill(Bounds::new(point(bar_right - px(2.0), at_y), size(px(2.0), px(1.0))), tick));
                            }
                        }
                    }
                }
            });
        };

        div()
            .id("vertical-ruler")
            .flex_shrink_0()
            .w(px(RULER_WIDTH))
            .h_full()
            .child(canvas(|_, _, _| {}, move |bounds, _, window, cx| painter(bounds, window, cx)).size_full())
    }

    /// The corner box where the horizontal and vertical rulers meet (DOCX-VIEW-012, DOCX-VIEW-013).
    pub(crate) fn render_ruler_corner(border: Hsla, unit: crate::shell::editor::RulerUnit) -> Stateful<Div> {
        div()
            .id("ruler-corner")
            .flex_shrink_0()
            .w(px(RULER_WIDTH))
            .h(px(RULER_HEIGHT))
            .bg(rgb(RULER_BACKGROUND))
            .border_b_1()
            .border_r_1()
            .border_color(border)
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(9.0))
            .text_color(rgb(RULER_TICK))
            .cursor_pointer()
            .child(unit.abbreviation())
    }

    /// Word's gridlines (表示 > グリッド線): light grid lines inside page margins.
    fn render_page_gridlines(w: f32, h: f32, scale: f32, setup: Option<ibis_doc_model::PageSetup>) -> impl IntoElement {
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _cx| {
                let visible = window.content_mask().bounds;
                if !bounds.intersects(&visible) {
                    return;
                }
                let o = bounds.origin;
                let Some(grid) = gridline_stops(setup, w, h, scale) else { return };
                let [area_left, area_top, area_right, area_bottom] = grid.area;
                let line_color = rgb(0xaaaaaa);
                let min_thick = 1.0;
                let paint = |window: &mut Window, r: Bounds<Pixels>| {
                    if r.intersects(&visible) {
                        window.paint_quad(fill(r, line_color));
                    }
                };
                for x in grid.x_stops {
                    paint(window, Bounds::new(point(o.x + px(x), o.y + px(area_top)), size(px(min_thick), px(area_bottom - area_top))));
                }
                for y in grid.y_stops {
                    paint(window, Bounds::new(point(o.x + px(area_left), o.y + px(y)), size(px(area_right - area_left), px(min_thick))));
                }
            },
        )
        .absolute()
        .left_0()
        .top_0()
        .w(px(w))
        .h(px(h))
    }

    /// Word's formatting marks (表示 > 編集記号 ¶, DOCX-OPTIONS-008): non-printing characters (¶, ↵, →, ·, □).
    fn render_page_formatting_marks(
        lines: &[ed::LineGeom],
        page_index: usize,
        doc: Option<&FlowDocument>,
        all_open: bool,
        options: crate::prefs::FormattingMarksOptions,
        w: f32,
        h: f32,
        k: f32,
        res: &crate::render::shape_view::Resources,
    ) -> impl IntoElement + use<> {
        let mut para_texts: std::collections::HashMap<u32, std::sync::Arc<[char]>> = std::collections::HashMap::new();
        // The paragraphs directly in the body (not in a table cell): a page break's dashes run to the page's right margin only there.
        let mut body_paras: std::collections::HashSet<u32> = std::collections::HashSet::new();
        // The text area's right edge (points from the page's left), the first section's.
        let mut content_right = None;
        if let Some(doc) = doc {
            body_paras.extend(doc.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }));
            content_right = Some(w / k - doc.page.right as f32 / 12_700.0);
            // Only the paragraphs that have a line on this page (the marks are on by default: a long document must not be read whole for every page).
            let on_page: std::collections::HashSet<u32> = lines.iter().filter(|l| l.page == page_index).map(|l| l.para).collect();
            // limit-ok: tables nest at most ibis_doc_model::MAX_TABLE_NESTING (64) levels in a document that is read or made, so this walk of cells inside cells is at most that deep
            fn collect_paras(blocks: &[Block], on_page: &std::collections::HashSet<u32>, out: &mut std::collections::HashMap<u32, std::sync::Arc<[char]>>) {
                for b in blocks {
                    match b {
                        Block::Paragraph(p) => {
                            if on_page.contains(&p.id) {
                                out.insert(p.id, p.text().chars().collect::<Vec<_>>().into());
                            }
                        }
                        Block::Table(t) => {
                            for row in &t.rows {
                                for cell in &row.cells {
                                    collect_paras(&cell.blocks, on_page, out);
                                }
                            }
                        }
                    }
                }
            }
            collect_paras(&doc.body, &on_page, &mut para_texts);
            collect_paras(&doc.header, &on_page, &mut para_texts);
            collect_paras(&doc.footer, &on_page, &mut para_texts);
        }

        // The paragraphs with an object that is not in the line (a floating shape): Word shows its anchor at the paragraph's start. (Not of one the display of the changes leaves out: K0411.)
        let mut anchor_paras: std::collections::HashSet<u32> = std::collections::HashSet::new();
        if let Some(doc) = doc {
            // limit-ok: tables nest at most ibis_doc_model::MAX_TABLE_NESTING (64) levels in a document that is read or made, so this walk of cells inside cells is at most that deep
            fn collect_anchors(blocks: &[Block], on_page: &std::collections::HashSet<u32>, res: &crate::render::shape_view::Resources, out: &mut std::collections::HashSet<u32>) {
                for b in blocks {
                    match b {
                        Block::Paragraph(p) => {
                            if on_page.contains(&p.id) && p.runs.iter().any(|r| matches!(&r.kind, ibis_doc_model::FlowRunKind::Shape(s) if s.floating.is_some()) && !crate::flow_layout::run_is_hidden(r, res)) {
                                out.insert(p.id);
                            }
                        }
                        Block::Table(t) => {
                            for row in &t.rows {
                                for cell in &row.cells {
                                    collect_anchors(&cell.blocks, on_page, res, out);
                                }
                            }
                        }
                    }
                }
            }
            let on_page: std::collections::HashSet<u32> = lines.iter().filter(|l| l.page == page_index).map(|l| l.para).collect();
            collect_anchors(&doc.body, &on_page, res, &mut anchor_paras);
            collect_anchors(&doc.header, &on_page, res, &mut anchor_paras);
            collect_anchors(&doc.footer, &on_page, res, &mut anchor_paras);
        }

        let mut mark_lines = Vec::new();
        for line in lines.iter().filter(|l| l.page == page_index) {
            let chars = para_texts.get(&line.para).cloned().unwrap_or_else(|| std::sync::Arc::from([]));
            let is_last_line = !lines.iter().any(|l| {
                l.para == line.para
                    && (l.page > line.page
                        || (l.page == line.page && (if l.vertical { l.x < line.x - 0.1 } else { l.y > line.y + 0.1 })))
            });
            let is_first_line = !lines.iter().any(|l| {
                l.para == line.para
                    && (l.page < line.page
                        || (l.page == line.page && (if l.vertical { l.x > line.x + 0.1 } else { l.y < line.y - 0.1 })))
            });
            mark_lines.push(MarkLine {
                anchor: is_first_line && anchor_paras.contains(&line.para),
                para: line.para,
                x: line.x,
                y: line.y,
                h: line.h,
                stops: line.stops.clone(),
                vertical: line.vertical,
                chars,
                is_last_line,
                list_tab: line.list_tab,
                right: content_right.filter(|_| body_paras.contains(&line.para)),
                avail: body_paras.contains(&line.para).then_some(line.avail),
                boxes: line.boxes.clone(),
            });
        }

        // Word's marks follow its language: Japanese Word shows a paragraph end as ↵ and a line break as ↓ (Windows and Mac alike), the other
        // languages ¶ and ↵ (#116).
        let japanese = crate::shell::i18n::language() == crate::shell::i18n::Language::Japanese;
        let (_, line_break_glyph) = mark_glyphs(japanese);
        let page_break_label = crate::shell::i18n::text("docx.marks.page-break");
        let column_break_label = crate::shell::i18n::text("docx.marks.column-break");
        canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                let visible = window.content_mask().bounds;
                if !bounds.intersects(&visible) {
                    return;
                }
                let o = bounds.origin;
                let mark_color = rgb(crate::prefs::MARK_COLOR);
                let font = Font::default();

                for line in &mark_lines {
                    let (paragraph_glyph, tab_glyph) = line_mark_glyphs(line.boxes.as_deref(), &line.stops, japanese);
                    let (top, bottom) = if line.vertical {
                        let length = line.stops.last().map_or(0.0, |s| s.1) + line.avail.unwrap_or(0.0).max(0.0);
                        (o.y + px(line.y * k), o.y + px((line.y + length + 24.0) * k))
                    } else {
                        (o.y + px(line.y * k), o.y + px((line.y + line.h) * k))
                    };
                    if bottom < visible.origin.y || top > visible.origin.y + visible.size.height {
                        continue;
                    }

                    // 0. 箇条書き・段落番号の後ろのタブ（→）: Word shows the tab that follows a bullet or a number.
                    if let Some((from, to)) = line.list_tab.filter(|_| options.is_tabs_visible(all_open)) {
                        if !line.vertical {
                            paint_tab_arrow(window, cx, &font, tab_glyph, mark_color.into(), o, k, line.x + from, to - from, line.y, line.h);
                        } else {
                            paint_tab_arrow_vertical(window, cx, &font, mark_color.into(), o, k, line.x, line.y + from, to - from, line.h);
                        }
                    }

                    // 0'. アンカー（オブジェクトの位置）: ⚓ at the paragraph's start, in the margin as Word draws it.
                    if line.anchor && options.is_object_anchors_visible(all_open) {
                        let font_size_px = (line.h * 0.7 * k).clamp(9.0, 16.0);
                        let shaped = shape_mark(window, &font, "\u{2693}", font_size_px, mark_color.into());
                        if !line.vertical {
                            let origin = point(o.x + px(line.x * k) - shaped.width - px(2.0), o.y + px(line.y * k + (line.h * k - font_size_px) * 0.5));
                            shaped.paint(origin, px(font_size_px), TextAlign::Left, None, window, cx).ok();
                        } else {
                            let centre = point(o.x + px((line.x + line.h * 0.5) * k), o.y + px(line.y * k) - shaped.width * 0.5 - px(2.0));
                            paint_turned_mark(window, &shaped, font_size_px, mark_color.into(), centre);
                        }
                    }

                    // 1. 各文字位置の記号（半角スペース、全角スペース、タブ、改行）
                    let n_stops = line.stops.len();
                    for i in 0..n_stops.saturating_sub(1) {
                        let offset = line.stops[i].0;
                        let (x_offset, char_w) = line.char_box(i);

                        if let Some(&c) = line.chars.get(offset) {
                            match c {
                                ' ' if options.is_spaces_visible(all_open) => {
                                    // 半角スペース: 中央に小さなドット
                                    if !line.vertical {
                                        let cx_pt = line.x + x_offset + char_w / 2.0;
                                        let cy_pt = line.y + line.h * 0.55;
                                        let r = Bounds::new(
                                            point(o.x + px(cx_pt * k - 0.75), o.y + px(cy_pt * k - 0.75)),
                                            size(px(1.5), px(1.5)),
                                        );
                                        if r.intersects(&visible) {
                                            window.paint_quad(fill(r, mark_color));
                                        }
                                    } else {
                                        let cx_pt = line.x + line.h * 0.55;
                                        let cy_pt = line.y + x_offset + char_w / 2.0;
                                        let r = Bounds::new(
                                            point(o.x + px(cx_pt * k - 0.75), o.y + px(cy_pt * k - 0.75)),
                                            size(px(1.5), px(1.5)),
                                        );
                                        if r.intersects(&visible) {
                                            window.paint_quad(fill(r, mark_color));
                                        }
                                    }
                                }
                                '\u{3000}' if options.is_spaces_visible(all_open) => {
                                    // 全角スペース: 小さな四角枠（□）
                                    if !line.vertical {
                                        let sq_size = (char_w.min(line.h) * 0.5 * k).clamp(3.0, 9.0);
                                        let cx_px = (line.x + x_offset + char_w / 2.0) * k;
                                        let cy_px = (line.y + line.h * 0.55) * k;
                                        let r = Bounds::new(
                                            point(o.x + px(cx_px - sq_size / 2.0), o.y + px(cy_px - sq_size / 2.0)),
                                            size(px(sq_size), px(sq_size)),
                                        );
                                        if r.intersects(&visible) {
                                            let t = 1.0;
                                            let left_edge = Bounds::new(point(r.origin.x, r.origin.y), size(px(t), r.size.height));
                                            let right_edge = Bounds::new(point(r.origin.x + r.size.width - px(t), r.origin.y), size(px(t), r.size.height));
                                            let top_edge = Bounds::new(point(r.origin.x, r.origin.y), size(r.size.width, px(t)));
                                            let bottom_edge = Bounds::new(point(r.origin.x, r.origin.y + r.size.height - px(t)), size(r.size.width, px(t)));
                                            window.paint_quad(fill(left_edge, mark_color));
                                            window.paint_quad(fill(right_edge, mark_color));
                                            window.paint_quad(fill(top_edge, mark_color));
                                            window.paint_quad(fill(bottom_edge, mark_color));
                                        }
                                    }
                                }
                                '\t' if options.is_tabs_visible(all_open) => {
                                    // タブ: 右矢印（→）
                                    if !line.vertical {
                                        paint_tab_arrow(window, cx, &font, tab_glyph, mark_color.into(), o, k, line.x + x_offset, char_w, line.y, line.h);
                                    } else {
                                        paint_tab_arrow_vertical(window, cx, &font, mark_color.into(), o, k, line.x, line.y + x_offset, char_w, line.h);
                                    }
                                }
                                '\u{00AD}' if options.is_optional_hyphens_visible(all_open) => {
                                    // 任意指定のハイフン: ¬ (it has no width unless the line breaks there).
                                    let font_size_px = (line.h * 0.7 * k).clamp(8.0, 16.0);
                                    let shaped = shape_mark(window, &font, "\u{00AC}", font_size_px, mark_color.into());
                                    if !line.vertical {
                                        let origin = point(o.x + px((line.x + x_offset) * k), o.y + px(line.y * k + (line.h * k - font_size_px) * 0.5));
                                        shaped.paint(origin, px(font_size_px), TextAlign::Left, None, window, cx).ok();
                                    } else {
                                        let centre = point(o.x + px((line.x + line.h * 0.5) * k), o.y + px((line.y + x_offset) * k + f32::from(shaped.width) * 0.5));
                                        paint_turned_mark(window, &shaped, font_size_px, mark_color.into(), centre);
                                    }
                                }
                                '\u{000B}' if options.is_line_breaks_visible(all_open) => {
                                    // 手動改行 (Shift+Enter): ↓ (Japanese) or ↵
                                    if !line.vertical {
                                        let font_size_px = (line.h * 0.7 * k).clamp(8.0, 16.0);
                                        let shaped = shape_mark(window, &font, line_break_glyph, font_size_px, mark_color.into());
                                        let origin = point(
                                            o.x + px((line.x + x_offset) * k),
                                            o.y + px(line.y * k + (line.h * k - font_size_px) * 0.5),
                                        );
                                        shaped.paint(origin, px(font_size_px), TextAlign::Left, None, window, cx).ok();
                                    } else {
                                        // Vertical writing turns the mark with the line: the line runs down, so it is turned a quarter turn.
                                        let font_size_px = (line.h * 0.7 * k).clamp(8.0, 16.0);
                                        let shaped = shape_mark(window, &font, line_break_glyph, font_size_px, mark_color.into());
                                        let centre = point(o.x + px((line.x + line.h * 0.5) * k), o.y + px((line.y + x_offset) * k + f32::from(shaped.width) * 0.5));
                                        paint_turned_mark(window, &shaped, font_size_px, mark_color.into(), centre);
                                    }
                                }
                                '\u{000C}' | '\u{000E}' if options.is_line_breaks_visible(all_open) && line.vertical => {
                                    // 改ページ・段区切り in vertical writing: the dashes run down the text area, the name turned along them.
                                    let label = if c == '\u{000C}' { &page_break_label } else { &column_break_label };
                                    let size_px = 9.0 * k;
                                    let shaped = shape_mark(window, &font, label, size_px, rgb(0x000000).into());
                                    let label_w = f32::from(shaped.width);
                                    let y0 = (line.y + x_offset) * k;
                                    let y1 = line.avail.map_or(y0 + label_w + 24.0, |a| (line.y + a) * k).max(y0 + label_w + 24.0);
                                    let label_y = y0 + (y1 - y0 - label_w) / 2.0;
                                    let x_mid = (line.x + line.h * 0.5) * k;
                                    let mut dash = |from: f32, to: f32| {
                                        let mut d = from;
                                        while d < to {
                                            let r = Bounds::new(point(o.x + px(x_mid), o.y + px(d)), size(px(1.0), px((to - d).min(3.0))));
                                            if r.intersects(&visible) {
                                                window.paint_quad(fill(r, rgb(0x000000)));
                                            }
                                            d += 4.0;
                                        }
                                    };
                                    dash(y0, label_y - 3.0);
                                    dash(label_y + label_w + 3.0, y1);
                                    let centre = point(o.x + px(x_mid), o.y + px(label_y + label_w * 0.5));
                                    paint_turned_mark(window, &shaped, size_px, rgb(0x000000).into(), centre);
                                }
                                '\u{000C}' | '\u{000E}' if options.is_line_breaks_visible(all_open) && !line.vertical => {
                                    // 改ページ・段区切り: Word draws a dashed line across the text area with its name in the middle.
                                    let label = if c == '\u{000C}' { &page_break_label } else { &column_break_label };
                                    let size_px = 9.0 * k;
                                    let shaped = shape_mark(window, &font, label, size_px, rgb(0x000000).into());
                                    let label_w = f32::from(shaped.width);
                                    let x0 = (line.x + x_offset) * k;
                                    let x1 = line.right.map_or(x0 + label_w + 24.0, |r| r * k).max(x0 + label_w + 24.0);
                                    let label_x = x0 + (x1 - x0 - label_w) / 2.0;
                                    let y_mid = (line.y + line.h * 0.5) * k;
                                    // Dashes of 3 px with 1 px between, on both sides of the name (which has 3 px of white about it).
                                    let mut dash = |from: f32, to: f32| {
                                        let mut d = from;
                                        while d < to {
                                            let r = Bounds::new(point(o.x + px(d), o.y + px(y_mid)), size(px((to - d).min(3.0)), px(1.0)));
                                            if r.intersects(&visible) {
                                                window.paint_quad(fill(r, rgb(0x000000)));
                                            }
                                            d += 4.0;
                                        }
                                    };
                                    dash(x0, label_x - 3.0);
                                    dash(label_x + label_w + 3.0, x1);
                                    let origin = point(o.x + px(label_x), o.y + px(y_mid - size_px * 0.6));
                                    shaped.paint(origin, px(size_px), TextAlign::Left, None, window, cx).ok();
                                }
                                _ => {}
                            }
                        }
                    }

                    // 2. 段落末尾の段落記号（Japanese: ↵, else ¶）。A line that ends with a page or column break has it after the dashes
                    // (the line's last stop is where they end), where the caret after the break stands too (#234).
                    if line.is_last_line && options.is_paragraph_marks_visible(all_open) {
                        let end_x_offset = line.stops.last().map_or(0.0, |s| s.1);
                        let font_size_px = (line.h * 0.75 * k).clamp(8.0, 16.0);
                        let shaped = shape_mark(window, &font, paragraph_glyph, font_size_px, mark_color.into());
                        let origin = if !line.vertical {
                            let left = paragraph_mark_left(line.boxes.as_deref(), &line.stops, f32::from(shaped.width) / k);
                            point(o.x + px((line.x + left) * k), o.y + px(line.y * k + (line.h * k - font_size_px) * 0.5))
                        } else {
                            point(o.x + px(line.x * k + (line.h * k - font_size_px) * 0.5), o.y + px((line.y + end_x_offset + 1.0) * k))
                        };
                        if !line.vertical {
                            shaped.paint(origin, px(font_size_px), TextAlign::Left, None, window, cx).ok();
                        } else {
                            let centre = point(o.x + px((line.x + line.h * 0.5) * k), o.y + px((line.y + end_x_offset + 1.0) * k + f32::from(shaped.width) * 0.5));
                            paint_turned_mark(window, &shaped, font_size_px, mark_color.into(), centre);
                        }
                    }
                }
            },
        )
        .absolute()
        .left_0()
        .top_0()
        .w(px(w))
        .h(px(h))
    }
}

/// K0129: the stretches of a line laid out in another order than the text's that the selection from `lo` to `hi` (positions in the paragraph) covers, left and right from the line's
/// start, from the left: each character selected is its box (`boxes`: position, left and right edge), boxes that touch are one. A selection that goes on past the paragraph's end
/// (`hi` unbounded) has its mark too, a little box beyond the line's end (`end`, the end's stop): on its left where the line ends on the left (a right to left paragraph).
pub(crate) fn selected_stretches(boxes: &[(usize, f32, f32)], lo: usize, hi: usize, end: Option<f32>) -> Vec<(f32, f32)> {
    let mut parts: Vec<(f32, f32)> = boxes.iter().filter(|(p, l, r)| *p >= lo && *p < hi && r - l > 0.01).map(|(_, l, r)| (*l, *r)).collect();
    if hi == usize::MAX && let Some(end) = end {
        let left = boxes.iter().map(|b| b.1).fold(f32::INFINITY, f32::min);
        parts.push(if end <= left + 0.01 { (end - 4.0, end) } else { (end, end + 4.0) });
    }
    parts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f32, f32)> = Vec::new();
    for (l, r) in parts {
        match out.last_mut() {
            Some(last) if l <= last.1 + 0.01 => last.1 = last.1.max(r),
            _ => out.push((l, r)),
        }
    }
    out.retain(|(l, r)| r - l >= 0.1);
    out
}

/// Where a horizontal line's paragraph mark starts (its left, from the line's `x`), the mark `mark_w` wide: 1 pt after the end's stop, or on a right to left paragraph's line, which
/// ends at its left (K0129: its end's stop is left of every character, `boxes` on a line laid out in another order than the text's), 1 pt before it, so that it is not drawn over the
/// paragraph's last character.
pub(crate) fn paragraph_mark_left(boxes: Option<&[(usize, f32, f32)]>, stops: &[(usize, f32)], mark_w: f32) -> f32 {
    let end = stops.last().map_or(0.0, |s| s.1);
    if ends_on_the_left(boxes, stops) { end - 1.0 - mark_w } else { end + 1.0 }
}

/// Whether a line ends at its left (a right to left paragraph's, K0129): its end's stop is left of every character (`boxes`, on a line laid out in another order than the text's).
fn ends_on_the_left(boxes: Option<&[(usize, f32, f32)]>, stops: &[(usize, f32)]) -> bool {
    let end = stops.last().map_or(0.0, |s| s.1);
    boxes.is_some_and(|b| b.iter().all(|b| end <= b.1 + 0.01) && b.iter().any(|b| b.2 > end + 0.01))
}

/// The glyphs of a line's paragraph mark and of its tabs (`mark_glyphs` for its language): a right to left paragraph's (its line ends at its left) are their mirror images, ↵ with its
/// tip to the right (↳) or ⁋, and a tab's ← (K0129; Word 365's window with the marks shown, Japanese: a `w:bidi` paragraph "א, tab, ב" shows ← and the mirrored ↵ at its left end, a
/// left to right one → and ↵).
pub(crate) fn line_mark_glyphs(boxes: Option<&[(usize, f32, f32)]>, stops: &[(usize, f32)], japanese: bool) -> (&'static str, &'static str) {
    let (paragraph, _) = mark_glyphs(japanese);
    if !ends_on_the_left(boxes, stops) {
        return (paragraph, "\u{2192}");
    }
    (if japanese { "\u{21b3}" } else { "\u{204b}" }, "\u{2190}")
}

/// The glyphs of a paragraph's end and of a line break: Japanese Word shows ↵ and ↓, the other languages ¶ and ↵ (#116).
pub(crate) fn mark_glyphs(japanese: bool) -> (&'static str, &'static str) {
    if japanese { ("\u{21b5}", "\u{2193}") } else { ("\u{b6}", "\u{21b5}") }
}

/// A formatting mark's glyph shaped at `size_px`.
fn shape_mark(window: &mut Window, font: &Font, glyph: &str, size_px: f32, color: Hsla) -> ShapedLine {
    let run = TextRun { len: glyph.len(), font: font.clone(), color, background_color: None, underline: None, strikethrough: None };
    window.text_system().shape_line(SharedString::from(glyph.to_string()), px(size_px), &[run], None)
}

/// A tab's →, centred in the tab (`x`, `width` in points from the page's left), on the line at `y` (`line_h` high).
fn paint_tab_arrow(window: &mut Window, cx: &mut App, font: &Font, glyph: &str, color: Hsla, o: Point<Pixels>, k: f32, x: f32, width: f32, y: f32, line_h: f32) {
    let font_size_px = (line_h * 0.65 * k).clamp(8.0, 16.0);
    let shaped = shape_mark(window, font, glyph, font_size_px, color);
    let arrow_x = x + (width - f32::from(shaped.width) / k) * 0.5;
    let origin = point(o.x + px(arrow_x.max(x + 1.0) * k), o.y + px(y * k + (line_h * k - font_size_px) * 0.5));
    shaped.paint(origin, px(font_size_px), TextAlign::Left, None, window, cx).ok();
}

/// A tab's → in vertical writing: the line runs down, so the arrow is turned a quarter turn (↓), centred in the tab (`y`, `length`
/// in points from the page's top) in the column at `x` (`column_w` wide).
fn paint_tab_arrow_vertical(window: &mut Window, _cx: &mut App, font: &Font, color: Hsla, o: Point<Pixels>, k: f32, x: f32, y: f32, length: f32, column_w: f32) {
    let font_size_px = (column_w * 0.65 * k).clamp(8.0, 16.0);
    let shaped = shape_mark(window, font, "\u{2192}", font_size_px, color);
    let centre = point(o.x + px((x + column_w * 0.5) * k), o.y + px((y + length * 0.5) * k));
    paint_turned_mark(window, &shaped, font_size_px, color, centre);
}

/// A shaped mark turned a quarter turn clockwise (the way vertical writing turns its line) about `centre`, the middle of the mark's
/// box (its width across, `size_px` high) before the turn, so it ends up centred there.
fn paint_turned_mark(window: &mut Window, shaped: &ShapedLine, size_px: f32, color: Hsla, centre: Point<Pixels>) {
    let (w, scale) = (f32::from(shaped.width), window.scale_factor());
    // A glyph is painted from its baseline: the baseline goes where the line's box (ascent above, descent below) has its middle on
    // `centre`, so the mark turns about its own middle and stays in the middle of the column (it was the box's top on `centre`, and
    // the quarter turn put the mark far to the right of the column: the user's F14 of #116).
    let baseline = centre.y + (shaped.ascent - shaped.descent) * 0.5;
    let _ = size_px;
    let start = point(centre.x - px(w * 0.5), baseline);
    let pivot = point(ScaledPixels(f32::from(centre.x) * scale), ScaledPixels(f32::from(centre.y) * scale));
    let angle = std::f32::consts::FRAC_PI_2;
    for r in &shaped.runs {
        for glyph in &r.glyphs {
            let at = point(start.x + glyph.position.x, start.y + glyph.position.y);
            let transformation = TransformationMatrix::unit().translate(pivot).rotate(Radians(angle)).translate(point(ScaledPixels(-pivot.x.0), ScaledPixels(-pivot.y.0)));
            let _ = window.paint_glyph_transformed(at, r.font_id, glyph.id, px(size_px), color, transformation);
        }
    }
}

struct MarkLine {
    /// The paragraph has an object that is not in the line, and this is its first line: the anchor is shown here.
    anchor: bool,
    #[allow(dead_code)]
    para: u32,
    x: f32,
    y: f32,
    h: f32,
    stops: std::sync::Arc<[(usize, f32)]>,
    vertical: bool,
    chars: std::sync::Arc<[char]>,
    is_last_line: bool,
    /// Where the tab after a list item's bullet or number is (from, to: points from `x`).
    list_tab: Option<(f32, f32)>,
    /// The text area's right edge (points from the page's left) of a paragraph directly in the body.
    right: Option<f32>,
    /// How far the text area runs along the line from its start (vertical writing's page break dashes), for a paragraph directly in the body.
    avail: Option<f32>,
    /// A line laid out in another order than the text's (K0129): each character's position and its left and right edge (`LineGeom::boxes`).
    boxes: Option<std::sync::Arc<[(usize, f32, f32)]>>,
}

impl MarkLine {
    /// Where the character at stop `i` is drawn on the line and how wide: from its stop to the next one, or its own box on a line laid out in another order than the text's
    /// (K0129: there the next stop can be anywhere on the line).
    fn char_box(&self, i: usize) -> (f32, f32) {
        let (offset, at) = self.stops[i];
        if let Some((_, l, r)) = self.boxes.as_ref().and_then(|b| b.iter().find(|b| b.0 == offset)) {
            return (*l, r - l);
        }
        (at, (self.stops.get(i + 1).map_or(at, |s| s.1) - at).max(0.0))
    }


}

#[cfg(test)]
mod tests {
    use super::{COLLAPSED_PAGE_GAP, PAGE_GAP, SIDE_MARGIN, flow_content, page_place};
    use gpui_kit::{px, size};
    use ibis_doc_model::EmuSize;

    #[test]
    fn pages_are_stacked_and_centred() {
        let page = EmuSize::new(7_560_310, 10_692_130);
        let scale = 96.0 / 914_400.0;
        let content = flow_content(size(px(1000.0), px(600.0)), &[page; 3], Some(scale), PAGE_GAP, false);
        let (w, h) = (page.width as f32 * scale, page.height as f32 * scale);
        assert!((f32::from(content.slide_origin.x) - (1000.0 - w) / 2.0).abs() < 0.01);
        assert_eq!(f32::from(content.slide_origin.y), PAGE_GAP);
        assert!((f32::from(content.size.height) - (PAGE_GAP + 3.0 * (h + PAGE_GAP))).abs() < 0.01);
    }

    #[test]
    fn collapsed_pages_use_smaller_gap() {
        let page = EmuSize::new(7_560_310, 10_692_130);
        let scale = 96.0 / 914_400.0;
        let content = flow_content(size(px(1000.0), px(600.0)), &[page; 3], Some(scale), COLLAPSED_PAGE_GAP, false);
        let (_w, h) = (page.width as f32 * scale, page.height as f32 * scale);
        assert_eq!(f32::from(content.slide_origin.y), COLLAPSED_PAGE_GAP);
        assert!((f32::from(content.size.height) - (COLLAPSED_PAGE_GAP + 3.0 * (h + COLLAPSED_PAGE_GAP))).abs() < 0.01);
    }

    #[test]
    fn fitting_uses_the_page_width() {
        let page = EmuSize::new(7_560_310, 10_692_130);
        let content = flow_content(size(px(840.0), px(600.0)), &[page], None, PAGE_GAP, false);
        let w = page.width as f32 * content.scale;
        assert!((w - (840.0 - 2.0 * SIDE_MARGIN)).abs() < 0.01);
    }

    #[test]
    fn side_to_side_pages_are_placed_horizontally() {
        let page = EmuSize::new(7_560_310, 10_692_130);
        let scale = 96.0 / 914_400.0;
        let content = flow_content(size(px(1000.0), px(600.0)), &[page; 3], Some(scale), PAGE_GAP, true);
        let (w, h) = (page.width as f32 * scale, page.height as f32 * scale);
        assert_eq!(f32::from(content.slide_origin.x), PAGE_GAP);
        assert!((f32::from(content.slide_origin.y) - (f32::from(content.size.height) - h) / 2.0).abs() < 0.01);
        assert!((f32::from(content.size.width) - (PAGE_GAP + 3.0 * (w + PAGE_GAP))).abs() < 0.01);
        let (x0, y0) = page_place(&content, &[page; 3], 0, true);
        let (x1, _y1) = page_place(&content, &[page; 3], 1, true);
        assert_eq!(x0, PAGE_GAP);
        assert!((x1 - (PAGE_GAP + w + PAGE_GAP)).abs() < 0.01);
        assert_eq!(y0, f32::from(content.slide_origin.y));
    }
}

/// The grid lines of a page (表示 > グリッド線, #287), in pixels of the page: the drawing grid (描画グリッド, the settings' `w:drawingGrid*`: `DrawingGrid`), not the document grid
/// (`w:docGrid`). Both the lines across (`y_stops`) and the lines down (`x_stops`) are drawn, inside the text area `area` (left, top, right, bottom). Word 365 on Windows
/// (`tasks/doc/requests/2026-11-24-287-gridlines-word-result.md`, `Document.GridDistanceHorizontal` ...): the spacing of the lines is the setting's times the `Every` (9 pt each
/// without the setting); across writing has the `Horizontal` spacing between the lines down and the `Vertical` between the lines across, vertical writing (縦書き) the other way
/// round (`Horizontal` runs along the text). The first line is at the text area's corner (the top; the left, or the right with vertical writing, from which the lines go
/// to the left) and the next ones a step on; with `doNotUseMarginsForDrawingGridOrigin` the lines count from the paper's top left corner plus the origin (`Horizontal` for the lines down, `Vertical` for the lines across, in both
/// text directions) and fill the whole paper; a grid shown every 0 steps draws no lines that way. `scale` is pixels per EMU. `None` when the area is empty.
pub(crate) struct GridLines {
    pub(crate) area: [f32; 4],
    /// The x of each line down.
    pub(crate) x_stops: Vec<f32>,
    /// The y of each line across.
    pub(crate) y_stops: Vec<f32>,
}

pub(crate) fn gridline_stops(setup: Option<ibis_doc_model::PageSetup>, w: f32, h: f32, scale: f32) -> Option<GridLines> {
    let default_margin = 72.0 * EMU_PER_POINT as f32 * scale;
    let (vertical, [margin_l, margin_t, margin_r, margin_b], gutter, gutter_at_top, grid) = match setup {
        Some(s) => (
            matches!(s.direction, ibis_doc_model::CellDirection::TbRl | ibis_doc_model::CellDirection::BtLr),
            [s.left as f32 * scale, s.top as f32 * scale, s.right as f32 * scale, s.bottom as f32 * scale],
            s.gutter as f32 * scale,
            s.gutter_at_top,
            s.drawing_grid,
        ),
        None => (false, [default_margin; 4], 0.0, false, ibis_doc_model::DrawingGrid::default()),
    };
    let (mut left, mut top, mut right, bottom) = (margin_l, margin_t, w - margin_r, h - margin_b);
    // The gutter: on the top (the top of the paper) when set, else on the right of vertical writing and on the left of across writing (Word, Windows, #287).
    if gutter_at_top {
        top += gutter;
    } else if vertical {
        right -= gutter;
    } else {
        left += gutter;
    }
    if right <= left || bottom <= top {
        return None;
    }
    // `Horizontal` runs along the text: across the page for across writing, down it for vertical writing. A grid shown every 0 steps has no lines in that direction (Word 365, screen).
    let step = |spacing: ibis_doc_model::Emu, every: u32| (every > 0 && spacing > 0).then(|| (spacing as f32 * scale * every as f32).max(1.0));
    let (x_step, y_step) = if vertical {
        (step(grid.vertical_spacing, grid.vertical_every), step(grid.horizontal_spacing, grid.horizontal_every))
    } else {
        (step(grid.horizontal_spacing, grid.horizontal_every), step(grid.vertical_spacing, grid.vertical_every))
    };
    // The origins are the paper's own, whatever the text direction: the horizontal one of the lines down, the vertical one of the lines across (Word 365, screen, vertical writing
    // with the origins 18 pt and 36 pt: the lines down at 18 + 20 k, the lines across at 36 + 14 k).
    let (x_origin, y_origin) = (grid.horizontal_origin, grid.vertical_origin);
    let (mut x_stops, mut y_stops) = (Vec::new(), Vec::new());
    // The lines stand at the first line's place and each step on from it; a line on the area's edge only where a step falls on it.
    let lines = |first: f32, step: f32, from: f32, to: f32, out: &mut Vec<f32>| {
        let mut k = ((from - first) / step - 0.001).ceil();
        loop {
            let at = first + k * step;
            if at > to + 0.5 {
                break;
            }
            if at >= from - 0.5 {
                out.push(at);
            }
            k += 1.0;
        }
    };
    let area;
    if grid.origin_from_margins {
        area = [left, top, right, bottom];
        if let Some(x_step) = x_step {
            if vertical {
                // From the area's right edge to the left.
                let mut x = right;
                while x >= left - 0.5 {
                    x_stops.push(x);
                    x -= x_step;
                }
            } else {
                lines(left, x_step, left, right, &mut x_stops);
            }
        }
        if let Some(y_step) = y_step {
            lines(top, y_step, top, bottom, &mut y_stops);
        }
    } else {
        // Counted from the paper's corner, over the whole paper (not the text area only; the lines before the origin too).
        area = [0.0, 0.0, w, h];
        if let Some(x_step) = x_step {
            lines(x_origin as f32 * scale, x_step, 0.0, w, &mut x_stops);
        }
        if let Some(y_step) = y_step {
            lines(y_origin as f32 * scale, y_step, 0.0, h, &mut y_stops);
        }
    }
    Some(GridLines { area, x_stops, y_stops })
}
