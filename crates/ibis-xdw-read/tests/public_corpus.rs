// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
use std::path::PathBuf;

mod common;
use common::pixels;
use ibis_pdf::DisplayCmd;
use ibis_xdw_read::Document;

/// Whether a display command puts something visible on the page: a picture with a pixel that is not white (or not opaque), a path with a fill or a stroke, text.
/// A page whose commands do not is blank, however many commands it has (#254: a page that was `Ok` and blank passed the tests that only asked for `Ok`).
fn draws_something(command: &DisplayCmd) -> bool {
    match command {
        DisplayCmd::DrawImage { .. } | DisplayCmd::DrawPicture { .. } => pixels(command).is_some_and(|(_, _, rgba)| rgba.chunks_exact(4).any(|p| p[3] != 0 && (p[0] < 250 || p[1] < 250 || p[2] < 250))),
        DisplayCmd::DrawPath { fill_rgba, stroke_rgba, .. } => fill_rgba.is_some_and(|c| c[3] != 0) || stroke_rgba.is_some_and(|c| c[3] != 0),
        DisplayCmd::DrawStyledGlyphRun { text, .. } => !text.trim().is_empty(),
        _ => false,
    }
}

// XDW_CORPUS_DIR contains the public samples, with the filenames below: scripts/download-xdw-corpus.sh fetches them
// from their publishers (they may not be redistributed, so they are not in the repository; issue #254).
// #254 L02: every page is `Ok`, has commands, and they draw something (a blank page that is `Ok` fails), and the number of pages is the expected one.
#[test]
#[ignore = "requires the public XDW samples in XDW_CORPUS_DIR"]
fn renders_public_corpus() {
    let root = PathBuf::from(std::env::var_os("XDW_CORPUS_DIR").expect("set XDW_CORPUS_DIR"));
    let mut blank = Vec::new();
    for (name, expected_pages) in [
        ("codelibs-test_test_xdw_ver8.xdw", 1),
        ("codelibs-test_test_xdw_ver9.xdw", 1),
        ("koto-ku_r604kinyumihon.xdw", 3),
        ("ohta-geo_rocfall.xdw", 2),
        ("okinawa-pref_63.xdw", 122),
        ("okinawa-pref_79.xdw", 2),
        ("saitama-city_taishouichiran_kyouryou.xdw", 10),
    ] {
        let bytes =
            std::fs::read(root.join(name)).unwrap_or_else(|error| panic!("{name}: {error}"));
        let doc = Document::open(bytes).unwrap_or_else(|error| panic!("{name}: {error:?}"));
        let pages = doc
            .pages()
            .unwrap_or_else(|error| panic!("{name}: {error:?}"));
        assert_eq!(pages.len(), expected_pages, "{name}");
        for (index, page) in pages.iter().enumerate() {
            let scene = doc
                .page_scene(index, page)
                .unwrap_or_else(|error| panic!("{name}, page {}: {error:?}", index + 1));
            let drawing = scene.display_list.iter().filter(|c| draws_something(c)).count();
            eprintln!("corpus {name} page {}: {} commands, {drawing} draw something", index + 1, scene.display_list.len());
            if drawing == 0 {
                blank.push(format!("{name} page {}", index + 1));
            }
        }
    }
    assert!(blank.is_empty(), "pages that are blank: {blank:?}");
}
