// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The workspace's worksheet parts (`FormatEditor`'s `workspace_*` hooks): the split panes' scrollbars and the frozen panes, drawn
//! over the page the window's workspace (`shell/workspace.rs`) lays out. They were in `shell/workspace.rs`.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::shell::editor::{BaseEditor, SlideLayout, WorkspaceContent};
use crate::shell::palette::rgb;
use crate::ext::*;

#[ibis_office_macros::editor_ext(WorkspaceHooks)]
impl BaseEditor {
    /// Independent horizontal and vertical scrollbars for each split pane (#135).
    pub(crate) fn render_split_scrollbars(&self, content: WorkspaceContent, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (Some(ws), Some(panes)) = (self.workspace_bounds, self.split_panes()) else { return Vec::new() };
        let (split_x, split_y) = self.frozen_split(content).unwrap_or((None, None));
        let ws_w = f32::from(ws.size.width);
        let ws_h = f32::from(ws.size.height);
        let content_w = f32::from(content.size.width).max(ws_w + 1.0);
        let content_h = f32::from(content.size.height).max(ws_h + 1.0);
        let offset = self.workspace_scroll.offset();
        let bar_t = 12.0_f32;
        let track_bg = crate::shell::palette::shade(0.95, 0.92);
        let border_col = rgb(0xdadce0);
        let thumb_bg = crate::shell::palette::shade(0.38, 0.65);

        let mut bars: Vec<AnyElement> = Vec::new();
        let right_to_left = self.current_sheet().is_some_and(|(_, s)| s.right_to_left);
        let h_seg = |id: &'static str, left_px: f32, width_px: f32, scroll_x: f32, max_scroll: f32, axis: crate::shell::split_axis::SplitAxis, cx: &mut Context<Self>| -> AnyElement {
            let w = width_px.max(24.0);
            let ratio_vis = (w / content_w).clamp(0.08, 0.90);
            let thumb_w = (w * ratio_vis).max(20.0).min((w - 4.0).max(4.0));
            let scroll_ratio = if max_scroll > 0.0 { (-scroll_x / max_scroll).clamp(0.0, 1.0) } else { 0.0 };
            let avail = (w - thumb_w - 4.0).max(0.0);
            // (The first pane of a sheet that runs right to left is at the right: its thumb runs from the right.)
            let thumb_x = 2.0 + avail * if right_to_left { 1.0 - scroll_ratio } else { scroll_ratio };
            div()
                .id(id)
                .absolute()
                .bottom_0()
                .left(px(left_px))
                .w(px(w))
                .h(px(bar_t))
                .bg(track_bg)
                .border_t_1()
                .border_r_1()
                .border_color(border_col)
                .cursor_pointer()
                .block_mouse_except_scroll()
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.on_split_scrollbar_down(axis, e.position, cx);
                }))
                .on_mouse_move(cx.listener(Self::on_pointer_move))
                .on_mouse_up(MouseButton::Left, cx.listener(Self::on_pointer_up))
                .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_pointer_up))
                .child(
                    div()
                        .absolute()
                        .top(px(2.0))
                        .left(px(thumb_x))
                        .w(px(thumb_w))
                        .h(px(bar_t - 4.0))
                        .rounded(px(4.0))
                        .bg(thumb_bg),
                )
                .into_any_element()
        };
        let v_seg = |id: &'static str, top_px: f32, height_px: f32, scroll_y: f32, max_scroll: f32, axis: crate::shell::split_axis::SplitAxis, cx: &mut Context<Self>| -> AnyElement {
            let h = height_px.max(24.0);
            let ratio_vis = (h / content_h).clamp(0.08, 0.90);
            let thumb_h = (h * ratio_vis).max(20.0).min((h - 4.0).max(4.0));
            let scroll_ratio = if max_scroll > 0.0 { (-scroll_y / max_scroll).clamp(0.0, 1.0) } else { 0.0 };
            let avail = (h - thumb_h - 4.0).max(0.0);
            let thumb_y = 2.0 + avail * scroll_ratio;
            div()
                .id(id)
                .absolute()
                .map(|d| if right_to_left { d.left_0() } else { d.right_0() })
                .top(px(top_px))
                .w(px(bar_t))
                .h(px(h))
                .bg(track_bg)
                .map(|d| if right_to_left { d.border_r_1() } else { d.border_l_1() })
                .border_b_1()
                .border_color(border_col)
                .cursor_pointer()
                .block_mouse_except_scroll()
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.on_split_scrollbar_down(axis, e.position, cx);
                }))
                .on_mouse_move(cx.listener(Self::on_pointer_move))
                .on_mouse_up(MouseButton::Left, cx.listener(Self::on_pointer_up))
                .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_pointer_up))
                .child(
                    div()
                        .absolute()
                        .left(px(2.0))
                        .top(px(thumb_y))
                        .w(px(bar_t - 4.0))
                        .h(px(thumb_h))
                        .rounded(px(4.0))
                        .bg(thumb_bg),
                )
                .into_any_element()
        };

        let head_w = self.current_sheet().map_or(0.0, |(_, s)| if s.headings { crate::shell::sheet_metrics::row_header_width(s) } else { 0.0 });
        let head_h = self.current_sheet().map_or(0.0, |(_, s)| if s.headings { crate::shell::sheet_metrics::column_header_height(s) } else { 0.0 });
        if let Some(sx) = split_x {
            // (In a sheet that runs right to left the first pane is at the right, `sx` is where it begins, and the other pane is left of it.)
            let first_w = if right_to_left { ws_w - sx } else { sx };
            let left_w = first_w.clamp(24.0, (ws_w - bar_t - 24.0).max(24.0));
            let right_w = (ws_w - bar_t - left_w).max(24.0);
            // (A sheet that runs right to left has the vertical bar at the left edge: the horizontal ones begin after it.)
            let max_lead_x = if right_to_left { 0.0 } else { (sx - head_w).max(0.0) };
            let max_right = (content_w - ws_w).max(1.0);
            let (right_scrolled, right_range) = match self.rtl_left_pane_scroll() {
                // (The pane at the left of a sheet that runs right to left: how far its page is from the first columns.)
                Some((from_right, range)) => (-from_right, range),
                None => (-(max_lead_x - (f32::from(offset.x) + f32::from(panes.main_lead.x))), (max_lead_x + max_right).max(1.0)),
            };
            let (first_at, second_at) = if right_to_left { (ws_w - left_w, bar_t) } else { (0.0, left_w) };
            bars.push(h_seg("split-scrollbar-h-left", first_at, left_w, f32::from(panes.shift.x), (content_w - first_w).max(1.0), crate::shell::split_axis::SplitAxis::ScrollHLeft, cx));
            bars.push(h_seg("split-scrollbar-h-right", second_at, right_w, right_scrolled, right_range, crate::shell::split_axis::SplitAxis::ScrollHRight, cx));
        } else {
            bars.push(h_seg("split-scrollbar-h-right", if right_to_left { bar_t } else { 0.0 }, (ws_w - bar_t).max(24.0), f32::from(offset.x), (content_w - ws_w).max(1.0), crate::shell::split_axis::SplitAxis::ScrollHRight, cx));
        }

        if let Some(sy) = split_y {
            let top_h = sy.clamp(24.0, (ws_h - bar_t - 24.0).max(24.0));
            let bottom_h = (ws_h - bar_t - top_h).max(24.0);
            let max_lead_y = (sy - head_h).max(0.0);
            let max_down = (content_h - ws_h).max(1.0);
            let bottom_scrolled = -(max_lead_y - (f32::from(offset.y) + f32::from(panes.main_lead.y)));
            bars.push(v_seg("split-scrollbar-v-top", 0.0, top_h, f32::from(panes.shift.y), (content_h - sy).max(1.0), crate::shell::split_axis::SplitAxis::ScrollVTop, cx));
            bars.push(v_seg("split-scrollbar-v-bottom", top_h, bottom_h, bottom_scrolled, (max_lead_y + max_down).max(1.0), crate::shell::split_axis::SplitAxis::ScrollVBottom, cx));
        } else {
            bars.push(v_seg("split-scrollbar-v-bottom", 0.0, (ws_h - bar_t).max(24.0), f32::from(offset.y), (content_h - ws_h).max(1.0), crate::shell::split_axis::SplitAxis::ScrollVBottom, cx));
        }
        bars
    }


    /// What the headers take of the workspace (left, top, right): the floating objects are drawn only in the rest.
    pub(crate) fn cell_area_insets(&self) -> (Pixels, Pixels, Pixels) {
        match self.current_sheet() {
            Some((_, sheet)) if sheet.headings && !self.page_layout_shown() => {
                let (left, right) = crate::shell::sheet_metrics::row_header_room(sheet);
                (px(left), px(crate::shell::sheet_metrics::column_header_height(sheet)), px(right))
            }
            _ => (Pixels::ZERO, Pixels::ZERO, Pixels::ZERO),
        }
    }

    /// The frozen rows (which scroll only sideways), the frozen columns
    /// (only up and down) and their corner (not at all), each a copy of the
    /// page clipped to its part of the workspace, with a line along their
    /// edge, as Excel draws ウィンドウ枠の固定.
    pub(crate) fn render_frozen_panes(&self, layout: SlideLayout, content: WorkspaceContent, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some((split_x, split_y)) = self.frozen_split(content) else { return Vec::new() };
        let offset = self.workspace_scroll.offset();
        let mut panes = Vec::new();
        // Split panes (表示 > 分割) are scrolled on their own (`pane_shift`),
        // by the wheel over them; frozen ones not at all.
        let pane_shift = self.pane_shift();
        let split = self.split_panes().is_some();
        // A sheet that runs right to left has its frozen columns at the right of the window: a pane of them is at the right, and its page is put so its right end is at the window's.
        let right_to_left = self.current_sheet().is_some_and(|(_, s)| s.right_to_left);
        let window_width = self.workspace_bounds.map_or(f32::from(content.size.width), |b| f32::from(b.size.width));
        let pane = |this: &Self, id: &'static str, width: Option<f32>, height: Option<f32>, shift: Point<Pixels>, cx: &mut Context<Self>| {
            // The pane's left edge, and its page's left edge in it (`shift` is the page's in the workspace).
            let (pane_left, shift) = match width {
                Some(w) if right_to_left => {
                    let left = ibis_office_base::text_direction::Direction::RightToLeft.span_left(0.0, w, window_width);
                    (left, point(shift.x - px(left), shift.y))
                }
                _ => (0.0, shift),
            };
            // The part of the headers' bands over this pane is left out of what is drawn in it, as it is of the main page.
            let (head_left, head_top, head_right) = this.cell_area_insets();
            let pane_width = width.unwrap_or(window_width);
            let right_gap = window_width - (pane_left + pane_width);
            let insets = (px((f32::from(head_left) - pane_left).max(0.0)), head_top, px((f32::from(head_right) - right_gap).max(0.0)));
            div()
                .id(id)
                .absolute()
                .top_0()
                .left(px(pane_left))
                .map(|d| match width {
                    Some(w) => d.w(px(w)),
                    None => d.w_full(),
                })
                .map(|d| match height {
                    Some(h) => d.h(px(h)),
                    None => d.h_full(),
                })
                .overflow_hidden()
                // The sheet scrolled under it gets no presses, but the wheel
                // still scrolls it.
                .block_mouse_except_scroll()
                .on_mouse_move(cx.listener(Self::on_pointer_move))
                .on_mouse_up(MouseButton::Left, cx.listener(Self::on_pointer_up))
                .when(split, |d| {
                    let (across, down) = (width.is_some(), height.is_some());
                    d.on_scroll_wheel(cx.listener(move |this, e: &ScrollWheelEvent, _, cx| {
                        if this.scroll_split_pane(e, across, down, cx) {
                            cx.stop_propagation();
                        }
                    }))
                })
                .child(crate::shell::cell_area_clip::cell_area_only(
                    insets,
                    div()
                        .absolute()
                        .left(shift.x)
                        .top(shift.y)
                        .w(content.size.width)
                        .h(content.size.height)
                        .child(this.render_slide(layout, content, cx)),
                ))
                .into_any_element()
        };
        let main_lead = self.main_pane_lead();
        if let Some(h) = split_y {
            panes.push(pane(self, "frozen-rows", None, Some(h), point(offset.x + main_lead.x, pane_shift.y), cx));
        }
        // (The frozen panes' width: from the window's left edge to where the frozen columns end, or from where they begin to the window's right edge.)
        let frozen_width = |x: f32| ibis_office_base::text_direction::Direction::from_right_to_left(right_to_left).x(x, window_width);
        let columns_left = self.frozen_columns_left(content);
        if let Some(w) = split_x {
            panes.push(pane(self, "frozen-columns", Some(frozen_width(w)), None, point(columns_left, offset.y + main_lead.y), cx));
        }
        if let (Some(w), Some(h)) = (split_x, split_y) {
            panes.push(pane(self, "frozen-corner", Some(frozen_width(w)), Some(h), point(columns_left, pane_shift.y), cx));
        }
        if split {
            let bar_size = 4.0;
            let bar_bg = rgb(0xD4D4D4);
            let border_color = rgb(0x808080);

            // Horizontal split bar
            if let Some(h) = split_y {
                let bar = div()
                    .id("split-bar-h")
                    .absolute()
                    .left_0()
                    .top(px(h - bar_size / 2.0))
                    .w_full()
                    .h(px(bar_size))
                    .bg(bar_bg)
                    .border_y_1()
                    .border_color(border_color)
                    .cursor(crate::shell::cursor_place::CursorPlace::DividerUpDown.cursor())
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.on_split_down(crate::shell::split_axis::SplitAxis::Horizontal, e, cx);
                    }))
                    .on_mouse_move(cx.listener(Self::on_pointer_move))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::on_pointer_up));
                panes.push(bar.into_any_element());
            }

            // Vertical split bar
            if let Some(w) = split_x {
                let bar = div()
                    .id("split-bar-v")
                    .absolute()
                    .top_0()
                    .left(px(w - bar_size / 2.0))
                    .w(px(bar_size))
                    .h_full()
                    .bg(bar_bg)
                    .border_x_1()
                    .border_color(border_color)
                    .cursor(crate::shell::cursor_place::CursorPlace::DividerLeftRight.cursor())
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.on_split_down(crate::shell::split_axis::SplitAxis::Vertical, e, cx);
                    }))
                    .on_mouse_move(cx.listener(Self::on_pointer_move))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::on_pointer_up));
                panes.push(bar.into_any_element());
            }

            // Intersection corner
            if let (Some(w), Some(h)) = (split_x, split_y) {
                let corner = div()
                    .id("split-bar-both")
                    .absolute()
                    .left(px(w - bar_size / 2.0))
                    .top(px(h - bar_size / 2.0))
                    .w(px(bar_size))
                    .h(px(bar_size))
                    .bg(bar_bg)
                    .cursor(crate::shell::cursor_place::CursorPlace::DividerBoth.cursor())
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.on_split_down(crate::shell::split_axis::SplitAxis::Both, e, cx);
                    }))
                    .on_mouse_move(cx.listener(Self::on_pointer_move))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::on_pointer_up));
                panes.push(corner.into_any_element());
            }

            // Guide lines while dragging
            if let Some(drag) = self.sheet_state().and_then(|s| s.split_drag) {
                let guide_color = rgb(crate::shell::sheet_metrics::SELECTION_COLOR);
                let ws_origin = self.workspace_bounds.map_or(Point::default(), |b| b.origin);
                let cur_x = drag.current.x - ws_origin.x;
                let cur_y = drag.current.y - ws_origin.y;
                if drag.axis == crate::shell::split_axis::SplitAxis::Vertical || drag.axis == crate::shell::split_axis::SplitAxis::Both {
                    panes.push(div().id("split-guide-v").absolute().top_0().left(cur_x - px(1.)).w(px(2.)).h_full().bg(guide_color).into_any_element());
                }
                if drag.axis == crate::shell::split_axis::SplitAxis::Horizontal || drag.axis == crate::shell::split_axis::SplitAxis::Both {
                    panes.push(div().id("split-guide-h").absolute().left_0().top(cur_y - px(1.)).w_full().h(px(2.)).bg(guide_color).into_any_element());
                }
            }
        } else {
            let line = rgb(crate::shell::sheet_metrics::FROZEN_LINE);
            // K0172 (R8, D2=A): when limited grid is on, frozen divider lines end at the grid's last column/row
            // using the same `limited_grid::band_spans` helper as `render_sheet_headers`.
            let limited_spans = crate::shell::settings_dialog::limited_grid().then(|| {
                let (shape, sheet) = self.current_sheet()?;
                let (col_cap, row_cap) = super::limited_grid::size(self.presentation(), self.current_slide, sheet, crate::shell::settings_dialog::grid_default());
                let (lw, lh) = super::limited_grid::limit_px(sheet, content.scale, Some((col_cap, row_cap)))?;
                let (head_w, head_h) = (super::sheet_ui::row_header_width(sheet), crate::shell::sheet_metrics::column_header_height(sheet));
                let win_h = self.workspace_bounds.map_or(f32::from(content.size.height), |b| f32::from(b.size.height));
                let (orig_x, orig_y) = (f32::from(content.slide_origin.x) + shape.frame.x as f32 * content.scale, f32::from(content.slide_origin.y) + shape.frame.y as f32 * content.scale);
                let (grid_end_x, grid_end_y) = (orig_x + lw, orig_y + lh);
                let direction = ibis_office_base::text_direction::Direction::from_right_to_left(right_to_left);
                let canvas_w = super::sheet_view::canvas_size(sheet, shape.frame, content.scale, &self.resources).0;
                let mirror_end_x = orig_x + direction.x(lw, canvas_w);
                let mirror_start_x = orig_x + direction.x(0.0, canvas_w);
                let (frozen_cols, frozen_rows) = sheet.frozen.unwrap_or((0, 0));
                let sx = split_x.unwrap_or_else(|| direction.x(head_w, window_width).max(0.0));
                let sy = split_y.unwrap_or(head_h);
                Some(super::limited_grid::band_spans(super::limited_grid::BandSpansInput {
                    win_size: (window_width, win_h),
                    head_size: (head_w, head_h),
                    grid_end: (grid_end_x, grid_end_y),
                    scroll_shift: (f32::from(offset.x + main_lead.x), f32::from(offset.y + main_lead.y)),
                    pane_shift: (f32::from(pane_shift.x), f32::from(pane_shift.y)),
                    frozen_left_rtl: f32::from(columns_left),
                    split: (sx, sy),
                    frozen_counts: (frozen_cols, frozen_rows),
                    grid_caps: (col_cap as usize, row_cap as usize),
                    right_to_left,
                    mirror_span_x: (mirror_end_x, mirror_start_x),
                }))
            }).flatten();
            if let Some(h) = split_y {
                match limited_spans {
                    Some(s) if h <= s.row.1 + 0.5 => {
                        panes.push(div().absolute().left(px(s.col.0)).top(px(h - 1.0)).w(px((s.col.1 - s.col.0).max(0.0))).h(px(1.)).bg(line).into_any_element());
                    }
                    Some(_) => {}
                    None => panes.push(div().absolute().left_0().top(px(h - 1.0)).w_full().h(px(1.)).bg(line).into_any_element()),
                }
            }
            if let Some(w) = split_x {
                // The line is on the frozen columns' side that faces the cells: the right of them, the left of them in a sheet that runs right to left.
                let x = if right_to_left { w } else { w - 1.0 };
                match limited_spans {
                    Some(s) if (!right_to_left && w <= s.col.1 + 0.5) || (right_to_left && w >= s.col.0 - 0.5) => {
                        panes.push(div().absolute().top(px(s.row.0)).left(px(x)).h(px((s.row.1 - s.row.0).max(0.0))).w(px(1.)).bg(line).into_any_element());
                    }
                    Some(_) => {}
                    None => panes.push(div().absolute().top_0().left(px(x)).h_full().w(px(1.)).bg(line).into_any_element()),
                }
            }
        }
        panes
    }
}
