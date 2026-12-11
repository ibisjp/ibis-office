// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #254 L01 / D02: three real DocuWorks documents (Fujifilm's published materials; they are not in the repository, not copied into the tests, and nothing of
//! their content is written here: only counts and structure). `XDW_REAL_DIR` is the folder with `pre_001.xdw`, `prc_001.xdw` and `nnx_youshisakugen.xdw`; without
//! it the test returns at once.
use std::path::PathBuf;

mod common;
use common::{is_picture, pixels};
use ibis_pdf::DisplayCmd;
use ibis_xdw_read::Document;

#[test]
fn the_real_documents_are_drawn_not_blank() {
    let Some(root) = std::env::var_os("XDW_REAL_DIR").map(PathBuf::from) else { return };
    // (file, pictures the page is made of at least)
    for (name, pictures) in [("prc_001.xdw", 6), ("pre_001.xdw", 13), ("nnx_youshisakugen.xdw", 22)] {
        let Ok(bytes) = std::fs::read(root.join(name)) else { continue };
        let doc = Document::open(bytes).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let pages = doc.pages().unwrap();
        let [page] = pages.as_slice() else { panic!("{name}: one page expected") };
        assert_eq!((page.width, page.height), (21000, 29700), "{name}");
        let [object] = page.objects.as_slice() else { panic!("{name}: one object expected") };
        assert_eq!(object.kind, 0x8010, "{name}");
        assert_eq!(doc.object_drawing(object).unwrap().unwrap().kind, 4, "{name}");
        // The page is drawn (it was an error for nnx_youshisakugen.xdw: its dashed pens).
        let scene = doc.page_scene(0, page).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let images: Vec<&DisplayCmd> = scene.display_list.iter().filter(|c| is_picture(c)).collect();
        assert!(images.len() >= pictures, "{name}: {} pictures", images.len());
        // Not blank: a picture has a pixel that is not white.
        assert!(
            images.iter().any(|c| pixels(c).is_some_and(|(_, _, rgba)| rgba.chunks_exact(4).any(|p| p[0] < 200 || p[1] < 200 || p[2] < 200))),
            "{name}: the pictures are white"
        );
        // Every picture is inside the page.
        let (w, h) = (page.width as f32 * 72.0 / 2540.0, page.height as f32 * 72.0 / 2540.0);
        for c in images {
            let (DisplayCmd::DrawImage { bounds, .. } | DisplayCmd::DrawPicture { bounds, .. }) = c else { unreachable!() };
            assert!(bounds.x0 >= -0.5 && bounds.y0 >= -0.5 && bounds.x1 <= w + 0.5 && bounds.y1 <= h + 0.5, "{name}: {bounds:?}");
        }
        eprintln!("real {name}: {} commands, {pictures} pictures at least", scene.display_list.len());
    }
}
