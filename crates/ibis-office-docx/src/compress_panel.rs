// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 図の圧縮・画像のサイズと品質設定 (Word の「図の圧縮…」「画像のサイズと品質」、DOCX-OPTIONS-011).
use gpui_kit::*;
use ibis_doc_model::{Block, Crop, FlowCommand, FlowPos, FlowRunKind, MediaId, ShapeKind};

use crate::ext::*;
use crate::shell::chrome::SidebarPanel;
use crate::shell::compress::{CompressEdit, CompressPanel, Resolution, compress_dialog};
use crate::shell::editor::BaseEditor;

/// Collect all picture usages across document blocks.
/// Returns `(media_id, pos, width_emu, height_emu, crop, is_shape)`.
// limit-ok: tables nest at most ibis_doc_model::MAX_TABLE_NESTING (64) levels in a document that is read or made, so this walk of cells inside cells is at most that deep
fn collect_pictures_in_blocks(blocks: &[Block], out: &mut Vec<(MediaId, FlowPos, i64, i64, Crop, bool)>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                let mut offset = 0;
                for r in &p.runs {
                    match &r.kind {
                        FlowRunKind::Picture { media, size, look } => {
                            out.push((*media, FlowPos::new(p.id, offset), size.width, size.height, look.crop, false));
                        }
                        FlowRunKind::Shape(s) => {
                            if let ShapeKind::Picture(pic) = &s.kind {
                                out.push((pic.media, FlowPos::new(p.id, offset), s.frame.width, s.frame.height, pic.crop, true));
                            }
                        }
                        _ => {}
                    }
                    offset += r.len();
                }
            }
            Block::Table(t) => {
                for r in &t.rows {
                    for c in &r.cells {
                        collect_pictures_in_blocks(&c.blocks, out);
                    }
                }
            }
        }
    }
}

#[ibis_office_macros::editor_ext(CompressPanelExt)]
impl BaseEditor {
    pub fn open_docx_compress_panel(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = self.doc_state_mut() {
            s.tab_edit = None;
        }
        let has_pic = self.picture_at_caret().is_some();
        let default_res = self.default_image_dpi().map(Resolution::from_dpi).unwrap_or(Resolution::Print);
        let discard_crop = self.is_discard_image_editing_data() || true;
        if let Some(s) = self.doc_state_mut() {
            // The picture pane, if it is open, stays behind the dialog (K0134 P-25).
            s.table_size = None;
            s.font_edit = None;
            s.color_edit = None;
            s.paragraph_edit = None;
            s.style_edit = None;
            s.link = None;
            s.find = None;
            s.comments = None;
            s.compress_panel = Some(CompressPanel::opening(default_res, discard_crop, has_pic));
        }
        self.sidebar_open = true;
        cx.notify();
    }

    pub(crate) fn close_docx_compress_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = self.doc_state_mut() {
            s.compress_panel = None;
        }
        self.close_dialog(window, cx);
    }

    pub(crate) fn edit_docx_compress_panel(&mut self, change: CompressEdit, cx: &mut Context<Self>) {
        if let Some(p) = self.doc_state_mut().and_then(|s| s.compress_panel.as_mut()) {
            p.edit(change);
        }
        cx.notify();
    }

    pub fn docx_compress_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let p = self.doc_state()?.compress_panel.clone()?;
        let has_pic = self.picture_at_caret().is_some();
        Some(compress_dialog(
            "docx",
            &p,
            has_pic,
            |e, change, cx| e.edit_docx_compress_panel(change, cx),
            |e, w, cx| e.apply_docx_compress_panel(w, cx),
            |e, w, cx| e.close_docx_compress_panel(w, cx),
            cx,
        ))
    }

    pub(crate) fn apply_docx_compress_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((resolution, delete_crop, selected_only)) = self
            .doc_state()
            .and_then(|s| s.compress_panel.as_ref())
            .map(|p| (p.resolution, p.delete_crop, p.selected_only))
        else {
            return;
        };
        let (count, before, after) = self.compress_docx_pictures(resolution, delete_crop, selected_only, cx);
        self.close_docx_compress_panel(window, cx);
        self.report_compressed(count, before, after, cx);
    }

    /// Compress pictures across the document according to `resolution` and `delete_crop`.
    /// Works on all desktop OSes (macOS, Windows, Linux) via `BaseEditor::compress_media` (K0221).
    pub(crate) fn compress_docx_pictures(
        &mut self,
        resolution: Resolution,
        delete_crop: bool,
        selected_only: bool,
        cx: &mut Context<Self>,
    ) -> (usize, usize, usize) {
        let mut uses = Vec::new();
        if let Some(flow) = self.flow() {
            collect_pictures_in_blocks(&flow.body, &mut uses);
            collect_pictures_in_blocks(&flow.header, &mut uses);
            collect_pictures_in_blocks(&flow.footer, &mut uses);
            collect_pictures_in_blocks(&flow.header_first, &mut uses);
            collect_pictures_in_blocks(&flow.footer_first, &mut uses);
            collect_pictures_in_blocks(&flow.header_even, &mut uses);
            collect_pictures_in_blocks(&flow.footer_even, &mut uses);
        }
        let caret_pic = self.picture_at_caret().map(|(at, ..)| at);
        if selected_only {
            if let Some(at) = caret_pic {
                uses.retain(|u| u.1 == at);
            } else {
                return (0, 0, 0);
            }
        }

        let media_uses: Vec<(MediaId, i64, i64, Crop)> = uses.iter().map(|u| (u.0, u.2, u.3, u.4)).collect();
        let (replacement, count, before, after) = self.compress_media(&media_uses, resolution, delete_crop);

        let mut commands = Vec::new();
        for (media, pos, ..) in uses {
            let Some((new_media, took)) = replacement.get(&media).copied() else { continue };
            commands.push(FlowCommand::CompressPicture { at: pos, media: new_media, reset_crop: took });
        }

        if !commands.is_empty() {
            crate::document_values::COMPRESS_PICTURES.run(self, commands, cx);
        }

        (count, before, after)
    }

    // ----- Word Options: 画像のサイズと品質 (Image Size and Quality) -----

    pub(crate) fn is_do_not_compress_images(&self) -> bool {
        self.flow().is_some_and(|f| f.do_not_compress_images)
    }

    pub(crate) fn set_do_not_compress_images(&mut self, val: bool, cx: &mut Context<Self>) {
        crate::document_values::DO_NOT_COMPRESS_IMAGES.set(self, val, cx);
    }

    pub(crate) fn toggle_do_not_compress_images(&mut self, cx: &mut Context<Self>) {
        let cur = self.is_do_not_compress_images();
        self.set_do_not_compress_images(!cur, cx);
    }

    pub(crate) fn is_discard_image_editing_data(&self) -> bool {
        self.flow().is_some_and(|f| f.discard_image_editing_data)
    }

    pub(crate) fn set_discard_image_editing_data(&mut self, val: bool, cx: &mut Context<Self>) {
        crate::document_values::DISCARD_IMAGE_EDITING_DATA.set(self, val, cx);
    }

    pub(crate) fn toggle_discard_image_editing_data(&mut self, cx: &mut Context<Self>) {
        let cur = self.is_discard_image_editing_data();
        self.set_discard_image_editing_data(!cur, cx);
    }

    pub(crate) fn default_image_dpi(&self) -> Option<u32> {
        self.flow().and_then(|f| f.default_image_dpi)
    }

    pub(crate) fn set_default_image_dpi(&mut self, dpi: Option<u32>, cx: &mut Context<Self>) {
        crate::document_values::DEFAULT_IMAGE_DPI.set(self, dpi, cx);
    }
}
