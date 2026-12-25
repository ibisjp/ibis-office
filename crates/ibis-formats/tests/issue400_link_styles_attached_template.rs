// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #400: `w:linkStyles` updates the document's defaults and Normal from its attached template only where that is Normal (no `w:attachedTemplate`, or one
//! named Normal.dotm); a template of another name (a path on the PC that wrote the document) is not on the PC that opens it, and the styles stay the
//! document's. Word for Mac's PDFs of the bench (en-US): c997f74452 and 12d245d664 (no attached template) in the template's 12 pt, 54c9eda9fb, a5eb266a1f,
//! 6867e05e76 and 762b93bdb0 (attached `…NESO Word Template….dotx`, `…JSE Main.dot`) in their own Normal's. Fixtures: `test/fixtures/issue400-linkstyles-attached/`
//! (`make.py`): Normal Calibri 11 pt, 8 pt after, 259/240; the English Word for Mac's template (`data/normal-template/mac-en.xml`) has 12 pt, 8 pt after, 278/240.

use std::path::PathBuf;

use ibis_doc_model::FlowDocument;

fn flow(name: &str) -> FlowDocument {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/issue400-linkstyles-attached").join(format!("{name}.docx"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let opened = ibis_formats::read(&bytes).expect("the fixture opens");
    (*opened.flow.expect("a document")).clone()
}

/// The size of the document's Normal text (hundredths of a point): Normal's own, else the defaults'.
fn normal_size(doc: &FlowDocument) -> Option<u32> {
    let id = doc.styles.default_paragraph.as_deref().expect("the document's Normal");
    doc.styles.styles.get(id).expect("the Normal style").run.size.or(doc.styles.defaults_run.size)
}

/// A template of another name: the styles are the document's, as without `w:linkStyles`, and the setting itself is kept (saved back).
#[test]
fn another_attached_template_leaves_the_styles_as_they_are() {
    let (other, none) = (flow("linked-other"), flow("none"));
    assert_eq!(other.styles, none.styles, "linked-other: the document's styles");
    assert_eq!(normal_size(&other), Some(1100), "linked-other: its Normal's 11 pt");
    assert!(other.link_styles && !none.link_styles, "the setting is read as written");
}

/// Normal (none named, or named Normal.dotm): the styles are updated from the platform's English template (`mac-en.xml` on macOS/iOS, `win-en.xml` on Windows/Linux).
#[test]
fn the_normal_template_updates_the_styles() {
    for name in ["linked-normal", "linked-named-normal"] {
        let doc = flow(name);
        assert!(doc.link_styles, "{name}: the setting");
        assert_eq!(normal_size(&doc), Some(1200), "{name}: the English template's 12 pt, not the Normal's 11");
        assert_eq!(doc.styles.defaults_para.line, Some(ibis_doc_model::LineHeight::Auto(278)), "{name}: the template's lines of 278/240");
    }
}
