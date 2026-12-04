// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The picture sprite record is read by the shaders of the three renderers (HLSL, Metal, WGSL) at fixed word offsets (K0119).
//! The color coefficients are 16 words (4c20796, kind 5: a matrix with an opacity), so the shape range starts at word 28.
//! A change of the record must change all of them; this fails first when only the Rust side moves.

use gpui_kit::PolychromeSprite;

#[test]
fn polychrome_sprite_layout_matches_the_shaders() {
    assert_eq!(std::mem::size_of::<PolychromeSprite>(), 52 * 4);
    assert_eq!(std::mem::offset_of!(PolychromeSprite, flip), 4);
    assert_eq!(std::mem::offset_of!(PolychromeSprite, grayscale), 2 * 4);
    assert_eq!(std::mem::offset_of!(PolychromeSprite, opacity), 3 * 4);
    assert_eq!(std::mem::offset_of!(PolychromeSprite, rotation), 4 * 4);
    assert_eq!(std::mem::offset_of!(PolychromeSprite, uv_left), 6 * 4);
    assert_eq!(std::mem::offset_of!(PolychromeSprite, uv_height), 9 * 4);
    assert_eq!(std::mem::offset_of!(PolychromeSprite, color_kind), 10 * 4);
    assert_eq!(std::mem::offset_of!(PolychromeSprite, color_params), 11 * 4);
    assert_eq!(std::mem::offset_of!(PolychromeSprite, shape_start), 28 * 4);
    assert_eq!(std::mem::offset_of!(PolychromeSprite, shape_count), 29 * 4);
    assert_eq!(std::mem::offset_of!(PolychromeSprite, soft_shift), 30 * 4);
    assert_eq!(std::mem::offset_of!(PolychromeSprite, soft_sigma), 31 * 4);
    assert_eq!(std::mem::offset_of!(PolychromeSprite, bounds), 32 * 4);
    assert_eq!(std::mem::offset_of!(PolychromeSprite, content_mask), 36 * 4);
    assert_eq!(std::mem::offset_of!(PolychromeSprite, corner_radii), 40 * 4);
    assert_eq!(std::mem::offset_of!(PolychromeSprite, tile), 44 * 4);
}
