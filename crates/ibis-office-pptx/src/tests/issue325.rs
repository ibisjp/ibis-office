// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! issue #325: a vertical WordArt with a text warp stays vertical (it was laid across the box), and 四角 (`textPlain`) is a warp of the menu: chosen, saved, taken off,
//! undone and done again. The files are what PowerPoint saved (`TextFrame2.WarpFormat` 36 is `textPlain`, `Orientation` 6 is `eaVert`).
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("pptx::issue325_t1_vertical_wordart_stays_vertical_with_a_warp", vertical_stays_vertical),
        ("pptx::issue325_t5_text_plain_is_in_the_warp_menu_and_t6_t7_round_trip_undo", plain_in_the_menu),
    ]
}

/// T1 and T8: the vertical text is the same with a warp as without (a vertical text is not bent yet; it keeps its direction).
fn vertical_stays_vertical() {
    // (One Scenario at a time.) The whole window's pixels: with a warp the vertical text is drawn as without one.
    // (Each file is opened under the same name, so the window's title is the same.)
    let picture_of = |name: &str| {
        let root = crate::shell::scenario::repo_root();
        let dir = root.join("target").join("issue325").join(name);
        std::fs::create_dir_all(&dir).expect("a folder");
        std::fs::copy(crate::shell::scenario::fixture(&format!("test/editing/wa325/pptx-wordart-vertical-{name}.pptx")), dir.join("w.pptx")).expect("a copy");
        let mut s = Scenario::open(&dir.join("w.pptx").to_string_lossy());
        s.picture()
    };
    // (Another warp is not drawn on a vertical writing yet: the text is as the unwarped one is. 四角 stretches it over the frame: it is not.)
    let want = picture_of("c-vert-archup-unwarped");
    assert!(picture_of("c-vert-archup") == want, "c-vert-archup: the vertical text is drawn as the unwarped one is");
    // East Asian vertical writing (`eaVert`, a probe of PowerPoint at 40 pt: f-eavert-plain.pdf): 四角 sets it level, its kanji turned a quarter turn counter-clockwise, over the frame.
    assert!(picture_of("f-eavert-plain") != picture_of("f-eavert-none"), "f-eavert-plain: 四角 turns an eaVert text level and stretches it");
    let unwarped = picture_of("b-vert-plain-unwarped");
    assert!(picture_of("b-vert-plain") != unwarped, "b-vert-plain: 四角 stretches the vertical text over the frame");
}

/// T5, T6, T7: 四角 is chosen from the menu, saved as `textPlain`, taken off with 変形なし, and undone and done again.
fn plain_in_the_menu() {
    let mut s = Scenario::open("test/editing/wa325/pptx-wordart-vertical-e-horz-none.pptx");
    s.select_shape(0);
    s.menu("pptx.text.warp.plain");
    assert_eq!(s.with(|e, _| e.selected_text_warp()), Some("textPlain".to_string()));
    s.save_as("test-issue325-plain.pptx");
    let saved = s.reopen();
    let warp = saved.slides[0].shapes.iter().find_map(|sh| sh.text_body().and_then(|b| b.warp.clone()));
    assert_eq!(warp.as_deref(), Some("textPlain"), "saved and read back");
    s.menu("pptx.text.warp.none");
    assert_eq!(s.with(|e, _| e.selected_text_warp()), None);
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| e.selected_text_warp()), Some("textPlain".to_string()), "undo brings 四角 back");
    s.key("cmd-shift-z");
    assert_eq!(s.with(|e, _| e.selected_text_warp()), None, "redo takes it off again");
}
