// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 2026-11-06: clicking a page in the slide master view's list shows it fast. Times (the click to the drawn window) are
//! printed when `IBIS_DEBUG_TIMING` is set. The user's non-public file is read from `IBIS_PRIVATE_PPTX` when it is set and
//! exists; without it that scenario passes. Pictures are in `target/scenario/<name>/`.
use crate::shell::scenario::Scenario;
use crate::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("pptx::master_switch_20261106_plan", || switch_times("test/editing/pptx-plan.pptx", "plan")),
        ("pptx::master_switch_20261106_private", private),
        ("pptx::master_switch_20261106_unedited_pages_keep_their_pictures", pictures_kept),
        ("pptx::k0435_a_replaced_typeface_is_drawn_in_the_list_of_the_master_view", list_of_a_replaced_typeface),
    ]
}

fn private() {
    let Some(path) = std::env::var("IBIS_PRIVATE_PPTX").ok().filter(|p| std::path::Path::new(p).exists()) else { return };
    switch_times(&path, "private");
}

/// The time of clicking each page in turn (the click, the drawing after it).
fn switch_times(path: &str, label: &str) {
    let mut s = Scenario::open(path);
    s.menu("pptx.master-view");
    s.settle();
    let pages = s.with(|e, _| e.master_view_page_count());
    let mut total = std::time::Duration::ZERO;
    let mut worst = std::time::Duration::ZERO;
    for round in 0..2 {
        for i in (0..pages).rev() {
            let start = crate::clock::Instant::now();
            s.update(|e, w, cx| e.switch_master_page(i, w, cx));
            s.settle();
            let took = start.elapsed();
            if round == 1 {
                total += took;
                worst = worst.max(took);
            }
        }
    }
    if std::env::var_os("IBIS_DEBUG_TIMING").is_some() {
        eprintln!("master switch {label}: {pages} pages, mean {:?}, worst {:?}", total / pages.max(1) as u32, worst);
    }
    s.screenshot(&format!("master-switch-{label}"));
}

/// Choosing a page without editing it keeps the pictures of the other pages (they are not made again).
fn pictures_kept() {
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.menu("pptx.master-view");
    s.settle();
    let made = s.with(|e, _| e.master_view_thumb_count());
    assert!(made > 0, "the list's pictures are made");
    s.update(|e, w, cx| e.switch_master_page(1, w, cx));
    s.settle();
    let first = s.with(|e, _| e.master_view_thumb_ids());
    s.update(|e, w, cx| e.switch_master_page(2, w, cx));
    s.settle();
    let second = s.with(|e, _| e.master_view_thumb_ids());
    for (i, (a, b)) in first.iter().zip(&second).enumerate() {
        if i != 1 && i != 2 {
            assert_eq!(a, b, "the picture of page {i} is the same one (not made again)");
        }
    }
}

/// The master view's list at the left of the page, drawn now.
fn list_picture(s: &mut Scenario) -> Vec<u8> {
    s.settle();
    let scale = s.update(|_, w, _| w.scale_factor());
    let at = s.with(|e, _| e.workspace_bounds).expect("the workspace is laid out");
    let (width, pixels) = s.picture();
    let width = width as usize;
    let px = |v: gpui_kit::Pixels| (f32::from(v) * scale).round().max(0.0) as usize;
    let (right, top, bottom) = (px(at.left()), px(at.top()), px(at.bottom()).min(pixels.len() / (width * 4)));
    assert!(right > 0 && top < bottom, "the list is on the screen: {at:?}");
    (top..bottom).flat_map(|y| pixels[y * width * 4..(y * width + right) * 4].iter().copied()).collect()
}

/// K0435: a typeface replaced in the master view is drawn in the pictures of the pages not shown, as when the view is opened on a file that has the replacement; undone and done again too.
fn list_of_a_replaced_typeface() {
    let open = |s: &mut Scenario| {
        s.menu("pptx.master-view");
        s.update(|e, w, cx| e.switch_master_page(0, w, cx));
        assert!(s.with(|e, _| e.master_view_thumb_count()) > 0, "setup: the pages not shown have pictures");
    };
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    open(&mut s);
    let fonts = s.with(|e, _| e.used_fonts());
    assert!(!fonts.is_empty(), "setup: the master has text");
    let before = list_picture(&mut s);
    let made = s.with(|e, _| e.master_view_thumb_ids());
    // (One step: `set_font_substitution` is one for each typeface.)
    let replacements: std::collections::BTreeMap<String, String> = fonts.into_iter().map(|f| (f, "Courier New".to_string())).collect();
    let replace = |s: &mut Scenario| s.update(|e, _, cx| e.run(vec![ibis_doc_model::Command::SetFontSubstitutions { substitutions: replacements.clone() }], cx));
    replace(&mut s);
    let replaced = list_picture(&mut s);
    assert_eq!(s.with(|e, _| e.master_view_thumb_ids()), made, "drawn again, and not read from the file again");
    s.key("cmd-z");
    let undone = list_picture(&mut s);
    s.key("cmd-shift-z");
    let again = list_picture(&mut s);
    drop(s);

    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    replace(&mut s);
    open(&mut s);
    let wanted = list_picture(&mut s);
    assert!(wanted != before, "setup: the two typefaces look different in the list");
    assert!(replaced == wanted, "replaced: the pictures of the pages, the one shown and the others");
    assert!(undone == before, "undone: the pictures of the pages, the one shown and the others");
    assert!(again == wanted, "done again: the pictures of the pages, the one shown and the others");
}
