// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0120 (design `tasks/doc/test-design/K0120.md`, A01·A02·B01·D01 on the platform layer the scenarios run on): the graphics memory the sprite atlas holds (`gpu_memory`, kinds `Atlas` and `Dedicated`) when a picture
//! wider or taller than 128 px is put in a document and drawn, against what its size says (width x height x 4): a picture of its own is exactly its size, a small one (128 x 128 and under) is in an atlas
//! texture that is made once. The pictures are made here (a gradient PNG of the size), put in one document at a time, and each is drawn (a screenshot of the page it is on) before the count is read.
use crate::shell::scenario::Scenario;
use crate::ext::*;
use gpui_kit::gpu_memory::{Kind, bytes_of};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("docx::k0120_the_atlas_bytes_of_a_picture_follow_its_size", atlas_bytes)]
}

fn png(w: u32, h: u32, n: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_fn(w, h, |x, y| image::Rgba([((x * 3 + n * 40) % 256) as u8, ((y * 5 + n * 70) % 256) as u8, ((x + y + n * 90) % 256) as u8, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).expect("a PNG");
    out.into_inner()
}

/// Sizes of the design's boundary table (A01) and larger ones (A02); the label says what the design expects.
const SIZES: &[(u32, u32)] = &[(64, 64), (128, 128), (129, 128), (128, 129), (129, 129), (1, 129), (129, 1), (300, 200), (1025, 1025), (2000, 1500)];

fn atlas_bytes() {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.key("cmd-down");
    s.settle();
    let mut rows = Vec::new();
    for (i, &(w, h)) in SIZES.iter().enumerate() {
        let (before_atlas, before_dedicated) = (bytes_of(Kind::Atlas), bytes_of(Kind::Dedicated));
        s.key("enter");
        let data = png(w, h, i as u32);
        s.update(move |e, _, cx| e.doc_insert_picture(data.clone(), ibis_doc_model::MediaFormat::Png, cx));
        s.settle();
        let _ = s.screenshot(&format!("k0120-{w}x{h}"));
        let atlas = bytes_of(Kind::Atlas).saturating_sub(before_atlas);
        let dedicated = bytes_of(Kind::Dedicated).saturating_sub(before_dedicated);
        rows.push((w, h, atlas, dedicated, (w * h * 4) as usize, bytes_of(Kind::Picture), bytes_of(Kind::Offscreen)));
    }
    for (w, h, atlas, dedicated, expected, picture, offscreen) in &rows {
        println!("k0120 {w}x{h}: atlas +{atlas} B, dedicated +{dedicated} B (size says {expected} B), picture cache {picture} B, offscreen {offscreen} B");
    }
    // A01 at the boundary, where the layer records the two apart (Metal): up to 128 x 128 is a tile of the atlas, a side over 128 is a texture of its own, exactly the picture's size. (Only the sizes at
    // the boundary are checked to the byte: a picture the page has scrolled away from is let go of, so the bigger ones do not add up, and the atlas also holds the glyphs of the page.)
    #[cfg(target_os = "macos")]
    for (w, h, atlas, dedicated, expected, _, _) in rows.iter().take(5) {
        if *w > 128 || *h > 128 {
            assert_eq!(*dedicated, *expected, "{w}x{h}: a side over 128 has a texture of its own, exactly its size");
        } else {
            assert_eq!(*dedicated, 0, "{w}x{h}: up to 128 a side is not a texture of its own");
            assert!(*atlas >= *expected, "{w}x{h}: up to 128 a side is tiles of the atlas, at least its size ({atlas} B)");
        }
    }
}
