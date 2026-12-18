// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 図の圧縮 (図の形式 > 図の圧縮…): the pictures made smaller by taking away
//! the pixels the slide cannot show at the resolution chosen (印刷用 220 ppi,
//! Web 150 ppi, 電子メール 96 ppi), and, if asked, the parts cut off by
//! the crop. A JPEG stays a JPEG (quality 85), a PNG a PNG; a picture that
//! does not get smaller is left alone.

use gpui_kit::component::v_flex;
use gpui_kit::*;
#[cfg(all(any(target_os = "macos", windows, target_os = "linux"), feature = "export"))]
use image::{ImageEncoder as _, ImageFormat};
use ibis_doc_model::{Command, Crop, MediaFormat, MediaId, ShapeId, ShapeKind};

use crate::chrome::SidebarPanel;
use crate::editor::BaseEditor;
use crate::format::with_format;

/// EMU in an inch.
const EMU_PER_INCH: f64 = 914_400.0;

/// The resolution the pictures are compressed to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Resolution {
    /// 高精細 (330 ppi).
    Hd,
    /// 印刷用 (220 ppi).
    #[default]
    Print,
    /// Web (150 ppi).
    Web,
    /// 電子メール (96 ppi).
    Email,
}

impl Resolution {
    pub fn ppi(self) -> f64 {
        match self {
            Resolution::Hd => 330.0,
            Resolution::Print => 220.0,
            Resolution::Web => 150.0,
            Resolution::Email => 96.0,
        }
    }

