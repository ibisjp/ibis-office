// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Read-only DocuWorks page adapter for the fixed-layout viewer.

use std::sync::Arc;

use ibis_pdf::{Error, ObjectId, PageInfo, PageScene, PdfRect, Result};
use ibis_xdw_read::Document;

const POINTS_PER_UNIT: f32 = 72.0 / 2540.0;

pub struct XdwContainer {
    document: Document<Arc<[u8]>>,
    pages: Vec<PageInfo>,
}

/// Recognize the common DocuWorks header, including generations 7 and 10.
pub fn is_xdw(bytes: &[u8]) -> bool {
    bytes.get(..5).is_some_and(|header| {
        header[..4] == [0x60, 0x0e, 0x82, 0x01] && matches!(header[4], 7 | 10)
    }) && bytes.get(10..16) == Some(&[0x83, 0x04, 0x01, 0x0d, 0x0a, 0x01])
}

/// Whether the file is a DocuWorks binder (.xbd): the header of a document, whose first record (the root of the property tree, `0xc014`) is the binder's, not the document's (`0xc013`).
/// `is_xdw` is true for both: a binder is opened by `XdwContainer` as the pages of its documents one after the other.
pub fn is_xbd(bytes: &[u8]) -> bool {
    is_xdw(bytes) && bytes.get(8..10) == Some(&[0xc0, 0x14])
}

impl XdwContainer {
    pub fn from_bytes(bytes: Arc<[u8]>) -> Result<Self> {
        let document = Document::open(bytes).map_err(map_error)?;
        let pages = document
            .pages()
            .map_err(map_error)?
            .into_iter()
            .enumerate()
            .map(|(index, page)| {
                let bounds = PdfRect {
                    x0: 0.0,
                    y0: 0.0,
                    x1: page.width as f32 * POINTS_PER_UNIT,
                    y1: page.height as f32 * POINTS_PER_UNIT,
                };
                PageInfo {
                    index,
                    object_id: ObjectId::new(index as u32 + 1, 0),
                    media_box: bounds,
                    crop_box: bounds,
                    rotate: 0,
                }
            })
            .collect();
        Ok(Self { document, pages })
    }

    pub fn page_infos(&self) -> Vec<PageInfo> {
        self.pages.clone()
    }

    pub fn interpret_page_scene(&self, index: usize) -> Result<PageScene> {
        let pages = self.document.pages().map_err(map_error)?;
        let page = pages
            .get(index)
            .ok_or_else(|| Error::new("DocuWorks page out of range"))?;
        self.document.page_scene(index, page).map_err(map_error)
    }
}

/// The error as the i18n key of its message (`xdw.error.*` in the shell's tables, both languages): the one that shows the error turns the key into the
/// language's text (`ibis_office_shell::i18n::text`, which gives back a text that is not a key as it is).
fn map_error(error: ibis_xdw_read::Error) -> Error {
    use ibis_xdw_read::Error::*;
    Error::new(match error {
        Invalid => "xdw.error.invalid",
        Protected => "xdw.error.protected",
        Binder => "xdw.error.binder",
        UnsupportedDrawing => "xdw.error.unsupported-drawing",
        Limit => "xdw.error.limit",
    })
}

/// The i18n keys of the messages `map_error` gives.
pub const ERROR_KEYS: [&str; 5] = ["xdw.error.invalid", "xdw.error.protected", "xdw.error.binder", "xdw.error.unsupported-drawing", "xdw.error.limit"];

#[cfg(test)]
mod tests {
    use super::*;

    /// #254: the binders of the sample set (not in the repository; skipped where they are not): `is_xbd` and the pages of the documents in order.
    #[test]
    fn k254_a_binder_opens_as_the_pages_of_its_documents() {
        let root = std::env::var_os("IBIS_DOCUWORKS_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/docuworks"));
        for name in ["test_xbd_ver8.xbd", "test_xbd_ver9.xbd", "test_xbd_ver10.xbd"] {
            let Ok(bytes) = std::fs::read(root.join(name)) else { continue };
            assert!(is_xdw(&bytes) && is_xbd(&bytes), "{name}");
            let binder = XdwContainer::from_bytes(Arc::from(bytes)).unwrap();
            assert_eq!(binder.page_infos().len(), 2, "{name}");
            for index in 0..2 {
                assert!(!binder.interpret_page_scene(index).unwrap().display_list.is_empty(), "{name} page {index}");
            }
            assert!(binder.interpret_page_scene(2).is_err());
        }
        let document = include_bytes!("../../ibis-xdw-read/tests/fixtures/rotated-emf-scan.xdw");
        assert!(is_xdw(document) && !is_xbd(document));
    }

    #[test]
    fn opens_scan_without_a_legacy_decoder() {
        let bytes = include_bytes!("../../ibis-xdw-read/tests/fixtures/rotated-emf-scan.xdw");
        let viewer = XdwContainer::from_bytes(Arc::from(bytes.as_slice())).unwrap();
        let pages = viewer.page_infos();
        assert_eq!(pages.len(), 2);
        let scene = viewer.interpret_page_scene(1).unwrap();
        assert_eq!(scene.info, pages[1]);
        assert!(matches!(
            scene.display_list.as_slice(),
            // The scan is kept as its file (32x48; ibis-xdw-read's tests say it is turned 90 degrees when it is drawn).
            [ibis_pdf::DisplayCmd::DrawPicture { width: 32, height: 48, .. }]
        ));
        assert!(viewer.interpret_page_scene(2).is_err());
    }
}
