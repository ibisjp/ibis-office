// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/292)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use std::io::Cursor;

use ibis_formats::zip::Archive;
use ibis_ooxml::Relationship;
use ibis_pdf::{DisplayCmd, PdfRect};
use image::{ImageFormat, ImageReader};
use roxmltree::Node;

use super::{MAX_PART, Matrix, rel_id, relationships};

pub(crate) const IMAGE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
pub const MAX_PAGE_ENCODED: usize = 16 * 1024 * 1024;

pub(super) struct Bitmaps<'a, 'i> {
    archive: &'a Archive<'i>,
    page: &'a str,
    rels: Vec<Relationship>,
    remaining_encoded: usize,
}

impl<'a, 'i> Bitmaps<'a, 'i> {
    pub(super) fn new(archive: &'a Archive<'i>, page: &'a str) -> Self {
        let rels = if archive.contains(&ibis_ooxml::package::relationships_part(page)) {
            relationships(archive, page).unwrap_or_default()
        } else {
            Vec::new()
        };
        Self {
            archive,
            page,
            rels,
            remaining_encoded: MAX_PAGE_ENCODED,
        }
    }

    pub(super) fn draw(
        &mut self,
        foreign: Node<'_, '_>,
        transform: Matrix,
        (x, y, width, height): (f64, f64, f64, f64),
    ) -> Option<DisplayCmd> {
        if width <= 0.0 || height <= 0.0 || self.remaining_encoded == 0 {
            return None;
        }
        if foreign.attribute("ForeignType") != Some("Bitmap") {
            return None;
        }
        let id = rel_id(foreign)?;
        let target = self
            .rels
            .iter()
            .find(|rel| rel.id == id && rel.kind == IMAGE_REL)?
            .target_part(self.page)?;
        let bytes = self
            .archive
            .read_bounded(&target, MAX_PART.min(self.remaining_encoded))
            .ok()??;
        self.remaining_encoded -= bytes.len();
        let format = match image::guess_format(&bytes).ok()? {
            format @ (ImageFormat::Png | ImageFormat::Jpeg) => format,
            _ => return None,
        };
        let reader = || ImageReader::with_format(Cursor::new(&bytes), format);
        let (pixels_x, pixels_y) = reader().into_dimensions().ok()?;
        if pixels_x == 0 || pixels_y == 0 || !ibis_formats::image_limit::within(pixels_x, pixels_y) {
            return None;
        }
        // The picture is kept as its file and read when it is drawn, at the size it is drawn at (no pixel budget: nothing is decoded here), placed by the page's matrix: whatever it
        // turns, mirrors or skews (`DisplayCmd::DrawPicture`).
        let (matrix, bounds) = placement(transform, (x, y, width, height))?;
        Some(DisplayCmd::DrawPicture { bounds, width: pixels_x, height: pixels_y, matrix, bytes: bytes.into() })
    }
}

