// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The one place where this crate (and so the app: the viewer, the PDF and PNG exports, the pictures in documents and slides, the Markdown and text
//! exports, QuickLook) calls the PDF interpreter of `ibis-pdf`. Each call sets the stand-in CJK font first (#362), so a way in cannot forget it:
//! the test `tests/cjk_fallback_362.rs` (`t15_...`) fails when another file calls the interpreter.
use ibis_pdf::scene::PageScene;
use ibis_pdf::{PdfContainer, Result};

pub(crate) fn page_scene(container: &mut PdfContainer, page_index: usize) -> Result<PageScene> {
    crate::cjk_fallback::install();
    ibis_pdf::interpret::interpret_page_scene(container, page_index)
}

pub(crate) fn visit_export_scenes(container: &mut PdfContainer, visit: impl FnMut(PageScene) -> Result<()>) -> Result<()> {
    crate::cjk_fallback::install();
    ibis_pdf::interpret::visit_export_scenes(container, visit)
}

pub(crate) fn visit_text_scenes(container: &mut PdfContainer, visit: impl FnMut(PageScene) -> Result<()>) -> Result<()> {
    crate::cjk_fallback::install();
    ibis_pdf::interpret::visit_text_scenes(container, visit)
}
