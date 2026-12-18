// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #450 T8 (design: `tasks/doc/test-design/issue-450.md`): the ways a picture gets into a document after it was opened all show a CMYK JPEG's inks by the converter. (`Resources`
//! keeps its pictures to itself: `add_shared_picture` is the only way in, so a new one cannot miss it.)

use ibis_doc_model::{Block, FlowPos, FlowRunKind, MediaFormat};

use crate::ext::*;
use crate::shell::scenario::Scenario;

const REPORT: &str = "test/editing/docx-report.docx";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("docx::issue450_t08_every_way_in_of_the_document", every_way_in as fn())]
}

fn every_way_in() {
    let root = crate::shell::scenario::repo_root();
    let data = std::fs::read(root.join("test/editing/cmyk-450-adobe.jpg")).expect("the test picture");
    let at = |s: &mut Scenario| -> FlowPos {
        s.with(|e, _| {
            let doc = e.flow().expect("a document");
            doc.body
                .iter()
                .find_map(|b| {
                    let Block::Paragraph(p) = b else { return None };
                    let mut offset = 0;
                    for r in &p.runs {
                        if matches!(r.kind, FlowRunKind::Picture { .. }) {
                            return Some(FlowPos::new(p.id, offset));
                        }
                        offset += r.len();
                    }
                    None
                })
                .expect("a picture in the text")
        })
    };
    // The picture changed for it.
    let mut s = Scenario::open(REPORT);
    s.key("cmd-end");
    let png = std::fs::read(root.join("crates/ibis-office-shell/logo/png/ico/ibisOffice_icon_win_48px_transparent.png")).expect("a PNG");
    s.update(move |e, _, cx| e.doc_insert_picture(png, MediaFormat::Png, cx));
    let pos = at(&mut s);
    let d = data.clone();
    assert!(s.update(move |e, _, cx| e.doc_replace_picture(pos, d, MediaFormat::Jpeg, true, cx)));
    s.check_cmyk_pictures(1, "the picture changed");
    drop(s);
    // The bullet of a list.
    let mut s = Scenario::open(REPORT);
    s.key("cmd-end");
    let d = data.clone();
    s.update(move |e, _, cx| e.apply_picture_bullet(d, MediaFormat::Jpeg, cx));
    s.check_cmyk_pictures(1, "the picture bullet");
    drop(s);
    // The picture of an INCLUDEPICTURE field, read again from its file (F9).
    let dir = root.join("target/scenario-input/issue450");
    std::fs::create_dir_all(&dir).expect("a folder");
    let file = dir.join("linked.jpg");
    crate::shell::scenario::write_input(&file, &data).expect("the file");
    let made = ibis_formats::test_files::docx_with_include_picture(&std::fs::read(crate::shell::scenario::fixture(REPORT)).expect("the report"), &file.display().to_string());
    let input = dir.join("include.docx");
    crate::shell::scenario::write_input(&input, made).expect("the document");
    let mut s = Scenario::open("target/scenario-input/issue450/include.docx");
    s.key("f9");
    s.check_cmyk_pictures(1, "the linked picture");
    drop(s);
    // Copied and pasted (the fragment of the document).
    let mut s = Scenario::open(REPORT);
    s.key("cmd-end");
    s.update(move |e, _, cx| e.doc_insert_picture(data, MediaFormat::Jpeg, cx));
    let pos = at(&mut s);
    s.update(move |e, _, cx| {
        e.set_caret(pos, false, cx);
        e.set_caret(FlowPos::new(pos.para, pos.offset + 1), true, cx);
    });
    s.key("cmd-c");
    s.key("cmd-end");
    s.key("cmd-v");
    s.check_cmyk_pictures(1, "the pasted picture");
}
