// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #418 (tasks/doc/test-design/issue-418.md T16-T18, R5 and R10): the page that embeds the editor is told, for every format, that
//! the document is drawn (`rendered`), how much of it is read (`load-progress`, a workbook's sheets) and that all of it is read
//! (`load-completed`), in that order, once each, by the same names. In the browser `embed::notify_load` hands them to `www/main.ts`; here they
//! are read back from its record.
use super::Scenario;
use crate::shell::embed::{LoadNotice, take_load_notices};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue418_t18_every_format_tells_the_page_the_same_way", t18_every_format),
        ("shell::issue418_r1_placeholder_emits_no_load_notices", r1_placeholder_emits_no_load_notices),
        ("shell::issue418_r2_begin_loading_then_real_load_emits_once", r2_begin_loading_then_real_load_emits_once),
        ("shell::issue418_r3_failed_load_after_placeholder_emits_no_load_notices", r3_failed_load_after_placeholder_emits_no_load_notices),
        ("shell::issue418_r4_force_close_emits_no_load_notices", r4_force_close_emits_no_load_notices),
        ("shell::issue418_r5_close_before_first_frame_cancels_pending_notices", r5_close_before_first_frame_cancels_pending_notices),
        ("shell::issue418_r6_switch_document_cancels_first_and_emits_second_once", r6_switch_document_cancels_first_and_emits_second_once),
    ]
}

fn pump_frames_and_drain(s: &mut Scenario) {
    s.update(|_, w, cx| w.simulate_next_frame(cx));
    for _ in 0..20 {
        s.wait(2);
    }
}

/// R1 (`tasks/doc/test-design/issue-418-rendered-once.md`): loading a placeholder (`begin_loading`) emits no `rendered`, `load-progress` or `load-completed`.
fn r1_placeholder_emits_no_load_notices() {
    for (kind, name) in [(ibis_formats::Kind::Document, "draft.docx"), (ibis_formats::Kind::Workbook, "book.xlsx"), (ibis_formats::Kind::Presentation, "deck.pptx")] {
        let mut s = Scenario::start_view();
        take_load_notices();
        s.update(|e, w, cx| e.begin_loading(kind, name.into(), w, cx));
        s.settle();
        pump_frames_and_drain(&mut s);
        let notices = take_load_notices();
        assert!(notices.is_empty(), "{name}: placeholder must emit no load notices: {notices:?}");
        drop(s);
    }
}

/// R2: opening from the start view through `begin_loading` (with a frame and wait before the real load, as the browser's 50ms yield does) emits `rendered` once, monotonic `load-progress` ending at `done == total`, and `load-completed` once.
fn r2_begin_loading_then_real_load_emits_once() {
    for (kind, file, format_kind) in [
        (ibis_formats::Kind::Document, "test/editing/docx-report.docx", "docx"),
        (ibis_formats::Kind::Workbook, "test/editing/xlsx-sales.xlsx", "xlsx"),
        (ibis_formats::Kind::Presentation, "test/editing/pptx-plan.pptx", "pptx"),
    ] {
        let path = crate::shell::scenario::fixture(file);
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let mut s = Scenario::start_view();
        take_load_notices();
        s.update(|e, w, cx| e.begin_loading(kind, name.clone().into(), w, cx));
        s.settle();
        pump_frames_and_drain(&mut s);
        let loaded = crate::shell::read_file::read_file_staged(&path).unwrap();
        s.update(|e, w, cx| {
            e.load(loaded.presentation, name.clone().into(), w, cx);
            e.set_loaded_source(loaded.source);
            e.set_book_rest(loaded.rest, w);
        });
        s.settle();
        pump_frames_and_drain(&mut s);
        let notices = take_load_notices();
        assert!(!notices.is_empty(), "{file}: the page is told");
        assert!(notices.iter().all(|(_, n, k)| *n == name && k == format_kind), "{file}: name and kind: {notices:?}");
        let rendered = notices.iter().filter(|(n, ..)| *n == LoadNotice::Rendered).count();
        let completed = notices.iter().filter(|(n, ..)| *n == LoadNotice::Completed).count();
        assert_eq!((rendered, completed), (1, 1), "{file}: rendered and completed once each: {notices:?}");
        assert_eq!(notices.first().map(|n| n.0), Some(LoadNotice::Rendered), "{file}: rendered first: {notices:?}");
        assert_eq!(notices.last().map(|n| n.0), Some(LoadNotice::Completed), "{file}: completed last: {notices:?}");
        let progress: Vec<(usize, usize)> = notices.iter().filter_map(|(n, ..)| match n { LoadNotice::Progress { done, total } => Some((*done, *total)), _ => None }).collect();
        assert!(!progress.is_empty(), "{file}: progress emitted");
        assert!(progress.windows(2).all(|w| w[1].0 >= w[0].0 && w[1].1 == w[0].1), "{file}: monotonic progress: {progress:?}");
        let (done, total) = *progress.last().unwrap();
        assert_eq!(done, total, "{file}: final progress reaches total");
        drop(s);
    }
}

