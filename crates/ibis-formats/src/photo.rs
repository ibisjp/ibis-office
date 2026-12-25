// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! How a photo put in a file is turned (K0303). A camera keeps the pixels as its sensor read them and says in the EXIF tag Orientation how they are to be seen; Word, Excel and PowerPoint
//! put such a JPEG in unchanged and turn the picture itself (`a:xfrm`'s `rot`, `flipH`, `flipV`). Every way a picture is put in a file asks here.

use std::sync::Arc;

use ibis_doc_model::{EmuRect, EmuSize, FlowCommand, FlowPos, MediaFormat, MediaId, PictureLook, Shape};

/// The turn and the flips of a picture (DrawingML flips first and turns after).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PhotoTurn {
    /// Clockwise, in 60 000ths of a degree.
    pub rotation: i32,
    pub flip_h: bool,
    pub flip_v: bool,
}

impl PhotoTurn {
    /// What the picture's own tag asks for; nothing for a picture that is not a JPEG or has none.
    pub fn of(format: MediaFormat, data: &[u8]) -> Self {
        if format == MediaFormat::Jpeg { jpeg_exif_orientation(data).map_or_else(Self::default, Self::from_orientation) } else { Self::default() }
    }

    /// As Word, Excel and PowerPoint write each value (`scripts/corpus/k0303_office_photo_orientation_win.ps1`: the three write the same).
    pub fn from_orientation(orientation: u16) -> Self {
        let (degrees, flip_h, flip_v) = match orientation {
            2 => (0, true, false),
            3 => (180, false, false),
            4 => (0, false, true),
            5 => (90, false, true),
            6 => (90, false, false),
            7 => (270, false, true),
            8 => (270, false, false),
            _ => (0, false, false),
        };
        Self { rotation: degrees * 60_000, flip_h, flip_v }
    }

    /// Whether the picture lies on its side: seen as high as its pixels are wide.
    pub fn on_its_side(self) -> bool {
        self.rotation % (180 * 60_000) != 0
    }

    /// A width and a height, of the pixels or as seen, as the other of the two.
    pub fn sides<T>(self, (w, h): (T, T)) -> (T, T) {
        if self.on_its_side() { (h, w) } else { (w, h) }
    }

    /// The frame (`a:off`, `a:ext`: before the turn, which is about its middle) of a picture that is seen in `seen`.
    pub fn frame(self, seen: EmuRect) -> EmuRect {
        let (w, h) = self.sides((seen.width, seen.height));
        EmuRect::new(seen.x + (seen.width - w) / 2, seen.y + (seen.height - h) / 2, w, h)
    }

    /// Turns `shape`, a picture just made with the frame it is to be seen in.
    pub fn turn(self, shape: &mut Shape) {
        shape.frame = self.frame(shape.frame);
        (shape.rotation, shape.flip_h, shape.flip_v) = (self.rotation, self.flip_h, self.flip_v);
    }
}

/// The commands that put `media` in the text at `at`, `size` big before the turn, turned by `turn`: one step to undo.
pub fn insert_in_text(at: FlowPos, media: MediaId, size: EmuSize, turn: PhotoTurn) -> Vec<FlowCommand> {
    let mut commands = vec![FlowCommand::InsertPicture { at, media, size }];
    if turn != PhotoTurn::default() {
        commands.push(FlowCommand::SetPictureLook { at, look: PictureLook { rotation: turn.rotation, flip_h: turn.flip_h, flip_v: turn.flip_v, ..Default::default() } });
    }
    commands
}

/// Read EXIF Orientation tag (1..=8) from a JPEG APP1 segment if present.
pub fn jpeg_exif_orientation(data: &[u8]) -> Option<u16> {
    orientation_value(data).map(|(value, ..)| value)
}

/// The picture of a file as it is drawn: the pixels as they are stored, whatever the EXIF tag of a JPEG says, as Office draws them (the turn is the shape's own, `a:xfrm`). The decoders
/// here follow the tag, so the bytes they are given say "as it is" (K0303: a photo in a file Office wrote was turned twice). Without a tag that turns, the same bytes, not copied.
pub fn as_stored(format: MediaFormat, data: &Arc<[u8]>) -> Arc<[u8]> {
    if format != MediaFormat::Jpeg {
        return data.clone();
    }
    match orientation_value(data) {
        Some((value, at, little_endian)) if value != 1 => {
            let mut bytes = data.to_vec();
            bytes[at..at + 2].copy_from_slice(&if little_endian { 1u16.to_le_bytes() } else { 1u16.to_be_bytes() });
            bytes.into()
        }
        _ => data.clone(),
    }
}

