// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0075: on the dark page (表示 > ダークモード（ページ）) a paragraph's dark shading (#1F1F1F) stays dark and its text is light:
//! the screenshot's pixels are measured (the shading was drawn as #F2F2F2, the text was light on it).
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("docx::k0075_dark_shading_stays_dark_with_light_text_on_the_dark_page", dark_shading as fn())]
}

fn dark_shading() {
    let mut s = Scenario::open("test/editing/caret245/docx-paragraph-dark.docx");
    s.size(1200., 800.);
    s.menu("docx.view.dark-page");
    s.settle();
    let image = image::open(s.screenshot("k0075-dark-shading")).expect("the screenshot").to_rgba8();
    let (w, h) = image.dimensions();
    let near = |p: &image::Rgba<u8>, v: i32| p.0[..3].iter().all(|c| (*c as i32 - v).abs() <= 2);
    // The shading: pixels of #1F1F1F (the paper is #262626).
    let (mut x0, mut y0, mut x1, mut y1, mut n) = (w, h, 0, 0, 0u32);
    for y in (h / 8)..h {
        for x in 0..w {
            if near(image.get_pixel(x, y), 0x1f) {
                (x0, y0, x1, y1, n) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y), n + 1);
            }
        }
    }
    assert!(n > 500, "the dark shading is drawn dark ({n} pixels of #1F1F1F)");
    // No light-grey (#F2F2F2) block: the shading is not drawn light.
    let mut light_block = 0u32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            if near(image.get_pixel(x, y), 0xf2) {
                light_block += 1;
            }
        }
    }
    let area = (x1 - x0 + 1) * (y1 - y0 + 1);
    assert!(light_block < area / 3, "the shading is not drawn light ({light_block} of {area} pixels are #F2F2F2)");
    // The text on the shading is light.
    let mut light_text = 0u32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            if image.get_pixel(x, y).0[..3].iter().all(|c| *c > 180) {
                light_text += 1;
            }
        }
    }
    assert!(light_text >= 50, "the text on the shading is light ({light_text} pixels)");
}