/// R3: a placeholder followed by a failed read (`open_read` -> `begin_loading` -> `fail_loading`) emits no load notices and returns to the start view.
fn r3_failed_load_after_placeholder_emits_no_load_notices() {
    let mut s = Scenario::start_view();
    take_load_notices();
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    s.update(move |e, w, cx| {
        e.open_read(
            std::path::PathBuf::from("broken.xlsx"),
            move || {
                let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
                Err("corrupt".to_string())
            },
            None,
            w,
            cx,
        );
    });
    s.settle();
    pump_frames_and_drain(&mut s);
    let _ = tx.send(());
    for _ in 0..40 {
        s.wait(10);
        if s.with(|e, _| !e.loading) {
            break;
        }
    }
    pump_frames_and_drain(&mut s);
    let notices = take_load_notices();
    assert!(notices.is_empty(), "failed load after placeholder must emit no load notices: {notices:?}");
    assert!(s.with(|e, _| !e.has_document && !e.loading), "returned to start view after failure");
}

/// R4: closing an open document (`force_close_file`) emits no load notices.
fn r4_force_close_emits_no_load_notices() {
    for file in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        let mut s = Scenario::open(file);
        s.settle();
        pump_frames_and_drain(&mut s);
        let _ = take_load_notices();
        s.update(|e, w, cx| e.force_close_file(w, cx));
        s.settle();
        pump_frames_and_drain(&mut s);
        let notices = take_load_notices();
        assert!(notices.is_empty(), "{file}: force_close_file must emit no load notices: {notices:?}");
        drop(s);
    }
}

/// R5: closing a multi-sheet workbook before its first frame (or while `rows_drain` is pending) cancels pending notices of the closed document.
fn r5_close_before_first_frame_cancels_pending_notices() {
    let mut s = Scenario::open_loading("test/benchmark/coffee-chain-sales-report.xlsx");
    s.settle();
    let _ = take_load_notices();
    // Close before `simulate_next_frame` runs `on_next_frame` or `rows_drain` confirms the remaining sheets.
    s.update(|e, w, cx| e.force_close_file(w, cx));
    s.settle();
    pump_frames_and_drain(&mut s);
    let notices = take_load_notices();
    assert!(notices.is_empty(), "closing before first frame must cancel all pending notices: {notices:?}");
}