/// The matrix of a picture of `width` x `height` at `(x, y)` of the drawing (y up) on the page (y down), as a `DrawPicture` has it: the picture's right is the page's `(a, b) * width`, its
/// down is `(-c, -d) * height` and its upper left corner is where the matrix puts `(x, y + height)`; and the box around it. `None` for a size that is not finite.
fn placement(transform: Matrix, (x, y, width, height): (f64, f64, f64, f64)) -> Option<([f32; 6], PdfRect)> {
    let [a, b, c, d, _, _] = transform.0;
    let (origin_x, origin_y) = transform.point(x, y + height);
    let (origin_x, origin_y) = (f64::from(origin_x), f64::from(origin_y));
    let (right, down) = ((a * width, b * width), (-c * height, -d * height));
    let corners = [(origin_x, origin_y), (origin_x + right.0, origin_y + right.1), (origin_x + down.0, origin_y + down.1), (origin_x + right.0 + down.0, origin_y + right.1 + down.1)];
    if corners.iter().any(|&(px, py)| !(px.is_finite() && py.is_finite())) {
        return None;
    }
    let (x0, x1) = corners.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &(px, _)| (lo.min(px), hi.max(px)));
    let (y0, y1) = corners.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &(_, py)| (lo.min(py), hi.max(py)));
    Some(([right.0 as f32, right.1 as f32, down.0 as f32, down.1 as f32, origin_x as f32, origin_y as f32], PdfRect { x0: x0 as f32, y0: y0 as f32, x1: x1 as f32, y1: y1 as f32 }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibis_pixels::{PictureTurn, picture_turn};

    /// Where the mark of a picture (its upper left quarter is red, the rest blue) comes out when it is drawn, for the turns and mirrors Visio has. [MS-VSDX] and the Visio file's own
    /// `xform` say it: the drawing's y is up and its `Angle` is counter-clockwise (radians), `FlipX` mirrors left to right, `FlipY` top to bottom, and the page is y down; so the matrix of
    /// an angle `t` is `[cos t, -sin t, -sin t, -cos t]` (upright is `[1, 0, 0, -1]`). A quarter turn counter-clockwise takes the picture's upper left corner to the lower left, a half turn to
    /// the lower right, three quarters to the upper right; `FlipX` takes it to the upper right, `FlipY` to the lower left.
    #[test]
    fn the_mark_of_a_picture_comes_out_in_the_corner_the_turn_or_mirror_puts_it() {
        use image::ImageEncoder as _;
        let marked = image::RgbImage::from_fn(40, 40, |x, y| if x < 20 && y < 20 { image::Rgb([255, 0, 0]) } else { image::Rgb([0, 0, 255]) });
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png).write_image(marked.as_raw(), 40, 40, image::ExtendedColorType::Rgb8).unwrap();
        // The corner (0 upper left, 1 upper right, 2 lower left, 3 lower right) the red comes out in: the pixel a quarter in from it is red and the opposite one is not.
        let corner_of = |m: [f64; 6]| {
            let (matrix, bounds) = placement(Matrix(m), (0.0, 0.0, 40.0, 40.0)).unwrap();
            let out = ibis_pixels::read_placed(&png, (40, 40), matrix, [bounds.x0, bounds.y0, bounds.x1, bounds.y1], None).unwrap();
            assert_eq!(out.dimensions(), (40, 40));
            let red = |x: u32, y: u32| out.get_pixel(x, y).0 == [255, 0, 0, 255];
            let corners = [red(5, 5), red(34, 5), red(5, 34), red(34, 34)];
            assert_eq!(corners.iter().filter(|&&c| c).count(), 1, "one corner is red: {corners:?}");
            corners.iter().position(|&c| c).unwrap()
        };
        let turn = |degrees: f64| {
            let (sine, cosine) = degrees.to_radians().sin_cos();
            [cosine, -sine, -sine, -cosine, 0.0, 40.0]
        };
        assert_eq!(corner_of(turn(0.0)), 0, "upright");
        assert_eq!(corner_of(turn(90.0)), 2, "a quarter turn counter-clockwise");
        assert_eq!(corner_of(turn(180.0)), 3, "a half turn");
        assert_eq!(corner_of(turn(270.0)), 1, "three quarters counter-clockwise");
        assert_eq!(corner_of([-1.0, 0.0, 0.0, -1.0, 40.0, 40.0]), 1, "FlipX");
        assert_eq!(corner_of([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]), 2, "FlipY");
        assert_eq!(corner_of([-1.0, 0.0, 0.0, 1.0, 40.0, 0.0]), 3, "FlipX and FlipY");
        // 45 degrees counter-clockwise (not a quarter: the GPU would turn it; made here on the CPU for a writing out): the upper left corner is the leftmost point of the turned picture.
        let (matrix, bounds) = placement(Matrix(turn(45.0)), (0.0, 0.0, 40.0, 40.0)).unwrap();
        let out = ibis_pixels::read_placed(&png, (40, 40), matrix, [bounds.x0, bounds.y0, bounds.x1, bounds.y1], None).unwrap();
        let middle = out.height() / 2;
        assert_eq!(out.get_pixel(4, middle).0, [255, 0, 0, 255], "the red corner is at the left");
        assert_eq!(out.get_pixel(out.width() - 5, middle).0, [0, 0, 255, 255], "the blue corner is at the right");
        assert_eq!(out.get_pixel(0, 0).0[3], 0, "the corner of the box is empty");
    }

    /// The page maps y up to y down: `d` negative is a picture upright. A picture upright, mirrored, turned by a quarter, turned by an angle and skewed each come out as what it is.
    #[test]
    fn a_picture_is_placed_by_the_matrix_whatever_it_turns_mirrors_or_skews() {
        let place = |m: [f64; 6]| {
            let (matrix, bounds) = placement(Matrix(m), (0.0, 0.0, 100.0, 50.0)).unwrap();
            (picture_turn(matrix), bounds)
        };
        // 100 x 50 at (10, 200) of the page, upright.
        let (turn, bounds) = place([1.0, 0.0, 0.0, -1.0, 10.0, 200.0]);
        assert_eq!((bounds.x0, bounds.y0, bounds.x1, bounds.y1), (10.0, 150.0, 110.0, 200.0));
        assert_eq!(turn, PictureTurn::Quarter { rotation: 0, flip_h: false, flip_v: false });
        // Mirrored left to right and top to bottom, which the pictures that are not turned have as flips.
        assert_eq!(place([-1.0, 0.0, 0.0, -1.0, 110.0, 200.0]).0, PictureTurn::Quarter { rotation: 0, flip_h: true, flip_v: false });
        assert_eq!(place([1.0, 0.0, 0.0, 1.0, 10.0, 150.0]).0, PictureTurn::Quarter { rotation: 0, flip_h: false, flip_v: true });
        // (A quarter turn: where its mark comes out is `the_mark_of_a_picture_comes_out_in_the_corner_the_turn_or_mirror_puts_it`'s.)
        // Turned 30 degrees counter-clockwise on the drawing: 30 degrees up on the page, so minus 30 degrees (y down); the frame is the picture's own size.
        let (sine, cosine) = 30.0_f64.to_radians().sin_cos();
        let PictureTurn::Frame { size, angle, mirrored, .. } = place([cosine, -sine, -sine, -cosine, 50.0, 100.0]).0 else { panic!("a turn by an angle") };
        assert!((f64::from(angle) + 30.0_f64.to_radians()).abs() < 1e-6 && !mirrored);
        assert!((size.0 - 100.0).abs() < 1e-4 && (size.1 - 50.0).abs() < 1e-4, "the frame is the picture's own size: {size:?}");
        // A skew (the sides not at a right angle) is placed too, with the box around its four corners.
        let (turn, bounds) = place([1.0, 0.0, 0.5, -1.0, 0.0, 0.0]);
        assert_eq!(turn, PictureTurn::Skew);
        assert!(bounds.x1 - bounds.x0 > 100.0, "the box is wider than the picture: {bounds:?}");
    }
}