    pub fn from_dpi(dpi: u32) -> Self {
        match dpi {
            330.. => Resolution::Hd,
            220.. => Resolution::Print,
            150.. => Resolution::Web,
            _ => Resolution::Email,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn dpi(self) -> u32 {
        match self {
            Resolution::Hd => 330,
            Resolution::Print => 220,
            Resolution::Web => 150,
            Resolution::Email => 96,
        }
    }
}

/// What a compress made of one picture.
#[allow(dead_code)]
pub struct Compressed {
    pub data: Vec<u8>,
    pub format: MediaFormat,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

/// Picture `data` (`format`) shown `width_emu` × `height_emu` with `crop`,
/// compressed to `ppi`, with the cropped parts taken off if `delete_crop`;
/// `None` when it cannot be read or does not get smaller.
#[cfg(all(any(target_os = "macos", windows, target_os = "linux"), feature = "export"))]
pub fn compress_picture(data: &[u8], format: MediaFormat, width_emu: i64, height_emu: i64, crop: Crop, ppi: f64, delete_crop: bool) -> Option<Compressed> {
    let (kind, is_jpeg) = match format {
        MediaFormat::Jpeg => (ImageFormat::Jpeg, true),
        MediaFormat::Png => (ImageFormat::Png, false),
        _ => return None,
    };
    if !ibis_formats::image_limit::bytes_within(data) {
        return None;
    }
    // (The inks of a CMYK JPEG become the colours the document shows it in: the picture written is RGB, #450.)
    let mut image = if is_jpeg {
        ibis_office_render::cmyk_jpeg::jpeg_pixels(data)?
    } else {
        // jpeg-ok: a PNG
        image::load_from_memory_with_format(data, kind).ok()?
    };
    let (w0, h0) = (image.width(), image.height());
    let frac = |a: i32, b: i32| (1.0 - (a + b) as f64 / 100_000.0).max(0.01);
    let (fw, fh) = (frac(crop.left, crop.right), frac(crop.top, crop.bottom));
    let cropped = delete_crop && (crop.left != 0 || crop.top != 0 || crop.right != 0 || crop.bottom != 0) && crop.left >= 0 && crop.top >= 0 && crop.right >= 0 && crop.bottom >= 0;
    if cropped {
        let x = (w0 as f64 * crop.left as f64 / 100_000.0).round() as u32;
        let y = (h0 as f64 * crop.top as f64 / 100_000.0).round() as u32;
        let w = ((w0 as f64 * fw).round() as u32).clamp(1, w0 - x.min(w0 - 1));
        let h = ((h0 as f64 * fh).round() as u32).clamp(1, h0 - y.min(h0 - 1));
        image = image.crop_imm(x.min(w0 - 1), y.min(h0 - 1), w, h);
    }
    // The size the whole picture is shown at, inches.
    let (shown_w, shown_h) = if cropped { (width_emu as f64 / EMU_PER_INCH, height_emu as f64 / EMU_PER_INCH) } else { (width_emu as f64 / EMU_PER_INCH / fw, height_emu as f64 / EMU_PER_INCH / fh) };
    let (want_w, want_h) = ((shown_w * ppi).ceil().max(1.0), (shown_h * ppi).ceil().max(1.0));
    let scale = (want_w / image.width() as f64).min(want_h / image.height() as f64).min(1.0);
    if scale < 1.0 {
        let (w, h) = (((image.width() as f64 * scale).round() as u32).max(1), ((image.height() as f64 * scale).round() as u32).max(1));
        image = image.resize_exact(w, h, image::imageops::FilterType::Lanczos3);
    } else if !cropped {
        return None;
    }
    let (width, height) = (image.width(), image.height());
    let mut out = Vec::new();
    if is_jpeg {
        let rgb = image.to_rgb8();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut std::io::Cursor::new(&mut out), 85).write_image(rgb.as_raw(), width, height, image::ExtendedColorType::Rgb8).ok()?;
    } else {
        let rgba = image.to_rgba8();
        image::codecs::png::PngEncoder::new_with_quality(&mut std::io::Cursor::new(&mut out), image::codecs::png::CompressionType::Best, image::codecs::png::FilterType::Adaptive)
            .write_image(rgba.as_raw(), width, height, image::ExtendedColorType::Rgba8)
            .ok()?;
    }
    (out.len() < data.len()).then_some(Compressed { data: out, format, width, height })
}

#[cfg(not(all(any(target_os = "macos", windows, target_os = "linux"), feature = "export")))]
pub(crate) fn compress_picture(_data: &[u8], _format: MediaFormat, _width_emu: i64, _height_emu: i64, _crop: Crop, _ppi: f64, _delete_crop: bool) -> Option<Compressed> {
    None
}

/// The panel's choices (shared by the document and presentation 図の圧縮 dialogs, K0221).
#[derive(Clone, Debug)]
pub struct CompressPanel {
    pub resolution: Resolution,
    pub delete_crop: bool,
    /// Only the selected pictures (else every picture of the file).
    pub selected_only: bool,
}

/// What a control of the dialog changes.
#[derive(Clone, Copy)]
pub enum CompressEdit {
    SelectedOnly(bool),
    DeleteCrop(bool),
    Resolution(Resolution),
}

impl CompressPanel {
    /// The choices the dialog opens with: the selected pictures when there are some.
    pub fn opening(resolution: Resolution, delete_crop: bool, any_selected: bool) -> Self {
        Self { resolution, delete_crop, selected_only: any_selected }
    }

    pub fn edit(&mut self, change: CompressEdit) {
        match change {
            CompressEdit::SelectedOnly(on) => self.selected_only = on,
            CompressEdit::DeleteCrop(on) => self.delete_crop = on,
            CompressEdit::Resolution(r) => self.resolution = r,
        }
    }
}

/// What a screen does for a button of the dialog (OK, キャンセル) or a control of it.
pub type CompressStep = fn(&mut BaseEditor, &mut Window, &mut Context<BaseEditor>);
pub type CompressEditStep = fn(&mut BaseEditor, CompressEdit, &mut Context<BaseEditor>);

/// 図の圧縮 dialog: the single shared dialog built for both document and presentation screens (K0221 R6).
/// Uses the typed `ActionBar::ok_cancel` (K0221 R1/R7: OK primary + Cancel normal, no 適用).
pub fn compress_dialog(
    prefix: &'static str,
    p: &CompressPanel,
    has_selection: bool,
    edit: CompressEditStep,
    ok: CompressStep,
    cancel: CompressStep,
    cx: &mut Context<BaseEditor>,
) -> SidebarPanel {
    let t = crate::i18n::text;
    let id = |name: &str| SharedString::from(format!("{prefix}-compress-{name}"));
    let heading = |label: &str| div().text_sm().text_color(crate::palette::rgb(0x5f6368)).font_weight(FontWeight::SEMIBOLD).mt_2().child(t(label));
    let (resolution, delete_crop, selected_only) = (p.resolution, p.delete_crop, p.selected_only && has_selection);
    let body = v_flex()
        .gap_2()
        .px(px(18.))
        .py(px(8.))
        .p_0()
        .child(heading("docx.compress.target"))
        .child(crate::chrome::radio_group_row(
            "",
            vec![
                crate::chrome::radio_button(id("all"), !selected_only, false, t("docx.compress.entire-file"), cx.listener(move |e, _, _, cx| edit(e, CompressEdit::SelectedOnly(false), cx))).into_any_element(),
                crate::chrome::radio_button(id("selected"), selected_only, !has_selection, t("docx.compress.selected-picture"), cx.listener(move |e, _, _, cx| edit(e, CompressEdit::SelectedOnly(true), cx))).into_any_element(),
            ],
        ))
        .child(heading("docx.compress.options"))
        .child(crate::chrome::checkbox_row(
            "",
            [crate::chrome::checkbox_button(id("delete"), t("docx.compress.delete-cropped"), delete_crop, false, cx.listener(move |e, _, _, cx| edit(e, CompressEdit::DeleteCrop(!delete_crop), cx)))],
        ))
        .child(heading("docx.compress.resolution"))
        .child(crate::chrome::radio_group_row(
            "",
            [
                ("hd", Resolution::Hd, "docx.compress.hd-330-ppi"),
                ("print", Resolution::Print, "docx.compress.print-220-ppi"),
                ("web", Resolution::Web, "docx.compress.web-150-ppi"),
                ("email", Resolution::Email, "docx.compress.email-96-ppi"),
            ]
            .into_iter()
            .map(|(name, value, label)| {
                crate::chrome::radio_button(id(name), resolution == value, false, t(label), cx.listener(move |e, _, _, cx| edit(e, CompressEdit::Resolution(value), cx)))
            }),
        ));
    let bar_prefix = format!("{prefix}-compress");
    let footer = crate::chrome::ActionBar::ok_cancel(
        &bar_prefix,
        cx.listener(move |e, _, w, cx| ok(e, w, cx)),
        cx.listener(move |e, _, w, cx| cancel(e, w, cx)),
    );
    SidebarPanel::with_footer(t("docx.compress.title"), body.into_any_element(), footer)
}

impl BaseEditor {
    /// The media of `uses` (medium, largest width/height shown in EMU, crop) compressed as asked: each medium made once.
    /// Shared by document and presentation screens across all desktop OSes (macOS, Windows, Linux).
    pub fn compress_media(&mut self, uses: &[(MediaId, i64, i64, Crop)], resolution: Resolution, delete_crop: bool) -> (std::collections::HashMap<MediaId, (MediaId, bool)>, usize, usize, usize) {
        let mut medium_ids: Vec<MediaId> = uses.iter().map(|u| u.0).collect();
        medium_ids.sort();
        medium_ids.dedup();
        let (mut count, mut before, mut after) = (0, 0, 0);
        let mut replacement: std::collections::HashMap<MediaId, (MediaId, bool)> = std::collections::HashMap::new();
        for media in medium_ids {
            let Some(m) = self.presentation().media(media).cloned() else { continue };
            let mine: Vec<_> = uses.iter().filter(|u| u.0 == media).collect();
            // The crop is taken off only from a medium one picture shows.
            let take_crop = delete_crop && mine.len() == 1;
            // The largest it is shown at decides the resolution.
            let (w, h) = (mine.iter().map(|u| u.1).max().unwrap_or(1), mine.iter().map(|u| u.2).max().unwrap_or(1));
            let crop = if mine.len() == 1 { mine[0].3 } else { Crop::default() };
            let Some(c) = compress_picture(&m.data, m.format, w, h, crop, resolution.ppi(), take_crop) else { continue };
            before += m.data.len();
            after += c.data.len();
            count += 1;
            let data: std::sync::Arc<[u8]> = c.data.into();
            let new = self.document.ids().add_media(c.format, data.clone());
            self.resources.add_picture(new, c.format, &data);
            replacement.insert(media, (new, take_crop));
        }
        (replacement, count, before, after)
    }

    /// The status line after OK: what was compressed (shared by document, workbook, and presentation screens).
    pub fn report_compressed(&mut self, count: usize, before: usize, after: usize, cx: &mut Context<Self>) {
        let message = if count == 0 {
            crate::i18n::text("docx.compress.no-smaller").to_string()
        } else {
            crate::i18n::plural(
                "docx.compress.compressed-n",
                Some(count as u64),
                &[("n", &count.to_string()), ("before", &(before / 1024).to_string()), ("after", &(after / 1024).to_string())],
            )
        };
        self.set_status(message, cx);
    }
}

impl BaseEditor {
    /// 図の圧縮…: the dialog, the selected pictures its scope when there are some.
    pub fn open_compress_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_text_edit(window, cx);
        let any_selected = self.selected_shapes().iter().any(|s| matches!(s.kind, ShapeKind::Picture(_)));
        if self.uses_shape_edit() {
            with_format!(self, panel_opening(self, crate::shape_state::ShapePanel::Compress));
            self.shape_edit.compress_panel = Some(CompressPanel::opening(Resolution::Print, true, any_selected));
        }
        self.sidebar_open = true;
        cx.notify();
    }

    pub fn close_compress_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.uses_shape_edit() {
            self.shape_edit.compress_panel = None;
        }
        self.close_dialog(window, cx);
    }