/// The orientation of a JPEG, where its two bytes are in `data`, and whether they are little endian.
fn orientation_value(data: &[u8]) -> Option<(u16, usize, bool)> {
    let mut i = 2usize;
    while i + 4 <= data.len() {
        if data[i] != 0xff {
            i += 1;
            continue;
        }
        let marker = data[i + 1];
        if marker == 0xda || marker == 0xd9 {
            break;
        }
        if marker == 0xd8 || marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
            i += 2;
            continue;
        }
        let len = ((data[i + 2] as usize) << 8) | data[i + 3] as usize;
        if len < 2 || i + 2 + len > data.len() {
            break;
        }
        if marker == 0xe1 && len >= 16 && data.get(i + 4..i + 10) == Some(b"Exif\0\0") {
            let tiff = &data[i + 10..i + 2 + len];
            let le = match tiff.get(0..2) {
                Some(b"II") => true,
                Some(b"MM") => false,
                _ => return None,
            };
            let u16_at = |o: usize| -> Option<u16> {
                let b: [u8; 2] = tiff.get(o..o + 2)?.try_into().ok()?;
                Some(if le { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) })
            };
            let u32_at = |o: usize| -> Option<u32> {
                let b: [u8; 4] = tiff.get(o..o + 4)?.try_into().ok()?;
                Some(if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
            };
            let ifd0 = u32_at(4)? as usize;
            let count = u16_at(ifd0)? as usize;
            for idx in 0..count {
                let entry = ifd0 + 2 + idx * 12;
                if u16_at(entry)? == 0x0112 {
                    return Some((u16_at(entry + 8)?, i + 10 + entry + 8, le));
                }
            }
            return None;
        }
        i += 2 + len;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Turned as it says, the photo of each orientation is the same picture (red, green over blue, yellow), 160 x 80.
    #[test]
    fn k0303_the_eight_orientations_are_seen_the_same() {
        for n in 1..=8u16 {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/exif-orientation/orientation-{n}.jpg"));
            let data = std::fs::read(path).expect("the photo");
            assert_eq!(jpeg_exif_orientation(&data), Some(n));
            let turn = PhotoTurn::of(MediaFormat::Jpeg, &data);
            assert_eq!(PhotoTurn::of(MediaFormat::Png, &data), PhotoTurn::default(), "only a JPEG's tag is read");
            let mut picture = image::load_from_memory(&data).expect("a JPEG").to_rgb8();
            assert_eq!(turn.sides(picture.dimensions()), (160, 80), "orientation {n}");
            if turn.flip_h {
                picture = image::imageops::flip_horizontal(&picture);
            }
            if turn.flip_v {
                picture = image::imageops::flip_vertical(&picture);
            }
            picture = match turn.rotation / 60_000 {
                90 => image::imageops::rotate90(&picture),
                180 => image::imageops::rotate180(&picture),
                270 => image::imageops::rotate270(&picture),
                _ => picture,
            };
            let strongest = |x, y| (0..3).max_by_key(|&c| picture.get_pixel(x, y).0[c]).unwrap_or(9);
            assert_eq!([strongest(9, 9), strongest(150, 9), strongest(9, 70)], [0, 1, 2], "orientation {n}");
        }
    }

    /// What is drawn is the pixels as stored: the decoder that follows the tag gives them as they are.
    #[test]
    fn k0303_the_tag_is_taken_out_of_what_is_drawn() {
        use image::ImageDecoder;
        for n in 1..=8u16 {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/exif-orientation/orientation-{n}.jpg"));
            let data: Arc<[u8]> = std::fs::read(path).expect("the photo").into();
            let drawn = as_stored(MediaFormat::Jpeg, &data);
            assert_eq!(Arc::ptr_eq(&drawn, &data), n == 1, "{n}: copied only when it is changed");
            assert_eq!(drawn.iter().zip(data.iter()).filter(|(a, b)| a != b).count(), usize::from(n != 1), "{n}: one byte is changed");
            let mut decoder = image::codecs::jpeg::JpegDecoder::new(std::io::Cursor::new(&drawn[..])).expect("a JPEG");
            assert_eq!(decoder.orientation().expect("the tag"), image::metadata::Orientation::NoTransforms, "{n}");
        }
        for cut in 0..200 {
            let data: Arc<[u8]> = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/exif-orientation/orientation-6.jpg")).expect("the photo")[..cut].into();
            let _ = as_stored(MediaFormat::Jpeg, &data);
        }
    }

    #[test]
    fn k0303_a_picture_on_its_side_keeps_its_middle() {
        let seen = EmuRect::new(1000, 2000, 1600, 800);
        assert_eq!(PhotoTurn::from_orientation(6).frame(seen), EmuRect::new(1400, 1600, 800, 1600));
        assert_eq!(PhotoTurn::from_orientation(3).frame(seen), seen);
    }
}
