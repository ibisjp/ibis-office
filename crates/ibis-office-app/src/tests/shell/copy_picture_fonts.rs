// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The picture of copied shapes is drawn by a headless app beside the window's (`native_shape_clipboard::image_fallback`). Each copy had a text system of its own, and the cache of shaped lines
//! (`rich_text::shape_line_cached`), whose lines hold the font numbers (`FontId`) of the system that shaped them, was shared by all: the second copy of the same text took the lines of the first and
//! panicked in DirectWrite (`font_metrics`, "the len is 2 but the index is 2", the whole run of 2026-12-15), or drew the letters of another typeface. So the pictures of copies one after another
//! must be those of the same copies with nothing cached, on the three screens.
use crate::shell::scenario::Scenario;
use ibis_doc_model::{EmuRect, Shape};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::copies_one_after_another_keep_their_fonts_pptx", (|| copies_keep_their_fonts(Kind::Presentation)) as fn()),
        ("shell::copies_one_after_another_keep_their_fonts_xlsx", (|| copies_keep_their_fonts(Kind::Workbook)) as fn()),
        ("shell::copies_one_after_another_keep_their_fonts_docx", (|| copies_keep_their_fonts(Kind::Document)) as fn()),
        ("shell::the_users_data_of_a_run_are_in_a_folder_of_its_own", own_folder),
    ]
}

const FACES: [&str; 4] = ["Courier New", "Times New Roman", "Arial", "Georgia"];

fn text_boxes(s: &mut Scenario) -> Vec<Shape> {
    s.update(|e, _, _| {
        FACES
            .iter()
            .enumerate()
            .map(|(i, face)| {
                let mut shape = Shape::text_box(e.document.ids().new_shape_id(), EmuRect::new(300_000, 300_000 + 500_000 * i as i64, 3_000_000, 450_000), &format!("Copy {i} wiW"));
                let body = shape.text_body_mut().expect("a text box");
                body.style.font_size = 1800;
                body.style.font = Some((*face).into());
                shape
            })
            .collect()
    })
}

/// The picture that a copy of `shapes` puts on the clipboard.
fn copied_picture(s: &mut Scenario, shapes: &[Shape]) -> image::RgbaImage {
    assert!(s.update(|e, _, cx| e.copy_office_shapes(shapes, cx)), "copied");
    let png = s
        .with(|_, cx| {
            cx.read_from_clipboard()?.entries().iter().find_map(|e| match e {
                gpui_kit::ClipboardEntry::Image(image) => Some(image.bytes.clone()),
                _ => None,
            })
        })
        .expect("the copy has its picture");
    image::load_from_memory(&png).expect("the picture").to_rgba8()
}

fn copies_keep_their_fonts(kind: Kind) {
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(kind, w, cx));
    let boxes = text_boxes(&mut s);
    // All of them, then each alone from the last (a system that draws one typeface has fewer numbers, and others, than the one that drew four), then all again.
    let mut copies = vec![boxes.clone()];
    copies.extend(boxes.iter().rev().map(|b| vec![b.clone()]));
    copies.push(boxes);
    let one_after_another: Vec<_> = copies.iter().map(|shapes| copied_picture(&mut s, shapes)).collect();
    let with_nothing_cached: Vec<_> = copies
        .iter()
        .map(|shapes| {
            ibis_office_render::shape_view::text_system_replaced();
            copied_picture(&mut s, shapes)
        })
        .collect();
    for (i, (after, clean)) in one_after_another.iter().zip(&with_nothing_cached).enumerate() {
        assert!(clean.pixels().any(|p| p.0[0] < 128 && p.0[3] > 128), "{kind:?}: copy {i} has its letters");
        if after != clean {
            let dir = crate::shell::scenario::repo_root().join("target/scenario");
            let names = ["after", "clean"].map(|n| dir.join(format!("copy-{kind:?}-{i}-{n}-{}.png", std::process::id())));
            after.save(&names[0]).unwrap();
            clean.save(&names[1]).unwrap();
            panic!("{kind:?}: copy {i} is not drawn as it is with nothing cached: {names:?}");
        }
    }
    for pair in with_nothing_cached[1..=FACES.len()].windows(2) {
        assert!(pair[0] != pair[1], "{kind:?}: the typefaces can be told apart");
    }
}

/// The user's data of a run are in its own folder (two runs at the same time changed each other's settings, 2026-12-16), and a program that a scenario starts is given the same one.
fn own_folder() {
    let base = crate::shell::app_data::base().expect("a folder");
    let shared = crate::shell::scenario::repo_root().join("target/scenario-user-data");
    if base.starts_with(&shared) {
        assert_eq!(base, shared.join(format!("run-{}", std::process::id())));
    }
    for name in ["IBIS_DATA_DIR", "IBIS_SETTINGS_DIR"] {
        let given = std::env::var_os(name).unwrap_or_else(|| panic!("{name} is given to the programs started"));
        assert!(name != "IBIS_DATA_DIR" || std::path::Path::new(&given) == base, "{name}: {given:?}, {base:?}");
    }
}