    fn edit_compress_panel(&mut self, change: CompressEdit, cx: &mut Context<Self>) {
        if let Some(p) = self.shape_edit.compress_panel.as_mut() {
            p.edit(change);
        }
        cx.notify();
    }

    /// The pictures compressed as asked: each medium made once (for the
    /// largest the slides show it at), its pictures pointed at it. Returns how
    /// many media got smaller and the bytes before and after.
    pub fn compress_pictures(&mut self, resolution: Resolution, delete_crop: bool, selected_only: bool, cx: &mut Context<Self>) -> (usize, usize, usize) {
        let selected: Vec<ShapeId> = self.selected_ids();
        // Every use of each medium: slide, shape, frame size, crop.
        let mut uses: Vec<(MediaId, ibis_doc_model::SlideId, ShapeId, i64, i64, Crop)> = Vec::new();
        for slide in &self.presentation().slides {
            for shape in &slide.shapes {
                if let ShapeKind::Picture(p) = &shape.kind {
                    if p.clip.is_some() || (selected_only && !(slide.id == self.current_slide && selected.contains(&shape.id))) {
                        continue;
                    }
                    uses.push((p.media, slide.id, shape.id, shape.frame.width, shape.frame.height, p.crop));
                }
            }
        }
        let media_uses: Vec<(MediaId, i64, i64, Crop)> = uses.iter().map(|u| (u.0, u.3, u.4, u.5)).collect();
        let (replacement, count, before, after) = self.compress_media(&media_uses, resolution, delete_crop);
        let mut commands = Vec::new();
        for (media, slide, shape, ..) in uses {
            let Some((new, took)) = replacement.get(&media).copied() else { continue };
            let Some(sh) = self.presentation().slide(slide).and_then(|s| s.shape(shape)).cloned() else { continue };
            if let ShapeKind::Picture(mut p) = sh.kind {
                p.media = new;
                if took {
                    p.crop = Crop::default();
                }
                commands.push(Command::SetShapeKind { slide, shape, kind: Box::new(ShapeKind::Picture(p)) });
            }
        }
        if !commands.is_empty() {
            self.run(commands, cx);
        }
        (count, before, after)
    }