/// R6: switching from one workbook (before its first frame) to a second document (both directly and via `begin_loading`) emits zero notices for the first and exactly one `rendered`/`completed` for the second.
fn r6_switch_document_cancels_first_and_emits_second_once() {
    for via_placeholder in [false, true] {
        let mut s = Scenario::open_loading("test/benchmark/coffee-chain-sales-report.xlsx");
        s.settle();
        let _ = take_load_notices();
        let path = crate::shell::scenario::fixture("test/editing/docx-report.docx");
        let second_name = "docx-report.docx";
        if via_placeholder {
            s.update(|e, w, cx| e.begin_loading(ibis_formats::Kind::Document, second_name.into(), w, cx));
            s.settle();
            pump_frames_and_drain(&mut s);
        }
        let loaded = crate::shell::read_file::read_file_staged(&path).unwrap();
        s.update(|e, w, cx| {
            e.load(loaded.presentation, second_name.into(), w, cx);
            e.set_loaded_source(loaded.source);
            e.set_book_rest(loaded.rest, w);
        });
        s.settle();
        pump_frames_and_drain(&mut s);
        let notices = take_load_notices();
        assert!(!notices.is_empty(), "via_placeholder={via_placeholder}: second doc notices emitted");
        assert!(notices.iter().all(|(_, n, k)| n == second_name && k == "docx"), "via_placeholder={via_placeholder}: only second doc notices: {notices:?}");
        let rendered = notices.iter().filter(|(n, ..)| *n == LoadNotice::Rendered).count();
        let completed = notices.iter().filter(|(n, ..)| *n == LoadNotice::Completed).count();
        assert_eq!((rendered, completed), (1, 1), "via_placeholder={via_placeholder}: rendered/completed once: {notices:?}");
        drop(s);
    }
}

/// T18 (T16's order): a document, a workbook and a presentation each give `rendered`, the parts read (a workbook: its sheets; the last one is
/// `total` of `total`, never going down) and `completed`, once each, after the first frame, with the file's name and its format.
fn t18_every_format() {
    for (file, kind) in [("test/editing/docx-report.docx", "docx"), ("test/editing/xlsx-sales.xlsx", "xlsx"), ("test/editing/pptx-plan.pptx", "pptx")] {
        take_load_notices();
        let mut s = Scenario::open(file);
        s.settle();
        // The next frame is delivered, as the platform's frame loop delivers it (the scenarios have none: `on_next_frame` runs here).
        s.update(|_, w, cx| {
            w.simulate_next_frame(cx);
        });
        // What opening left for later is finished after it, a page at a time (`BaseEditor::tell_page_loaded`).
        for _ in 0..20 {
            s.wait(2);
        }
        let notices = take_load_notices();
        let name = std::path::Path::new(file).file_name().unwrap().to_string_lossy().to_string();
        assert!(!notices.is_empty(), "{file}: the page is told");
        assert!(notices.iter().all(|(_, n, k)| *n == name && k == kind), "{file}: the name and the format: {notices:?}");
        let rendered = notices.iter().filter(|(n, ..)| *n == LoadNotice::Rendered).count();
        let completed = notices.iter().filter(|(n, ..)| *n == LoadNotice::Completed).count();
        assert_eq!((rendered, completed), (1, 1), "{file}: rendered and completed once each: {notices:?}");
        assert_eq!(notices.first().map(|n| n.0), Some(LoadNotice::Rendered), "{file}: rendered first");
        assert_eq!(notices.last().map(|n| n.0), Some(LoadNotice::Completed), "{file}: completed last");
        let progress: Vec<(usize, usize)> = notices.iter().filter_map(|(n, ..)| match n { LoadNotice::Progress { done, total } => Some((*done, *total)), _ => None }).collect();
        assert!(!progress.is_empty(), "{file}: the parts read are told");
        assert!(progress.windows(2).all(|w| w[1].0 >= w[0].0 && w[1].1 == w[0].1), "{file}: done never goes down: {progress:?}");
        let (done, total) = *progress.last().unwrap();
        assert_eq!(done, total, "{file}: the last progress is all of it");
        if kind == "xlsx" {
            let sheets = s.with(|e, _| e.presentation().slides.len());
            assert_eq!(total, sheets, "{file}: a workbook counts its sheets");
        } else {
            assert_eq!(total, 1, "{file}: a format not read in parts is one part");
        }
        drop(s);
    }
}
