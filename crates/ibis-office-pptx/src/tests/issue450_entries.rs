// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #450 T8 (design: `tasks/doc/test-design/issue-450.md`): the ways a picture gets into a presentation after it was opened all show a CMYK JPEG's inks by the converter.

use ibis_doc_model::{MediaFormat, PhotoAlbum, ShapeKind};

use super::Scenario;
use crate::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("pptx::issue450_t08_every_way_in_of_the_presentation", every_way_in as fn())]
}

fn every_way_in() {
    let data = std::fs::read(crate::shell::scenario::repo_root().join("test/editing/cmyk-450-adobe.jpg")).expect("the test picture");
    // The picture of the file changed for it (図の変更).
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    let png = std::fs::read(crate::shell::scenario::repo_root().join("crates/ibis-office-shell/logo/png/ico/ibisOffice_icon_win_48px_transparent.png")).expect("a PNG");
    let id = s.update(move |e, _, cx| e.insert_picture("a.png", png, cx)).expect("a picture");
    let d = data.clone();
    s.update(move |e, _, cx| {
        let slide = e.slide().id;
        e.receive_picture_file(Some((slide, vec![id])), "b.jpg", d, cx);
    });
    assert!(s.with(|e, _| matches!(&e.slide().shape(id).expect("the shape").kind, ShapeKind::Picture(p) if e.presentation().media(p.media).is_some_and(|m| m.format == MediaFormat::Jpeg))));
    s.check_cmyk_pictures(1, "the picture changed");
    drop(s);
    // The background.
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    let d = data.clone();
    s.update(move |e, _, cx| e.set_background_with_picture("b.jpg", d, cx)).expect("a background");
    s.check_cmyk_pictures(1, "the background");
    drop(s);
    // The photo album.
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    let pictures = vec![crate::photo_album::PhotoAlbumPicture { caption: "a".to_string(), data: data.into(), format: MediaFormat::Jpeg, width: 1600, height: 1200 }];
    s.update(move |e, _, cx| e.create_photo_album(&pictures, PhotoAlbum::default(), cx));
    s.check_cmyk_pictures(1, "the photo album");
}