    /// OK of the dialog: compress, close, say what was made smaller.
    pub fn apply_compress_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((resolution, delete_crop, selected_only)) = self.shape_edit.compress_panel.as_ref().map(|p| (p.resolution, p.delete_crop, p.selected_only)) else { return };
        let (count, before, after) = self.compress_pictures(resolution, delete_crop, selected_only, cx);
        self.close_compress_panel(window, cx);
        self.report_compressed(count, before, after, cx);
    }

    pub fn compress_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let p = self.shape_edit.compress_panel.clone()?;
        let any_selected = self.selected_shapes().iter().any(|s| matches!(s.kind, ShapeKind::Picture(_)));
        Some(compress_dialog(
            "pptx",
            &p,
            any_selected,
            |e, change, cx| e.edit_compress_panel(change, cx),
            |e, w, cx| e.apply_compress_panel(w, cx),
            |e, w, cx| e.close_compress_panel(w, cx),
            cx,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{compress_picture, Crop, MediaFormat};
    use image::{ImageEncoder as _, Rgb, RgbImage};

    /// A noisy picture, so that it does not compress by itself.
    fn noisy(w: u32, h: u32) -> RgbImage {
        let mut state = 12345u32;
        RgbImage::from_fn(w, h, |x, y| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            Rgb([(x * 255 / w) as u8 ^ (state >> 24) as u8 / 8, (y * 255 / h) as u8, (state >> 16) as u8 / 2])
        })
    }

    fn jpeg(image: &RgbImage) -> Vec<u8> {
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut std::io::Cursor::new(&mut out), 100).write_image(image.as_raw(), image.width(), image.height(), image::ExtendedColorType::Rgb8).unwrap();
        out
    }

    #[test]
    fn pictures_get_smaller() {
        let source = noisy(1600, 800);
        let data = jpeg(&source);
        // Shown 4 × 2 inches: 150 ppi is 600 × 300.
        let made = compress_picture(&data, MediaFormat::Jpeg, 4 * 914_400, 2 * 914_400, Crop::default(), 150.0, false).expect("smaller");
        assert_eq!((made.width, made.height), (600, 300));
        assert!(made.data.len() < data.len() / 4, "{} of {}", made.data.len(), data.len());
        assert!(made.data.starts_with(&[0xff, 0xd8, 0xff]));
        // Already small for its size: left alone.
        assert!(compress_picture(&data, MediaFormat::Jpeg, 20 * 914_400, 10 * 914_400, Crop::default(), 150.0, false).is_none());
        // A PNG stays a PNG, with its alpha.
        let mut png = Vec::new();
        let rgba = image::DynamicImage::ImageRgb8(source).to_rgba8();
        image::codecs::png::PngEncoder::new(&mut std::io::Cursor::new(&mut png)).write_image(rgba.as_raw(), 1600, 800, image::ExtendedColorType::Rgba8).unwrap();
        let made = compress_picture(&png, MediaFormat::Png, 4 * 914_400, 2 * 914_400, Crop::default(), 96.0, false).expect("smaller");
        assert_eq!((made.width, made.height), (384, 192));
        assert!(made.data.starts_with(b"\x89PNG"));
        // Other formats are not touched.
        assert!(compress_picture(&data, MediaFormat::Gif, 914_400, 914_400, Crop::default(), 96.0, false).is_none());
    }

    #[test]
    fn the_cropped_part_goes() {
        let data = jpeg(&noisy(1600, 800));
        // Half cut from the right: the left 800 × 800 stays, shown 2 × 2 inches at 150 ppi: 300 × 300.
        let crop = Crop { left: 0, top: 0, right: 50_000, bottom: 0 };
        let made = compress_picture(&data, MediaFormat::Jpeg, 2 * 914_400, 2 * 914_400, crop, 150.0, true).expect("smaller");
        assert_eq!((made.width, made.height), (300, 300));
        // Kept (not deleted): the whole picture is shown 4 inches wide for a 2-inch window.
        let kept = compress_picture(&data, MediaFormat::Jpeg, 2 * 914_400, 2 * 914_400, crop, 150.0, false).expect("smaller");
        assert_eq!((kept.width, kept.height), (600, 300));
    }
}
