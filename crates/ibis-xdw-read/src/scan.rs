// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
use ibis_pdf::{DisplayCmd, ObjectId, PageInfo, PageScene, PdfRect};
use image::{ImageFormat, ImageReader};
use std::io::Cursor;

use crate::{Document, Error, Page, Result};

pub(crate) const POINTS_PER_UNIT: f32 = 72.0 / 2540.0;

impl<B: AsRef<[u8]>> Document<B> {
    /// Build a fixed-layout scene for a blank page, a JPEG scan, or a page
    /// containing supported EMF scan or vector records.
    pub fn page_scene(&self, index: usize, page: &Page<'_>) -> Result<PageScene> {
        let index32 = u32::try_from(index).map_err(|_| Error::Limit)?;
        let object_number = index32.checked_add(1).ok_or(Error::Limit)?;
        let bounds = PdfRect {
            x0: 0.0,
            y0: 0.0,
            x1: page.width as f32 * POINTS_PER_UNIT,
            y1: page.height as f32 * POINTS_PER_UNIT,
        };
        let mut display_list = Vec::new();
        for (order, object) in page.objects.iter().enumerate() {
            let drawing = self
                .object_drawing(object)?
                .ok_or(Error::UnsupportedDrawing)?;
            let full_page = object.kind == 0x8010
                && object.x == 0
                && object.y == 0
                && object.size == Some((page.width, page.height));
            let render_vector = || {
                crate::vector_emf::render(
                    page,
                    object,
                    &drawing.bytes,
                    |picture, data, bounds, budget| {
                        crate::scan_emf::picture_command(
                            self, object, picture, data, 0, bounds, budget,
                        )
                    },
                )
            };
            let commands = match drawing.kind {
                5 if full_page => vec![decode_jpeg(&drawing.bytes, object.rotation, bounds)?],
                4 if full_page => match crate::scan_emf::render(self, object, page, &drawing.bytes)
                {
                    Err(Error::UnsupportedDrawing) => render_vector()?,
                    result => result?,
                },
                4 if object.kind != 0x8010 => render_vector()?,
                1 if object.kind == 0x802e => crate::wmf_text::render(object, &drawing.bytes)?,
                _ => return Err(Error::UnsupportedDrawing),
            };
            if display_list.len().saturating_add(commands.len()) > 250_000 {
                return Err(Error::Limit);
            }
            if order != 0 {
                display_list.push(DisplayCmd::SetClipRect(None));
            }
            display_list.extend(commands);
        }
        Ok(PageScene {
            info: PageInfo {
                index,
                object_id: ObjectId::new(object_number, 0),
                media_box: bounds,
                crop_box: bounds,
                rotate: 0,
            },
            display_list,
            text_index: Default::default(),
        })
    }
}

/// A JPEG scan of a page, kept as its file: only its header is read here (its size, inside the app's one limit), and it is read when it is drawn, at the size it is drawn at
/// (an A3 scan at 600 dpi seen as a page is a small picture). `rotation` is turned clockwise after it is read.
pub(crate) fn decode_jpeg(bytes: &[u8], rotation: i64, bounds: PdfRect) -> Result<DisplayCmd> {
    let (width, height) = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Jpeg).into_dimensions().map_err(|_| Error::Invalid)?;
    // The one gate (K0298: a scan over the limit that its data can fill is kept, and read shrunk when it is drawn).
    if ibis_ooxml::image_limit::readable_size(bytes) != Some((width, height)) {
        return Err(Error::Limit);
    }
    let rotation = match rotation.rem_euclid(360) {
        turn @ (0 | 90 | 180 | 270) => turn as u16,
        _ => return Err(Error::UnsupportedDrawing),
    };
    Ok(DisplayCmd::picture(bounds, width, height, rotation, false, false, bytes.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotated_scan_preserves_bounds_and_is_read_as_the_file_turned() {
        let mut jpeg = Vec::new();
        let pixels = [255, 0, 0, 255, 0, 0, 0, 0, 255, 0, 0, 255];
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 100)
            .encode(&pixels, 2, 2, image::ExtendedColorType::Rgb8)
            .unwrap();
        let bounds = PdfRect { x0: 0.0, y0: 0.0, x1: 840.0, y1: 594.0 };
        let DisplayCmd::DrawPicture { bounds: actual, width, height, matrix, bytes } = decode_jpeg(&jpeg, 90, bounds).unwrap() else {
            panic!("expected a picture kept as its file");
        };
        assert_eq!((actual, width, height), (bounds, 2, 2));
        assert_eq!(ibis_pixels::picture_turn(matrix), ibis_pixels::PictureTurn::Quarter { rotation: 90, flip_h: false, flip_v: false });
        assert_eq!(&*bytes, &jpeg[..]);
        assert_eq!(decode_jpeg(&jpeg, 45, bounds), Err(Error::UnsupportedDrawing));
        assert_eq!(decode_jpeg(&jpeg[..5], 0, bounds), Err(Error::Invalid));
    }

    /// An A3 scan at 600 dpi (7016 x 9933, 70 Mpx) opens (no pixel budget on a scan) and is read at the size the page is shown at, a small picture.
    #[test]
    fn an_a3_scan_at_600_dpi_is_a_picture_read_at_the_size_shown() {
        let (w, h) = (7016u32, 9933u32);
        let gray = vec![200u8; (w * h) as usize];
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 50).encode(&gray, w, h, image::ExtendedColorType::L8).unwrap();
        drop(gray);
        let bounds = PdfRect { x0: 0.0, y0: 0.0, x1: 842.0, y1: 1191.0 };
        let DisplayCmd::DrawPicture { width, height, bytes, .. } = decode_jpeg(&jpeg, 0, bounds).unwrap() else { panic!("a picture") };
        assert_eq!((width, height), (w, h));
        let target = ibis_pixels::cover_target((w, h), (702, 993)).unwrap();
        let small = ibis_pixels::read_at(&bytes, Some(target)).unwrap();
        assert_eq!((small.width(), small.height()), target);
        assert!(target.0 < 800 && target.1 < 1100);
    }
}
