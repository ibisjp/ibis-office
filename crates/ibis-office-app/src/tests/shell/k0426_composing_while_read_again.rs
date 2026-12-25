// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0426: what an input method is composing when the window's file has been read again (another program changed it) is an edit like what is typed (T26 of `k0426_answers_while_opening.rs`): the window
//! keeps its document with it, and the input method's own commit, which can come after that, puts it in once.
use crate::shell::scenario::Scenario;
use crate::xlsx::scenarios::SheetSteps;
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0426_what_is_composed_when_the_file_has_been_read_again_is_kept_once", kept_once as fn()),
        ("shell::k0451_a_save_while_the_file_is_read_again_says_why_it_is_refused", says_why as fn()),
    ]
}

const COMPOSED: &str = "かな"; // i18n-ok（変換中の字）

/// The text of the document as the user has it: the paragraphs, the cells as displayed, the boxes. (Not the whole model: a cell has its text in its value and its reading too, a document in its pages.)
fn texts(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| {
        let p = e.presentation();
        if let Some(flow) = &p.flow {
            return flow.body.iter().filter_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect();
        }
        let shapes = p.slides.iter().flat_map(|slide| slide.shapes.iter());
        shapes
            .flat_map(|shape| match &shape.kind {
                ibis_doc_model::ShapeKind::Sheet(sheet) => sheet.cells.iter().map(|c| c.text.clone()).collect(),
                _ => shape.text_body().map(|b| b.text()).into_iter().collect::<Vec<String>>(),
            })
            .collect()
    })
}

/// K0451: 保存 while another program's change is being read: the message box has the words for it, and the file stays that program's.
fn says_why() {
    let root = crate::shell::scenario::repo_root();
    let mut s = Scenario::open(root.join("test/editing/docx-report.docx").to_str().expect("a path"));
    let file = s.with(|e, _| e.file_path()).expect("the window's file");
    let blank = ibis_formats::ibis_ooxml::Package::open(ibis_formats::blank_file(Kind::Document).expect("a blank file")).expect("a package");
    let theirs = blank.save(ibis_formats::SaveOptions::default()).expect("saved");
    std::fs::write(&file, &theirs).expect("another program writes the file");
    s.update_without_settle(|e, w, cx| e.reload_external_update(w, cx));
    s.key_without_drawing("cmd-s");
    let told = s.with(|e, _| e.alert.as_ref().map(|(title, message)| format!("{title} / {message}")));
    let words = crate::shell::i18n::text("file.reading-again-no-overwrite");
    println!("k0451 told: {told:?}");
    assert!(told.as_ref().is_some_and(|t| t.contains(&*words)), "{told:?} has not: {words}");
    s.settle();
    assert!(std::fs::read(&file).expect("the file") == theirs, "the file is written over");
}

/// When the input method commits by itself, to the end of the reading.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Commit {
    None,
    BeforeTheEnd,
    AfterTheEnd,
}

fn kept_once() {
    let next = crate::shell::scenario::repo_root().join("test/editing/docx-report.docx");
    let wanted = Scenario::open(next.to_str().expect("a path")).with(|e, _| e.presentation().slides.len());
    for (kind, ending, other) in [
        (Kind::Document, "docx", "test/editing/docx-report.docx"),
        (Kind::Workbook, "xlsx", "test/editing/active-tab-excel-style.xlsx"),
        (Kind::Presentation, "pptx", "test/editing/88-review-order.pptx"),
    ] {
        for commit in [Commit::None, Commit::BeforeTheEnd, Commit::AfterTheEnd] {
            let what = format!("{ending}, the input method's own commit: {commit:?}");
            let path = crate::test_support::private_dir("k0426-composing").join(format!("composing.{ending}"));
            let blank = ibis_formats::ibis_ooxml::Package::open(ibis_formats::blank_file(kind).expect("a blank file")).expect("a package");
            std::fs::write(&path, blank.save(ibis_formats::SaveOptions::default()).expect("saved")).expect("the file");
            let mut s = Scenario::open(path.to_str().expect("a path"));
            let file = s.with(|e, _| e.file_path()).expect("the window's file");
            match kind {
                Kind::Document => s.key("cmd-home"),
                Kind::Workbook => s.click_cell("A1"),
                _ => {}
            }
            std::fs::copy(crate::shell::scenario::repo_root().join(other), &file).expect("another program writes the file");
            s.update_without_settle(|e, w, cx| e.reload_external_update(w, cx));
            if kind == Kind::Presentation {
                let (x, y) = s.shape_position(0);
                let position = gpui_kit::point(gpui_kit::px(x), gpui_kit::px(y));
                for click_count in [1, 2] {
                    s.dispatch_without_drawing(vec![
                        gpui_kit::PlatformInput::MouseDown(gpui_kit::MouseDownEvent { button: gpui_kit::MouseButton::Left, position, click_count, ..Default::default() }),
                        gpui_kit::PlatformInput::MouseUp(gpui_kit::MouseUpEvent { button: gpui_kit::MouseButton::Left, position, click_count, ..Default::default() }),
                    ]);
                }
                s.update_without_settle(|_, window, _| window.refresh());
            }
            s.ime_compose_without_settle(COMPOSED);
            if commit == Commit::BeforeTheEnd {
                s.ime_commit(COMPOSED);
            }
            s.turns(200, |_, _| true);
            assert!(s.with(|e, _| e.watch.dialog), "{what}: the question of a file that was changed outside, and the document as it was");
            if commit == Commit::AfterTheEnd {
                s.ime_commit(COMPOSED);
            }
            s.key("escape");
            s.settle();
            let with_it: Vec<String> = texts(&mut s).into_iter().filter(|t| !t.is_empty()).collect();
            assert_eq!(with_it, [COMPOSED], "{what}: it is in the document once, and nothing else is");
            assert!(s.with(|e, _| e.is_dirty()), "{what}: an edit");
            println!("k0426 {what}: once");
            // The file that was laid out and not shown leaves nothing for the next one the window loads.
            if kind == Kind::Document {
                let loaded = crate::read_file(&next).expect("read");
                s.update(|e, w, cx| e.load(loaded.presentation, "next.docx".into(), w, cx));
                assert_eq!(s.with(|e, _| e.presentation().slides.len()), wanted, "{what}: the pages of the next file");
                println!("k0426 {what}: the next file has its {wanted} pages");
            }
        }
    }
}
